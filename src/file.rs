//! The board and its file: saving, loading, autosave, and asking before anything would be lost.

pub mod import;
pub mod mugen_format;
pub mod previous_versions;
pub mod progress;
pub mod prompts;
pub mod recovery;

pub(crate) use mugen_format::stored;
pub use mugen_format::{Beside, Board, Stored, decode, encode, plain, read, sum};

use crate::app_settings::{self, Set};
use crate::canvas::{Canvas, WAKE};
use crate::commands::cog_menu;
use crate::export::{self, choices::Choices};
use crate::file::progress::{Now, Progress};
use crate::formats::{self, Brought, Kind};
use crate::pages::{page_settings, pages_bar};
use crate::{together, toolbar, tools};
use rune::{CloseResponse, FileDialogOptions, Key, KeyEvent, QuitResponse, Tx};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Duration;

/// Seconds after which autosave writes even without a pause, by the choices of `Set::AutosaveMost`.
const MOST: [f64; 4] = [f64::INFINITY, 60.0, 300.0, 600.0];
const TYPE: &str = "mugen";

/// Whether changes would be lost if the computer went off now, for whoever cannot ask the board.
static UNSAVED: AtomicBool = AtomicBool::new(false);

/// What a write is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    Auto,
    Asked,
    /// The app closes once it is done.
    Closing,
    /// A new board comes once it is done.
    New,
    /// Somebody else's board comes once it is done.
    Join,
}

/// What is being asked or explained over the board.
#[derive(Clone, Debug, PartialEq)]
enum Asking {
    /// Whether to load a board over what is there.
    Load(PathBuf),
    /// What had to be changed in the file of another program that was added.
    Changed(String, Vec<String>),
    /// What to do with unsaved changes on the way out.
    Close,
    /// What to do with unsaved changes before a new board.
    New,
    /// What to do with them before somebody else's board.
    Join,
    /// How a session with others ended.
    Parted(&'static str, String),
    /// Whether to open the board that a crash left behind.
    Recover,
    /// Why the board was not saved.
    NotSaved(String, Why),
    /// Why a file was not loaded.
    NotLoaded(String),
    /// What could not go along as it was into the files that were written.
    Exported(String, Vec<String>),
    /// Why there are no such files.
    NotExported(String),
}

/// The state of the board that a file has.
#[derive(Clone, Copy, Default)]
struct Kept {
    edits: u64,
    /// The changes that were only being tried and went along, by the canvas's count.
    tries: Option<u64>,
}

impl Kept {
    fn now(c: &Canvas) -> Self {
        let (edits, tries) = c.stamp();
        Self {
            edits,
            tries: c.tentative().then_some(tries),
        }
    }

