//! Lines between things: where their ends attach, how they get there and how they follow.

use super::{Form, Route, ShapeBody, off};
use crate::object::frame::Frame;
use crate::object::{Body, Guard, Object};
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet};
use std::sync::Arc;

type P = [f64; 2];
/// Left, top, right, bottom of what an elbow goes around.
type Wall = [f64; 4];

/// How far an elbow goes straight before it turns, and how far it stays from what it goes around.
const STUB: f64 = 16.0;
/// How much longer a way may be to save a turn.
const TURN: f64 = 4.0 * STUB;
/// The most things one elbow goes around.
// shortcut: with more in its way than this, or no way at all, it goes straight through as if there
// were nothing. Raise it if that is seen on dense boards, the time grows with its square.
const MOST: usize = 32;

/// What an end is attached to.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bind {
    pub object: u64,
    /// A spot on it, as shares of its frame from the centre, or the side that suits the line.
    pub at: Option<P>,
}

/// The places on a box an end settles on: the middles of its sides and its corners.
const SPOTS: [P; 8] = [
    [0.0, -0.5],
    [0.5, 0.0],
    [0.0, 0.5],
    [-0.5, 0.0],
    [-0.5, -0.5],
    [0.5, -0.5],
    [0.5, 0.5],
    [-0.5, 0.5],
];

fn is_line(object: &Object) -> bool {
    matches!(&object.body, Body::Shape(shape) if shape.entry.is_line())
}

fn spot(frame: &Frame, at: P) -> P {
    frame.to_world([at[0] * frame.size[0], at[1] * frame.size[1]])
}

/// What a line's end would attach to at a world point, and where it would then lie.
pub fn snap_end(all: &[Arc<Object>], at: P, reach: f64, skip: u64) -> Option<(Bind, P)> {
    let target = all.iter().rev().find(|o| {
        o.id != skip
            && o.guard != Guard::Cover
            && !is_line(o)
            && !matches!(o.body, Body::Ink { .. })
            && o.frame.contains(at, reach)
    })?;
    let near = SPOTS
        .iter()
        .map(|&s| (s, spot(&target.frame, s)))
        .map(|(s, p)| (s, p, (p[0] - at[0]).hypot(p[1] - at[1])))
        .filter(|(_, _, away)| *away <= reach)
        .min_by(|a, b| a.2.total_cmp(&b.2));
    let bind = |at| Bind {
        object: target.id,
        at,
    };
    Some(match near {
        Some((s, p, _)) => (bind(Some(s)), p),
        None => (bind(None), at),
    })
}

/// The world spots an end can settle on, for showing them.
pub fn spots(object: &Object) -> [P; 8] {
    SPOTS.map(|s| spot(&object.frame, s))
}

/// Where an end attached to `target` lies and the way out from there, for a line to `other`.
fn resolve(target: &Object, bind: Bind, other: P, route: Route, gap: f64) -> (P, P) {
    let frame = &target.frame;
    let [w, h] = frame.size.map(|v| v / 2.0);
    // Turned with the target, without its place.
    let turned = |v: P| {
        let ([x, y], [cx, cy]) = (frame.to_world(v), frame.center);
        [x - cx, y - cy]
    };
    let side = |v: P| {
        if v[0].abs() * h.max(1e-9) >= v[1].abs() * w.max(1e-9) {
            [v[0].signum(), 0.0]
        } else {
            [0.0, v[1].signum()]
        }
    };
    let (at, out) = match bind.at {
        Some(at) => {
            let out = if at[0].abs() >= at[1].abs() {
                [at[0].signum(), 0.0]
            } else {
                [0.0, at[1].signum()]
            };
            (spot(frame, at), turned(out))
        }
        None => {
            let to = frame.to_local(other);
            if route == Route::Straight {
                let length = to[0].hypot(to[1]).max(1e-9);
                let way = [to[0] / length, to[1] / length];
                (frame.to_world(edge(target, way)), turned(way))
            } else {
                let out = side(to);
                (frame.to_world([out[0] * w, out[1] * h]), turned(out))
            }
        }
    };
    ([at[0] + out[0] * gap, at[1] + out[1] * gap], out)
}

