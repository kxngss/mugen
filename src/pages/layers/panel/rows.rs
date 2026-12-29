//! Draws the rows of the layers panel: each layer, and the objects on an unfolded one.

use super::CARD;
use super::LINE;
use super::NAME;
use super::PAD;
use super::ROW;
use super::THUMB;
use super::WIDTH;
use super::fitted;
use super::highlight::{Over, hover};
use super::lettered;
use super::menu::open_menu;
use super::row_input::{
    SLOP, follow, lift, look, press, rename, row_key, row_keys, select, sheet_key, shift, toggle,
};
use super::settle;
use super::sized;
use super::stamp;
use crate::app_settings::Set;
use crate::canvas::Canvas;
use crate::interface::icons::line_icon;
use crate::interface::icons::{self, Icon};
use crate::interface::menu_parts::{button, tip};
use crate::interface::motion::{
    HOVER, LEAVE, PRESS, Paced, RELEASE, SETTLE, SETTLED, SHIFT, SLIDE,
};
use crate::interface::panel_controls::{CHEVRON, picked_fill, pressable};
use crate::interface::surfaces::words;
use crate::object::blend::Blend;
use crate::object::{self, Body, Object};
use crate::pages::layers::Layer;
use crate::pages::page_thumbnail;
use crate::tools::Tool;
use crate::tools::select::arrange::Action;
use rune::{
    Anim, Color, Drag, DragAutoScroll, El, FocusGroupAxis, Key, KeyEvent, PointerPress, ScrollSpec,
    Shadow, TextStyle, Transition, Tx, col, el, memo, row, text, text_input,
};
use std::f32::consts::{FRAC_PI_2, PI};
use std::hash::Hash;
use std::sync::Arc;

// Lucide (ISC): eye, eye-closed, focus, and its lock standing open.
pub(super) const EYE: Icon = &[
    "M2.06 12.35a1 1 0 0 1 0-.7 10.75 10.75 0 0 1 19.88 0 1 1 0 0 1 0 .7 10.75 10.75 0 0 1-19.88 0",
    "M15 12a3 3 0 1 1-6 0 3 3 0 0 1 6 0Z",
];
pub(super) const SHUT: Icon =
    &["M15 18l-.72-3.25M2 8a10.65 10.65 0 0 0 20 0M20 15l-1.73-2.05M4 15l1.73-2.05M9 18l.72-3.25"];

const OPEN: Icon = &[
    "M5 11h14a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-7a2 2 0 0 1 2-2z",
    "M7 11V7a5 5 0 0 1 9.9-1",
];

/// How far everything on the page reaches, in bits, for what depends on it.
type Extent = Option<[u64; 4]>;

/// What objects are listed together as.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Sort {
    Strokes,
    Texts,
    Shapes,
    Images,
    Tables,
    Charts,
    Formulas,
    Graphs,
    Sounds,
}

impl Sort {
    pub(super) fn of(o: &Object) -> Self {
        match &o.body {
            Body::Ink { .. } => Self::Strokes,
            Body::Text(_) => Self::Texts,
            Body::Shape(_) => Self::Shapes,
            Body::Image(_) => Self::Images,
            Body::Data(body) if body.is_table() => Self::Tables,
            Body::Data(_) => Self::Charts,
            Body::Math(_) => Self::Formulas,
            Body::Graph(_) => Self::Graphs,
            Body::Audio(_) => Self::Sounds,
        }
    }

    fn icon(self) -> Icon {
        icons::tool(match self {
            Self::Strokes => Tool::Pencil,
            Self::Texts => Tool::Text,
            Self::Shapes => Tool::Shapes,
            Self::Images => Tool::Image,
            Self::Tables | Self::Charts => Tool::Data,
            Self::Formulas | Self::Graphs => Tool::Math,
            Self::Sounds => Tool::Audio,
        })
    }
}

/// A line under an unfolded layer.
pub(super) enum Line<'a> {
    /// Several of a sort, and whether they are listed under it.
    Sort(Sort, usize, bool),
    /// An object, and whether it is listed under its sort.
    Object(&'a Arc<Object>, bool),
}

