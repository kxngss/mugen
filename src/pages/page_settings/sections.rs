//! The cards of the page panel: presets, size, pattern and colors.

use super::Naming;
use super::Panel;
use super::Popup;
use super::change;
use super::color_picker::Target;
use super::finish_naming;
use super::menus;
use super::show;
use super::size_fields::{Field, number, pairs};
use super::start_naming;
use super::stop_naming;
use super::sync;
use crate::app::features;
use crate::app::features::owners::Owned;
use crate::canvas::Canvas;
use crate::interface::color_wheel;
use crate::interface::icons::line_icon;
use crate::interface::motion::{DOCK, Paced};
use crate::interface::panel_controls::*;
use crate::interface::pointers::dress;
use crate::interface::settings_card::{Card, inside};
use crate::interface::slider::{Slide, slide};
use crate::interface::theme::Theme;
use crate::pages::paper::{self, DPIS, FORMATS, Model, Paper, Unit, WEIGHT};
use crate::pages::paper_shader::{self, Look};
use rune::{
    Color, Cursor, Drag, El, Key, KeyEvent, Phase, TextEdit, TextStyle, Transition, Tx, col, el,
    row, text, text_input,
};

const GRID: &[&str] = &["M4 4h16v16H4zM4 12h16M12 4v16"];
const DROP: &[&str] = &["M12 3s6.5 6.6 6.5 11a6.5 6.5 0 0 1-13 0C5.5 9.6 12 3 12 3z"];

/// Tiles across the gallery of models, and the room between them.
const ACROSS: usize = 5;
const TILE_GAP: f32 = 6.0;
const TILE_H: f32 = 46.0;
/// What the weight slider snaps to.
const WEIGHT_STEP: f64 = 0.25;

pub(super) fn name_field(naming: &Naming, width: f32, t: &Theme) -> El {
    let ok = !naming.refused && !naming.edit.text.trim().is_empty();
    text_input(&naming.edit, TextStyle::new(13.5, 500.0))
        .single_line()
        .key("preset-name")
        .label(tr!("settings.preset_name"))
        .invalid(!ok)
        .size(width, CONTROL)
        .padding(9.0)
        .color(t.ink)
        .fill(t.canvas)
        .border(1.0, if ok { t.focus } else { t.danger })
        .on_edit(|c: &mut Canvas| {
            let fresh = Panel::new(c);
            let panel = c.settings.get_or_insert(fresh);
            let naming = panel.naming.get_or_insert_with(|| Naming {
                index: None,
                edit: TextEdit::default(),
                focused: true,
                refused: false,
            });
            naming.refused = false;
            &mut naming.edit
        })
        .on_submit(finish_naming)
        .on_focus_change(|c: &mut Canvas, focused, _: &mut Tx| {
            if let Some(naming) = c.settings.as_mut().and_then(|p| p.naming.as_mut()) {
                naming.focused = focused;
            }
        })
        .on_key_preview(|c: &mut Canvas, key: &KeyEvent, tx: &mut Tx| {
            if key.key != Key::Escape {
                return false;
            }
            stop_naming(c);
            tx.focus_when_shown("presets", true);
            true
        })
}

