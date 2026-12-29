//! What shows around an open table or chart: the bar of its cells, the sheet with the numbers of a
//! chart, and the buttons that add rows and columns.

use super::CELL;
use super::GAP;
use super::Op;
use super::PAD;
use super::arrange;
use super::body;
use super::changed;
use super::enter;
use super::input;
use super::only;
use super::open;
use super::restyle;
use super::write;
use crate::app::features::owners::Owned;
use crate::canvas::Canvas;
use crate::interface::icons;
use crate::interface::icons::line_icon;
use crate::interface::motion::{HOVER, LEAVE, PRESS, Paced, RELEASE, SETTLE, SETTLED};
use crate::interface::panel_controls::{hairline, off, picked_fill, pressable, well};
use crate::interface::surfaces::card;
use crate::interface::theme::{CHART_DARK, CHART_LIGHT, HIGHLIGHTS, Theme};
use crate::object::data::{Cell, DataBody, Form, MAX_COLS, MAX_ROWS};
use crate::object::frame::Frame;
use crate::object::{AlignX, Object};
use crate::tools::Tool;
use crate::tools::text::swap;
use rune::{Color, Cursor, El, TextStyle, Transition, Tx, col, el, row};

/// What floats over the board for a table or chart: the bar of the open cell, the sheet of an
/// open chart, or the buttons beside a selected one.
pub fn view(c: &Canvas, window: (f32, f32)) -> Vec<El> {
    if let Some((object, cell)) = open(c) {
        let Some(body) = body(&object) else {
            return Vec::new();
        };
        return match body.is_table() {
            // Typing works without the bar, and in focus mode it is in the way.
            true if c.calm.focus => Vec::new(),
            true => vec![bar(c, &object, body, cell, window)],
            false => vec![sheet(c, &object, body, cell, window)],
        };
    }
    let idle = !c.calm.focus && c.tool() == Tool::Select && c.editing.is_none() && c.work.is_none();
    match only(c) {
        Some(object) if idle => beside(c, &object),
        _ => Vec::new(),
    }
}

/// A button that leaves the field its focus.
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
        .size(28.0, 28.0)
        .radius(8.0)
        .press_scale(0.92)
        .press_motion(PRESS, RELEASE)
}

/// Buttons for rows, columns and order.
fn ops(size: [usize; 2], t: &Theme) -> El {
    let strip = Op::ALL.into_iter().enumerate().map(|(i, op)| {
        let button = button(format!("cell-{op:?}"), op.name(), t, move |c, tx| {
            arrange(c, op, tx);
        })
        .child(line_icon(icons::op(op), 16.0, t.icon));
        // A little more room between those for rows, columns and order.
        let gap = if i > 0 && i % 3 == 0 { 12.0 } else { 0.0 };
        el().pl(gap)
            .child(off(button, !op.works(size)).opacity_motion(HOVER))
    });
    row().items_center().children(strip)
}

