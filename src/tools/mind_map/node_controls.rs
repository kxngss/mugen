//! The bar of the picked node, the buttons that add to a node or fold it, and what those change.

use super::ACROSS;
use super::SHAPES;
use super::add;
use super::dark;
use super::is_node;
use super::layout::{Forest, along};
use super::mark;
use super::picked;
use super::shape;
use super::shape_mut;
use super::turn;
use crate::app::features;
use crate::app::features::Part::MindMaps;
use crate::canvas::Canvas;
use crate::commands::key_bindings::{self, Command};
use crate::interface::icons;
use crate::interface::icons::line_icon;
use crate::interface::motion::{LEAVE, Paced, SETTLE};
use crate::interface::panel_controls::{BIN, off, pressable};
use crate::interface::surfaces::card;
use crate::interface::theme::{CHART_DARK, CHART_LIGHT};
use crate::object::frame::View;
use crate::object::shape::{Look, ShapeBody, entry};
use crate::together;
use crate::tools::select::arrange::Action;
use crate::tools::{Tool, text as writing};
use rune::{Color, El, TextStyle, Transition, Tx, col, row};

/// The button that folds a branch, in window points, and how far it is from its node.
const KNOB: f32 = 18.0;
/// The button that adds a node, how far out it is beside one that folds, and up to where a node
/// counts as pointed at because of it.
const ADD: f32 = 22.0;
const AWAY: f32 = 35.0;
const REACH: f32 = 48.0;

/// What can be read on a fill.
fn over(fill: Color) -> Color {
    if fill.luminance() > 0.45 { Color::BLACK } else { Color::WHITE }
}

/// The node under the pointer, or whose buttons are.
fn hovered(c: &Canvas, view: &View, all: &Forest) -> Option<u64> {
    let at = c.hover?.map(f64::from);
    let list = c.objects();
    let within = |n: usize, reach: f64| {
        let object = &list[all.nodes[n].place];
        let [l, t, r, b] = view.rect(object.frame.bounds(0.0));
        let side = all.side(list, n);
        let (left, right) = (if side > 0.0 { 0.0 } else { reach }, if side < 0.0 { 0.0 } else { reach });
        c.reaches(object) && at[0] >= l - left && at[0] <= r + right && at[1] >= t && at[1] <= b
    };
    let nodes = || (0..all.nodes.len()).rev();
    let found = nodes().find(|n| within(*n, 0.0)).or_else(|| {
        nodes().find(|n| within(*n, f64::from(REACH) * view.zoom.min(1.0)))
    });
    found.map(|n| list[all.nodes[n].place].id)
}

/// What the bar of a node changes.
#[derive(Clone, Copy)]
pub(super) enum Change {
    Color(u32),
    Size(f64),
    Shape,
}

/// Changes how a node looks. A colour goes for all that hangs on it as well, but the middle, which
/// everything hangs on, has its own.
pub(super) fn change(c: &mut Canvas, id: u64, what: Change) {
    if together::barred(c) {
        return;
    }
    let list = c.objects().to_vec();
    let all = Forest::of(&list);
    let Some(&n) = all.at.get(&id) else {
        return;
    };
    let mut ids = vec![id];
    if matches!(what, Change::Color(_)) && all.nodes[n].parent.is_some() {
        ids = along(&list, &ids);
        ids.extend(all.nodes[n].branch.map(|branch| list[branch].id));
    }
    let next = list.iter().map(|o| {
        if o.locked || !ids.contains(&o.id) {
            return o.clone();
        }
        o.with(|o| {
            let Some(shape) = shape_mut(o) else {
                return;
            };
            match what {
                Change::Color(rgb) => {
                    shape.look.stroke_color = Some(rgb);
                    if !shape.entry.is_line() {
                        shape.look.color = Some(rgb);
                    }
                }
                Change::Size(by) => {
                    shape.look.text.size = (shape.look.text.size + by).clamp(9.0, 96.0);
                }
                Change::Shape => {
                    let at = SHAPES.iter().position(|name| *name == shape.entry.id);
                    let to = entry(SHAPES[at.map_or(0, |at| (at + 1) % SHAPES.len())]);
                    (shape.entry, shape.values) = (to, ShapeBody::new(to, Look::default()).values);
                }
            }
        })
    });
    let next = next.collect();
    if c.editing.is_some() {
        // It belongs to what is being written.
        c.try_objects(next);
    } else {
        c.commit_objects(next);
    }
}