    /// Whether the board has moved on since.
    fn behind(self, c: &Canvas) -> bool {
        let (edits, tries) = c.stamp();
        edits != self.edits
            || match self.tries {
                Some(kept) => kept != tries,
                None => c.tentative(),
            }
    }
}

/// A write under way on another thread.
struct Writing {
    /// Whether the version before was kept as well, where it is to be.
    done: Receiver<io::Result<bool>>,
    path: PathBuf,
    kept: Kept,
    why: Why,
}

/// Another program's file being read on another thread, to be added to the board.
struct Reading {
    coming: Coming<Read>,
    name: String,
}

/// What a thread will hand over, and how far it is.
pub struct Coming<T> {
    pub done: Receiver<T>,
    pub progress: Arc<Progress>,
}

pub type Read = Result<Brought, String>;

/// A board being read on another thread, to take the place of this one.
struct Opening {
    coming: Coming<Result<Board, mugen_format::Refused>>,
    path: PathBuf,
    /// Where it comes from if a crash left it behind.
    lost: Option<recovery::Lost>,
}

/// The file the board is kept in, and what is going on with it.
#[derive(Default)]
pub struct Current {
    path: Option<PathBuf>,
    kept: Kept,
    pub menu: bool,
    pub(crate) walk: cog_menu::Walk,
    asking: Option<Asking>,
    /// A save that waits for the one before it, and for pictures on their way.
    wanted: Option<(PathBuf, Why)>,
    writing: Option<Writing>,
    reading: Vec<Reading>,
    opening: Option<Opening>,
    /// The board's stamp when autosave last looked, and the clock when it writes.
    rest: Option<((u64, u64), f64)>,
    /// The clock when autosave first saw a change that is not in the file.
    since: Option<f64>,
    /// The clock before which autosave tries nothing, after a failure.
    hold: Option<f64>,
    /// The page that was open when autosave last looked.
    page: Option<usize>,
    /// The window was just left for another.
    pub left: bool,
    pub recovery: recovery::Recovery,
    /// What was chosen when this board was last exported.
    pub export: Option<Choices>,
    /// The edits that may be lost, once the user has said so.
    given_up: Option<u64>,
}

impl Current {
    /// Whether a warning waits for an answer or another board is on its way, so nothing may
    /// change on this one.
    pub fn asks(&self) -> bool {
        self.asking.is_some() || self.opening.is_some()
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }
}

/// Whether the board has changes that are in no file and would be lost. One that is only here for
/// as long as a session lasts is nobody's to keep.
pub fn unsaved(c: &Canvas) -> bool {
    changed(c) && !together::borrowed(c)
}

/// Whether the board has changes that are in no file.
fn changed(c: &Canvas) -> bool {
    c.file.kept.behind(c) || c.unfinished()
}

/// Takes names, numbers and words being typed over to the board, where typing goes on.
pub fn take_typed(c: &mut Canvas) {
    pages_bar::settle(c);
    page_settings::settle(c);
    toolbar::controls::commit(c);
    crate::pages::present::keep(c);
    tools::text::poll(c);
}

/// Saves the board before it goes, asking for a place if it has none yet.
fn save(c: &mut Canvas, why: Why, tx: &mut Tx) {
    // Nothing is lost over what a host does not allow: the board is one's own afterwards.
    together::part(c, tx);
    match c.file.path.clone() {
        Some(path) => want(c, path, why),
        None => save_elsewhere(c, why, tx),
    }
}

/// Puts a new board in the place of this one, which is saved first if the user wants that.
pub fn new_board(c: &mut Canvas, tx: &mut Tx) {
    if !settled(c, tx) {
        return;
    }
    if unsaved(c) {
        ask(c, Asking::New, tx);
    } else {
        start_anew(c);
    }
}

/// Waits until it is known whether there is anything to lose on the board. False if something is
/// being asked already.
fn settled(c: &mut Canvas, tx: &mut Tx) -> bool {
    take_typed(c);
    // How a write under way goes decides that.
    if let Some(writing) = c.file.writing.take() {
        let how = writing.done.recv().unwrap_or_else(|_| Err(broken()));
        written(c, writing, how, tx);
    }
    c.file.asking.is_none()
}

/// Makes way for somebody else's board, once this one is saved if the user wants that.
pub fn make_way(c: &mut Canvas, tx: &mut Tx) {
    if !settled(c, tx) {
        return;
    }
    if unsaved(c) {
        ask(c, Asking::Join, tx);
    } else {
        together::connect(c, tx);
    }
}

/// Puts somebody else's board in the place of this one. It is in no file here.
pub fn receive(c: &mut Canvas, board: Board) {
    recovery::done(c);
    c.replace(board);
    c.file = Current {
        recovery: std::mem::take(&mut c.file.recovery),
        ..Default::default()
    };
}

/// Tells how a session with others ended.
pub fn parted(c: &mut Canvas, title: &'static str, words: String, tx: &mut Tx) {
    // Another question is about something that could be lost.
    if c.file.asking.is_some() {
        c.say(words);
    } else {
        ask(c, Asking::Parted(title, words), tx);
    }
}

/// Closes a board that may not stay, and leaves a new one in its place. Its copy goes too. Files
/// stay as they are, and so does a board of one's own that is being opened.
pub fn vacate(c: &mut Canvas, tx: &mut Tx) {
    // What was still to be saved with leave to do so is.
    if let Some((path, why)) = c.file.wanted.take().filter(|_| c.file.writing.is_none()) {
        write(c, path, why);
    }
    if let Some(writing) = c.file.writing.take() {
        let how = writing.done.recv().unwrap_or_else(|_| Err(broken()));
        written(c, writing, how, tx);
    }
    let (opening, asking) = (c.file.opening.take(), c.file.asking.take());
    start_anew(c);
    (c.file.opening, c.file.asking) = (opening, asking);
}

fn start_anew(c: &mut Canvas) {
    recovery::done(c);
    c.replace(Board::new());
    c.file = Current {
        recovery: std::mem::take(&mut c.file.recovery),
        kept: Kept::now(c),
        ..Default::default()
    };
}

/// Saves the board where it is, or asks for a place.
pub fn save_now(c: &mut Canvas, tx: &mut Tx) {
    if together::withholds(c) {
        return;
    }
    take_typed(c);
    match c.file.path.clone() {
        Some(path) if !changed(c) && path.exists() => {
            if app_settings::on(Set::SaveSay) {
                c.say(tr!("file.everything_is_saved"));
            }
        }
        Some(path) => want(c, path, Why::Asked),
        None => save_elsewhere(c, Why::Asked, tx),
    }
}

/// What the file window suggests for a board without a file.
fn new_place(c: &Canvas) -> PathBuf {
    let name = match app_settings::pick(Set::SaveName) {
        1 => export::tame(&c.pages()[0].name),
        _ => tr!("settings.board").into(),
    };
    let folder = match app_settings::pick(Set::SaveTo) {
        // The system opens its window where it was last.
        0 => None,
        i => import::known(["Desktop", "Documents", "Downloads"][i - 1]),
    };
    folder.unwrap_or_default().join(format!("{name}.{TYPE}"))
}

fn want(c: &mut Canvas, path: PathBuf, why: Why) {
    take_typed(c);
    c.finish_work();
    c.settle_paper();
    c.file.wanted = Some((path, why));
}

pub fn save_elsewhere(c: &mut Canvas, why: Why, tx: &mut Tx) {
    if together::withholds(c) {
        return;
    }
    let place = c.file.path.clone().unwrap_or_else(|| new_place(c));
    let title = if c.export.is_some() {
        tr!("file.export_board")
    } else {
        tr!("file.save_board")
    };
    ask_where(&place, title, why, tx);
}

fn ask_where(place: &Path, title: &'static str, why: Why, tx: &mut Tx) {
    let folder = place
        .parent()
        .filter(|folder| !folder.as_os_str().is_empty());
    let options = FileDialogOptions {
        title: title.into(),
        directory: folder.map(Path::to_owned),
        file_name: place.file_name().map(|n| n.to_string_lossy().into_owned()),
        ..Default::default()
    }
    .filter(tr!("file.mugen_board"), &[TYPE]);
    tx.save_file(options, move |c: &mut Canvas, answer, tx| match answer {
        Ok(Some(path)) => {
            let named = with_type(&path, TYPE);
            if named != path && named.exists() {
                // The window asked about replacing another name than this one.
                ask_where(&named, title, why, tx);
            } else {
                want(c, named, why);
                export::close(c, tx);
            }
        }
        Ok(None) => tx.cancel_quit(),
        Err(_) => not_saved(
            c,
            tr!("export.the_file_window_could_not_open").into(),
            why,
            tx,
        ),
    });
}

pub fn with_type(path: &Path, ending: &str) -> PathBuf {
    if path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(ending))
    {
        return path.to_owned();
    }
    let mut named = path.as_os_str().to_owned();
    named.push(format!(".{ending}"));
    named.into()
}

