//! What there is to choose, in cards that fold. Only what the format has a use for is there.

use super::choices::{
    BLEED, DPI, Endless, Files, Format, QUALITY, SCALE, Scaling, Which, named, within,
};
use super::{
    Choices, Dialog, Field, Menu, area, choose, finish_naming, start_naming, stop_naming, tell,
};
use crate::app::features;
use crate::app::features::owners::Owned;
use crate::canvas::Canvas;
use crate::formats::pdf::Packing;
use crate::formats::print_layout::{Back, Numbers, Turn};
use crate::interface::dialog_controls::{icon_button, switch};
use crate::interface::dialog_parts::{
    self, FIELD, Group, Icon, PANEL, SMALL, chip, dropdown, inside, marked, segmented,
};
use crate::interface::format_logos::logo;
use crate::interface::icons;
use crate::interface::motion::HOVER;
use crate::interface::panel_controls::{
    CHECK, CLOSE, KEEP, LAYERS, LINK, UNLINK, label, off, pressable,
};
use crate::interface::slider::{Slide, slide};
use crate::interface::theme::area::Area;
use crate::object::Kind;
use crate::pages::paper::{FORMATS, Unit};
use rune::{
    Align, Color, Drag, El, Key, KeyEvent, LiveRegion, Phase, TextStyle, Tx, col, row, text,
    text_input,
};
use std::ops::RangeInclusive;

pub const PRESETS: &str = "export-presets";
pub const SHEET: &str = "export-sheet-size";
pub const NAME: &str = "export-preset-name";
/// Between two fields beside each other.
const GAP: f32 = 8.0;
/// The formats in their rail, and in a row where there is no room for one.
pub const RAIL: f32 = 92.0;
pub const ROW: f32 = 62.0;

const PAGES: Icon = &[
    "M15 2H9a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h9a2 2 0 0 0 2-2V7zM15 2v5h5",
    "M4 7v13a2 2 0 0 0 2 2h9",
];
const PAPER: Icon = &["M6 3h12v18H6zM3 7V5M3 19v-2M21 7V5M21 19v-2"];
const LETTER: Icon = &["M5 19 12 5l7 14M7.5 14.5h9"];
const MARKS: Icon = &["M7 2v3M7 19v3M17 2v3M17 19v3M2 7h3M19 7h3M2 17h3M19 17h3M8 8h8v8H8z"];
const DOCUMENT: Icon =
    &["M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8zM14 2v6h6M8 13h8M8 17h5"];
const NOTE: Icon = &["M12 3a9 9 0 1 0 0 18 9 9 0 1 0 0-18zM12 16.5v-5M12 8h.1"];

/// The formats: under each other in the rail, or side by side in a row this wide.
pub fn formats(dialog: &Dialog, row_width: Option<f32>, a: &Area) -> El {
    let on = dialog.choices.format;
    let shown = || Format::WRITTEN.iter().filter(|format| format.allowed());
    let [wide, high, gap] = match row_width {
        Some(width) => [(width - 6.0) / shown().count() as f32, ROW - 6.0, 5.0],
        None => [RAIL - 12.0, 72.0, 7.0],
    };
    let tiles = shown().map(|&format| {
        let picked = format == on;
        let name = Format::NAMES[format as usize];
        let button = pressable(
            format!("export-as-{}", format.ending()),
            name,
            a,
            move |c, _| choose(c, |choices| choices.format = format),
        );
        marked(button, picked, a)
            .role("radio")
            .checked(picked)
            .size(wide, high)
            .radius(SMALL)
            .center()
            .motion(HOVER.spring())
            .child(
                col()
                    .items_center()
                    .gap(gap)
                    .child(logo(format, 21.0, if picked { a.accent } else { a.quiet }))
                    .child(
                        text(name)
                            .font(TextStyle::new(12.0, 520.0))
                            .color(if picked { a.ink } else { a.quiet })
                            .motion(HOVER.spring()),
                    ),
            )
    });
    let all = match row_width {
        Some(width) => row()
            .size(width, ROW)
            .padding(3.0)
            .radius(PANEL)
            .fill(a.sunk(0.24)),
        None => col().w(RAIL).pl(12.0).gap(4.0),
    };
    all.key("export-formats")
        .role("radiogroup")
        .label(tr!("settings.format"))
        .focus_group()
        .children(tiles)
}

