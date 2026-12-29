//! A setting that is a colour: its code beside its name, and the picker that opens under that,
//! with a sample of what it does.

use super::setting_list::Told;
use super::window::{Dialog, tell};
use super::{Entry, Kind, Set, get, keep, put, show};
use crate::canvas::Canvas;
use crate::interface::color_wheel::{Step, parse, wheel};
use crate::interface::dialog_controls::icon;
use crate::interface::dialog_parts::{self, PANEL, SMALL};
use crate::interface::motion::FOLLOW;
use crate::interface::panel_controls::{CHEVRON, label, pressable};
use crate::interface::theme::area::{self, Area};
use rune::{Color, El, TextEdit, TextStyle, Tx, col, el, row, text, text_input};
use std::f32::consts::PI;

const WIDE: f32 = 240.0;
const PLANE: f32 = 150.0;
const SAMPLE: f32 = 180.0;

fn sample(side: f32, value: f64, a: &Area) -> El {
    el().size(side, side)
        .radius(SMALL)
        .fill(Color::srgb(value as u32))
        .border(1.0, a.edge())
}

pub fn control(entry: &'static Entry, open: bool, a: &Area) -> El {
    let (set, says) = (entry.set, entry.says());
    let words = format!("{}: {says}", crate::interface::i18n::label(entry.name));
    pressable(entry.key, words, a, move |c, _| {
        tell(c, |d| {
            d.hsv = d.hsv.follow(get(set) as u32);
            d.hex = TextEdit::new(set.entry().says());
            d.menu = Some(Told::Set(set));
        });
    })
    .expanded(open)
    .h(34.0)
    .pl(8.0)
    .pr(8.0)
    .mr(-6.0)
    .gap(8.0)
    .radius(PANEL)
    .fill(if open {
        a.control()[0]
    } else {
        Color::TRANSPARENT
    })
    .child(sample(20.0, get(set), a))
    .child(label(says, 13.5, a.readout))
    .child(
        icon(CHEVRON, 15.0, a.icon)
            .rotate(if open { PI } else { 0.0 })
            .rotate_motion(FOLLOW),
    )
}

/// A panel in the colour, with the words and marks that go with it.
fn panel(entry: &Entry) -> El {
    let paper = Color::srgb(get(entry.set) as u32);
    let own = &Area::new([paper, area::ink(paper)]);
    let words = crate::interface::i18n::label;
    let main = el()
        .h(30.0)
        .center()
        .radius(PANEL)
        .fill(own.main()[0])
        .child(label(tr!("file.save"), 13.0, own.deep));
    let setting = col()
        .gap(3.0)
        .padding(10.0)
        .radius(PANEL)
        .fill(own.card())
        .child(label(words(entry.name), 13.0, own.ink).wrap())
        .child(label(words(entry.about), 12.0, own.quiet).wrap());
    col()
        .w(SAMPLE)
        .padding(14.0)
        .gap(12.0)
        .radius(PANEL)
        .fill(own.paper)
        .border(1.0, own.line())
        .a11y_hidden()
        .child(
            text(tr!("settings.title"))
                .font(TextStyle::new(15.0, 600.0))
                .color(own.ink),
        )
        .child(setting)
        .child(main)
}

/// The colour follows the hand, and is written once when it is let go. Where the window is `wide`
/// enough a sample stands beside it.
pub fn picker(dialog: &Dialog, set: Set, wide: bool, a: &Area) -> El {
    let read = |c: &Canvas| c.app_settings.as_ref().map(|d| d.hsv);
    let wheel = wheel(dialog.hsv, [WIDE, PLANE], a, read, move |c, hsv, step| {
        match step {
            Step::Try => {
                tell(c, |d| {
                    if !d.holds(set) {
                        d.hold(set, get(set));
                    }
                    d.hsv = hsv;
                });
                show(set, f64::from(hsv.rgb()));
            }
            Step::Keep => {
                tell(c, |d| {
                    d.let_go();
                });
                keep(c, set);
            }
            Step::Drop => {
                let mut had = None;
                tell(c, |d| had = d.let_go());
                if let Some(had) = had {
                    show(set, had);
                }
                tell(c, |d| d.hsv = d.hsv.follow(get(set) as u32));
            }
        }
        tell(c, |d| d.hex = TextEdit::new(set.entry().says()));
    });
    let right = parse(&dialog.hex.text).is_some();
    let code = text_input(
        &dialog.hex,
        TextStyle::new(13.5, 500.0).features("'tnum' 1"),
    )
    .single_line()
    .key("app-hex")
    .label(tr!("settings.color.hex_code"))
    .invalid(!right)
    .grow(1.0)
    .color(a.ink)
    .on_edit_opt(|c: &mut Canvas| c.app_settings.as_mut().map(|d| &mut d.hex))
    .on_submit(|c: &mut Canvas, _: &mut Tx| take(c))
    .on_focus_change(|c: &mut Canvas, focused, _: &mut Tx| {
        if !focused {
            take(c);
        }
    });
    let code = dialog_parts::field(row(), WIDE, a)
        .child(sample(18.0, get(set), a))
        .child(code);
    let code = dialog_parts::framed(code, dialog.hex.focused, right, a);
    row()
        .role("group")
        .padding(14.0)
        .gap(14.0)
        .items_start()
        .child(col().gap(14.0).child(wheel).child(code))
        .children(wide.then(|| panel(set.entry())))
}

/// Takes the code that was typed, or goes back to the one there is.
pub fn take(c: &mut Canvas) {
    let Some(dialog) = &c.app_settings else {
        return;
    };
    let Some(Told::Set(set)) = dialog.menu else {
        return;
    };
    if !matches!(set.entry().kind, Kind::Color) {
        return;
    }
    if let Some(rgb) = parse(&dialog.hex.text) {
        put(c, set, f64::from(rgb));
    }
    tell(c, |d| {
        d.hsv = d.hsv.follow(get(set) as u32);
        d.hex = TextEdit::new(set.entry().says());
    });
}
