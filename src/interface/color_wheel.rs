//! Choosing a color: the plane of saturation and brightness, the strip of hues, and hex codes.

use crate::canvas::Canvas;
use crate::interface::theme::Theme;
use rune::{Color, Cursor, Drag, El, ElementShader, Key, KeyEvent, Phase, ShaderSpec, Tx, col, el};
use std::cell::OnceCell;

const STRIP: f32 = 16.0;

/// `#RRGGBB`, without the alpha Rune adds.
pub fn hex(color: Color) -> String {
    color.hex()[..7].to_uppercase()
}

/// Reads `#RRGGBB` or `#RGB`, with or without the `#`.
pub fn parse(typed: &str) -> Option<u32> {
    let typed = typed.trim();
    let digits = typed.strip_prefix('#').unwrap_or(typed);
    if !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let value = u32::from_str_radix(digits, 16).ok()?;
    match digits.len() {
        6 => Some(value),
        3 => Some(
            [8, 4, 0]
                .iter()
                .fold(0, |all, shift| (all << 8) | (((value >> shift) & 15) * 17)),
        ),
        _ => None,
    }
}

/// Hue, saturation and brightness, each 0 to 1. Kept while picking, so greys and black remember
/// the hue they came from.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hsv {
    h: f32,
    s: f32,
    v: f32,
}

impl Hsv {
    pub fn new(rgb: u32) -> Self {
        let [r, g, b] = [16, 8, 0].map(|s| ((rgb >> s) & 255) as f32 / 255.0);
        let (max, min) = (r.max(g).max(b), r.min(g).min(b));
        let span = max - min;
        let h = if span == 0.0 {
            0.0
        } else if max == r {
            ((g - b) / span).rem_euclid(6.0)
        } else if max == g {
            (b - r) / span + 2.0
        } else {
            (r - g) / span + 4.0
        };
        Self {
            h: h / 6.0,
            s: if max > 0.0 { span / max } else { 0.0 },
            v: max,
        }
    }

    pub fn rgb(self) -> u32 {
        [0.0, 2.0 / 3.0, 1.0 / 3.0].iter().fold(0, |all, shift| {
            let k = (self.h + shift).fract() * 6.0;
            let pure = ((k - 3.0).abs() - 1.0).clamp(0.0, 1.0);
            let c = self.v * (1.0 - self.s * (1.0 - pure));
            (all << 8) | (c * 255.0).round() as u32
        })
    }

    /// `self` when it stands for `rgb` already, which keeps the hue of a grey.
    pub fn follow(self, rgb: u32) -> Self {
        if self.rgb() == rgb {
            self
        } else {
            let next = Self::new(rgb);
            Self {
                h: if next.s == 0.0 { self.h } else { next.h },
                ..next
            }
        }
    }
}

thread_local! {
    static SPEC: OnceCell<ShaderSpec> = const { OnceCell::new() };
}

fn surface(hue: f32, strip: bool) -> ElementShader {
    let spec = SPEC.with(|spec| {
        spec.get_or_init(|| ShaderSpec::new(include_str!("color_wheel.wgsl")))
            .clone()
    });
    ElementShader::new(spec)
        .uniform_f32(hue)
        .uniform_f32(if strip { 1.0 } else { 0.0 })
}

/// Where a colour being picked has got to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Try,
    Keep,
    Drop,
}

/// Follows a drag with `at`, which turns 0 to 1 across and down into a colour.
fn drag(
    c: &mut Canvas,
    d: &Drag,
    hsv: Option<Hsv>,
    at: fn(Hsv, f32, f32) -> Hsv,
    put: &impl Fn(&mut Canvas, Hsv, Step),
) {
    let Some(hsv) = hsv else {
        return;
    };
    match d.phase {
        Phase::Up if d.cancelled() => put(c, hsv, Step::Drop),
        Phase::Up => put(c, hsv, Step::Keep),
        _ => {
            let part = |v: f32, of: f32| (v / of.max(1.0)).clamp(0.0, 1.0);
            put(c, at(hsv, part(d.x, d.w), part(d.y, d.h)), Step::Try);
        }
    }
}

/// The square that marks the picked spot.
fn handle(x: f32, y: f32, size: [f32; 2], color: Color, t: &Theme) -> El {
    el().absolute(x - size[0] / 2.0, y - size[1] / 2.0)
        .size(size[0], size[1])
        .fill(color)
        .border(2.0, t.on_selected)
        .outline(1.0, 0.0, t.shadow.alpha(0.65))
}

