//! Klien AI: membangun request dan membaca respons untuk Gemini dan API kompatibel OpenAI
//! (OpenRouter, 9router). Transport HTTP disuntikkan lewat [`HttpClient`] agar mudah diuji.

use crate::model::{Provider, Turn, TurnRole};
use crate::tools::{ToolCall, ToolSpec};
use serde_json::{json, Value};
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HttpRequest {
    pub method: Method,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HttpResponse {
    pub status: u16,
    pub body: String,
}

impl HttpResponse {
    pub fn is_success(&self) -> bool {
        (200..300).contains(&self.status)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum AiError {
    /// Server menjawab dengan status error.
    Http { code: u16, message: String },
    /// Tidak sampai ke server (offline, CORS, DNS, timeout).
    Network(String),
    /// Respons bukan bentuk yang diharapkan.
    Parse(String),
    /// Model menjawab kosong; berisi nama model.
    Empty(String),
    NoModel,
    /// Semua agen yang dipilih sedang tidak tersedia.
    Unavailable,
    /// Seluruh rantai provider/model gagal atau kuotanya habis; berisi ringkasan.
    Exhausted(String),
}

impl fmt::Display for AiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AiError::Http { message, .. } => write!(f, "{message}"),
            AiError::Network(m) => write!(
                f,
                "Tidak bisa terhubung ke server. Periksa internetmu. Di versi web, server juga harus mengizinkan CORS. ({m})"
            ),
            AiError::Parse(m) => write!(f, "Respons tidak terbaca: {m}"),
            AiError::Empty(model) => write!(f, "Model {model} memberi jawaban kosong"),
            AiError::NoModel => write!(f, "Belum ada model dipilih"),
            AiError::Unavailable => write!(f, "Semua agen yang dipilih sedang tidak tersedia"),
            AiError::Exhausted(m) => write!(f, "Semua provider gagal atau kehabisan kuota. {m}"),
        }
    }
}

impl std::error::Error for AiError {}

/// Status yang layak dicoba ulang dengan model lain.
const RETRYABLE: [u16; 8] = [402, 404, 408, 429, 500, 502, 503, 504];

impl AiError {
    pub fn should_try_next(&self) -> bool {
        match self {
            AiError::Http { code, .. } => RETRYABLE.contains(code),
            AiError::Empty(_) => true,
            _ => false,
        }
    }
}

/// Transport HTTP. Implementasi bawaan ada di [`crate::http`].
#[allow(async_fn_in_trait)]
pub trait HttpClient {
    async fn send(&self, req: HttpRequest) -> Result<HttpResponse, AiError>;
}

/// Backend yang dipilih pengguna.
#[derive(Clone, Copy, Debug)]
pub struct Backend<'a> {
    pub provider: Provider,
    pub api_key: &'a str,
    pub base_url: &'a str,
}

fn root(base: &str) -> &str {
    base.trim_end_matches('/')
}

