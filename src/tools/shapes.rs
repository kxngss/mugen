//! Drawing shapes: dragged out, laid between two ends, clicked point by point, or placed with
//! one click.

use super::Work;
use super::pencil::stepped;
use super::select;
use crate::canvas::Canvas;
use crate::object::frame::{Frame, View};
use crate::object::shape::{self, Bind, Form, ShapeBody};
use crate::object::{Body, Object};
use rune::{Drag, El, LineCap, Mods, Phase, Shape, Tx};
use std::sync::Arc;

/// Points a press moves before it is a drag.
const SLOP: f64 = 4.0;
/// Points around the first corner in which a click closes the outline.
const CLOSE: f64 = 10.0;

pub enum Draft {
    /// Dragged from one corner or end to the other.
    Drag {
        from: [f64; 2],
        at: [f64; 2],
        moved: bool,
        object: Arc<Object>,
    },
    /// Clicked point by point. `at` is where the pointer is, and `held` whether it is down.
    Points {
        points: Vec<[f64; 2]>,
        at: [f64; 2],
        held: bool,
        object: Arc<Object>,
    },
}

/// The shape drawn next, without a place.
fn blank(c: &Canvas) -> Object {
    let set = &c.kit.now.shapes;
    let mut body = ShapeBody::new(set.entry(), set.look.clone());
    (body.values, body.radius) = set.form();
    Object::new(Frame::around([0.0, 0.0, 1.0, 1.0]), Body::Shape(body))
}

pub fn drag(c: &mut Canvas, d: &Drag, tx: &mut Tx) {
    let at = c.world([d.x, d.y]);
    let mods = tx.mods();
    let clicked = matches!(c.kit.now.shapes.entry().form, Form::Points { .. });
    match d.phase {
        Phase::Down => {
            c.finish_editing();
            c.selection.clear();
            if c.work.is_none() && c.barred() {
                return;
            }
            if clicked {
                press_point(c, at, d.clicks == 2, mods);
            } else {
                let object = Arc::new(blank(c));
                c.work = Work::Shape(Draft::Drag {
                    from: at,
                    at,
                    moved: false,
                    object,
                });
            }
        }
        Phase::Move => {
            let zoom = c.zoom();
            match &mut c.work {
                Work::Shape(Draft::Drag {
                    from,
                    at: to,
                    moved,
                    ..
                }) => {
                    *to = at;
                    *moved |= (at[0] - from[0]).hypot(at[1] - from[1]) * zoom > SLOP;
                }
                Work::Shape(Draft::Points { at: to, .. }) => *to = at,
                _ => return,
            }
            step(c, mods);
        }
        Phase::Up => {
            if let Work::Shape(Draft::Points {
                points, at, held, ..
            }) = &mut c.work
            {
                if d.cancelled() && d.touch() {
                    // The first finger of a pinch leaves no corner.
                    points.pop();
                } else if let Some(last) = points.last_mut() {
                    *last = *at;
                }
                *held = false;
                if points.is_empty() {
                    c.work = Work::None;
                }
                return;
            }
            if d.escaped() || d.cancelled() && d.touch() {
                c.work = Work::None;
                c.guides.clear();
                return;
            }
            finish(c);
        }
    }
}

/// Adds a corner, or ends the outline on its first one or with a double click.
fn press_point(c: &mut Canvas, at: [f64; 2], twice: bool, mods: Mods) {
    let zoom = c.zoom();
    match &mut c.work {
        Work::Shape(Draft::Points {
            points,
            at: to,
            held,
            ..
        }) => {
            let near = |p: [f64; 2]| (p[0] - at[0]).hypot(p[1] - at[1]) * zoom <= CLOSE;
            if twice || points.len() > 2 && near(points[0]) {
                finish(c);
                return;
            }
            points.push(at);
            (*to, *held) = (at, true);
            step(c, mods);
        }
        _ => {
            let object = Arc::new(blank(c));
            c.work = Work::Shape(Draft::Points {
                points: vec![at],
                at,
                held: true,
                object,
            });
        }
    }
}

/// The pointer moved without a button down, which drags the next corner along.
pub fn hover(c: &mut Canvas, at: [f64; 2], mods: Mods) {
    if let Work::Shape(Draft::Points {
        at: to,
        held: false,
        ..
    }) = &mut c.work
    {
        *to = at;
        step(c, mods);
    }
}

