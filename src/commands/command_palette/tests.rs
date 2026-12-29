//! Checks the palette: what a search finds, in which order, and moving through it with keys.

use super::*;
use crate::canvas::Tool;
use crate::object::frame::Frame;
use crate::object::shape::{self, ShapeBody};
use crate::object::{Body, Object};
use rune::{Env, Mods, Runtime};
use std::sync::Arc;

const CTRL: Mods = Mods {
    cmd: true,
    ctrl: true,
    ..Mods::NONE
};

fn app() -> Runtime<Canvas> {
    let mut app = Runtime::new(
        Canvas::default(),
        crate::canvas::window_view::view,
        (1200.0, 800.0),
        Env::new(true, 1.0),
    );
    app.poll = Some(crate::canvas::frame_loop::poll);
    app.hooks.on_key_capture = Some(crate::commands::shortcuts::press);
    run(&mut app, 30);
    app
}

fn run(app: &mut Runtime<Canvas>, frames: usize) {
    for _ in 0..frames {
        app.frame(1.0 / 60.0);
    }
}

fn key(app: &mut Runtime<Canvas>, key: Key, mods: Mods) {
    app.key(KeyEvent { key, mods });
    app.frame(1.0 / 60.0);
}

fn focus(app: &mut Runtime<Canvas>) -> Option<String> {
    let mut on = None;
    app.update(|_, tx| on = tx.focused().map(str::to_owned));
    on
}

fn opened() -> Runtime<Canvas> {
    let mut app = app();
    key(&mut app, Key::Command('k'), CTRL);
    app
}

fn say(app: &mut Runtime<Canvas>, words: &str) {
    for letter in words.chars() {
        app.key(KeyEvent {
            key: Key::Text(letter.to_string()),
            mods: Mods::NONE,
        });
        app.frame(1.0 / 60.0);
    }
}

fn names(app: &Runtime<Canvas>) -> Vec<&str> {
    let palette = app.state.palette.as_ref().unwrap();
    palette.rows.iter().map(|(_, e)| &e.name[..]).collect()
}

fn again(app: &mut Runtime<Canvas>, words: &str) {
    app.update(|c, _| c.palette.as_mut().unwrap().edit = TextEdit::new(words.to_owned()));
    app.frame(1.0 / 60.0);
}

#[test]
fn typing_and_enter_run_what_is_meant() {
    let mut app = opened();
    // From the first key on, before the field has shown.
    say(&mut app, "ersaer");
    assert_eq!(names(&app)[0], "Eraser");
    key(&mut app, Key::Enter, Mods::NONE);
    assert!(app.state.palette.is_none());
    assert_eq!(app.state.tool(), Tool::Eraser);
    // Typed and entered within one frame.
    key(&mut app, Key::Command('k'), CTRL);
    run(&mut app, 10);
    for letter in ["h", "a", "n", "d"] {
        app.key(KeyEvent {
            key: Key::Text(letter.into()),
            mods: Mods::NONE,
        });
    }
    app.key(KeyEvent {
        key: Key::Enter,
        mods: Mods::NONE,
    });
    app.frame(1.0 / 60.0);
    assert_eq!(app.state.tool(), Tool::Hand);
}

#[test]
fn everything_there_is_can_be_found() {
    let mut app = opened();
    for command in key_bindings::ALL {
        if matches!(command, Command::LendHand | Command::Palette) {
            continue;
        }
        let name = command.name().split(',').next().unwrap();
        again(&mut app, name);
        let rows = &app.state.palette.as_ref().unwrap().rows;
        let found = |(_, entry): &(_, Entry)| entry.id == format!("palette-{}", command.key());
        assert!(rows.iter().any(found), "{name}");
    }
    for leaf in crate::commands::cog_menu::entries::leaves() {
        if leaf.entry.command != Some(Command::Palette) {
            again(&mut app, leaf.entry.full);
            assert_eq!(names(&app)[0], leaf.entry.full);
        }
    }
    for entry in &app_settings::ENTRIES {
        again(&mut app, &format!("{} {}", entry.name, entry.tab.name()));
        assert!(names(&app).contains(&entry.name), "{}", entry.name);
    }
}

#[test]
fn a_page_is_found_by_its_number_whatever_its_name() {
    let mut app = app();
    app.update(|c, _| {
        for _ in 0..12 {
            c.add_page();
        }
        let id = c.pages()[2].id;
        c.rename_page(id, "Sketches");
    });
    key(&mut app, Key::Command('k'), CTRL);
    for typed in ["3", "page 3", "sketch", "sketchse"] {
        again(&mut app, typed);
        assert_eq!(names(&app)[0], "Sketches", "{typed}");
    }
    key(&mut app, Key::Enter, Mods::NONE);
    assert_eq!(app.state.page().name, "Sketches");
}

