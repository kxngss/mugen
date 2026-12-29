//! The handles around a selection: where they are, the pointer over them, and how they and the size
//! are drawn.

use super::Act;
use super::Grip;
use super::Work;
use super::frame;
use super::hit;
use super::place;
use crate::canvas::Canvas;
use crate::object::frame::{Frame, View};
use crate::object::{Body, Object, shape};
use crate::tools::eraser::area;
use crate::tools::tool_options::degrees;
use crate::tools::{Handles, Outline, Region, data, image, mind_map};
use rune::{Cursor, El, LineCap, Shape, StrokeStyle, el};
use std::sync::Arc;

/// Points from the box to the handle that turns it.
const STEM: f64 = 26.0;

/// Where the handles are, in the world.
fn grips(c: &Canvas, selected: &[Arc<Object>]) -> Vec<(Grip, [f64; 2])> {
    let Some(frame) = frame(selected).filter(|_| selected.iter().any(|o| !o.locked)) else {
        return Vec::new();
    };
    let frame = Frame {
        flip: [false; 2],
        ..frame
    };
    if let [one] = selected
        && let Some(ends) = shape::ends(one)
    {
        let mut grips = vec![(Grip::End(0), ends[0]), (Grip::End(1), ends[1])];
        if let Body::Shape(line) = &one.body
            && !matches!(
                line.entry.form,
                shape::Form::Line(shape::Route::Straight, _)
            )
        {
            // The middle, or beside it where words are.
            let way: Vec<_> = one.lines()[0].iter().map(|p| [p[0], p[1]]).collect();
            let words = (!line.words.is_empty()).then(|| line.text_frame(&one.frame));
            let mut spots = [0.5, 0.25, 0.75].map(|share| {
                shape::label::along(&way, share).map_or(ends[0], |(at, _)| at)
            }).into_iter();
            let middle = spots.next().unwrap_or(ends[0]);
            let clear = |p: &[f64; 2]| words.is_none_or(|words| !words.contains(*p, 0.0));
            let spot = [middle].into_iter().chain(spots).find(clear).unwrap_or(middle);
            grips.insert(0, (Grip::Bend, spot));
        }
        return grips;
    }
    let [w, h] = frame.size;
    let mut grips = Vec::new();
    let gap = STEM / c.zoom();
    // The nodes of a mind map stay upright.
    if !matches!(selected, [one] if mind_map::is_node(one)) {
        grips.push((Grip::Turn, frame.to_world([0.0, -h / 2.0 - gap])));
    }
    for y in [-1.0, 0.0, 1.0] {
        for x in [-1.0, 0.0, 1.0] {
            // Sides of a small box have no room beside the corners, and a flat one has none.
            let along: f64 = if x == 0.0 { w } else { h };
            let side = x == 0.0 || y == 0.0;
            if (x, y) == (0.0, 0.0) || side && along * c.zoom() < 36.0 {
                continue;
            }
            grips.push((Grip::Edge(x, y), frame.to_world([x * w / 2.0, y * h / 2.0])));
        }
    }
    grips
}

pub(super) fn grip_at(c: &Canvas, at: [f64; 2]) -> Option<Grip> {
    let reach = (c.kit.now.select.handle / 2.0 + 5.0) / c.zoom();
    grips(c, &c.selected())
        .into_iter()
        .rev()
        .map(|(grip, p)| (grip, (p[0] - at[0]).hypot(p[1] - at[1])))
        .filter(|(_, away)| *away <= reach)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(grip, _)| grip)
        .or_else(|| on_label(c, at).then_some(Grip::Label))
}

/// Whether a point is on the words of the one line that is selected.
fn on_label(c: &Canvas, at: [f64; 2]) -> bool {
    let selected = c.selected();
    let [one] = &selected[..] else {
        return false;
    };
    matches!(&one.body, Body::Shape(line) if line.entry.is_path()
        && !one.locked
        && !line.words.is_empty()
        && line.text_frame(&one.frame).contains(at, 0.0))
}

/// Whether there is a handle at a point of the board.
pub fn gripping(c: &Canvas, at: [f64; 2]) -> bool {
    grip_at(c, at).is_some()
}

