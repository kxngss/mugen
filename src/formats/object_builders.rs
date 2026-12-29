//! What the readers and writers share: picking values out of JSON that may hold anything, and
//! making objects the board could have made itself.

use super::json_values::P;
use super::{Notes, color};
use crate::object::image::{ImageBody, Picture};
use crate::object::text::{self, Look as TextLook, Sizing, TextBody};
use crate::object::frame::{Frame, around};
use crate::object::{Body, Object, fresh, image};
use crate::pages::paper::{Model, Paper};

use std::sync::Arc;

/// Decodes pictures the way the board does, waiting for each.
pub struct Pictures(rune::ImageCache);

impl Pictures {
    pub fn new() -> Self {
        Self(rune::ImageCache::new(Arc::new(|| {})))
    }

    pub fn decode(&self, bytes: Vec<u8>) -> Option<Arc<Picture>> {
        let bytes: Arc<[u8]> = bytes.into();
        let image = crate::tools::image::decode(&self.0, bytes.clone());
        image.wait().ok()?;
        Picture::new(image, bytes).map(Arc::new)
    }
}

pub fn picture(picture: Arc<Picture>, frame: Frame, look: image::Look) -> Object {
    Object::new(frame, Body::Image(ImageBody { picture, look }))
}

/// The first of some families this computer has, or the built-in one.
pub fn font(wanted: &[&str]) -> &'static str {
    let have = text::fonts();
    wanted
        .iter()
        .find_map(|name| have.iter().find(|font| font.eq_ignore_ascii_case(name)))
        .unwrap_or(&have[0])
}

/// Faces that look drawn by hand, and ones where every letter is as wide, the closest first.
pub const HAND: [&str; 7] = [
    "Excalifont",
    "Virgil",
    "Segoe Print",
    "Ink Free",
    "Bradley Hand",
    "Chalkboard SE",
    "Comic Sans MS",
];
pub const MONO: [&str; 7] = [
    "Cascadia Code",
    "Cascadia Mono",
    "Consolas",
    "SF Mono",
    "Menlo",
    "DejaVu Sans Mono",
    "Courier New",
];
pub const SERIF: [&str; 5] = [
    "Georgia",
    "Times New Roman",
    "Liberation Serif",
    "DejaVu Serif",
    "Times",
];

/// What kind of face a family is, for the programs that only know a few.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face {
    Sans,
    Serif,
    Mono,
    Hand,
}

pub fn face(font: &str) -> Face {
    let low = font.to_ascii_lowercase();
    let is = |list: &[&str], hints: &[&str]| {
        list.iter().any(|name| name.eq_ignore_ascii_case(font))
            || hints.iter().any(|hint| low.contains(hint))
    };
    if is(&MONO, &["mono", "code", "courier", "console", "typewriter"]) {
        Face::Mono
    } else if is(
        &HAND,
        &["hand", "script", "comic", "chalk", "print", "marker"],
    ) {
        Face::Hand
    } else if is(
        &SERIF,
        &[
            "serif",
            "garamond",
            "palatino",
            "cambria",
            "book",
            "times",
            "baskerville",
            "didot",
        ],
    ) && !low.contains("sans")
    {
        Face::Serif
    } else {
        Face::Sans
    }
}

/// A text in a box of its own that lies where the other program had it.
pub fn text_in(words: String, look: TextLook, frame: Frame) -> Object {
    let mut body = TextBody::new(words, look);
    let frame = body.fit(&frame);
    Object::new(frame, Body::Text(body))
}

/// Sets the words inside a shape so they break where they did. `wrapped` is whether they broke.
pub fn label(object: &mut Object, wrapped: bool) {
    let frame = object.frame;
    if let Body::Shape(shape) = &mut object.body {
        let room = shape.text_frame(&frame).size[0] - 2.0 * shape.look.text.padding;
        let [wide, _] = shape.look.text.measure(&shape.words, &shape.parts, None);
        // Words that stood on one line stay there, though our box for them is narrower.
        shape.look.text.sizing = if !wrapped && wide > room {
            Sizing::Auto
        } else {
            Sizing::Fixed
        };
    }
}

/// An endless page without a pattern.
pub fn board(fill: u32) -> Paper {
    Paper {
        infinite: true,
        color: Some(fill),
        model: Model::None,
        ..Paper::default()
    }
}

/// A curve through all of `points`, as points close enough to look smooth.
pub fn spline(points: &[P], closed: bool) -> Vec<P> {
    let n = points.len();
    if n < 3 {
        return points.to_vec();
    }
    let at = |i: isize| -> P {
        if closed {
            points[i.rem_euclid(n as isize) as usize]
        } else {
            points[i.clamp(0, n as isize - 1) as usize]
        }
    };
    let mut outline = crate::object::outline::Outline::default().m(points[0][0], points[0][1]);
    for i in 0..if closed { n } else { n - 1 } as isize {
        let (before, a, b, after) = (at(i - 1), at(i), at(i + 1), at(i + 2));
        outline = outline.c(
            [0, 1].map(|k| a[k] + (b[k] - before[k]) / 6.0),
            [0, 1].map(|k| b[k] - (after[k] - a[k]) / 6.0),
            b,
        );
    }
    let size = around(points.iter().copied()).map_or(1.0, |[l, t, r, b]| (r - l).hypot(b - t));
    // Smooth when zoomed in, without thousands of points.
    let mut runs = outline.flatten((size / 8000.0).clamp(0.01, 0.2));
    let mut points = runs.remove(0).points;
    if closed && points.len() > 3 && apart(points[0], points[points.len() - 1]) < 1e-6 {
        points.pop();
    }
    points
}