/// The preset the choices follow, or the field that names a new one.
pub fn preset(c: &Canvas, dialog: &Dialog, width: f32, a: &Area) -> El {
    let line = row().w(width).gap(5.0).items_center();
    if let Some(naming) = dialog.naming.as_ref().filter(|n| n.index.is_none()) {
        return line
            .child(name_field(naming, width - 2.0 * (FIELD + 5.0), a))
            .children(name_buttons(FIELD, a));
    }
    let preset = named(c.presets.prefs(), &dialog.choices);
    let custom = preset.is_none();
    let keep = if custom {
        tr!("settings.save_as_preset")
    } else {
        tr!("settings.already_a_preset")
    };
    line.child(dropdown(
        PRESETS,
        tr!("settings.preset"),
        preset.map_or_else(|| tr!("settings.custom").into(), |p| p.name),
        tr!("settings.preset").into(),
        width - FIELD - 5.0,
        dialog.menu == Some(Menu::Presets),
        a,
        |c, _| {
            tell(c, |dialog| {
                dialog.menu = Some(Menu::Presets);
                dialog.removed = None;
            });
        },
    ))
    .child(off(
        icon_button(
            "export-preset-add",
            keep,
            KEEP,
            [FIELD, 16.0],
            a,
            |c, tx| start_naming(c, None, tx),
        ),
        !custom,
    ))
}

pub fn name_field(naming: &super::Naming, width: f32, a: &Area) -> El {
    let ok = !naming.refused && !naming.edit.text.trim().is_empty();
    let input = text_input(&naming.edit, TextStyle::new(13.5, 500.0))
        .single_line()
        .key(NAME)
        .label(tr!("settings.preset_name"))
        .placeholder(tr!("export.groups.name"), a.quiet)
        .invalid(!ok)
        .size(width, FIELD)
        .padding(9.0)
        .color(a.ink)
        .on_edit_opt(|c: &mut Canvas| {
            let naming = c.export.as_mut()?.naming.as_mut()?;
            naming.refused = false;
            Some(&mut naming.edit)
        })
        .on_submit(finish_naming);
    dialog_parts::framed(input, true, ok, a)
}

pub fn name_buttons(size: f32, a: &Area) -> [El; 2] {
    let size = [size, 16.0];
    [
        icon_button(
            "export-name-save",
            tr!("settings.save_preset"),
            CHECK,
            size,
            a,
            finish_naming,
        ),
        icon_button(
            "export-name-cancel",
            tr!("common.cancel"),
            CLOSE,
            size,
            a,
            stop_naming,
        ),
    ]
}

/// A name over a control that takes the whole width.
fn titled(name: &'static str, control: El, a: &Area) -> El {
    col()
        .gap(6.0)
        .child(label(name, 12.0, a.quiet).a11y_hidden())
        .child(control)
}