/// The preset the page follows, or the field that names a new one.
fn preset_section(c: &Canvas, panel: &Panel, width: f32) -> El {
    let t = c.theme();
    let line = row().h(48.0).gap(6.0).items_center();
    let line = match panel.naming.as_ref().filter(|n| n.index.is_none()) {
        Some(naming) => line
            .child(name_field(naming, width - 2.0 * 42.0, t))
            .child(icon_button(
                "preset-name-save",
                tr!("settings.save_preset"),
                CHECK,
                CONTROL,
                t,
                finish_naming,
            ))
            .child(icon_button(
                "preset-name-cancel",
                tr!("common.cancel"),
                CLOSE,
                CONTROL,
                t,
                |c, _| stop_naming(c),
            )),
        None => {
            let name = c.presets.named(c.paper());
            let custom = name.is_none();
            line.child(dropdown(
                "presets",
                tr!("settings.preset"),
                Some(menus::miniature(c.paper(), 36.0, t)),
                name.unwrap_or_else(|| tr!("settings.custom").into()),
                String::new(),
                [width - 54.0, 48.0],
                panel.popup == Some(Popup::Presets),
                t,
                |c, _| show(c, Popup::Presets),
            ))
            .child(
                off(
                    icon_button(
                        "preset-add",
                        if custom {
                            tr!("settings.save_as_preset")
                        } else {
                            tr!("settings.already_a_preset")
                        },
                        KEEP,
                        48.0,
                        t,
                        |c, tx| start_naming(c, None, tx),
                    ),
                    !custom,
                )
                .fill(well(t))
                .border(1.0, hairline(t)),
            )
        }
    };
    col()
        .gap(10.0)
        .child(line)
        .children((!c.presets.stored()).then(|| {
            label(
                tr!("settings.mugen_could_not_write_to_disk_presets"),
                12.0,
                t.danger,
            )
            .w(width)
            .role("status")
        }))
}

fn canvas_section(c: &Canvas, panel: &Panel, width: f32) -> El {
    let t = c.theme();
    let paper = *c.paper();
    let unit = c.presets.unit();
    let units = segmented(
        tr!("settings.unit"),
        [("unit-px", "px"), ("unit-mm", "mm"), ("unit-in", "in")],
        unit as usize,
        [126.0, 30.0],
        t,
        |c, i| {
            c.settle_paper();
            c.presets.set_unit(Unit::ALL[i]);
            sync(c);
        },
    );
    let mut out = col().gap(10.0).children(features::places::has("settings-unit").then(|| {
        row()
            .items_center()
            .child(label(tr!("settings.unit"), 13.0, t.readout).grow(1.0))
            .child(units)
    }));
    let sizes = features::places::has("settings-size");
    if sizes {
        out = out.child(segmented(
            tr!("settings.canvas_size"),
            [
                ("canvas-infinite", tr!("settings.infinite")),
                ("canvas-page", tr!("settings.page")),
            ],
            usize::from(!paper.infinite),
            [width, CONTROL],
            t,
            |c, i| change(c, |p| p.infinite = i == 0),
        ));
    }
    if paper.infinite {
        return out;
    }
    let format = paper.format();
    let side = (width - CONTROL - 8.0) / 2.0;
    let turn = icon_button(
        "turn-page",
        if paper.landscape() {
            tr!("settings.turn_to_portrait")
        } else {
            tr!("settings.turn_to_landscape")
        },
        TURN,
        CONTROL,
        t,
        |c, _| change(c, |p| p.size.reverse()),
    );
    let suits = DPIS
        .iter()
        .find(|(dpi, _)| *dpi == paper.dpi)
        .map_or("", |(_, suits)| suits);
    let arriving = || {
        Transition::offset(0.0, -10.0)
            .combined(Transition::opacity())
            .paced(DOCK, HOVER)
    };
    out = out.child(
        col()
            .key("settings-sheet")
            .gap(8.0)
            .transition(arriving())
            .children(sizes.then(|| dropdown(
                "format",
                tr!("settings.format"),
                None,
                format.map_or(tr!("settings.custom_size").into(), |i| {
                    crate::interface::i18n::label(FORMATS[i].name).into()
                }),
                if paper.landscape() {
                    tr!("settings.landscape").into()
                } else {
                    tr!("settings.portrait").into()
                },
                [width, CONTROL],
                panel.popup == Some(Popup::Format),
                t,
                |c, _| show(c, Popup::Format),
            )))
            .children(sizes.then(|| {
                row()
                    .gap(4.0)
                    .child(number(c, panel, Field::Width, tr!("export.width"), side))
                    .child(turn)
                    .child(number(c, panel, Field::Height, tr!("export.height"), side))
            }))
            .children(features::places::has("settings-dpi").then(|| dropdown(
                "dpi",
                tr!("settings.resolution"),
                None,
                tr!("settings.dpi_dpi", dpi = paper.dpi),
                suits.into(),
                [width, CONTROL],
                panel.popup == Some(Popup::Dpi),
                t,
                |c, _| show(c, Popup::Dpi),
            ))),
    );
    out.children((sizes && c.ink_past_edge()).then(|| {
        row()
            .key("ink-past-edge")
            .role("status")
            .h(CONTROL)
            .pl(11.0)
            .items_center()
            .border(1.0, t.warning.alpha(0.35))
            .transition(arriving())
            .child(label(tr!("settings.some_ink_is_past_the_edge"), 12.5, t.warning).grow(1.0))
            .child(
                pressable(
                    "fit-page",
                    tr!("settings.fit_the_page_to_its_ink"),
                    t,
                    |c, _| {
                        c.fit_page_to_ink();
                        sync(c);
                    },
                )
                .h(CONTROL)
                .px(11.0)
                .gap(7.0)
                .child(line_icon(FIT, 14.0, t.ink))
                .child(
                    text(tr!("settings.fit_page"))
                        .font(TextStyle::new(12.5, 560.0))
                        .color(t.ink),
                ),
            )
    }))
}

