//! Status TUI: transkrip peristiwa loop tool, konfirmasi tool, dan worker AI.
//!
//! Worker berjalan di thread sendiri dengan runtime tokio; ia mengirim peristiwa lewat
//! kanal dan menunggu jawaban konfirmasi dari pengguna. Thread utama tetap menggambar
//! dan membaca tombol, jadi TUI tidak membeku saat model atau perintah berjalan.

use crate::approver::{Ask, AskChannel, TuiApprover};
use crate::backup::Backup;
use crate::config::Config;
use crate::toolbox::LocalToolbox;
use crate::workspace::Workspace;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::thread;
use sweeper_core::ai::Backend;
use sweeper_core::http::ReqwestClient;
use sweeper_core::model::Provider;
use sweeper_core::tool_loop::{self, Transcript};
use sweeper_core::tools::{Decision, ToolEvent};

const SYSTEM: &str = "Kamu adalah Sweeper dalam Mode Code, agen coding di terminal Termux. \
Jawab dalam bahasa Indonesia, ringkas dan jelas. Tampilkan path relatif terhadap root proyek. \
Gunakan tool untuk membaca dan mengubah berkas: jangan menebak isi berkas. \
Setiap perubahan berkas dan perintah shell akan dikonfirmasi pengguna.";

/// Baris hasil tool yang ditampilkan di transkrip.
const MAX_RESULT_LINES: usize = 8;

pub struct Message {
    pub who: &'static str,
    pub text: String,
}

/// Pesan dari worker ke UI.
pub enum UiMsg {
    /// Kejadian selama loop: panggilan tool, hasil, jawaban antara.
    Event(ToolEvent),
    Done {
        transcript: Transcript,
    },
    Failed(String),
}

pub struct App {
    pub config: Config,
    pub messages: Vec<Message>,
    pub input: String,
    pub status: String,
    pub scroll: u16,
    pub quit: bool,
    /// Permintaan izin yang sedang menunggu jawaban; panel konfirmasi tampil penuh.
    pub ask: Option<Ask>,
    root: PathBuf,
    backup: Backup,
    transcript: Transcript,
    busy: bool,
    ui_tx: Sender<UiMsg>,
    ui_rx: Receiver<UiMsg>,
    ask_tx: Sender<AskChannel>,
    ask_rx: Receiver<AskChannel>,
    answer: Option<Sender<Decision>>,
}

fn project_root(config: &Config) -> PathBuf {
    let path = PathBuf::from(config.root.trim());
    if path.as_os_str().is_empty() {
        std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
    } else {
        path
    }
}

impl App {
    pub fn new(config: Config) -> Self {
        let (ui_tx, ui_rx) = channel();
        let (ask_tx, ask_rx) = channel();
        let root = project_root(&config);
        let backup = Backup::new(&root);
        let mut app = App {
            config,
            messages: vec![],
            input: String::new(),
            status: "siap".to_string(),
            scroll: 0,
            quit: false,
            ask: None,
            root,
            backup,
            transcript: Transcript::new(),
            busy: false,
            ui_tx,
            ui_rx,
            ask_tx,
            ask_rx,
            answer: None,
        };
        app.messages.push(Message {
            who: "sweeper",
            text: "Mode Code. Ketik pesan lalu Enter. Perubahan berkas dan perintah shell \
                   akan dikonfirmasi. /help untuk daftar perintah."
                .to_string(),
        });
        app.note_problem();
        app
    }

    fn note_problem(&mut self) {
        if self.config.model.trim().is_empty() {
            self.status = "model belum diisi: jalankan sweeper init lalu sunting config".into();
        } else if self.config.api_key().is_empty() && self.config.provider.needs_key() {
            self.status = "API key kosong: isi di config atau lewat env".into();
        }
    }

    fn push(&mut self, who: &'static str, text: impl Into<String>) {
        self.messages.push(Message {
            who,
            text: text.into(),
        });
        self.scroll = u16::MAX;
    }

    /// Menangani satu baris masukan: perintah garis miring atau pesan biasa.
    pub fn submit(&mut self) {
        let line = self.input.trim().to_string();
        if line.is_empty() {
            return;
        }
        if line.starts_with('/') {
            self.input.clear();
            self.command(&line);
            return;
        }
        if self.ask.is_some() {
            self.status = "jawab konfirmasi dulu: y setujui, a setujui semua, n tolak".into();
            return;
        }
        if self.busy {
            self.status = "masih menunggu jawaban".into();
            return;
        }
        if self.config.model.trim().is_empty() {
            self.push(
                "sweeper",
                "Model belum diisi. Jalankan `sweeper init`, lalu isi model dan API key.",
            );
            return;
        }
        self.input.clear();
        self.push("kamu", line.clone());
        self.busy = true;
        self.status = "menunggu model…".into();
        self.start(line);
    }