#[test]
fn it_offers_what_suits_the_selection_and_what_was_run_lately() {
    let mut app = opened();
    say(&mut app, "zoom in");
    key(&mut app, Key::Enter, Mods::NONE);
    app.update(|c, _| {
        let body = ShapeBody::new(shape::entry("rect"), Default::default());
        let frame = Frame::around([200.0, 100.0, 300.0, 180.0]);
        let object = Arc::new(Object::new(frame, Body::Shape(body)));
        c.selection = vec![object.id];
        c.commit_objects(vec![object]);
    });
    key(&mut app, Key::Command('k'), CTRL);
    let rows = &app.state.palette.as_ref().unwrap().rows;
    let titles: Vec<_> = rows.iter().filter_map(|(title, _)| *title).collect();
    assert_eq!(titles, ["For the selection", "Recent"]);
    assert!(rows.iter().all(|(_, entry)| entry.works));
    assert_eq!(names(&app).last(), Some(&"Zoom in"));
    assert!(names(&app).contains(&"Duplicate"));
}

#[test]
fn what_cannot_run_is_there_but_does_nothing() {
    let mut app = opened();
    say(&mut app, "undo");
    let palette = app.state.palette.as_ref().unwrap();
    assert!(palette.rows[0].1.name == "Undo" && !palette.rows[0].1.works);
    key(&mut app, Key::Enter, Mods::NONE);
    assert!(app.state.palette.is_some());
}

#[test]
fn the_arrows_go_round_and_keep_the_row_in_view() {
    let mut app = opened();
    say(&mut app, "e");
    run(&mut app, 30);
    let count = names(&app).len();
    assert!(count > 12);
    key(&mut app, Key::Up, Mods::NONE);
    run(&mut app, 60);
    let palette = app.state.palette.as_ref().unwrap();
    assert_eq!(palette.at, count - 1);
    assert!(palette.scroll > 0.0);
    let id = palette.rows[count - 1].1.id.clone();
    let list = app.presented(LIST).unwrap().0;
    let row = app.presented(&id).unwrap().0;
    assert!(
        row[1] >= list[1] && row[1] + row[3] <= list[1] + list[3],
        "{row:?} {list:?}"
    );
    key(&mut app, Key::Down, Mods::NONE);
    assert_eq!(app.state.palette.as_ref().unwrap().at, 0);
}

#[test]
fn rows_and_the_light_glide_while_the_keys_are_heard_at_once() {
    let mut app = opened();
    say(&mut app, "zoom");
    run(&mut app, 60);
    let y = |app: &Runtime<Canvas>, key: &str| app.presented(key).unwrap().0[1];
    let before = y(&app, "palette-mark");
    key(&mut app, Key::Down, Mods::NONE);
    app.frame(1.0 / 60.0);
    let early = y(&app, "palette-mark");
    assert_eq!(app.state.palette.as_ref().unwrap().at, 1);
    run(&mut app, 60);
    let there = y(&app, "palette-mark");
    assert!(before < early && early < there, "{before} {early} {there}");
    assert!((there - before - ROW).abs() < 0.5);
}

#[test]
fn the_keyboard_returns_to_where_it_was() {
    let mut app = app();
    app.update(|_, tx| tx.focus("bar-menu", true));
    run(&mut app, 5);
    key(&mut app, Key::Command('k'), CTRL);
    run(&mut app, 5);
    assert_eq!(focus(&mut app).as_deref(), Some(FIELD));
    key(&mut app, Key::Escape, Mods::NONE);
    run(&mut app, 5);
    assert_eq!(focus(&mut app).as_deref(), Some("bar-menu"));
}

#[test]
fn a_switch_turns_in_place_and_other_settings_open_where_they_are() {
    let mut app = opened();
    say(&mut app, "smooth board");
    again(&mut app, "size labels");
    assert!(app_settings::on(Set::SizeLabels));
    key(&mut app, Key::Enter, Mods::NONE);
    assert!(!app_settings::on(Set::SizeLabels) && app.state.palette.is_some());
    let first = &app.state.palette.as_ref().unwrap().rows[0].1;
    assert_eq!(first.end, End::Says("Off".into()));
    key(&mut app, Key::Enter, Mods::NONE);
    again(&mut app, "pages bar corner");
    assert_eq!(names(&app)[0], "Pages bar");
    key(&mut app, Key::Enter, Mods::NONE);
    run(&mut app, 60);
    assert!(app.state.palette.is_none() && app.state.app_settings.is_some());
    assert_eq!(focus(&mut app).as_deref(), Some("app.layout.pages"));
}
