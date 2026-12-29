//! Colours that flow into each other.

use super::color::Space;
use super::file::Book;
use super::function::Function;
use super::picture;
use super::syntax::{Dict, Obj};
use crate::formats::object_builders::Pictures;
use crate::formats::scene::pixels::{Canvas, laid};
use crate::formats::scene::{Matrix, P, Path, Photo, Ramp, Tone, mixed, on_curve};

/// Pixels in a point for those that have to be pictures, and the most along a side.
const FINE: f64 = 3.0;
const MOST: f64 = 2000.0;
/// Most triangles.
const PARTS: usize = 1 << 20;

pub enum Shade {
    Ramp(Ramp),
    /// Already where it belongs on the page.
    Photo(Photo, Matrix),
}

struct Colors {
    space: Space,
    by: Option<Function>,
    alpha: f64,
}

impl Colors {
    fn tone(&self, v: &[f64]) -> Tone {
        match &self.by {
            Some(by) => self.space.tone(&by.at(v), self.alpha),
            None => self.space.tone(v, self.alpha),
        }
    }
}

/// The colour around a pattern that flows, if it has one.
pub fn back(book: &Book, shading: &Obj, spaces: &Obj, alpha: f64) -> Option<Tone> {
    let dict = book.dict(shading)?;
    let own = book.numbers(dict.raw("Background"));
    let space = Space::read(book, dict.raw("ColorSpace"), spaces)?;
    (!own.is_empty()).then(|| space.tone(&own, alpha))
}

/// `to` takes the shading to the page, and `area` is the part of the page it can show in.
pub fn read(
    book: &Book,
    pictures: &Pictures,
    shading: &Obj,
    spaces: &Obj,
    to: &Matrix,
    alpha: f64,
    area: [f64; 4],
) -> Option<Shade> {
    let shading = book.resolved(shading);
    let dict = book.dict(&shading)?;
    let by = dict.raw("Function");
    let colors = Colors {
        space: Space::read(book, dict.raw("ColorSpace"), spaces)?,
        by: match book.resolved(by) {
            Obj::Null => None,
            by => Some(Function::read(book, &by)?),
        },
        alpha,
    };
    let kind = book.get(&dict, "ShadingType").num()? as i64;
    match kind {
        2 | 3 => ramp(book, &dict, &colors, kind == 3, to).map(Shade::Ramp),
        1 => {
            let [x0, x1, y0, y1] = book
                .exactly(dict.raw("Domain"))
                .unwrap_or([0.0, 1.0, 0.0, 1.0]);
            let own = book
                .exactly(dict.raw("Matrix"))
                .map_or(Matrix::SAME, Matrix);
            let to = to.after(&own);
            let mut canvas = Canvas::new([256; 2]);
            for (i, px) in canvas.px.iter_mut().enumerate() {
                let at = |i: usize| (i as f64 + 0.5) / 256.0;
                let (x, y) = (at(i % 256), at(i / 256));
                let v = [x0 + (x1 - x0) * x, y0 + (y1 - y0) * y];
                *px = laid(colors.tone(&v), 1.0);
            }
            let photo = picture::made(pictures, &canvas.pixels()).ok()?;
            let place = Matrix([x1 - x0, 0.0, 0.0, y1 - y0, x0, y0]);
            Some(Shade::Photo(photo, to.after(&place)))
        }
        4..=7 => {
            let Obj::Stream(stream) = &shading else {
                return None;
            };
            let bytes = book.unpacked(stream).bytes;
            let triangles = mesh(book, &dict, &colors, kind, &bytes)?;
            let points = triangles.iter().flatten().map(|(p, _)| to.at(*p));
            let [l, t, r, b] = crate::object::frame::around(points)?;
            let [l, t] = [l.max(area[0]), t.max(area[1])];
            let [w, h] = [r.min(area[2]) - l, b.min(area[3]) - t];
            if !(w > 0.0 && h > 0.0) {
                return None;
            }
            let fine = FINE.min(MOST / w.max(h));
            let size = [w, h].map(|v| (v * fine).ceil().max(1.0) as usize);
            let mut canvas = Canvas::new(size);
            for corners in &triangles {
                let points = corners.each_ref().map(|(p, _)| {
                    let [x, y] = to.at(*p);
                    [((x - l) * fine) as f32, ((y - t) * fine) as f32]
                });
                let shades = corners.each_ref().map(|(_, v)| laid(colors.tone(v), 1.0));
                canvas.triangle(points, shades);
            }
            let photo = picture::made(pictures, &canvas.pixels()).ok()?;
            let [w, h] = size.map(|v| v as f64 / fine);
            Some(Shade::Photo(photo, Matrix([w, 0.0, 0.0, h, l, t])))
        }
        _ => None,
    }
}

