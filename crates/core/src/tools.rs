//! Tool mode Code: jenis data murni, spesifikasi yang dikirim ke model, dan
//! kontrak yang dipenuhi oleh UI (`Toolbox` menjalankan tool, `Approver` meminta izin).
//! Modul ini tidak menyentuh berkas atau jaringan supaya bisa dipakai di web (WASM).

use serde_json::{json, Value};

/// Satu tool yang ditawarkan ke model.
#[derive(Clone, Debug, PartialEq)]
pub struct ToolSpec {
    pub name: String,
    pub description: String,
    /// Skema JSON parameter (dipakai Gemini `parameters` dan OpenAI `parameters`).
    pub parameters: Value,
}

fn spec(name: &str, description: &str, parameters: Value) -> ToolSpec {
    ToolSpec { name: name.to_string(), description: description.to_string(), parameters }
}

fn obj(props: Value, required: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": required })
}

/// Delapan tool yang dipakai mode Code. Urutannya tetap agar prompt fallback stabil.
pub fn specs() -> Vec<ToolSpec> {
    vec![
        spec(
            "read_file",
            "Baca isi berkas teks di dalam folder proyek. Gunakan offset dan limit untuk berkas besar.",
            obj(
                json!({
                    "path": { "type": "string", "description": "Path relatif terhadap root proyek" },
                    "offset": { "type": "integer", "description": "Baris pertama (1-based), bawaan 1" },
                    "limit": { "type": "integer", "description": "Jumlah baris, bawaan 400" }
                }),
                &["path"],
            ),
        ),
        spec(
            "write_file",
            "Tulis berkas baru atau timpa seluruh isi berkas. Pengguna melihat diff dan harus menyetujui.",
            obj(
                json!({
                    "path": { "type": "string", "description": "Path relatif terhadap root proyek" },
                    "content": { "type": "string", "description": "Isi lengkap berkas" }
                }),
                &["path", "content"],
            ),
        ),
        spec(
            "edit_file",
            "Ganti satu potongan teks yang unik di dalam berkas. Gagal bila potongan tidak ditemukan atau tidak unik.",
            obj(
                json!({
                    "path": { "type": "string" },
                    "find": { "type": "string", "description": "Potongan lama, harus muncul tepat satu kali" },
                    "replace": { "type": "string", "description": "Potongan baru" }
                }),
                &["path", "find", "replace"],
            ),
        ),
        spec(
            "list_files",
            "Daftar berkas dan folder di dalam proyek, mengikuti .gitignore.",
            obj(
                json!({
                    "path": { "type": "string", "description": "Folder awal, bawaan root proyek" },
                    "depth": { "type": "integer", "description": "Kedalaman maksimum, bawaan 3" }
                }),
                &[],
            ),
        ),
        spec(
            "search_text",
            "Cari teks atau pola di berkas proyek. Mengembalikan path dan nomor baris.",
            obj(
                json!({
                    "query": { "type": "string", "description": "Teks atau pola yang dicari" },
                    "path": { "type": "string", "description": "Folder awal, bawaan root proyek" },
                    "max_results": { "type": "integer", "description": "Batas hasil, bawaan 50" }
                }),
                &["query"],
            ),
        ),
        spec(
            "fetch_url",
            "Ambil isi sebuah URL (GET atau POST). Tidak butuh konfirmasi; hasilnya masuk konteks.",
            obj(
                json!({
                    "url": { "type": "string" },
                    "method": { "type": "string", "enum": ["GET", "POST"], "description": "Bawaan GET" },
                    "body": { "type": "string", "description": "Isi untuk POST" }
                }),
                &["url"],
            ),
        ),
        spec(
            "zip",
            "Buat arsip ZIP dari folder proyek, atau ekstrak arsip ke dalam root proyek.",
            obj(
                json!({
                    "action": { "type": "string", "enum": ["create", "extract"] },
                    "archive": { "type": "string", "description": "Path arsip di dalam root" },
                    "path": { "type": "string", "description": "Folder yang diarsipkan atau tujuan ekstrak" }
                }),
                &["action", "archive"],
            ),
        ),
        spec(
            "run_command",
            "Jalankan perintah shell di root proyek. Pengguna harus menyetujui setiap perintah.",
            obj(
                json!({
                    "command": { "type": "string" },
                    "timeout_sec": { "type": "integer", "description": "Batas waktu, bawaan 120" }
                }),
                &["command"],
            ),
        ),
    ]
}

/// Satu permintaan tool dari model.
#[derive(Clone, Debug, PartialEq)]
pub struct ToolCall {
    /// ID untuk memasangkan hasil; diisi loop bila provider tidak memberi.
    pub id: String,
    pub name: String,
    /// Objek argumen; `Null` bila provider mengirim bentuk lain.
    pub arguments: Value,
    /// Diisi bila argumen tidak bisa dibaca sebagai objek JSON.
    pub arg_error: Option<String>,
}

