//! Checks the board as a whole: undo, pages, camera, ink, tools, pasting and typing, by driving the
//! window.

use super::board_drawing::drawn_with;
use super::camera::{HOME, MAX_ZOOM, MIN_ZOOM, WHEEL_ZOOM};
use super::frame_loop::poll;
use super::window_view::view;
use super::*;
use crate::interface::layout;
use crate::object::Kind;
use crate::tools::clipboard;
use rune::{
    Cursor, Env, MagnifyEvent, PointerButton, PointerKind, PointerMetrics, Runtime, TouchPhase,
    WheelEvent,
};
use std::time::Duration;

fn app() -> Runtime<Canvas> {
    let mut app = Runtime::new(Canvas::default(), view, (800.0, 600.0), Env::new(true, 1.0));
    app_settings::system_pointers();
    // These draw all over the window. The panel has tests of its own.
    app_settings::show(Set::LayersPanel, 0.0);
    app.poll = Some(poll);
    app.frame(0.0);
    app
}

const VIEW: (f32, f32) = (800.0, 600.0);

fn ink_version(canvas: &Canvas) -> impl PartialEq + use<> {
    let revs: Vec<u64> = canvas.objects().iter().map(|o| o.rev).collect();
    let ink = canvas.paper().ink(&canvas.theme);
    (revs, drawn_with(&canvas.board_view(), ink))
}

fn draw_line(app: &mut Runtime<Canvas>, from: [f32; 2], to: [f32; 2]) {
    app.pointer_down(from[0], from[1]);
    app.pointer_move(to[0], to[1]);
    app.pointer_up(to[0], to[1]);
    app.frame(1.0 / 60.0);
}

fn ids(canvas: &Canvas) -> Vec<usize> {
    canvas.pages().iter().map(|page| page.id).collect()
}

fn glide(app: &mut Runtime<Canvas>, frames: usize) {
    for _ in 0..frames {
        app.frame(1.0 / 60.0);
    }
}

/// Whether a page is there as it is, not morphing.
fn shows(app: &Runtime<Canvas>, page: usize) -> bool {
    app.state.active_page_id() == page && !on_screen(app, "morph")
}

fn on_screen(app: &Runtime<Canvas>, key: &str) -> bool {
    app.presented(key).is_some()
}

#[test]
fn undo_and_redo_strokes_and_a_new_one_clears_redo() {
    let mut app = app();
    assert!(!app.state.can_undo() && !app.state.can_redo());
    draw_line(&mut app, [100.0, 100.0], [200.0, 100.0]);
    draw_line(&mut app, [100.0, 300.0], [200.0, 300.0]);
    let before = ink(&app.state, &app.state.page().strokes());
    app.update(|c, _| c.undo());
    let first = ink(&app.state, &app.state.page().strokes());
    assert_eq!(first[0][..2], [100.0, 100.0]);
    assert_eq!(app.state.page().strokes().len(), 1);
    app.update(|c, _| c.redo());
    assert_eq!(ink(&app.state, &app.state.page().strokes()), before);
    assert!(!app.state.can_redo());

    app.update(|c, _| {
        c.undo();
        c.undo();
        c.undo();
    });
    assert!(app.state.page().strokes().is_empty());
    assert!(!app.state.can_undo() && app.state.can_redo());
    // Moving the camera, changing tools and drawing nothing are not edits.
    app.update(|c, _| {
        c.pan_by(5.0, 5.0);
        c.zoom_in(VIEW);
        c.set_tool(Tool::Hand);
        c.set_tool(Tool::Pencil);
    });
    assert!(!app.state.can_undo() && app.state.can_redo());
    draw_line(&mut app, [300.0, 300.0], [400.0, 300.0]);
    assert!(app.state.can_undo() && !app.state.can_redo());
}

#[test]
fn undo_shows_the_page_it_changes() {
    let mut app = app();
    draw_line(&mut app, [100.0, 100.0], [200.0, 100.0]);
    app.update(|c, _| {
        c.add_page();
        c.rename_page(1, "First");
    });
    assert_eq!(app.state.active_page_id(), 2);
    app.update(|c, _| c.undo());
    assert_eq!(app.state.active_page_id(), 1);
    assert_eq!(app.state.page().name, "Page 1");
    assert_eq!(app.state.dir(), -1.0);
    app.update(|c, _| {
        c.select_page(2);
        c.redo();
    });
    assert_eq!(app.state.active_page_id(), 1);
    assert_eq!(app.state.page().name, "First");

    // The rename, the added page, then the stroke.
    app.update(|c, _| {
        c.undo();
        c.undo();
    });
    assert_eq!(ids(&app.state), [1]);
    assert_eq!(app.state.page().strokes().len(), 1);
    app.update(|c, _| c.undo());
    assert!(app.state.page().strokes().is_empty() && !app.state.can_undo());
    app.update(|c, _| {
        c.redo();
        c.redo();
        c.redo();
    });
    assert_eq!((ids(&app.state), app.state.can_redo()), (vec![1, 2], false));
    assert_eq!(app.state.pages()[0].name, "First");
    assert_eq!(app.state.pages()[0].strokes().len(), 1);
}

#[test]
fn undoing_an_added_page_returns_to_the_page_before_and_never_reuses_its_id() {
    let mut c = Canvas::default();
    c.add_page();
    c.add_page();
    c.select_page(1);
    c.add_page();
    c.undo();
    assert_eq!((ids(&c), c.active_page_id()), (vec![1, 2, 3], 1));
    assert_eq!(c.dir(), -1.0);
    c.redo();
    assert_eq!((ids(&c), c.active_page_id()), (vec![1, 2, 3, 4], 4));
    c.undo();
    c.add_page();
    assert_eq!(ids(&c), [1, 2, 3, 5]);
}

#[test]
fn undoing_a_deletion_restores_the_page_while_another_is_active() {
    let mut app = app();
    app.update(|c, _| {
        c.add_page();
        c.add_page();
        c.select_page(2);
        c.rename_page(2, "Kept");
        c.zoom_in(VIEW);
        c.pan_by(40.0, -30.0);
    });
    app.frame(1.0 / 60.0);
    draw_line(&mut app, [300.0, 300.0], [400.0, 300.0]);
    let camera = app.state.camera();
    let lines = ink(&app.state, &app.state.page().strokes());
    app.update(|c, _| {
        c.delete_page(2);
        c.select_page(1);
        c.undo();
    });
    assert_eq!(ids(&app.state), [1, 2, 3]);
    assert_eq!(app.state.active_page_id(), 2);
    assert_eq!(app.state.dir(), 1.0);
    assert_eq!(app.state.page().name, "Kept");
    assert_eq!(app.state.camera(), camera);
    assert_eq!(ink(&app.state, &app.state.page().strokes()), lines);
    app.update(|c, _| c.redo());
    assert_eq!(
        (ids(&app.state), app.state.active_page_id()),
        (vec![1, 3], 3)
    );
    // Deleting a page in the background leaves the active one alone; its undo shows it.
    app.update(|c, _| c.delete_page(1));
    assert_eq!(app.state.active_page_id(), 3);
    app.update(|c, _| c.undo());
    assert_eq!(
        (ids(&app.state), app.state.active_page_id()),
        (vec![1, 3], 1)
    );
    assert_eq!(app.state.dir(), -1.0);
}

#[test]
fn empty_pages_go_as_one_step_and_one_always_stays() {
    let mut c = Canvas::default();
    assert!(c.empty_pages().is_empty(), "the only page stays");
    for _ in 0..5 {
        c.add_page();
    }
    // With nothing anywhere, the open one stays.
    c.select_page(3);
    c.delete_empty();
    assert_eq!((ids(&c), c.active_page_id()), (vec![3], 3));
    assert_eq!(c.deleted(), Some("5 empty canvases"));
    c.undo();
    assert_eq!(ids(&c), [1, 2, 3, 4, 5, 6]);

    for id in [2, 5] {
        c.select_page(id);
        c.keep(Stroke::new([0.0, 0.0], None, 4.0, 0.0), id as u64);
    }
    c.select_page(3);
    c.delete_empty();
    assert_eq!((ids(&c), c.active_page_id()), (vec![2, 5], 5));
    c.undo();
    assert_eq!(ids(&c), [1, 2, 3, 4, 5, 6]);
    c.redo();
    assert_eq!((ids(&c), c.active_page_id()), (vec![2, 5], 5));
    // Nothing is left to do, so nothing is recorded.
    c.undo();
    c.redo();
    let stamp = c.stamp();
    c.delete_empty();
    assert!(c.empty_pages().is_empty() && c.stamp() == stamp);

    // The open page is left alone where it has something, and one goes by its name.
    c.add_page();
    c.select_page(2);
    c.delete_empty();
    assert_eq!((ids(&c), c.active_page_id()), (vec![2, 5], 2));
    assert_eq!(c.deleted(), Some("“Page 7”"));
}

#[test]
fn every_page_is_cleared_and_comes_back_as_one_step() {
    let mut c = Canvas::default();
    let stamp = c.stamp();
    c.clear_all();
    assert!(c.stamp() == stamp && c.deleted().is_none(), "nothing to do");
    c.add_page();
    c.add_page();
    for id in [1, 3] {
        c.select_page(id);
        c.keep(Stroke::new([0.0, 0.0], None, 4.0, 0.0), id as u64);
    }
    let on = |c: &Canvas| -> Vec<usize> { c.pages().iter().map(|p| p.objects.len()).collect() };
    c.clear_all();
    assert_eq!((on(&c), c.active_page_id()), (vec![0; 3], 3));
    assert_eq!(
        c.gone(),
        Some((["Cleared", tr!("canvas.clearing")], "all canvases"))
    );
    c.select_page(2);
    c.undo();
    assert_eq!((on(&c), c.active_page_id()), (vec![1, 0, 1], 3));
    assert!(c.deleted().is_none());
    c.redo();
    assert_eq!(on(&c), [0; 3]);
    c.undo();
    assert_eq!(on(&c), [1, 0, 1]);
}

#[test]
fn undo_restores_page_order_and_idle_actions_record_nothing() {
    let mut c = Canvas::default();
    c.add_page();
    c.add_page();
    c.move_page(1, 2);
    assert_eq!(ids(&c), [2, 3, 1]);
    c.undo();
    assert_eq!((ids(&c), c.active_page_id()), (vec![1, 2, 3], 1));
    c.move_page(1, 0);
    c.move_page(1, 9);
    c.rename_page(1, " Page 1 ");
    c.rename_page(1, " ");
    c.delete_page(9);
    assert!(c.can_redo(), "nothing changed, so redo is still there");
    c.redo();
    assert_eq!((ids(&c), c.active_page_id()), (vec![2, 3, 1], 1));
}

#[test]
fn undo_mid_stroke_takes_back_only_that_stroke() {
    let mut app = app();
    draw_line(&mut app, [100.0, 100.0], [200.0, 100.0]);
    app.pointer_down(100.0, 300.0);
    app.pointer_move(200.0, 300.0);
    app.frame(1.0 / 60.0);
    app.update(|c, _| {
        c.redo();
        assert!(c.live.is_some(), "redo waits for the stroke");
        c.undo();
    });
    app.pointer_move(300.0, 300.0);
    app.pointer_up(300.0, 300.0);
    app.frame(1.0 / 60.0);
    assert!(app.state.live.is_none());
    assert_eq!(app.state.page().strokes().len(), 1);
    app.update(|c, _| c.redo());
    let lines = ink(&app.state, &app.state.page().strokes());
    assert_eq!(lines.last().unwrap()[2..4], [200.0, 300.0]);
}

#[test]
fn a_stroke_after_undo_is_not_drawn_from_the_cache() {
    let mut app = app();
    let drawn = |app: &Runtime<Canvas>| format!("{:?}", app.instances);
    draw_line(&mut app, [100.0, 100.0], [200.0, 100.0]);
    let first = (ink_version(&app.state), drawn(&app));
    app.update(|c, _| c.undo());
    draw_line(&mut app, [100.0, 300.0], [200.0, 400.0]);
    assert_eq!(app.state.page().strokes().len(), 1);
    assert!(first.0 != ink_version(&app.state));
    assert!(first.1 != drawn(&app), "the old ink is still on screen");
}

