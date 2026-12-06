//! Komponen tampilan: sidebar, chat, tim, laporan, pengaturan.

use crate::platform::{self, IS_WEB, REPO, VERSION};
use crate::state::{AppState, Page};
use dioxus::prelude::*;
use sweeper_core::ai::{list_models, Backend};
use sweeper_core::http::ReqwestClient;
use sweeper_core::markdown::render_html;
use sweeper_core::failover::pick_primary;
use sweeper_core::model::{Agent, Message, Provider, Role};
use sweeper_core::orchestrator::Decision;
use sweeper_core::presence::{format_hm, parse_hm, Status};
use sweeper_core::update::{check, UpdateStatus};

const SCROLL_JS: &str = "var e=document.getElementById('msgs'); if(e){e.scrollTop=e.scrollHeight;}";

/// Satu dari enam warna sintaks per nama agen; Sweeper selalu biru.
fn hue(name: &str) -> usize {
    if name.eq_ignore_ascii_case("sweeper") {
        return 0;
    }
    name.bytes().fold(7usize, |a, b| a.wrapping_mul(31).wrapping_add(b as usize)) % 6
}

#[component]
fn StatusBar() -> Element {
    let st = use_context::<AppState>();
    let s = st.settings.read().clone();
    let mode = match *st.page.read() {
        Page::Chat => "chat",
        Page::Discussion => "diskusi",
        Page::Team => "tim",
        Page::Reports => "laporan",
        Page::Settings => "config",
        Page::Eyes => "mata",
    };
    let route = match pick_primary(&s, (s.provider, s.model(s.provider).to_string())) {
        Some((p, m)) => format!("{}/{}", p.id(), m),
        None => "belum ada model".to_string(),
    };
    let _ = st.tick.read();
    let cooling = st.cooldowns.read().active(platform::now_ms());
    let busy = *st.busy.read();
    let who = st.working.read().clone().unwrap_or_else(|| "Sweeper".into());
    rsx! {
        footer { class: "statusbar",
            span { class: "sb mode", "{mode}" }
            span { class: "sb route", title: "{route}", "{route}" }
            if s.auto_switch {
                span { class: "sb on", "auto-switch" }
            } else {
                span { class: "sb", "single" }
            }
            if cooling > 0 {
                span { class: "sb warn", "{cooling} cooldown" }
            }
            span { class: "sb grow" }
            if busy {
                span { class: "sb live", "{who} bekerja" }
            } else {
                span { class: "sb", "siap" }
            }
            span { class: "sb dim ver", "v{VERSION}" }
        }
    }
}

#[component]
pub fn Shell() -> Element {
    let mut st = use_context::<AppState>();
    let page = *st.page.read();
    let title = match page {
        Page::Chat => "Chat",
        Page::Discussion => "Diskusi",
        Page::Team => "Tim",
        Page::Reports => "Laporan",
        Page::Settings => "Pengaturan",
        Page::Eyes => "Mata",
    };
    if page == Page::Eyes {
        return rsx! { crate::eyes::EyesView {} };
    }
    rsx! {
        div { class: "app",
            Sidebar {}
            main { class: "main",
                header { class: "topbar",
                    button {
                        class: "icon-btn menu",
                        aria_label: "Menu",
                        onclick: move |_| {
                            let open = *st.sidebar_open.peek();
                            st.sidebar_open.set(!open);
                        },
                        "☰"
                    }
                    h1 { "{title}" }
                }
                match page {
                    Page::Chat => rsx! { ChatView {} },
                    Page::Discussion => rsx! { DiscussionView {} },
                    Page::Team => rsx! { TeamView {} },
                    Page::Reports => rsx! { ReportsView {} },
                    Page::Settings => rsx! { SettingsView {} },
                    Page::Eyes => rsx! {},
                }
                StatusBar {}
            }
        }
    }
}

#[component]
fn NavItem(icon: &'static str, label: &'static str, target: Page) -> Element {
    let mut st = use_context::<AppState>();
    let active = *st.page.read() == target;
    rsx! {
        button {
            class: if active { "nav on" } else { "nav" },
            onclick: move |_| st.goto(target),
            span { class: "nav-ic", "{icon}" }
            "{label}"
        }
    }
}

