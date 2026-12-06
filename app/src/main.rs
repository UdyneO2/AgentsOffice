mod eyes;
mod platform;
mod settings_extra;
mod state;
mod store;
mod ui;
mod voice;

use dioxus::prelude::*;
use state::{AppState, Page};
use sweeper_core::model::Settings;

const CSS: &str = include_str!("../assets/style.css");
const ICON_SVG: &str = include_str!("../../branding/icon.svg");

/// Ikon rubah sebagai data URI untuk favicon (tanpa berkas tambahan).
fn icon_href() -> String {
    let enc: String = ICON_SVG
        .chars()
        .map(|c| match c {
            '<' => "%3C".to_string(),
            '>' => "%3E".to_string(),
            '#' => "%23".to_string(),
            '"' => "'".to_string(),
            '\n' => String::new(),
            c => c.to_string(),
        })
        .collect();
    format!("data:image/svg+xml,{enc}")
}

fn main() {
    dioxus::launch(App);
}

#[component]
fn App() -> Element {
    let state = AppState {
        settings: use_signal(Settings::default),
        chats: use_signal(Vec::new),
        messages: use_signal(Vec::new),
        discussion: use_signal(Vec::new),
        fallback: use_signal(|| None),
        agents: use_signal(sweeper_core::model::default_team),
        working: use_signal(|| None),
        tz_offset: use_signal(|| 420),
        tick: use_signal(|| 0),
        prompt: use_signal(|| None),
        prompt_tx: use_signal(|| None),
        selected_report: use_signal(|| None),
        current: use_signal(|| None),
        next_id: use_signal(|| 1),
        loaded: use_signal(|| false),
        busy: use_signal(|| false),
        page: use_signal(|| Page::Chat),
        sidebar_open: use_signal(|| false),
        error: use_signal(|| None),
        cooldowns: use_signal(Default::default),
        tts: use_signal(Default::default),
        speaking: use_signal(|| None),
        subtitle: use_signal(|| None),
        voice_note: use_signal(|| None),
    };
    use_context_provider(|| state);

    use_hook(move || {
        let mut st = state;
        spawn(async move {
            let l = store::load().await;
            st.settings.set(l.settings);
            st.chats.set(l.chats);
            st.messages.set(l.messages);
            st.discussion.set(l.discussion);
            st.agents.set(l.agents);
            st.cooldowns.set(l.cooldowns);
            st.tts.set(l.tts);
            st.tz_offset.set(l.tz_offset);
            st.next_id.set(l.next_id);
            st.loaded.set(true);
            // Segarkan status agen (jam) tiap 30 detik.
            loop {
                let mut ev = document::eval("setTimeout(() => dioxus.send(1), 30000)");
                if ev.recv::<i32>().await.is_err() {
                    break;
                }
                st.tick.with_mut(|t| *t += 1);
            }
        });
    });

    rsx! {
        document::Title { "Sweeper" }
        document::Meta { name: "viewport", content: "width=device-width, initial-scale=1, viewport-fit=cover" }
        document::Link { rel: "icon", href: icon_href() }
        document::Meta { name: "theme-color", content: "#0a0a0a" }
        style { dangerous_inner_html: CSS }
        if *state.loaded.read() {
            ui::Shell {}
        } else {
            div { class: "boot", "Memuat…" }
        }
    }
}
