//! Bringing a file in: a window with the folders of this computer, what the files in them look
//! like, and the pages of the picked one before anything touches the board.

mod file_thumbnails;
mod folder_scan;
mod window;

pub use window::{ago, said, view, weight};

use crate::canvas::Canvas;
use crate::export::choices::{Choices, Format};
use crate::export::preview_images::Preview;
use crate::file::progress::{Doing, Now};
use crate::file::{self, Coming, Read};
use crate::formats::Refused;
use crate::interface::theme::area::{Area, IMPORT};
use folder_scan::{Entry, Place, Shelf, source};
use rune::prefs::Prefs;
use rune::{Key, KeyEvent, Mods, TextEdit, Tx};
use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{TryRecvError, channel};
use std::time::Duration;

/// The files, which the arrow keys go through.
const FILES: &str = "import-files";
const SEARCH: &str = "import-search";
/// Where the window was left, in the preferences. Nothing stands for the recent files.
const LAST: &str = "import-folder";

/// Somewhere to go with one press.
struct Spot {
    name: String,
    icon: window::Icon,
    place: Place,
}

/// What decides which entries show, and in what order.
#[derive(Clone, Default, PartialEq)]
struct Sieve {
    words: String,
    only: Option<Format>,
    by_name: bool,
}

/// The open window.
pub struct Picker {
    spots: Vec<Spot>,
    place: Place,
    shelf: Shelf,
    /// The entries that show.
    shown: Vec<Entry>,
    /// What they were sifted with, unless they have to be sifted again.
    sifted: Option<Sieve>,
    search: TextEdit,
    /// Whether that has the keyboard.
    searching: bool,
    only: Option<Format>,
    by_name: bool,
    /// What is picked, which stays so while it does not show.
    picked: Option<Entry>,
    /// The picked file while it is being read, and what came of that.
    reading: Option<Coming<Read>>,
    opened: Option<Read>,
    /// How many pages came of it, and what was changed or left out. The board takes the rest.
    brought: Option<(usize, Vec<String>)>,
    /// Whether this place is inside the one before, so it comes from further in.
    deeper: bool,
    /// The pages of the picked file, once it has been read.
    preview: Option<Preview>,
    at: usize,
    dir: f32,
    /// Entries beside each other, as last drawn.
    columns: Cell<usize>,
}

/// The user's folder with this name.
// shortcut: a desktop that was moved elsewhere by hand is not found, ask Windows for its known
// folders if somebody misses theirs.
pub fn known(name: &str) -> Option<PathBuf> {
    let cloud = std::env::var_os("OneDrive").map(PathBuf::from);
    let homes = cloud.into_iter().chain(std::env::home_dir());
    homes.map(|home| home.join(name)).find(|path| path.is_dir())
}

/// The folders where people keep files. Disks with letters come later, see `Shelf::find_disks`.
fn spots(own: Option<&Path>) -> Vec<Spot> {
    let mut all = vec![Spot {
        name: tr!("import.recent").into(),
        icon: window::CLOCK,
        place: Place::Recent,
    }];
    let mut add = |name: &str, icon, path: PathBuf| {
        let place = Place::Folder(path);
        if all.iter().all(|spot| spot.place != place) {
            let name = name.into();
            all.push(Spot { name, icon, place });
        }
    };
    // Tests must not look through anybody's files.
    if cfg!(test) {
        return all;
    }
    for (name, icon) in [
        ("Desktop", window::SCREEN),
        ("Documents", window::PAPERS),
        ("Downloads", window::ARRIVED),
    ] {
        if let Some(path) = known(name) {
            add(crate::interface::i18n::label(name), icon, path);
        }
    }
    if let Some(folder) = own.and_then(Path::parent) {
        add(tr!("import.this_board"), window::BOARD, folder.to_owned());
    }
    if !cfg!(windows) {
        add(tr!("import.computer"), window::DISK, "/".into());
    }
    all
}

