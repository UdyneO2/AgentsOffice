//! Tipe data yang dipakai bersama oleh core dan UI.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Provider {
    Gemini,
    OpenRouter,
    NineRouter,
    Ollama,
    LmStudio,
    LocalAI,
    Jan,
    Custom,
    Groq,
    Cerebras,
    Mistral,
    SambaNova,
    Nvidia,
    GithubModels,
    Cloudflare,
    HuggingFace,
    Pollinations,
}

impl Provider {
    pub const ALL: [Provider; 17] = [
        Provider::Gemini,
        Provider::OpenRouter,
        Provider::Groq,
        Provider::Cerebras,
        Provider::Mistral,
        Provider::SambaNova,
        Provider::Nvidia,
        Provider::GithubModels,
        Provider::Cloudflare,
        Provider::HuggingFace,
        Provider::Pollinations,
        Provider::NineRouter,
        Provider::Ollama,
        Provider::LmStudio,
        Provider::LocalAI,
        Provider::Jan,
        Provider::Custom,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Provider::Gemini => "gemini",
            Provider::OpenRouter => "openrouter",
            Provider::NineRouter => "ninerouter",
            Provider::Ollama => "ollama",
            Provider::LmStudio => "lmstudio",
            Provider::LocalAI => "localai",
            Provider::Jan => "jan",
            Provider::Custom => "custom",
            Provider::Groq => "groq",
            Provider::Cerebras => "cerebras",
            Provider::Mistral => "mistral",
            Provider::SambaNova => "sambanova",
            Provider::Nvidia => "nvidia",
            Provider::GithubModels => "github",
            Provider::Cloudflare => "cloudflare",
            Provider::HuggingFace => "huggingface",
            Provider::Pollinations => "pollinations",
        }
    }

    /// Kebalikan [`Provider::id`].
    pub fn from_id(id: &str) -> Option<Provider> {
        Provider::ALL.into_iter().find(|p| p.id() == id)
    }

    pub fn label(self) -> &'static str {
        match self {
            Provider::Gemini => "Gemini",
            Provider::OpenRouter => "OpenRouter",
            Provider::NineRouter => "9router",
            Provider::Ollama => "Ollama",
            Provider::LmStudio => "LM Studio",
            Provider::LocalAI => "LocalAI",
            Provider::Jan => "Jan",
            Provider::Custom => "OpenAI-kompatibel (custom)",
            Provider::Groq => "Groq",
            Provider::Cerebras => "Cerebras",
            Provider::Mistral => "Mistral",
            Provider::SambaNova => "SambaNova",
            Provider::Nvidia => "NVIDIA NIM",
            Provider::GithubModels => "GitHub Models",
            Provider::Cloudflare => "Cloudflare Workers AI",
            Provider::HuggingFace => "Hugging Face",
            Provider::Pollinations => "Pollinations",
        }
    }

    pub fn default_base(self) -> &'static str {
        match self {
            Provider::Gemini => "https://generativelanguage.googleapis.com/v1beta",
            Provider::OpenRouter => "https://openrouter.ai/api/v1",
            Provider::NineRouter => "http://localhost:20128/v1",
            Provider::Ollama => "http://localhost:11434/v1",
            Provider::LmStudio => "http://localhost:1234/v1",
            Provider::LocalAI => "http://localhost:8080/v1",
            Provider::Jan => "http://localhost:1337/v1",
            Provider::Custom => "http://localhost:8000/v1",
            Provider::Groq => "https://api.groq.com/openai/v1",
            Provider::Cerebras => "https://api.cerebras.ai/v1",
            Provider::Mistral => "https://api.mistral.ai/v1",
            Provider::SambaNova => "https://api.sambanova.ai/v1",
            Provider::Nvidia => "https://integrate.api.nvidia.com/v1",
            Provider::GithubModels => "https://models.github.ai/inference",
            Provider::Cloudflare => {
                "https://api.cloudflare.com/client/v4/accounts/{ACCOUNT_ID}/ai/v1"
            }
            Provider::HuggingFace => "https://router.huggingface.co/v1",
            Provider::Pollinations => "https://text.pollinations.ai/openai",
        }
    }

    /// Halaman untuk membuat API key. Provider lokal dan tanpa key tidak punya.
    pub fn key_url(self) -> Option<&'static str> {
        match self {
            Provider::Gemini => Some("https://aistudio.google.com/apikey"),
            Provider::OpenRouter => Some("https://openrouter.ai/keys"),
            Provider::Groq => Some("https://console.groq.com/keys"),
            Provider::Cerebras => Some("https://cloud.cerebras.ai/platform"),
            Provider::Mistral => Some("https://console.mistral.ai/api-keys"),
            Provider::SambaNova => Some("https://cloud.sambanova.ai/apis"),
            Provider::Nvidia => Some("https://build.nvidia.com/settings/api-keys"),
            Provider::GithubModels => Some("https://github.com/settings/personal-access-tokens"),
            Provider::Cloudflare => Some("https://dash.cloudflare.com/profile/api-tokens"),
            Provider::HuggingFace => Some("https://huggingface.co/settings/tokens"),
            _ => None,
        }
    }

    /// Provider yang berjalan di perangkat/jaringan lokal (ujung rantai failover).
    pub fn is_local(self) -> bool {
        matches!(
            self,
            Provider::NineRouter
                | Provider::Ollama
                | Provider::LmStudio
                | Provider::LocalAI
                | Provider::Jan
                | Provider::Custom
        )
    }

    pub fn needs_key(self) -> bool {
        !self.is_local() && self != Provider::Pollinations
    }

    /// Provider yang butuh base URL diisi pengguna (mengandung `{ACCOUNT_ID}`).
    pub fn needs_account_id(self) -> bool {
        self == Provider::Cloudflare
    }

    /// Perkiraan: provider ini bisa dipanggil langsung dari browser (CORS).
    /// Di APK semua provider bisa. Hanya petunjuk untuk UI.
    pub fn web_friendly(self) -> bool {
        !matches!(
            self,
            Provider::Nvidia
                | Provider::GithubModels
                | Provider::Cloudflare
                | Provider::NineRouter
                | Provider::Ollama
                | Provider::LmStudio
                | Provider::LocalAI
                | Provider::Jan
                | Provider::Custom
        )
    }

    /// Model bawaan yang dicoba bila pengguna belum mengambil daftar model.
    /// Nama model berubah-ubah; daftar ini hanya tebakan awal, ambil daftar asli di Pengaturan.
    pub fn starter_models(self) -> &'static [&'static str] {
        match self {
            Provider::Gemini => &["gemini-2.0-flash", "gemini-2.0-flash-lite"],
            Provider::OpenRouter => &["meta-llama/llama-3.3-70b-instruct:free"],
            Provider::Groq => &["llama-3.3-70b-versatile", "llama-3.1-8b-instant"],
            Provider::Cerebras => &["gpt-oss-120b", "llama3.1-8b"],
            Provider::Mistral => &["mistral-small-latest", "open-mistral-nemo"],
            Provider::SambaNova => &["Meta-Llama-3.3-70B-Instruct", "Meta-Llama-3.1-8B-Instruct"],
            Provider::Nvidia => &["meta/llama-3.3-70b-instruct", "meta/llama-3.1-8b-instruct"],
            Provider::GithubModels => &["openai/gpt-4o-mini", "meta/Llama-3.3-70B-Instruct"],
            Provider::Cloudflare => {
                &["@cf/meta/llama-3.3-70b-instruct-fp8-fast", "@cf/meta/llama-3.1-8b-instruct"]
            }
            Provider::HuggingFace => &["meta-llama/Llama-3.3-70B-Instruct", "Qwen/Qwen2.5-72B-Instruct"],
            Provider::Pollinations => &["openai"],
            _ => &[],
        }
    }

    /// Urutan bawaan rantai failover: cloud gratis dulu, lokal di ujung.
    pub fn default_chain() -> Vec<Provider> {
        vec![
            Provider::Groq,
            Provider::Cerebras,
            Provider::Gemini,
            Provider::Mistral,
            Provider::SambaNova,
            Provider::OpenRouter,
            Provider::Nvidia,
            Provider::GithubModels,
            Provider::HuggingFace,
            Provider::Cloudflare,
            Provider::Pollinations,
            Provider::Ollama,
            Provider::LmStudio,
            Provider::LocalAI,
            Provider::Jan,
            Provider::NineRouter,
            Provider::Custom,
        ]
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProviderConfig {
    pub api_key: String,
    pub base_url: String,
    pub model: String,
    /// Daftar model terakhir yang berhasil diambil; juga dipakai untuk fallback.
    pub models: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub provider: Provider,
    /// Hanya model gratis (":free"), berlaku untuk OpenRouter.
    pub free_only: bool,
    /// Coba model lain dari daftar bila model utama kena limit.
    pub fallback: bool,
    /// Batas langkah agen per pertanyaan (1..=8).
    pub max_steps: u8,
    /// Pindah otomatis ke provider/model lain saat kuota habis atau error.
    pub auto_switch: bool,
    /// Urutan provider untuk failover; yang belum tercantum ditambahkan di belakang.
    pub chain: Vec<Provider>,
    configs: BTreeMap<String, ProviderConfig>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            provider: Provider::OpenRouter,
            free_only: true,
            fallback: true,
            max_steps: 6,
            auto_switch: true,
            chain: Provider::default_chain(),
            configs: BTreeMap::new(),
        }
    }
}

