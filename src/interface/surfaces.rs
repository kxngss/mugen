//! What Mugen' surfaces are made of: a matte sheet a little lighter at the top, a fine rim, and
//! shadows in the tone of what lies under them.

use crate::canvas::Canvas;
use crate::interface::pointers::dress;
use crate::interface::surfaces;
use crate::interface::theme::Theme;
use rune::{
    Color, Cursor, Drag, El, PointerButton, Shadow, TextStyle, Tx, WheelEvent, el, row, text,
};
use std::f32::consts::PI;

/// The glass across the whole parent, which clips it to its own corners.
pub fn glass(alpha: f32, t: &Theme) -> El {
    el().absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .linear_gradient(
            PI,
            [
                (0.0, t.surface_top.alpha(alpha)),
                (1.0, t.surface_low.alpha(alpha)),
            ],
        )
        .a11y_hidden()
}

/// The edge a raised control catches light on.
pub fn chrome(radius: f32, t: &Theme) -> El {
    el().absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .radius(radius)
        .box_shadow(Shadow {
            x: 0.0,
            y: 1.0,
            blur: 0.0,
            spread: 0.0,
            color: t.rim_light.alpha(0.22),
            inset: true,
        })
        .a11y_hidden()
}

/// A hairline, brighter where the light falls on it.
pub fn rim(surface: El, t: &Theme) -> El {
    surface.border_linear_gradient(
        1.0,
        PI,
        [
            (0.0, t.rim_light.alpha(0.30)),
            (1.0, t.rim_base.alpha(0.22)),
        ],
    )
}

/// A close shadow for the edge and a wide one for the height.
pub fn floating(surface: El, height: f32, t: &Theme) -> El {
    let shadow = |y, blur, alpha| Shadow {
        x: 0.0,
        y,
        blur,
        spread: 0.0,
        color: t.shade.alpha(alpha),
        inset: false,
    };
    surface
        .box_shadow(shadow(1.0, 4.0, 0.34))
        .box_shadow(shadow(height * 0.5, height * 1.5, 0.34))
}

pub(crate) fn words(words: impl Into<String>, size: f32, color: Color) -> El {
    text(words.into())
        .font(TextStyle::new(size, 490.0).features("'tnum' 1"))
        .color(color)
}

/// A floating surface of glass. It keeps presses and the wheel from the board under it.
pub(crate) fn card(key: &'static str, [width, height]: [f32; 2], radius: f32, t: &Theme) -> El {
    let shape = row().size(width, height).radius(radius);
    let glass = el()
        .absolute(0.0, 0.0)
        .size(width, height)
        .clip_rounded(radius)
        .child(surfaces::glass(0.96, t));
    surfaces::rim(surfaces::floating(shape, 14.0, t), t)
        .key(key)
        .child(glass)
        .hit()
        .cursor(dress(Cursor::Default))
        .pointer_buttons([PointerButton::Middle, PointerButton::Secondary])
        .on_drag(|_: &mut Canvas, _: &mut Drag, _: &mut Tx| {})
        .on_wheel(|_: &mut Canvas, _: WheelEvent, _: &mut Tx| true)
        .on_magnify(|_: &mut Canvas, _: rune::MagnifyEvent, _: &mut Tx| true)
}
