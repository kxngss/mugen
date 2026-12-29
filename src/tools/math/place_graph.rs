//! Graphs on the board: placing one with a formula to start from, and putting one beside a formula
//! that is there already.

use super::solution_player;
use crate::canvas::Canvas;
use crate::object::data::Form;
use crate::object::frame::Frame;
use crate::object::graph::{GraphBody, natural};
use crate::object::{Body, Object};
use crate::tools::{Tool, Work};
use rune::{Drag, Phase, Tx};
use std::sync::Arc;

/// Points a press moves before it drags out a box.
const SLOP: f64 = 5.0;
/// Between a formula and its graph, in the world.
const APART: f64 = 24.0;
/// What a new graph shows: something with zeros and a turning point.
const STARTER: &str = "y = x^2 - 3";

/// A graph being dragged out, in the world.
pub struct Draft {
    from: [f64; 2],
    moved: bool,
    pub object: Arc<Object>,
}

fn blank(c: &Canvas, rect: [f64; 4]) -> Object {
    let look = c.kit.now.math.graph.clone();
    let body = GraphBody::new(STARTER, &[], solution_player::style(), look);
    let frame = body.fit(&Frame::around(rect));
    Object::new(frame, Body::Graph(body))
}

/// The topmost graph at a place whose formula can be changed.
fn under(c: &Canvas, at: [f64; 2]) -> Option<u64> {
    let free = |o: &Object| !o.locked && c.reaches(o) && matches!(o.body, Body::Graph(_));
    let found = c.near(at, 0.0).find(|o| free(o) && o.hit(at, 0.0));
    found.map(|o| o.id)
}

/// A press or drag on the board with the tool. A click on a graph opens the formula of that one.
pub fn drag(c: &mut Canvas, d: &Drag, tx: &mut Tx) {
    let at = c.world([d.x, d.y]);
    match d.phase {
        Phase::Down => {
            c.finish_editing();
            c.selection.clear();
            if under(c, at).is_none() && c.barred() {
                return;
            }
            let object = Arc::new(blank(c, [at[0], at[1], at[0] + 1.0, at[1] + 1.0]));
            c.work = Work::Graph(Draft {
                from: at,
                moved: false,
                object,
            });
        }
        Phase::Move => {
            let zoom = c.zoom();
            if let Work::Graph(draft) = &mut c.work {
                let from = draft.from;
                draft.moved |= (at[0] - from[0]).hypot(at[1] - from[1]) * zoom > SLOP;
                let rect = [
                    from[0].min(at[0]),
                    from[1].min(at[1]),
                    from[0].max(at[0]),
                    from[1].max(at[1]),
                ];
                draft.object = draft.object.with(|o| {
                    if let Body::Graph(body) = &o.body {
                        o.frame = body.fit(&Frame::around(rect));
                    }
                });
            }
        }
        Phase::Up => {
            let Work::Graph(draft) = std::mem::take(&mut c.work) else {
                return;
            };
            if d.escaped() || d.cancelled() {
                return;
            }
            let object = if draft.moved {
                draft.object
            } else if let Some(id) = under(c, at) {
                return super::enter(c, id, tx);
            } else {
                let [w, h] = natural(c.kit.now.math.graph.chart.form, false, 1);
                let mut object = blank(c, [0.0, 0.0, w, h]);
                object.frame.center = at;
                Arc::new(object)
            };
            let id = object.id;
            put(c, object);
            // Does nothing if it could not be placed.
            super::enter(c, id, tx);
        }
    }
}

fn put(c: &mut Canvas, object: Arc<Object>) {
    if c.barred() {
        return;
    }
    c.set_tool(Tool::Select);
    c.selection = vec![object.id];
    let list = c.objects().iter().cloned().chain([object]).collect();
    c.commit_objects(list);
}

/// Puts what was dragged out so far on the page, as something else begins.
pub fn finish(c: &mut Canvas) {
    if let Work::Graph(draft) = std::mem::take(&mut c.work)
        && draft.moved
    {
        put(c, draft.object);
    }
}

/// The graph being dragged out.
pub fn draft(c: &Canvas) -> Option<&Arc<Object>> {
    match &c.work {
        Work::Graph(draft) if draft.moved => Some(&draft.object),
        _ => None,
    }
}

