//! Checks the layers panel: placement, menus, renaming, reordering and picking objects.

use super::highlight::glow;
use super::menu::Group;
use super::row_input::{row_key, sheet_key, toggle};
use super::rows::{Line, Sort, called, lines};
use super::*;
use crate::interface::layout;
use crate::object::Body;
use crate::object::blend::Blend;
use crate::pages::layers::tests::tile;
use rune::{Env, Key, KeyEvent, Mods, Runtime};

const SIZE: (f32, f32) = (1200.0, 800.0);

/// Two layers, with two tiles on the lower one.
fn app() -> Runtime<Canvas> {
    let mut app = Runtime::new(
        Canvas::default(),
        crate::canvas::window_view::view,
        SIZE,
        Env::new(true, 1.0),
    );
    app.poll = Some(crate::canvas::frame_loop::poll);
    app.hooks.on_key_capture = Some(crate::commands::shortcuts::press);
    app.window_focus(true);
    app.update(|c, _| {
        c.commit_objects(vec![
            tile([300.0, 200.0], 0xff0000),
            tile([400.0, 200.0], 0x00ff00),
        ]);
        crate::pages::layers::add(c);
    });
    run(&mut app, 1.0);
    app
}

fn run(app: &mut Runtime<Canvas>, seconds: f64) {
    for _ in 0..(seconds * 30.0).round() as usize {
        app.frame(1.0 / 30.0);
    }
}

#[test]
fn a_thumbnail_shows_where_an_object_was_dropped() {
    let drawn = |shown_before: bool| {
        let mut app = app();
        let mut list = app.state.objects().to_vec();
        list[0] = list[0].with(|o| o.frame.center = [320.0, 320.0]);
        if shown_before {
            app.update(|c, _| c.try_objects(list.clone()));
            run(&mut app, 0.2);
        }
        app.update(|c, _| c.commit_objects(list));
        run(&mut app, 1.0);
        format!("{:?}", app.instances())
    };
    assert!(drawn(true) == drawn(false), "it is from before the drop");
}

fn rect(app: &Runtime<Canvas>, key: &str) -> [f32; 4] {
    app.presented(key).unwrap_or_else(|| panic!("no {key}")).0
}

fn middle(app: &Runtime<Canvas>, key: &str) -> [f32; 2] {
    let [x, y, w, h] = rect(app, key);
    [x + w / 2.0, y + h / 2.0]
}

fn click(app: &mut Runtime<Canvas>, key: &str) {
    let [x, y] = middle(app, key);
    app.pointer_move(x, y);
    app.pointer_down(x, y);
    app.pointer_up(x, y);
    // Longer than two clicks of a double one are apart.
    run(app, 0.8);
}

fn drag(app: &mut Runtime<Canvas>, from: [f32; 2], by: [f32; 2]) {
    app.pointer_down(from[0], from[1]);
    for i in 1..=8 {
        let part = i as f32 / 8.0;
        app.pointer_move(from[0] + by[0] * part, from[1] + by[1] * part);
        app.frame(1.0 / 30.0);
    }
    app.pointer_up(from[0] + by[0], from[1] + by[1]);
    run(app, 1.0);
}

fn sheets(app: &Runtime<Canvas>) -> Vec<u64> {
    app.state.stack().all.iter().map(|layer| layer.id).collect()
}

fn apart(app: &Runtime<Canvas>) -> [f32; 4] {
    let panel = rect(app, "layers");
    for other in ["toolbar-surface", "pages"] {
        let other = rect(app, other);
        assert!(!layout::overlap(panel, other), "{panel:?} {other:?}");
    }
    panel
}

