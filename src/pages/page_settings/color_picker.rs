//! The colour picker: a plane of saturation and brightness, a strip of hues, a hex code, and
//! ready colours. Dragging shows the colour on the page at once and is one edit when let go.

use super::size_fields::{Field, input};
use super::{Panel, change, sync};
use crate::canvas::Canvas;
use crate::interface::color_wheel::{Hsv, Step, hex, parse, wheel};
use crate::interface::panel_controls::{hairline, label};
use crate::interface::pointers::dress;
use crate::interface::surfaces;
use crate::interface::theme::{PAPERS, RULES, Theme};
use crate::pages::paper::Paper;
use rune::{Color, Cursor, El, Tx, col, el, row};
use std::f32::consts::PI;

pub const WIDTH: f32 = 268.0;
const PAD: f32 = 14.0;
const INNER: f32 = WIDTH - 2.0 * PAD;
const PLANE: f32 = 168.0;

/// Most colours listed from the user's own pages.
const OWN: usize = 7;

/// What a colour is picked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Paper,
    Model,
    Border,
}

impl Target {
    pub fn name(self) -> &'static str {
        match self {
            Self::Paper => tr!("settings.paper"),
            Self::Model => tr!("settings.audio.hear"),
            Self::Border => tr!("tools.border"),
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Paper => "color-paper",
            Self::Model => "color-model",
            Self::Border => "color-border",
        }
    }

    pub fn get(self, paper: &Paper) -> Option<u32> {
        match self {
            Self::Paper => paper.color,
            Self::Model => paper.model_color,
            Self::Border => paper.border,
        }
    }

    pub fn set(self, paper: &mut Paper, color: Option<u32>) {
        *match self {
            Self::Paper => &mut paper.color,
            Self::Model => &mut paper.model_color,
            Self::Border => &mut paper.border,
        } = color;
    }

    /// The colour on the page, picked or not.
    pub fn shown(self, paper: &Paper, theme: &Theme) -> u32 {
        let color = match self {
            Self::Paper => paper.fill(theme),
            Self::Model => paper.rule(theme),
            Self::Border => paper.edge(theme),
        };
        parse(&hex(color)).unwrap_or(0)
    }
}

/// Shows `hsv` on the page without recording it yet.
fn show(c: &mut Canvas, target: Target, hsv: Hsv) {
    let mut paper = *c.paper();
    target.set(&mut paper, Some(hsv.rgb()));
    c.try_paper(paper);
    if let Some(panel) = &mut c.settings {
        panel.hsv = hsv;
    }
    sync(c);
}

pub fn view(c: &Canvas, panel: &Panel, target: Target) -> El {
    let t = c.theme();
    let hsv = panel.hsv;
    let color = Color::srgb(hsv.rgb());
    let read = |c: &Canvas| c.settings.as_ref().map(|panel| panel.hsv);
    let wheel = wheel(
        hsv,
        [INNER, PLANE],
        t,
        read,
        move |c, hsv, step| match step {
            Step::Try => show(c, target, hsv),
            Step::Keep => c.settle_paper(),
            Step::Drop => {
                c.drop_paper();
                sync(c);
            }
        },
    );
    let code = row()
        .gap(8.0)
        .items_center()
        .child(
            el().size(36.0, 36.0)
                .fill(color)
                .border(1.0, t.highlight.alpha(0.16))
                .instant_changes(),
        )
        .child(
            input(
                c,
                panel,
                Field::Hex,
                tr!("settings.color.hex_code"),
                INNER - 44.0,
            )
            .h(36.0)
            .padding(9.0)
            .fill(t.highlight.alpha(0.035))
            .border(1.0, hairline(t)),
        );

    let picked = target.get(c.paper());
    let auto = {
        let mut paper = *c.paper();
        target.set(&mut paper, None);
        target.shown(&paper, t)
    };
    let swatch = |key: String, name: String, rgb: u32, value: Option<u32>| {
        let on = picked == value;
        el().key(key)
            .role("button")
            .label(name.clone())
            .help(name)
            .checked(on)
            .focusable(true)
            .hit()
            .focus_ring(1.5, 2.0, t.focus)
            .cursor(dress(Cursor::Pointer))
            .size(26.0, 26.0)
            .fill(Color::srgb(rgb))
            .border(
                if on { 2.0 } else { 1.0 },
                if on {
                    t.on_selected
                } else {
                    t.highlight.alpha(0.18)
                },
            )
            .outline(if on { 1.0 } else { 0.0 }, 0.0, t.shadow.alpha(0.6))
            .press_scale(0.9)
            .on_press(move |c: &mut Canvas, _: &mut Tx| change(c, |p| target.set(p, value)))
    };
    let ready = if target == Target::Paper {
        &PAPERS[..]
    } else {
        &RULES[..]
    };
    let ready = row()
        .gap(4.0)
        .child(swatch(
            "color-auto".into(),
            tr!("settings.automatic").into(),
            auto,
            None,
        ))
        .children(ready.iter().map(|&(name, rgb)| {
            swatch(
                format!("color-{}", name.to_lowercase().replace(' ', "-")),
                name.into(),
                rgb,
                Some(rgb),
            )
        }));
    let own = own_colors(c);
    let own = (!own.is_empty()).then(|| {
        col()
            .gap(8.0)
            .child(label(tr!("settings.picker.on_your_pages"), 12.0, t.quiet))
            .child(row().gap(4.0).children(own.into_iter().map(|rgb| {
                swatch(
                    format!("color-own-{rgb:06x}"),
                    format!("#{rgb:06X}"),
                    rgb,
                    Some(rgb),
                )
            })))
    });
    col()
        .w(WIDTH)
        .padding(PAD)
        .gap(14.0)
        .child(wheel)
        .child(code)
        .child(ready)
        .children(own)
}

/// Colours picked anywhere in this board that are not offered already.
fn own_colors(c: &Canvas) -> Vec<u32> {
    let mut own = Vec::new();
    for page in c.pages() {
        for target in [Target::Paper, Target::Model, Target::Border] {
            if let Some(rgb) = target.get(&page.paper)
                && !own.contains(&rgb)
                && !PAPERS.iter().chain(&RULES).any(|&(_, ready)| ready == rgb)
            {
                own.push(rgb);
            }
        }
    }
    own.truncate(OWN);
    own
}

/// The surface popups share: square, raised off the panel by its shadow alone.
pub fn raised(popup: El, t: &Theme) -> El {
    surfaces::rim(surfaces::floating(popup, 26.0, t), t)
        .linear_gradient(PI, [(0.0, t.raised), (1.0, t.surface)])
}
