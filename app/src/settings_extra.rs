//! Bagian Pengaturan tambahan: rantai failover provider dan suara (TTS).

use crate::state::AppState;
use crate::voice;
use dioxus::prelude::*;
use sweeper_core::tts::{Engine, Voice};

#[component]
pub fn FailoverCard() -> Element {
    let mut st = use_context::<AppState>();
    let s = st.settings.read().clone();
    let order = s.chain_order();
    let cd = st.cooldowns.read().clone();
    let now = crate::platform::now_ms();
    let cooling = !cd.is_empty() && cd.soonest(now).is_some();

    rsx! {
        div { class: "section-title", "Auto-switch provider" }
        div { class: "card",
            label { class: "check",
                input {
                    r#type: "checkbox",
                    checked: s.auto_switch,
                    onchange: move |e| {
                        let v = e.checked();
                        st.change_settings(|s| s.auto_switch = v);
                    },
                }
                "Pindah otomatis bila kuota habis atau error"
            }
            p { class: "muted small",
                "Sweeper mencoba provider dari atas ke bawah. Provider tanpa key ikut hanya bila memang tidak butuh key. Taruh provider lokal di ujung."
            }
            for (i, p) in order.iter().copied().enumerate() {
                {
                    let ready = s.is_ready(p);
                    let web_warn = crate::platform::IS_WEB && !p.web_friendly() && !p.is_local();
                    rsx! {
                        div { key: "{p.id()}", class: "row-between chain-row",
                            span {
                                span { class: if ready { "dot on" } else { "dot" } }
                                " {i + 1}. {p.label()}"
                                if web_warn { span { class: "muted small", "  (mungkin diblokir browser, aman di APK)" } }
                                if !ready && p.needs_account_id() { span { class: "muted small", "  (isi Account ID di Base URL)" } }
                            }
                            div { class: "stepper",
                                button {
                                    class: "icon-btn",
                                    disabled: i == 0,
                                    onclick: move |_| st.change_settings(|s| {
                                        let mut o = s.chain_order();
                                        if i > 0 { o.swap(i, i - 1); }
                                        s.chain = o;
                                    }),
                                    "↑"
                                }
                                button {
                                    class: "icon-btn",
                                    disabled: i + 1 == order.len(),
                                    onclick: move |_| st.change_settings(|s| {
                                        let mut o = s.chain_order();
                                        if i + 1 < o.len() { o.swap(i, i + 1); }
                                        s.chain = o;
                                    }),
                                    "↓"
                                }
                            }
                        }
                    }
                }
            }
            if cooling {
                p { class: "muted small", "Beberapa model sedang istirahat karena kuota habis atau error." }
                button {
                    class: "btn",
                    onclick: move |_| {
                        st.cooldowns.with_mut(|c| c.clear());
                        crate::store::save_cooldowns(&st.cooldowns.peek());
                    },
                    "Reset cooldown"
                }
            }
        }
    }
}

