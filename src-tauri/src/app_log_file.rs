//! The app's one log file (`vibedeck.log` in the app data folder).
//!
//! It used to grow without limit and fill the user's disk. Now it is kept between two sizes: when it
//! reaches [`MAX_BYTES`] the older half goes, and the newest [`KEEP_BYTES`] stay, cut at a line start.
//! It is the only file the app keeps appending to; the logs drawer's export writes a copy on request.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

pub const FILE_NAME: &str = "vibedeck.log";
const MAX_BYTES: u64 = 1024 * 1024;
const KEEP_BYTES: u64 = 512 * 1024;

/// One writer at a time: the log is written from several threads (player, downloads, the interface).
static WRITE_LOCK: Mutex<()> = Mutex::new(());

/// The first write that fails is told once on the terminal; the log still never breaks what it reports.
/// Without this a log that cannot be written is silent, and a run with an empty file looks the same as
/// a run with nothing to say.
static FAILURE_TOLD: AtomicBool = AtomicBool::new(false);

fn tell_failure(path: &Path, error: &std::io::Error) {
    if !FAILURE_TOLD.swap(true, Ordering::Relaxed) {
        eprintln!("VibeDeck log file: cannot write {}: {error}", path.display());
    }
}

pub fn path_in(directory: &Path) -> PathBuf {
    directory.join(FILE_NAME)
}

/// Appends one line to the log in `directory`, trimming the file first when it is too large.
/// Best effort: a log that cannot be written must never break what it reports.
pub fn append_line(directory: &Path, line: &str) {
    // A panic while another write held the lock must not silence the log for the rest of the run:
    // the lock only orders writes to the file, so a poisoned one is still safe to use.
    let _guard = WRITE_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let path = path_in(directory);
    if let Err(error) = fs::create_dir_all(directory) {
        tell_failure(&path, &error);
        return;
    }
    if fs::metadata(&path).map(|meta| meta.len()).unwrap_or(0) >= MAX_BYTES {
        let _ = trim_to(&path, KEEP_BYTES);
    }
    match OpenOptions::new().create(true).append(true).open(&path) {
        Ok(mut file) => {
            if let Err(error) = writeln!(file, "{line}") {
                tell_failure(&path, &error);
            }
        }
        Err(error) => tell_failure(&path, &error),
    }
}

/// Keeps only the last `keep` bytes of `path`, starting at the first complete line.
fn trim_to(path: &Path, keep: u64) -> std::io::Result<()> {
    let mut file = File::open(path)?;
    let len = file.metadata()?.len();
    if len <= keep {
        return Ok(());
    }
    let start = len - keep;
    file.seek(SeekFrom::Start(start))?;
    let mut tail = Vec::with_capacity(keep as usize);
    file.read_to_end(&mut tail)?;
    drop(file);
    // The cut usually lands inside a line: that partial line goes too.
    let body = match tail.iter().position(|byte| *byte == b'\n') {
        Some(newline) => &tail[newline + 1..],
        None => &tail[..],
    };
    fs::write(path, body)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("vibedeck-applog-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn lines_go_to_the_one_file() {
        let dir = temp_dir("one-file");
        append_line(&dir, "[1] [INFO] [app] [start] first");
        append_line(&dir, "[2] [INFO] [app] [start] second");
        let text = fs::read_to_string(path_in(&dir)).unwrap();
        assert_eq!(text, "[1] [INFO] [app] [start] first\n[2] [INFO] [app] [start] second\n");
        let files: Vec<_> = fs::read_dir(&dir).unwrap().flatten().collect();
        assert_eq!(files.len(), 1, "only vibedeck.log is created");
    }

    #[test]
    fn a_large_file_keeps_its_newest_lines_and_no_partial_line() {
        let dir = temp_dir("trim");
        let path = path_in(&dir);
        // Old lines first, then the newest ones: the file is already past the limit.
        let mut body = String::new();
        let mut n = 0u64;
        while (body.len() as u64) < MAX_BYTES + 4096 {
            body.push_str(&format!("[{n}] old line padding padding padding\n"));
            n += 1;
        }
        fs::write(&path, &body).unwrap();

        append_line(&dir, "[last] newest line");
        let size = fs::metadata(&path).unwrap().len();
        assert!(size <= KEEP_BYTES + 128, "the file was cut to about the kept size, was {size}");

        let text = fs::read_to_string(&path).unwrap();
        assert!(text.ends_with("[last] newest line\n"), "the newest line is kept");
        assert!(text.starts_with('['), "starts at a whole line");
        assert!(!text.contains("[0] old line"), "the oldest lines are gone");
    }
}
