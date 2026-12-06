//! Toolbox Mode Code: menjalankan tool di folder proyek, dengan konfirmasi pengguna
//! untuk setiap perubahan berkas dan setiap perintah shell.
//!
//! Semua path tetap relatif terhadap root proyek; `Workspace` yang menolak path keluar
//! root. Sebelum menulis, isi lama dicadangkan ke `.sweeper/backup/` supaya `/undo`
//! bisa mengembalikannya.

use std::cell::Cell;
use std::time::Duration;

use sweeper_core::ai::{HttpClient, HttpRequest, Method};
use sweeper_core::http::ReqwestClient;
use sweeper_core::tools::{
    Approval, Approver, CommandRequest, Decision, FileChange, ToolCall, ToolOutcome, Toolbox,
};

use crate::backup::Backup;
use crate::workspace::Workspace;

/// Batas keluaran tool yang ditampilkan; loop memotong konteksnya sendiri.
const DISPLAY_CHARS: usize = 12000;
/// Batas waktu bawaan `run_command`.
const DEFAULT_TIMEOUT: u64 = 120;

pub struct LocalToolbox {
    ws: Workspace,
    backup: Backup,
    client: ReqwestClient,
    /// "Setujui semua" hanya berlaku sampai satu permintaan pengguna selesai.
    allow_file: Cell<bool>,
    allow_command: Cell<bool>,
}

impl LocalToolbox {
    pub fn new(ws: Workspace) -> Self {
        let backup = Backup::new(ws.root());
        LocalToolbox {
            ws,
            backup,
            client: ReqwestClient::new(),
            allow_file: Cell::new(false),
            allow_command: Cell::new(false),
        }
    }

    /// Meminta izin bila belum ada "setujui semua" untuk jenis ini.
    async fn confirm<A: Approver>(
        &self,
        approver: &A,
        request: Approval<'_>,
        already_allowed: &Cell<bool>,
    ) -> Result<(), ToolOutcome> {
        if already_allowed.get() {
            return Ok(());
        }
        match approver.approve(request).await {
            Decision::Approve => Ok(()),
            Decision::AllowSession => {
                already_allowed.set(true);
                Ok(())
            }
            Decision::Deny => Err(ToolOutcome::Denied),
        }
    }

    /// Mencadangkan isi lama, lalu menulis isi baru.
    fn commit(&self, rel: &str, before: Option<&str>, after: &str) -> Result<String, String> {
        self.backup.record(rel, before)?;
        self.ws.write(rel, after)?;
        let lines = after.lines().count();
        Ok(format!(
            "{} ditulis ({lines} baris); cadangan di {}",
            rel,
            self.backup.dir().display()
        ))
    }

    async fn apply<A: Approver>(
        &self,
        approver: &A,
        rel: &str,
        before: Option<String>,
        after: String,
    ) -> ToolOutcome {
        if before.as_deref() == Some(after.as_str()) {
            return ToolOutcome::Text(format!("{rel} tidak berubah"));
        }
        let change = FileChange {
            path: rel.to_string(),
            before: before.clone(),
            after: after.clone(),
        };
        if let Err(denied) = self
            .confirm(approver, Approval::File(&change), &self.allow_file)
            .await
        {
            return denied;
        }
        match self.commit(rel, before.as_deref(), &after) {
            Ok(msg) => ToolOutcome::Text(msg),
            Err(e) => ToolOutcome::Error(e),
        }
    }

    async fn run_command<A: Approver>(&self, approver: &A, call: &ToolCall) -> ToolOutcome {
        let Some(command) = call.arg_str("command").filter(|c| !c.trim().is_empty()) else {
            return ToolOutcome::Error("argumen `command` wajib diisi".into());
        };
        let request = CommandRequest {
            command: command.to_string(),
            cwd: self.ws.root().display().to_string(),
        };
        if let Err(denied) = self
            .confirm(approver, Approval::Command(&request), &self.allow_command)
            .await
        {
            return denied;
        }
        let secs = call
            .arg("timeout_sec")
            .and_then(|v| v.as_u64())
            .unwrap_or(DEFAULT_TIMEOUT)
            .clamp(1, 600);
        match self.ws.run(command, Duration::from_secs(secs)) {
            Ok(out) => ToolOutcome::Text(out),
            Err(e) => ToolOutcome::Error(e),
        }
    }