impl ToolCall {
    pub fn new(name: &str, arguments: Value) -> Self {
        ToolCall { id: String::new(), name: name.to_string(), arguments, arg_error: None }
    }

    pub fn arg(&self, key: &str) -> Option<&Value> {
        self.arguments.get(key)
    }

    pub fn arg_str(&self, key: &str) -> Option<&str> {
        self.arg(key).and_then(Value::as_str)
    }

    /// Satu baris ringkas untuk log: nama argumen penting, bukan seluruh isi berkas.
    pub fn display_args(&self) -> String {
        if !self.arguments.is_object() {
            return String::new();
        }
        let mut parts: Vec<String> = vec![];
        for key in ["path", "query", "url", "action", "command", "find"] {
            if let Some(v) = self.arg_str(key) {
                parts.push(format!("{key}: {}", one_line(v, 80)));
            }
        }
        if let Some(n) = self.arg("content").and_then(Value::as_str) {
            parts.push(format!("content: {} karakter", n.chars().count()));
        }
        if let Some(n) = self.arg("replace").and_then(Value::as_str) {
            parts.push(format!("replace: {} karakter", n.chars().count()));
        }
        parts.join(", ")
    }
}

fn one_line(s: &str, max: usize) -> String {
    let line = s.lines().next().unwrap_or("").trim();
    truncate(line, max)
}

/// Hasil satu panggilan tool.
#[derive(Clone, Debug, PartialEq)]
pub enum ToolOutcome {
    Text(String),
    /// Pengguna menolak; loop melaporkannya ke model dan melanjutkan.
    Denied,
    Error(String),
}

/// Perubahan berkas yang perlu disetujui pengguna.
#[derive(Clone, Debug, PartialEq)]
pub struct FileChange {
    pub path: String,
    /// `None` bila berkas baru.
    pub before: Option<String>,
    pub after: String,
}

/// Perintah shell yang perlu disetujui pengguna.
#[derive(Clone, Debug, PartialEq)]
pub struct CommandRequest {
    pub command: String,
    pub cwd: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    Approve,
    Deny,
    /// Setujui semua permintaan sejenis sampai sesi berakhir.
    AllowSession,
}