#[component]
fn Sidebar() -> Element {
    let mut st = use_context::<AppState>();
    let open = *st.sidebar_open.read();
    let page = *st.page.read();
    let current = *st.current.read();
    let mut chats = st.chats.read().clone();
    chats.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    rsx! {
        aside { class: if open { "sidebar open" } else { "sidebar" },
            div { class: "brand", span { class: "brand-prompt", "❯" } " sweeper" }
            button { class: "btn primary wide", onclick: move |_| st.new_chat(), "+ Chat baru" }
            nav {
                NavItem { icon: "❯", label: "Chat", target: Page::Chat }
                NavItem { icon: "≡", label: "Diskusi", target: Page::Discussion }
                NavItem { icon: "◉", label: "Tim", target: Page::Team }
                NavItem { icon: "▤", label: "Laporan", target: Page::Reports }
                NavItem { icon: "◎", label: "Mode Mata", target: Page::Eyes }
                NavItem { icon: "⚙", label: "Pengaturan", target: Page::Settings }
            }
            div { class: "section-title", "Riwayat" }
            div { class: "history",
                if chats.is_empty() {
                    p { class: "muted small", "Belum ada percakapan." }
                }
                for c in chats {
                    div {
                        key: "{c.id}",
                        class: if current == Some(c.id) && page == Page::Chat { "hist active" } else { "hist" },
                        button {
                            class: "hist-title",
                            onclick: {
                                let id = c.id;
                                move |_| st.open_chat(id)
                            },
                            "{c.title}"
                        }
                        button {
                            class: "hist-del",
                            aria_label: "Hapus",
                            onclick: {
                                let id = c.id;
                                move |_| st.delete_chat(id)
                            },
                            "×"
                        }
                    }
                }
            }
        }
        if open {
            div { class: "scrim", onclick: move |_| st.sidebar_open.set(false) }
        }
    }
}

#[component]
fn Bubble(msg: Message) -> Element {
    let mut st = use_context::<AppState>();
    match msg.role {
        Role::Plan => rsx! {
            div { class: "block plan",
                div { class: "block-head", "plan" }
                div { class: "text", "{msg.text}" }
            }
        },
        Role::Handoff if msg.agent == "Failover" => rsx! {
            div { class: "comment failover", "// {msg.text}" }
        },
        Role::Handoff => rsx! {
            div { class: "comment", "// {msg.text}" }
        },
        Role::Report => {
            let id = msg.id;
            rsx! {
                div { class: "comment",
                    button {
                        class: "link",
                        onclick: move |_| {
                            st.selected_report.set(Some(id));
                            st.goto(Page::Reports);
                        },
                        "▤ laporan: {msg.agent}"
                    }
                }
            }
        }
        _ => {
            let mine = msg.role == Role::User;
            if mine {
                rsx! {
                    div { class: "line me",
                        span { class: "prompt", "❯" }
                        div { class: "text", "{msg.text}" }
                    }
                }
            } else {
                let h = hue(&msg.agent);
                rsx! {
                    div { class: "line h{h}",
                        div { class: "gutter", "{msg.agent}" }
                        div { class: "text", "{msg.text}" }
                    }
                }
            }
        }
    }
}

