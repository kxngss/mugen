//! Checks the toolbar: its buttons, order, edges, messages and how it fits narrow windows.

use rune::WheelEvent;
use super::*;
use crate::object::Kind;
use rune::{Env, Key, KeyEvent, Mods, Runtime};

fn app(size: (f32, f32)) -> Runtime<Canvas> {
    let mut app = Runtime::new(
        Canvas::default(),
        crate::canvas::window_view::view,
        size,
        Env::new(true, 1.0),
    );
    app.poll = Some(crate::canvas::frame_loop::poll);
    app.hooks.on_key_capture = Some(crate::commands::shortcuts::press);
    settle(&mut app);
    app
}

fn settle(app: &mut Runtime<Canvas>) {
    for _ in 0..40 {
        app.frame(0.03);
    }
}

fn click(app: &mut Runtime<Canvas>, key: &str) {
    let (x, y) = app.find(key).unwrap_or_else(|| panic!("no {key}"));
    app.pointer_move(x, y);
    app.pointer_down(x, y);
    app.pointer_up(x, y);
    settle(app);
}

fn right_click(app: &mut Runtime<Canvas>, key: &str) {
    let (x, y) = app.find(key).unwrap_or_else(|| panic!("no {key}"));
    app.pointer_move(x, y);
    app.button_down(x, y, PointerButton::Secondary);
    app.button_up(x, y, PointerButton::Secondary);
    settle(app);
}

fn key(app: &mut Runtime<Canvas>, key: Key) {
    app.key(KeyEvent {
        key,
        mods: Mods::NONE,
    });
    settle(app);
}

fn drag(app: &mut Runtime<Canvas>, from: [f32; 2], to: [f32; 2]) {
    app.pointer_move(from[0], from[1]);
    app.pointer_down(from[0], from[1]);
    for i in 1..=4 {
        let at = [0, 1].map(|k| from[k] + (to[k] - from[k]) * i as f32 / 4.0);
        app.pointer_move(at[0], at[1]);
        app.frame(0.016);
    }
    app.pointer_up(to[0], to[1]);
    settle(app);
}

fn rect(app: &Runtime<Canvas>, key: &str) -> [f32; 4] {
    app.presented(key).unwrap_or_else(|| panic!("no {key}")).0
}

#[test]
fn settings_and_layout_open_inside_every_window_and_close_again() {
    for size in [
        (1200.0, 800.0),
        (800.0, 600.0),
        (420.0, 500.0),
        (260.0, 480.0),
    ] {
        let mut app = app(size);
        let bar = rect(&app, "toolbar");
        let on_bar = |t: &Tool| {
            t.has_settings()
                && app
                    .state
                    .dock
                    .items
                    .iter()
                    .any(|(item, _)| *item == dock::Item::Tool(*t))
        };
        let tools = Tool::ALL.into_iter().filter(on_bar).collect::<Vec<_>>();
        for tool in tools {
            right_click(&mut app, tool.key());
            assert!(app.state.dock.open, "{size:?}");
            assert_eq!(app.state.picked(), tool);
            assert_eq!(rect(&app, "toolbar"), bar, "the bar stays where it is");
            let [x, y, w, h] = rect(&app, "tray");
            assert!(x >= 0.0 && y >= 0.0 && x + w <= size.0, "{size:?}");
            assert!(
                h > 60.0 && y + h < bar[1],
                "clear of the icons: {size:?} {h}"
            );
            // The tab hangs from the tray around the tool it belongs to.
            if let Some((tab, _)) = app.presented("tab") {
                let icon = rect(&app, tool.key());
                assert!(tab[0] < icon[0] && tab[0] + tab[2] > icon[0] + icon[2]);
                assert!(tab[1] < y + h && tab[1] + tab[3] > icon[1] + icon[3]);
            } else {
                assert!(size.0 < 500.0, "only a second row has no tab");
            }
        }
        // The same click again closes it, and so does Escape.
        right_click(&mut app, "tool-shapes");
        right_click(&mut app, "tool-shapes");
        assert!(!app.state.dock.open);
        right_click(&mut app, "tool-shapes");
        key(&mut app, Key::Escape);
        assert!(!app.state.dock.open);
        assert!(app.presented("panel").is_none());
        let folded = app.presented("tray").is_none_or(|(_, o)| o < 0.01);
        assert!(folded, "nothing of the tray is left");

        let marked = |app: &Runtime<Canvas>| {
            app.presented("bar-menu-open")
                .is_some_and(|(_, opacity)| opacity > 0.99)
        };
        assert!(!marked(&app));
        click(&mut app, file::prompts::BUTTON);
        assert!(marked(&app), "the cogwheel shows that its menu is open");
        let [x, y, w, h] = rect(&app, "app-menu");
        assert!(x >= 0.0 && y >= 0.0 && x + w <= size.0 && y + h <= size.1);
        // A press outside only closes it.
        app.pointer_down(2.0, size.1 - 2.0);
        app.pointer_up(2.0, size.1 - 2.0);
        settle(&mut app);
        assert!(!app.state.file.menu && !marked(&app));
        assert!(app.state.objects().is_empty());
    }
}

