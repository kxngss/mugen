//! Mind maps. A node is a shape and a branch a curve attached to two of them, and each only bears a
//! mark that says so. Everything else follows from how they hang together: `tidy` runs with every
//! change to a page and puts the nodes in their places, so what was done to them does not matter.

pub(crate) mod layout;
pub(crate) mod node_controls;

use crate::app::features::Part::MindMaps;
use crate::canvas::Canvas;
use crate::interface::theme::{CHART_DARK, CHART_LIGHT};
use crate::object::frame::Frame;
use crate::object::shape::{self, Bind, Fill, Head, Look, Mind, ShapeBody, entry};
use crate::object::{Body, Object, text};
use crate::together;
use crate::tools::{Tool, Work, text as writing};
use layout::{Forest, along, room, tidy};
use rune::{Key, KeyEvent, Mods, Tx};
use std::sync::Arc;

type P = [f64; 2];
type List = Vec<Arc<Object>>;

/// Between a node and the next one out.
const ACROSS: f64 = 56.0;
/// Between nodes one above the other, and between those around the middle.
const DOWN: f64 = 14.0;
const APART: f64 = 26.0;
/// Where words in a node break.
const WIDEST: f64 = 280.0;
const LEAST: P = [104.0, 38.0];
const LETTERS: f64 = 15.0;
const MIDDLE: f64 = 20.0;

/// Three nodes on their branches.
pub const ICON: [&str; 3] = [
    "M3 9.500h6a1 1 0 0 1 1 1v3a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1v-3a1 1 0 0 1 1-1z",
    "M10 12c4 0 2-7 6-7M10 12h6M10 12c4 0 2 7 6 7",
    "M17 3h4a1 1 0 0 1 1 1v2a1 1 0 0 1-1 1h-4a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1zM17 10h4a1 1 0 0 1 1 1v2a1 1 0 0 1-1 1h-4a1 1 0 0 1-1-1v-2a1 1 0 0 1 1-1zM17 17h4a1 1 0 0 1 1 1v2a1 1 0 0 1-1 1h-4a1 1 0 0 1-1-1v-2a1 1 0 0 1 1-1z",
];

fn shape(object: &Object) -> Option<&ShapeBody> {
    match &object.body {
        Body::Shape(shape) => Some(shape),
        _ => None,
    }
}

fn shape_mut(object: &mut Object) -> Option<&mut ShapeBody> {
    match &mut object.body {
        Body::Shape(shape) => Some(shape),
        _ => None,
    }
}

fn mark(object: &Object) -> Option<Mind> {
    shape(object)?.mind
}

pub fn is_node(object: &Object) -> bool {
    shape(object).is_some_and(|shape| shape.mind.is_some() && !shape.entry.is_line())
}

/// The node a dragged one would hang on if it were let go at a world point.
pub fn target(c: &Canvas, at: P) -> Option<Arc<Object>> {
    let [id] = c.selection[..] else {
        return None;
    };
    let list = c.objects();
    if !list.iter().any(|o| o.id == id && is_node(o)) {
        return None;
    }
    let own = along(list, &[id]);
    let found = list.iter().rev().find(|o| {
        is_node(o) && c.reaches(o) && !own.contains(&o.id) && o.frame.contains(at, 0.0)
    });
    found.cloned()
}

/// A line between two nodes, as strong as the outline of the outer one.
fn branch(from: &Object, to: &Object) -> Object {
    let own = shape(to).map(|shape| &shape.look);
    let look = Look {
        stroke_color: own.and_then(|own| own.stroke_color.or(own.color)),
        width: own.map_or(2.0, |own| own.width),
        head_start: Head::None,
        head_end: Head::None,
        gap: 0.0,
        ..Look::default()
    };
    let mut body = ShapeBody::new(entry("curve"), look);
    body.mind = Some(Mind::default());
    body.binds = [from, to].map(|node| {
        Some(Bind {
            object: node.id,
            at: None,
        })
    });
    // Until it is laid between them it is as long as nothing.
    body.points = vec![[0.0; 2]; 4];
    let mut line = Object::new(to.frame, Body::Shape(body));
    line.layer = to.layer;
    line
}

fn node(words: &str, look: Look, radius: f64, center: P) -> Object {
    let mut body = ShapeBody::new(entry("rounded"), look);
    (body.words, body.radius) = (words.to_owned(), radius);
    body.mind = Some(Mind::default());
    let frame = Frame {
        center,
        size: room(&body),
        ..Frame::default()
    };
    Object::new(frame, Body::Shape(body))
}