#[test]
fn maximize_glides_the_drawing_to_stay_centred_and_restore_puts_it_back() {
    let mut app = app();
    app.set_viewport((800.0, 600.0), 1.0);
    glide(&mut app, 3);
    let home = app.state.camera().0;

    app.set_viewport((900.0, 700.0), 1.0);
    glide(&mut app, 30);
    assert_eq!(app.state.camera().0, home, "a dragged edge moves nothing");

    app.set_maximized(true);
    app.set_viewport((1500.0, 1000.0), 1.0);
    glide(&mut app, 4);
    let mid = app.state.camera().0[0];
    assert!(mid > home[0] && mid < home[0] + 300.0, "on the way: {mid}");
    glide(&mut app, 60);
    assert_eq!(app.state.camera().0, [home[0] + 300.0, home[1] + 150.0]);

    app.set_maximized(false);
    app.set_viewport((900.0, 700.0), 1.0);
    glide(&mut app, 60);
    assert_eq!(app.state.camera().0, home);
}

#[test]
fn a_gliding_window_carries_the_drawing_at_every_size_and_back() {
    let mut canvas = Canvas::default();
    let home = canvas.camera().0;
    canvas.settle_frame(false, [800.0, 600.0], false);
    for (maximized, size) in [(false, [801.0, 601.0]), (true, [1500.0, 1000.0])] {
        canvas.settle_frame(maximized, size, true);
        let shift = [(size[0] - 800.0) / 2.0, (size[1] - 600.0) / 2.0].map(f64::from);
        assert_eq!(canvas.camera().0, [home[0] + shift[0], home[1] + shift[1]]);
        assert!(canvas.glide.is_none(), "no motion of its own");
    }
    canvas.settle_frame(false, [800.0, 600.0], true);
    assert_eq!(canvas.camera().0, home);
}

#[test]
fn zoom_to_fit_frames_all_ink_above_the_toolbar() {
    for (w, h) in [(800.0, 600.0), (240.0, 320.0)] {
        let mut app = app();
        app.set_system_reduced_motion(true);
        app.set_viewport((w, h), 1.0);
        app.frame(1.0 / 60.0);
        draw_line(&mut app, [100.0, 150.0], [110.0, 160.0]);
        app.update(|c, _| c.pan_by(-3000.0, 900.0));
        draw_line(&mut app, [100.0, 150.0], [110.0, 160.0]);
        app.update(|c, _| c.zoom_to_fit((w, h)));
        let ([x, y], zoom) = app.state.camera();
        let [l, t, r, b] = object::extent(&app.state.page().objects).unwrap();
        let [l, r] = [l, r].map(|v| x + v * zoom);
        let [t, b] = [t, b].map(|v| y + v * zoom);
        assert!(zoom < 1.0 && l > 20.0 && t > 20.0, "{l} {t}");
        assert!((l + r - f64::from(w)).abs() < 1e-6, "centred");
        assert!(
            b < f64::from(layout::free(&app.state, (w, h))[3]) - 20.0,
            "{b}"
        );
    }
}

#[test]
fn zoom_to_fit_handles_an_empty_page_and_a_dot() {
    let mut app = app();
    app.set_system_reduced_motion(true);
    app.update(|c, _| {
        c.zoom_in(VIEW);
        c.pan_by(900.0, 900.0);
    });
    app.frame(1.0 / 60.0);
    app.update(|c, _| c.zoom_to_fit(VIEW));
    assert_eq!(app.state.camera(), HOME);

    app.pointer_down(20.0, 500.0);
    app.pointer_up(20.0, 500.0);
    app.frame(1.0 / 60.0);
    app.update(|c, _| c.zoom_to_fit(VIEW));
    assert_eq!(app.state.zoom(), 1.0, "a dot is not blown up");
    let dot = ink(&app.state, &app.state.page().strokes())[0];
    assert!((dot[0] - 400.0).abs() < 1e-3);
    assert!(dot[1] > 200.0 && dot[1] < 300.0);
}

#[test]
fn camera_jumps_ease_to_their_target_without_passing_it() {
    let mut app = app();
    app.wheel_event(WheelEvent::new(0.0, 1500.0).at(100.0, 100.0));
    app.frame(1.0 / 60.0);
    let (center, mut last) = (world(&app.state, [400.0, 300.0]), app.state.zoom());
    app.update(|c, _| c.reset_zoom(VIEW));
    for _ in 0..8 {
        app.frame(1.0 / 60.0);
        assert!(app.state.zoom() <= last && app.state.zoom() > 1.0);
        last = app.state.zoom();
        assert_near(world(&app.state, [400.0, 300.0]), center);
    }
    glide(&mut app, 12);
    assert_eq!(app.state.zoom(), 1.0);
    assert!(app.state.glide.is_none());
    assert_near(world(&app.state, [400.0, 300.0]), center);
}

#[test]
fn input_takes_over_a_camera_jump_where_it_is() {
    let start = || {
        let mut app = app();
        app.wheel_event(WheelEvent::new(0.0, 600.0).at(100.0, 100.0));
        app.frame(1.0 / 60.0);
        app.update(|c, _| c.zoom_to_fit(VIEW));
        glide(&mut app, 5);
        let camera = app.state.camera();
        assert!(camera.1 > 1.0 && camera.1 < 2.0, "under way: {camera:?}");
        (app, camera)
    };
    // A pan adds to the camera as shown, and nothing pulls it back afterwards.
    let (mut app, (origin, zoom)) = start();
    app.update(|c, _| c.pan_by(30.0, 0.0));
    glide(&mut app, 30);
    assert_eq!(app.state.camera(), ([origin[0] + 30.0, origin[1]], zoom));

    // A stroke lands under the pointer from its first point to its last.
    let (mut app, _) = start();
    app.pointer_down(300.0, 200.0);
    glide(&mut app, 3);
    app.pointer_move(400.0, 250.0);
    glide(&mut app, 3);
    app.pointer_up(400.0, 250.0);
    glide(&mut app, 30);
    let lines = ink(&app.state, &app.state.page().strokes());
    let ends = [&lines[0][..2], &lines[lines.len() - 1][2..4]].concat();
    for (at, pointer) in ends.iter().zip([300.0, 200.0, 400.0, 250.0]) {
        assert!((at - pointer).abs() < 1e-3, "{ends:?}");
    }

    // Leaving the page stops it there.
    let (mut app, camera) = start();
    app.update(|c, _| c.add_page());
    glide(&mut app, 30);
    assert_eq!(app.state.camera(), HOME);
    app.update(|c, _| c.select_page(1));
    assert_eq!(app.state.camera(), camera);
}

#[test]
fn ink_out_of_view_needs_ink_and_none_of_it_showing() {
    let mut app = app();
    app.update(|c, _| c.pan_by(5000.0, 0.0));
    assert!(!app.state.ink_out_of_view(VIEW), "an empty page has none");
    app.frame(1.0 / 60.0);
    draw_line(&mut app, [100.0, 100.0], [200.0, 100.0]);
    assert!(!app.state.ink_out_of_view(VIEW));
    app.update(|c, _| c.pan_by(-195.0, 0.0));
    assert!(!app.state.ink_out_of_view(VIEW), "its end still shows");
    app.update(|c, _| c.pan_by(-10.0, 0.0));
    assert!(app.state.ink_out_of_view(VIEW));
    app.frame(1.0 / 60.0);
    app.pointer_down(300.0, 300.0);
    app.frame(1.0 / 60.0);
    assert!(!app.state.ink_out_of_view(VIEW), "ink being drawn shows");
    app.pointer_up(300.0, 300.0);
    app.frame(1.0 / 60.0);
    assert!(!app.state.ink_out_of_view(VIEW));
}

fn world(canvas: &Canvas, at: [f32; 2]) -> [f64; 2] {
    [0, 1].map(|i| (f64::from(at[i]) - canvas.page().origin[i]) / canvas.zoom())
}

/// What the live or finished ink layer holds: start, end and both widths of each piece on screen.
fn ink<'a>(canvas: &Canvas, strokes: impl IntoIterator<Item = &'a Stroke>) -> Vec<[f32; 6]> {
    let mut lines = Vec::new();
    for stroke in strokes {
        lines.extend(stroke.lines(canvas.page().origin, canvas.zoom(), [800.0, 600.0]));
    }
    lines
}

fn assert_near(a: [f64; 2], b: [f64; 2]) {
    assert!(
        (a[0] - b[0]).abs() < 1e-3 && (a[1] - b[1]).abs() < 1e-3,
        "{a:?} != {b:?}"
    );
}

#[test]
fn pages_keep_distinct_ink_with_the_same_camera_and_stroke_count() {
    let mut app = app();
    assert_eq!(
        (app.state.pages().len(), app.state.active_page_id()),
        (1, 1)
    );
    app.pointer_down(100.0, 100.0);
    app.pointer_up(100.0, 100.0);
    app.frame(1.0 / 60.0);
    let first = ink_version(&app.state);

    app.update(|c, _| c.add_page());
    assert_eq!(
        (app.state.pages().len(), app.state.active_page_id()),
        (2, 2)
    );
    assert!(app.state.page().strokes().is_empty());
    app.pointer_down(300.0, 200.0);
    app.pointer_up(300.0, 200.0);
    app.frame(1.0 / 60.0);
    // Put Page 2 in Page 1's former slot to catch cache keys based on position.
    app.update(|c, _| c.move_page(2, 0));
    assert!(first != ink_version(&app.state));

    for (id, point) in [(1, [100.0, 100.0]), (2, [300.0, 200.0])] {
        app.update(|c, _| c.select_page(id));
        assert_eq!(app.state.page().strokes().len(), 1);
        assert_eq!(ink(&app.state, &app.state.page().strokes())[0][..2], point);
    }
}

#[test]
fn pages_restore_their_camera_and_share_the_tool() {
    let mut canvas = Canvas::default();
    canvas.pan_by(30.0, -20.0);
    canvas.zoom_in((800.0, 600.0));
    let first = (canvas.page().origin, canvas.zoom());
    canvas.set_tool(Tool::Hand);
    canvas.add_page();
    assert_eq!(canvas.tool(), Tool::Hand);
    assert_eq!((canvas.page().origin, canvas.zoom()), (HOME.0, 1.0));
    canvas.zoom_out((800.0, 600.0));
    let second = (canvas.page().origin, canvas.zoom());
    canvas.select_page(1);
    assert_eq!((canvas.page().origin, canvas.zoom()), first);
    canvas.select_page(2);
    assert_eq!((canvas.page().origin, canvas.zoom()), second);
}

#[test]
fn switching_pages_finishes_ink_and_ignores_remaining_drag_events() {
    let mut app = app();
    app.pointer_down(100.0, 100.0);
    app.pointer_move(150.0, 120.0);
    app.frame(1.0 / 60.0);
    assert!(app.state.live.is_some());
    app.update(|c, _| c.add_page());
    assert!(app.state.live.is_none());
    assert_eq!(app.state.drag_mode, None);
    app.pointer_move(200.0, 200.0);
    app.frame(1.0 / 60.0);
    app.pointer_up(250.0, 250.0);
    app.frame(1.0 / 60.0);
    assert!(app.state.page().strokes().is_empty());

    app.button_down(100.0, 100.0, PointerButton::Middle);
    app.pointer_move(130.0, 140.0);
    app.frame(1.0 / 60.0);
    let panned = app.state.page().origin;
    app.update(|c, _| c.select_page(1));
    app.pointer_move(180.0, 190.0);
    app.frame(1.0 / 60.0);
    app.button_up(200.0, 200.0, PointerButton::Middle);
    app.frame(1.0 / 60.0);
    assert_eq!(app.state.page().origin, HOME.0);
    let lines = ink(&app.state, &app.state.page().strokes());
    assert_eq!(lines.last().unwrap()[2..4], [150.0, 120.0]);
    app.update(|c, _| c.select_page(2));
    assert_eq!(app.state.page().origin, panned);
}

#[test]
fn page_names_and_selection_survive_reordering_and_deletion() {
    let mut c = Canvas::default();
    assert_eq!(c.page().name, "Page 1");
    c.add_page();
    c.add_page();
    assert!(c.rename_page(2, "  設計 🖊  "));
    assert!(!c.rename_page(2, "   "));
    c.move_page(3, 0);
    assert_eq!(c.active_page_id(), 3);
    c.move_page(2, 0);
    assert_eq!(
        c.pages().iter().map(|p| p.id).collect::<Vec<_>>(),
        [2, 3, 1]
    );
    assert_eq!(c.active_page_id(), 3);
    assert_eq!(c.pages()[0].name, "設計 🖊");
    c.delete_page(3);
    assert_eq!(c.active_page_id(), 1);
    c.delete_page(1);
    assert_eq!(c.active_page_id(), 2);
    c.delete_page(2);
    assert_eq!(c.page().name, "設計 🖊");
    c.add_page();
    assert_eq!(c.page().name, "Page 4");
    c.delete_page(2);
    c.select_page(3);
    assert_eq!(c.active_page_id(), 4);
}

