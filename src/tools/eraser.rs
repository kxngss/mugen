//! Erasing: rubbing out what the eraser touches, or taking away whole strokes, objects or areas.

use super::pencil::{follow, pressure, rest};
use super::{EraserMode, Reach, Region, Work};
use crate::canvas::Canvas;
use crate::object::frame::{around, overlap};
use crate::object::ink::{Look, Stroke, Tip};
use crate::object::{Cut, Kind, Object, dense};
use rune::shape::StrokeStyle;
use rune::{Color, Drag, Phase, Shape, Tx};
use std::collections::HashSet;
use std::sync::Arc;

pub enum Erasing {
    /// Rubbing with a stroke of the eraser. `before` is the page as it was.
    Rub {
        path: Stroke,
        steady: [f64; 2],
        before: Vec<Arc<Object>>,
    },
    /// Taking away whatever the pointer passes over.
    Take {
        last: [f64; 2],
    },
    Area {
        from: [f64; 2],
        path: Vec<[f64; 2]>,
    },
}

pub fn drag(c: &mut Canvas, d: &Drag, _: &mut Tx) {
    let at = c.world([d.x, d.y]);
    let zoom = c.zoom();
    let set = c.kit.now.eraser.clone();
    match d.phase {
        Phase::Down => {
            c.work = Work::Erase(match set.mode {
                EraserMode::Pixel => Erasing::Rub {
                    path: Stroke::styled(rubber(&set.look), at, pressure(d), zoom, d.time()),
                    steady: at,
                    before: c.objects().to_vec(),
                },
                EraserMode::Stroke | EraserMode::Object => Erasing::Take { last: at },
                EraserMode::Area => Erasing::Area {
                    from: at,
                    path: vec![at],
                },
            });
            step(c, at);
        }
        Phase::Move => {
            if let Work::Erase(work) = &mut c.work {
                match work {
                    Erasing::Rub { path, steady, .. } => {
                        path.follow(
                            follow(steady, at, set.smoothing),
                            pressure(d),
                            zoom,
                            d.time(),
                        );
                    }
                    Erasing::Take { .. } => {}
                    Erasing::Area { path, .. } => path.push(at),
                }
                step(c, at);
            }
        }
        Phase::Up => {
            // A gesture taken away, by Escape, a pinch or another window, erases nothing.
            if d.cancelled() || d.escaped() {
                cancel(c);
                return;
            }
            match &mut c.work {
                Work::Erase(Erasing::Rub { path, steady, .. }) => {
                    for point in rest(*steady, at) {
                        path.follow(point, pressure(d), zoom, d.time());
                    }
                }
                Work::Erase(Erasing::Area { path, .. }) => path.push(at),
                _ => {}
            }
            step(c, at);
            if let Work::Erase(Erasing::Area { from, path }) = &c.work {
                let left = outside(c, *from, path);
                c.try_objects(left);
            }
            settle(c);
        }
    }
}

/// The look an eraser's stroke is kept in. A tip that is not round goes down dab by dab, so what is
/// gone has the very shape of the tip, at the ends of the stroke and where it is only tapped too.
fn rubber(look: &Look) -> Look {
    let round = look.tip == Tip::Round && look.roundness >= 100.0;
    Look {
        spacing: if round {
            look.spacing
        } else {
            // Close enough for smooth edges, and for the thinnest tip to leave no gaps.
            2.0
        },
        ..look.clone()
    }
}

/// How large the eraser is on screen: as the pen presses it while it rubs, or as it is set.
pub fn size(c: &Canvas) -> f64 {
    match &c.work {
        Work::Erase(Erasing::Rub { path, .. }) => 2.0 * path.radius() * c.zoom(),
        _ => c.kit.now.eraser.look.size,
    }
}

/// Points of the outline's line.
const LINE: f64 = 1.5;

/// Adds the edge of what the eraser takes away `at` a point on screen. Its line lies just outside.
/// Whole strokes and objects go by a round reach, whatever the tip is.
pub fn outline(shape: Shape, set: &super::tool_options::Eraser, size: f64, at: [f64; 2], ink: Color) -> Shape {
    let look = &set.look;
    let (tip, flat, angle) = match set.mode {
        EraserMode::Area => return shape,
        EraserMode::Pixel => (look.tip, look.roundness / 100.0, look.angle.to_radians()),
        EraserMode::Stroke | EraserMode::Object => (Tip::Round, 1.0, 0.0),
    };
    if !set.outline {
        return shape;
    }
    let color = set.outline_color.map_or(ink, Color::srgb);
    ring(shape, tip, [size, size * flat], angle, at, LINE, color)
}