/// What an unfolded layer lists, the topmost first: what there are several of together, where the
/// topmost of them is.
pub(super) fn lines(c: &Canvas, id: u64) -> Vec<Line<'_>> {
    let mut sorts: Vec<(Sort, Vec<&Arc<Object>>)> = Vec::new();
    for o in c.stack().on(c.objects(), id).iter().rev() {
        let sort = Sort::of(o);
        match sorts.iter_mut().find(|(other, _)| *other == sort) {
            Some((_, all)) => all.push(o),
            None => sorts.push((sort, vec![o])),
        }
    }
    let mut lines = Vec::new();
    for (sort, all) in sorts {
        let several = all.len() > 1;
        let open = !several || c.layers.listed.contains(&(id, sort));
        if several {
            lines.push(Line::Sort(sort, all.len(), open));
        }
        if open {
            lines.extend(all.into_iter().map(|o| Line::Object(o, several)));
        }
    }
    lines
}

/// How much room each layer takes in the list, the top one first.
pub(super) fn blocks(c: &Canvas) -> Vec<(u64, f32)> {
    let stack = c.stack();
    let tall = |layer: &Layer| {
        let lines = if c.layers.unfolded.contains(&layer.id) {
            lines(c, layer.id).len()
        } else {
            0
        };
        (layer.id, sized(c, ROW) + sized(c, LINE) * lines as f32)
    };
    stack.all.iter().rev().map(tall).collect()
}

/// The layers, the top one first, `height` of them in sight.
pub(super) fn list(c: &Canvas, height: f32) -> El {
    let t = c.theme();
    let panel = &c.layers;
    let width = sized(c, WIDTH) - 2.0 * sized(c, PAD);
    let blocks = blocks(c);
    let all: f32 = blocks.iter().map(|(_, h)| h).sum();
    let mut y = 0.0;
    let mut rows = Vec::new();
    let mut lit = 0.0;
    // The pictures are of the page as it was before a change under way.
    let extent = object::extent(&c.page().objects).map(|e| e.map(f64::to_bits));
    for (i, (id, tall)) in blocks.iter().enumerate() {
        let Some(layer) = c.stack().get(*id) else {
            continue;
        };
        // The others step aside for the lifted one.
        let to = match &panel.lift {
            Some(l) if l.id == *id => y + l.dy(panel.scroll).clamp(-y, all - y - tall),
            Some(l) if l.from < i && i <= l.to => y - blocks[l.from].1,
            Some(l) if l.to <= i && i < l.from => y + blocks[l.from].1,
            _ => y,
        };
        if *id == c.stack().active {
            lit = to;
        }
        rows.push(block(c, layer, to, [width, *tall], height, extent));
        y += tall;
    }
    let lifted = (panel.lift.as_ref()).is_some_and(|l| l.id == c.stack().active);
    col()
        .key("layer-list")
        .size(sized(c, WIDTH), height.max(0.0))
        .px(sized(c, PAD))
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .scroll_edge_fade(14.0)
        .scroll_drag_auto_scroll(DragAutoScroll::new(40.0, 800.0).on_pointer_drag(true))
        .on_scroll_offset_state(|c: &mut Canvas, pos, tx: &mut Tx| {
            // Only the objects in sight are drawn, so new ones come in as it scrolls.
            let line = |at: f32| (at / sized(c, LINE)) as i32;
            let same = line(pos.offset[1]) == line(c.layers.scroll);
            c.layers.scroll = pos.offset[1];
            if c.layers.lift.is_some() {
                follow(c);
            } else if same || c.layers.unfolded.is_empty() {
                tx.live_only();
            }
        })
        .child(
            el().key("layer-rows")
                .role("list")
                .label(tr!("layers.panel.layers_the_top_one_first"))
                .focus_group()
                .focus_group_axis(FocusGroupAxis::Vertical)
                .focus_group_active(sheet_key(c.stack().active))
                .size(width, all)
                .child(
                    // One light that glides to the active layer, as in the pages bar.
                    el().key("layer-light")
                        .absolute(0.0, 0.0)
                        .size(width, sized(c, CARD))
                        .radius(sized(c, 11.0))
                        .fill(t.selected.alpha(0.55))
                        .opacity(if lifted { 0.0 } else { 1.0 })
                        .offset(0.0, (sized(c, ROW) - sized(c, CARD)) / 2.0 + lit)
                        .offset_motion(SHIFT)
                        .pixel_snap_offset(false)
                        .a11y_hidden(),
                )
                .children(rows),
        )
}