#[test]
fn deleting_active_page_during_draw_does_not_transfer_ink() {
    let mut app = app();
    app.update(|c, _| c.add_page());
    app.pointer_down(100.0, 100.0);
    app.pointer_move(150.0, 120.0);
    app.frame(1.0 / 60.0);
    assert!(app.state.live.is_some());
    app.update(|c, _| c.delete_page(2));
    app.pointer_up(200.0, 200.0);
    app.frame(1.0 / 60.0);
    assert_eq!(app.state.active_page_id(), 1);
    assert!(app.state.live.is_none() && app.state.page().strokes().is_empty());
}

#[test]
fn changing_ink_color_invalidates_finished_ink() {
    let original = Canvas::default();
    let mut changed = Canvas::default();
    changed.theme.ink = changed.theme.focus;
    assert!(ink_version(&original) != ink_version(&changed));
}

#[test]
fn root_fills_resized_window() {
    let mut app = app();
    app.set_viewport((640.0, 480.0), 1.0);
    app.frame(1.0 / 60.0);
    assert_eq!(app.presented("root").unwrap().0, [0.0, 0.0, 640.0, 480.0]);
}

#[test]
fn middle_and_right_drag_pan_with_the_pointer() {
    for button in [PointerButton::Middle, PointerButton::Secondary] {
        let mut app = app();
        let grabbed = world(&app.state, [100.0, 100.0]);
        app.button_down(100.0, 100.0, button);
        app.pointer_move(130.0, 90.0);
        app.pointer_move(160.0, 70.0);
        app.button_up(160.0, 70.0, button);
        app.frame(1.0 / 60.0);
        assert_near(world(&app.state, [160.0, 70.0]), grabbed);
        app.pointer_move(400.0, 400.0);
        app.frame(1.0 / 60.0);
        assert_near(world(&app.state, [160.0, 70.0]), grabbed);
        assert!(app.state.page().strokes().is_empty() && app.state.live.is_none());
    }
}

#[test]
fn primary_drag_draws_live_without_panning() {
    let mut app = app();
    app.pointer_down(100.0, 100.0);
    for (x, y) in [(150.0, 120.0), (200.0, 110.0)] {
        app.pointer_move(x, y);
        app.frame(1.0 / 60.0);
        let lines = ink(&app.state, &app.state.live);
        assert_eq!(lines[0][..2], [100.0, 100.0]);
        assert_eq!(lines[lines.len() - 1][2..4], [x, y]);
    }
    app.pointer_up(210.0, 100.0);
    app.frame(1.0 / 60.0);
    assert_eq!(app.state.page().origin, HOME.0);
    assert!(app.state.live.is_none());
    let lines = ink(&app.state, &app.state.page().strokes());
    assert_eq!(lines[lines.len() - 1][2..4], [210.0, 100.0]);
}

#[test]
fn click_leaves_a_dot() {
    let mut app = app();
    app.pointer_down(300.0, 200.0);
    app.pointer_up(300.0, 200.0);
    app.frame(1.0 / 60.0);
    assert_eq!(app.state.page().strokes().len(), 1);
    for line in ink(&app.state, &app.state.page().strokes()) {
        assert_eq!(line, [300.0, 200.0, 300.0, 200.0, 3.0, 3.0]);
    }
}

#[test]
fn pen_pressure_reaches_the_ink_and_finger_pressure_does_not() {
    for (kind, widths) in [
        (PointerKind::Pen, [1.2, 4.8]),
        (PointerKind::Touch, [3.0, 3.0]),
        (PointerKind::Mouse, [3.0, 3.0]),
    ] {
        let mut app = app();
        let metrics = |pressure| Some(PointerMetrics::new().with_pressure(pressure));
        app.pointer_down_with(100.0, 100.0, kind, 7, metrics(0.1));
        app.pointer_move_with(200.0, 100.0, kind, 7, metrics(0.9));
        app.pointer_up_with(200.0, 100.0, kind, 7, metrics(0.0));
        app.frame(1.0 / 60.0);
        let lines = ink(&app.state, &app.state.page().strokes());
        let drawn = [lines[0][4], lines[lines.len() - 1][5]];
        for (drawn, width) in drawn.iter().zip(widths) {
            assert!((drawn - width).abs() < 0.2, "{kind:?}: {drawn} != {width}");
        }
    }
}

#[test]
fn ink_scales_and_moves_with_the_board() {
    let mut app = app();
    app.pointer_down(300.0, 300.0);
    app.pointer_up(340.0, 300.0);
    app.frame(1.0 / 60.0);
    app.magnify_event(MagnifyEvent::new(1.0).at(300.0, 300.0));
    app.wheel_event(WheelEvent::new(10.0, -20.0).at(300.0, 300.0).precise(true));
    app.frame(1.0 / 60.0);
    let lines = ink(&app.state, &app.state.page().strokes());
    let last = lines[lines.len() - 1];
    assert_eq!((lines[0][0], lines[0][1]), (310.0, 280.0));
    assert_eq!((last[2], last[3], last[4]), (390.0, 280.0, 6.0));
}

#[test]
fn interruptions_keep_real_ink_and_drop_strays() {
    // Losing the window mid-stroke keeps what was drawn; Escape takes it back.
    for (escape, kept) in [(false, 1), (true, 0)] {
        let mut app = app();
        app.pointer_down(100.0, 100.0);
        app.pointer_move(200.0, 100.0);
        app.frame(1.0 / 60.0);
        if escape {
            app.key(rune::KeyEvent {
                key: rune::Key::Escape,
                mods: Default::default(),
            });
        } else {
            app.cancel_pointer();
        }
        app.frame(1.0 / 60.0);
        assert!(app.state.live.is_none());
        assert_eq!(app.state.page().strokes().len(), kept);
    }
    // A finger draws, but not when it turns out to be half of a pinch.
    for (second_finger, kept) in [(0.1, 0), (1.0, 1)] {
        let mut app = app();
        app.touch(1, TouchPhase::Started, 150.0, 200.0, 0.0);
        app.touch(1, TouchPhase::Moved, 200.0, 200.0, 0.05);
        app.frame(1.0 / 60.0);
        assert!(app.state.live.is_some());
        app.touch(2, TouchPhase::Started, 300.0, 200.0, second_finger);
        app.touch(2, TouchPhase::Moved, 400.0, 200.0, second_finger + 0.1);
        app.touch(2, TouchPhase::Ended, 400.0, 200.0, second_finger + 0.2);
        app.touch(1, TouchPhase::Ended, 200.0, 200.0, second_finger + 0.2);
        app.frame(1.0 / 60.0);
        assert!(app.state.zoom() > 1.0 && app.state.live.is_none());
        assert_eq!(app.state.page().strokes().len(), kept, "{second_finger}");
    }
}

#[test]
fn wheel_zooms_about_the_pointer_even_mid_drag() {
    let mut app = app();
    app.button_down(100.0, 100.0, PointerButton::Middle);
    app.pointer_move(300.0, 200.0);
    app.frame(1.0 / 60.0);
    let held = world(&app.state, [300.0, 200.0]);
    app.wheel_event(WheelEvent::new(0.0, 120.0).at(300.0, 200.0));
    app.pointer_move(350.0, 260.0);
    app.button_up(350.0, 260.0, PointerButton::Middle);
    app.frame(1.0 / 60.0);
    assert!((app.state.zoom() - 1.2).abs() < 1e-3);
    assert_near(world(&app.state, [350.0, 260.0]), held);
}

#[test]
fn wheel_mid_stroke_keeps_the_ink_under_the_pointer() {
    let mut app = app();
    app.pointer_down(100.0, 100.0);
    app.pointer_move(300.0, 200.0);
    app.wheel_event(WheelEvent::new(0.0, 120.0).at(300.0, 200.0));
    app.frame(1.0 / 60.0);
    let lines = ink(&app.state, &app.state.live);
    assert_eq!(lines[lines.len() - 1][2..4], [300.0, 200.0]);
    app.pointer_up(350.0, 260.0);
    app.frame(1.0 / 60.0);
    let lines = ink(&app.state, &app.state.page().strokes());
    let last = lines[lines.len() - 1];
    assert!((last[2] - 350.0).abs() < 1e-3 && (last[3] - 260.0).abs() < 1e-3);
}

#[test]
fn zoom_clamps_without_drifting() {
    let mut app = app();
    for (dy, limit) in [(1e6, MAX_ZOOM), (-1e6, MIN_ZOOM)] {
        for _ in 0..2 {
            let before = world(&app.state, [500.0, 50.0]);
            app.wheel_event(WheelEvent::new(0.0, dy).at(500.0, 50.0));
            glide(&mut app, 90);
            assert_eq!(app.state.zoom(), limit);
            assert_near(world(&app.state, [500.0, 50.0]), before);
        }
    }
}

#[test]
fn trackpad_scroll_pans_and_pinch_zooms() {
    let mut app = app();
    app.wheel_event(WheelEvent::new(-30.0, 20.0).at(200.0, 200.0).precise(true));
    app.frame(1.0 / 60.0);
    assert_eq!(
        (app.state.page().origin, app.state.zoom()),
        ([-18.0, 32.0], 1.0)
    );

    let before = world(&app.state, [200.0, 150.0]);
    app.magnify_event(MagnifyEvent::new(0.5).at(200.0, 150.0));
    app.frame(1.0 / 60.0);
    assert_eq!(app.state.zoom(), 1.5);
    assert_near(world(&app.state, [200.0, 150.0]), before);

    app.touch(1, TouchPhase::Started, 150.0, 200.0, 0.1);
    app.touch(2, TouchPhase::Started, 250.0, 200.0, 0.11);
    app.touch(2, TouchPhase::Moved, 350.0, 200.0, 0.12);
    app.touch(2, TouchPhase::Ended, 350.0, 200.0, 0.13);
    app.touch(1, TouchPhase::Ended, 150.0, 200.0, 0.14);
    app.frame(1.0 / 60.0);
    assert!(app.state.zoom() > 1.5);
    assert!(app.state.page().strokes().is_empty() && app.state.live.is_none());
}

#[test]
fn page_change_morphs_the_ink_then_shows_the_new_page() {
    let mut app = app();
    draw_line(&mut app, [100.0, 80.0], [200.0, 90.0]);
    app.update(|c, _| c.add_page());
    glide(&mut app, 6);
    assert!(on_screen(&app, "morph") && !shows(&app, 2));
    glide(&mut app, 60);
    assert!(!on_screen(&app, "morph") && shows(&app, 2));

    app.update(|c, _| c.delete_page(2));
    glide(&mut app, 6);
    assert!(on_screen(&app, "morph"), "deleting morphs too");

    // Drawing does not wait for it.
    draw_line(&mut app, [300.0, 200.0], [340.0, 230.0]);
    assert!(!on_screen(&app, "morph") && shows(&app, 1));
}

#[test]
fn editing_the_page_never_morphs_it() {
    let mut app = app();
    app.update(|c, _| c.add_page());
    glide(&mut app, 60);
    for _ in 0..2 {
        app.pointer_down(300.0, 200.0);
        app.pointer_move(340.0, 230.0);
        app.pointer_up(340.0, 230.0);
        app.wheel_event(WheelEvent::new(10.0, 5.0).at(300.0, 300.0).precise(true));
        app.magnify_event(MagnifyEvent::new(0.2).at(300.0, 300.0));
        app.frame(1.0 / 60.0);
        assert!(!on_screen(&app, "morph") && shows(&app, 2));
    }
}

#[test]
fn a_stroke_begun_mid_switch_is_under_the_pointer_on_the_new_page() {
    let mut app = app();
    app.update(|c, _| c.add_page());
    glide(&mut app, 4);
    assert!(on_screen(&app, "morph"), "still morphing");
    app.pointer_down(300.0, 200.0);
    app.pointer_move(340.0, 230.0);
    app.frame(1.0 / 60.0);
    // The live layer and the grid belong to the board, which never moves.
    app.frame(1.0 / 60.0);
    assert_eq!(app.presented("live").unwrap().0[0], 0.0);
    assert_eq!(app.presented("board").unwrap().0[0], 0.0);
    let lines = ink(&app.state, &app.state.live);
    assert_eq!(lines[0][..2], [300.0, 200.0]);
    assert_eq!(lines[lines.len() - 1][2..4], [340.0, 230.0]);
    app.pointer_up(340.0, 230.0);
    glide(&mut app, 60);
    assert_eq!(app.state.active_page_id(), 2);
    assert_eq!(app.state.page().strokes().len(), 1);
    assert!(app.state.pages()[0].strokes().is_empty());
    assert!(on_screen(&app, "clip-ink-0") && !on_screen(&app, "live"));
}