/// The arc from `a` to `b` whose middle is `bend` to the side, as points.
pub fn arc(a: P, b: P, bend: f64) -> Vec<P> {
    let chord = apart(a, b);
    if chord < 1e-6 || bend.abs() < 0.5 {
        return vec![a, b];
    }
    let sag = bend.abs();
    let radius = (chord * chord / 4.0 + sag * sag) / (2.0 * sag);
    let along = [(b[0] - a[0]) / chord, (b[1] - a[1]) / chord];
    // The side the arc swings to, seen from `a`.
    let side = [along[1] * bend.signum(), -along[0] * bend.signum()];
    let middle = [0, 1].map(|k| (a[k] + b[k]) / 2.0 + side[k] * (sag - radius));
    let sweep = 4.0 * (2.0 * sag / chord).atan();
    let steps = (sweep * (radius / 0.4).sqrt()).ceil().clamp(4.0, 128.0) as u32;
    (0..=steps)
        .map(|i| {
            let (sin, cos) = (sweep * (f64::from(i) / f64::from(steps) - 0.5)).sin_cos();
            [0, 1].map(|k| middle[k] + radius * (side[k] * cos + along[k] * sin))
        })
        .collect()
}

pub fn apart(a: P, b: P) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// `p` turned about `centre`, clockwise by radians.
pub fn turn(p: P, centre: P, angle: f64) -> P {
    let (sin, cos) = angle.sin_cos();
    let (x, y) = (p[0] - centre[0], p[1] - centre[1]);
    [centre[0] + x * cos - y * sin, centre[1] + x * sin + y * cos]
}

/// Ink of one look through samples of place and radius.
pub fn ink(look: crate::object::ink::Look, samples: &[[f64; 3]]) -> Option<Object> {
    let bounds = samples
        .iter()
        .map(|&[x, y, r]| [x - r, y - r, x + r, y + r])
        .reduce(crate::object::frame::join)?;
    let [x, y, _] = *samples.last()?;
    let [l, t, r, b] = bounds;
    let nib = look.size / 2.0;
    let mut numbers = vec![1.0, 0.0, 1.0, x, y, 1.0, nib, l, t, r, b, 0.0];
    numbers.extend(samples.iter().flatten());
    crate::object::ink::Stroke::from_numbers(look, &numbers).map(Object::ink)
}

/// The words of all rows of a text as they break in Mugen.
pub fn broken(look: &TextLook, words: &str, parts: &text::parts::Parts, size: [f64; 2]) -> String {
    let rows = look.rows(words, parts, size);
    let lines: Vec<String> = rows
        .iter()
        .map(|row| {
            let line = row.line[row.range.clone()].trim_end();
            match &row.mark {
                Some(mark) => format!("{mark} {line}"),
                None => line.to_owned(),
            }
        })
        .collect();
    lines.join("\n")
}

/// The words of a text in their case, with the marks of its list.
pub fn written(look: &TextLook, words: &str, parts: &text::parts::Parts) -> String {
    let wide = [f64::MAX / 4.0, 0.0];
    let free = TextLook {
        sizing: Sizing::Auto,
        ..look.clone()
    };
    broken(&free, words, parts, wide)
}

/// The number that ties objects together, one for each group of the other program.
#[derive(Default)]
pub struct Groups(std::collections::HashMap<String, u64>);

impl Groups {
    pub fn id(&mut self, name: &str) -> u64 {
        *self.0.entry(name.to_owned()).or_insert_with(fresh)
    }
}

/// A tint of `usual` if a colour cannot be read, with a word about it.
pub fn tint(words: &str, usual: u32, notes: &mut Notes) -> color::Tint {
    color::read(words).unwrap_or_else(|| {
        notes.add(tr!("infinity.kit.a_colour_mugen_does_not_know_became"));
        color::Tint {
            rgb: usual,
            alpha: 1.0,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formats::json_values::{data_url, index};

    #[test]
    fn keys_sort_in_the_order_they_are_counted() {
        let keys: Vec<String> = (0..5000).map(index).collect();
        assert_eq!(
            [&keys[0], &keys[61], &keys[62], &keys[62 + 3843]],
            ["a0", "az", "b00", "bzz"]
        );
        assert!(keys.windows(2).all(|pair| pair[0] < pair[1]));
    }

    #[test]
    fn data_addresses_give_their_bytes() {
        assert_eq!(
            data_url("data:image/png;base64,aGk="),
            Some((b"hi".to_vec(), "image/png"))
        );
        assert_eq!(
            data_url("data:image/svg+xml,%3Csvg/%3E"),
            Some((b"<svg/>".to_vec(), "image/svg+xml"))
        );
        assert_eq!(data_url("data:image/png;base64,a*"), None);
        assert_eq!(data_url("https://example.com/a.png"), None);
    }

    #[test]
    fn an_arc_passes_its_ends_and_its_middle() {
        for bend in [30.0, -30.0, 90.0] {
            let points = arc([0.0, 0.0], [100.0, 0.0], bend);
            let last = points[points.len() - 1];
            assert!(apart(points[0], [0.0, 0.0]) < 1e-6 && apart(last, [100.0, 0.0]) < 1e-6);
            let far = points.iter().map(|p| p[1]).fold(
                0.0,
                |a: f64, b| {
                    if b.abs() > a.abs() { b } else { a }
                },
            );
            assert!((far + bend).abs() < 1.0, "{far} for {bend}");
        }
    }
}
