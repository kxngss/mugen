//! Lights up on the board what the pointer is on in the layers panel.

use super::placement::shown;
use super::rows::Sort;
use crate::canvas::Canvas;
use crate::interface::motion::{HOVER, LEAVE, Paced};
use crate::object::frame::View;
use crate::object::{self, Kind, Object};
use rune::{Color, El, LineCap, Shape, Transition, el, memo};
use std::hash::Hash;
use std::sync::Arc;

/// What the pointer is on in the panel, which lights up on the board.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Over {
    Layer(u64),
    Object(u64),
    /// All of a sort on a layer.
    Sort(u64, Sort),
}

pub(super) fn hover(c: &mut Canvas, over: Over, inside: bool) {
    if inside && !c.layers.lifting() {
        c.layers.over = Some(over);
    } else if c.layers.over == Some(over) {
        // The next one may have been entered before this one is left.
        c.layers.over = None;
    }
}

/// What the pointer is on in the panel, lit up on the board where it lies, also while it is hidden.
pub fn glow(c: &Canvas, view: &View) -> Option<El> {
    let shown = shown() && !c.calm.focus && c.settings.is_none();
    let over = c.layers.over.filter(|_| shown)?;
    let own: Vec<&Arc<Object>> = match over {
        Over::Layer(id) => c.stack().on(c.objects(), id).iter().collect(),
        Over::Object(id) => c.objects().iter().filter(|o| o.id == id).collect(),
        Over::Sort(id, sort) => {
            let own = c.stack().on(c.objects(), id).iter();
            own.filter(|o| Sort::of(o) == sort).collect()
        }
    };
    let own: Vec<_> = own.into_iter().filter(|o| view.shows(o.bounds())).collect();
    if own.is_empty() {
        return None;
    }
    let color = c.theme().accent;
    let [w, h] = view.size.map(|v| v as f32);
    let at = [view.origin[0], view.origin[1], view.zoom].map(f64::to_bits);
    let revs: Vec<u64> = own.iter().map(|o| o.rev).collect();
    let marks = memo(
        "layer-glow-marks",
        (over, revs, at, object::graph::plot::made()),
        || {
            let marks = own
                .iter()
                .fold(Shape::new(), |shape, o| lit(o, shape, view, color));
            el().absolute(0.0, 0.0).size(w, h).shape(marks)
        },
    );
    Some(
        el().key(format!("layer-glow-{over:?}"))
            .absolute(0.0, 0.0)
            .size(w, h)
            .layer_opacity(0.6)
            .transition(Transition::opacity().paced(HOVER, LEAVE))
            .child(marks),
    )
}

/// An object in one colour: its lines, and the box of what is more than lines.
fn lit(o: &Object, mut shape: Shape, view: &View, color: Color) -> Shape {
    let edge = |mut shape: Shape, points: &[[f32; 3]]| {
        for pair in points.windows(2) {
            let ([ax, ay, _], [bx, by, wide]) = (pair[0], pair[1]);
            shape = shape.segment([ax, ay], [bx, by], wide, LineCap::Round, color);
        }
        shape
    };
    if !matches!(o.kind(), Kind::Ink | Kind::Shape) {
        let [a, b, c, d] = o.frame.corners().map(|p| view.point(p));
        shape = shape.fill(vec![a, b, c, d], color.alpha(0.35));
        return edge(shape, &[a, b, c, d, a].map(|[x, y]| [x, y, 2.0]));
    }
    for thread in o.lines() {
        let mut points: Vec<[f32; 3]> = Vec::new();
        let last = thread.len().saturating_sub(1);
        for (i, &[x, y, radius]) in thread.iter().enumerate() {
            let [px, py] = view.point([x, y]);
            let near = |p: &[f32; 3]| (p[0] - px).hypot(p[1] - py) < 1.5;
            if i < last && points.last().is_some_and(near) {
                continue;
            }
            points.push([px, py, (2.0 * radius * view.zoom).max(2.0) as f32]);
        }
        if let [one] = points[..] {
            points.push(one);
        }
        shape = edge(shape, &points);
    }
    shape
}