/// Every model as a small print of itself. The frame around the picked one glides.
fn gallery(c: &Canvas, width: f32) -> El {
    let t = c.theme();
    let paper = *c.paper();
    let tile_w = ((width - TILE_GAP * (ACROSS - 1) as f32) / ACROSS as f32).floor();
    let spot = |i: usize| {
        [
            // What rounding the tiles leaves over goes between them.
            ((i % ACROSS) as f32 * (width - tile_w) / (ACROSS - 1) as f32).round(),
            (i / ACROSS) as f32 * (TILE_H + TILE_GAP),
        ]
    };
    // The one the page has stays in sight, whatever is on.
    let shown = Model::ALL.into_iter().filter(|m| m.allowed() || *m == paper.model);
    let models: Vec<Model> = shown.collect();
    let rows = models.len().div_ceil(ACROSS) as f32;
    let picked = models
        .iter()
        .position(|&m| m == paper.model)
        .unwrap_or(0);
    let tiles = models.into_iter().enumerate().map(|(i, model)| {
        let on = i == picked;
        let sample = Paper {
            model,
            color: on.then_some(t.swatch_paper),
            model_color: Some(if on { t.swatch_on } else { t.swatch }),
            ..Paper::default()
        };
        let look = Look::swatch(&sample, t, model.swatch(), (tile_w, TILE_H));
        let [x, y] = spot(i);
        el().key(format!(
            "model-{}",
            model.id().to_lowercase().replace(' ', "-")
        ))
        .role("radio")
        .label(model.name())
        .help(model.name())
        .checked(on)
        .focusable(true)
        .hit()
        .focus_ring(1.5, 1.0, t.focus)
        .cursor(dress(Cursor::Pointer))
        .absolute(x, y)
        .size(tile_w, TILE_H)
        .hover_group()
        .press_scale(0.96)
        .on_press(move |c: &mut Canvas, _: &mut Tx| {
            change(c, |p| {
                // A measure left as it usually is moves to what is usual for the new model.
                if p.cell == p.model.usual(p.dpi) || !same_kind(p.model, model) {
                    p.cell = model.usual(p.dpi);
                }
                p.model = model;
            });
            let [a, b] = c.paper().cell;
            if let Some(panel) = &mut c.settings {
                panel.linked = a == b;
            }
        })
        .child(
            el().absolute(0.0, 0.0)
                .size(tile_w, TILE_H)
                .clip_rounded(0.0)
                .child(paper_shader::view(&look, None, t)),
        )
        .child(
            el().absolute(0.0, 0.0)
                .size(tile_w, TILE_H)
                .fill(t.highlight.alpha(0.07))
                .group_opacity(0.0, 1.0)
                .group_motion(HOVER, LEAVE),
        )
        .child(
            el().absolute(0.0, 0.0)
                .size(tile_w, TILE_H)
                .border(1.0, hairline(t)),
        )
    });
    let [x, y] = spot(picked);
    el().key("models")
        .role("radiogroup")
        .label(tr!("settings.page_model"))
        .focus_group()
        .size(width, rows * TILE_H + (rows - 1.0) * TILE_GAP)
        .children(tiles)
        .child(
            el().key("model-frame")
                .absolute(-2.0, -2.0)
                .size(tile_w + 4.0, TILE_H + 4.0)
                .border(1.5, t.readout)
                .offset(x, y)
                .offset_motion(SLIDE)
                .pixel_snap_offset(false),
        )
}

