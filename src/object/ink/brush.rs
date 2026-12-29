//! What makes one pencil differ from another: how a path of samples turns into paint.

use super::{Sample, Stroke, direction, mix, response};
use crate::object::blend::Blend;
use crate::object::frame::View;
use crate::tools::field::choices;
use rune::{Color, El, ElementShader, LineCap, ShaderSpec, Shape, el};
use std::borrow::Cow;
use std::cell::OnceCell;
use std::f64::consts::TAU;

choices!(
    /// The outline of the nib.
    Tip { Round = "Round", Square = "Square" }
);
choices!(Line { Solid = "Solid", Dashed = "Dashed", Dotted = "Dotted", DashDot = "Dash-dot" });
choices!(
    /// The surface the ink catches on.
    Grain { None = "None", Paper = "Paper", Chalk = "Chalk", Canvas = "Canvas", Dry = "Dry brush" }
);

/// Most dabs a stroke is stamped with. Longer ones are spaced wider.
const DABS: f64 = 5000.0;
/// Corners of a dab too big or too narrow for a round segment.
const SIDES: usize = 20;

/// Everything about a stroke but where it goes. Sizes are points on screen when drawn, shares
/// are percentages.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub size: f64,
    /// `None` follows the page's ink.
    pub color: Option<u32>,
    pub opacity: f64,
    pub blend: Blend,
    pub flow: f64,
    pub hardness: f64,
    pub tip: Tip,
    /// Height of the nib as a share of its width, and its turn in degrees.
    pub roundness: f64,
    pub angle: f64,
    /// How much pen pressure changes the width, and what bends the response.
    pub pressure: f64,
    pub pressure_curve: f64,
    /// Above 0 fast strokes thin out, below 0 they swell.
    pub speed: f64,
    pub taper_in: f64,
    pub taper_out: f64,
    pub grain: Grain,
    pub grain_strength: f64,
    pub grain_size: f64,
    /// Share of the size between dabs. 0 is one unbroken line.
    pub spacing: f64,
    pub size_jitter: f64,
    pub scatter: f64,
    pub angle_jitter: f64,
    pub flow_jitter: f64,
    pub line: Line,
    pub dash: f64,
    pub gap: f64,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            size: super::NIB,
            color: None,
            opacity: 100.0,
            blend: Blend::Normal,
            flow: 100.0,
            hardness: 100.0,
            tip: Tip::Round,
            roundness: 100.0,
            angle: 0.0,
            pressure: 100.0,
            pressure_curve: 0.0,
            speed: 0.0,
            taper_in: 0.0,
            taper_out: 0.0,
            grain: Grain::None,
            grain_strength: 60.0,
            grain_size: 100.0,
            spacing: 0.0,
            size_jitter: 0.0,
            scatter: 0.0,
            angle_jitter: 0.0,
            flow_jitter: 0.0,
            line: Line::Solid,
            dash: 4.0,
            gap: 3.0,
        }
    }
}

thread_local! {
    static GRAIN: OnceCell<ShaderSpec> = const { OnceCell::new() };
}

/// The shader of paper and chalk in ink, compiled before it is first drawn with.
pub fn grain_spec() -> ShaderSpec {
    GRAIN.with(|spec| {
        spec.get_or_init(|| ShaderSpec::new(include_str!("grain.wgsl")))
            .clone()
    })
}

/// The noise of `grain.wgsl`.
fn noise(p: [f32; 2]) -> f32 {
    let fract = |v: f32| v - v.floor();
    let hash = |x: f32, y: f32| {
        let (x, y) = (fract(x * 0.1031), fract(y * 0.1030));
        let by = x * (y + 33.33) + y * (x + 33.33);
        let (x, y) = (x + by, y + by);
        fract((x + y) * x * 7.13 + y)
    };
    let [x, y] = p.map(f32::floor);
    let [u, v] = p.map(fract).map(|f| f * f * (3.0 - 2.0 * f));
    let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let top = mix(hash(x, y), hash(x + 1.0, y), u);
    let low = mix(hash(x, y + 1.0), hash(x + 1.0, y + 1.0), u);
    mix(top, low, v)
}

impl Look {
    /// Share of the full width at a pen pressure.
    pub fn press(&self, pressure: f32) -> f64 {
        let bent = f64::from(pressure.clamp(0.0, 1.0)).powf(2f64.powf(-self.pressure_curve / 50.0));
        let amount = self.pressure / 100.0;
        1.0 - amount + amount * response(bent as f32)
    }