fn letters(size: f64, weight: f64) -> text::Look {
    text::Look {
        size,
        weight,
        padding: 8.0,
        ..Look::default().text
    }
}

/// The middle of a map.
fn middle(words: &str, center: P) -> Object {
    let look = Look {
        fill: Fill::Solid,
        fill_opacity: 10.0,
        text: letters(MIDDLE, 700.0),
        ..Look::default()
    };
    node(words, look, 14.0, center)
}

/// How the `i`th node around the middle looks. Those further out look like what they hang on.
fn tinted(i: usize, dark: bool) -> Look {
    let colors = if dark { CHART_DARK } else { CHART_LIGHT };
    let color = Some(colors[i % colors.len()]);
    Look {
        fill: Fill::Solid,
        color,
        fill_opacity: 14.0,
        stroke_color: color,
        text: letters(LETTERS, 500.0),
        ..Look::default()
    }
}

/// A map from the words of its nodes, the middle first, and which one each hangs on. It is around
/// no place in particular.
pub fn drawn(all: &[(String, usize)]) -> List {
    let mut nodes: Vec<Object> = Vec::new();
    let mut lines = Vec::new();
    let around = all.iter().skip(1).filter(|(_, on)| *on == 0).count();
    let mut count = 0;
    for (i, (words, on)) in all.iter().enumerate() {
        if i == 0 {
            nodes.push(middle(words, [0.0; 2]));
            continue;
        }
        let (look, side) = if *on == 0 {
            count += 1;
            // The first half goes to the right.
            (tinted(count - 1, false), if count * 2 <= around + 1 { 1.0 } else { -1.0 })
        } else {
            let own = shape(&nodes[*on]).map(|shape| shape.look.clone());
            (own.unwrap_or_default(), 1.0)
        };
        // Their order is all there is to know about how high they are.
        let own = node(words, look, 10.0, [side, i as f64]);
        lines.push(branch(&nodes[*on], &own));
        nodes.push(own);
    }
    let mut list: List = nodes.into_iter().chain(lines).map(Arc::new).collect();
    tidy(&mut list, &[]);
    shape::follow(&mut list, &[], |_| true);
    list
}

/// Puts the middle of a new map where one looks, and starts typing in it.
pub fn start(c: &mut Canvas, tx: &mut Tx) {
    c.finish_work();
    if together::barred(c) {
        return;
    }
    let [l, t, r, b] = c.world_view();
    let mut object = middle("", [(l + r) / 2.0, (t + b) / 2.0]);
    object.layer = c.stack().active;
    let id = object.id;
    c.set_tool(Tool::Select);
    let list = c.objects().iter().cloned().chain([Arc::new(object)]).collect();
    // On the page before it is written in: only what is there grows with its words.
    c.commit_objects(list);
    writing::edit(c, id, tx);
    c.say(tr!("mind.type_your_main_idea_then_click"));
}

/// The node that is selected alone, which the keys of a map are about.
fn picked(c: &Canvas) -> Option<u64> {
    let [id] = c.selection[..] else {
        return None;
    };
    let there = |o: &&Arc<Object>| o.id == id && is_node(o) && c.reaches(o);
    c.objects().iter().find(there).map(|o| o.id)
}

fn dark(c: &Canvas) -> bool {
    c.paper().ink(c.theme()).luminance() > 0.35
}

