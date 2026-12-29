//! Checks the pages bar: renaming, reordering, its menu, scrolling and where it stands.

use super::*;
use crate::app_settings;
use rune::{Env, KeyEvent, Mods, Runtime, TouchPhase, WheelEvent};

fn settle(app: &mut Runtime<Canvas>) {
    for _ in 0..15 {
        app.frame(0.05);
    }
}

fn app(size: (f32, f32)) -> Runtime<Canvas> {
    let mut app = Runtime::new(
        Canvas::default(),
        crate::canvas::window_view::view,
        size,
        Env::new(true, 1.0),
    );
    app.hooks.on_key_capture = Some(crate::commands::shortcuts::press);
    // These draw all over the window. The layers have tests of their own.
    crate::app_settings::show(Set::LayersPanel, 0.0);
    app.frame(0.0);
    click(&mut app, "show-pages");
    app
}

fn rect(app: &Runtime<Canvas>, key: &str) -> [f32; 4] {
    app.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key))
        .unwrap_or_else(|| panic!("missing {key}"))
        .rect
}

fn has(app: &Runtime<Canvas>, key: &str) -> bool {
    app.elements()
        .iter()
        .any(|e| e.key.as_deref() == Some(key) && !e.exiting)
}

fn click(app: &mut Runtime<Canvas>, key: &str) {
    let [x, y, w, h] = rect(app, key);
    app.pointer_down(x + w / 2.0, y + h / 2.0);
    app.pointer_up(x + w / 2.0, y + h / 2.0);
    settle(app);
}

/// Picks `item` ("rename" or "delete") from the menu of page `id`'s button.
fn act(app: &mut Runtime<Canvas>, id: usize, item: &str) {
    click(app, &format!("more-{id}"));
    click(app, &format!("menu-{item}"));
}

fn press(app: &mut Runtime<Canvas>, key: Key, mods: Mods) {
    app.key(KeyEvent { key, mods });
    app.frame(0.02);
}

fn key(app: &mut Runtime<Canvas>, key: Key) {
    press(app, key, Mods::default());
}

fn ids(app: &Runtime<Canvas>) -> Vec<usize> {
    app.state.pages().iter().map(|p| p.id).collect()
}

/// A short stroke on the active page, away from the sidebar.
fn ink(app: &mut Runtime<Canvas>) {
    app.pointer_down(500.0, 400.0);
    app.pointer_move(560.0, 430.0);
    app.pointer_up(560.0, 430.0);
    settle(app);
}

fn pages(app: &mut Runtime<Canvas>, n: usize) {
    for _ in 1..n {
        click(app, "add-page");
    }
    click(app, "page-1");
}

fn ctrl(app: &mut Runtime<Canvas>, key: Key) {
    let mods = Mods {
        cmd: true,
        ctrl: true,
        ..Default::default()
    };
    press(app, key, mods);
}

/// Drags page `id` by `dy` points and returns the app mid-drag.
fn grab(app: &mut Runtime<Canvas>, id: usize, dy: f32) -> (f32, f32) {
    let [x, y, w, h] = rect(app, &format!("page-{id}"));
    let (x, y) = (x + w / 2.0, y + h / 2.0);
    app.pointer_move(x, y);
    app.pointer_down(x, y);
    app.pointer_move(x, y + dy / 2.0);
    app.pointer_move(x, y + dy);
    app.frame(0.05);
    (x, y + dy)
}