#[component]
fn ChatView() -> Element {
    let mut st = use_context::<AppState>();
    let mut input = use_signal(String::new);
    let msgs: Vec<Message> = {
        let cur = *st.current.read();
        st.messages
            .read()
            .iter()
            .filter(|m| Some(m.chat_id) == cur)
            .cloned()
            .collect()
    };
    let busy = *st.busy.read();
    let working = st
        .working
        .read()
        .clone()
        .unwrap_or_else(|| "Sweeper".to_string());
    let err = st.error.read().clone();
    let unready = st.precheck();
    let empty = msgs.is_empty();

    use_effect(move || {
        let _ = st.messages.read().len();
        let _ = st.busy.read();
        let _ = document::eval(SCROLL_JS);
    });

    let mut do_send = move || {
        let text = input.read().trim().to_string();
        if text.is_empty() {
            return;
        }
        if let Some(e) = st.precheck() {
            st.error.set(Some(e));
            return;
        }
        input.set(String::new());
        spawn(async move {
            st.send(text).await;
        });
    };

    rsx! {
        div { class: "chat",
            div { class: "msgs", id: "msgs",
                if empty && !busy {
                    div { class: "hero",
                        div { class: "hero-ic", "❯ sweeper" }
                        p { class: "muted", "Tulis tugas atau pertanyaan. Sweeper menjawab langsung atau membagi kerja ke tim." }
                        p { class: "muted small", "Mode Diskusi: sebut agen dengan @nama." }
                        if let Some(why) = unready {
                            p { class: "muted small", "{why}" }
                            button { class: "btn", onclick: move |_| st.goto(Page::Settings), "Buka Pengaturan" }
                        }
                    }
                }
                for m in msgs {
                    Bubble { key: "{m.id}", msg: m }
                }
                if busy {
                    div { class: "line thinking h{hue(&working)}",
                        div { class: "gutter", "{working}" }
                        div { class: "text", span { class: "spin" } " berpikir…" }
                    }
                }
            }
            if let Some(p) = st.prompt.read().clone() {
                div { class: "banner warn ask",
                    span { "{p.agent} sedang {p.status.label()}. Bangunkan (lembur 1 jam) atau lewati?" }
                    div { class: "ask-btns",
                        button { class: "btn primary", onclick: move |_| st.answer_prompt(Decision::Wake), "Bangunkan" }
                        button { class: "btn", onclick: move |_| st.answer_prompt(Decision::Skip), "Lewati" }
                    }
                }
            }
            if let Some(e) = err {
                div { class: "banner err",
                    span { "{e}" }
                    button { class: "icon-btn", onclick: move |_| st.error.set(None), "×" }
                }
            }
            div { class: "composer",
                span { class: "prompt", "❯" }
                textarea {
                    rows: "1",
                    placeholder: "Tulis tugas…",
                    value: "{input}",
                    oninput: move |e| input.set(e.value()),
                    onkeydown: move |e| {
                        if e.key() == Key::Enter && !e.modifiers().shift() {
                            e.prevent_default();
                            do_send();
                        }
                    },
                }
                button {
                    class: "send",
                    disabled: busy,
                    aria_label: "Kirim",
                    onclick: move |_| do_send(),
                    "↑"
                }
            }
        }
    }
}