/// Percent-encoding minimal untuk nilai di query string.
fn pct(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn json_headers(b: &Backend<'_>) -> Vec<(String, String)> {
    let mut h = vec![("Content-Type".to_string(), "application/json".to_string())];
    if b.provider != Provider::Gemini && !b.api_key.trim().is_empty() {
        h.push(("Authorization".to_string(), format!("Bearer {}", b.api_key.trim())));
    }
    h
}

pub fn build_chat_request(b: &Backend<'_>, model: &str, system: &str, turns: &[Turn]) -> HttpRequest {
    let base = root(b.base_url);
    if b.provider == Provider::Gemini {
        let contents: Vec<Value> = turns
            .iter()
            .map(|t| {
                let role = match t.role {
                    TurnRole::User => "user",
                    TurnRole::Assistant => "model",
                };
                json!({"role": role, "parts": [{"text": t.text}]})
            })
            .collect();
        let body = json!({
            "systemInstruction": {"parts": [{"text": system}]},
            "contents": contents,
        });
        HttpRequest {
            method: Method::Post,
            url: format!("{base}/models/{model}:generateContent?key={}", pct(b.api_key.trim())),
            headers: json_headers(b),
            body: Some(body.to_string()),
        }
    } else {
        let mut messages = vec![json!({"role": "system", "content": system})];
        messages.extend(turns.iter().map(|t| {
            let role = match t.role {
                TurnRole::User => "user",
                TurnRole::Assistant => "assistant",
            };
            json!({"role": role, "content": t.text})
        }));
        HttpRequest {
            method: Method::Post,
            url: format!("{base}/chat/completions"),
            headers: json_headers(b),
            body: Some(json!({"model": model, "messages": messages}).to_string()),
        }
    }
}

pub fn parse_chat_response(provider: Provider, body: &str, model: &str) -> Result<String, AiError> {
    let v: Value = serde_json::from_str(body).map_err(|e| AiError::Parse(e.to_string()))?;
    let text = if provider == Provider::Gemini {
        v.pointer("/candidates/0/content/parts").and_then(Value::as_array).map(|parts| {
            parts
                .iter()
                .filter_map(|p| p.get("text").and_then(Value::as_str))
                .collect::<Vec<_>>()
                .join("")
        })
    } else {
        v.pointer("/choices/0/message/content").and_then(Value::as_str).map(str::to_string)
    };
    match text {
        Some(t) if !t.trim().is_empty() => Ok(t),
        _ => Err(AiError::Empty(model.to_string())),
    }
}

/// Satu giliran percakapan yang membawa panggilan tool.
#[derive(Clone, Debug, PartialEq)]
pub enum ChatTurn {
    User(String),
    Assistant { text: String, calls: Vec<ToolCall> },
    Tool { call_id: String, name: String, output: String },
}

/// Balasan model: teks bebas dan/atau daftar panggilan tool.
#[derive(Clone, Debug, PartialEq)]
pub struct AssistantReply {
    pub text: String,
    pub calls: Vec<ToolCall>,
}

fn gemini_args(call: &ToolCall) -> Value {
    if call.arguments.is_object() {
        call.arguments.clone()
    } else {
        json!({})
    }
}

/// Request chat yang menyertakan deklarasi tool. Daftar `tools` kosong berarti
/// mode fallback: tidak ada field `tools` di body.
pub fn build_tool_chat_request(
    b: &Backend<'_>,
    model: &str,
    system: &str,
    turns: &[ChatTurn],
    tools: &[ToolSpec],
) -> HttpRequest {
    let base = root(b.base_url);
    if b.provider == Provider::Gemini {
        let contents: Vec<Value> = turns
            .iter()
            .map(|t| match t {
                ChatTurn::User(text) => json!({"role": "user", "parts": [{"text": text}]}),
                ChatTurn::Assistant { text, calls } => {
                    let mut parts: Vec<Value> = vec![];
                    if !text.trim().is_empty() {
                        parts.push(json!({"text": text}));
                    }
                    for c in calls {
                        parts.push(json!({"functionCall": {"name": c.name, "args": gemini_args(c)}}));
                    }
                    json!({"role": "model", "parts": parts})
                }
                ChatTurn::Tool { name, output, .. } => json!({
                    "role": "user",
                    "parts": [{"functionResponse": {"name": name, "response": {"output": output}}}]
                }),
            })
            .collect();
        let mut body = json!({
            "systemInstruction": {"parts": [{"text": system}]},
            "contents": contents,
        });
        if !tools.is_empty() {
            let decls: Vec<Value> = tools
                .iter()
                .map(|t| {
                    json!({"name": t.name, "description": t.description, "parameters": t.parameters})
                })
                .collect();
            body["tools"] = json!([{"functionDeclarations": decls}]);
        }
        HttpRequest {
            method: Method::Post,
            url: format!("{base}/models/{model}:generateContent?key={}", pct(b.api_key.trim())),
            headers: json_headers(b),
            body: Some(body.to_string()),
        }
    } else {
        let mut messages = vec![json!({"role": "system", "content": system})];
        for t in turns {
            match t {
                ChatTurn::User(text) => messages.push(json!({"role": "user", "content": text})),
                ChatTurn::Assistant { text, calls } => {
                    if calls.is_empty() {
                        messages.push(json!({"role": "assistant", "content": text}));
                    } else {
                        let list: Vec<Value> = calls
                            .iter()
                            .map(|c| {
                                json!({
                                    "id": c.id,
                                    "type": "function",
                                    "function": {"name": c.name, "arguments": c.arguments.to_string()}
                                })
                            })
                            .collect();
                        messages.push(json!({"role": "assistant", "content": text, "tool_calls": list}));
                    }
                }
                ChatTurn::Tool { call_id, output, .. } => {
                    messages.push(json!({"role": "tool", "tool_call_id": call_id, "content": output}))
                }
            }
        }
        let mut body = json!({"model": model, "messages": messages});
        if !tools.is_empty() {
            let list: Vec<Value> = tools
                .iter()
                .map(|t| {
                    json!({"type": "function", "function": {"name": t.name, "description": t.description, "parameters": t.parameters}})
                })
                .collect();
            body["tools"] = json!(list);
        }
        HttpRequest {
            method: Method::Post,
            url: format!("{base}/chat/completions"),
            headers: json_headers(b),
            body: Some(body.to_string()),
        }
    }
}

fn parse_openai_args(raw: Value) -> (Value, Option<String>) {
    match raw {
        Value::String(s) if s.trim().is_empty() => (json!({}), None),
        Value::String(s) => match serde_json::from_str::<Value>(&s) {
            Ok(v) if v.is_object() => (v, None),
            Ok(_) => (json!({}), Some("argumen bukan objek JSON".to_string())),
            Err(e) => (json!({}), Some(format!("argumen tidak terbaca: {e}"))),
        },
        v if v.is_object() => (v, None),
        v if v.is_null() => (json!({}), None),
        _ => (json!({}), Some("argumen bukan objek JSON".to_string())),
    }
}

/// Membaca balasan yang mungkin berisi teks, panggilan tool, atau keduanya.
pub fn parse_tool_response(provider: Provider, body: &str, model: &str) -> Result<AssistantReply, AiError> {
    let v: Value = serde_json::from_str(body).map_err(|e| AiError::Parse(e.to_string()))?;
    let mut text = String::new();
    let mut calls: Vec<ToolCall> = vec![];
    if provider == Provider::Gemini {
        if let Some(parts) = v.pointer("/candidates/0/content/parts").and_then(Value::as_array) {
            for (i, p) in parts.iter().enumerate() {
                if let Some(t) = p.get("text").and_then(Value::as_str) {
                    text.push_str(t);
                }
                let Some(fc) = p.get("functionCall") else { continue };
                let Some(name) = fc.get("name").and_then(Value::as_str) else { continue };
                let args = fc.get("args").cloned().unwrap_or_else(|| json!({}));
                let (arguments, arg_error) = parse_openai_args(args);
                calls.push(ToolCall {
                    id: format!("gem-{i}"),
                    name: name.to_string(),
                    arguments,
                    arg_error,
                });
            }
        }
    } else {
        if let Some(t) = v.pointer("/choices/0/message/content").and_then(Value::as_str) {
            text.push_str(t);
        }
        if let Some(list) = v.pointer("/choices/0/message/tool_calls").and_then(Value::as_array) {
            for (i, tc) in list.iter().enumerate() {
                let Some(name) = tc.pointer("/function/name").and_then(Value::as_str) else { continue };
                let id = tc
                    .get("id")
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("oai-{i}"));
                let raw = tc.pointer("/function/arguments").cloned().unwrap_or(Value::Null);
                let (arguments, arg_error) = parse_openai_args(raw);
                calls.push(ToolCall { id, name: name.to_string(), arguments, arg_error });
            }
        }
    }
    if text.trim().is_empty() && calls.is_empty() {
        return Err(AiError::Empty(model.to_string()));
    }
    Ok(AssistantReply { text, calls })
}