#[test]
fn the_bar_grows_into_the_settings_of_a_tool() {
    let mut app = app((1000.0, 800.0));
    let bar = rect(&app, "toolbar");
    right_click(&mut app, "tool-pencil");
    let surface = rect(&app, "toolbar-surface");
    assert!(surface[3] > bar[3] + 200.0 && surface[1] > 0.0);
    click(&mut app, "section-Brush");
    let [x, y, w, h] = rect(&app, "set-ink.size");
    drag(&mut app, [x + 8.0, y + h / 2.0], [x + w * 0.5, y + h / 2.0]);
    let size = app.state.kit.now.ink.size;
    assert!(size > 20.0, "{size}");
    click(&mut app, "reset-ink.size");
    assert_eq!(
        app.state.kit.now.ink.size,
        crate::tools::tool_options::Tools::default().ink.size
    );

    // A press on the board puts them away, and draws nothing.
    drag(&mut app, [300.0, 100.0], [500.0, 160.0]);
    assert!(!app.state.dock.open);
    assert!(app.state.objects().is_empty());
    drag(&mut app, [300.0, 100.0], [500.0, 160.0]);
    assert_eq!(app.state.objects().len(), 1);
    right_click(&mut app, "tool-pencil");

    // Another tool brings its own settings.
    click(&mut app, "tool-shapes");
    assert!(app.presented("panel-tool-shapes").is_some());
    assert!(app.presented("panel-tool-pencil").is_none());
    key(&mut app, Key::Escape);
    assert!(!app.state.dock.open);
    assert!((rect(&app, "toolbar-surface")[3] - bar[3]).abs() < 1.0);

}

#[test]
fn one_section_of_the_settings_is_open_at_a_time_and_none_at_first() {
    let mut app = app((1000.0, 800.0));
    right_click(&mut app, "tool-pencil");
    let open = |app: &Runtime<Canvas>| {
        let sections = crate::tools::fields(Tool::Pencil).iter().map(|field| field.section);
        let mut open: Vec<&str> = sections
            .filter(|title| app.state.dock.unfolded(Tool::Pencil, title))
            .collect();
        open.dedup();
        open
    };
    assert!(open(&app).is_empty());
    assert!(app.find("set-ink.size").is_none());
    click(&mut app, "section-Brush");
    assert_eq!(open(&app), ["Brush"]);
    assert!(app.find("set-ink.size").is_some());
    let other = (crate::tools::fields(Tool::Pencil).iter())
        .find(|f| f.section != "Brush" && app.find(&format!("section-{}", f.section)).is_some())
        .expect("another section")
        .section;
    // The open one may have pushed it out of the panel.
    app.update(|_, tx| tx.scroll_into_view(format!("section-{other}")));
    settle(&mut app);
    click(&mut app, &format!("section-{other}"));
    assert_eq!(open(&app), [other]);
    assert!(app.find("set-ink.size").is_none(), "the other one folds");
    click(&mut app, &format!("section-{other}"));
    assert!(open(&app).is_empty());

    click(&mut app, "panel-fold-all");
    assert!(open(&app).len() > 1, "all of them unfold");
    click(&mut app, "panel-fold-all");
    assert!(open(&app).is_empty());
}

