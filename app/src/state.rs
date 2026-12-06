//! State global aplikasi dan aksi yang mengubahnya.

use crate::{platform, store, voice};
use dioxus::prelude::*;
use futures_channel::oneshot;
use sweeper_core::ai::Backend;
use sweeper_core::discussion;
use sweeper_core::failover::{pick_primary, Cooldowns, Failover};
use sweeper_core::http::ReqwestClient;
use sweeper_core::model::{turns_from_messages, Agent, Chat, Message, Role, Settings};
use sweeper_core::orchestrator::{self, Decision, Event, Gate, Run};
use sweeper_core::presence::{self, Clock, Status};
use sweeper_core::tts::TtsConfig;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Chat,
    Discussion,
    Team,
    Reports,
    Settings,
    /// Mode Mata: layar penuh, tanpa sidebar.
    Eyes,
}

#[derive(Clone, PartialEq)]
pub struct WakePrompt {
    pub agent: String,
    pub status: Status,
}

#[derive(Clone, Copy)]
pub struct AppState {
    pub tz_offset: Signal<i32>,
    pub tick: Signal<u64>,
    pub prompt: Signal<Option<WakePrompt>>,
    pub prompt_tx: Signal<Option<oneshot::Sender<Decision>>>,
    pub settings: Signal<Settings>,
    pub chats: Signal<Vec<Chat>>,
    pub messages: Signal<Vec<Message>>,
    /// Isi tab Diskusi (chat_id 0, tidak masuk riwayat Chat).
    pub discussion: Signal<Vec<Message>>,
    /// Pertanyaan terakhir yang gagal didiskusikan, untuk tombol "Lanjut di Chat".
    pub fallback: Signal<Option<String>>,
    pub agents: Signal<Vec<Agent>>,
    pub working: Signal<Option<String>>,
    pub selected_report: Signal<Option<u64>>,
    pub current: Signal<Option<u64>>,
    pub next_id: Signal<u64>,
    pub loaded: Signal<bool>,
    pub busy: Signal<bool>,
    pub page: Signal<Page>,
    pub sidebar_open: Signal<bool>,
    pub error: Signal<Option<String>>,
    /// Cooldown failover; disimpan agar bertahan antar sesi.
    pub cooldowns: Signal<Cooldowns>,
    pub tts: Signal<TtsConfig>,
    /// Nama agen yang sedang bersuara.
    pub speaking: Signal<Option<String>>,
    /// Kalimat terakhir yang diucapkan/dijawab, ditampilkan di Mode Mata.
    pub subtitle: Signal<Option<String>>,
    /// Pesan singkat dari TTS/failover untuk Pengaturan dan Mode Mata.
    pub voice_note: Signal<Option<String>>,
}

struct UiGate {
    st: AppState,
}

impl Gate for UiGate {
    async fn resolve(&self, agent: &Agent, status: Status) -> Decision {
        let mut st = self.st;
        let (tx, rx) = oneshot::channel();
        st.prompt_tx.with_mut(|t| *t = Some(tx));
        st.prompt.set(Some(WakePrompt {
            agent: agent.name.clone(),
            status,
        }));
        let d = rx.await.unwrap_or(Decision::Skip);
        st.prompt.set(None);
        d
    }
}

impl AppState {
    pub fn clock(&self) -> Clock {
        let _ = self.tick.read();
        Clock::from_utc(platform::now_ms(), *self.tz_offset.read())
    }

    pub fn status_of(&self, agent: &Agent) -> Status {
        presence::status(agent, self.clock())
    }

    pub fn answer_prompt(&mut self, d: Decision) {
        if let Some(tx) = self.prompt_tx.with_mut(|t| t.take()) {
            let _ = tx.send(d);
        }
    }

    pub fn wake_agent(&mut self, id: &str) {
        let until = platform::now_ms() + presence::WAKE_MS;
        self.agents.with_mut(|l| {
            if let Some(a) = l.iter_mut().find(|a| a.id == id) {
                a.woken_until = until;
            }
        });
        self.save_agents();
    }