pub async fn chat_tools<C: HttpClient>(
    client: &C,
    b: &Backend<'_>,
    model: &str,
    system: &str,
    turns: &[ChatTurn],
    tools: &[ToolSpec],
) -> Result<AssistantReply, AiError> {
    let resp = client.send(build_tool_chat_request(b, model, system, turns, tools)).await?;
    if !resp.is_success() {
        return Err(AiError::Http { code: resp.status, message: error_text(resp.status, &resp.body) });
    }
    parse_tool_response(b.provider, &resp.body, model)
}

pub fn build_models_request(b: &Backend<'_>) -> HttpRequest {
    let base = root(b.base_url);
    if b.provider == Provider::Gemini {
        HttpRequest {
            method: Method::Get,
            url: format!("{base}/models?pageSize=200&key={}", pct(b.api_key.trim())),
            headers: vec![],
            body: None,
        }
    } else {
        let mut headers = vec![];
        if !b.api_key.trim().is_empty() {
            headers.push(("Authorization".to_string(), format!("Bearer {}", b.api_key.trim())));
        }
        let url = match b.provider {
            Provider::GithubModels => "https://models.github.ai/catalog/models".to_string(),
            _ => format!("{base}/models"),
        };
        HttpRequest { method: Method::Get, url, headers, body: None }
    }
}