/// Where a ray from the centre leaves an object, in its own frame.
fn edge(target: &Object, way: P) -> P {
    let [w, h] = target.frame.size.map(|v| v / 2.0);
    let boxed = (w / way[0].abs().max(1e-9)).min(h / way[1].abs().max(1e-9));
    let mut far: Option<f64> = None;
    if let Body::Shape(shape) = &target.body {
        for run in &shape.flat(target.frame.size, 1.0).runs {
            let last = run
                .points
                .last()
                .zip(run.points.first())
                .filter(|_| run.closed);
            let pairs = run
                .points
                .windows(2)
                .map(|p| (p[0], p[1]))
                .chain(last.map(|(a, b)| (*a, *b)));
            for (a, b) in pairs {
                let (d, along) = ([b[0] - a[0], b[1] - a[1]], a);
                let cross = way[0] * d[1] - way[1] * d[0];
                if cross.abs() < 1e-12 {
                    continue;
                }
                let t = (along[0] * d[1] - along[1] * d[0]) / cross;
                let s = (along[0] * way[1] - along[1] * way[0]) / cross;
                if t > 0.0 && (0.0..=1.0).contains(&s) {
                    far = Some(far.map_or(t, |f| f.max(t)));
                }
            }
        }
    }
    way.map(|v| v * far.unwrap_or(boxed))
}

/// The way an unattached end leaves towards the other.
fn free(from: P, to: P) -> P {
    let d = [to[0] - from[0], to[1] - from[1]];
    if d[0].abs() >= d[1].abs() {
        [if d[0] < 0.0 { -1.0 } else { 1.0 }, 0.0]
    } else {
        [0.0, d[1].signum()]
    }
}

/// The points of a line: its corners, or the ends and handles of a curve.
fn path(route: Route, [a, b]: [P; 2], [out_a, out_b]: [P; 2], bend: f64, walls: &[Wall]) -> Vec<P> {
    match route {
        Route::Straight => vec![a, b],
        Route::Curved => {
            let reach = (bend * (b[0] - a[0]).hypot(b[1] - a[1])).max(STUB);
            let handle = |p: P, out: P| [p[0] + out[0] * reach, p[1] + out[1] * reach];
            vec![a, handle(a, out_a), handle(b, out_b), b]
        }
        Route::Elbow => {
            let axis = |v: P| {
                if v[0].abs() >= v[1].abs() {
                    [v[0].signum(), 0.0]
                } else {
                    [0.0, v[1].signum()]
                }
            };
            around([a, b], [axis(out_a), axis(out_b)], bend, walls)
        }
    }
}

/// Right-angled turns from `a`, leaving along `out`, to `b`, arriving against `back`.
fn elbow(a: P, out: P, b: P, back: P, bend: f64) -> Vec<P> {
    // Seen with the start at the origin going along +x.
    let turn = |p: P| [p[0] * out[0] + p[1] * out[1], p[1] * out[0] - p[0] * out[1]];
    let unturn = |p: P| {
        [
            p[0] * out[0] - p[1] * out[1] + a[0],
            p[0] * out[1] + p[1] * out[0] + a[1],
        ]
    };
    let e = turn([b[0] - a[0], b[1] - a[1]]);
    let f = turn(back);
    let q = STUB;
    let middle = if f[0] < -0.5 {
        if e[0] >= 2.0 * q {
            let x = (bend * e[0]).clamp(q, e[0] - q);
            vec![[x, 0.0], [x, e[1]]]
        } else {
            let y = e[1] / 2.0;
            vec![[q, 0.0], [q, y], [e[0] - q, y], [e[0] - q, e[1]]]
        }
    } else if f[0] > 0.5 {
        let x = e[0].max(0.0) + q;
        vec![[x, 0.0], [x, e[1]]]
    } else if e[0] >= q && -e[1] * f[1] >= q {
        vec![[e[0], 0.0]]
    } else {
        let x = if e[0] > 2.0 * q { e[0] / 2.0 } else { q };
        let y = e[1] + f[1] * q;
        vec![[x, 0.0], [x, y], [e[0], y]]
    };
    let mut points = vec![a];
    points.extend(middle.into_iter().map(unturn));
    points.push(b);
    tidy(points)
}