#[test]
fn rename_saves_on_enter_and_blur_and_not_on_escape_or_empty() {
    let mut a = app((800.0, 600.0));
    key(&mut a, Key::Tab);
    act(&mut a, 1, "rename");
    assert_eq!(a.presented_focus_key(), Some("name-1"));
    key(&mut a, Key::Text("Draft".into()));
    key(&mut a, Key::Escape);
    assert_eq!(a.state.page().name, "Page 1");
    assert!(a.state.sidebar.rename.is_none());
    assert_eq!(a.presented_focus_key(), Some("page-1"));

    act(&mut a, 1, "rename");
    key(&mut a, Key::Text("  ".into()));
    key(&mut a, Key::Enter);
    assert_eq!(a.state.page().name, "Page 1");

    // F2 on the focused row, whole name selected, so typing replaces it.
    click(&mut a, "page-1");
    key(&mut a, Key::Function(2));
    assert_eq!(a.presented_focus_key(), Some("name-1"));
    key(&mut a, Key::Text("Étoile 星".into()));
    key(&mut a, Key::Enter);
    assert_eq!(a.state.page().name, "Étoile 星");

    // Clicking away saves.
    act(&mut a, 1, "rename");
    key(&mut a, Key::Text("Blur".into()));
    a.pointer_down(600.0, 500.0);
    a.pointer_up(600.0, 500.0);
    settle(&mut a);
    assert_eq!(a.state.page().name, "Blur");
    assert!(a.state.sidebar.rename.is_none());
}

#[test]
fn a_thumbnail_after_undo_is_not_the_cached_one() {
    let mut a = app((800.0, 600.0));
    let stroke = |a: &mut Runtime<Canvas>, to: (f32, f32)| {
        a.pointer_down(500.0, 400.0);
        a.pointer_move(to.0, to.1);
        a.pointer_up(to.0, to.1);
        // With the board's own ink out of the window, only the thumbnail can differ.
        a.wheel_event(WheelEvent::new(9000.0, 0.0).at(600.0, 300.0).precise(true));
        settle(a);
        let drawn = format!("{:?}", a.instances);
        a.wheel_event(WheelEvent::new(-9000.0, 0.0).at(600.0, 300.0).precise(true));
        settle(a);
        drawn
    };
    // No frame between undo and the next stroke, or the cache would see the empty page.
    let first = stroke(&mut a, (560.0, 400.0));
    a.update(|c, _| c.undo());
    let second = stroke(&mut a, (500.0, 460.0));
    assert_eq!(a.state.page().strokes().len(), 1);
    assert!(
        first != second,
        "the thumbnail still shows the undone stroke"
    );
    a.update(|c, _| c.undo());
    assert!(
        stroke(&mut a, (560.0, 400.0)) == first,
        "nothing else differs"
    );
}

#[test]
fn undo_saves_a_name_being_edited_and_waits_for_a_held_row() {
    let mut a = app((800.0, 600.0));
    pages(&mut a, 3);
    act(&mut a, 1, "rename");
    key(&mut a, Key::Text("Draft".into()));
    a.update(|c, _| c.undo());
    settle(&mut a);
    assert_eq!(a.state.page().name, "Page 1");
    assert!(a.state.sidebar.rename.is_none());
    a.update(|c, _| c.redo());
    assert_eq!(a.state.page().name, "Draft");

    let (x, y) = grab(&mut a, 1, ROW);
    ctrl(&mut a, Key::Command('z'));
    assert_eq!(a.state.page().name, "Draft");
    a.pointer_up(x, y);
    settle(&mut a);
    assert_eq!(ids(&a), [2, 1, 3]);
    ctrl(&mut a, Key::Command('z'));
    assert_eq!(ids(&a), [1, 2, 3]);
}

#[test]
fn double_click_renames_in_place() {
    let mut a = app((800.0, 600.0));
    let [x, y, w, h] = rect(&a, "page-1");
    for _ in 0..2 {
        a.pointer_down(x + w - 10.0, y + h / 2.0);
        a.pointer_up(x + w - 10.0, y + h / 2.0);
    }
    settle(&mut a);
    assert_eq!(a.state.sidebar.rename, Some(1));
}

#[test]
fn deleting_is_at_once_and_its_message_undoes_it() {
    let mut a = app((800.0, 600.0));
    click(&mut a, "more-1");
    assert!(!has(&a, "menu-delete"), "the only page cannot be deleted");
    key(&mut a, Key::Escape);
    click(&mut a, "add-page");
    ink(&mut a);
    click(&mut a, "add-page");
    assert_eq!(ids(&a), [1, 2, 3]);
    act(&mut a, 3, "delete");
    assert_eq!(ids(&a), [1, 2]);
    assert_eq!(a.state.active_page_id(), 2);

    act(&mut a, 2, "delete");
    assert_eq!(ids(&a), [1], "an inked page goes without a question");
    assert!(has(&a, "undo-delete"));
    click(&mut a, "undo-delete");
    assert_eq!(ids(&a), [1, 2]);
    assert_eq!(a.state.page().strokes().len(), 1);
    assert!(!has(&a, "undo-delete"));
}