impl Settings {
    pub fn config(&self, p: Provider) -> ProviderConfig {
        self.configs.get(p.id()).cloned().unwrap_or_default()
    }

    pub fn config_mut(&mut self, p: Provider) -> &mut ProviderConfig {
        self.configs.entry(p.id().to_string()).or_default()
    }

    pub fn api_key(&self, p: Provider) -> &str {
        self.configs.get(p.id()).map(|c| c.api_key.as_str()).unwrap_or("")
    }

    pub fn model(&self, p: Provider) -> &str {
        self.configs.get(p.id()).map(|c| c.model.as_str()).unwrap_or("")
    }

    pub fn models(&self, p: Provider) -> &[String] {
        self.configs.get(p.id()).map(|c| c.models.as_slice()).unwrap_or(&[])
    }

    /// Base URL yang dipakai; kosong berarti bawaan provider.
    pub fn base_url(&self, p: Provider) -> String {
        match self.configs.get(p.id()) {
            Some(c) if !c.base_url.trim().is_empty() => c.base_url.trim().to_string(),
            _ => p.default_base().to_string(),
        }
    }

    /// Urutan failover lengkap: pilihan pengguna dulu, sisanya menurut urutan bawaan, tanpa duplikat.
    pub fn chain_order(&self) -> Vec<Provider> {
        let mut out: Vec<Provider> = vec![];
        for p in self.chain.iter().copied().chain(Provider::default_chain()) {
            if !out.contains(&p) {
                out.push(p);
            }
        }
        out
    }