/// How a layer looks, unless that is as usual.
fn styled(layer: &Layer) -> Option<String> {
    let blend = (layer.blend != Blend::Normal).then(|| layer.blend.name().to_owned());
    let clear = (layer.opacity < 100.0).then(|| format!("{:.0}%", layer.opacity));
    let parts: Vec<String> = blend.into_iter().chain(clear).collect();
    (!parts.is_empty()).then(|| parts.join(" · "))
}

/// The same with how much is on it, for who cannot see that.
fn about(layer: &Layer, count: usize) -> String {
    let count = match count {
        0 => tr!("layers.panel.empty").to_owned(),
        1 => tr!("layers.panel.1_object").to_owned(),
        n => tr!("layers.panel.n_objects", n = n),
    };
    styled(layer).map_or(count.clone(), |look| format!("{look}, {count}"))
}

/// A layer in the list, with the objects on it while it is unfolded. `y` is where it goes, and
/// `sight` how much of the list can be seen.
fn block(
    c: &Canvas,
    layer: &Layer,
    y: f32,
    [width, tall]: [f32; 2],
    sight: f32,
    extent: Extent,
) -> El {
    let t = c.theme();
    let id = layer.id;
    let lifted = c.layers.lift.as_ref().is_some_and(|l| l.id == id);
    let own = c.stack().on(c.objects(), id);
    let unfolded = c.layers.unfolded.contains(&id);
    let first = ((c.layers.scroll - y - sized(c, ROW)) / sized(c, LINE) - 2.0).max(0.0) as usize;
    let count = (sight / sized(c, LINE)) as usize + 5;
    let all = if unfolded { lines(c, id) } else { Vec::new() };
    let shown = all.iter().enumerate().skip(first).take(count);
    let body = el()
        .size(width, 0.0)
        .animated_height(tall - sized(c, ROW), SHIFT)
        .clip_x()
        .children(shown.map(|(i, one)| {
            let (line, inset) = match *one {
                Line::Sort(sort, count, open) => (heading(c, id, sort, count, open), 20.0),
                Line::Object(o, false) => (line(c, layer, o), 20.0),
                Line::Object(o, true) => (line(c, layer, o), 32.0),
            };
            line.absolute(sized(c, inset), 0.0)
                .size(width - sized(c, inset), sized(c, LINE) - 2.0)
                .offset(0.0, sized(c, LINE) * i as f32)
                .offset_motion(SHIFT)
                .pixel_snap_offset(false)
                .px(sized(c, 6.0))
                .gap(sized(c, 9.0))
                .radius(sized(c, 8.0))
                .transition(Transition::opacity().paced(HOVER, LEAVE))
        }))
        .children((unfolded && !own.is_empty()).then(|| {
            // What hangs from the layer.
            el().absolute(sized(c, 11.0), 0.0)
                .size(1.0, tall - sized(c, ROW) - sized(c, LINE) / 2.0)
                .fill(t.highlight.alpha(0.10))
        }));
    let mut block = col()
        .key(row_key(id))
        .absolute(0.0, 0.0)
        .size(width, tall)
        .offset(0.0, y)
        .offset_motion(if lifted { Anim::INSTANT } else { SHIFT.into() })
        .pixel_snap_offset(false)
        .transition(
            Transition::offset(0.0, -8.0)
                .combined(Transition::opacity())
                .paced(SETTLE.of(Set::Sidebar), SETTLED),
        )
        .child(
            el().size(width, sized(c, ROW))
                .center()
                .child(card(c, layer, own, extent, width)),
        )
        .child(body);
    if lifted {
        block = block.raise();
    }
    block
}