/// Lays the draft out for where the pointer is now. Also runs when Shift or Alt change.
pub fn step(c: &mut Canvas, mods: Mods) {
    let mut work = std::mem::take(&mut c.work);
    match &mut work {
        Work::Shape(Draft::Drag {
            from,
            at,
            moved: true,
            object,
        }) => {
            *object = laid(c, object, *from, *at, mods);
        }
        Work::Shape(Draft::Points {
            points,
            at,
            held,
            object,
        }) => {
            let count = points.len();
            // A corner still held is measured from the one before it.
            let from = if *held {
                count.checked_sub(2).map(|i| points[i])
            } else {
                points.last().copied()
            };
            if mods.shift
                && let Some(from) = from
            {
                *at = stepped(from, *at, 45.0);
            }
            if *held && let Some(last) = points.last_mut() {
                *last = *at;
            }
            let mut all = points.clone();
            if !*held {
                all.push(*at);
            }
            *object = outlined(object, &all);
        }
        _ => {}
    }
    c.work = work;
}

fn outlined(object: &Object, points: &[[f64; 2]]) -> Arc<Object> {
    object.with(|o| {
        if let Body::Shape(body) = &mut o.body {
            body.place(&mut o.frame, points);
        }
    })
}

/// The draft between two world points.
fn laid(c: &mut Canvas, object: &Object, from: [f64; 2], at: [f64; 2], mods: Mods) -> Arc<Object> {
    let set = &c.kit.now.shapes;
    let entry = set.entry();
    let (center, connect) = (set.center != mods.alt, set.connect && !mods.cmd);
    if entry.is_line() {
        let reach = 12.0 / c.zoom();
        let all = c.seen();
        let attach = |p| shape::snap_end(&all, p, reach, object.id).filter(|_| connect);
        let (start, end) = (attach(from).filter(|_| !center), attach(at));
        let to = match &end {
            Some((_, p)) => *p,
            None if mods.shift => stepped(from, at, 45.0),
            None => at,
        };
        let first = match &start {
            Some((_, p)) => *p,
            None if center => [2.0 * from[0] - to[0], 2.0 * from[1] - to[1]],
            None => from,
        };
        let bind = |end: Option<(Bind, _)>| end.map(|(bind, _)| bind);
        let (binds, walls) = ([bind(start), bind(end)], shape::walls(&all));
        return object.with(|o| shape::set_ends(o, [first, to], binds, &all, &walls));
    }
    let even = entry.equal || set.constrain != mods.shift;
    let ratio = entry.size;
    let mut at = at;
    if !even {
        let snap = select::transform::snap(c, [at[0], at[1], at[0], at[1]], [true; 2], mods);
        at = [at[0] + snap[0], at[1] + snap[1]];
    }
    let mut by = [at[0] - from[0], at[1] - from[1]];
    if even {
        let share = (by[0].abs() / ratio[0]).max(by[1].abs() / ratio[1]);
        by = [0, 1].map(|i| (ratio[i] * share).copysign(by[i]));
    }
    let (a, b) = if center {
        (
            [from[0] - by[0], from[1] - by[1]],
            [from[0] + by[0], from[1] + by[1]],
        )
    } else {
        (from, [from[0] + by[0], from[1] + by[1]])
    };
    let rect = [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[0].max(b[0]).max(a[0].min(b[0]) + 1.0),
        a[1].max(b[1]).max(a[1].min(b[1]) + 1.0),
    ];
    object.with(|o| o.frame = Frame::around(rect))
}

/// The draft at its usual size, for a click.
fn dropped(c: &Canvas, object: &Object, at: [f64; 2]) -> Arc<Object> {
    let entry = c.kit.now.shapes.entry();
    let (w, h) = c.viewport();
    // Not lost in the window when zoomed out, nor larger than it when zoomed in.
    let side = entry.size[0].max(entry.size[1]);
    let least = f64::from(w.min(h)).max(1.0) / c.zoom();
    let by = side.clamp(least * 0.08, least * 0.6) / side;
    let [w, h] = entry.size.map(|v| v * by);
    object.with(|o| {
        if entry.is_line() {
            shape::set_ends(o, [at, [at[0] + w, at[1] + h]], [None; 2], &[], &[]);
        } else {
            o.frame = Frame::around([
                at[0] - w / 2.0,
                at[1] - h / 2.0,
                at[0] + w / 2.0,
                at[1] + h / 2.0,
            ]);
        }
    })
}

