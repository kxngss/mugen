//! Versions of a board's file from before it was saved again, each kept as a file of its own.

use super::mugen_format::{self, Beside, Board, encode};
use crate::app_settings::{Set, get, on, pick};
use crate::canvas::Canvas;
use rune::Tx;
use rune::dirs::AppDirs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// What the folder beside a board is called after the board's own name.
const FOLDER: &str = " older versions";
const ENDING: &str = ".mugen";

/// How they are kept, for the thread that writes.
pub struct Rules {
    count: usize,
    every: Duration,
    beside: bool,
}

impl Rules {
    pub fn now() -> Option<Self> {
        on(Set::Older).then(|| Self {
            count: get(Set::OlderCount) as usize,
            every: Duration::from_secs_f64(get(Set::OlderEvery) * 60.0),
            beside: pick(Set::OlderAt) == 1,
        })
    }
}

/// The folder in Mugen's own that holds one folder for each board.
fn root() -> Option<PathBuf> {
    // Tests must not leave anything there.
    if cfg!(test) {
        return None;
    }
    Some(AppDirs::new("mugen")?.state().join("older versions"))
}

fn stem(path: &Path) -> String {
    let stem = path.file_stem().unwrap_or_default();
    stem.to_string_lossy().into_owned()
}

/// Where the versions of the board at `path` go.
fn folder(path: &Path, beside: bool) -> Option<PathBuf> {
    let name = stem(path);
    if beside {
        return Some(path.with_file_name(format!("{name}{FOLDER}")));
    }
    // Boards in different folders can have the same name.
    let real = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    let mark = mugen_format::sum(real.as_os_str().as_encoded_bytes()) as u32;
    Some(root()?.join(format!("{name} {mark:08x}")))
}

/// The versions in a folder with their numbers, oldest first. Nothing else in there is touched.
fn versions(folder: &Path, name: &str) -> io::Result<Vec<(u64, PathBuf)>> {
    let mut all = Vec::new();
    for entry in std::fs::read_dir(folder)? {
        let path = entry?.path();
        let file = path.file_name().unwrap_or_default().to_string_lossy();
        let number = file
            .strip_prefix(name)
            .and_then(|rest| rest.strip_prefix(' '))
            .and_then(|rest| rest.strip_suffix(ENDING))
            .and_then(|number| number.parse().ok());
        if let Some(number) = number {
            all.push((number, path));
        }
    }
    all.sort();
    Ok(all)
}

/// Copies the file as it is now, unless the last copy is too young. It is only kept once the new
/// file is in place.
fn copy(path: &Path, rules: &Rules) -> io::Result<Option<Beside>> {
    if !path.exists() {
        return Ok(None);
    }
    let folder = folder(path, rules.beside).ok_or(io::ErrorKind::NotFound)?;
    std::fs::create_dir_all(&folder)?;
    let name = stem(path);
    let all = versions(&folder, &name)?;
    if let Some((_, last)) = all.last() {
        let made = std::fs::metadata(last).and_then(|about| about.created());
        let age = made.ok().and_then(|made| made.elapsed().ok());
        if age.is_some_and(|age| age < rules.every) {
            return Ok(None);
        }
    }
    let next = all.last().map_or(1, |(number, _)| number + 1);
    Beside::copy(path, &folder.join(format!("{name} {next}{ENDING}"))).map(Some)
}

/// Lets go of the oldest beyond the count.
fn thin(path: &Path, rules: &Rules) -> io::Result<()> {
    let folder = folder(path, rules.beside).ok_or(io::ErrorKind::NotFound)?;
    let all = versions(&folder, &stem(path))?;
    let extra = all.len().saturating_sub(rules.count);
    for (_, old) in &all[..extra] {
        std::fs::remove_file(old)?;
    }
    Ok(())
}

/// Writes the board, and tells whether the version before could be kept. That it could not is no
/// reason not to save.
pub fn write(board: &Board, path: &Path, rules: Option<&Rules>) -> io::Result<bool> {
    let ready = Beside::new(&encode(board)?, path)?;
    let Some(rules) = rules else {
        return ready.settle().map(|()| true);
    };
    let older = copy(path, rules);
    ready.settle()?;
    Ok(match older {
        Ok(Some(older)) => older.settle().and_then(|()| thin(path, rules)).is_ok(),
        Ok(None) => true,
        Err(_) => false,
    })
}

/// Whether a file is such a version. Going on in it would lose the work once it is thinned out.
pub fn is_one(path: &Path) -> bool {
    let Some(folder) = path.parent() else {
        return false;
    };
    let beside = folder.file_name().is_some_and(|name| {
        let name = name.to_string_lossy();
        (name.strip_suffix(FOLDER)).is_some_and(|board| stem(path).starts_with(board))
    });
    beside || root().is_some_and(|root| folder.parent() == Some(&*root))
}

/// The folder with the versions of the open board, if there is one.
fn found(c: &Canvas) -> Option<PathBuf> {
    let path = c.file.path()?;
    let beside = pick(Set::OlderAt) == 1;
    [beside, !beside]
        .into_iter()
        .filter_map(|beside| folder(path, beside))
        .find(|folder| folder.is_dir())
}

pub fn none(c: &Canvas) -> bool {
    found(c).is_none()
}

/// Shows them in the system's own window.
pub fn show(c: &mut Canvas, tx: &mut Tx) {
    if found(c).is_none_or(|folder| tx.open_path(folder).is_err()) {
        c.say(tr!("file.older.there_are_no_older_versions_of_this"));
    }
}