pub fn parse_models(provider: Provider, body: &str, free_only: bool) -> Result<Vec<String>, AiError> {
    let v: Value = serde_json::from_str(body).map_err(|e| AiError::Parse(e.to_string()))?;
    let mut ids: Vec<String> = if let Some(list) = v.as_array() {
        // Katalog GitHub Models: array di tingkat atas.
        list.iter().filter_map(|m| m.get("id").and_then(Value::as_str)).map(str::to_string).collect()
    } else if provider == Provider::Gemini {
        v.get("models")
            .and_then(Value::as_array)
            .map(|models| {
                models
                    .iter()
                    .filter(|m| {
                        m.get("supportedGenerationMethods")
                            .and_then(Value::as_array)
                            .is_some_and(|ms| ms.iter().any(|x| x.as_str() == Some("generateContent")))
                    })
                    .filter_map(|m| m.get("name").and_then(Value::as_str))
                    .map(|n| n.strip_prefix("models/").unwrap_or(n).to_string())
                    .collect()
            })
            .unwrap_or_default()
    } else {
        v.get("data")
            .and_then(Value::as_array)
            .map(|data| data.iter().filter_map(|m| m.get("id").and_then(Value::as_str)).map(str::to_string).collect())
            .unwrap_or_default()
    };
    if provider == Provider::OpenRouter && free_only {
        ids.retain(|id| id.ends_with(":free"));
    }
    ids.sort();
    ids.dedup();
    Ok(ids)
}

/// Teks pesan error dari body JSON ({"error":{"message":..}} atau {"error":".."}).
pub fn error_text(code: u16, body: &str) -> String {
    let message = serde_json::from_str::<Value>(body).ok().and_then(|v| {
        let e = v.get("error")?;
        e.get("message").and_then(Value::as_str).or_else(|| e.as_str()).map(str::to_string)
    });
    let message = message.unwrap_or_else(|| body.chars().take(200).collect());
    format!("HTTP {code}: {message}")
}

pub async fn chat<C: HttpClient>(
    client: &C,
    b: &Backend<'_>,
    model: &str,
    system: &str,
    turns: &[Turn],
) -> Result<String, AiError> {
    let resp = client.send(build_chat_request(b, model, system, turns)).await?;
    if !resp.is_success() {
        return Err(AiError::Http { code: resp.status, message: error_text(resp.status, &resp.body) });
    }
    parse_chat_response(b.provider, &resp.body, model)
}

/// Mencoba model satu per satu; mengembalikan (model yang menjawab, jawaban).
/// Jeda bertahap (backoff) khusus HTTP 429 agar tidak membanjiri provider.
pub fn backoff_sleep(attempt: usize) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let ms = 200u64.saturating_mul(1u64 << attempt.min(3));
        std::thread::sleep(std::time::Duration::from_millis(ms));
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = attempt;
    }
}

pub async fn chat_with_fallback<C: HttpClient>(
    client: &C,
    b: &Backend<'_>,
    models: &[String],
    system: &str,
    turns: &[Turn],
) -> Result<(String, String), AiError> {
    let mut last = None;
    for (i, model) in models.iter().enumerate() {
        match chat(client, b, model, system, turns).await {
            Ok(reply) => return Ok((model.clone(), reply)),
            Err(e) if e.should_try_next() => {
                if matches!(e, AiError::Http { code: 429, .. }) {
                    backoff_sleep(i);
                }
                last = Some(e);
            }
            Err(e) => return Err(e),
        }
    }
    Err(last.unwrap_or(AiError::NoModel))
}

pub async fn list_models<C: HttpClient>(client: &C, b: &Backend<'_>, free_only: bool) -> Result<Vec<String>, AiError> {
    let resp = client.send(build_models_request(b)).await?;
    if !resp.is_success() {
        return Err(AiError::Http { code: resp.status, message: error_text(resp.status, &resp.body) });
    }
    parse_models(b.provider, &resp.body, free_only)
}

/// Model utama diikuti sampai 3 model cadangan dari daftar yang tersimpan.
pub fn model_candidates(primary: &str, cached: &[String], fallback: bool) -> Vec<String> {
    let mut out = vec![primary.to_string()];
    if fallback {
        out.extend(cached.iter().filter(|m| m.as_str() != primary).take(3).cloned());
    }
    out
}

#[cfg(test)]
pub(crate) mod testing {
    use super::*;
    use std::cell::RefCell;
    use std::collections::VecDeque;

