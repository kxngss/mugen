//! Drawing ink: smoothing, straight lines and turning a rough outline into a clean one.

use super::eraser::ring;
use super::math::handwriting::traces;
use super::tool_options::{Tools, Trace};
use super::{Ink, Work};
use crate::app_settings::{self, Set};
use crate::canvas::Canvas;
use crate::object::frame::around;
use crate::object::fresh;
use crate::object::ink::{Look, Stroke};
use rune::{Color, Drag, Phase, PointerKind, Shape, Tx};
use std::f64::consts::{PI, TAU};
use std::time::Duration;

/// Seconds held still before an outline is cleaned up.
const STILL: f64 = 0.5;

/// A stroke on its way, next to the ink itself.
pub struct Pencilling {
    /// Id the finished object gets, so its grain does not jump.
    pub id: u64,
    /// Where the smoothed line has got to.
    steady: [f64; 2],
    /// Clock since the pointer rests.
    still: Option<f64>,
    /// The rough outline gave way to a clean one, which stays as it is.
    neat: bool,
}

/// How far a smoothed line moves towards the pointer with every input.
pub fn follow(steady: &mut [f64; 2], at: [f64; 2], smoothing: f64) -> [f64; 2] {
    let part = (1.0 - smoothing / 100.0).powf(1.5).max(0.03);
    for i in 0..2 {
        steady[i] += (at[i] - steady[i]) * part;
    }
    *steady
}

/// Steps from where a smoothed line has got to on to the pointer.
pub fn rest(steady: [f64; 2], at: [f64; 2]) -> impl Iterator<Item = [f64; 2]> {
    (1..=4).map(move |i| [0, 1].map(|k| steady[k] + (at[k] - steady[k]) * f64::from(i) / 4.0))
}

/// Only a pen sets the width: finger pressure is contact area or a constant.
pub fn pressure(d: &Drag) -> Option<f32> {
    d.metrics()
        .filter(|_| d.pointer_kind() == PointerKind::Pen)
        .and_then(|metrics| metrics.pressure)
}

/// `to`, moved onto the nearest line from `from` at a whole number of `step` degrees.
pub fn stepped(from: [f64; 2], to: [f64; 2], step: f64) -> [f64; 2] {
    let (dx, dy) = (to[0] - from[0], to[1] - from[1]);
    let step = step.to_radians();
    let (sin, cos) = ((dy.atan2(dx) / step).round() * step).sin_cos();
    let along = dx * cos + dy * sin;
    [from[0] + along * cos, from[1] + along * sin]
}

/// The ink for writing formulas by hand, where that is not the pencil's.
fn own(c: &Canvas) -> Option<&Trace> {
    let set = &c.kit.now.math.trace;
    (traces(c) && set.ink == Ink::Own).then_some(set)
}

/// The ink that is drawn with now.
pub fn ink(c: &Canvas) -> Look {
    let Some(own) = own(c) else {
        return c.kit.now.ink.clone();
    };
    Look {
        size: own.size,
        color: own.color,
        opacity: own.opacity,
        ..Look::default()
    }
}

/// How large the tip is on screen: as the pen presses it while it draws, or as it is set.
pub fn size(c: &Canvas) -> f64 {
    match (&c.work, &c.live) {
        (Work::Pencil(_), Some(stroke)) => 2.0 * stroke.radius() * c.zoom(),
        _ => ink(c).size,
    }
}

/// Adds the edge of the tip `at` a point on screen.
pub fn outline(shape: Shape, set: &Tools, size: f64, at: [f64; 2], ink: Color) -> Shape {
    if !set.pencil.outline {
        return shape;
    }
    let look = &set.ink;
    let color = set.pencil.outline_color.map_or(ink, Color::srgb);
    ring(
        shape,
        look.tip,
        [size, size * look.roundness / 100.0],
        look.angle.to_radians(),
        at,
        app_settings::get(Set::NibWidth),
        color.alpha((app_settings::get(Set::NibContrast) / 100.0) as f32),
    )
}

