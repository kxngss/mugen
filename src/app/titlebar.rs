//! The window's caption: three quiet buttons, and a drag strip that lights up under
//! the pointer.

use crate::app_settings::{self, Set};
use crate::canvas::Canvas;
use crate::interface::layout;
use crate::interface::motion::{HOVER, LEAVE, PRESS, RELEASE};
use crate::interface::pointers::dress;
use crate::interface::theme::Theme;
use rune::{Cursor, El, PointerPress, Shape, Tx, el, row};
use std::f32::consts::PI;

/// Height of the drag strip and of the buttons; the window's titlebar band.
pub const BAND: f32 = 36.0;
const GROUP: &str = "titlebar";
const BUTTON_W: f32 = 46.0;
/// Width of the three window buttons.
pub const CONTROLS: f32 = 3.0 * BUTTON_W;
/// The soft rounded fill behind the hovered button, centred in its hit area.
const PILL: (f32, f32) = (42.0, 30.0);
pub const ICON: f32 = 18.0;

/// Reach of the light that follows the pointer; taller than the band so it spills onto the board.
const GLOW_R: f32 = 320.0;
const GLOW_H: f32 = 88.0;
/// The light starts to show this far below the window's top edge.
const GLOW_REACH: f32 = 140.0;
const GLYPH_PRESS: f32 = 0.85;
const FILL_FROM: f32 = 0.85;

// Fluent System Icons (Microsoft, MIT), 16 regular: subtract, maximize, square
// multiple, dismiss.
const ICON_MINIMIZE: &str = "M3 8c0-.28.22-.5.5-.5h9a.5.5 0 0 1 0 1h-9A.5.5 0 0 1 3 8";
const ICON_MAXIMIZE: &str = "M4.5 3C3.67 3 3 3.67 3 4.5v7c0 .83.67 1.5 1.5 1.5h7c.83 0 1.5-.67 1.5-1.5v-7c0-.83-.67-1.5-1.5-1.5zm0 1h7c.28 0 .5.22.5.5v7a.5.5 0 0 1-.5.5h-7a.5.5 0 0 1-.5-.5v-7c0-.28.22-.5.5-.5";
const ICON_RESTORE: &str = "M5.08 4c.21-.58.77-1 1.42-1H10a3 3 0 0 1 3 3v3.5c0 .65-.42 1.2-1 1.41V6a2 2 0 0 0-2-2zM4.5 5h5c.83 0 1.5.67 1.5 1.5v5c0 .83-.67 1.5-1.5 1.5h-5A1.5 1.5 0 0 1 3 11.5v-5C3 5.67 3.67 5 4.5 5m0 1a.5.5 0 0 0-.5.5v5c0 .28.22.5.5.5h5a.5.5 0 0 0 .5-.5v-5a.5.5 0 0 0-.5-.5z";
const ICON_CLOSE: &str = "m2.59 2.72.06-.07a.5.5 0 0 1 .63-.06l.07.06L8 7.29l4.65-4.64a.5.5 0 0 1 .7.7L8.71 8l4.64 4.65c.18.17.2.44.06.63l-.06.07a.5.5 0 0 1-.63.06l-.07-.06L8 8.71l-4.65 4.64a.5.5 0 0 1-.7-.7L7.29 8 2.65 3.35a.5.5 0 0 1-.06-.63l.06-.07z";

/// Close is in the corner on either side.
fn ordered<T>(mut buttons: [T; 3], left: bool) -> [T; 3] {
    if left {
        buttons.rotate_right(1);
    }
    buttons
}

/// For the window's root: tracks the pointer, and lights the top while it is near enough.
pub fn follow(canvas: &mut Canvas, at: PointerPress) {
    canvas.glow = (at.y < GLOW_REACH).then_some([at.x, at.y]);
    canvas.calm.pointer = Some([at.x, at.y]);
}

/// How strongly the light shows: nothing at `GLOW_REACH`, all of it at the window's top edge.
fn strength(pointer: Option<[f32; 2]>) -> f32 {
    pointer.map_or(0.0, |[_, y]| (1.0 - y / GLOW_REACH).clamp(0.0, 1.0))
}

