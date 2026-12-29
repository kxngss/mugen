//! A copy of the changes that are in no file yet, for after a crash or a power cut. Every Mugen
//! that runs has one of its own and holds a lock beside it, which the system lets go of however
//! that Mugen ends. So a copy that nobody holds is one that was left behind.

use super::{Asking, Kept, mugen_format, name, unsaved};
use crate::app_settings::{Set, get, on, pick};
use crate::canvas::{Canvas, WAKE};
use rune::Tx;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, SystemTime};

/// Choices of `Set::Leaving`.
pub const SAVE: usize = 1;
pub const KEEP: usize = 2;
/// Seconds before a copy that could not be written is tried again.
const RETRY: f64 = 30.0;
const DAY: u64 = 24 * 60 * 60;
/// Where the board that was open last is kept in the preferences.
const LAST: &str = "app.board";

/// The place of one copy, held for as long as this is there.
struct Slot {
    /// The path of its files without their endings.
    base: PathBuf,
    /// Locked. It says which file the board belongs to.
    lock: File,
    noted: Option<PathBuf>,
}

/// A copy that was left behind.
pub struct Lost {
    slot: Slot,
    /// The file of its board, if it had one.
    from: Option<PathBuf>,
    then: Option<SystemTime>,
}

#[derive(Default)]
pub struct Recovery {
    begun: bool,
    slot: Option<Slot>,
    /// What the copy on the disk has of the board.
    holds: Option<Kept>,
    writing: Option<(Receiver<io::Result<()>>, Kept)>,
    /// The board's stamp when it was last looked at, and the clock when it is copied.
    rest: Option<((u64, u64), f64)>,
    /// The clock when the first change came that the copy lacks.
    since: Option<f64>,
    /// The clock before which nothing is tried, after a failure.
    hold: Option<f64>,
    failed: bool,
    /// The app closes once everything is copied.
    leaving: bool,
    /// What others left behind, newest first.
    lost: Vec<Lost>,
    /// Where tests have them. Otherwise tests have none.
    #[cfg(test)]
    pub room: Option<PathBuf>,
}

impl Slot {
    /// Takes a place, unless a Mugen that still runs has it.
    fn claim(base: PathBuf) -> Option<Self> {
        let mut lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(base.with_extension("lock"))
            .ok()?;
        lock.try_lock().ok()?;
        let mut from = String::new();
        let noted = lock.read_to_string(&mut from).is_ok() && !from.is_empty();
        Some(Self {
            base,
            lock,
            noted: noted.then(|| from.into()),
        })
    }

    fn copy(&self) -> PathBuf {
        self.base.with_extension("mugen")
    }

    /// Notes which file the board belongs to.
    fn note(&mut self, from: Option<&Path>) -> io::Result<()> {
        // One whose name is no text counts as none, which only means that saving asks for a place.
        let from = from.and_then(Path::to_str);
        if self.noted.as_deref().and_then(Path::to_str) != from {
            self.lock.set_len(0)?;
            self.lock.rewind()?;
            self.lock.write_all(from.unwrap_or_default().as_bytes())?;
            self.noted = from.map(PathBuf::from);
        }
        Ok(())
    }

    fn remove(self) {
        let _ = std::fs::remove_file(self.copy());
        let path = self.base.with_extension("lock");
        drop(self.lock);
        let _ = std::fs::remove_file(path);
    }
}

impl Lost {
    pub fn path(&self) -> PathBuf {
        self.slot.copy()
    }

    /// What its board is called.
    pub fn name(&self) -> Option<String> {
        self.from.as_deref().map(name)
    }

    pub fn then(&self) -> Option<SystemTime> {
        self.then
    }
}

impl Recovery {
    fn room(&self) -> Option<PathBuf> {
        #[cfg(test)]
        return self.room.clone();
        #[cfg(not(test))]
        Some(rune::dirs::AppDirs::new("mugen")?.state().join("recovery"))
    }

    pub fn lost(&self) -> &[Lost] {
        &self.lost
    }

    /// The place of this Mugen's own copy.
    fn slot(&mut self) -> io::Result<&mut Slot> {
        if self.slot.is_none() {
            let room = self.room().ok_or(io::ErrorKind::NotFound)?;
            std::fs::create_dir_all(&room)?;
            let now = SystemTime::UNIX_EPOCH.elapsed().unwrap_or_default();
            let base = room.join(format!("{}-{}", std::process::id(), now.as_nanos()));
            self.slot = Some(Slot::claim(base).ok_or(io::ErrorKind::PermissionDenied)?);
        }
        self.slot.as_mut().ok_or(io::ErrorKind::NotFound.into())
    }

    /// Puts back what was not opened after all.
    pub fn put_back(&mut self, lost: Lost) {
        self.lost.insert(0, lost);
    }

    /// Waits for the copy under way, so none comes after what is done next.
    pub fn finish(&mut self) {
        if let Some((done, _)) = self.writing.take() {
            let _ = done.recv_timeout(Duration::from_secs(3));
        }
    }
}