#[test]
fn a_tool_with_nothing_to_set_does_not_speak_of_a_search() {
    let mut app = app((1000.0, 800.0));
    app.update(|_, _| crate::app::features::on_and_off::only(&[]));
    right_click(&mut app, "tool-select");
    let said = |app: &Runtime<Canvas>, words: &str| {
        let mut all = app.elements().into_iter();
        all.any(|e| e.text.is_some_and(|text| text.contains(words)))
    };
    assert!(said(&app, tr!("toolbar.panel.nothing_to_set_yet")));
    assert!(!said(&app, "No setting matches"));
}

#[test]
fn a_font_is_picked_from_a_list_and_styles_are_icons() {
    let mut app = app((1000.0, 800.0));
    right_click(&mut app, "tool-text");
    click(&mut app, "section-Font");
    let (font, style) = (rect(&app, "set-text.font"), rect(&app, "marks"));
    assert_eq!(font[1], style[1], "side by side");
    for (key, on) in [
        ("set-text.italic", [true, false, false]),
        ("set-text.strike", [true, false, true]),
        ("set-text.italic", [false, false, true]),
        ("reset-marks", [false; 3]),
    ] {
        click(&mut app, key);
        let look = &app.state.kit.now.text;
        assert_eq!([look.italic, look.underline, look.strike], on, "{key}");
    }

    let all = crate::object::text::fonts();
    let last = all[all.len() - 1];
    app.update(|c, _| c.kit.now.text.font = last.into());
    assert!(app.presented("fonts-text.font").is_none());
    click(&mut app, "set-text.font");
    let list = rect(&app, "fonts-text.font");
    let picked = rect(&app, &format!("font-{last}"));
    assert!(
        picked[1] >= list[1] && picked[1] + picked[3] <= list[1] + list[3] + 1.0,
        "{picked:?} in {list:?}"
    );
    // However many fonts there are, only those near the ones in sight are made.
    let made = all
        .iter()
        .filter(|f| app.find(&format!("font-{f}")).is_some());
    assert!(made.count() < 50);
    // Escape folds the list and leaves the panel.
    key(&mut app, Key::Escape);
    assert!(app.presented("fonts-text.font").is_none());
    assert!(app.state.dock.open);

    // Typing searches, and Enter takes the best match without a tool being picked.
    click(&mut app, "set-text.font");
    for letter in ["i", "n", "t", "e", "r"] {
        key(&mut app, Key::Text(letter.into()));
    }
    assert_eq!(app.state.picked(), Tool::Text);
    key(&mut app, Key::Enter);
    assert_eq!(app.state.kit.now.text.font, "Inter");
    assert_eq!(app.state.kit.recent_fonts, ["Inter"]);
    assert!(app.presented("fonts-text.font").is_none());

    // The arrows walk from the font in use, over the titles, and keep their row in sight.
    if all.len() > 20 {
        click(&mut app, "set-text.font");
        for _ in 0..15 {
            app.key(KeyEvent {
                key: Key::Down,
                mods: Mods::NONE,
            });
        }
        key(&mut app, Key::Down);
        let list = rect(&app, "fonts-text.font");
        let on = rect(&app, &format!("font-{}", all[15]));
        assert!(on[1] >= list[1] && on[1] + on[3] <= list[1] + list[3] + 1.0);
        key(&mut app, Key::Enter);
        assert_eq!(app.state.kit.now.text.font, all[15]);

        click(&mut app, "set-text.font");
        click(&mut app, "font-recent-Inter");
        assert_eq!(app.state.kit.now.text.font, "Inter");
        assert!(app.presented("fonts-text.font").is_none());
    }
}

#[test]
fn the_panel_glides_to_an_opened_list_of_fonts() {
    let mut app = app((1000.0, 720.0));
    right_click(&mut app, "tool-text");
    click(&mut app, "section-Font");
    let (x, y) = app.find("set-text.font").unwrap();
    app.pointer_move(x, y);
    app.pointer_down(x, y);
    app.pointer_up(x, y);
    let start = rect(&app, "set-text.font")[1];
    let mut last = start;
    for _ in 0..60 {
        app.frame(1.0 / 60.0);
        let now = rect(&app, "set-text.font")[1];
        assert!((now - last).abs() < 30.0, "jumped from {last} to {now}");
        last = now;
    }
    assert!(start - last > 60.0, "it moved");
    let (list, tray) = (rect(&app, "fonts-text.font"), rect(&app, "tray"));
    assert!(list[1] + list[3] <= tray[1] + tray[3]);
}

