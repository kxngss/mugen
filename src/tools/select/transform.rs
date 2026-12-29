//! Moving, scaling, turning and mirroring what is selected, and snapping while that happens.

use super::Grip;
use super::List;
use super::change;
use super::free;
use crate::canvas::Canvas;
use crate::object::frame::{Frame, join};
use crate::object::text::Sizing;
use crate::object::{Body, Object, shape};
use crate::tools::pencil::stepped;
use crate::tools::tool_options::degrees;
use rune::Mods;
use std::sync::Arc;

/// Carries an object along as the box `from` becomes `to`. `sides` tells which sides were
/// dragged: both for a corner.
pub(super) fn stretch(o: &mut Object, from: &Frame, to: &Frame, sides: [bool; 2]) {
    let by = [0, 1].map(|i| {
        if from.size[i] > 1e-9 {
            to.size[i] / from.size[i]
        } else {
            1.0
        }
    });
    let alone = o.frame == *from;
    let mirrored = [0, 1].map(|i| to.flip[i] != from.flip[i]);
    let at = {
        let [x, y] = Frame {
            flip: [false; 2],
            ..*from
        }
        .to_local(o.frame.center);
        let sign = mirrored.map(|m| if m { -1.0 } else { 1.0 });
        Frame {
            flip: [false; 2],
            ..*to
        }
        .to_world([x * by[0] * sign[0], y * by[1] * sign[1]])
    };
    let even = (by[0] * by[1]).abs().sqrt();
    // A turned object in a box that is not can only grow evenly, or by swapped sides.
    let turned = (o.frame.angle - from.angle).rem_euclid(std::f64::consts::PI);
    let own = if turned < 1e-3 || turned > std::f64::consts::PI - 1e-3 {
        by
    } else if (turned - std::f64::consts::FRAC_PI_2).abs() < 1e-3 {
        [by[1], by[0]]
    } else {
        [even; 2]
    };
    let size = [0, 1].map(|i| o.frame.size[i] * own[i]);
    let single = sides[0] != sides[1];
    match &mut o.body {
        Body::Text(body) if single && alone => {
            // A side changes the box, not the letters.
            body.look.sizing = match body.look.sizing {
                Sizing::Fixed => Sizing::Fixed,
                _ if sides[1] => Sizing::Fixed,
                _ => Sizing::Height,
            };
            o.frame = Frame {
                size,
                center: at,
                ..o.frame
            };
            // Wrapped anew, the top stays and the foot moves.
            let top = o.frame.to_world([0.0, -size[1] / 2.0]);
            o.frame = body.fit(&o.frame);
            let now = o.frame.to_world([0.0, -o.frame.size[1] / 2.0]);
            if sides[0] {
                o.frame.center = [0, 1].map(|i| o.frame.center[i] + top[i] - now[i]);
            }
        }
        Body::Text(body) => {
            let look = &mut body.look;
            look.scale(even);
            look.padding *= even;
            look.radius *= even;
            look.border *= even;
            o.frame = Frame {
                size: o.frame.size.map(|v| v * even),
                center: at,
                ..o.frame
            };
            o.frame = body.fit(&o.frame);
            o.frame.center = at;
        }
        Body::Math(body) => {
            // Its letters only ever grow evenly.
            body.look.scale(even);
            o.frame = body.fit(&Frame {
                size: o.frame.size.map(|v| v * even),
                center: at,
                ..o.frame
            });
            o.frame.center = at;
        }
        Body::Data(body) => {
            // The box changes, not the letters, and nothing is ever mirrored.
            o.frame = Frame {
                size,
                center: at,
                flip: [false; 2],
                ..o.frame
            };
            if sides[1] || !alone {
                body.stretch_rows(own[1]);
            }
            o.frame = body.fit(&o.frame);
        }
        Body::Graph(body) => {
            // As for a chart.
            o.frame = body.fit(&Frame {
                size,
                center: at,
                flip: [false; 2],
                ..o.frame
            });
        }
        _ => {
            o.frame.size = size;
            o.frame.center = at;
            for i in 0..2 {
                if mirrored[i] {
                    mirror(&mut o.frame, i, from.angle);
                }
            }
        }
    }
}

