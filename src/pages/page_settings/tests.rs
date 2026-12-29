//! Checks the page panel: live edits, presets, typed sizes, colors and popups.

use super::size_fields::Field;
use super::*;
use crate::pages::paper::{FORMATS, Model};
use rune::{Env, Mods, Runtime};

fn app() -> Runtime<Canvas> {
    let mut app = Runtime::new(
        Canvas::default(),
        crate::canvas::window_view::view,
        (1200.0, 1000.0),
        Env::new(true, 1.0),
    );
    app.poll = Some(crate::canvas::frame_loop::poll);
    app.hooks.on_key_capture = Some(crate::commands::shortcuts::press);
    app.frame(0.0);
    app
}

fn opened() -> Runtime<Canvas> {
    let mut app = app();
    click(&mut app, "page-settings-closed");
    app
}

fn settle(app: &mut Runtime<Canvas>) {
    for _ in 0..30 {
        app.frame(0.05);
    }
}

fn rect(app: &Runtime<Canvas>, key: &str) -> Option<[f32; 4]> {
    app.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key) && !e.exiting)
        .map(|e| e.rect)
}

fn centre(app: &Runtime<Canvas>, key: &str) -> [f32; 2] {
    let [x, y, w, h] = rect(app, key).unwrap_or_else(|| panic!("missing {key}"));
    [x + w / 2.0, y + h / 2.0]
}

fn click(app: &mut Runtime<Canvas>, key: &str) {
    let [x, y] = centre(app, key);
    app.pointer_down(x, y);
    app.pointer_up(x, y);
    settle(app);
}

fn drag(app: &mut Runtime<Canvas>, key: &str, dx: f32, dy: f32) {
    let [x, y] = centre(app, key);
    app.pointer_down(x, y);
    for part in [0.3, 0.6, 1.0] {
        app.pointer_move(x + dx * part, y + dy * part);
        app.frame(0.02);
    }
    app.pointer_up(x + dx, y + dy);
    settle(app);
}

fn press(app: &mut Runtime<Canvas>, key: Key, mods: Mods) {
    app.key(KeyEvent { key, mods });
    settle(app);
}

/// Types `value` over whatever the focused field holds, and submits it.
fn fill(app: &mut Runtime<Canvas>, value: &str) {
    press(app, Key::Command('a'), Mods::CMD);
    for c in value.chars() {
        press(app, Key::Text(c.to_string()), Mods::NONE);
    }
    press(app, Key::Enter, Mods::NONE);
}

fn type_into(app: &mut Runtime<Canvas>, field: &str, value: &str) {
    click(app, field);
    fill(app, value);
}

fn draft(app: &Runtime<Canvas>, field: Field) -> String {
    app.state.settings.as_ref().unwrap().drafts[field as usize]
        .text
        .to_owned()
}

#[test]
fn settings_replace_the_controls_and_closing_brings_them_back() {
    let mut app = app();
    assert!(rect(&app, "toolbar").is_some());
    click(&mut app, "page-settings-closed");
    assert!(rect(&app, "settings").is_some());
    assert!(rect(&app, "toolbar").is_none() && rect(&app, "pages").is_none());
    press(&mut app, Key::Escape, Mods::NONE);
    assert!(rect(&app, "settings").is_none());
    assert!(rect(&app, "toolbar").is_some() && rect(&app, "pages").is_some());
}

#[test]
fn a_page_gets_a_sheet_beside_the_panel_and_menus_shape_it() {
    let mut app = opened();
    assert!(rect(&app, "field-width").is_none());
    click(&mut app, "canvas-page");
    let [x, y, w, h] = rect(&app, "sheet").expect("sheet");
    assert!(x > WIDTH && y >= 0.0 && x + w <= 1200.0 && y + h <= 1000.0);
    assert!((w / h - 210.0 / 297.0).abs() < 0.01);

    click(&mut app, "format");
    click(&mut app, "format-a5");
    assert!(rect(&app, "popup-format").is_none(), "picking closes it");
    click(&mut app, "dpi");
    click(&mut app, "dpi-300");
    let a5 = FORMATS[3].pixels(300);
    let size = app.state.paper().size;
    assert!((0..2).all(|i| (size[i] - a5[i]).abs() < 1e-6), "{size:?}");
    click(&mut app, "turn-page");
    assert!(app.state.paper().landscape() && app.state.paper().format() == Some(3));
    for _ in 0..4 {
        app.update(|c, _| c.undo());
    }
    assert!(app.state.paper().same(&Paper::default()));
}