fn delete(c: &mut Canvas, id: u64, tx: &mut Tx) {
    c.finish_editing();
    tx.blur();
    c.selection = vec![id];
    Action::Delete.run(c);
}

/// The bar for the picked node: everything that can be done with it, for the mouse. It keeps clear
/// of the map where there is room.
pub fn bar(c: &Canvas, viewport: (f32, f32)) -> Option<El> {
    const SIZE: [f32; 2] = [340.0, 84.0];
    const GAP: f32 = 12.0;
    let idle = c.tool() == Tool::Select && c.work.is_none() && !c.calm.focus;
    if !idle || !features::places::has("mind-bar") || together::only_looks(c) {
        return None;
    }
    let id = picked(c)?;
    let list = c.objects();
    let all = Forest::of(list);
    let &n = all.at.get(&id)?;
    let object = &list[all.nodes[n].place];
    let body = shape(object)?;
    let t = c.theme();
    let view = c.board_view();
    let [l, top, r, bottom] = view.rect(object.frame.bounds(0.0)).map(|v| v as f32);
    let shown = all.under(all.root(n)).into_iter().map(|n| &list[all.nodes[n].place]);
    let whole = shown.filter(|o| !o.veiled()).map(|o| o.frame.bounds(0.0));
    let [_, high, _, low] = view.rect(whole.reduce(crate::object::frame::join)?).map(|v| v as f32);
    let [left, highest, right, lowest] = crate::interface::layout::over_page(c, GAP, viewport);
    let x = ((l + r - SIZE[0]) / 2.0).clamp(left, (right - SIZE[0]).max(left));
    let above = (high - SIZE[1] - GAP).min(lowest - SIZE[1]).max(highest);
    let y = if above + SIZE[1] < top || above > bottom {
        above
    } else {
        (low + GAP).min(lowest - SIZE[1])
    };
    let parent = all.nodes[n].parent.map(|parent| list[all.nodes[parent].place].id);

    // They leave the field its focus, so one can go on writing.
    let kept = |button: El| {
        button
            .keyboard_focus_only()
            .preserve_focus_on_press(true)
            .center()
            .radius(8.0)
    };
    let label = |words: &'static str, size: f32| {
        rune::text(words).font(TextStyle::new(size, 540.0)).color(t.ink)
    };
    let wide = |key, name: &'static str, command: &str, after: Option<u64>, on: u64| {
        kept(pressable(key, name, t, move |c, tx| add(c, on, after, None, tx)))
            .help(name)
            .help_keys([command.to_owned()])
            .grow(1.0)
            .h(32.0)
            .gap(6.0)
            .px(8.0)
            .fill(t.highlight.alpha(0.07))
            .child(line_icon(icons::PLUS, 13.0, t.icon))
            .child(label(name, 12.5).truncate())
    };
    let small = |key, name: &'static str, does: fn(&mut Canvas, u64, &mut Tx)| {
        kept(pressable(key, name, t, move |c, tx| does(c, id, tx)))
            .help(name)
            .size(28.0, 28.0)
    };
    let locked = object.locked;
    let adds = row()
        .w_full()
        .gap(6.0)
        .child(wide("mind-add", tr!("mind.add_branch"), "Tab", None, id))
        .children(
            parent.map(|on| wide("mind-add-below", tr!("mind.add_below"), "Enter", Some(id), on)),
        );
    let colors = if dark(c) { CHART_DARK } else { CHART_LIGHT };
    let dots = colors.into_iter().take(6).enumerate().map(|(i, rgb)| {
        let on = body.look.color == Some(rgb);
        let name = tr!("mind.colour_n", n = i + 1);
        kept(pressable(format!("mind-colour-{i}"), name.clone(), t, move |c, _| {
            change(c, id, Change::Color(rgb));
        }))
        .role("radio")
        .checked(on)
        .help(name)
        .size(18.0, 18.0)
        .radius(9.0)
        .fill(Color::srgb(rgb))
        .border(if on { 2.0 } else { 1.0 }, if on { t.ink } else { t.highlight.alpha(0.18) })
    });
    let bears = !all.nodes[n].kids.is_empty();
    let folded = bears && mark(object).is_some_and(|mind| mind.folded);
    let fold = match folded {
        true => tr!("mind.expand_branch"),
        false => tr!("mind.collapse_branch"),
    };
    let looks = row()
        .w_full()
        .items_center()
        .child(off(
            small("mind-write", tr!("mind.edit_text"), |c, id, tx| {
                if c.editing.is_none() {
                    writing::edit(c, id, tx);
                }
            })
            .child(line_icon(icons::tool(Tool::Text), 16.0, t.icon)),
            locked,
        ))
        .child(off(
            small("mind-smaller", tr!("mind.smaller_text"), |c, id, _| {
                change(c, id, Change::Size(-3.0));
            })
            .child(label("A−", 12.0)),
            locked,
        ))
        .child(off(
            small("mind-larger", tr!("mind.larger_text"), |c, id, _| {
                change(c, id, Change::Size(3.0));
            })
            .child(label("A+", 14.0)),
            locked,
        ))
        .child(off(
            small("mind-shape", tr!("mind.change_shape"), |c, id, _| {
                change(c, id, Change::Shape);
            })
            .child(line_icon(icons::tool(Tool::Shapes), 16.0, t.icon)),
            locked,
        ))
        .child(rune::el().grow(1.0))
        .child(row().gap(5.0).role("radiogroup").label(tr!("mind.colour")).children(dots))
        .child(rune::el().grow(1.0))
        .child(off(
            small("mind-fold", fold, |c, id, tx| {
                c.finish_editing();
                tx.blur();
                turn(c, id);
            })
            .child(label(if folded { "+" } else { "−" }, 16.0)),
            !bears,
        ))
        .child(off(
            small("mind-delete", tr!("mind.delete_branch"), delete)
                .child(line_icon(BIN, 16.0, t.icon)),
            locked,
        ));
    Some(
        card("mind-bar", SIZE, 14.0, t)
            .absolute(x, y)
            .preserve_focus_on_press(true)
            .role("group")
            .label(tr!("settings.keys.mind_map"))
            .instant_changes()
            .transition(Transition::opacity().paced(SETTLE, LEAVE))
            .child(col().absolute(8.0, 8.0).w(SIZE[0] - 16.0).gap(8.0).child(adds).child(looks)),
    )
}