/// Moves the window; double-click maximizes it and right-click opens the system menu.
pub fn strip(theme: &Theme, pointer: Option<[f32; 2]>, width: f32, light_paper: bool) -> El {
    let at = pointer.map_or(0.5, |[x, _]| x / width.max(1.0));
    let light = strength(pointer);
    // Pastels vanish on light paper, so the liquid's deeper colours take their place there.
    let (wash, near, far) = if light_paper {
        (theme.titlebar_light, theme.cobalt, theme.violet)
    } else {
        (theme.titlebar, theme.reflection_cool, theme.reflection_warm)
    };
    el().key("titlebar-drag")
        .pin(Some(0.0), Some(0.0), Some(0.0), None)
        .h(BAND)
        .cursor(dress(Cursor::Default))
        .hover_group_shared(GROUP)
        .hover_motion(HOVER, LEAVE)
        // A soft wash that melts into the board, edged by a liquid reflection.
        .child(
            el().absolute(0.0, 0.0)
                .w_full()
                .h(BAND)
                .linear_gradient(PI, [(0.0, wash), (1.0, wash.alpha(0.0))])
                .opacity(light)
                .a11y_hidden(),
        )
        // Both lights keep a fixed box and move only their centre: moving the box drops the
        // strip's hover until the next commit.
        .child(
            el().absolute(0.0, 0.0)
                .w_full()
                .h(GLOW_H)
                .radial_gradient(
                    [at, 0.0],
                    [GLOW_R, GLOW_H],
                    [
                        (0.0, near.alpha(0.48)),
                        (0.45, far.alpha(0.18)),
                        (1.0, far.alpha(0.0)),
                    ],
                )
                .opacity(light)
                .a11y_hidden(),
        )
        .child(
            el().absolute(0.0, 0.0)
                .w_full()
                .h(2.0)
                .radial_gradient(
                    [at, 0.5],
                    [GLOW_R, 8.0],
                    [
                        (0.0, theme.rim_light),
                        (0.3, near),
                        (0.65, far.alpha(0.7)),
                        (1.0, far.alpha(0.0)),
                    ],
                )
                .opacity(light)
                .a11y_hidden(),
        )
        // Keep pointer moves in the client area on Windows so the strip stays lit.
        .window_drag_thresholded()
}

/// Minimize, maximize or restore, and close, pinned to their top corner and hidden until
/// the pointer is in the strip or one of them has keyboard focus, unless they are to stay.
/// In focus mode, `alone`, none of them stays.
pub fn controls(
    theme: &Theme,
    alone: bool,
    maximized: bool,
    focused: bool,
    light_paper: bool,
) -> El {
    let (max_label, max_icon) = maximize(maximized);
    // Dimmer while another window has the focus.
    let shown = if focused { 1.0 } else { 0.45 };
    let resting = match app_settings::pick(Set::WindowButtons) {
        always if alone || always == 0 => 0.0,
        _ => shown,
    };
    let left = layout::buttons_left();
    let buttons = [
        button(
            "window-minimize",
            tr!("titlebar.minimize"),
            ICON_MINIMIZE,
            theme,
            light_paper,
            false,
            |_: &mut Canvas, tx: &mut Tx| tx.minimize(),
        ),
        button(
            "window-maximize",
            max_label,
            max_icon,
            theme,
            light_paper,
            false,
            |canvas: &mut Canvas, tx: &mut Tx| {
                if canvas.guest.is_some() {
                    return;
                }
                // A window that glided to fill the screen has to come back the same way.
                let seconds = if canvas.plays(Set::Maximize) {
                    crate::app::window_maximize::DURATION / crate::interface::motion::rate() as f32
                } else if crate::app::window_maximize::filled() {
                    0.0
                } else {
                    return tx.toggle_maximized();
                };
                if !crate::app::window_maximize::toggle_maximized(seconds) {
                    tx.toggle_maximized();
                }
            },
        ),
        button(
            "window-close",
            tr!("common.close"),
            ICON_CLOSE,
            theme,
            light_paper,
            true,
            // The native close button's path, so a save prompt can intercept it.
            |_: &mut Canvas, tx: &mut Tx| tx.request_user_close(),
        ),
    ];
    let buttons = row()
        .group_opacity(resting, shown)
        .group_motion(HOVER, LEAVE)
        .children(ordered(buttons, left));
    row()
        .key("window-controls")
        .role("group")
        .label(tr!("titlebar.window_controls"))
        .pin(left.then_some(0.0), Some(0.0), (!left).then_some(0.0), None)
        .hover_group_shared(GROUP)
        .hover_motion(HOVER, LEAVE)
        .child(buttons)
}