    /// Whether the ink is stamped dab by dab instead of drawn as one ribbon.
    pub fn stamped(&self) -> bool {
        self.flow < 100.0
            || self.spacing > 0.0
            || self.size_jitter > 0.0
            || self.scatter > 0.0
            || self.angle_jitter > 0.0
            || self.flow_jitter > 0.0
    }

    pub fn needs_layer(&self) -> bool {
        self.grain != Grain::None && self.grain_strength > 0.0
    }

    /// The grain's holes as opacity, fixed to the board, for cutting out of the ink.
    pub fn grain_layer(&self, view: &View, seed: u64) -> Option<El> {
        if !self.needs_layer() {
            return None;
        }
        let spec = grain_spec();
        let scale = view.zoom * self.grain_size / 100.0;
        // The noise repeats far apart, so wrapping keeps the numbers small and exact.
        let shift =
            |i: usize| (((-view.origin[i] / scale) % 4096.0) + (seed % 61) as f64 * 7.0) as f32;
        Some(
            el().instant_changes().shader(
                ElementShader::new(spec)
                    .uniform_vec4([shift(0), shift(1), scale as f32, self.grain as u8 as f32])
                    .uniform_vec4([
                        view.size[0] as f32,
                        view.size[1] as f32,
                        (self.grain_strength / 100.0) as f32,
                        self.angle.to_radians() as f32,
                    ]),
            ),
        )
    }

    /// What `grain.wgsl` leaves out of the ink at a place on the board, as opacity.
    pub fn hole(&self, at: [f64; 2], seed: u64) -> f32 {
        let own = (seed % 61) as f64 * 7.0;
        let p = at.map(|v| ((v / (self.grain_size / 100.0)) % 4096.0 + own) as f32);
        let ramp = |from: f32, to: f32, v: f32| {
            let t = ((v - from) / (to - from)).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        let n = |x: f32, y: f32| noise([p[0] * x, p[1] * y]);
        let hole = match self.grain {
            Grain::None => 0.0,
            Grain::Paper => ramp(0.42, 0.72, 0.6 * n(0.9, 0.9) + 0.4 * n(2.1, 2.1)),
            Grain::Chalk => {
                let n = 0.5 * n(0.35, 0.35) + 0.3 * n(0.9, 0.9) + 0.2 * n(2.6, 2.6);
                ramp(0.44, 0.58, n)
            }
            Grain::Canvas => {
                let [x, y] = p.map(|v| 1.0 - (v * 1.05).sin().abs());
                ramp(0.35, 0.95, x.max(y) * (0.75 + 0.5 * n(1.7, 1.7)))
            }
            Grain::Dry => {
                let (sin, cos) = (self.angle.to_radians() as f32).sin_cos();
                let [x, y] = [p[0] * cos + p[1] * sin, p[1] * cos - p[0] * sin];
                let n = 0.65 * noise([x * 0.03, y * 0.75]) + 0.35 * noise([x * 0.12, y * 1.9]);
                ramp(0.42, 0.62, n)
            }
        };
        (hole * (self.grain_strength / 100.0) as f32 * 1.25).clamp(0.0, 1.0)
    }

    /// Half width of the nib across a path going `along`, as a share of its radius.
    fn across(&self, along: [f64; 2]) -> f64 {
        let (sin, cos) = self.angle.to_radians().sin_cos();
        // The path's normal, seen from the nib.
        let (nx, ny) = (-along[1], along[0]);
        let (x, y) = (nx * cos + ny * sin, ny * cos - nx * sin);
        let flat = self.roundness / 100.0;
        match self.tip {
            Tip::Round => x.hypot(y * flat),
            // As wide as the round nib along its sides.
            Tip::Square => x.abs() + y.abs() * flat,
        }
    }
}

/// A repeatable number from 0 to 1.
fn chance(seed: u64, i: u64) -> f64 {
    let mut x = seed ^ i.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    (x ^ (x >> 31)) as f64 / u64::MAX as f64
}

impl Stroke {
    /// The same stroke with every sample moved.
    pub fn mapped(&self, place: impl Fn(Sample) -> Sample) -> Self {
        let samples: Vec<Sample> = self.samples.iter().map(|&s| place(s)).collect();
        let [x, y, _] = self.samples[0];
        let scale = place([x, y, 1.0])[2];
        Self {
            unit: self.unit * scale,
            nib: self.nib * scale,
            bounds: boxed(&samples),
            samples,
            ..self.clone()
        }
    }