/// Turns a frame into its mirror image in place, across the axis `i` of a box at `angle`.
pub(super) fn mirror(frame: &mut Frame, i: usize, angle: f64) {
    frame.angle = 2.0 * angle - frame.angle;
    frame.flip[i] = !frame.flip[i];
}

pub(super) fn turn_around(o: &mut Object, center: [f64; 2], angle: f64) {
    if angle == 0.0 {
        return;
    }
    let (sin, cos) = angle.sin_cos();
    let [x, y] = [0, 1].map(|i| o.frame.center[i] - center[i]);
    o.frame.center = [center[0] + x * cos - y * sin, center[1] + x * sin + y * cos];
    o.frame.angle += angle;
}

/// The page with a handle dragged from `from` to `at`.
pub(super) fn gripped(
    c: &mut Canvas,
    grip: Grip,
    frame: &Frame,
    from: [f64; 2],
    at: [f64; 2],
    before: &[Arc<Object>],
    mods: Mods,
) -> List {
    let ids = free(&c.selected_in(before));
    let by = [at[0] - from[0], at[1] - from[1]];
    match grip {
        Grip::Turn => {
            let angle = |p: [f64; 2]| (p[1] - frame.center[1]).atan2(p[0] - frame.center[0]);
            let mut turn = angle(at) - angle(from);
            let end = degrees(frame.angle + turn);
            let step = c.kit.now.select.turn_step;
            let near = (end / 90.0).round() * 90.0;
            if mods.shift {
                turn = ((end / step).round() * step).to_radians() - frame.angle;
            } else if (end - near).abs() < 2.0 {
                turn = near.to_radians() - frame.angle;
            }
            change(before, &ids, |o| {
                turn_around(o, frame.center, turn);
                shape::detach(o, &ids);
            })
        }
        Grip::Edge(x, y) => {
            let set = &c.kit.now.select;
            let single = x == 0.0 || y == 0.0;
            let letters = matches!(&before.iter().filter(|o| ids.contains(&o.id)).collect::<Vec<_>>()[..], [o] if matches!(o.body, Body::Text(_)));
            let pictures = before
                .iter()
                .filter(|o| ids.contains(&o.id))
                .all(|o| matches!(o.body, Body::Image(_)));
            // A formula has no box to change, so its sides make all of it larger too.
            let formula = matches!(&before.iter().filter(|o| ids.contains(&o.id)).collect::<Vec<_>>()[..], [o] if matches!(o.body, Body::Math(_)));
            // Tables and formulas do not come out mirrored either.
            let upright = letters
                || before.iter().filter(|o| ids.contains(&o.id)).any(|o| {
                    matches!(
                        o.body,
                        Body::Data(_) | Body::Math(_) | Body::Graph(_) | Body::Audio(_)
                    )
                });
            let even = if letters {
                !single
            } else if formula {
                true
            } else if pictures && !single {
                // Pictures keep their proportions, unless Shift says otherwise.
                !mods.shift
            } else {
                set.aspect != mods.shift
            };
            let start = Frame {
                flip: [false; 2],
                ..*frame
            };
            let [w, h] = start.size;
            let edge = start.to_world([x * w / 2.0, y * h / 2.0]);
            let mut to = [edge[0] + by[0], edge[1] + by[1]];
            if start.angle == 0.0 && !even {
                let snap = snap(c, [to[0], to[1], to[0], to[1]], [x != 0.0, y != 0.0], mods);
                to = [to[0] + snap[0], to[1] + snap[1]];
            }
            let p = start.to_local(to);
            // Alt grows it from the middle.
            let (hold, share) = if mods.alt {
                ([0.0; 2], 2.0)
            } else {
                ([-x * w / 2.0, -y * h / 2.0], 1.0)
            };
            let mut scale = [
                if x == 0.0 || w < 1e-9 {
                    1.0
                } else {
                    (p[0] - hold[0]) * x * share / w
                },
                if y == 0.0 || h < 1e-9 {
                    1.0
                } else {
                    (p[1] - hold[1]) * y * share / h
                },
            ];
            if even {
                let one = if single {
                    if x == 0.0 { scale[1] } else { scale[0] }
                } else {
                    (scale[0] * w * w + scale[1] * h * h) / (w * w + h * h).max(1e-9)
                };
                scale = [one; 2];
            }
            // Letters do not go through zero and come out mirrored.
            let least = [w, h].map(|v| 1.0 / v.max(1.0));
            let scale = [0, 1].map(|i| {
                if upright {
                    scale[i].max(least[i])
                } else if scale[i].abs() < least[i] {
                    least[i]
                } else {
                    scale[i]
                }
            });
            let center = [0, 1].map(|i| hold[i] - hold[i] * scale[i]);
            let next = Frame {
                center: start.to_world(center),
                size: [w * scale[0].abs(), h * scale[1].abs()],
                angle: start.angle,
                flip: [0, 1].map(|i| frame.flip[i] != (scale[i] < 0.0)),
            };
            let sides = [x != 0.0, y != 0.0];
            change(before, &ids, |o| {
                stretch(o, frame, &next, sides);
                shape::detach(o, &ids);
            })
        }
        Grip::End(i) => {
            let Some(line) = before.iter().find(|o| ids.contains(&o.id)) else {
                return before.to_vec();
            };
            let (Some(mut ends), Body::Shape(body)) = (shape::ends(line), &line.body) else {
                return before.to_vec();
            };
            let mut binds = body.binds;
            let reach = 12.0 / c.zoom();
            let to = [ends[i][0] + by[0], ends[i][1] + by[1]];
            let found = shape::snap_end(before, to, reach, line.id)
                .filter(|_| !mods.cmd && c.kit.now.shapes.connect);
            (binds[i], ends[i]) = match found {
                Some((bind, p)) => (Some(bind), p),
                None if mods.shift => (None, stepped(ends[1 - i], to, 15.0)),
                None => (None, to),
            };
            let walls = shape::walls(before.iter().filter(|o| c.shows(o)));
            change(before, &[line.id], |o| {
                shape::set_ends(o, ends, binds, before, &walls)
            })
        }
        Grip::Label => change(before, &ids, |o| {
            let Body::Shape(body) = &mut o.body else {
                return;
            };
            let track = body.track(o.frame.size);
            let Some((start, _)) = shape::label::along(&track, body.look.label_at / 100.0) else {
                return;
            };
            let start = o.frame.to_world(start);
            let to = o.frame.to_local([start[0] + by[0], start[1] + by[1]]);
            let share = (shape::label::nearest(&track, to) * 100.0).round();
            // The middle holds on to it a little.
            body.look.label_at = if (share - 50.0).abs() <= 2.0 && !mods.cmd {
                50.0
            } else {
                share
            };
        }),
        Grip::Bend => {
            let Some(line) = before.iter().find(|o| ids.contains(&o.id)) else {
                return before.to_vec();
            };
            let (Some(ends), Body::Shape(body)) = (shape::ends(line), &line.body) else {
                return before.to_vec();
            };
            let span = [ends[1][0] - ends[0][0], ends[1][1] - ends[0][1]];
            // Along the way the line first sets off in.
            let way = line.lines()[0]
                .windows(2)
                .next()
                .map_or([1.0, 0.0], |p| [p[1][0] - p[0][0], p[1][1] - p[0][1]]);
            let i = usize::from(way[0].abs() < way[1].abs());
            let share = by[i] / if span[i].abs() < 1.0 { 1.0 } else { span[i] };
            let bend = (body.look.bend + share * 100.0).clamp(0.0, 100.0).round();
            let binds = body.binds;
            let walls = shape::walls(before.iter().filter(|o| c.shows(o)));
            change(before, &[line.id], |o| {
                if let Body::Shape(body) = &mut o.body {
                    body.look.bend = bend;
                }
                shape::set_ends(o, ends, binds, before, &walls);
            })
        }
    }
}

