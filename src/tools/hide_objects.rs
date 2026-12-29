//! Hiding things behind a small marker, for quizzes and for explaining step by step. A press on
//! the marker shows them, and dragging it takes them along. Layers have nothing to do with it.

use crate::canvas::Canvas;
use crate::interface::panel_controls::pressable;
use crate::object::frame::{Frame, View, join};
use crate::object::shape::{self, Fill, ShapeBody};
use crate::object::{Body, Object, Veil, fresh};
use crate::together;
use rune::{Color, Drag, El, Key, KeyEvent, LineCap, Phase, Shape, Tx, el};
use std::sync::Arc;

type List = Vec<Arc<Object>>;

/// The marker in board points.
const SIZE: [f64; 2] = [48.0, 26.0];
const BACK: u32 = 0x4c5564;
/// How far the pointer may stray before a press on it is a drag.
const SLOP: f32 = 4.0;

/// The sets of hidden things of a list: which one, whether it is hidden, and the box around it.
fn sets<'a>(all: impl Iterator<Item = &'a Arc<Object>>) -> Vec<(Veil, [f64; 4])> {
    let mut sets: Vec<(Veil, [f64; 4])> = Vec::new();
    for object in all {
        let Some(veil) = object.veil else {
            continue;
        };
        let own = object.frame.bounds(0.0);
        match sets.iter_mut().find(|(known, _)| *known == veil) {
            Some((_, around)) => *around = join(*around, own),
            None => sets.push((veil, own)),
        }
    }
    sets
}

fn middle([l, t, r, b]: [f64; 4]) -> [f64; 2] {
    [(l + r) / 2.0, (t + b) / 2.0]
}

/// A list as it shows: with a marker in place of each hidden set, and without folded branches.
pub fn covered(mut list: List) -> List {
    list.retain(|o| !o.folded());
    if !list.iter().any(|o| o.marked()) {
        return list;
    }
    let mut left = sets(list.iter().filter(|o| o.marked()));
    let mut all = List::new();
    for object in list {
        let Some(veil) = object.veil.filter(|veil| veil.shut) else {
            all.push(object);
            continue;
        };
        // The marker lies where the first of them does.
        if let Some(at) = left.iter().position(|(known, _)| *known == veil) {
            let (_, around) = left.swap_remove(at);
            all.push(Arc::new(marker(middle(around), object.layer)));
        }
    }
    all
}

/// The marker as an object, for what is no board one can press on.
fn marker(center: [f64; 2], layer: u64) -> Object {
    let mut look = shape::Look {
        fill: Fill::Solid,
        color: Some(BACK),
        stroke: false,
        ..shape::Look::default()
    };
    (look.text.color, look.text.weight, look.text.padding) = (Some(0xffffff), 800.0, 0.0);
    let mut body = ShapeBody::new(shape::entry("capsule"), look);
    body.words = "•••".into();
    let frame = Frame {
        center,
        size: SIZE,
        ..Frame::default()
    };
    Object {
        layer,
        ..Object::new(frame, Body::Shape(body))
    }
}

pub fn works(c: &Canvas) -> bool {
    c.selected().iter().any(|o| !o.locked)
}

fn change(c: &mut Canvas, takes: impl Fn(&Object) -> bool, veil: Option<Veil>) {
    let next = c.objects().iter().map(|o| {
        if takes(o) { o.with(|o| o.veil = veil) } else { o.clone() }
    });
    let next = next.collect();
    c.commit_objects(next);
}

/// Hides everything selected behind one marker.
pub fn hide(c: &mut Canvas) {
    if !works(c) || together::barred(c) {
        return;
    }
    c.finish_work();
    let ids = std::mem::take(&mut c.selection);
    let veil = Veil {
        set: fresh(),
        shut: true,
    };
    change(c, |o| ids.contains(&o.id) && !o.locked, Some(veil));
}

/// Shows what a marker hides. The marker is gone then.
fn reveal(c: &mut Canvas, veil: Veil) {
    if together::barred(c) {
        return;
    }
    c.finish_work();
    change(c, |o| o.veil == Some(veil), None);
}

/// The page with a marker moved, and what it hides with it.
fn shifted(c: &Canvas, veil: Veil, by: [f64; 2]) -> List {
    let own = |o: &Object| o.veil == Some(veil);
    let ids: Vec<u64> = c.objects().iter().filter(|o| own(o)).map(|o| o.id).collect();
    let next = c.objects().iter().map(|o| {
        if !own(o) {
            return o.clone();
        }
        o.with(|o| {
            (0..2).for_each(|i| o.frame.center[i] += by[i]);
            shape::detach(o, &ids);
        })
    });
    next.collect()
}