    pub fn goto(&mut self, page: Page) {
        self.page.set(page);
        self.sidebar_open.set(false);
    }

    pub fn new_chat(&mut self) {
        self.current.set(None);
        self.error.set(None);
        self.goto(Page::Chat);
    }

    pub fn open_chat(&mut self, id: u64) {
        self.current.set(Some(id));
        self.error.set(None);
        self.goto(Page::Chat);
    }

    pub fn delete_chat(&mut self, id: u64) {
        self.chats.with_mut(|c| c.retain(|x| x.id != id));
        self.messages.with_mut(|m| m.retain(|x| x.chat_id != id));
        if *self.current.peek() == Some(id) {
            self.current.set(None);
        }
        store::save_chats(&self.chats.peek());
        store::save_messages(&self.messages.peek());
    }

    pub fn change_settings(&mut self, f: impl FnOnce(&mut Settings)) {
        self.settings.with_mut(f);
        store::save_settings(&self.settings.peek());
    }

    fn take_id(&mut self) -> u64 {
        let id = *self.next_id.peek();
        self.next_id.set(id + 1);
        id
    }

    /// Pesan kesalahan bila pengaturan belum lengkap; None bila siap mengirim.
    /// Pesan kesalahan bila mode diskusi belum bisa jalan; None bila siap.
    pub fn discussion_precheck(&self) -> Option<String> {
        if *self.busy.peek() {
            return Some("Tunggu jawaban sebelumnya selesai.".into());
        }
        let s = self.settings.peek();
        let ready = self.agents.peek().iter().any(|a| {
            let (p, m) = a.resolved(&s);
            pick_primary(&s, (p, m)).is_some()
        });
        if ready {
            None
        } else {
            Some("Belum ada agen yang siap. Isi API key dan pilih model di Pengaturan.".into())
        }
    }

    pub fn precheck(&self) -> Option<String> {
        let s = self.settings.peek();
        let p = s.provider;
        if *self.busy.peek() {
            return Some("Tunggu jawaban sebelumnya selesai.".into());
        }
        if pick_primary(&s, (p, s.model(p).to_string())).is_some() {
            return None;
        }
        if p.needs_key() && s.api_key(p).trim().is_empty() {
            return Some(format!("Isi API key {} di Pengaturan dulu.", p.label()));
        }
        Some("Pilih model di Pengaturan (tekan Ambil daftar model).".into())
    }

    fn push_message(&mut self, chat_id: u64, role: Role, agent: &str, text: String) {
        let id = self.take_id();
        let now = platform::now_ms();
        self.messages.with_mut(|m| {
            m.push(Message {
                id,
                chat_id,
                role,
                agent: agent.to_string(),
                text,
                created_at: now,
            })
        });
        self.chats.with_mut(|c| {
            if let Some(chat) = c.iter_mut().find(|c| c.id == chat_id) {
                chat.updated_at = now;
            }
        });
        store::save_messages(&self.messages.peek());
        store::save_chats(&self.chats.peek());
    }

