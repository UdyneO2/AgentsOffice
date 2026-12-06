//! Pengaturan suara (TTS) per agen. Dua mesin:
//! - `Device`: suara sistem perangkat lewat browser/WebView (offline).
//! - `Cloud`: suara hasil kloning di Fish Audio dengan key pengguna (butuh internet).
//!
//! Audio dan upload berkas dikerjakan oleh lapisan UI (JavaScript); di sini hanya
//! logika murni yang bisa diuji: konfigurasi, pembersih teks, dan bentuk request.

use crate::ai::{AiError, HttpRequest, Method};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub const FISH_BASE: &str = "https://api.fish.audio";
/// Tingkat model gratis untuk pengembang (lihat dokumentasi Fish Audio).
pub const FISH_FREE_MODEL: &str = "s2.1-pro-free";
/// Batas panjang teks yang dibacakan sekali jalan.
pub const MAX_SPOKEN_CHARS: usize = 500;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Engine {
    #[default]
    Device,
    Cloud,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Voice {
    pub engine: Engine,
    /// Nama suara perangkat; kosong = bawaan sistem.
    pub device_voice: String,
    /// 0.5..=2.0
    pub rate: f32,
    /// 0.0..=2.0
    pub pitch: f32,
    /// ID model suara Fish Audio hasil kloning.
    pub cloud_id: String,
}

impl Default for Voice {
    fn default() -> Self {
        Voice { engine: Engine::Device, device_voice: String::new(), rate: 1.0, pitch: 1.0, cloud_id: String::new() }
    }
}

impl Voice {
    pub fn clamped(&self) -> Voice {
        Voice { rate: self.rate.clamp(0.5, 2.0), pitch: self.pitch.clamp(0.0, 2.0), ..self.clone() }
    }
    /// Suara cloud hanya dipakai bila ID kloning terisi; selain itu jatuh ke suara perangkat.
    pub fn effective_engine(&self, cfg: &TtsConfig) -> Engine {
        if self.engine == Engine::Cloud && !self.cloud_id.trim().is_empty() && !cfg.cloud_key.trim().is_empty() {
            Engine::Cloud
        } else {
            Engine::Device
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TtsConfig {
    /// Bacakan jawaban agen otomatis.
    pub auto_speak: bool,
    pub cloud_key: String,
    pub cloud_model: String,
    pub default_voice: Voice,
    /// Suara khusus per id agen.
    pub voices: BTreeMap<String, Voice>,
}

impl Default for TtsConfig {
    fn default() -> Self {
        TtsConfig {
            auto_speak: false,
            cloud_key: String::new(),
            cloud_model: FISH_FREE_MODEL.to_string(),
            default_voice: Voice::default(),
            voices: BTreeMap::new(),
        }
    }
}

impl TtsConfig {
    pub fn voice_for(&self, agent_id: &str) -> Voice {
        self.voices.get(agent_id).unwrap_or(&self.default_voice).clamped()
    }
}

/// Teks yang enak dibacakan: tanpa blok kode, tautan, dan tanda Markdown; dipotong di batas kalimat.
pub fn speakable(text: &str) -> String {
    let mut out = String::new();
    let mut in_code = false;
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            in_code = !in_code;
            continue;
        }
        if in_code {
            continue;
        }
        let mut l = line.trim().trim_start_matches(['#', '>', '-', '*', '+']).trim().to_string();
        // [teks](url) -> teks
        while let (Some(a), Some(b)) = (l.find('['), l.find("](")) {
            if b < a {
                break;
            }
            let Some(end) = l[b..].find(')') else { break };
            let label = l[a + 1..b].to_string();
            l.replace_range(a..b + end + 1, &label);
        }
        let l: String = l.chars().filter(|c| !matches!(c, '*' | '_' | '`' | '~')).collect();
        if !l.trim().is_empty() {
            out.push_str(l.trim());
            out.push(' ');
        }
    }
    let out = out.split_whitespace().collect::<Vec<_>>().join(" ");
    if out.chars().count() <= MAX_SPOKEN_CHARS {
        return out;
    }
    let cut: String = out.chars().take(MAX_SPOKEN_CHARS).collect();
    match cut.rfind(['.', '!', '?']) {
        Some(i) if i > MAX_SPOKEN_CHARS / 3 => cut[..=i].to_string(),
        _ => cut,
    }
}

/// Request TTS Fish Audio. Respons berupa audio biner, jadi dikirim lewat fetch di UI.
pub fn build_fish_tts_request(cfg: &TtsConfig, voice: &Voice, text: &str) -> HttpRequest {
    let model = if cfg.cloud_model.trim().is_empty() { FISH_FREE_MODEL } else { cfg.cloud_model.trim() };
    let body = json!({
        "text": text,
        "reference_id": voice.cloud_id.trim(),
        "format": "mp3",
        "prosody": {"speed": voice.rate.clamp(0.5, 2.0)},
    });
    HttpRequest {
        method: Method::Post,
        url: format!("{FISH_BASE}/v1/tts"),
        headers: vec![
            ("Authorization".into(), format!("Bearer {}", cfg.cloud_key.trim())),
            ("Content-Type".into(), "application/json".into()),
            ("model".into(), model.to_string()),
        ],
        body: Some(body.to_string()),
    }
}

/// ID model dari respons pembuatan model suara (`_id`).
pub fn parse_fish_model_id(body: &str) -> Result<String, AiError> {
    let v: Value = serde_json::from_str(body).map_err(|e| AiError::Parse(e.to_string()))?;
    v.get("_id")
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| AiError::Parse("respons tanpa _id".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speakable_strips_markdown_code_and_links() {
        let t = "# Judul\n\nIni **tebal** dan [tautan](https://x.test/a).\n```rust\nfn x() {}\n```\n- butir satu\n";
        assert_eq!(speakable(t), "Judul Ini tebal dan tautan. butir satu");
    }

    #[test]
    fn speakable_cuts_long_text_at_sentence() {
        let long = "Kalimat pendek. ".repeat(100);
        let s = speakable(&long);
        assert!(s.chars().count() <= MAX_SPOKEN_CHARS);
        assert!(s.ends_with('.'));
    }

    #[test]
    fn voice_falls_back_to_device_without_clone_or_key() {
        let mut cfg = TtsConfig::default();
        let mut v = Voice { engine: Engine::Cloud, ..Voice::default() };
        assert_eq!(v.effective_engine(&cfg), Engine::Device);
        v.cloud_id = "abc".into();
        assert_eq!(v.effective_engine(&cfg), Engine::Device);
        cfg.cloud_key = "k".into();
        assert_eq!(v.effective_engine(&cfg), Engine::Cloud);
    }

    #[test]
    fn per_agent_voice_overrides_default_and_is_clamped() {
        let mut cfg = TtsConfig::default();
        cfg.voices.insert("writer".into(), Voice { rate: 9.0, pitch: -1.0, ..Voice::default() });
        let v = cfg.voice_for("writer");
        assert_eq!((v.rate, v.pitch), (2.0, 0.0));
        assert_eq!(cfg.voice_for("other"), Voice::default());
    }

    #[test]
    fn fish_request_has_model_header_and_reference() {
        let mut cfg = TtsConfig::default();
        cfg.cloud_key = " k ".into();
        let v = Voice { engine: Engine::Cloud, cloud_id: "vid".into(), ..Voice::default() };
        let r = build_fish_tts_request(&cfg, &v, "halo");
        assert_eq!(r.url, "https://api.fish.audio/v1/tts");
        assert!(r.headers.contains(&("Authorization".into(), "Bearer k".into())));
        assert!(r.headers.contains(&("model".into(), FISH_FREE_MODEL.into())));
        let body: Value = serde_json::from_str(r.body.as_deref().unwrap()).unwrap();
        assert_eq!(body["reference_id"], "vid");
        assert_eq!(body["text"], "halo");
    }

    #[test]
    fn parses_model_id_or_errors() {
        assert_eq!(parse_fish_model_id(r#"{"_id":"m1","state":"trained"}"#).unwrap(), "m1");
        assert!(parse_fish_model_id(r#"{"x":1}"#).is_err());
    }

    #[test]
    fn config_tolerates_missing_fields() {
        let c: TtsConfig = serde_json::from_str("{}").unwrap();
        assert_eq!(c, TtsConfig::default());
    }
}
