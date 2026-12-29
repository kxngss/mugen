//! The bar over a text while some of its words are selected: a colour, a highlight or a style for
//! just those.

use super::text::{Editing, swap};
use crate::app::features;
use crate::canvas::Canvas;
use crate::interface::icons;
use crate::interface::icons::line_icon;
use crate::interface::motion::{HOVER, LEAVE, PRESS, Paced, RELEASE, SETTLE, SETTLED};
use crate::interface::panel_controls::{hairline, picked_fill, pressable};
use crate::interface::pointers::dress;
use crate::interface::surfaces::card;
use crate::interface::theme::{HIGHLIGHTS, INKS, Theme};
use crate::object::Body;
use crate::object::text::parts::Style;
use rune::{Color, Cursor, El, Transition, Tx, col, el, row};

const WIDTH: f32 = 236.0;
const HEIGHT: f32 = 108.0;
/// Between the bar and the text, and between it and the window's edge.
const GAP: f32 = 12.0;

/// The bytes that are selected in the text being written.
pub fn chosen(c: &Canvas) -> Option<(u64, usize, usize)> {
    let Editing { id, edit, .. } = c.editing.as_ref()?;
    let (from, to) = (edit.anchor.min(edit.focus), edit.anchor.max(edit.focus));
    (from < to && to <= edit.text.len()).then_some((*id, from, to))
}

/// Changes how the selected words look. It is part of the same step as the typing.
pub fn restyle(c: &mut Canvas, change: impl Fn(&mut Style)) {
    super::text::poll(c);
    let Some((id, from, to)) = chosen(c) else {
        return;
    };
    let Some(object) = c.objects().iter().find(|o| o.id == id) else {
        return;
    };
    let next = object.with(|o| match &mut o.body {
        Body::Text(text) => {
            text.parts.restyle(from, to, change);
            o.frame = text.fit(&o.frame);
        }
        Body::Shape(shape) => shape.parts.restyle(from, to, change),
        _ => {}
    });
    swap(c, next);
}

/// A button that leaves the words selected.
fn button(
    key: String,
    name: &'static str,
    t: &Theme,
    press: impl Fn(&mut Canvas, &mut Tx) + 'static,
) -> El {
    pressable(key, name, t, press)
        .keyboard_focus_only()
        .preserve_focus_on_press(true)
        .help(name)
        .center()
}