    /// Klien palsu: menjawab sesuai antrean dan mencatat request.
    pub struct MockClient {
        pub replies: RefCell<VecDeque<Result<HttpResponse, AiError>>>,
        pub seen: RefCell<Vec<HttpRequest>>,
    }

    impl MockClient {
        pub fn new(replies: Vec<Result<HttpResponse, AiError>>) -> Self {
            MockClient { replies: RefCell::new(replies.into()), seen: RefCell::new(vec![]) }
        }
        pub fn ok(body: &str) -> Result<HttpResponse, AiError> {
            Ok(HttpResponse { status: 200, body: body.to_string() })
        }
        pub fn status(code: u16, body: &str) -> Result<HttpResponse, AiError> {
            Ok(HttpResponse { status: code, body: body.to_string() })
        }
    }

    impl HttpClient for MockClient {
        async fn send(&self, req: HttpRequest) -> Result<HttpResponse, AiError> {
            self.seen.borrow_mut().push(req);
            self.replies.borrow_mut().pop_front().expect("MockClient kehabisan balasan")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::testing::MockClient;
    use super::*;
    use futures::executor::block_on;

    fn gemini() -> Backend<'static> {
        Backend { provider: Provider::Gemini, api_key: "AIza key/+", base_url: "https://g.test/v1beta/" }
    }
    fn router() -> Backend<'static> {
        Backend { provider: Provider::OpenRouter, api_key: " sk-1 ", base_url: "https://or.test/api/v1" }
    }
    fn turns() -> Vec<Turn> {
        vec![
            Turn::user("halo"),
            Turn { role: TurnRole::Assistant, text: "hai".into() },
            Turn::user("apa kabar"),
        ]
    }
    const OAI_OK: &str = r#"{"choices":[{"message":{"role":"assistant","content":"jawaban"}}]}"#;

    #[test]
    fn pct_encodes_reserved_characters() {
        assert_eq!(pct("AIza-_.~09"), "AIza-_.~09");
        assert_eq!(pct("a b/+&"), "a%20b%2F%2B%26");
    }

    #[test]
    fn gemini_request_shape() {
        let r = build_chat_request(&gemini(), "gemini-2.0-flash", "SYS", &turns());
        assert_eq!(r.method, Method::Post);
        assert_eq!(
            r.url,
            "https://g.test/v1beta/models/gemini-2.0-flash:generateContent?key=AIza%20key%2F%2B"
        );
        assert!(r.headers.iter().all(|(k, _)| k != "Authorization"));
        let v: Value = serde_json::from_str(r.body.as_ref().unwrap()).unwrap();
        assert_eq!(v["systemInstruction"]["parts"][0]["text"], "SYS");
        assert_eq!(v["contents"][0]["role"], "user");
        assert_eq!(v["contents"][1]["role"], "model");
        assert_eq!(v["contents"][2]["parts"][0]["text"], "apa kabar");
    }

    #[test]
    fn openai_request_shape() {
        let r = build_chat_request(&router(), "m/x:free", "SYS", &turns());
        assert_eq!(r.url, "https://or.test/api/v1/chat/completions");
        assert!(r.headers.contains(&("Authorization".into(), "Bearer sk-1".into())));
        let v: Value = serde_json::from_str(r.body.as_ref().unwrap()).unwrap();
        assert_eq!(v["model"], "m/x:free");
        assert_eq!(v["messages"][0]["role"], "system");
        assert_eq!(v["messages"][2]["role"], "assistant");
        assert_eq!(v["messages"].as_array().unwrap().len(), 4);
    }

    #[test]
    fn keyless_backend_sends_no_auth_header() {
        let b = Backend { provider: Provider::NineRouter, api_key: "", base_url: "http://localhost:20128/v1" };
        let r = build_chat_request(&b, "m", "S", &turns());
        assert!(r.headers.iter().all(|(k, _)| k != "Authorization"));
        assert!(build_models_request(&b).headers.is_empty());
    }

