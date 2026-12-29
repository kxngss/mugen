//! Checks the export: choosing pages, presets, keys, sizes of the window, and that the board is
//! left as it was.

use super::choices::{Scaling, saved};
use super::*;
use crate::canvas::frame_loop::poll as frame;
use crate::canvas::window_view::view;
use crate::commands::shortcuts;
use crate::file::decode;
use crate::formats;
use rune::{Env, FileDialogKind, Runtime};
use std::fs;

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let folder = format!("mugen-export-{}-{name}", std::process::id());
        let folder = std::env::temp_dir().join(folder);
        fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }

    fn at(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    fn files(&self) -> usize {
        fs::read_dir(&self.0).unwrap().count()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A board of three pages with its window open.
fn app(size: (f32, f32)) -> Runtime<Canvas> {
    let mut app = Runtime::new(Canvas::default(), view, size, Env::new(true, 1.0));
    app.poll = Some(frame);
    app.hooks.on_key_capture = Some(shortcuts::press);
    app.frame(0.0);
    app.update(|c, _| {
        for _ in 0..2 {
            c.add_page();
        }
    });
    settle(&mut app);
    app.update(open);
    wait(&mut app);
    app
}

fn settle(app: &mut Runtime<Canvas>) {
    for _ in 0..15 {
        app.frame(0.05);
    }
}

/// Draws frames until the pages have been laid out and nothing is being written.
fn wait(app: &mut Runtime<Canvas>) {
    for _ in 0..4000 {
        app.frame(0.001);
        let open = app.state.export.as_ref();
        if open.is_none_or(|d| d.job.is_none() && d.preview.settled()) {
            return settle(app);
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

fn has(app: &Runtime<Canvas>, key: &str) -> bool {
    rect(app, key).is_some()
}

fn click(app: &mut Runtime<Canvas>, key: &str) {
    let [x, y, w, h] = rect(app, key).unwrap_or_else(|| panic!("missing {key}"));
    app.pointer_down(x + w / 2.0, y + h / 2.0);
    app.pointer_up(x + w / 2.0, y + h / 2.0);
    wait(app);
}

fn dialog(app: &Runtime<Canvas>) -> &Dialog {
    app.state.export.as_ref().expect("the window is open")
}

fn key(app: &mut Runtime<Canvas>, key: Key, mods: Mods) {
    app.key(KeyEvent { key, mods });
    app.frame(0.05);
}

#[test]
fn pages_are_picked_with_a_tick_or_a_range() {
    let mut app = app((1200.0, 1000.0));
    assert_eq!(dialog(&app).preview.sheets.len(), 3);
    // The open page is the one that is shown.
    assert_eq!(dialog(&app).look.at, 2);
    click(&mut app, "export-include-2-0");
    let now = dialog(&app);
    assert_eq!((now.choices.which, now.count()), (Which::Range, 2));
    assert_eq!(now.choices.range, "1, 2");

    click(&mut app, "export-range");
    key(
        &mut app,
        Key::Command('a'),
        Mods {
            cmd: true,
            ..Mods::NONE
        },
    );
    key(&mut app, Key::Text("3, 9".into()), Mods::NONE);
    wait(&mut app);
    assert!(dialog(&app).range_is_wrong() && !dialog(&app).ready());
    key(&mut app, Key::Backspace, Mods::NONE);
    key(&mut app, Key::Text("1".into()), Mods::NONE);
    wait(&mut app);
    assert_eq!(dialog(&app).picked, [true, false, true]);
    assert!(dialog(&app).ready());
    // Leaving the field spells nothing differently.
    click(&mut app, "export-pages-all");
    assert_eq!(dialog(&app).count(), 3);
}

#[test]
fn the_keyboard_flips_zooms_and_closes() {
    let mut app = app((1200.0, 900.0));
    let cmd = Mods {
        cmd: true,
        ..Mods::NONE
    };
    key(&mut app, Key::PageUp, Mods::NONE);
    assert_eq!(dialog(&app).look.at, 1);
    let whole = dialog(&app).scale();
    key(&mut app, Key::Command('+'), cmd);
    assert!(dialog(&app).scale() > whole);
    key(&mut app, Key::Command('0'), cmd);
    assert_eq!(dialog(&app).scale(), whole);
    // Nothing of this reaches the board under it.
    let pages = app.state.pages().len();
    key(&mut app, Key::Delete, Mods::NONE);
    assert_eq!(app.state.pages().len(), pages);

    click(&mut app, option_cards::SHEET);
    assert!(has(&app, "export-sheet-size-popup"));
    key(&mut app, Key::Escape, Mods::NONE);
    settle(&mut app);
    assert!(!has(&app, "export-sheet-size-popup") && app.state.export.is_some());
    key(&mut app, Key::Escape, Mods::NONE);
    settle(&mut app);
    assert!(app.state.export.is_none() && !has(&app, "export"));
}

#[test]
fn choices_come_back_and_only_what_applies_is_there() {
    let mut app = app((1200.0, 1400.0));
    click(&mut app, "export-fill");
    assert!(has(&app, "export-margin-left"));
    click(&mut app, "export-as-tldr");
    assert!(!has(&app, "export-margin-left") && !has(&app, option_cards::SHEET));
    click(&mut app, "export-cancel");
    app.update(open);
    wait(&mut app);
    let now = &dialog(&app).choices;
    assert_eq!((now.format, now.scaling), (Format::Tldraw, Scaling::Fill));
    // Another board starts from what was chosen last.
    let kept = last(app.state.presets.prefs());
    assert_eq!((kept.format, kept.scaling), (Format::Tldraw, Scaling::Fill));
}

#[test]
fn a_picture_has_only_settings_that_do_something() {
    let mut app = app((1200.0, 1400.0));
    assert!(has(&app, "export-files-each"));
    click(&mut app, "export-as-png");
    wait(&mut app);
    assert!(has(&app, "export-dpi"));
    for key in ["export-files-each", "export-margin-left", "export-quality"] {
        assert!(!has(&app, key), "{key}");
    }
    assert!(dialog(&app).count() > 1 && dialog(&app).apart());
}

#[test]
fn a_preset_is_named_used_and_deleted() {
    let mut app = app((1200.0, 1000.0));
    click(&mut app, "export-fill");
    click(&mut app, "export-preset-add");
    key(&mut app, Key::Text("Mine".into()), Mods::NONE);
    key(&mut app, Key::Enter, Mods::NONE);
    wait(&mut app);
    assert_eq!(saved(app.state.presets.prefs())[0].name, "Mine");

    click(&mut app, option_cards::PRESETS);
    click(&mut app, "export-starter-1");
    assert_eq!(dialog(&app).choices.scaling, Scaling::Fit);
    click(&mut app, option_cards::PRESETS);
    click(&mut app, "export-preset-0");
    assert_eq!(dialog(&app).choices.scaling, Scaling::Fill);
    click(&mut app, option_cards::PRESETS);
    click(&mut app, "export-preset-delete-0");
    assert!(saved(app.state.presets.prefs()).is_empty());
    click(&mut app, "export-preset-undo");
    assert_eq!(saved(app.state.presets.prefs()).len(), 1);
}

#[test]
fn exporting_writes_a_file_and_leaves_the_boards_own_alone() {
    let folder = Folder::new("write");
    let mut app = app((1200.0, 900.0));
    let own = folder.at("board.mugen");
    // All of it as a board becomes the file that autosave goes on in.
    click(&mut app, "export-as-mugen");
    click(&mut app, GO);
    app.resolve_file_dialog(Some(own.clone())).unwrap();
    for _ in 0..2000 {
        app.frame(0.001);
        if own.exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    settle(&mut app);
    assert!(app.state.export.is_none());
    assert_eq!(app.state.file.path(), Some(&*own));

    app.update(open);
    wait(&mut app);
    click(&mut app, "export-as-pdf");
    click(&mut app, GO);
    let asked = app.file_dialog().map(|(kind, _)| kind);
    assert_eq!(asked, Some(FileDialogKind::Save));
    app.resolve_file_dialog(Some(folder.at("out"))).unwrap();
    app.frame(0.01);
    wait(&mut app);
    assert!(app.state.export.is_none());
    let bytes = fs::read(folder.at("out.pdf")).unwrap();
    let back = formats::read(formats::Kind::Pdf, &bytes, "out").unwrap();
    assert_eq!(back.sheets.len(), 3);
    assert_eq!(app.state.file.path(), Some(&*own));

    // Part of the board must not take the place of the whole.
    app.update(open);
    wait(&mut app);
    click(&mut app, "export-as-mugen");
    click(&mut app, "export-include-2-0");
    click(&mut app, GO);
    app.resolve_file_dialog(Some(own.clone())).unwrap();
    app.frame(0.01);
    wait(&mut app);
    assert!(!dialog(&app).said.is_empty());
    assert_eq!(decode(&fs::read(&own).unwrap()).unwrap().pages.len(), 3);
    assert_eq!(folder.files(), 2);
}

#[test]
fn it_fits_windows_of_every_size() {
    for size in [
        (1900.0, 1200.0),
        (820.0, 600.0),
        (640.0, 480.0),
        (360.0, 420.0),
    ] {
        let mut app = app(size);
        let check = |app: &Runtime<Canvas>, key: &str| {
            let found = rect(app, key);
            let [x, y, w, h] = found.unwrap_or_else(|| panic!("{key} is missing at {size:?}"));
            let inside = x >= 0.0 && y >= 0.0 && x + w <= size.0 + 0.5 && y + h <= size.1 + 0.5;
            assert!(inside, "{key} at {size:?}: {x} {y} {w} {h}");
        };
        for key in [GO, "export-cancel", CLOSE] {
            check(&app, key);
        }
        if has(&app, "export-show-pages") {
            check(&app, "export-formats");
            click(&mut app, "export-show-pages");
        }
        for key in [
            preview_pane::SHEET,
            "export-look-grid",
            "export-next",
            "export-include-2-0",
        ] {
            check(&app, key);
        }
        click(&mut app, "export-look-grid");
        assert!(has(&app, "export-tick-0-0"));
    }
}
