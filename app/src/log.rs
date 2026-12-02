//! The app's log: what the `ipse` server it runs writes to its error output, kept in
//! a file of the app's log folder (issue #337), so that a failure the window shows
//! can be explained afterwards. It holds the details Ipse does not show: errors with
//! the paths of the memory's files, never their content.

use std::fs::{File, OpenOptions};
use std::io::{BufRead as _, BufReader, Read, Write as _};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// The log's file name, in the app's log folder.
pub(crate) const FILE: &str = "ipse.log";

/// The file the log moves to when it is full; the one before is dropped.
const OLD: &str = "ipse.old.log";

/// How large the log grows before it moves to [`OLD`].
const MAX_BYTES: u64 = 1024 * 1024;

/// Copies each line of `from` into the log in `dir`, with the time it came, until
/// `from` ends. Writes nothing, and only drains `from`, when the log cannot be written.
pub(crate) fn keep(from: impl Read, dir: &Path) {
    keep_at_most(from, dir, MAX_BYTES);
}

fn keep_at_most(from: impl Read, dir: &Path, max: u64) {
    let mut log = Log::open(dir, max);
    for line in BufReader::new(from).lines() {
        let Ok(line) = line else { break };
        if let Some(log) = log.as_mut() {
            log.write(&line);
        }
    }
}

/// The log file, open for adding lines.
struct Log {
    dir: PathBuf,
    file: File,
    size: u64,
    max: u64,
}

impl Log {
    fn open(dir: &Path, max: u64) -> Option<Log> {
        std::fs::create_dir_all(dir).ok()?;
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join(FILE))
            .ok()?;
        let size = file.metadata().map_or(0, |m| m.len());
        Some(Log {
            dir: dir.to_owned(),
            file,
            size,
            max,
        })
    }

    fn write(&mut self, line: &str) {
        if self.size >= self.max && self.turn().is_none() {
            return;
        }
        let text = format!("{} {line}\n", now());
        if self.file.write_all(text.as_bytes()).is_ok() {
            self.size += text.len() as u64;
        }
    }

    /// Moves the full log to [`OLD`] and starts a new one.
    fn turn(&mut self) -> Option<()> {
        std::fs::rename(self.dir.join(FILE), self.dir.join(OLD)).ok()?;
        *self = Log::open(&self.dir, self.max)?;
        Some(())
    }
}

/// The time now in UTC, like `2026-12-02T15:04:05Z`.
fn now() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    utc(seconds)
}

/// `seconds` since 1970 as a UTC date and time (the days-to-civil method of Howard
/// Hinnant's date algorithms).
fn utc(seconds: u64) -> String {
    let days = seconds / 86_400;
    let rest = seconds % 86_400;
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + u64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_utc() {
        assert_eq!(utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(utc(1_796_223_845), "2026-12-02T15:04:05Z");
        assert_eq!(utc(951_782_400), "2000-02-29T00:00:00Z");
    }

    #[test]
    fn lines_are_kept_with_their_time() {
        let dir = tempfile::tempdir().unwrap();
        keep(&b"first\nsecond\n"[..], dir.path());
        keep(&b"third\n"[..], dir.path());
        let text = std::fs::read_to_string(dir.path().join(FILE)).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 3);
        assert!(lines[0].ends_with("Z first"));
        assert!(lines[2].ends_with("Z third"));
    }

    #[test]
    fn a_full_log_moves_aside_and_starts_again() {
        let dir = tempfile::tempdir().unwrap();
        let line = "x".repeat(70);
        let text = format!("{line}\n").repeat(10);
        keep_at_most(text.as_bytes(), dir.path(), 300);
        let new = std::fs::read_to_string(dir.path().join(FILE)).unwrap();
        let old = std::fs::read_to_string(dir.path().join(OLD)).unwrap();
        assert!(new.len() <= 400 && old.len() <= 400, "about the limit each");
        assert!(old.lines().count() >= 1 && new.lines().count() >= 1);

        // Again: the one before is dropped, never more than two files.
        keep_at_most(text.as_bytes(), dir.path(), 300);
        let files = std::fs::read_dir(dir.path()).unwrap().count();
        assert_eq!(files, 2);
    }

    #[test]
    fn a_log_that_cannot_be_written_only_drains() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a-file");
        std::fs::write(&file, "").unwrap();
        // A folder that is a file: nothing written, no panic.
        keep(&b"line\n"[..], &file.join("logs"));
    }
}
