//! The number fields of the page panel: reading, stepping and writing width, height, margin,
//! spacing and the like.

use super::Panel;
use super::Popup;
use super::sync;
use crate::canvas::Canvas;
use crate::interface::color_wheel;
use crate::interface::panel_controls::*;
use crate::pages::paper::{self, CELL, Model, Paper, SIDE, Unit};
use rune::{Align, Color, Cursor, Drag, El, Key, KeyEvent, Phase, TextStyle, Tx, row, text_input};

/// A value typed into the panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Field {
    Width,
    Height,
    CellW,
    CellH,
    /// The colour the picker is open for.
    Hex,
}

pub(super) const FIELDS: [Field; 5] = [
    Field::Width,
    Field::Height,
    Field::CellW,
    Field::CellH,
    Field::Hex,
];

impl Field {
    fn key(self) -> &'static str {
        match self {
            Self::Width => "field-width",
            Self::Height => "field-height",
            Self::CellW => "field-cell-width",
            Self::CellH => "field-cell-height",
            Self::Hex => "field-hex",
        }
    }

    /// The length it stands for, in page pixels.
    fn length(self, paper: &Paper) -> f64 {
        match self {
            Self::Width => paper.size[0],
            Self::Height => paper.size[1],
            Self::CellW => paper.cell[0],
            Self::CellH => paper.cell[1],
            Self::Hex => 0.0,
        }
    }

    /// What one arrow key press or one point of scrubbing adds, in `unit`.
    fn step(self, unit: Unit) -> f64 {
        match (self, unit) {
            (_, Unit::Px) => 1.0,
            (Self::CellW | Self::CellH, Unit::Mm) => 0.5,
            (_, Unit::Mm) => 1.0,
            (Self::CellW | Self::CellH, Unit::In) => 0.05,
            (_, Unit::In) => 0.1,
        }
    }

    /// `paper` with this length set, kept within what is allowed. `linked` measures of the model
    /// keep their proportions.
    fn put(self, mut paper: Paper, length: f64, linked: bool) -> Paper {
        match self {
            Self::Width => paper.size[0] = paper::clamp(length, &SIDE),
            Self::Height => paper.size[1] = paper::clamp(length, &SIDE),
            Self::CellW | Self::CellH => {
                let i = usize::from(self == Self::CellH);
                let was = paper.cell[i];
                paper.cell[i] = paper::clamp(length, &CELL);
                if linked && pairs(paper.model) {
                    let other = paper.cell[1 - i] * paper.cell[i] / was;
                    paper.cell[1 - i] = paper::clamp(other, &CELL);
                }
            }
            Self::Hex => {}
        }
        paper
    }
}

/// Whether the model's two measures are the sides of one cell.
pub(super) fn pairs(model: Model) -> bool {
    matches!(model, Model::Dots | Model::Grid | Model::Cross)
}

/// What `field` shows now.
pub(super) fn value(c: &Canvas, field: Field) -> String {
    let paper = c.paper();
    match (field, c.settings.as_ref().and_then(|p| p.popup)) {
        (Field::Hex, Some(Popup::Color(target))) => {
            color_wheel::hex(Color::srgb(target.shown(paper, c.theme())))
        }
        (Field::Hex, _) => String::new(),
        _ => c.presets.unit().show(field.length(paper), paper.dpi),
    }
}

/// `paper` with `typed` in `field`, unless the field does not take it.
fn read(c: &Canvas, field: Field, typed: &str) -> Option<Paper> {
    let panel = c.settings.as_ref()?;
    let mut paper = *c.paper();
    if field == Field::Hex {
        let Some(Popup::Color(target)) = panel.popup else {
            return None;
        };
        target.set(&mut paper, Some(color_wheel::parse(typed)?));
        return Some(paper);
    }
    let length = c.presets.unit().read(typed, paper.dpi)?;
    Some(field.put(paper, length, panel.linked))
}

/// Takes what was typed into `field`, if anything was. What it cannot take is put back.
pub(super) fn commit(c: &mut Canvas, field: Field) {
    let i = field as usize;
    let Some(panel) = &mut c.settings else {
        return;
    };
    let typed = panel.drafts[i].text.to_owned();
    if typed == panel.shown[i] {
        // Arrow keys may have moved it already.
        c.settle_paper();
        return;
    }
    // Forget what was shown, so the field is refilled whatever happens to the value.
    panel.shown[i].clear();
    if let Some(paper) = read(c, field, &typed) {
        c.set_paper(paper);
    }
    sync(c);
}