pub fn cursor(c: &Canvas, at: [f64; 2]) -> Cursor {
    if let Some(cursor) = image::cursor(c, at)
        .or_else(|| crate::tools::audio::cursor(c, at))
        .or_else(|| data::cursor(c, at))
    {
        return cursor;
    }
    if let crate::tools::Work::Select(work) = &c.work {
        return match &work.act {
            Act::Move { .. } if work.moved => Cursor::Move,
            Act::Grip { grip, frame } => grip_cursor(*grip, frame, true),
            _ => Cursor::Default,
        };
    }
    let selected = c.selected();
    if let (Some(grip), Some(frame)) = (grip_at(c, at), frame(&selected)) {
        return grip_cursor(grip, &frame, false);
    }
    if hit(c, at).is_some_and(|o| !o.locked)
        || selected
            .iter()
            .any(|o| !o.locked && o.frame.contains(at, 0.0))
    {
        Cursor::Move
    } else {
        Cursor::Default
    }
}

fn grip_cursor(grip: Grip, frame: &Frame, held: bool) -> Cursor {
    match grip {
        Grip::Turn | Grip::Bend | Grip::End(_) | Grip::Label if held => Cursor::Grabbing,
        Grip::Turn | Grip::Bend | Grip::End(_) | Grip::Label => Cursor::Grab,
        Grip::Edge(x, y) => edge_cursor(x, y, frame.angle),
    }
}

/// The arrows that lie closest to the way a side or corner of a box at `angle` moves.
pub fn edge_cursor(x: f64, y: f64, angle: f64) -> Cursor {
    let way = degrees(y.atan2(x) + angle).rem_euclid(180.0);
    match ((way + 22.5) / 45.0) as i32 % 4 {
        0 => Cursor::ResizeEw,
        1 => Cursor::ResizeNwse,
        2 => Cursor::ResizeNs,
        _ => Cursor::ResizeNesw,
    }
}

/// Outlines, handles, guides and the area being marked, over the page.
pub fn overlay(c: &Canvas, view: &View) -> Option<Shape> {
    if image::cropped(c).is_some() {
        return None;
    }
    let set = &c.kit.now.select;
    let accent = set.accent.map_or(c.theme().accent, rune::Color::srgb);
    let mut shape = Shape::new();
    let selected = c.selected();
    let dashes = |dashed: bool| {
        let style = StrokeStyle::new();
        if dashed {
            style.with_dash_array([4.0, 4.0])
        } else {
            style
        }
    };
    let weight = set.weight as f32;
    let outline = |shape: Shape, corners: [[f64; 2]; 4], width: f32, dashed: bool| {
        shape.stroke_styled(
            corners.map(|p| view.point(p)).to_vec(),
            true,
            width,
            dashes(dashed),
            accent,
        )
    };
    let dashed = set.outline == Outline::Dashed;
    let typing = c.editing.is_some();
    let ends = matches!(&selected[..], [one] if shape::ends(one).is_some());
    if selected.len() > 1 {
        for o in &selected {
            shape = outline(shape, o.frame.corners(), (weight * 0.75).max(0.5), dashed);
        }
    }
    if let Some(frame) = frame(&selected).filter(|_| !ends) {
        let locked = selected.iter().all(|o| o.locked);
        shape = outline(shape, frame.corners(), weight, dashed || locked);
    }
    if c.tool() == crate::tools::Tool::Select && !typing {
        let grips = grips(c, &selected);
        if let (Some((Grip::Turn, top)), Some(frame)) = (grips.first(), frame(&selected)) {
            let foot = view.point(
                Frame {
                    flip: [false; 2],
                    ..frame
                }
                .to_world([0.0, -frame.size[1] / 2.0]),
            );
            shape = shape.segment(foot, view.point(*top), weight, LineCap::Butt, accent);
        }
        let angle = frame(&selected).map_or(0.0, |f| f.angle) as f32;
        for (grip, p) in grips {
            let turned = !matches!(grip, Grip::Edge(..));
            shape = handle(
                shape,
                view.point(p),
                angle,
                turned,
                set,
                accent,
                c.theme().on_selected,
            );
        }
    }
    if let crate::tools::Work::Select(Work { act: Act::Move { .. }, at, moved: true, .. }) = &c.work
        && let Some(on) = mind_map::target(c, *at)
    {
        shape = outline(shape, on.frame.corners(), weight * 2.0, false);
    }
    for guide in &c.guides {
        let [a, b] = guide.map(|p| view.point(p));
        shape = shape.segment(a, b, 1.0, LineCap::Butt, c.theme().guide);
    }
    if let crate::tools::Work::Select(Work {
        act: Act::Area { path, .. },
        from,
        moved: true,
        ..
    }) = &c.work
    {
        shape = marked(
            shape,
            &area(set.region, *from, path),
            set.region,
            view,
            accent,
        );
    }
    (!shape.is_empty()).then_some(shape)
}