#[test]
fn rows_pick_hide_lock_and_move_layers() {
    let mut app = app();
    let [low, high] = sheets(&app)[..] else {
        panic!("two layers");
    };
    let top = |app: &Runtime<Canvas>, id| rect(app, &row_key(id))[1];
    assert!(top(&app, high) < top(&app, low), "the top one first");
    click(&mut app, &sheet_key(low));
    assert_eq!(app.state.stack().active, low);
    click(&mut app, &format!("eye-{low}"));
    click(&mut app, &format!("lock-{high}"));
    let all = &app.state.stack().all;
    assert!(all[0].hidden && all[1].locked && !all[0].locked);
    app.update(|c, _| {
        c.undo();
        c.undo();
    });
    assert!(!app.state.stack().all[0].hidden);

    let from = middle(&app, &sheet_key(low));
    drag(&mut app, from, [0.0, -ROW]);
    assert_eq!(sheets(&app), [high, low]);
    assert!(top(&app, low) < top(&app, high));
    app.update(|c, _| c.undo());
    run(&mut app, 1.0);
    assert_eq!(sheets(&app), [low, high]);
    // Not far enough is not at all.
    let from = middle(&app, &sheet_key(low));
    drag(&mut app, from, [0.0, -ROW * 0.3]);
    assert_eq!(sheets(&app), [low, high]);
}

fn right_click(app: &mut Runtime<Canvas>, id: u64) {
    let [x, y] = middle(app, &sheet_key(id));
    app.pointer_move(x, y);
    app.button_down(x, y, PointerButton::Secondary);
    app.button_up(x, y, PointerButton::Secondary);
    run(app, 0.5);
}

fn hover_row(app: &mut Runtime<Canvas>, key: &str, seconds: f64) {
    let [x, y] = middle(app, key);
    app.pointer_move(x, y);
    run(app, seconds);
}

fn key(app: &mut Runtime<Canvas>, key: Key) {
    app.key(KeyEvent {
        key,
        mods: Mods::NONE,
    });
    run(app, 0.4);
}

#[test]
fn a_right_click_on_a_layer_sets_its_opacity_and_blend() {
    let mut app = app();
    let [low, high] = sheets(&app)[..] else {
        panic!("two layers");
    };
    let style = |app: &Runtime<Canvas>, id| {
        let layer = app.state.stack().get(id).unwrap();
        (layer.blend, layer.opacity)
    };
    assert!(app.presented("layer-opacity").is_none(), "only in the menu");
    right_click(&mut app, low);
    assert_eq!(app.state.stack().active, low);
    let from = middle(&app, "layer-opacity");
    drag(&mut app, from, [-40.0, 0.0]);
    let now = style(&app, low).1;
    assert!((20.0..45.0).contains(&now), "{now}");
    assert!(app.state.layers.has_menu(), "it stays, to go on");

    hover_row(&mut app, "layer-blend", 0.3);
    click(&mut app, "blend-Multiply");
    click(&mut app, "blend-Screen");
    assert_eq!(style(&app, low), (Blend::Screen, now));
    assert_eq!(style(&app, high), (Blend::Normal, 100.0));
    app.pointer_down(500.0, 600.0);
    app.pointer_up(500.0, 600.0);
    run(&mut app, 0.5);
    assert!(!app.state.layers.has_menu());
    for step in [(Blend::Multiply, now), (Blend::Normal, now)] {
        app.update(|c, _| c.undo());
        assert_eq!(style(&app, low), step);
    }
    app.update(|c, _| c.undo());
    assert_eq!(style(&app, low).1, 100.0, "one step for the whole drag");

    // Of a locked layer neither can be changed.
    app.update(|c, _| crate::pages::layers::change(c, low, |layer| layer.locked = true));
    run(&mut app, 0.5);
    right_click(&mut app, low);
    let from = middle(&app, "layer-opacity");
    drag(&mut app, from, [-30.0, 0.0]);
    assert_eq!(style(&app, low).1, 100.0);
}

