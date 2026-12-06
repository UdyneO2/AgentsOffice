//! Diff baris sederhana untuk panel konfirmasi.
//!
//! Bukan format patch lengkap: hanya baris konteks di sekitar bagian yang berubah,
//! dengan awalan `-` (hilang), `+` (baru), dan spasi (konteks). Awalan baris dipilih
//! karena panel TUI tidak punya penanda khusus diff.

/// Jumlah baris konteks di atas dan di bawah bagian yang berubah.
const CONTEXT: usize = 2;
/// Batas baris yang ditampilkan supaya panel tetap terbaca.
const MAX_LINES: usize = 400;

/// Membandingkan dua teks per baris.
pub fn lines(before: &str, after: &str) -> Vec<String> {
    let a: Vec<&str> = before.lines().collect();
    let b: Vec<&str> = after.lines().collect();

    let mut head = 0;
    while head < a.len() && head < b.len() && a[head] == b[head] {
        head += 1;
    }
    let mut tail = 0;
    while tail < a.len().saturating_sub(head)
        && tail < b.len().saturating_sub(head)
        && a[a.len() - 1 - tail] == b[b.len() - 1 - tail]
    {
        tail += 1;
    }

    let start = head.saturating_sub(CONTEXT);
    let mut out: Vec<String> = Vec::new();
    for line in &a[start..head] {
        out.push(format!(" {line}"));
    }
    for line in &a[head..a.len() - tail] {
        out.push(format!("-{line}"));
    }
    for line in &b[head..b.len() - tail] {
        out.push(format!("+{line}"));
    }
    let end = (b.len() - tail + CONTEXT).min(b.len());
    for line in &b[b.len() - tail..end] {
        out.push(format!(" {line}"));
    }

    if out.len() > MAX_LINES {
        let hidden = out.len() - MAX_LINES;
        out.truncate(MAX_LINES);
        out.push(format!("… {hidden} baris lagi tidak ditampilkan"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unchanged_file_has_only_context() {
        assert_eq!(lines("a\nb", "a\nb"), vec![" a", " b"]);
        assert_eq!(lines("", ""), Vec::<String>::new());
    }

    #[test]
    fn new_file_marks_every_line() {
        assert_eq!(lines("", "satu\ndua"), vec!["+satu", "+dua"]);
    }

    #[test]
    fn middle_change_keeps_context() {
        let before = "1\n2\n3\n4\n5\n6\n7\n8\n";
        let after = "1\n2\n3\n4\nlima\n6\n7\n8\n";
        let d = lines(before, after);
        assert!(d.contains(&"-5".to_string()));
        assert!(d.contains(&"+lima".to_string()));
        assert!(d.contains(&" 3".to_string()), "konteks di atas ikut tampil");
        assert!(
            !d.contains(&"-1".to_string()),
            "baris jauh di atas tidak ikut"
        );
    }

    #[test]
    fn long_diff_is_capped() {
        let before = (0..900)
            .map(|i| i.to_string())
            .collect::<Vec<_>>()
            .join("\n");
        let after = (0..900)
            .map(|i| (i + 1000).to_string())
            .collect::<Vec<_>>()
            .join("\n");
        let d = lines(&before, &after);
        assert_eq!(d.len(), MAX_LINES + 1);
        assert!(d.last().unwrap().contains("tidak ditampilkan"));
    }
}
