//! Checks the import picker: browsing, looking into files, files that cannot be read, and keys.

use super::*;
use crate::canvas::frame_loop::poll as frame;
use crate::canvas::window_view::view;
use crate::commands::shortcuts;
use crate::file::encode;
use crate::formats::tests::board;
use crate::formats::{Drawn, Kind, Options, write};
use rune::{Env, Runtime};
use std::fs;
use std::time::Duration;

struct Folder(PathBuf);

impl Folder {
    /// One of each format, one that is broken, one that is something else, and a folder.
    fn new(name: &str) -> Self {
        let folder = format!("mugen-import-{}-{name}", std::process::id());
        let folder = Self(std::env::temp_dir().join(folder));
        fs::create_dir_all(folder.at("Inside")).unwrap();
        for kind in [Kind::Excalidraw, Kind::Tldraw] {
            let options = Options {
                keep: true,
                paper: true,
            };
            let (bytes, _) = write(kind, &board(), options, &Drawn::new()).unwrap();
            fs::write(folder.at(&format!("Plan.{}", kind.ending())), bytes).unwrap();
        }
        let own = encode(&Canvas::default().board()).unwrap();
        fs::write(folder.at("Own.mugen"), own).unwrap();
        fs::write(folder.at("Broken.pdf"), b"%PDF-1.7 and nothing else").unwrap();
        fs::write(folder.at("notes.txt"), b"words").unwrap();
        folder
    }