#[test]
fn page_shortcuts_stop_at_the_ends_and_wait_while_renaming() {
    let mut a = app((800.0, 600.0));
    pages(&mut a, 3);
    for open in [true, false] {
        if !open {
            click(&mut a, "hide-pages");
        }
        ctrl(&mut a, Key::PageUp);
        assert_eq!(a.state.active_page_id(), 1, "stops at the first page");
        for _ in 0..3 {
            ctrl(&mut a, Key::PageDown);
        }
        assert_eq!(a.state.active_page_id(), 3, "stops at the last page");
        ctrl(&mut a, Key::PageUp);
        ctrl(&mut a, Key::PageUp);
        assert_eq!(a.state.active_page_id(), 1);
    }
    click(&mut a, "show-pages");
    act(&mut a, 1, "rename");
    ctrl(&mut a, Key::PageDown);
    assert_eq!(
        a.state.active_page_id(),
        1,
        "ignored while a name is edited"
    );
}

#[test]
fn closed_capsule_shows_position_and_steps_without_wrapping() {
    let mut a = app((800.0, 600.0));
    click(&mut a, "hide-pages");
    assert!(!has(&a, "next-page") && !has(&a, "page-position"));
    click(&mut a, "show-pages");
    click(&mut a, "add-page");
    click(&mut a, "add-page");
    click(&mut a, "hide-pages");
    let text = |a: &Runtime<Canvas>| {
        a.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("page-position"))
            .and_then(|e| e.text)
    };
    assert_eq!(text(&a).as_deref(), Some("3 / 3"));
    click(&mut a, "previous-page");
    assert_eq!(
        (a.state.active_page_id(), text(&a).as_deref()),
        (2, Some("2 / 3"))
    );
    click(&mut a, "previous-page");
    assert_eq!(a.state.active_page_id(), 1);
    let before = a.state.active_page_id();
    click(&mut a, "previous-page");
    assert_eq!(a.state.active_page_id(), before, "disabled at the start");
    click(&mut a, "next-page");
    click(&mut a, "next-page");
    click(&mut a, "next-page");
    assert_eq!(a.state.active_page_id(), 3);
}

#[test]
fn drag_reorders_by_id_and_escape_restores_the_order() {
    let mut a = app((800.0, 600.0));
    pages(&mut a, 4);
    let (x, y) = grab(&mut a, 1, ROW * 2.0);
    assert_eq!(
        a.state.sidebar.lift.as_ref().map(|l| (l.id, l.to)),
        Some((1, 2))
    );
    let [_, top, ..] = rect(&a, "page-1");
    assert!(
        top > rect(&a, "page-2")[1],
        "the lifted row follows the pointer"
    );
    a.pointer_up(x, y);
    settle(&mut a);
    assert_eq!(ids(&a), [2, 3, 1, 4]);
    assert!(a.state.sidebar.lift.is_none());

    let (..) = grab(&mut a, 4, -ROW * 2.0);
    assert_eq!(a.state.sidebar.lift.as_ref().map(|l| l.to), Some(1));
    key(&mut a, Key::Escape);
    settle(&mut a);
    assert_eq!(ids(&a), [2, 3, 1, 4]);
    assert!(a.state.sidebar.lift.is_none());
    assert_eq!(a.state.active_page_id(), 1, "a drag selects nothing");
}

