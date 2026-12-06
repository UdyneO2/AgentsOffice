//! Penyimpanan lokal lewat localStorage (browser untuk web, WebView untuk APK).

use dioxus::document::eval;
use serde::Deserialize;
use sweeper_core::failover::Cooldowns;
use sweeper_core::model::{default_team, Agent, Chat, Message, Settings};
use sweeper_core::tts::TtsConfig;

#[derive(Default)]
pub struct Loaded {
    pub settings: Settings,
    pub chats: Vec<Chat>,
    pub messages: Vec<Message>,
    pub discussion: Vec<Message>,
    pub agents: Vec<Agent>,
    pub cooldowns: Cooldowns,
    pub tts: TtsConfig,
    /// Selisih zona waktu lokal dari UTC (menit).
    pub tz_offset: i32,
    pub next_id: u64,
}

#[derive(Deserialize, Default)]
struct Raw {
    settings: Option<String>,
    chats: Option<String>,
    messages: Option<String>,
    discussion: Option<String>,
    agents: Option<String>,
    cooldowns: Option<String>,
    tts: Option<String>,
    tz: Option<i32>,
}

const LOAD_JS: &str = r#"
var out = {};
try {
  out.settings = localStorage.getItem('sweeper.settings');
  out.chats = localStorage.getItem('sweeper.chats');
  out.messages = localStorage.getItem('sweeper.messages');
  out.discussion = localStorage.getItem('sweeper.discussion');
  out.agents = localStorage.getItem('sweeper.agents');
  out.cooldowns = localStorage.getItem('sweeper.cooldowns');
  out.tts = localStorage.getItem('sweeper.tts');
} catch (e) {}
out.tz = -new Date().getTimezoneOffset();
dioxus.send(out);
"#;

pub async fn load() -> Loaded {
    let mut ev = eval(LOAD_JS);
    let raw: Raw = ev.recv().await.unwrap_or_default();
    let settings = raw
        .settings
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    let chats: Vec<Chat> = raw
        .chats
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    let messages: Vec<Message> = raw
        .messages
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    let discussion: Vec<Message> = raw
        .discussion
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    let mut agents: Vec<Agent> = raw
        .agents
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    if !agents.iter().any(|a| a.is_leader) {
        agents = default_team();
    }
    let cooldowns: Cooldowns = raw
        .cooldowns
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    let tts: TtsConfig = raw.tts.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    let max_id = chats
        .iter()
        .map(|c| c.id)
        .chain(messages.iter().map(|m| m.id))
        .chain(discussion.iter().map(|m| m.id))
        .max()
        .unwrap_or(0);
    Loaded {
        settings,
        chats,
        messages,
        discussion,
        agents,
        cooldowns,
        tts,
        tz_offset: raw.tz.unwrap_or(420),
        next_id: max_id + 1,
    }
}

fn set(key: &str, value: &str) {
    let k = serde_json::to_string(&format!("sweeper.{key}")).unwrap_or_default();
    let v = serde_json::to_string(value).unwrap_or_default();
    let _ = eval(&format!("try{{localStorage.setItem({k},{v})}}catch(e){{}}"));
}

pub fn save_settings(s: &Settings) {
    set("settings", &serde_json::to_string(s).unwrap_or_default());
}

pub fn save_chats(c: &[Chat]) {
    set("chats", &serde_json::to_string(c).unwrap_or_default());
}

pub fn save_messages(m: &[Message]) {
    set("messages", &serde_json::to_string(m).unwrap_or_default());
}

pub fn save_discussion(m: &[Message]) {
    set("discussion", &serde_json::to_string(m).unwrap_or_default());
}

pub fn save_agents(a: &[Agent]) {
    set("agents", &serde_json::to_string(a).unwrap_or_default());
}

pub fn save_cooldowns(c: &Cooldowns) {
    set("cooldowns", &serde_json::to_string(c).unwrap_or_default());
}

pub fn save_tts(t: &TtsConfig) {
    set("tts", &serde_json::to_string(t).unwrap_or_default());
}
