//! What drops down from the panel: presets, page formats, resolutions, and the colour picker.

use super::color_picker::{self, raised};
use super::sections::name_field;
use super::{Naming, Panel, Popup, change, start_naming};
use crate::app_settings::Set;
use crate::canvas::Canvas;
use crate::interface::icons::line_icon;
use crate::interface::motion::{self, DROP, Paced};
use crate::interface::panel_controls::{
    BIN, CHECK, CLOSE, HOVER, KEEP, LEAVE, PENCIL, hairline, icon_button, label, pressable, well,
};
use crate::interface::theme::Theme;
use crate::pages::paper::{DPIS, FORMATS, Paper, Unit};
use crate::pages::paper_presets::{Preset, starters};
use crate::pages::paper_shader::{self, Look};
use rune::{Align, Edge, El, ScrollSpec, Side, TextStyle, Transition, Tx, col, el, row, text};

pub const ROW: f32 = 40.0;
pub const TALL: f32 = 52.0;
pub const TITLE: f32 = 30.0;
/// Tallest a menu gets before it scrolls.
const LIMIT: f32 = 392.0;

/// A page in small: its paper and model, in its proportions.
pub fn miniature(paper: &Paper, size: f32, t: &Theme) -> El {
    let area = size - if paper.infinite { 0.0 } else { 6.0 };
    let [w, h] = if paper.infinite {
        [area, area]
    } else {
        let scale = f64::from(area) / paper.size[0].max(paper.size[1]);
        paper.size.map(|v| (v * scale).max(6.0) as f32)
    };
    let look = Look::swatch(paper, t, paper.model.swatch().map(|v| v * 0.72), (w, h));
    el().size(size, size).center().child(
        el().size(w, h)
            .clip_rounded(0.0)
            .child(paper_shader::view(&look, None, t))
            .child(
                el().absolute(0.0, 0.0)
                    .size(w, h)
                    .border(1.0, t.highlight.alpha(0.16)),
            ),
    )
}

/// The outline of a sheet in its proportions.
pub fn outline(size: [f64; 2], on: bool, t: &Theme) -> El {
    let scale = 20.0 / size[0].max(size[1]);
    el().size(24.0, 24.0).center().child(
        el().size((size[0] * scale) as f32, (size[1] * scale) as f32)
            .border(1.25, if on { t.ink } else { t.icon.alpha(0.7) }),
    )
}

pub fn title(words: &'static str, t: &Theme) -> El {
    row()
        .h(TITLE)
        .px(12.0)
        .items_center()
        .child(label(words, 12.0, t.quiet))
}

/// One choice. Choices settle in one after another as the menu opens.
pub fn item(
    key: String,
    name: &str,
    on: bool,
    order: usize,
    height: f32,
    t: &Theme,
    pick: impl Fn(&mut Canvas, &mut Tx) + 'static,
) -> El {
    pressable(key, name, t, pick)
        .role("option")
        .checked(on)
        .h(height)
        .px(12.0)
        .gap(12.0)
        .transition(
            Transition::offset(0.0, -8.0)
                .combined(Transition::opacity())
                .paced(DROP, LEAVE),
        )
        .enter_delay(motion::delay(Set::Menus, 0.012 * order.min(12) as f32))
}

pub fn check(on: bool, t: &Theme) -> El {
    let mark = el().size(16.0, 16.0);
    if on {
        mark.child(line_icon(CHECK, 16.0, t.ink))
    } else {
        mark
    }
}

/// The open popup, drawn at the window's root so the panel's scrolling leaves it whole.
pub fn view(c: &Canvas, width: f32) -> Option<El> {
    let t = c.theme();
    let panel = c.settings.as_ref()?;
    let popup = panel.popup?;
    let (name, content, side, gap) = match popup {
        Popup::Presets => (
            tr!("export.window.presets"),
            presets(c, panel, width),
            Side::Bottom,
            4.0,
        ),
        Popup::Format => (
            tr!("settings.menus.page_format"),
            formats(c, width),
            Side::Bottom,
            4.0,
        ),
        Popup::Dpi => (
            tr!("settings.resolution"),
            dpis(c, width),
            Side::Bottom,
            4.0,
        ),
        // Over the page, on whichever side of the panel that is.
        Popup::Color(target) => {
            let side = if crate::interface::layout::Corner::now().right() {
                Side::Left
            } else {
                Side::Right
            };
            (
                tr!("settings.menus.color"),
                color_picker::view(c, panel, target),
                side,
                32.0,
            )
        }
    };
    let edge = match side {
        Side::Right => Edge::Leading,
        Side::Left => Edge::Trailing,
        _ => Edge::Top,
    };
    Some(
        raised(el(), t)
            .key(format!("popup-{}", popup.key()))
            .role("dialog")
            .label(name)
            .hit()
            .modal(true, super::dismiss)
            .focus_return(popup.key())
            .transition(
                Transition::reveal(edge)
                    .combined(Transition::opacity())
                    .paced(DROP, HOVER),
            )
            // Clipped on its own, as the popup's shadow would be too.
            .child(el().clip_rounded(0.0).child(content))
            .anchored_fit(popup.key(), side, Align::Start, gap),
    )
}