/// Hangs a new node on `on`, below `after` or else below all there are. `side` is where it goes at
/// the middle of a map. Whether there is one now.
fn grow(c: &mut Canvas, on: u64, after: Option<u64>, side: Option<f64>) -> bool {
    if together::barred(c) {
        return false;
    }
    let dark = dark(c);
    let list = c.objects().to_vec();
    let all = Forest::of(&list);
    let Some(&parent) = all.at.get(&on) else {
        return false;
    };
    let object = |n: usize| &list[all.nodes[n].place];
    let (from, kids) = (object(parent), &all.nodes[parent].kids);
    let after = after.and_then(|id| all.at.get(&id).copied());
    let x = from.frame.center[0];
    let lefts = kids.iter().filter(|kid| object(**kid).frame.center[0] < x).count();
    let side = match (all.side(&list, parent), after) {
        (0.0, None) if side.is_some() => side.unwrap_or(1.0),
        (0.0, Some(after)) if object(after).frame.center[0] < x => -1.0,
        (0.0, Some(_)) => 1.0,
        // A new one goes where there are fewer.
        (0.0, None) if lefts * 2 < kids.len() => -1.0,
        (0.0, None) => 1.0,
        (side, _) => side,
    };
    let y = match after {
        Some(after) => object(after).frame.center[1] + 1e-3,
        None => {
            let own = kids.iter().map(|kid| object(*kid).frame.center[1]);
            own.fold(from.frame.center[1], f64::max) + 1.0
        }
    };
    let model = match after.or(all.nodes[parent].parent.map(|_| parent)) {
        Some(model) => shape(object(model)),
        None => None,
    };
    let mut look = model.map_or_else(|| tinted(kids.len(), dark), |model| model.look.clone());
    if all.nodes[parent].parent.is_none() {
        let own = tinted(kids.len(), dark);
        (look.color, look.stroke_color) = (own.color, own.stroke_color);
    }
    let mut new = node("", look, model.map_or(10.0, |model| model.radius), [x, y]);
    if let (Some(model), Some(new)) = (model, shape_mut(&mut new)) {
        (new.entry, new.values) = (model.entry, model.values);
    }
    new.frame.center[0] = x + side * from.frame.size[0].max(1.0);
    new.layer = from.layer;
    let line = branch(from, &new);
    let id = new.id;
    let mut next: List = (list.iter())
        .map(|o| if o.id == on { opened(o) } else { o.clone() })
        .collect();
    next.extend([Arc::new(line), Arc::new(new)]);
    c.commit_objects(next);
    go(c, id);
    true
}

/// A node whose branch is not folded.
fn opened(object: &Arc<Object>) -> Arc<Object> {
    match mark(object) {
        Some(Mind { folded: true, .. }) => object.with(|o| {
            if let Some(mind) = shape_mut(o).and_then(|shape| shape.mind.as_mut()) {
                mind.folded = false;
            }
        }),
        _ => object.clone(),
    }
}

/// Selects a node and brings it into view if it is out of it.
fn go(c: &mut Canvas, id: u64) {
    c.selection = vec![id];
    let Some(frame) = c.objects().iter().find(|o| o.id == id).map(|o| o.frame) else {
        return;
    };
    let ([l, t, r, b], view) = (frame.bounds(ACROSS / 2.0), c.world_view());
    if l < view[0] || t < view[1] || r > view[2] || b > view[3] {
        c.look_at([l, t, r, b]);
    }
}

/// What a node leads to one step in a direction.
fn next(c: &Canvas, id: u64, way: [i8; 2]) -> Option<u64> {
    let list = c.objects();
    let all = Forest::of(list);
    let &n = all.at.get(&id)?;
    let object = |n: usize| &list[all.nodes[n].place];
    let shown = |n: &usize| c.reaches(object(*n));
    let own = object(n).frame.center;
    let near = |a: &usize, b: &usize| {
        let off = |n: &usize| (object(*n).frame.center[1] - own[1]).abs();
        off(a).total_cmp(&off(b))
    };
    let side = all.side(list, n);
    let out = f64::from(way[0]);
    let to = if out != 0.0 {
        if side == -out {
            all.nodes[n].parent
        } else {
            let kids = all.nodes[n].kids.iter().copied().filter(shown);
            let kids = kids.filter(|kid| all.side(list, *kid) == out);
            kids.min_by(near)
        }
    } else {
        let depth = |mut n: usize| {
            let mut depth = 0;
            while let Some(parent) = all.nodes[n].parent {
                (depth, n) = (depth + 1, parent);
            }
            depth
        };
        let (root, deep) = (all.root(n), depth(n));
        let level = all.under(root).into_iter().filter(shown);
        let level = level.filter(|m| depth(*m) == deep && all.side(list, *m) == side);
        let on = |m: &usize| (object(*m).frame.center[1] - own[1]) * f64::from(way[1]) > 0.0;
        level.filter(on).min_by(near)
    };
    to.map(|n| object(n).id)
}

