//! Markdown ke HTML yang aman: HTML mentah di-escape dan tautan berbahaya dinetralkan.

use pulldown_cmark::{html, CowStr, Event, Options, Parser, Tag};

fn safe_url(u: &str) -> bool {
    let l = u.trim().to_ascii_lowercase();
    l.starts_with("http://") || l.starts_with("https://") || l.starts_with("mailto:") || l.starts_with('#')
}

pub fn render_html(md: &str) -> String {
    let opts = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH;
    let events = Parser::new_ext(md, opts).map(|ev| match ev {
        Event::Html(s) | Event::InlineHtml(s) => Event::Text(s),
        Event::Start(Tag::Link { link_type, dest_url, title, id }) if !safe_url(&dest_url) => {
            Event::Start(Tag::Link { link_type, dest_url: CowStr::from("#"), title, id })
        }
        Event::Start(Tag::Image { link_type, dest_url, title, id }) if !safe_url(&dest_url) => {
            Event::Start(Tag::Image { link_type, dest_url: CowStr::from("#"), title, id })
        }
        other => other,
    });
    let mut out = String::new();
    html::push_html(&mut out, events);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_basic_markdown() {
        let h = render_html("# Judul\n\n**tebal** dan `kode`\n\n- a\n- b\n\n| x | y |\n|---|---|\n| 1 | 2 |\n");
        assert!(h.contains("<h1>Judul</h1>") && h.contains("<strong>tebal</strong>"));
        assert!(h.contains("<li>a</li>") && h.contains("<table>"));
    }

    #[test]
    fn raw_html_is_escaped() {
        let h = render_html("<script>alert(1)</script>\n\nteks <img src=x onerror=alert(1)> akhir");
        assert!(!h.contains("<script>") && !h.contains("<img"));
        assert!(h.contains("&lt;script&gt;"));
    }

    #[test]
    fn dangerous_links_are_neutralized() {
        let h = render_html("[x](javascript:alert(1)) [ok](https://a.test) ![i](data:text/html;base64,AA)");
        assert!(!h.contains("javascript:") && !h.contains("data:"));
        assert!(h.contains("href=\"https://a.test\""));
    }
}