pub fn list(width: f32, height: f32, rows: Vec<El>) -> El {
    col()
        .role("listbox")
        .focus_group()
        .key("menu-list")
        .size(width, height.min(LIMIT))
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .scroll_edge_fade(24.0)
        .child(col().w(width).children(rows))
}

fn formats(c: &Canvas, width: f32) -> El {
    let t = c.theme();
    let current = c.paper().format();
    let mut rows = Vec::new();
    let mut group = "";
    let mut height = 6.0;
    for (i, format) in FORMATS.iter().enumerate() {
        if format.group != group {
            group = format.group;
            rows.push(title(group, t));
            height += TITLE;
        }
        height += ROW;
        let on = current == Some(i);
        let size = if c.paper().landscape() {
            [format.size[1], format.size[0]]
        } else {
            format.size
        };
        let places = |v: f64| format!("{v}");
        rows.push(
            item(
                format!("format-{}", format.name.to_lowercase().replace(' ', "-")),
                crate::interface::i18n::label(format.name),
                on,
                i,
                ROW,
                t,
                move |c, tx| {
                    super::dismiss_to(c, tx);
                    change(c, |p| p.set_format(i));
                },
            )
            .child(outline(size, on, t))
            .child(
                text(crate::interface::i18n::label(format.name))
                    .font(TextStyle::new(13.5, if on { 560.0 } else { 480.0 }))
                    .color(t.ink)
                    .grow(1.0),
            )
            .child(label(
                format!(
                    "{} × {} {}",
                    places(size[0]),
                    places(size[1]),
                    format.unit.name()
                ),
                12.0,
                t.quiet,
            ))
            .child(check(on, t)),
        );
    }
    rows.push(el().h(6.0));
    list(width, height, rows)
}

fn dpis(c: &Canvas, width: f32) -> El {
    let t = c.theme();
    let rows = DPIS
        .iter()
        .enumerate()
        .map(|(i, &(dpi, suits))| {
            let suits = crate::interface::i18n::label(suits);
            let on = c.paper().dpi == dpi;
            item(
                format!("dpi-{dpi}"),
                &tr!("settings.menus.dpi_dpi_suits", dpi = dpi, suits = suits),
                on,
                i,
                ROW,
                t,
                move |c, tx| {
                    super::dismiss_to(c, tx);
                    let unit = c.presets.unit();
                    change(c, |p| p.set_dpi(dpi, unit));
                },
            )
            .child(
                text(dpi.to_string())
                    .font(TextStyle::new(13.5, if on { 560.0 } else { 480.0 }).features("'tnum' 1"))
                    .color(t.ink)
                    .w(34.0),
            )
            .child(label(suits, 12.5, t.quiet).grow(1.0))
            .child(check(on, t))
        })
        .collect();
    list(width, ROW * DPIS.len() as f32, rows)
}