pub fn open(c: &mut Canvas, tx: &mut Tx) {
    let last: Option<String> = c.presets.prefs().get(LAST);
    let last = last.filter(|path| !path.is_empty() && !cfg!(test));
    let place = last.map_or(Place::Recent, |path| Place::Folder(path.into()));
    let spots = spots(c.file.path());
    open_at(c, spots, place, tx);
    if cfg!(all(windows, not(test))) {
        tell(c, |picker| picker.shelf.find_disks());
    }
}

fn open_at(c: &mut Canvas, spots: Vec<Spot>, place: Place, tx: &mut Tx) {
    file::take_typed(c);
    c.finish_work();
    c.settle_paper();
    c.put_down();
    c.overview = false;
    let mut picker = Picker {
        spots,
        place: Place::Recent,
        shelf: Shelf::new(),
        shown: Vec::new(),
        sifted: None,
        search: TextEdit::default(),
        searching: false,
        only: None,
        by_name: false,
        picked: None,
        reading: None,
        opened: None,
        brought: None,
        deeper: true,
        preview: None,
        at: 0,
        dir: 1.0,
        columns: Cell::new(1),
    };
    picker.go(place);
    c.import_shell.leaving = None;
    c.import = Some(picker);
    tx.focus_when_shown(FILES, tx.focus_visible());
}

/// The colours of the window.
fn area() -> Area {
    Area::new(crate::app_settings::colors(IMPORT))
}

/// The window while it is open or folds back.
fn shown(c: &Canvas) -> Option<&Picker> {
    c.import.as_ref().or(c.import_shell.leaving.as_ref())
}

pub fn close(c: &mut Canvas, tx: &mut Tx) {
    if let Some(picker) = c.import.take() {
        remember(c.presets.prefs_mut(), &picker.place);
        c.import_shell.leaving = Some(picker);
        file::prompts::back_to_button(tx);
    }
}

fn remember(prefs: &mut Prefs, place: &Place) {
    let path = match place {
        Place::Recent => String::new(),
        Place::Folder(path) => path.to_string_lossy().into_owned(),
    };
    // Only a convenience, so a disk that refuses is no reason to say anything.
    let _ = prefs.set(LAST, &path);
}

fn tell(c: &mut Canvas, change: impl FnOnce(&mut Picker)) {
    if let Some(picker) = &mut c.import {
        change(picker);
    }
}

/// Brings the picked file in, or goes into the picked folder.
fn take(c: &mut Canvas, tx: &mut Tx) {
    let Some(picker) = &mut c.import else { return };
    let Some(entry) = picker.picked.clone() else {
        return;
    };
    if entry.format.is_none() {
        picker.go(Place::Folder(entry.path));
        return;
    }
    // Another board is read again, as it may have been saved since. Pages are not, and what is
    // still being read goes on on its way to the board.
    let done = match (entry.format, picker.opened.take()) {
        (_, Some(Err(why))) => {
            picker.opened = Some(Err(why));
            return;
        }
        (Some(Format::Mugen), _) => None,
        (_, Some(read)) => {
            let (tell, done) = channel();
            let _ = tell.send(read);
            let progress = Default::default();
            Some(Coming { done, progress })
        }
        (_, None) => picker.reading.take(),
    };
    close(c, tx);
    match done {
        Some(done) => file::add(c, entry.name, done),
        None => file::load(c, entry.path, tx),
    }
}

impl Picker {
    fn go(&mut self, place: Place) {
        let folders = (self.spots.iter())
            .filter(|spot| spot.icon != window::DISK)
            .filter_map(|spot| match &spot.place {
                Place::Folder(path) => Some(path.clone()),
                Place::Recent => None,
            })
            .collect();
        self.shelf.go(place.clone(), folders);
        self.deeper = match (&place, &self.place) {
            (Place::Folder(to), Place::Folder(from)) => !from.starts_with(to),
            _ => true,
        };
        self.place = place;
        self.shown.clear();
        self.sifted = None;
        self.search = TextEdit::default();
        self.pick(None);
    }