#[test]
fn numbers_and_searches_are_typed_without_picking_tools() {
    let mut app = app((1000.0, 800.0));
    app.update(|c, _| c.dock.open = true);
    settle(&mut app);
    click(&mut app, "section-Brush");
    click(&mut app, "number-ink.size");
    for digit in ["4", "2"] {
        key(&mut app, Key::Text(digit.into()));
    }
    key(&mut app, Key::Enter);
    assert_eq!(app.state.kit.now.ink.size, 42.0);
    click(&mut app, "type-search");
    for letter in ["t", "e", "x", "t", "u", "r"] {
        key(&mut app, Key::Text(letter.into()));
    }
    assert_eq!(app.state.picked(), Tool::Pencil);
    assert_eq!(app.state.dock.search.text.as_str(), "textur");
    assert!(app.presented("set-ink.grain").is_some());
    assert!(app.presented("set-ink.size").is_none());
}

#[test]
fn a_control_dragged_over_a_selection_is_one_step_to_undo() {
    let mut app = app((1000.0, 800.0));
    click(&mut app, "tool-shapes");
    drag(&mut app, [300.0, 100.0], [420.0, 200.0]);
    assert_eq!(app.state.objects().len(), 1);
    assert_eq!(app.state.objects()[0].kind(), Kind::Shape);
    app.update(|c, _| c.dock.open = true);
    settle(&mut app);
    let before = app.state.objects()[0].rev;
    app.update(|c, _| c.dock.search = rune::TextEdit::new("outline width"));
    settle(&mut app);
    let [x, y, w, h] = rect(&app, "set-shapes.width");
    drag(
        &mut app,
        [x + 10.0, y + h / 2.0],
        [x + w * 0.6, y + h / 2.0],
    );
    assert_ne!(app.state.objects()[0].rev, before);
    app.update(|c, _| c.undo());
    assert_eq!(app.state.objects()[0].rev, before);
    app.update(|c, _| c.undo());
    assert!(app.state.objects().is_empty());
}

#[test]
fn the_panel_scrolls_under_the_wheel_and_leaves_the_board_alone() {
    let mut app = app((1000.0, 700.0));
    app.update(|c, _| c.dock.open = true);
    settle(&mut app);
    click(&mut app, "section-Brush");
    app.wheel_event(WheelEvent::new(0.0, 5000.0));
    settle(&mut app);
    for key in ["preview", "set-ink.size", "section-Brush"] {
        let before = rect(&app, "preview")[1];
        let zoom = app.state.zoom();
        let (x, y) = app.find(key).unwrap();
        app.pointer_move(x, y);
        app.wheel_event(WheelEvent::new(0.0, -120.0).at(x, y));
        settle(&mut app);
        let down = rect(&app, "preview")[1];
        assert!(down < before - 20.0, "{key}: {before} to {down}");
        app.wheel_event(WheelEvent::new(0.0, 5000.0).at(x, y));
        settle(&mut app);
        assert_eq!(rect(&app, "preview")[1], before, "{key}");
        assert_eq!(app.state.zoom(), zoom);
    }
}

#[test]
fn the_picked_tool_is_raised_and_the_others_stand_in_the_bar() {
    let mut app = app((1000.0, 800.0));
    let bar = rect(&app, "toolbar");
    let things = |app: &Runtime<Canvas>| {
        ["tool-pencil", "tool-eraser", "tool-shapes"].map(|tool| {
            let [x, y, w, h] = rect(app, &format!("thing-{tool}"));
            assert!(x >= bar[0] && x + w <= bar[0] + bar[2] && h > 0.0);
            bar[1] - y
        })
    };
    assert!(things(&app)[0] > 5.0, "over the edge: {:?}", things(&app));
    assert!(things(&app)[1] < -5.0 && things(&app)[2] < -5.0);
    assert!(app.presented("tool-selection").unwrap().1 < 0.01);
    click(&mut app, "tool-eraser");
    assert!(things(&app)[1] > 5.0 && things(&app)[0] < -5.0);
    // The card grows where it lies, and stays in the bar.
    let flat = things(&app)[2];
    click(&mut app, "tool-shapes");
    assert!(
        (flat + 2.0..-3.0).contains(&things(&app)[2]),
        "{:?}",
        things(&app)
    );
    click(&mut app, "tool-eraser");
    // Under its settings it stays clear of them.
    right_click(&mut app, "tool-eraser");
    let [_, y, _, h] = rect(&app, "tray");
    assert!(things(&app)[1] < bar[1] - y - h, "{:?}", things(&app));
    click(&mut app, "tool-hand");
    assert!(things(&app).iter().all(|up| *up < -5.0));
    assert!(app.presented("tool-selection").unwrap().1 > 0.99);
}

