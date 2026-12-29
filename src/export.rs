//! Exporting: the window with everything there is to choose, the pages as they will come out beside
//! it, and the files being written behind it.

pub mod choices;
mod menus;
mod option_cards;
pub mod output_sheets;
pub mod preview_images;
pub mod preview_pane;
pub mod print;
pub mod window;
mod write_files;

pub use window::{popup, view};
pub use write_files::tame;

use crate::app::features::owners::Owned;
use crate::canvas::{Canvas, WAKE};
use crate::file;
use crate::formats::pdf::Watch;
use crate::interface::theme::area::{Area, EXPORT};
use crate::pages::paper::Unit;
use crate::tools::image::cropped;
use choices::{
    Choices, Files, Format, MARGIN, PIXEL, Preset, SIDE, Which, last, pages, remember, spell,
};
use preview_images::Preview;
use rune::{FileDialogOptions, Key, KeyEvent, Mods, TextEdit, Tx};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Duration;
use write_files::{Done, Failed, Place};

/// The button that writes the files.
const GO: &str = "export-go";
const CLOSE: &str = "export-close";

/// Everything that is typed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    Range,
    Width,
    Height,
    Left,
    Top,
    Right,
    Bottom,
    Title,
    Author,
    Subject,
    Keywords,
}

impl Field {
    const ALL: [Self; 11] = [
        Self::Range,
        Self::Width,
        Self::Height,
        Self::Left,
        Self::Top,
        Self::Right,
        Self::Bottom,
        Self::Title,
        Self::Author,
        Self::Subject,
        Self::Keywords,
    ];

    fn key(self) -> &'static str {
        [
            "export-range",
            "export-width",
            "export-height",
            "export-margin-left",
            "export-margin-top",
            "export-margin-right",
            "export-margin-bottom",
            "export-title",
            "export-author",
            "export-subject",
            "export-keywords",
        ][self as usize]
    }

    fn name(self) -> &'static str {
        [
            tr!("export.pages"),
            tr!("export.width"),
            tr!("export.height"),
            tr!("settings.left"),
            tr!("settings.top"),
            tr!("settings.right"),
            tr!("settings.bottom"),
            tr!("export.title"),
            tr!("export.author"),
            tr!("export.subject"),
            tr!("export.keywords"),
        ][self as usize]
    }

    /// Its length in the choices, in points, if it is one.
    fn length(self, choices: &mut Choices) -> Option<&mut f64> {
        Some(match self {
            Self::Width => &mut choices.custom[0],
            Self::Height => &mut choices.custom[1],
            Self::Left => &mut choices.margins[0],
            Self::Top => &mut choices.margins[1],
            Self::Right => &mut choices.margins[2],
            Self::Bottom => &mut choices.margins[3],
            _ => return None,
        })
    }

    fn words(self, choices: &mut Choices) -> Option<&mut String> {
        Some(match self {
            Self::Range => &mut choices.range,
            Self::Title => &mut choices.title,
            Self::Author => &mut choices.author,
            Self::Subject => &mut choices.subject,
            Self::Keywords => &mut choices.keywords,
            _ => return None,
        })
    }

    /// What it says when nobody types in it.
    fn shown(self, choices: &Choices, unit: Unit) -> String {
        let mut choices = choices.clone();
        if let Some(length) = self.length(&mut choices) {
            return unit.show(*length / PIXEL, 96);
        }
        self.words(&mut choices).cloned().unwrap_or_default()
    }

    /// Takes a length, for all margins at once if they are `linked`.
    fn put(self, choices: &mut Choices, points: f64, linked: bool) {
        if matches!(self, Self::Width | Self::Height) {
            if let Some(length) = self.length(choices) {
                *length = choices::within(points, &SIDE);
            }
            return;
        }
        let points = choices::within(points, &MARGIN);
        if linked {
            choices.margins = [points; 4];
        } else if let Some(length) = self.length(choices) {
            *length = points;
        }
    }

    /// Takes what is typed, or refuses it.
    fn take(self, choices: &mut Choices, typed: &str, unit: Unit, linked: bool) -> bool {
        if let Some(words) = self.words(choices) {
            *words = typed.chars().take(500).collect();
            return true;
        }
        match unit.read(typed, 96) {
            Some(px) if px.is_finite() => {
                self.put(choices, px * PIXEL, linked);
                true
            }
            _ => false,
        }
    }
}

