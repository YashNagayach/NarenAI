//! Saved calls: one Markdown file per call (review + transcript) in the app's
//! data folder, on this computer only. Listing, reading, deleting and the
//! automatic clean-up of old calls.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde::Serialize;

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PastCall {
    /// File name, e.g. "2026-12-04 17-18-30.md".
    pub id: String,
    /// "Friday 4 December 2026, 17:18".
    pub title: String,
    /// The first thing the other side said, for recognising the call.
    pub preview: String,
    pub lines: usize,
    pub has_review: bool,
}

pub fn dir(data_dir: &Path) -> PathBuf {
    data_dir.join("sessions")
}

/// Map an id from the UI to a file inside `dir`, refusing anything that
/// could point elsewhere.
fn resolve(dir: &Path, id: &str) -> Result<PathBuf, String> {
    let ok = id.ends_with(".md")
        && !id.starts_with('.')
        && !id.contains(['/', '\\', ':'])
        && !id.contains("..")
        && id.len() < 128;
    if !ok {
        return Err("That call couldn't be found.".into());
    }
    Ok(dir.join(id))
}

fn summarise(id: &str, text: &str) -> PastCall {
    let title = text
        .lines()
        .next()
        .and_then(|l| l.strip_prefix("# "))
        .map(|l| l.trim_start_matches("Call — ").trim().to_string())
        .unwrap_or_else(|| id.trim_end_matches(".md").to_string());
    let transcript = text.split("## Transcript").nth(1).unwrap_or("");
    let lines: Vec<&str> = transcript.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let preview = lines
        .iter()
        .find_map(|l| l.strip_prefix("Them: "))
        .or_else(|| lines.first().copied())
        .unwrap_or("")
        .chars()
        .take(140)
        .collect();
    PastCall {
        id: id.to_string(),
        title,
        preview,
        lines: lines.len(),
        has_review: text.contains("\n## Notes\n"),
    }
}

/// Saved calls, newest first.
pub fn list(dir: &Path) -> Vec<PastCall> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut calls: Vec<PastCall> = entries
        .flatten()
        .filter_map(|e| {
            let id = e.file_name().to_string_lossy().into_owned();
            if !id.ends_with(".md") {
                return None;
            }
            let text = std::fs::read_to_string(e.path()).ok()?;
            Some(summarise(&id, &text))
        })
        .collect();
    // Names are timestamps, so they sort by date.
    calls.sort_by(|a, b| b.id.cmp(&a.id));
    calls
}

pub fn read(dir: &Path, id: &str) -> Result<String, String> {
    std::fs::read_to_string(resolve(dir, id)?).map_err(|_| "That call couldn't be found.".to_string())
}

pub fn delete(dir: &Path, id: &str) -> Result<(), String> {
    match std::fs::remove_file(resolve(dir, id)?) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("Couldn't delete that call: {e}")),
    }
}

/// Delete every saved call. Returns how many were deleted.
pub fn delete_all(dir: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else { return 0 };
    entries
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(".md"))
        .filter(|e| std::fs::remove_file(e.path()).is_ok())
        .count()
}

/// Delete calls last written more than `keep_days` ago (0 keeps everything).
pub fn purge(dir: &Path, keep_days: u32, now: SystemTime) -> usize {
    if keep_days == 0 {
        return 0;
    }
    let max_age = Duration::from_secs(u64::from(keep_days) * 86_400);
    let Ok(entries) = std::fs::read_dir(dir) else { return 0 };
    entries
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(".md"))
        .filter(|e| {
            e.metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| now.duration_since(t).ok())
                .is_some_and(|age| age > max_age)
        })
        .filter(|e| std::fs::remove_file(e.path()).is_ok())
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    const CALL: &str = "# Call — Friday 4 December 2026, 17:18\n\n## Notes\n\n**Summary**\nGood.\n\n## Transcript\n\nThem: Tell me about yourself.  \nYou: Sure, so I build Android apps.  \n";

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("narenai-history-{tag}-{}", std::process::id()));
        std::fs::remove_dir_all(&d).ok();
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn lists_newest_first_with_a_preview() {
        let d = tmp("list");
        std::fs::write(d.join("2026-12-01 10-00-00.md"), "# Call — Tuesday 1 December 2026, 10:00\n\n## Transcript\n\nYou: hello  \n").unwrap();
        std::fs::write(d.join("2026-12-04 17-18-30.md"), CALL).unwrap();
        std::fs::write(d.join("notes.txt"), "ignored").unwrap();
        let calls = list(&d);
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[0].title, "Friday 4 December 2026, 17:18");
        assert_eq!(calls[0].preview, "Tell me about yourself.");
        assert_eq!(calls[0].lines, 2);
        assert!(calls[0].has_review);
        assert!(!calls[1].has_review);
        assert_eq!(calls[1].preview, "You: hello");
        std::fs::remove_dir_all(d).ok();
    }

    #[test]
    fn refuses_paths_outside_the_folder() {
        let d = tmp("paths");
        for bad in ["../settings.json", "..\\x.md", "/etc/passwd", "a/b.md", ".hidden.md", "x.txt", "C:x.md"] {
            assert!(read(&d, bad).is_err(), "{bad}");
            assert!(delete(&d, bad).is_err(), "{bad}");
        }
        std::fs::remove_dir_all(d).ok();
    }

    #[test]
    fn deletes_one_or_all() {
        let d = tmp("delete");
        std::fs::write(d.join("a.md"), CALL).unwrap();
        std::fs::write(d.join("b.md"), CALL).unwrap();
        std::fs::write(d.join("keep.txt"), "x").unwrap();
        delete(&d, "a.md").unwrap();
        assert!(read(&d, "a.md").is_err());
        delete(&d, "a.md").unwrap(); // already gone is fine
        assert_eq!(delete_all(&d), 1);
        assert!(list(&d).is_empty());
        assert!(d.join("keep.txt").exists(), "only saved calls are deleted");
        std::fs::remove_dir_all(d).ok();
    }

    #[test]
    fn purges_only_old_calls() {
        let d = tmp("purge");
        std::fs::write(d.join("new.md"), CALL).unwrap();
        let in_40_days = SystemTime::now() + Duration::from_secs(40 * 86_400);
        assert_eq!(purge(&d, 0, in_40_days), 0, "0 keeps forever");
        assert_eq!(purge(&d, 90, in_40_days), 0);
        assert_eq!(purge(&d, 30, SystemTime::now()), 0);
        assert_eq!(purge(&d, 30, in_40_days), 1);
        assert!(list(&d).is_empty());
        std::fs::remove_dir_all(d).ok();
    }
}