/// Without the corners that do not turn.
fn tidy(mut points: Vec<P>) -> Vec<P> {
    let mut i = 1;
    while i + 1 < points.len() {
        if off(points[i], points[i - 1], points[i + 1]) < 1e-6 {
            points.remove(i);
        } else {
            i += 1;
        }
    }
    points
}

/// What elbows go around, out of the objects that show.
pub fn walls<'a>(all: impl IntoIterator<Item = &'a Arc<Object>>) -> Vec<Wall> {
    let all = all.into_iter().filter(|o| blocks(o));
    all.map(|o| o.frame.bounds(0.0)).collect()
}

/// Whether elbows go around it. Ink is drawn over and around things, so its box says little.
fn blocks(object: &Object) -> bool {
    !is_line(object) && !matches!(object.body, Body::Ink { .. })
}

/// Whether an upright or level line between two points gets inside a box.
fn meets([l, t, r, b]: Wall, p: P, q: P) -> bool {
    let e = 1e-6;
    p[0].min(q[0]) < r - e
        && p[0].max(q[0]) > l + e
        && p[1].min(q[1]) < b - e
        && p[1].max(q[1]) > t + e
}

fn blocked(points: &[P], wall: Wall) -> bool {
    points.windows(2).any(|p| meets(wall, p[0], p[1]))
}

/// An elbow around what is in its way. It only looks at what the ways so far have met.
fn around(ends: [P; 2], outs: [P; 2], bend: f64, walls: &[Wall]) -> Vec<P> {
    let plain = elbow(ends[0], outs[0], ends[1], outs[1], bend);
    // There is no way around what an end lies in.
    let free = |wall: &Wall| !ends.iter().any(|&p| meets(*wall, p, p));
    let mut met: Vec<Wall> = Vec::new();
    let mut points = plain.clone();
    loop {
        let known = met.len();
        met.extend(
            walls
                .iter()
                .filter(|wall| blocked(&points, **wall) && free(wall)),
        );
        if met.len() == known {
            return points;
        }
        if met.len() > MOST {
            return plain;
        }
        match way(ends, outs, &plain, &met) {
            Some(next) => points = next,
            None => return plain,
        }
    }
}

/// The places along one axis where a way may turn: those of `own`, beside every wall, and between
/// two walls that are too close for that.
fn lanes(i: usize, own: impl Iterator<Item = P>, walls: &[Wall]) -> Vec<f64> {
    let mut all: Vec<f64> = own.map(|p| p[i]).collect();
    for wall in walls {
        all.extend([wall[i] - STUB, wall[i + 2] + STUB]);
        let gaps = walls.iter().map(|next| next[i] - wall[i + 2]);
        let tight = gaps.filter(|gap| *gap > 0.0 && *gap < 2.0 * STUB);
        all.extend(tight.map(|gap| wall[i + 2] + gap / 2.0));
    }
    all.sort_by(f64::total_cmp);
    all.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    all
}