/// Whether the measures of two models mean the same.
fn same_kind(a: Model, b: Model) -> bool {
    a.measures() == b.measures()
}

fn weight(c: &Canvas, width: f32) -> El {
    let now = c.paper().weight;
    let (low, high) = (*WEIGHT.start(), *WEIGHT.end());
    let set = move |c: &mut Canvas, weight: f64| {
        let weight = paper::clamp((weight / WEIGHT_STEP).round() * WEIGHT_STEP, &WEIGHT);
        let paper = Paper {
            weight,
            ..*c.paper()
        };
        c.try_paper(paper);
    };
    let of = Slide {
        key: "weight".to_owned(),
        id: "weight",
        name: if c.paper().model == Model::Dots {
            tr!("settings.dot_size")
        } else {
            tr!("settings.weight")
        },
        named: false,
        range: [low, high],
        now,
        step: WEIGHT_STEP,
        unit: "pt",
        share: Some(((now - low) / (high - low)) as f32),
        held: c.trying_paper(),
        off: false,
    };
    slide(c, of, width, c.theme(), move |c, weight| {
        set(c, weight);
        c.settle_paper();
    })
    .on_drag(
        move |c: &mut Canvas, d: &mut Drag, _: &mut Tx| match d.phase {
            Phase::Up if d.cancelled() => c.drop_paper(),
            Phase::Up => c.settle_paper(),
            _ => {
                let part = crate::interface::i18n::fraction(d.x, d.w);
                set(c, low + f64::from(part) * (high - low));
            }
        },
    )
    .on_step(move |c: &mut Canvas, steps: i32, _: &mut Tx| {
        let now = c.paper().weight;
        set(c, now + f64::from(steps) * WEIGHT_STEP);
    })
    .on_focus_change(|c: &mut Canvas, focused, _: &mut Tx| {
        if !focused {
            c.settle_paper();
        }
    })
}

fn model_section(c: &Canvas, panel: &Panel, width: f32) -> El {
    let t = c.theme();
    let model = c.paper().model;
    let out = col().gap(10.0).child(gallery(c, width));
    if model == Model::None {
        return out;
    }
    let measures = match model.measures() {
        [Some(a), Some(b)] if pairs(model) => {
            let side = (width - CONTROL - 8.0) / 2.0;
            let (icon, name) = if panel.linked {
                (LINK, tr!("settings.unlink_width_and_height"))
            } else {
                (UNLINK, tr!("settings.link_width_and_height"))
            };
            row()
                .gap(4.0)
                .child(number(c, panel, Field::CellW, a, side))
                .child(
                    icon_button("link-cell", name, icon, CONTROL, t, |c, _| {
                        if let Some(panel) = &mut c.settings {
                            panel.linked = !panel.linked;
                        }
                    })
                    .checked(panel.linked),
                )
                .child(number(c, panel, Field::CellH, b, side))
        }
        [Some(a), Some(b)] => {
            let side = (width - 8.0) / 2.0;
            row()
                .gap(8.0)
                .child(number(c, panel, Field::CellW, a, side))
                .child(number(c, panel, Field::CellH, b, side))
        }
        [a, b] => {
            let field = if a.is_some() {
                Field::CellW
            } else {
                Field::CellH
            };
            row().child(number(
                c,
                panel,
                field,
                a.or(b).unwrap_or(tr!("settings.cursor.size")),
                width,
            ))
        }
    };
    out.child(measures.key("measures")).child(weight(c, width))
}