/// The maximize button's name and glyph: it restores while the window is maximized.
fn maximize(maximized: bool) -> (&'static str, &'static str) {
    if maximized {
        (tr!("titlebar.restore"), ICON_RESTORE)
    } else {
        (tr!("titlebar.maximize"), ICON_MAXIMIZE)
    }
}

/// A soft fill swells in behind the hovered or focused button and the close button's glyph turns red.
fn button(
    key: &'static str,
    label: &'static str,
    path: &'static str,
    theme: &Theme,
    light_paper: bool,
    close: bool,
    on_press: impl Fn(&mut Canvas, &mut Tx) + 'static,
) -> El {
    // Dark glyphs on light paper, light ones on dark.
    let (ink, danger) = if light_paper {
        (theme.ink_dark, theme.danger_dark)
    } else {
        (theme.ink, theme.danger)
    };
    let tone = if close { danger } else { ink };
    let (fill, press) = if close {
        (tone.alpha(0.14), tone.alpha(0.24))
    } else {
        (tone.alpha(0.07), tone.alpha(0.13))
    };
    let glyph = |color, at_rest, hovered| {
        el().size(ICON, ICON)
            .shape(Shape::new().fill_svg(path, color).view_box(16.0, 16.0))
            .a11y_hidden()
            .absolute((BUTTON_W - ICON) / 2.0, (BAND - ICON) / 2.0)
            .group_opacity(at_rest, hovered)
            .group_press_scale(GLYPH_PRESS)
            .group_motion(HOVER, LEAVE)
    };
    el().key(key)
        .role("button")
        .label(label)
        .help(label)
        .help_delay(app_settings::tip_delay())
        .focusable(true)
        .focus_ring(1.5, -5.0, theme.focus)
        .focus_ring_radius(6.0)
        .size(BUTTON_W, BAND)
        .hit()
        .cursor(dress(Cursor::Pointer))
        .hover_group_shared(key)
        .press_group()
        .hover_motion(HOVER, LEAVE)
        .press_motion(PRESS, RELEASE)
        .on_press(on_press)
        .child(
            el().absolute((BUTTON_W - PILL.0) / 2.0, (BAND - PILL.1) / 2.0)
                .size(PILL.0, PILL.1)
                .radius(6.0)
                .fill(fill)
                .group_opacity(0.0, 1.0)
                .group_press()
                .press_fill(press)
                .scale(FILL_FROM)
                .group_scale(1.0 / FILL_FROM)
                .group_motion(HOVER, LEAVE)
                .a11y_hidden(),
        )
        .child(glyph(ink, 1.0, 0.0))
        .child(glyph(tone, 0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::window_view::view;
    use rune::{Env, PointerButton, Runtime};

    fn app(size: (f32, f32)) -> Runtime<Canvas> {
        let mut app = Runtime::new(Canvas::default(), view, size, Env::new(true, 1.0));
        app.frame(0.0);
        app
    }

    fn settle(app: &mut Runtime<Canvas>) {
        for _ in 0..15 {
            app.frame(0.05);
        }
    }

    fn rect(app: &Runtime<Canvas>, key: &str) -> [f32; 4] {
        app.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(key) && !e.exiting)
            .unwrap_or_else(|| panic!("missing {key}"))
            .rect
    }

    fn click(app: &mut Runtime<Canvas>, key: &str) {
        let [x, y, w, h] = rect(app, key);
        app.pointer_down(x + w / 2.0, y + h / 2.0);
        app.pointer_up(x + w / 2.0, y + h / 2.0);
        settle(app);
    }

    fn has(app: &Runtime<Canvas>, key: &str) -> bool {
        app.elements()
            .iter()
            .any(|e| e.key.as_deref() == Some(key) && !e.exiting)
    }

    fn label(app: &Runtime<Canvas>, key: &str) -> String {
        app.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(key))
            .and_then(|e| e.label)
            .unwrap()
    }

    fn untouched(app: &Runtime<Canvas>) {
        assert!(app.state.page().strokes().is_empty());
        assert_eq!(app.state.page().origin, [12.0, 12.0]);
        assert_eq!(app.state.zoom(), 1.0);
    }

    #[test]
    fn buttons_ask_the_window_for_minimize_maximize_and_close() {
        let mut app = app((800.0, 600.0));
        let minimized = format!("{:?}", app.host.minimize);
        click(&mut app, "window-minimize");
        assert_ne!(
            format!("{:?}", app.host.minimize),
            minimized,
            "asked to minimize"
        );
        assert!(!app.take_toggle_maximized() && !app.take_user_close_request());
        click(&mut app, "window-maximize");
        assert!(app.take_toggle_maximized());
        assert!(!app.take_user_close_request());
        click(&mut app, "window-close");
        assert!(app.take_user_close_request());
        assert!(
            app.shell_request.is_none(),
            "close goes through the user path"
        );
        untouched(&app);
    }

    #[test]
    fn buttons_sit_in_order_at_the_corner() {
        let app = app((800.0, 600.0));
        let [mx, my, mw, mh] = rect(&app, "window-minimize");
        let [xx, _, xw, _] = rect(&app, "window-maximize");
        let [cx, cy, cw, _] = rect(&app, "window-close");
        assert!(mx + mw <= xx && xx + xw <= cx, "minimize, maximize, close");
        assert_eq!([mw, mh, my], [BUTTON_W, BAND, 0.0]);
        assert_eq!([cx + cw, cy], [800.0, 0.0], "close reaches the corner");
    }

    #[test]
    fn close_is_in_the_corner_on_either_side() {
        let mut app = app((800.0, 600.0));
        for left in [0.0, 1.0] {
            app.update(|c, _| app_settings::put(c, Set::ButtonsAt, left));
            settle(&mut app);
            let [x, _, w, _] = rect(&app, "window-close");
            let corner = if left == 1.0 { x } else { x + w };
            assert_eq!(corner, if left == 1.0 { 0.0 } else { 800.0 });
        }
    }

    #[test]
    fn tab_reaches_the_buttons_last() {
        let mut app = app((800.0, 600.0));
        let mut order = Vec::new();
        for _ in 0..40 {
            app.key(rune::KeyEvent {
                key: rune::Key::Tab,
                mods: Default::default(),
            });
            app.frame(0.02);
            let key = app
                .elements()
                .into_iter()
                .find(|e| e.focused)
                .and_then(|e| e.key);
            if order.last() != Some(&key) {
                order.push(key);
            }
        }
        let keys: Vec<_> = order.into_iter().flatten().collect();
        let at = |k: &str| {
            keys.iter()
                .position(|x| x == k)
                .unwrap_or_else(|| panic!("{k} not in {keys:?}"))
        };
        assert!(at("tool-pencil") < at("window-minimize"));
        assert!(at("show-pages") < at("window-minimize"));
        assert!(
            at("window-minimize") < at("window-maximize")
                && at("window-maximize") < at("window-close")
        );
        assert!(at("zoom-in") < at("window-minimize"));
    }

    #[test]
    fn the_strip_is_invisible_and_pressing_it_draws_pans_and_zooms_nothing() {
        let mut app = app((800.0, 600.0));
        let [_, _, w, h] = rect(&app, "titlebar-drag");
        assert_eq!((w, h), (800.0, BAND));
        let strip = app
            .elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("titlebar-drag"))
            .unwrap();
        assert!(!strip.focusable && strip.label.is_none());
        for button in [
            PointerButton::Primary,
            PointerButton::Middle,
            PointerButton::Secondary,
        ] {
            app.button_down(500.0, 10.0, button);
            app.pointer_move(540.0, 20.0);
            app.pointer_move(560.0, 5.0);
            app.button_up(560.0, 5.0, button);
            app.frame(1.0 / 60.0);
            untouched(&app);
        }
        app.pointer_down(500.0, 10.0);
        app.pointer_up(500.0, 10.0);
        untouched(&app);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn caption_uses_client_messages_for_hover_and_thresholded_drag() {
        let app = app((800.0, 600.0));
        let drag =
            |app: &Runtime<Canvas>, x, y| format!("{:?}", app.core().window_drag_hit_at(x, y));
        assert!(drag(&app, 500.0, 10.0).contains("Client"));
        assert!(
            drag(&app, 500.0, 40.0).contains("Client"),
            "below the strip"
        );
        for key in ["window-minimize", "window-maximize", "window-close"] {
            let [x, y, w, h] = rect(&app, key);
            assert!(
                drag(&app, x + w / 2.0, y + h / 2.0).contains("Client"),
                "{key}"
            );
        }
        let [x, y, w, _] = rect(&app, "show-pages");
        assert!(
            drag(&app, x + w / 2.0, y + 2.0).contains("Client"),
            "the sidebar keeps its presses"
        );
        let [x, ..] = rect(&app, "pages");
        assert!(drag(&app, x + 1.0, 21.0).contains("Client"));
    }

    #[test]
    fn a_stroke_from_the_board_keeps_drawing_through_the_strip() {
        let mut app = app((800.0, 600.0));
        app.pointer_down(500.0, 120.0);
        for y in [90.0, 60.0, 35.0, 20.0, 5.0, 20.0, 60.0] {
            app.pointer_move(500.0 + (60.0 - y) / 4.0, y);
            app.frame(1.0 / 60.0);
        }
        app.pointer_up(520.0, 100.0);
        app.frame(1.0 / 60.0);
        let strokes = &app.state.page().strokes();
        assert_eq!(strokes.len(), 1);
        let lines = strokes[0].lines(app.state.page().origin, 1.0, [800.0, 600.0]);
        assert!(
            lines.iter().any(|l| l[3] < 12.0),
            "ink reaches the top of the strip"
        );
        for pair in lines.windows(2) {
            assert_eq!(pair[0][2..4], pair[1][0..2], "no gap in the stroke");
        }
    }

    #[test]
    fn the_light_follows_the_pointer_and_leaves_drawing_alone() {
        let mut app = app((800.0, 600.0));
        for x in [500.0, 300.0] {
            app.pointer_move(x, 10.0);
            app.frame(0.0);
            assert_eq!(app.state.glow, Some([x, 10.0]));
        }
        app.pointer_move(400.0, GLOW_REACH + 10.0);
        app.frame(0.0);
        assert_eq!(app.state.glow, None, "too far down");
        app.pointer_down(400.0, BAND + 6.0);
        for k in 1..6 {
            app.pointer_move(400.0 + 10.0 * k as f32, BAND + 6.0 + 15.0 * k as f32);
            app.frame(1.0 / 60.0);
        }
        app.pointer_up(450.0, BAND + 81.0);
        app.frame(1.0 / 60.0);
        assert_eq!(app.state.page().strokes().len(), 1);
    }

    #[test]
    fn the_light_grows_toward_the_top_and_goes_out_with_the_pointer() {
        let lit: Vec<_> = [GLOW_REACH, 100.0, 50.0, 10.0, 0.0]
            .map(|y| strength(Some([0.0, y])))
            .into();
        assert!(lit.windows(2).all(|w| w[0] < w[1]), "{lit:?}");
        assert_eq!((lit[0], lit[4]), (0.0, 1.0));

        let mut app = app((800.0, 600.0));
        app.pointer_move(400.0, 10.0);
        app.frame(0.0);
        app.pointer_leave();
        app.frame(0.0);
        assert_eq!(app.state.glow, None, "the pointer left the window");
    }

    #[test]
    fn the_maximize_button_follows_the_window_state() {
        let mut app = app((800.0, 600.0));
        assert_eq!(label(&app, "window-maximize"), "Maximize");
        app.set_maximized(true);
        app.frame(1.0 / 60.0);
        assert_eq!(label(&app, "window-maximize"), "Restore");
        app.set_maximized(false);
        app.frame(1.0 / 60.0);
        assert_eq!(label(&app, "window-maximize"), "Maximize");
        assert_eq!(maximize(true), ("Restore", ICON_RESTORE));
        assert_eq!(maximize(false), ("Maximize", ICON_MAXIMIZE));
    }

    /// Opacity of each button's resting glyph, then its lit one, left to right.
    fn glyphs(app: &Runtime<Canvas>) -> Vec<f32> {
        let [x, y, w, h] = rect(app, "window-controls");
        app.elements()
            .into_iter()
            .filter(|e| e.rect[2] == ICON && e.rect[3] == ICON)
            .filter(|e| e.rect[0] >= x && e.rect[1] >= y && e.rect[0] < x + w && e.rect[1] < y + h)
            .map(|e| e.opacity)
            .collect()
    }

    /// How strongly the three buttons as a whole, then each button's two glyphs, show.
    fn shown(app: &Runtime<Canvas>) -> (f32, Vec<f32>) {
        let [x, y, w, h] = rect(app, "window-controls");
        let row = app
            .elements()
            .into_iter()
            .find(|e| e.rect == [x, y, w, h] && e.key.is_none())
            .unwrap();
        (row.opacity, glyphs(app))
    }

    #[test]
    fn buttons_hide_until_the_pointer_is_in_the_titlebar() {
        let mut app = app((800.0, 600.0));
        app.window_focus(true);
        settle(&mut app);
        assert!(shown(&app).0 < 0.02, "hidden at rest");

        app.pointer_move(400.0, BAND + 6.0);
        settle(&mut app);
        assert!(shown(&app).0 < 0.02, "still hidden below the strip");

        app.pointer_move(400.0, 10.0);
        settle(&mut app);
        assert!(shown(&app).0 > 0.98, "shown along the strip");

        let [x, y, w, h] = rect(&app, "window-maximize");
        app.pointer_move(x + w / 2.0, y + h / 2.0);
        settle(&mut app);
        let (row, g) = shown(&app);
        assert!(
            row > 0.98 && g[3] > 0.9 && g[2] < 0.1 && g[1] < 0.1,
            "{row} {g:?}"
        );

        app.pointer_move(400.0, 300.0);
        settle(&mut app);
        assert!(shown(&app).0 < 0.02, "hidden again");

        app.window_focus(false);
        app.pointer_move(400.0, 10.0);
        app.frame(0.0);
        settle(&mut app);
        assert!((shown(&app).0 - 0.45).abs() < 0.02, "dimmer when unfocused");
    }

    #[test]
    fn keyboard_focus_reveals_the_buttons() {
        let mut app = app((800.0, 600.0));
        for _ in 0..40 {
            app.key(rune::KeyEvent {
                key: rune::Key::Tab,
                mods: Default::default(),
            });
            app.frame(0.02);
            if app
                .elements()
                .iter()
                .any(|e| e.focused && e.key.as_deref() == Some("window-minimize"))
            {
                break;
            }
        }
        settle(&mut app);
        assert!(shown(&app).0 > 0.4);
    }

    #[test]
    fn the_sidebar_never_reaches_under_the_buttons() {
        for size in [
            (240.0, 320.0),
            (360.0, 400.0),
            (405.0, 500.0),
            (420.0, 500.0),
            (800.0, 600.0),
            (1200.0, 800.0),
        ] {
            let mut app = app(size);
            for open in [false, true] {
                if open {
                    click(&mut app, "show-pages");
                }
                let pages = rect(&app, "pages");
                let [bx, ..] = rect(&app, "window-minimize");
                assert!(
                    pages[1] >= BAND || pages[0] + pages[2] <= bx,
                    "{size:?} open={open}: sidebar {pages:?} vs buttons at x={bx}"
                );
                assert!(
                    pages[0] + pages[2] <= size.0 && pages[1] + pages[3] <= size.1,
                    "{size:?} fits"
                );
            }
        }
        // Wide windows keep the sidebar where it was.
        let app = app((800.0, 600.0));
        assert_eq!(rect(&app, "pages")[..2], [20.0, 20.0]);
    }

    #[test]
    fn the_sidebar_button_under_the_strip_still_works() {
        let mut app = app((800.0, 600.0));
        let [x, y, w, h] = rect(&app, "show-pages");
        assert!(
            y < BAND && y + h > BAND - 4.0,
            "the button overlaps the strip"
        );
        let at = (x + w / 2.0, (y + BAND - 2.0) / 2.0);
        assert!(!has(&app, "hide-pages"));
        app.pointer_down(at.0, at.1);
        app.pointer_up(at.0, at.1);
        settle(&mut app);
        assert!(has(&app, "hide-pages"), "the sidebar opened");
        untouched(&app);
    }
}