/// The shortest way with few turns that leaves and arrives as `outs` say and meets no wall.
fn way(ends: [P; 2], outs: [P; 2], plain: &[P], walls: &[Wall]) -> Option<Vec<P>> {
    // Right, down, left, up.
    const WAYS: [P; 4] = [[1.0, 0.0], [0.0, 1.0], [-1.0, 0.0], [0.0, -1.0]];
    let heading = |way: P| {
        let along = |w: &P| w[0] * way[0] + w[1] * way[1];
        (0..4).max_by(|&a, &b| along(&WAYS[a]).total_cmp(&along(&WAYS[b])))
    };
    // Straight out of each end, but not into what is right in front of it.
    let stubs = [0, 1].map(|i| {
        let to = |far: f64| [0, 1].map(|k| ends[i][k] + outs[i][k] * far);
        let mut far = STUB;
        for wall in walls.iter().filter(|wall| meets(**wall, ends[i], to(STUB))) {
            let k = usize::from(outs[i][0] == 0.0);
            let near = [wall[k], wall[k + 2]].map(|edge| (edge - ends[i][k]) * outs[i][k]);
            far = far.min(near[0].min(near[1]).max(0.0) / 2.0);
        }
        to(far)
    });
    let own = || plain.iter().chain(&stubs).copied();
    let [xs, ys] = [0, 1].map(|i| lanes(i, own(), walls));
    let place = |all: &[f64], v: f64| all.iter().position(|x| (x - v).abs() < 1e-6);
    let spot = |p: P| Some(place(&ys, p[1])? * xs.len() + place(&xs, p[0])?);
    let point = |at: usize| [xs[at % xs.len()], ys[at / xs.len()]];
    let (start, goal) = (spot(stubs[0])?, spot(stubs[1])?);
    let first = heading(outs[0])?;
    let last = (heading(outs[1])? + 2) % 4;

    // A state is a spot, the way it was come to, and whether that was by a turn on the spot. Two
    // of those would lead back over the line.
    let states = xs.len() * ys.len() * 8;
    let mut cost = vec![f64::INFINITY; states];
    let mut from = vec![usize::MAX; states];
    let mut open = BinaryHeap::new();
    let begin = start * 8 + first * 2;
    cost[begin] = 0.0;
    // The bits of numbers from zero up are in the order of the numbers.
    open.push(Reverse((0u64, begin)));
    let mut done = None;
    while let Some(Reverse((bits, state))) = open.pop() {
        let so_far = f64::from_bits(bits);
        if so_far > cost[state] {
            continue;
        }
        let (at, way) = (state / 8, state / 2 % 4);
        if at == goal && way == last {
            done = Some(state);
            break;
        }
        let mut reach = |next: usize, more: f64| {
            if so_far + more < cost[next] {
                cost[next] = so_far + more;
                from[next] = state;
                open.push(Reverse(((so_far + more).to_bits(), next)));
            }
        };
        if state % 2 == 0 {
            for turned in [(way + 1) % 4, (way + 3) % 4] {
                reach(at * 8 + turned * 2 + 1, TURN);
            }
        }
        let (x, y) = (at % xs.len(), at / xs.len());
        let next = match way {
            0 if x + 1 < xs.len() => at + 1,
            1 if y + 1 < ys.len() => at + xs.len(),
            2 if x > 0 => at - 1,
            3 if y > 0 => at - xs.len(),
            _ => continue,
        };
        let (p, q) = (point(at), point(next));
        if !walls.iter().any(|wall| meets(*wall, p, q)) {
            reach(
                next * 8 + way * 2,
                (p[0] - q[0]).abs() + (p[1] - q[1]).abs(),
            );
        }
    }
    let mut state = done?;
    let mut points = vec![ends[1], stubs[1]];
    while state != begin {
        state = from[state];
        points.push(point(state / 8));
    }
    points.push(ends[0]);
    points.reverse();
    points.dedup_by(|a, b| (a[0] - b[0]).abs() + (a[1] - b[1]).abs() < 1e-6);
    Some(tidy(points))
}

/// Lays a line between two ends, from what they are attached to if they are. An elbow goes around
/// `walls`.
pub fn set_ends(
    object: &mut Object,
    ends: [P; 2],
    binds: [Option<Bind>; 2],
    all: &[Arc<Object>],
    walls: &[Wall],
) {
    let find = |id: u64| all.iter().find(|o| o.id == id);
    if let Some(to) = settle(object, ends, binds, find) {
        lay(object, to, walls);
    }
}

/// Where a line's ends come to lie, the ways out from there and what they are attached to.
struct Laid {
    ends: [P; 2],
    outs: [P; 2],
    binds: [Option<Bind>; 2],
}

/// `None` for what is no line. `find` gives the object with an id.
fn settle<'a>(
    object: &Object,
    ends: [P; 2],
    binds: [Option<Bind>; 2],
    find: impl Fn(u64) -> Option<&'a Arc<Object>>,
) -> Option<Laid> {
    let Body::Shape(shape) = &object.body else {
        return None;
    };
    let Form::Line(route, _) = shape.entry.form else {
        return None;
    };
    let targets = binds.map(|bind| {
        let bind = bind.filter(|bind| bind.object != object.id)?;
        Some((find(bind.object)?, bind))
    });
    // Each end aims at the other, or at the middle of what the other is attached to.
    let aims = [0, 1].map(|i| match targets[i] {
        Some((target, Bind { at: Some(at), .. })) => spot(&target.frame, at),
        Some((target, _)) => target.frame.center,
        None => ends[i],
    });
    let laid = [0, 1].map(|i| match targets[i] {
        Some((target, bind)) => resolve(target, bind, aims[1 - i], route, shape.look.gap),
        None => (ends[i], free(ends[i], aims[1 - i])),
    });
    Some(Laid {
        ends: laid.map(|(at, _)| at),
        outs: laid.map(|(_, out)| out),
        binds: targets.map(|target| target.map(|(_, bind)| bind)),
    })
}

