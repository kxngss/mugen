//! Ink: smooth strokes of changing width made from the samples of a pointer, and what is rubbed out
//! of them.

mod brush;

pub use brush::{Grain, Line, Look, Tip, grain_spec};

use rune::{Color, LineCap, Shape};
use std::f64::consts::PI;

/// Nib diameter on screen at the zoom a stroke starts at, for a mouse or half pen pressure.
pub const NIB: f64 = 3.0;
/// Screen travel before the newest sample becomes permanent, so pixel steps can average out.
const MIN_TRAVEL: f64 = 3.0;
/// How far, in points, drawn ink may stray from the exact curve.
const TOLERANCE: f64 = 0.04;

/// A sample in world units: x, y and ink radius.
type Sample = [f64; 3];

/// A pen stroke. World coordinates keep it anchored, width included, as the camera moves.
#[derive(Clone)]
pub struct Stroke {
    pub look: Look,
    /// World length of a point on screen when it was drawn.
    unit: f64,
    /// Seconds since `started` at the newest input, and the width the pointer's speed gives.
    pace: (f64, f64),
    samples: Vec<Sample>,
    /// Sum and count of the input positions the newest sample stands for.
    settling: ([f64; 2], f64),
    /// World radius at normal pressure.
    nib: f64,
    /// World box around the ink: left, top, right, bottom.
    bounds: [f64; 4],
    started: f64,
}

impl Stroke {
    /// Everything but the look, as [`Stroke::from_numbers`] takes it.
    pub fn numbers(&self) -> Vec<f64> {
        let Self {
            look: _,
            unit,
            pace,
            samples,
            settling: ([x, y], count),
            nib,
            bounds: [l, t, r, b],
            started,
        } = self;
        let rest = [
            *unit, pace.0, pace.1, *x, *y, *count, *nib, *l, *t, *r, *b, *started,
        ];
        rest.into_iter()
            .chain(samples.iter().flatten().copied())
            .collect()
    }

    /// `None` if the numbers are not a stroke's.
    pub fn from_numbers(look: Look, numbers: &[f64]) -> Option<Self> {
        let (rest, samples) = numbers.split_first_chunk()?;
        let &[unit, seconds, width, x, y, count, nib, l, t, r, b, started] = rest;
        let (samples @ [_, ..], []) = samples.as_chunks() else {
            return None;
        };
        Some(Self {
            look,
            unit,
            pace: (seconds, width),
            samples: samples.to_vec(),
            settling: ([x, y], count),
            nib,
            bounds: [l, t, r, b],
            started,
        })
    }

    /// The world box around the ink: left, top, right, bottom.
    pub fn bounds(&self) -> [f64; 4] {
        self.bounds
    }

    /// How many points it goes through.
    pub fn count(&self) -> usize {
        self.samples.len()
    }

    /// How far the ink reaches from its newest point.
    pub fn radius(&self) -> f64 {
        self.samples[self.samples.len() - 1][2]
    }

    /// Whether the box around the ink shows in a `size` window.
    pub fn in_view(&self, origin: [f64; 2], zoom: f64, size: [f64; 2]) -> bool {
        let [left, top, right, bottom] = self.bounds;
        let screen = |[x, y]: [f64; 2]| [origin[0] + x * zoom, origin[1] + y * zoom, 0.0];
        overlaps(screen([left, top]), screen([right, bottom]), size)
    }

    /// The smoothed curve on screen, the same one `paint` draws, wherever it is.
    pub fn thread(&self, origin: [f64; 2], zoom: f64) -> Vec<[f64; 3]> {
        // `sections` drops what is outside the window, so hand it one that holds everything.
        let [left, top, right, bottom] = self.bounds;
        let size = [(right - left) * zoom, (bottom - top) * zoom];
        let inside = [-left * zoom, -top * zoom];
        let back = [origin[0] - inside[0], origin[1] - inside[1]];
        let mut thread = Vec::new();
        let point = |[x, y, r]: [f64; 3]| [x + back[0], y + back[1], r];
        self.sections(inside, zoom, size, |a, b| {
            if thread.is_empty() {
                thread.push(point(a.at));
            }
            thread.push(point(b.at));
        });
        if thread.is_empty() {
            let [x, y, r] = self.samples[0];
            thread.push([origin[0] + x * zoom, origin[1] + y * zoom, r * zoom]);
        }
        thread
    }