#[component]
fn DiscussionView() -> Element {
    let mut st = use_context::<AppState>();
    let mut input = use_signal(String::new);
    let msgs = st.discussion.read().clone();
    let busy = *st.busy.read();
    let working = st.working.read().clone();
    let err = st.error.read().clone();
    let fallback = st.fallback.read().clone();
    let unready = st.discussion_precheck();
    let settings = st.settings.read().clone();
    let team = st.agents.read().clone();

    use_effect(move || {
        let _ = st.discussion.read().len();
        let _ = st.busy.read();
        let _ = document::eval(SCROLL_JS);
    });

    let mut do_send = move || {
        let text = input.read().trim().to_string();
        if text.is_empty() {
            return;
        }
        if let Some(e) = st.discussion_precheck() {
            st.error.set(Some(e));
            return;
        }
        input.set(String::new());
        spawn(async move {
            st.discuss(text).await;
        });
    };

    rsx! {
        div { class: "chat",
            div { class: "msgs", id: "msgs",
                div { class: "card",
                    p { class: "muted small",
                        "Semua agen menjawab bergantian dengan provider dan modelnya sendiri. Sebut @nama untuk ronde kedua."
                    }
                    div { class: "chips",
                        for a in team.iter() {
                            {
                                let (p, m) = a.resolved(&settings);
                                let model = if m.trim().is_empty() { "model belum diatur" } else { m.as_str() };
                                let status = st.status_of(a);
                                rsx! {
                                    span { key: "{a.id}", class: "chip",
                                        "{status.emoji()} {a.name} · {p.label()} · {model}"
                                    }
                                }
                            }
                        }
                    }
                    if let Some(why) = unready {
                        p { class: "muted small", "{why}" }
                        button { class: "btn", onclick: move |_| st.goto(Page::Settings), "Buka Pengaturan" }
                    }
                }
                for msg in msgs {
                    div { key: "{msg.id}",
                        if msg.role == Role::User {
                            div { class: "row right",
                                div { class: "bubble me", div { class: "text", "{msg.text}" } }
                            }
                        } else if msg.role == Role::Handoff {
                            div { class: "handoff", "↪ {msg.text}" }
                        } else {
                            div { class: "row",
                                div { class: "bubble",
                                    div { class: "who", "{msg.agent}" }
                                    div { class: "text", "{msg.text}" }
                                }
                            }
                        }
                    }
                }
                if busy {
                    div { class: "row",
                        div { class: "bubble thinking",
                            div { class: "who",
                                "💭 {working.clone().unwrap_or_else(|| \"Agen\".to_string())} sedang mengetik"
                            }
                            div { class: "dots", span {} span {} span {} }
                        }
                    }
                }
            }
            if let Some(p) = st.prompt.read().clone() {
                div { class: "banner warn ask",
                    span { "{p.agent} sedang {p.status.label()}. Bangunkan (lembur 1 jam) atau lewati?" }
                    div { class: "ask-btns",
                        button { class: "btn primary", onclick: move |_| st.answer_prompt(Decision::Wake), "Bangunkan" }
                        button { class: "btn", onclick: move |_| st.answer_prompt(Decision::Skip), "Lewati" }
                    }
                }
            }
            if let Some(e) = err {
                div { class: "banner err",
                    span { "{e}" }
                    if let Some(q) = fallback {
                        button {
                            class: "btn",
                            onclick: move |_| {
                                st.goto(Page::Chat);
                                let q = q.clone();
                                spawn(async move {
                                    st.send(q).await;
                                });
                            },
                            "Lanjut di Chat"
                        }
                    }
                    button { class: "icon-btn", onclick: move |_| st.error.set(None), "×" }
                }
            }
            div { class: "composer",
                span { class: "prompt", "❯" }
                textarea {
                    rows: "1",
                    placeholder: "Tulis untuk ruang diskusi… (sebut @nama)",
                    value: "{input}",
                    oninput: move |e| input.set(e.value()),
                    onkeydown: move |e| {
                        if e.key() == Key::Enter && !e.modifiers().shift() {
                            e.prevent_default();
                            do_send();
                        }
                    },
                }
                button {
                    class: "send",
                    disabled: busy,
                    aria_label: "Kirim",
                    onclick: move |_| do_send(),
                    "↑"
                }
            }
        }
    }
}

#[component]
fn Avatar(name: String, status: Status, thinking: bool) -> Element {
    let initial: String = name.chars().take(1).collect();
    let (class, badge) = if thinking {
        ("avatar think", "💭")
    } else {
        match status {
            Status::Working => ("avatar", ""),
            Status::Coffee => ("avatar coffee", "☕"),
            Status::Lunch => ("avatar lunch", "🍽️"),
            Status::Sleeping => ("avatar sleep", "💤"),
        }
    };
    let h = hue(&name);
    rsx! {
        div { class: "{class} h{h}",
            "{initial}"
            if !badge.is_empty() {
                span { class: "badge", "{badge}" }
            }
        }
    }
}