fn lay(object: &mut Object, to: Laid, walls: &[Wall]) {
    let Body::Shape(shape) = &mut object.body else {
        return;
    };
    let Form::Line(route, _) = shape.entry.form else {
        return;
    };
    shape.binds = to.binds;
    // A straight line bent by hand, which other programs have, keeps its bends.
    if route == Route::Straight && shape.points.len() > 2 {
        let old = shape.world_points(&object.frame);
        let points = carried(&old, to.ends);
        shape.place(&mut object.frame, &points);
        return;
    }
    let points = path(route, to.ends, to.outs, shape.look.bend / 100.0, walls);
    shape.place(&mut object.frame, &points);
}

/// The same line between other ends: moved, turned and scaled as a whole.
fn carried(points: &[P], to: [P; 2]) -> Vec<P> {
    let (from, last) = (points[0], points[points.len() - 1]);
    let span = |a: P, b: P| [b[0] - a[0], b[1] - a[1]];
    let (old, new) = (span(from, last), span(to[0], to[1]));
    let length = old[0] * old[0] + old[1] * old[1];
    if length < 1e-9 {
        // A loop only moves.
        return points
            .iter()
            .map(|p| [p[0] - from[0] + to[0][0], p[1] - from[1] + to[0][1]])
            .collect();
    }
    let turn = [
        (old[0] * new[0] + old[1] * new[1]) / length,
        (old[0] * new[1] - old[1] * new[0]) / length,
    ];
    points
        .iter()
        .map(|&p| {
            let [x, y] = span(from, p);
            [
                to[0][0] + x * turn[0] - y * turn[1],
                to[0][1] + x * turn[1] + y * turn[0],
            ]
        })
        .collect()
}

/// The world ends of a line.
pub fn ends(object: &Object) -> Option<[P; 2]> {
    let Body::Shape(shape) = &object.body else {
        return None;
    };
    if !shape.entry.is_line() {
        return None;
    }
    let points = shape.world_points(&object.frame);
    Some([*points.first()?, *points.last()?])
}

/// What of `all` is not in `other` as it is.
fn news<'a>(all: &'a [Arc<Object>], other: &[Arc<Object>]) -> Vec<&'a Arc<Object>> {
    let old: HashSet<u64> = other.iter().map(|o| o.rev).collect();
    all.iter().filter(|o| !old.contains(&o.rev)).collect()
}

/// Brings every attached line back to what it is attached to, and elbows around what has come into
/// their way since `before`. Those that went around something that is gone from there go straight
/// again. Only what `shows` is in the way.
pub fn follow(all: &mut [Arc<Object>], before: &[Arc<Object>], shows: impl Fn(&Object) -> bool) {
    let is_elbow = |shape: &ShapeBody| matches!(shape.entry.form, Form::Line(Route::Elbow, _));
    let follows = |o: &Object| match &o.body {
        Body::Shape(shape) => shape.binds.iter().any(Option::is_some) || is_elbow(shape),
        _ => false,
    };
    let lines: Vec<usize> = (0..all.len()).filter(|&i| follows(&all[i])).collect();
    if lines.is_empty() {
        return;
    }
    let places: HashMap<u64, usize> = all.iter().enumerate().map(|(i, o)| (o.id, i)).collect();
    // Most changes are to a few objects that lie together.
    let same = |(a, b): &(&Arc<Object>, &Arc<Object>)| a.rev == b.rev;
    let start = before.iter().zip(all.iter()).take_while(same).count();
    let (old, new) = (&before[start..], &all[start..]);
    let back = old.iter().rev().zip(new.iter().rev());
    let tail = back.take_while(same).count();
    let (old, new) = (&old[..old.len() - tail], &new[..new.len() - tail]);
    let (gone, come) = (news(old, new), news(new, old));
    let changed: HashSet<u64> = come.iter().map(|o| o.id).collect();
    let come = walls(come.into_iter().filter(|o| shows(o)));
    let gone = walls(gone.into_iter().filter(|o| shows(o)));
    // An elbow that went around one of these ran right beside it.
    let beside = STUB + 1.0;
    let grown = |[l, t, r, b]: Wall| [l - beside, t - beside, r + beside, b + beside];
    let gone: Vec<Wall> = gone.into_iter().map(grown).collect();
    let mut standing: Option<Vec<Wall>> = None;
    for i in lines {
        let (Body::Shape(shape), Some(ends)) = (&all[i].body, ends(&all[i])) else {
            continue;
        };
        let find = |id: u64| places.get(&id).map(|&at| &all[at]);
        let Some(to) = settle(&all[i], ends, shape.binds, find) else {
            continue;
        };
        // One whose ends stay keeps its way between them, which may be another program's.
        let far = |k: usize| (0..2).any(|i| (ends[k][i] - to.ends[k][i]).abs() > 1e-3);
        let moved = to.binds != shape.binds || far(0) || far(1);
        let elbow = is_elbow(shape);
        let met = || {
            let points = shape.world_points(&all[i].frame);
            come.iter().chain(&gone).any(|wall| blocked(&points, *wall))
        };
        if !moved && (!elbow || changed.contains(&all[i].id) || !met()) {
            continue;
        }
        if elbow && standing.is_none() {
            standing = Some(walls(all.iter().filter(|o| shows(o))));
        }
        let walls = standing.as_deref().unwrap_or_default();
        all[i] = all[i].with(|o| lay(o, to, walls));
    }
}

