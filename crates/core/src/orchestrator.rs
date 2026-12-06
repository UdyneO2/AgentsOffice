//! Alur kerja tim: Sweeper membuat rencana, agen bekerja berurutan, hasil diserahkan
//! ke agen berikutnya, lalu Sweeper merangkum dan laporan disusun.

use crate::ai::{chat_with_fallback, AiError, Backend, HttpClient};
use crate::failover::Failover;
use crate::model::{Agent, Turn};
use crate::presence::{self, Clock, Status};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq)]
pub struct PlanStep {
    pub agent: String,
    pub task: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Plan {
    Direct(String),
    Steps(Vec<PlanStep>),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// Agen yang sedang dipanggil (untuk indikator berpikir).
    Working(String),
    Plan(Vec<PlanStep>),
    Handoff { from: String, to: String },
    Step { agent: String, text: String },
    /// Agen dibangunkan di luar jam kerjanya.
    Woke(String),
    Skipped { agent: String, reason: String },
    Final(String),
    Report { title: String, body: String },
}

pub fn plan_system_prompt(team: &[Agent], max_steps: usize) -> String {
    let members: Vec<String> =
        team.iter().filter(|a| !a.is_leader).map(|a| format!("- {}: {}", a.name, a.role)).collect();
    format!(
        "Kamu adalah Sweeper tim AI. Anggota tim:\n{}\n\n\
         Putuskan apakah pertanyaan bisa dijawab langsung atau perlu didelegasikan. \
         Balas HANYA dengan satu objek JSON tanpa teks lain:\n\
         {{\"direct\": \"jawaban langsung, atau string kosong bila perlu delegasi\", \
         \"steps\": [{{\"agent\": \"nama anggota\", \"task\": \"tugas spesifik\"}}]}}\n\
         Aturan: maksimal {max_steps} langkah, urut sesuai alur kerja, hanya pakai anggota di daftar (bukan Sweeper). \
         Pertanyaan sederhana dijawab langsung lewat \"direct\" dengan \"steps\" kosong.",
        members.join("\n")
    )
}

fn find_agent<'a>(team: &'a [Agent], name: &str) -> Option<&'a Agent> {
    let n = name.trim().to_lowercase();
    team.iter().find(|a| !a.is_leader && (a.name.to_lowercase() == n || a.id.to_lowercase() == n))
}

/// Membaca balasan Sweeper. Balasan yang bukan JSON dianggap jawaban langsung.
pub fn parse_plan(text: &str, team: &[Agent], max_steps: usize) -> Plan {
    let raw = text.trim();
    let parsed = match (raw.find('{'), raw.rfind('}')) {
        (Some(a), Some(b)) if b > a => serde_json::from_str::<Value>(&raw[a..=b]).ok(),
        _ => None,
    };
    let Some(v) = parsed else { return Plan::Direct(raw.to_string()) };

    let steps: Vec<PlanStep> = v
        .get("steps")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|s| {
                    let agent = find_agent(team, s.get("agent")?.as_str()?)?;
                    let task = s.get("task").and_then(Value::as_str).unwrap_or("").trim();
                    Some(PlanStep { agent: agent.name.clone(), task: task.to_string() })
                })
                .take(max_steps.max(1))
                .collect()
        })
        .unwrap_or_default();
    if !steps.is_empty() {
        return Plan::Steps(steps);
    }
    match v.get("direct").and_then(Value::as_str).map(str::trim) {
        Some(d) if !d.is_empty() => Plan::Direct(d.to_string()),
        _ => Plan::Direct(raw.to_string()),
    }
}

fn clip(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

pub fn build_report(question: &str, sections: &[(String, String)], skipped: &[(String, String)], summary: &str) -> String {
    let mut out = format!("# Laporan: {}\n\n**Pertanyaan:** {}\n\n", clip(question.trim(), 60), question.trim());
    for (agent, text) in sections {
        out.push_str(&format!("## {agent}\n\n{}\n\n", text.trim()));
    }
    if !skipped.is_empty() {
        out.push_str("## Dilewati\n\n");
        for (agent, reason) in skipped {
            out.push_str(&format!("- {agent}: {reason}\n"));
        }
        out.push('\n');
    }
    out.push_str(&format!("## Ringkasan Sweeper\n\n{}\n", summary.trim()));
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    Wake,
    Skip,
}

/// Menentukan nasib agen yang sedang tidak bekerja (biasanya bertanya ke pengguna).
#[allow(async_fn_in_trait)]
pub trait Gate {
    async fn resolve(&self, agent: &Agent, status: Status) -> Decision;
}

pub struct Run<'a, G: Gate> {
    pub backend: &'a Backend<'a>,
    pub models: &'a [String],
    pub team: &'a [Agent],
    pub max_steps: usize,
    pub clock: Clock,
    pub gate: &'a G,
    /// Bila diisi, kuota habis/error pindah otomatis lintas provider.
    pub failover: Option<&'a Failover<'a>>,
}