#[test]
fn lengths_are_typed_in_any_unit_stepped_and_scrubbed() {
    let mut app = opened();
    click(&mut app, "canvas-page");
    assert_eq!(draft(&app, Field::Width), "210");
    type_into(&mut app, "field-width", "10cm");
    assert_eq!(draft(&app, Field::Width), "100");
    click(&mut app, "unit-in");
    assert_eq!(draft(&app, Field::Width), "3.94");
    assert!(
        (app.state.paper().size[0] - 377.95).abs() < 0.01,
        "shown, not rounded"
    );
    type_into(&mut app, "field-width", "8.5");
    assert_eq!(app.state.paper().size[0], 816.0);
    type_into(&mut app, "field-width", "nope");
    assert_eq!(draft(&app, Field::Width), "8.5");

    click(&mut app, "unit-px");
    click(&mut app, "field-width");
    press(&mut app, Key::Up, Mods::NONE);
    press(&mut app, Key::Up, Mods::SHIFT);
    assert_eq!(app.state.paper().size[0], 827.0);
    press(&mut app, Key::Enter, Mods::NONE);
    app.update(|c, _| c.undo());
    assert_eq!(
        app.state.paper().size[0],
        816.0,
        "a run of steps is one edit"
    );

    drag(&mut app, "field-width-scrub", -32.0, 0.0);
    assert_eq!(app.state.paper().size[0], 800.0);
    app.update(|c, _| c.undo());
    assert_eq!(app.state.paper().size[0], 816.0);
}

#[test]
fn linked_measures_move_together_until_unlinked() {
    let mut app = opened();
    type_into(&mut app, "field-cell-width", "10");
    let [a, b] = app.state.paper().cell;
    assert_eq!(a, b);
    click(&mut app, "link-cell");
    type_into(&mut app, "field-cell-height", "5");
    assert_eq!(app.state.paper().cell, [a, b / 2.0]);
    // A model with other measures starts from its own usual ones.
    click(&mut app, "model-music");
    assert_eq!(app.state.paper().cell, Model::Music.usual(96));
    assert!(rect(&app, "link-cell").is_none());
    click(&mut app, "model-blank");
    assert!(rect(&app, "weight").is_none() && rect(&app, "color-model").is_none());
}

#[test]
fn the_picker_shows_colours_live_as_one_edit() {
    let mut app = opened();
    click(&mut app, "color-paper");
    assert_eq!(draft(&app, Field::Hex), "#535353");
    drag(&mut app, "color-plane", 50.0, -30.0);
    assert!(app.state.paper().color.is_some());
    app.update(|c, _| c.undo());
    assert_eq!(app.state.paper().color, Paper::default().color);

    type_into(&mut app, "field-hex", "#f80");
    assert_eq!(app.state.paper().color, Some(0xff8800));
    type_into(&mut app, "field-hex", "zzz");
    assert_eq!(draft(&app, Field::Hex), "#FF8800");
    click(&mut app, "color-auto");
    assert_eq!(app.state.paper().color, None);
    press(&mut app, Key::Escape, Mods::NONE);
    assert!(rect(&app, "popup-color-paper").is_none());
    assert!(
        rect(&app, "settings").is_some(),
        "Escape closes one thing at a time"
    );
}

#[test]
fn presets_are_applied_saved_renamed_and_deleted() {
    let mut app = opened();
    click(&mut app, "presets");
    click(&mut app, "starter-chemistry");
    assert_eq!(app.state.paper().model, Model::Hexagons);

    click(&mut app, "weight");
    assert!(app.state.presets.named(app.state.paper()).is_none());
    click(&mut app, "preset-add");
    // Letters belong to the name, not to shortcuts.
    fill(&mut app, "hp");
    assert_eq!(app.state.presets.saved()[0].name, "hp");
    assert_eq!(app.state.tool(), crate::canvas::Tool::Pencil);
    assert!(rect(&app, "preset-name").is_none());

    click(&mut app, "presets");
    click(&mut app, "preset-rename-0");
    fill(&mut app, "Organic");
    assert_eq!(app.state.presets.saved()[0].name, "Organic");
    click(&mut app, "preset-delete-0");
    assert!(app.state.presets.saved().is_empty());
    click(&mut app, "preset-undo");
    assert_eq!(app.state.presets.saved()[0].name, "Organic");
}