/// Adds the edge of a tip of a `size` on screen, `at` its middle. The line lies just outside.
pub fn ring(
    shape: Shape,
    tip: Tip,
    size: [f64; 2],
    angle: f64,
    at: [f64; 2],
    width: f64,
    color: Color,
) -> Shape {
    let half = size.map(|size| (size + width) / 2.0);
    let points: Vec<[f64; 2]> = match tip {
        Tip::Round => (0..96)
            .map(|i| (f64::from(i) / 96.0 * std::f64::consts::TAU).sin_cos())
            .map(|(sin, cos)| [cos, sin])
            .collect(),
        Tip::Square => vec![[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]],
    };
    let (sin, cos) = angle.sin_cos();
    let points: Vec<[f32; 2]> = points
        .into_iter()
        .map(|[x, y]| [x * half[0], y * half[1]])
        .map(|[x, y]| [at[0] + x * cos - y * sin, at[1] + x * sin + y * cos])
        .map(|p| p.map(|v| v as f32))
        .collect();
    shape.stroke_styled(points, true, width as f32, StrokeStyle::new(), color)
}

/// Puts back everything the gesture has erased so far.
pub fn cancel(c: &mut Canvas) {
    c.work = Work::None;
    c.drop_objects();
}

/// What an area leaves on the page.
fn outside(c: &Canvas, from: [f64; 2], path: &[[f64; 2]]) -> Vec<Arc<Object>> {
    let set = &c.kit.now.eraser;
    let area = area(set.region, from, path);
    c.objects()
        .iter()
        .filter(|o| !takes(c, o) || !inside(o, &area, set.reach))
        .cloned()
        .collect()
}

/// Ends the gesture with what the page shows by now. An area that was not let go of has erased
/// nothing yet, and will not.
pub fn settle(c: &mut Canvas) {
    let Work::Erase(work) = std::mem::take(&mut c.work) else {
        return;
    };
    if let Erasing::Rub { .. } = work {
        // Nothing is left of what was rubbed out completely.
        let left = c
            .objects()
            .iter()
            .filter(|o| !o.erased())
            .cloned()
            .collect();
        c.try_objects(left);
    }
    c.settle_objects();
}

/// Whether the eraser may touch an object at all.
fn takes(c: &Canvas, object: &Object) -> bool {
    let set = &c.kit.now.eraser;
    c.reaches(object)
        && set.on.takes(object)
        && !(set.spare_locked && object.locked)
        && (set.mode != EraserMode::Stroke || object.kind() == Kind::Ink)
}

fn step(c: &mut Canvas, at: [f64; 2]) {
    let radius = c.kit.now.eraser.look.size / 2.0 / c.zoom();
    let list = match &c.work {
        Work::Erase(Erasing::Rub { path, before, .. }) => {
            let [l, t, r, b] = path.bounds();
            let reach = path.reach();
            let near = [l - reach, t - reach, r + reach, b + reach];
            let path = Arc::new(path.clone());
            before
                .iter()
                .map(|o| {
                    if takes(c, o) && overlap(near, o.bounds()) && touched(o, &path) {
                        o.with(|o| {
                            o.cuts.push(Cut {
                                path: path.clone(),
                                home: o.frame,
                            });
                        })
                    } else {
                        o.clone()
                    }
                })
                .collect::<Vec<_>>()
        }
        Work::Erase(Erasing::Take { last }) => {
            // Points between two inputs, so a quick flick misses nothing.
            let length = (at[0] - last[0]).hypot(at[1] - last[1]);
            let steps = (length / radius.max(1.0 / c.zoom()))
                .ceil()
                .clamp(1.0, 200.0);
            let points: Vec<[f64; 2]> = (0..=steps as u32)
                .map(|i| [0, 1].map(|k| last[k] + (at[k] - last[k]) * f64::from(i) / steps))
                .collect();
            let mut gone = HashSet::new();
            for &p in &points {
                let met = c.near(p, radius).filter(|o| takes(c, o));
                gone.extend(met.filter(|o| o.shows(p, radius)).map(|o| o.id));
            }
            let all = c.objects().iter();
            all.filter(|o| !gone.contains(&o.id)).cloned().collect()
        }
        _ => return,
    };
    if let Work::Erase(Erasing::Take { last }) = &mut c.work {
        *last = at;
    }
    c.try_objects(list);
}

/// Whether the eraser's path meets an object's paint.
fn touched(object: &Object, path: &Stroke) -> bool {
    // A fast swipe has few points, far apart.
    dense(&path.thread([0.0; 2], 1.0), 0.5)
        .iter()
        .any(|&[x, y, r]| object.hit([x, y], r))
}