    /// The same path in another look. Its width follows the size it was drawn at.
    pub fn restyled(&self, look: Look) -> Self {
        let by = look.size / self.look.size;
        let samples: Vec<Sample> = self
            .samples
            .iter()
            .map(|&[x, y, r]| [x, y, r * by])
            .collect();
        Self {
            bounds: boxed(&samples),
            nib: self.nib * by,
            samples,
            look,
            ..self.clone()
        }
    }

    /// Its look with lengths as they are on the board, whatever the zoom it was drawn at.
    pub fn look_at_full_size(&self) -> Look {
        Look {
            size: self.nib * 2.0,
            taper_in: self.look.taper_in * self.unit,
            taper_out: self.look.taper_out * self.unit,
            ..self.look.clone()
        }
    }

    /// What it is painted as: plain ribbons, one for every dash.
    pub fn ribbons(&self) -> Vec<Self> {
        self.dressed().into_owned()
    }

    /// Its points with their radius.
    pub fn samples(&self) -> &[[f64; 3]] {
        &self.samples
    }

    /// The same path and widths in another look.
    pub fn worn(self, look: Look) -> Self {
        Self {
            nib: look.size / 2.0 * self.unit,
            look,
            ..self
        }
    }

    /// The same path through other samples.
    pub fn through(&self, points: impl IntoIterator<Item = [f64; 2]>) -> Self {
        let samples: Vec<Sample> = points.into_iter().map(|[x, y]| [x, y, self.nib]).collect();
        if samples.is_empty() {
            return self.clone();
        }
        let last = samples[samples.len() - 1];
        Self {
            bounds: boxed(&samples),
            settling: ([last[0], last[1]], 1.0),
            samples,
            ..self.clone()
        }
    }

    pub fn points(&self) -> impl Iterator<Item = [f64; 2]> + '_ {
        self.samples.iter().map(|&[x, y, _]| [x, y])
    }

    /// `extend`, with the pointer's speed taken into account.
    pub fn follow(&mut self, at: [f64; 2], pressure: Option<f32>, zoom: f64, now: f64) {
        if self.look.speed != 0.0 {
            let last = self.samples[self.samples.len() - 1];
            let since = now - self.started;
            let took = (since - self.pace.0).max(1e-3);
            let speed = (at[0] - last[0]).hypot(at[1] - last[1]) * zoom / took;
            // Points per second: 1200 is a brisk stroke.
            let part = (speed / 1200.0).min(1.5) / 1.5;
            let wanted = (1.0 - self.look.speed / 100.0 * part * 0.85).max(0.15);
            self.pace = (since, self.pace.1 + (wanted - self.pace.1) * 0.25);
        }
        self.extend(at, pressure, zoom);
    }

    /// How far paint may reach past the samples' own radius, in the world.
    pub fn reach(&self) -> f64 {
        let look = &self.look;
        let corner = if look.tip == Tip::Square { 0.5 } else { 0.0 };
        self.nib * (0.1 + corner + (look.scatter + look.size_jitter) / 50.0)
    }

    /// Whether a world point lies on the ink, give or take `slack`.
    pub fn near(&self, at: [f64; 2], slack: f64) -> bool {
        self.lies_near(at, slack, |way| way)
    }

    /// `near`, with every way between two points `seen` in other measures.
    fn lies_near(&self, [x, y]: [f64; 2], slack: f64, seen: impl Fn([f64; 2]) -> [f64; 2]) -> bool {
        let far = |a: Sample, b: Sample| {
            let [dx, dy] = seen([b[0] - a[0], b[1] - a[1]]);
            let [px, py] = seen([x - a[0], y - a[1]]);
            let length = dx * dx + dy * dy;
            let t = if length > 0.0 {
                ((px * dx + py * dy) / length).clamp(0.0, 1.0)
            } else {
                0.0
            };
            (px - dx * t).hypot(py - dy * t) - mix(a, b, t)[2]
        };
        let samples = &self.samples;
        far(samples[0], samples[0]) <= slack
            || samples
                .windows(2)
                .any(|pair| far(pair[0], pair[1]) <= slack)
    }