#[test]
fn a_typed_opacity_is_for_the_layer_it_was_typed_for() {
    let mut app = app();
    let [low, high] = sheets(&app)[..] else {
        panic!("two layers");
    };
    right_click(&mut app, low);
    click(&mut app, "number-layer-opacity");
    for digit in ["4", "0"] {
        key(&mut app, Key::Text(digit.into()));
    }
    app.pointer_down(500.0, 600.0);
    app.pointer_up(500.0, 600.0);
    run(&mut app, 0.5);
    right_click(&mut app, high);
    assert!(app.state.dock.typing.is_none());
    let clear = |id| app.state.stack().get(id).unwrap().opacity;
    assert_eq!((clear(low), clear(high)), (40.0, 100.0));
}

#[test]
fn the_menus_beside_open_under_the_pointer_and_with_the_arrows() {
    let mut app = app();
    let high = sheets(&app)[1];
    let open = |app: &Runtime<Canvas>| {
        let menu = app.state.layers.menu.as_ref();
        menu.and_then(|menu| menu.open)
    };
    right_click(&mut app, high);
    hover_row(&mut app, "layer-blend", 0.2);
    assert_eq!(open(&app), Some(Group::Blend));
    let (menu, beside) = (rect(&app, "layer-menu"), rect(&app, "layer-blends"));
    assert!(!layout::overlap(menu, beside), "{menu:?} {beside:?}");
    // Across another row on the way there.
    hover_row(&mut app, "layer-rename", 0.1);
    hover_row(&mut app, "blend-Screen", 0.5);
    assert_eq!(open(&app), Some(Group::Blend));
    hover_row(&mut app, "layer-merge", 0.5);
    assert_eq!(open(&app), Some(Group::Merge));
    hover_row(&mut app, "layer-rename", 0.5);
    assert_eq!(open(&app), None);
    key(&mut app, Key::Escape);
    assert!(!app.state.layers.has_menu());

    app.update(move |_, tx| tx.focus(sheet_key(high), true));
    run(&mut app, 0.2);
    key(&mut app, Key::ContextMenu);
    assert_eq!(app.presented_focus_key(), Some("layer-opacity"));
    key(&mut app, Key::Left);
    assert_eq!(app.state.stack().active().opacity, 99.0);
    key(&mut app, Key::Down);
    key(&mut app, Key::Right);
    assert_eq!(app.presented_focus_key(), Some("blend-Normal"));
    key(&mut app, Key::Down);
    key(&mut app, Key::Enter);
    assert_eq!(app.state.stack().active().blend, Blend::ALL[1]);
    key(&mut app, Key::Left);
    assert_eq!(open(&app), None);
    assert_eq!(app.presented_focus_key(), Some("layer-blend"));
    key(&mut app, Key::Escape);
    assert!(!app.state.layers.has_menu());
    assert_eq!(app.presented_focus_key(), Some(&*sheet_key(high)));
}

#[test]
fn a_layer_unfolds_to_its_objects_and_lights_them_up() {
    let mut app = app();
    let low = sheets(&app)[0];
    let [first, second] = [0, 1].map(|i| app.state.objects()[i].id);
    let glows = |app: &Runtime<Canvas>| glow(&app.state, &app.state.board_view()).is_some();
    let [x, y] = middle(&app, &sheet_key(low));
    app.pointer_move(x, y);
    run(&mut app, 0.3);
    assert!(glows(&app));
    app.pointer_move(600.0, 500.0);
    run(&mut app, 0.3);
    assert!(!glows(&app));

    click(&mut app, &format!("unfold-{low}"));
    // Alike, so they are one line until that is opened.
    let sort = format!("sort-{low}-Shapes");
    assert!(app.presented(&format!("thing-{first}")).is_none());
    let [x, y] = middle(&app, &sort);
    app.pointer_move(x, y);
    run(&mut app, 0.3);
    assert!(glows(&app));
    let closed = rect(&app, "layers")[3];
    click(&mut app, &sort);
    assert_eq!(rect(&app, "layers")[3], closed + 2.0 * LINE);
    let y = |id| rect(&app, &format!("thing-{id}"))[1];
    assert!(y(second) < y(first), "the topmost first");
    click(&mut app, &format!("thing-{first}"));
    assert_eq!(app.state.selection, [first]);
    // What cannot be selected says why.
    app.update(|c, _| crate::pages::layers::change(c, low, |layer| layer.locked = true));
    run(&mut app, 0.3);
    click(&mut app, &format!("thing-{second}"));
    assert!(app.state.selection.is_empty());
    assert!(
        app.state
            .said()
            .is_some_and(|words| words.contains("is locked"))
    );
}

