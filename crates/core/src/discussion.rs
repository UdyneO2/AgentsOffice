//! Mode Diskusi: semua agen menjawab bergantian seperti obrolan grup, masing-masing
//! dengan provider dan modelnya sendiri. Kehadiran tetap dijaga [`Gate`]: agen yang
//! sedang tidur ditanya dulu (bangunkan atau lewati).

use crate::ai::{chat_with_fallback, model_candidates, AiError, Backend, HttpClient};
use crate::failover::Failover;
use crate::model::{Agent, Settings, Turn, TurnRole};
use crate::orchestrator::{Decision, Gate};
use crate::presence::{self, Clock, Status};

/// Jumlah putaran maksimal: satu putaran untuk semua agen, satu lagi untuk yang disebut.
pub const MAX_ROUNDS: usize = 2;

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// Agen yang sedang mengetik (untuk indikator).
    Working(String),
    /// Satu agen selesai bicara.
    Said { agent: String, text: String },
    /// Agen dibangunkan di luar jam kerjanya.
    Woke(String),
    /// Agen tidak ikut bicara, beserta alasannya.
    Skipped { agent: String, reason: String },
}

/// Agen yang disebut di pertanyaan lewat `@nama` atau `@id`, sesuai urutan tim.
pub fn mentions(question: &str, team: &[Agent]) -> Vec<String> {
    let lower = question.to_lowercase();
    team.iter()
        .filter(|a| {
            lower.contains(&format!("@{}", a.name.to_lowercase()))
                || lower.contains(&format!("@{}", a.id.to_lowercase()))
        })
        .map(|a| a.name.clone())
        .collect()
}

/// Prompt sistem satu agen di ruang diskusi: dia tahu siapa saja yang ada di ruangan.
pub fn system_prompt(agent: &Agent, team: &[Agent]) -> String {
    let roster: Vec<String> = team
        .iter()
        .map(|a| format!("{} ({})", a.name, a.role))
        .collect();
    format!(
        "{}\n\nKamu {} di ruang diskusi grup Sweeper. Anggota lain: {}.\n\
         Jawab sebagai dirimu sendiri dalam Bahasa Indonesia: ringkas, langsung ke isi, \
         dan jangan mengulang yang sudah dikatakan anggota lain. \
         Bila perlu, sebut anggota lain dengan @nama.",
        agent.prompt.trim(),
        agent.name,
        roster.join("; ")
    )
}

/// Isi satu ruang diskusi: pengaturan global, tim, jam, dan penjaga kehadiran.
pub struct Room<'a, G: Gate> {
    pub settings: &'a Settings,
    pub team: &'a [Agent],
    pub clock: Clock,
    pub gate: &'a G,
    /// Bila diisi, kuota habis/error pindah otomatis lintas provider.
    pub failover: Option<&'a Failover<'a>>,
}