/// A colour of the page: its name, its code, and the well that opens the picker.
fn color_row(c: &Canvas, panel: &Panel, target: Target, width: f32) -> El {
    let t = c.theme();
    let color = Color::srgb(target.shown(c.paper(), t));
    let code = color_wheel::hex(color);
    let detail = if target.get(c.paper()).is_some() {
        code.clone()
    } else {
        tr!("settings.automatic").into()
    };
    let open = panel.popup == Some(Popup::Color(target));
    sunk(
        pressable(
            target.key(),
            tr!(
                "settings.name_color_code",
                name = target.name(),
                code = code
            ),
            t,
            move |c, _| show(c, Popup::Color(target)),
        ),
        t,
    )
    .expanded(open)
    .size(width, CONTROL + 2.0)
    .pl(11.0)
    .pr(6.0)
    .gap(12.0)
    .fill(if open {
        t.highlight.alpha(0.08)
    } else {
        well(t)
    })
    .border(1.0, if open { open_line(t) } else { hairline(t) })
    .child(
        text(target.name())
            .font(TextStyle::new(13.5, 520.0))
            .color(t.ink)
            .grow(1.0),
    )
    .child(label(detail, 12.0, t.quiet))
    .child(
        el().size(40.0, 26.0)
            .fill(color)
            .border(1.0, t.highlight.alpha(0.2)),
    )
}

fn color_section(c: &Canvas, panel: &Panel, width: f32) -> El {
    let paper = c.paper();
    let targets = [
        (Target::Paper, true),
        (Target::Model, paper.model != Model::None),
        (Target::Border, !paper.infinite),
    ];
    col().gap(6.0).children(
        targets
            .into_iter()
            .filter(|(_, applies)| *applies)
            .map(|(target, _)| color_row(c, panel, target, width)),
    )
}

/// The settings of a page, each category in a card.
pub(super) fn categories(c: &Canvas, panel: &Panel, width: f32) -> Vec<El> {
    type Body = fn(&Canvas, &Panel, f32) -> El;
    let paper = c.paper();
    let size = match paper.format() {
        _ if paper.infinite => tr!("settings.infinite").into(),
        Some(i) => crate::interface::i18n::label(FORMATS[i].name).into(),
        None => tr!("settings.custom_size").into(),
    };
    let preset = c
        .presets
        .named(paper)
        .unwrap_or_else(|| tr!("settings.custom").into());
    let all: [(_, _, _, _, String, Body); 4] = [
        (
            "settings-preset",
            tr!("settings.preset"),
            KEEP,
            tr!("settings.a_look_to_start_from"),
            preset,
            preset_section,
        ),
        (
            "settings-canvas",
            tr!("settings.canvas"),
            FIT,
            tr!("settings.size_and_resolution"),
            size,
            canvas_section,
        ),
        (
            "settings-model",
            tr!("settings.audio.hear"),
            GRID,
            tr!("settings.printed_on_the_paper"),
            paper.model.name().into(),
            model_section,
        ),
        (
            "settings-colors",
            tr!("settings.colors"),
            DROP,
            tr!("settings.paper_model_and_border"),
            String::new(),
            color_section,
        ),
    ];
    let shown = all.into_iter().filter(|(id, ..)| match *id {
        "settings-preset" => features::places::has("settings-preset"),
        "settings-canvas" => ["settings-size", "settings-unit"].into_iter().any(features::places::has),
        _ => true,
    });
    let view = |(order, (id, name, icon, about, now, body)): (usize, (&'static str, _, _, _, String, Body))| {
        let open = !c.app_shell.turned(id);
        let card = Card {
            id: id.into(),
            name,
            icon,
            about,
            // Unfolded, only the pictures of the models leave their name to tell.
            note: (!open || id == "settings-model").then_some(now),
            lit: false,
            folds: true,
            slim: true,
        };
        let body = open.then(|| body(c, panel, inside(width, true)));
        section(id, order).child(card.view(body, width, c.theme()))
    };
    shown.enumerate().map(view).collect()
}