#[test]
fn it_stays_where_it_is_put_and_clear_of_the_bars() {
    let mut app = app();
    let [x, y, w, h] = apart(&app);
    assert!(x + w == SIZE.0 - 20.0 && y + h > SIZE.1 / 2.0);
    let [gx, gy] = middle(&app, "layers-grip");
    drag(&mut app, [gx, gy], [-700.0, -200.0]);
    let moved = apart(&app);
    assert!((moved[0] - (x - 700.0)).abs() < 1.0, "{moved:?}");
    let kept = Panel::read(app.state.presets.prefs());
    assert_eq!(kept.place(), app.state.layers.place());
    assert_eq!(
        app_settings::pick(Set::LayersAt),
        Corner::BottomLeft as usize
    );

    // Onto the toolbar it goes beside it.
    let [gx, gy] = middle(&app, "layers-grip");
    drag(&mut app, [gx, gy], [200.0, 400.0]);
    apart(&app);
    let [gx, gy] = middle(&app, "layers-grip");
    drag(&mut app, [gx, gy], [2000.0, 2000.0]);
    apart(&app);
    for size in [
        (900.0, 620.0),
        (640.0, 480.0),
        (420.0, 520.0),
        (1600.0, 1000.0),
    ] {
        app.set_viewport(size, 1.0);
        run(&mut app, 1.0);
        let [x, y, w, h] = apart(&app);
        assert!(
            x >= 0.0 && y >= 0.0 && x + w <= size.0 && y + h <= size.1,
            "{size:?}"
        );
    }
    app.set_viewport(SIZE, 1.0);
    app.update(|c, _| {
        for _ in 0..12 {
            crate::pages::layers::add(c);
        }
    });
    run(&mut app, 1.0);
    apart(&app);
}

#[test]
fn it_folds_and_goes_away_without_touching_the_layers() {
    let mut app = app();
    let page = app.state.stack().clone();
    click(&mut app, "layers-fold");
    let [_, _, w, h] = apart(&app);
    assert_eq!([w, h], SMALL);
    assert!(Panel::read(app.state.presets.prefs()).folded);
    // It can be dragged as it is, which does not open it.
    let from = middle(&app, "layers-open");
    drag(&mut app, from, [-300.0, -300.0]);
    assert!(rect(&app, "layers")[2] == SMALL[0]);
    click(&mut app, "layers-open");
    assert_eq!(rect(&app, "layers")[2], WIDTH);

    app.update(|c, tx| {
        crate::commands::shortcuts::act(c, Command::LayersPanel, None, tx);
    });
    run(&mut app, 1.0);
    assert!(app.presented("layers").is_none());
    assert_eq!(*app.state.stack(), page);
    app.update(|c, _| app_settings::put(c, Set::LayersPanel, 1.0));
    run(&mut app, 1.0);
    assert!(app.presented("layers").is_some());
    app.update(|c, tx| crate::interface::auto_hide::focus(c, true, tx));
    run(&mut app, 1.0);
    assert!(app.presented("layers").is_none(), "focus mode");
}

#[test]
fn it_fades_while_drawing_until_the_pointer_comes_near() {
    let mut app = app();
    app.update(|c, _| app_settings::put(c, Set::FadePages, 1.0));
    for i in 0..8 {
        let y = 300.0 + 10.0 * i as f32;
        app.pointer_down(400.0, y);
        app.pointer_move(460.0, y);
        app.frame(1.0 / 30.0);
        app.pointer_up(460.0, y);
        run(&mut app, 0.8);
    }
    assert!(crate::interface::auto_hide::layers(&app.state) < 1.0);
    let [x, y] = middle(&app, "layers");
    app.pointer_move(x, y);
    run(&mut app, 0.3);
    assert_eq!(crate::interface::auto_hide::layers(&app.state), 1.0);
}