#[test]
fn rapid_switching_and_reversing_ends_on_one_layer() {
    let mut app = app();
    app.update(|c, _| {
        c.add_page();
        c.add_page();
        c.select_page(1);
    });
    app.pointer_down(100.0, 100.0);
    app.pointer_up(100.0, 100.0);
    glide(&mut app, 4);
    for id in [1, 3, 2, 3, 1, 2, 1, 3] {
        app.update(|c, _| c.select_page(id));
        glide(&mut app, 3);
    }
    glide(&mut app, 120);
    assert!(shows(&app, 3));
    for old in ["morph-old", "morph-new"] {
        assert!(!on_screen(&app, old), "{old} stayed behind");
    }
    assert!(!on_screen(&app, "morph"));
    // Page 1's ink is still page 1's.
    assert_eq!(app.state.pages()[0].strokes().len(), 1);
    assert!(
        app.state.pages()[1].strokes().is_empty() && app.state.pages()[2].strokes().is_empty()
    );
}

#[test]
fn reduced_motion_switches_at_once() {
    let mut app = app();
    app.set_system_reduced_motion(true);
    app.frame(1.0 / 60.0);
    app.update(|c, _| c.add_page());
    app.frame(1.0 / 60.0);
    assert!(!on_screen(&app, "morph") && shows(&app, 2));
}

fn click_key(app: &mut Runtime<Canvas>, key: &str) {
    let (x, y) = app
        .find(key)
        .unwrap_or_else(|| panic!("missing element {key}"));
    app.pointer_move(x, y);
    app.pointer_down(x, y);
    app.pointer_up(x, y);
    app.frame(1.0 / 60.0);
}

fn zoom_text(app: &Runtime<Canvas>) -> String {
    app.elements()
        .into_iter()
        .find(|el| el.text.is_some())
        .and_then(|el| el.text)
        .expect("zoom percentage text")
}

#[test]
fn selection_glides_between_fixed_tools_and_reverses() {
    let mut app = app();
    let x = |app: &Runtime<Canvas>, key| app.presented(key).unwrap().0[0];
    let pen = x(&app, "tool-pencil");
    let hand = x(&app, "tool-hand");
    assert_eq!(x(&app, "tool-selection"), pen);
    click_key(&mut app, "tool-hand");
    app.frame(0.06);
    let mid = x(&app, "tool-selection");
    assert!(pen < mid && mid < hand, "{pen} {mid} {hand}");
    assert_eq!(x(&app, "tool-hand"), hand);
    click_key(&mut app, "tool-pencil");
    for _ in 0..40 {
        app.frame(1.0 / 60.0);
    }
    assert_eq!(x(&app, "tool-selection"), pen);
    app.set_system_reduced_motion(true);
    click_key(&mut app, "tool-hand");
    assert_eq!(x(&app, "tool-selection"), hand);
}

#[test]
fn toolbar_defaults_to_pen_and_switches_to_hand_for_primary_pan() {
    let mut app = app();
    assert_eq!(app.state.tool, Tool::Pencil);
    assert_eq!(zoom_text(&app), "100%");

    app.pointer_move(200.0, 200.0);
    assert_eq!(app.cursor(), Cursor::Crosshair);

    click_key(&mut app, "tool-hand");
    assert_eq!(app.state.tool, Tool::Hand);
    app.pointer_move(200.0, 200.0);
    assert_eq!(app.cursor(), Cursor::Grab);

    let grabbed = world(&app.state, [200.0, 200.0]);
    app.pointer_down(200.0, 200.0);
    app.pointer_move(250.0, 230.0);
    app.frame(1.0 / 60.0);
    assert_eq!(app.cursor(), Cursor::Grabbing);
    assert_near(world(&app.state, [250.0, 230.0]), grabbed);
    app.pointer_up(270.0, 240.0);
    app.frame(1.0 / 60.0);
    assert_eq!(app.cursor(), Cursor::Grab);
    assert_near(world(&app.state, [270.0, 240.0]), grabbed);
    assert!(app.state.page().strokes().is_empty() && app.state.live.is_none());

    click_key(&mut app, "tool-pencil");
    assert_eq!(app.state.tool, Tool::Pencil);
    app.pointer_move(200.0, 200.0);
    assert_eq!(app.cursor(), Cursor::Crosshair);
    app.pointer_down(200.0, 200.0);
    app.pointer_move(240.0, 210.0);
    app.pointer_up(240.0, 210.0);
    app.frame(1.0 / 60.0);
    assert_eq!(app.state.page().strokes().len(), 1);
}

#[test]
fn zoom_controls_anchor_viewport_center_and_respect_bounds() {
    let mut app = app();
    let center = [400.0, 300.0];
    let before = world(&app.state, center);

    click_key(&mut app, "zoom-in");
    assert!((app.state.zoom() - app_settings::get(Set::ZoomStep)).abs() < 1e-6);
    assert_eq!(zoom_text(&app), "120%");
    assert_near(world(&app.state, center), before);

    click_key(&mut app, "zoom-out");
    assert!((app.state.zoom() - 1.0).abs() < 1e-6);
    assert_eq!(zoom_text(&app), "100%");
    assert_near(world(&app.state, center), before);

    // Drive to MAX_ZOOM and verify zoom-in becomes disabled without drifting.
    app.wheel_event(WheelEvent::new(0.0, 1e6).at(center[0], center[1]));
    glide(&mut app, 90);
    assert_eq!(app.state.zoom(), MAX_ZOOM);
    assert_eq!(zoom_text(&app), "2000%");
    let origin_at_max = app.state.page().origin;
    click_key(&mut app, "zoom-in");
    assert_eq!(app.state.zoom(), MAX_ZOOM);
    assert_eq!(app.state.page().origin, origin_at_max);
    assert!(app.state.page().strokes().is_empty());

    // Drive to MIN_ZOOM and verify zoom-out becomes disabled without drifting.
    app.wheel_event(WheelEvent::new(0.0, -1e6).at(center[0], center[1]));
    glide(&mut app, 90);
    assert_eq!(app.state.zoom(), MIN_ZOOM);
    assert_eq!(zoom_text(&app), "5%");
    let origin_at_min = app.state.page().origin;
    click_key(&mut app, "zoom-out");
    assert_eq!(app.state.zoom(), MIN_ZOOM);
    assert_eq!(app.state.page().origin, origin_at_min);
    assert!(app.state.page().strokes().is_empty());
}

#[test]
fn toolbar_blocks_bleed_through_without_blocking_canvas_beside_it() {
    let mut app = app();
    let bar = app.presented("toolbar").unwrap().0;
    let padding_pt = [bar[0] + 2.0, bar[1] + bar[3] * 0.5];
    let readout_pt = app.find("zoom-level").unwrap();
    let divider_pt = app.find("toolbar-divider").unwrap();
    let start_origin = app.state.page().origin;
    let start_zoom = app.state.zoom();

    // Primary drags, middle/right drags, wheel and pinch on toolbar surfaces never affect canvas.
    for ([x, y], cursor) in [
        (padding_pt, Cursor::Default),
        ([readout_pt.0, readout_pt.1], Cursor::Pointer),
        ([divider_pt.0, divider_pt.1], Cursor::Default),
    ] {
        app.pointer_move(x, y);
        assert_eq!(app.cursor(), cursor);
        app.pointer_down(x, y);
        app.pointer_move(x + 25.0, y - 10.0);
        app.pointer_up(x + 25.0, y - 10.0);
        for button in [PointerButton::Middle, PointerButton::Secondary] {
            app.button_down(x, y, button);
            app.pointer_move(x + 25.0, y - 10.0);
            app.button_up(x + 25.0, y - 10.0, button);
        }
        app.wheel_event(WheelEvent::new(15.0, 120.0).at(x, y));
        app.magnify_event(MagnifyEvent::new(0.4).at(x, y));
        app.frame(1.0 / 60.0);
    }
    assert!(app.state.page().strokes().is_empty() && app.state.live.is_none());
    assert_eq!(app.state.page().origin, start_origin);
    assert_eq!(app.state.zoom(), start_zoom);

    // Even while in Hand mode, dragging on toolbar padding or buttons does not pan.
    click_key(&mut app, "tool-hand");
    app.pointer_down(padding_pt[0], padding_pt[1]);
    app.pointer_move(padding_pt[0] + 40.0, padding_pt[1] - 20.0);
    app.pointer_up(padding_pt[0] + 40.0, padding_pt[1] - 20.0);
    app.frame(1.0 / 60.0);
    assert_eq!(app.state.page().origin, start_origin);

    // Dragging on the canvas right beside the toolbar still works normally.
    click_key(&mut app, "tool-pencil");
    let beside = [bar[0] - 24.0, bar[1] + bar[3] * 0.5];
    app.pointer_down(beside[0], beside[1]);
    app.pointer_move(beside[0] - 40.0, beside[1] - 20.0);
    app.pointer_up(beside[0] - 40.0, beside[1] - 20.0);
    app.frame(1.0 / 60.0);
    assert_eq!(app.state.page().strokes().len(), 1);
}

#[test]
fn toolbar_keeps_cursor_accessibility_and_keyboard_focus_working() {
    let mut app = app();
    for key in [
        "tool-pencil",
        "tool-hand",
        "zoom-out",
        "zoom-in",
        "zoom-level",
    ] {
        let (x, y) = app.find(key).unwrap();
        app.pointer_move(x, y);
        assert_eq!(app.cursor(), Cursor::Pointer, "{key}");
    }
    let (x, y) = app.find("toolbar-divider").unwrap();
    app.pointer_move(x, y);
    assert_eq!(app.cursor(), Cursor::Default);

    // Keyboard focus and activation via Tab + Space / Enter.
    let tab = rune::KeyEvent {
        key: rune::Key::Tab,
        mods: Default::default(),
    };
    let space = rune::KeyEvent {
        key: rune::Key::Text(" ".into()),
        mods: Default::default(),
    };
    app.key(tab.clone());
    app.frame(1.0 / 60.0);
    assert_eq!(app.presented_focus_key(), Some("tool-pencil"));
    for key in [
        "tool-eraser",
        "tool-text",
        "tool-shapes",
        "tool-math",
        "tool-data",
        "mind-map",
        "tool-select",
        "tool-hand",
    ] {
        app.key(tab.clone());
        app.frame(1.0 / 60.0);
        assert_eq!(app.presented_focus_key(), Some(key));
    }
    app.key(space.clone());
    app.frame(1.0 / 60.0);
    assert_eq!(app.state.tool, Tool::Hand);
    app.key(tab.clone());
    app.frame(1.0 / 60.0);
    assert_eq!(app.presented_focus_key(), Some("tool-laser"));
    // There is nothing to undo or redo yet.
    app.key(tab.clone());
    app.frame(1.0 / 60.0);
    assert_eq!(app.presented_focus_key(), Some("zoom-out"));
    app.key(tab.clone());
    app.frame(1.0 / 60.0);
    assert_eq!(app.presented_focus_key(), Some("zoom-level"));
    app.key(tab);
    app.frame(1.0 / 60.0);
    assert_eq!(app.presented_focus_key(), Some("zoom-in"));
    app.key(space);
    app.frame(1.0 / 60.0);
    assert!((app.state.zoom() - app_settings::get(Set::ZoomStep)).abs() < 1e-6);

    let a11y_bar = app
        .elements()
        .into_iter()
        .find(|el| el.key.as_deref() == Some("toolbar"))
        .expect("toolbar element");
    assert_eq!(a11y_bar.role, "toolbar");
    assert_eq!(a11y_bar.label.as_deref(), Some("Canvas tools"));

    for (key, label) in [
        ("tool-pencil", "Pencil"),
        ("tool-hand", "Hand"),
        ("zoom-out", "Zoom out"),
        ("zoom-in", "Zoom in"),
    ] {
        let el = app
            .elements()
            .into_iter()
            .find(|el| el.key.as_deref() == Some(key))
            .unwrap_or_else(|| panic!("missing {key}"));
        assert_eq!(el.label.as_deref(), Some(label));
    }
}