/// Points a copied line at the copies of what it was attached to, and lets go of the rest.
pub fn remap(object: &mut Object, ids: &HashMap<u64, u64>) {
    if let Body::Shape(shape) = &mut object.body {
        shape.binds = shape.binds.map(|bind| {
            let bind = bind?;
            Some(Bind {
                object: *ids.get(&bind.object)?,
                ..bind
            })
        });
    }
}

/// Lets go of what a moved line was attached to, unless that moved along.
pub fn detach(object: &mut Object, along: &[u64]) {
    if let Body::Shape(shape) = &mut object.body {
        shape.binds = shape
            .binds
            .map(|bind| bind.filter(|b| along.contains(&b.object)));
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Look, entry};
    use super::*;

    fn boxed(l: f64, t: f64) -> Object {
        Object::new(
            Frame::around([l, t, l + 100.0, t + 60.0]),
            Body::Shape(ShapeBody::new(entry("rect"), Look::default())),
        )
    }

    fn line(id: &str) -> Object {
        Object::new(
            Frame::around([0.0; 4]),
            Body::Shape(ShapeBody::new(entry(id), Look::default())),
        )
    }

    #[test]
    fn elbows_only_turn_at_right_angles_and_reach_both_ends() {
        let ways = [[1.0, 0.0], [-1.0, 0.0], [0.0, 1.0], [0.0, -1.0]];
        for out in ways {
            for back in ways {
                for b in [[200.0, 80.0], [-150.0, 40.0], [10.0, -90.0], [0.0, 200.0]] {
                    let points = elbow([0.0, 0.0], out, b, back, 0.5);
                    assert_eq!((points[0], points[points.len() - 1]), ([0.0, 0.0], b));
                    for p in points.windows(2) {
                        let d = [(p[0][0] - p[1][0]).abs(), (p[0][1] - p[1][1]).abs()];
                        assert!(d[0] < 1e-6 || d[1] < 1e-6, "{points:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn an_attached_line_follows_and_lets_go_of_what_is_gone() {
        let (a, b) = (boxed(0.0, 0.0), boxed(300.0, 0.0));
        let bind = |o: &Object| {
            Some(Bind {
                object: o.id,
                at: None,
            })
        };
        let binds = [bind(&a), bind(&b)];
        let mut all = vec![Arc::new(a), Arc::new(b)];
        let mut connector = line("arrow");
        set_ends(&mut connector, [[0.0; 2]; 2], binds, &all, &[]);
        let at = ends(&connector).unwrap();
        assert!((at[0][0] - 104.0).abs() < 1e-3 && (at[1][0] - 296.0).abs() < 1e-3);
        all.push(Arc::new(connector));
        let rev = all[2].rev;
        let before = all.clone();
        follow(&mut all, &before, |_| true);
        assert_eq!(all[2].rev, rev);

        all[1] = all[1].with(|o| o.frame.center[0] += 50.0);
        follow(&mut all, &before, |_| true);
        assert!((ends(&all[2]).unwrap()[1][0] - 346.0).abs() < 1e-3);

        let before = all.clone();
        all.remove(1);
        follow(&mut all, &before, |_| true);
        let Body::Shape(shape) = &all[1].body else {
            panic!()
        };
        assert!(shape.binds[0].is_some() && shape.binds[1].is_none());
        assert!((ends(&all[1]).unwrap()[1][0] - 346.0).abs() < 1e-3);
    }

    fn turns(object: &Object) -> Vec<P> {
        let Body::Shape(shape) = &object.body else {
            panic!()
        };
        shape.world_points(&object.frame)
    }

    #[test]
    fn elbows_go_around_what_is_between_their_ends() {
        let ways = [[1.0, 0.0], [-1.0, 0.0], [0.0, 1.0], [0.0, -1.0]];
        // One in the middle, and two with a narrow gap between them.
        let walls = [
            [150.0, -40.0, 220.0, 60.0],
            [150.0, 70.0, 220.0, 300.0],
            [-90.0, -200.0, -40.0, 200.0],
        ];
        for out in ways {
            for back in ways {
                for b in [[400.0, 0.0], [400.0, 90.0], [-200.0, 30.0], [185.0, -120.0]] {
                    let points = around([[0.0, 0.0], b], [out, back], 0.5, &walls);
                    assert_eq!((points[0], points[points.len() - 1]), ([0.0, 0.0], b));
                    assert!(!walls.iter().any(|w| blocked(&points, *w)), "{points:?}");
                    for p in points.windows(2) {
                        let d = [(p[0][0] - p[1][0]).abs(), (p[0][1] - p[1][1]).abs()];
                        assert!(d[0] < 1e-5 || d[1] < 1e-5, "{points:?}");
                    }
                }
            }
        }
        // What an end lies in is no reason to give up on the rest.
        let inside = [[-10.0, -10.0, 10.0, 10.0], walls[0]];
        let points = around([[0.0; 2], [400.0, 0.0]], [ways[0], ways[1]], 0.5, &inside);
        assert!(!blocked(&points, walls[0]));
    }

    #[test]
    fn elbows_make_way_for_what_comes_and_go_straight_once_it_is_gone() {
        let bind = |o: &Object| {
            Some(Bind {
                object: o.id,
                at: None,
            })
        };
        let (a, b) = (boxed(0.0, 0.0), boxed(500.0, 0.0));
        let mut connector = line("elbow");
        let binds = [bind(&a), bind(&b)];
        let mut all = vec![Arc::new(a), Arc::new(b), Arc::new(boxed(250.0, 400.0))];
        set_ends(&mut connector, [[0.0; 2]; 2], binds, &all, &walls(&all));
        all.push(Arc::new(connector));
        let (apart, straight) = (all.clone(), turns(&all[3]));
        assert_eq!(straight.len(), 2);

        all[2] = all[2].with(|o| o.frame.center[1] = 30.0);
        let mut unseen = all.clone();
        let hidden = all[2].id;
        follow(&mut unseen, &apart, |o| o.id != hidden);
        assert_eq!(unseen[3].rev, apart[3].rev);

        follow(&mut all, &apart, |_| true);
        assert!(!blocked(&turns(&all[3]), all[2].frame.bounds(0.0)));

        let between = all.clone();
        all[2] = apart[2].clone();
        follow(&mut all, &between, |_| true);
        assert_eq!(turns(&all[3]).len(), 2);
    }

    #[test]
    fn ends_settle_on_sides_and_corners() {
        let all = [Arc::new(boxed(0.0, 0.0))];
        let (bind, at) = snap_end(&all, [103.0, 28.0], 12.0, 0).unwrap();
        assert_eq!((bind.at, at), (Some([0.5, 0.0]), [100.0, 30.0]));
        assert_eq!(snap_end(&all, [50.0, 30.0], 12.0, 0).unwrap().0.at, None);
        assert!(snap_end(&all, [150.0, 30.0], 12.0, 0).is_none());
    }
}
