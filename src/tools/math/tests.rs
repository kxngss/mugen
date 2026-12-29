//! Checks the Math tool: what is read and corrected, undo, and opening typed formulas again.

use super::*;
use crate::app_settings::{self, Set};
use crate::canvas::frame_loop::poll as frame;
use crate::canvas::window_view::view;
use crate::commands::shortcuts;
use crate::object::extent;
use crate::object::ink::Stroke;
use rune::{Env, Key, KeyEvent, Mods, Runtime};

pub fn app(source: Source) -> Runtime<Canvas> {
    app_settings::system_pointers();
    // It would lie over the board.
    app_settings::show(Set::LayersPanel, 0.0);
    let env = Env::new(true, 1.0);
    let mut app = Runtime::new(Canvas::default(), view, (1000.0, 700.0), env);
    app.poll = Some(frame);
    app.hooks.on_key_capture = Some(shortcuts::press);
    app.frame(0.0);
    app.update(|c, _| {
        c.kit.now.math.source = source;
        c.set_tool(Tool::Math);
    });
    wait(&mut app, 0.1);
    app
}

pub fn wait(app: &mut Runtime<Canvas>, seconds: f64) {
    for _ in 0..(seconds * 30.0).ceil() as usize {
        app.frame(1.0 / 30.0);
    }
}

pub fn key(app: &mut Runtime<Canvas>, key: Key, mods: Mods) {
    app.key(KeyEvent { key, mods });
    wait(app, 0.1);
}

pub fn write(app: &mut Runtime<Canvas>, words: &str) {
    for letter in words.chars() {
        app.key(KeyEvent {
            key: Key::Text(letter.into()),
            mods: Mods::NONE,
        });
    }
    wait(app, 0.1);
}

fn line(from: [f64; 2], to: [f64; 2]) -> Arc<Object> {
    let look = crate::object::ink::Look {
        color: Some(0xe03131),
        ..Default::default()
    };
    let mut stroke = Stroke::styled(look, from, None, 1.0, 0.0);
    stroke.extend(to, None, 1.0);
    Arc::new(Object::ink(stroke))
}

fn ids(c: &Canvas) -> Vec<u64> {
    c.objects().iter().map(|o| o.id).collect()
}

pub fn sources(c: &Canvas) -> Vec<String> {
    let all = c.objects().iter().filter_map(|o| match &o.body {
        Body::Math(body) => Some(body.source.clone()),
        _ => None,
    });
    all.collect()
}

/// A plus sign by hand, and that it was read as `source`.
fn plus(c: &mut Canvas, source: Source, words: &str) -> Turn {
    let strokes = [
        line([100.0, 150.0], [200.0, 150.0]),
        line([150.0, 100.0], [150.0, 200.0]),
    ];
    let area = extent(&strokes).unwrap();
    let ids = strokes.iter().map(|o| o.id).collect();
    let all = c.objects().iter().cloned().chain(strokes).collect();
    c.commit_objects(all);
    Turn {
        source,
        ids,
        area,
        found: vec![Found {
            source: words.into(),
            sure: 0.95,
            at: area,
        }],
    }
}

/// As if the recognizer had just answered.
fn answer(c: &mut Canvas, turn: Turn, tx: &mut Tx) {
    let found = turn.found.clone();
    settle(c, turn, Ok(found), tx);
}

#[test]
fn a_conversion_is_one_step_that_undo_takes_back() {
    let mut app = app(Source::Trace);
    for after in [After::Remove, After::Hide] {
        app.update(|c, tx| {
            c.kit.now.math.trace.after = after;
            let turn = plus(c, Source::Trace, "a + b");
            let (before, layers) = (ids(c), c.stack().all.len());
            answer(c, turn.clone(), tx);
            assert_eq!(sources(c), ["a + b"], "{after:?}");
            let formula = c.objects().last().unwrap().clone();
            let ([l, t, r, b], [x, y, u, v]) = (formula.bounds(), turn.area);
            assert!(l < u && r > x && t < v && b > y, "where the writing was");
            assert!((r - l) < 2.0 * (u - x), "and about as large");
            let Body::Math(body) = &formula.body else {
                panic!("a formula");
            };
            assert_eq!(body.look.color, Some(0xe03131), "in the ink's colour");
            // The originals are gone, or on a layer of their own that does not show.
            let left = c.objects().iter().filter(|o| turn.ids.contains(&o.id));
            let hidden = left.filter(|o| !c.shows(o)).count();
            assert_eq!(hidden, if after == After::Hide { 2 } else { 0 });
            assert_eq!(c.objects().len(), 1 + hidden);

            c.undo();
            assert_eq!((ids(c), c.stack().all.len()), (before, layers), "{after:?}");
            assert!(c.objects().iter().all(|o| c.shows(o)));
            c.redo();
            assert_eq!(sources(c), ["a + b"]);
            c.undo();
            c.undo();
            assert!(c.objects().is_empty(), "the ink was the step before");
        });
    }
}