/// The row of a layer itself.
fn card(c: &Canvas, layer: &Layer, own: &[Arc<Object>], extent: Extent, width: f32) -> El {
    let t = c.theme();
    let id = layer.id;
    let lifted = c.layers.lift.as_ref().is_some_and(|l| l.id == id);
    let active = id == c.stack().active;
    let seen = c.sees(layer);
    let unfolded = c.layers.unfolded.contains(&id);
    let mut card = row()
        .size(width, sized(c, CARD))
        .items_center()
        .pl(sized(c, 2.0))
        .pr(sized(c, 4.0))
        .radius(sized(c, 11.0))
        .hover_group();
    card = if lifted {
        // Lifted off the list: opaque, so the rows it passes do not show through.
        card.fill(t.surface)
            .border(1.0, t.rim_cool.alpha(0.46))
            .box_shadow(Shadow {
                x: 0.0,
                y: 10.0,
                blur: 24.0,
                spread: 0.0,
                color: t.shadow.alpha(0.6),
                inset: false,
            })
            .scale(1.02)
            .scale_motion(HOVER)
    } else {
        let marked = c.layers.picked.contains(&id) && !active;
        card.fill(t.selected.alpha(if marked { 0.32 } else { 0.0 }))
            .hover_fill(if marked {
                t.selected.alpha(0.42)
            } else {
                t.highlight.alpha(0.045)
            })
            .hover_motion(HOVER, LEAVE)
    };
    let small = |key: String, name: String, icon: Icon, color: Color| {
        pressable(key, name, t, |_, _| {})
            .focus_group_item(false)
            .size(sized(c, 24.0), sized(c, 28.0))
            .center()
            .radius(sized(c, 8.0))
            .press_scale(0.88)
            .press_motion(PRESS, RELEASE)
            .child(line_icon(icon, sized(c, 15.0), color))
    };
    let chevron = if own.is_empty() {
        el().size(sized(c, 18.0), sized(c, 28.0))
    } else {
        let what = if unfolded {
            tr!("layers.panel.fold")
        } else {
            tr!("layers.panel.unfold")
        };
        pressable(
            format!("unfold-{id}"),
            format!("{what} {}", layer.name),
            t,
            move |c, _| toggle(&mut c.layers.unfolded, id),
        )
        .focus_group_item(false)
        .expanded(unfolded)
        .size(sized(c, 18.0), sized(c, 28.0))
        .center()
        .radius(sized(c, 7.0))
        .group_opacity(if unfolded { 0.9 } else { 0.4 }, 0.9)
        .child(
            line_icon(CHEVRON, sized(c, 12.0), t.icon)
                .rotate(if unfolded { 0.0 } else { -PI / 2.0 })
                .rotate_motion(SLIDE),
        )
    };
    let thumb = THUMB.map(|v| sized(c, v));
    let sheet = el()
        .size(thumb[0], thumb[1])
        .opacity(match (seen, active) {
            (false, _) => 0.35,
            (true, true) => 1.0,
            (true, false) => 0.8,
        })
        .opacity_motion(HOVER)
        .child(memo(
            format!("sheet-thumb-{id}"),
            (
                stamp(c.stack().on(&c.page().objects, id)),
                extent,
                c.paper().color,
                c.paper().sheet().map(|s| s.map(f64::to_bits)),
                thumb.map(f32::to_bits),
            ),
            || page_thumbnail::thumbnail(c.page(), thumb, Some(id), t),
        ));
    card = card.child(chevron);
    if c.layers.rename == Some(id) {
        let empty = c.layers.draft.text.trim().is_empty();
        return card.gap(sized(c, 6.0)).child(sheet).child(
            text_input(&c.layers.draft, TextStyle::new(lettered(c, 13.5), 450.0))
                .single_line()
                .key(NAME)
                .label(tr!("layers.panel.layer_name"))
                .required(true)
                .invalid(empty)
                .grow(1.0)
                .shrink()
                .h(sized(c, 30.0))
                .padding(sized(c, 6.0))
                .ml(sized(c, 2.0))
                .radius(sized(c, 8.0))
                .color(t.ink)
                .fill(t.canvas)
                .border(1.0, if empty { t.danger } else { t.focus })
                .on_edit(|c: &mut Canvas| &mut c.layers.draft)
                .on_submit(move |c: &mut Canvas, tx: &mut Tx| {
                    settle(c);
                    tx.focus(sheet_key(id), true);
                })
                .on_key_preview(move |c: &mut Canvas, ev: &KeyEvent, tx: &mut Tx| {
                    let escape = ev.key == Key::Escape;
                    if escape {
                        c.layers.rename = None;
                        tx.focus(sheet_key(id), true);
                    }
                    escape
                })
                .on_focus_change(move |c: &mut Canvas, focused, _: &mut Tx| {
                    if !focused && c.layers.rename == Some(id) {
                        settle(c);
                    }
                }),
        );
    }
    let n = c.stack().all.len();
    let at = c.stack().at(id).map_or(0, |at| n - 1 - at);
    let mut name = button(sheet_key(id), layer.name.clone(), t, move |c, tx| {
        press(c, id, tx)
    })
    .checked(active)
    .a11y_value(about(layer, own.len()))
    .grow(1.0)
    .shrink()
    .h(sized(c, CARD))
    .radius(sized(c, 12.0))
    .justify_start()
    .px(0.0)
    .gap(sized(c, 9.0))
    .hover_fill(Color::TRANSPARENT)
    .press_fill(Color::TRANSPARENT)
    .press_scale(0.985)
    .click_slop(SLOP)
    // A finger's vertical swipe scrolls the list; only a mouse or pen reorders.
    .touch_drag_axis(true)
    .child(sheet)
    .child(
        col()
            .grow(1.0)
            .shrink()
            .child(
                text(layer.name.clone())
                    .font(TextStyle::new(
                        lettered(c, 13.0),
                        if active { 540.0 } else { 460.0 },
                    ))
                    .color(match (seen, active) {
                        (false, _) => t.quiet,
                        (true, true) => t.ink,
                        (true, false) => t.icon,
                    })
                    .group_color(t.ink)
                    .truncate(),
            )
            .children(styled(layer).map(|look| {
                text(look)
                    .font(TextStyle::new(lettered(c, 10.5), 470.0).features("'tnum' 1"))
                    .color(t.readout.alpha(if active { 0.8 } else { 0.55 }))
                    .truncate()
            })),
    )
    .on_hover_change(move |c: &mut Canvas, inside, _: &mut Tx| hover(c, Over::Layer(id), inside))
    .on_secondary_press(move |c: &mut Canvas, p: PointerPress, tx: &mut Tx| {
        if !crate::pages::layers::picked(c).contains(&id) {
            c.layers.picked.clear();
            c.set_layer(id);
        }
        open_menu(c, [p.x, p.y], tx);
    })
    .on_double_press(move |c: &mut Canvas, tx: &mut Tx| {
        c.set_layer(id);
        rename(c, tx);
    })
    .on_drag(move |c: &mut Canvas, d: &mut Drag, tx: &mut Tx| lift(c, id, d, tx))
    .on_key(move |c: &mut Canvas, ev: &KeyEvent, tx: &mut Tx| row_keys(c, id, ev, tx));
    // Assistive tech has no Alt+arrows: offer the same moves, minus the impossible one.
    for (works, key, words, up) in [
        (at > 0, "move-up", tr!("sidebar.move_up"), true),
        (at + 1 < n, "move-down", tr!("sidebar.move_down"), false),
    ] {
        if works {
            name = name.a11y_action(key, words, move |c: &mut Canvas, tx: &mut Tx| {
                c.set_layer(id);
                shift(c, up, tx);
            });
        }
    }
    let locked = layer.locked;
    let lock = small(
        format!("lock-{id}"),
        tr!("layers.panel.lock_name", name = layer.name),
        if locked {
            icons::action(Action::Lock)
        } else {
            OPEN
        },
        if locked { t.ink } else { t.icon },
    )
    .checked(locked)
    .group_opacity(if locked { 0.9 } else { 0.0 }, 0.9)
    .on_press(move |c: &mut Canvas, _: &mut Tx| {
        crate::pages::layers::change(c, id, |layer| layer.locked = !layer.locked);
    });
    let what = if locked {
        tr!("layers.panel.unlock")
    } else {
        tr!("layers.panel.lock")
    };
    let hidden = layer.hidden;
    let eye = small(
        format!("eye-{id}"),
        tr!("settings.builder.show_name", name = layer.name),
        if hidden { SHUT } else { EYE },
        if hidden { t.quiet } else { t.icon },
    )
    .checked(!hidden)
    .group_opacity(if active || hidden { 0.8 } else { 0.0 }, 1.0)
    .on_press(move |c: &mut Canvas, tx: &mut Tx| look(c, id, tx));
    let seeing = if hidden {
        tr!("export.window.show")
    } else {
        tr!("layers.panel.hide_with_alt_show_only_this_layer")
    };
    card.child(name.ml(sized(c, 2.0)))
        .child(tip(lock, what, Vec::new()))
        .child(tip(eye, seeing, Vec::new()))
}

