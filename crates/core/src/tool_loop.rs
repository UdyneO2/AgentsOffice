//! Loop agen + tool: kirim percakapan ke model, jalankan tool yang diminta, umpan balik
//! hasilnya, sampai model menjawab tanpa tool atau batas panggilan tercapai.
//!
//! Dua jalur didukung: tool calling bawaan provider (`native_tools`) dan protokol JSON
//! sederhana untuk model yang tidak mendukung tool (`json_protocol_prompt` di system).

use crate::ai::{self, AiError, AssistantReply, Backend, ChatTurn, HttpClient};
use crate::failover::Failover;
use crate::tools::{self, Approver, ToolEvent, ToolOutcome, ToolSpec, Toolbox};

/// Pengaturan loop.
#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    /// Batas panggilan tool per permintaan; setelah tercapai loop berhenti.
    pub max_calls: usize,
    /// Batas karakter keluaran tool yang dimasukkan ke konteks.
    pub max_output_chars: usize,
    /// Kirim deklarasi tool ke provider; `false` memakai protokol JSON.
    pub native_tools: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config { max_calls: 25, max_output_chars: 8000, native_tools: true }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    /// Model menjawab tanpa memanggil tool lagi.
    Final,
    /// Batas panggilan tool tercapai; perlu arahan pengguna.
    Limit,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    pub text: String,
    pub calls: usize,
    pub stop: Stop,
}

/// Riwayat percakapan satu sesi, dibawa antar permintaan pengguna.
///
/// Isinya giliran pengguna, jawaban model, dan hasil tool persis seperti yang dikirim
/// ke provider, jadi pesan kedua bisa merujuk pesan pertama.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Transcript {
    turns: Vec<ChatTurn>,
}

impl Transcript {
    pub fn new() -> Self {
        Transcript::default()
    }

    pub fn turns(&self) -> &[ChatTurn] {
        &self.turns
    }

    pub fn into_turns(self) -> Vec<ChatTurn> {
        self.turns
    }

    pub fn is_empty(&self) -> bool {
        self.turns.is_empty()
    }

    pub fn len(&self) -> usize {
        self.turns.len()
    }

    pub fn clear(&mut self) {
        self.turns.clear();
    }
}

/// Konteks satu sesi mode Code: agen, model, tool, dan peminta izin.
pub struct Session<'a, C, T, A> {
    pub client: &'a C,
    pub backend: &'a Backend<'a>,
    pub models: &'a [String],
    pub config: &'a Config,
    pub system: &'a str,
    pub toolbox: &'a T,
    pub approver: &'a A,
    /// Bila diisi, kegagalan/kuota habis pindah otomatis lintas provider.
    pub failover: Option<&'a Failover<'a>>,
}

async fn ask<C: HttpClient>(
    client: &C,
    backend: &Backend<'_>,
    models: &[String],
    failover: Option<&Failover<'_>>,
    index: &mut usize,
    system: &str,
    turns: &[ChatTurn],
    tools: &[ToolSpec],
) -> Result<AssistantReply, AiError> {
    if let Some(fo) = failover {
        let primary = models.get(*index).map(|m| (backend.provider, m.clone()));
        return fo.chat_tools(client, primary, system, turns, tools).await.map(|(_, r)| r);
    }
    let mut last = None;
    for (i, model) in models.iter().enumerate().skip(*index) {
        match ai::chat_tools(client, backend, model, system, turns, tools).await {
            Ok(reply) => {
                *index = i;
                return Ok(reply);
            }
            Err(e) if e.should_try_next() => {
                if matches!(e, AiError::Http { code: 429, .. }) {
                    ai::backoff_sleep(i);
                }
                last = Some(e);
            }
            Err(e) => return Err(e),
        }
    }
    Err(last.unwrap_or(AiError::NoModel))
}

fn tool_output(outcome: ToolOutcome) -> (String, bool) {
    match outcome {
        ToolOutcome::Text(t) => (t, false),
        ToolOutcome::Error(e) => (format!("Error: {e}"), true),
        ToolOutcome::Denied => (
            "Ditolak pengguna. Jangan ulangi panggilan ini; minta arahan.".to_string(),
            true,
        ),
    }
}