#[test]
fn what_is_locked_or_lies_under_the_area_is_read_but_stays() {
    let mut app = app(Source::Select);
    app.update(|c, tx| {
        let mut locked = Object::clone(&line([120.0, 120.0], [180.0, 180.0]));
        locked.locked = true;
        let mut sheet = Object::clone(&line([0.0, 0.0], [10.0, 10.0]));
        sheet.frame = Frame::around([-500.0, -500.0, 800.0, 800.0]);
        let stay = [locked.id, sheet.id];
        c.commit_objects(vec![Arc::new(locked), Arc::new(sheet)]);
        let mut turn = plus(c, Source::Select, "x");
        turn.ids.extend(stay);
        answer(c, turn, tx);
        assert_eq!(sources(c), ["x"]);
        assert_eq!(c.objects().len(), 3);
        assert_eq!(ids(c)[..2], stay);
    });
}

#[test]
fn a_formula_goes_where_it_is_told_to() {
    let mut app = app(Source::Select);
    let clipboard = rune::clipboard::memory();
    app.use_clipboard(&clipboard);
    app.update(|c, tx| {
        c.kit.now.math.area.goes = Goes::Copy;
        let turn = plus(c, Source::Select, r"\pi");
        let stamp = c.stamp();
        answer(c, turn.clone(), tx);
        assert_eq!(c.stamp(), stamp, "the board stays as it is");
        c.kit.now.math.area.goes = Goes::Beside;
        answer(c, turn.clone(), tx);
        assert_eq!((sources(c), c.objects().len()), (vec![r"\pi".into()], 3));
        assert!(c.objects()[2].frame.bounds(0.0)[0] > turn.area[2]);
    });
    app.frame(0.1);
    assert_eq!(*clipboard.text().unwrap(), r"\pi");
}

#[test]
fn nothing_happens_to_the_board_where_no_math_is_found() {
    let mut app = app(Source::Select);
    app.update(|c, tx| {
        let turn = plus(c, Source::Select, "");
        let stamp = c.stamp();
        for answer in [Ok(Vec::new()), Err("it is too dark".to_owned())] {
            c.dismiss_notice();
            settle(c, turn.clone(), answer, tx);
            assert!(c.said().is_some());
        }
        assert_eq!(c.stamp(), stamp);
        // Neither does what was undone before the answer came turn into a formula.
        c.undo();
        c.dismiss_notice();
        settle(c, turn, Ok(Vec::new()), tx);
        assert!(c.said().is_none() && c.objects().is_empty());
    });
}

#[test]
fn it_asks_about_what_it_is_not_sure_of() {
    let mut app = app(Source::Trace);
    app.update(|c, tx| {
        for (sure, confirm, words) in [
            (0.4, false, "x"),
            (0.95, true, "x"),
            (0.95, false, r"\frac{"),
        ] {
            c.kit.now.math.trace.confirm = confirm;
            let mut turn = plus(c, Source::Trace, words);
            turn.found[0].sure = sure;
            let stamp = c.stamp();
            answer(c, turn, tx);
            assert_eq!((c.math.offers.len(), c.stamp()), (1, stamp), "{words}");
            assert!(escape(c, tx) && c.math.offers.is_empty());
            c.clear_page();
        }
        let mut turn = plus(c, Source::Trace, "x");
        turn.found[0].sure = 0.4;
        answer(c, turn, tx);
    });
    wait(&mut app, 0.2);
    assert!(app.presented("math-offer").is_some());
    key(&mut app, Key::Enter, Mods::NONE);
    assert_eq!(sources(&app.state), ["x"]);
}