/// The outline of an area dragged out so far.
pub fn area(region: Region, from: [f64; 2], path: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let to = path.last().copied().unwrap_or(from);
    match region {
        Region::Rect => vec![from, [to[0], from[1]], to, [from[0], to[1]]],
        Region::Lasso => path.to_vec(),
    }
}

/// Whether a point lies inside a closed outline.
fn within(p: [f64; 2], area: &[[f64; 2]]) -> bool {
    let mut inside = false;
    for i in 0..area.len() {
        let (a, b) = (area[i], area[(i + 1) % area.len()]);
        if (a[1] > p[1]) != (b[1] > p[1])
            && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]
        {
            inside = !inside;
        }
    }
    inside
}

/// Whether an object lies in an area, wholly or partly.
pub fn inside(object: &Object, area: &[[f64; 2]], reach: Reach) -> bool {
    let bounds = object.frame.bounds(0.0);
    let Some(rect) = around(area.iter().copied()) else {
        return false;
    };
    if area.len() < 3 || !overlap(bounds, rect) {
        return false;
    }
    let lines = object.lines();
    let mut points = lines.iter().flatten().map(|&[x, y, _]| [x, y]);
    match reach {
        Reach::Enclosed => points.all(|p| within(p, area)),
        Reach::Touched => {
            // Something of it inside, an edge crossing it, or all of the area inside it.
            points.any(|p| within(p, area))
                || matches!(object.kind(), Kind::Text | Kind::Math | Kind::Audio)
                    && object.frame.corners().iter().any(|&p| within(p, area))
                || object.hit(area[0], 0.0)
                || lines.iter().any(|line| {
                    line.windows(2).any(|pair| {
                        let [a, b] = [pair[0], pair[1]].map(|[x, y, _]| [x, y]);
                        (0..area.len()).any(|i| crosses(a, b, area[i], area[(i + 1) % area.len()]))
                    })
                })
        }
    }
}

fn crosses(a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]) -> bool {
    let side = |p: [f64; 2], q: [f64; 2], r: [f64; 2]| {
        (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0])
    };
    (side(a, b, c) > 0.0) != (side(a, b, d) > 0.0) && (side(c, d, a) > 0.0) != (side(c, d, b) > 0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(from: [f64; 2], to: [f64; 2]) -> Object {
        let mut stroke = Stroke::new(from, None, 1.0, 0.0);
        stroke.extend(to, None, 1.0);
        Object::ink(stroke)
    }

    #[test]
    fn a_fast_swipe_touches_what_lies_between_its_points() {
        let thin = line([50.0, -200.0], [50.0, 200.0]);
        let mut swipe = Stroke::new([-400.0, 10.0], None, 1.0, 0.0);
        swipe.extend([600.0, 10.0], None, 1.0);
        assert!(touched(&thin, &swipe));
        assert!(!touched(&line([50.0, 100.0], [50.0, 200.0]), &swipe));
    }

    #[test]
    fn a_flat_tip_takes_no_more_than_its_own_shape() {
        let flat = Look {
            size: 24.0,
            roundness: 20.0,
            ..Look::default()
        };
        let tap = Stroke::styled(rubber(&flat), [0.0, 0.0], None, 1.0, 0.0);
        assert!(tap.covers([10.0, 0.0], 0.5) && !tap.covers([0.0, 8.0], 0.5));
        // Turned upright, it is the other way round.
        let up = Look {
            angle: 90.0,
            ..flat
        };
        let tap = Stroke::styled(rubber(&up), [0.0, 0.0], None, 1.0, 0.0);
        assert!(!tap.covers([10.0, 0.0], 0.5) && tap.covers([0.0, 8.0], 0.5));
        // A round one is kept as it always was.
        assert_eq!(rubber(&Look::default()), Look::default());
    }

    #[test]
    fn an_area_touches_or_encloses() {
        let area = [[0.0, 0.0], [100.0, 0.0], [100.0, 100.0], [0.0, 100.0]];
        let (inner, crossing, outside) = (
            line([20.0, 20.0], [80.0, 80.0]),
            line([-50.0, 50.0], [150.0, 50.0]),
            line([-50.0, 200.0], [150.0, 200.0]),
        );
        let test = |o: &Object, reach| inside(o, &area, reach);
        assert!(test(&inner, Reach::Enclosed) && test(&inner, Reach::Touched));
        assert!(!test(&crossing, Reach::Enclosed) && test(&crossing, Reach::Touched));
        assert!(!test(&outside, Reach::Touched));
    }
}