pub fn drag(c: &mut Canvas, d: &Drag, tx: &mut Tx) {
    let point = crate::canvas::helpers::ruled(c, d);
    let at = c.world(point);
    let zoom = c.zoom();
    let pressure = pressure(d);
    let set = &c.kit.now.pencil;
    let smoothing = own(c).map_or(set.smoothing, |own| own.smoothing);
    let step = set.steps.then_some(set.step);
    match d.phase {
        Phase::Down => {
            if c.barred() {
                return;
            }
            c.live = Some(Stroke::styled(ink(c), at, pressure, zoom, d.time()));
            c.work = Work::Pencil(Pencilling {
                id: fresh(),
                steady: at,
                still: None,
                neat: false,
            });
        }
        Phase::Move => {
            let (Some(stroke), Work::Pencil(state)) = (&mut c.live, &mut c.work) else {
                return;
            };
            state.still = None;
            if state.neat {
                return;
            }
            if tx.mods().shift {
                let from = stroke.points().next().unwrap_or(at);
                let to = step.map_or(at, |step| stepped(from, at, step));
                *stroke = stroke.through([from, to]);
                state.steady = to;
            } else {
                stroke.follow(
                    follow(&mut state.steady, at, smoothing),
                    pressure,
                    zoom,
                    d.time(),
                );
            }
        }
        Phase::Up => {
            let Some(mut stroke) = c.live.take() else {
                return;
            };
            let Work::Pencil(state) = std::mem::take(&mut c.work) else {
                return;
            };
            if d.cancelled() {
                // Escape, or the first finger of a pinch. Other interruptions keep the ink.
                if d.escaped() || d.touch() && stroke.is_stray(d.time()) {
                    return;
                }
            } else if !state.neat && !tx.mods().shift {
                if smoothing == 0.0 {
                    stroke.follow(at, pressure, zoom, d.time());
                } else if c.kit.now.pencil.catch_up {
                    for point in rest(state.steady, at) {
                        stroke.follow(point, pressure, zoom, d.time());
                    }
                }
            }
            c.keep(stroke, state.id);
        }
    }
}

/// Cleans up the outline once the pointer has rested for a while.
pub fn poll(c: &mut Canvas, clock: f64, tx: &mut Tx) -> bool {
    // Not every 0 is meant to be a circle.
    if !c.kit.now.pencil.neaten || traces(c) {
        return false;
    }
    let zoom = c.zoom();
    let (Some(stroke), Work::Pencil(state)) = (&mut c.live, &mut c.work) else {
        return false;
    };
    if state.neat {
        return false;
    }
    let left = STILL - (clock - *state.still.get_or_insert(clock));
    if left > 0.0 {
        // Endless once it has had its look.
        if left.is_finite() {
            tx.wake_after(Duration::from_secs_f64(left));
        }
        return false;
    }
    // One look per rest, whether it finds anything or not.
    state.still = Some(f64::INFINITY);
    let points: Vec<[f64; 2]> = stroke.points().collect();
    let Some(clean) = recognize(&points, 24.0 / zoom) else {
        return false;
    };
    *stroke = stroke.through(clean);
    state.neat = true;
    true
}