/// What lies over the nodes: where to write in an empty one, the `+` that hangs another on the
/// picked node and on the one under the pointer, and the buttons that fold branches, which say how
/// much is folded away.
pub fn knobs(c: &Canvas, view: &View) -> Vec<El> {
    let list = c.objects();
    if !list.iter().any(|o| is_node(o)) {
        return Vec::new();
    }
    let t = c.theme();
    let all = Forest::of(list);
    let ink = c.paper().ink(t);
    let picked = picked(c);
    let on = MindMaps.is_on();
    let adds = on
        && c.tool() == Tool::Select
        && c.work.is_none()
        && !c.calm.focus
        && !together::only_looks(c);
    // Further out, the buttons of one node would lie on the next.
    let hovered = if adds && view.zoom >= 0.6 { hovered(c, view, &all) } else { None };
    let mut over_all = Vec::new();
    for (n, node) in all.nodes.iter().enumerate() {
        let object = &list[node.place];
        if !c.shows(object) || !view.shows(object.frame.bounds(ACROSS)) {
            continue;
        }
        let id = object.id;
        let Some(body) = shape(object) else {
            continue;
        };
        let [w, h] = object.frame.size.map(|v| v / 2.0);
        let spot = |x: f64, y: f64| {
            view.point([object.frame.center[0] + x, object.frame.center[1] + y])
        };
        if body.words.is_empty() && adds {
            let size = (body.look.text.size * 0.85 * view.zoom) as f32;
            let [x, y] = spot(0.0, 0.0);
            over_all.push(
                row()
                    .key(format!("mind-empty-{id}"))
                    .absolute(x - 200.0, y - size)
                    .size(400.0, size * 2.0)
                    .center()
                    .instant_changes()
                    .transition(Transition::none())
                    .child(
                        rune::text(tr!("mind.type_here"))
                            .font(TextStyle::new(size, 460.0))
                            .color(ink.alpha(0.45)),
                    ),
            );
        }
        let near = picked == Some(id) || hovered == Some(id);
        let folded = !node.kids.is_empty() && mark(object).is_some_and(|mind| mind.folded);
        let color = body.look.stroke_color.map_or(ink, Color::srgb);
        let side = all.side(list, n);
        let scale = if picked == Some(id) { 1.0 } else { view.zoom.min(1.0) as f32 };
        let round = |button: El, [x, y]: [f32; 2], wide: f32, tall: f32| {
            button
                .absolute(x - wide / 2.0, y - tall / 2.0)
                .size(wide, tall)
                .center()
                .radius(tall / 2.0)
                .fill(color)
                .preserve_focus_on_press(true)
                .instant_changes()
                .transition(Transition::opacity().paced(SETTLE, LEAVE))
        };
        // What is folded away can always be brought back.
        let folds = !node.kids.is_empty() && (near && on || folded);
        if folds {
            let says = match folded {
                true => (all.under(n).len() - 1).to_string(),
                false => "−".to_owned(),
            };
            let name = if folded { tr!("mind.expand_branch") } else { tr!("mind.collapse_branch") };
            let [x, y] = spot(side * w, if side == 0.0 { h } else { 0.0 });
            let away = KNOB / 2.0 + 3.0;
            let at = if side == 0.0 { [x, y + away] } else { [x + side as f32 * away, y] };
            let button = pressable(format!("mind-{id}"), name, t, move |c, tx| {
                c.finish_editing();
                tx.blur();
                turn(c, id);
            });
            let wide = KNOB.max(says.len() as f32 * 7.0 + 8.0);
            over_all.push(
                round(button, at, wide, KNOB)
                    .help(name)
                    .help_keys(key_bindings::caps(Command::Fold))
                    .child(
                        rune::text(says)
                            .font(TextStyle::new(11.0, 700.0))
                            .color(over(color)),
                    ),
            );
        }
        if !adds || !near {
            continue;
        }
        for way in [-1.0, 1.0] {
            if side == -way {
                continue;
            }
            let [x, y] = spot(way * w, 0.0);
            // Past the button that folds.
            let away = if folds && side != 0.0 { AWAY } else { ADD / 2.0 + 6.0 };
            let at = [x + way as f32 * away * scale, y];
            let name = tr!("mind.add_branch");
            let key = format!("mind-add-{id}-{}", if way < 0.0 { "left" } else { "right" });
            let button = pressable(key, name, t, move |c, tx| add(c, id, None, Some(way), tx));
            let size = ADD * scale;
            over_all.push(
                round(button, at, size, size)
                    .help(name)
                    .help_keys(["Tab"])
                    .hover_scale(1.12)
                    .child(line_icon(icons::PLUS, 14.0 * scale, over(color))),
            );
        }
    }
    over_all
}
