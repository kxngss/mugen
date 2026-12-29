//! The app's one slider: a box with its name, its number, which can be typed, and how far along it
//! is.

use crate::canvas::Canvas;
use crate::interface;
use crate::interface::motion::LEAVE;
use crate::interface::panel_controls::{hairline, picked_fill, well};
use crate::interface::surfaces::words;
use crate::interface::theme::Theme;
use crate::toolbar::controls::{RADIUS, ROW};
use rune::{Anim, Cursor, El, Key, KeyEvent, TextEdit, TextStyle, Tx, el, row, text_input};

/// A number as it is shown and typed: no more places than its step has.
pub(crate) fn number(value: f64, step: f64) -> String {
    let places = if step >= 1.0 {
        0
    } else if step >= 0.1 {
        1
    } else {
        2
    };
    let text = format!("{value:.places$}");
    if places > 0 {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

/// What a slider shows.
pub struct Slide {
    pub key: String,
    /// What the number being typed is known by.
    pub id: &'static str,
    pub name: &'static str,
    /// Whether the name stands beside it already.
    pub named: bool,
    pub range: [f64; 2],
    pub now: f64,
    pub step: f64,
    pub unit: &'static str,
    /// How far along it is. Places on the board have no end to be a share of.
    pub share: Option<f32>,
    /// What is dragged stays under the pointer. Every other change slides there.
    pub held: bool,
    /// Whether it does nothing now.
    pub off: bool,
}

/// Its number and unit, as they are read out.
pub fn says(of: &Slide) -> String {
    format!("{}{}", number(of.now, of.step), spaced(of.unit))
}

/// The app's one slider, a box in the colours `t`: its name on the left, the number on the right, and
/// how far along it is behind them. The caller sets it as it is dragged. A click on the number lets one type, which
/// `put` takes.
pub fn slide(
    c: &Canvas,
    of: Slide,
    width: f32,
    t: &Theme,
    put: impl Fn(&mut Canvas, f64) + Clone + 'static,
) -> El {
    let name = of.name;
    let read = says(&of);
    let fill = |share: f32| {
        el().absolute(0.0, 0.0)
            .size(width * share, ROW)
            .fill(picked_fill(t)[0].alpha(0.13))
    };
    let edge = |share: f32| {
        el().absolute((width * share - 2.0).max(0.0), 8.0)
            .size(2.0, ROW - 16.0)
            .radius(1.0)
            .fill(t.icon)
            .group_opacity(0.35, 0.9)
            .group_motion(Anim::INSTANT, LEAVE)
    };
    let readout = readout(c, &of, [64.0, 12.5], t, put.clone());
    let strip = row()
        .key(of.key)
        .role("slider")
        .label(name)
        .a11y_value(read)
        .range_value(of.now, of.range[0], of.range[1])
        .focusable(true)
        .hit()
        .hover_group()
        .focus_ring(1.5, 1.0, t.focus)
        .cursor(Cursor::ResizeEw)
        .size(width, ROW)
        .px(10.0)
        .items_center()
        .radius(RADIUS)
        .clip_rounded(RADIUS)
        .fill(well(t))
        .border(1.0, hairline(t))
        .hover_border(t.highlight.alpha(0.2))
        .hover_motion(Anim::INSTANT, LEAVE)
        .on_set_value(move |c: &mut Canvas, next: f64, _: &mut Tx| put(c, next))
        .children(of.share.map(fill))
        .children(of.share.map(edge))
        .child(
            words(if of.named { "" } else { name }, 12.5, t.ink)
                .grow(1.0)
                .shrink()
                .truncate(),
        )
        .child(readout);
    let strip = if of.held {
        strip.instant_changes()
    } else {
        strip
    };
    interface::panel_controls::off(strip, of.off)
}

/// The number of a slider, `width` points long while it is typed in, which a press lets be typed.
pub fn readout(
    c: &Canvas,
    of: &Slide,
    [width, size]: [f32; 2],
    t: &Theme,
    put: impl Fn(&mut Canvas, f64) + Clone + 'static,
) -> El {
    let (id, name) = (of.id, of.name);
    let shown = number(of.now, of.step);
    let read = says(of);
    let typing = c.dock.typing.as_ref().filter(|(typed, _)| *typed == id);
    let take = {
        let put = put.clone();
        move |c: &mut Canvas| {
            if let Some((_, edit)) = c.dock.typing.take()
                && let Some(n) = typed_number(&edit)
            {
                put(c, n);
            }
        }
    };
    match typing {
        Some((_, edit)) => {
            let left = take.clone();
            text_input(edit, TextStyle::new(size, 520.0).features("'tnum' 1"))
                .single_line()
                .key("type-number")
                .label(name)
                .w(width)
                .color(t.ink)
                .align(rune::Align::End)
                .on_edit_opt(|c: &mut Canvas| c.dock.typing.as_mut().map(|(_, edit)| edit))
                .on_submit(move |c: &mut Canvas, tx: &mut Tx| {
                    take(c);
                    tx.blur();
                })
                .on_key_preview(|c: &mut Canvas, key: &KeyEvent, tx: &mut Tx| {
                    let escape = key.key == Key::Escape;
                    if escape {
                        c.dock.typing = None;
                        tx.blur();
                    }
                    escape
                })
                .on_focus_change(move |c: &mut Canvas, focused, _: &mut Tx| {
                    if !focused {
                        left(c);
                    }
                })
        }
        None => {
            let number = row()
                .key(format!("number-{id}"))
                .h(ROW)
                .pl(6.0)
                .items_center()
                .child(words(read, size, t.readout));
            if of.off {
                number
            } else {
                number
                    .role("button")
                    .label(tr!(
                        "toolbar.controls.type_name",
                        name = name.to_lowercase()
                    ))
                    .hit()
                    .cursor(Cursor::Text)
                    .on_press(move |c: &mut Canvas, tx: &mut Tx| {
                        let mut edit = TextEdit::new(shown.clone());
                        edit.anchor = 0;
                        c.dock.typing = Some((id, edit));
                        tx.focus_when_shown("type-number", false);
                    })
            }
        }
    }
}

/// The number in what was typed, whatever unit follows it.
pub(crate) fn typed_number(edit: &TextEdit) -> Option<f64> {
    edit.text
        .trim()
        .trim_end_matches(|ch: char| !ch.is_ascii_digit())
        .replace(',', ".")
        .parse()
        .ok()
}

fn spaced(unit: &str) -> String {
    match unit {
        "" | "%" | "°" | "×" => unit.to_owned(),
        _ => format!(" {unit}"),
    }
}
