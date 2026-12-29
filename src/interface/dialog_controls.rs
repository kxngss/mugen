//! The controls of the settings window, in the colours of the area they are in.

use super::dialog_parts::{PANEL, SMALL};
use crate::app_settings::window::tell;
use crate::app_settings::{Entry, Kind, get, keep, put, show};
use crate::canvas::Canvas;
use crate::interface::icons::line_icon_w;
use crate::interface::motion::{self, FLIP, FOLLOW};
use crate::interface::panel_controls::{CHEVRON, label, pressable};
use crate::interface::pointers::dress;
use crate::interface::slider::{Slide, slide};
use crate::interface::surfaces;
use crate::interface::theme::area::Area;
use rune::{Color, Cursor, Drag, El, Phase, TextStyle, Tx, el, row, text};
use std::f32::consts::PI;

/// An icon as fine as its size asks for.
pub fn icon(paths: &'static [&'static str], size: f32, color: Color) -> El {
    line_icon_w(paths, size, color, size / 12.0)
}

fn said(words: impl Into<String>, size: f32, color: Color) -> El {
    text(words.into())
        .font(TextStyle::new(size, 520.0))
        .color(color)
}

/// Something to press with a word on it.
pub fn button(
    key: &str,
    words: &'static str,
    a: &Area,
    press: impl Fn(&mut Canvas, &mut Tx) + 'static,
) -> El {
    let [rest, over, down] = a.control();
    pressable(key, words, a, press)
        .h(32.0)
        .px(14.0)
        .radius(PANEL)
        .fill(rest)
        .hover_fill(over)
        .press_fill(down)
        .child(said(words, 13.0, a.ink))
}

/// Something to press with only an icon on it.
pub fn icon_button(
    key: impl Into<String>,
    name: impl Into<String>,
    icon: &'static [&'static str],
    [size, drawn]: [f32; 2],
    a: &Area,
    press: impl Fn(&mut Canvas, &mut Tx) + 'static,
) -> El {
    let name = name.into();
    pressable(key, name.clone(), a, press)
        .size(size, size)
        .radius(SMALL)
        .center()
        .help(name)
        .child(self::icon(icon, drawn, a.icon))
}

/// Yes or no. Its knob sets off after `wait` seconds.
pub fn switch(
    key: impl Into<String>,
    name: impl Into<String>,
    on: bool,
    wait: f32,
    a: &Area,
    flip: impl Fn(&mut Canvas, &mut Tx) + 'static,
) -> El {
    let ([rest, over, down], line) = if on {
        (a.main(), Color::TRANSPARENT)
    } else {
        (a.control(), a.edge())
    };
    pressable(key, name, a, flip)
        .role("switch")
        .checked(on)
        .size(42.0, 25.0)
        .radius(13.0)
        .fill(rest)
        .border(1.0, line)
        .hover_fill(over)
        .press_fill(down)
        .child(
            el().absolute(3.0, 3.0)
                .size(19.0, 19.0)
                .radius(9.5)
                .fill(if on { a.deep } else { a.quiet })
                .offset(if on { 17.0 } else { 0.0 }, 0.0)
                .offset_motion(FLIP.after(wait))
                .pixel_snap_offset(false),
        )
}

/// What is picked among a setting's choices, which open under it. A `mark` stands before the words.
pub fn choice(
    key: &'static str,
    name: &'static str,
    mark: Option<El>,
    picked: &str,
    open: bool,
    a: &Area,
    press: impl Fn(&mut Canvas, &mut Tx) + 'static,
) -> El {
    pressable(key, format!("{name}: {picked}"), a, press)
        .expanded(open)
        .min_h(34.0)
        .py(5.0)
        .pl(12.0)
        .pr(8.0)
        .gap(7.0)
        .radius(PANEL)
        .fill(if open {
            a.control()[0]
        } else {
            Color::TRANSPARENT
        })
        .children(mark)
        .child(
            said(picked, 13.5, a.readout)
                .shrink()
                .wrap(),
        )
        .child(
            icon(CHEVRON, 15.0, a.icon)
                .rotate(if open { PI } else { 0.0 })
                .rotate_motion(FOLLOW),
        )
}

/// What hangs from a control, over the window.
pub fn raised(a: &Area) -> El {
    surfaces::floating(el(), 24.0, a)
        .radius(PANEL)
        .fill(a.raised)
        .border(1.0, a.line())
        .hit()
        .cursor(dress(Cursor::Default))
}

/// A setting's number, in the same box as the page's settings and the tools have.
pub fn slider(c: &Canvas, entry: &'static Entry, width: f32, a: &Area) -> El {
    let Kind::Slide {
        min,
        max,
        step,
        unit,
    } = entry.kind
    else {
        return el();
    };
    let (set, now) = (entry.set, get(entry.set));
    let held = c.app_settings.as_ref().is_some_and(|d| d.holds(set));
    let of = Slide {
        key: entry.key.to_owned(),
        id: entry.key,
        name: crate::interface::i18n::label(entry.name),
        named: true,
        range: [min, max],
        now,
        step,
        unit: crate::interface::i18n::label(unit.trim_start()),
        share: Some(((now - min) / (max - min)) as f32),
        held,
        off: !crate::app_settings::works(set),
    };
    slide(c, of, width, a, move |c, value| put(c, set, value))
        .on_drag(move |c: &mut Canvas, d: &mut Drag, _: &mut Tx| {
            if d.phase == Phase::Down {
                tell(c, |dialog| dialog.hold(set, get(set)));
            }
            if d.phase == Phase::Up {
                let mut had = None;
                tell(c, |dialog| had = dialog.let_go());
                if let Some(had) = had.filter(|_| d.cancelled()) {
                    show(set, had);
                }
                // One write for the whole drag.
                keep(c, set);
            } else {
                let part = f64::from(crate::interface::i18n::fraction(d.x, d.w));
                show(set, min + part * (max - min));
            }
        })
        .on_step(move |c: &mut Canvas, steps: i32, _: &mut Tx| {
            // A page is five of them.
            let steps = if steps.abs() == 10 { steps / 2 } else { steps };
            put(c, set, get(set) + f64::from(steps) * step);
        })
        .on_step_limit(move |c: &mut Canvas, last: bool, _: &mut Tx| {
            put(c, set, if last { max } else { min });
        })
}

/// Takes a control out of reach while it does nothing.
pub fn idle(control: El, when: bool) -> El {
    crate::interface::panel_controls::off(control, when)
}

/// Keys joined by a quieter plus.
pub fn joined(caps: &[String], a: &Area) -> El {
    let parts = caps.iter().enumerate().flat_map(|(i, cap)| {
        let plus = (i > 0).then(|| label("+", 12.5, a.quiet.alpha(0.6)));
        plus.into_iter()
            .chain([label(cap.clone(), 12.5, a.readout)])
    });
    row().gap(3.0).children(parts)
}

/// How a line or a category rises into its place, the `order`th to come.
pub fn rises(order: usize) -> f32 {
    motion::delay(crate::app_settings::Set::Tabs, 0.045 * order.min(6) as f32)
}