#[test]
fn a_preset_brings_its_own_pen() {
    let mut app = app((1000.0, 800.0));
    assert!(app.presented("pen-Pencil").is_some());
    right_click(&mut app, "tool-pencil");
    click(&mut app, "preset-0-Highlighter");
    assert!(app.presented("pen-Highlighter").is_some());
    assert!(app.presented("pen-Pencil").is_none());
}

#[test]
fn the_settings_open_and_fold_as_one_piece() {
    let mut app = app((1000.0, 800.0));
    let bar = rect(&app, "toolbar-surface");
    let icon = rect(&app, "tool-pencil");
    let press = |app: &mut Runtime<Canvas>, key: &str| {
        let (x, y) = app.find(key).unwrap();
        app.pointer_move(x, y);
        app.button_down(x, y, PointerButton::Secondary);
        app.button_up(x, y, PointerButton::Secondary);
    };
    let run = |app: &mut Runtime<Canvas>, frames: usize| -> Vec<[f32; 4]> {
        let mut seen = Vec::new();
        for _ in 0..frames {
            app.frame(1.0 / 60.0);
            let [x, y, w, h] = rect(app, "toolbar-surface");
            seen.push([x, y, w, h]);
            assert_eq!(rect(app, "tool-pencil"), icon, "the icons stand still");
            // The tray keeps the same distance from every side of the bar.
            let [tx, ty, tw, th] = rect(app, "tray");
            if th > 20.0 {
                assert!((tx - x - 5.0).abs() < 0.6 && (ty - y - 5.0).abs() < 0.6);
                assert!((x + w - tx - tw - 5.0).abs() < 0.6, "{x} {w} {tx} {tw}");
                assert!((ty + th + 8.0 - bar[1]).abs() < 0.6, "{ty} {th}");
            }
            // Settings only ever move up into their places, by a little.
            if let Some((panel, _)) = app.presented("panel") {
                assert!(
                    (panel[0] - x - 5.0).abs() < 1.0,
                    "never sideways: {panel:?}"
                );
            }
        }
        seen
    };
    let smooth = |seen: &[[f32; 4]], way: f32| {
        let steps: Vec<f32> = seen.windows(2).map(|w| (w[1][3] - w[0][3]) * way).collect();
        assert!(steps.iter().all(|s| *s >= -0.1), "one way only: {steps:?}");
        for pair in steps.windows(2) {
            let jerk = (pair[1] - pair[0]).abs();
            assert!(jerk < 20.0, "no jolt: {steps:?}");
        }
    };

    press(&mut app, "tool-shapes");
    app.frame(1.0 / 60.0);
    assert!(
        app.presented("panel").is_some(),
        "made before the bar opens"
    );
    assert_eq!(rect(&app, "toolbar-surface"), bar);
    let seen = run(&mut app, 45);
    smooth(&seen, 1.0);
    let end = seen[44];
    assert!(end[3] > bar[3] + 200.0);
    assert_eq!(seen[40], end, "it lands instead of creeping");
    for key in ["preview", "tool-presets", "section-Shape"] {
        assert!(app.presented(key).unwrap().1 > 0.98, "{key}");
    }

    // To another tool's settings it stays open.
    press(&mut app, "tool-text");
    assert!(run(&mut app, 45).iter().all(|at| *at == end));

    press(&mut app, "tool-text");
    let seen = run(&mut app, 40);
    smooth(&seen, -1.0);
    assert_eq!(seen[39], bar);
    assert!(app.presented("panel").is_none());

    // Turned back halfway, it goes on from where it is.
    press(&mut app, "tool-text");
    let mut seen = run(&mut app, 14);
    press(&mut app, "tool-text");
    seen.extend(run(&mut app, 50));
    press(&mut app, "tool-text");
    run(&mut app, 45);
    press(&mut app, "tool-text");
    run(&mut app, 4);
    let faint = app.presented("preview").unwrap().1;
    press(&mut app, "tool-text");
    run(&mut app, 1);
    let next = app.presented("preview").unwrap().1;
    assert!(next <= faint + 0.02, "no flash: {faint} to {next}");
    run(&mut app, 45);
    assert!(app.presented("preview").unwrap().1 > 0.98);
    press(&mut app, "tool-text");
    run(&mut app, 45);
    let steps = seen.windows(2).map(|w| (w[1][3] - w[0][3]).abs());
    assert!(steps.fold(0.0, f32::max) < 60.0, "{seen:?}");
    assert_eq!(seen[63], bar);
}