/// The line, triangle, rectangle or ellipse a rough outline is meant to be, if it clearly is
/// one and longer than `least`.
fn recognize(points: &[[f64; 2]], least: f64) -> Option<Vec<[f64; 2]>> {
    let gap = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
    let length: f64 = points.windows(2).map(|p| gap(p[0], p[1])).sum();
    if length < least || points.len() < 3 {
        return None;
    }
    let (first, last) = (points[0], points[points.len() - 1]);
    let straight = gap(first, last);
    if straight > 0.9 * length {
        let far = points
            .iter()
            .map(|&p| off(p, first, last))
            .fold(0.0, f64::max);
        return (far < 0.06 * straight).then(|| vec![first, last]);
    }
    if straight > 0.22 * length {
        return None;
    }
    let [l, t, r, b] = around(points.iter().copied())?;
    let size = (r - l).hypot(b - t);
    if (r - l).min(b - t) < 0.08 * size {
        return None;
    }
    // Corners, looked for from the point farthest from the middle, which is one if any is.
    let middle = [(l + r) / 2.0, (t + b) / 2.0];
    let start = (0..points.len())
        .max_by(|&i, &j| gap(points[i], middle).total_cmp(&gap(points[j], middle)))?;
    let turned: Vec<[f64; 2]> = points[start..]
        .iter()
        .chain(&points[..=start])
        .copied()
        .collect();
    let half = turned.len() / 2;
    let mut corners = simplify(&turned[..=half], 0.07 * size);
    corners.pop();
    corners.extend(simplify(&turned[half..], 0.07 * size));
    corners.pop();
    // The halfway point is only a corner if the outline turns there, as are both ends.
    let n = corners.len();
    let corners: Vec<[f64; 2]> = (0..n)
        .filter(|&i| off(corners[i], corners[(i + n - 1) % n], corners[(i + 1) % n]) > 0.07 * size)
        .map(|i| corners[i])
        .collect();
    // How far the outline strays from a round one in the same box.
    let round = points
        .iter()
        .map(|p| {
            let x = (p[0] - middle[0]) / ((r - l) / 2.0);
            let y = (p[1] - middle[1]) / ((b - t) / 2.0);
            (x.hypot(y) - 1.0).abs()
        })
        .sum::<f64>()
        / points.len() as f64;
    if round < 0.09 {
        let radius = [(r - l) / 2.0, (b - t) / 2.0];
        // Nearly a circle is one.
        let radius = if (radius[0] / radius[1] - 1.0).abs() < 0.12 {
            [(radius[0] + radius[1]) / 2.0; 2]
        } else {
            radius
        };
        let steps = 72;
        return Some(
            (0..=steps)
                .map(|i| {
                    let (sin, cos) = (TAU * f64::from(i) / f64::from(steps)).sin_cos();
                    [middle[0] + radius[0] * cos, middle[1] + radius[1] * sin]
                })
                .collect(),
        );
    }
    let mut corners = match corners.len() {
        3 => corners,
        4 => square_up(&corners, [l, t, r, b]),
        _ => return None,
    };
    corners.push(corners[0]);
    // Each corner twice keeps the curve through the samples from cutting it.
    Some(sharp(&corners))
}

/// Points along straight edges, close enough together at the corners to stay sharp.
fn sharp(corners: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let mut points = Vec::new();
    for pair in corners.windows(2) {
        for t in [0.0, 0.004, 0.5, 0.996] {
            points.push([0, 1].map(|k| pair[0][k] + (pair[1][k] - pair[0][k]) * t));
        }
    }
    points.push(corners[corners.len() - 1]);
    points
}

/// Four corners as a rectangle where they nearly are one, upright if it nearly is.
fn square_up(corners: &[[f64; 2]], [l, t, r, b]: [f64; 4]) -> Vec<[f64; 2]> {
    let way = |i: usize| {
        let (a, b) = (corners[i % 4], corners[(i + 1) % 4]);
        (b[1] - a[1]).atan2(b[0] - a[0])
    };
    let quarter = |angle: f64| {
        let off = angle.rem_euclid(PI / 2.0);
        off.min(PI / 2.0 - off)
    };
    if !(0..4).all(|i| quarter(way(i + 1) - way(i)) < 0.35) {
        return corners.to_vec();
    }
    let tilt = way(0).rem_euclid(PI / 2.0);
    let tilt = if tilt > PI / 4.0 {
        tilt - PI / 2.0
    } else {
        tilt
    };
    if tilt.abs() < 0.17 {
        return vec![[l, t], [r, t], [r, b], [l, b]];
    }
    let (sin, cos) = tilt.sin_cos();
    let turned = corners
        .iter()
        .map(|[x, y]| [x * cos + y * sin, y * cos - x * sin]);
    let Some([l, t, r, b]) = around(turned) else {
        return corners.to_vec();
    };
    [[l, t], [r, t], [r, b], [l, b]]
        .map(|[x, y]| [x * cos - y * sin, x * sin + y * cos])
        .to_vec()
}