/// A list that hangs from its control.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Menu {
    Presets,
    Sheet,
}

/// A preset being given a name: a new one, or one of the user's.
struct Naming {
    index: Option<usize>,
    edit: TextEdit,
    refused: bool,
}

/// Files being written on another thread.
struct Job {
    watch: Arc<Watch>,
    done: Receiver<Result<Done, Failed>>,
    place: Place,
    /// How much was done when that was last shown.
    share: f64,
}

/// How the pages are looked at.
struct Look {
    /// All of them at once, or one that is large.
    grid: bool,
    /// Which sheet that is.
    at: usize,
    /// Which way the last one lay: 1 forward, -1 back.
    dir: f32,
    /// Points of the window in a point of paper, or whatever fits.
    zoom: Option<f64>,
    pan: [f64; 2],
    held: [f64; 2],
    /// What the wheel has turned since the last page.
    wheel: f32,
    /// Room for the sheet, as last drawn.
    room: std::cell::Cell<[f32; 2]>,
}

/// The open window.
pub struct Dialog {
    choices: Choices,
    preview: Preview,
    /// Whether the pages have been behind the choices for long enough to say so.
    late: bool,
    /// Which pages go along.
    picked: Vec<bool>,
    /// The board's stamp when its pages were last looked at.
    stamp: (u64, u64, usize),
    drafts: [TextEdit; Field::ALL.len()],
    typing: Option<Field>,
    /// Whether all margins are the same.
    linked: bool,
    menu: Option<Menu>,
    naming: Option<Naming>,
    /// The preset just deleted, while it can come back.
    removed: Option<(usize, Preset)>,
    /// The choices when a slider was taken hold of.
    held: Option<Choices>,
    look: Look,
    /// Whether a narrow window shows the settings or the pages.
    settings: bool,
    job: Option<Job>,
    /// What became of the last export, if there is no file.
    said: &'static str,
}

fn stamp(c: &Canvas) -> (u64, u64, usize) {
    let (edits, tries) = c.stamp();
    (edits, tries, c.pages().len())
}

pub fn open(c: &mut Canvas, tx: &mut Tx) {
    if crate::together::withholds(c) {
        return;
    }
    file::take_typed(c);
    c.finish_work();
    c.settle_paper();
    c.put_down();
    c.overview = false;
    if cropped(c).is_some() {
        c.cropping = None;
    }
    // What was chosen for this very board, or else the last time.
    let mut choices = (c.file.export.clone()).unwrap_or_else(|| last(c.presets.prefs()));
    if !choices.format.allowed() {
        choices.format = Choices::default().format;
    }
    let active = c.active_page_id();
    let at = c.pages().iter().position(|p| p.id == active).unwrap_or(0);
    let margins = choices.margins;
    let mut dialog = Dialog {
        choices,
        preview: Preview::new(output_sheets::sources(c)),
        late: false,
        picked: Vec::new(),
        stamp: stamp(c),
        drafts: Default::default(),
        typing: None,
        linked: margins.iter().all(|m| *m == margins[0]),
        menu: None,
        naming: None,
        removed: None,
        held: None,
        look: Look {
            grid: false,
            at,
            dir: 1.0,
            zoom: None,
            pan: [0.0; 2],
            held: [0.0; 2],
            wheel: 0.0,
            room: Default::default(),
        },
        settings: true,
        job: None,
        said: "",
    };
    sync(&mut dialog, at, c.pages().len(), c.presets.unit());
    c.export_shell.leaving = None;
    c.export = Some(dialog);
    tx.focus_when_shown(GO, tx.focus_visible());
}

/// The colours of the window.
fn area() -> Area {
    Area::new(crate::app_settings::colors(EXPORT))
}