/// Puts the draft on the page if there is enough of it.
pub fn finish(c: &mut Canvas) {
    let Work::Shape(draft) = std::mem::take(&mut c.work) else {
        return;
    };
    c.guides.clear();
    let object = match draft {
        Draft::Drag {
            from,
            moved,
            object,
            ..
        } => {
            if moved {
                object
            } else {
                dropped(c, &object, from)
            }
        }
        Draft::Points {
            mut points, object, ..
        } => {
            points.dedup_by(|a, b| (a[0] - b[0]).hypot(a[1] - b[1]) * c.zoom() < 1.0);
            let closed = matches!(c.kit.now.shapes.entry().form, Form::Points { closed: true });
            let open = closed && !c.kit.now.shapes.close;
            if points.len() < if closed && !open { 3 } else { 2 } {
                return;
            }
            let object = if open {
                // The same outline left open is a polyline.
                object.with(|o| {
                    if let Body::Shape(body) = &mut o.body {
                        body.entry = shape::entry("polyline");
                    }
                })
            } else {
                object
            };
            outlined(&object, &points)
        }
    };
    put(c, object);
}

fn put(c: &mut Canvas, object: Arc<Object>) {
    let id = object.id;
    let mut list = c.objects().to_vec();
    list.push(object);
    c.commit_objects(list);
    c.selection = vec![id];
    let kind = c.kit.now.shapes.entry().id;
    c.kit.used(kind);
    c.settle_tools();
    if c.kit.now.shapes.then_select {
        c.set_tool(super::Tool::Select);
        c.selection = vec![id];
    }
}

/// Enter ends an outline, or places the shape in the middle of the window.
pub fn enter(c: &mut Canvas) {
    if matches!(c.work, Work::Shape(Draft::Points { .. })) {
        finish(c);
    } else if c.work.is_none() && !matches!(c.kit.now.shapes.entry().form, Form::Points { .. }) {
        let [l, t, r, b] = c.world_view();
        let object = dropped(c, &blank(c), [(l + r) / 2.0, (t + b) / 2.0]);
        put(c, object);
    }
}

/// Takes back the last corner. Whether there was one.
pub fn back(c: &mut Canvas) -> bool {
    let Work::Shape(Draft::Points { points, held, .. }) = &mut c.work else {
        return false;
    };
    points.pop();
    *held = false;
    if points.is_empty() {
        c.work = Work::None;
    } else {
        step(c, Mods::NONE);
    }
    true
}

/// The object being drawn, painted like any other.
pub fn draft(c: &Canvas) -> Option<&Arc<Object>> {
    match &c.work {
        Work::Shape(Draft::Drag {
            object,
            moved: true,
            ..
        }) => Some(object),
        Work::Shape(Draft::Points { object, points, .. }) if !points.is_empty() => Some(object),
        _ => None,
    }
}

/// Corners being clicked, and the places a line's end would attach to.
pub fn overlay(c: &Canvas, view: &View) -> Option<El> {
    let accent = c
        .kit
        .now
        .select
        .accent
        .map_or(c.theme().accent, rune::Color::srgb);
    let mut shape = Shape::new();
    let dot = |shape: Shape, p: [f64; 2], filled: bool, r: f32| {
        let p = view.point(p);
        let shape = shape.segment(p, p, 2.0 * r, LineCap::Round, accent);
        if filled {
            shape
        } else {
            shape.segment(p, p, 2.0 * r - 2.5, LineCap::Round, c.theme().on_selected)
        }
    };
    match &c.work {
        Work::Shape(Draft::Points { points, at, .. }) => {
            for (i, &p) in points.iter().enumerate() {
                let near = i == 0
                    && points.len() > 2
                    && (p[0] - at[0]).hypot(p[1] - at[1]) * view.zoom <= CLOSE;
                shape = dot(shape, p, near, if near { 6.0 } else { 3.5 });
            }
        }
        Work::Shape(Draft::Drag {
            object,
            moved: true,
            ..
        }) => {
            if let Body::Shape(body) = &object.body {
                for bind in body.binds.into_iter().flatten() {
                    if let Some(target) = c.objects().iter().find(|o| o.id == bind.object) {
                        for spot in shape::spots(target) {
                            let on = bind.at.is_some_and(|at| {
                                let p = target.frame.to_world([
                                    at[0] * target.frame.size[0],
                                    at[1] * target.frame.size[1],
                                ]);
                                (p[0] - spot[0]).hypot(p[1] - spot[1]) < 1e-6
                            });
                            shape = dot(shape, spot, on, 3.5);
                        }
                    }
                }
            }
        }
        _ => return None,
    }
    Some(select::handles::layer(shape))
}

/// The size of what is being drawn, beside the pointer.
pub fn readout(c: &Canvas) -> Option<String> {
    let Work::Shape(Draft::Drag {
        object,
        moved: true,
        ..
    }) = &c.work
    else {
        return None;
    };
    let [w, h] = object.frame.size.map(f64::round);
    c.kit.now.select.readout.then(|| format!("{w} × {h}"))
}