#[component]
fn TeamView() -> Element {
    let mut st = use_context::<AppState>();
    let mut editing = use_signal(|| None::<String>);
    let agents = st.agents.read().clone();
    let open = editing.read().clone();
    let settings = st.settings.read().clone();

    let add = move |_| {
        let id = format!("a{}", platform::now_ms());
        st.agents.with_mut(|a| {
            a.push(Agent::member(
                &id,
                "Agen baru",
                "Tulis job singkat agen ini",
                "Kamu anggota tim. Kerjakan tugasmu dengan jelas dalam Bahasa Indonesia.",
            ))
        });
        st.save_agents();
        editing.set(Some(id));
    };

    rsx! {
        div { class: "page",
            for a in agents {
                {
                    let id = a.id.clone();
                    let is_open = open.as_deref() == Some(a.id.as_str());
                    let status = st.status_of(&a);
                    let thinking = *st.busy.read() && st.working.read().as_deref() == Some(a.name.as_str());
                    let (gp, _) = a.resolved(&settings);
                    let gmodel = settings.model(gp).to_string();
                    rsx! {
                        div { key: "{a.id}", class: "card",
                            button {
                                class: "agent-row",
                                onclick: {
                                    let id = id.clone();
                                    move |_| editing.set(if is_open { None } else { Some(id.clone()) })
                                },
                                Avatar { name: a.name.clone(), status, thinking }
                                div { class: "grow",
                                    strong { "{a.name}" }
                                    if a.is_leader {
                                        span { class: "tag", "Pemimpin" }
                                    }
                                    span { class: "tag", "{status.emoji()} {status.label()}" }
                                    p { class: "muted small", "{a.role}" }
                                }
                                span { class: "muted", if is_open { "▾" } else { "▸" } }
                            }
                            if is_open {
                                label { "Nama" }
                                input {
                                    value: "{a.name}",
                                    oninput: {
                                        let id = id.clone();
                                        move |e| {
                                            let v = e.value();
                                            st.agents.with_mut(|l| if let Some(x) = l.iter_mut().find(|x| x.id == id) { x.name = v });
                                            st.save_agents();
                                        }
                                    },
                                }
                                label { "Job (dibaca Sweeper saat membagi tugas)" }
                                input {
                                    value: "{a.role}",
                                    oninput: {
                                        let id = id.clone();
                                        move |e| {
                                            let v = e.value();
                                            st.agents.with_mut(|l| if let Some(x) = l.iter_mut().find(|x| x.id == id) { x.role = v });
                                            st.save_agents();
                                        }
                                    },
                                }
                                label { "Instruksi" }
                                textarea {
                                    class: "area",
                                    rows: "5",
                                    value: "{a.prompt}",
                                    oninput: {
                                        let id = id.clone();
                                        move |e| {
                                            let v = e.value();
                                            st.agents.with_mut(|l| if let Some(x) = l.iter_mut().find(|x| x.id == id) { x.prompt = v });
                                            st.save_agents();
                                        }
                                    },
                                }
                                label { "Provider (Ikut global = pengaturan di atas)" }
                                select {
                                    value: "{a.provider.map(|p| p.id()).unwrap_or(\"global\")}",
                                    onchange: {
                                        let id = id.clone();
                                        move |e| {
                                            let p = Provider::from_id(e.value().as_str());
                                            st.agents.with_mut(|l| if let Some(x) = l.iter_mut().find(|x| x.id == id) { x.provider = p });
                                            st.save_agents();
                                        }
                                    },
                                    option { value: "global", selected: a.provider.is_none(), "Ikut global" }
                                    for p in Provider::ALL {
                                        option {
                                            key: "{p.id()}",
                                            value: "{p.id()}",
                                            selected: a.provider == Some(p),
                                            "{p.label()}"
                                        }
                                    }
                                }
                                label { "Model (kosong = ikut global)" }
                                input {
                                    spellcheck: false,
                                    placeholder: "ikut global: {gmodel}",
                                    value: "{a.model}",
                                    oninput: {
                                        let id = id.clone();
                                        move |e| {
                                            let v = e.value();
                                            st.agents.with_mut(|l| if let Some(x) = l.iter_mut().find(|x| x.id == id) { x.model = v });
                                            st.save_agents();
                                        }
                                    },
                                }
                                if !a.is_leader {
                                    div { class: "row-between",
                                        label { "Jam masuk" }
                                        input {
                                            r#type: "time",
                                            value: "{format_hm(a.start_min)}",
                                            onchange: {
                                                let id = id.clone();
                                                move |e| {
                                                    if let Some(m) = parse_hm(&e.value()) {
                                                        st.agents.with_mut(|l| if let Some(x) = l.iter_mut().find(|x| x.id == id) { x.start_min = m });
                                                        st.save_agents();
                                                    }
                                                }
                                            },
                                        }
                                        label { "Pulang" }
                                        input {
                                            r#type: "time",
                                            value: "{format_hm(a.end_min)}",
                                            onchange: {
                                                let id = id.clone();
                                                move |e| {
                                                    if let Some(m) = parse_hm(&e.value()) {
                                                        st.agents.with_mut(|l| if let Some(x) = l.iter_mut().find(|x| x.id == id) { x.end_min = m });
                                                        st.save_agents();
                                                    }
                                                }
                                            },
                                        }
                                    }
                                    if status != Status::Working {
                                        button {
                                            class: "btn",
                                            onclick: {
                                                let id = id.clone();
                                                move |_| st.wake_agent(&id)
                                            },
                                            "Bangunkan (lembur 1 jam)"
                                        }
                                    }
                                    button {
                                        class: "btn danger",
                                        onclick: {
                                            let id = id.clone();
                                            move |_| {
                                                st.agents.with_mut(|l| l.retain(|x| x.id != id));
                                                st.save_agents();
                                                editing.set(None);
                                            }
                                        },
                                        "Hapus agen"
                                    }
                                }
                            }
                        }
                    }
                }
            }
            button { class: "btn wide", onclick: add, "+ Tambah agen" }
            p { class: "muted small", "Sweeper membaca kolom Job untuk memutuskan siapa mengerjakan apa." }
        }
    }
}