#[test]
fn strokes_added_meanwhile_go_with_the_ones_before() {
    let mut app = app(Source::Trace);
    let draw = |app: &mut Runtime<Canvas>, [x, y]: [f32; 2]| {
        app.pointer_down(x, y);
        app.pointer_move(x + 40.0, y + 40.0);
        app.pointer_up(x + 40.0, y + 40.0);
        app.frame(0.02);
    };
    draw(&mut app, [300.0, 200.0]);
    draw(&mut app, [360.0, 200.0]);
    // The recognizer is on the first two when a third one is written next to them.
    app.update(|c, _| {
        assert_eq!(c.math.trace.waiting(), [2]);
        let (ids, area) = (ids(c), extent(c.objects()).unwrap());
        c.math.trace = Default::default();
        let turn = Turn {
            source: Source::Trace,
            ids,
            area,
            found: Vec::new(),
        };
        c.math.asked = vec![Asked {
            turn,
            reading: None,
        }];
    });
    draw(&mut app, [420.0, 200.0]);
    let c = &app.state;
    assert!(
        c.math.asked.is_empty(),
        "the old answer would be without it"
    );
    assert_eq!((c.math.trace.waiting(), c.objects().len()), (vec![3], 3));
    // One far away is another formula, and has the first one read without waiting any longer.
    draw(&mut app, [300.0, 480.0]);
    let c = &app.state;
    assert_eq!((c.math.trace.waiting(), c.objects().len()), (vec![1], 4));
}

#[test]
fn latex_is_typed_in_a_box_and_opened_again() {
    let mut app = app(Source::Latex);
    app.update(|c, tx| c.pick(Tool::Math, tx));
    wait(&mut app, 0.3);
    assert!(app.presented("math-sheet").is_some());
    assert_eq!(app.presented_focus_key(), Some(latex_editor::FIELD));
    // With what other programs put around it, and a mistake.
    write(&mut app, r"$$\frac{1}{2");
    key(&mut app, Key::Right, Mods::NONE);
    write(&mut app, r" + \nothing$$");
    let text = |app: &Runtime<Canvas>| app.state.math.sheet.as_ref().map(|s| s.edit.text.clone());
    assert_eq!(text(&app).unwrap(), r"$$\frac{1}{2} + \nothing$$");
    key(&mut app, Key::Enter, Mods::NONE);
    assert!(app.state.objects().is_empty());
    assert_eq!(text(&app).unwrap(), r"$$\frac{1}{2} + \nothing$$");
    // What is wrong is selected, so typing puts it right.
    write(&mut app, "x");
    key(&mut app, Key::Enter, Mods::NONE);
    assert_eq!(sources(&app.state), [r"\frac{1}{2} + x"]);
    assert!(app.state.math.sheet.is_none());
    assert_eq!(app.state.tool(), Tool::Select);

    let frame = app.state.objects()[0].frame;
    let [x, y] = app.state.board_view().point(frame.center);
    for _ in 0..2 {
        app.pointer_down(x, y);
        app.pointer_up(x, y);
    }
    wait(&mut app, 0.3);
    assert_eq!(text(&app).unwrap(), r"\frac{1}{2} + x");
    write(&mut app, "y");
    key(&mut app, Key::Escape, Mods::NONE);
    assert!(app.state.math.sheet.is_none());
    assert_eq!(sources(&app.state), [r"\frac{1}{2} + x"]);
    // Clicking elsewhere takes what was typed, as with text.
    let id = app.state.objects()[0].id;
    app.update(|c, tx| enter(c, id, tx));
    wait(&mut app, 0.3);
    write(&mut app, "y");
    app.update(|c, _| c.finish_editing());
    assert_eq!(sources(&app.state), [r"\frac{1}{2} + xy"]);
    app.update(|c, _| c.undo());
    assert_eq!(sources(&app.state), [r"\frac{1}{2} + x"]);
    assert_eq!(app.state.kit.recent_math[0], r"\frac{1}{2} + xy");
}