    /// `pressure` runs from 0 to 1, or is `None` for input that reports none.
    #[cfg(test)]
    pub fn new(at: [f64; 2], pressure: Option<f32>, zoom: f64, started: f64) -> Self {
        Self::styled(Look::default(), at, pressure, zoom, started)
    }

    pub fn styled(
        look: Look,
        [x, y]: [f64; 2],
        pressure: Option<f32>,
        zoom: f64,
        started: f64,
    ) -> Self {
        let nib = look.size / 2.0 / zoom;
        let r = nib * pressure.map_or(1.0, |p| look.press(p));
        Self {
            look,
            unit: 1.0 / zoom,
            pace: (0.0, 1.0),
            samples: vec![[x, y, r]],
            settling: ([x, y], 1.0),
            nib,
            bounds: [x - r, y - r, x + r, y + r],
            started,
        }
    }

    pub fn extend(&mut self, [x, y]: [f64; 2], pressure: Option<f32>, zoom: f64) {
        let last = self.samples[self.samples.len() - 1];
        // Zero is a lifted pen, not a light touch: keep the width the ink had.
        let mut r = match pressure {
            Some(p) if p > 0.0 => self.nib * self.look.press(p) * self.pace.1,
            _ if self.look.speed != 0.0 => self.nib * self.pace.1,
            _ => last[2],
        };
        let ([sum_x, sum_y], count) = self.settling;
        // The newest sample follows the pointer exactly until it is clear of the one before.
        if let [.., before, newest] = &mut self.samples[..] {
            if (newest[0] - before[0]).hypot(newest[1] - before[1]) * zoom < MIN_TRAVEL {
                // A pen tap ramps up and down in place. Its dot keeps the peak.
                r = r.max(newest[2]);
                *newest = [x, y, r];
                self.settling = ([sum_x + x, sum_y + y], count + 1.0);
            } else {
                // Then it settles on the mean of its inputs, smoothing whole-pixel mouse steps.
                (newest[0], newest[1]) = (sum_x / count, sum_y / count);
                self.samples.push([x, y, r]);
                self.settling = ([x, y], 1.0);
            }
        } else {
            self.samples.push([x, y, r]);
            self.settling = ([x, y], 1.0);
        }
        let [left, top, right, bottom] = self.bounds;
        self.bounds = [
            left.min(x - r),
            top.min(y - r),
            right.max(x + r),
            bottom.max(y + r),
        ];
    }

    /// Whether this is too brief to be deliberate if a second finger or the system takes over.
    pub fn is_stray(&self, now: f64) -> bool {
        self.samples.len() == 1 || now - self.started < 0.3
    }

    /// Adds the ink visible in a `size` window to `shape`: one ribbon whose pieces share their
    /// edges, so no antialiasing doubles up along it, with round ends and turns.
    pub fn paint(
        &self,
        shape: Shape,
        origin: [f64; 2],
        zoom: f64,
        size: [f64; 2],
        color: Color,
    ) -> Shape {
        let mut ribbon = Vec::new();
        let mut discs: Vec<Section> = Vec::new();
        // Where the ribbon so far ends.
        let mut end: Option<Section> = None;
        self.sections(origin, zoom, size, |a, b| {
            if direction(a.at, b.at).is_none() {
                // A dot, or pressure changing in place.
                discs.extend([a, b]);
                return;
            }
            if end != Some(a) {
                if let Some(end) = end {
                    end.cap(&mut ribbon);
                }
                a.reversed().cap(&mut ribbon);
            }
            if a.turns_sharply(&b) {
                discs.extend([a, b]);
            }
            let ([a_left, a_right], [b_left, b_right]) = (a.sides(), b.sides());
            ribbon.extend([a_left, a_right, b_left, b_left, a_right, b_right]);
            end = Some(b);
        });
        if let Some(end) = end {
            end.cap(&mut ribbon);
        }
        discs
            .into_iter()
            .fold(shape.triangles(ribbon, [color]), |shape, disc| {
                let [x, y, r] = disc.at.map(|v| v as f32);
                shape.segment([x, y], [x, y], 2.0 * r, LineCap::Round, color)
            })
    }