    /// The folder this one is in.
    fn above(&self) -> Option<PathBuf> {
        match &self.place {
            Place::Folder(path) => path.parent().map(Path::to_owned),
            Place::Recent => None,
        }
    }

    fn pick(&mut self, entry: Option<Entry>) {
        if self.picked == entry {
            return;
        }
        self.preview = None;
        self.opened = None;
        self.brought = None;
        self.at = 0;
        let read = entry.as_ref().filter(|e| e.format.is_some() && !e.away);
        self.reading = read.map(|entry| self.shelf.open(entry));
        self.picked = entry;
    }

    /// Why the picked file cannot be brought in, if that is known.
    fn refused(&self) -> Option<&str> {
        let read = self.opened.as_ref()?;
        read.as_ref().err().map(String::as_str)
    }

    fn sift(&mut self) {
        let sieve = Sieve {
            words: self.search.text.trim().to_lowercase(),
            only: self.only,
            by_name: self.by_name,
        };
        if self.sifted.as_ref() == Some(&sieve) {
            return;
        }
        let Some(Ok(all)) = &self.shelf.list else {
            return;
        };
        let fits = |entry: &&Entry| {
            entry.name.to_lowercase().contains(&sieve.words)
                && (sieve.only.is_none() || entry.format.is_none() || entry.format == sieve.only)
        };
        let mut shown: Vec<Entry> = all.iter().filter(fits).cloned().collect();
        // Folders come first, by name.
        shown.sort_by_cached_key(|entry| {
            let folder = entry.format.is_none();
            let newest = (!folder && !sieve.by_name).then_some(entry.changed);
            (
                !folder,
                std::cmp::Reverse(newest),
                entry.name.to_lowercase(),
            )
        });
        self.shown = shown;
        self.sifted = Some(sieve);
    }

    fn index(&self) -> Option<usize> {
        let picked = self.picked.as_ref()?;
        self.shown
            .iter()
            .position(|entry| entry.path == picked.path)
    }

    fn flip(&mut self, by: isize) {
        let last = self
            .preview
            .as_ref()
            .map_or(0, |p| p.sheets.len().max(1) - 1);
        let to = self.at.saturating_add_signed(by).min(last);
        self.dir = if to >= self.at { 1.0 } else { -1.0 };
        self.at = to;
    }
}

/// Runs each frame: hears from the threads and sifts the entries.
pub fn poll(c: &mut Canvas, tx: &mut Tx) -> bool {
    let Some(picker) = &mut c.import else {
        return false;
    };
    let mut news = picker.shelf.poll();
    for disk in picker.shelf.disks.drain(..) {
        picker.spots.push(Spot {
            name: tr!(
                "import.disk_name",
                name = disk.to_string_lossy().trim_end_matches(":\\")
            ),
            icon: window::DISK,
            place: Place::Folder(disk),
        });
    }
    let before = picker.sifted.clone();
    if news {
        // It may be a new list.
        picker.sifted = None;
    }
    picker.sift();
    news |= picker.sifted != before;
    if let Some(reading) = &picker.reading {
        let read = match reading.done.try_recv() {
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(Refused::Damaged.to_string())),
            Ok(read) => Some(read),
        };
        if let Some(read) = read {
            if let Ok(brought) = &read {
                let sheets = brought.sheets.iter().cloned().enumerate();
                picker.preview = Some(Preview::new(sheets.map(source).collect()));
                picker.brought = Some((brought.sheets.len(), brought.notes.lines()));
            }
            picker.opened = Some(read);
            picker.reading = None;
            news = true;
        }
    }
    if let Some(preview) = &mut picker.preview {
        let all = vec![true; preview.sources().len()];
        news |= preview.poll(&Choices::default(), &all);
    }
    if news {
        // Drawing asks for pictures, which the next frame passes on.
        tx.wake_after(Duration::ZERO);
    }
    news
}