/// Puts the graph of a formula beside it and selects it, as one step to undo. `values` are the
/// numbers its other letters stand for.
pub fn show(c: &mut Canvas, object: &Arc<Object>, form: Form, values: &[(String, f64)]) {
    let Body::Math(formula) = &object.body else {
        return;
    };
    if crate::together::barred(c) {
        return;
    }
    if !c.reaches(object) {
        return c.say(tr!("tools.math.graph.the_layer_of_this_formula_is_locked"));
    }
    let mut look = c.kit.now.math.graph.clone();
    look.chart.form = form;
    let mut body = GraphBody::new(&formula.source, &formula.macros, solution_player::style(), look);
    body.highlights.clone_from(&formula.highlights);
    for (letter, number) in values {
        body.give(letter, *number);
    }
    let (flat, curves) = body.plan().map_or((false, 1), |plan| {
        let named = plan.parts.iter().filter(|part| !part.name.is_empty());
        (plan.flat, named.count())
    });
    let around = object.frame.bounds(0.0);
    let holds = |[l, t, r, b]: [f64; 4]| {
        l <= around[0] && t <= around[1] && r >= around[2] && b >= around[3]
    };
    // What the formula lies on is no obstacle, and neither is the formula itself.
    let taken: Vec<[f64; 4]> = c
        .seen()
        .iter()
        .map(|o| o.bounds())
        .filter(|b| !holds(*b))
        .collect();
    let [l, t, r, b] = c.world_view();
    let room = match c.paper().sheet() {
        Some([x, y, u, v]) => [l.max(x), t.max(y), r.min(u), b.min(v)],
        None => [l, t, r, b],
    };
    let rect = spot(natural(form, flat, curves), around, &taken, room);
    let mut new = Object::new(body.fit(&Frame::around(rect)), Body::Graph(body));
    new.layer = object.layer;
    let id = new.id;
    let mut list = c.objects().to_vec();
    let at = list.iter().position(|o| o.id == object.id);
    list.insert(at.map_or(list.len(), |at| at + 1), Arc::new(new));
    c.commit_objects(list);
    c.set_tool(Tool::Select);
    c.selection = vec![id];
}

/// The place beside something that covers least of what is `taken` and sticks out least of the
/// `room`: to the right of it if there is a choice, then under it, to the left and over it.
fn spot([w, h]: [f64; 2], around: [f64; 4], taken: &[[f64; 4]], room: [f64; 4]) -> [f64; 4] {
    let [l, t, r, b] = around;
    let (x, y) = ((l + r) / 2.0, (t + b) / 2.0);
    let middles = [
        [r + APART + w / 2.0, y],
        [x, b + APART + h / 2.0],
        [l - APART - w / 2.0, y],
        [x, t - APART - h / 2.0],
    ];
    let shared = |a: &[f64; 4], b: &[f64; 4]| {
        let side = |i: usize| (a[i + 2].min(b[i + 2]) - a[i].max(b[i])).max(0.0);
        side(0) * side(1)
    };
    let bad = |rect: &[f64; 4]| {
        let covers: f64 = taken.iter().map(|other| shared(rect, other)).sum();
        covers + w * h - shared(rect, &room)
    };
    let all = middles.map(|[x, y]| [x - w / 2.0, y - h / 2.0, x + w / 2.0, y + h / 2.0]);
    let best = all.into_iter().min_by(|a, b| bad(a).total_cmp(&bad(b)));
    best.unwrap_or(all[0])
}

#[cfg(test)]
mod tests {
    use super::super::tests::app;
    use super::*;
    use crate::object::math::{Look, MathBody};
    use crate::tools::Source;

    #[test]
    fn a_graph_goes_where_there_is_room_for_it() {
        let formula = [0.0, 0.0, 100.0, 40.0];
        let room = [-1000.0, -1000.0, 1000.0, 1000.0];
        let size = [400.0, 300.0];
        assert_eq!(spot(size, formula, &[], room)[0], 124.0);
        // Something is on the right, so it goes under the formula.
        let taken = [[200.0, 0.0, 300.0, 40.0]];
        assert_eq!(spot(size, formula, &taken, room)[1], 64.0);
        // The window ends soon on the right and below.
        assert_eq!(
            spot(size, formula, &[], [-1000.0, -1000.0, 200.0, 200.0])[2],
            -24.0
        );
    }

    #[test]
    fn a_formula_gets_its_graph_in_one_step() {
        let mut app = app(Source::Trace);
        app.update(|c, _| {
            let body = MathBody::new("y = ax", &[], Look::default());
            let frame = body.fit(&Frame::around([0.0; 4]));
            let formula = Arc::new(Object::new(frame, Body::Math(body)));
            c.commit_objects(vec![formula.clone()]);
            show(c, &formula, Form::Line, &[("a".into(), 2.0)]);
            let [old, new] = c.objects() else {
                panic!("the formula and its graph");
            };
            assert!(!crate::object::frame::overlap(old.bounds(), new.bounds()));
            assert_eq!(c.selection, [new.id]);
            let Body::Graph(body) = &new.body else {
                panic!("a graph");
            };
            assert_eq!((&*body.source, body.number("a")), ("y = ax", Some(2.0)));
            c.undo();
            assert_eq!(c.objects().len(), 1);
        });
    }
}