#[test]
fn the_tab_never_covers_a_setting() {
    use rune::render::cpu_boot::{Scene, Target, paint};
    const W: u32 = 1000;
    const H: u32 = 800;
    // The bar alone: the painter here has no shaders, which the page is made with.
    let mut app = Runtime::new(
        Canvas::default(),
        |c: &Canvas, _: &mut rune::Cx<Canvas>| view(c, (W as f32, H as f32)),
        (W as f32, H as f32),
        Env::new(true, 1.0),
    );
    app.poll = Some(crate::canvas::frame_loop::poll);
    settle(&mut app);
    right_click(&mut app, "tool-pencil");
    // Low enough for its boxes to scroll past the edge.
    click(&mut app, "section-Pressure and speed");
    let [x, y, w, h] = rect(&app, "tray");
    let tab = rect(&app, "tab");
    assert!(tab[1] < y + h - 8.0, "it reaches into the tray");
    app.pointer_move(x + w / 2.0, y + h / 2.0);
    // Whatever stands over the picked tool shows as it scrolls by, right down to the edge.
    let mut most = 0;
    for _ in 0..12 {
        app.wheel_event(WheelEvent::new(0.0, -9.0).at(x + w / 2.0, y + h / 2.0));
        settle(&mut app);
        let mut pixels = vec![0; (W * H * 4) as usize];
        let scene = Scene::new(
            app.instances(),
            &app.text.atlas,
            &app.images,
            (W, H),
            [0.0; 4],
        )
        .spatial_nodes(app.spatial_nodes());
        paint(&scene, &mut Target::new(&mut pixels, W, H), 1).unwrap();
        let at = |x: f32, y: f32| {
            let i = (y as usize * W as usize + x as usize) * 4;
            pixels[i..i + 3].iter().map(|v| i32::from(*v)).sum::<i32>()
        };
        // The tab squares the tray's rounded corner, which is this wide.
        let spot: Vec<i32> = (6..14)
            .flat_map(|dy| (14..19).map(move |dx| (dx as f32, dy as f32)))
            .map(|(dx, dy)| at(x + dx, y + h - dy))
            .collect();
        most = most.max(spot.iter().max().unwrap() - spot.iter().min().unwrap());
    }
    assert!(most > 30, "a bare box over the settings: {most}");
}

#[test]
fn controls_take_after_the_page() {
    let mut app = app((1000.0, 800.0));
    let on = |rgb| crate::interface::theme::Theme::on(rune::Color::srgb(rgb), true);
    assert_eq!(*app.state.theme(), on(0x535353));
    let slate = crate::interface::theme::PAPERS[1].1;
    app.update(|c, _| {
        let mut paper = c.paper().clone();
        paper.color = Some(slate);
        c.set_paper(paper);
    });
    app.frame(1.0 / 60.0);
    let to = on(slate);
    assert!(*app.state.theme() != to, "not at one blow");
    settle(&mut app);
    assert_eq!(*app.state.theme(), to);

    // Black ink is lost on it, and the panel says so.
    app.update(|c, _| {
        c.dock.open = true;
        c.dock.unfold(Tool::Pencil, Some("Brush"));
        c.kit.now.ink.color = Some(0x15161a);
    });
    settle(&mut app);
    assert!(app.presented("hard-to-see").is_some());
    app.update(|c, _| c.kit.now.ink.color = Some(0xf7f7fa));
    settle(&mut app);
    assert!(app.presented("hard-to-see").is_none());
}

