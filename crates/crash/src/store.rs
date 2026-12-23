// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 Auto Crop contributors

//! Waiting reports: one `<id>.json` each in `<data dir>/crash-reports`, at most [`MAX_WAITING`],
//! and the rule for what an answer of the server does to one. No network here: the transport is
//! passed in, so the tests run with a fake.

use crate::report::{Report, is_id};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Reports kept waiting; the oldest goes first when one more is saved.
pub const MAX_WAITING: usize = 10;

/// The waiting reports, oldest first.
pub fn waiting(dir: &Path) -> Vec<PathBuf> {
    let Ok(rd) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut v: Vec<(std::time::SystemTime, PathBuf)> = rd
        .flatten()
        .filter(|e| {
            let p = e.path();
            p.extension().is_some_and(|x| x == "json")
                && p.file_stem().and_then(|s| s.to_str()).is_some_and(is_id)
        })
        .map(|e| {
            let t = e
                .metadata()
                .and_then(|m| m.modified())
                .unwrap_or(std::time::UNIX_EPOCH);
            (t, e.path())
        })
        .collect();
    v.sort();
    v.into_iter().map(|(_, p)| p).collect()
}

/// Saves one report (written to a temporary name, then renamed), dropping the oldest waiting ones
/// so at most [`MAX_WAITING`] are left.
pub fn save(dir: &Path, r: &Report) -> io::Result<PathBuf> {
    fs::create_dir_all(dir)?;
    let old = waiting(dir);
    for p in old.iter().take((old.len() + 1).saturating_sub(MAX_WAITING)) {
        let _ = fs::remove_file(p);
    }
    let path = dir.join(format!("{}.json", r.id));
    let tmp = dir.join(format!(".{}.tmp", r.id));
    fs::write(&tmp, r.to_json())?;
    fs::rename(&tmp, &path)?;
    Ok(path)
}

/// Deletes every waiting report (crash reports were turned off).
pub fn clear(dir: &Path) {
    for p in waiting(dir) {
        let _ = fs::remove_file(p);
    }
    if let Ok(rd) = fs::read_dir(dir) {
        for e in rd.flatten() {
            if e.file_name().to_string_lossy().ends_with(".tmp") {
                let _ = fs::remove_file(e.path());
            }
        }
    }
}

/// What the server's answer means for the report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    /// Stored (201, 200): delete the file.
    Stored,
    /// Refused (400, 403, 413 and any other 4xx but 429): delete it, never retry.
    Refused,
    /// Try at a later start (429, 5xx, no connection): keep it and stop sending for now.
    Later,
}

pub fn answer(status: Option<u16>) -> Answer {
    match status {
        Some(200 | 201) => Answer::Stored,
        Some(429) | None => Answer::Later,
        Some(s) if (400..500).contains(&s) => Answer::Refused,
        _ => Answer::Later,
    }
}

/// What one round of sending did.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Sent {
    pub stored: usize,
    pub refused: usize,
    pub kept: usize,
}

/// Sends the waiting reports, oldest first, one request each. `post` returns the HTTP status, or
/// `None` when there was no answer. A file that does not read back as a report is deleted unsent.
/// The first "later" answer stops the round: the rest wait for the next start.
pub fn send_waiting(dir: &Path, post: &mut dyn FnMut(&[u8]) -> Option<u16>) -> Sent {
    let mut out = Sent::default();
    let files = waiting(dir);
    for (i, p) in files.iter().enumerate() {
        let Some(body) = fs::read(p)
            .ok()
            .and_then(|b| serde_json::from_slice::<Report>(&b).ok())
            .map(|r| r.sanitised().to_json())
        else {
            let _ = fs::remove_file(p);
            continue;
        };
        match answer(post(&body)) {
            Answer::Stored => {
                out.stored += 1;
                let _ = fs::remove_file(p);
            }
            Answer::Refused => {
                out.refused += 1;
                let _ = fs::remove_file(p);
            }
            Answer::Later => {
                out.kept += files.len() - i;
                break;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::report::{Crash, System};

    fn report(n: u8) -> Report {
        Report::build(
            [n; 16],
            &System {
                version: "1.0".into(),
                os: "Windows 11 (26300)".into(),
                arch: "x64".into(),
                gpu: None,
            },
            Crash {
                kind: "rust",
                fatal: true,
                what: "panic".into(),
                message: None,
                ran: None,
                doing: Vec::new(),
                frames: Vec::new(),
            },
        )
    }

    fn save_aged(dir: &Path, n: u8) {
        let p = save(dir, &report(n)).unwrap();
        // Distinct times, so "oldest" is well defined on any file system.
        let t =
            std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000 + u64::from(n));
        fs::File::options()
            .write(true)
            .open(p)
            .unwrap()
            .set_modified(t)
            .unwrap();
    }

    #[test]
    fn at_most_ten_wait_and_the_oldest_go_first() {
        let d = tempfile::tempdir().unwrap();
        for n in 1..=12 {
            save_aged(d.path(), n);
        }
        let w = waiting(d.path());
        assert_eq!(w.len(), MAX_WAITING);
        // 1 and 2 were dropped.
        let first: Report = serde_json::from_slice(&fs::read(&w[0]).unwrap()).unwrap();
        assert_eq!(first.id, report(3).id);
        clear(d.path());
        assert!(waiting(d.path()).is_empty());
    }

    #[test]
    fn each_answer_does_what_the_server_asks() {
        assert_eq!(answer(Some(201)), Answer::Stored);
        assert_eq!(answer(Some(200)), Answer::Stored);
        for s in [400, 403, 413, 404] {
            assert_eq!(answer(Some(s)), Answer::Refused, "{s}");
        }
        for s in [Some(429), Some(500), Some(503), None] {
            assert_eq!(answer(s), Answer::Later, "{s:?}");
        }
    }

    #[test]
    fn sending_deletes_what_was_stored_or_refused_and_keeps_the_rest() {
        let d = tempfile::tempdir().unwrap();
        for n in 1..=4 {
            save_aged(d.path(), n);
        }
        fs::write(
            d.path().join(format!("{}.json", "e".repeat(32))),
            b"not json",
        )
        .unwrap();
        let mut answers = vec![Some(201), Some(403), None].into_iter();
        let mut bodies = Vec::new();
        let sent = send_waiting(d.path(), &mut |b| {
            bodies.push(b.to_vec());
            answers.next().flatten()
        });
        // 1 stored, 2 refused, no answer for 3: 3, 4 and the broken file (the newest) wait.
        assert_eq!(
            sent,
            Sent {
                stored: 1,
                refused: 1,
                kept: 3
            }
        );
        assert_eq!(
            bodies.len(),
            3,
            "one request per report, none after no answer"
        );
        let one: Report = serde_json::from_slice(&bodies[0]).unwrap();
        assert_eq!(one.id, report(1).id);
        assert_eq!(waiting(d.path()).len(), 3);
        // The next start: everything is stored.
        let sent = send_waiting(d.path(), &mut |_| Some(201));
        assert_eq!(sent.stored, 2, "the broken file is deleted, not sent");
        assert!(waiting(d.path()).is_empty());
    }
}