    fn start(&mut self, prompt: String) {
        let ui = self.ui_tx.clone();
        let asks = self.ask_tx.clone();
        let key = self.config.api_key();
        let base = self.config.base_url();
        let provider = self.config.provider;
        let models = self.config.models();
        let history = self.transcript.clone();
        let root = self.root.clone();
        let spawned = thread::Builder::new()
            .name("sweeper-ai".into())
            .spawn(move || {
                let result = run_request(
                    &root, &key, &base, provider, &models, &history, &prompt, &ui, &asks,
                );
                let msg = match result {
                    Ok(transcript) => UiMsg::Done { transcript },
                    Err(e) => UiMsg::Failed(e),
                };
                let _ = ui.send(msg);
            });
        if let Err(e) = spawned {
            self.busy = false;
            self.status = format!("gagal memulai worker: {e}");
        }
    }

    fn command(&mut self, line: &str) {
        match line {
            "/help" => self.push(
                "sweeper",
                "/help — bantuan\n\
                 /undo — kembalikan perubahan berkas terakhir (dari .sweeper/backup)\n\
                 /clear — kosongkan percakapan dan riwayat konteks\n\
                 /quit — keluar\n\n\
                 Tool: read_file, write_file, edit_file, list_files, search_text, \
                 fetch_url, zip, run_command. Perubahan berkas dan perintah shell \
                 meminta izin: y setujui, a setujui semua sisanya, n tolak.",
            ),
            "/undo" => {
                if self.busy {
                    self.push(
                        "sweeper",
                        "Tunggu sampai permintaan ini selesai sebelum /undo.",
                    );
                    return;
                }
                match self.backup.undo_last(&self.root) {
                    Ok(Some(paths)) => {
                        self.push("sweeper", format!("Perubahan dibatalkan: {paths}"));
                        self.status = "undo selesai".into();
                    }
                    Ok(None) => self.push("sweeper", "Belum ada cadangan untuk dibatalkan."),
                    Err(e) => {
                        self.push("sweeper", format!("Undo gagal: {e}"));
                        self.status = "undo gagal".into();
                    }
                }
            }
            "/clear" => {
                self.messages.clear();
                self.transcript.clear();
                self.scroll = 0;
                self.status = "percakapan dikosongkan".into();
            }
            "/quit" => self.quit = true,
            other => {
                self.status = format!("perintah tidak dikenal: {other}");
            }
        }
    }

    /// Mengambil peristiwa worker dan permintaan konfirmasi, tanpa memblokir.
    pub fn poll(&mut self) {
        while let Ok((ask, reply)) = self.ask_rx.try_recv() {
            self.ask = Some(ask);
            self.answer = Some(reply);
            self.scroll = 0;
            self.status = "menunggu konfirmasi: y setujui, a setujui semua, n tolak".into();
        }
        while let Ok(msg) = self.ui_rx.try_recv() {
            match msg {
                UiMsg::Event(event) => self.on_event(event),
                UiMsg::Done { transcript } => {
                    self.transcript = transcript;
                    self.busy = false;
                    self.status = "siap".into();
                }
                UiMsg::Failed(e) => {
                    self.busy = false;
                    self.status = "gagal".into();
                    self.push("sweeper", format!("Gagal: {e}"));
                }
            }
        }
    }

    fn on_event(&mut self, event: ToolEvent) {
        match event {
            ToolEvent::Assistant(text) => {
                if !text.trim().is_empty() {
                    self.push("sweeper", text);
                }
            }
            ToolEvent::Call { name, arguments } => {
                let suffix = if arguments.is_empty() {
                    String::new()
                } else {
                    format!(" ({arguments})")
                };
                self.push("tool", format!("→ {name}{suffix}"));
            }
            ToolEvent::Result {
                name,
                output,
                is_error,
            } => {
                let label = if is_error { "gagal" } else { "selesai" };
                self.push(
                    "tool",
                    format!("← {name} {label}\n{}", clip(&output, MAX_RESULT_LINES)),
                );
            }
            ToolEvent::Denied { name } => {
                self.push("tool", format!("✕ {name} ditolak pengguna"));
            }
            ToolEvent::Limit { max } => self.push(
                "sweeper",
                format!(
                    "Batas {max} panggilan tool tercapai. Beri arahan singkat untuk melanjutkan."
                ),
            ),
        }
    }