    async fn fetch(&self, call: &ToolCall) -> ToolOutcome {
        let Some(url) = call.arg_str("url").filter(|u| !u.trim().is_empty()) else {
            return ToolOutcome::Error("argumen `url` wajib diisi".into());
        };
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            return ToolOutcome::Error("url harus dimulai dengan http:// atau https://".into());
        }
        let method = match call
            .arg_str("method")
            .unwrap_or("GET")
            .to_ascii_uppercase()
            .as_str()
        {
            "GET" => Method::Get,
            "POST" => Method::Post,
            other => return ToolOutcome::Error(format!("method tidak dikenal: {other}")),
        };
        let body = call.arg_str("body").map(str::to_string);
        let mut headers = vec![];
        if body.is_some() {
            headers.push(("Content-Type".to_string(), "application/json".to_string()));
        }
        let request = HttpRequest {
            method,
            url: url.to_string(),
            headers,
            body,
        };
        match self.client.send(request).await {
            Ok(resp) => {
                let body = sweeper_core::tools::truncate(&resp.body, DISPLAY_CHARS);
                if resp.is_success() {
                    ToolOutcome::Text(format!("HTTP {}\n{body}", resp.status))
                } else {
                    ToolOutcome::Error(format!("HTTP {}\n{body}", resp.status))
                }
            }
            Err(e) => ToolOutcome::Error(format!("permintaan gagal: {e}")),
        }
    }

    async fn zip<A: Approver>(&self, approver: &A, call: &ToolCall) -> ToolOutcome {
        let action = call.arg_str("action").unwrap_or("").to_string();
        let Some(archive) = call.arg_str("archive").filter(|a| !a.trim().is_empty()) else {
            return ToolOutcome::Error("argumen `archive` wajib diisi".into());
        };
        let path = call.arg_str("path").unwrap_or("");
        let cwd = self.ws.root().display().to_string();
        let request = CommandRequest {
            command: format!("zip {action} {archive} {path}").trim().to_string(),
            cwd,
        };
        if !matches!(action.as_str(), "create" | "extract") {
            return ToolOutcome::Error("action harus create atau extract".into());
        }
        if let Err(denied) = self
            .confirm(approver, Approval::Command(&request), &self.allow_command)
            .await
        {
            return denied;
        }
        let result = match action.as_str() {
            "create" => self.ws.zip_create(archive, path),
            _ => self.ws.zip_extract(archive, path),
        };
        match result {
            Ok(msg) => ToolOutcome::Text(msg),
            Err(e) => ToolOutcome::Error(e),
        }
    }
}