fn off(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let length = dx.hypot(dy);
    if length < 1e-9 {
        return (p[0] - a[0]).hypot(p[1] - a[1]);
    }
    ((p[0] - a[0]) * dy - (p[1] - a[1]) * dx).abs() / length
}

/// The points a line needs to stay within `tolerance` of all of them.
pub fn simplify(points: &[[f64; 2]], tolerance: f64) -> Vec<[f64; 2]> {
    let (Some(&first), Some(&last)) = (points.first(), points.last()) else {
        return Vec::new();
    };
    let far = (1..points.len().saturating_sub(1))
        .map(|i| (i, off(points[i], first, last)))
        .max_by(|a, b| a.1.total_cmp(&b.1));
    match far {
        Some((i, away)) if away > tolerance => {
            let mut kept = simplify(&points[..=i], tolerance);
            kept.pop();
            kept.extend(simplify(&points[i..], tolerance));
            kept
        }
        _ => vec![first, last],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Points along edges, shaken by up to `by`.
    fn rough(corners: &[[f64; 2]], by: f64) -> Vec<[f64; 2]> {
        let mut points = Vec::new();
        for (n, pair) in corners.windows(2).enumerate() {
            for i in 0..20 {
                let t = f64::from(i) / 20.0;
                let shake = (f64::from(i) * 2.3 + n as f64).sin() * by;
                points.push([
                    pair[0][0] + (pair[1][0] - pair[0][0]) * t + shake,
                    pair[0][1] + (pair[1][1] - pair[0][1]) * t - shake,
                ]);
            }
        }
        points
    }

    #[test]
    fn rough_outlines_become_what_they_are_meant_to_be() {
        let line = recognize(&rough(&[[0.0, 0.0], [200.0, 10.0]], 2.0), 20.0).unwrap();
        assert_eq!(line.len(), 2);

        let square = [
            [0.0, 0.0],
            [200.0, 6.0],
            [204.0, 120.0],
            [3.0, 118.0],
            [2.0, 4.0],
        ];
        let square = recognize(&rough(&square, 2.0), 20.0).unwrap();
        assert_eq!((square[0], square.len()), (square[square.len() - 1], 17));
        let [l, t, ..] = around(square.iter().copied()).unwrap();
        assert!(square.contains(&[l, t]));

        let triangle = [[100.0, 0.0], [200.0, 160.0], [0.0, 160.0], [98.0, 4.0]];
        assert_eq!(recognize(&rough(&triangle, 1.5), 20.0).unwrap().len(), 13);

        let circle: Vec<[f64; 2]> = (0..40)
            .map(|i| {
                let (sin, cos) = (f64::from(i) / 40.0 * TAU).sin_cos();
                [100.0 * cos, 96.0 * sin]
            })
            .collect();
        assert_eq!(recognize(&circle, 20.0).unwrap().len(), 73);
    }

    #[test]
    fn scribbles_and_specks_are_left_alone() {
        let waves: Vec<[f64; 2]> = (0..60)
            .map(|i| [f64::from(i) * 4.0, (f64::from(i) * 0.5).sin() * 30.0])
            .collect();
        assert!(recognize(&waves, 20.0).is_none());
        assert!(recognize(&[[0.0, 0.0], [1.0, 0.0], [2.0, 0.0]], 20.0).is_none());
    }

    #[test]
    fn straight_lines_keep_to_steps() {
        let [x, y] = stepped([0.0, 0.0], [100.0, 8.0], 15.0);
        assert!((x - 100.0).abs() < 1e-9 && y.abs() < 1e-9);
        let [x, y] = stepped([0.0, 0.0], [50.0, 48.0], 15.0);
        assert!((x - y).abs() < 1e-9);
    }
}
