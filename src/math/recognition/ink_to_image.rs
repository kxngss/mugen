//! What the model gets to see: black marks on white, trimmed to what is drawn and as large as fits.

use super::Ask;
use crate::formats::scene::pixels::{Canvas, Px};
use crate::formats::scene::{Group, Item, Matrix, Painter, Path, Pen, ribbons};
use crate::object::{Body, Object};
use rune::Color;
use std::collections::HashMap;
use std::sync::atomic::AtomicBool;

/// The side of the square the model looks at.
pub const SIDE: usize = 448;
/// How thick the lines of handwriting are in there. The model reads this width best, so it takes the
/// place of the brush's own.
const PEN: f64 = 7.0;
/// The long side of the first, rough look that finds what is drawn.
const ROUGH: f64 = 1024.0;
/// What share of the strongest mark still counts as one.
const FAINT: f32 = 0.25;
/// The least difference from the paper that can be seen at all.
const SEEN: f32 = 0.04;

pub struct Sight {
    /// `SIDE` by `SIDE` numbers as the model takes them.
    pub picture: Vec<f32>,
    /// Where in the world the marks are.
    pub at: [f64; 4],
}

/// A picture for every formula there is to read.
pub fn of(ask: &Ask, stop: &AtomicBool) -> Vec<Sight> {
    let [l, t, r, b] = ask.area;
    let (w, h) = (r - l, b - t);
    if !(w > 0.0 && h > 0.0 && w.is_finite() && h.is_finite()) {
        return Vec::new();
    }
    let mut painter = Painter::new();
    let painted: Vec<Option<Item>> = (ask.objects.iter())
        .map(|object| {
            (!written(object))
                .then(|| painter.object(object, ask.ink))
                .flatten()
        })
        .collect();
    // Handwriting is drawn with a pen of its own, `wide` in the world.
    let items = |wide: f64| -> Vec<Item> {
        let all = ask.objects.iter().zip(&painted);
        all.filter_map(|(object, item)| match item {
            Some(item) => Some(item.clone()),
            None if written(object) => Some(line(object, wide, ask.ink)),
            None => None,
        })
        .collect()
    };
    let draw = |size: [usize; 2], to: &Matrix, wide: f64| -> Canvas {
        let mut canvas = Canvas::new(size);
        canvas.fill(ask.paper.into());
        canvas.draw(&items(wide), to, stop);
        canvas
    };

    let rough = ROUGH / w.max(h);
    let size = [w, h].map(|v| (v * rough).ceil().max(1.0) as usize);
    let to = Matrix::scaled([rough; 2]).after(&Matrix::moved([-l, -t]));
    let first = draw(size, &to, 2.0 / rough);
    let paper = common(&first.px);
    let away = |px: &Px| (0..3).fold(0.0f32, |far, k| far.max((px[k] - paper[k]).abs()));
    let strongest = first.px.iter().map(away).fold(0.0, f32::max);
    if strongest < SEEN {
        return Vec::new();
    }
    let marks: Vec<bool> = (first.px.iter())
        .map(|px| away(px) >= strongest * FAINT)
        .collect();
    boxes(&marks, size, ask.each)
        .into_iter()
        .map(|[x0, y0, x1, y1]| {
            // The rough pen reaches a pixel past the middle of its line.
            let at = [
                l + (x0 as f64 + 1.0) / rough,
                t + (y0 as f64 + 1.0) / rough,
                l + (x1 as f64 - 1.0) / rough,
                t + (y1 as f64 - 1.0) / rough,
            ];
            let at = [at[0], at[1], at[2].max(at[0]), at[3].max(at[1])];
            let least = 1.0 / rough;
            let [w, h] = [at[2] - at[0], at[3] - at[1]].map(|v| v.max(least));
            let room = SIDE as f64 - PEN;
            let scale = ((room - 1.0) / w.min(h)).min(room / w.max(h));
            let size = [w, h].map(|v| ((v * scale + PEN).ceil() as usize).clamp(1, SIDE));
            let to = Matrix::moved([PEN / 2.0; 2])
                .after(&Matrix::scaled([scale; 2]))
                .after(&Matrix::moved([-at[0], -at[1]]));
            let close = draw(size, &to, PEN / scale);
            let mut picture = vec![0.0; SIDE * SIDE];
            for (y, row) in close.px.chunks(size[0]).enumerate() {
                for (x, px) in row.iter().enumerate() {
                    let light = 1.0 - (away(px) / strongest).min(1.0);
                    picture[y * SIDE + x] = (light - 0.954_546_7) / 0.153_944_45;
                }
            }
            Sight { picture, at }
        })
        .collect()
}

/// Whether an object is handwriting: a line somebody drew, and no marker over something else.
fn written(object: &Object) -> bool {
    match &object.body {
        Body::Ink { stroke, .. } => stroke.look.opacity * stroke.look.flow >= 5000.0,
        _ => false,
    }
}

/// A stroke as an even line, without what is rubbed out of it.
fn line(object: &Object, wide: f64, ink: Color) -> Item {
    let mut path = Path::default();
    for thread in object.lines() {
        let points: Vec<[f64; 2]> = thread.iter().map(|&[x, y, _]| [x, y]).collect();
        match points[..] {
            [] => {}
            // A dot still needs a way to go.
            [p] => path.push([p, [p[0] + wide * 1e-3, p[1]]], false),
            _ => path.push(points, false),
        }
    }
    let holes = object.holes();
    Item::Group(Box::new(Group {
        holes: (holes.iter())
            .flat_map(|cut| ribbons(cut, Color::BLACK.into()))
            .collect(),
        ..Group::of(vec![Item::Line(path, Pen::round(wide), ink.into())])
    }))
}