    /// Phase 1: Sweeper menjawab sendiri.
    pub async fn send(mut self, text: String) {
        let text = text.trim().to_string();
        if text.is_empty() || self.precheck().is_some() {
            return;
        }
        self.error.set(None);

        let existing = *self.current.peek();
        let chat_id = match existing {
            Some(id) => id,
            None => {
                let id = self.take_id();
                let title: String = text.chars().take(40).collect();
                self.chats.with_mut(|c| {
                    c.push(Chat {
                        id,
                        title,
                        updated_at: platform::now_ms(),
                    })
                });
                self.current.set(Some(id));
                id
            }
        };
        self.push_message(chat_id, Role::User, "Kamu", text.clone());
        self.busy.set(true);

        let settings = self.settings.peek().clone();
        let (p, primary_model) = pick_primary(&settings, (settings.provider, settings.model(settings.provider).to_string()))
            .unwrap_or((settings.provider, String::new()));
        let key = settings.api_key(p).to_string();
        let base = settings.base_url(p);
        let models = vec![primary_model];
        // Riwayat tanpa pertanyaan yang baru saja ditambahkan.
        let mut history: Vec<Message> = self
            .messages
            .peek()
            .iter()
            .filter(|m| m.chat_id == chat_id)
            .cloned()
            .collect();
        history.pop();
        let turns = turns_from_messages(&history);
        let team = self.agents.peek().clone();

        let backend = Backend {
            provider: p,
            api_key: &key,
            base_url: &base,
        };
        let gate = UiGate { st: self };
        let clock = Clock::from_utc(platform::now_ms(), *self.tz_offset.peek());
        let fo = Failover::new(&settings, self.cooldowns.peek().clone(), platform::now_ms());
        let job = Run {
            backend: &backend,
            models: &models,
            team: &team,
            max_steps: settings.steps(),
            clock,
            gate: &gate,
            failover: Some(&fo),
        };
        let mut me = self;
        let result =
            orchestrator::run(
                &ReqwestClient::new(),
                &job,
                &text,
                &turns,
                &mut |ev| {
                    me.flush_failover_notes(chat_id, &fo, false);
                    match ev {
                    Event::Working(name) => me.working.set(Some(name)),
                    Event::Plan(steps) => {
                        let list: Vec<String> = steps
                            .iter()
                            .enumerate()
                            .map(|(i, s)| format!("{}. {}: {}", i + 1, s.agent, s.task))
                            .collect();
                        me.push_message(chat_id, Role::Plan, "Sweeper", list.join("\n"));
                    }
                    Event::Handoff { from, to } => me.push_message(
                        chat_id,
                        Role::Handoff,
                        &from,
                        format!("{from} menyerahkan ke {to}"),
                    ),
                    Event::Step { agent, text } => {
                        me.push_message(chat_id, Role::Step, &agent, text)
                    }
                    Event::Woke(name) => {
                        let found = me
                            .agents
                            .peek()
                            .iter()
                            .find(|a| a.name == name)
                            .map(|a| a.id.clone());
                        if let Some(id) = found {
                            me.wake_agent(&id);
                        }
                        me.push_message(
                            chat_id,
                            Role::Handoff,
                            &name,
                            format!("{name} dibangunkan (lembur 1 jam)"),
                        );
                    }
                    Event::Skipped { agent, reason } => me.push_message(
                        chat_id,
                        Role::Handoff,
                        &agent,
                        format!("{agent} dilewati: {reason}"),
                    ),
                    Event::Final(text) => {
                        me.say("Sweeper", &text);
                        me.push_message(chat_id, Role::Final, "Sweeper", text)
                    }
                    Event::Report { title, body } => {
                        me.push_message(chat_id, Role::Report, &title, body)
                    }
                    }
                },
            )
            .await;
        self.flush_failover_notes(chat_id, &fo, false);
        self.cooldowns.set(fo.cooldowns());
        store::save_cooldowns(&self.cooldowns.peek());
        if let Err(e) = result {
            self.error.set(Some(e.to_string()));
        }
        self.working.set(None);
        self.prompt.set(None);
        self.busy.set(false);
    }

    fn push_discussion(&mut self, role: Role, agent: &str, text: String) {
        let id = self.take_id();
        let now = platform::now_ms();
        self.discussion.with_mut(|d| {
            d.push(Message {
                id,
                chat_id: 0,
                role,
                agent: agent.to_string(),
                text,
                created_at: now,
            })
        });
        store::save_discussion(&self.discussion.peek());
    }