/// The plane of saturation and brightness over the strip of hues. `read` tells the colour being
/// picked, and `put` takes each new one.
pub fn wheel(
    hsv: Hsv,
    [width, plane_h]: [f32; 2],
    t: &Theme,
    read: fn(&Canvas) -> Option<Hsv>,
    put: impl Fn(&mut Canvas, Hsv, Step) + Clone + 'static,
) -> El {
    let color = Color::srgb(hsv.rgb());
    let (on_plane, on_strip, on_keys) = (put.clone(), put.clone(), put.clone());
    let plane = el()
        .key("color-plane")
        .role("slider")
        .label(tr!("settings.picker.saturation_and_brightness"))
        .a11y_value(tr!(
            "settings.picker.saturation_saturation_brightness_brightness",
            saturation = format!("{:.0}", hsv.s * 100.0),
            brightness = format!("{:.0}", hsv.v * 100.0)
        ))
        .range_value(f64::from(hsv.s), 0.0, 1.0)
        .focusable(true)
        .hit()
        .focus_ring(1.5, 2.0, t.focus)
        .cursor(Cursor::Crosshair)
        .size(width, plane_h)
        .instant_changes()
        .on_drag(move |c: &mut Canvas, d: &mut Drag, _: &mut Tx| {
            drag(
                c,
                d,
                read(c),
                |hsv, x, y| Hsv {
                    s: x,
                    v: 1.0 - y,
                    ..hsv
                },
                &on_plane,
            )
        })
        .on_key(move |c: &mut Canvas, key: &KeyEvent, _: &mut Tx| {
            let step = if key.mods.shift { 0.1 } else { 0.01 };
            let [x, y] = match key.key {
                Key::Left => [-step, 0.0],
                Key::Right => [step, 0.0],
                Key::Up => [0.0, step],
                Key::Down => [0.0, -step],
                _ => return false,
            };
            let next = Hsv {
                s: (hsv.s + x).clamp(0.0, 1.0),
                v: (hsv.v + y).clamp(0.0, 1.0),
                ..hsv
            };
            on_keys(c, next, Step::Try);
            on_keys(c, next, Step::Keep);
            true
        })
        .child(
            el().absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .fill(color)
                .shader(surface(hsv.h, false)),
        )
        .child(handle(
            hsv.s * width,
            (1.0 - hsv.v) * plane_h,
            [14.0, 14.0],
            color,
            t,
        ));
    let strip = el()
        .key("color-hue")
        .role("slider")
        .label(tr!("settings.picker.hue"))
        .a11y_value(format!("{:.0}°", hsv.h * 360.0))
        .range_value(f64::from(hsv.h * 360.0), 0.0, 360.0)
        .focusable(true)
        .hit()
        .focus_ring(1.5, 2.0, t.focus)
        .cursor(Cursor::ResizeEw)
        .size(width, STRIP)
        .instant_changes()
        .on_drag(move |c: &mut Canvas, d: &mut Drag, _: &mut Tx| {
            // The far end is red again, which would throw the handle back to the start.
            drag(
                c,
                d,
                read(c),
                |hsv, x, _| Hsv {
                    h: x.min(0.999),
                    ..hsv
                },
                &on_strip,
            )
        })
        .on_step(move |c: &mut Canvas, steps: i32, _: &mut Tx| {
            let h = (hsv.h + steps as f32 / 360.0).clamp(0.0, 0.999);
            put(c, Hsv { h, ..hsv }, Step::Try);
            put(c, Hsv { h, ..hsv }, Step::Keep);
        })
        .child(
            el().absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .fill(color)
                .shader(surface(0.0, true)),
        )
        .child(handle(
            hsv.h * width,
            STRIP / 2.0,
            [8.0, STRIP + 6.0],
            Color::srgb(
                Hsv {
                    s: 1.0,
                    v: 1.0,
                    ..hsv
                }
                .rgb(),
            ),
            t,
        ));
    col().gap(14.0).child(plane).child(strip)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_survive_the_trip_through_hue() {
        for rgb in [0x000000, 0xffffff, 0xff0000, 0x123266, 0xf5efe0, 0x4fae7a] {
            assert_eq!(Hsv::new(rgb).rgb(), rgb, "{rgb:06x}");
        }
    }

    #[test]
    fn grey_keeps_the_hue_it_came_from() {
        let blue = Hsv::new(0x3050ff);
        let grey = blue.follow(0x808080);
        assert_eq!((grey.h, grey.s), (blue.h, 0.0));
        assert_eq!(grey.follow(0x808080), grey);
    }

    #[test]
    fn hex_codes_long_and_short() {
        assert_eq!(parse(" #F5EFE0 "), Some(0xf5efe0));
        assert_eq!(parse("1af"), Some(0x11aaff));
        for wrong in ["", "#12", "12345g", "#1234567", "+12345"] {
            assert_eq!(parse(wrong), None, "{wrong}");
        }
    }
}