/// The colour most of a picture has, which is what the rest is drawn on.
fn common(all: &[Px]) -> [f32; 3] {
    let mut seen: HashMap<[u8; 3], (u32, [f32; 3])> = HashMap::new();
    for px in all {
        let own = [px[0], px[1], px[2]];
        let (count, sum) = seen.entry(own.map(|v| (v * 15.0) as u8)).or_default();
        *count += 1;
        (0..3).for_each(|k| sum[k] += own[k]);
    }
    let most = seen.into_values().max_by_key(|(count, _)| *count);
    most.map_or([1.0; 3], |(count, sum)| sum.map(|v| v / count as f32))
}

/// The box around all marks in pixels, or one around each line of them.
fn boxes(marks: &[bool], [w, h]: [usize; 2], each: bool) -> Vec<[usize; 4]> {
    let full: Vec<bool> = marks.chunks(w).map(|row| row.contains(&true)).collect();
    let mut bands: Vec<[usize; 2]> = Vec::new();
    for y in (0..h).filter(|&y| full[y]) {
        match bands.last_mut() {
            Some(band) if band[1] == y || !each => band[1] = y + 1,
            _ => bands.push([y, y + 1]),
        }
    }
    if each {
        bands = joined(bands);
    }
    let row = |y: usize| &marks[y * w..(y + 1) * w];
    let around = |[top, end]: [usize; 2]| {
        let first = (top..end).filter_map(|y| row(y).iter().position(|m| *m));
        let last = (top..end).filter_map(|y| row(y).iter().rposition(|m| *m));
        Some([first.min()?, top, last.max()? + 1, end])
    };
    bands.into_iter().filter_map(around).collect()
}

/// Puts back together what belongs to one line of writing: a fraction with its bar, an i with its
/// dot, a sum with what is under it.
// shortcut: only the empty space between them tells lines apart. Have the model find them if
// formulas get torn apart or run into each other.
fn joined(bands: Vec<[usize; 2]>) -> Vec<[usize; 2]> {
    let high = |[top, end]: [usize; 2]| (end - top) as f64;
    let mut heights: Vec<f64> = bands.iter().copied().map(high).collect();
    heights.sort_by(f64::total_cmp);
    let tallest = heights.last().copied().unwrap_or_default();
    // Bars and dots say nothing about how large somebody writes.
    heights.retain(|high| *high > tallest * 0.3);
    let letter = heights.get(heights.len() / 2).copied().unwrap_or(tallest);
    let mut lines: Vec<[usize; 2]> = Vec::new();
    // Whether the band before was as thin as a fraction's bar.
    let mut bar = false;
    for band in bands {
        let thin = high(band) < letter * 0.3;
        match lines.last_mut() {
            Some(line)
                if ((band[0] - line[1]) as f64) < letter * if thin || bar { 0.7 } else { 0.35 } =>
            {
                line[1] = band[1];
            }
            _ => lines.push(band),
        }
        bar = thin;
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object::ink::Stroke;
    use std::sync::Arc;

    fn stroke(points: &[[f64; 2]]) -> Arc<Object> {
        let mut stroke = Stroke::new(points[0], None, 1.0, 0.0);
        points[1..]
            .iter()
            .for_each(|p| stroke.extend(*p, None, 1.0));
        Arc::new(Object::ink(stroke))
    }

    fn sights(objects: Vec<Arc<Object>>, area: [f64; 4], each: bool, dark: bool) -> Vec<Sight> {
        let [paper, ink] = if dark {
            [Color::BLACK, Color::WHITE]
        } else {
            [Color::WHITE, Color::BLACK]
        };
        let ask = Ask {
            objects,
            area,
            paper,
            ink,
            each,
        };
        of(&ask, &AtomicBool::new(false))
    }

    #[test]
    fn the_model_sees_black_on_white_as_large_as_it_fits() {
        let line = || vec![stroke(&[[100.0, 50.0], [300.0, 150.0]])];
        for dark in [false, true] {
            let all = sights(line(), [0.0, 0.0, 1000.0, 400.0], false, dark);
            assert_eq!(all.len(), 1);
            let Sight { picture, at } = &all[0];
            for (have, want) in at.iter().zip([100.0, 50.0, 300.0, 150.0]) {
                assert!((have - want).abs() < 3.0, "{at:?}");
            }
            let px = |x: usize, y: usize| picture[y * SIDE + x];
            // Ink from one corner to the other, paper beside it, and nothing under the picture.
            assert!(px(3, 3) < -5.0 && px(400, 10) > 0.0 && px(10, 400) == 0.0);
        }
        assert!(sights(line(), [500.0, 0.0, 900.0, 400.0], false, false).is_empty());
        assert!(sights(Vec::new(), [0.0, 0.0, 900.0, 400.0], false, false).is_empty());
    }

    #[test]
    fn a_fraction_stays_whole_where_every_line_is_a_formula() {
        let letter = |x: f64, y: f64| stroke(&[[x, y], [x + 20.0, y + 40.0]]);
        let bar = stroke(&[[0.0, 60.0], [60.0, 60.0]]);
        let page = vec![
            letter(20.0, 0.0),
            bar,
            letter(20.0, 80.0),
            letter(0.0, 200.0),
        ];
        let area = [-20.0, -20.0, 200.0, 300.0];
        let all = sights(page.clone(), area, true, false);
        assert_eq!(all.len(), 2);
        assert!(all[0].at[3] < 130.0 && all[1].at[1] > 190.0);
        assert_eq!(sights(page, area, false, false).len(), 1);
    }
}