fn not_saved(c: &mut Canvas, why_not: String, why: Why, tx: &mut Tx) {
    ask(c, Asking::NotSaved(why_not, why), tx);
    tx.cancel_quit();
}

/// Hands the board to a thread that writes it. What is on the board is shared, not copied, so this
/// takes no time from the frame.
fn write(c: &mut Canvas, path: PathBuf, why: Why) {
    let (tell, done) = channel();
    c.file.since = None;
    let (board, to) = (c.board(), path.clone());
    let rules = previous_versions::Rules::now();
    // One that cannot start or breaks off drops `tell`, which counts as a failure.
    let _ = std::thread::Builder::new().spawn(move || {
        let _ = tell.send(previous_versions::write(&board, &to, rules.as_ref()));
        if let Some(wake) = WAKE.get() {
            wake();
        }
    });
    c.file.writing = Some(Writing {
        done,
        path,
        kept: Kept::now(c),
        why,
    });
}

fn broken() -> io::Error {
    io::Error::other(tr!("file.saving_broke_off"))
}

/// Takes note of how a write went.
fn written(c: &mut Canvas, writing: Writing, how: io::Result<bool>, tx: &mut Tx) {
    let Writing {
        path, kept, why, ..
    } = writing;
    match how {
        Ok(whole) => {
            let name = name(&path);
            c.file.kept = kept;
            c.file.path = Some(path);
            recovery::opened(c);
            match why {
                Why::Asked | Why::Auto if !whole => c.say(tr!(
                    "file.saved_to_name_but_the_version_before",
                    name = name
                )),
                Why::Auto if app_settings::on(Set::AutosaveSay) => c.say(tr!("file.autosaved")),
                Why::Asked if app_settings::on(Set::SaveSay) => {
                    c.say(tr!("file.saved_to_name", name = name));
                }
                Why::Auto | Why::Asked => {}
                // Asks again if there were more changes meanwhile.
                Why::Closing => tx.request_user_close(),
                // The same goes for a new board.
                Why::New if unsaved(c) => ask(c, Asking::New, tx),
                Why::New => start_anew(c),
                Why::Join if unsaved(c) => ask(c, Asking::Join, tx),
                Why::Join => together::connect(c, tx),
            }
        }
        Err(error) if why == Why::Auto => {
            c.file.hold = Some(tx.clock() + app_settings::get(Set::AutosaveRetry));
            c.say(tr!(
                "file.autosave_failed_error",
                error = mugen_format::plain(&error)
            ));
        }
        Err(error) => not_saved(c, mugen_format::plain(&error), why, tx),
    }
}