fn presets(c: &Canvas, panel: &Panel, width: f32) -> El {
    let t = c.theme();
    let unit = c.presets.unit();
    let mut rows = Vec::new();
    let mut height = 6.0;
    let mut order = 0;
    if !c.presets.saved().is_empty() || panel.removed.is_some() {
        rows.push(title(tr!("export.menus.yours"), t));
        height += TITLE;
    }
    for (i, preset) in c.presets.saved().iter().enumerate() {
        height += TALL;
        order += 1;
        let renaming = panel
            .naming
            .as_ref()
            .filter(|naming| naming.index == Some(i));
        rows.push(match renaming {
            Some(naming) => rename_row(naming, width, t),
            None => own_row(c, preset, i, order, unit, t),
        });
    }
    if let Some((_, preset)) = &panel.removed {
        height += ROW;
        rows.push(
            row()
                .key("preset-removed")
                .role("status")
                .h(ROW)
                .px(12.0)
                .gap(8.0)
                .items_center()
                .child(
                    label(
                        tr!("export.menus.deleted_name", name = preset.name),
                        12.5,
                        t.quiet,
                    )
                    .grow(1.0)
                    .shrink()
                    .truncate(),
                )
                .child(
                    pressable(
                        "preset-undo",
                        tr!("export.menus.undo_deleting_the_preset"),
                        t,
                        |c, _| {
                            if let Some(panel) = &mut c.settings
                                && let Some(removed) = panel.removed.take()
                            {
                                c.presets.restore(removed);
                            }
                        },
                    )
                    .h(28.0)
                    .px(10.0)
                    .child(
                        text(tr!("edit.undo"))
                            .font(TextStyle::new(12.5, 560.0))
                            .color(t.ink),
                    ),
                ),
        );
    }
    rows.push(title(tr!("settings.menus.starters"), t));
    height += TITLE;
    for mut preset in starters() {
        height += TALL;
        order += 1;
        let key = format!("starter-{}", preset.name.to_lowercase().replace(' ', "-"));
        preset.name = crate::interface::i18n::label(&preset.name).to_owned();
        rows.push(
            preset_row(c, &preset, key, order, unit, t)
                .child(check(preset.paper.same(c.paper()), t)),
        );
    }
    rows.push(el().h(6.0));
    let menu = list(width, height, rows);
    // A page that follows a preset has nothing new to save.
    let fresh = c.presets.named(c.paper()).is_none();
    col().child(menu).children(fresh.then(|| {
        pressable(
            "preset-new",
            tr!("settings.menus.save_this_page_as_a_preset"),
            t,
            |c, tx| {
                super::dismiss(c);
                start_naming(c, None, tx);
            },
        )
        .size(width, 44.0)
        .px(12.0)
        .gap(12.0)
        .border_sides([1.0, 0.0, 0.0, 0.0], hairline(t))
        .child(
            el().size(34.0, 34.0)
                .center()
                .child(line_icon(KEEP, 17.0, t.icon)),
        )
        .child(
            text(tr!("settings.menus.save_this_page_as_a_preset"))
                .font(TextStyle::new(13.5, 520.0))
                .color(t.ink),
        )
    }))
}

/// A preset's picture, name and what it sets.
fn preset_row(c: &Canvas, preset: &Preset, key: String, order: usize, unit: Unit, t: &Theme) -> El {
    let paper = preset.paper;
    item(
        key,
        &preset.name,
        paper.same(c.paper()),
        order,
        TALL,
        t,
        move |c, tx| {
            super::dismiss_to(c, tx);
            change(c, |p| *p = paper);
        },
    )
    .child(miniature(&paper, 34.0, t))
    .child(
        col()
            .grow(1.0)
            .shrink()
            .gap(2.0)
            .child(
                text(preset.name.clone())
                    .font(TextStyle::new(13.5, 520.0))
                    .color(t.ink)
                    .truncate(),
            )
            .child(label(paper.summary(unit), 12.0, t.quiet).truncate()),
    )
}

/// A preset of the user's, with its actions beside it while the pointer or keyboard is there.
fn own_row(c: &Canvas, preset: &Preset, i: usize, order: usize, unit: Unit, t: &Theme) -> El {
    let on = preset.paper.same(c.paper());
    let name = &preset.name;
    row()
        .hover_group()
        .items_center()
        .h(TALL)
        .child(
            preset_row(c, preset, format!("preset-{i}"), order, unit, t)
                .grow(1.0)
                .shrink()
                .child(check(on, t)),
        )
        .child(
            row()
                .pr(6.0)
                .group_opacity(0.45, 1.0)
                .child(icon_button(
                    format!("preset-rename-{i}"),
                    tr!("export.menus.rename_name", name = name),
                    PENCIL,
                    30.0,
                    t,
                    move |c, tx| start_naming(c, Some(i), tx),
                ))
                .child(icon_button(
                    format!("preset-delete-{i}"),
                    tr!("export.menus.delete_name", name = name),
                    BIN,
                    30.0,
                    t,
                    move |c, _| {
                        let removed = c.presets.remove(i);
                        if let Some(panel) = &mut c.settings {
                            panel.naming = None;
                            panel.removed = removed;
                        }
                    },
                )),
        )
}

fn rename_row(naming: &Naming, width: f32, t: &Theme) -> El {
    row()
        .key("preset-renaming")
        .h(TALL)
        .px(8.0)
        .gap(4.0)
        .items_center()
        .fill(well(t))
        .child(name_field(naming, width - 16.0 - 72.0, t))
        .child(icon_button(
            "preset-name-save",
            tr!("settings.menus.save_name"),
            CHECK,
            32.0,
            t,
            super::finish_naming,
        ))
        .child(icon_button(
            "preset-name-cancel",
            tr!("common.cancel"),
            CLOSE,
            32.0,
            t,
            |c, _| super::stop_naming(c),
        ))
}