    #[test]
    fn parses_chat_responses() {
        let g = r#"{"candidates":[{"content":{"parts":[{"text":"ha"},{"text":"lo"}]}}]}"#;
        assert_eq!(parse_chat_response(Provider::Gemini, g, "m").unwrap(), "halo");
        assert_eq!(parse_chat_response(Provider::OpenRouter, OAI_OK, "m").unwrap(), "jawaban");
        assert_eq!(
            parse_chat_response(Provider::Gemini, r#"{"promptFeedback":{"blockReason":"SAFETY"}}"#, "m"),
            Err(AiError::Empty("m".into()))
        );
        assert_eq!(
            parse_chat_response(Provider::OpenRouter, r#"{"choices":[{"message":{"content":"  "}}]}"#, "m"),
            Err(AiError::Empty("m".into()))
        );
        assert!(matches!(parse_chat_response(Provider::OpenRouter, "<html>", "m"), Err(AiError::Parse(_))));
    }

    #[test]
    fn parses_model_lists() {
        let g = r#"{"models":[
            {"name":"models/gemini-b","supportedGenerationMethods":["generateContent"]},
            {"name":"models/embed","supportedGenerationMethods":["embedContent"]},
            {"name":"models/gemini-a","supportedGenerationMethods":["generateContent","countTokens"]}]}"#;
        assert_eq!(parse_models(Provider::Gemini, g, false).unwrap(), vec!["gemini-a", "gemini-b"]);

        let o = r#"{"data":[{"id":"b/paid"},{"id":"a/free:free"},{"id":"a/free:free"},{"id":"c/x:free"}]}"#;
        assert_eq!(parse_models(Provider::OpenRouter, o, true).unwrap(), vec!["a/free:free", "c/x:free"]);
        assert_eq!(parse_models(Provider::OpenRouter, o, false).unwrap().len(), 3);
        // free_only tidak berlaku untuk provider lain
        assert_eq!(parse_models(Provider::NineRouter, o, true).unwrap().len(), 3);
    }