/// Runs each frame: hears from the write under way, starts the next one, and sees to autosave.
pub fn poll(c: &mut Canvas, clock: f64, tx: &mut Tx) -> bool {
    let mut changed = false;
    if let Some(writing) = c.file.writing.take() {
        let how = match writing.done.try_recv() {
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(broken())),
            Ok(how) => Some(how),
        };
        match how {
            Some(how) => {
                written(c, writing, how, tx);
                changed = true;
            }
            None => c.file.writing = Some(writing),
        }
    }
    if c.file.writing.is_none()
        && c.file.opening.is_none()
        && c.loading.is_empty()
        && let Some((path, why)) = c.file.wanted.take()
    {
        // The window that asked where to may have been open for a while.
        if together::withholds(c) {
            tx.cancel_quit();
        } else {
            write(c, path, why);
        }
    }
    changed |= land(c, tx) | hear(c, tx) | cog_menu::step(c, clock, tx);
    let left = std::mem::take(&mut c.file.left);
    autosave(c, clock, left, tx);
    changed |= recovery::step(c, clock, left, tx);
    if c.guest.is_none() {
        // What is copied for the next time need not hold the computer back.
        let copied = app_settings::pick(Set::Leaving) == recovery::KEEP && recovery::holds(c);
        UNSAVED.store(unsaved(c) && !copied, Ordering::Release);
    }
    changed
}

fn autosave(c: &mut Canvas, clock: f64, left: bool, tx: &mut Tx) {
    let page = c.active_page_id();
    let turned = c.file.page.replace(page).is_some_and(|had| had != page);
    let Some(path) = c
        .file
        .path
        .clone()
        .filter(|_| app_settings::on(Set::Autosave))
    else {
        c.file.rest = None;
        c.file.since = None;
        return;
    };
    // The board on its way may be in this very file.
    let busy = c.file.writing.is_some() || c.file.wanted.is_some() || c.file.opening.is_some();
    if busy || together::withheld(c) {
        return;
    }
    if !c.file.kept.behind(c) {
        c.file.since = None;
        return;
    }
    let stamp = c.stamp();
    let since = *c.file.since.get_or_insert(clock);
    let (_, due) = *c.file.rest.insert(match c.file.rest {
        Some(rest) if rest.0 == stamp => rest,
        _ => (stamp, clock + app_settings::get(Set::AutosaveRest)),
    });
    let mut due = due.min(since + MOST[app_settings::pick(Set::AutosaveMost)]);
    if left && app_settings::on(Set::AutosaveLeave) || turned && app_settings::on(Set::AutosavePage)
    {
        due = clock;
    }
    let due = due.max(c.file.hold.unwrap_or(clock));
    if clock < due {
        tx.wake_after(Duration::from_secs_f64(due - clock));
    } else {
        c.file.hold = None;
        write(c, path, Why::Auto);
    }
}

