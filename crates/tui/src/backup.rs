//! Cadangan berkas sebelum diubah dan pemulihan lewat `/undo`.
//!
//! Setiap perubahan disimpan di `<root>/.sweeper/backup/<stempel>/`:
//! `manifest.json` berisi daftar berkas, dan `files/<path>` berisi isi sebelumnya.
//! Stempel memakai urutan waktu yang bisa diurutkan secara leksikografis, jadi
//! `/undo` cukup mengambil folder terbaru.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Entry {
    path: String,
    /// `false` berarti berkas baru; undo harus menghapusnya.
    existed: bool,
}

pub struct Backup {
    dir: PathBuf,
}

impl Backup {
    pub fn new(root: &Path) -> Backup {
        Backup {
            dir: root.join(".sweeper").join("backup"),
        }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Menyimpan isi berkas sebelum ditulis. `before = None` berarti berkas baru.
    /// Mengembalikan folder cadangan yang dibuat.
    pub fn record(&self, rel: &str, before: Option<&str>) -> Result<PathBuf, String> {
        let dir = self.dir.join(stamp());
        fs::create_dir_all(&dir)
            .map_err(|e| format!("tidak bisa membuat cadangan {}: {e}", dir.display()))?;
        if let Some(text) = before {
            let saved = dir.join("files").join(rel);
            if let Some(parent) = saved.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("tidak bisa membuat {}: {e}", parent.display()))?;
            }
            fs::write(&saved, text)
                .map_err(|e| format!("tidak bisa menulis cadangan {}: {e}", saved.display()))?;
        }
        let manifest = vec![Entry {
            path: rel.to_string(),
            existed: before.is_some(),
        }];
        let json = serde_json::to_string_pretty(&manifest)
            .map_err(|e| format!("gagal menyusun manifest cadangan: {e}"))?;
        fs::write(dir.join("manifest.json"), format!("{json}\n"))
            .map_err(|e| format!("tidak bisa menulis manifest cadangan: {e}"))?;
        Ok(dir)
    }

    /// Mengembalikan perubahan terakhir. `Ok(None)` berarti tidak ada cadangan.
    pub fn undo_last(&self, root: &Path) -> Result<Option<String>, String> {
        let mut dirs = self.dirs()?;
        let Some(dir) = dirs.pop() else {
            return Ok(None);
        };
        let text = fs::read_to_string(dir.join("manifest.json"))
            .map_err(|e| format!("manifest cadangan tidak terbaca: {e}"))?;
        let entries: Vec<Entry> = serde_json::from_str(&text)
            .map_err(|e| format!("manifest cadangan tidak valid: {e}"))?;
        let mut touched: Vec<String> = Vec::new();
        for entry in entries {
            let target = root.join(&entry.path);
            if entry.existed {
                let saved = dir.join("files").join(&entry.path);
                if let Some(parent) = target.parent() {
                    fs::create_dir_all(parent)
                        .map_err(|e| format!("tidak bisa membuat {}: {e}", parent.display()))?;
                }
                fs::copy(&saved, &target)
                    .map_err(|e| format!("tidak bisa memulihkan {}: {e}", entry.path))?;
            } else if target.is_file() {
                fs::remove_file(&target)
                    .map_err(|e| format!("tidak bisa menghapus {}: {e}", entry.path))?;
            }
            touched.push(entry.path);
        }
        fs::remove_dir_all(&dir)
            .map_err(|e| format!("cadangan {} tidak bisa dibersihkan: {e}", dir.display()))?;
        Ok(Some(touched.join(", ")))
    }

    /// Semua folder cadangan, terurut dari terlama ke terbaru.
    fn dirs(&self) -> Result<Vec<PathBuf>, String> {
        if !self.dir.is_dir() {
            return Ok(vec![]);
        }
        let mut out = Vec::new();
        for entry in fs::read_dir(&self.dir)
            .map_err(|e| format!("tidak bisa membaca {}: {e}", self.dir.display()))?
        {
            let entry = entry.map_err(|e| format!("tidak bisa membaca cadangan: {e}"))?;
            if entry.path().is_dir() {
                out.push(entry.path());
            }
        }
        out.sort();
        Ok(out)
    }
}

/// Stempel waktu yang urut secara leksikografis.
fn stamp() -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    format!("{:010}-{:09}", now.as_secs(), now.subsec_nanos())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "sweeper-backup-{name}-{}-{}",
            std::process::id(),
            stamp()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn undo_restores_previous_content() {
        let root = temp("pulih");
        let file = root.join("catatan.txt");
        fs::write(&file, "lama\n").unwrap();
        let backup = Backup::new(&root);
        backup.record("catatan.txt", Some("lama\n")).unwrap();
        fs::write(&file, "baru\n").unwrap();

        let msg = backup.undo_last(&root).unwrap().expect("ada cadangan");
        assert!(msg.contains("catatan.txt"));
        assert_eq!(fs::read_to_string(&file).unwrap(), "lama\n");
        assert!(
            backup.undo_last(&root).unwrap().is_none(),
            "cadangan sudah dipakai"
        );
        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn undo_removes_file_that_was_new() {
        let root = temp("hapus");
        let backup = Backup::new(&root);
        backup.record("baru.txt", None).unwrap();
        let file = root.join("baru.txt");
        fs::write(&file, "isi\n").unwrap();

        backup.undo_last(&root).unwrap();
        assert!(!file.exists());
        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn undo_uses_the_latest_backup_first() {
        let root = temp("urut");
        let file = root.join("a.txt");
        fs::write(&file, "satu\n").unwrap();
        let backup = Backup::new(&root);
        backup.record("a.txt", Some("satu\n")).unwrap();
        fs::write(&file, "dua\n").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(2));
        backup.record("a.txt", Some("dua\n")).unwrap();
        fs::write(&file, "tiga\n").unwrap();

        backup.undo_last(&root).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "dua\n");
        backup.undo_last(&root).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "satu\n");
        fs::remove_dir_all(&root).ok();
    }
}
