//! A control for each kind of setting, drawn from the tools' tables.

use super::{fonts, picker};
use crate::app::features;
use crate::canvas::Canvas;
use crate::interface::color_wheel::{Hsv, Step, hex, parse, wheel};
use crate::interface::icons;
use crate::interface::icons::line_icon;
use crate::interface::motion::{FOLD, GLIDE, HOVER, LEAVE, PRESS, Paced, RELEASE};
use crate::interface::panel_controls::{RESET, hairline, off, picked_fill, pressable, well};
use crate::interface::pointers::dress;
use crate::interface::slider::{Slide, slide, typed_number};
use crate::interface::surfaces::words;
use crate::interface::theme::{INKS, Theme, contrast};
use crate::math::solver::graph::Plan;
use crate::object::Body;
use crate::object::data::Form;
use crate::object::graph::fits;
use crate::tools::select::arrange::Action;
use crate::tools::tool_options::Tools;
use crate::tools::{Control, Field, Tool, Value, field};
use rune::{
    Color, Cursor, Drag, El, Key, KeyEvent, Phase, TextEdit, TextStyle, Transition, Tx, col, el,
    row, text_input,
};

/// Lucide's `pin`.
const PIN: &[&str] = &[
    "M12 17v5",
    "M9 10.8a2 2 0 0 1-1.1 1.8l-1.8.9A2 2 0 0 0 5 15.2V17h14v-1.8a2 2 0 0 0-1.1-1.7l-1.8-.9a2 2 0 0 1-1.1-1.8V7h1a2 2 0 0 0 0-4H8a2 2 0 0 0 0 4h1z",
];

/// Height of a slider, a switch and a choice.
pub const ROW: f32 = 32.0;
pub const GAP: f32 = 8.0;
pub const RADIUS: f32 = 9.0;
/// Room beside a control for the button that resets it.
const RESET_W: f32 = 22.0;
/// Text fields' keys start with this, so shortcuts leave what is typed alone.
pub const TYPING: &str = "type-";

/// Sets a value and ends the change.
pub(super) fn change(c: &mut Canvas, field: &Field, value: &Value) {
    c.set_tool_value(field, value);
    c.settle_tools();
    if let Value::Color(Some(rgb)) = value {
        c.dock.remember_color(*rgb, c.presets.prefs_mut());
    }
}

/// Whether a control needs the panel's whole width.
pub fn wide(field: &Field) -> bool {
    match field.control {
        Control::Slider { .. } | Control::Toggle | Control::Mark | Control::Font => false,
        Control::Choice(names) => {
            names.len() > 4 || names.iter().map(|n| n.len()).sum::<usize>() > 26
        }
        Control::Text(_) => false,
        Control::Color
        | Control::Shapes
        | Control::Actions
        | Control::Tiles(_)
        | Control::Lines(_) => true,
    }
}

/// A setting's control, with room beside it for its reset button.
pub fn view(c: &Canvas, field: &'static Field, tools: &Tools, width: f32) -> El {
    laid(c, field, tools, width, None)
}

/// The same with a button that pins it to the top of `tool`'s panel.
pub fn pinnable(c: &Canvas, tool: Tool, field: &'static Field, tools: &Tools, width: f32) -> El {
    laid(c, field, tools, width, Some(pin(c, tool, field)))
}

fn pin(c: &Canvas, tool: Tool, field: &'static Field) -> El {
    let t = c.theme();
    let on = c.dock.pinned(tool, field.id);
    let name = crate::interface::i18n::label(field.label);
    let words = if on {
        tr!("toolbar.panel.unpin_name", name = name)
    } else {
        tr!("toolbar.panel.pin_name", name = name)
    };
    let button = pressable(format!("pin-{}", field.id), words.clone(), t, move |c, _| {
        c.dock.pin(tool, field.id, c.presets.prefs_mut());
    })
    .size(16.0, 16.0)
    .center()
    .radius(5.0)
    .help(words)
    .child(line_icon(PIN, 11.0, if on { t.ink } else { t.quiet }));
    // It waits for the pointer, unless it is in use.
    if on {
        button
    } else {
        button.group_opacity(0.0, 1.0)
    }
}