/// The window while it is open or folds back.
fn shown(c: &Canvas) -> Option<&Dialog> {
    c.export.as_ref().or(c.export_shell.leaving.as_ref())
}

/// Puts the window away and keeps what was chosen.
pub fn close(c: &mut Canvas, tx: &mut Tx) {
    if c.export.is_none() {
        return;
    }
    stop(c);
    if let Some(dialog) = c.export.take() {
        remember(c.presets.prefs_mut(), &dialog.choices);
        c.file.export = Some(dialog.choices.clone());
        c.export_shell.leaving = Some(Dialog {
            menu: None,
            naming: None,
            typing: None,
            ..dialog
        });
    }
    c.dock.typing = None;
    file::prompts::back_to_button(tx);
}

fn tell(c: &mut Canvas, change: impl FnOnce(&mut Dialog)) {
    if let Some(dialog) = &mut c.export {
        dialog.said = "";
        change(dialog);
    }
}

fn choose(c: &mut Canvas, change: impl FnOnce(&mut Choices)) {
    tell(c, |dialog| change(&mut dialog.choices));
}

/// Fits what is typed, what is chosen and which pages are picked to each other.
fn sync(dialog: &mut Dialog, active: usize, count: usize, unit: Unit) {
    for field in Field::ALL {
        let i = field as usize;
        if dialog.typing == Some(field) {
            let typed = dialog.drafts[i].text.clone();
            field.take(&mut dialog.choices, &typed, unit, dialog.linked);
        } else {
            let shown = field.shown(&dialog.choices, unit);
            if dialog.drafts[i].text.as_str() != shown {
                dialog.drafts[i] = TextEdit::new(shown);
            }
        }
    }
    let picked = match dialog.choices.which {
        Which::All => vec![true; count],
        Which::Current => (0..count).map(|i| i == active).collect(),
        Which::Range => match pages(&dialog.choices.range, count) {
            Some(picked) => picked,
            // Nothing at all is a choice too. Anything else that makes no sense changes nothing.
            None if dialog.choices.range.trim().is_empty() => vec![false; count],
            None => dialog.picked.clone(),
        },
    };
    dialog.picked = picked;
    dialog.picked.resize(count, false);
}

/// Takes a page along or leaves it out.
fn pick(c: &mut Canvas, page: usize) {
    tell(c, |dialog| {
        if let Some(on) = dialog.picked.get_mut(page) {
            *on = !*on;
        }
        let all = dialog.picked.iter().all(|on| *on);
        dialog.choices.which = if all { Which::All } else { Which::Range };
        dialog.choices.range = spell(&dialog.picked);
        dialog.typing = None;
    });
}

/// Runs each frame: hears from the preview and from the files being written.
pub fn poll(c: &mut Canvas, tx: &mut Tx) -> bool {
    if c.export.is_none() {
        return false;
    }
    let now = stamp(c);
    if c.export.as_ref().is_some_and(|dialog| dialog.stamp != now) {
        let sources = output_sheets::sources(c);
        tell(c, |dialog| {
            dialog.stamp = now;
            dialog.preview.renew(sources);
        });
    }
    let (count, unit) = (c.pages().len(), c.presets.unit());
    let active = c.active_page_id();
    let active = c.pages().iter().position(|p| p.id == active).unwrap_or(0);
    let Some(dialog) = &mut c.export else {
        return false;
    };
    sync(dialog, active, count, unit);
    // The page that is looked at stays the same one while others get more sheets or fewer. At first
    // there are none, and it is the open one.
    let spot = dialog.sheet().map_or((dialog.look.at, 0), |info| info.spot);
    let mut news = dialog.preview.poll(&dialog.choices, &dialog.picked);
    let sheets = &dialog.preview.sheets;
    if !sheets.is_empty() {
        let find = |spot| sheets.iter().position(|info| info.spot == spot);
        let at = find(spot).or_else(|| find((spot.0, 0)));
        dialog.look.at = at.unwrap_or(dialog.look.at.min(sheets.len() - 1));
    }
    let late = dialog.preview.late();
    // The thread wakes the window with whatever it has done, but not when it takes long.
    if dialog.preview.busy() && !late {
        tx.wake_after(preview_images::LATE);
    }
    news |= std::mem::replace(&mut dialog.late, late) != late;
    if let Some(job) = &mut dialog.job {
        tx.wake_after(Duration::from_millis(100));
        let how = match job.done.try_recv() {
            Err(TryRecvError::Empty) => {
                let share = job.watch.share();
                return news | (std::mem::replace(&mut job.share, share) != share);
            }
            Ok(how) => how,
            Err(TryRecvError::Disconnected) => Err(Failed::Because(
                tr!("export.writing_the_file_broke_off").into(),
            )),
        };
        let place = job.place.clone();
        dialog.job = None;
        written(c, &place, how, tx);
        return true;
    }
    news
}