pub(super) fn input(c: &Canvas, panel: &Panel, field: Field, name: &'static str, width: f32) -> El {
    let t = c.theme();
    let draft = &panel.drafts[field as usize];
    let typed = panel.typing == Some(field) && draft.text.as_str() != panel.shown[field as usize];
    let valid = !typed || read(c, field, &draft.text).is_some();
    text_input(draft, TextStyle::new(13.5, 500.0).features("'tnum' 1"))
        .single_line()
        .key(field.key())
        .label(name)
        .invalid(!valid)
        .w(width)
        .color(if valid { t.ink } else { t.danger })
        .on_edit(move |c: &mut Canvas| {
            // The field only exists while the panel does.
            let fresh = Panel::new(c);
            &mut c.settings.get_or_insert(fresh).drafts[field as usize]
        })
        .on_submit(move |c: &mut Canvas, _: &mut Tx| commit(c, field))
        .on_focus_change(move |c: &mut Canvas, focused, _: &mut Tx| {
            if !focused {
                commit(c, field);
            }
            if let Some(panel) = &mut c.settings {
                if focused {
                    panel.typing = Some(field);
                } else if panel.typing == Some(field) {
                    panel.typing = None;
                }
            }
        })
}

/// Moves a length by `steps` of its unit from `from`, landing on round values.
fn nudge(c: &mut Canvas, field: Field, from: f64, steps: f64) {
    let (unit, dpi) = (c.presets.unit(), c.paper().dpi);
    let step = field.step(unit) * unit.pixels(dpi);
    let linked = c.settings.as_ref().is_some_and(|p| p.linked);
    let length = ((from / step).round() + steps.round()) * step;
    c.try_paper(field.put(*c.paper(), length, linked));
    sync(c);
}

/// A length in one box: its name, which scrubs the value when dragged, the number and the unit.
pub(super) fn number(c: &Canvas, panel: &Panel, field: Field, name: &'static str, width: f32) -> El {
    let t = c.theme();
    let focused = panel.typing == Some(field);
    let scrub = row()
        .key(format!("{}-scrub", field.key()))
        .h(CONTROL)
        .pl(11.0)
        .pr(6.0)
        .items_center()
        .hit()
        .cursor(Cursor::ResizeEw)
        .on_drag(
            move |c: &mut Canvas, d: &mut Drag, tx: &mut Tx| match d.phase {
                Phase::Down => {
                    let from = field.length(c.paper());
                    if let Some(panel) = &mut c.settings {
                        panel.scrub = from;
                    }
                }
                Phase::Move => {
                    let from = c.settings.as_ref().map_or(0.0, |p| p.scrub);
                    let fast = if tx.mods().shift { 5.0 } else { 0.5 };
                    nudge(c, field, from, f64::from(d.dx) * fast);
                }
                Phase::Up if d.cancelled() => {
                    c.drop_paper();
                    sync(c);
                }
                Phase::Up => c.settle_paper(),
            },
        )
        .child(label(name, 12.5, t.quiet));
    sunk(row(), t)
        .key(format!("{}-box", field.key()))
        .size(width, CONTROL)
        .items_center()
        .fill(well(t))
        .border(1.0, if focused { t.focus } else { hairline(t) })
        .hover_border(if focused {
            t.focus
        } else {
            t.highlight.alpha(0.22)
        })
        .child(scrub)
        .child(
            input(c, panel, field, name, 10.0)
                .grow(1.0)
                .align(Align::End)
                .on_key_preview(move |c: &mut Canvas, key: &KeyEvent, _: &mut Tx| {
                    let way = match key.key {
                        Key::Up => 1.0,
                        Key::Down => -1.0,
                        _ => return false,
                    };
                    // What is half typed counts first.
                    let i = field as usize;
                    if let Some(panel) = &c.settings
                        && panel.drafts[i].text.as_str() != panel.shown[i]
                    {
                        commit(c, field);
                    }
                    let from = field.length(c.paper());
                    nudge(
                        c,
                        field,
                        from,
                        if key.mods.shift { 10.0 * way } else { way },
                    );
                    true
                }),
        )
        .child(
            row()
                .w(33.0)
                .pl(5.0)
                .child(label(c.presets.unit().name(), 12.0, t.quiet)),
        )
}