    /// Whether a disc of radius `r` lies wholly under the ink.
    pub fn covers(&self, at: [f64; 2], r: f64) -> bool {
        let look = &self.look;
        if !look.stamped() || look.roundness >= 100.0 {
            return self.near(at, -r * 0.98);
        }
        // Seen along a flat tip and stretched across it, the tip is as good as round.
        let (sin, cos) = look.angle.to_radians().sin_cos();
        let flat = look.roundness / 100.0;
        let seen = |[x, y]: [f64; 2]| [x * cos + y * sin, (y * cos - x * sin) / flat];
        (0..8).all(|i| {
            let (sin, cos) = (f64::from(i) / 8.0 * TAU).sin_cos();
            let rim = [at[0] + cos * r * 0.98, at[1] + sin * r * 0.98];
            self.lies_near(rim, 0.0, seen)
        })
    }

    /// The samples as the look bends them: thinner at tapered ends, as wide as a flat nib is in
    /// the direction it goes, and broken into dashes.
    fn dressed(&self) -> Cow<'_, [Self]> {
        let look = &self.look;
        let flat = (look.roundness < 100.0 || look.tip == Tip::Square) && !look.stamped();
        let tapered = look.taper_in > 0.0 || look.taper_out > 0.0;
        if (!flat && !tapered && look.line == Line::Solid) || self.samples.len() < 2 {
            return Cow::Borrowed(std::slice::from_ref(self));
        }
        // Even steps, so long straight pieces bend and break where they should.
        let step = (3.0 * self.unit).max(self.length() / 4000.0);
        let mut samples = vec![self.samples[0]];
        for pair in self.samples.windows(2) {
            let length = (pair[1][0] - pair[0][0]).hypot(pair[1][1] - pair[0][1]);
            let parts = (length / step).ceil().max(1.0);
            samples.extend((1..=parts as u32).map(|i| mix(pair[0], pair[1], f64::from(i) / parts)));
        }
        let mut along = vec![0.0];
        for pair in samples.windows(2) {
            let length = (pair[1][0] - pair[0][0]).hypot(pair[1][1] - pair[0][1]);
            along.push(along[along.len() - 1] + length);
        }
        let total = along[along.len() - 1];
        if tapered && total > 0.0 {
            let (mut start, mut end) = (look.taper_in * self.unit, look.taper_out * self.unit);
            let fit = (total / (start + end)).min(1.0);
            (start, end) = (start * fit, end * fit);
            for (sample, at) in samples.iter_mut().zip(&along) {
                let part = |length: f64, from: f64| {
                    if length > 0.0 {
                        (from / length).min(1.0)
                    } else {
                        1.0
                    }
                };
                let t = part(start, *at) * part(end, total - at);
                // A round shoulder, like a nib lifting off.
                sample[2] *= (1.0 - (1.0 - t).powi(2)).sqrt().max(0.04);
            }
        }
        if flat {
            let turned: Vec<f64> = (0..samples.len())
                .map(|i| {
                    let (a, b) = (
                        samples[i.saturating_sub(2)],
                        samples[(i + 2).min(samples.len() - 1)],
                    );
                    direction(a, b).map_or(1.0, |d| look.across(d))
                })
                .collect();
            for (sample, by) in samples.iter_mut().zip(turned) {
                sample[2] *= by.max(0.04);
            }
        }
        let width = 2.0 * self.nib;
        let (on, off) = (look.dash * width, look.gap.max(0.1) * width);
        // Lengths on and off by turns. Round ends add a width to every dash.
        let pattern: &[f64] = match look.line {
            Line::Solid => return Cow::Owned(vec![self.with_samples(samples)]),
            Line::Dashed => &[on, off + width],
            Line::Dotted => &[0.0, off + width],
            Line::DashDot => &[on, off + width, 0.0, off + width],
        };
        let mut pieces = Vec::new();
        let (mut from, mut turn) = (0.0, 0);
        while from <= total {
            let to = (from + pattern[turn % pattern.len()]).min(total);
            if turn % 2 == 0 {
                let mut piece = vec![at_length(&samples, &along, from)];
                piece.extend(
                    samples
                        .iter()
                        .zip(&along)
                        .filter(|&(_, &at)| at > from && at < to)
                        .map(|(&s, _)| s),
                );
                piece.push(at_length(&samples, &along, to));
                pieces.push(self.with_samples(piece));
            }
            // Whatever the numbers are, there is an end to the pieces.
            let least = (self.unit * 0.01).max(total / 20_000.0);
            from += pattern[turn % pattern.len()].max(least);
            turn += 1;
        }
        Cow::Owned(pieces)
    }

    fn with_samples(&self, samples: Vec<Sample>) -> Self {
        Self {
            bounds: boxed(&samples),
            samples,
            look: Look {
                taper_in: 0.0,
                taper_out: 0.0,
                line: Line::Solid,
                ..self.look.clone()
            },
            ..self.clone()
        }
    }

    fn length(&self) -> f64 {
        self.samples
            .windows(2)
            .map(|p| (p[1][0] - p[0][0]).hypot(p[1][1] - p[0][1]))
            .sum()
    }

    /// Adds the ink as its look has it. `ink` stands in for an automatic colour.
    pub fn draw(
        &self,
        mut shape: Shape,
        origin: [f64; 2],
        zoom: f64,
        size: [f64; 2],
        ink: Color,
    ) -> Shape {
        let color = self.look.color.map_or(ink, Color::srgb);
        if self.look.stamped() || self.look.hardness < 100.0 {
            for dabs in self.dabs(origin, zoom, size, color) {
                shape = dabs
                    .discs
                    .into_iter()
                    .fold(shape, |shape, ([x, y, r], color)| {
                        let at = [x as f32, y as f32];
                        shape.segment(at, at, (2.0 * r) as f32, LineCap::Round, color)
                    });
                if !dabs.points.is_empty() {
                    shape = shape.triangles(dabs.points, dabs.colors);
                }
            }
            return shape;
        }
        for piece in self.dressed().iter() {
            shape = piece.paint(shape, origin, zoom, size, color);
        }
        shape
    }

    /// The pieces of ink that is no plain ribbon, on screen.
    pub fn dabs(&self, origin: [f64; 2], zoom: f64, size: [f64; 2], color: Color) -> Vec<Dabs> {
        let pieces = self.dressed();
        let pieces = pieces.iter().enumerate();
        pieces
            .map(|(i, piece)| {
                if self.look.stamped() {
                    piece.stamp(origin, zoom, size, color, i as u64)
                } else {
                    piece.soft(origin, zoom, size, color)
                }
            })
            .collect()
    }

    /// One ribbon that fades from its hard core to its edges.
    fn soft(&self, origin: [f64; 2], zoom: f64, size: [f64; 2], color: Color) -> Dabs {
        let core = self.look.hardness / 100.0;
        let clear = color.alpha(0.0);
        let (mut points, mut colors) = (Vec::new(), Vec::new());
        let mut dots = Vec::new();
        let (mut first, mut last): (Option<super::Section>, Option<super::Section>) = (None, None);
        self.sections(origin, zoom, size, |a, b| {
            if direction(a.at, b.at).is_none() {
                dots.push(b.at);
                return;
            }
            // Nib edge, core, core, nib edge.
            let rows = [a, b].map(|s| {
                let ([x, y, r], [dx, dy]) = (s.at, s.along);
                [1.0, core, -core, -1.0].map(|k| [(x - dy * r * k) as f32, (y + dx * r * k) as f32])
            });
            let shades = [clear, color, color, clear];
            for i in 0..3 {
                for (row, column) in [(0, i), (0, i + 1), (1, i), (1, i), (0, i + 1), (1, i + 1)] {
                    points.push(rows[row][column]);
                    colors.push(shades[column]);
                }
            }
            first.get_or_insert(a.reversed());
            last = Some(b);
        });
        for end in [first, last].into_iter().flatten() {
            let ([x, y, r], [dx, dy]) = (end.at, end.along);
            let from = dy.atan2(dx) - TAU / 4.0;
            fan(
                &mut points,
                &mut colors,
                [x, y, r],
                core,
                [from, TAU / 2.0],
                color,
            );
        }
        if last.is_none() {
            // A tap: one soft dot.
            dots.truncate(1);
            for dot in dots {
                fan(&mut points, &mut colors, dot, core, [0.0, TAU], color);
            }
        }
        Dabs {
            points,
            colors,
            discs: Vec::new(),
        }
    }

    /// Dab after dab along the path.
    fn stamp(&self, origin: [f64; 2], zoom: f64, size: [f64; 2], color: Color, piece: u64) -> Dabs {
        let look = &self.look;
        let path = self.thread(origin, zoom);
        let total: f64 = path
            .windows(2)
            .map(|p| (p[1][0] - p[0][0]).hypot(p[1][1] - p[0][1]))
            .sum();
        // Without a spacing of its own the ink still builds up from close dabs.
        let share = if look.spacing > 0.0 {
            look.spacing
        } else {
            12.0
        } / 100.0;
        let least = (total / DABS).max(0.35);
        let round = look.tip == Tip::Round && look.roundness >= 100.0;
        // One pass over a spot adds up to the flow, however many dabs that takes.
        let passes = (1.0 / share).max(1.0);
        let flow = 1.0 - (1.0 - (look.flow / 100.0).min(0.995)).powf(1.0 / passes);
        let flow = if look.flow >= 100.0 { 1.0 } else { flow };
        let seed =
            self.samples[0][0].to_bits() ^ self.samples[0][1].to_bits().rotate_left(17) ^ piece;
        let (mut points, mut colors, mut discs) = (Vec::new(), Vec::new(), Vec::new());
        let mut dab = |i: u64, [x, y, r]: Sample| {
            let roll = |k: u64| chance(seed, i * 8 + k) * 2.0 - 1.0;
            let r = r * (1.0 + roll(0) * look.size_jitter / 100.0).max(0.05);
            let away = look.scatter / 100.0 * 2.0 * r;
            let (x, y) = (x + roll(1) * away, y + roll(2) * away);
            if x + r < 0.0 || y + r < 0.0 || x - r > size[0] || y - r > size[1] {
                return;
            }
            let alpha = flow * (1.0 - chance(seed, i * 8 + 3) * look.flow_jitter / 100.0);
            let color = color.alpha(alpha as f32);
            if round && look.hardness >= 100.0 {
                discs.push(([x, y, r], color));
                return;
            }
            let turn = look.angle.to_radians() + roll(4) * look.angle_jitter / 100.0 * TAU / 2.0;
            let core = (look.hardness / 100.0).min((1.0 - 0.7 / r).max(0.0));
            let from = points.len();
            match look.tip {
                Tip::Round => fan(
                    &mut points,
                    &mut colors,
                    [0.0, 0.0, r],
                    core,
                    [0.0, TAU],
                    color,
                ),
                Tip::Square => square(&mut points, &mut colors, r, core, color),
            }
            let (sin, cos) = turn.sin_cos();
            for point in &mut points[from..] {
                let [px, py] = [
                    f64::from(point[0]),
                    f64::from(point[1]) * look.roundness / 100.0,
                ];
                *point = [
                    (x + px * cos - py * sin) as f32,
                    (y + px * sin + py * cos) as f32,
                ];
            }
        };
        let (mut i, mut next, mut gone) = (0, 0.0, 0.0);
        if path.len() < 2 || total == 0.0 {
            dab(0, path[0]);
        }
        for pair in path.windows(2) {
            let length = (pair[1][0] - pair[0][0]).hypot(pair[1][1] - pair[0][1]);
            while next <= gone + length && length > 0.0 {
                let at = mix(pair[0], pair[1], (next - gone) / length);
                dab(i, at);
                i += 1;
                next += (2.0 * at[2] * share).max(least);
            }
            gone += length;
        }
        Dabs {
            points,
            colors,
            discs,
        }
    }
}