/// Equal choices with their name over them. `keys` begins the keys of all.
fn pick<const N: usize>(
    name: &'static str,
    keys: [&'static str; N],
    names: &[&'static str],
    on: usize,
    width: f32,
    a: &Area,
    put: impl Fn(&mut Choices, usize) + Clone + 'static,
) -> El {
    let options = std::array::from_fn::<_, N, _>(|i| (keys[i], crate::interface::i18n::label(names[i])));
    let control = segmented(name, options, on, width, a, move |c, i| {
        choose(c, |choices| put(choices, i));
    });
    titled(name, control, a)
}

/// A switch with what it does beside it.
fn flag(
    key: &'static str,
    name: &'static str,
    about: &'static str,
    on: bool,
    width: f32,
    a: &Area,
    flip: impl Fn(&mut Choices) + 'static,
) -> El {
    let words = col()
        .gap(2.0)
        .grow(1.0)
        .shrink()
        .child(
            text(name)
                .font(TextStyle::new(13.5, 500.0))
                .color(a.ink)
                .a11y_hidden(),
        )
        .children((!about.is_empty()).then(|| {
            label(about, 12.0, a.quiet)
                .key(format!("{key}-about"))
                .w(width - 58.0)
                .wrap()
        }));
    let control = switch(key, name, on, 0.0, a, move |c, _| choose(c, &flip));
    row()
        .w(width)
        .min_h(34.0)
        .gap(14.0)
        .items_center()
        .child(words)
        .child(if about.is_empty() {
            control
        } else {
            control.described_by(format!("{key}-about"))
        })
}

/// A number with a slider.
struct Dial {
    key: &'static str,
    name: &'static str,
    range: RangeInclusive<f64>,
    step: f64,
    unit: &'static str,
    /// How much finer the low end is.
    curve: f64,
    of: fn(&mut Choices) -> &mut f64,
}

fn dial(c: &Canvas, dialog: &Dialog, dial: Dial, unused: bool, width: f32) -> El {
    let a = &area();
    let Dial {
        key,
        name,
        range,
        step,
        unit,
        curve,
        of,
    } = dial;
    let (min, max) = (*range.start(), *range.end());
    let now = *of(&mut dialog.choices.clone());
    let set = move |c: &mut Canvas, value: f64| {
        let value = within((value / step).round() * step, &range);
        choose(c, |choices| *of(choices) = value);
    };
    let (drag, steps) = (set.clone(), set.clone());
    let shown = Slide {
        key: key.to_owned(),
        id: key,
        name,
        named: false,
        range: [min, max],
        now,
        step,
        unit,
        share: Some(((now - min) / (max - min)).powf(1.0 / curve) as f32),
        held: dialog.held.is_some(),
        off: unused,
    };
    slide(c, shown, width, a, set)
        .on_drag(move |c: &mut Canvas, d: &mut Drag, _: &mut Tx| {
            if d.phase == Phase::Down {
                tell(c, |dialog| dialog.held = Some(dialog.choices.clone()));
            }
            if d.phase == Phase::Up {
                tell(c, |dialog| {
                    if let Some(held) = dialog.held.take().filter(|_| d.cancelled()) {
                        dialog.choices = held;
                    }
                });
            } else {
                let part = f64::from(crate::interface::i18n::fraction(d.x, d.w));
                drag(c, min + part.powf(curve) * (max - min));
            }
        })
        .on_step(move |c: &mut Canvas, by: i32, _: &mut Tx| steps(c, now + f64::from(by) * step))
}

/// One box: what it is, the words or the length that are typed, and the unit of a length.
fn field(c: &Canvas, dialog: &Dialog, field: Field, hint: String, width: f32) -> El {
    let a = &area();
    let i = field as usize;
    let unit = c.presets.unit();
    let long = matches!(
        field,
        Field::Title | Field::Author | Field::Subject | Field::Keywords | Field::Range
    );
    let typing = dialog.typing == Some(field);
    let draft = &dialog.drafts[i];
    let ok = match field {
        Field::Range => !dialog.range_is_wrong(),
        _ => long || !typing || unit.read(&draft.text, 96).is_some(),
    };
    let input = text_input(draft, TextStyle::new(13.5, 500.0).features("'tnum' 1"))
        .single_line()
        .key(field.key())
        .label(field.name())
        .placeholder(hint, a.quiet)
        .invalid(!ok)
        .w(10.0)
        .grow(1.0)
        .color(if ok { a.ink } else { wrong(a) })
        .align(if long { Align::Start } else { Align::End })
        .on_edit_opt(move |c: &mut Canvas| Some(&mut c.export.as_mut()?.drafts[i]))
        .on_submit(|_: &mut Canvas, tx: &mut Tx| tx.blur())
        .on_focus_change(move |c: &mut Canvas, focused, _: &mut Tx| {
            tell(c, |dialog| {
                if focused {
                    dialog.typing = Some(field);
                } else if dialog.typing == Some(field) {
                    dialog.typing = None;
                }
            });
        })
        .on_key_preview(move |c: &mut Canvas, key: &KeyEvent, _: &mut Tx| {
            let way = match key.key {
                Key::Up => 1.0,
                Key::Down => -1.0,
                _ => return false,
            };
            !long && nudge(c, field, if key.mods.shift { 10.0 * way } else { way })
        });
    let frame = dialog_parts::field(row().key(format!("{}-box", field.key())), width, a);
    dialog_parts::framed(frame, typing, ok, a)
        .child(
            label(field.name(), 12.5, a.quiet)
                .w(if long { 62.0 } else { 44.0 })
                .a11y_hidden(),
        )
        .child(input)
        .children((!long).then(|| label(unit.name(), 12.0, a.quiet)))
}

/// Words about something that is wrong.
fn wrong(a: &Area) -> Color {
    a.danger.mix(a.highlight, 0.35)
}

/// Moves a length by whole steps of the unit it shows in.
fn nudge(c: &mut Canvas, field: Field, by: f64) -> bool {
    let unit = c.presets.unit();
    let step = match unit {
        Unit::Px => 10.0,
        Unit::Mm => 1.0,
        Unit::In => 0.125,
    } * unit.pixels(96)
        * super::PIXEL;
    tell(c, |dialog| {
        let linked = dialog.linked;
        let Some(now) = field.length(&mut dialog.choices).map(|v| *v) else {
            return;
        };
        field.put(
            &mut dialog.choices,
            ((now / step).round() + by) * step,
            linked,
        );
        let shown = field.shown(&dialog.choices, unit);
        dialog.drafts[field as usize] = rune::TextEdit::new(shown);
    });
    true
}

/// Something small to say under a control.
fn hint(words: impl Into<String>, color: rune::Color, width: f32) -> El {
    label(words, 12.0, color).w(width).wrap()
}

/// A group with what it is called and how it starts out. `id` is the same in every language, where
/// two names may be one word.
fn group(
    id: &'static str,
    name: &'static str,
    icon: Icon,
    note: String,
    opens: bool,
    lines: Vec<El>,
) -> Group {
    Group {
        id: format!("Export-{id}"),
        name,
        icon,
        note,
        open: opens,
        lines,
    }
}

/// All groups for the format.
pub fn cards(c: &Canvas, dialog: &Dialog, width: f32) -> Vec<El> {
    let a = &area();
    let wide = inside(width);
    let choices = &dialog.choices;
    let mut all = vec![pages(c, dialog, wide)];
    match choices.format {
        Format::Pdf => all.extend([
            sheet(c, dialog, wide),
            content(dialog, wide),
            pictures(c, dialog, wide),
            words(dialog, wide, a),
            marks(c, dialog, wide),
            document(c, dialog, wide),
        ]),
        Format::Mugen | Format::Markdown | Format::PowerPoint => all.push(content(dialog, wide)),
        Format::Excalidraw | Format::Tldraw => all.extend([
            content(dialog, wide),
            pictures(c, dialog, wide),
            document(c, dialog, wide),
        ]),
        Format::Png => all.extend([content(dialog, wide), pictures(c, dialog, wide)]),
        Format::Svg => all.extend([
            content(dialog, wide),
            pictures(c, dialog, wide),
            words(dialog, wide, a),
        ]),
    }
    all.extend(changes(dialog, wide, a));
    all.retain(|group| !group.lines.is_empty());
    let turned = |group: Group| Group {
        open: c.app_shell.turned(&group.id) != group.open,
        ..group
    };
    let view = |(i, group): (usize, Group)| turned(group).view(i, width, a);
    all.into_iter().enumerate().map(view).collect()
}

fn pages(c: &Canvas, dialog: &Dialog, width: f32) -> Group {
    let a = &area();
    let choices = &dialog.choices;
    let all = dialog.picked.len();
    let keys = [
        "export-pages-all",
        "export-pages-current",
        "export-pages-range",
    ];
    let mut lines = vec![pick(
        tr!("export.groups.which"),
        keys,
        Which::NAMES,
        choices.which as usize,
        width,
        a,
        |choices, i| choices.which = Which::ALL[i],
    )];
    if choices.which == Which::Range {
        lines.push(field(c, dialog, Field::Range, "1-3, 5".into(), width));
        if dialog.range_is_wrong() {
            let words = match all {
                1 => tr!("export.groups.this_board_has_only_one_page").to_owned(),
                _ => tr!("export.groups.pages_go_from_1_to_all", all = all),
            };
            lines.push(
                hint(words, wrong(a), width)
                    .role("status")
                    .live_region(LiveRegion::Polite),
            );
        }
    }
    if all > 1 && choices.format.is_picture() {
        let words = tr!("export.groups.every_page_becomes_a_picture_of_its");
        lines.push(hint(words, a.quiet, width));
    } else if all > 1 {
        let names: &[&'static str] = if choices.format == Format::Excalidraw {
            &[
                tr!("export.groups.side_by_side"),
                tr!("export.choices.one_per_page"),
            ]
        } else {
            Files::NAMES
        };
        lines.push(pick(
            tr!("export.groups.files"),
            ["export-files-one", "export-files-each"],
            names,
            choices.files as usize,
            width,
            a,
            |choices, i| choices.files = Files::ALL[i],
        ));
        if choices.format == Format::Excalidraw {
            let words = tr!("export.groups.excalidraw_has_one_canvas_in_a_file");
            lines.push(hint(words, a.quiet, width));
        }
    }
    group(
        "Pages",
        tr!("export.pages"),
        PAGES,
        match dialog.count() {
            n if n == all => tr!("settings.all").into(),
            n => tr!("export.groups.n_of_all", n = n, all = all),
        },
        true,
        lines,
    )
}

fn sheet(c: &Canvas, dialog: &Dialog, width: f32) -> Group {
    let a = &area();
    let choices = &dialog.choices;
    let own = choices.sheet_name();
    let half = (width - GAP) / 2.0;
    let detail = match choices.sheet {
        0 => String::new(),
        i => FORMATS.get(i - 1).map_or_else(String::new, |f| {
            let [w, h] = f.size;
            format!("{w} × {h} {}", f.unit.name())
        }),
    };
    let size = dropdown(
        SHEET,
        tr!("settings.cursor.size"),
        own.unwrap_or(tr!("export.groups.as_the_page")).into(),
        detail,
        width,
        dialog.menu == Some(Menu::Sheet),
        a,
        |c, _| tell(c, |dialog| dialog.menu = Some(Menu::Sheet)),
    );
    let mut lines = vec![titled(tr!("settings.cursor.size"), size, a)];
    let pair = |x: Field, y: Field| {
        let one = |f| field(c, dialog, f, String::new(), half);
        row().gap(GAP).child(one(x)).child(one(y))
    };
    if choices.own_size() {
        lines.push(pair(Field::Width, Field::Height));
    }
    let endless = (c.pages().iter().zip(&dialog.picked)).any(|(p, on)| *on && p.paper.infinite);
    if own.is_some() {
        lines.push(pick(
            tr!("export.groups.orientation"),
            ["export-turn-auto", "export-turn-up", "export-turn-wide"],
            Turn::NAMES,
            choices.turn as usize,
            width,
            a,
            |choices, i| choices.turn = Turn::ALL[i],
        ));
    }
    lines.push(pick(
        tr!("export.groups.scaling"),
        ["export-fit", "export-fill", "export-scale"],
        Scaling::NAMES,
        choices.scaling as usize,
        width,
        a,
        |choices, i| choices.scaling = Scaling::ALL[i],
    ));
    if choices.scaling == Scaling::Set {
        let scale = Dial {
            key: "export-scale-by",
            name: tr!("tools.scale"),
            range: SCALE,
            step: 1.0,
            unit: "%",
            curve: 2.0,
            of: |choices| &mut choices.scale,
        };
        lines.push(dial(c, dialog, scale, false, width));
    }
    if own.is_some() && endless {
        lines.push(pick(
            tr!("export.groups.endless_pages"),
            ["export-endless-one", "export-endless-several"],
            Endless::NAMES,
            choices.endless as usize,
            width,
            a,
            |choices, i| choices.endless = Endless::ALL[i],
        ));
        if choices.endless == Endless::Several {
            let words = tr!("export.groups.at_full_size_or_at_the_scale");
            lines.push(hint(words, a.quiet, width));
        }
    }
    let linked = dialog.linked;
    let link = icon_button(
        "export-margins-link",
        if linked {
            tr!("export.groups.set_each_margin_by_itself")
        } else {
            tr!("export.groups.keep_all_margins_the_same")
        },
        if linked { LINK } else { UNLINK },
        [28.0, 15.0],
        a,
        move |c, _| {
            tell(c, |dialog| {
                dialog.linked = !linked;
                if dialog.linked {
                    dialog.choices.margins = [dialog.choices.margins[0]; 4];
                }
            });
        },
    )
    .checked(linked);
    let head = row()
        .size(width, 24.0)
        .items_center()
        .child(label(tr!("export.groups.margins"), 12.0, a.quiet).grow(1.0))
        .child(link);
    lines.push(
        col()
            .gap(6.0)
            .child(head)
            .child(pair(Field::Left, Field::Right))
            .child(pair(Field::Top, Field::Bottom).mt(GAP - 6.0)),
    );
    group(
        "Sheet",
        tr!("export.groups.sheet"),
        PAPER,
        own.unwrap_or(tr!("export.groups.as_the_page")).into(),
        true,
        lines,
    )
}

fn content(dialog: &Dialog, width: f32) -> Group {
    let a = &area();
    let choices = &dialog.choices;
    let mut lines = Vec::new();
    let paper = || {
        flag(
            "export-paper",
            tr!("export.groups.page_colour"),
            tr!("export.groups.the_paper_behind_everything"),
            choices.paper,
            width,
            a,
            |choices| choices.paper = !choices.paper,
        )
    };
    let pattern = || {
        flag(
            "export-pattern",
            tr!("export.groups.lines_and_pattern"),
            tr!("export.groups.what_is_printed_on_the_paper"),
            choices.pattern,
            width,
            a,
            |choices| choices.pattern = !choices.pattern,
        )
    };
    match choices.format {
        Format::Pdf => {
            lines.push(pick(
                tr!("settings.background"),
                ["export-back-page", "export-back-sheet", "export-back-none"],
                Back::NAMES,
                choices.back as usize,
                width,
                a,
                |choices, i| choices.back = Back::ALL[i],
            ));
            lines.push(pattern());
        }
        Format::Excalidraw | Format::Tldraw => lines.push(paper()),
        Format::Png | Format::Svg => lines.extend([paper(), pattern()]),
        Format::Mugen | Format::Markdown | Format::PowerPoint => {}
    }
    let kinds = [
        (Kind::Ink, tr!("theme.ink")),
        (Kind::Text, tr!("settings.text")),
        (Kind::Shape, tr!("settings.shapes")),
        (Kind::Image, tr!("tools.images")),
        (Kind::Data, tr!("settings.data")),
        (Kind::Math, tr!("settings.math")),
        (Kind::Audio, tr!("settings.audio")),
    ];
    let each = (width - 2.0 * 5.0) / 3.0;
    let mut chips = kinds.into_iter().map(|(kind, name)| {
        let i = kind.place();
        let on = choices.kinds[i];
        chip(format!("export-kind-{i}"), name, on, a, move |c, _| {
            choose(c, |choices| choices.kinds[i] = !choices.kinds[i]);
        })
        .role("checkbox")
        .w(each)
        .child(
            text(name)
                .font(TextStyle::new(12.0, 520.0))
                .color(if on { a.ink } else { a.quiet })
                .motion(HOVER.spring()),
        )
    });
    let rows = [0, 1, 2].map(|_| row().gap(5.0).children(chips.by_ref().take(3)));
    lines.push(titled(
        tr!("export.groups.objects"),
        col().gap(5.0).children(rows),
        a,
    ));
    let on = choices.kinds.iter().filter(|on| **on).count();
    group(
        "Content",
        tr!("export.groups.content"),
        LAYERS,
        match on {
            7 => tr!("export.groups.everything").into(),
            0 => tr!("export.groups.no_objects").into(),
            n => tr!("export.groups.n_of_7_kinds", n = n),
        },
        false,
        lines,
    )
}

fn pictures(c: &Canvas, dialog: &Dialog, width: f32) -> Group {
    let a = &area();
    let choices = &dialog.choices;
    let pdf = choices.format == Format::Pdf;
    // The page itself is the picture.
    let whole = choices.format == Format::Png;
    let svg = choices.format == Format::Svg;
    let mut lines = Vec::new();
    if !pdf && !whole && !svg {
        lines.push(pick(
            tr!("export.groups.objects_with_effects"),
            ["export-effects-plain", "export-effects-picture"],
            &[
                tr!("export.groups.keep_editable"),
                tr!("export.groups.as_pictures"),
            ],
            usize::from(choices.effects),
            width,
            a,
            |choices, i| choices.effects = i == 1,
        ));
        let name = Format::NAMES[choices.format as usize];
        let words = if choices.effects {
            tr!("export.groups.they_look_the_same_in_name_but", name = name)
        } else {
            tr!(
                "export.groups.what_name_has_no_shadows_gradients_or",
                name = name
            )
        };
        lines.push(hint(words, a.quiet, width));
    }
    let dpi = Dial {
        key: "export-dpi",
        name: tr!("settings.resolution"),
        range: DPI,
        step: 1.0,
        unit: "dpi",
        curve: 1.6,
        of: |choices| &mut choices.dpi,
    };
    lines.push(dial(c, dialog, dpi, false, width));
    if pdf {
        lines.push(pick(
            tr!("export.groups.compression"),
            ["export-pack-auto", "export-pack-exact", "export-pack-jpeg"],
            Packing::NAMES,
            choices.packing as usize,
            width,
            a,
            |choices, i| choices.packing = Packing::ALL[i],
        ));
        let quality = Dial {
            key: "export-quality",
            name: tr!("export.groups.jpeg_quality"),
            range: QUALITY,
            step: 1.0,
            unit: "%",
            curve: 1.0,
            of: |choices| &mut choices.quality,
        };
        let unused = choices.packing == Packing::Exact;
        lines.push(dial(c, dialog, quality, unused, width));
        let words = tr!("export.groups.ink_shapes_and_text_stay_sharp_at");
        lines.push(hint(words, a.quiet, width));
    }
    if svg {
        lines.push(hint(tr!("export.groups.svg_stays_sharp"), a.quiet, width));
    }
    group(
        "Pictures and effects",
        if whole {
            tr!("settings.gallery.picture")
        } else {
            tr!("export.groups.pictures_and_effects")
        },
        icons::PICTURE,
        tr!("export.groups.dpi_dpi", dpi = choices.dpi),
        whole,
        lines,
    )
}

fn words(dialog: &Dialog, width: f32, a: &Area) -> Group {
    let choices = &dialog.choices;
    // Only a PDF is made for printers, which may have no colours.
    let pdf = choices.format == Format::Pdf;
    let mut lines = vec![
        pick(
            tr!("settings.text"),
            ["export-text-fonts", "export-text-outlines"],
            &[
                tr!("export.groups.embed_fonts"),
                tr!("export.groups.outlines"),
            ],
            usize::from(choices.outlines),
            width,
            a,
            |choices, i| choices.outlines = i == 1,
        ),
        hint(
            if choices.outlines {
                tr!("export.groups.letters_become_shapes_which_look_the_same")
            } else {
                tr!("export.groups.text_can_be_selected_searched_and_read")
            },
            a.quiet,
            width,
        ),
    ];
    if pdf {
        lines.push(pick(
            tr!("tools.colour"),
            ["export-color-full", "export-color-grey"],
            &[
                tr!("export.groups.full_colour"),
                tr!("export.groups.greyscale"),
            ],
            usize::from(choices.grey),
            width,
            a,
            |choices, i| choices.grey = i == 1,
        ));
    }
    let words = if choices.outlines {
        tr!("export.groups.outlines")
    } else {
        tr!("export.groups.fonts")
    };
    group(
        "Text and colour",
        if pdf {
            tr!("export.groups.text_and_colour")
        } else {
            tr!("settings.text")
        },
        LETTER,
        match pdf && choices.grey {
            true => tr!("export.grey", words = words),
            false => words.into(),
        },
        false,
        lines,
    )
}

fn marks(c: &Canvas, dialog: &Dialog, width: f32) -> Group {
    let a = &area();
    let choices = &dialog.choices;
    let [bleeds, crops, numbered] =
        ["export-bleed", "export-crop", "export-numbers"].map(features::places::has);
    let bleed = Dial {
        key: "export-bleed",
        name: tr!("export.groups.bleed"),
        range: BLEED,
        step: 0.5,
        unit: "mm",
        curve: 1.0,
        of: |choices| &mut choices.bleed,
    };
    let mut lines = Vec::new();
    if bleeds {
        lines.push(dial(c, dialog, bleed, false, width));
    }
    if crops {
        lines.push(flag(
            "export-crop",
            tr!("export.groups.crop_marks"),
            tr!("export.groups.where_the_sheet_is_to_be_cut"),
            choices.crop,
            width,
            a,
            |choices| choices.crop = !choices.crop,
        ));
    }
    if numbered {
        lines.push(pick(
            tr!("export.groups.page_numbers"),
            [
                "export-numbers-none",
                "export-numbers-left",
                "export-numbers-middle",
                "export-numbers-right",
            ],
            Numbers::NAMES,
            choices.numbers as usize,
            width,
            a,
            |choices, i| choices.numbers = Numbers::ALL[i],
        ));
    }
    if numbered && choices.numbers != Numbers::None {
        lines.push(flag(
            "export-total",
            tr!("export.groups.total_beside_the_number"),
            "",
            choices.total,
            width,
            a,
            |choices| choices.total = !choices.total,
        ));
    }
    let mut note = Vec::new();
    if bleeds && choices.bleed > 0.0 {
        note.push(tr!("export.groups.bleed"));
    }
    if crops && choices.crop {
        note.push(tr!("tools.crop"));
    }
    if numbered && choices.numbers != Numbers::None {
        note.push(tr!("export.groups.numbers"));
    }
    group(
        "Print marks",
        tr!("export.groups.print_marks"),
        MARKS,
        if note.is_empty() {
            tr!("settings.none").into()
        } else {
            note.join(", ")
        },
        false,
        lines,
    )
}

fn document(c: &Canvas, dialog: &Dialog, width: f32) -> Group {
    let a = &area();
    let choices = &dialog.choices;
    let pdf = choices.format == Format::Pdf;
    let mut lines = Vec::new();
    if pdf {
        for (which, hint) in [
            (Field::Title, tr!("export.groups.the_file_s_name")),
            (Field::Author, ""),
            (Field::Subject, ""),
            (Field::Keywords, tr!("export.groups.separated_by_commas")),
        ] {
            lines.push(field(c, dialog, which, hint.into(), width));
        }
        if features::places::has("export-contents") {
            lines.push(flag(
                "export-contents",
                tr!("export.groups.table_of_contents"),
                tr!("export.groups.the_names_of_the_pages_in_the"),
                choices.contents,
                width,
                a,
                |choices| choices.contents = !choices.contents,
            ));
        }
    }
    let keep = flag(
        "export-keep",
        tr!("export.groups.editable_in_mugen"),
        if pdf {
            tr!("export.groups.importing_it_again_brings_back_the_same")
        } else {
            tr!("export.groups.adds_what_only_mugen_understands_so_importing")
        },
        choices.keep && !choices.grey,
        width,
        a,
        |choices| choices.keep = !choices.keep,
    );
    lines.push(off(keep, pdf && choices.grey));
    if pdf && choices.grey {
        lines.push(hint(
            tr!("export.groups.not_in_greyscale_as_it_would_bring"),
            a.quiet,
            width,
        ));
    }
    group(
        "Document",
        if pdf {
            tr!("export.groups.document")
        } else {
            tr!("file.title")
        },
        DOCUMENT,
        if choices.keep && !(pdf && choices.grey) {
            tr!("export.groups.editable").into()
        } else {
            String::new()
        },
        false,
        lines,
    )
}

/// What another program's format has no place for.
fn changes(dialog: &Dialog, width: f32, a: &Area) -> Option<Group> {
    let lines = dialog.preview.notes.lines();
    if lines.is_empty() {
        return None;
    }
    let count = lines.len().to_string();
    let lines = lines.into_iter().map(|line| hint(line, a.readout, width));
    Some(group(
        "What changes",
        tr!("export.groups.what_changes"),
        NOTE,
        count,
        false,
        lines.collect(),
    ))
}
