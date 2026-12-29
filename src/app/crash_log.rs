//! Writes down where Mugen broke, in text files that stay on this computer.
// shortcut: hears of panics only. A crash inside a graphics driver ends the process without one,
// ask Windows for a dump (`SetUnhandledExceptionFilter`) if those turn up.

use crate::app::clock;
use crate::app_settings::{Set, on};
use rune::Tx;
use std::backtrace::Backtrace;
use std::fs::OpenOptions;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// The most files that are kept.
const MOST: usize = 10;

/// The setting, for every thread. It holds until the settings are read.
static ON: AtomicBool = AtomicBool::new(true);

fn folder() -> Option<PathBuf> {
    // Tests that break must not leave anything there.
    if cfg!(test) {
        return None;
    }
    Some(rune::dirs::AppDirs::new("mugen")?.logs().to_owned())
}

/// Goes by the setting.
pub fn follow() {
    ON.store(on(Set::CrashLog), Ordering::Relaxed);
}

/// What Mugen runs as, for whoever reads about a mistake.
pub fn details() -> String {
    let (os, arch) = (std::env::consts::OS, std::env::consts::ARCH);
    format!("Mugen {VERSION}, {os} {arch}")
}

/// Hears of everything that breaks from here on.
pub fn watch() {
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if ON.load(Ordering::Relaxed)
            && let Some(folder) = folder()
        {
            let thread = std::thread::current();
            let words = format!(
                "{}\nThread: {}\nWhere: {}\nWhat: {}\n\n{}\n",
                details(),
                thread.name().unwrap_or("without a name"),
                info.location()
                    .map_or("unknown".into(), |at| at.to_string()),
                info.payload_as_str().unwrap_or("unknown"),
                Backtrace::force_capture(),
            );
            // There is nobody left to tell if that fails.
            let _ = write(&folder, clock::utc(), &words);
        }
        before(info);
    }));
}

/// Adds to the file of this second, and lets go of the oldest files.
fn write(folder: &Path, [y, m, d, hour, min, sec]: [i64; 6], words: &str) -> io::Result<()> {
    std::fs::create_dir_all(folder)?;
    let name = format!("crash {y:04}-{m:02}-{d:02} {hour:02}-{min:02}-{sec:02} UTC.txt");
    let path = folder.join(name);
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    writeln!(file, "{words}")?;
    let ours = |path: &PathBuf| {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        name.starts_with("crash ") && name.ends_with(" UTC.txt")
    };
    let files = std::fs::read_dir(folder)?
        .flatten()
        .map(|entry| entry.path());
    let mut files: Vec<_> = files.filter(ours).collect();
    // Their names go by the time.
    files.sort();
    for old in &files[..files.len().saturating_sub(MOST)] {
        std::fs::remove_file(old)?;
    }
    Ok(())
}

/// Shows the files in the system's own window. False when that cannot be.
pub fn show(tx: &mut Tx) -> bool {
    folder().is_some_and(|folder| {
        std::fs::create_dir_all(&folder).is_ok() && tx.open_path(folder).is_ok()
    })
}

/// Opens the licenses of what Mugen is built with, as a file. False when that cannot be.
pub fn licenses(tx: &mut Tx) -> bool {
    let text = include_str!("../../assets/licenses.txt");
    folder().is_some_and(|folder| {
        let path = folder.with_file_name("licenses.txt");
        std::fs::create_dir_all(&folder).is_ok()
            && std::fs::write(&path, text).is_ok()
            && tx.open_path(path).is_ok()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_of_logs_is_kept_and_other_files_stay() {
        let folder = std::env::temp_dir().join(format!("mugen-test-{}-crash", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("notes.txt"), "mine").unwrap();
        for sec in 0..12 {
            write(&folder, [2026, 1, 2, 3, 4, sec], "first").unwrap();
        }
        write(&folder, [2026, 1, 2, 3, 4, 11], "second").unwrap();
        let count = std::fs::read_dir(&folder).unwrap().count();
        let last = std::fs::read_to_string(folder.join("crash 2026-01-02 03-04-11 UTC.txt"));
        let oldest = folder.join("crash 2026-01-02 03-04-01 UTC.txt").exists();
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(count, MOST + 1);
        assert_eq!(last.unwrap(), "first\nsecond\n");
        assert!(!oldest);
    }
}