fn laid(c: &Canvas, field: &'static Field, tools: &Tools, width: f32, pin: Option<El>) -> El {
    let t = c.theme();
    let changed = !matches!(field.control, Control::Actions) && field.changed(tools);
    let inner = width - RESET_W;
    let value = (field.get)(tools);
    let control = match (&field.control, value) {
        (Control::Slider { .. }, Value::Num(now)) => slider(c, field, now, inner),
        (Control::Toggle, Value::Flag(on)) => toggle(field, on, inner, t),
        (Control::Choice(names), Value::Pick(on)) => {
            titled(field, choice(field, names, on, inner, t), t)
        }
        (Control::Color, Value::Color(color)) => titled(field, swatches(c, field, color, inner), t),
        (Control::Tiles(names), Value::Pick(on)) => tiles(c, field, names, on, inner, t),
        (Control::Text(hint), Value::Text(now)) => typed(c, field, now, hint, inner),
        (Control::Lines(hint), Value::Text(now)) => {
            titled(field, lines(c, field, now, hint, inner), t)
        }
        (Control::Font, Value::Text(name)) => titled(field, fonts::view(c, field, &name, inner), t),
        (Control::Shapes, Value::Text(id)) => picker::view(c, &id, inner),
        (Control::Actions, _) => actions(c, inner),
        _ => el(),
    };
    let reset = changed.then(|| {
        reset(
            format!("reset-{}", field.id),
            crate::interface::i18n::label(field.label),
            t,
            |c| {
                c.reset_field(field);
            },
        )
    });
    let Some(pin) = pin else {
        return with_reset(format!("row-{}", field.id), control, reset, width);
    };
    // The two share the room a reset button has by itself.
    let side = col()
        .size(RESET_W, ROW)
        .items_center()
        .justify_center()
        .children(reset)
        .child(pin);
    row()
        .key(format!("row-{}", field.id))
        .w(width)
        .items_start()
        .hover_group()
        .child(control)
        .child(side)
}

fn with_reset(key: String, control: El, reset: Option<El>, width: f32) -> El {
    row()
        .key(key)
        .w(width)
        .items_start()
        .child(control)
        .child(el().size(RESET_W, ROW).center().children(reset))
}

fn reset(key: String, name: &str, t: &Theme, back: impl Fn(&mut Canvas) + 'static) -> El {
    pressable(
        key,
        tr!("settings.rows.reset_name", name = name),
        t,
        move |c, _| back(c),
    )
    .size(18.0, 18.0)
    .center()
    .radius(6.0)
    .help(tr!("settings.rows.reset_name", name = name.to_lowercase()))
    .press_scale(0.85)
    .transition(Transition::scale(0.4).paced(GLIDE, LEAVE))
    .child(line_icon(RESET, 12.0, t.quiet))
}