fn ramp(book: &Book, dict: &Dict, colors: &Colors, round: bool, to: &Matrix) -> Option<Ramp> {
    let at = book.numbers(dict.raw("Coords"));
    let [t0, t1] = book.exactly(dict.raw("Domain")).unwrap_or([0.0, 1.0]);
    let on = book.list(dict.raw("Extend"));
    let on = [0, 1].map(|i| on.get(i) == Some(&Obj::Bool(true)));
    let tone = |t: f64| colors.tone(&[t0 + (t1 - t0) * t]);
    const STEPS: usize = 256;
    let all: Vec<(f64, Tone)> = (0..=STEPS)
        .map(|i| i as f64 / STEPS as f64)
        .map(|t| (t, tone(t)))
        .collect();
    // Only as many as it takes to have the rest in between.
    let mut stops = vec![all[0]];
    let mut from = 0;
    while from < STEPS {
        let fits = |to: usize| {
            (from + 1..to).all(|i| {
                let t = (i - from) as f64 / (to - from) as f64;
                let between = mixed(all[from].1, all[to].1, t).rgb.to_be_bytes();
                let real = all[i].1.rgb.to_be_bytes();
                (0..4).all(|k| between[k].abs_diff(real[k]) <= 2)
            })
        };
        let mut next = from + 1;
        while next < STEPS && fits(next + 1) {
            next += 1;
        }
        stops.push(all[next]);
        from = next;
    }
    let (from, end, radii) = match (round, at[..].len()) {
        (false, 4..) => ([at[0], at[1]], [at[2], at[3]], None),
        (true, 6..) => (
            [at[0], at[1]],
            [at[3], at[4]],
            Some([at[2].max(0.0), at[5].max(0.0)]),
        ),
        _ => return None,
    };
    Some(Ramp {
        from,
        to: end,
        radii,
        place: *to,
        stops,
        on,
    })
}

type Corner = (P, Vec<f64>);

struct Bits<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Bits<'_> {
    fn take(&mut self, count: usize) -> Option<f64> {
        let end = self.at + count;
        if end > self.bytes.len() * 8 {
            return None;
        }
        let v = (self.at..end).fold(0u64, |v, i| {
            v << 1 | u64::from(self.bytes[i / 8] >> (7 - i % 8) & 1)
        });
        self.at = end;
        Some(v as f64)
    }
}