    /// Mengirim jawaban konfirmasi ke worker.
    pub fn answer(&mut self, decision: Decision) {
        let Some(ask) = self.ask.take() else { return };
        if let Some(tx) = self.answer.take() {
            let _ = tx.send(decision);
        }
        self.status = match decision {
            Decision::Approve => format!("disetujui: {}", ask.target),
            Decision::AllowSession => format!("disetujui untuk sisanya: {}", ask.target),
            Decision::Deny => format!("ditolak: {}", ask.target),
        };
    }
}

fn clip(text: &str, max_lines: usize) -> String {
    let total = text.lines().count();
    let mut joined = text.lines().take(max_lines).collect::<Vec<_>>().join("\n");
    if total > max_lines {
        joined.push_str(&format!("\n… {} baris lagi", total - max_lines));
    }
    joined
}

#[allow(clippy::too_many_arguments)]
fn run_request(
    root: &Path,
    key: &str,
    base: &str,
    provider: Provider,
    models: &[String],
    history: &Transcript,
    prompt: &str,
    ui: &Sender<UiMsg>,
    asks: &Sender<AskChannel>,
) -> Result<Transcript, String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("runtime gagal disiapkan: {e}"))?;
    let client = ReqwestClient::new();
    let backend = Backend {
        provider,
        api_key: key,
        base_url: base,
    };
    let config = tool_loop::Config::default();
    let workspace = Workspace::new(root)?;
    let toolbox = LocalToolbox::new(workspace);
    let approver = TuiApprover::new(asks.clone());
    let session = tool_loop::Session {
        client: &client,
        backend: &backend,
        models,
        config: &config,
        system: SYSTEM,
        toolbox: &toolbox,
        approver: &approver,
    };
    let mut emit = |event: ToolEvent| {
        let _ = ui.send(UiMsg::Event(event));
    };
    let (_outcome, transcript) = runtime
        .block_on(session.run_with(history.turns(), prompt, &mut emit))
        .map_err(|e| e.to_string())?;
    Ok(transcript)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::approver::AskKind;
    use sweeper_core::model::Provider;

    fn app() -> App {
        let config = Config {
            provider: Provider::NineRouter,
            model: "contoh".into(),
            ..Default::default()
        };
        App::new(config)
    }

    #[test]
    fn unknown_command_is_reported() {
        let mut a = app();
        a.command("/halo");
        assert!(a.status.contains("tidak dikenal"));
    }

    #[test]
    fn clear_empties_conversation() {
        let mut a = app();
        a.push("kamu", "hai");
        a.command("/clear");
        assert!(a.messages.is_empty());
        assert!(a.transcript.is_empty());
    }

    #[test]
    fn empty_input_is_ignored() {
        let mut a = app();
        a.input = "   ".into();
        a.submit();
        assert!(!a.busy);
    }

    #[test]
    fn tool_events_are_written_to_transcript() {
        let mut a = app();
        a.on_event(ToolEvent::Call {
            name: "read_file".into(),
            arguments: "path: a.rs".into(),
        });
        a.on_event(ToolEvent::Result {
            name: "read_file".into(),
            output: "isi".into(),
            is_error: false,
        });
        assert_eq!(a.messages.len(), 3);
        assert!(a.messages[1].text.contains("read_file"));
        assert!(a.messages[2].text.contains("isi"));
    }

    #[test]
    fn confirmation_waits_for_answer() {
        let mut a = app();
        a.busy = true;
        let (decision_tx, decision_rx) = channel();
        a.ask_tx
            .send((
                Ask {
                    kind: AskKind::Command,
                    target: "/proyek".into(),
                    detail: "rm -rf build".into(),
                    diff: vec![],
                },
                decision_tx,
            ))
            .unwrap();
        a.poll();
        assert!(a.ask.is_some());
        assert!(a.status.contains("menunggu konfirmasi"));

        a.input = "pesan lain".into();
        a.submit();
        assert_eq!(
            a.input, "pesan lain",
            "masukan tidak dikirim saat panel terbuka"
        );
        assert!(a.status.contains("jawab konfirmasi"));

        a.answer(Decision::Deny);
        assert!(a.ask.is_none());
        assert_eq!(decision_rx.recv().unwrap(), Decision::Deny);
    }

    #[test]
    fn undo_without_backup_is_reported() {
        let mut a = app();
        a.command("/undo");
        assert!(a
            .messages
            .iter()
            .any(|m| m.text.contains("Belum ada cadangan")));
    }
}