/// Switches that lie next to each other in the table, as icons in one strip.
pub fn marks(c: &Canvas, fields: &[&'static Field], tools: &Tools, width: f32) -> El {
    let t = c.theme();
    let inner = width - RESET_W;
    let each = (inner - 4.0) / fields.len() as f32;
    let strip = row()
        .key("marks")
        .role("group")
        .label(tr!("tools.style"))
        .size(inner, ROW)
        .padding(2.0)
        .radius(RADIUS)
        .fill(well(t))
        .border(1.0, hairline(t))
        .children(fields.iter().map(|&field| {
            let on = (field.get)(tools) == Value::Flag(true);
            let button = pressable(
                format!("set-{}", field.id),
                crate::interface::i18n::label(field.label),
                t,
                move |c, _| {
                    change(c, field, &Value::Flag(!on));
                },
            )
            .role("checkbox")
            .checked(on)
            .help(crate::interface::i18n::label(field.label))
            .size(each, ROW - 4.0)
            .center()
            .radius(RADIUS - 2.0)
            .motion(HOVER.spring())
            .press_scale(0.92)
            .press_motion(PRESS, RELEASE)
            .child(line_icon(
                icons::mark(field.id),
                16.0,
                if on { t.ink } else { t.icon },
            ));
            if on {
                button.fill(picked_fill(t)[0])
            } else {
                button
            }
        }));
    let strip = col()
        .gap(6.0)
        .child(words(tr!("tools.style"), 12.0, t.quiet).h(16.0))
        .child(strip);
    let all = fields.to_vec();
    let reset = fields.iter().any(|f| f.changed(tools)).then(|| {
        reset("reset-marks".into(), tr!("tools.style"), t, move |c| {
            let base = c.shown().base();
            for field in &all {
                c.set_tool_value(field, &(field.get)(&base));
            }
            c.settle_tools();
        })
    });
    with_reset("row-marks".into(), strip, reset, width)
}

fn titled(field: &Field, control: El, t: &Theme) -> El {
    col()
        .gap(6.0)
        .child(words(crate::interface::i18n::label(field.label), 12.0, t.quiet).h(16.0))
        .child(control)
}

/// A tool's number. Dragging anywhere sets it.
fn slider(c: &Canvas, field: &'static Field, now: f64, width: f32) -> El {
    let Control::Slider {
        min,
        max,
        step,
        unit,
        curve,
    } = field.control
    else {
        return el();
    };
    let endless = max - min > 1e4;
    let share = ((now - min) / (max - min))
        .clamp(0.0, 1.0)
        .powf(1.0 / curve) as f32;
    let from = move |c: &Canvas| match (field.get)(&c.shown()) {
        Value::Num(n) => n,
        _ => now,
    };
    let of = Slide {
        key: format!("set-{}", field.id),
        id: field.id,
        name: crate::interface::i18n::label(field.label),
        named: false,
        range: [min, max],
        now,
        step,
        unit,
        share: (!endless).then_some(share),
        held: c.dock.held.is_some(),
        off: false,
    };
    slide(c, of, width, c.theme(), |c, next| {
        change(c, field, &Value::Num(next));
    })
    .on_drag(
        move |c: &mut Canvas, d: &mut Drag, _: &mut Tx| match d.phase {
            Phase::Up => {
                let held = c.dock.held.take();
                if d.cancelled()
                    && let Some(value) = held
                {
                    c.set_tool_value(field, &value);
                    c.drop_objects();
                }
                c.settle_tools();
            }
            phase => {
                if phase == Phase::Down {
                    c.dock.held = Some(Value::Num(from(c)));
                }
                let next = if endless {
                    let Some(Value::Num(held)) = c.dock.held else {
                        return;
                    };
                    held + f64::from(d.dx) / c.zoom()
                } else {
                    let share = f64::from(crate::interface::i18n::fraction(d.x, d.w));
                    min + (max - min) * share.powf(curve)
                };
                if !endless || d.dx != 0.0 {
                    c.set_tool_value(field, &Value::Num(next));
                }
            }
        },
    )
    .on_step(move |c: &mut Canvas, steps: i32, _: &mut Tx| {
        let next = from(c) + f64::from(steps) * step;
        change(c, field, &Value::Num(next));
    })
}

/// Takes what is being typed for a tool. Other sliders take theirs as the keyboard leaves them.
pub fn commit(c: &mut Canvas) {
    let of = |(id, _): &(&'static str, TextEdit)| field(id);
    let Some(field) = c.dock.typing.as_ref().and_then(of) else {
        return;
    };
    let Some((_, edit)) = c.dock.typing.take() else {
        return;
    };
    let most = match field.control {
        Control::Text(_) => 200,
        Control::Lines(_) => 20_000,
        _ => 0,
    };
    if most > 0 {
        let words = edit.text.trim().chars().take(most).collect();
        change(c, field, &Value::Text(words));
    } else if let Some(n) = typed_number(&edit) {
        change(c, field, &Value::Num(n));
    }
}

/// One box: its name on the left, and the words that can be typed at the right.
fn typed(c: &Canvas, field: &'static Field, now: String, hint: &'static str, width: f32) -> El {
    let t = c.theme();
    let typing = c.dock.typing.as_ref().filter(|(id, _)| *id == field.id);
    let strip = row()
        .key(format!("set-{}", field.id))
        .size(width, ROW)
        .px(10.0)
        .gap(10.0)
        .items_center()
        .radius(RADIUS)
        .fill(well(t))
        .border(
            1.0,
            if typing.is_some() {
                t.focus
            } else {
                hairline(t)
            },
        )
        .child(words(crate::interface::i18n::label(field.label), 12.5, t.ink));
    if let Some((_, edit)) = typing {
        return strip.child(
            text_input(edit, TextStyle::new(12.5, 480.0))
                .single_line()
                .key("type-words")
                .label(crate::interface::i18n::label(field.label))
                .placeholder(hint, t.quiet)
                .grow(1.0)
                .color(t.ink)
                .align(rune::Align::End)
                .on_edit_opt(|c: &mut Canvas| c.dock.typing.as_mut().map(|(_, edit)| edit))
                .on_submit(|c: &mut Canvas, tx: &mut Tx| {
                    commit(c);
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
                .on_focus_change(|c: &mut Canvas, focused, _: &mut Tx| {
                    if !focused {
                        commit(c);
                    }
                }),
        );
    }
    let (shown, color) = if now.is_empty() {
        (hint.to_owned(), t.quiet)
    } else {
        (now.clone(), t.readout)
    };
    let name = tr!(
        "toolbar.controls.type_name",
        name = crate::interface::i18n::label(field.label).to_lowercase()
    );
    let start = pressable(format!("words-{}", field.id), name, t, move |c, tx| {
        let mut edit = TextEdit::new(now.clone());
        (edit.anchor, edit.focus) = (0, now.len());
        c.dock.typing = Some((field.id, edit));
        tx.focus_when_shown("type-words", false);
    })
    .grow(1.0)
    .shrink()
    .h(ROW - 6.0)
    .px(4.0)
    .radius(6.0)
    .justify_end()
    .cursor(Cursor::Text)
    .child(words(shown, 12.5, color).truncate());
    strip.child(start)
}

/// Words over several lines, which are typed where they stand.
fn lines(c: &Canvas, field: &'static Field, now: String, hint: &'static str, width: f32) -> El {
    const LINE: f32 = 18.0;
    const IN: [f32; 2] = [10.0, 7.0];
    let t = c.theme();
    let font = TextStyle::new(12.5, 440.0)
        .family(rune::Family::SystemMono)
        .lh(LINE);
    let typing = c.dock.typing.as_ref().filter(|(id, _)| *id == field.id);
    let shown = typing.map_or(&now, |(_, edit)| &edit.text);
    let count = shown.split('\n').count().clamp(3, 8) as f32;
    let room = [width - 2.0 * IN[0], LINE * count];
    let border = if typing.is_some() {
        t.focus
    } else {
        hairline(t)
    };
    let place = |inside: El| {
        el().key(format!("set-{}", field.id))
            .size(width, room[1] + 2.0 * IN[1])
            .radius(RADIUS)
            .fill(well(t))
            .border(1.0, border)
            .child(inside)
    };
    if let Some((_, edit)) = typing {
        return place(
            text_input(edit, font)
                .key("type-words")
                .label(crate::interface::i18n::label(field.label))
                .placeholder(hint, t.quiet)
                .absolute(IN[0], IN[1])
                .size(room[0], room[1])
                .color(t.ink)
                .autocorrect(false)
                .on_edit_opt(|c: &mut Canvas| c.dock.typing.as_mut().map(|(_, edit)| edit))
                .on_key_preview(|c: &mut Canvas, key: &KeyEvent, tx: &mut Tx| {
                    let escape = key.key == Key::Escape;
                    if escape {
                        c.dock.typing = None;
                        tx.blur();
                    }
                    escape
                })
                .on_focus_change(|c: &mut Canvas, focused, _: &mut Tx| {
                    if !focused {
                        commit(c);
                    }
                }),
        );
    }
    let (words, color) = if now.is_empty() {
        (hint.to_owned(), t.quiet)
    } else {
        (now.clone(), t.readout)
    };
    let name = tr!(
        "toolbar.controls.type_name",
        name = crate::interface::i18n::label(field.label).to_lowercase()
    );
    let start = pressable(format!("words-{}", field.id), name, t, move |c, tx| {
        let mut edit = TextEdit::new(now.clone());
        edit.set_caret(now.len());
        c.dock.typing = Some((field.id, edit));
        tx.focus_when_shown("type-words", false);
    })
    .absolute(0.0, 0.0)
    .size(width, room[1] + 2.0 * IN[1])
    .radius(RADIUS)
    .cursor(Cursor::Text)
    .child(
        rune::text(words)
            .font(font)
            .color(color)
            .absolute(IN[0], IN[1])
            .size(room[0], room[1])
            .max_lines(count as usize),
    );
    place(start)
}

/// Whether the graphs that are selected can have a style. Of tables and charts every kind goes.
fn suits(c: &Canvas, field: &Field, form: Form) -> bool {
    field.id != "graph.kind"
        || c.selected().iter().all(|o| match &o.body {
            Body::Graph(body) => {
                let fits = |plan: Plan| fits(form, plan.curves(), plan.shaded());
                body.plan().map_or(true, fits)
            }
            _ => true,
        })
}

/// The kinds of tables, charts and graphs as icons with their names.
fn tiles(
    c: &Canvas,
    field: &'static Field,
    names: &'static [&'static str],
    on: usize,
    width: f32,
    t: &Theme,
) -> El {
    const GAP: f32 = 6.0;
    // As many next to each other as there is room for, in even rows.
    let offered = || names.iter().enumerate().filter(|(i, _)| features::owners::offers(field, *i));
    let count = offered().count().max(1);
    let tile_width = offered()
        .map(|(_, name)| crate::interface::i18n::width(crate::interface::i18n::label(name), 11.0) + 12.0)
        .fold(62.0, f32::max);
    let fits = ((width + GAP) / (tile_width + GAP)).floor().max(1.0) as usize;
    let rows = count.div_ceil(fits);
    let across = count.div_ceil(rows);
    let each = ((width - GAP * (across - 1) as f32) / across as f32).floor();
    row()
        .key(format!("set-{}", field.id))
        .role("radiogroup")
        .label(crate::interface::i18n::label(field.label))
        .focus_group()
        .w(width)
        .flex_wrap()
        .gap(GAP)
        .children(offered().map(|(i, name)| {
            let picked = i == on;
            let color = if picked { t.ink } else { t.icon };
            // Graphs do not have all of them.
            let known = Form::NAMES.iter().position(|own| own == name);
            let form = Form::ALL[known.unwrap_or(0)];
            let tile = pressable(
                format!("set-{}-{i}", field.id),
                crate::interface::i18n::label(name),
                t,
                move |c, _| {
                    change(c, field, &Value::Pick(i));
                },
            )
            .role("radio")
            .checked(picked)
            .size(each, 54.0)
            .radius(RADIUS)
            .fill(if picked { picked_fill(t)[0] } else { well(t) })
            .border(1.0, hairline(t))
            .press_scale(0.95)
            .press_motion(PRESS, RELEASE)
            .child(
                col()
                    .w_full()
                    .items_center()
                    .gap(5.0)
                    .child(line_icon(icons::form(form), 18.0, color))
                    .child(words(crate::interface::i18n::label(name), 11.0, color)),
            );
            off(tile, !suits(c, field, form))
        }))
}

/// A row with a switch at its end.
fn toggle(field: &'static Field, on: bool, width: f32, t: &Theme) -> El {
    switch(
        format!("set-{}", field.id),
        crate::interface::i18n::label(field.label),
        on,
        width,
        t,
        move |c| {
            change(c, field, &Value::Flag(!on));
        },
    )
}

pub fn switch(
    key: String,
    name: &'static str,
    on: bool,
    width: f32,
    t: &Theme,
    flip: impl Fn(&mut Canvas) + 'static,
) -> El {
    let knob = el()
        .absolute(3.0, 3.0)
        .size(12.0, 12.0)
        .radius(6.0)
        .fill(if on { t.on_selected } else { t.quiet })
        .motion(HOVER.spring())
        .offset(if on { 14.0 } else { 0.0 }, 0.0)
        .offset_motion(GLIDE)
        .pixel_snap_offset(false);
    pressable(key, name, t, move |c, _| flip(c))
        .role("switch")
        .checked(on)
        .w(width)
        .min_h(ROW)
        .py(4.0)
        .px(10.0)
        .radius(RADIUS)
        .press_group()
        .child(words(name, 12.5, t.ink).grow(1.0).shrink().wrap())
        .child(
            el().size(32.0, 18.0)
                .radius(9.0)
                .fill(t.highlight.alpha(if on { 0.62 } else { 0.08 }))
                .motion(HOVER.spring())
                .group_press_scale(0.94)
                .press_motion(PRESS, RELEASE)
                .child(knob),
        )
}

fn choice(
    field: &'static Field,
    names: &'static [&'static str],
    on: usize,
    width: f32,
    t: &Theme,
) -> El {
    // What is selected may have one that is off, and then none of them is lit.
    let offered: Vec<usize> = (0..names.len()).filter(|i| features::owners::offers(field, *i)).collect();
    let on = offered.iter().position(|i| *i == on).unwrap_or(usize::MAX);
    let names: Vec<&'static str> = offered.iter().map(|i| names[*i]).collect();
    let names = &names[..];
    let pick = move |c: &mut Canvas, i: usize| change(c, field, &Value::Pick(offered[i]));
    let longest = names
        .iter()
        .map(|n| crate::interface::i18n::width(crate::interface::i18n::label(n), 12.0))
        .fold(0.0, f32::max);
    if names.len() <= 5 && longest + 12.0 <= (width - 4.0) / names.len() as f32 {
        segments(
            format!("set-{}", field.id),
            crate::interface::i18n::label(field.label),
            names,
            on,
            width,
            t,
            pick,
        )
    } else {
        chips(field, names, on, width, t, pick)
    }
}

/// Equal choices in one box, with a block that glides to the picked one.
pub fn segments(
    key: String,
    name: &'static str,
    names: &[&'static str],
    on: usize,
    width: f32,
    t: &Theme,
    pick: impl Fn(&mut Canvas, usize) + Clone + 'static,
) -> El {
    let each = (width - 4.0) / names.len() as f32;
    el().key(key.clone())
        .role("radiogroup")
        .label(name)
        .focus_group()
        .size(width, ROW)
        .radius(RADIUS)
        .fill(well(t))
        .border(1.0, hairline(t))
        .child(
            el().absolute(2.0, 2.0)
                .size(each, ROW - 4.0)
                .radius(RADIUS - 2.0)
                .fill(picked_fill(t)[0])
                .opacity(if on < names.len() { 1.0 } else { 0.0 })
                .offset(each * on.min(names.len()) as f32, 0.0)
                .offset_motion(GLIDE)
                .pixel_snap_offset(false),
        )
        .child(
            row()
                .absolute(2.0, 2.0)
                .children(names.iter().enumerate().map(|(i, name)| {
                    let pick = pick.clone();
                    pressable(
                        format!("{key}-{i}"),
                        crate::interface::i18n::label(name),
                        t,
                        move |c, _| pick(c, i),
                    )
                    .role("radio")
                    .checked(i == on)
                    .size(each, ROW - 4.0)
                    .center()
                    .radius(RADIUS - 2.0)
                    .press_scale(0.95)
                    .press_motion(PRESS, RELEASE)
                    .child(
                        words(
                            crate::interface::i18n::label(name),
                            12.0,
                            if i == on { t.ink } else { t.icon },
                        )
                        .motion(HOVER.spring()),
                    )
                })),
        )
}

/// Choices that need more than a line, each as wide as its name.
fn chips(
    field: &'static Field,
    names: &[&'static str],
    on: usize,
    width: f32,
    t: &Theme,
    pick: impl Fn(&mut Canvas, usize) + Clone + 'static,
) -> El {
    row()
        .key(format!("set-{}", field.id))
        .role("radiogroup")
        .label(crate::interface::i18n::label(field.label))
        .focus_group()
        .w(width)
        .flex_wrap()
        .gap(5.0)
        .children(names.iter().enumerate().map(|(i, &name)| {
            let name = crate::interface::i18n::label(name);
            let pick = pick.clone();
            let picked = i == on;
            pressable(format!("set-{}-{i}", field.id), name, t, move |c, _| {
                pick(c, i)
            })
            .role("radio")
            .checked(picked)
            .h(27.0)
            .px(9.0)
            .radius(8.0)
            .fill(if picked { picked_fill(t)[0] } else { well(t) })
            .border(
                1.0,
                if picked {
                    t.highlight.alpha(0.24)
                } else {
                    hairline(t)
                },
            )
            .motion(HOVER.spring())
            .press_scale(0.95)
            .press_motion(PRESS, RELEASE)
            .child(
                rune::text(name)
                    .font(TextStyle::new(12.0, 500.0))
                    .color(if picked { t.ink } else { t.icon })
                    .motion(HOVER.spring()),
            )
        }))
}

/// Ready colours, and one that opens the picker under them.
fn swatches(c: &Canvas, field: &'static Field, now: Option<u32>, width: f32) -> El {
    let t = c.theme();
    let auto = c.paper().ink(t);
    let swatch = |key: String, name: String, fill: Color, on: bool| {
        el().key(key)
            .role("radio")
            .label(name.clone())
            .help(name)
            .checked(on)
            .focusable(true)
            .hit()
            .focus_ring(1.5, 2.0, t.focus)
            .cursor(dress(Cursor::Pointer))
            .size(23.0, 23.0)
            .radius(7.5)
            .fill(fill)
            .border(
                if on { 2.0 } else { 1.0 },
                if on {
                    t.on_selected
                } else {
                    t.highlight.alpha(0.18)
                },
            )
            .motion(HOVER.spring())
            .hover_scale(1.1)
            .press_scale(0.88)
            .hover_motion(HOVER, LEAVE)
            .press_motion(PRESS, RELEASE)
    };
    let ready = INKS.iter().any(|&(_, rgb)| Some(rgb) == now);
    let open = c.dock.color.filter(|(id, _)| *id == field.id);
    let own = now.filter(|_| !ready);
    let row = row()
        .key(format!("set-{}", field.id))
        .role("radiogroup")
        .label(crate::interface::i18n::label(field.label))
        .focus_group()
        .w(width)
        .flex_wrap()
        .gap(6.0)
        .child(
            swatch(
                format!("ink-auto-{}", field.id),
                tr!("settings.automatic").into(),
                auto,
                now.is_none(),
            )
            .center()
            .child(words(
                "A",
                11.0,
                if auto.luminance() > 0.4 {
                    t.ink_dark
                } else {
                    t.ink
                },
            ))
            .on_press(move |c: &mut Canvas| change(c, field, &Value::Color(None))),
        )
        .children(INKS.iter().map(|&(name, rgb)| {
            swatch(
                format!("ink-{rgb:06x}-{}", field.id),
                crate::interface::i18n::label(name).into(),
                Color::srgb(rgb),
                now == Some(rgb),
            )
            .on_press(move |c: &mut Canvas| {
                change(c, field, &Value::Color(Some(rgb)));
                if let Some((_, hsv)) = &mut c.dock.color {
                    *hsv = hsv.follow(rgb);
                }
            })
        }))
        .child(
            swatch(
                format!("ink-own-{}", field.id),
                tr!("toolbar.controls.your_own_colour").into(),
                own.map_or(t.highlight.alpha(0.06), Color::srgb),
                own.is_some(),
            )
            .expanded(open.is_some())
            .center()
            .child(line_icon(
                icons::PLUS,
                12.0,
                match own {
                    Some(rgb) if Color::srgb(rgb).luminance() > 0.4 => t.ink_dark,
                    _ => t.ink,
                },
            ))
            .on_press(move |c: &mut Canvas| {
                let rgb = parse(&hex(now.map_or(auto, Color::srgb))).unwrap_or(0);
                c.dock.hex = TextEdit::new(format!("#{rgb:06X}"));
                c.dock.color = match c.dock.color {
                    Some((id, _)) if id == field.id => None,
                    _ => Some((field.id, Hsv::new(rgb))),
                };
            }),
        );
    let recent = (features::places::has("recent-") && !c.dock.recent.is_empty()).then(|| {
        let all = c.dock.recent.iter().map(|&rgb| {
            swatch(
                format!("recent-{rgb:06x}-{}", field.id),
                tr!("toolbar.controls.recent_color", code = format!("#{rgb:06X}")),
                Color::srgb(rgb),
                false,
            )
            // Not through `change`, so that the row does not reorder under the pointer.
            .on_press(move |c: &mut Canvas| {
                c.set_tool_value(field, &Value::Color(Some(rgb)));
                c.settle_tools();
            })
        });
        rune::row().w(width).flex_wrap().gap(6.0).children(all)
    });
    let picking = open.map(|(_, hsv)| {
        let read = |c: &Canvas| c.dock.color.map(|(_, hsv)| hsv);
        let wheel = wheel(
            hsv,
            [width.min(300.0), 120.0],
            t,
            read,
            move |c, hsv, step| {
                let value = Value::Color(Some(hsv.rgb()));
                match step {
                    Step::Try => {
                        if c.dock.held.is_none() {
                            c.dock.held = Some((field.get)(&c.shown()));
                        }
                        c.dock.color = Some((field.id, hsv));
                        c.dock.hex = TextEdit::new(format!("#{:06X}", hsv.rgb()));
                        c.set_tool_value(field, &value);
                    }
                    Step::Keep => {
                        c.dock.held = None;
                        c.settle_tools();
                        c.dock.remember_color(hsv.rgb(), c.presets.prefs_mut());
                    }
                    Step::Drop => {
                        if let Some(value) = c.dock.held.take() {
                            c.set_tool_value(field, &value);
                            c.drop_objects();
                        }
                        c.settle_tools();
                    }
                }
            },
        );
        let typed = parse(&c.dock.hex.text);
        let code = text_input(
            &c.dock.hex,
            TextStyle::new(12.5, 500.0).features("'tnum' 1"),
        )
        .single_line()
        .key("type-hex")
        .label(tr!("settings.color.hex_code"))
        .invalid(typed.is_none())
        .size(width.min(300.0), 30.0)
        .padding(7.0)
        .radius(RADIUS)
        .fill(well(t))
        .border(
            1.0,
            if typed.is_some() {
                hairline(t)
            } else {
                t.danger
            },
        )
        .color(t.ink)
        .on_edit(|c: &mut Canvas| &mut c.dock.hex)
        .on_submit(move |c: &mut Canvas, tx: &mut Tx| {
            if let Some(rgb) = parse(&c.dock.hex.text) {
                change(c, field, &Value::Color(Some(rgb)));
                c.dock.color = Some((field.id, Hsv::new(rgb)));
                tx.blur();
            }
        });
        col()
            .key("picking")
            .pt(12.0)
            .pb(4.0)
            .gap(12.0)
            .transition(Transition::opacity().paced(FOLD, LEAVE))
            .child(wheel)
            .child(code)
    });
    // The colour of ink, words and outlines can be lost on the page. A fill has its outline.
    let lost = matches!(field.id, "ink.color" | "text.color" | "shapes.stroke_color")
        && now.is_some_and(|rgb| contrast(Color::srgb(rgb), c.paper().fill(t)) < 1.5);
    let lost = lost.then(|| {
        words(
            tr!("toolbar.controls.hard_to_see_on_this_page"),
            11.5,
            t.warning,
        )
        .key("hard-to-see")
        .role("status")
        .pt(6.0)
    });
    col().gap(0.0).child(row).children(recent.map(|row| row.pt(8.0))).children(lost).child(
        col()
            .key(format!("picking-{}", field.id))
            .animated_height_auto(open.is_some(), FOLD)
            .children(picking),
    )
}

/// Buttons that arrange the selection, in groups of what belongs together.
fn actions(c: &Canvas, width: f32) -> El {
    let t = c.theme();
    row()
        .key("set-arrange")
        .role("toolbar")
        .label(tr!("tools.arrange"))
        .focus_group()
        .w(width)
        .flex_wrap()
        .gap(5.0)
        .children(Action::ALL.into_iter().filter(|action| action.offered(c)).map(|action| {
            let works = action.works(c);
            let name = action.name(c);
            let button = pressable(format!("do-{action:?}"), name, t, move |c, _| action.run(c))
                .size(34.0, 31.0)
                .center()
                .radius(8.0)
                .fill(well(t))
                .border(1.0, hairline(t))
                .press_scale(0.9)
                .press_motion(PRESS, RELEASE)
                .help(name)
                .help_keys(action.keys())
                .child(line_icon(icons::action(action), 16.0, t.icon));
            crate::interface::panel_controls::off(button, !works).opacity_motion(HOVER)
        }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::interface::slider::number;

    #[test]
    fn numbers_have_as_many_places_as_their_step() {
        assert_eq!(number(3.0, 0.5), "3");
        assert_eq!(number(3.5, 0.5), "3.5");
        assert_eq!(number(100.0, 1.0), "100");
        assert_eq!(number(0.25, 0.05), "0.25");
    }

    #[test]
    fn typed_numbers_are_taken_with_their_unit_or_a_comma() {
        let mut c = Canvas::default();
        for (typed, size) in [
            ("12,5 pt", 12.5),
            ("  40", 40.0),
            ("abc", 40.0),
            ("9999", 200.0),
        ] {
            c.dock.typing = Some(("ink.size", TextEdit::new(typed)));
            commit(&mut c);
            assert_eq!(c.kit.now.ink.size, size, "{typed}");
        }
    }

    #[test]
    fn every_slider_is_the_same_box_and_takes_a_typed_number() {
        use crate::app_settings::{self, Set, window};
        let mut app = rune::Runtime::new(
            Canvas::default(),
            crate::canvas::window_view::view,
            (1200.0, 900.0),
            rune::Env::new(true, 1.0),
        );
        app.poll = Some(crate::canvas::frame_loop::poll);
        app.hooks.on_key_capture = Some(crate::commands::shortcuts::press);
        type App = rune::Runtime<Canvas>;
        let run = |app: &mut App| {
            for _ in 0..60 {
                app.frame(1.0 / 60.0);
            }
        };
        let click = |app: &mut App, key: &str| {
            app.update(|_, tx| tx.scroll_into_view(key));
            run(app);
            let (x, y) = app.find(key).unwrap_or_else(|| panic!("no {key}"));
            app.pointer_move(x, y);
            app.pointer_down(x, y);
            app.pointer_up(x, y);
            run(app);
        };
        let enter = |app: &mut App, words: &str, last: Key| {
            app.key(KeyEvent {
                key: Key::Text(words.into()),
                mods: Default::default(),
            });
            app.key(KeyEvent {
                key: last,
                mods: Default::default(),
            });
            run(app);
        };
        let height = |app: &App, key: &str| app.presented(key).unwrap().0[3];

        app.update(window::open);
        run(&mut app);
        click(&mut app, "app-tab-Navigation");
        click(&mut app, "number-app.wheel.speed");
        enter(&mut app, "1.6", Key::Enter);
        assert_eq!(app_settings::get(Set::WheelSpeed), 1.5, "on its steps");
        click(&mut app, "number-app.wheel.speed");
        enter(&mut app, "3", Key::Escape);
        assert_eq!(app_settings::get(Set::WheelSpeed), 1.5);
        assert!(app.state.app_settings.is_some(), "only the typing ended");
        click(&mut app, "app.wheel.speed");
        assert!(app_settings::get(Set::WheelSpeed) > 1.9, "its middle");

        // One that does nothing now takes nothing either.
        app.update(|c, _| app_settings::put(c, Set::Tooltips, 0.0));
        click(&mut app, "app-tab-Interface");
        let had = app_settings::get(Set::TipDelay);
        click(&mut app, "app.tips.delay");
        click(&mut app, "number-app.tips.delay");
        assert!(app.state.dock.typing.is_none());
        assert_eq!(app_settings::get(Set::TipDelay), had);
        app.update(window::close);
        run(&mut app);

        click(&mut app, "page-settings-closed");
        assert_eq!(height(&app, "weight"), ROW);
        click(&mut app, "number-weight");
        enter(&mut app, "3", Key::Enter);
        assert_eq!(app.state.paper().weight, 3.0);
        app.update(|c, _| c.undo());
        assert_ne!(app.state.paper().weight, 3.0, "one step to take back");
    }
}