fn written(c: &mut Canvas, place: &Place, how: Result<Done, Failed>, tx: &mut Tx) {
    let name = |path: &Path| {
        let name = path.file_name().unwrap_or(path.as_os_str());
        name.to_string_lossy().into_owned()
    };
    match how {
        Ok(done) => {
            close(c, tx);
            let what = match place {
                Place::File(path) => format!("“{}”", name(path)),
                Place::Folder(folder) => {
                    tr!(
                        "export.count_files_to_folder",
                        count = done.files.len(),
                        folder = name(folder)
                    )
                }
            };
            c.say(tr!("export.exported_what", what = what));
            let lines = done.notes.lines();
            if !lines.is_empty() {
                file::exported(c, what, lines, tx);
            }
        }
        Err(Failed::Stopped) => {
            tell(c, |dialog| {
                dialog.said = tr!("export.cancelled_no_file_was_written")
            });
            tx.focus_when_shown(GO, tx.focus_visible());
        }
        Err(Failed::Because(why)) => file::not_exported(c, why, tx),
    }
}

/// Stops writing files, if any are being written, and waits until nothing is left of them.
pub fn stop(c: &mut Canvas) {
    if let Some(job) = c.export.as_mut().and_then(|dialog| dialog.job.take()) {
        job.watch.stop.store(true, Ordering::Relaxed);
        let _ = job.done.recv_timeout(Duration::from_secs(3));
    }
}

impl Dialog {
    /// How many pages go along.
    fn count(&self) -> usize {
        self.picked.iter().filter(|on| **on).count()
    }

    /// Whether every page gets a file of its own.
    fn apart(&self) -> bool {
        let each = self.choices.files == Files::Each || self.choices.format.is_picture();
        each && self.count() > 1
    }

    /// Whether the file is the board itself, all of it, which autosave then goes on in.
    fn whole_board(&self) -> bool {
        self.choices.format == Format::Mugen
            && !self.apart()
            && self.choices.kinds == [true; 7]
            && self.picked.iter().all(|on| *on)
    }

    fn range_is_wrong(&self) -> bool {
        self.choices.which == Which::Range
            && !self.choices.range.trim().is_empty()
            && pages(&self.choices.range, self.picked.len()).is_none()
    }

    fn ready(&self) -> bool {
        self.count() > 0 && !self.range_is_wrong() && self.job.is_none()
    }

    /// Goes to another sheet, `by` so many further.
    fn flip(&mut self, by: isize) {
        let last = self.preview.sheets.len().max(1) - 1;
        self.go(self.look.at.saturating_add_signed(by).min(last));
    }

    fn go(&mut self, at: usize) {
        if at != self.look.at {
            self.look.dir = if at > self.look.at { 1.0 } else { -1.0 };
            self.look.at = at;
            self.look.pan = [0.0; 2];
        }
        self.look.wheel = 0.0;
    }
}