#[test]
fn switching_tool_mid_drag_keeps_active_operation_and_finishes_cleanly() {
    let mut app = app();
    let start_origin = app.state.page().origin;
    app.pointer_down(150.0, 150.0);
    app.pointer_move(210.0, 170.0);
    app.frame(1.0 / 60.0);
    assert!(app.state.live.is_some());

    // Switching to Hand mid-stroke must finish drawing instead of panning or stranding live ink.
    app.update(|c, _| c.set_tool(Tool::Hand));
    app.pointer_move(260.0, 190.0);
    app.pointer_up(280.0, 200.0);
    app.frame(1.0 / 60.0);
    assert!(app.state.live.is_none());
    assert_eq!(app.state.page().strokes().len(), 1);
    assert_eq!(app.state.page().origin, start_origin);
    assert_eq!(app.state.drag_mode, None);

    // Next primary drag uses Hand to pan; switching back to Pen mid-pan keeps panning.
    let grabbed = world(&app.state, [200.0, 200.0]);
    app.pointer_move(200.0, 200.0);
    app.pointer_down(200.0, 200.0);
    app.pointer_move(230.0, 210.0);
    app.frame(1.0 / 60.0);
    app.update(|c, _| c.set_tool(Tool::Pencil));
    app.pointer_move(260.0, 220.0);
    app.pointer_up(260.0, 220.0);
    app.frame(1.0 / 60.0);
    assert_near(world(&app.state, [260.0, 220.0]), grabbed);
    assert_eq!(app.state.page().strokes().len(), 1);
    assert_eq!(app.state.drag_mode, None);
}

#[test]
fn toolbar_stays_centered_and_fits_narrow_windows() {
    for (w, h) in [
        (1200.0, 800.0),
        (480.0, 320.0),
        (260.0, 480.0),
        (220.0, 400.0),
    ] {
        let mut app = app();
        app.set_viewport((w, h), 1.0);
        glide(&mut app, 60);
        let bar = app.presented("toolbar").unwrap().0;
        assert!(bar[0] >= 0.0, "{w}x{h}: left clipped {bar:?}");
        assert!(bar[0] + bar[2] <= w + 0.5, "{w}x{h}: right clipped {bar:?}");
        assert!(
            bar[1] >= 0.0 && bar[1] + bar[3] < h,
            "{w}x{h}: vertical {bar:?}"
        );
        let center_diff = ((bar[0] + bar[2] * 0.5) - w * 0.5).abs();
        assert!(center_diff <= 1.0, "{w}x{h}: off-center by {center_diff}");
        for key in [
            "tool-pencil",
            "tool-hand",
            "undo",
            "redo",
            "zoom-out",
            "zoom-level",
            "zoom-in",
        ] {
            let Some((rect, _)) = app.presented(key) else {
                assert!(key.starts_with("zoom-") && key != "zoom-level", "{key}");
                continue;
            };
            assert!(
                rect[0] >= bar[0] - 0.5 && rect[0] + rect[2] <= bar[0] + bar[2] + 0.5,
                "{w}x{h}: {key} overflows toolbar {rect:?} vs {bar:?}"
            );
        }
    }
}

/// A page with edges, 200 by 100, its sheet's corner at the start of the board.
fn small_sheet(app: &mut Runtime<Canvas>) -> [f32; 4] {
    app.update(|c, _| {
        c.set_paper(Paper {
            infinite: false,
            size: [200.0, 100.0],
            ..Paper::default()
        })
    });
    glide(app, 60);
    app.presented("sheet").unwrap().0
}

#[test]
fn ink_starts_only_on_the_sheet_and_a_press_beside_it_pans() {
    let mut app = app();
    let [x, y, w, h] = small_sheet(&mut app);
    app.pointer_move(x + w / 2.0, y + h / 2.0);
    assert_eq!(app.cursor(), Cursor::Crosshair);
    draw_line(&mut app, [x + 20.0, y + 20.0], [x + w + 80.0, y + h + 40.0]);
    assert_eq!(app.state.page().strokes().len(), 1);
    assert!(app.state.ink_past_edge(), "kept, though it does not show");
    let clip = app.presented("clip-ink-0").unwrap().0;
    assert!(clip[0] >= x && clip[0] + clip[2] <= x + w, "{clip:?}");
    assert!(clip[1] >= y && clip[1] + clip[3] <= y + h, "{clip:?}");

    let beside = [x - 40.0, y + 10.0];
    app.pointer_move(beside[0], beside[1]);
    assert_eq!(app.cursor(), Cursor::Grab);
    let origin = app.state.page().origin;
    draw_line(&mut app, beside, [beside[0] + 30.0, beside[1]]);
    assert_eq!(app.state.page().strokes().len(), 1);
    assert_eq!(app.state.page().origin, [origin[0] + 30.0, origin[1]]);

    app.update(|c, _| c.fit_page_to_ink());
    assert!(!app.state.ink_past_edge());
    app.update(|c, _| c.undo());
    assert_eq!(app.state.paper().size, [200.0, 100.0]);
}

#[test]
fn saving_to_all_pages_is_one_edit_and_new_pages_follow() {
    let mut app = app();
    draw_line(&mut app, [600.0, 500.0], [640.0, 520.0]);
    app.update(|c, _| {
        c.add_page();
        c.add_page();
    });
    assert!(app.state.saved_to_all());
    small_sheet(&mut app);
    assert!(!app.state.saved_to_all());
    app.update(|c, _| c.save_to_all());
    assert!(app.state.saved_to_all() && app.state.active_page_id() == 3);
    // Each sheet lies around its own page's ink.
    let first = &app.state.pages()[0];
    let [l, t, r, b] = first.paper.sheet().unwrap();
    let ink = object::extent(&first.objects).unwrap();
    assert!(l < ink[0] && t < ink[1] && r > ink[2] && b > ink[3]);

    app.update(|c, _| c.add_page());
    assert_eq!(app.state.paper().size, [200.0, 100.0]);
    app.update(|c, _| {
        c.undo();
        c.undo();
    });
    assert!(app.state.pages()[0].paper.infinite && app.state.pages()[1].paper.infinite);
    assert!(
        !app.state.pages()[2].paper.infinite,
        "only the saving is undone"
    );
    assert!(app.state.template.infinite);
    app.update(|c, _| c.redo());
    assert!(app.state.saved_to_all());
}

#[test]
fn a_dragged_setting_is_one_edit_and_a_cancelled_one_is_none() {
    let mut app = app();
    let with = |weight: f64| Paper {
        weight,
        ..Paper::default()
    };
    app.update(|c, _| {
        for weight in [1.25, 1.5, 2.0] {
            c.try_paper(with(weight));
        }
        c.drop_paper();
    });
    assert!(*app.state.paper() == Paper::default() && !app.state.can_undo());
    app.update(|c, _| {
        for weight in [1.25, 1.5, 2.0] {
            c.try_paper(with(weight));
        }
        // Undo mid-drag takes back the drag.
        c.undo();
    });
    assert_eq!(*app.state.paper(), Paper::default());
    app.update(|c, _| c.redo());
    assert_eq!(*app.state.paper(), with(2.0));
}

#[test]
fn a_page_change_carries_the_paper_and_the_ink_colour_along() {
    let mut app = app();
    app.update(|c, _| {
        c.set_paper(Paper {
            color: None,
            ..Paper::default()
        });
    });
    glide(&mut app, 80);
    let dark = app.state.ink_color();
    app.update(|c, _| {
        c.add_page();
        c.set_paper(Paper {
            color: Some(0xffffff),
            ..Paper::default()
        });
        c.select_page(1);
    });
    glide(&mut app, 80);
    assert!(app.state.tide.is_none());
    app.update(|c, _| c.select_page(2));
    glide(&mut app, 20);
    assert!(app.state.tide.is_some());
    let mid = app.state.ink_color().luminance();
    let light = app.state.paper().ink(&app.state.theme).luminance();
    assert!(light < mid && mid < dark.luminance(), "{mid}");
    glide(&mut app, 60);
    assert!(app.state.tide.is_none());

    app.set_system_reduced_motion(true);
    app.frame(1.0 / 60.0);
    app.update(|c, _| c.select_page(1));
    assert!(
        app.state.tide.is_none(),
        "nothing moves with reduced motion"
    );
}

/// Presses the board's keys the way the window does.
fn type_key(app: &mut Runtime<Canvas>, key: rune::Key, mods: rune::Mods) {
    app.hooks.on_key_capture = Some(crate::commands::shortcuts::press);
    app.key(rune::KeyEvent { key, mods });
    glide(app, 2);
}

fn words(app: &Runtime<Canvas>, i: usize) -> String {
    match &app.state.objects()[i].body {
        object::Body::Text(text) => text.words.clone(),
        object::Body::Shape(shape) => shape.words.clone(),
        _ => String::new(),
    }
}

#[test]
fn a_text_box_is_typed_and_edited_in_place() {
    let mut app = app();
    let none = rune::Mods::NONE;
    app.update(|c, _| c.set_tool(Tool::Text));
    app.pointer_down(300.0, 200.0);
    app.pointer_up(300.0, 200.0);
    glide(&mut app, 4);
    assert!(app.state.editing.is_some());
    for letter in ["s", "h", "e"] {
        type_key(&mut app, rune::Key::Text(letter.into()), none);
    }
    assert_eq!(app.state.tool(), Tool::Text, "letters are not shortcuts");
    type_key(&mut app, rune::Key::Escape, none);
    assert!(app.state.editing.is_none());
    assert_eq!(
        (app.state.objects().len(), words(&app, 0)),
        (1, "she".into())
    );

    // One step takes all of it back, and an empty box leaves nothing.
    app.update(|c, _| c.undo());
    assert!(app.state.objects().is_empty());
    app.update(|c, _| c.redo());
    assert_eq!(words(&app, 0), "she");
    app.pointer_down(500.0, 300.0);
    app.pointer_up(500.0, 300.0);
    glide(&mut app, 4);
    type_key(&mut app, rune::Key::Escape, none);
    assert_eq!(app.state.objects().len(), 1);

    // A double click opens it again with the Selector.
    app.update(|c, _| c.set_tool(Tool::Select));
    let at = app.state.objects()[0].frame.center;
    let (origin, _) = app.state.camera();
    let [x, y] = [0, 1].map(|i| (origin[i] + at[i]) as f32);
    for _ in 0..2 {
        app.pointer_down(x, y);
        app.pointer_up(x, y);
    }
    glide(&mut app, 4);
    assert!(app.state.editing.is_some());
}

#[test]
fn some_words_get_a_look_of_their_own() {
    let mut app = app();
    app.update(|c, _| c.set_tool(Tool::Text));
    app.pointer_down(300.0, 300.0);
    app.pointer_up(300.0, 300.0);
    glide(&mut app, 4);
    for letter in ["a", "b", "c", "d"] {
        type_key(&mut app, rune::Key::Text(letter.into()), rune::Mods::NONE);
    }
    assert!(app.presented("words-bar").is_none(), "nothing is selected");
    // The last two letters.
    type_key(&mut app, rune::Key::Left, rune::Mods::SHIFT);
    type_key(&mut app, rune::Key::Left, rune::Mods::SHIFT);
    let press = |app: &mut Runtime<Canvas>, key: &str| {
        let (x, y) = app.find(key).unwrap_or_else(|| panic!("no {key}"));
        app.pointer_down(x, y);
        app.pointer_up(x, y);
        glide(app, 4);
    };
    press(&mut app, "words-back-f2cf4a");
    press(&mut app, "words-bold");
    assert!(app.state.editing.is_some(), "the words stay selected");
    let style = |app: &Runtime<Canvas>, from: usize, to: usize| {
        let object::Body::Text(text) = &app.state.objects()[0].body else {
            panic!("a text");
        };
        text.parts.common(from, to)
    };
    assert_eq!(style(&app, 2, 4).back, Some(0xf2cf4a));
    assert!(style(&app, 2, 4).bold && !style(&app, 0, 2).bold);
    // Typing over them keeps the look, and all of it is one step.
    type_key(&mut app, rune::Key::Text("é".into()), rune::Mods::NONE);
    assert_eq!(
        (words(&app, 0), style(&app, 2, 4).bold),
        ("abé".into(), true)
    );
    type_key(&mut app, rune::Key::Escape, rune::Mods::NONE);
    app.update(|c, _| c.undo());
    assert!(app.state.objects().is_empty());
}

#[test]
fn the_eraser_outlines_what_it_takes_at_any_size() {
    let mut app = app();
    app.pointer_move(400.0, 200.0);
    glide(&mut app, 2);
    assert!(!on_screen(&app, "eraser-outline"));
    app.update(|c, _| c.set_tool(Tool::Eraser));
    glide(&mut app, 2);
    assert!(on_screen(&app, "eraser-outline"));
    // The smallest one too, with the pointer still there to find it by.
    app.update(|c, _| c.kit.now.eraser.look.size = 2.0);
    glide(&mut app, 2);
    assert!(on_screen(&app, "eraser-outline"));
    assert_ne!(app.cursor(), Cursor::Hidden);
    app.update(|c, _| c.kit.now.eraser.mode = tools::EraserMode::Area);
    glide(&mut app, 2);
    assert!(!on_screen(&app, "eraser-outline"));
    app.update(|c, _| {
        c.kit.now.eraser.mode = tools::EraserMode::Object;
        c.kit.now.eraser.outline = false;
    });
    glide(&mut app, 2);
    assert!(!on_screen(&app, "eraser-outline"));
}

