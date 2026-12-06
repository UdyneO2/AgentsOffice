//! Failover lintas provider: bila satu model kehabisan kuota atau error, otomatis pindah
//! ke model/provider berikutnya dalam rantai. Link yang gagal didinginkan (cooldown) supaya
//! tidak dicoba terus; cooldown disimpan agar bertahan antar sesi.

use crate::ai::{self, AiError, AssistantReply, Backend, ChatTurn, HttpClient};
use crate::model::{Provider, Settings, Turn};
use crate::tools::ToolSpec;
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::BTreeMap;

const MINUTE: u64 = 60_000;
const HOUR: u64 = 60 * MINUTE;
const DAY: u64 = 24 * HOUR;
/// Model yang dicoba per provider sebelum pindah provider.
const PER_PROVIDER: usize = 3;

/// Satu mata rantai: provider + model.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub provider: Provider,
    pub model: String,
}

impl Link {
    pub fn new(provider: Provider, model: impl Into<String>) -> Self {
        Link { provider, model: model.into() }
    }
    pub fn label(&self) -> String {
        format!("{} / {}", self.provider.label(), self.model)
    }
}

/// Daftar link yang sedang "didinginkan" sampai waktu tertentu (ms epoch).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Cooldowns {
    until: BTreeMap<String, u64>,
}

fn link_key(l: &Link) -> String {
    format!("{}|{}", l.provider.id(), l.model)
}
fn provider_key(p: Provider) -> String {
    format!("{}|*", p.id())
}

impl Cooldowns {
    pub fn is_cooling(&self, l: &Link, now: u64) -> bool {
        let hot = |k: String| self.until.get(&k).is_some_and(|&t| t > now);
        hot(link_key(l)) || hot(provider_key(l.provider))
    }
    pub fn cool_link(&mut self, l: &Link, until: u64) {
        let e = self.until.entry(link_key(l)).or_insert(0);
        *e = (*e).max(until);
    }
    pub fn cool_provider(&mut self, p: Provider, until: u64) {
        let e = self.until.entry(provider_key(p)).or_insert(0);
        *e = (*e).max(until);
    }
    /// Buang entri yang sudah lewat.
    pub fn prune(&mut self, now: u64) {
        self.until.retain(|_, &mut t| t > now);
    }
    /// Waktu paling cepat salah satu entri selesai didinginkan.
    pub fn soonest(&self, now: u64) -> Option<u64> {
        self.until.values().copied().filter(|&t| t > now).min()
    }
    pub fn is_empty(&self) -> bool {
        self.until.is_empty()
    }
    /// Jumlah entri yang masih didinginkan.
    pub fn active(&self, now: u64) -> usize {
        self.until.values().filter(|&&t| t > now).count()
    }
    pub fn clear(&mut self) {
        self.until.clear();
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    Link,
    Provider,
}

/// Menit sampai tengah malam UTC berikutnya (kuota harian umumnya reset di sekitar itu).
fn until_next_utc_day(now: u64) -> u64 {
    (now / DAY + 1) * DAY
}

fn looks_daily(msg: &str) -> bool {
    let m = msg.to_lowercase();
    m.contains("daily")
        || m.contains("per day")
        || m.contains("tpd")
        || m.contains("rpd")
        || (m.contains("day") && (m.contains("quota") || m.contains("limit") || m.contains("exhaust")))
}

/// Menilai error: apakah harus pindah, dan seberapa lama link/provider didinginkan.
/// `None` berarti error ini bukan alasan pindah (hentikan dan laporkan).
pub fn classify(err: &AiError, now: u64) -> Option<(Scope, u64)> {
    match err {
        AiError::Http { code: 429, message } => {
            if looks_daily(message) {
                Some((Scope::Link, until_next_utc_day(now).max(now + 5 * MINUTE)))
            } else {
                Some((Scope::Link, now + MINUTE))
            }
        }
        AiError::Http { code: 402, .. } => Some((Scope::Provider, now + 6 * HOUR)),
        AiError::Http { code: 401 | 403, .. } => Some((Scope::Provider, now + HOUR)),
        AiError::Http { code: 404, .. } => Some((Scope::Link, now + 6 * HOUR)),
        AiError::Http { code: 400, .. } => Some((Scope::Link, now + 10 * MINUTE)),
        AiError::Http { code: 408 | 500 | 502 | 503 | 504, .. } => Some((Scope::Link, now + 2 * MINUTE)),
        AiError::Http { .. } => None,
        AiError::Network(_) => Some((Scope::Provider, now + 30_000)),
        AiError::Empty(_) | AiError::Parse(_) => Some((Scope::Link, now + 5 * MINUTE)),
        AiError::NoModel | AiError::Unavailable | AiError::Exhausted(_) => None,
    }
}

fn push_model(out: &mut Vec<String>, m: &str) {
    let m = m.trim();
    if !m.is_empty() && !out.iter().any(|x| x == m) {
        out.push(m.to_string());
    }
}

fn models_for(settings: &Settings, p: Provider, first: Option<&str>) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    if let Some(f) = first {
        push_model(&mut out, f);
    }
    push_model(&mut out, settings.model(p));
    if settings.fallback {
        for m in settings.models(p) {
            if out.len() >= PER_PROVIDER {
                break;
            }
            push_model(&mut out, m);
        }
    }
    if out.is_empty() {
        for m in p.starter_models() {
            push_model(&mut out, m);
        }
    }
    out.truncate(PER_PROVIDER.max(1));
    out
}