#[component]
pub fn VoiceCard() -> Element {
    let mut st = use_context::<AppState>();
    let cfg = st.tts.read().clone();
    let agents = st.agents.read().clone();
    let mut voices = use_signal(Vec::<String>::new);
    let mut sel = use_signal(|| "".to_string()); // "" = suara bawaan semua agen
    let mut busy = use_signal(|| false);
    let mut title = use_signal(|| "Suara Sweeper".to_string());

    use_hook(move || {
        spawn(async move {
            voices.set(voice::device_voices().await);
        });
    });

    let key = sel.read().clone();
    let current: Voice = if key.is_empty() { cfg.default_voice.clone() } else { cfg.voice_for(&key) };
    let note = st.voice_note.read().clone();

    let mut edit = move |f: Box<dyn FnOnce(&mut Voice)>| {
        let k = sel.peek().clone();
        st.tts.with_mut(|t| {
            if k.is_empty() {
                f(&mut t.default_voice);
            } else {
                let base = t.voices.get(&k).cloned().unwrap_or_else(|| t.default_voice.clone());
                let mut v = base;
                f(&mut v);
                t.voices.insert(k, v);
            }
        });
        st.save_tts();
    };

    rsx! {
        div { class: "section-title", "Suara (TTS)" }
        div { class: "card",
            label { class: "check",
                input {
                    r#type: "checkbox",
                    checked: cfg.auto_speak,
                    onchange: move |e| {
                        let v = e.checked();
                        st.tts.with_mut(|t| t.auto_speak = v);
                        st.save_tts();
                    },
                }
                "Bacakan jawaban agen otomatis"
            }

            label { "Atur suara untuk" }
            select {
                value: "{key}",
                onchange: move |e| sel.set(e.value()),
                option { value: "", "Semua agen (bawaan)" }
                for a in agents {
                    option { key: "{a.id}", value: "{a.id}", selected: key == a.id, "{a.name}" }
                }
            }

            label { "Mesin suara" }
            div { class: "chips",
                button {
                    class: if current.engine == Engine::Device { "chip on" } else { "chip" },
                    onclick: move |_| edit(Box::new(|v| v.engine = Engine::Device)),
                    "Perangkat (offline)"
                }
                button {
                    class: if current.engine == Engine::Cloud { "chip on" } else { "chip" },
                    onclick: move |_| edit(Box::new(|v| v.engine = Engine::Cloud)),
                    "Kloning (online)"
                }
            }

            if current.engine == Engine::Device {
                label { "Suara perangkat" }
                select {
                    value: "{current.device_voice}",
                    onchange: move |e| {
                        let v = e.value();
                        edit(Box::new(move |x| x.device_voice = v));
                    },
                    option { value: "", "Bawaan sistem" }
                    for n in voices.read().clone() {
                        option { key: "{n}", value: "{n}", selected: n == current.device_voice, "{n}" }
                    }
                }
                if voices.read().is_empty() {
                    p { class: "muted small", "Perangkat belum melaporkan suara. Pasang data suara Bahasa Indonesia di pengaturan Text-to-speech Android." }
                }
            } else {
                label { "API key Fish Audio" }
                input {
                    r#type: "password",
                    autocomplete: "off",
                    spellcheck: false,
                    placeholder: "tempel API key",
                    value: "{cfg.cloud_key}",
                    oninput: move |e| {
                        let v = e.value();
                        st.tts.with_mut(|t| t.cloud_key = v);
                        st.save_tts();
                    },
                }
                button { class: "link", onclick: move |_| crate::platform::open_url("https://fish.audio/go-api/"), "Buat API key" }

                label { "Latih suara baru dari rekaman" }
                input {
                    placeholder: "Nama suara",
                    value: "{title}",
                    oninput: move |e| title.set(e.value()),
                }
                button {
                    class: "btn",
                    disabled: busy() || cfg.cloud_key.trim().is_empty(),
                    onclick: move |_| {
                        spawn(async move {
                            busy.set(true);
                            st.voice_note.set(None);
                            let key = st.tts.peek().cloud_key.clone();
                            match voice::clone_voice(&key, &title.peek()).await {
                                Ok(id) => {
                                    edit(Box::new(move |v| { v.cloud_id = id; v.engine = Engine::Cloud; }));
                                    st.voice_note.set(Some("Suara berhasil dilatih dan dipasang.".into()));
                                }
                                Err(e) => st.voice_note.set(Some(format!("Gagal melatih suara: {e}"))),
                            }
                            busy.set(false);
                        });
                    },
                    if busy() { "Mengunggah…" } else { "Pilih rekaman lalu latih" }
                }
                p { class: "muted small",
                    "Unggah 1 sampai 20 berkas audio bersih; rekaman beberapa menit memberi hasil lebih baik. Suara kloning butuh internet dan memakai kuota akun Fish Audio-mu. Pakai suara milikmu atau suara yang pemiliknya izinkan."
                }
                label { "ID model suara (terisi otomatis)" }
                input {
                    spellcheck: false,
                    value: "{current.cloud_id}",
                    oninput: move |e| {
                        let v = e.value();
                        edit(Box::new(move |x| x.cloud_id = v));
                    },
                }
            }

            label { "Kecepatan {current.rate:.1}x" }
            input {
                r#type: "range", min: "0.5", max: "2", step: "0.1",
                value: "{current.rate}",
                oninput: move |e| {
                    let v: f32 = e.value().parse().unwrap_or(1.0);
                    edit(Box::new(move |x| x.rate = v));
                },
            }
            if current.engine == Engine::Device {
                label { "Nada {current.pitch:.1}" }
                input {
                    r#type: "range", min: "0", max: "2", step: "0.1",
                    value: "{current.pitch}",
                    oninput: move |e| {
                        let v: f32 = e.value().parse().unwrap_or(1.0);
                        edit(Box::new(move |x| x.pitch = v));
                    },
                }
            }

            div { class: "ask-btns",
                button {
                    class: "btn",
                    onclick: move |_| {
                        spawn(async move {
                            let cfg = st.tts.peek().clone();
                            let k = sel.peek().clone();
                            let v = if k.is_empty() { cfg.default_voice.clone() } else { cfg.voice_for(&k) };
                            if let Err(e) = voice::speak(&cfg, &v, "Halo, ini suara Sweeper.").await {
                                st.voice_note.set(Some(format!("Suara gagal: {e}")));
                            }
                        });
                    },
                    "Coba suara"
                }
                button { class: "btn", onclick: move |_| voice::stop(), "Berhenti" }
            }
            if let Some(n) = note {
                p { class: "note", "{n}" }
            }
        }
    }
}
