//! Perbedaan web dan aplikasi (APK).

pub const IS_WEB: bool = cfg!(target_arch = "wasm32");
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// "pemilik/repo", diisi CI lewat env SWEEPER_REPO saat build.
pub const REPO: &str = match option_env!("SWEEPER_REPO") {
    Some(r) => r,
    None => "",
};

pub fn now_ms() -> u64 {
    web_time::SystemTime::now()
        .duration_since(web_time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn open_url(url: &str) {
    #[cfg(target_arch = "wasm32")]
    {
        let u = serde_json::to_string(url).unwrap_or_default();
        let _ = dioxus::document::eval(&format!("window.open({u}, '_blank', 'noopener')"));
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = webbrowser::open(url);
    }
}

fn js(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into())
}

pub fn copy_text(text: &str) {
    let t = js(text);
    let _ = dioxus::document::eval(&format!(
        "try{{navigator.clipboard.writeText({t})}}catch(e){{var a=document.createElement('textarea');a.value={t};document.body.appendChild(a);a.select();document.execCommand('copy');a.remove();}}"
    ));
}

/// Nama file aman: huruf, angka, spasi, titik, garis bawah, strip.
pub fn safe_filename(title: &str, ext: &str) -> String {
    let base: String = title
        .chars()
        .map(|c| if c.is_alphanumeric() || c == ' ' || c == '_' || c == '-' { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let base = if base.is_empty() { "Laporan".to_string() } else { base.chars().take(60).collect() };
    format!("{base}.{ext}")
}

pub fn download_text(filename: &str, text: &str) {
    let (n, t) = (js(filename), js(text));
    let _ = dioxus::document::eval(&format!(
        "var b=new Blob([{t}],{{type:'text/markdown;charset=utf-8'}});var a=document.createElement('a');a.href=URL.createObjectURL(b);a.download={n};document.body.appendChild(a);a.click();setTimeout(function(){{URL.revokeObjectURL(a.href);a.remove();}},1000);"
    ));
}