/// Menyusun rantai: pilihan utama dulu, lalu provider lain yang siap menurut urutan Pengaturan.
/// Bila `auto_switch` mati, hanya provider utama (perilaku lama).
pub fn build_chain(settings: &Settings, primary: Option<(Provider, String)>) -> Vec<Link> {
    let mut out: Vec<Link> = vec![];
    let add = |out: &mut Vec<Link>, p: Provider, models: Vec<String>| {
        for m in models {
            let l = Link::new(p, m);
            if !out.contains(&l) {
                out.push(l);
            }
        }
    };
    let first = primary.as_ref().map(|(p, _)| *p);
    if let Some((p, m)) = &primary {
        add(&mut out, *p, models_for(settings, *p, Some(m)));
    }
    if !settings.auto_switch {
        return out;
    }
    for p in settings.chain_order() {
        if Some(p) == first || !settings.is_ready(p) {
            continue;
        }
        add(&mut out, p, models_for(settings, p, None));
    }
    out
}

/// Pilihan utama yang benar-benar bisa dipakai: yang diminta bila siap, selain itu
/// (dan `auto_switch` aktif) link pertama rantai. `None` bila tidak ada yang siap.
pub fn pick_primary(settings: &Settings, preferred: (Provider, String)) -> Option<(Provider, String)> {
    let (p, m) = &preferred;
    if settings.is_ready(*p) && !m.trim().is_empty() {
        return Some(preferred);
    }
    if !settings.auto_switch {
        return None;
    }
    build_chain(settings, None).into_iter().next().map(|l| (l.provider, l.model))
}

/// Mesin failover untuk satu sesi kerja. Menyimpan cooldown dan catatan perpindahan.
pub struct Failover<'a> {
    pub settings: &'a Settings,
    cooldowns: RefCell<Cooldowns>,
    now_ms: u64,
    notes: RefCell<Vec<String>>,
}

impl<'a> Failover<'a> {
    pub fn new(settings: &'a Settings, cooldowns: Cooldowns, now_ms: u64) -> Self {
        let mut c = cooldowns;
        c.prune(now_ms);
        Failover { settings, cooldowns: RefCell::new(c), now_ms, notes: RefCell::new(vec![]) }
    }

    /// Cooldown terbaru untuk disimpan setelah selesai.
    pub fn cooldowns(&self) -> Cooldowns {
        self.cooldowns.borrow().clone()
    }

    /// Catatan perpindahan sejak panggilan terakhir (untuk ditampilkan di UI).
    pub fn take_notes(&self) -> Vec<String> {
        std::mem::take(&mut *self.notes.borrow_mut())
    }

    fn candidates(&self, primary: Option<(Provider, String)>) -> Vec<Link> {
        let chain = build_chain(self.settings, primary);
        let cd = self.cooldowns.borrow();
        let ready: Vec<Link> = chain.iter().filter(|l| !cd.is_cooling(l, self.now_ms)).cloned().collect();
        // Semua sedang didinginkan: coba lagi dari awal, siapa tahu kuota sudah pulih.
        if ready.is_empty() {
            chain
        } else {
            ready
        }
    }