/// Permintaan izin; UI menampilkan isinya lalu menjawab dengan [`Decision`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Approval<'a> {
    File(&'a FileChange),
    Command(&'a CommandRequest),
}

/// Peminta izin (implementasi di TUI).
#[allow(async_fn_in_trait)]
pub trait Approver {
    async fn approve(&self, request: Approval<'_>) -> Decision;
}

/// Pelaksana tool (implementasi di TUI, berbasis folder proyek).
#[allow(async_fn_in_trait)]
pub trait Toolbox {
    async fn call<A: Approver>(&self, call: &ToolCall, approver: &A) -> ToolOutcome;
}

/// Kejadian selama loop, untuk ditampilkan UI.
#[derive(Clone, Debug, PartialEq)]
pub enum ToolEvent {
    /// Teks agen yang bukan jawaban akhir (mis. rencana singkat).
    Assistant(String),
    Call { name: String, arguments: String },
    Result { name: String, output: String, is_error: bool },
    Denied { name: String },
    /// Batas panggilan tool tercapai; loop berhenti dan menunggu arahan.
    Limit { max: usize },
}

/// Potong teks panjang dengan penanda, menghitung karakter (bukan byte).
pub fn truncate(text: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let mut out: String = text.chars().take(max_chars).collect();
    if text.chars().count() > max_chars {
        out.push_str("\n… (dipotong)");
    }
    out
}

/// Instruksi protokol JSON untuk model yang tidak mendukung tool calling bawaan.
pub fn json_protocol_prompt(specs: &[ToolSpec]) -> String {
    let mut out = String::from(
        "Kamu TIDAK punya tool bawaan. Untuk memakai tool, balas HANYA satu objek JSON:\n\
         {\"tool\": \"<nama tool>\", \"arguments\": { ...perintah... }}\n\
         Bila sudah selesai, balas HANYA: {\"final\": \"<jawaban untuk pengguna>\"}\n\
         Jangan membungkus JSON dengan teks lain. Tool yang tersedia:\n",
    );
    for s in specs {
        out.push_str(&format!("- {}: {} Parameter: {}\n", s.name, s.description, s.parameters));
    }
    out
}

/// Membaca balasan teks sebagai panggilan tool JSON (protokol fallback).
/// Mengembalikan `None` bila bukan panggilan tool yang dikenal.
pub fn parse_json_call(text: &str, known: &[&str]) -> Option<ToolCall> {
    let raw = text.trim();
    let raw = raw.strip_prefix("```json").or_else(|| raw.strip_prefix("```")).unwrap_or(raw);
    let raw = raw.trim_end().strip_suffix("```").unwrap_or(raw);
    let (start, end) = (raw.find('{')?, raw.rfind('}')?);
    if end <= start {
        return None;
    }
    let v: Value = serde_json::from_str(&raw[start..=end]).ok()?;
    let name = v.get("tool").and_then(Value::as_str)?.trim().to_string();
    if !known.contains(&name.as_str()) {
        return None;
    }
    let raw_args = v
        .get("arguments")
        .or_else(|| v.get("args"))
        .or_else(|| v.get("input"))
        .cloned()
        .unwrap_or_else(|| json!({}));
    let (arguments, arg_error) = match raw_args {
        Value::Null => (json!({}), None),
        Value::String(s) => match serde_json::from_str::<Value>(&s) {
            Ok(o) if o.is_object() => (o, None),
            Ok(_) => (json!({}), Some("argumen bukan objek JSON".to_string())),
            Err(e) => (json!({}), Some(format!("argumen tidak terbaca: {e}"))),
        },
        o if o.is_object() => (o, None),
        _ => (json!({}), Some("argumen bukan objek JSON".to_string())),
    };
    Some(ToolCall { id: String::new(), name, arguments, arg_error })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names() -> Vec<String> {
        specs().into_iter().map(|s| s.name).collect()
    }

    #[test]
    fn eight_tools_with_unique_names() {
        let names = names();
        assert_eq!(
            names,
            vec![
                "read_file",
                "write_file",
                "edit_file",
                "list_files",
                "search_text",
                "fetch_url",
                "zip",
                "run_command",
            ]
        );
    }

    #[test]
    fn every_spec_has_object_schema_and_description() {
        for s in specs() {
            assert!(!s.description.is_empty(), "{} tanpa deskripsi", s.name);
            assert_eq!(s.parameters["type"], "object", "{} bukan objek", s.name);
            assert!(s.parameters["properties"].is_object(), "{} tanpa properties", s.name);
            for req in s.parameters["required"].as_array().cloned().unwrap_or_default() {
                let key = req.as_str().unwrap();
                assert!(s.parameters["properties"].get(key).is_some(), "{}: wajib {key} tanpa skema", s.name);
            }
        }
    }

    #[test]
    fn truncate_counts_chars_and_marks_cut() {
        assert_eq!(truncate("abcdef", 3), "abc\n… (dipotong)");
        assert_eq!(truncate("abc", 3), "abc");
        assert_eq!(truncate("abc", 0), "");
        assert_eq!(truncate("üüü", 2), "üü\n… (dipotong)");
    }

    #[test]
    fn display_args_is_short_and_single_line() {
        let c = ToolCall::new(
            "write_file",
            json!({ "path": "src/a.rs", "content": "x".repeat(5000) }),
        );
        let d = c.display_args();
        assert!(d.contains("path: src/a.rs"));
        assert!(d.contains("content: 5000 karakter"));
        assert!(!d.contains("xxxx"));
        let long = ToolCall::new("read_file", json!({ "path": format!("{}/{}", "a".repeat(90), "b") }));
        assert!(long.display_args().chars().count() < 120);
    }

    #[test]
    fn fallback_parses_plain_and_fenced_json() {
        let known = ["read_file", "run_command"];
        let plain = r#"{"tool":"read_file","arguments":{"path":"a.rs"}}"#;
        let c = parse_json_call(plain, &known).unwrap();
        assert_eq!((c.name.as_str(), c.arg_str("path")), ("read_file", Some("a.rs")));
        assert_eq!(c.arg_error, None);

        let fenced = "```json\n{\"tool\": \"run_command\", \"args\": {\"command\": \"ls\"}}\n```";
        let c = parse_json_call(fenced, &known).unwrap();
        assert_eq!(c.arg_str("command"), Some("ls"));

        let string_args = r#"{"tool":"read_file","arguments":"{\"path\":\"b\"}"}"#;
        assert_eq!(parse_json_call(string_args, &known).unwrap().arg_str("path"), Some("b"));
    }

    #[test]
    fn fallback_ignores_final_unknown_and_garbage() {
        let known = ["read_file"];
        assert_eq!(parse_json_call(r#"{"final":"selesai"}"#, &known), None);
        assert_eq!(parse_json_call(r#"{"tool":"hapus_disk","arguments":{}}"#, &known), None);
        assert_eq!(parse_json_call("jawaban biasa", &known), None);
        assert_eq!(parse_json_call("{\"tool\":", &known), None);
        // argumen rusak tetap dianggap panggilan agar model mendapat umpan balik.
        let bad = parse_json_call(r#"{"tool":"read_file","arguments":"{bukan}"}"#, &known).unwrap();
        assert!(bad.arg_error.is_some());
        assert_eq!(bad.arguments, json!({}));
    }

    #[test]
    fn json_protocol_prompt_lists_all_tools() {
        let p = json_protocol_prompt(&specs());
        for name in names() {
            assert!(p.contains(&name), "prompt tanpa {name}");
        }
        assert!(p.contains("\"final\"") && p.contains("\"tool\""));
    }
}
