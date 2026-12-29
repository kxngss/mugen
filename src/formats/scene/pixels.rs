//! Drawing steps as pixels: for what a PDF cannot say, for previews, and for formats that want a
//! picture of an object.

use super::{
    Area, Corner, End, Group, Item, Matrix, Mix, P, Paint, Path, Pen, Photo, Pixels, Ramp, Soft,
    Tone, bounds,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

/// Lines each row of pixels is measured on.
const FINE: usize = 6;
/// Most dashes or bits of a line before it is drawn whole.
const MOST_DASHES: f64 = 100_000.0;

/// Pixels with their opacity already in them, in written sRGB from 0 to 1.
pub struct Canvas {
    pub size: [usize; 2],
    pub px: Vec<[f32; 4]>,
    /// When to leave off, for drawings that nobody knows the size of.
    pub until: Option<Instant>,
}

pub type Px = [f32; 4];

pub fn laid(tone: Tone, share: f64) -> Px {
    let a = (tone.alpha * share).clamp(0.0, 1.0) as f32;
    let part = |by: u32| (tone.rgb >> by & 255) as f32 / 255.0 * a;
    [part(16), part(8), part(0), a]
}

fn over(under: &mut Px, top: Px) {
    let left = 1.0 - top[3];
    for (u, t) in under.iter_mut().zip(top) {
        *u = t + *u * left;
    }
}

impl Canvas {
    pub fn new(size: [usize; 2]) -> Self {
        Self {
            size,
            px: vec![[0.0; 4]; size[0] * size[1]],
            until: None,
        }
    }

    /// Another one, for a part that is laid on this one later.
    fn part_of(&self, size: [usize; 2]) -> Self {
        Self {
            until: self.until,
            ..Self::new(size)
        }
    }

    pub fn fill(&mut self, tone: Tone) {
        let tone = laid(tone, 1.0);
        self.px.iter_mut().for_each(|px| over(px, tone));
    }

    pub fn pixels(&self) -> Pixels {
        let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        let rgba = self.px.iter().flat_map(|&[r, g, b, a]| {
            let by = if a > 0.0 { 1.0 / a } else { 0.0 };
            [byte(r * by), byte(g * by), byte(b * by), byte(a)]
        });
        Pixels {
            size: self.size,
            rgba: rgba.collect(),
        }
    }

    /// Draws steps, `to` taking the board to pixels. Leaves off when `stop` is set.
    pub fn draw<I: std::borrow::Borrow<Item>>(
        &mut self,
        items: &[I],
        to: &Matrix,
        stop: &AtomicBool,
    ) {
        for item in items.iter().map(I::borrow) {
            let late = self.until.is_some_and(|until| Instant::now() > until);
            if late || stop.load(Ordering::Relaxed) {
                return;
            }
            self.item(item, to, stop);
        }
    }

    fn item(&mut self, item: &Item, to: &Matrix, stop: &AtomicBool) {
        match item {
            Item::Fill(area, paint) => self.area(area, paint, to),
            Item::Line(path, pen, paint) => {
                let lines = stroked(path, pen, to);
                self.paint(&lines, false, paint, to);
            }
            Item::Letters(run) => {
                for item in run.shapes() {
                    self.item(&item, to, stop);
                }
            }
            Item::Photo(photo, place) => self.photo(photo, &to.after(place)),
            Item::Soft(Soft::Shadow { of, by, blur, tone }) => {
                let scale = to.scale();
                let sigma = blur / 2.0 * scale;
                let grow = (sigma * 3.0).ceil() + 2.0;
                let Some(part) = self.part(bounds(of), &to.after(&Matrix::moved(*by)), grow) else {
                    return;
                };
                let [l, t, r, b] = part;
                let mut own = self.part_of([r - l, b - t]);
                let place = Matrix::moved([-(l as f64), -(t as f64)])
                    .after(to)
                    .after(&Matrix::moved(*by));
                own.draw(of, &place, stop);
                let mut shade: Vec<f32> = own.px.iter().map(|px| px[3]).collect();
                blurred(&mut shade, own.size, sigma);
                let tone = laid(*tone, 1.0);
                for (px, share) in own.px.iter_mut().zip(shade) {
                    *px = tone.map(|v| v * share);
                }
                self.mix(&own, [l, t], 1.0, Mix::Normal);
            }
            Item::Soft(Soft::Ink { stroke, tone, seed }) => {
                let Some([l, t, r, b]) = self.part(item.bounds(), to, 2.0) else {
                    return;
                };
                let mut own = self.part_of([r - l, b - t]);
                let place = Matrix::moved([-(l as f64), -(t as f64)]).after(to);
                own.ink(stroke, *tone, *seed, &place);
                self.mix(&own, [l, t], 1.0, Mix::Normal);
            }
            Item::Group(group) => self.group(group, to, stop),
            Item::Placed(items, place) => {
                let place = to.after(place);
                for item in items.iter() {
                    if self.part(item.bounds(), &place, 1.0).is_some() {
                        self.draw(std::slice::from_ref(item), &place, stop);
                    }
                }
            }
        }
    }

    /// The pixels something on the board can touch.
    fn part(&self, bounds: Option<[f64; 4]>, to: &Matrix, grow: f64) -> Option<[usize; 4]> {
        let [l, t, r, b] = Path::rect(bounds?).placed(to).bounds()?;
        let fit = |v: f64, most: usize| v.clamp(0.0, most as f64) as usize;
        let [w, h] = self.size;
        let part = [
            fit((l - grow).floor(), w),
            fit((t - grow).floor(), h),
            fit((r + grow).ceil(), w),
            fit((b + grow).ceil(), h),
        ];
        (part[0] < part[2] && part[1] < part[3]).then_some(part)
    }

    fn group(&mut self, group: &Group, to: &Matrix, stop: &AtomicBool) {
        let whole = group.alpha >= 1.0
            && group.mix == Mix::Normal
            && group.clip.is_empty()
            && group.holes.is_empty()
            && group.mask.is_none();
        if whole {
            return self.draw(&group.items, to, stop);
        }
        let Some([l, t, r, b]) = self.part(group.bounds(), to, 1.0) else {
            return;
        };
        let place = Matrix::moved([-(l as f64), -(t as f64)]).after(to);
        let mut own = self.part_of([r - l, b - t]);
        own.draw(&group.items, &place, stop);
        for area in &group.clip {
            let mut mask = Self::new(own.size);
            let full = Paint::Plain(Tone { rgb: 0, alpha: 1.0 });
            mask.area(area, &full, &place);
            own.keep(|i| mask.px[i][3]);
        }
        if !group.holes.is_empty() {
            let mut mask = Self::new(own.size);
            mask.draw(&group.holes, &place, stop);
            own.keep(|i| 1.0 - mask.px[i][3]);
        }
        if let Some((items, bright)) = &group.mask {
            let mut mask = Self::new(own.size);
            mask.draw(items, &place, stop);
            own.keep(|i| {
                let [r, g, b, a] = mask.px[i];
                if *bright {
                    0.3 * r + 0.59 * g + 0.11 * b
                } else {
                    a
                }
            });
        }
        self.mix(&own, [l, t], group.alpha as f32, group.mix);
    }

    fn keep(&mut self, share: impl Fn(usize) -> f32) {
        for (i, px) in self.px.iter_mut().enumerate() {
            let share = share(i);
            *px = px.map(|v| v * share);
        }
    }

    fn mix(&mut self, top: &Self, at: [usize; 2], alpha: f32, mix: Mix) {
        for (y, row) in top.px.chunks_exact(top.size[0]).enumerate() {
            let start = (at[1] + y) * self.size[0] + at[0];
            for (under, top) in self.px[start..].iter_mut().zip(row) {
                if top[3] <= 0.0 {
                    continue;
                }
                let top = top.map(|v| v * alpha);
                if mix == Mix::Normal {
                    over(under, top);
                } else {
                    *under = mixed(*under, top, mix);
                }
            }
        }
    }

    fn area(&mut self, area: &Area, paint: &Paint, to: &Matrix) {
        let lines = area.path.placed(to).flat(0.1);
        let lines: Vec<Vec<P>> = lines.into_iter().map(|(points, _)| points).collect();
        self.paint(&lines, area.even, paint, to);
    }

    fn paint(&mut self, lines: &[Vec<P>], even: bool, paint: &Paint, to: &Matrix) {
        let wide = self.size[0];
        let px = &mut self.px;
        match paint {
            Paint::Plain(tone) => {
                let full = laid(*tone, 1.0);
                scan(lines, even, self.size, |y, x, row| {
                    for (px, share) in px[y * wide + x..].iter_mut().zip(row) {
                        if *share > 0.0 {
                            over(px, full.map(|v| v * share.min(1.0)));
                        }
                    }
                });
            }
            Paint::Ramp(ramp) => {
                let Some(back) = to.after(&ramp.place).back() else {
                    return;
                };
                scan(lines, even, self.size, |y, x, row| {
                    for (i, share) in row.iter().enumerate().filter(|(_, share)| **share > 0.0) {
                        let at = back.at([(x + i) as f64 + 0.5, y as f64 + 0.5]);
                        if let Some(t) = along(ramp, at) {
                            let tone = laid(ramp.tone(t), f64::from(share.min(1.0)));
                            over(&mut px[y * wide + x + i], tone);
                        }
                    }
                });
            }
        }
    }

    /// A picture in the unit square of `place`.
    fn photo(&mut self, photo: &Photo, place: &Matrix) {
        let Some(back) = place.back() else { return };
        let Some([w, h]) = photo.picture.image.size().map(|s| s.map(f64::from)) else {
            return;
        };
        let [l, t, r, b] = photo.crop;
        let shown = [(1.0 - l - r).max(0.0), (1.0 - t - b).max(0.0)];
        // Pixels of the picture for each of ours, which says how small a copy will do.
        let [bx, by, cx, cy, ..] = back.0;
        let dense = [bx.hypot(cx) * w * shown[0], by.hypot(cy) * h * shown[1]];
        let mut level = dense[0].min(dense[1]).max(1.0).log2().floor() as usize;
        if photo.hard {
            level = 0;
        }
        let level = level.min(photo.picture.image.mip_count().saturating_sub(1));
        let Some((w, h, rgba)) = photo.picture.image.mip_to_rgba(level) else {
            return;
        };
        let (w, h) = (w as usize, h as usize);
        if w == 0 || h == 0 || rgba.len() < w * h * 4 {
            return;
        }
        let texel = |x: i64, y: i64| -> Px {
            let x = x.clamp(0, w as i64 - 1) as usize;
            let y = y.clamp(0, h as i64 - 1) as usize;
            let at = (y * w + x) * 4;
            let [r, g, b, a] = [0, 1, 2, 3].map(|i| f32::from(rgba[at + i]) / 255.0);
            [r * a, g * a, b * a, a]
        };
        let sample = |[u, v]: P| -> Px {
            let x = (l + u.clamp(0.0, 1.0) * shown[0]) * w as f64;
            let y = (t + v.clamp(0.0, 1.0) * shown[1]) * h as f64;
            let own = if photo.hard {
                texel(x.floor() as i64, y.floor() as i64)
            } else {
                let (x, y) = (x - 0.5, y - 0.5);
                let (i, j) = (x.floor(), y.floor());
                let (fx, fy) = ((x - i) as f32, (y - j) as f32);
                let (i, j) = (i as i64, j as i64);
                let rows = [j, j + 1].map(|j| {
                    let (a, b) = (texel(i, j), texel(i + 1, j));
                    [0, 1, 2, 3].map(|k| a[k] + (b[k] - a[k]) * fx)
                });
                [0, 1, 2, 3].map(|k| rows[0][k] + (rows[1][k] - rows[0][k]) * fy)
            };
            photo.toned(own)
        };
        let square = Path::rect([0.0, 0.0, 1.0, 1.0]).placed(place).flat(1.0);
        let square: Vec<Vec<P>> = square.into_iter().map(|(points, _)| points).collect();
        let wide = self.size[0];
        let px = &mut self.px;
        scan(&square, false, self.size, |y, x, row| {
            for (i, share) in row.iter().enumerate().filter(|(_, share)| **share > 0.0) {
                let at = back.at([(x + i) as f64 + 0.5, y as f64 + 0.5]);
                let top = sample(at).map(|v| v * share.min(1.0));
                over(&mut px[y * wide + x + i], top);
            }
        });
    }

    fn ink(&mut self, stroke: &crate::object::ink::Stroke, tone: Tone, seed: u64, to: &Matrix) {
        // Boards are never turned on their way to pixels, only moved and scaled.
        let [zoom, _, _, _, x, y] = to.0;
        let size = self.size.map(|v| v as f64);
        let color = rune::Color::srgb(tone.rgb).alpha(tone.alpha as f32);
        let mut last = (color, laid(color.into(), 1.0));
        let mut shade = |color: rune::Color| {
            if last.0 != color {
                last = (color, laid(color.into(), 1.0));
            }
            last.1
        };
        let look = &stroke.look;
        if look.stamped() || look.hardness < 100.0 {
            for dabs in stroke.dabs([x, y], zoom, size, color) {
                for ([x, y, r], color) in dabs.discs {
                    let mut path = Path::default();
                    path.circle([x, y], r);
                    self.area(&Area { path, even: false }, &color.into(), &Matrix::SAME);
                }
                let corners = dabs.points.chunks_exact(3).enumerate();
                for (i, points) in corners {
                    let shades = [0, 1, 2].map(|k| {
                        let one = dabs.colors.len() == 1;
                        shade(dabs.colors[if one { 0 } else { i * 3 + k }])
                    });
                    self.triangle([points[0], points[1], points[2]], shades);
                }
            }
        } else {
            let items = super::ribbons(stroke, color.into());
            self.draw(&items, to, &AtomicBool::new(false));
        }
        if look.needs_layer()
            && let Some(back) = to.back()
        {
            let wide = self.size[0];
            for (i, px) in self.px.iter_mut().enumerate().filter(|(_, px)| px[3] > 0.0) {
                let at = [(i % wide) as f64 + 0.5, (i / wide) as f64 + 0.5];
                let left = 1.0 - look.hole(back.at(at), seed);
                *px = px.map(|v| v * left);
            }
        }
    }

    /// One triangle whose corners have colours. A pixel is in the one its middle is in, so those
    /// that share a side leave no seam.
    pub fn triangle(&mut self, mut points: [[f32; 2]; 3], mut shades: [Px; 3]) {
        let side = |a: [f32; 2], b: [f32; 2], p: [f32; 2]| {
            (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
        };
        let mut area = side(points[0], points[1], points[2]);
        if area < 0.0 {
            points.swap(1, 2);
            shades.swap(1, 2);
            area = -area;
        }
        if !(area > 0.0) {
            return;
        }
        let [w, h] = self.size;
        let span = |k: usize, most: usize| {
            let all = points.map(|p| p[k]);
            let low = all.into_iter().fold(f32::MAX, f32::min);
            let high = all.into_iter().fold(f32::MIN, f32::max);
            let from = (low - 0.5).ceil().max(0.0) as usize;
            (
                from,
                ((high - 0.5).floor() + 1.0).clamp(0.0, most as f32) as usize,
            )
        };
        let ((l, r), (t, b)) = (span(0, w), span(1, h));
        let on = |a: [f32; 2], b: [f32; 2], v: f32| {
            let first = a[1] > b[1] || (a[1] == b[1] && a[0] < b[0]);
            v > 0.0 || (v == 0.0 && first)
        };
        for y in t..b {
            for x in l..r {
                let p = [x as f32 + 0.5, y as f32 + 0.5];
                let parts = [0, 1, 2].map(|i| {
                    let (a, b) = (points[(i + 1) % 3], points[(i + 2) % 3]);
                    let v = side(a, b, p);
                    (v, on(a, b, v))
                });
                if parts.iter().all(|part| part.1) {
                    let top = [0, 1, 2, 3]
                        .map(|k| (0..3).map(|i| shades[i][k] * parts[i].0).sum::<f32>() / area);
                    over(&mut self.px[y * w + x], top);
                }
            }
        }
    }
}

impl Photo {
    /// A pixel after the adjustments, as `image.wgsl` makes them.
    pub fn toned(&self, px: Px) -> Px {
        let a = px[3];
        if a <= 0.0 || !self.is_toned() {
            return px;
        }
        let [light, contrast, colour, warmth] = self.adjust.map(|v| v as f32);
        let mut rgb = [px[0], px[1], px[2]].map(|v| v / a);
        if self.invert {
            rgb = rgb.map(|v| 1.0 - v);
        }
        let warm = [
            1.0 + 0.22 * warmth,
            1.0 + 0.03 * warmth,
            1.0 - 0.22 * warmth,
        ];
        for (v, by) in rgb.iter_mut().zip(warm) {
            *v *= by;
            *v = if light > 0.0 {
                *v + (1.0 - *v) * light
            } else {
                *v * (1.0 + light)
            };
            *v = (*v - 0.5) * 4f32.powf(contrast) + 0.5;
        }
        let grey = 0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2];
        let by = 1.0 + colour * if colour > 0.0 { 1.5 } else { 1.0 };
        let [r, g, b] = rgb.map(|v| (grey + (v - grey) * by).clamp(0.0, 1.0) * a);
        [r, g, b, a]
    }

    pub fn is_toned(&self) -> bool {
        self.invert || self.adjust != [0.0; 4]
    }
}

/// How far along a ramp a place is, or nothing where it has no colour.
fn along(ramp: &Ramp, at: P) -> Option<f64> {
    let way = [ramp.to[0] - ramp.from[0], ramp.to[1] - ramp.from[1]];
    let off = [at[0] - ramp.from[0], at[1] - ramp.from[1]];
    let within = |t: f64| (t >= 0.0 || ramp.on[0]) && (t <= 1.0 || ramp.on[1]);
    let dot = off[0] * way[0] + off[1] * way[1];
    let long = way[0] * way[0] + way[1] * way[1];
    let Some([r0, r1]) = ramp.radii else {
        return Some(dot / long.max(1e-12)).filter(|t| within(*t));
    };
    // The largest circle between the two whose edge is there.
    let dr = r1 - r0;
    let (a, b) = (long - dr * dr, dot + r0 * dr);
    let c = off[0] * off[0] + off[1] * off[1] - r0 * r0;
    let found = if a.abs() < 1e-9 {
        [(b != 0.0).then(|| c / (2.0 * b)), None]
    } else {
        let root = b * b - a * c;
        if root < 0.0 {
            return None;
        }
        let root = root.sqrt();
        let (x, y) = ((b + root) / a, (b - root) / a);
        [Some(x.max(y)), Some(x.min(y))]
    };
    let mut found = found.into_iter().flatten();
    found.find(|t| r0 + t * dr >= 0.0 && within(*t))
}

/// Calls `row` with how much of each pixel in a row lies inside: the row, its first pixel, shares.
fn scan(
    lines: &[Vec<P>],
    even: bool,
    [w, h]: [usize; 2],
    mut row: impl FnMut(usize, usize, &[f32]),
) {
    struct Edge {
        top: f64,
        foot: f64,
        x: f64,
        lean: f64,
        way: i32,
    }
    let fine = FINE as f64;
    let mut edges = Vec::new();
    for points in lines {
        for i in 0..points.len() {
            let (a, b) = (points[i], points[(i + 1) % points.len()]);
            if a[1] == b[1] || !a.iter().chain(&b).all(|v| v.is_finite()) {
                continue;
            }
            let (way, [a, b]) = if a[1] < b[1] {
                (1, [a, b])
            } else {
                (-1, [b, a])
            };
            let (top, foot) = (a[1] * fine, b[1] * fine);
            if foot <= 0.5 || top >= h as f64 * fine {
                continue;
            }
            edges.push(Edge {
                top,
                foot,
                x: a[0],
                lean: (b[0] - a[0]) / (foot - top),
                way,
            });
        }
    }
    let Some(first) = edges.iter().map(|e| e.top).reduce(f64::min) else {
        return;
    };
    let last = edges.iter().map(|e| e.foot).fold(0.0, f64::max);
    edges.sort_unstable_by(|a, b| a.top.total_cmp(&b.top));
    let from = first.max(0.0) as usize / FINE;
    let to = ((last / fine).ceil() as usize).min(h);
    let share = 1.0 / FINE as f32;
    let mut shares = vec![0f32; w + 2];
    let mut next = 0;
    let mut live: Vec<usize> = Vec::new();
    let mut hits: Vec<(f64, i32)> = Vec::new();
    for y in from..to {
        let (mut low, mut high) = (w, 0);
        for line in y * FINE..(y + 1) * FINE {
            let at = line as f64 + 0.5;
            while next < edges.len() && edges[next].top <= at {
                live.push(next);
                next += 1;
            }
            live.retain(|&i| edges[i].foot > at);
            hits.clear();
            hits.extend(live.iter().map(|&i| {
                let e = &edges[i];
                (e.x + (at - e.top) * e.lean, e.way)
            }));
            hits.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
            let mut depth = 0;
            for pair in hits.windows(2) {
                depth += pair[0].1;
                let inside = if even { depth % 2 != 0 } else { depth != 0 };
                let [a, b] = [pair[0].0, pair[1].0].map(|x| x.clamp(0.0, w as f64));
                if !inside || a >= b {
                    continue;
                }
                // Each end switches the rest of the row on or off, its own pixel only partly.
                for (x, by) in [(a, share), (b, -share)] {
                    let cell = x as usize;
                    let part = (x - cell as f64) as f32;
                    shares[cell] += by * (1.0 - part);
                    shares[cell + 1] += by * part;
                }
                (low, high) = (low.min(a as usize), high.max((b.ceil() as usize).min(w)));
            }
        }
        if low < high {
            let mut sum = 0.0;
            for share in &mut shares[low..high] {
                sum += *share;
                *share = sum.max(0.0);
            }
            row(y, low, &shares[low..high]);
            shares[low..].iter_mut().for_each(|v| *v = 0.0);
        }
    }
}

/// The outline of a line in pixels, as pieces that all run the same way.
pub fn stroked(path: &Path, pen: &Pen, to: &Matrix) -> Vec<Vec<P>> {
    let scale = to.scale().max(1e-9);
    let half = pen.width / 2.0;
    let mut out: Vec<Vec<P>> = Vec::new();
    let mut put = |points: &[P]| {
        let mut points: Vec<P> = points.iter().map(|p| to.at(*p)).collect();
        let area: f64 = (0..points.len())
            .map(|i| {
                let (a, b) = (points[i], points[(i + 1) % points.len()]);
                a[0] * b[1] - a[1] * b[0]
            })
            .sum();
        if area < 0.0 {
            points.reverse();
        }
        out.push(points);
    };
    let sides = (4.0 * (half * scale).max(0.25).sqrt())
        .ceil()
        .clamp(6.0, 64.0) as usize;
    let round = |[x, y]: P| -> Vec<P> {
        let turn = std::f64::consts::TAU / (sides * 2) as f64;
        (0..sides * 2)
            .map(|i| {
                let (sin, cos) = (i as f64 * turn).sin_cos();
                [x + cos * half, y + sin * half]
            })
            .collect()
    };
    let mut runs: Vec<(Vec<P>, bool)> = Vec::new();
    for (points, closed) in path.flat(0.1 / scale) {
        dashed(points, closed, pen, &mut runs);
    }
    for (points, closed) in runs {
        let mut points: Vec<P> = points;
        points.dedup_by(|a, b| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-9);
        if closed && points.len() > 1 {
            let (a, b) = (points[0], points[points.len() - 1]);
            if (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-9 {
                points.pop();
            }
        }
        if points.len() < 2 {
            if pen.end == End::Round {
                put(&round(points[0]));
            }
            continue;
        }
        let count = points.len();
        let parts = if closed { count } else { count - 1 };
        let way = |i: usize| -> P {
            let (a, b) = (points[i % count], points[(i + 1) % count]);
            let long = (b[0] - a[0]).hypot(b[1] - a[1]);
            [(b[0] - a[0]) / long, (b[1] - a[1]) / long]
        };
        for i in 0..parts {
            let (mut a, mut b, [dx, dy]) = (points[i], points[(i + 1) % count], way(i));
            if pen.end == End::Square && !closed {
                if i == 0 {
                    a = [a[0] - dx * half, a[1] - dy * half];
                }
                if i == parts - 1 {
                    b = [b[0] + dx * half, b[1] + dy * half];
                }
            }
            let [nx, ny] = [-dy * half, dx * half];
            put(&[
                [a[0] + nx, a[1] + ny],
                [b[0] + nx, b[1] + ny],
                [b[0] - nx, b[1] - ny],
                [a[0] - nx, a[1] - ny],
            ]);
        }
        if !closed && pen.end == End::Round {
            put(&round(points[0]));
            put(&round(points[count - 1]));
        }
        for i in if closed { 0..count } else { 1..count - 1 } {
            let (from, on) = (way((i + count - 1) % count), way(i));
            let p = points[i];
            let turn = from[0] * on[1] - from[1] * on[0];
            let same = from[0] * on[0] + from[1] * on[1];
            if turn.abs() < 1e-9 && same > 0.0 {
                continue;
            }
            // The gap opens on the outer side.
            let by = if turn > 0.0 { -half } else { half };
            let a = [p[0] - from[1] * by, p[1] + from[0] * by];
            let b = [p[0] - on[1] * by, p[1] + on[0] * by];
            match pen.corner {
                Corner::Round if same < 0.97 => put(&round(p)),
                Corner::Sharp => {
                    // How far the tip is from the middle, in half widths.
                    let tip = (2.0 / (1.0 + same).max(1e-12)).sqrt();
                    if tip <= pen.miter {
                        let k = by / (1.0 + same);
                        let out = [p[0] - (from[1] + on[1]) * k, p[1] + (from[0] + on[0]) * k];
                        put(&[p, a, out, b]);
                    } else {
                        put(&[p, a, b]);
                    }
                }
                _ => put(&[p, a, b]),
            }
        }
    }
    out
}

/// Cuts a line into the dashes of its pen.
fn dashed(mut points: Vec<P>, closed: bool, pen: &Pen, out: &mut Vec<(Vec<P>, bool)>) {
    let period: f64 = pen.dashes.iter().sum();
    let long = |a: P, b: P| (b[0] - a[0]).hypot(b[1] - a[1]);
    if closed && !pen.dashes.is_empty() {
        points.push(points[0]);
    }
    let total: f64 = points.windows(2).map(|p| long(p[0], p[1])).sum();
    let odd = pen.dashes.len() % 2;
    if !(period > 0.0) || total / period * pen.dashes.len() as f64 > MOST_DASHES {
        if closed && !pen.dashes.is_empty() {
            points.pop();
        }
        out.push((points, closed));
        return;
    }
    // An odd list goes around twice before it repeats.
    let count = pen.dashes.len() * (1 + odd);
    let dash = |i: usize| {
        let v = pen.dashes[i % pen.dashes.len()].max(0.0);
        // A dash without a length still shows its ends.
        if i % 2 == 0 { v.max(period * 1e-6) } else { v }
    };
    let mut i = 0;
    let mut left = dash(0);
    let mut start = pen.start.max(0.0) % (period * (1 + odd) as f64);
    while start > 0.0 {
        let step = start.min(left);
        (start, left) = (start - step, left - step);
        if left <= 0.0 {
            i = (i + 1) % count;
            left = dash(i);
        }
    }
    let mut now: Vec<P> = if i % 2 == 0 {
        vec![points[0]]
    } else {
        Vec::new()
    };
    for pair in points.windows(2) {
        let whole = long(pair[0], pair[1]);
        let mut done = 0.0;
        while whole - done > left {
            done += left;
            let t = done / whole;
            let at = [0, 1].map(|k| pair[0][k] + (pair[1][k] - pair[0][k]) * t);
            if i % 2 == 0 {
                now.push(at);
                out.push((std::mem::take(&mut now), false));
            } else {
                now = vec![at];
            }
            i = (i + 1) % count;
            left = dash(i);
        }
        left -= whole - done;
        if i % 2 == 0 {
            now.push(pair[1]);
        }
    }
    if now.len() > 1 {
        out.push((now, false));
    }
}

/// Close to a bell curve: three passes of a sliding mean, along rows and then columns.
fn blurred(shade: &mut [f32], [w, h]: [usize; 2], sigma: f64) {
    if sigma < 0.3 || shade.is_empty() {
        return;
    }
    let wide = ((sigma * sigma * 12.0 / 3.0 + 1.0).sqrt() - 1.0) / 2.0;
    let (half, part) = (wide as usize, (wide - wide.floor()) as f32);
    let full = 1.0 / (2.0 * wide + 1.0) as f32;
    let mut line = vec![0f32; w.max(h)];
    let mut pass = |start: usize, step: usize, count: usize, shade: &mut [f32]| {
        let line = &mut line[..count];
        for (i, v) in line.iter_mut().enumerate() {
            *v = shade[start + i * step];
        }
        let at = |i: i64| -> f32 {
            usize::try_from(i)
                .ok()
                .and_then(|i| line.get(i))
                .copied()
                .unwrap_or(0.0)
        };
        let half = half as i64;
        let mut sum: f32 = (-half..=half).map(at).sum();
        for i in 0..count as i64 {
            let ends = at(i - half - 1) + at(i + half + 1);
            shade[start + i as usize * step] = (sum + ends * part) * full;
            sum += at(i + half + 1) - at(i - half);
        }
    };
    for _ in 0..3 {
        (0..h).for_each(|y| pass(y * w, 1, w, shade));
        (0..w).for_each(|x| pass(x, w, h, shade));
    }
}

/// How bright a colour is for the modes that tell brightness from hue.
fn light([r, g, b]: [f32; 3]) -> f32 {
    0.3 * r + 0.59 * g + 0.11 * b
}

fn lit(c: [f32; 3], to: f32) -> [f32; 3] {
    let by = to - light(c);
    let c = c.map(|v| v + by);
    let l = light(c);
    let low = c.into_iter().fold(f32::MAX, f32::min);
    let high = c.into_iter().fold(f32::MIN, f32::max);
    c.map(|v| {
        if low < 0.0 {
            l + (v - l) * l / (l - low).max(1e-6)
        } else if high > 1.0 {
            l + (v - l) * (1.0 - l) / (high - l).max(1e-6)
        } else {
            v
        }
    })
}

fn spread(c: [f32; 3]) -> f32 {
    c.into_iter().fold(f32::MIN, f32::max) - c.into_iter().fold(f32::MAX, f32::min)
}

fn vivid(c: [f32; 3], to: f32) -> [f32; 3] {
    let low = c.into_iter().fold(f32::MAX, f32::min);
    let by = to / spread(c).max(1e-6);
    c.map(|v| (v - low) * by)
}

fn mixed(under: Px, top: Px, mix: Mix) -> Px {
    let (ab, a) = (under[3], top[3]);
    let rgb = |c: Px| [c[0], c[1], c[2]];
    if mix == Mix::Add {
        return [0, 1, 2, 3].map(|i| (under[i] + top[i]).min(1.0));
    }
    let plain = |c: Px| rgb(c).map(|v| if c[3] > 0.0 { v / c[3] } else { 0.0 });
    let (cb, cs) = (plain(under), plain(top));
    let hard = |b: f32, s: f32| {
        if s <= 0.5 {
            b * 2.0 * s
        } else {
            b + (2.0 * s - 1.0) - b * (2.0 * s - 1.0)
        }
    };
    let each = |f: &dyn Fn(f32, f32) -> f32| [0, 1, 2].map(|i| f(cb[i], cs[i]));
    let blend = match mix {
        Mix::Normal | Mix::Add => cs,
        Mix::Multiply => each(&|b, s| b * s),
        Mix::Screen => each(&|b, s| b + s - b * s),
        Mix::Overlay => each(&|b, s| hard(s, b)),
        Mix::Darken => each(&f32::min),
        Mix::Lighten => each(&f32::max),
        Mix::Dodge => each(&|b, s| match b {
            0.0 => 0.0,
            _ if s >= 1.0 => 1.0,
            _ => (b / (1.0 - s)).min(1.0),
        }),
        Mix::Burn => each(&|b, s| match b {
            _ if b >= 1.0 => 1.0,
            _ if s <= 0.0 => 0.0,
            _ => 1.0 - ((1.0 - b) / s).min(1.0),
        }),
        Mix::HardLight => each(&hard),
        Mix::SoftLight => each(&|b, s| {
            if s <= 0.5 {
                b - (1.0 - 2.0 * s) * b * (1.0 - b)
            } else {
                let d = if b <= 0.25 {
                    ((16.0 * b - 12.0) * b + 4.0) * b
                } else {
                    b.sqrt()
                };
                b + (2.0 * s - 1.0) * (d - b)
            }
        }),
        Mix::Difference => each(&|b, s| (b - s).abs()),
        Mix::Exclusion => each(&|b, s| b + s - 2.0 * b * s),
        Mix::Hue => lit(vivid(cs, spread(cb)), light(cb)),
        Mix::Saturation => lit(vivid(cb, spread(cs)), light(cb)),
        Mix::Color => lit(cs, light(cb)),
        Mix::Luminosity => lit(cb, light(cs)),
    };
    let [r, g, b] =
        [0, 1, 2].map(|i| (1.0 - a) * under[i] + (1.0 - ab) * top[i] + a * ab * blend[i]);
    [r, g, b, a + ab - a * ab]
}
