//! Klien AI: membangun request dan membaca respons untuk Gemini dan API kompatibel OpenAI
//! (OpenRouter, 9router). Transport HTTP disuntikkan lewat [`HttpClient`] agar mudah diuji.

use crate::model::{Provider, Turn, TurnRole};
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
}

impl fmt::Display for AiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AiError::Http { message, .. } => write!(f, "{message}"),
            AiError::Network(m) => write!(
                f,
                "Gagal terhubung ke server. Periksa internet; di versi web server juga harus mengizinkan CORS. ({m})"
            ),
            AiError::Parse(m) => write!(f, "Respons tidak terbaca: {m}"),
            AiError::Empty(model) => write!(f, "Model {model} memberi jawaban kosong"),
            AiError::NoModel => write!(f, "Belum ada model dipilih"),
            AiError::Unavailable => write!(f, "Semua agen yang dipilih sedang tidak tersedia"),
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
        HttpRequest { method: Method::Get, url: format!("{base}/models"), headers, body: None }
    }
}

pub fn parse_models(provider: Provider, body: &str, free_only: bool) -> Result<Vec<String>, AiError> {
    let v: Value = serde_json::from_str(body).map_err(|e| AiError::Parse(e.to_string()))?;
    let mut ids: Vec<String> = if provider == Provider::Gemini {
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
pub async fn chat_with_fallback<C: HttpClient>(
    client: &C,
    b: &Backend<'_>,
    models: &[String],
    system: &str,
    turns: &[Turn],
) -> Result<(String, String), AiError> {
    let mut last = None;
    for model in models {
        match chat(client, b, model, system, turns).await {
            Ok(reply) => return Ok((model.clone(), reply)),
            Err(e) if e.should_try_next() => last = Some(e),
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