    /// Mode Diskusi: semua agen menjawab bergantian, lalu gagal total jatuh ke Chat.
    pub async fn discuss(mut self, text: String) {
        let text = text.trim().to_string();
        if text.is_empty() {
            return;
        }
        if let Some(why) = self.discussion_precheck() {
            self.error.set(Some(why));
            return;
        }
        self.error.set(None);
        self.fallback.set(None);
        self.push_discussion(Role::User, "Kamu", text.clone());
        self.busy.set(true);

        let settings = self.settings.peek().clone();
        let team = self.agents.peek().clone();
        let clock = Clock::from_utc(platform::now_ms(), *self.tz_offset.peek());
        let gate = UiGate { st: self };
        let mut me = self;
        let fo = Failover::new(&settings, self.cooldowns.peek().clone(), platform::now_ms());
        let room = discussion::Room {
            settings: &settings,
            team: &team,
            clock,
            gate: &gate,
            failover: Some(&fo),
        };
        let result = discussion::run(
            &ReqwestClient::new(),
            &room,
            &text,
            &[],
            &mut |ev| {
                me.flush_failover_notes(0, &fo, true);
                match ev {
                discussion::Event::Working(name) => me.working.set(Some(name)),
                discussion::Event::Said { agent, text } => {
                    me.say(&agent, &text);
                    me.push_discussion(Role::Step, &agent, text)
                }
                discussion::Event::Woke(name) => {
                    let found = me
                        .agents
                        .peek()
                        .iter()
                        .find(|a| a.name == name)
                        .map(|a| a.id.clone());
                    if let Some(id) = found {
                        me.wake_agent(&id);
                    }
                    me.push_discussion(
                        Role::Handoff,
                        &name,
                        format!("{name} dibangunkan (lembur 1 jam)"),
                    );
                }
                discussion::Event::Skipped { agent, reason } => me.push_discussion(
                    Role::Handoff,
                    &agent,
                    format!("{agent} tidak bicara: {reason}"),
                ),
                }
            },
        )
        .await;
        self.flush_failover_notes(0, &fo, true);
        self.cooldowns.set(fo.cooldowns());
        store::save_cooldowns(&self.cooldowns.peek());
        if let Err(e) = result {
            self.error.set(Some(format!("Diskusi gagal: {e}")));
            self.fallback.set(Some(text));
        }
        self.working.set(None);
        self.prompt.set(None);
        self.busy.set(false);
    }

    /// Catatan perpindahan provider jadi pesan di percakapan.
    fn flush_failover_notes(&mut self, chat_id: u64, fo: &Failover<'_>, discussion: bool) {
        for n in fo.take_notes() {
            let text = format!("⇄ {n}");
            if discussion {
                self.push_discussion(Role::Handoff, "Failover", text);
            } else {
                self.push_message(chat_id, Role::Handoff, "Failover", text);
            }
        }
    }

    /// Tampilkan sebagai teks di Mode Mata dan bacakan bila suara otomatis aktif.
    pub fn say(&self, agent_name: &str, text: &str) {
        let mut me = *self;
        let spoken = sweeper_core::tts::speakable(text);
        me.subtitle.set(Some(spoken.clone()));
        let cfg = self.tts.peek().clone();
        if !cfg.auto_speak || spoken.is_empty() {
            return;
        }
        let id = self
            .agents
            .peek()
            .iter()
            .find(|a| a.name == agent_name)
            .map(|a| a.id.clone())
            .unwrap_or_default();
        let name = agent_name.to_string();
        spawn(async move {
            me.speaking.set(Some(name));
            if let Err(e) = voice::speak(&cfg, &cfg.voice_for(&id), &spoken).await {
                me.voice_note.set(Some(format!("Suara gagal: {e}")));
            }
            me.speaking.set(None);
        });
    }

    pub fn save_tts(&self) {
        store::save_tts(&self.tts.peek());
    }

    pub fn save_agents(&self) {
        store::save_agents(&self.agents.peek());
    }

    pub fn delete_report(&mut self, id: u64) {
        self.messages.with_mut(|m| m.retain(|x| x.id != id));
        if *self.selected_report.peek() == Some(id) {
            self.selected_report.set(None);
        }
        store::save_messages(&self.messages.peek());
    }
}