pub fn bar(c: &Canvas, viewport: (f32, f32)) -> Option<El> {
    let t = c.theme();
    let (id, from, to) = chosen(c).filter(|_| !super::code::typing(c))?;
    let object = c.objects().iter().find(|o| o.id == id)?;
    let now = object.parts()?.common(from, to);
    let [l, top, r, b] = c
        .board_view()
        .rect(object.frame.bounds(0.0))
        .map(|v| v as f32);
    let [left, highest, right, lowest] = crate::interface::layout::over_page(c, GAP, viewport);
    let x = ((l + r - WIDTH) / 2.0).clamp(left, (right - WIDTH).max(left));
    // Under the text where there is no room over it, and never under the tools.
    let y = if top - HEIGHT - GAP > highest {
        top - HEIGHT - GAP
    } else {
        (b + GAP).min(lowest - HEIGHT)
    };

    let style = |key: &str, name, icon, on: bool, change: fn(&mut Style, bool)| {
        button(format!("words-{key}"), name, t, move |c, _| {
            restyle(c, |s| change(s, !on));
        })
        .role("checkbox")
        .checked(on)
        .size(30.0, 28.0)
        .radius(8.0)
        .fill(if on {
            picked_fill(t)[0]
        } else {
            t.highlight.alpha(0.0)
        })
        .child(line_icon(icon, 15.0, if on { t.ink } else { t.icon }))
    };
    let plain = now
        == Style {
            link: now.link.clone(),
            ..Style::default()
        };
    let styles = row()
        .items_center()
        .gap(2.0)
        .child(style(
            "bold",
            tr!("tools.bold"),
            icons::BOLD,
            now.bold,
            |s, on| {
                s.bold = on;
            },
        ))
        .child(style(
            "italic",
            tr!("tools.italic"),
            icons::mark("text.italic"),
            now.italic,
            |s, on| s.italic = on,
        ))
        .child(style(
            "underline",
            tr!("tools.underline"),
            icons::mark("text.underline"),
            now.underline,
            |s, on| s.underline = on,
        ))
        .child(style(
            "strike",
            tr!("tools.strikethrough"),
            icons::mark("text.strike"),
            now.strike,
            |s, on| s.strike = on,
        ))
        .children(features::places::has("link-edit").then(|| {
            button(
                "words-link".into(),
                tr!("settings.keys.add_or_edit_a_link"),
                t,
                |c, _| super::link::open(c),
            )
            .size(30.0, 28.0)
            .radius(8.0)
            .child(line_icon(icons::LINK, 15.0, t.icon))
        }))
        .child(el().grow(1.0))
        .child(crate::interface::panel_controls::off(
            button(
                "words-clear".into(),
                tr!("tools.words.clear_the_style"),
                t,
                |c, _| {
                    // Where they lead is not how they look.
                    restyle(c, |s| {
                        *s = Style {
                            link: s.link.take(),
                            ..Style::default()
                        }
                    });
                },
            )
            .size(30.0, 28.0)
            .radius(8.0)
            .child(line_icon(icons::CLEAR, 15.0, t.icon)),
            plain,
        ));

    let dots = |key: &'static str,
                name: &'static str,
                icon,
                colors: Vec<(&'static str, Option<u32>)>,
                now: Option<u32>,
                set: fn(&mut Style, Option<u32>)| {
        row()
            .items_center()
            .gap(5.0)
            .role("radiogroup")
            .label(name)
            .child(
                el().size(22.0, 22.0)
                    .center()
                    .child(line_icon(icon, 15.0, t.quiet)),
            )
            .children(colors.into_iter().map(|(name, rgb)| {
                let on = now == rgb;
                let id = rgb.map_or("none".into(), |rgb| format!("{rgb:06x}"));
                button(format!("words-{key}-{id}"), name, t, move |c, _| {
                    restyle(c, |s| set(s, rgb));
                })
                .role("radio")
                .checked(on)
                .size(20.0, 20.0)
                .radius(7.0)
                .fill(rgb.map_or(t.highlight.alpha(0.0), Color::srgb))
                .border(
                    if on { 2.0 } else { 1.0 },
                    if on {
                        t.on_selected
                    } else {
                        t.highlight.alpha(0.18)
                    },
                )
                .hover_scale(1.1)
                .press_scale(0.9)
                .hover_motion(HOVER, LEAVE)
                .press_motion(PRESS, RELEASE)
                .children(
                    rgb.is_none()
                        .then(|| line_icon(icons::SLASH, 12.0, t.quiet)),
                )
            }))
    };
    let of = |colors: &[(&'static str, u32)]| {
        std::iter::once((tr!("settings.automatic"), None))
            .chain(colors.iter().map(|&(name, rgb)| (name, Some(rgb))))
            .collect::<Vec<_>>()
    };
    let marks = {
        let mut colors = of(&HIGHLIGHTS);
        colors[0].0 = tr!("tools.words.no_highlight");
        colors
    };
    Some(
        card("words-bar", [WIDTH, HEIGHT], 14.0, t)
            .absolute(x, y)
            .cursor(dress(Cursor::Default))
            .preserve_focus_on_press(true)
            .role("toolbar")
            .label(tr!("tools.words.selected_words"))
            .instant_changes()
            .transition(Transition::opacity().paced(SETTLE, SETTLED))
            .child(
                col()
                    .absolute(10.0, 8.0)
                    .w(WIDTH - 20.0)
                    .gap(6.0)
                    .child(styles)
                    .child(el().w_full().h(1.0).fill(hairline(t)))
                    .child(dots(
                        "color",
                        tr!("tools.text_colour"),
                        icons::LETTER,
                        of(&INKS[2..]),
                        now.color,
                        |s, rgb| s.color = rgb,
                    ))
                    .child(dots(
                        "back",
                        tr!("tools.words.highlight"),
                        icons::HIGHLIGHTER,
                        marks,
                        now.back,
                        |s, rgb| s.back = rgb,
                    )),
            ),
    )
}
