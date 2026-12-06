//! Jembatan konfirmasi: loop tool di thread worker bertanya, TUI di thread utama menjawab.
//!
//! Worker mengirim [`Ask`] beserta kanal jawaban; UI menampilkan panel dan mengirim
//! [`Decision`] setelah pengguna menekan tombol.

use crate::diff;
use std::sync::mpsc::{channel, Sender};
use sweeper_core::tools::{Approval, Approver, CommandRequest, Decision, FileChange};

/// Jenis permintaan izin; menentukan bentuk panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AskKind {
    File,
    Command,
}

/// Permintaan izin dengan data yang dimiliki UI (tidak meminjam dari worker).
#[derive(Clone, Debug, PartialEq)]
pub struct Ask {
    pub kind: AskKind,
    /// Path relatif atau folder kerja.
    pub target: String,
    /// Ringkasan satu baris, mis. "ubah berkas" atau perintahnya.
    pub detail: String,
    /// Baris diff untuk perubahan berkas.
    pub diff: Vec<String>,
}

impl Ask {
    pub fn file(change: &FileChange) -> Ask {
        let detail = match &change.before {
            Some(_) => "ubah berkas".to_string(),
            None => "berkas baru".to_string(),
        };
        Ask {
            kind: AskKind::File,
            target: change.path.clone(),
            detail,
            diff: diff::lines(change.before.as_deref().unwrap_or(""), &change.after),
        }
    }

    pub fn command(request: &CommandRequest) -> Ask {
        Ask {
            kind: AskKind::Command,
            target: request.cwd.clone(),
            detail: request.command.clone(),
            diff: vec![],
        }
    }

    pub fn title(&self) -> String {
        match self.kind {
            AskKind::File => format!(" Konfirmasi berkas: {} — {} ", self.target, self.detail),
            AskKind::Command => format!(" Konfirmasi perintah di {} ", self.target),
        }
    }
}

/// Permintaan izin beserta kanal untuk jawabannya.
pub type AskChannel = (Ask, Sender<Decision>);

/// Sisi worker dari jembatan konfirmasi.
pub struct TuiApprover {
    asks: Sender<AskChannel>,
}

impl TuiApprover {
    pub fn new(asks: Sender<AskChannel>) -> Self {
        TuiApprover { asks }
    }
}

impl Approver for TuiApprover {
    async fn approve(&self, request: Approval<'_>) -> Decision {
        let ask = match request {
            Approval::File(change) => Ask::file(change),
            Approval::Command(command) => Ask::command(command),
        };
        let (tx, rx) = channel();
        if self.asks.send((ask, tx)).is_err() {
            // UI sudah tutup: jangan pernah menyetujui tanpa pengguna.
            return Decision::Deny;
        }
        // Worker punya runtime sendiri, jadi menunggu di sini tidak membekukan TUI.
        rx.recv().unwrap_or(Decision::Deny)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;
    use std::thread;
    use sweeper_core::tools::{Approval, Approver};

    #[test]
    fn file_ask_shows_diff_and_target() {
        let change = FileChange {
            path: "src/a.rs".into(),
            before: Some("lama\n".into()),
            after: "baru\n".into(),
        };
        let ask = Ask::file(&change);
        assert_eq!(ask.kind, AskKind::File);
        assert_eq!(ask.target, "src/a.rs");
        assert!(ask.diff.contains(&"-lama".to_string()));
        assert!(ask.diff.contains(&"+baru".to_string()));
        assert!(ask.title().contains("src/a.rs"));
    }

    #[test]
    fn command_ask_carries_command() {
        let ask = Ask::command(&CommandRequest {
            command: "cargo test".into(),
            cwd: "/proyek".into(),
        });
        assert_eq!(ask.detail, "cargo test");
        assert_eq!(ask.target, "/proyek");
    }

    #[test]
    fn worker_waits_for_ui_decision() {
        let (ask_tx, ask_rx) = channel();
        let approver = TuiApprover::new(ask_tx);
        let worker = thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .build()
                .unwrap();
            let change = FileChange {
                path: "a.txt".into(),
                before: None,
                after: "isi\n".into(),
            };
            rt.block_on(approver.approve(Approval::File(&change)))
        });

        let (ask, reply) = ask_rx.recv().unwrap();
        assert_eq!(ask.target, "a.txt");
        reply.send(Decision::AllowSession).unwrap();
        assert_eq!(worker.join().unwrap(), Decision::AllowSession);
    }

    #[test]
    fn missing_ui_denies_instead_of_allowing() {
        let (ask_tx, ask_rx) = channel();
        drop(ask_rx);
        let approver = TuiApprover::new(ask_tx);
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let change = FileChange {
            path: "a.txt".into(),
            before: None,
            after: "x".into(),
        };
        assert_eq!(
            rt.block_on(approver.approve(Approval::File(&change))),
            Decision::Deny
        );
    }
}