/// Everything that was left behind, newest first.
fn find(room: &Path) -> Vec<Lost> {
    let Ok(entries) = std::fs::read_dir(room) else {
        return Vec::new();
    };
    let mut all = Vec::new();
    for path in entries.flatten().map(|entry| entry.path()) {
        let then = std::fs::metadata(&path).and_then(|about| about.modified());
        let then = then.ok();
        let base = path.with_extension("");
        match path.extension().and_then(|ending| ending.to_str()) {
            Some("mugen") => {
                if let Some(slot) = Slot::claim(base) {
                    let from = slot.noted.clone();
                    all.push(Lost { slot, from, then });
                }
            }
            // Crumbs of what broke off. Young ones can be of a Mugen that is just starting.
            Some("tmp") if days(then) >= 1 => drop(std::fs::remove_file(path)),
            Some("lock") if days(then) >= 1 && !base.with_extension("mugen").exists() => {
                if let Some(slot) = Slot::claim(base) {
                    slot.remove();
                }
            }
            _ => {}
        }
    }
    all.sort_by_key(|lost| std::cmp::Reverse(lost.then));
    all
}

fn days(then: Option<SystemTime>) -> u64 {
    let past = then.and_then(|then| then.elapsed().ok());
    past.map_or(0, |past| past.as_secs() / DAY)
}

/// Looks for what was left behind, and otherwise for the board that was open last.
fn begin(c: &mut Canvas, tx: &mut Tx) {
    let mut lost = c
        .file
        .recovery
        .room()
        .map_or(Vec::new(), |room| find(&room));
    let most = get(Set::RecoverCount) as usize;
    let gone = lost.split_off(most.min(lost.len()));
    let (kept, old): (Vec<_>, Vec<_>) = lost
        .into_iter()
        .partition(|lost| days(lost.then) < get(Set::RecoverDays) as u64);
    for lost in gone.into_iter().chain(old) {
        lost.slot.remove();
    }
    c.file.recovery.lost = kept;
    if !c.file.recovery.lost.is_empty() {
        if pick(Set::RecoverStart) == 1 || pick(Set::Leaving) == KEEP {
            take(c, tx);
        } else {
            super::ask(c, Asking::Recover, tx);
        }
    } else if on(Set::Reopen) {
        let last: Option<String> = c.presets.prefs().get(LAST);
        if let Some(path) = last.map(PathBuf::from).filter(|path| path.is_file()) {
            super::open(c, path, tx);
        }
    }
}

/// Asks about the newest that was left behind.
pub fn offer(c: &mut Canvas, tx: &mut Tx) {
    if !c.file.recovery.lost.is_empty() {
        super::take_typed(c);
        super::ask(c, Asking::Recover, tx);
    }
}

/// Opens the newest that was left behind.
pub fn take(c: &mut Canvas, tx: &mut Tx) {
    c.file.asking = None;
    if !c.file.recovery.lost.is_empty() {
        let lost = c.file.recovery.lost.remove(0);
        super::open_as(c, lost.path(), Some(lost), tx);
    }
}

/// Deletes the newest that was left behind, and goes on to the next.
pub fn delete(c: &mut Canvas, tx: &mut Tx) {
    c.file.asking = None;
    if !c.file.recovery.lost.is_empty() {
        c.file.recovery.lost.remove(0).slot.remove();
    }
    if c.file.recovery.lost.is_empty() {
        super::prompts::back_to_button(tx);
    } else {
        offer(c, tx);
    }
}

/// The board now is the one that was left behind. Its copy goes on being the copy of it.
pub fn adopt(c: &mut Canvas, lost: Lost) {
    done(c);
    let changed = |path: &Path| std::fs::metadata(path).and_then(|about| about.modified());
    // Saving over a file that has moved on since would lose what is new in it.
    let newer = (lost.from.as_deref())
        .and_then(|from| changed(from).ok())
        .is_some_and(|at| lost.then.is_some_and(|then| at > then));
    let mut words = match lost.name() {
        Some(name) if newer => {
            tr!(
                "file.recover.recovered_name_its_file_is_newer_so",
                name = name
            )
        }
        Some(name) => tr!(
            "file.recover.recovered_name_it_is_not_saved_in",
            name = name
        ),
        None => tr!("file.recover.recovered_your_board_it_is_not_saved").into(),
    };
    let more = c.file.recovery.lost.len();
    if more > 0 {
        words += &tr!("file.recover.more_more_in_the_file_menu", more = more);
    }
    c.file.path = lost.from.filter(|_| !newer);
    c.file.recovery.holds = Some(Kept::now(c));
    c.file.recovery.slot = Some(lost.slot);
    c.say(words);
}

/// Remembers the file of the open board for the next start.
pub fn opened(c: &mut Canvas) {
    let path = c.file.path.as_deref().and_then(Path::to_str);
    let Some(path) = path.map(str::to_owned) else {
        return;
    };
    let prefs = c.presets.prefs_mut();
    if prefs.get::<String>(LAST).as_ref() != Some(&path) {
        let _ = prefs.set(LAST, &path);
    }
}