    #[test]
    fn error_text_variants() {
        assert_eq!(
            error_text(429, r#"{"error":{"message":"Rate limit"}}"#),
            "HTTP 429: Rate limit"
        );
        assert_eq!(error_text(401, r#"{"error":"bad key"}"#), "HTTP 401: bad key");
        let long = "x".repeat(500);
        assert_eq!(error_text(500, &long).chars().count(), "HTTP 500: ".len() + 200);
        assert_eq!(error_text(502, "ü".repeat(300).as_str()).chars().count(), "HTTP 502: ".len() + 200);
    }

    #[test]
    fn chat_success_and_http_error() {
        let ok = MockClient::new(vec![MockClient::ok(OAI_OK)]);
        assert_eq!(block_on(chat(&ok, &router(), "m", "S", &turns())).unwrap(), "jawaban");

        let bad = MockClient::new(vec![MockClient::status(401, r#"{"error":{"message":"No auth"}}"#)]);
        let err = block_on(chat(&bad, &router(), "m", "S", &turns())).unwrap_err();
        assert_eq!(err, AiError::Http { code: 401, message: "HTTP 401: No auth".into() });
        assert!(!err.should_try_next());
    }

    #[test]
    fn fallback_moves_on_for_limits_and_empty() {
        let c = MockClient::new(vec![
            MockClient::status(429, r#"{"error":{"message":"limit"}}"#),
            MockClient::ok(r#"{"choices":[{"message":{"content":""}}]}"#),
            MockClient::ok(OAI_OK),
        ]);
        let models = vec!["a".to_string(), "b".to_string(), "c".to_string()];
        let (used, reply) = block_on(chat_with_fallback(&c, &router(), &models, "S", &turns())).unwrap();
        assert_eq!((used.as_str(), reply.as_str()), ("c", "jawaban"));
        assert_eq!(c.seen.borrow().len(), 3);
        assert!(c.seen.borrow()[2].body.as_ref().unwrap().contains("\"model\":\"c\""));
    }

    #[test]
    fn fallback_stops_on_auth_error_and_network_error() {
        let c = MockClient::new(vec![MockClient::status(401, "{}")]);
        let models = vec!["a".to_string(), "b".to_string()];
        let err = block_on(chat_with_fallback(&c, &router(), &models, "S", &turns())).unwrap_err();
        assert!(matches!(err, AiError::Http { code: 401, .. }));
        assert_eq!(c.seen.borrow().len(), 1);

        let n = MockClient::new(vec![Err(AiError::Network("offline".into()))]);
        let err = block_on(chat_with_fallback(&n, &router(), &models, "S", &turns())).unwrap_err();
        assert!(matches!(err, AiError::Network(_)));
        assert_eq!(n.seen.borrow().len(), 1);
    }

    #[test]
    fn fallback_reports_last_error_when_all_fail_and_no_model() {
        let c = MockClient::new(vec![MockClient::status(503, "{}"), MockClient::status(429, "{}")]);
        let models = vec!["a".to_string(), "b".to_string()];
        let err = block_on(chat_with_fallback(&c, &router(), &models, "S", &turns())).unwrap_err();
        assert!(matches!(err, AiError::Http { code: 429, .. }));

        let none = MockClient::new(vec![]);
        assert_eq!(block_on(chat_with_fallback(&none, &router(), &[], "S", &turns())), Err(AiError::NoModel));
    }

    #[test]
    fn list_models_uses_filter_and_reports_errors() {
        let c = MockClient::new(vec![MockClient::ok(r#"{"data":[{"id":"x:free"},{"id":"y"}]}"#)]);
        assert_eq!(block_on(list_models(&c, &router(), true)).unwrap(), vec!["x:free"]);
        let e = MockClient::new(vec![MockClient::status(403, r#"{"error":{"message":"nope"}}"#)]);
        assert!(matches!(block_on(list_models(&e, &router(), true)), Err(AiError::Http { code: 403, .. })));
    }

    #[test]
    fn candidates_dedupe_and_limit() {
        let cached: Vec<String> = ["p", "a", "b", "c", "d"].iter().map(|s| s.to_string()).collect();
        assert_eq!(model_candidates("p", &cached, true), vec!["p", "a", "b", "c"]);
        assert_eq!(model_candidates("p", &cached, false), vec!["p"]);
        assert_eq!(model_candidates("z", &[], true), vec!["z"]);
    }
}

#[cfg(test)]
mod tool_tests {
    use super::testing::MockClient;
    use super::*;
    use futures::executor::block_on;
    use serde_json::json;

    fn gemini() -> Backend<'static> {
        Backend { provider: Provider::Gemini, api_key: "k", base_url: "https://g.test/v1beta" }
    }
    fn router() -> Backend<'static> {
        Backend { provider: Provider::OpenRouter, api_key: "k", base_url: "https://or.test/v1" }
    }
    fn call(name: &str, args: Value) -> ToolCall {
        ToolCall { id: "c1".into(), name: name.into(), arguments: args, arg_error: None }
    }
    fn turns() -> Vec<ChatTurn> {
        vec![
            ChatTurn::User("baca a.rs".into()),
            ChatTurn::Assistant { text: String::new(), calls: vec![call("read_file", json!({"path": "a.rs"}))] },
            ChatTurn::Tool { call_id: "c1".into(), name: "read_file".into(), output: "isi".into() },
        ]
    }

    #[test]
    fn gemini_tool_request_shape() {
        let r = build_tool_chat_request(&gemini(), "gemini-2.0-flash", "SYS", &turns(), &crate::tools::specs());
        let v: Value = serde_json::from_str(r.body.as_ref().unwrap()).unwrap();
        assert_eq!(v["contents"][0]["role"], "user");
        assert_eq!(v["contents"][1]["role"], "model");
        assert_eq!(v["contents"][1]["parts"][0]["functionCall"]["name"], "read_file");
        assert_eq!(v["contents"][1]["parts"][0]["functionCall"]["args"]["path"], "a.rs");
        assert_eq!(v["contents"][2]["parts"][0]["functionResponse"]["name"], "read_file");
        assert_eq!(v["contents"][2]["parts"][0]["functionResponse"]["response"]["output"], "isi");
        let decls = v["tools"][0]["functionDeclarations"].as_array().unwrap();
        assert_eq!(decls.len(), 8);
        assert_eq!(decls[0]["name"], "read_file");
        assert_eq!(decls[0]["parameters"]["type"], "object");
        assert!(r.url.contains(":generateContent"));
    }

    #[test]
    fn openai_tool_request_shape() {
        let r = build_tool_chat_request(&router(), "m:free", "SYS", &turns(), &crate::tools::specs());
        let v: Value = serde_json::from_str(r.body.as_ref().unwrap()).unwrap();
        assert_eq!(v["messages"][0]["role"], "system");
        assert_eq!(v["messages"][2]["role"], "assistant");
        assert_eq!(v["messages"][2]["tool_calls"][0]["id"], "c1");
        assert_eq!(v["messages"][2]["tool_calls"][0]["function"]["name"], "read_file");
        let args = v["messages"][2]["tool_calls"][0]["function"]["arguments"].as_str().unwrap();
        assert_eq!(serde_json::from_str::<Value>(args).unwrap()["path"], "a.rs");
        assert_eq!(v["messages"][3]["role"], "tool");
        assert_eq!(v["messages"][3]["tool_call_id"], "c1");
        assert_eq!(v["messages"][3]["content"], "isi");
        assert_eq!(v["tools"].as_array().unwrap().len(), 8);
        assert_eq!(v["tools"][0]["type"], "function");
    }

    #[test]
    fn empty_specs_omit_tools_field() {
        for (b, model) in [(gemini(), "g"), (router(), "m")] {
            let r = build_tool_chat_request(&b, model, "SYS", &[ChatTurn::User("halo".into())], &[]);
            let v: Value = serde_json::from_str(r.body.as_ref().unwrap()).unwrap();
            assert!(v.get("tools").is_none());
        }
    }

    #[test]
    fn parses_gemini_text_and_function_call() {
        let body = json!({
            "candidates": [{"content": {"parts": [
                {"text": "Saya baca dulu.\n"},
                {"functionCall": {"name": "read_file", "args": {"path": "a.rs"}}}
            ]}}]
        })
        .to_string();
        let r = parse_tool_response(Provider::Gemini, &body, "g").unwrap();
        assert_eq!(r.text, "Saya baca dulu.\n");
        assert_eq!(r.calls.len(), 1);
        assert_eq!(r.calls[0].name, "read_file");
        assert_eq!(r.calls[0].arg_str("path"), Some("a.rs"));
        assert_eq!(r.calls[0].arg_error, None);
        assert!(!r.calls[0].id.is_empty());
    }

    #[test]
    fn parses_openai_tool_calls_and_bad_arguments() {
        let body = json!({"choices": [{"message": {
            "content": "sebentar",
            "tool_calls": [
                {"id": "x1", "type": "function", "function": {"name": "run_command", "arguments": "{\"command\":\"ls\"}"}},
                {"id": "x2", "type": "function", "function": {"name": "read_file", "arguments": "{rusak"}}
            ]
        }}]})
        .to_string();
        let r = parse_tool_response(Provider::OpenRouter, &body, "m").unwrap();
        assert_eq!(r.text, "sebentar");
        assert_eq!(r.calls.len(), 2);
        assert_eq!(r.calls[0].id, "x1");
        assert_eq!(r.calls[0].arg_str("command"), Some("ls"));
        assert_eq!(r.calls[0].arg_error, None);
        assert!(r.calls[1].arg_error.is_some());
        assert_eq!(r.calls[1].arguments, json!({}));
    }

    #[test]
    fn empty_reply_is_an_error_but_calls_alone_are_fine() {
        let empty = json!({"choices": [{"message": {"content": "  "}}]}).to_string();
        assert_eq!(parse_tool_response(Provider::OpenRouter, &empty, "m"), Err(AiError::Empty("m".into())));
        let calls_only = json!({"choices": [{"message": {
            "content": null,
            "tool_calls": [{"id": "a", "function": {"name": "list_files", "arguments": "{}"}}]
        }}]})
        .to_string();
        let r = parse_tool_response(Provider::OpenRouter, &calls_only, "m").unwrap();
        assert!(r.text.is_empty());
        assert_eq!(r.calls.len(), 1);
    }

    #[test]
    fn chat_tools_reports_http_errors_and_success() {
        let ok = MockClient::new(vec![MockClient::ok(
            &json!({"choices": [{"message": {"content": "halo"}}]}).to_string(),
        )]);
        let reply = block_on(chat_tools(&ok, &router(), "m", "SYS", &[ChatTurn::User("hai".into())], &[])).unwrap();
        assert_eq!(reply.text, "halo");

        let bad = MockClient::new(vec![MockClient::status(400, r#"{"error":{"message":"no tools"}}"#)]);
        let err = block_on(chat_tools(&bad, &router(), "m", "SYS", &[ChatTurn::User("hai".into())], &crate::tools::specs()))
            .unwrap_err();
        assert!(matches!(err, AiError::Http { code: 400, .. }));
    }
    #[test]
    fn backoff_sleep_waits_on_host() {
        let start = std::time::Instant::now();
        backoff_sleep(0);
        assert!(start.elapsed() >= std::time::Duration::from_millis(180));
    }

    #[test]
    fn list_models_reports_success_count() {
        let c = MockClient::new(vec![MockClient::ok(r#"{"data":[{"id":"a:free"},{"id":"b"}]}"#)]);
        let list = block_on(list_models(&c, &router(), true)).unwrap();
        assert_eq!(list, vec!["a:free".to_string()]);
    }

}