    /// Mencatat kegagalan; `true` bila harus lanjut ke link berikutnya.
    fn failed(&self, link: &Link, err: &AiError, next: Option<&Link>) -> bool {
        let Some((scope, until)) = classify(err, self.now_ms) else { return false };
        {
            let mut cd = self.cooldowns.borrow_mut();
            match scope {
                Scope::Link => cd.cool_link(link, until),
                Scope::Provider => cd.cool_provider(link.provider, until),
            }
        }
        let why = match err {
            AiError::Http { code: 429, .. } => "kuota/limit habis".to_string(),
            AiError::Http { code, .. } => format!("HTTP {code}"),
            AiError::Network(_) => "tidak terhubung".to_string(),
            AiError::Empty(_) => "jawaban kosong".to_string(),
            _ => "error".to_string(),
        };
        if let Some(n) = next {
            self.notes.borrow_mut().push(format!("{}: {why}, pindah ke {}", link.label(), n.label()));
        }
        true
    }

    fn give_up(&self, tried: usize, last: Option<AiError>) -> AiError {
        match last {
            Some(e) if tried <= 1 => e,
            Some(e) => {
                let wait = self
                    .cooldowns
                    .borrow()
                    .soonest(self.now_ms)
                    .map(|t| format!(" Coba lagi sekitar {} menit lagi.", (t.saturating_sub(self.now_ms) / MINUTE).max(1)))
                    .unwrap_or_default();
                AiError::Exhausted(format!("Terakhir: {e}.{wait}"))
            }
            None => AiError::NoModel,
        }
    }

    /// Chat teks biasa dengan failover. Mengembalikan link yang akhirnya menjawab.
    pub async fn chat<C: HttpClient>(
        &self,
        client: &C,
        primary: Option<(Provider, String)>,
        system: &str,
        turns: &[Turn],
    ) -> Result<(Link, String), AiError> {
        let links = self.candidates(primary);
        let (mut last, mut tried) = (None, 0usize);
        for (i, link) in links.iter().enumerate() {
            let (key, base) = (self.settings.api_key(link.provider).to_string(), self.settings.base_url(link.provider));
            let b = Backend { provider: link.provider, api_key: &key, base_url: &base };
            tried += 1;
            match ai::chat(client, &b, &link.model, system, turns).await {
                Ok(text) => return Ok((link.clone(), text)),
                Err(e) => {
                    if !self.failed(link, &e, links.get(i + 1)) {
                        return Err(e);
                    }
                    last = Some(e);
                }
            }
        }
        Err(self.give_up(tried, last))
    }