/// Asks the system's own window which file to bring in.
pub fn browse(c: &mut Canvas, tx: &mut Tx) {
    take_typed(c);
    let others = Kind::ALL.map(Kind::ending);
    let mut all = vec![TYPE];
    all.extend(others);
    let mut options = FileDialogOptions {
        title: tr!("file.import").into(),
        ..Default::default()
    }
    .filter(tr!("file.all_that_mugen_can_open"), &all)
    .filter(tr!("file.mugen_board"), &[TYPE]);
    for kind in Kind::ALL {
        options = options.filter(kind.name(), &[kind.ending()]);
    }
    tx.open_file(options, |c: &mut Canvas, answer, tx| match answer {
        Ok(Some(path)) => {
            import::close(c, tx);
            load(c, path, tx);
        }
        Ok(None) => {}
        Err(_) => {
            let words = tr!("export.the_file_window_could_not_open").into();
            ask(c, Asking::NotLoaded(words), tx);
        }
    });
}

/// Brings a file in: a board in place of this one, and anything else beside it.
pub fn load(c: &mut Canvas, path: PathBuf, tx: &mut Tx) {
    match Kind::of(&path) {
        Some(kind) => bring(c, kind, path),
        None if c.has_content() => ask(c, Asking::Load(path), tx),
        None => open(c, path, tx),
    }
}

/// Does something on a thread. Work that cannot start or breaks off hangs up.
pub fn apart<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Coming<T> {
    let (tell, done) = channel();
    let progress = Arc::<Progress>::default();
    let told = progress.clone();
    let _ = std::thread::Builder::new()
        .stack_size(16 << 20)
        .spawn(move || {
            let _ = tell.send(progress::within(Some(told), work));
            if let Some(wake) = WAKE.get() {
                wake();
            }
        });
    Coming { done, progress }
}

/// Reads another program's file on a thread.
pub fn bring(c: &mut Canvas, kind: Kind, path: PathBuf) {
    let name = name(&path);
    let called = name.clone();
    // What has no paper of its own goes on one like this.
    let paper = crate::pages::paper::Paper {
        infinite: true,
        ..c.page().paper.clone()
    };
    let coming = apart(move || {
        let mut brought = read_other(kind, &path, &called, formats::read)?;
        for sheet in brought.sheets.iter_mut().filter(|_| kind.is_words()) {
            sheet.paper = paper.clone();
        }
        Ok(brought)
    });
    add(c, name, coming);
}

/// Adds the pages of a file to the board once they are here.
pub fn add(c: &mut Canvas, name: String, coming: Coming<Read>) {
    c.file.reading.push(Reading { coming, name });
}

/// What is being read, by the names the loader knows it by, and how far it is.
pub fn waits(c: &Canvas) -> Vec<(String, Now)> {
    let reading = (c.file.reading.iter()).map(|r| (r.what(), r.coming.progress.now()));
    let opening = (c.file.opening.iter()).map(|o| (o.what(), o.coming.progress.now()));
    reading.chain(opening).collect()
}

impl Reading {
    fn what(&self) -> String {
        format!("add {}", self.name)
    }
}

impl Opening {
    fn what(&self) -> String {
        format!("open {}", self.path.display())
    }
}

/// What is on its way to the board once that takes long: what the loader knows it by, and what to
/// call it.
pub fn awaited(c: &Canvas) -> Option<(String, String)> {
    let file = c.file.reading.first();
    let file = file.map(|first| (first.what(), format!("“{}”", first.name)));
    let pictures = tools::image::called(c).map(|name| (tools::image::WAIT.to_owned(), name));
    [file, pictures]
        .into_iter()
        .flatten()
        .find(|(what, _)| c.loader.late(what))
}

/// Gives up on it.
pub fn forget(c: &mut Canvas) {
    match awaited(c) {
        Some((what, _)) if what == tools::image::WAIT => c.loading.clear(),
        Some(_) => drop(c.file.reading.remove(0)),
        None => {}
    }
}