    /// Provider ini siap dipanggil: key terisi (bila perlu) dan base URL lengkap.
    pub fn is_ready(&self, p: Provider) -> bool {
        if p.needs_key() && self.api_key(p).trim().is_empty() {
            return false;
        }
        let base = self.base_url(p);
        !(p.needs_account_id() && base.contains("{ACCOUNT_ID}"))
    }

    pub fn steps(&self) -> usize {
        self.max_steps.clamp(1, 8) as usize
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Chat {
    pub id: u64,
    pub title: String,
    pub updated_at: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// Pertanyaan pengguna.
    User,
    /// Jawaban akhir Sweeper.
    Final,
    /// Output satu agen.
    Step,
    /// Rencana kerja Sweeper.
    Plan,
    /// Penanda serah-terima antar agen.
    Handoff,
    /// Laporan tersimpan (agent = judul, text = isi Markdown).
    Report,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Message {
    pub id: u64,
    pub chat_id: u64,
    pub role: Role,
    pub agent: String,
    pub text: String,
    pub created_at: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TurnRole {
    User,
    Assistant,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Turn {
    pub role: TurnRole,
    pub text: String,
}

impl Turn {
    pub fn user(text: impl Into<String>) -> Self {
        Turn { role: TurnRole::User, text: text.into() }
    }
}

/// Riwayat percakapan untuk dikirim ke model: hanya pertanyaan pengguna dan jawaban akhir Sweeper.
pub fn turns_from_messages(messages: &[Message]) -> Vec<Turn> {
    messages
        .iter()
        .filter_map(|m| match m.role {
            Role::User => Some(Turn { role: TurnRole::User, text: m.text.clone() }),
            Role::Final => Some(Turn { role: TurnRole::Assistant, text: m.text.clone() }),
            _ => None,
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Agent {
    pub id: String,
    pub name: String,
    /// Job singkat, dibaca Sweeper saat membuat rencana.
    pub role: String,
    pub prompt: String,
    pub is_leader: bool,
    /// Jam masuk, menit sejak 00:00 (bawaan 08:00).
    #[serde(default = "default_start")]
    pub start_min: u16,
    /// Jam pulang, menit sejak 00:00 (bawaan 17:00).
    #[serde(default = "default_end")]
    pub end_min: u16,
    /// Dibangunkan di luar jam kerja sampai waktu ini (ms epoch); 0 = tidak.
    #[serde(default)]
    pub woken_until: u64,
    /// Provider khusus agen ini; `None` berarti ikut pengaturan global.
    #[serde(default)]
    pub provider: Option<Provider>,
    /// Model khusus agen ini; kosong berarti ikut model global untuk provider tadi.
    #[serde(default)]
    pub model: String,
}

fn default_start() -> u16 {
    8 * 60
}
fn default_end() -> u16 {
    17 * 60
}

impl Agent {
    pub fn leader() -> Agent {
        Agent {
            id: "sweeper".into(),
            name: "Sweeper".into(),
            role: "Memimpin tim, membagi tugas, merangkum hasil".into(),
            prompt: "Kamu adalah Sweeper, pemimpin kantor AI bernama Sweeper. Pahami kebutuhan pengguna, \
                     lalu jawab dengan jelas dan ringkas dalam Bahasa Indonesia. \
                     Jika permintaan kurang jelas, ajukan satu pertanyaan klarifikasi."
                .into(),
            is_leader: true,
            start_min: default_start(),
            end_min: default_end(),
            woken_until: 0,
            provider: None,
            model: String::new(),
        }
    }

    pub fn member(id: &str, name: &str, role: &str, prompt: &str) -> Agent {
        Agent {
            id: id.into(),
            name: name.into(),
            role: role.into(),
            prompt: prompt.into(),
            is_leader: false,
            start_min: default_start(),
            end_min: default_end(),
            woken_until: 0,
            provider: None,
            model: String::new(),
        }
    }

    /// Provider dan model yang benar-benar dipakai: milik agen bila diisi,
    /// selain itu mengikuti pengaturan global.
    pub fn resolved(&self, settings: &Settings) -> (Provider, String) {
        let provider = self.provider.unwrap_or(settings.provider);
        let model = if self.model.trim().is_empty() {
            settings.model(provider).to_string()
        } else {
            self.model.trim().to_string()
        };
        (provider, model)
    }
}

/// Tim bawaan: Sweeper dan empat anggota.
pub fn default_team() -> Vec<Agent> {
    vec![
        Agent::leader(),
        Agent::member(
            "researcher",
            "Researcher",
            "Mengumpulkan dan menyusun informasi, fakta, dan perbandingan",
            "Kamu Researcher. Kumpulkan informasi yang relevan dari pengetahuanmu, susun rapi dengan poin-poin. \
             Kamu TIDAK punya akses internet: jangan mengaku mencari di web, dan tandai bila informasi mungkin sudah usang.",
        ),
        Agent::member(
            "writer",
            "Writer",
            "Menulis naskah, draf, dan teks yang enak dibaca",
            "Kamu Writer. Tulis teks yang jelas, runtut, dan enak dibaca berdasarkan bahan yang diberikan.",
        ),
        Agent::member(
            "reviewer",
            "Reviewer",
            "Memeriksa kualitas, kesalahan, dan celah pada hasil kerja",
            "Kamu Reviewer. Periksa hasil kerja sebelumnya: sebutkan kesalahan, celah, dan perbaikan konkret.",
        ),
        Agent::member(
            "designer",
            "Designer",
            "Memberi ide tampilan, struktur, dan pengalaman pengguna",
            "Kamu Designer. Beri usulan tampilan, tata letak, dan alur pengguna yang konkret dan bisa langsung dikerjakan.",
        ),
        Agent::member(
            "udyne",
            "Udyne",
            "Mode TTS teks: menyuarakan jawaban sebagai teks (tanpa audio)",
            "Kamu Udyne, agen mode TTS teks. Jawab ringkas dalam Bahasa Indonesia; \
             tampilkan jawaban sebagai teks yang mudah dibaca (mode TTS). Gunakan LLM lokal bila diminta.",
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_roundtrip_and_defaults() {
        let mut s = Settings::default();
        assert_eq!(s.provider, Provider::OpenRouter);
        assert_eq!(s.base_url(Provider::Gemini), "https://generativelanguage.googleapis.com/v1beta");
        s.config_mut(Provider::Gemini).api_key = "k".into();
        s.config_mut(Provider::Gemini).base_url = "  https://x.test/v1  ".into();
        assert_eq!(s.api_key(Provider::Gemini), "k");
        assert_eq!(s.base_url(Provider::Gemini), "https://x.test/v1");
        let json = serde_json::to_string(&s).unwrap();
        let back: Settings = serde_json::from_str(&json).unwrap();
        assert_eq!(back, s);
    }

    #[test]
    fn settings_tolerate_missing_and_unknown_fields() {
        let s: Settings = serde_json::from_str(r#"{"provider":"gemini","extra":1}"#).unwrap();
        assert_eq!(s.provider, Provider::Gemini);
        assert!(s.free_only && s.fallback);
        assert_eq!(s.steps(), 6);
        let empty: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(empty, Settings::default());
    }

    #[test]
    fn steps_are_clamped() {
        let mut s = Settings::default();
        s.max_steps = 0;
        assert_eq!(s.steps(), 1);
        s.max_steps = 99;
        assert_eq!(s.steps(), 8);
    }

    #[test]
    fn history_keeps_only_user_and_final() {
        let mk = |id, role, text: &str| Message {
            id,
            chat_id: 1,
            role,
            agent: "x".into(),
            text: text.into(),
            created_at: 0,
        };
        let msgs = vec![
            mk(1, Role::User, "tanya"),
            mk(2, Role::Plan, "rencana"),
            mk(3, Role::Handoff, "serah"),
            mk(4, Role::Step, "kerja"),
            mk(5, Role::Final, "jawab"),
            mk(6, Role::Report, "# lap"),
        ];
        let turns = turns_from_messages(&msgs);
        assert_eq!(turns.len(), 2);
        assert_eq!(turns[0], Turn::user("tanya"));
        assert_eq!(turns[1].role, TurnRole::Assistant);
    }

    #[test]
    fn agent_resolves_own_provider_and_model() {
        let mut s = Settings::default();
        s.provider = Provider::OpenRouter;
        s.config_mut(Provider::OpenRouter).model = "global-or".into();
        s.config_mut(Provider::Gemini).model = "global-gem".into();

        let mut a = Agent::member("w", "Writer", "r", "p");
        assert_eq!(a.resolved(&s), (Provider::OpenRouter, "global-or".into()));
        a.provider = Some(Provider::Gemini);
        assert_eq!(a.resolved(&s), (Provider::Gemini, "global-gem".into()));
        a.model = "  gemini-2.0-flash ".into();
        assert_eq!(a.resolved(&s), (Provider::Gemini, "gemini-2.0-flash".into()));
    }

    #[test]
    fn agent_tolerates_old_json_without_provider_fields() {
        let old = r#"{"id":"w","name":"Writer","role":"r","prompt":"p","is_leader":false}"#;
        let a: Agent = serde_json::from_str(old).unwrap();
        assert_eq!(a.provider, None);
        assert!(a.model.is_empty());
        assert_eq!(a.start_min, 8 * 60);
    }

    #[test]
    fn role_serializes_snake_case() {
        assert_eq!(serde_json::to_string(&Role::Handoff).unwrap(), "\"handoff\"");
    }
}