    /// Chat dengan tool dan failover.
    pub async fn chat_tools<C: HttpClient>(
        &self,
        client: &C,
        primary: Option<(Provider, String)>,
        system: &str,
        turns: &[ChatTurn],
        tools: &[ToolSpec],
    ) -> Result<(Link, AssistantReply), AiError> {
        let links = self.candidates(primary);
        let (mut last, mut tried) = (None, 0usize);
        for (i, link) in links.iter().enumerate() {
            let (key, base) = (self.settings.api_key(link.provider).to_string(), self.settings.base_url(link.provider));
            let b = Backend { provider: link.provider, api_key: &key, base_url: &base };
            tried += 1;
            match ai::chat_tools(client, &b, &link.model, system, turns, tools).await {
                Ok(r) => return Ok((link.clone(), r)),
                Err(e) => {
                    if !self.failed(link, &e, links.get(i + 1)) {
                        return Err(e);
                    }
                    last = Some(e);
                }
            }
        }
        Err(self.give_up(tried, last))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::testing::MockClient;
    use crate::ai::HttpResponse;
    use futures::executor::block_on;

    const OK: &str = r#"{"choices":[{"message":{"content":"halo"}}]}"#;
    const NOW: u64 = 1_000_000;

    fn http(code: u16, msg: &str) -> Result<HttpResponse, AiError> {
        Ok(HttpResponse { status: code, body: format!(r#"{{"error":{{"message":"{msg}"}}}}"#) })
    }

    fn settings() -> Settings {
        let mut s = Settings::default();
        s.provider = Provider::Groq;
        s.config_mut(Provider::Groq).api_key = "g".into();
        s.config_mut(Provider::Groq).model = "g-main".into();
        s.config_mut(Provider::Cerebras).api_key = "c".into();
        s.config_mut(Provider::Cerebras).model = "c-main".into();
        s
    }

    fn turns() -> Vec<Turn> {
        vec![Turn::user("hai")]
    }

    #[test]
    fn chain_puts_primary_first_then_ready_providers_only() {
        let mut s = settings();
        s.config_mut(Provider::Ollama).model = "llama3".into();
        let chain = build_chain(&s, Some((Provider::Groq, "g-main".into())));
        assert_eq!(chain[0], Link::new(Provider::Groq, "g-main"));
        assert!(chain.iter().any(|l| l.provider == Provider::Cerebras && l.model == "c-main"));
        // Mistral tanpa key tidak ikut; Pollinations tanpa key ikut.
        assert!(!chain.iter().any(|l| l.provider == Provider::Mistral));
        assert!(chain.iter().any(|l| l.provider == Provider::Pollinations));
        // Cloudflare butuh account id di base URL.
        assert!(!chain.iter().any(|l| l.provider == Provider::Cloudflare));
        // Lokal ada di belakang cloud.
        let pos = |p| chain.iter().position(|l| l.provider == p);
        assert!(pos(Provider::Ollama).is_some());
        assert!(pos(Provider::Cerebras) < pos(Provider::Ollama));
    }

    #[test]
    fn pick_primary_falls_back_to_first_ready_link() {
        let mut s = settings();
        assert_eq!(pick_primary(&s, (Provider::Groq, "x".into())), Some((Provider::Groq, "x".into())));
        // Mistral tanpa key: pindah ke link pertama rantai (Groq di urutan bawaan).
        let got = pick_primary(&s, (Provider::Mistral, "m".into())).unwrap();
        assert_eq!(got.0, Provider::Groq);
        s.auto_switch = false;
        assert_eq!(pick_primary(&s, (Provider::Mistral, "m".into())), None);
    }

    #[test]
    fn auto_switch_off_keeps_only_primary_provider() {
        let mut s = settings();
        s.auto_switch = false;
        let chain = build_chain(&s, Some((Provider::Groq, "g-main".into())));
        assert!(chain.iter().all(|l| l.provider == Provider::Groq));
    }

    #[test]
    fn user_order_wins_and_cached_models_are_capped() {
        let mut s = settings();
        s.chain = vec![Provider::Cerebras];
        s.config_mut(Provider::Cerebras).models = vec!["a".into(), "b".into(), "c".into(), "d".into()];
        let chain = build_chain(&s, Some((Provider::Groq, "g-main".into())));
        let cer: Vec<_> = chain.iter().filter(|l| l.provider == Provider::Cerebras).collect();
        assert_eq!(cer.len(), PER_PROVIDER);
        assert_eq!(cer[0].model, "c-main");
    }

    #[test]
    fn rate_limit_switches_to_next_provider_and_cools_down() {
        let s = settings();
        let fo = Failover::new(&s, Cooldowns::default(), NOW);
        // Groq: 3 model (g-main + starter tidak ikut karena model sudah ada) -> 1 link; lalu Cerebras menjawab.
        let c = MockClient::new(vec![http(429, "Rate limit reached"), MockClient::ok(OK)]);
        let (link, text) = block_on(fo.chat(&c, Some((Provider::Groq, "g-main".into())), "S", &turns())).unwrap();
        assert_eq!(text, "halo");
        assert_eq!(link.provider, Provider::Cerebras);
        let seen = c.seen.borrow();
        assert!(seen[0].url.starts_with("https://api.groq.com"));
        assert!(seen[1].url.starts_with("https://api.cerebras.ai"));
        assert!(fo.cooldowns().is_cooling(&Link::new(Provider::Groq, "g-main"), NOW + 1000));
        assert_eq!(fo.take_notes().len(), 1);
    }

    #[test]
    fn cooled_links_are_skipped_next_time() {
        let s = settings();
        let mut cd = Cooldowns::default();
        cd.cool_link(&Link::new(Provider::Groq, "g-main"), NOW + 60_000);
        let fo = Failover::new(&s, cd, NOW);
        let c = MockClient::new(vec![MockClient::ok(OK)]);
        let (link, _) = block_on(fo.chat(&c, Some((Provider::Groq, "g-main".into())), "S", &turns())).unwrap();
        assert_eq!(link.provider, Provider::Cerebras);
        assert_eq!(c.seen.borrow().len(), 1);
    }

    #[test]
    fn daily_quota_cools_until_next_utc_day() {
        let e = AiError::Http { code: 429, message: "You exceeded your daily quota".into() };
        let (_, until) = classify(&e, NOW).unwrap();
        assert_eq!(until, DAY);
        let rpm = AiError::Http { code: 429, message: "Too many requests".into() };
        assert_eq!(classify(&rpm, NOW).unwrap().1, NOW + MINUTE);
    }

    #[test]
    fn bad_key_cools_whole_provider_and_moves_on() {
        let s = settings();
        let fo = Failover::new(&s, Cooldowns::default(), NOW);
        let c = MockClient::new(vec![http(401, "bad key"), MockClient::ok(OK)]);
        block_on(fo.chat(&c, Some((Provider::Groq, "g-main".into())), "S", &turns())).unwrap();
        assert!(fo.cooldowns().is_cooling(&Link::new(Provider::Groq, "anything"), NOW + 1));
    }

    #[test]
    fn all_failing_reports_exhausted_with_wait_hint() {
        let mut s = settings();
        s.chain = vec![Provider::Cerebras];
        s.config_mut(Provider::Groq).models = vec![];
        let fo = Failover::new(&s, Cooldowns::default(), NOW);
        let n = build_chain(&s, Some((Provider::Groq, "g-main".into()))).len();
        let c = MockClient::new((0..n).map(|_| http(429, "Rate limit")).collect());
        let err = block_on(fo.chat(&c, Some((Provider::Groq, "g-main".into())), "S", &turns())).unwrap_err();
        match err {
            AiError::Exhausted(m) => assert!(m.contains("menit")),
            other => panic!("harusnya Exhausted, dapat {other:?}"),
        }
    }

    #[test]
    fn single_link_failure_keeps_original_error() {
        let mut s = Settings::default();
        s.auto_switch = false;
        s.config_mut(Provider::Groq).api_key = "g".into();
        s.config_mut(Provider::Groq).model = "only".into();
        s.fallback = false;
        let fo = Failover::new(&s, Cooldowns::default(), NOW);
        let c = MockClient::new(vec![http(429, "limit")]);
        let err = block_on(fo.chat(&c, Some((Provider::Groq, "only".into())), "S", &turns())).unwrap_err();
        assert!(matches!(err, AiError::Http { code: 429, .. }));
    }

    #[test]
    fn unretryable_error_stops_immediately() {
        let s = settings();
        let fo = Failover::new(&s, Cooldowns::default(), NOW);
        let c = MockClient::new(vec![http(422, "bad request body")]);
        let err = block_on(fo.chat(&c, Some((Provider::Groq, "g-main".into())), "S", &turns())).unwrap_err();
        assert!(matches!(err, AiError::Http { code: 422, .. }));
        assert_eq!(c.seen.borrow().len(), 1);
    }

    #[test]
    fn when_everything_is_cooling_it_tries_again_anyway() {
        let mut s = settings();
        s.auto_switch = false;
        s.fallback = false;
        let mut cd = Cooldowns::default();
        cd.cool_provider(Provider::Groq, NOW + HOUR);
        let fo = Failover::new(&s, cd, NOW);
        let c = MockClient::new(vec![MockClient::ok(OK)]);
        assert!(block_on(fo.chat(&c, Some((Provider::Groq, "g-main".into())), "S", &turns())).is_ok());
    }

    #[test]
    fn cooldowns_roundtrip_json_and_prune() {
        let mut cd = Cooldowns::default();
        cd.cool_link(&Link::new(Provider::Groq, "m"), NOW + 10);
        cd.cool_provider(Provider::Mistral, NOW - 10);
        let back: Cooldowns = serde_json::from_str(&serde_json::to_string(&cd).unwrap()).unwrap();
        assert_eq!(back, cd);
        let mut p = back;
        assert_eq!(p.active(NOW), 1);
        p.prune(NOW);
        assert_eq!(p.soonest(NOW), Some(NOW + 10));
    }
}