/// Reads another program's file with one of Infinity's readers.
pub fn read_other<T>(
    kind: Kind,
    path: &Path,
    name: &str,
    read: fn(Kind, &[u8], &str) -> Result<T, formats::Refused>,
) -> Result<T, String> {
    use std::io::Read;
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|file| {
            let size = file.metadata().map_or(0, |about| about.len());
            progress::read(&mut file.take(formats::MOST_BYTES + 1), size, &mut bytes)
        })
        .map_err(|error| mugen_format::plain(&error))?;
    read(kind, &bytes, name).map_err(|refused| refused.to_string())
}

/// Adds what has been read since the last frame, once the hand is off the board.
fn hear(c: &mut Canvas, tx: &mut Tx) -> bool {
    if c.file.reading.is_empty() || c.file.asks() || c.held() {
        return false;
    }
    let Some((i, how)) =
        (c.file.reading.iter().enumerate()).find_map(|(i, r)| match r.coming.done.try_recv() {
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                Some((i, Err(formats::Refused::Damaged.to_string())))
            }
            Ok(how) => Some((i, how)),
        })
    else {
        return false;
    };
    let name = c.file.reading.remove(i).name;
    match how {
        Ok(brought) => {
            take_typed(c);
            c.put_down();
            c.selection.clear();
            let pages = brought.sheets.len();
            c.bring(brought.sheets);
            let lines = brought.notes.lines();
            if lines.is_empty() {
                c.say(match pages {
                    1 => tr!("file.imported_name_as_a_new_page", name = name),
                    _ => tr!(
                        "file.imported_name_as_pages_new_pages",
                        name = name,
                        pages = pages
                    ),
                });
            } else {
                ask(c, Asking::Changed(name, lines), tx);
            }
        }
        Err(why_not) => {
            ask(c, Asking::NotLoaded(why_not), tx);
        }
    }
    true
}

/// Puts the board in a file in the place of this one, unless anything is wrong with it.
fn open(c: &mut Canvas, path: PathBuf, tx: &mut Tx) {
    open_as(c, path, None, tx);
}

fn open_as(c: &mut Canvas, path: PathBuf, lost: Option<recovery::Lost>, tx: &mut Tx) {
    // A write under way may be to this very file.
    if let Some(writing) = c.file.writing.take() {
        let how = writing.done.recv().unwrap_or_else(|_| Err(broken()));
        written(c, writing, how, tx);
    }
    c.file.recovery.finish();
    let from = path.clone();
    let coming = apart(move || mugen_format::read(&from));
    c.file.opening = Some(Opening { coming, path, lost });
    tx.focus_when_shown(prompts::GIVE_UP, tx.focus_visible());
}

/// Takes the board that was read.
fn land(c: &mut Canvas, tx: &mut Tx) -> bool {
    if c.file.asking.is_some() {
        return false;
    }
    let Some(opening) = c.file.opening.take() else {
        return false;
    };
    let how = match opening.coming.done.try_recv() {
        Err(TryRecvError::Empty) => {
            c.file.opening = Some(opening);
            return false;
        }
        Err(TryRecvError::Disconnected) => Err(mugen_format::Refused::Damaged),
        Ok(how) => how,
    };
    match how {
        Ok(board) => {
            c.replace(board);
            c.file = Current {
                recovery: std::mem::take(&mut c.file.recovery),
                ..Default::default()
            };
            if let Some(lost) = opening.lost {
                recovery::adopt(c, lost);
            } else if previous_versions::is_one(&opening.path) {
                c.say(tr!("file.this_is_an_older_version_save_it"));
            } else {
                c.file.kept = Kept::now(c);
                c.file.path = Some(opening.path);
                recovery::opened(c);
            }
            prompts::back_to_button(tx);
        }
        Err(refused) => {
            if let Some(lost) = opening.lost {
                c.file.recovery.put_back(lost);
            }
            ask(c, Asking::NotLoaded(refused.to_string()), tx);
        }
    }
    true
}

fn ask(c: &mut Canvas, asking: Asking, tx: &mut Tx) {
    c.file.menu = false;
    // The answer that loses nothing.
    tx.focus_when_shown(prompts::safe(&asking), tx.focus_visible());
    c.file.asking = Some(asking);
    // The window asks to close, not the user's input, and that would land at once.
    tx.animated();
}