#[component]
fn ReportsView() -> Element {
    let mut st = use_context::<AppState>();
    let mut reports: Vec<Message> = st
        .messages
        .read()
        .iter()
        .filter(|m| m.role == Role::Report)
        .cloned()
        .collect();
    reports.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    let selected = *st.selected_report.read();
    let detail = selected.and_then(|id| reports.iter().find(|r| r.id == id).cloned());

    rsx! {
        div { class: "page",
            if let Some(r) = detail {
                div { class: "card",
                    div { class: "row-between",
                        button { class: "link", onclick: move |_| st.selected_report.set(None), "‹ Semua laporan" }
                        button {
                            class: "link danger-text",
                            onclick: {
                                let id = r.id;
                                move |_| st.delete_report(id)
                            },
                            "Hapus"
                        }
                    }
                    div { class: "row-between",
                        button {
                            class: "btn",
                            onclick: {
                                let t = r.text.clone();
                                move |_| platform::copy_text(&t)
                            },
                            "Salin"
                        }
                        button {
                            class: "btn primary",
                            onclick: {
                                let t = r.text.clone();
                                let n = platform::safe_filename(&r.agent, "md");
                                move |_| platform::download_text(&n, &t)
                            },
                            "Unduh .md"
                        }
                    }
                    div { class: "md", dangerous_inner_html: render_html(&r.text) }
                }
            } else if reports.is_empty() {
                div { class: "card",
                    p { class: "muted", "Belum ada laporan. Laporan dibuat saat Sweeper membagi tugas ke tim." }
                }
            } else {
                for r in reports {
                    button {
                        key: "{r.id}",
                        class: "card report-card",
                        onclick: {
                            let id = r.id;
                            move |_| st.selected_report.set(Some(id))
                        },
                        strong { "{r.agent}" }
                        p { class: "muted small clamp", "{r.text}" }
                    }
                }
            }
        }
    }
}

type Note = Option<(bool, String)>;