/// Ink as triangles, with a colour for each of their corners, or as round dabs.
#[derive(Default)]
pub struct Dabs {
    pub points: Vec<[f32; 2]>,
    pub colors: Vec<Color>,
    pub discs: Vec<(Sample, Color)>,
}

/// Part of a disc from an angle on, opaque to `core` of its radius and clear at its edge.
fn fan(
    points: &mut Vec<[f32; 2]>,
    colors: &mut Vec<Color>,
    [x, y, r]: Sample,
    core: f64,
    [from, sweep]: [f64; 2],
    color: Color,
) {
    let clear = color.alpha(0.0);
    let steps = ((SIDES as f64 * sweep / TAU) * (r / 12.0).clamp(0.6, 3.0)).ceil() as usize;
    let at = |i: usize, k: f64| {
        let (sin, cos) = (from + sweep * i as f64 / steps as f64).sin_cos();
        [(x + r * k * cos) as f32, (y + r * k * sin) as f32]
    };
    for i in 0..steps {
        points.extend([[x as f32, y as f32], at(i, core), at(i + 1, core)]);
        colors.extend([color; 3]);
        points.extend([at(i, core), at(i, 1.0), at(i + 1, core)]);
        colors.extend([color, clear, color]);
        points.extend([at(i + 1, core), at(i, 1.0), at(i + 1, 1.0)]);
        colors.extend([color, clear, clear]);
    }
}

