//! The icon buttons, tooltips and menu rows that the bars and panels over the board share.

use super::motion::Paced;
use crate::app_settings::{self, Set};
use crate::canvas::Canvas;
use crate::interface::icons::line_icon;
use crate::interface::motion::{HOVER, LEAVE, PRESS, RELEASE};
use crate::interface::pointers::dress;
use crate::interface::surfaces;
use crate::interface::theme::Theme;
use rune::{Color, Cursor, El, TextStyle, Transition, Tx, col, row, text};
use std::f32::consts::PI;

pub(crate) const DOTS: &[&str] = &["M5 12h.1M12 12h.1M19 12h.1"];
pub(crate) const PLUS: &[&str] = &["M5 12h14M12 5v14"];

pub(crate) fn button(
    key: impl Into<String>,
    label: impl Into<String>,
    t: &Theme,
    press: impl Fn(&mut Canvas, &mut Tx) + 'static,
) -> El {
    row()
        .key(key.into())
        .role("button")
        .label(label.into())
        .focusable(true)
        .hit()
        .focus_ring(1.5, -1.5, t.focus)
        .cursor(dress(Cursor::Pointer))
        .size(32.0, 32.0)
        .center()
        .radius(12.0)
        .hover_fill(t.highlight.alpha(0.085))
        .press_fill(t.highlight.alpha(0.14))
        .press_scale(0.9)
        .hover_motion(HOVER, LEAVE)
        .press_motion(PRESS, RELEASE)
        .on_press(press)
}

/// A button's tooltip: what it does, and the keys that do the same.
pub(crate) fn tip(button: El, what: &str, keys: Vec<String>) -> El {
    button
        .help(what)
        .help_keys(keys)
        .help_delay(app_settings::tip_delay())
}

// Lid wider than the body, small handle, body narrowing to rounded feet, two ribs.
pub(crate) const DELETE: [&str; 4] = [
    "M5 7h14",
    "M10 7V5.5a1 1 0 0 1 1-1h2a1 1 0 0 1 1 1V7",
    "M7.5 7l.7 10.5a2 2 0 0 0 2 1.5h3.6a2 2 0 0 0 2-1.5l.7-10.5",
    "M10.5 11v4.5M13.5 11v4.5",
];

/// A line of a menu: its icon and name. The colors are the name's and the icon's.
pub(crate) fn menu_item(
    key: impl Into<String>,
    label: impl Into<String>,
    (color, icon_color): (Color, Color),
    icon: &'static [&'static str],
    t: &Theme,
) -> El {
    let label = label.into();
    row()
        .key(key.into())
        .role("menuitem")
        .label(label.clone())
        .focusable(true)
        .hit()
        .focus_ring(1.5, -1.5, t.focus)
        .cursor(dress(Cursor::Pointer))
        .min_h(30.0)
        .py(4.0)
        .px(10.0)
        .gap(10.0)
        .items_center()
        .radius(9.0)
        .hover_fill(t.highlight.alpha(0.085))
        .press_fill(t.highlight.alpha(0.14))
        .hover_motion(HOVER, LEAVE)
        .press_motion(PRESS, RELEASE)
        .child(line_icon(icon, 16.0, icon_color))
        .child(
            text(label)
                .font(TextStyle::new(13.0, 500.0))
                .color(color)
                .grow(1.0)
                .shrink()
                .wrap(),
        )
}

pub(crate) fn menu_surface(key: &'static str, label: &'static str, t: &Theme) -> El {
    surfaces::rim(surfaces::floating(col(), 18.0, t), t)
        .key(key)
        .role("menu")
        .label(label)
        .focus_group()
        .w(172.0)
        .padding(4.0)
        .radius(13.0)
        .linear_gradient(PI, [(0.0, t.raised), (1.0, t.surface)])
        .transition(
            Transition::scale(0.96)
                .combined(Transition::opacity())
                .paced(HOVER.of(Set::Menus), LEAVE),
        )
}