/// Menjalankan satu pertanyaan dalam mode diskusi. Setiap kejadian dikirim lewat `emit`.
/// `history` memuat percakapan sebelumnya (tanpa pertanyaan ini).
pub async fn run<C: HttpClient, G: Gate>(
    client: &C,
    room: &Room<'_, G>,
    question: &str,
    history: &[Turn],
    emit: &mut impl FnMut(Event),
) -> Result<(), AiError> {
    let (settings, team, clock, gate) = (room.settings, room.team, room.clock, room.gate);
    let question = question.trim();
    if team.is_empty() || question.is_empty() {
        return Err(AiError::Unavailable);
    }

    let mentioned = mentions(question, team);
    let rounds = if mentioned.is_empty() { 1 } else { MAX_ROUNDS };

    let mut convo: Vec<Turn> = history.to_vec();
    convo.push(Turn::user(question));

    let mut woken: Vec<String> = vec![];
    let mut last_err: Option<AiError> = None;
    let mut said = 0usize;

    for round in 0..rounds {
        let speakers: Vec<&Agent> = if round == 0 {
            team.iter().collect()
        } else {
            team.iter()
                .filter(|a| mentioned.contains(&a.name))
                .collect()
        };
        if speakers.is_empty() {
            break;
        }

        for agent in speakers {
            let status = if woken.contains(&agent.name) {
                Status::Working
            } else {
                presence::status(agent, clock)
            };
            if status != Status::Working {
                match gate.resolve(agent, status).await {
                    Decision::Wake => {
                        woken.push(agent.name.clone());
                        emit(Event::Woke(agent.name.clone()));
                    }
                    Decision::Skip => {
                        emit(Event::Skipped {
                            agent: agent.name.clone(),
                            reason: format!("sedang {}", status.label()),
                        });
                        continue;
                    }
                }
            }

            let (provider, model) = agent.resolved(settings);
            let own_ready = settings.is_ready(provider) && !model.trim().is_empty();
            let picked = if own_ready {
                Some((provider, model.clone()))
            } else if room.failover.is_some() {
                crate::failover::pick_primary(settings, (provider, model.clone()))
            } else {
                None
            };
            let Some((provider, model)) = picked else {
                let reason = if provider.needs_key() && settings.api_key(provider).trim().is_empty() {
                    format!("API key {} belum diisi", provider.label())
                } else {
                    "model belum dipilih".to_string()
                };
                emit(Event::Skipped { agent: agent.name.clone(), reason });
                continue;
            };

            let key = settings.api_key(provider).to_string();
            let base = settings.base_url(provider);
            let models = model_candidates(&model, settings.models(provider), settings.fallback);
            let backend = Backend {
                provider,
                api_key: &key,
                base_url: &base,
            };

            emit(Event::Working(agent.name.clone()));
            let system = system_prompt(agent, team);
            let answer = match room.failover {
                Some(fo) => fo
                    .chat(client, Some((provider, model.clone())), &system, &convo)
                    .await
                    .map(|(_, text)| text),
                None => chat_with_fallback(client, &backend, &models, &system, &convo)
                    .await
                    .map(|(_, text)| text),
            };
            match answer {
                Ok(text) => {
                    let text = text.trim().to_string();
                    said += 1;
                    convo.push(Turn {
                        role: TurnRole::Assistant,
                        text: format!("{}: {}", agent.name, text),
                    });
                    emit(Event::Said {
                        agent: agent.name.clone(),
                        text,
                    });
                }
                Err(e) => {
                    emit(Event::Skipped {
                        agent: agent.name.clone(),
                        reason: e.to_string(),
                    });
                    last_err = Some(e);
                }
            }
        }
    }

    if said == 0 {
        return Err(last_err.unwrap_or(AiError::Unavailable));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::testing::MockClient;
    use crate::model::Provider;
    use futures::executor::block_on;

    const NOON: Clock = Clock {
        minute: 11 * 60,
        now_ms: 1,
    };
    const NIGHT: Clock = Clock {
        minute: 2 * 60,
        now_ms: 1,
    };

    fn settings() -> Settings {
        let mut s = Settings::default();
        s.provider = Provider::OpenRouter;
        s.config_mut(Provider::OpenRouter).api_key = "or-key".into();
        s.config_mut(Provider::OpenRouter).model = "or/model:free".into();
        s.config_mut(Provider::Gemini).api_key = "gem-key".into();
        s.config_mut(Provider::Gemini).model = "gemini-2.0-flash".into();
        s
    }

    fn oai(text: &str) -> Result<crate::ai::HttpResponse, AiError> {
        MockClient::ok(&serde_json::json!({"choices":[{"message":{"content": text}}]}).to_string())
    }

    fn gem(text: &str) -> Result<crate::ai::HttpResponse, AiError> {
        MockClient::ok(
            &serde_json::json!({"candidates":[{"content":{"parts":[{"text": text}]}}]}).to_string(),
        )
    }

    struct Fixed(Decision);
    impl Gate for Fixed {
        async fn resolve(&self, _: &Agent, _: Status) -> Decision {
            self.0
        }
    }

    fn go(
        client: &MockClient,
        settings: &Settings,
        team: &[Agent],
        clock: Clock,
        gate: &Fixed,
        question: &str,
    ) -> (Result<(), AiError>, Vec<Event>) {
        let mut events = vec![];
        let room = Room {
            settings,
            team,
            clock,
            gate,
            failover: None,
        };
        let res = block_on(run(client, &room, question, &[], &mut |e| events.push(e)));
        (res, events)
    }

    fn duet() -> Vec<Agent> {
        vec![
            Agent::member("writer", "Writer", "menulis", "Kamu Writer."),
            Agent::member("reviewer", "Reviewer", "memeriksa", "Kamu Reviewer."),
        ]
    }

    #[test]
    fn mentions_match_name_or_id() {
        let team = duet();
        assert_eq!(mentions("tolong @Writer cek", &team), vec!["Writer"]);
        assert_eq!(mentions("@reviewer bagaimana?", &team), vec!["Reviewer"]);
        assert_eq!(mentions("tanpa sebutan", &team), Vec::<String>::new());
        assert_eq!(mentions("@writer dan @WRITER", &team), vec!["Writer"]);
    }

    #[test]
    fn everyone_speaks_in_team_order_and_hears_each_other() {
        let c = MockClient::new(vec![oai("tulisan pertama"), oai("catatan kedua")]);
        let (res, ev) = go(
            &c,
            &settings(),
            &duet(),
            NOON,
            &Fixed(Decision::Skip),
            "Mulai diskusi",
        );
        assert!(res.is_ok());
        assert_eq!(
            ev,
            vec![
                Event::Working("Writer".into()),
                Event::Said {
                    agent: "Writer".into(),
                    text: "tulisan pertama".into()
                },
                Event::Working("Reviewer".into()),
                Event::Said {
                    agent: "Reviewer".into(),
                    text: "catatan kedua".into()
                },
            ]
        );
        // request kedua memuat ucapan agen pertama
        let body = c.seen.borrow()[1].body.clone().unwrap();
        assert!(body.contains("Writer: tulisan pertama"), "body: {body}");
        assert_eq!(c.seen.borrow().len(), 2);
    }

    #[test]
    fn sleeping_agents_are_gated_and_can_leave_nobody_speaking() {
        let c = MockClient::new(vec![oai("hanya writer")]);
        let (res, ev) = go(
            &c,
            &settings(),
            &duet(),
            NIGHT,
            &Fixed(Decision::Skip),
            "Mulai",
        );
        assert_eq!(res, Err(AiError::Unavailable));
        assert!(ev.contains(&Event::Skipped {
            agent: "Writer".into(),
            reason: "sedang tidur".into()
        }));
        assert!(ev.contains(&Event::Skipped {
            agent: "Reviewer".into(),
            reason: "sedang tidur".into()
        }));
        assert_eq!(c.seen.borrow().len(), 0);
    }

    #[test]
    fn woken_agent_speaks_all_rounds() {
        let c = MockClient::new(vec![oai("a"), oai("b"), oai("c")]);
        let (res, ev) = go(
            &c,
            &settings(),
            &duet(),
            NIGHT,
            &Fixed(Decision::Wake),
            "Halo @Writer lagi",
        );
        assert!(res.is_ok());
        assert!(ev.contains(&Event::Woke("Writer".into())));
        assert_eq!(
            ev.iter()
                .filter(|e| matches!(e, Event::Said { .. }))
                .count(),
            3
        );
    }

    #[test]
    fn mention_holds_a_second_round_for_that_agent_only() {
        let c = MockClient::new(vec![oai("satu"), oai("dua"), oai("tiga")]);
        let (res, ev) = go(
            &c,
            &settings(),
            &duet(),
            NOON,
            &Fixed(Decision::Skip),
            "@Writer simpulkan",
        );
        assert!(res.is_ok());
        let agents: Vec<String> = ev
            .iter()
            .filter_map(|e| match e {
                Event::Said { agent, .. } => Some(agent.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(agents, vec!["Writer", "Reviewer", "Writer"]);
        assert_eq!(c.seen.borrow().len(), 3);
    }

    #[test]
    fn agent_uses_its_own_provider_and_model() {
        let mut team = duet();
        team[0].provider = Some(Provider::Gemini);
        team[0].model = "gemini-2.0-flash".into();
        let c = MockClient::new(vec![gem("dari gemini"), oai("dari router")]);
        let (res, ev) = go(
            &c,
            &settings(),
            &team,
            NOON,
            &Fixed(Decision::Skip),
            "Mulai",
        );
        assert!(res.is_ok());
        assert!(ev.contains(&Event::Said {
            agent: "Writer".into(),
            text: "dari gemini".into()
        }));
        let seen = c.seen.borrow();
        assert!(seen[0]
            .url
            .starts_with("https://generativelanguage.googleapis.com"));
        assert!(seen[0].url.contains("models/gemini-2.0-flash"));
        assert!(seen[1].url.starts_with("https://openrouter.ai"));
    }

    #[test]
    fn agent_without_key_is_skipped_with_reason() {
        let mut s = settings();
        s.config_mut(Provider::Gemini).api_key = String::new();
        let mut team = duet();
        team[0].provider = Some(Provider::Gemini);
        let c = MockClient::new(vec![oai("dari router")]);
        let (res, ev) = go(&c, &s, &team, NOON, &Fixed(Decision::Skip), "Mulai");
        assert!(res.is_ok());
        assert!(ev
            .iter()
            .any(|e| matches!(e, Event::Skipped { agent, reason }
            if agent == "Writer" && reason.contains("API key Gemini"))));
        assert_eq!(c.seen.borrow().len(), 1);
    }

    #[test]
    fn all_failing_returns_last_error() {
        let c = MockClient::new(vec![
            MockClient::status(401, "{}"),
            MockClient::status(401, "{}"),
        ]);
        let (res, ev) = go(
            &c,
            &settings(),
            &duet(),
            NOON,
            &Fixed(Decision::Skip),
            "Mulai",
        );
        assert!(matches!(res, Err(AiError::Http { code: 401, .. })));
        assert!(!ev.iter().any(|e| matches!(e, Event::Said { .. })));
    }

    #[test]
    fn empty_team_or_question_is_rejected() {
        let c = MockClient::new(vec![]);
        let (res, _) = go(&c, &settings(), &[], NOON, &Fixed(Decision::Skip), "Halo");
        assert_eq!(res, Err(AiError::Unavailable));
        let (res, _) = go(
            &c,
            &settings(),
            &duet(),
            NOON,
            &Fixed(Decision::Skip),
            "   ",
        );
        assert_eq!(res, Err(AiError::Unavailable));
    }

    #[test]
    fn system_prompt_lists_whole_room() {
        let p = system_prompt(&duet()[0], &duet());
        assert!(p.contains("Kamu Writer") && p.contains("Reviewer (memeriksa)"));
    }
}