/// What is being found or read, by the names the loader knows it by, and how far it is.
pub fn waits(c: &Canvas) -> Vec<(String, Now)> {
    let Some(picker) = &c.import else {
        return Vec::new();
    };
    let list = (picker.shelf.list.is_none()).then(|| (picker.listing(), Now::default()));
    let read = picker.reading.as_ref().map(|r| r.progress.now());
    let drawing = picker.preview.as_ref().filter(|p| p.busy());
    let drawn = drawing.map(|p| Now::new(Doing::Drawing, p.sheets.len(), p.sources().len()));
    let open = read.or(drawn).map(|now| (picker.opening(), now));
    let look = picker.shelf.busy().map(|e| (looking(e), Now::default()));
    list.into_iter().chain(open).chain(look).collect()
}

fn looking(entry: &Entry) -> String {
    format!("look {}", entry.path.display())
}

impl Picker {
    fn listing(&self) -> String {
        format!("list {:?}", self.place)
    }

    fn opening(&self) -> String {
        let path = self.picked.as_ref().map(|entry| entry.path.display());
        path.map_or_else(String::new, |path| format!("read {path}"))
    }

    /// What the place is called.
    fn called(&self) -> String {
        match &self.place {
            Place::Recent => tr!("import.recent").into(),
            Place::Folder(path) => called(path),
        }
    }
}

/// A folder's name, or its letter if it is a disk.
fn called(folder: &Path) -> String {
    folder.file_name().map_or_else(
        || folder.to_string_lossy().trim_end_matches('\\').to_owned(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// Every key goes through here while the window is open, so none reaches the board.
pub fn press(c: &mut Canvas, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let Some(picker) = &mut c.import else {
        return false;
    };
    let searching = tx.focused() == Some(SEARCH);
    if ev.key == Key::Escape {
        if searching && !picker.search.text.is_empty() {
            picker.search = TextEdit::default();
        } else {
            close(c, tx);
        }
        return true;
    }
    if ev.mods.cmd && ev.key == Key::Command('f') {
        tx.focus(SEARCH, tx.focus_visible());
        return true;
    }
    if searching {
        // From the field straight to what it found.
        if ev.key != Key::Down && ev.key != Key::Enter {
            return false;
        }
        picker.sift();
        let first = picker.shown.first().cloned();
        if picker.index().is_none() {
            picker.pick(first);
        }
        tx.focus(FILES, true);
        return true;
    }
    if ev.key == Key::PageUp || ev.key == Key::PageDown {
        picker.flip(if ev.key == Key::PageUp { -1 } else { 1 });
        return true;
    }
    if tx.focused() != Some(FILES) || ev.mods.cmd || ev.mods.alt {
        return false;
    }
    let across = picker.columns.get().max(1);
    let last = picker.shown.len().saturating_sub(1);
    let now = picker.index();
    let step = |by: isize| match now {
        Some(now) => now.saturating_add_signed(by).min(last),
        None => 0,
    };
    let to = match &ev.key {
        Key::Left => step(-1),
        Key::Right => step(1),
        // In the first and the last row there is nothing further.
        Key::Up if now.is_some_and(|now| now < across) => return true,
        Key::Up => step(-(across as isize)),
        Key::Down => step(across as isize),
        Key::Home => 0,
        Key::End => last,
        Key::Enter => {
            take(c, tx);
            return true;
        }
        Key::Backspace => {
            if let Some(above) = picker.above() {
                picker.go(Place::Folder(above));
            }
            return true;
        }
        // Typing looks for something.
        Key::Text(typed)
            if typed != " "
                && ev.mods
                    == Mods {
                        shift: ev.mods.shift,
                        ..Mods::NONE
                    } =>
        {
            picker.search = TextEdit::new(typed.clone());
            tx.focus(SEARCH, true);
            return true;
        }
        _ => return false,
    };
    if let Some(entry) = picker.shown.get(to).cloned() {
        picker.pick(Some(entry));
        tx.scroll_into_view(window::row_key(to / across));
    }
    true
}

#[cfg(test)]
mod tests;