/// How far to move a box so it lines up with something, and the guides that show with what.
/// `on` tells which directions may move. Ctrl leaves it where it is.
pub fn snap(c: &mut Canvas, rect: [f64; 4], on: [bool; 2], mods: Mods) -> [f64; 2] {
    c.guides.clear();
    let set = &c.kit.now.select;
    if mods.cmd {
        return [0.0; 2];
    }
    let reach = set.snap_reach / c.zoom();
    let view = c.world_view();
    let mut targets: Vec<[f64; 4]> = Vec::new();
    if set.snap {
        targets.extend(
            c.objects()
                .iter()
                .filter(|o| !c.selection.contains(&o.id) && c.shows(o))
                .map(|o| o.frame.bounds(0.0))
                .filter(|b| crate::object::frame::overlap(*b, view)),
        );
    }
    if set.snap_sheet {
        targets.extend(c.paper().sheet());
    }
    let (guides, grid) = (set.guides, set.snap_grid);
    let origin = match c.paper().sheet() {
        // Lines are ruled from the top, everything else from the middle.
        Some([_, t, ..]) if c.paper().model == crate::pages::paper::Model::Lines => {
            [c.paper().center[0], t]
        }
        Some(_) => c.paper().center,
        None => [0.0; 2],
    };
    let cell = c.paper().cell;
    let mut by = [0.0; 2];
    let mut found = Vec::new();
    let mut gaps = Vec::new();
    // A corner or an edge being pulled comes as a point, which has no room beside it to match.
    let point = rect[0] == rect[2] && rect[1] == rect[3];
    let spaced = set.snap && !point && crate::app::features::Part::EvenSpacing.is_on();
    for i in (0..2).filter(|&i| on[i]) {
        let own = [rect[i], (rect[i] + rect[i + 2]) / 2.0, rect[i + 2]];
        let best = targets
            .iter()
            .flat_map(|t| [t[i], (t[i] + t[i + 2]) / 2.0, t[i + 2]].map(|line| (line, *t)))
            .flat_map(|(line, t)| own.map(|v| (line - v, line, t)))
            .filter(|(away, ..)| away.abs() <= reach)
            .min_by(|a, b| a.0.abs().total_cmp(&b.0.abs()));
        let even = spaced
            .then(|| evenly(rect, &targets, i, reach))
            .flatten()
            .filter(|(away, _)| best.is_none_or(|best| away.abs() < best.0.abs()));
        if let Some((away, lines)) = even {
            by[i] = away;
            gaps.extend(lines);
        } else if let Some((away, line, target)) = best {
            by[i] = away;
            found.push((i, line, target));
        } else if grid && cell[i] > 0.0 {
            let cells = ((own[0] - origin[i]) / cell[i]).round();
            by[i] = cells * cell[i] + origin[i] - own[0];
        }
    }
    if guides {
        let moved = [
            rect[0] + by[0],
            rect[1] + by[1],
            rect[2] + by[0],
            rect[3] + by[1],
        ];
        c.guides = found
            .into_iter()
            .map(|(i, line, target)| {
                let [l, t, r, b] = join(moved, target);
                if i == 0 {
                    [[line, t], [line, b]]
                } else {
                    [[l, line], [r, line]]
                }
            })
            .collect();
        c.guides.extend(gaps);
    }
    by
}