/// What an object is called: its first words, or else what it is.
pub(super) fn called(o: &Object) -> String {
    let written = match &o.body {
        Body::Text(body) => &*body.words,
        Body::Shape(body) => &*body.words,
        Body::Math(body) => &*body.source,
        Body::Graph(body) => &*body.source,
        Body::Audio(body) => &*body.sound.name,
        _ => "",
    };
    if let Some(line) = written.lines().map(str::trim).find(|line| !line.is_empty()) {
        return line.chars().take(60).collect();
    }
    match &o.body {
        Body::Ink { .. } => tr!("tools.stroke"),
        Body::Text(_) => tr!("settings.text"),
        Body::Shape(body) => body.entry.name,
        Body::Image(_) => tr!("settings.image"),
        Body::Data(body) if body.is_table() => tr!("settings.gallery.table"),
        Body::Data(_) => tr!("layers.panel.chart"),
        Body::Math(_) => tr!("tools.formula"),
        Body::Graph(_) => tr!("paper.graph"),
        Body::Audio(_) => tr!("settings.audio"),
    }
    .to_owned()
}

/// Several objects of a sort on an unfolded layer. A press lists them.
fn heading(c: &Canvas, layer: u64, sort: Sort, count: usize, open: bool) -> El {
    let t = c.theme();
    let name = format!("{sort:?}");
    pressable(
        format!("sort-{layer}-{name}"),
        name.clone(),
        t,
        move |c, _| toggle(&mut c.layers.listed, (layer, sort)),
    )
    .expanded(open)
    .a11y_value(count.to_string())
    .hover_group()
    .on_key(move |c: &mut Canvas, ev: &KeyEvent, _: &mut Tx| {
        let turns = ev.key == if open { Key::Left } else { Key::Right };
        if turns {
            toggle(&mut c.layers.listed, (layer, sort));
        }
        turns
    })
    .on_hover_change(move |c: &mut Canvas, inside, _: &mut Tx| {
        hover(c, Over::Sort(layer, sort), inside);
    })
    .child(
        // As wide as the pictures, so that the names are in line.
        row()
            .w(sized(c, 30.0))
            .items_center()
            .justify_between()
            .child(
                line_icon(CHEVRON, sized(c, 11.0), t.icon)
                    .rotate(if open { 0.0 } else { -FRAC_PI_2 })
                    .rotate_motion(SLIDE)
                    .group_opacity(if open { 0.9 } else { 0.5 }, 0.9),
            )
            .child(line_icon(sort.icon(), sized(c, 14.0), t.icon)),
    )
    .child(
        words(name, lettered(c, 12.0), t.icon)
            .grow(1.0)
            .shrink()
            .truncate(),
    )
    .child(words(
        count.to_string(),
        lettered(c, 11.0),
        t.readout.alpha(0.55),
    ))
}

