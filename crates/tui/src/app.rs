//! Status TUI: transkrip peristiwa loop tool, konfirmasi tool, dan worker AI.
//!
//! Worker berjalan di thread sendiri dengan runtime tokio; ia mengirim peristiwa lewat
//! kanal dan menunggu jawaban konfirmasi dari pengguna. Thread utama tetap menggambar
//! dan membaca tombol, jadi TUI tidak membeku saat model atau perintah berjalan.

use crate::approver::{Ask, AskChannel, TuiApprover};
use crate::backup::Backup;
use crate::config::{self, Config};
use crate::store::{self, Note, Record};
use crate::toolbox::LocalToolbox;
use crate::ui;
use crate::workspace::Workspace;
use crossterm::event::KeyCode;
use ratatui::layout::Rect;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::thread;
use sweeper_core::ai::Backend;
use sweeper_core::http::ReqwestClient;
use sweeper_core::model::{default_team, Agent, Provider};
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
    /// Hasil pengambilan daftar model otomatis.
    Models(Result<Vec<String>, String>),
}

/// Baris yang bisa disunting di panel setelan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetupField {
    Provider,
    Model,
    BaseUrl,
    ApiKey,
}

impl SetupField {
    pub const ALL: [SetupField; 4] = [
        SetupField::Provider,
        SetupField::Model,
        SetupField::BaseUrl,
        SetupField::ApiKey,
    ];

    fn index(self) -> usize {
        match self {
            SetupField::Provider => 0,
            SetupField::Model => 1,
            SetupField::BaseUrl => 2,
            SetupField::ApiKey => 3,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            SetupField::Provider => "Provider",
            SetupField::Model => "Model",
            SetupField::BaseUrl => "Base URL",
            SetupField::ApiKey => "API key",
        }
    }

    /// Provider dipilih dengan ←/→; sisanya diketik.
    fn is_text(self) -> bool {
        self != SetupField::Provider
    }
}

/// Isi panel setelan: nilai baru yang belum disimpan ke config.
pub struct Setup {
    pub provider: Provider,
    pub model: String,
    pub base_url: String,
    pub api_key: String,
    pub field: SetupField,
    pub error: Option<String>,
}

impl Setup {
    fn from_config(config: &Config, field: SetupField) -> Setup {
        Setup {
            provider: config.provider,
            model: config.model.trim().to_string(),
            base_url: config.base_url.trim().to_string(),
            api_key: config.api_key.trim().to_string(),
            field,
            error: None,
        }
    }

    fn next(&mut self) {
        let index = (self.field.index() + 1) % SetupField::ALL.len();
        self.field = SetupField::ALL[index];
    }

    fn prev(&mut self) {
        let index = (self.field.index() + SetupField::ALL.len() - 1) % SetupField::ALL.len();
        self.field = SetupField::ALL[index];
    }

    fn cycle_provider(&mut self, forward: bool) {
        let len = Provider::ALL.len();
        let pos = Provider::ALL
            .iter()
            .position(|p| *p == self.provider)
            .unwrap_or(0);
        let next = if forward { (pos + 1) % len } else { (pos + len - 1) % len };
        self.provider = Provider::ALL[next];
        self.error = None;
    }

    fn value_mut(&mut self) -> Option<&mut String> {
        match self.field {
            SetupField::Provider => None,
            SetupField::Model => Some(&mut self.model),
            SetupField::BaseUrl => Some(&mut self.base_url),
            SetupField::ApiKey => Some(&mut self.api_key),
        }
    }

    fn insert(&mut self, c: char) {
        if !self.field.is_text() {
            return;
        }
        if let Some(value) = self.value_mut() {
            value.push(c);
        }
        self.error = None;
    }

    fn backspace(&mut self) {
        if let Some(value) = self.value_mut() {
            value.pop();
        }
    }

    /// API key disamarkan supaya tidak terbaca orang di sebelah.
    pub fn masked(&self) -> String {
        let count = self.api_key.chars().count();
        if count == 0 {
            "(kosong)".to_string()
        } else {
            "•".repeat(count.min(200))
        }
    }
}