impl<C, T, A> Session<'_, C, T, A>
where
    C: HttpClient,
    T: Toolbox,
    A: Approver,
{
    /// Menjalankan satu permintaan pengguna tanpa riwayat sebelumnya.
    ///
    /// Untuk percakapan berlanjut, pakai [`Session::run_with`] dan umpan balik
    /// [`Transcript`] yang dikembalikannya.
    pub async fn run(
        &self,
        prompt: &str,
        emit: &mut impl FnMut(ToolEvent),
    ) -> Result<Outcome, AiError> {
        let (outcome, _) = self.run_with(&[], prompt, emit).await?;
        Ok(outcome)
    }

    /// Menjalankan satu permintaan pengguna dengan riwayat sebelumnya.
    ///
    /// `history` adalah [`Transcript::turns`] dari permintaan sebelumnya (kosong untuk
    /// pesan pertama). Kembaliannya berisi transkrip terbaru yang bisa dipakai lagi
    /// untuk pesan berikutnya. Kejadian dikirim lewat `emit` (dipanggil sebelum await
    /// berikutnya, jadi UI bisa langsung menampilkannya).
    pub async fn run_with(
        &self,
        history: &[ChatTurn],
        prompt: &str,
        emit: &mut impl FnMut(ToolEvent),
    ) -> Result<(Outcome, Transcript), AiError> {
        let (outcome, turns) = self.turn(history, prompt, emit).await?;
        Ok((outcome, Transcript { turns }))
    }

    async fn turn(
        &self,
        history: &[ChatTurn],
        prompt: &str,
        emit: &mut impl FnMut(ToolEvent),
    ) -> Result<(Outcome, Vec<ChatTurn>), AiError> {
        let cfg = self.config;
        let all_specs = tools::specs();
        let known: Vec<&str> = all_specs.iter().map(|s| s.name.as_str()).collect();
        let (system, offered): (String, Vec<ToolSpec>) = if cfg.native_tools {
            (self.system.to_string(), all_specs.clone())
        } else {
            (
                format!("{}\n\n{}", self.system, tools::json_protocol_prompt(&all_specs)),
                vec![],
            )
        };

        let mut turns: Vec<ChatTurn> = history.to_vec();
        turns.push(ChatTurn::User(prompt.to_string()));
        let mut total = 0usize;
        let mut index = 0usize;

        loop {
            let reply =
                ask(self.client, self.backend, self.models, self.failover, &mut index, &system, &turns, &offered)
                    .await?;
            let text = reply.text;
            let mut calls = reply.calls;
            let mut from_json = false;

            if calls.is_empty() {
                match tools::parse_json_call(&text, &known) {
                    Some(call) => {
                        calls = vec![call];
                        from_json = true;
                    }
                    None => {
                        if !text.trim().is_empty() {
                            emit(ToolEvent::Assistant(text.clone()));
                        }
                        let outcome = Outcome { text, calls: total, stop: Stop::Final };
                        // Jawaban akhir ikut transkrip supaya pesan berikutnya punya konteks.
                        if !outcome.text.trim().is_empty() {
                            turns.push(ChatTurn::Assistant {
                                text: outcome.text.clone(),
                                calls: vec![],
                            });
                        }
                        return Ok((outcome, turns));
                    }
                }
            }
            if !from_json && !text.trim().is_empty() {
                emit(ToolEvent::Assistant(text.clone()));
            }
            turns.push(if cfg.native_tools {
                ChatTurn::Assistant { text: text.clone(), calls: calls.clone() }
            } else {
                // Model fallback melihat percakapannya sebagai teks, termasuk JSON-nya sendiri.
                ChatTurn::Assistant { text: text.clone(), calls: vec![] }
            });

            for mut call in calls {
                if total >= cfg.max_calls {
                    emit(ToolEvent::Limit { max: cfg.max_calls });
                    let outcome =
                        Outcome { text: text.clone(), calls: total, stop: Stop::Limit };
                    return Ok((outcome, turns));
                }
                total += 1;
                if call.id.is_empty() {
                    call.id = format!("call-{total}");
                }
                emit(ToolEvent::Call { name: call.name.clone(), arguments: call.display_args() });

                let (output, is_error) = match call.arg_error.clone() {
                    Some(e) => (format!("Argumen tidak terbaca: {e}"), true),
                    None => {
                        let outcome = self.toolbox.call(&call, self.approver).await;
                        if outcome == ToolOutcome::Denied {
                            emit(ToolEvent::Denied { name: call.name.clone() });
                        }
                        tool_output(outcome)
                    }
                };
                let output = tools::truncate(&output, cfg.max_output_chars);
                emit(ToolEvent::Result {
                    name: call.name.clone(),
                    output: output.clone(),
                    is_error,
                });

                turns.push(if cfg.native_tools {
                    ChatTurn::Tool { call_id: call.id.clone(), name: call.name.clone(), output }
                } else {
                    ChatTurn::User(format!("Hasil {}: {}", call.name, output))
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::testing::MockClient;
    use crate::model::Provider;
    use crate::tools::{Approval, Decision, ToolCall};
    use futures::executor::block_on;
    use serde_json::{json, Value};
    use std::cell::RefCell;

    fn backend() -> Backend<'static> {
        Backend { provider: Provider::OpenRouter, api_key: "k", base_url: "https://t.test/v1" }
    }

    fn text_reply(text: &str) -> Result<crate::ai::HttpResponse, AiError> {
        let body = json!({"choices":[{"message":{"role":"assistant","content": text}}]}).to_string();
        MockClient::ok(&body)
    }

    fn tool_reply(name: &str, args: Value) -> Result<crate::ai::HttpResponse, AiError> {
        let body = json!({"choices":[{"message":{
            "role": "assistant",
            "content": null,
            "tool_calls": [{"id": "c1", "type": "function",
                "function": {"name": name, "arguments": args.to_string()}}]
        }}]})
        .to_string();
        MockClient::ok(&body)
    }

    #[derive(Default)]
    struct Desk {
        seen: RefCell<Vec<String>>,
        deny: bool,
    }

    impl Toolbox for Desk {
        async fn call<A: Approver>(&self, call: &ToolCall, _approver: &A) -> ToolOutcome {
            self.seen.borrow_mut().push(call.name.clone());
            if self.deny {
                return ToolOutcome::Denied;
            }
            match call.name.as_str() {
                "read_file" => ToolOutcome::Text(format!("isi {}", call.arg_str("path").unwrap_or(""))),
                "run_command" => ToolOutcome::Error("perintah gagal".into()),
                other => ToolOutcome::Error(format!("tool {other} belum didukung")),
            }
        }
    }

    struct Yes;
    impl Approver for Yes {
        async fn approve(&self, _request: Approval<'_>) -> Decision {
            Decision::Approve
        }
    }

    fn go(
        client: &MockClient,
        desk: &Desk,
        cfg: &Config,
        prompt: &str,
    ) -> (Result<Outcome, AiError>, Vec<ToolEvent>) {
        let models = vec!["m".to_string()];
        let b = backend();
        let yes = Yes;
        let session = Session {
            client,
            backend: &b,
            models: &models,
            config: cfg,
            system: "SYS",
            toolbox: desk,
            approver: &yes,
            failover: None,
        };
        let mut events = vec![];
        let res = block_on(session.run(prompt, &mut |e| events.push(e)));
        (res, events)
    }

    fn go_with<C: HttpClient, T: Toolbox>(
        client: &C,
        models: &[String],
        cfg: &Config,
        toolbox: &T,
    ) -> Result<Outcome, AiError> {
        let b = backend();
        let yes = Yes;
        let session = Session {
            client,
            backend: &b,
            models,
            config: cfg,
            system: "SYS",
            toolbox,
            approver: &yes,
            failover: None,
        };
        block_on(session.run("halo", &mut |_| {}))
    }

    #[test]
    fn native_flow_calls_tool_then_answers() {
        let c = MockClient::new(vec![
            tool_reply("read_file", json!({"path": "a.rs"})),
            text_reply("selesai"),
        ]);
        let desk = Desk::default();
        let (res, ev) = go(&c, &desk, &Config::default(), "baca a.rs");
        assert_eq!(res.unwrap(), Outcome { text: "selesai".into(), calls: 1, stop: Stop::Final });
        assert_eq!(
            ev,
            vec![
                ToolEvent::Call { name: "read_file".into(), arguments: "path: a.rs".into() },
                ToolEvent::Result {
                    name: "read_file".into(),
                    output: "isi a.rs".into(),
                    is_error: false
                },
                ToolEvent::Assistant("selesai".into()),
            ]
        );
        // Request kedua membawa hasil tool dengan pasangan ID yang benar.
        let second: Value = serde_json::from_str(c.seen.borrow()[1].body.as_ref().unwrap()).unwrap();
        assert_eq!(second["messages"][2]["role"], "assistant");
        assert_eq!(second["messages"][2]["tool_calls"][0]["id"], "c1");
        assert_eq!(second["messages"][3]["role"], "tool");
        assert_eq!(second["messages"][3]["tool_call_id"], "c1");
        assert_eq!(second["messages"][3]["content"], "isi a.rs");
        assert!(second["tools"].as_array().is_some_and(|t| t.len() == 8));
    }

    #[test]
    fn denied_call_is_reported_to_model() {
        let c = MockClient::new(vec![
            tool_reply("run_command", json!({"command": "rm -rf /"})),
            text_reply("baik, saya berhenti"),
        ]);
        let desk = Desk { seen: RefCell::new(vec![]), deny: true };
        let (res, ev) = go(&c, &desk, &Config::default(), "hapus");
        assert_eq!(res.unwrap().stop, Stop::Final);
        assert!(ev.contains(&ToolEvent::Denied { name: "run_command".into() }));
        let body = c.seen.borrow()[1].body.clone().unwrap();
        assert!(body.contains("Ditolak pengguna"));
    }

    #[test]
    fn limit_stops_before_extra_calls() {
        let c = MockClient::new(vec![
            tool_reply("read_file", json!({"path": "a"})),
            tool_reply("read_file", json!({"path": "b"})),
            tool_reply("read_file", json!({"path": "c"})),
        ]);
        let desk = Desk::default();
        let cfg = Config { max_calls: 2, ..Default::default() };
        let (res, ev) = go(&c, &desk, &cfg, "baca semua");
        let out = res.unwrap();
        assert_eq!((out.calls, out.stop), (2, Stop::Limit));
        assert_eq!(desk.seen.borrow().len(), 2, "hanya dua tool yang dijalankan");
        assert_eq!(c.seen.borrow().len(), 3, "satu request terakhir tidak memicu tool baru");
        assert_eq!(ev.last(), Some(&ToolEvent::Limit { max: 2 }));
    }

    #[test]
    fn json_protocol_round_trip_without_native_tools() {
        let call = "```json\n{\"tool\":\"read_file\",\"arguments\":{\"path\":\"a.rs\"}}\n```";
        let c = MockClient::new(vec![text_reply(call), text_reply("selesai")]);
        let desk = Desk::default();
        let cfg = Config { native_tools: false, ..Default::default() };
        let (res, ev) = go(&c, &desk, &cfg, "baca");
        assert_eq!(res.unwrap(), Outcome { text: "selesai".into(), calls: 1, stop: Stop::Final });
        assert_eq!(
            ev[0],
            ToolEvent::Call { name: "read_file".into(), arguments: "path: a.rs".into() }
        );
        let first: Value = serde_json::from_str(c.seen.borrow()[0].body.as_ref().unwrap()).unwrap();
        assert!(first.get("tools").is_none(), "mode fallback tidak mengirim deklarasi tool");
        assert!(first["messages"][0]["content"]
            .as_str()
            .unwrap()
            .contains("TIDAK punya tool bawaan"));
        let second: Value = serde_json::from_str(c.seen.borrow()[1].body.as_ref().unwrap()).unwrap();
        let contents: Vec<&str> = second["messages"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|m| m["content"].as_str())
            .collect();
        assert!(contents.iter().any(|t| t.contains("Hasil read_file: isi a.rs")));
    }

    #[test]
    fn broken_arguments_skip_the_tool_and_inform_model() {
        let call = "{\"tool\":\"read_file\",\"arguments\":\"{rusak\"}";
        let c = MockClient::new(vec![text_reply(call), text_reply("selesai")]);
        let desk = Desk::default();
        let cfg = Config { native_tools: false, ..Default::default() };
        let (res, ev) = go(&c, &desk, &cfg, "baca");
        assert!(res.is_ok());
        assert!(desk.seen.borrow().is_empty(), "tool tidak boleh dijalankan");
        assert!(
            matches!(&ev[1], ToolEvent::Result { is_error: true, output, .. } if output.contains("Argumen"))
        );
    }

    #[test]
    fn tool_error_is_fed_back() {
        let c = MockClient::new(vec![
            tool_reply("run_command", json!({"command": "cargo test"})),
            text_reply("gagal, saya perbaiki"),
        ]);
        let desk = Desk::default();
        let (res, ev) = go(&c, &desk, &Config::default(), "uji");
        assert_eq!(res.unwrap().calls, 1);
        assert!(
            matches!(&ev[1], ToolEvent::Result { is_error: true, output, .. } if output.starts_with("Error:"))
        );
    }

    #[test]
    fn unknown_tool_from_json_is_not_executed() {
        let call = r#"{"tool":"format_disk","arguments":{}}"#;
        let c = MockClient::new(vec![text_reply(call)]);
        let desk = Desk::default();
        let cfg = Config { native_tools: false, ..Default::default() };
        let (res, _) = go(&c, &desk, &cfg, "x");
        assert_eq!(res.unwrap().stop, Stop::Final);
        assert!(desk.seen.borrow().is_empty());
    }

    #[test]
    fn no_models_is_reported() {
        let c = MockClient::new(vec![]);
        let desk = Desk::default();
        assert_eq!(go_with(&c, &[], &Config::default(), &desk), Err(AiError::NoModel));
    }

    #[test]
    fn long_tool_output_is_truncated_in_context() {
        struct Long;
        impl Toolbox for Long {
            async fn call<A: Approver>(&self, _call: &ToolCall, _a: &A) -> ToolOutcome {
                ToolOutcome::Text("y".repeat(500))
            }
        }
        let c = MockClient::new(vec![
            tool_reply("read_file", json!({"path": "a"})),
            text_reply("ok"),
        ]);
        let cfg = Config { max_output_chars: 100, ..Default::default() };
        let models = vec!["m".to_string()];
        let res = go_with(&c, &models, &cfg, &Long).unwrap();
        assert_eq!(res.stop, Stop::Final);
        let body = c.seen.borrow()[1].body.clone().unwrap();
        assert!(body.contains("(dipotong)"));
        assert!(!body.contains(&"y".repeat(101)));
    }

    #[test]
    fn second_message_carries_previous_turns() {
        let c = MockClient::new(vec![text_reply("jawaban satu"), text_reply("jawaban dua")]);
        let desk = Desk::default();
        let models = vec!["m".to_string()];
        let b = backend();
        let yes = Yes;
        let session = Session {
            client: &c,
            backend: &b,
            models: &models,
            config: &Config::default(),
            system: "SYS",
            toolbox: &desk,
            approver: &yes,
            failover: None,
        };

        let (first, history) =
            block_on(session.run_with(&[], "tanya satu", &mut |_| {})).unwrap();
        assert_eq!(first.text, "jawaban satu");
        assert_eq!(history.len(), 2, "pesan pengguna + jawaban model");

        let (second, history2) =
            block_on(session.run_with(history.turns(), "tanya dua", &mut |_| {})).unwrap();
        assert_eq!(second.text, "jawaban dua");
        assert_eq!(history2.len(), 4);

        let body: Value = serde_json::from_str(c.seen.borrow()[1].body.as_ref().unwrap()).unwrap();
        let messages = body["messages"].as_array().unwrap();
        let roles: Vec<&str> = messages.iter().map(|m| m["role"].as_str().unwrap()).collect();
        assert_eq!(roles, vec!["system", "user", "assistant", "user"]);
        assert_eq!(messages[1]["content"], "tanya satu");
        assert_eq!(messages[2]["content"], "jawaban satu");
        assert_eq!(messages[3]["content"], "tanya dua");
    }

    #[test]
    fn history_survives_tool_calls() {
        let c = MockClient::new(vec![
            tool_reply("read_file", json!({"path": "a.rs"})),
            text_reply("ada isinya"),
            text_reply("lanjut"),
        ]);
        let desk = Desk::default();
        let models = vec!["m".to_string()];
        let b = backend();
        let yes = Yes;
        let session = Session {
            client: &c,
            backend: &b,
            models: &models,
            config: &Config::default(),
            system: "SYS",
            toolbox: &desk,
            approver: &yes,
            failover: None,
        };

        let (first, history) =
            block_on(session.run_with(&[], "baca a.rs", &mut |_| {})).unwrap();
        assert_eq!(first.calls, 1);
        assert_eq!(history.len(), 4, "user, assistant+tool_call, hasil tool, jawaban");

        block_on(session.run_with(history.turns(), "lanjut", &mut |_| {})).unwrap();
        let body: Value = serde_json::from_str(c.seen.borrow()[2].body.as_ref().unwrap()).unwrap();
        let roles: Vec<&str> = body["messages"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m["role"].as_str().unwrap())
            .collect();
        assert_eq!(roles, vec!["system", "user", "assistant", "tool", "assistant", "user"]);
        assert_eq!(body["messages"][3]["content"], "isi a.rs");
    }

    #[test]
    fn model_fallback_moves_forward_and_stays() {
        let c = MockClient::new(vec![
            MockClient::status(429, "{}"),
            text_reply("dari model kedua"),
            text_reply("lanjut"),
        ]);
        let desk = Desk::default();
        let models = vec!["a".to_string(), "b".to_string()];
        let res = go_with(&c, &models, &Config::default(), &desk).unwrap();
        assert_eq!(res.text, "dari model kedua");
        assert_eq!(c.seen.borrow().len(), 2);
    }
}