fn square(points: &mut Vec<[f32; 2]>, colors: &mut Vec<Color>, r: f64, core: f64, color: Color) {
    let clear = color.alpha(0.0);
    let corner = |i: usize, k: f64| {
        let [x, y] = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]][i % 4];
        [(x * r * k) as f32, (y * r * k) as f32]
    };
    for i in 0..4 {
        points.extend([[0.0, 0.0], corner(i, core), corner(i + 1, core)]);
        colors.extend([color; 3]);
        points.extend([corner(i, core), corner(i, 1.0), corner(i + 1, core)]);
        colors.extend([color, clear, color]);
        points.extend([corner(i + 1, core), corner(i, 1.0), corner(i + 1, 1.0)]);
        colors.extend([color, clear, clear]);
    }
}

/// The point `at` along samples whose running lengths are `along`.
fn at_length(samples: &[Sample], along: &[f64], at: f64) -> Sample {
    let i = along
        .partition_point(|&l| l < at)
        .clamp(1, samples.len() - 1);
    let (a, b) = (along[i - 1], along[i]);
    let t = if b > a { (at - a) / (b - a) } else { 0.0 };
    mix(samples[i - 1], samples[i], t.clamp(0.0, 1.0))
}

fn boxed(samples: &[Sample]) -> [f64; 4] {
    samples
        .iter()
        .map(|&[x, y, r]| [x - r, y - r, x + r, y + r])
        .reduce(crate::object::frame::join)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(look: Look) -> Stroke {
        let mut stroke = Stroke::styled(look, [0.0, 0.0], None, 1.0, 0.0);
        stroke.extend([100.0, 0.0], None, 1.0);
        stroke
    }

    #[test]
    fn the_plain_pen_is_left_alone() {
        let stroke = line(Look::default());
        assert!(matches!(stroke.dressed(), Cow::Borrowed(_)));
        assert!(!stroke.look.stamped() && !stroke.look.needs_layer());
        assert!((Look::default().press(0.5) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn dashes_cover_the_line_with_gaps() {
        let stroke = line(Look {
            size: 2.0,
            line: Line::Dashed,
            dash: 5.0,
            gap: 4.0,
            ..Look::default()
        });
        // Ten on, eight off and two for the round ends.
        let pieces = stroke.dressed();
        assert_eq!(pieces.len(), 6);
        let at = |i: usize| pieces[i].samples[0][0];
        assert!((at(1) - 20.0).abs() < 1e-6 && (at(5) - 100.0).abs() < 1e-6);
    }

    #[test]
    fn ends_taper_and_a_flat_nib_depends_on_the_way_it_goes() {
        let tapered = line(Look {
            taper_in: 30.0,
            ..Look::default()
        });
        let samples = &tapered.dressed()[0].samples;
        assert!(samples[0][2] < 0.1 && (samples[samples.len() - 1][2] - 1.5).abs() < 1e-9);

        let flat = Look {
            roundness: 20.0,
            ..Look::default()
        };
        assert!((flat.across([1.0, 0.0]) - 0.2).abs() < 1e-9);
        assert!((flat.across([0.0, 1.0]) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn speed_thins_and_near_follows_the_width() {
        let mut stroke = Stroke::styled(
            Look {
                speed: 100.0,
                ..Look::default()
            },
            [0.0; 2],
            None,
            1.0,
            0.0,
        );
        for i in 1..20 {
            stroke.follow([f64::from(i) * 40.0, 0.0], None, 1.0, f64::from(i) * 0.01);
        }
        assert!(stroke.samples[18][2] < 0.75);
        let line = line(Look::default());
        assert!(line.near([50.0, 1.4], 0.0) && !line.near([50.0, 1.6], 0.0));
        assert!(line.covers([50.0, 0.0], 1.0) && !line.covers([50.0, 1.0], 1.0));
    }
}