#[test]
fn save_to_all_reaches_the_other_pages_and_says_so() {
    let mut app = opened();
    click(&mut app, "model-lines");
    app.update(|c, _| c.add_page());
    settle(&mut app);
    assert_eq!(
        app.state.paper().model,
        Model::Grid,
        "each page has its own"
    );
    click(&mut app, "model-pentagons");
    click(&mut app, "save-to-all");
    assert!(
        app.state
            .pages()
            .iter()
            .all(|p| p.paper.model == Model::Pentagons)
    );
    let done = app.state.can_undo();
    click(&mut app, "save-to-all");
    assert!(done && app.state.saved_to_all());
    click(&mut app, "settings-reset");
    assert_eq!(app.state.paper().model, Model::Grid);
    assert!(!app.state.saved_to_all());
}

#[test]
fn typing_in_a_field_never_runs_a_shortcut() {
    let mut app = opened();
    click(&mut app, "field-cell-width");
    press(&mut app, Key::Text("h".into()), Mods::NONE);
    assert_eq!(app.state.tool(), crate::canvas::Tool::Pencil);
    app.key(KeyEvent {
        key: Key::Up,
        mods: Mods::NONE,
    });
    settle(&mut app);
    assert_eq!(
        app.presented_focus_key(),
        Some("field-cell-width"),
        "stepping keeps the field"
    );
    // Escape drops the typing and leaves the panel open.
    press(&mut app, Key::Escape, Mods::NONE);
    assert!(app.state.settings.is_some());
    assert_eq!(*app.state.paper(), Paper::default());
}

#[test]
fn a_framed_sheet_stays_framed_as_the_panel_comes_and_goes() {
    let mut app = opened();
    click(&mut app, "canvas-page");
    let middle = |app: &Runtime<Canvas>| centre(app, "sheet")[0];
    assert!((middle(&app) - (WIDTH + 1200.0) / 2.0).abs() < 1.0);
    click(&mut app, "settings-done");
    assert!((middle(&app) - 600.0).abs() < 1.0);
    click(&mut app, "page-settings-closed");
    assert!((middle(&app) - (WIDTH + 1200.0) / 2.0).abs() < 1.0);
    // A view the user chose is left alone.
    app.update(|c, _| c.zoom_in((1200.0, 1000.0)));
    settle(&mut app);
    let before = rect(&app, "sheet");
    click(&mut app, "settings-done");
    assert_eq!(rect(&app, "sheet"), before);
}

#[test]
fn the_panel_fits_small_windows() {
    for size in [(400.0, 500.0), (260.0, 320.0)] {
        let mut app = opened();
        app.set_viewport(size, 1.0);
        settle(&mut app);
        for key in ["settings", "settings-done", "presets", "save-to-all"] {
            let [x, y, w, h] = rect(&app, key).unwrap();
            assert!(x >= 0.0 && x + w <= size.0, "{key} {:?}", [x, w]);
            assert!(y >= 0.0 && y + h <= size.1 + 0.5, "{key} {:?}", [y, h]);
        }
    }
}

#[test]
fn the_panel_scrolls_under_the_wheel() {
    let mut app = opened();
    app.set_viewport((800.0, 420.0), 1.0);
    for _ in 0..40 {
        app.frame(0.03);
    }
    let top = |app: &Runtime<Canvas>| app.presented("presets").map(|(rect, _)| rect[1]);
    let before = top(&app).unwrap();
    app.pointer_move(120.0, 250.0);
    app.wheel_event(rune::WheelEvent::new(0.0, -120.0).at(120.0, 250.0));
    for _ in 0..20 {
        app.frame(0.03);
    }
    assert!(top(&app).is_none_or(|now| now < before - 20.0));
    assert_eq!(app.state.zoom(), 1.0);
}

#[test]
fn a_folded_category_stays_folded_when_the_panel_reopens() {
    let mut app = opened();
    click(&mut app, "fold-settings-canvas");
    assert!(rect(&app, "canvas-infinite").is_none());
    click(&mut app, "settings-done");
    click(&mut app, "page-settings-closed");
    assert!(rect(&app, "canvas-infinite").is_none());
    click(&mut app, "fold-settings-canvas");
    assert!(rect(&app, "canvas-infinite").is_some());
}