/// Whether the copy has everything that is on the board.
pub fn holds(c: &Canvas) -> bool {
    let holds = c.file.recovery.holds;
    holds.is_some_and(|kept| !kept.behind(c)) && !c.unfinished()
}

/// Copies what is there and then closes the app.
pub fn leave(c: &mut Canvas, tx: &mut Tx) {
    c.finish_work();
    c.settle_paper();
    c.file.recovery.leaving = true;
    c.file.recovery.hold = None;
    tx.wake_after(Duration::ZERO);
}

/// Everything is in its file, or was given up: there is nothing to recover.
fn forget(c: &mut Canvas) {
    let recovery = &mut c.file.recovery;
    recovery.rest = None;
    recovery.since = None;
    if recovery.holds.take().is_some()
        && let Some(slot) = &recovery.slot
    {
        let _ = std::fs::remove_file(slot.copy());
    }
}

/// The same as the app closes, or as another board comes.
pub fn done(c: &mut Canvas) {
    c.file.recovery.finish();
    c.file.recovery.holds = None;
    if let Some(slot) = c.file.recovery.slot.take() {
        slot.remove();
    }
}

/// Runs each frame: hears from the copy under way, and starts the next once it is time. `hurry`
/// is when the window was left.
pub fn step(c: &mut Canvas, clock: f64, hurry: bool, tx: &mut Tx) -> bool {
    // The board of the settings' preview is nobody's work.
    if c.guest.is_some() || cfg!(test) && c.file.recovery.room().is_none() {
        return false;
    }
    if !std::mem::replace(&mut c.file.recovery.begun, true) {
        begin(c, tx);
        return true;
    }
    if let Some((done, kept)) = c.file.recovery.writing.take() {
        match done.try_recv() {
            Err(TryRecvError::Empty) => {
                c.file.recovery.writing = Some((done, kept));
                return false;
            }
            Ok(Ok(())) => {
                c.file.recovery.holds = Some(kept);
                c.file.recovery.failed = false;
            }
            Ok(Err(error)) => return failed(c, &error, clock, tx),
            Err(TryRecvError::Disconnected) => return failed(c, &super::broken(), clock, tx),
        }
    }
    // The board on its way decides what becomes of the copy of this one.
    if c.file.opening.is_some() {
        return false;
    }
    if !unsaved(c) || c.file.given_up == Some(c.stamp().0) {
        forget(c);
        if std::mem::take(&mut c.file.recovery.leaving) {
            tx.request_user_close();
        }
        return false;
    }
    let leaving = c.file.recovery.leaving;
    if leaving && holds(c) {
        c.file.recovery.leaving = false;
        tx.request_user_close();
        return false;
    }
    // Autosave waits while the host allows no copies, so only this one has what is new.
    let alone = c.file.path.is_none() || crate::together::withheld(c);
    let wanted = on(Set::Recovery) && (pick(Set::RecoverWhich) == 0 || alone);
    let behind = c.file.recovery.holds.is_none_or(|kept| kept.behind(c));
    if !behind || !(wanted || leaving) || leaving && !c.loading.is_empty() {
        return false;
    }
    let stamp = c.stamp();
    let recovery = &mut c.file.recovery;
    let since = *recovery.since.get_or_insert(clock);
    let (_, due) = *recovery.rest.insert(match recovery.rest {
        Some(rest) if rest.0 == stamp => rest,
        _ => (stamp, clock + get(Set::RecoverRest)),
    });
    let mut due = due.min(since + get(Set::RecoverMost));
    if leaving || hurry && on(Set::RecoverLeave) {
        due = clock;
    }
    let due = due.max(recovery.hold.unwrap_or(clock));
    if clock < due {
        tx.wake_after(Duration::from_secs_f64(due - clock));
        return false;
    }
    match write(c) {
        Ok(()) => false,
        Err(error) => failed(c, &error, clock, tx),
    }
}

/// Hands the board to a thread that copies it.
fn write(c: &mut Canvas) -> io::Result<()> {
    let kept = Kept::now(c);
    let board = c.board();
    let from = c.file.path.clone();
    let recovery = &mut c.file.recovery;
    recovery.rest = None;
    recovery.since = None;
    recovery.hold = None;
    let slot = recovery.slot()?;
    slot.note(from.as_deref())?;
    let to = slot.copy();
    let (tell, done) = channel();
    std::thread::Builder::new().spawn(move || {
        let _ = tell.send(mugen_format::write(&board, &to));
        if let Some(wake) = WAKE.get() {
            wake();
        }
    })?;
    recovery.writing = Some((done, kept));
    Ok(())
}

fn failed(c: &mut Canvas, error: &io::Error, clock: f64, tx: &mut Tx) -> bool {
    let recovery = &mut c.file.recovery;
    recovery.hold = Some(clock + RETRY);
    let again = std::mem::replace(&mut recovery.failed, true);
    if std::mem::take(&mut recovery.leaving) {
        super::ask(c, Asking::Close, tx);
    } else if !again {
        c.say(tr!(
            "file.recover.no_recovery_copy_error",
            error = mugen_format::plain(error)
        ));
    }
    true
}