/// How far along axis `i` to move a box so that the room beside it matches: the same on both
/// sides between two neighbors, or the same as between the two before or after it. With it, a
/// line across each of the matching gaps.
// shortcut: tries every pair in the same row. Sort by position if large boards drag slowly.
fn evenly(
    rect: [f64; 4],
    others: &[[f64; 4]],
    i: usize,
    reach: f64,
) -> Option<(f64, [[[f64; 2]; 2]; 2])> {
    let j = 1 - i;
    let size = rect[i + 2] - rect[i];
    let row: Vec<&[f64; 4]> = others
        .iter()
        .filter(|o| o[j] < rect[j + 2] && o[j + 2] > rect[j])
        .collect();
    let level = (rect[j] + rect[j + 2]) / 2.0;
    let line = |from: f64, to: f64| {
        if i == 0 {
            [[from, level], [to, level]]
        } else {
            [[level, from], [level, to]]
        }
    };
    let mut best: Option<(f64, [[[f64; 2]; 2]; 2])> = None;
    for a in &row {
        for b in &row {
            let gap = b[i] - a[i + 2];
            if gap < 0.0 {
                continue;
            }
            // Whether nothing lies between two places. What goes around both boxes does not count.
            let clear = |from: f64, to: f64| {
                !row.iter().any(|o| {
                    let around = o[i] <= a[i] && o[i + 2] >= b[i + 2];
                    o[i] < to && o[i + 2] > from && !around
                })
            };
            // Where the box would begin, and the gaps that then match.
            let middle = (a[i + 2] + b[i] - size) / 2.0;
            let after = b[i + 2] + gap;
            let before = a[i] - gap - size;
            let places = [
                (gap >= size).then(|| {
                    (middle, [line(a[i + 2], middle), line(middle + size, b[i])])
                }),
                Some((after, [line(a[i + 2], b[i]), line(b[i + 2], after)])),
                Some((before, [line(before + size, a[i]), line(a[i + 2], b[i])])),
            ];
            for (at, lines) in places.into_iter().flatten() {
                let away = at - rect[i];
                if away.abs() <= reach
                    && best.is_none_or(|best| away.abs() < best.0.abs())
                    && clear(a[i + 2], b[i])
                    && lines.iter().all(|[from, to]| clear(from[i], to[i]))
                {
                    best = Some((away, lines));
                }
            }
        }
    }
    best
}