#[test]
fn erasing_cuts_or_takes_in_one_step() {
    let mut app = app();
    draw_line(&mut app, [300.0, 200.0], [500.0, 200.0]);
    app.update(|c, _| c.set_tool(Tool::Eraser));
    draw_line(&mut app, [400.0, 150.0], [400.0, 250.0]);
    assert_eq!(app.state.objects()[0].cuts.len(), 1);
    app.update(|c, _| c.undo());
    assert!(app.state.objects()[0].cuts.is_empty());

    app.update(|c, _| c.kit.now.eraser.mode = tools::EraserMode::Object);
    draw_line(&mut app, [400.0, 150.0], [400.0, 250.0]);
    assert!(app.state.objects().is_empty());
    app.update(|c, _| c.undo());
    assert_eq!(app.state.objects().len(), 1);
}

/// A white picture of 40 by 20 pixels, as a file.
fn png() -> rune::ClipboardImage {
    rune::ClipboardImage::from_rgba(40, 20, &[255; 40 * 20 * 4]).unwrap()
}

/// Frames until every picture on its way is there.
fn load(app: &mut Runtime<Canvas>) {
    glide(app, 4);
    for l in &app.state.loading {
        let _ = l.wait();
    }
    glide(app, 4);
    assert!(app.state.loading.is_empty());
}

#[test]
fn pictures_and_words_are_pasted_from_other_programs() {
    let mut app = app();
    let clipboard = rune::clipboard::memory();
    app.use_clipboard(&clipboard);
    let ctrl = rune::Mods {
        cmd: true,
        ..rune::Mods::NONE
    };
    let kinds = |app: &Runtime<Canvas>| -> Vec<Kind> {
        app.state.objects().iter().map(|o| o.kind()).collect()
    };
    clipboard.set_content(rune::ClipboardContent::new("").with_image(png()));
    type_key(&mut app, rune::Key::Command('v'), ctrl);
    load(&mut app);
    assert_eq!(kinds(&app), [Kind::Image]);
    let first = app.state.objects()[0].clone();
    assert_eq!(first.frame.size, [40.0, 20.0]);
    assert_eq!(
        (app.state.tool(), app.state.selection.clone()),
        (Tool::Select, vec![first.id])
    );

    // Copied here, it comes back as the object it is.
    type_key(&mut app, rune::Key::Command('c'), ctrl);
    glide(&mut app, 2);
    type_key(&mut app, rune::Key::Command('v'), ctrl);
    glide(&mut app, 4);
    assert_eq!(kinds(&app), [Kind::Image; 2]);
    assert!(app.state.loading.is_empty(), "nothing was decoded again");
    app.update(|c, _| c.undo());
    assert_eq!(kinds(&app), [Kind::Image]);

    clipboard.set_text("From elsewhere\r\nin two lines");
    type_key(&mut app, rune::Key::Command('v'), ctrl);
    glide(&mut app, 4);
    assert_eq!(kinds(&app), [Kind::Image, Kind::Text]);
    assert_eq!(words(&app, 1), "From elsewhere\nin two lines");
}