impl Toolbox for LocalToolbox {
    async fn call<A: Approver>(&self, call: &ToolCall, approver: &A) -> ToolOutcome {
        match call.name.as_str() {
            "read_file" => {
                let Some(rel) = call.arg_str("path").filter(|p| !p.trim().is_empty()) else {
                    return ToolOutcome::Error("argumen `path` wajib diisi".into());
                };
                let offset = call.arg("offset").and_then(|v| v.as_u64()).unwrap_or(1) as usize;
                let limit = call.arg("limit").and_then(|v| v.as_u64()).unwrap_or(400) as usize;
                match self.ws.read(rel, offset, limit) {
                    Ok(text) => ToolOutcome::Text(text),
                    Err(e) => ToolOutcome::Error(e),
                }
            }
            "write_file" => {
                let Some(rel) = call.arg_str("path").filter(|p| !p.trim().is_empty()) else {
                    return ToolOutcome::Error("argumen `path` wajib diisi".into());
                };
                let Some(content) = call.arg_str("content") else {
                    return ToolOutcome::Error("argumen `content` wajib diisi".into());
                };
                let before = match self.ws.existing(rel) {
                    Ok(b) => b,
                    Err(e) => return ToolOutcome::Error(e),
                };
                self.apply(approver, rel, before, content.to_string()).await
            }
            "edit_file" => {
                let (Some(rel), Some(find), Some(replace)) = (
                    call.arg_str("path").filter(|p| !p.trim().is_empty()),
                    call.arg_str("find"),
                    call.arg_str("replace"),
                ) else {
                    return ToolOutcome::Error(
                        "argumen `path`, `find`, dan `replace` wajib diisi".into(),
                    );
                };
                match self.ws.edit(rel, find, replace) {
                    Ok((before, after)) => self.apply(approver, rel, Some(before), after).await,
                    Err(e) => ToolOutcome::Error(e),
                }
            }
            "list_files" => {
                let rel = call.arg_str("path").unwrap_or("");
                let depth = call.arg("depth").and_then(|v| v.as_u64()).unwrap_or(3) as usize;
                match self.ws.list(rel, depth) {
                    Ok(text) => ToolOutcome::Text(text),
                    Err(e) => ToolOutcome::Error(e),
                }
            }
            "search_text" => {
                let Some(query) = call.arg_str("query").filter(|q| !q.trim().is_empty()) else {
                    return ToolOutcome::Error("argumen `query` wajib diisi".into());
                };
                let rel = call.arg_str("path").unwrap_or("");
                let max = call
                    .arg("max_results")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(50) as usize;
                match self.ws.search(query, rel, max) {
                    Ok(text) => ToolOutcome::Text(text),
                    Err(e) => ToolOutcome::Error(e),
                }
            }
            "fetch_url" => self.fetch(call).await,
            "zip" => self.zip(approver, call).await,
            "run_command" => self.run_command(approver, call).await,
            other => ToolOutcome::Error(format!("tool tidak dikenal: {other}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::path::PathBuf;

    use serde_json::{json, Value};
    use sweeper_core::ai::{AiError, Backend, HttpResponse};
    use sweeper_core::model::Provider;
    use sweeper_core::tool_loop::{Config, Session, Stop, Transcript};
    use sweeper_core::tools::ToolEvent;

    struct FakeAi {
        replies: RefCell<VecDeque<Result<HttpResponse, AiError>>>,
        seen: RefCell<Vec<String>>,
    }

    impl FakeAi {
        fn new(replies: Vec<Result<HttpResponse, AiError>>) -> Self {
            FakeAi {
                replies: RefCell::new(replies.into()),
                seen: RefCell::new(vec![]),
            }
        }
        fn ok(body: &str) -> Result<HttpResponse, AiError> {
            Ok(HttpResponse {
                status: 200,
                body: body.to_string(),
            })
        }
        fn tool(name: &str, args: Value) -> Result<HttpResponse, AiError> {
            let body = json!({"choices":[{"message":{
                "role": "assistant",
                "content": null,
                "tool_calls": [{"id": "c1", "type": "function",
                    "function": {"name": name, "arguments": args.to_string()}}]
            }}]})
            .to_string();
            FakeAi::ok(&body)
        }
    }

    impl HttpClient for FakeAi {
        async fn send(&self, req: HttpRequest) -> Result<HttpResponse, AiError> {
            self.seen.borrow_mut().push(req.body.unwrap_or_default());
            self.replies
                .borrow_mut()
                .pop_front()
                .expect("balasan palsu habis")
        }
    }

    struct Yes;
    impl Approver for Yes {
        async fn approve(&self, _request: Approval<'_>) -> Decision {
            Decision::Approve
        }
    }

    struct No;
    impl Approver for No {
        async fn approve(&self, _request: Approval<'_>) -> Decision {
            Decision::Deny
        }
    }

    /// Setujui yang pertama, lalu "setujui semua" untuk sisanya.
    struct YesOnce {
        seen: RefCell<usize>,
    }
    impl Approver for YesOnce {
        async fn approve(&self, _request: Approval<'_>) -> Decision {
            let mut n = self.seen.borrow_mut();
            *n += 1;
            if *n == 1 {
                Decision::Approve
            } else {
                Decision::AllowSession
            }
        }
    }

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "sweeper-toolbox-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn rt() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
    }

    fn run_flow(
        root: &PathBuf,
        client: &FakeAi,
        approver: &impl Approver,
    ) -> (
        Result<(sweeper_core::tool_loop::Outcome, Transcript), AiError>,
        Vec<ToolEvent>,
    ) {
        let backend = Backend {
            provider: Provider::OpenRouter,
            api_key: "k",
            base_url: "https://t.test/v1",
        };
        let models = vec!["m".to_string()];
        let config = Config::default();
        let toolbox = LocalToolbox::new(Workspace::new(root).unwrap());
        let session = Session {
            client,
            backend: &backend,
            models: &models,
            config: &config,
            system: "SYS",
            toolbox: &toolbox,
            approver,
            failover: None,
        };
        let mut events = vec![];
        let result = rt().block_on(session.run_with(&[], "kerjakan", &mut |e| events.push(e)));
        (result, events)
    }

    #[test]
    fn tool_loop_writes_edits_and_undo_restores() {
        let root = temp("alur");
        std::fs::write(root.join("catatan.txt"), "baris satu\nbaris dua\n").unwrap();
        let client = FakeAi::new(vec![
            FakeAi::tool(
                "write_file",
                json!({"path": "baru.txt", "content": "halo\n"}),
            ),
            FakeAi::tool(
                "edit_file",
                json!({"path": "catatan.txt", "find": "dua", "replace": "tiga"}),
            ),
            FakeAi::ok(r#"{"choices":[{"message":{"role":"assistant","content":"selesai"}}]}"#),
        ]);
        let (res, events) = run_flow(&root, &client, &Yes);
        let (outcome, transcript) = res.unwrap();

        assert_eq!((outcome.calls, outcome.stop), (2, Stop::Final));
        assert_eq!(
            std::fs::read_to_string(root.join("baru.txt")).unwrap(),
            "halo\n"
        );
        assert_eq!(
            std::fs::read_to_string(root.join("catatan.txt")).unwrap(),
            "baris satu\nbaris tiga\n"
        );
        assert_eq!(
            events
                .iter()
                .filter(|e| matches!(e, ToolEvent::Call { .. }))
                .count(),
            2
        );
        assert_eq!(
            transcript.len(),
            6,
            "user, assistant+tool, hasil, assistant+tool, hasil, jawaban"
        );

        // Request terakhir membawa hasil kedua tool dan riwayat percakapan.
        let last: Value = serde_json::from_str(client.seen.borrow().last().unwrap()).unwrap();
        let roles: Vec<&str> = last["messages"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m["role"].as_str().unwrap())
            .collect();
        assert_eq!(
            roles,
            vec!["system", "user", "assistant", "tool", "assistant", "tool"]
        );

        // Dua perubahan, dua cadangan; /undo mengembalikan keduanya.
        let backup = Backup::new(&root);
        let dirs = std::fs::read_dir(backup.dir()).unwrap().count();
        assert_eq!(dirs, 2);
        backup.undo_last(&root).unwrap();
        assert_eq!(
            std::fs::read_to_string(root.join("catatan.txt")).unwrap(),
            "baris satu\nbaris dua\n"
        );
        backup.undo_last(&root).unwrap();
        assert!(
            !root.join("baru.txt").exists(),
            "berkas baru dihapus oleh undo"
        );
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn denied_write_leaves_file_untouched() {
        let root = temp("tolak");
        let client = FakeAi::new(vec![
            FakeAi::tool("write_file", json!({"path": "a.txt", "content": "isi"})),
            FakeAi::ok(r#"{"choices":[{"message":{"role":"assistant","content":"baik"}}]}"#),
        ]);
        let (res, events) = run_flow(&root, &client, &No);
        assert!(res.is_ok());
        assert!(!root.join("a.txt").exists());
        assert!(events.contains(&ToolEvent::Denied {
            name: "write_file".into()
        }));
        assert!(
            !root.join(".sweeper").exists(),
            "tidak ada cadangan untuk perubahan yang ditolak"
        );
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn allow_session_skips_further_questions() {
        let root = temp("semua");
        let client = FakeAi::new(vec![
            FakeAi::tool("write_file", json!({"path": "a.txt", "content": "satu"})),
            FakeAi::tool("write_file", json!({"path": "b.txt", "content": "dua"})),
            FakeAi::tool("write_file", json!({"path": "c.txt", "content": "tiga"})),
            FakeAi::ok(r#"{"choices":[{"message":{"role":"assistant","content":"ok"}}]}"#),
        ]);
        let approver = YesOnce {
            seen: RefCell::new(0),
        };
        let (res, _) = run_flow(&root, &client, &approver);
        assert_eq!(res.unwrap().0.calls, 3);
        assert_eq!(*approver.seen.borrow(), 2, "pertanyaan ketiga dilewati");
        assert_eq!(std::fs::read_to_string(root.join("c.txt")).unwrap(), "tiga");
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn write_without_confirmation_is_not_reachable_via_unknown_tool() {
        let root = temp("asing");
        let client = FakeAi::new(vec![
            FakeAi::tool("hapus_disk", json!({})),
            FakeAi::ok(r#"{"choices":[{"message":{"role":"assistant","content":"ok"}}]}"#),
        ]);
        let (res, events) = run_flow(&root, &client, &Yes);
        assert!(res.is_ok());
        assert!(events.iter().any(|e| matches!(
            e,
            ToolEvent::Result { is_error: true, output, .. } if output.contains("tidak dikenal")
        )));
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn read_file_rejects_escape_attempts() {
        let root = temp("keluar");
        let client = FakeAi::new(vec![
            FakeAi::tool("read_file", json!({"path": "../../etc/passwd"})),
            FakeAi::ok(r#"{"choices":[{"message":{"role":"assistant","content":"ok"}}]}"#),
        ]);
        let (res, events) = run_flow(&root, &client, &Yes);
        assert!(res.is_ok());
        assert!(events.iter().any(|e| matches!(
            e,
            ToolEvent::Result { is_error: true, output, .. } if output.contains("keluar dari root")
        )));
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn command_runs_and_second_message_keeps_history() {
        let root = temp("perintah");
        std::fs::write(root.join("data.txt"), "isi data\n").unwrap();
        let client = FakeAi::new(vec![
            FakeAi::tool("run_command", json!({"command": "cat data.txt"})),
            FakeAi::ok(r#"{"choices":[{"message":{"role":"assistant","content":"isinya data"}}]}"#),
            FakeAi::ok(r#"{"choices":[{"message":{"role":"assistant","content":"masih ingat"}}]}"#),
        ]);
        let backend = Backend {
            provider: Provider::OpenRouter,
            api_key: "k",
            base_url: "https://t.test/v1",
        };
        let models = vec!["m".to_string()];
        let config = Config::default();
        let toolbox = LocalToolbox::new(Workspace::new(&root).unwrap());
        let approver = Yes;
        let session = Session {
            client: &client,
            backend: &backend,
            models: &models,
            config: &config,
            system: "SYS",
            toolbox: &toolbox,
            approver: &approver,
            failover: None,
        };
        let runtime = rt();
        let (_, history) = runtime
            .block_on(session.run_with(&[], "lihat data", &mut |_| {}))
            .unwrap();
        let (second, _) = runtime
            .block_on(session.run_with(history.turns(), "tadi isinya apa?", &mut |_| {}))
            .unwrap();
        assert_eq!(second.text, "masih ingat");
        let last: Value = serde_json::from_str(client.seen.borrow().last().unwrap()).unwrap();
        let texts: Vec<&str> = last["messages"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|m| m["content"].as_str())
            .collect();
        assert!(texts.iter().any(|t| t.contains("isi data")));
        assert!(texts
            .iter()
            .any(|t| *t == "tidak ada perubahan" || t.contains("isinya data")));
        std::fs::remove_dir_all(&root).ok();
    }
}