#[test]
fn the_panel_is_dragged_higher_and_stays_so_until_reset() {
    let mut app = app((1000.0, 800.0));
    right_click(&mut app, "tool-pencil");
    assert!(app.find("panel-reset-height").is_none());
    let high = rect(&app, "toolbar-surface")[3];
    let (x, y) = app.find("panel-grip").expect("the edge");
    drag(&mut app, [x, y], [x, y - 80.0]);
    settle(&mut app);
    assert!(rect(&app, "toolbar-surface")[3] > high + 40.0);
    let kept = crate::toolbar::Dock::read(app.state.presets.prefs()).height;
    assert!(kept.is_some(), "it is there after a restart");
    click(&mut app, "panel-reset-height");
    assert!((rect(&app, "toolbar-surface")[3] - high).abs() < 1.0);
    assert!(crate::toolbar::Dock::read(app.state.presets.prefs()).height.is_none());
}

#[test]
fn pins_and_unfolded_sections_are_kept_and_a_section_resets() {
    let mut app = app((1000.0, 800.0));
    right_click(&mut app, "tool-pencil");
    click(&mut app, "section-Brush");
    app.update(|c, _| c.kit.now.ink.opacity = 40.0);
    settle(&mut app);
    click(&mut app, "reset-section-Brush");
    assert!(app.find("reset-section-Brush").is_none(), "nothing in it is changed now");
    click(&mut app, "pin-ink.size");
    let kept = crate::toolbar::Dock::read(app.state.presets.prefs());
    assert!(kept.pinned(Tool::Pencil, "ink.size"));
    assert!(kept.unfolded(Tool::Pencil, "Brush"));
    assert!(app.presented("pinned").is_some());
}

#[test]
fn turning_the_wheel_over_a_tool_changes_its_size() {
    let mut app = app((1000.0, 800.0));
    let had = app.state.kit.now.ink.size;
    let (x, y) = app.find("tool-pencil").expect("the pencil");
    app.wheel_event(rune::WheelEvent::new(0.0, 120.0).at(x, y));
    settle(&mut app);
    assert!(app.state.kit.now.ink.size > had);
}

#[test]
fn a_colour_is_taken_from_the_board_and_the_minimap_goes_there() {
    let mut app = app((1000.0, 800.0));
    app.update(|c, _| c.set_tool(Tool::Shapes));
    drag(&mut app, [300.0, 200.0], [420.0, 320.0]);
    app.update(|c, _| {
        c.kit.now.ink.color = None;
        c.kit.now.shapes.look.stroke_color = Some(0x123456);
        c.set_tool(Tool::Pencil);
    });
    let had = app.state.objects()[0].own_color();
    app.update(|c, _| crate::tools::eyedropper::start(c));
    settle(&mut app);
    drag(&mut app, [300.0, 260.0], [300.0, 260.0]);
    assert_eq!(app.state.kit.now.ink.color, had);
    assert_eq!(app.state.objects().len(), 1, "the click drew nothing");

    let before = app.state.world_view();
    let [x, y, w, h] = rect(&app, "minimap");
    drag(&mut app, [x + w - 20.0, y + h / 2.0], [x + w - 20.0, y + h / 2.0]);
    assert!(app.state.world_view()[0] > before[0], "it went to the right");
}

#[test]
fn the_eyedropper_is_put_away_by_escape_another_tool_and_a_new_board() {
    for how in ["escape", "tool", "board"] {
        let mut app = app((1000.0, 800.0));
        app.update(|c, _| c.set_tool(Tool::Select));
        app.update(|c, _| crate::tools::eyedropper::start(c));
        settle(&mut app);
        match how {
            "escape" => key(&mut app, Key::Escape),
            "tool" => app.update(|c, _| c.set_tool(Tool::Pencil)),
            _ => app.update(|c, tx| crate::file::new_board(c, tx)),
        }
        assert!(!app.state.dock.dropping, "{how}");
        app.update(|c, _| c.set_tool(Tool::Pencil));
        drag(&mut app, [200.0, 200.0], [400.0, 200.0]);
        assert_eq!(app.state.objects().len(), 1, "{how}: the first stroke draws");
    }
}