/// Moves the selection by arrow keys. Presses in a row are steps of their own.
pub fn nudge(c: &mut Canvas, way: [f64; 2], big: bool) -> bool {
    let ids = free(&c.selected());
    if ids.is_empty() {
        return false;
    }
    let set = &c.kit.now.select;
    let step = if big { set.big_nudge } else { set.nudge };
    let list = change(c.objects(), &ids, |o| {
        o.frame.center = [
            o.frame.center[0] + way[0] * step,
            o.frame.center[1] + way[1] * step,
        ];
        shape::detach(o, &ids);
    });
    c.commit_objects(list);
    true
}

#[cfg(test)]
mod tests {
    use super::evenly;

    #[test]
    fn a_box_snaps_midway_between_two_and_after_them() {
        let others = [[0.0, 0.0, 10.0, 10.0], [50.0, 0.0, 60.0, 10.0]];
        let midway = evenly([23.0, 0.0, 33.0, 10.0], &others, 0, 4.0).unwrap();
        assert_eq!(midway.0, 2.0);
        let after = evenly([98.0, 0.0, 108.0, 10.0], &others, 0, 4.0).unwrap();
        assert_eq!(after.0, 2.0);
        assert!(evenly([23.0, 40.0, 33.0, 50.0], &others, 0, 4.0).is_none());
    }

    #[test]
    fn a_gap_with_something_in_it_is_not_matched_but_a_box_around_all_is_no_hindrance() {
        let mut others = vec![[0.0, 0.0, 10.0, 10.0], [50.0, 0.0, 60.0, 10.0]];
        others.push([-20.0, -20.0, 200.0, 40.0]);
        assert!(evenly([23.0, 0.0, 33.0, 10.0], &others, 0, 4.0).is_some());
        others.push([26.0, 0.0, 29.0, 10.0]);
        assert!(evenly([23.0, 0.0, 33.0, 10.0], &others, 0, 4.0).is_none());
    }
}