/// The triangles of a shape whose corners have colours.
fn mesh(
    book: &Book,
    dict: &Dict,
    colors: &Colors,
    kind: i64,
    bytes: &[u8],
) -> Option<Vec<[Corner; 3]>> {
    let bits = |key: &str| {
        let v = book.get(dict, key).num()? as usize;
        (1..=32).contains(&v).then_some(v)
    };
    let (place, shade) = (bits("BitsPerCoordinate")?, bits("BitsPerComponent")?);
    let decode = book.numbers(dict.raw("Decode"));
    let count = if colors.by.is_some() {
        1
    } else {
        colors.space.parts()
    };
    if decode.len() < 4 + 2 * count {
        return None;
    }
    let mut data = Bits { bytes, at: 0 };
    let within = |v: f64, bits: usize, i: usize| {
        let most = ((1u64 << bits) - 1) as f64;
        decode[2 * i] + v / most * (decode[2 * i + 1] - decode[2 * i])
    };
    let point = |data: &mut Bits| -> Option<P> {
        Some([
            within(data.take(place)?, place, 0),
            within(data.take(place)?, place, 1),
        ])
    };
    let color = |data: &mut Bits| -> Option<Vec<f64>> {
        (0..count)
            .map(|i| Some(within(data.take(shade)?, shade, 2 + i)))
            .collect()
    };
    let mut out: Vec<[Corner; 3]> = Vec::new();
    match kind {
        4 => {
            let flag = bits("BitsPerFlag")?;
            let mut last: Vec<Corner> = Vec::new();
            while let Some(edge) = data.take(flag) {
                let (Some(p), Some(c)) = (point(&mut data), color(&mut data)) else {
                    break;
                };
                data.at = data.at.next_multiple_of(8);
                if last.len() == 3 {
                    match edge as u8 & 3 {
                        0 => last.clear(),
                        1 => drop(last.remove(0)),
                        _ => drop(last.remove(1)),
                    }
                }
                last.push((p, c));
                if let [a, b, c] = &last[..] {
                    out.push([a.clone(), b.clone(), c.clone()]);
                }
                if out.len() > PARTS {
                    break;
                }
            }
        }
        5 => {
            let wide = book.get(dict, "VerticesPerRow").num()?;
            let wide = (2.0..=65536.0).contains(&wide).then_some(wide as usize)?;
            let mut all = Vec::new();
            while let (Some(p), Some(c)) = (point(&mut data), color(&mut data)) {
                data.at = data.at.next_multiple_of(8);
                all.push((p, c));
                if all.len() > PARTS / 2 {
                    break;
                }
            }
            grid(&all, wide, &mut out);
        }
        _ => {
            let flag = bits("BitsPerFlag")?;
            let whole = if kind == 6 { 12 } else { 16 };
            let mut last: Option<([P; 16], [Vec<f64>; 4])> = None;
            while let Some(edge) = data.take(flag) {
                let edge = edge as usize & 3;
                let (mut points, mut shades): (Vec<P>, Vec<Vec<f64>>) = Default::default();
                if edge > 0 {
                    // It shares a side with the one before.
                    let Some((before, colors)) = &last else { break };
                    let from = edge * 3;
                    points.extend((0..4).map(|i| before[(from + i) % 12]));
                    shades.extend([colors[edge].clone(), colors[(edge + 1) % 4].clone()]);
                }
                while points.len() < whole {
                    let Some(p) = point(&mut data) else { break };
                    points.push(p);
                }
                while shades.len() < 4 {
                    let Some(c) = color(&mut data) else { break };
                    shades.push(c);
                }
                data.at = data.at.next_multiple_of(8);
                let Ok(shades) = <[Vec<f64>; 4]>::try_from(shades) else {
                    break;
                };
                if points.len() < whole {
                    break;
                }
                if whole == 12 {
                    // The inner four follow from the sides.
                    let q = |i: usize| points[i % 12];
                    let inner = |corner: usize| {
                        let i = corner * 3;
                        [0, 1].map(|k| {
                            (-4.0 * q(i)[k] + 6.0 * (q(i + 1)[k] + q(i + 11)[k])
                                - 2.0 * (q(i + 3)[k] + q(i + 9)[k])
                                + 3.0 * (q(i + 4)[k] + q(i + 8)[k])
                                - q(i + 6)[k])
                                / 9.0
                        })
                    };
                    let inner = [0, 1, 2, 3].map(inner);
                    points.extend(inner);
                }
                let Ok(points) = <[P; 16]>::try_from(points) else {
                    break;
                };
                patch(&points, &shades, &mut out);
                last = Some((points, shades));
                if out.len() > PARTS {
                    break;
                }
            }
        }
    }
    (!out.is_empty()).then_some(out)
}

fn grid(all: &[Corner], wide: usize, out: &mut Vec<[Corner; 3]>) {
    for y in 1..all.len() / wide {
        for x in 1..wide {
            let at = |x: usize, y: usize| all[y * wide + x].clone();
            out.push([at(x - 1, y - 1), at(x, y - 1), at(x - 1, y)]);
            out.push([at(x, y - 1), at(x, y), at(x - 1, y)]);
        }
    }
}

/// One curved patch as small triangles. Its points go around it, and then the inner four.
fn patch(p: &[P; 16], shades: &[Vec<f64>; 4], out: &mut Vec<[Corner; 3]>) {
    const STEPS: usize = 12;
    let rows = [
        [p[0], p[11], p[10], p[9]],
        [p[1], p[12], p[15], p[8]],
        [p[2], p[13], p[14], p[7]],
        [p[3], p[4], p[5], p[6]],
    ];
    let mut all = Vec::with_capacity((STEPS + 1) * (STEPS + 1));
    for i in 0..=STEPS {
        for j in 0..=STEPS {
            let (u, v) = (i as f64 / STEPS as f64, j as f64 / STEPS as f64);
            let at = on_curve(rows.map(|row| on_curve(row, u)), v);
            let tone = (0..shades[0].len()).map(|k| {
                let [a, b, c, d] = [0, 1, 2, 3].map(|n| shades[n][k]);
                (a * (1.0 - v) + b * v) * (1.0 - u) + (d * (1.0 - v) + c * v) * u
            });
            all.push((at, tone.collect()));
        }
    }
    grid(&all, STEPS + 1, out);
}

/// The box a shading keeps to, on the page.
pub fn within(book: &Book, shading: &Obj, to: &Matrix) -> Option<Path> {
    let dict = book.dict(shading)?;
    let area: [f64; 4] = book.exactly(dict.raw("BBox"))?;
    Some(Path::rect(area).placed(to))
}