pub struct App {
    pub config: Config,
    pub agent: Agent,
    agents: Vec<Agent>,
    pub messages: Vec<Message>,
    pub input: String,
    pub input_cursor: usize,
    pub auto_index: usize,
    pub models_fetching: bool,
    /// Provider yang sedang diambil daftar modelnya (untuk pengambilan tertunda).
    pub models_fetching_for: Option<Provider>,
    pub status: String,
    pub scroll: u16,
    pub quit: bool,
    /// Permintaan izin yang sedang menunggu jawaban; panel konfirmasi tampil penuh.
    pub ask: Option<Ask>,
    /// Panel setelan provider/model/API key yang sedang terbuka.
    pub setup: Option<Setup>,
    root: PathBuf,
    data: PathBuf,
    config_file: PathBuf,
    record: Record,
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
        let agents = default_team();
        let agent = agents[0].clone();
        let record = Record::new(
            &root.display().to_string(),
            &agent.name,
            config.provider.id(),
            &config.model,
        );
        let mut app = App {
            config,
            agent,
            agents,
            data: store::data_dir(),
            config_file: config::config_path(),
            record,
            messages: vec![],
            input: String::new(),
            input_cursor: 0,
            auto_index: 0,
            models_fetching: false,
            models_fetching_for: None,
            status: "siap".to_string(),
            scroll: u16::MAX,
            quit: false,
            ask: None,
            setup: None,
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
            text: "  /\\_/\\  \n ( o.o )  Sweeper Mode Code. Ketik pesan lalu Enter.\n  > ^ <   Perubahan berkas dan perintah shell akan dikonfirmasi. /help untuk daftar perintah."
                .to_string(),
        });
        app.note_problem();
        if app.config.model.trim().is_empty() && !app.config.offline {
            app.fetch_models();
        }
        app
    }

    fn note_problem(&mut self) {
        if self.config.model.trim().is_empty() {
            self.status = "model belum diisi: jalankan sweeper init lalu sunting config".into();
        } else if self.config.api_key().is_empty() && self.config.provider.needs_key() {
            self.status = "API key kosong: isi di config atau lewat env".into();
        }
    }

    /// System prompt: instruksi Mode Code ditambah peran agen aktif.
    fn system_prompt(&self) -> String {
        format!(
            "{SYSTEM}\n\nAgen aktif: {} — {}.\n{}",
            self.agent.name, self.agent.role, self.agent.prompt
        )
    }

    /// Menyalin percakapan ke sesi supaya bisa disimpan sebagai JSON dan laporan.
    fn sync_notes(&mut self) {
        self.record.notes = self
            .messages
            .iter()
            .map(|m| Note {
                who: m.who.to_string(),
                text: m.text.clone(),
            })
            .collect();
        self.record.model = self.config.model.trim().to_string();
    }

    fn save_record(&mut self) {
        self.sync_notes();
        if let Err(e) = self.record.save_in(&self.data.join("sessions")) {
            self.status = format!("gagal menyimpan sesi: {e}");
        }
    }

    /// Menulis laporan sesi sekarang; `quiet` dipakai saat keluar.
    fn write_report(&mut self, quiet: bool) -> Option<PathBuf> {
        self.sync_notes();
        match self.record.write_report_in(&self.data.join("reports")) {
            Ok(path) => {
                if !quiet {
                    self.push("sweeper", format!("Laporan ditulis: {}", path.display()));
                    self.status = "laporan ditulis".into();
                }
                Some(path)
            }
            Err(e) => {
                if !quiet {
                    self.push("sweeper", format!("Gagal menulis laporan: {e}"));
                }
                self.status = format!("gagal menulis laporan: {e}");
                None
            }
        }
    }

    /// Dipanggil saat keluar: simpan sesi JSON lalu tulis laporan Markdown.
    /// Sesi tanpa pertanyaan pengguna tidak disimpan supaya tidak menumpuk berkas kosong.
    pub fn finish(&mut self) -> Result<Option<PathBuf>, String> {
        if !self.messages.iter().any(|m| m.who == "kamu") {
            return Ok(None);
        }
        self.sync_notes();
        self.record.save_in(&self.data.join("sessions"))?;
        self.record
            .write_report_in(&self.data.join("reports"))
            .map(Some)
    }

    fn push(&mut self, who: &'static str, text: impl Into<String>) {
        self.messages.push(Message {
            who,
            text: text.into(),
        });
        // Pertahankan posisi gulir saat pengguna sedang membaca riwayat lama.
    }

    fn cursor_byte(&self) -> usize {
        self.input
            .char_indices()
            .nth(self.input_cursor)
            .map(|(i, _)| i)
            .unwrap_or(self.input.len())
    }

    pub fn input_insert(&mut self, c: char) {
        let i = self.cursor_byte();
        self.input.insert(i, c);
        self.input_cursor += 1;
    }

    pub fn input_backspace(&mut self) {
        if self.input_cursor == 0 {
            return;
        }
        self.input_cursor -= 1;
        let i = self.cursor_byte();
        self.input.remove(i);
    }

    pub fn input_delete(&mut self) {
        if self.input_cursor >= self.input.chars().count() {
            return;
        }
        let i = self.cursor_byte();
        self.input.remove(i);
    }

    pub fn input_newline(&mut self) {
        self.input_insert('\n');
    }

    pub fn input_move_left(&mut self) {
        if self.input_cursor > 0 {
            self.input_cursor -= 1;
        }
    }

    pub fn input_move_right(&mut self) {
        if self.input_cursor < self.input.chars().count() {
            self.input_cursor += 1;
        }
    }

    pub fn input_move_up(&mut self) {
        let (line, col) = self.cursor_line_col();
        if line == 0 {
            return;
        }
        let starts = self.line_starts();
        let prev_start = starts[line - 1];
        let prev_len = starts[line] - starts[line - 1] - 1;
        self.input_cursor = prev_start + col.min(prev_len);
    }

    pub fn input_move_down(&mut self) {
        let (line, col) = self.cursor_line_col();
        let starts = self.line_starts();
        if line + 1 >= starts.len() {
            return;
        }
        let next_start = starts[line + 1];
        let next_len = if line + 2 < starts.len() {
            starts[line + 2] - starts[line + 1] - 1
        } else {
            self.input.chars().count() - starts[line + 1]
        };
        self.input_cursor = next_start + col.min(next_len);
    }

    pub fn input_cursor_line(&self) -> usize {
        self.cursor_line_col().0
    }

    pub fn input_cursor_col(&self) -> usize {
        self.cursor_line_col().1
    }

    fn cursor_line_col(&self) -> (usize, usize) {
        let mut line = 0usize;
        let mut col = 0usize;
        for (i, c) in self.input.chars().enumerate() {
            if i == self.input_cursor {
                break;
            }
            if c == '\n' {
                line += 1;
                col = 0;
            } else {
                col += 1;
            }
        }
        (line, col)
    }

    fn line_starts(&self) -> Vec<usize> {
        let mut starts = vec![0usize];
        for (i, c) in self.input.chars().enumerate() {
            if c == '\n' {
                starts.push(i + 1);
            }
        }
        starts
    }

    /// Mengambil daftar model untuk provider tertentu (pengambilan tertunda/deferred).
    /// Hasil disimpan di cache provider; jika provider aktif, juga diterapkan ke config.
    pub fn fetch_models_for(&mut self, provider: Provider) {
        if self.models_fetching {
            self.status = "sedang mengambil model…".into();
            return;
        }
        // Mode offline/air-gapped: jangan panggil jaringan; pakai cache bila ada.
        if self.config.offline {
            if let Some(cached) = self.config.models_cache.get(provider.id()).cloned() {
                if !cached.is_empty() {
                    if provider == self.config.provider {
                        if self.config.model.trim().is_empty() {
                            self.config.model = cached[0].clone();
                        }
                        self.config.models = cached.clone();
                        let _ = self.config.save_to(&self.config_file);
                        self.record.model = self.config.model.clone();
                        self.status = format!("{} model (offline cache)", cached.len());
                    }
                    return;
                }
            }
            self.status = "offline: tidak ada cache model".into();
            self.push(
                "sweeper",
                "Mode offline aktif dan tidak ada cache model. Jalankan /setup saat online atau pakai provider lokal.",
            );
            return;
        }
        // Jika cache sudah ada, pakai langsung tanpa jaringan (deferred).
        if let Some(cached) = self.config.models_cache.get(provider.id()).cloned() {
            if !cached.is_empty() {
                if provider == self.config.provider {
                    if self.config.model.trim().is_empty() {
                        self.config.model = cached[0].clone();
                    }
                    self.config.models = cached.clone();
                    let _ = self.config.save_to(&self.config_file);
                    self.record.model = self.config.model.clone();
                    self.status = format!("{} model (cache)", cached.len());
                }
                return;
            }
        }
        let ui_tx = self.ui_tx.clone();
        // gunakan api key/base url sesuai provider yang diminta
        let key = if provider == self.config.provider {
            self.config.api_key()
        } else {
            std::env::var(crate::config::key_env(provider)).unwrap_or_default()
        };
        let base = if provider == self.config.provider {
            self.config.base_url()
        } else {
            provider.default_base().to_string()
        };
        self.models_fetching = true;
        self.models_fetching_for = Some(provider);
        self.status = "mengambil daftar model…".into();
        std::thread::spawn(move || {
            let result = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
                Ok(rt) => {
                    let client = sweeper_core::http::ReqwestClient::new();
                    let backend = sweeper_core::ai::Backend {
                        provider,
                        api_key: &key,
                        base_url: &base,
                    };
                    rt.block_on(sweeper_core::ai::list_models(&client, &backend, true))
                        .map_err(|e| e.to_string())
                }
                Err(e) => Err(format!("runtime gagal: {e}")),
            };
            let _ = ui_tx.send(UiMsg::Models(result));
        });
    }

    pub fn fetch_models(&mut self) {
        self.fetch_models_for(self.config.provider);
    }

    /// Mengaktifkan/menonaktifkan mode offline/air-gapped dan menyimpannya.
    pub fn toggle_offline(&mut self) {
        self.config.offline = !self.config.offline;
        match self.config.save_to(&self.config_file) {
            Ok(_) => {
                if self.config.offline {
                    self.status = "mode offline aktif".into();
                    self.push(
                        "sweeper",
                        "Mode offline/air-gapped aktif: tidak ada panggilan jaringan; gunakan cache model & prompt.",
                    );
                } else {
                    self.status = "mode online aktif".into();
                    self.push("sweeper", "Mode online aktif.");
                }
            }
            Err(e) => {
                self.config.offline = !self.config.offline;
                self.status = format!("gagal menyimpan: {e}");
            }
        }
    }

    /// Mengaktifkan agen tertentu (mis. mode Udyne) dan folder data khususnya.
    pub fn activate_agent(&mut self, id: &str) {
        if let Some(agent) = self.agents.iter().find(|a| a.id.eq_ignore_ascii_case(id)).cloned() {
            self.agent = agent;
            self.record.agent = self.agent.name.clone();
            if id.eq_ignore_ascii_case("udyne") {
                self.data = crate::store::udyne_data_dir();
            }
        }
    }

    pub fn auto_recommend(&mut self) {
        const PROMPTS: [&str; 4] = [
            "Brainstorm 3 pendekatan untuk masalah ini, bandingkan, dan rekomendasikan yang terbaik.",
            "Review kode yang baru diubah: cari bug, risiko, dan perbaikan kecil.",
            "Jelaskan perubahan terakhir secara ringkas dan dampaknya.",
            "Buat rencana langkah demi langkah untuk tugas ini.",
        ];
        let prompt = PROMPTS[self.auto_index % PROMPTS.len()];
        self.auto_index = self.auto_index.wrapping_add(1);
        self.input = prompt.to_string();
        self.input_cursor = self.input.chars().count();
        self.scroll = u16::MAX;
        self.status = "rekomendasi diisi; edit lalu Enter".into();
    }

    /// Menangani satu baris masukan: perintah garis miring atau pesan biasa.
    pub fn submit(&mut self) {
        let line = self.input.trim().to_string();
        if line.is_empty() {
            return;
        }
        if line.starts_with('/') {
            self.input.clear();
            self.input_cursor = 0;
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
        self.input_cursor = 0;
        self.push("kamu", line.clone());
        // Cache prompt terakhir untuk mode offline/air-gapped.
        self.config.prompt_cache = line.clone();
        let _ = self.config.save_to(&self.config_file);
        self.scroll = u16::MAX;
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
        let system = self.system_prompt();
        let spawned = thread::Builder::new()
            .name("sweeper-ai".into())
            .spawn(move || {
                let result = run_request(
                    &root, &key, &base, provider, &models, &history, &system, &prompt, &ui, &asks,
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
        let (name, rest) = match line.split_once(char::is_whitespace) {
            Some((n, r)) => (n, r.trim()),
            None => (line, ""),
        };
        match name {
            "/help" => self.push(
                "sweeper",
                "/help — bantuan\n\
                 /agent [id] — tampilkan atau ganti agen aktif sesi ini\n\
                 /model [nama] — panel setelan model (atau ganti model sesi ini)\n\
                 /offline — aktif/nonaktif mode air-gapped (cache model & prompt)\n\
                 /models — ambil daftar model; 9router gagal akan dicoba OpenRouter\n\
                 /api [key] — panel setelan API key (atau simpan key langsung)\n\
                 /setup — panel provider, model, base URL, API key\n\
                 /report — tulis laporan Markdown sesi ini\n\
                 /undo — kembalikan perubahan berkas terakhir (dari .sweeper/backup)\n\
                 /clear — kosongkan percakapan dan mulai sesi baru\n\
                 /quit — keluar\n\n\
                 Ketuk tombol di bawah layar atau geser untuk menggulir.\n\n\
                 Sesi JSON dan laporan Markdown tersimpan di ~/.local/share/sweeper/.\n\n\
                 Tool: read_file, write_file, edit_file, list_files, search_text, \
                 fetch_url, zip, run_command. Perubahan berkas dan perintah shell \
                 meminta izin: y setujui, a setujui semua sisanya, n tolak.",
            ),
            "/agent" => self.pick_agent(rest),
            "/model" => self.pick_model(rest),
            "/setup" => self.open_setup(SetupField::Provider),
            "/api" => {
                if rest.is_empty() {
                    self.open_setup(SetupField::ApiKey);
                } else {
                    self.set_api_key(rest);
                }
            }
            "/report" => {
                self.write_report(false);
            }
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
                self.scroll = u16::MAX;
                let record = Record::new(
                    &self.root.display().to_string(),
                    &self.agent.name,
                    self.config.provider.id(),
                    &self.config.model,
                );
                self.record = record;
                self.status = "percakapan dikosongkan".into();
            }
            "/offline" => self.toggle_offline(),
            "/models" => self.fetch_models(),
            "/auto" => self.auto_recommend(),
            "/quit" => self.quit = true,
            other => {
                self.status = format!("perintah tidak dikenal: {other}");
            }
        }
    }

    /// Menampilkan daftar agen atau mengganti agen aktif (satu agen per sesi).
    fn pick_agent(&mut self, rest: &str) {
        if rest.is_empty() {
            let mut text = format!(
                "Agen aktif: {} ({}). Pilih dengan /agent <id>:",
                self.agent.name, self.agent.id
            );
            for a in &self.agents {
                text.push_str(&format!("\n- {} — {} · {}", a.id, a.name, a.role));
            }
            self.push("sweeper", text);
            return;
        }
        let found = self
            .agents
            .iter()
            .find(|a| a.id.eq_ignore_ascii_case(rest) || a.name.eq_ignore_ascii_case(rest))
            .cloned();
        match found {
            Some(agent) => {
                self.agent = agent;
                self.record.agent = self.agent.name.clone();
                self.save_record();
                self.push(
                    "sweeper",
                    format!("Agen aktif: {} — {}", self.agent.name, self.agent.role),
                );
                self.status = "agen diganti".into();
            }
            None => {
                self.status = format!("agen tidak dikenal: {rest} (lihat /agent)");
            }
        }
    }

    /// Menampilkan panel setelan model, atau menggantinya untuk sesi ini saja.
    fn pick_model(&mut self, rest: &str) {
        if rest.is_empty() {
            let current = if self.config.model.trim().is_empty() {
                "(belum diisi)".to_string()
            } else {
                self.config.model.trim().to_string()
            };
            let candidates = self.config.models();
            let mut text = format!("Model aktif: {current}");
            if candidates.len() > 1 {
                text.push_str("\nCadangan bila kena limit:");
                for model in candidates.iter().skip(1) {
                    text.push_str(&format!("\n- {model}"));
                }
            }
            text.push_str("\nSunting di panel lalu Enter untuk menyimpan permanen.");
            self.push("sweeper", text);
            self.open_setup(SetupField::Model);
            return;
        }
        self.config.model = rest.to_string();
        self.record.model = rest.to_string();
        self.save_record();
        self.push(
            "sweeper",
            format!("Model aktif: {rest} (sesi ini; /setup menyimpan permanen)"),
        );
        self.status = "model diganti".into();
    }

    /// Membuka panel setelan pada baris tertentu.
    fn open_setup(&mut self, field: SetupField) {
        if self.ask.is_some() {
            self.status = "jawab konfirmasi dulu sebelum membuka setelan".into();
            return;
        }
        if self.busy {
            self.status = "tunggu permintaan ini selesai sebelum membuka setelan".into();
            return;
        }
        self.setup = Some(Setup::from_config(&self.config, field));
        self.status = "panel setelan: Tab pindah baris, Enter simpan, Esc batal".into();
    }

    /// Menyimpan API key langsung dari `/api <key>` tanpa menampilkannya.
    fn set_api_key(&mut self, key: &str) {
        self.config.api_key = key.trim().to_string();
        match self.config.save_to(&self.config_file) {
            Ok(path) => {
                let count = self.config.api_key.chars().count();
                self.push(
                    "sweeper",
                    format!("API key disimpan ({count} karakter) di {}.", path.display()),
                );
                self.status = "API key disimpan".into();
            }
            Err(e) => {
                self.push("sweeper", format!("Gagal menyimpan API key: {e}"));
                self.status = "gagal menyimpan API key".into();
            }
        }
    }

    /// Tombol di panel setelan: Tab/Shift+Tab, panah, Enter, Esc, dan ketikan.
    pub fn setup_key(&mut self, code: KeyCode) {
        if self.setup.is_none() {
            return;
        }
        match code {
            KeyCode::Esc => {
                self.setup = None;
                self.status = "setelan dibatalkan".into();
            }
            KeyCode::Enter => self.setup_save(),
            KeyCode::Tab | KeyCode::Down => {
                if let Some(setup) = self.setup.as_mut() {
                    setup.next();
                }
            }
            KeyCode::BackTab | KeyCode::Up => {
                if let Some(setup) = self.setup.as_mut() {
                    setup.prev();
                }
            }
            KeyCode::Left | KeyCode::Right => {
                let forward = code == KeyCode::Right;
                if let Some(setup) = self.setup.as_mut() {
                    if setup.field == SetupField::Provider {
                        setup.cycle_provider(forward);
                    }
                }
                // Pengambilan model tertunda: ambil saat provider dipilih.
                if let Some(setup) = self.setup.as_ref() {
                    if setup.field == SetupField::Provider {
                        self.fetch_models_for(setup.provider);
                    }
                }
            }
            KeyCode::Backspace => {
                if let Some(setup) = self.setup.as_mut() {
                    setup.backspace();
                }
            }
            KeyCode::Char(c) => {
                if let Some(setup) = self.setup.as_mut() {
                    setup.insert(c);
                }
            }
            _ => {}
        }
    }

    /// Menerapkan panel setelan ke config lalu menyimpannya (0600).
    fn setup_save(&mut self) {
        let Some(mut setup) = self.setup.take() else {
            return;
        };
        if setup.model.trim().is_empty() {
            setup.error = Some("model belum diisi".into());
            self.setup = Some(setup);
            self.status = "model belum diisi".into();
            return;
        }
        let env_key = std::env::var(config::key_env(setup.provider)).unwrap_or_default();
        if setup.provider.needs_key()
            && setup.api_key.trim().is_empty()
            && env_key.trim().is_empty()
        {
            setup.error = Some(format!(
                "API key {} masih kosong",
                setup.provider.label()
            ));
            self.setup = Some(setup);
            self.status = "API key kosong".into();
            return;
        }
        let mut config = self.config.clone();
        config.provider = setup.provider;
        config.model = setup.model.trim().to_string();
        config.base_url = setup.base_url.trim().to_string();
        config.api_key = setup.api_key.trim().to_string();
        match config.save_to(&self.config_file) {
            Ok(path) => {
                self.config = config;
                self.record.provider = self.config.provider.id().to_string();
                self.record.model = self.config.model.clone();
                self.save_record();
                let key = if self.config.api_key.is_empty() {
                    "dari env".to_string()
                } else {
                    format!("{} karakter", self.config.api_key.chars().count())
                };
                self.push(
                    "sweeper",
                    format!(
                        "Setelan disimpan: {}/{} · API key {key}\n{}",
                        self.config.provider.id(),
                        self.config.model,
                        path.display()
                    ),
                );
                self.status = "setelan disimpan".into();
            }
            Err(e) => {
                setup.error = Some(format!("gagal menyimpan: {e}"));
                self.setup = Some(setup);
                self.status = "gagal menyimpan setelan".into();
            }
        }
    }

    /// Menangani ketukan (mouse/touch): tombol bawah atau baris panel setelan.
    pub fn tap(&mut self, area: Rect, col: u16, row: u16) {
        if self.ask.is_some() {
            return;
        }
        if self.setup.is_some() {
            match ui::setup_field_at(area, col, row) {
                Some(ui::SETUP_SAVE) => self.setup_save(),
                Some(ui::SETUP_CANCEL) => {
                    self.setup = None;
                    self.status = "setelan dibatalkan".into();
                }
                Some(index) => {
                    if let Some(setup) = self.setup.as_mut() {
                        if let Some(field) = SetupField::ALL.get(index) {
                            setup.field = *field;
                        }
                    }
                }
                None => {}
            }
            return;
        }
        if let Some(label) = ui::hint_at(area, col, row) {
            if label == "AUTO" {
                self.auto_recommend();
            } else {
                self.command(label);
            }
        }
    }

    /// Mengambil peristiwa worker dan permintaan konfirmasi, tanpa memblokir.
    pub fn handle_ui_msg(&mut self, msg: UiMsg) {
        match msg {
            UiMsg::Event(event) => self.on_event(event),
            UiMsg::Done { transcript } => {
                self.transcript = transcript;
                self.busy = false;
                self.status = "siap".into();
                self.save_record();
            }
            UiMsg::Failed(e) => {
                self.busy = false;
                self.status = "gagal".into();
                self.push("sweeper", format!("Gagal: {e}"));
            }
            UiMsg::Models(result) => {
                self.models_fetching = false;
                let provider = self.models_fetching_for.take().unwrap_or(self.config.provider);
                match result {
                    Ok(list) if !list.is_empty() => {
                        // simpan ke cache provider (deferred)
                        self.config
                            .models_cache
                            .insert(provider.id().to_string(), list.clone());
                        if provider == self.config.provider {
                            if self.config.model.trim().is_empty() {
                                self.config.model = list[0].clone();
                            }
                            self.config.models = list.clone();
                            self.record.model = self.config.model.clone();
                        }
                        let _ = self.config.save_to(&self.config_file);
                        self.status = format!("{} model diambil", list.len());
                    }
                    Ok(_) => {
                        self.status = "tidak ada model yang cocok".into();
                        self.push(
                            "sweeper",
                            "Tidak ada model yang cocok. Jalankan /setup untuk memilih provider/model.",
                        );
                    }
                    Err(e) => {
                        if provider == Provider::NineRouter {
                            self.push(
                                "sweeper",
                                format!("9router tidak tersedia: {e}. Mencoba OpenRouter model gratis…"),
                            );
                            self.config.provider = Provider::OpenRouter;
                            self.config.model.clear();
                            self.config.base_url.clear();
                            self.fetch_models();
                        } else {
                            self.status = format!("gagal mengambil model: {e}");
                            self.push(
                                "sweeper",
                                format!(
                                    "Gagal mengambil model: {e}. Jalankan /setup untuk memilih provider/model dan API key."
                                ),
                            );
                        }
                    }
                }
            }
        }
    }

    pub fn poll(&mut self) {
        while let Ok((ask, reply)) = self.ask_rx.try_recv() {
            self.ask = Some(ask);
            self.answer = Some(reply);
            self.scroll = 0;
            self.status = "menunggu konfirmasi: y setujui, a setujui semua, n tolak".into();
        }
        while let Ok(msg) = self.ui_rx.try_recv() {
            self.handle_ui_msg(msg);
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
    system: &str,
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
        system,
        toolbox: &toolbox,
        approver: &approver,
        failover: None,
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

    fn temp_config(tag: &str) -> PathBuf {
        temp_data(tag).join("config.json")
    }

    #[test]
    fn setup_panel_opens_on_api_command() {
        let mut a = app();
        a.command("/api");
        let setup = a.setup.as_ref().expect("panel setelan terbuka");
        assert_eq!(setup.field, SetupField::ApiKey);
    }

    #[test]
    fn setup_panel_opens_on_model_command() {
        let mut a = app();
        a.command("/model");
        assert_eq!(a.setup.as_ref().unwrap().field, SetupField::Model);
    }

    #[test]
    fn setup_saves_config_and_masks_key() {
        let mut a = app();
        a.data = temp_data("setup");
        a.config_file = temp_config("setup");
        a.setup = Some(Setup {
            provider: Provider::Gemini,
            model: "gemini-2.5-flash".into(),
            base_url: String::new(),
            api_key: "rahasia-panjang".into(),
            field: SetupField::ApiKey,
            error: None,
        });
        a.setup_save();
        assert!(a.setup.is_none(), "panel tertutup setelah simpan");
        assert_eq!(a.config.provider, Provider::Gemini);
        assert_eq!(a.config.model, "gemini-2.5-flash");
        let saved: Config =
            serde_json::from_str(&std::fs::read_to_string(&a.config_file).unwrap()).unwrap();
        assert_eq!(saved.api_key, "rahasia-panjang");
        let last = &a.messages.last().unwrap().text;
        assert!(last.contains("15 karakter"));
        assert!(!last.contains("rahasia"), "key tidak ditampilkan: {last}");
        let _ = std::fs::remove_dir_all(temp_data("setup"));
    }

    #[test]
    fn setup_rejects_empty_model() {
        let mut a = app();
        a.config_file = temp_config("setup-empty");
        a.setup = Some(Setup {
            provider: Provider::NineRouter,
            model: "  ".into(),
            base_url: String::new(),
            api_key: String::new(),
            field: SetupField::Model,
            error: None,
        });
        a.setup_save();
        let setup = a.setup.as_ref().expect("panel tetap terbuka");
        assert!(setup.error.as_deref().unwrap_or("").contains("model"));
    }

    #[test]
    fn setup_provider_cycles_with_arrow_keys() {
        let mut a = app();
        a.command("/setup");
        assert_eq!(a.setup.as_ref().unwrap().provider, Provider::NineRouter);
        a.setup_key(KeyCode::Right);
        assert_eq!(a.setup.as_ref().unwrap().provider, Provider::Ollama);
        a.setup_key(KeyCode::Left);
        assert_eq!(a.setup.as_ref().unwrap().provider, Provider::NineRouter);
        a.setup_key(KeyCode::Esc);
        assert!(a.setup.is_none());
    }

    #[test]
    fn typing_edits_selected_setup_field() {
        let mut a = app();
        a.command("/api");
        a.setup_key(KeyCode::Char('x'));
        a.setup_key(KeyCode::Char('y'));
        a.setup_key(KeyCode::Backspace);
        assert_eq!(a.setup.as_ref().unwrap().api_key, "x");
    }

    #[test]
    fn tapping_hint_opens_panel_and_tapping_save_writes_config() {
        let area = Rect::new(0, 0, 80, 24);
        let mut a = app();
        a.data = temp_data("tap");
        a.config_file = temp_config("tap");
        let hint = ui::hint_rects(area)
            .into_iter()
            .find(|(_, label)| *label == "/api")
            .expect("tombol /api ada")
            .0;
        a.tap(area, hint.x + 1, hint.y);
        assert_eq!(a.setup.as_ref().unwrap().field, SetupField::ApiKey);
        a.setup_key(KeyCode::Char('k'));
        let save = ui::setup_field_rects(area)
            .into_iter()
            .find(|(_, index)| *index == ui::SETUP_SAVE)
            .expect("tombol simpan ada")
            .0;
        a.tap(area, save.x, save.y);
        assert!(a.setup.is_none());
        assert_eq!(a.config.api_key, "k");
        assert!(a.config_file.exists());
        let _ = std::fs::remove_dir_all(temp_data("tap"));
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

    fn temp_data(tag: &str) -> PathBuf {
        std::env::temp_dir().join(format!("sweeper-tui-{}-{tag}", std::process::id()))
    }

    #[test]
    fn agent_command_switches_active_agent() {
        let mut a = app();
        a.data = temp_data("agent");
        assert_eq!(a.agent.id, "sweeper");
        a.command("/agent writer");
        assert_eq!(a.agent.id, "writer");
        assert_eq!(a.record.agent, "Writer");
        a.command("/agent tidak-ada");
        assert!(a.status.contains("tidak dikenal"));
        assert_eq!(a.agent.id, "writer", "agen tetap saat id salah");
        let _ = std::fs::remove_dir_all(temp_data("agent"));
    }

    #[test]
    fn model_command_replaces_model_for_session() {
        let mut a = app();
        a.data = temp_data("model");
        a.command("/model lain:free");
        assert_eq!(a.config.model, "lain:free");
        assert_eq!(a.record.model, "lain:free");
        let _ = std::fs::remove_dir_all(temp_data("model"));
    }

    #[test]
    fn system_prompt_follows_active_agent() {
        let mut a = app();
        a.data = temp_data("prompt");
        assert!(a.system_prompt().contains("Sweeper"));
        a.command("/agent reviewer");
        let prompt = a.system_prompt();
        assert!(prompt.contains("Reviewer"));
        assert!(prompt.contains("Mode Code"));
        let _ = std::fs::remove_dir_all(temp_data("prompt"));
    }

    #[test]
    fn report_command_writes_markdown_file() {
        let mut a = app();
        a.data = temp_data("report");
        a.push("kamu", "halo");
        a.command("/report");
        let reports = a.data.join("reports");
        let file = std::fs::read_dir(&reports)
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("### kamu"));
        assert!(text.contains("halo"));
        let _ = std::fs::remove_dir_all(temp_data("report"));
    }

    #[test]
    fn finish_skips_session_without_user_message() {
        let mut a = app();
        a.data = temp_data("finish");
        assert_eq!(a.finish().unwrap(), None);
        assert!(!a.data.join("sessions").exists());
    }

    #[test]
    fn finish_saves_session_and_report() {
        let mut a = app();
        a.data = temp_data("finish-full");
        a.push("kamu", "baca a.rs");
        let report = a.finish().unwrap().expect("laporan ditulis");
        assert!(report.exists());
        let sessions: Vec<_> = std::fs::read_dir(a.data.join("sessions"))
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        assert_eq!(sessions.len(), 1);
        let _ = std::fs::remove_dir_all(temp_data("finish-full"));
    }
    #[test]
    fn fetch_models_sets_fetching_state() {
        let mut a = app();
        a.data = temp_data("fetch");
        a.config_file = temp_config("fetch");
        a.fetch_models();
        assert!(a.models_fetching);
        assert!(a.status.contains("mengambil"));
        let _ = std::fs::remove_dir_all(temp_data("fetch"));
    }

    #[test]
    fn poll_models_result_sets_model_and_config() {
        let mut a = app();
        a.data = temp_data("poll-model");
        a.config_file = temp_config("poll-model");
        a.config.model.clear();
        a.models_fetching = true;
        a.handle_ui_msg(UiMsg::Models(Ok(vec!["m1".into(), "m2".into()])));
        assert!(!a.models_fetching);
        assert_eq!(a.config.model, "m1");
        assert_eq!(a.config.models, vec!["m1".to_string(), "m2".to_string()]);
        assert!(a.config_file.exists());
        let _ = std::fs::remove_dir_all(temp_data("poll-model"));
    }

    #[test]
    fn poll_models_error_falls_back_from_ninerouter() {
        let mut a = app();
        a.data = temp_data("poll-fallback");
        a.config_file = temp_config("poll-fallback");
        a.config.provider = Provider::NineRouter;
        a.models_fetching = true;
        a.handle_ui_msg(UiMsg::Models(Err("boom".into())));
        assert_eq!(a.config.provider, Provider::OpenRouter);
        assert!(a.models_fetching);
        let _ = std::fs::remove_dir_all(temp_data("poll-fallback"));
    }

    #[test]
    fn poll_models_error_prompts_for_other_provider() {
        let mut a = app();
        a.data = temp_data("poll-error");
        a.config_file = temp_config("poll-error");
        a.config.provider = Provider::OpenRouter;
        a.models_fetching = true;
        a.handle_ui_msg(UiMsg::Models(Err("boom".into())));
        assert!(!a.models_fetching);
        assert!(a.status.contains("gagal mengambil model"));
        assert!(a.messages.iter().any(|m| m.text.contains("setup")));
        let _ = std::fs::remove_dir_all(temp_data("poll-error"));
    }

}