/// Colours to pick one from, the first of which is none.
fn dots(
    name: &'static str,
    colors: Vec<(&'static str, u32)>,
    now: Option<u32>,
    at: [usize; 2],
    t: &Theme,
) -> El {
    let all = std::iter::once((tr!("settings.automatic"), None))
        .chain(colors.into_iter().map(|(name, rgb)| (name, Some(rgb))));
    row()
        .items_center()
        .gap(4.0)
        .role("radiogroup")
        .label(name)
        .children(all.map(|(name, rgb)| {
            let on = now == rgb;
            let id = rgb.map_or("none".into(), |rgb| format!("{rgb:06x}"));
            button(format!("cell-back-{id}"), name, t, move |c, _| {
                restyle(c, at, |cell| cell.back = rgb);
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
            .hover_motion(HOVER, LEAVE)
            .children(
                rgb.is_none()
                    .then(|| line_icon(icons::SLASH, 12.0, t.quiet)),
            )
        }))
}

/// The bar over a table while a cell of it is typed in.
fn bar(c: &Canvas, object: &Object, body: &DataBody, at: [usize; 2], viewport: (f32, f32)) -> El {
    const SIZE: [f32; 2] = [300.0, 82.0];
    let t = c.theme();
    let cell = body.cell(at).cloned().unwrap_or_default();
    let [l, top, r, b] = c
        .board_view()
        .rect(object.frame.bounds(0.0))
        .map(|v| v as f32);
    let [left, highest, right, lowest] = crate::interface::layout::over_page(c, GAP, viewport);
    let x = ((l + r - SIZE[0]) / 2.0).clamp(left, (right - SIZE[0]).max(left));
    let y = if top - SIZE[1] - GAP > highest {
        top - SIZE[1] - GAP
    } else {
        (b + GAP).min(lowest - SIZE[1])
    };
    let mark = |key: &str, name, icon, on: bool, change: fn(&mut Cell, bool)| {
        button(format!("cell-{key}"), name, t, move |c, _| {
            restyle(c, at, |cell| change(cell, !on));
        })
        .role("checkbox")
        .checked(on)
        .fill(if on {
            picked_fill(t)[0]
        } else {
            t.highlight.alpha(0.0)
        })
        .child(line_icon(icon, 15.0, if on { t.ink } else { t.icon }))
    };
    let side = |key, name, icon, align: AlignX, change| {
        mark(key, name, icon, cell.align == Some(align), change)
    };
    let looks = row()
        .items_center()
        .child(mark(
            "bold",
            tr!("tools.bold"),
            icons::BOLD,
            cell.bold,
            |cell, on| {
                cell.bold = on;
            },
        ))
        .child(side(
            "left",
            tr!("tools.data.align_left"),
            icons::LEFT,
            AlignX::Left,
            |cell, on| cell.align = on.then_some(AlignX::Left),
        ))
        .child(side(
            "center",
            tr!("tools.data.align_to_the_middle"),
            icons::CENTER,
            AlignX::Center,
            |cell, on| cell.align = on.then_some(AlignX::Center),
        ))
        .child(side(
            "right",
            tr!("tools.data.align_right"),
            icons::RIGHT,
            AlignX::Right,
            |cell, on| cell.align = on.then_some(AlignX::Right),
        ))
        .child(el().grow(1.0))
        .child(dots(
            tr!("tools.data.cell_colour"),
            HIGHLIGHTS[..5].to_vec(),
            cell.back,
            at,
            t,
        ));
    floating("cell-bar", tr!("tools.data.cell"), SIZE, [x, y], t).child(
        col()
            .absolute(8.0, 8.0)
            .w(SIZE[0] - 16.0)
            .gap(5.0)
            .child(ops(body.size(), t))
            .child(el().w_full().h(1.0).fill(hairline(t)))
            .child(looks),
    )
}

fn floating(key: &'static str, name: &'static str, size: [f32; 2], at: [f32; 2], t: &Theme) -> El {
    card(key, size, 14.0, t)
        .absolute(at[0], at[1])
        .preserve_focus_on_press(true)
        .role("group")
        .label(name)
        .instant_changes()
        .transition(Transition::opacity().paced(SETTLE, SETTLED))
}

pub(super) fn sheet_key([r, k]: [usize; 2]) -> String {
    format!("sheet-{r}-{k}")
}

/// The cells of a chart beside it, while they are typed in.
fn sheet(c: &Canvas, object: &Object, body: &DataBody, at: [usize; 2], viewport: (f32, f32)) -> El {
    let t = c.theme();
    let [left, highest, right, lowest] = crate::interface::layout::over_page(c, GAP, viewport);
    let [rows, cols] = body.size();
    let round = matches!(body.look.form, Form::Pie | Form::Donut);
    // The name of what the cell belongs to carries its colour.
    let name = if round { [at[0], 0] } else { [0, at[1]] };
    let first = |header: bool, at: usize| usize::from(header) <= at;
    let (names, counts) = if round {
        (
            body.look.header_col && cols > 1,
            first(body.look.header_row, at[0]),
        )
    } else {
        (
            body.look.header_row && rows > 1,
            first(body.look.header_col, at[1]),
        )
    };
    let colored = names && counts;
    let across = (cols as f32 * CELL[0]).clamp(300.0, 4.0 * CELL[0]);
    let room = lowest - highest - 100.0;
    let down = (rows as f32 * CELL[1])
        .min(9.0 * CELL[1])
        .min(room.max(CELL[1]));
    let size = [
        across.min(right - left - 2.0 * PAD) + 2.0 * PAD,
        down + if colored { 88.0 } else { 58.0 },
    ];
    let [l, top, r, b] = c
        .board_view()
        .rect(object.frame.bounds(0.0))
        .map(|v| v as f32);
    let x = if r + GAP + size[0] <= right {
        r + GAP
    } else if l - GAP - size[0] >= left {
        l - GAP - size[0]
    } else {
        (right - size[0]).max(left - GAP)
    };
    let highest = highest + GAP;
    let y = ((top + b - size[1]) / 2.0).clamp(highest, (lowest - size[1]).max(highest));

    let head =
        |[r, k]: [usize; 2]| body.look.header_row && r == 0 || body.look.header_col && k == 0;
    let font = |cell| TextStyle::new(12.5, if head(cell) { 600.0 } else { 450.0 });
    let id = object.id;
    let line = |r: usize| {
        row().children((0..cols).map(move |k| {
            let cell = [r, k];
            let place = el()
                .size(CELL[0].max(across / cols as f32), CELL[1])
                .border(0.5, hairline(t));
            let place = if head(cell) {
                place.fill(t.highlight.alpha(0.05))
            } else {
                place
            };
            let words = body.cell(cell).map_or("", |cell| &cell.words);
            if cell == at
                && let Some(editing) = &c.editing
            {
                return place
                    .key(sheet_key(cell))
                    .border(1.5, t.focus)
                    .items_center()
                    .child(
                        input(&editing.edit, font(cell), t.ink, t)
                            .single_line()
                            .w_full()
                            .px(8.0),
                    );
            }
            let name = if words.is_empty() {
                tr!("tools.data.empty_cell")
            } else {
                words
            };
            place.child(
                pressable(sheet_key(cell), name, t, move |c, tx| {
                    write(c, id, cell, tx);
                })
                .cursor(Cursor::Text)
                .w_full()
                .h_full()
                .px(8.0)
                .child(
                    rune::text(words.replace('\n', " "))
                        .font(font(cell))
                        .color(t.ink)
                        .truncate(),
                ),
            )
        }))
    };
    let dark = c.paper().ink(t).luminance() > 0.35;
    let colors = if dark { CHART_DARK } else { CHART_LIGHT };
    let tones = [
        tr!("theme.violet"),
        tr!("tools.data.ochre"),
        tr!("tools.data.teal"),
        tr!("theme.red"),
        tr!("tools.data.purple"),
        tr!("theme.green"),
        tr!("theme.blue"),
        tr!("theme.pink"),
    ];
    let colors = colored.then(|| {
        let now = body.cell(name).and_then(|cell| cell.back);
        let all = tones.into_iter().zip(colors).collect();
        dots(
            if round {
                tr!("tools.data.slice_colour")
            } else {
                tr!("tools.data.series_colour")
            },
            all,
            now,
            name,
            t,
        )
    });
    floating("data-sheet", tr!("settings.data"), size, [x, y], t).child(
        col()
            .absolute(PAD, 9.0)
            .w(size[0] - 2.0 * PAD)
            .gap(8.0)
            .child(ops([rows, cols], t))
            .child(
                col()
                    .key("sheet-cells")
                    .role("group")
                    .label(tr!("tools.cells"))
                    .size(size[0] - 2.0 * PAD, down)
                    .radius(6.0)
                    .fill(well(t))
                    .scroll_xy()
                    .children((0..rows).map(line)),
            )
            .children(colors),
    )
}

/// Buttons beside a selected table that add to it, or the one under a chart that opens its data.
fn beside(c: &Canvas, object: &Object) -> Vec<El> {
    let Some(body) = body(object).filter(|body| body.look.form.allowed()) else {
        return Vec::new();
    };
    let t = c.theme();
    let view = c.board_view();
    let id = object.id;
    let away = 24.0 / c.zoom();
    let still = Frame {
        flip: [false; 2],
        ..object.frame
    };
    let [w, h] = still.size.map(|v| v / 2.0);
    let round = |key: &str, name: &'static str, at: [f64; 2], size: [f32; 2]| {
        let [x, y] = view.point(still.to_world(at));
        let press = key.to_owned();
        pressable(key, name, t, move |c, tx| match press.as_str() {
            "data-edit" => enter(c, id, None, tx),
            key => add(c, id, key == "data-add-row"),
        })
        .absolute(x - size[0] / 2.0, y - size[1] / 2.0)
        .size(size[0], size[1])
        .center()
        .radius(size[1] / 2.0)
        .fill(t.surface)
        .border(1.0, hairline(t))
        .press_scale(0.92)
        .press_motion(PRESS, RELEASE)
        .instant_changes()
        .transition(Transition::opacity().paced(SETTLE, SETTLED))
    };
    if !body.is_table() {
        let edit = round(
            "data-edit",
            tr!("tools.data.edit_data"),
            [0.0, h + away],
            [84.0, 26.0],
        )
        .child(
            rune::text(tr!("tools.data.edit_data"))
                .font(TextStyle::new(12.0, 520.0))
                .color(t.ink),
        );
        return vec![edit];
    }
    let [rows, cols] = body.size();
    let plus = |button: El| button.child(line_icon(icons::PLUS, 13.0, t.icon));
    let mut all = Vec::new();
    if cols < MAX_COLS {
        let button = round(
            "data-add-col",
            tr!("tools.data.add_a_column"),
            [w + away, 0.0],
            [22.0, 22.0],
        );
        all.push(plus(button).help(tr!("tools.data.add_a_column")));
    }
    if rows < MAX_ROWS {
        let button = round(
            "data-add-row",
            tr!("tools.data.add_a_row"),
            [0.0, h + away],
            [22.0, 22.0],
        );
        all.push(plus(button).help(tr!("tools.data.add_a_row")));
    }
    all
}

/// Adds a row or column at the end of a table.
fn add(c: &mut Canvas, id: u64, row: bool) {
    let Some(object) = c.objects().iter().find(|o| o.id == id).cloned() else {
        return;
    };
    let Some([rows, cols]) = body(&object).map(DataBody::size) else {
        return;
    };
    let op = if row { Op::RowBelow } else { Op::ColRight };
    let (next, _) = changed(&object, op, [rows - 1, cols - 1]);
    swap(c, next);
    c.settle_objects();
}