#[test]
fn numbers_follow_the_place_in_the_list_while_a_page_is_dragged() {
    let mut app = app((1000.0, 700.0));
    app.update(|c, _| {
        c.add_page();
        c.add_page();
    });
    settle(&mut app);
    let numbers = |app: &Runtime<Canvas>| {
        ids(app)
            .iter()
            .map(|id| {
                let key = format!("page-{id}");
                let of = app
                    .elements()
                    .into_iter()
                    .find(|e| e.key.as_deref() == Some(&key));
                let label = of.unwrap().label.unwrap();
                label.rsplit(' ').next().unwrap().parse().unwrap()
            })
            .collect::<Vec<usize>>()
    };
    assert_eq!(numbers(&app), [1, 2, 3]);
    let first = format!("page-{}", ids(&app)[0]);
    let [x, y, w, h] = rect(&app, &first);
    let (x, y) = (x + w / 2.0, y + h / 2.0);
    app.pointer_down(x, y);
    app.pointer_move(x, y + 2.0 * ROW);
    app.frame(0.02);
    // The order is still the old one, the numbers show where it would land.
    assert_eq!(numbers(&app), [3, 1, 2]);
    app.pointer_up(x, y + 2.0 * ROW);
    settle(&mut app);
    assert_eq!(numbers(&app), [1, 2, 3]);
}

#[test]
fn small_movement_is_a_click_and_alt_arrows_reorder() {
    let mut a = app((800.0, 600.0));
    pages(&mut a, 3);
    let [x, y, w, h] = rect(&a, "page-2");
    let (x, y) = (x + w / 2.0, y + h / 2.0);
    a.pointer_down(x, y);
    a.pointer_move(x, y + 2.0);
    a.pointer_up(x, y + 2.0);
    settle(&mut a);
    assert_eq!((ids(&a), a.state.active_page_id()), (vec![1, 2, 3], 2));

    press(
        &mut a,
        Key::Up,
        Mods {
            alt: true,
            ..Default::default()
        },
    );
    assert_eq!(ids(&a), [2, 1, 3]);
    press(
        &mut a,
        Key::Down,
        Mods {
            alt: true,
            ..Default::default()
        },
    );
    assert_eq!(ids(&a), [1, 2, 3]);
}

fn touch_tap(app: &mut Runtime<Canvas>, key: &str, time: f64) {
    let [x, y, w, h] = rect(app, key);
    let (x, y) = (x + w / 2.0, y + h / 2.0);
    app.touch(1, TouchPhase::Started, x, y, time);
    app.touch(1, TouchPhase::Ended, x, y, time + 0.05);
    settle(app);
}

#[test]
fn touching_an_unseen_action_selects_the_page_instead() {
    let mut a = app((800.0, 600.0));
    pages(&mut a, 3);
    touch_tap(&mut a, "more-3", 1.0);
    assert_eq!((ids(&a), a.state.active_page_id()), (vec![1, 2, 3], 3));
    assert!(!has(&a, "menu-delete"));
    // Now its button shows, and a touch means it.
    touch_tap(&mut a, "more-3", 2.0);
    click(&mut a, "menu-delete");
    assert_eq!(ids(&a), [1, 2]);
    // A mouse click on an unseen action still acts.
    act(&mut a, 1, "delete");
    assert_eq!(ids(&a), [2]);
}

#[test]
fn row_keys_and_delete_cannot_strand_a_lift() {
    let mut a = app((800.0, 600.0));
    pages(&mut a, 3);
    let (x, y) = grab(&mut a, 2, ROW);
    assert!(a.state.sidebar.lift.is_some());
    for k in [Key::Delete, Key::Function(2)] {
        key(&mut a, k);
    }
    press(
        &mut a,
        Key::Up,
        Mods {
            alt: true,
            ..Default::default()
        },
    );
    assert_eq!(ids(&a), [1, 2, 3], "row keys wait for the drag to end");
    assert_eq!(a.state.sidebar.rename, None);
    a.update(|c, tx| delete(c, 2, tx));
    assert!(a.state.sidebar.lift.is_none(), "deleting clears the lift");
    a.pointer_up(x, y);
    settle(&mut a);
    assert_eq!(ids(&a), [1, 3]);
    assert_eq!(a.state.sidebar.slot(1), 1);
}