async fn ask<C: HttpClient>(
    client: &C,
    run: &Run<'_, impl Gate>,
    system: &str,
    turns: &[Turn],
) -> Result<String, AiError> {
    if let Some(fo) = run.failover {
        let primary = run.models.first().map(|m| (run.backend.provider, m.clone()));
        return fo.chat(client, primary, system, turns).await.map(|(_, text)| text);
    }
    chat_with_fallback(client, run.backend, run.models, system, turns).await.map(|(_, text)| text)
}

/// Menjalankan satu pertanyaan sampai selesai. `history` memuat percakapan sebelumnya
/// (tanpa pertanyaan ini). Setiap kejadian dikirim lewat `emit`.
pub async fn run<C: HttpClient, G: Gate>(
    client: &C,
    run: &Run<'_, G>,
    question: &str,
    history: &[Turn],
    emit: &mut impl FnMut(Event),
) -> Result<(), AiError> {
    let leader = run.team.iter().find(|a| a.is_leader).cloned().unwrap_or_else(Agent::leader);
    let mut turns = history.to_vec();
    turns.push(Turn::user(question));

    emit(Event::Working(leader.name.clone()));
    let planned = ask(client, run, &format!("{}\n\n{}", leader.prompt, plan_system_prompt(run.team, run.max_steps)), &turns).await?;

    let steps = match parse_plan(&planned, run.team, run.max_steps) {
        Plan::Direct(text) => {
            emit(Event::Final(text));
            return Ok(());
        }
        Plan::Steps(s) => s,
    };
    emit(Event::Plan(steps.clone()));

    let mut context = String::new();
    let mut sections: Vec<(String, String)> = vec![];
    let mut skipped: Vec<(String, String)> = vec![];
    let mut prev = leader.name.clone();
    let mut last_err = None;
    let mut woken: Vec<String> = vec![];

    for step in &steps {
        let Some(agent) = find_agent(run.team, &step.agent) else { continue };
        let state = if woken.contains(&agent.name) { Status::Working } else { presence::status(agent, run.clock) };
        if state != Status::Working {
            match run.gate.resolve(agent, state).await {
                Decision::Wake => {
                    woken.push(agent.name.clone());
                    emit(Event::Woke(agent.name.clone()));
                }
                Decision::Skip => {
                    let reason = format!("sedang {}", state.label());
                    skipped.push((agent.name.clone(), reason.clone()));
                    emit(Event::Skipped { agent: agent.name.clone(), reason });
                    continue;
                }
            }
        }
        emit(Event::Handoff { from: prev.clone(), to: agent.name.clone() });
        emit(Event::Working(agent.name.clone()));
        let system = format!(
            "{}\n\nPeranmu: {} ({}). Jawab ringkas dalam Bahasa Indonesia, langsung ke isi.",
            agent.prompt, agent.name, agent.role
        );
        let mut user = format!("Pertanyaan pengguna: {question}\n\n");
        if !context.is_empty() {
            user.push_str(&format!("Hasil kerja sebelumnya:\n{context}\n"));
        }
        user.push_str(&format!("Tugasmu: {}", step.task));
        match ask(client, run, &system, &[Turn::user(user)]).await {
            Ok(text) => {
                context.push_str(&format!("## {}\n{}\n\n", agent.name, text.trim()));
                sections.push((agent.name.clone(), text.clone()));
                emit(Event::Step { agent: agent.name.clone(), text });
                prev = agent.name.clone();
            }
            Err(e) => {
                let reason = e.to_string();
                skipped.push((agent.name.clone(), reason.clone()));
                emit(Event::Skipped { agent: agent.name.clone(), reason });
                last_err = Some(e);
            }
        }
    }

    if sections.is_empty() {
        return Err(last_err.unwrap_or(AiError::Unavailable));
    }

    emit(Event::Handoff { from: prev, to: leader.name.clone() });
    emit(Event::Working(leader.name.clone()));
    let summary_prompt = format!(
        "Pertanyaan pengguna: {question}\n\nHasil kerja tim:\n{context}\n\
         Susun jawaban akhir untuk pengguna: ringkas, jelas, Bahasa Indonesia."
    );
    let summary = ask(client, run, &leader.prompt, &[Turn::user(summary_prompt)]).await?;
    emit(Event::Final(summary.clone()));
    emit(Event::Report {
        title: clip(question.trim(), 60),
        body: build_report(question, &sections, &skipped, &summary),
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::testing::MockClient;
    use crate::model::{default_team, Provider};
    use futures::executor::block_on;

    fn backend() -> Backend<'static> {
        Backend { provider: Provider::OpenRouter, api_key: "k", base_url: "https://t.test/v1" }
    }
    fn reply(text: &str) -> Result<crate::ai::HttpResponse, AiError> {
        let body = serde_json::json!({"choices":[{"message":{"content": text}}]}).to_string();
        MockClient::ok(&body)
    }
    struct Fixed(Decision);
    impl Gate for Fixed {
        async fn resolve(&self, _: &Agent, _: Status) -> Decision {
            self.0
        }
    }
    const NOON: Clock = Clock { minute: 11 * 60, now_ms: 1 };
    const NIGHT: Clock = Clock { minute: 2 * 60, now_ms: 1 };

    fn go_at(client: &MockClient, max: usize, clock: Clock, d: Decision) -> (Result<(), AiError>, Vec<Event>) {
        let team = default_team();
        let models = vec!["m".to_string()];
        let b = backend();
        let gate = Fixed(d);
        let r = Run { backend: &b, models: &models, team: &team, max_steps: max, clock, gate: &gate, failover: None };
        let mut events = vec![];
        let res = block_on(run(client, &r, "Buat rencana peluncuran", &[], &mut |e| events.push(e)));
        (res, events)
    }
    fn go(client: &MockClient, max: usize) -> (Result<(), AiError>, Vec<Event>) {
        go_at(client, max, NOON, Decision::Skip)
    }

    #[test]
    fn parse_plan_variants() {
        let team = default_team();
        let json = "```json\n{\"direct\":\"\",\"steps\":[{\"agent\":\"researcher\",\"task\":\"cari\"},\
                    {\"agent\":\"Sweeper\",\"task\":\"x\"},{\"agent\":\"Hantu\",\"task\":\"y\"},\
                    {\"agent\":\"Writer\",\"task\":\"tulis\"}]}\n```";
        assert_eq!(
            parse_plan(json, &team, 6),
            Plan::Steps(vec![
                PlanStep { agent: "Researcher".into(), task: "cari".into() },
                PlanStep { agent: "Writer".into(), task: "tulis".into() },
            ])
        );
        assert_eq!(parse_plan(json, &team, 1), Plan::Steps(vec![PlanStep { agent: "Researcher".into(), task: "cari".into() }]));
        assert_eq!(parse_plan(r#"{"direct":" Halo ","steps":[]}"#, &team, 6), Plan::Direct("Halo".into()));
        assert_eq!(parse_plan("Jawaban biasa tanpa json", &team, 6), Plan::Direct("Jawaban biasa tanpa json".into()));
        assert_eq!(parse_plan(r#"{"steps":[{"agent":"Hantu","task":"y"}]}"#, &team, 6), Plan::Direct(r#"{"steps":[{"agent":"Hantu","task":"y"}]}"#.into()));
    }

    #[test]
    fn plan_prompt_lists_members_not_leader() {
        let p = plan_system_prompt(&default_team(), 4);
        assert!(p.contains("- Writer:") && !p.contains("- Sweeper:") && p.contains("maksimal 4"));
    }

    #[test]
    fn direct_answer_uses_one_call_and_no_report() {
        let c = MockClient::new(vec![reply(r#"{"direct":"Jawab singkat","steps":[]}"#)]);
        let (res, ev) = go(&c, 6);
        assert!(res.is_ok());
        assert_eq!(ev, vec![Event::Working("Sweeper".into()), Event::Final("Jawab singkat".into())]);
        assert_eq!(c.seen.borrow().len(), 1);
    }

    #[test]
    fn delegated_flow_hands_off_and_builds_report() {
        let c = MockClient::new(vec![
            reply(r#"{"direct":"","steps":[{"agent":"Researcher","task":"cari data"},{"agent":"Writer","task":"tulis draf"}]}"#),
            reply("data ditemukan"),
            reply("draf selesai"),
            reply("ringkasan akhir"),
        ]);
        let (res, ev) = go(&c, 6);
        assert!(res.is_ok());
        let kinds: Vec<&str> = ev
            .iter()
            .map(|e| match e {
                Event::Working(_) => "work",
                Event::Plan(_) => "plan",
                Event::Handoff { .. } => "hand",
                Event::Step { .. } => "step",
                Event::Skipped { .. } => "skip",
                Event::Woke(_) => "woke",
                Event::Final(_) => "final",
                Event::Report { .. } => "report",
            })
            .collect();
        assert_eq!(kinds, ["work", "plan", "hand", "work", "step", "hand", "work", "step", "hand", "work", "final", "report"]);
        assert!(ev.contains(&Event::Handoff { from: "Researcher".into(), to: "Writer".into() }));
        // agen kedua menerima hasil agen pertama
        let second = c.seen.borrow()[2].body.clone().unwrap();
        assert!(second.contains("data ditemukan") && second.contains("tulis draf"));
        let Event::Report { title, body } = ev.last().unwrap() else { panic!() };
        assert!(title.starts_with("Buat rencana"));
        assert!(body.contains("## Researcher") && body.contains("draf selesai") && body.contains("## Ringkasan Sweeper"));
        assert_eq!(c.seen.borrow().len(), 4);
    }

    #[test]
    fn failed_step_is_skipped_and_noted() {
        let c = MockClient::new(vec![
            reply(r#"{"steps":[{"agent":"Researcher","task":"a"},{"agent":"Writer","task":"b"}]}"#),
            MockClient::status(401, r#"{"error":{"message":"bad key"}}"#),
            reply("tulisan"),
            reply("rangkuman"),
        ]);
        let (res, ev) = go(&c, 6);
        assert!(res.is_ok());
        assert!(ev.iter().any(|e| matches!(e, Event::Skipped { agent, .. } if agent == "Researcher")));
        let Event::Report { body, .. } = ev.last().unwrap() else { panic!() };
        assert!(body.contains("## Dilewati") && body.contains("Researcher") && body.contains("bad key"));
    }

    #[test]
    fn all_steps_failing_returns_error() {
        let c = MockClient::new(vec![
            reply(r#"{"steps":[{"agent":"Writer","task":"b"}]}"#),
            MockClient::status(401, r#"{"error":{"message":"bad key"}}"#),
        ]);
        let (res, ev) = go(&c, 6);
        assert!(matches!(res, Err(AiError::Http { code: 401, .. })));
        assert!(!ev.iter().any(|e| matches!(e, Event::Final(_))));
    }

    #[test]
    fn planner_failure_propagates() {
        let c = MockClient::new(vec![MockClient::status(429, "{}"), ]);
        let (res, ev) = go(&c, 6);
        assert!(res.is_err());
        assert_eq!(ev, vec![Event::Working("Sweeper".into())]);
    }

    #[test]
    fn sleeping_agent_can_be_woken() {
        let c = MockClient::new(vec![
            reply(r#"{"steps":[{"agent":"Writer","task":"tulis"}]}"#),
            reply("hasil malam"),
            reply("rangkuman"),
        ]);
        let (res, ev) = go_at(&c, 6, NIGHT, Decision::Wake);
        assert!(res.is_ok());
        assert!(ev.contains(&Event::Woke("Writer".into())));
        assert!(ev.iter().any(|e| matches!(e, Event::Step { agent, .. } if agent == "Writer")));
    }

    #[test]
    fn available_agent_works_while_sleeping_one_is_skipped_and_noted() {
        let c = MockClient::new(vec![
            reply(r#"{"steps":[{"agent":"Writer","task":"a"},{"agent":"Reviewer","task":"b"}]}"#),
            reply("hasil malam"),
            reply("rangkuman"),
        ]);
        // Writer shift malam (22:00-06:00) sehingga bekerja pukul 02:00; Reviewer jam bawaan, jadi tidur.
        let mut team = default_team();
        let w = team.iter_mut().find(|a| a.name == "Writer").unwrap();
        w.start_min = 22 * 60;
        w.end_min = 6 * 60;
        let models = vec!["m".to_string()];
        let b = backend();
        let gate = Fixed(Decision::Skip);
        let r = Run { backend: &b, models: &models, team: &team, max_steps: 6, clock: NIGHT, gate: &gate, failover: None };
        let mut ev = vec![];
        assert!(block_on(run(&c, &r, "Tanya", &[], &mut |e| ev.push(e))).is_ok());
        assert!(ev.iter().any(|e| matches!(e, Event::Step { agent, .. } if agent == "Writer")));
        assert!(ev.iter().any(|e| matches!(e, Event::Skipped { agent, reason } if agent == "Reviewer" && reason == "sedang tidur")));
        let Event::Report { body, .. } = ev.last().unwrap() else { panic!() };
        assert!(body.contains("## Dilewati") && body.contains("Reviewer: sedang tidur"));
        assert_eq!(c.seen.borrow().len(), 3);
    }

    #[test]
    fn all_unavailable_gives_clear_error() {
        let c = MockClient::new(vec![reply(r#"{"steps":[{"agent":"Writer","task":"a"}]}"#)]);
        let (res, ev) = go_at(&c, 6, NIGHT, Decision::Skip);
        assert_eq!(res, Err(AiError::Unavailable));
        assert!(ev.iter().any(|e| matches!(e, Event::Skipped { reason, .. } if reason == "sedang tidur")));
        assert_eq!(c.seen.borrow().len(), 1);
    }
}