/// Asks where to, and sets off.
fn go(c: &mut Canvas, tx: &mut Tx) {
    if crate::together::withholds(c) {
        return;
    }
    remember_now(c);
    let Some(dialog) = c.export.as_ref().filter(|dialog| dialog.ready()) else {
        return;
    };
    if dialog.whole_board() {
        file::save_elsewhere(c, file::Why::Asked, tx);
        return;
    }
    let folder = c.file.path().and_then(Path::parent).map(Path::to_owned);
    if dialog.apart() {
        let options = FileDialogOptions {
            title: tr!("export.folder_for_count_files", count = dialog.count()),
            directory: folder,
            ..Default::default()
        };
        tx.open_folder(options, |c: &mut Canvas, answer, tx| match answer {
            Ok(Some(folder)) => start(c, Place::Folder(folder)),
            Ok(None) => {}
            Err(_) => {
                file::not_exported(c, tr!("export.the_file_window_could_not_open").into(), tx)
            }
        });
        return;
    }
    let one = dialog
        .picked
        .iter()
        .position(|on| *on)
        .filter(|_| dialog.count() == 1);
    let board = c.file.path().and_then(Path::file_stem);
    let name = match (one, board) {
        (Some(i), _) if c.pages().len() > 1 => write_files::tame(&c.pages()[i].name),
        (_, Some(name)) => name.to_string_lossy().into_owned(),
        _ => tr!("settings.board").into(),
    };
    let ending = dialog.choices.format.ending();
    let place = folder.unwrap_or_default().join(format!("{name}.{ending}"));
    ask_where(&place, dialog.choices.format, tx);
}

fn ask_where(place: &Path, format: Format, tx: &mut Tx) {
    let folder = place.parent().filter(|f| !f.as_os_str().is_empty());
    let name = Format::NAMES[format as usize];
    let options = FileDialogOptions {
        title: tr!("export.export_as_name", name = name),
        directory: folder.map(Path::to_owned),
        file_name: place.file_name().map(|n| n.to_string_lossy().into_owned()),
        ..Default::default()
    }
    .filter(name, &[format.ending()]);
    tx.save_file(options, move |c: &mut Canvas, answer, tx| match answer {
        Ok(Some(path)) => {
            let named = file::with_type(&path, format.ending());
            if named != path && named.exists() {
                // The window asked about replacing another name than this one.
                ask_where(&named, format, tx);
            } else {
                start(c, Place::File(named));
            }
        }
        Ok(None) => {}
        Err(_) => file::not_exported(c, tr!("export.the_file_window_could_not_open").into(), tx),
    });
}

fn remember_now(c: &mut Canvas) {
    if let Some(dialog) = &c.export {
        let choices = dialog.choices.clone();
        remember(c.presets.prefs_mut(), &choices);
    }
}

fn start(c: &mut Canvas, place: Place) {
    if crate::together::withholds(c) {
        return;
    }
    // The board must not lose its own file to something that holds less of it.
    let own = c.file.path().map(Path::to_owned);
    let Some(dialog) = c.export.as_mut().filter(|dialog| dialog.ready()) else {
        return;
    };
    if let (Place::File(path), Some(own)) = (&place, own)
        && same(path, &own)
    {
        dialog.said = tr!("export.that_is_the_file_this_board_is");
        return;
    }
    let sources: Vec<_> = (dialog.preview.sources().iter().zip(&dialog.picked))
        .filter_map(|(source, on)| on.then(|| source.clone()))
        .collect();
    let (tell, done) = channel();
    let watch = Arc::new(Watch::default());
    let (choices, to, seen) = (dialog.choices.clone(), place.clone(), watch.clone());
    // One that cannot start or breaks off drops `tell`, which counts as a failure.
    let _ = std::thread::Builder::new()
        .stack_size(16 << 20)
        .spawn(move || {
            let _ = tell.send(write_files::run(&sources, &choices, &to, &seen));
            if let Some(wake) = WAKE.get() {
                wake();
            }
        });
    dialog.said = "";
    dialog.menu = None;
    dialog.job = Some(Job {
        watch,
        done,
        place,
        share: 0.0,
    });
}