    /// Start, end, start width and end width of each piece on screen.
    #[cfg(test)]
    pub fn lines(&self, origin: [f64; 2], zoom: f64, size: [f64; 2]) -> Vec<[f32; 6]> {
        let mut lines = Vec::new();
        self.sections(origin, zoom, size, |a, b| {
            let line = [
                a.at[0],
                a.at[1],
                b.at[0],
                b.at[1],
                a.at[2] * 2.0,
                b.at[2] * 2.0,
            ];
            lines.push(line.map(|v| v as f32));
        });
        lines
    }

    /// Emits the visible pieces of the ink between consecutive cross-sections, in points.
    /// A curve through the sample midpoints smooths it, and a straight end reaches the last sample.
    fn sections(
        &self,
        origin: [f64; 2],
        zoom: f64,
        size: [f64; 2],
        mut emit: impl FnMut(Section, Section),
    ) {
        if !self.in_view(origin, zoom, size) {
            return;
        }
        let screen = |[x, y, r]: Sample| [origin[0] + x * zoom, origin[1] + y * zoom, r * zoom];
        let mut previous = Section {
            at: screen(self.samples[0]),
            along: [1.0, 0.0],
        };
        let mut curve = |control: Sample, b: Sample| {
            let a = previous.at;
            let low = [0, 1].map(|i| a[i].min(control[i]).min(b[i]));
            let high = [0, 1].map(|i| a[i].max(control[i]).max(b[i]));
            let r = a[2].max(control[2]).max(b[2]);
            let (first, second) = (direction(a, control), direction(control, b));
            // Where the curve does not point anywhere, it keeps the way it was going.
            let start = Section {
                at: a,
                along: first.or(second).unwrap_or(previous.along),
            };
            // Reuse the exact section the last piece ended on, or rounding would open a seam.
            if previous.turns_sharply(&start) {
                previous = start;
            }
            if !overlaps([low[0], low[1], r], [high[0], high[1], r], size) {
                previous = Section {
                    at: b,
                    along: second.unwrap_or(start.along),
                };
                return;
            }
            // Enough steps to hide the bend, both of the middle and of the outer edge.
            let bend = (a[0] - 2.0 * control[0] + b[0]).hypot(a[1] - 2.0 * control[1] + b[1]);
            let turn = first.zip(second).map_or(0.0, |(a, b)| angle(a, b));
            let steps = (bend / (4.0 * TOLERANCE))
                .sqrt()
                .max(turn / (8.0 * TOLERANCE / r).sqrt())
                .ceil()
                .max(1.0);
            for step in 1..=steps as u32 {
                let t = f64::from(step) / steps;
                let (p, q) = (mix(a, control, t), mix(control, b, t));
                let next = Section {
                    at: mix(p, q, t),
                    along: direction(p, q).unwrap_or(previous.along),
                };
                emit(previous, next);
                previous = next;
            }
        };
        // Zoomed out, skip samples that would land close to the last: within half a point, or a
        // whole one where the line is so thin that it only tints what is under it.
        let least = if self.nib * zoom < 0.25 { 1.0 } else { 0.5 };
        let mut from = screen(self.samples[0]);
        let mut kept = from;
        let last = self.samples.len() - 1;
        for (i, &sample) in self.samples.iter().enumerate().skip(1) {
            let next = screen(sample);
            if i < last && (0..3).all(|k| (next[k] - kept[k]).abs() < least) {
                continue;
            }
            let middle = mix(kept, next, 0.5);
            let control = if from == kept {
                mix(from, middle, 0.5)
            } else {
                kept
            };
            curve(control, middle);
            (from, kept) = (middle, next);
        }
        curve(mix(from, kept, 0.5), kept);
    }
}

