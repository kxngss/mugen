//! Checks the menu of the cogwheel: its entries, following the pointer, and keys.

use super::*;
use crate::file::prompts::BUTTON;
use rune::{Env, Runtime};

const FRAME: f64 = 1.0 / 60.0;

/// A window with the menu open.
fn app(width: f32) -> Runtime<Canvas> {
    let size = (width, 700.0);
    let mut app = Runtime::new(
        Canvas::default(),
        crate::canvas::window_view::view,
        size,
        Env::new(true, 1.0),
    );
    app.poll = Some(crate::canvas::frame_loop::poll);
    app.hooks.on_key_capture = Some(crate::commands::shortcuts::press);
    run(&mut app, 0.5);
    let (x, y) = app.find(BUTTON).unwrap();
    app.pointer_move(x, y);
    app.pointer_down(x, y);
    app.pointer_up(x, y);
    run(&mut app, 0.5);
    app
}

fn run(app: &mut Runtime<Canvas>, seconds: f64) {
    for _ in 0..(seconds / FRAME).ceil() as usize {
        app.frame(FRAME);
    }
}

fn rect(app: &Runtime<Canvas>, key: &str) -> Option<[f32; 4]> {
    let all = app.elements();
    let found = all
        .iter()
        .find(|e| e.key.as_deref() == Some(key) && !e.exiting);
    found.map(|e| e.rect)
}

/// The menus that are open beside the first one.
fn open(app: &Runtime<Canvas>) -> Vec<&'static str> {
    let all = ["file", "canvas", "find", "clear"].into_iter();
    all.filter(|name| rect(app, &format!("menu-{name}-entries")).is_some())
        .collect()
}

fn hover(app: &mut Runtime<Canvas>, key: &str) {
    let (x, y) = app.find(key).unwrap();
    app.pointer_move(x, y);
    run(app, 0.4);
}

#[test]
fn the_pointer_opens_one_group_at_a_time_without_a_click() {
    let mut app = app(1200.0);
    assert!(open(&app).is_empty());
    hover(&mut app, "menu-file");
    assert_eq!(open(&app), ["file"]);
    let [menu, entries] = ["app-menu", "menu-file-entries"].map(|key| rect(&app, key).unwrap());
    assert!(entries[0] >= menu[0] + menu[2], "to the right");
    let level = |app: &Runtime<Canvas>, keys: [&str; 2]| {
        let [row, entry] = keys.map(|key| rect(app, key).unwrap());
        assert!((row[1] - entry[1]).abs() < 0.6, "level: {row:?} {entry:?}");
    };
    // There is no room for all of them under the row, so the last one is beside it.
    level(&app, ["menu-file", "menu-recover"]);
    hover(&mut app, "menu-canvas");
    assert_eq!(open(&app), ["canvas"]);
    level(&app, ["menu-canvas", "menu-focus"]);
    hover(&mut app, "menu-focus");
    assert_eq!(open(&app), ["canvas"], "it stays while it is used");
    hover(&mut app, "menu-find");
    assert_eq!(open(&app), ["canvas", "find"]);
    hover(&mut app, "menu-find-all");
    assert_eq!(open(&app), ["canvas", "find"]);
    hover(&mut app, "menu-clear");
    assert_eq!(open(&app), ["canvas", "clear"]);
    // There is nothing to clear, so its rows are off.
    hover(&mut app, "menu-clear-this");
    assert_eq!(open(&app), ["canvas", "clear"]);
    hover(&mut app, "menu-focus");
    assert_eq!(open(&app), ["canvas"]);
    hover(&mut app, "menu-settings");
    assert!(open(&app).is_empty() && app.state.file.menu);

    // A press outside puts all of it away, and one on an entry does too.
    hover(&mut app, "menu-file");
    app.pointer_down(20.0, 300.0);
    app.pointer_up(20.0, 300.0);
    run(&mut app, 0.4);
    assert!(!app.state.file.menu && open(&app).is_empty());
    app.update(toggle);
    run(&mut app, 0.4);
    assert!(open(&app).is_empty(), "it starts over");
    hover(&mut app, "menu-canvas");
    hover(&mut app, "menu-find");
    let (x, y) = app.find("menu-find-this").unwrap();
    app.pointer_move(x, y);
    app.pointer_down(x, y);
    app.pointer_up(x, y);
    run(&mut app, 0.4);
    assert!(app.state.find.is_some() && !app.state.file.menu && open(&app).is_empty());
}

#[test]
fn a_way_across_another_row_does_not_close_the_entries() {
    // In a narrower window they are on the left.
    for width in [1300.0, 660.0] {
        let mut app = app(width);
        hover(&mut app, "menu-canvas");
        let row = rect(&app, "menu-canvas").unwrap();
        let place = rect(&app, "menu-canvas-entries").unwrap();
        let right = place[0] > row[0];
        assert_eq!(right, width > 1000.0, "{place:?} {row:?}");
        assert!(place[0] >= 0.0 && place[0] + place[2] <= width);
        // From the far end of the row up to an entry, across the row over it.
        let from = [
            row[0] + row[2] * if right { 0.5 } else { 0.4 },
            row[1] + 4.0,
        ];
        let to = [
            place[0] + if right { 12.0 } else { place[2] - 12.0 },
            row[1] - 20.0,
        ];
        let mut crossed = false;
        for i in 0..=30 {
            let at = [0, 1].map(|k| from[k] + (to[k] - from[k]) * i as f32 / 30.0);
            app.pointer_move(at[0], at[1]);
            app.frame(FRAME);
            crossed |= app.state.file.walk.over != app.state.file.walk.open;
            assert_eq!(open(&app), ["canvas"], "step {i} at {width}");
        }
        assert!(crossed, "the way led over the other row");
        // An entry without a menu of its own, which would lie over the rows.
        hover(&mut app, "menu-focus");
        assert_eq!(open(&app), ["canvas"]);

        // Who stops on the other row means it, and so does who goes straight there.
        let from = [from[0], row[1] + 4.0];
        app.pointer_move(from[0], from[1]);
        run(&mut app, 0.1);
        let step = if right { 9.0 } else { -9.0 };
        app.pointer_move(from[0] + step, from[1] - 6.0);
        app.frame(FRAME);
        assert_eq!(open(&app), ["canvas"]);
        run(&mut app, 0.4);
        assert!(open(&app) == ["file"] && app.state.file.menu);
    }
}

#[test]
fn only_steps_towards_a_box_count() {
    let right = [200.0, 0.0, 200.0, 150.0];
    assert_eq!(nears([100.0, 10.0], [110.0, 20.0], right), Some(true));
    assert_eq!(nears([100.0, 10.0], [90.0, 10.0], right), Some(false));
    assert_eq!(nears([100.0, 10.0], [110.0, 90.0], right), Some(false));
    assert_eq!(nears([100.0, 10.0], [100.0, 20.0], right), None);
    let left = [-200.0, 0.0, 200.0, 150.0];
    assert_eq!(nears([100.0, 10.0], [90.0, 20.0], left), Some(true));
    assert_eq!(nears([100.0, 10.0], [110.0, 10.0], left), Some(false));
    // Out of the box, from its far half.
    assert_eq!(nears([350.0, 10.0], [340.0, 10.0], right), Some(false));
}