/// The keys of a map, while one of its nodes is selected and nothing is typed.
pub fn press(c: &mut Canvas, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let busy = tx.focused().is_some() && tx.focus_visible();
    // Without mind maps a node is a shape like others.
    if busy || !MindMaps.is_on() || c.settings.is_some() || c.tool() != Tool::Select || !matches!(c.work, Work::None) {
        return false;
    }
    let Some(id) = picked(c) else {
        return false;
    };
    let way = match ev.key {
        Key::Left => Some([-1, 0]),
        Key::Right => Some([1, 0]),
        Key::Up => Some([0, -1]),
        Key::Down => Some([0, 1]),
        _ => None,
    };
    if let Some(way) = way.filter(|_| ev.mods == Mods::NONE) {
        if let Some(to) = next(c, id, way) {
            go(c, to);
        }
        return true;
    }
    match (&ev.key, ev.mods) {
        (Key::Tab, Mods::NONE) => add(c, id, None, None, tx),
        (Key::Enter, Mods::NONE) => {
            let all = Forest::of(c.objects());
            let parent = all.at.get(&id).and_then(|n| all.nodes[*n].parent);
            match parent.map(|parent| c.objects()[all.nodes[parent].place].id) {
                Some(parent) => add(c, parent, Some(id), None, tx),
                // Nothing stands beside the middle.
                None => add(c, id, None, None, tx),
            }
        }
        (Key::Text(typed), Mods::NONE | Mods::SHIFT)
            if typed.chars().all(|c| !c.is_control() && c != ' ') && !typed.is_empty() =>
        {
            let locked = c.selected().iter().any(|o| o.locked);
            if locked {
                return false;
            }
            writing::edit(c, id, tx);
            if let Some(editing) = &mut c.editing {
                // Undo brings back what it takes the place of.
                editing.edit.anchor = 0;
                editing.edit.insert(typed);
            }
        }
        _ => return false,
    }
    true
}

/// The keys that end typing in a node: Enter, and Tab, which goes on with one that hangs on it.
pub fn typing(c: &mut Canvas, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let id = c.editing.as_ref().map(|editing| editing.id);
    if c.tool() != Tool::Select || id.is_none() || picked(c) != id {
        return false;
    }
    match (&ev.key, ev.mods) {
        (Key::Enter, Mods::SHIFT) => {
            c.editing.iter_mut().for_each(|editing| editing.edit.insert("\n"));
        }
        (Key::Enter, Mods::NONE) => {
            c.finish_editing();
            tx.blur();
        }
        (Key::Tab, Mods::NONE) => {
            if let Some(id) = id {
                add(c, id, None, None, tx);
            }
        }
        _ => return false,
    }
    true
}

/// The node that takes over the selection once the picked one is deleted.
pub fn heir(c: &Canvas) -> Option<u64> {
    let id = picked(c)?;
    let all = Forest::of(c.objects());
    let parent = all.nodes[*all.at.get(&id)?].parent?;
    Some(c.objects()[all.nodes[parent].place].id)
}

fn bears(c: &Canvas, id: u64) -> bool {
    let line = |o: &Arc<Object>| {
        shape(o).is_some_and(|s| {
            s.mind.is_some() && s.entry.is_line() && s.binds[0].is_some_and(|bind| bind.object == id)
        })
    };
    c.objects().iter().any(line)
}

/// Whether there is a branch to fold or unfold.
pub fn folds(c: &Canvas) -> bool {
    picked(c).is_some_and(|id| bears(c, id))
}

/// Folds the branch of the picked node, or unfolds it.
pub fn fold(c: &mut Canvas) {
    if let Some(id) = picked(c) {
        turn(c, id);
    }
}

fn turn(c: &mut Canvas, id: u64) {
    c.finish_work();
    if together::barred(c) {
        return;
    }
    let next = c.objects().iter().map(|o| {
        if o.id != id {
            return o.clone();
        }
        o.with(|o| {
            if let Some(mind) = shape_mut(o).and_then(|shape| shape.mind.as_mut()) {
                mind.folded = !mind.folded;
            }
        })
    });
    let next = next.collect();
    c.commit_objects(next);
}

/// Hangs a new node on `on` and starts writing in it, so that nothing is ever left to look for.
fn add(c: &mut Canvas, on: u64, after: Option<u64>, side: Option<f64>, tx: &mut Tx) {
    c.finish_work();
    c.finish_editing();
    if grow(c, on, after, side)
        && let [id] = c.selection[..]
    {
        writing::edit(c, id, tx);
    }
}

/// A click on the node that was selected already writes in it.
pub fn again(c: &mut Canvas, tx: &mut Tx) {
    let free = |id: u64| c.objects().iter().any(|o| o.id == id && !o.locked);
    if let Some(id) = picked(c).filter(|id| free(*id)) {
        writing::edit(c, id, tx);
    }
}

/// The shapes a node goes through.
const SHAPES: [&str; 4] = ["rounded", "ellipse", "rect", "diamond"];

#[cfg(test)]
mod tests;