/// The ink's cross-section at a point on its path, on screen.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Section {
    at: Sample,
    /// Unit direction of the path.
    along: [f64; 2],
}

impl Section {
    fn sides(&self) -> [[f32; 2]; 2] {
        let ([x, y, r], [dx, dy]) = (self.at, self.along);
        [r, -r].map(|r| [(x - dy * r) as f32, (y + dx * r) as f32])
    }

    fn reversed(&self) -> Self {
        Self {
            at: self.at,
            along: self.along.map(|v| -v),
        }
    }

    /// Adds a half disc ahead of the section, sharing its edge with the ribbon behind.
    fn cap(&self, ribbon: &mut Vec<[f32; 2]>) {
        let ([x, y, r], [dx, dy]) = (self.at, self.along);
        let [left, right] = self.sides();
        let steps = (PI / (8.0 * TOLERANCE / r).sqrt()).ceil().max(2.0);
        let mut previous = right;
        for step in 1..steps as u32 {
            let (sin, cos) = (PI * f64::from(step) / steps).sin_cos();
            let (ahead, aside) = (r * sin, r * cos);
            let next = [
                (x + dx * ahead + dy * aside) as f32,
                (y + dy * ahead - dx * aside) as f32,
            ];
            ribbon.extend([left, previous, next]);
            previous = next;
        }
    }

    /// Whether a straight edge on to `next` would cut the outside of the turn visibly.
    fn turns_sharply(&self, next: &Section) -> bool {
        self.at[2].max(next.at[2]) * (1.0 - (angle(self.along, next.along) / 2.0).cos()) > 0.15
    }
}

fn direction(a: Sample, b: Sample) -> Option<[f64; 2]> {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let length = dx.hypot(dy);
    (length > 1e-6).then(|| [dx / length, dy / length])
}

/// Unsigned angle between two unit directions.
fn angle(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] * b[1] - a[1] * b[0])
        .atan2(a[0] * b[0] + a[1] * b[1])
        .abs()
}

/// Nib scale for a pen pressure: a quarter at the lightest touch, 1 at half, 1.75 at full.
fn response(pressure: f32) -> f64 {
    0.25 + 1.5 * f64::from(pressure)
}