fn drag(c: &mut Canvas, veil: Veil, drag: &mut Drag) {
    match drag.phase {
        Phase::Down => c.finish_work(),
        Phase::Move => {
            let [x, y] = drag.data_xy();
            let still = [x, y] == [0.0; 2] && drag.dx.hypot(drag.dy) <= SLOP;
            if still || together::barred(c) {
                return;
            }
            let by = [drag.dx - x, drag.dy - y].map(|v| f64::from(v) / c.zoom());
            drag.set_data_xy([drag.dx, drag.dy]);
            let list = shifted(c, veil, by);
            c.try_objects(list);
        }
        Phase::Up if drag.cancelled() => c.drop_objects(),
        Phase::Up => c.settle_objects(),
    }
}

/// The arrow keys move the marker the keyboard is on.
fn nudge(c: &mut Canvas, veil: Veil, key: &KeyEvent) -> bool {
    let way = match key.key {
        Key::Left => [-1.0, 0.0],
        Key::Right => [1.0, 0.0],
        Key::Up => [0.0, -1.0],
        Key::Down => [0.0, 1.0],
        _ => return false,
    };
    if !together::barred(c) {
        let set = &c.kit.now.select;
        let step = if key.mods.shift { set.big_nudge } else { set.nudge };
        let list = shifted(c, veil, way.map(|v| v * step));
        c.commit_objects(list);
    }
    true
}

/// The markers on the page, which are buttons.
pub fn markers(c: &Canvas, view: &View) -> Vec<El> {
    let t = c.theme();
    // Those on hidden layers do not show, markers and all.
    let on_layer = |o: &&Arc<Object>| c.stack().get(o.layer).is_none_or(|layer| c.sees(layer));
    let sets = sets(c.objects().iter().filter(on_layer).filter(|o| o.marked()));
    let places = sets.into_iter().filter(|(_, around)| view.shows(*around));
    places
        .map(|(veil, around)| {
            // As large as on paper, but never too small to hit.
            let zoom = view.zoom.clamp(0.7, 3.0) as f32;
            let [w, h] = SIZE.map(|v| v as f32 * zoom);
            let [x, y] = view.point(middle(around));
            let dots = [-1.0, 0.0, 1.0].iter().fold(Shape::new(), |shape, i| {
                let at = [w / 2.0 + i * 8.0 * zoom, h / 2.0];
                shape.segment(at, at, 4.5 * zoom, LineCap::Round, Color::WHITE)
            });
            let name = tr!("tools.veil.show_what_is_hidden_here");
            pressable(format!("veil-{}", veil.set), name, t, move |c, _| reveal(c, veil))
                .help(name)
                .click_slop(SLOP)
                .on_drag(move |c: &mut Canvas, d: &mut Drag, _: &mut Tx| drag(c, veil, d))
                .on_key(move |c: &mut Canvas, key: &KeyEvent, _: &mut Tx| nudge(c, veil, key))
                .absolute(x - w / 2.0, y - h / 2.0)
                .size(w, h)
                .radius(h / 2.0)
                .fill(Color::srgb(BACK))
                .instant_changes()
                .child(el().size(w, h).shape(dots))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(at: f64, veil: Option<Veil>) -> Arc<Object> {
        let frame = Frame::around([at, 0.0, at + 100.0, 50.0]);
        let body = ShapeBody::new(shape::entry("rect"), shape::Look::default());
        Arc::new(Object {
            veil,
            ..Object::new(frame, Body::Shape(body))
        })
    }

    #[test]
    fn a_marker_stands_for_each_hidden_set() {
        let veil = |set, shut| Some(Veil { set, shut });
        let all = vec![
            words(0.0, veil(1, true)),
            words(200.0, None),
            words(400.0, veil(1, true)),
            words(600.0, veil(2, false)),
        ];
        let shown = covered(all.clone());
        assert_eq!(shown.len(), 3);
        assert_eq!(shown[0].frame.center, [250.0, 25.0]);
        assert_eq!((shown[1].id, shown[2].id), (all[1].id, all[3].id));
    }

    #[test]
    fn hiding_showing_and_undoing() {
        let mut c = Canvas::default();
        c.commit_objects(vec![words(0.0, None), words(200.0, None)]);
        c.set_tool(crate::tools::Tool::Select);
        c.selection = vec![c.objects()[0].id];
        hide(&mut c);
        assert!(c.selection.is_empty() && c.objects()[0].veiled());
        assert_eq!(c.seen().len(), 1);
        let veil = c.objects()[0].veil.unwrap();
        let from = c.objects()[0].frame.center;
        let list = shifted(&c, veil, [30.0, 40.0]);
        c.commit_objects(list);
        reveal(&mut c, veil);
        assert!(c.objects()[0].veil.is_none() && c.seen().len() == 2);
        let moved = [from[0] + 30.0, from[1] + 40.0];
        assert_eq!(c.objects()[0].frame.center, moved, "it opens where the marker is");
        (0..3).for_each(|_| c.undo());
        assert!(c.objects()[0].veil.is_none() && c.objects()[0].frame.center == from);
    }
}