#[test]
fn assistive_tech_can_move_rows_except_past_the_ends() {
    use rune::rune_a11y::{Action, ActionData};
    let mut a = app((800.0, 600.0));
    pages(&mut a, 3);
    let actions = |a: &Runtime<Canvas>, id: usize| {
        let tree = a.accessibility_tree();
        let key = format!("page-{id}");
        let (_, node) = tree
            .nodes
            .iter()
            .find(|(_, n)| n.author_id() == Some(key.as_str()))
            .unwrap();
        node.custom_actions()
            .iter()
            .map(|c| (c.id, c.description.to_string()))
            .collect::<Vec<_>>()
    };
    let names = |v: Vec<(i32, String)>| v.into_iter().map(|c| c.1).collect::<Vec<_>>();
    assert_eq!(names(actions(&a, 1)), ["Move down"]);
    assert_eq!(names(actions(&a, 2)), ["Move up", "Move down"]);
    assert_eq!(names(actions(&a, 3)), ["Move up"]);
    let down = actions(&a, 1)[0].0;
    assert!(a.accessibility_action(
        "page-1",
        Action::CustomAction,
        Some(ActionData::CustomAction(down))
    ));
    a.frame(0.02);
    assert_eq!(ids(&a), [2, 1, 3]);
}

/// Ten pages in a window too short to show them all.
fn long_list() -> Runtime<Canvas> {
    let mut a = app((800.0, 360.0));
    for _ in 1..10 {
        click(&mut a, "add-page");
    }
    a.update(|c, tx| {
        c.select_page(1);
        tx.scroll_into_view(row_key(1));
    });
    settle(&mut a);
    a
}

#[test]
fn dragging_to_the_edge_auto_scrolls_and_keeps_the_row_under_the_pointer() {
    let mut a = long_list();
    let [x, y, w, h] = rect(&a, "page-1");
    let (x, y) = (x + w / 2.0, y + h / 2.0);
    let [_, top, _, height] = rect(&a, "page-list");
    a.pointer_move(x, y);
    a.pointer_down(x, y);
    let edge = top + height - 6.0;
    for step in 1..=8 {
        a.pointer_move(x, y + (edge - y) * step as f32 / 8.0);
        a.frame(0.02);
    }
    for _ in 0..60 {
        a.frame(0.05);
    }
    let scrolled = a.scroll_offset_f64("page-list").unwrap().1;
    assert!(scrolled > ROW as f64 * 2.0, "the list scrolled: {scrolled}");
    let lifted = rect(&a, "page-1");
    let centre = lifted[1] + lifted[3] / 2.0;
    assert!(
        (centre - edge).abs() < ROW,
        "row {centre} follows pointer {edge}"
    );
    let to = a.state.sidebar.lift.as_ref().unwrap().to;
    assert!(to >= 3, "the landing slot moved with the scroll: {to}");
    a.pointer_up(x, edge);
    settle(&mut a);
    assert_eq!(ids(&a)[to], 1, "committed to the slot it showed");
    assert_eq!(ids(&a).len(), 10);
}

#[test]
fn a_touch_swipe_over_rows_scrolls_the_list_and_reorders_nothing() {
    let mut a = long_list();
    let [x, y, w, h] = rect(&a, "page-3");
    let (x, y) = (x + w / 2.0, y + h / 2.0);
    a.touch(1, TouchPhase::Started, x, y, 1.0);
    for i in 1..=10 {
        a.touch(
            1,
            TouchPhase::Moved,
            x,
            y - 12.0 * i as f32,
            1.0 + 0.016 * i as f64,
        );
        a.frame(0.016);
    }
    a.touch(1, TouchPhase::Ended, x, y - 120.0, 1.2);
    settle(&mut a);
    assert!(
        a.scroll_offset_f64("page-list").unwrap().1 > 20.0,
        "scrolled"
    );
    assert_eq!(ids(&a), (1..=10).collect::<Vec<_>>());
    assert!(a.state.sidebar.lift.is_none());
    assert_eq!(a.state.active_page_id(), 1, "a swipe selects nothing");
}

#[test]
fn selection_glides_to_the_active_row() {
    let mut a = app((800.0, 600.0));
    pages(&mut a, 3);
    let y = |a: &Runtime<Canvas>| a.presented("page-selection").unwrap().0[1];
    let first = y(&a);
    click(&mut a, "page-3");
    assert!(y(&a) > first + ROW * 1.9);
    a.update(|c, _| c.select_page(1));
    a.frame(0.05);
    let mid = y(&a);
    assert!(first < mid && mid < first + ROW * 2.0, "{mid}");
}