fn mix(a: Sample, b: Sample, t: f64) -> Sample {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

/// Whether the box from `low` to `high`, grown by each corner's radius, shows in the window.
fn overlaps(low: Sample, high: Sample, size: [f64; 2]) -> bool {
    (0..2).all(|i| high[i] + high[2] >= 0.0 && low[i] - low[2] <= size[i])
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: [f64; 2] = [800.0, 600.0];

    fn lines(stroke: &Stroke, origin: [f64; 2], zoom: f64) -> Vec<[Section; 2]> {
        let mut lines = Vec::new();
        stroke.sections(origin, zoom, SIZE, |a, b| lines.push([a, b]));
        lines
    }

    fn near(a: Sample, b: Sample) -> bool {
        (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-2
    }

    /// A quarter circle of radius 100 around (100, 100), offset into the world by `at`.
    fn arc(at: f64) -> Stroke {
        let point = |i: u32| {
            let (sin, cos) = (f64::from(i) * 0.1).sin_cos();
            [at + 100.0 + 100.0 * cos, at + 100.0 + 100.0 * sin]
        };
        let mut stroke = Stroke::new(point(0), None, 1.0, 0.0);
        for i in 1..=15 {
            stroke.extend(point(i), None, 1.0);
        }
        stroke
    }

    #[test]
    fn ink_is_connected_smooth_and_reaches_both_ends() {
        for zoom in [0.25, 1.0, 5.0] {
            let origin = [100.0 - 100.0 * zoom; 2];
            let lines = lines(&arc(0.0), origin, zoom);
            let end = |angle: f64| {
                let (sin, cos) = angle.sin_cos();
                [100.0 + 100.0 * zoom * cos, 100.0 + 100.0 * zoom * sin, 0.0]
            };
            assert!(near(lines[0][0].at, end(0.0)));
            if zoom == 1.0 {
                assert!(near(lines[lines.len() - 1][1].at, end(1.5)));
            }
            for pair in lines.windows(2) {
                // The same section, bit for bit, or a seam would show.
                assert_eq!(pair[0][1], pair[1][0]);
            }
            for [a, b] in lines {
                assert!(!a.turns_sharply(&b));
                assert!((b.at[2] * 2.0 - NIB * zoom).abs() < 1e-9);
            }
        }
    }

    #[test]
    fn distant_ink_keeps_its_shape() {
        let far = 1e9;
        let (here, there) = (
            lines(&arc(0.0), [0.0; 2], 1.0),
            lines(&arc(far), [-far; 2], 1.0),
        );
        assert_eq!(here.len(), there.len());
        for (a, b) in here.iter().zip(&there) {
            assert!(near(a[0].at, b[0].at) && near(a[1].at, b[1].at));
        }
    }

    #[test]
    fn only_visible_ink_is_drawn() {
        let mut stroke = Stroke::new([0.0, 300.0], None, 1.0, 0.0);
        for i in 1..=10_000 {
            stroke.extend([f64::from(i) * 10.0, 300.0], None, 1.0);
        }
        assert!(lines(&stroke, [0.0, 400.0], 1.0).is_empty());
        let visible = lines(&stroke, [-50_000.0, 0.0], 1.0);
        assert!((80..90).contains(&visible.len()), "{}", visible.len());
        // Zoomed out, samples merge instead of piling up.
        assert!(lines(&stroke, [0.0; 2], 0.01).len() <= 2_001);
    }

    #[test]
    fn jitter_is_merged_but_the_end_still_follows() {
        let mut stroke = Stroke::new([0.0; 2], None, 1.0, 0.0);
        for i in 1..=100 {
            stroke.extend([f64::from(i) * 0.1, 0.0], None, 1.0);
        }
        assert!(stroke.samples.len() <= 7, "{}", stroke.samples.len());
        assert_eq!(stroke.samples[stroke.samples.len() - 1][0], 10.0);
    }

    #[test]
    fn pressure_sets_width_and_a_tap_keeps_its_peak() {
        let mut stroke = Stroke::new([50.0; 2], Some(0.1), 1.0, 0.0);
        for pressure in [0.5, 1.0, 0.2, 0.0] {
            stroke.extend([50.0; 2], Some(pressure), 1.0);
        }
        let widest = lines(&stroke, [0.0; 2], 1.0)
            .into_iter()
            .map(|[_, end]| end.at[2] * 2.0)
            .fold(0.0, f64::max);
        assert!((widest - NIB * 1.75).abs() < 1e-9, "{widest}");

        let mut stroke = Stroke::new([0.0; 2], Some(0.5), 1.0, 0.0);
        stroke.extend([100.0, 0.0], Some(1.0), 1.0);
        stroke.extend([200.0, 0.0], Some(0.0), 1.0);
        stroke.extend([300.0, 0.0], None, 1.0);
        let radii: Vec<_> = stroke.samples.iter().map(|s| s[2] / (NIB / 2.0)).collect();
        assert_eq!(radii, [1.0, 1.75, 1.75, 1.75]);
    }
}