#[test]
fn a_name_is_typed_in_place_and_several_are_merged() {
    let mut app = app();
    let [low, high] = sheets(&app)[..] else {
        panic!("two layers");
    };
    app.update(|c, tx| {
        crate::commands::shortcuts::act(c, Command::RenameLayer, None, tx);
    });
    run(&mut app, 0.3);
    // A letter is not a tool here.
    for letter in ["e", "v"] {
        app.key(KeyEvent {
            key: Key::Text(letter.into()),
            mods: Mods::NONE,
        });
    }
    app.key(KeyEvent {
        key: Key::Enter,
        mods: Mods::NONE,
    });
    run(&mut app, 0.3);
    assert_eq!(app.state.stack().get(high).unwrap().name, "ev");
    assert_eq!(app.state.tool(), Tool::Pencil);

    app.update(|c, _| c.layers.picked.push(low));
    run(&mut app, 0.3);
    right_click(&mut app, high);
    hover_row(&mut app, "layer-merge", 0.3);
    click(&mut app, "layer-merge-picked");
    let all = &app.state.stack().all;
    assert!(all.len() == 1 && all[0].name == "ev" && app.state.objects().len() == 2);
}

#[test]
fn only_what_there_are_several_of_is_listed_together() {
    use crate::object::frame::Frame;
    use crate::object::text::TextBody;
    let mut app = app();
    let low = sheets(&app)[0];
    app.update(|c, _| {
        let words = Object::new(
            Frame::around([0.0, 0.0, 50.0, 20.0]),
            Body::Text(TextBody::new("Words".into(), Default::default())),
        );
        let mut list = c.objects().to_vec();
        // Between the two tiles.
        list.insert(1, words.with(|o| o.layer = low));
        c.commit_objects(list);
    });
    let told = |app: &Runtime<Canvas>| -> Vec<String> {
        let lines = lines(&app.state, low);
        let told = lines.iter().map(|line| match line {
            Line::Sort(sort, count, _) => format!("{sort:?} {count}"),
            Line::Object(o, inside) => format!("{} {inside}", called(o)),
        });
        told.collect()
    };
    assert_eq!(told(&app), ["Shapes 2", "Words false"]);
    app.update(|c, _| toggle(&mut c.layers.listed, (low, Sort::Shapes)));
    let open = told(&app);
    assert!(open.len() == 4 && open[1].ends_with("true") && open[3] == "Words false");
}

#[test]
fn it_comes_in_three_sizes_and_stays_in_its_corner() {
    let mut app = app();
    // Wide enough for the large one beside the toolbar.
    let wide = (1600.0, 1000.0);
    app.set_viewport(wide, 1.0);
    let mut last = [0.0; 2];
    for size in 0..3 {
        app.update(|c, _| app_settings::put(c, Set::LayersSize, f64::from(size)));
        run(&mut app, 1.0);
        let [x, y, w, h] = apart(&app);
        assert!(w > last[0] && h > last[1], "{size}");
        assert_eq!([x + w, y + h], [wide.0 - 20.0, wide.1 - 20.0]);
        last = [w, h];
        for id in sheets(&app) {
            let [_, _, wide, tall] = rect(&app, &sheet_key(id));
            assert!(wide > w * 0.5 && tall == sized(&app.state, CARD));
        }
        click(&mut app, "layers-fold");
        assert_eq!(
            rect(&app, "layers")[2..],
            SMALL.map(|v| sized(&app.state, v))
        );
        click(&mut app, "layers-open");
    }
    app.update(|c, _| app_settings::load(c.presets.prefs()));
    assert_eq!(app_settings::pick(Set::LayersSize), 2, "kept");
}