#[component]
fn SettingsView() -> Element {
    let mut st = use_context::<AppState>();
    let s = st.settings.read().clone();
    let prov = s.provider;
    let cfg = s.config(prov);
    let mut fetch_note = use_signal(|| None::<(bool, String)>);
    let mut fetching = use_signal(|| false);
    let mut upd_note = use_signal(|| None::<(bool, String)>);
    let mut upd_apk = use_signal(|| None::<String>);
    let mut upd_page = use_signal(|| None::<String>);
    let mut checking = use_signal(|| false);

    let fetch = move |_| {
        spawn(async move {
            let s = st.settings.peek().clone();
            let p = s.provider;
            if p.needs_key() && s.api_key(p).trim().is_empty() {
                fetch_note.set(Some((false, "Isi API key dulu.".into())));
                return;
            }
            fetching.set(true);
            fetch_note.set(None);
            let key = s.api_key(p).to_string();
            let base = s.base_url(p);
            let b = Backend {
                provider: p,
                api_key: &key,
                base_url: &base,
            };
            let res = list_models(&ReqwestClient::new(), &b, s.free_only).await;
            match res {
                Ok(list) if list.is_empty() => {
                    fetch_note.set(Some((false, "Tidak ada model yang cocok.".into())));
                }
                Ok(list) => {
                    let n = list.len();
                    st.change_settings(|s| {
                        let c = s.config_mut(p);
                        if !list.contains(&c.model) {
                            c.model = list[0].clone();
                        }
                        c.models = list;
                    });
                    fetch_note.set(Some((true, format!("{n} model ditemukan."))));
                }
                Err(e) => fetch_note.set(Some((false, e.to_string()))),
            }
            fetching.set(false);
        });
    };

    let check_update = move |_| {
        spawn(async move {
            checking.set(true);
            upd_note.set(None);
            upd_apk.set(None);
            upd_page.set(None);
            match check(&ReqwestClient::new(), REPO, VERSION).await {
                Ok(UpdateStatus::UpToDate) => {
                    upd_note.set(Some((true, format!("Sudah versi terbaru ({VERSION})."))));
                }
                Ok(UpdateStatus::Available(r)) => {
                    upd_note.set(Some((
                        true,
                        format!("Versi {} tersedia (kamu {VERSION}).", r.version),
                    )));
                    upd_apk.set(r.apk_url);
                    upd_page.set(Some(r.page_url));
                }
                Err(e) => upd_note.set(Some((false, e.to_string()))),
            }
            checking.set(false);
        });
    };

    let models = cfg.models.clone();
    let model_in_list = models.contains(&cfg.model);
    let note: Note = fetch_note.read().clone();
    let unote: Note = upd_note.read().clone();
    let apk = upd_apk.read().clone();
    let page_url = upd_page.read().clone();
    let releases_url = format!("https://github.com/{REPO}/releases/latest");

    rsx! {
        div { class: "page",
            if IS_WEB {
                div { class: "banner warn",
                    "Versi web menyimpan API key di localStorage browser ini. Hapus key setelah selesai bila komputernya dipakai orang lain."
                }
            }

            div { class: "section-title", "Provider AI" }
            div { class: "card",
                div { class: "chips",
                    for p in Provider::ALL {
                        button {
                            key: "{p.id()}",
                            class: if p == prov { "chip on" } else { "chip" },
                            onclick: move |_| st.change_settings(|s| s.provider = p),
                            "{p.label()}"
                        }
                    }
                }

                if prov.needs_key() {
                    label { "API key" }
                    input {
                        r#type: "password",
                        autocomplete: "off",
                        spellcheck: false,
                        placeholder: "tempel API key",
                        value: "{cfg.api_key}",
                        oninput: move |e| {
                            let v = e.value();
                            st.change_settings(|s| s.config_mut(prov).api_key = v);
                        },
                    }
                    if let Some(url) = prov.key_url() {
                        button { class: "link", onclick: move |_| platform::open_url(url), "Buat API key gratis" }
                    }
                }

                label { "Base URL" }
                input {
                    r#type: "url",
                    spellcheck: false,
                    placeholder: "{prov.default_base()}",
                    value: "{cfg.base_url}",
                    oninput: move |e| {
                        let v = e.value();
                        st.change_settings(|s| s.config_mut(prov).base_url = v);
                    },
                }
                if prov == Provider::NineRouter && IS_WEB {
                    p { class: "muted small",
                        "9router berjalan di localhost (http), dan browser memblokirnya dari halaman https. Pakai APK untuk 9router."
                    }
                }

                if prov.needs_account_id() {
                    p { class: "muted small",
                        "Ganti {{ACCOUNT_ID}} di Base URL dengan Account ID Cloudflare milikmu. Kamu menemukannya di dashboard Cloudflare, menu Workers AI."
                    }
                }
                if IS_WEB && !prov.web_friendly() && prov != Provider::NineRouter {
                    p { class: "muted small",
                        "Browser biasanya memblokir panggilan langsung ke provider ini (CORS). Pakai APK, atau biarkan auto-switch memilih provider lain."
                    }
                }
                if prov == Provider::Pollinations {
                    p { class: "muted small", "Tanpa API key. Layanan publik ini mengubah kuota dan model tanpa pemberitahuan, jadi taruh di ujung rantai." }
                }

                if prov == Provider::OpenRouter {
                    label { class: "check",
                        input {
                            r#type: "checkbox",
                            checked: s.free_only,
                            onchange: move |e| {
                                let v = e.checked();
                                st.change_settings(|s| s.free_only = v);
                            },
                        }
                        "Hanya model gratis (:free)"
                    }
                }
                label { class: "check",
                    input {
                        r#type: "checkbox",
                        checked: s.fallback,
                        onchange: move |e| {
                            let v = e.checked();
                            st.change_settings(|s| s.fallback = v);
                        },
                    }
                    "Coba model lain bila kena limit"
                }

                button { class: "btn", disabled: fetching(), onclick: fetch,
                    if fetching() { "Mengambil…" } else { "Ambil daftar model" }
                }
                if let Some((ok, msg)) = note {
                    p { class: if ok { "note ok" } else { "note bad" }, "{msg}" }
                }

                label { "Model" }
                if models.is_empty() {
                    input {
                        spellcheck: false,
                        placeholder: "mis. gemini-2.0-flash",
                        value: "{cfg.model}",
                        oninput: move |e| {
                            let v = e.value();
                            st.change_settings(|s| s.config_mut(prov).model = v);
                        },
                    }
                } else {
                    select {
                        value: "{cfg.model}",
                        onchange: move |e| {
                            let v = e.value();
                            st.change_settings(|s| s.config_mut(prov).model = v);
                        },
                        if !model_in_list && !cfg.model.is_empty() {
                            option { value: "{cfg.model}", "{cfg.model}" }
                        }
                        for m in models {
                            option { key: "{m}", value: "{m}", selected: m == cfg.model, "{m}" }
                        }
                    }
                }
            }

            crate::settings_extra::FailoverCard {}
            crate::settings_extra::VoiceCard {}

            div { class: "section-title", "Tim" }
            div { class: "card",
                div { class: "row-between",
                    span { "Maksimal langkah agen per pertanyaan" }
                    div { class: "stepper",
                        button {
                            class: "icon-btn",
                            onclick: move |_| st.change_settings(|s| s.max_steps = s.max_steps.saturating_sub(1).clamp(1, 8)),
                            "−"
                        }
                        strong { "{s.steps()}" }
                        button {
                            class: "icon-btn",
                            onclick: move |_| st.change_settings(|s| s.max_steps = (s.max_steps + 1).clamp(1, 8)),
                            "+"
                        }
                    }
                }
            }

            div { class: "section-title", "Pembaruan" }
            div { class: "card",
                p { class: "small", "Versi terpasang: {VERSION}" }
                if IS_WEB {
                    p { class: "muted small", "Kamu memakai versi web, otomatis selalu yang terbaru. Muat ulang halaman untuk memperbarui." }
                    if !REPO.is_empty() {
                        button { class: "link", onclick: move |_| platform::open_url(&releases_url), "Unduh aplikasi APK" }
                    }
                } else if REPO.is_empty() {
                    p { class: "muted small", "Build lokal: repo GitHub tidak diketahui, cek update dinonaktifkan." }
                } else {
                    button { class: "btn", disabled: checking(), onclick: check_update,
                        if checking() { "Memeriksa…" } else { "Cek update" }
                    }
                    if let Some((ok, msg)) = unote {
                        p { class: if ok { "note ok" } else { "note bad" }, "{msg}" }
                    }
                    if let Some(url) = apk {
                        button { class: "btn primary", onclick: move |_| platform::open_url(&url), "Unduh APK" }
                    } else if let Some(url) = page_url {
                        button { class: "link", onclick: move |_| platform::open_url(&url), "Buka halaman rilis" }
                    }
                }
            }
        }
    }
}