#[test]
fn compact_list_reveals_new_page_and_consumes_gestures() {
    let mut a = app((240.0, 320.0));
    for _ in 0..5 {
        click(&mut a, "add-page");
    }
    assert_eq!(a.state.active_page_id(), 6);
    let [_, top, _, height] = rect(&a, "page-list");
    let [_, y, _, h] = rect(&a, "page-6");
    assert!(
        y >= top && y + h <= top + height + 1.0,
        "{y} {h} {top} {height}"
    );
    let offset = a.scroll_offset_f64("page-list").unwrap().1;
    a.wheel_event(WheelEvent::new(0.0, 110.0).at(80.0, 120.0).precise(true));
    a.magnify_event(MagnifyEvent::new(0.5).at(80.0, 120.0));
    settle(&mut a);
    assert!(a.scroll_offset_f64("page-list").unwrap().1 < offset);
    assert_eq!(a.state.zoom(), 1.0);
    assert_eq!(a.state.page().origin, [12.0; 2]);
    assert!(a.state.pages().iter().all(|p| p.strokes().is_empty()));
    click(&mut a, "hide-pages");
    assert!(!a.state.sidebar.open);
    for button in [PointerButton::Middle, PointerButton::Secondary] {
        a.button_down(40.0, 30.0, button);
        a.pointer_move(180.0, 120.0);
        a.button_up(180.0, 120.0, button);
    }
    a.wheel_event(WheelEvent::new(0.0, 120.0).at(40.0, 30.0));
    settle(&mut a);
    assert_eq!(a.state.zoom(), 1.0);
    assert_eq!(a.state.page().origin, [12.0; 2]);
}

#[test]
fn it_comes_in_every_size_and_can_be_used_in_each() {
    let mut app = app((1600.0, 1000.0));
    click(&mut app, "add-page");
    app.state.dock.screen = (1600.0, 1000.0);
    let mut sizes = Vec::new();
    for size in 0..4 {
        app.update(|c, _| app_settings::put(c, Set::PagesSize, f64::from(size)));
        settle(&mut app);
        let list = rect(&app, "pages");
        assert_eq!(list[..2], [20.0, 20.0]);
        let rows = [1, 2].map(|id| rect(&app, &row_key(id)));
        let pitch = rows[1][1] - rows[0][1];
        assert!((pitch - sized(&app.state, ROW)).abs() < 0.5, "{size}");
        assert!(rows[1][1] + rows[1][3] <= list[1] + list[3], "{size}");
        // Down by one row, and back.
        let order: Vec<usize> = app.state.pages().iter().map(|p| p.id).collect();
        let [x, y, w, h] = rect(&app, "page-1");
        let [x, y] = [x + w / 2.0, y + h / 2.0];
        app.pointer_down(x, y);
        app.pointer_move(x, y + 10.0);
        app.pointer_move(x, y + pitch);
        app.pointer_up(x, y + pitch);
        settle(&mut app);
        let now: Vec<usize> = app.state.pages().iter().map(|p| p.id).collect();
        assert_eq!(now, [order[1], order[0]], "{size}");
        app.update(|c, _| c.undo());
        click(&mut app, "hide-pages");
        let closed = rect(&app, "pages");
        assert_eq!(closed[3], sized(&app.state, 44.0));
        assert!(has(&app, "next-page") && has(&app, "add-page-closed"));
        click(&mut app, "show-pages");
        sizes.push([list[2], list[3], closed[2], closed[3]]);
    }
    for pair in sizes[..3].windows(2) {
        assert!((0..4).all(|i| pair[0][i] < pair[1][i]), "{pair:?}");
    }
    // Filling the screen, Auto is as large as Large.
    assert_eq!(sizes[3], sizes[2]);
    app.state.dock.screen = (4000.0, 2500.0);
    app.update(|_, tx| tx.animated());
    settle(&mut app);
    assert!(rect(&app, "pages")[2] < sizes[1][0]);
}
