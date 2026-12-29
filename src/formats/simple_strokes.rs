//! What the writers break objects down to where a format has nothing like them.

use super::json_values::P;
use super::object_builders::apart;
use crate::object::ink::Stroke;
use crate::object::outline::Run;
use crate::object::shape::ShapeBody;
use crate::object::{Body, Object, dense};

/// Ink as plain ribbons: tapered, broken into its dashes, and without what was rubbed out.
pub fn ribbons(object: &Object) -> Vec<Vec<[f64; 3]>> {
    let Some(stroke) = object.stroke() else {
        return Vec::new();
    };
    let mut lines: Vec<Vec<[f64; 3]>> = stroke
        .ribbons()
        .iter()
        .map(|ribbon| ribbon.samples().to_vec())
        .collect();
    // More pieces than anyone could work with are one line after all.
    if lines.len() > 500 {
        lines = vec![stroke.samples().to_vec()];
    }
    let holes: Vec<Stroke> = object.holes();
    if holes.is_empty() {
        return lines;
    }
    let mut left = Vec::new();
    for line in lines {
        let mut piece = Vec::new();
        for p in dense(&line, 0.5) {
            if holes.iter().any(|hole| hole.near([p[0], p[1]], 0.0)) {
                left.push(std::mem::take(&mut piece));
            } else {
                piece.push(p);
            }
        }
        left.push(piece);
    }
    left.retain(|piece| !piece.is_empty());
    left
}

/// One outline around all closed runs, joined by bridges no wider than nothing. Holes run the
/// other way around, so they stay holes however a program fills.
pub fn joined(runs: &[&Run]) -> Vec<P> {
    let area = |points: &[P]| -> f64 {
        let next = points.iter().cycle().skip(1);
        let twice = points
            .iter()
            .zip(next)
            .map(|(a, b)| a[0] * b[1] - b[0] * a[1]);
        twice.sum()
    };
    let inside = |p: P, points: &[P]| {
        let next = points.iter().cycle().skip(1);
        let crossed = points.iter().zip(next).filter(|(a, b)| {
            (a[1] > p[1]) != (b[1] > p[1])
                && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]
        });
        crossed.count() % 2 == 1
    };
    let mut all: Vec<P> = Vec::new();
    for (i, run) in runs.iter().enumerate() {
        let Some(&start) = run.points.first() else {
            continue;
        };
        let around = runs
            .iter()
            .enumerate()
            .filter(|(k, other)| *k != i && inside(start, &other.points));
        let hole = around.count() % 2 == 1;
        let mut points = run.points.clone();
        if (area(&points) < 0.0) != hole {
            points.reverse();
        }
        let (first, home) = (points[0], all.first().copied());
        all.extend(&points);
        all.push(first);
        all.extend(home);
    }
    all
}

/// The points of an outline that matter: ones nearly on the way between others are left out.
pub fn thinned(points: &[P], by: f64) -> Vec<P> {
    let mut kept = vec![false; points.len()];
    if points.is_empty() {
        return Vec::new();
    }
    let last = points.len() - 1;
    (kept[0], kept[last]) = (true, true);
    let mut spans = vec![(0, last)];
    while let Some((from, to)) = spans.pop() {
        let (a, b) = (points[from], points[to]);
        let length = apart(a, b);
        let off = |p: P| {
            if length < 1e-9 {
                return apart(a, p);
            }
            let t =
                ((p[0] - a[0]) * (b[0] - a[0]) + (p[1] - a[1]) * (b[1] - a[1])) / (length * length);
            let t = t.clamp(0.0, 1.0);
            apart(p, [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t])
        };
        let far = (from + 1..to)
            .map(|i| (i, off(points[i])))
            .max_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((i, away)) = far
            && away > by
        {
            kept[i] = true;
            spans.extend([(from, i), (i, to)]);
        }
    }
    let kept = points.iter().zip(kept).filter(|(_, keep)| *keep);
    kept.map(|(p, _)| *p).collect()
}

/// How finely a curve of this size is written: smooth when looked at closely.
pub fn detail(size: [f64; 2]) -> f64 {
    (400.0 / size[0].max(size[1]).max(1.0)).clamp(0.5, 16.0)
}

/// The way of a line as few points with smooth bends between them, or its corners.
pub fn way(shape: &ShapeBody, object: &Object) -> (Vec<P>, bool) {
    use crate::object::shape::{Form, Route};
    let points = shape.world_points(&object.frame);
    if let (Form::Line(Route::Curved, _), [a, b, c, d]) = (&shape.entry.form, &points[..]) {
        let at = |t: f64| {
            let s = 1.0 - t;
            [0, 1].map(|k| {
                s * s * s * a[k]
                    + 3.0 * s * s * t * b[k]
                    + 3.0 * s * t * t * c[k]
                    + t * t * t * d[k]
            })
        };
        return ([0.0, 0.17, 0.33, 0.5, 0.67, 0.83, 1.0].map(at).into(), true);
    }
    (points, false)
}

/// Whether ink looks like more than a line of some width.
pub fn is_fancy(object: &Object) -> bool {
    let Body::Ink { stroke, .. } = &object.body else {
        return false;
    };
    let look = &stroke.look;
    look.needs_layer() || look.stamped() || look.hardness < 100.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formats::object_builders;
    use crate::object::Cut;
    use std::sync::Arc;

    #[test]
    fn rubbed_out_ink_falls_into_pieces() {
        let line = |from: P, to: P, r: f64| {
            let samples = [[from[0], from[1], r], [to[0], to[1], r]];
            object_builders::ink(crate::object::ink::Look::default(), &samples).unwrap()
        };
        let mut object = line([0.0, 0.0], [100.0, 0.0], 2.0);
        assert_eq!(ribbons(&object).len(), 1);
        object.cuts.push(Cut {
            path: Arc::new(line([50.0, -20.0], [50.0, 20.0], 5.0).stroke().unwrap()),
            home: object.frame,
        });
        let pieces = ribbons(&object);
        assert_eq!(pieces.len(), 2);
        assert!(pieces[0].iter().all(|p| p[0] < 45.5) && pieces[1].iter().all(|p| p[0] > 54.5));
    }

    #[test]
    fn a_hole_runs_the_other_way_and_straight_points_go() {
        let square = |by: f64| Run {
            points: vec![[-by, -by], [by, -by], [by, by], [-by, by]],
            closed: true,
        };
        let (large, small) = (square(10.0), square(5.0));
        let points = joined(&[&large, &small]);
        let next = points.iter().cycle().skip(1);
        let twice: f64 = points
            .iter()
            .zip(next)
            .map(|(a, b)| a[0] * b[1] - b[0] * a[1])
            .sum();
        assert_eq!(twice / 2.0, 300.0);
        let line: Vec<P> = (0..50).map(|i| [f64::from(i), 0.0]).collect();
        assert_eq!(thinned(&line, 0.1).len(), 2);
    }
}