/// Tells what is different in files that were exported.
pub fn exported(c: &mut Canvas, what: String, lines: Vec<String>, tx: &mut Tx) {
    ask(c, Asking::Exported(what, lines), tx);
}

pub fn not_exported(c: &mut Canvas, why: String, tx: &mut Tx) {
    ask(c, Asking::NotExported(why), tx);
}

/// Puts the warning away without doing anything.
fn cancel(c: &mut Canvas, tx: &mut Tx) {
    if c.file.asking.take().is_none()
        && let Some(Opening {
            lost: Some(lost), ..
        }) = c.file.opening.take()
    {
        c.file.recovery.put_back(lost);
    }
    tx.cancel_quit();
    if c.editing.is_some() {
        // Typing goes on where it was.
        tx.focus_when_shown(tools::text::FIELD, false);
    } else {
        prompts::back_to_button(tx);
    }
}

/// Whether the app may close now. If changes would be lost, asks what to do with them.
pub fn may_close(c: &mut Canvas, tx: &mut Tx) -> bool {
    crate::pages::present::finish(c);
    // So half-written files do not stay behind.
    export::stop(c);
    if c.file.asking == Some(Asking::Close) {
        tx.focus_window("main");
        return false;
    }
    take_typed(c);
    if c.file.given_up == Some(c.stamp().0) || !unsaved(c) {
        recovery::done(c);
        return true;
    }
    // Once something went wrong with that, it is asked about.
    if c.file.asking.is_none() {
        match app_settings::pick(Set::Leaving) {
            recovery::KEEP if recovery::holds(c) => return true,
            recovery::KEEP => {
                recovery::leave(c, tx);
                return false;
            }
            // Without a file there has to be a way to close without saving.
            recovery::SAVE if c.file.path.is_some() => {
                save(c, Why::Closing, tx);
                return false;
            }
            _ => {}
        }
    }
    // It may be minimized.
    tx.focus_window("main");
    ask(c, Asking::Close, tx);
    false
}

/// Closes without the changes.
fn give_up(c: &mut Canvas, tx: &mut Tx) {
    c.file.asking = None;
    c.file.wanted = None;
    if let Some(writing) = c.file.writing.take() {
        // So autosave leaves no half-written file behind.
        let _ = writing.done.recv_timeout(Duration::from_secs(3));
    }
    c.file.given_up = Some(c.stamp().0);
    tx.request_user_close();
}

/// Where no animation plays as the window closes. Windows has `window_close::close_request`.
#[cfg_attr(windows, allow(dead_code))]
pub fn close_request(c: &mut Canvas, tx: &mut Tx) -> CloseResponse {
    if may_close(c, tx) {
        crate::audio::app_sounds::close();
        CloseResponse::Close
    } else {
        CloseResponse::Defer
    }
}

pub fn quit_request(c: &mut Canvas, tx: &mut Tx) -> QuitResponse {
    if may_close(c, tx) {
        crate::audio::app_sounds::close();
        QuitResponse::Quit
    } else {
        QuitResponse::Defer
    }
}

/// Whether shutting down the computer has to wait.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn holds_back_shutdown() -> bool {
    UNSAVED.load(Ordering::Acquire)
}

#[cfg(test)]
pub fn pretend_unsaved(unsaved: bool) {
    UNSAVED.store(unsaved, Ordering::Release);
}

/// Every key goes through here while the menu or a warning is open, so none reaches the board.
pub fn press(c: &mut Canvas, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if !c.file.asks() && cog_menu::press(c, ev, tx) {
        return true;
    }
    if ev.key == Key::Escape {
        if c.file.asks() {
            cancel(c, tx);
        } else {
            c.file.menu = false;
            prompts::back_to_button(tx);
        }
        return true;
    }
    let works = matches!(
        ev.key,
        Key::Tab | Key::Enter | Key::Up | Key::Down | Key::Left | Key::Right | Key::Home | Key::End
    ) || ev.key == Key::Text(" ".into());
    // The system's own, such as Alt+F4, are not for the board either.
    !works && !ev.mods.alt
}

/// A file's name without its type.
pub fn name(path: &Path) -> String {
    let name = path.file_stem().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests;