/// One handle: round, or square and turned with its box.
fn handle(
    shape: Shape,
    p: [f32; 2],
    angle: f32,
    round: bool,
    set: &crate::tools::tool_options::Select,
    accent: rune::Color,
    paper: rune::Color,
) -> Shape {
    let half = (set.handle / 2.0) as f32;
    if round || set.handles == Handles::Round {
        return shape
            .segment(p, p, 2.0 * half + 1.5, LineCap::Round, accent)
            .segment(p, p, 2.0 * half - 1.5, LineCap::Round, paper);
    }
    let (sin, cos) = angle.sin_cos();
    let square = |by: f32| -> Vec<[f32; 2]> {
        [[-by, -by], [by, -by], [by, by], [-by, by]]
            .map(|[x, y]| [p[0] + x * cos - y * sin, p[1] + x * sin + y * cos])
            .to_vec()
    };
    shape
        .fill(square(half + 0.75), accent)
        .fill(square(half - 0.75), paper)
}

/// A selected box as the settings make it look.
pub fn sample(c: &Canvas, shape: Shape, frame: &Frame, view: &View) -> Shape {
    let set = &c.kit.now.select;
    let accent = set.accent.map_or(c.theme().accent, rune::Color::srgb);
    let style = match set.outline {
        Outline::Dashed => StrokeStyle::new().with_dash_array([4.0, 4.0]),
        _ => StrokeStyle::new(),
    };
    let corners = frame.corners().map(|p| view.point(p));
    let shape = shape.stroke_styled(corners.to_vec(), true, set.weight as f32, style, accent);
    corners.into_iter().fold(shape, |shape, p| {
        handle(shape, p, 0.0, false, set, accent, c.theme().on_selected)
    })
}

/// The area being marked, for selecting or erasing.
pub fn marked(
    shape: Shape,
    area: &[[f64; 2]],
    region: Region,
    view: &View,
    color: rune::Color,
) -> Shape {
    let points: Vec<[f32; 2]> = area.iter().map(|&p| view.point(p)).collect();
    let shape = if points.len() > 2 {
        let path = rune::shape::Path::new().polygon(points.clone());
        shape.fill_path_with(&path, rune::shape::FillRule::EvenOdd, color.alpha(0.1))
    } else {
        shape
    };
    let style = if region == Region::Lasso {
        StrokeStyle::new().with_dash_array([4.0, 4.0])
    } else {
        StrokeStyle::new()
    };
    shape.stroke_styled(points, true, 1.0, style, color)
}

/// The size or angle of what is being dragged, beside the pointer.
pub fn readout(c: &Canvas) -> Option<String> {
    let crate::tools::Work::Select(work) = &c.work else {
        return None;
    };
    if !c.kit.now.select.readout || !work.moved {
        return None;
    }
    let place = place(c);
    match &work.act {
        Act::Move { .. } => Some(format!("{}, {}", place.x.round(), place.y.round())),
        Act::Grip {
            grip: Grip::Turn,
            frame,
        } => {
            let o = c.selected().first()?.clone();
            let before = work.before.iter().find(|b| b.id == o.id)?;
            let turned = degrees(frame.angle + o.frame.angle - before.frame.angle);
            Some(format!("{}°", turned.round()))
        }
        Act::Grip { .. } => Some(format!("{} × {}", place.w.round(), place.h.round())),
        Act::Area { .. } => (!c.selection.is_empty()).then(|| c.selection.len().to_string()),
    }
}

/// A layer that only shows and never takes the pointer.
pub fn layer(shape: Shape) -> El {
    el().absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .instant_changes()
        .shape(shape)
}
