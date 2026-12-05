//! Cek versi baru dari GitHub Releases (repo publik, tanpa token).

use crate::ai::{error_text, AiError, HttpClient, HttpRequest, Method};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    pub page_url: String,
    pub apk_url: Option<String>,
    pub notes: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum UpdateStatus {
    UpToDate,
    Available(Release),
}

fn parse_version(v: &str) -> Vec<u64> {
    v.trim()
        .trim_start_matches(['v', 'V'])
        .split(['-', '+'])
        .next()
        .unwrap_or("")
        .split('.')
        .map(|p| p.trim().parse::<u64>().unwrap_or(0))
        .collect()
}

/// True bila `latest` lebih baru dari `current` (awalan "v" diabaikan, bagian pra-rilis dibuang).
pub fn is_newer(current: &str, latest: &str) -> bool {
    let (a, b) = (parse_version(current), parse_version(latest));
    for i in 0..a.len().max(b.len()) {
        let (x, y) = (a.get(i).copied().unwrap_or(0), b.get(i).copied().unwrap_or(0));
        if x != y {
            return y > x;
        }
    }
    false
}

pub fn latest_release_request(repo: &str) -> HttpRequest {
    HttpRequest {
        method: Method::Get,
        url: format!("https://api.github.com/repos/{}/releases/latest", repo.trim().trim_matches('/')),
        headers: vec![("Accept".to_string(), "application/vnd.github+json".to_string())],
        body: None,
    }
}

pub fn parse_release(body: &str) -> Result<Release, AiError> {
    let v: Value = serde_json::from_str(body).map_err(|e| AiError::Parse(e.to_string()))?;
    let version = v
        .get("tag_name")
        .and_then(Value::as_str)
        .map(|t| t.trim().trim_start_matches(['v', 'V']).to_string())
        .filter(|t| !t.is_empty())
        .ok_or_else(|| AiError::Parse("rilis tanpa tag_name".into()))?;
    let str_of = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let apk_url = v.get("assets").and_then(Value::as_array).and_then(|assets| {
        assets.iter().find_map(|a| {
            let name = a.get("name").and_then(Value::as_str)?;
            if name.to_ascii_lowercase().ends_with(".apk") {
                a.get("browser_download_url").and_then(Value::as_str).map(str::to_string)
            } else {
                None
            }
        })
    });
    Ok(Release { version, page_url: str_of("html_url"), apk_url, notes: str_of("body") })
}

/// Repo kosong (build lokal tanpa SWEEPER_REPO) berarti tidak bisa cek.
pub async fn check<C: HttpClient>(client: &C, repo: &str, current: &str) -> Result<UpdateStatus, AiError> {
    if repo.trim().is_empty() {
        return Err(AiError::Parse("Repo GitHub belum diketahui (build lokal)".into()));
    }
    let resp = client.send(latest_release_request(repo)).await?;
    if resp.status == 404 {
        // Repo ada tetapi belum punya rilis.
        return Ok(UpdateStatus::UpToDate);
    }
    if !resp.is_success() {
        return Err(AiError::Http { code: resp.status, message: error_text(resp.status, &resp.body) });
    }
    let rel = parse_release(&resp.body)?;
    Ok(if is_newer(current, &rel.version) { UpdateStatus::Available(rel) } else { UpdateStatus::UpToDate })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::testing::MockClient;
    use futures::executor::block_on;

    const REL: &str = r#"{"tag_name":"v0.2.0","html_url":"https://github.com/o/r/releases/tag/v0.2.0",
        "body":"Catatan","assets":[
        {"name":"notes.txt","browser_download_url":"https://x/notes.txt"},
        {"name":"Sweeper-0.2.0.APK","browser_download_url":"https://x/app.apk"}]}"#;

    #[test]
    fn version_comparison() {
        assert!(is_newer("0.1.0", "0.2.0"));
        assert!(is_newer("0.1.0", "v0.1.1"));
        assert!(is_newer("0.9.0", "0.10.0"));
        assert!(is_newer("1.0", "1.0.1"));
        assert!(!is_newer("0.2.0", "0.2.0"));
        assert!(!is_newer("0.2.0", "v0.2"));
        assert!(!is_newer("1.0.0", "0.9.9"));
        assert!(!is_newer("0.2.0", "0.2.0-beta"));
        assert!(!is_newer("0.2.0", "sampah"));
    }

    #[test]
    fn request_targets_latest_release() {
        let r = latest_release_request(" /udyneos/sweeper/ ");
        assert_eq!(r.url, "https://api.github.com/repos/udyneos/sweeper/releases/latest");
    }

    #[test]
    fn parses_release_and_finds_apk() {
        let r = parse_release(REL).unwrap();
        assert_eq!(r.version, "0.2.0");
        assert_eq!(r.apk_url.as_deref(), Some("https://x/app.apk"));
        assert_eq!(r.notes, "Catatan");
        let none = parse_release(r#"{"tag_name":"1.0.0"}"#).unwrap();
        assert_eq!(none.apk_url, None);
        assert!(parse_release(r#"{"name":"x"}"#).is_err());
        assert!(parse_release("bukan json").is_err());
    }

    #[test]
    fn check_reports_available_uptodate_and_errors() {
        let c = MockClient::new(vec![MockClient::ok(REL)]);
        match block_on(check(&c, "o/r", "0.1.0")).unwrap() {
            UpdateStatus::Available(r) => assert_eq!(r.version, "0.2.0"),
            other => panic!("harusnya Available, dapat {other:?}"),
        }
        let c = MockClient::new(vec![MockClient::ok(REL)]);
        assert_eq!(block_on(check(&c, "o/r", "0.2.0")).unwrap(), UpdateStatus::UpToDate);
        let c = MockClient::new(vec![MockClient::status(404, r#"{"message":"Not Found"}"#)]);
        assert_eq!(block_on(check(&c, "o/r", "0.1.0")).unwrap(), UpdateStatus::UpToDate);
        let c = MockClient::new(vec![MockClient::status(403, r#"{"message":"rate limit"}"#)]);
        assert!(matches!(block_on(check(&c, "o/r", "0.1.0")), Err(AiError::Http { code: 403, .. })));
        let c = MockClient::new(vec![]);
        assert!(block_on(check(&c, "  ", "0.1.0")).is_err());
        assert!(c.seen.borrow().is_empty());
    }
}