#[test]
fn a_shape_without_a_fill_takes_a_colour_for_its_outline() {
    let mut app = app((1000.0, 800.0));
    app.update(|c, _| {
        c.kit.now.shapes.look.stroke_color = Some(0x123456);
        c.set_tool(Tool::Shapes);
    });
    drag(&mut app, [300.0, 200.0], [420.0, 320.0]);
    app.update(|c, _| {
        c.kit.now.shapes.look.stroke_color = None;
        crate::tools::eyedropper::start(c);
    });
    drag(&mut app, [300.0, 260.0], [300.0, 260.0]);
    let look = &app.state.kit.now.shapes.look;
    assert_eq!((look.color, look.stroke_color), (None, Some(0x123456)));
}

#[test]
fn the_minimap_covers_neither_the_pages_nor_the_tool_settings() {
    let over = |a: [f32; 4], b: [f32; 4]| (0..2).all(|i| a[i] < b[i] + b[i + 2] && b[i] < a[i] + a[i + 2]);
    let shown = |app: &Runtime<Canvas>| app.elements().iter().any(|e| e.key.as_deref() == Some("minimap"));
    let mut app = app((1000.0, 800.0));
    for corner in 0..4 {
        app.update(|c, _| crate::app_settings::put(c, Set::PagesAt, f64::from(corner)));
        settle(&mut app);
        click(&mut app, "show-pages");
        assert!(!over(rect(&app, "minimap"), rect(&app, "pages")), "{corner}");
        click(&mut app, "hide-pages");
    }
    right_click(&mut app, "tool-text");
    assert!(!shown(&app) || !over(rect(&app, "minimap"), rect(&app, "panel")));
    // A small window has no room for it.
    app.set_viewport((240.0, 320.0), 1.0);
    settle(&mut app);
    assert!(!shown(&app));
}

#[test]
fn a_drag_on_the_minimap_moves_as_far_as_the_pointer_does() {
    let mut app = app((1000.0, 800.0));
    let [x, y, w, h] = rect(&app, "minimap");
    let at = [x + w - 4.0, y + h / 2.0];
    app.pointer_move(at[0], at[1]);
    app.pointer_down(at[0], at[1]);
    app.frame(0.016);
    let pressed = app.state.world_view()[0];
    for i in 0..6 {
        app.pointer_move(at[0], at[1] + (i % 2) as f32 * 0.5 + 0.5);
        app.frame(0.016);
    }
    app.pointer_up(at[0], at[1]);
    settle(&mut app);
    assert!((app.state.world_view()[0] - pressed).abs() < 1.0);
}

#[test]
fn the_minimap_and_the_ruler_keep_up_with_moves_that_come_between_frames() {
    let mut app = app((1000.0, 800.0));
    app.update(|c, _| c.toggle_ruler());
    settle(&mut app);
    for key in ["ruler-knob", "minimap-grip"] {
        let [x, y, w, h] = rect(&app, key);
        let at = [x + w / 2.0, y + h / 2.0];
        app.pointer_move(at[0], at[1]);
        app.pointer_down(at[0], at[1]);
        app.frame(0.016);
        for i in 1..=4 {
            app.pointer_move(at[0] - 10.0 * i as f32, at[1]);
        }
        app.frame(0.016);
        app.frame(0.016);
        assert!((rect(&app, key)[0] - x + 40.0).abs() < 1.0, "{key} while held");
        app.pointer_up(at[0] - 40.0, at[1]);
        settle(&mut app);
        assert!((rect(&app, key)[0] - x + 40.0).abs() < 1.0, "{key} let go");
    }
}

#[test]
fn the_ruler_lies_under_the_toolbar() {
    let mut app = app((1000.0, 800.0));
    app.update(|c, _| {
        c.set_tool(Tool::Select);
        c.toggle_ruler();
    });
    settle(&mut app);
    let [x, y, w, h] = rect(&app, "ruler-knob");
    let (to_x, to_y) = app.find("tool-pencil").expect("the pencil");
    drag(&mut app, [x + w / 2.0, y + h / 2.0], [to_x, to_y]);
    click(&mut app, "tool-pencil");
    assert_eq!(app.state.tool(), Tool::Pencil);
}