/// An object on an unfolded layer.
fn line(c: &Canvas, layer: &Layer, o: &Arc<Object>) -> El {
    let t = c.theme();
    let id = o.id;
    let selected = c.selection.contains(&id);
    let reached = c.reaches(o);
    let ink = c.paper().ink(t);
    let fill = c.paper().fill(t);
    let small = [30.0, 20.0].map(|v| sized(c, v));
    let picture = memo(
        format!("thing-thumb-{id}"),
        (
            [o.rev, object::graph::plot::made()],
            c.paper().color,
            small.map(f32::to_bits),
        ),
        || {
            let own = std::slice::from_ref(o);
            let view = fitted(own, small.map(f64::from));
            el().size(small[0], small[1])
                .clip_rounded(4.0)
                .fill(fill)
                .children(
                    view.map(|view| page_thumbnail::pictured(own, &view, ink))
                        .into_iter()
                        .flatten(),
                )
        },
    );
    let name = called(o);
    let press = pressable(format!("thing-{id}"), name.clone(), t, move |c, tx| {
        select(c, id, tx)
    })
    .role("option")
    .checked(selected)
    .on_hover_change(move |c: &mut Canvas, inside, _: &mut Tx| hover(c, Over::Object(id), inside))
    .child(
        el().opacity(if reached { 1.0 } else { 0.45 })
            .child(picture),
    )
    .child(
        words(
            name,
            lettered(c, 12.0),
            match (selected, reached) {
                (true, _) => t.ink,
                (false, true) => t.icon,
                (false, false) => t.quiet,
            },
        )
        .grow(1.0)
        .shrink()
        .truncate(),
    )
    .children(
        (o.locked && !layer.locked).then(|| line_icon(icons::action(Action::Lock), 12.0, t.quiet)),
    );
    if selected {
        press.fill(picked_fill(t)[0])
    } else {
        press
    }
}
