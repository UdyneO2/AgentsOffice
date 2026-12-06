//! Jembatan suara ke JavaScript: suara perangkat (SpeechSynthesis, offline), suara
//! hasil kloning Fish Audio (internet), dan upload sampel untuk melatih suara.

use dioxus::document::eval;
use serde::Deserialize;
use sweeper_core::tts::{build_fish_tts_request, Engine, TtsConfig, Voice, FISH_BASE};

fn js(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into())
}

/// Hentikan semua suara dan kosongkan antrean.
pub fn stop() {
    let _ = eval(
        "try{window.__swq=[];if(window.__swa){window.__swa.pause();window.__swa=null}speechSynthesis.cancel()}catch(e){}",
    );
}

/// Daftar nama suara perangkat. Di beberapa WebView daftar baru terisi setelah beberapa saat.
pub async fn device_voices() -> Vec<String> {
    let mut ev = eval(
        r#"
        var done = false;
        function send(){ if(done) return; done = true;
          try { dioxus.send(speechSynthesis.getVoices().map(function(v){return v.name + ' (' + v.lang + ')'})); }
          catch(e){ dioxus.send([]); } }
        try {
          if (speechSynthesis.getVoices().length) send();
          else { speechSynthesis.onvoiceschanged = send; setTimeout(send, 1500); }
        } catch(e){ send(); }
        "#,
    );
    ev.recv::<Vec<String>>().await.unwrap_or_default()
}

/// Nama suara tanpa bagian bahasa " (id-ID)".
fn voice_name(label: &str) -> &str {
    label.rsplit_once(" (").map(|(n, _)| n).unwrap_or(label)
}

#[derive(Deserialize, Default)]
struct Spoken {
    ok: bool,
    #[serde(default)]
    err: String,
}

/// Bacakan teks. `on_start` dipanggil lewat hasil await; fungsi selesai setelah suara berhenti.
/// Mengembalikan pesan error bila gagal.
pub async fn speak(cfg: &TtsConfig, voice: &Voice, text: &str) -> Result<(), String> {
    let voice = voice.clamped();
    let script = match voice.effective_engine(cfg) {
        Engine::Device => format!(
            r#"
            (async function(){{
              try {{
                var u = new SpeechSynthesisUtterance({text});
                var want = {name};
                if (want) {{ var f = speechSynthesis.getVoices().filter(function(v){{return v.name===want}})[0]; if (f) {{ u.voice = f; u.lang = f.lang; }} }}
                u.rate = {rate}; u.pitch = {pitch};
                await new Promise(function(res, rej){{ u.onend = res; u.onerror = function(e){{ rej(e.error || 'gagal') }}; speechSynthesis.speak(u); }});
                dioxus.send({{ok:true}});
              }} catch(e) {{ dioxus.send({{ok:false, err:String(e)}}); }}
            }})();
            "#,
            text = js(text),
            name = js(voice_name(&voice.device_voice)),
            rate = voice.rate,
            pitch = voice.pitch,
        ),
        Engine::Cloud => {
            let req = build_fish_tts_request(cfg, &voice, text);
            let headers: serde_json::Value = req
                .headers
                .iter()
                .map(|(k, v)| (k.clone(), serde_json::Value::String(v.clone())))
                .collect::<serde_json::Map<_, _>>()
                .into();
            format!(
                r#"
                (async function(){{
                  try {{
                    var r = await fetch({url}, {{method:'POST', headers:{headers}, body:{body}}});
                    if (!r.ok) {{ dioxus.send({{ok:false, err:'HTTP ' + r.status}}); return; }}
                    var blob = await r.blob();
                    var a = new Audio(URL.createObjectURL(blob));
                    window.__swa = a;
                    a.onended = function(){{ URL.revokeObjectURL(a.src); dioxus.send({{ok:true}}); }};
                    a.onerror = function(){{ dioxus.send({{ok:false, err:'audio gagal diputar'}}); }};
                    await a.play();
                  }} catch(e) {{ dioxus.send({{ok:false, err:String(e)}}); }}
                }})();
                "#,
                url = js(&req.url),
                headers = headers,
                body = js(req.body.as_deref().unwrap_or("{}")),
            )
        }
    };
    let mut ev = eval(&script);
    match ev.recv::<Spoken>().await {
        Ok(s) if s.ok => Ok(()),
        Ok(s) => Err(s.err),
        Err(e) => Err(e.to_string()),
    }
}

/// Memilih satu atau beberapa berkas suara lalu membuat model suara di Fish Audio.
/// Mengembalikan ID model (`_id`). Butuh internet, dan browser harus mengizinkan CORS.
pub async fn clone_voice(api_key: &str, title: &str) -> Result<String, String> {
    let script = format!(
        r#"
        (function(){{
          var inp = document.createElement('input');
          inp.type = 'file'; inp.accept = 'audio/*'; inp.multiple = true;
          inp.onchange = async function(){{
            try {{
              if (!inp.files.length) {{ dioxus.send({{ok:false, err:'tidak ada berkas dipilih'}}); return; }}
              var fd = new FormData();
              fd.append('type','tts'); fd.append('title',{title}); fd.append('train_mode','fast'); fd.append('visibility','private');
              for (var i=0;i<inp.files.length && i<20;i++) fd.append('voices', inp.files[i]);
              var r = await fetch({base} + '/model', {{method:'POST', headers:{{'Authorization':'Bearer ' + {key}}}, body: fd}});
              var t = await r.text();
              if (!r.ok) {{ dioxus.send({{ok:false, err:'HTTP ' + r.status + ': ' + t.slice(0,160)}}); return; }}
              dioxus.send({{ok:true, body:t}});
            }} catch(e) {{ dioxus.send({{ok:false, err:String(e)}}); }}
          }};
          inp.oncancel = function(){{ dioxus.send({{ok:false, err:'dibatalkan'}}); }};
          inp.click();
        }})();
        "#,
        title = js(title),
        base = js(FISH_BASE),
        key = js(api_key.trim()),
    );
    #[derive(Deserialize, Default)]
    struct R {
        ok: bool,
        #[serde(default)]
        err: String,
        #[serde(default)]
        body: String,
    }
    let mut ev = eval(&script);
    let r: R = ev.recv().await.map_err(|e| e.to_string())?;
    if !r.ok {
        return Err(r.err);
    }
    sweeper_core::tts::parse_fish_model_id(&r.body).map_err(|e| e.to_string())
}

/// Layar penuh, tetap menyala, dan kunci orientasi lanskap (bila didukung).
pub fn enter_immersive() {
    let _ = eval(
        r#"try{var d=document.documentElement; if(d.requestFullscreen&&!document.fullscreenElement){d.requestFullscreen().catch(function(){})}
        if(navigator.wakeLock){navigator.wakeLock.request('screen').then(function(l){window.__swwl=l}).catch(function(){})}
        if(screen.orientation&&screen.orientation.lock){screen.orientation.lock('landscape').catch(function(){})}}catch(e){}"#,
    );
}

pub fn exit_immersive() {
    let _ = eval(
        r#"try{if(document.fullscreenElement){document.exitFullscreen()}
        if(window.__swwl){window.__swwl.release();window.__swwl=null}
        if(screen.orientation&&screen.orientation.unlock){screen.orientation.unlock()}}catch(e){}"#,
    );
}