#[test]
fn a_picture_of_the_page_is_copied_and_pasted() {
    let mut app = app();
    let clipboard = rune::clipboard::memory();
    app.use_clipboard(&clipboard);
    app.update(|c, tx| {
        c.keep(Stroke::new([10.0, 10.0], None, 4.0, 0.0), 1);
        clipboard::copy_page(c, tx);
    });
    for _ in 0..500 {
        glide(&mut app, 1);
        if app.state.said().is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let said = app.state.said().unwrap();
    assert!(said.starts_with("Copied “Page 1”"), "{said}");
    let ctrl = rune::Mods {
        cmd: true,
        ..rune::Mods::NONE
    };
    type_key(&mut app, rune::Key::Command('v'), ctrl);
    load(&mut app);
    assert_eq!(app.state.objects().last().unwrap().kind(), Kind::Image);
}

#[test]
fn a_file_that_is_no_picture_is_said_and_leaves_the_page_alone() {
    let mut app = app();
    app.update(|c, _| image::take(c, b"nonsense".to_vec(), "holiday.png".into(), None));
    load(&mut app);
    assert!(app.state.objects().is_empty());
    assert!(app.state.said().unwrap().contains("holiday.png"));
    assert!(app.state.deleted().is_none());
    assert!(app.presented("said").is_some());
}

#[test]
fn picture_files_are_read_beside_the_board_and_can_be_given_up() {
    let folder = std::env::temp_dir().join(format!("mugen-pictures-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let good = folder.join("good.png");
    std::fs::write(&good, png().png()).unwrap();
    let all = [good.clone(), folder.join("gone.png")];
    let mut app = app();
    app.update(|c, _| {
        image::take_files(c, &all, None);
        assert_eq!(image::called(c).as_deref(), Some("2 pictures"));
    });
    for _ in 0..500 {
        glide(&mut app, 1);
        if app.state.loading.is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(app.state.objects().len(), 1);
    assert!(app.state.said().unwrap().contains("gone.png"));

    // One that takes long says so, and giving up on it leaves the board alone.
    app.update(|c, _| {
        c.dismiss_notice();
        image::take(c, png().png().to_vec(), "slow.png".into(), None);
        image::stall(c);
    });
    glide(&mut app, 60);
    assert!(app.presented("importing").is_some());
    click(&mut app, "importing-cancel");
    assert!(app.state.loading.is_empty() && app.state.objects().len() == 1);
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn a_picture_is_cropped_by_its_corners_after_a_double_click() {
    let mut app = app();
    app.update(|c, _| {
        let at = Some(c.world([400.0, 250.0]));
        image::take(c, png().png().to_vec(), "a.png".into(), at);
    });
    load(&mut app);
    // Larger, so the handles have room, and in the proportions it had.
    app.update(|c, _| c.kit.now.select.snap = false);
    draw_line(&mut app, [420.0, 260.0], [580.0, 400.0]);
    let size = app.state.objects()[0].frame.size;
    assert!(
        size[0] > 120.0 && (size[0] / size[1] - 2.0).abs() < 1e-6,
        "{size:?}"
    );
    let screen = |app: &Runtime<Canvas>, x: f64, y: f64| {
        let frame = app.state.objects()[0].frame;
        let at = [
            frame.center[0] + x * frame.size[0],
            frame.center[1] + y * frame.size[1],
        ];
        app.state.board_view().point(at)
    };
    let middle = screen(&app, 0.0, 0.0);
    for _ in 0..2 {
        app.pointer_down(middle[0], middle[1]);
        app.pointer_up(middle[0], middle[1]);
    }
    glide(&mut app, 2);
    assert!(app.state.cropping.is_some() && app.presented("crop-ghost").is_some());
    let (from, to) = (screen(&app, 0.5, 0.0), screen(&app, 0.25, 0.0));
    draw_line(&mut app, from, to);
    let crop = |app: &Runtime<Canvas>| match &app.state.objects()[0].body {
        object::Body::Image(image) => image.look.crop(),
        _ => panic!("a picture"),
    };
    assert!((crop(&app)[2] - 25.0).abs() < 1.0, "{:?}", crop(&app));
    assert!((app.state.objects()[0].frame.size[0] / size[0] - 0.75).abs() < 0.01);
    // The picture slides under the crop, as far as it goes.
    let (from, to) = (screen(&app, 0.0, 0.0), screen(&app, -3.0, 0.0));
    draw_line(&mut app, from, to);
    assert!((crop(&app)[0] - 25.0).abs() < 1.0 && crop(&app)[2].abs() < 1e-6);
    type_key(&mut app, rune::Key::Enter, rune::Mods::NONE);
    assert!(app.presented("crop-ghost").is_none());
    app.update(|c, _| {
        c.undo();
        c.undo();
    });
    assert_eq!(
        (crop(&app), app.state.objects()[0].frame.size),
        ([0.0; 4], size)
    );
}

/// What the cells of an object say, with tabs between them.
fn cells(app: &Runtime<Canvas>, i: usize) -> String {
    match &app.state.objects()[i].body {
        object::Body::Data(data) => data.tabbed(),
        _ => panic!("a table or chart"),
    }
}

fn write(app: &mut Runtime<Canvas>, words: &str) {
    type_key(app, rune::Key::Text(words.into()), rune::Mods::NONE);
}

fn click(app: &mut Runtime<Canvas>, key: &str) {
    let ([x, y, w, h], _) = app.presented(key).unwrap_or_else(|| panic!("no {key}"));
    app.pointer_down(x + w / 2.0, y + h / 2.0);
    app.pointer_up(x + w / 2.0, y + h / 2.0);
    glide(app, 20);
}

#[test]
fn a_table_is_dragged_out_and_filled_with_the_keyboard() {
    let mut app = app();
    app.update(|c, _| {
        c.set_tool(Tool::Data);
        (c.kit.now.data.rows, c.kit.now.data.cols) = (2.0, 2.0);
    });
    draw_line(&mut app, [200.0, 200.0], [500.0, 340.0]);
    let size = app.state.objects()[0].frame.size;
    assert!(
        (size[0] - 300.0).abs() < 1.0 && (size[1] - 140.0).abs() < 1.0,
        "{size:?}"
    );
    assert_eq!(app.state.tool(), Tool::Select);
    assert!(app.presented("cell-bar").is_some(), "typing starts at once");
    let (tab, none) = (rune::Key::Tab, rune::Mods::NONE);
    for words in ["Name", "Age", "Ada"] {
        write(&mut app, words);
        type_key(&mut app, tab.clone(), none);
    }
    write(&mut app, "36");
    assert_eq!(cells(&app, 0), "Name\tAge\nAda\t36");
    type_key(&mut app, tab.clone(), rune::Mods::SHIFT);
    write(&mut app, "Eve");
    type_key(&mut app, tab.clone(), none);
    // Past the last cell there is a new row.
    type_key(&mut app, tab, none);
    write(&mut app, "Bo");
    assert_eq!(cells(&app, 0), "Name\tAge\nEve\t36\nBo\t");
    type_key(&mut app, rune::Key::Escape, none);
    assert!(app.state.editing.is_none());
    glide(&mut app, 60);
    assert!(app.presented("cell-bar").is_none());
    app.update(|c, _| c.undo());
    assert_eq!(cells(&app, 0), "\t\n\t", "one step for all that was typed");
    app.update(|c, _| c.undo());
    assert!(app.state.objects().is_empty());
}

#[test]
fn a_copied_spreadsheet_becomes_a_table_and_fills_one() {
    let mut app = app();
    let clipboard = rune::clipboard::memory();
    app.use_clipboard(&clipboard);
    let ctrl = rune::Mods {
        cmd: true,
        ..rune::Mods::NONE
    };
    clipboard.set_text("a\tb\r\n1\t2\r\n");
    type_key(&mut app, rune::Key::Command('v'), ctrl);
    glide(&mut app, 4);
    assert_eq!(cells(&app, 0), "a\tb\n1\t2");
    let id = app.state.objects()[0].id;
    app.update(|c, tx| data::enter(c, id, None, tx));
    glide(&mut app, 2);
    type_key(&mut app, rune::Key::Tab, rune::Mods::NONE);
    glide(&mut app, 2);
    clipboard.set_text("x\ty\nz\tw");
    type_key(&mut app, rune::Key::Command('v'), ctrl);
    glide(&mut app, 4);
    assert_eq!(cells(&app, 0), "a\tx\ty\n1\tz\tw");
    assert_eq!(app.state.editing.as_ref().unwrap().edit.text, "x");
    assert_eq!(app.presented_focus_key(), Some(text::FIELD));
    app.update(|c, _| c.finish_editing());
    assert_eq!(cells(&app, 0), "a\tx\ty\n1\tz\tw");
    // Copied from here it is text for others.
    type_key(&mut app, rune::Key::Command('c'), ctrl);
    assert_eq!(*clipboard.text().unwrap(), "a\tx\ty\n1\tz\tw");
}

#[test]
fn columns_and_rows_are_added_sized_and_taken_away_with_the_pointer() {
    let mut app = app();
    app.update(|c, _| {
        let rows = ["a b", "1 2", "3 4"].map(|r| r.split(' ').map(str::to_owned).collect());
        data::table(c, rows.to_vec(), None);
    });
    glide(&mut app, 20);
    let frame = |app: &Runtime<Canvas>| app.state.objects()[0].frame;
    let start = frame(&app);
    click(&mut app, "data-add-col");
    assert_eq!(cells(&app, 0), "a\tb\t\n1\t2\t\n3\t4\t");
    assert!((frame(&app).size[0] / start.size[0] - 1.5).abs() < 0.01);
    let left = |f: object::frame::Frame| f.center[0] - f.size[0] / 2.0;
    assert!((left(frame(&app)) - left(start)).abs() < 1e-6);
    click(&mut app, "data-add-row");
    assert!(cells(&app, 0).ends_with("\n\t\t"));

    // The border after the first column.
    let now = frame(&app);
    let edge = [left(now) + now.size[0] / 3.0, now.center[1] - 8.0];
    let from = app.state.board_view().point(edge);
    draw_line(&mut app, from, [from[0] + 10.0, from[1]]);
    assert_eq!(frame(&app), now, "the table stays as wide");
    let wide = match &app.state.objects()[0].body {
        object::Body::Data(data) => data.cell_box([0, 0], now.size[0])[2],
        _ => 0.0,
    };
    assert!((wide - now.size[0] / 3.0 - 10.0).abs() < 0.5, "{wide}");

    // Double click on "4", then its row and column go.
    let at = app
        .state
        .board_view()
        .point([now.center[0], now.center[1] + now.size[1] / 8.0]);
    for _ in 0..2 {
        app.pointer_down(at[0], at[1]);
        app.pointer_up(at[0], at[1]);
    }
    glide(&mut app, 20);
    let open = app.state.editing.as_ref().unwrap();
    assert_eq!((open.edit.text.as_str(), open.cell), ("4", Some([2, 1])));
    let focus = |app: &Runtime<Canvas>| app.presented_focus_key().map(str::to_owned);
    let mut seen = vec![focus(&app)];
    click(&mut app, "cell-ColGone");
    seen.push(focus(&app));
    click(&mut app, "cell-RowGone");
    seen.push(focus(&app));
    assert_eq!(seen, vec![Some(text::FIELD.to_owned()); 3]);
    assert_eq!(cells(&app, 0), "a\t\n1\t\n\t");
    write(&mut app, "typed on");
    let open = app.state.editing.as_ref().map(|e| (&e.edit.text, e.cell));
    assert!(
        cells(&app, 0).ends_with("typed on"),
        "the field keeps the keyboard: {:?} {open:?}",
        app.presented_focus_key()
    );
}

#[test]
fn a_chart_is_placed_with_a_click_and_its_numbers_typed_in_a_sheet() {
    let mut app = app();
    app.update(|c, _| {
        c.set_tool(Tool::Data);
        c.kit.now.data.form = object::data::Form::Columns;
    });
    app.pointer_down(300.0, 260.0);
    app.pointer_up(300.0, 260.0);
    glide(&mut app, 20);
    assert_eq!(app.state.objects()[0].kind(), Kind::Data);
    assert!(app.state.editing.is_none());
    click(&mut app, "data-edit");
    assert!(app.presented("data-sheet").is_some());
    write(&mut app, "99");
    type_key(&mut app, rune::Key::Enter, rune::Mods::NONE);
    write(&mut app, "50");
    assert!(cells(&app, 0).contains("First\t99\t8\nSecond\t50\t13"));
    click(&mut app, "sheet-0-2");
    write(&mut app, "Costs");
    assert!(cells(&app, 0).starts_with("\tSeries 1\tCosts"));
    // The same numbers as another kind, through the settings.
    app.update(|c, _| {
        c.finish_editing();
        let kind = tools::field("data.kind").unwrap();
        c.set_tool_value(
            kind,
            &tools::Value::Pick(object::data::Form::Table as usize),
        );
        c.settle_tools();
    });
    glide(&mut app, 20);
    assert!(cells(&app, 0).starts_with("\tSeries 1\tCosts\nFirst\t99"));
    assert!(app.presented("data-add-row").is_some());
}

#[test]
fn a_pen_erases_with_its_button_whatever_the_tool() {
    let mut app = app();
    draw_line(&mut app, [300.0, 200.0], [500.0, 200.0]);
    let pen = rune::PointerMetrics::new().with_pressure(0.5);
    let mut stroke = |metrics: rune::PointerMetrics, x: f32| {
        let kind = rune::PointerKind::Pen;
        app.pointer_down_with(x, 150.0, kind, 3, Some(metrics));
        for y in [180.0, 210.0, 250.0] {
            app.pointer_move_with(x, y, kind, 3, Some(metrics));
            glide(&mut app, 1);
        }
        app.pointer_up_with(x, 250.0, kind, 3, Some(metrics));
        glide(&mut app, 2);
        (
            app.state.objects().len(),
            app.state.objects()[0].cuts.len(),
            app.state.tool(),
        )
    };
    assert_eq!(stroke(pen.with_barrel(true), 350.0), (1, 1, Tool::Pencil));
    assert_eq!(stroke(pen.with_eraser(true), 400.0), (1, 2, Tool::Pencil));
    assert_eq!(stroke(pen, 450.0), (2, 2, Tool::Pencil), "it draws again");
}

#[test]
fn the_selector_moves_scales_and_copies() {
    let mut app = app();
    app.update(|c, _| c.kit.now.select.snap = false);
    draw_line(&mut app, [300.0, 200.0], [400.0, 260.0]);
    app.update(|c, _| c.set_tool(Tool::Select));
    // Around it with a rectangle, then by its middle.
    draw_line(&mut app, [280.0, 180.0], [430.0, 290.0]);
    assert_eq!(app.state.selection.len(), 1);
    let bounds = |app: &Runtime<Canvas>, i: usize| app.state.objects()[i].frame.bounds(0.0);
    let before = bounds(&app, 0);
    draw_line(&mut app, [350.0, 230.0], [390.0, 250.0]);
    let moved = bounds(&app, 0);
    assert!(
        (moved[0] - before[0] - 40.0).abs() < 1e-6
            && (moved[1] - before[1] - 20.0).abs() < 1e-6
    );
    // By its lower right corner.
    let (origin, _) = app.state.camera();
    let corner = [0, 1].map(|i| (origin[i] + moved[i + 2]) as f32);
    draw_line(&mut app, corner, [corner[0] + 60.0, corner[1] + 30.0]);
    let scaled = bounds(&app, 0);
    assert!(
        (scaled[0] - moved[0]).abs() < 1e-3 && scaled[2] > moved[2] + 20.0,
        "{scaled:?}"
    );
    app.update(|c, _| c.undo());
    assert_eq!(bounds(&app, 0), moved);
    app.update(|c, _| c.undo());
    assert_eq!(bounds(&app, 0), before);

    let ctrl = rune::Mods {
        cmd: true,
        ..rune::Mods::NONE
    };
    app.use_clipboard(&rune::clipboard::memory());
    type_key(&mut app, rune::Key::Command('a'), ctrl);
    type_key(&mut app, rune::Key::Command('c'), ctrl);
    type_key(&mut app, rune::Key::Command('v'), ctrl);
    glide(&mut app, 4);
    assert_eq!(app.state.objects().len(), 2);
    type_key(&mut app, rune::Key::Delete, rune::Mods::NONE);
    assert_eq!(app.state.objects().len(), 1);
}

#[test]
fn a_freeform_is_clicked_point_by_point() {
    let mut app = app();
    app.update(|c, _| {
        c.set_tool(Tool::Shapes);
        c.kit.now.shapes.kind = "freeform".into();
    });
    for at in [
        [300.0, 200.0],
        [400.0, 200.0],
        [500.0, 420.0],
        [350.0, 300.0],
    ] {
        app.pointer_move(at[0], at[1]);
        app.pointer_down(at[0], at[1]);
        app.pointer_up(at[0], at[1]);
        glide(&mut app, 30);
    }
    // Undo takes back a corner, not an object.
    app.update(|c, _| c.undo());
    assert!(app.state.objects().is_empty() && !app.state.work.is_none());
    type_key(&mut app, rune::Key::Enter, rune::Mods::NONE);
    assert_eq!(app.state.objects().len(), 1);
    let [l, t, r, b] = app.state.objects()[0].frame.bounds(0.0);
    assert!((r - l - 200.0).abs() < 1.0 && (b - t - 220.0).abs() < 1.0);
}

#[test]
fn a_right_click_on_a_picture_opens_its_menu_and_a_right_drag_still_pans() {
    let mut app = app();
    app.update(|c, _| {
        let bytes = rune::encode_png_rgba8(40, 20, &[255; 40 * 20 * 4]).unwrap();
        image::take(c, bytes, "one.png".into(), Some([300.0, 300.0]));
    });
    load(&mut app);
    let at = |app: &Runtime<Canvas>| {
        let object = app.state.objects()[0].clone();
        app.state.board_view().point(object.frame.center)
    };
    let right = |app: &mut Runtime<Canvas>, from: [f32; 2], by: [f32; 2]| {
        app.pointer_move(from[0], from[1]);
        app.button_down(from[0], from[1], PointerButton::Secondary);
        if by != [0.0; 2] {
            app.pointer_move(from[0] + by[0], from[1] + by[1]);
        }
        app.button_up(from[0] + by[0], from[1] + by[1], PointerButton::Secondary);
        glide(app, 40);
    };
    app.update(|c, _| c.selection.clear());
    let from = at(&app);
    right(&mut app, from, [60.0, 40.0]);
    assert!(!on_screen(&app, "image-menu"));
    let now = at(&app);
    assert_eq!([now[0] - from[0], now[1] - from[1]], [60.0, 40.0]);
    assert!(app.state.selection.is_empty());
    // Beside the picture there is nothing to open one for.
    right(&mut app, [now[0] + 200.0, now[1]], [0.0; 2]);
    assert!(!on_screen(&app, "image-menu"));
    right(&mut app, now, [0.0; 2]);
    assert!(on_screen(&app, "image-menu"));
    assert_eq!(app.state.selection.len(), 1);
    assert_eq!(at(&app), now);

    let press = |app: &mut Runtime<Canvas>, key: &str| {
        let (x, y) = app.find(key).unwrap_or_else(|| panic!("no {key}"));
        app.pointer_down(x, y);
        app.pointer_up(x, y);
        glide(app, 40);
    };
    press(&mut app, "image-properties");
    assert!(on_screen(&app, "image-panel") && !on_screen(&app, "image-menu"));
    // One drag of a slider is one step, and the next picture keeps to the tool's own look.
    let look = |app: &Runtime<Canvas>| match &app.state.objects()[0].body {
        object::Body::Image(image) => image.look.clone(),
        _ => panic!("no picture"),
    };
    press(&mut app, "section-Adjust");
    let done = app.state.done.len();
    let [x, y, w, h] = app
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("set-image.brightness"))
        .unwrap()
        .rect;
    app.pointer_down(x + w * 0.5, y + h / 2.0);
    for part in [0.6, 0.7, 0.8] {
        app.pointer_move(x + w * part, y + h / 2.0);
        glide(&mut app, 1);
    }
    assert!(look(&app).brightness > 40.0, "while it is dragged");
    app.pointer_up(x + w * 0.8, y + h / 2.0);
    glide(&mut app, 2);
    assert_eq!(app.state.done.len(), done + 1);
    assert_eq!(app.state.kit.now.image.brightness, 0.0);
    press(&mut app, "image-reset");
    assert_eq!(look(&app), object::image::Look::default());
    app.update(|c, _| c.undo());
    assert!(look(&app).brightness > 40.0);
    app.update(|c, _| c.undo());
    assert_eq!(look(&app).brightness, 0.0);
    // It goes with the selection.
    app.update(|c, _| c.selection.clear());
    glide(&mut app, 40);
    assert!(!on_screen(&app, "image-panel"));
}

#[test]
fn a_sound_is_changed_from_its_menu_alone_and_can_be_undone() {
    let mut app = app();
    app.update(|c, _| {
        let sound = |x: f64| {
            let body = tools::audio::body(c, object::audio::sample());
            let frame = object::frame::Frame::around([x, 200.0, x + 170.0, 244.0]);
            Arc::new(Object::new(frame, body))
        };
        let both = vec![sound(40.0), sound(240.0)];
        c.selection = both.iter().map(|o| o.id).collect();
        c.set_tool(Tool::Select);
        c.commit_objects(both);
    });
    glide(&mut app, 2);
    let object = app.state.objects()[0].clone();
    let [x, y] = app.state.board_view().point(object.frame.center);
    app.pointer_move(x, y);
    app.button_down(x, y, PointerButton::Secondary);
    app.button_up(x, y, PointerButton::Secondary);
    glide(&mut app, 40);
    let press = |app: &mut Runtime<Canvas>, key: &str| {
        let (x, y) = app.find(key).unwrap_or_else(|| panic!("no {key}"));
        app.pointer_down(x, y);
        app.pointer_up(x, y);
        glide(app, 40);
    };
    press(&mut app, "speech-properties");
    assert_eq!(app.state.selection, [object.id]);
    for id in ["speed", "volume", "reverse", "looped"] {
        assert!(on_screen(&app, &format!("set-audio.{id}")), "{id}");
    }
    let done = app.state.done.len();
    press(&mut app, "set-audio.reverse");
    let reversed = |app: &Runtime<Canvas>| {
        let all = app.state.objects().iter();
        all.map(|o| o.sound().unwrap().look.reverse)
            .collect::<Vec<_>>()
    };
    assert_eq!(reversed(&app), [true, false]);
    assert_eq!(app.state.done.len(), done + 1);
    assert!(!app.state.kit.now.audio.reverse, "new ones stay as they were");
    app.update(|c, _| c.undo());
    assert_eq!(reversed(&app), [false, false]);
}

#[test]
fn the_pencil_outlines_its_tip_at_any_size() {
    let mut app = app();
    app.pointer_move(400.0, 200.0);
    app.update(|c, _| c.kit.now.ink.size = 2.0);
    glide(&mut app, 2);
    assert!(on_screen(&app, "nib"));
    assert_ne!(app.cursor(), Cursor::Hidden);
    // With a drawn pointer it shows next to that, and while drawing too.
    app.update(|c, _| c.kit.now.ink.size = 40.0);
    app_settings::show(Set::PencilCursor, 2.0);
    app.update(|_, _| ());
    app.pointer_down(410.0, 200.0);
    app.pointer_move(440.0, 220.0);
    glide(&mut app, 2);
    assert!(app.state.live.is_some());
    assert!(on_screen(&app, "nib"));
    assert_ne!(app.cursor(), Cursor::Hidden);
    app.pointer_up(440.0, 220.0);
    app.update(|c, _| c.kit.now.pencil.outline = false);
    glide(&mut app, 2);
    assert!(!on_screen(&app, "nib"));
    // Without an outline there is always a pointer.
    app_settings::show(Set::PencilCursor, 0.0);
    app.update(|_, _| ());
    app.pointer_move(400.0, 200.0);
    glide(&mut app, 2);
    assert_ne!(app.cursor(), Cursor::Hidden);
}

#[test]
fn the_nib_shows_only_over_the_page() {
    let mut app = app();
    app.update(|c, _| c.kit.now.ink.size = 40.0);
    app.pointer_move(400.0, 200.0);
    glide(&mut app, 2);
    assert!(on_screen(&app, "nib"));
    assert_eq!(app.cursor(), Cursor::Hidden);
    let (x, y) = app.find("tool-text").unwrap();
    app.pointer_move(x, y);
    glide(&mut app, 2);
    assert!(!on_screen(&app, "nib"));
    assert_eq!(app.cursor(), Cursor::Pointer);
}

#[test]
fn a_cancelled_erasing_leaves_everything_as_it_was() {
    use tools::{EraserMode, Region};
    let mut app = app();
    draw_line(&mut app, [300.0, 200.0], [500.0, 200.0]);
    app.update(|c, _| c.set_tool(Tool::Eraser));
    let before = app.state.objects()[0].rev;
    let start = |app: &mut Runtime<Canvas>| {
        app.pointer_down(280.0, 150.0);
        app.pointer_move(400.0, 200.0);
        app.pointer_move(520.0, 260.0);
        app.frame(1.0 / 60.0);
        assert!(!app.state.work.is_none());
    };
    let whole = |app: &Runtime<Canvas>, how: &str| {
        assert!(
            app.state.work.is_none() && app.state.drag_mode.is_none(),
            "{how}"
        );
        let revs: Vec<u64> = app.state.objects().iter().map(|o| o.rev).collect();
        assert_eq!(revs, [before], "{how}");
        assert_eq!(app.state.done.len(), 1, "{how}");
    };
    for mode in [
        EraserMode::Pixel,
        EraserMode::Stroke,
        EraserMode::Object,
        EraserMode::Area,
    ] {
        app.update(|c, _| {
            c.kit.now.eraser.mode = mode;
            c.kit.now.eraser.region = Region::Rect;
        });
        // Escape, with the button still down and then let go of.
        start(&mut app);
        type_key(&mut app, rune::Key::Escape, rune::Mods::NONE);
        app.pointer_move(400.0, 200.0);
        app.pointer_up(400.0, 200.0);
        app.frame(1.0 / 60.0);
        whole(&app, "Escape");
        // Another window takes the pointer.
        start(&mut app);
        app.cancel_pointer();
        app.frame(1.0 / 60.0);
        whole(&app, "cancelled");
        // Without any of that it does erase, down to where the button is let go.
        start(&mut app);
        app.pointer_up(520.0, 260.0);
        app.frame(1.0 / 60.0);
        assert_eq!(app.state.done.len(), 2, "{mode:?}");
        app.update(|c, _| c.undo());
        whole(&app, "undone");
    }
}

#[test]
fn undo_while_erasing_takes_back_nothing_else() {
    let mut app = app();
    draw_line(&mut app, [300.0, 200.0], [500.0, 200.0]);
    app.update(|c, _| c.set_tool(Tool::Eraser));
    for mode in [tools::EraserMode::Pixel, tools::EraserMode::Area] {
        app.update(|c, _| c.kit.now.eraser.mode = mode);
        app.pointer_down(300.0, 400.0);
        app.pointer_move(400.0, 420.0);
        app.frame(1.0 / 60.0);
        assert!(!app.state.work.is_none());
        app.update(|c, _| c.undo());
        app.pointer_up(400.0, 420.0);
        app.frame(1.0 / 60.0);
        assert_eq!(app.state.objects().len(), 1, "{mode:?}");
        assert!(app.state.undone.is_empty(), "{mode:?}");
    }
    // An area still being dragged erases nothing when the page is left.
    app.pointer_down(280.0, 150.0);
    app.pointer_move(520.0, 260.0);
    app.update(|c, _| c.add_page());
    app.pointer_up(520.0, 260.0);
    app.frame(1.0 / 60.0);
    assert_eq!(app.state.pages()[0].objects.len(), 1);
}

#[test]
fn the_wheel_glides_over_the_board_and_adds_up() {
    let mut app = app();
    let zoom = |app: &Runtime<Canvas>| app.state.zoom();
    let turn = |app: &mut Runtime<Canvas>| {
        app.wheel_event(WheelEvent::new(0.0, 120.0).at(300.0, 200.0));
    };
    let held = world(&app.state, [300.0, 200.0]);
    turn(&mut app);
    glide(&mut app, 3);
    let early = zoom(&app);
    assert!(early > 1.0 && early < 1.15, "{early}");
    // Another turn on the way goes twice as far, past nothing.
    turn(&mut app);
    let mut last = early;
    for _ in 0..90 {
        app.frame(1.0 / 60.0);
        assert!(zoom(&app) >= last - 1e-9);
        assert_near(world(&app.state, [300.0, 200.0]), held);
        last = zoom(&app);
    }
    let twice = (240.0 * WHEEL_ZOOM).exp();
    assert!((last - twice).abs() < 1e-6, "{last} {twice}");
    assert!(app.state.glide.is_none(), "it comes to rest");

    // Grabbing the board stops it, and the trackpad is never slowed.
    turn(&mut app);
    glide(&mut app, 3);
    app.button_down(300.0, 200.0, PointerButton::Middle);
    app.frame(1.0 / 60.0);
    assert!(app.state.glide.is_none());
    app.button_up(300.0, 200.0, PointerButton::Middle);
    let from = app.state.page().origin[1];
    app.wheel_event(WheelEvent::new(0.0, 20.0).at(9.0, 9.0).precise(true));
    app.frame(1.0 / 60.0);
    assert!((app.state.page().origin[1] - from - 20.0).abs() < 1e-6);

    app.update(|c, _| app_settings::put(c, Set::SmoothBoard, 0.0));
    let from = zoom(&app);
    turn(&mut app);
    app.frame(1.0 / 60.0);
    assert!((zoom(&app) / from - (120.0 * WHEEL_ZOOM).exp()).abs() < 1e-6);
}

#[test]
fn lists_glide_as_the_settings_say() {
    // How far each of the first frames after a notch moves the list in the settings.
    let steps = |smooth: f64, seconds: f64| -> Vec<f32> {
        let mut app = app();
        app.set_viewport((1200.0, 800.0), 1.0);
        app.update(|c, tx| {
            app_settings::put(c, Set::SmoothMenus, smooth);
            app_settings::put(c, Set::SmoothFor, seconds);
            app_settings::window::open(c, tx);
        });
        glide(&mut app, 60);
        let (x, y) = app.find("app-tab-Navigation").unwrap();
        app.pointer_down(x, y);
        app.pointer_up(x, y);
        glide(&mut app, 60);
        let card = "sec-Navigation-Smooth scrolling";
        let top = |app: &Runtime<Canvas>| app.presented(card).unwrap().0[1];
        let [x, y, w, h] = app.presented(card).unwrap().0;
        let at = [x + w / 2.0, y + h / 2.0];
        app.pointer_move(at[0], at[1]);
        let mut last = top(&app);
        app.wheel_event(WheelEvent::new(0.0, -60.0).at(at[0], at[1]).notch(true));
        (0..60)
            .map(|_| {
                app.frame(1.0 / 60.0);
                std::mem::replace(&mut last, top(&app)) - last
            })
            .collect()
    };
    let most = |steps: &[f32]| steps.iter().fold(0.0_f32, |a, b| a.max(b.abs()));
    let [jump, short, long] = [(0.0, 0.25), (1.0, 0.25), (1.0, 0.8)].map(|(a, b)| steps(a, b));
    let whole: f32 = jump.iter().sum();
    assert!(
        whole.abs() > 20.0 && most(&jump) > whole.abs() - 1.0,
        "{jump:?}"
    );
    assert!(most(&short) < whole.abs() * 0.5, "{short:?}");
    assert!(most(&long) < most(&short) * 0.7, "{long:?}");
    assert!((short.iter().sum::<f32>() - whole).abs() < 1.0, "{short:?}");
}

#[test]
fn the_view_before_outlasts_fitting_twice_and_new_paper_but_not_the_board() {
    let mut app = app();
    draw_line(&mut app, [100.0, 100.0], [300.0, 300.0]);
    app.update(|c, _| c.pan_by(-400.0, -45.0));
    let start = app.state.camera();
    app.update(|c, _| c.zoom_to_fit(VIEW));
    glide(&mut app, 40);
    assert!(app.state.camera() != start);
    app.update(|c, _| c.zoom_to_fit(VIEW));
    glide(&mut app, 40);
    app.update(|c, _| {
        let paper = crate::pages::paper::Paper {
            infinite: false,
            size: [500.0, 700.0],
            ..*c.paper()
        };
        c.set_paper(paper);
    });
    glide(&mut app, 40);
    app.update(|c, _| c.view_back());
    glide(&mut app, 40);
    assert_eq!(app.state.camera(), start);

    app.update(|c, _| {
        c.save_view();
        c.replace(crate::file::Board::new());
    });
    glide(&mut app, 40);
    assert!(!on_screen(&app, "view-0"));
    let fresh = app.state.camera();
    app.update(|c, _| c.view_back());
    glide(&mut app, 40);
    assert_eq!(app.state.camera(), fresh);
}

#[test]
fn a_corner_does_not_snap_to_the_middle_of_a_gap() {
    use crate::tools::select::transform::snap;
    let mut app = app();
    app.update(|c, _| {
        let list = [[100.0, 100.0, 200.0, 200.0], [400.0, 100.0, 500.0, 200.0]].map(|rect| {
            let look = crate::object::shape::Look::default();
            let entry = crate::object::shape::entry("rect");
            let body = crate::object::shape::ShapeBody::new(entry, look);
            let frame = crate::object::frame::Frame::around(rect);
            std::sync::Arc::new(crate::object::Object::new(frame, crate::object::Body::Shape(body)))
        });
        c.commit_objects(list.to_vec());
        c.selection.clear();
        assert_eq!(snap(c, [303.0, 175.0, 303.0, 175.0], [true; 2], rune::Mods::NONE), [0.0; 2]);
        let box_ = [253.0, 120.0, 353.0, 175.0];
        assert_eq!(snap(c, box_, [true, false], rune::Mods::NONE), [-3.0, 0.0]);
    });
}