/// Whether two paths are the same file, however they are written.
fn same(a: &Path, b: &Path) -> bool {
    let real = |path: &Path| std::fs::canonicalize(path).unwrap_or_else(|_| PathBuf::from(path));
    real(a) == real(b)
}

/// Lets go of the job, whose thread then takes back what it has written.
fn cancel(c: &mut Canvas) {
    if let Some(job) = c.export.as_ref().and_then(|dialog| dialog.job.as_ref()) {
        job.watch.stop.store(true, Ordering::Relaxed);
    }
}

fn start_naming(c: &mut Canvas, index: Option<usize>, tx: &mut Tx) {
    let name = index.and_then(|i| choices::saved(c.presets.prefs()).get(i).cloned());
    tell(c, |dialog| {
        let mut edit = TextEdit::new(name.map(|p| p.name).unwrap_or_default());
        edit.anchor = 0;
        dialog.removed = None;
        dialog.naming = Some(Naming {
            index,
            edit,
            refused: false,
        });
    });
    tx.focus_when_shown(option_cards::NAME, true);
}

fn stop_naming(c: &mut Canvas, tx: &mut Tx) {
    let in_menu = c.export.as_ref().is_some_and(|d| d.menu.is_some());
    tell(c, |dialog| dialog.naming = None);
    if !in_menu {
        tx.focus_when_shown(option_cards::PRESETS, tx.focus_visible());
    }
}

fn finish_naming(c: &mut Canvas, tx: &mut Tx) {
    let Some(dialog) = &mut c.export else { return };
    let Some(naming) = &mut dialog.naming else {
        return;
    };
    let prefs = c.presets.prefs_mut();
    let done = match naming.index {
        None => choices::save(prefs, &naming.edit.text, &dialog.choices),
        Some(i) => choices::rename(prefs, i, &naming.edit.text),
    };
    if done {
        stop_naming(c, tx);
    } else {
        naming.refused = true;
    }
}

/// Every key goes through here while the window is open, so none reaches the board.
pub fn press(c: &mut Canvas, ev: &KeyEvent, tx: &mut Tx) -> bool {
    // A number being typed hears it first.
    if c.dock.typing.is_some() {
        return false;
    }
    let Some(dialog) = &mut c.export else {
        return false;
    };
    if ev.key == Key::Escape {
        if dialog.naming.is_some() {
            stop_naming(c, tx);
        } else if let Some(menu) = dialog.menu.take() {
            tx.focus(menu.key(), tx.focus_visible());
        } else if dialog.job.is_some() {
            cancel(c);
        } else {
            close(c, tx);
        }
        return true;
    }
    if dialog.typing.is_some() || dialog.naming.is_some() || dialog.menu.is_some() {
        return false;
    }
    if ev.mods.cmd {
        let step = match &ev.key {
            Key::Command('+' | '=') => 1.25,
            Key::Command('-') => 0.8,
            Key::Command('0') => {
                dialog.look.zoom = None;
                dialog.look.pan = [0.0; 2];
                return true;
            }
            _ => return false,
        };
        dialog.magnify(step, [0.0; 2]);
        return true;
    }
    if ev.mods != Mods::NONE {
        return false;
    }
    let last = dialog.preview.sheets.len().max(1) - 1;
    match ev.key {
        Key::PageUp => dialog.flip(-1),
        Key::PageDown => dialog.flip(1),
        // Elsewhere these belong to whatever has the keyboard.
        Key::Left | Key::Up if tx.focused() == Some(preview_pane::SHEET) => dialog.flip(-1),
        Key::Right | Key::Down if tx.focused() == Some(preview_pane::SHEET) => dialog.flip(1),
        Key::Home if tx.focused() == Some(preview_pane::SHEET) => dialog.go(0),
        Key::End if tx.focused() == Some(preview_pane::SHEET) => dialog.go(last),
        _ => return false,
    }
    true
}

impl Menu {
    fn key(self) -> &'static str {
        match self {
            Self::Presets => option_cards::PRESETS,
            Self::Sheet => option_cards::SHEET,
        }
    }
}

#[cfg(test)]
mod tests;