    fn at(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn app(folder: &Folder, size: (f32, f32)) -> Runtime<Canvas> {
    let mut app = Runtime::new(Canvas::default(), view, size, Env::new(true, 1.0));
    app.poll = Some(frame);
    app.hooks.on_key_capture = Some(shortcuts::press);
    app.frame(0.0);
    let place = Place::Folder(folder.0.clone());
    app.update(|c, tx| {
        let spots = vec![
            Spot {
                name: "Recent".into(),
                icon: window::CLOCK,
                place: Place::Recent,
            },
            Spot {
                name: "Files".into(),
                icon: window::PAPERS,
                place: place.clone(),
            },
        ];
        open_at(c, spots, place, tx);
    });
    until(&mut app, |c| picker(c).sifted.is_some());
    app
}

fn picker(c: &Canvas) -> &Picker {
    c.import.as_ref().expect("the window is open")
}

/// Draws frames until something has happened, and a few more.
fn until(app: &mut Runtime<Canvas>, done: impl Fn(&Canvas) -> bool) {
    for _ in 0..4000 {
        app.frame(0.001);
        if done(&app.state) {
            for _ in 0..15 {
                app.frame(0.05);
            }
            return;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    panic!("it takes too long");
}

fn rect(app: &Runtime<Canvas>, key: &str) -> Option<[f32; 4]> {
    let all = app.elements();
    let found = all
        .iter()
        .find(|e| e.key.as_deref() == Some(key) && !e.exiting);
    found.map(|e| e.rect)
}

fn click(app: &mut Runtime<Canvas>, key: &str) {
    let [x, y, w, h] = rect(app, key).unwrap_or_else(|| panic!("missing {key}"));
    app.pointer_down(x + w / 2.0, y + h / 2.0);
    app.pointer_up(x + w / 2.0, y + h / 2.0);
    app.frame(0.05);
}

fn key(app: &mut Runtime<Canvas>, key: Key) {
    let mods = Mods::NONE;
    app.key(KeyEvent { key, mods });
    app.frame(0.05);
}

fn names(c: &Canvas) -> Vec<&str> {
    let all = picker(c).shown.iter();
    all.map(|entry| entry.name.as_str()).collect()
}

/// Presses the card of a file and waits until it was read.
fn pick(app: &mut Runtime<Canvas>, file: &str) {
    let all = &picker(&app.state).shown;
    let at = all.iter().position(|e| e.path.ends_with(file)).unwrap();
    click(app, &format!("import-entry-{at}"));
    until(app, |c| picker(c).opened.is_some());
}

#[test]
fn a_folder_shows_what_can_be_brought_in() {
    let folder = Folder::new("show");
    let mut app = app(&folder, (1300.0, 900.0));
    click(&mut app, "import-by-name");
    assert_eq!(
        names(&app.state),
        ["Inside", "Broken", "Own", "Plan", "Plan"]
    );
    click(&mut app, "import-only-tldr");
    assert_eq!(names(&app.state), ["Inside", "Plan"]);
    click(&mut app, "import-only-all");
    click(&mut app, SEARCH);
    key(&mut app, Key::Text("own".into()));
    assert_eq!(names(&app.state), ["Own"]);
    // Escape gives up the search first and the window after that.
    key(&mut app, Key::Escape);
    assert_eq!(names(&app.state).len(), 5);
    // One press picks a folder and two open it, and what is in it stays unpicked.
    click(&mut app, "import-entry-0");
    assert_eq!(picker(&app.state).index(), Some(0));
    click(&mut app, "import-entry-0");
    until(&mut app, |c| picker(c).sifted.is_some());
    assert!(picker(&app.state).picked.is_none());
    assert_eq!(picker(&app.state).place, Place::Folder(folder.at("Inside")));
    assert!(names(&app.state).is_empty());
    click(&mut app, "import-place-0");
    until(&mut app, |c| picker(c).sifted.is_some());
    // The newest files of the places, without folders.
    assert_eq!(names(&app.state).len(), 4);
    key(&mut app, Key::Escape);
    assert!(app.state.import.is_none());
}

#[test]
fn a_file_is_looked_at_and_brought_in() {
    let folder = Folder::new("take");
    let mut app = app(&folder, (1300.0, 900.0));
    pick(&mut app, "Plan.tldr");
    until(&mut app, |c| {
        let preview = picker(c).preview.as_ref();
        preview.is_some_and(|p| p.sheets.len() == 2)
    });
    click(&mut app, "import-next");
    assert_eq!(picker(&app.state).at, 1);
    // Looking changes nothing on the board.
    assert_eq!(app.state.pages().len(), 1);
    click(&mut app, window::GO);
    until(&mut app, |c| c.pages().len() == 3);
    assert!(app.state.import.is_none() && app.state.file.path().is_none());
}

#[test]
fn a_broken_file_says_so_and_stays_out() {
    let folder = Folder::new("broken");
    let mut app = app(&folder, (1300.0, 900.0));
    pick(&mut app, "Broken.pdf");
    assert!(picker(&app.state).refused().is_some());
    click(&mut app, window::GO);
    key(&mut app, Key::Enter);
    assert!(app.state.import.is_some() && app.state.pages().len() == 1);
}

#[test]
fn the_keyboard_reaches_everything() {
    let folder = Folder::new("keys");
    let mut app = app(&folder, (1300.0, 900.0));
    click(&mut app, "import-by-name");
    app.update(|_, tx| tx.focus(FILES, true));
    app.frame(0.05);
    key(&mut app, Key::Right);
    assert_eq!(picker(&app.state).index(), Some(0));
    key(&mut app, Key::Enter);
    until(&mut app, |c| picker(c).sifted.is_some());
    assert_eq!(picker(&app.state).place, Place::Folder(folder.at("Inside")));
    key(&mut app, Key::Backspace);
    until(&mut app, |c| picker(c).sifted.is_some());
    assert_eq!(picker(&app.state).place, Place::Folder(folder.0.clone()));
    // Typing searches, and Return in the field goes on to the first that was found.
    key(&mut app, Key::Text("plan".into()));
    assert_eq!(names(&app.state), ["Plan", "Plan"]);
    key(&mut app, Key::Enter);
    key(&mut app, Key::Enter);
    until(&mut app, |c| c.pages().len() == 3);
}

#[test]
fn it_fits_windows_of_every_size() {
    let folder = Folder::new("fits");
    for size in [
        (1900.0, 1200.0),
        (960.0, 640.0),
        (640.0, 480.0),
        (360.0, 420.0),
    ] {
        let app = app(&folder, size);
        for key in [
            window::GO,
            "import-cancel",
            "import-browse",
            "import-close",
            SEARCH,
            FILES,
            "import-only-tldr",
            "import-place-1",
        ] {
            let found = rect(&app, key);
            let [x, y, w, h] = found.unwrap_or_else(|| panic!("{key} is missing at {size:?}"));
            let inside = x >= 0.0 && y >= 0.0 && x + w <= size.0 + 0.5 && y + h <= size.1 + 0.5;
            assert!(inside, "{key} at {size:?}: {x} {y} {w} {h}");
        }
    }
}

#[test]
fn ages_and_sizes_read_like_words() {
    let past =
        |secs| window::ago(std::time::SystemTime::now().checked_sub(Duration::from_secs(secs)));
    assert_eq!(past(5), "Just now");
    assert_eq!(past(60), "1 minute ago");
    assert_eq!(past(3 * 3600), "3 hours ago");
    assert_eq!(past(400 * 86400), "13 months ago");
    assert_eq!(window::weight(900), "900 bytes");
    assert_eq!(window::weight(2_621_440), "2.5 MB");
}

#[test]
fn a_file_that_takes_long_goes_on_loading_after_the_window() {
    let folder = Folder::new("slow");
    let mut app = app(&folder, (1300.0, 900.0));
    pick(&mut app, "Plan.tldr");
    let read = app.state.import.as_mut().and_then(|picker| {
        picker.preview = None;
        picker.opened.take()
    });
    let (tell, done) = channel();
    let progress = std::sync::Arc::<crate::file::progress::Progress>::default();
    progress.tell(Now::new(Doing::Pages, 3, 12));
    let coming = Coming {
        done,
        progress: progress.clone(),
    };
    app.state.import.as_mut().unwrap().reading = Some(coming);
    for _ in 0..20 {
        app.frame(0.05);
    }
    assert!(rect(&app, "import-loading").is_some());
    let told = |app: &Runtime<Canvas>, words: &str| {
        let key = app.state.import.as_ref().map_or_else(
            || format!("progress-add {}", "Plan"),
            |picker| format!("progress-{}", picker.opening()),
        );
        let all = app.elements();
        let bar = all.iter().find(|e| e.key.as_deref() == Some(&key));
        bar.unwrap().label.as_deref() == Some(words)
    };
    assert!(told(&app, "Unpacking page 4 of 12"));
    click(&mut app, window::GO);
    assert!(app.state.import.is_none() && app.state.pages().len() == 1);
    // It is followed on over the board, by the same count.
    progress.tell(Now::new(Doing::Pages, 7, 12));
    for _ in 0..20 {
        app.frame(0.05);
    }
    assert!(told(&app, "Unpacking page 8 of 12"));
    // It is not read a second time.
    tell.send(read.unwrap()).unwrap();
    until(&mut app, |c| c.pages().len() == 3);
}

#[test]
fn a_folder_tells_what_is_in_it() {
    let folder = Folder::new("inside");
    fs::copy(folder.at("Plan.tldr"), folder.at("Inside/Plan.tldr")).unwrap();
    let mut app = app(&folder, (1300.0, 900.0));
    let look = |c: &Canvas| {
        let picker = picker(c);
        let known = picker.shelf.look(&picker.shown[0], 100).flatten();
        known.map(|look| (look.count, look.folders, look.sheets.len()))
    };
    until(&mut app, |c| look(c).is_some());
    assert_eq!(look(&app.state), Some((1, 0, 1)));
}

#[test]
fn an_empty_search_offers_a_way_back() {
    let folder = Folder::new("nothing");
    let mut app = app(&folder, (1300.0, 900.0));
    click(&mut app, SEARCH);
    key(&mut app, Key::Text("zebra".into()));
    assert!(names(&app.state).is_empty());
    click(&mut app, "import-clear");
    app.frame(0.05);
    assert_eq!(names(&app.state).len(), 5);
}

#[test]
fn it_grows_out_of_the_cogwheel_and_folds_back() {
    let folder = Folder::new("folds");
    let size = (1300.0, 900.0);
    let mut app = Runtime::new(Canvas::default(), view, size, Env::new(true, 1.0));
    app.poll = Some(frame);
    app.frame(0.0);
    let place = Place::Folder(folder.0.clone());
    app.update(|c, tx| open_at(c, Vec::new(), place, tx));
    app.frame(1.0 / 60.0);
    let bar = crate::interface::layout::of(&app.state, size).bar;
    assert_eq!(app.presented("import").unwrap().0, bar.cog_rect());
    until(&mut app, |c| picker(c).sifted.is_some());
    for _ in 0..45 {
        app.frame(1.0 / 60.0);
    }
    assert!(app.presented("import").unwrap().0[2] > 800.0);
    app.update(close);
    assert!(app.state.import.is_none(), "the board is free at once");
    app.frame(1.0 / 60.0);
    assert!(app.presented("import").is_some(), "it still folds");
    until(&mut app, |c| c.import_shell.leaving.is_none());
    assert!(app.presented("import").is_none());
}
