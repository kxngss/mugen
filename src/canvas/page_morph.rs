//! Page changes pour one page's ink into the next.
//!
//! Each stroke is paired with its nearest counterpart. Where the pages hold different numbers,
//! strokes split from, or merge into, a neighbour. A pair is split into where it is, which way it
//! faces, how big it is and what shape is left, and each travels on its own, so a turning stroke
//! turns rather than collapsing through its middle.

use rune::{Color, LineCap, Shape};
use std::cell::OnceCell;
use std::f64::consts::{PI, TAU};

/// Seconds from one page to the other.
const DURATION: f64 = 0.75;
/// Share of the time over which strokes set off one after another, and each one's tail after
/// its head.
const STAGGER: f64 = 0.2;
const RIPPLE: f64 = 0.18;
/// How far a stroke swings out of the straight line to its partner.
const SWING: f64 = 0.14;
/// Points along every stroke in flight.
const POINTS: usize = 72;
/// shortcut: past this many pairs to weigh, strokes are matched in reading order; bucket by
/// position if busy pages should still match by distance.
const MATCH_LIMIT: usize = 40_000;

/// A stroke on screen: x, y and ink radius along it.
pub type Thread = Vec<[f64; 3]>;

/// A thread and its colour. `None` is the page's ink.
#[derive(Clone, Debug, PartialEq)]
pub struct Strand {
    pub thread: Thread,
    pub tint: Option<Color>,
}

impl From<Thread> for Strand {
    fn from(thread: Thread) -> Self {
        Self { thread, tint: None }
    }
}

pub struct Morph {
    from: Vec<Strand>,
    /// The flights, planned once the destination is first seen.
    plan: OnceCell<Vec<Flight>>,
    /// Clock at the first step.
    start: Option<f64>,
    /// Progress, 0 to 1.
    t: f64,
}

/// A point of the plane, turned and scaled by multiplying as complex numbers do.
type V = [f64; 2];

fn add(a: V, b: V) -> V {
    [a[0] + b[0], a[1] + b[1]]
}

fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1]]
}

fn mul(a: V, b: V) -> V {
    [a[0] * b[0] - a[1] * b[1], a[0] * b[1] + a[1] * b[0]]
}

fn turn(angle: f64) -> V {
    [angle.cos(), angle.sin()]
}

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

/// A thread taken apart: its middle, its size, and its points as offsets of size one.
struct Pose {
    at: V,
    size: f64,
    shape: Vec<V>,
    radius: Vec<f64>,
}

impl Pose {
    fn new(thread: &[[f64; 3]]) -> Self {
        let points = resample(thread, POINTS);
        let at = middle(&points);
        let offsets: Vec<V> = points.iter().map(|p| sub([p[0], p[1]], at)).collect();
        let spread: f64 = offsets.iter().map(|o| o[0] * o[0] + o[1] * o[1]).sum();
        // A dot has no size to divide by.
        let size = (spread / POINTS as f64).sqrt().max(0.5);
        Self {
            at,
            size,
            shape: offsets.iter().map(|o| [o[0] / size, o[1] / size]).collect(),
            radius: points.iter().map(|p| p[2]).collect(),
        }
    }
}

struct Flight {
    a: Pose,
    b: Pose,
    /// How far `b` is turned from `a`; `b.shape` is stored turned back by it.
    angle: f64,
    delay: f64,
    tints: [Option<Color>; 2],
}

impl Flight {
    /// Finds the turn, direction and, for loops, the starting point that leave the least to
    /// deform.
    fn new(a: &[[f64; 3]], b: &[[f64; 3]], delay: f64) -> Self {
        let (a, mut b) = (Pose::new(a), Pose::new(b));
        let closed = |p: &Pose| {
            let [first, last] = [p.shape[0], p.shape[POINTS - 1]];
            (first[0] - last[0]).hypot(first[1] - last[1]) < 0.35
        };
        let shifts = if closed(&a) && closed(&b) { POINTS } else { 1 };
        let mut best = (f64::MIN, 0, false, 0.0);
        for reversed in [false, true] {
            for shift in (0..shifts).step_by(3) {
                let fit = (0..POINTS).fold([0.0, 0.0], |sum, i| {
                    let j = source(i, shift, reversed);
                    let [x, y] = a.shape[i];
                    add(sum, mul(b.shape[j], [x, -y]))
                });
                let angle = fit[1].atan2(fit[0]);
                // Of two equally good fits, the one that turns less.
                let score = fit[0].hypot(fit[1]) / POINTS as f64 - 0.05 * angle.abs();
                if score > best.0 {
                    best = (score, shift, reversed, angle);
                }
            }
        }
        let (_, shift, reversed, angle) = best;
        let order: Vec<_> = (0..POINTS).map(|i| source(i, shift, reversed)).collect();
        b.shape = order
            .iter()
            .map(|&j| mul(b.shape[j], turn(-angle)))
            .collect();
        b.radius = order.iter().map(|&j| b.radius[j]).collect();
        Self {
            a,
            b,
            angle,
            delay,
            tints: [None; 2],
        }
    }

    /// Point `i`, `t` of the way: x, y and ink radius.
    fn at(&self, i: usize, t: f64) -> [f64; 3] {
        let (a, b) = (&self.a, &self.b);
        let travel = sub(b.at, a.at);
        let swing = SWING * (PI * t.clamp(0.0, 1.0)).sin();
        let middle = [
            lerp(a.at[0], b.at[0], t) - travel[1] * swing,
            lerp(a.at[1], b.at[1], t) + travel[0] * swing,
        ];
        // Size grows by ratio, so doubling takes as long as halving.
        let size = a.size * (b.size / a.size).powf(t);
        let local = [0, 1].map(|k| lerp(a.shape[i][k], b.shape[i][k], t) * size);
        let [x, y] = add(middle, mul(local, turn(self.angle * t)));
        [x, y, lerp(a.radius[i], b.radius[i], t).max(0.0)]
    }
}

/// Which of `b`'s points meets point `i` of `a`.
fn source(i: usize, shift: usize, reversed: bool) -> usize {
    let i = if reversed { POINTS - 1 - i } else { i };
    (i + shift) % POINTS
}

impl Morph {
    pub fn new<T: Into<Strand>>(from: Vec<T>) -> Self {
        Self {
            from: from.into_iter().map(Into::into).collect(),
            plan: OnceCell::new(),
            start: None,
            t: 0.0,
        }
    }

    /// How far along, 0 to 1.
    pub fn progress(&self) -> f32 {
        self.t as f32
    }

    /// Moves to `clock` and returns whether there is still way to go.
    pub fn step(&mut self, clock: f64) -> bool {
        self.t = ((clock - *self.start.get_or_insert(clock)) / (DURATION / crate::interface::motion::rate()))
            .clamp(0.0, 1.0);
        self.t < 1.0
    }

    /// Each stroke in flight as points with their own progress. `to` is read the first time.
    fn frame<T: Into<Strand>>(
        &self,
        to: impl FnOnce() -> Vec<T>,
    ) -> impl Iterator<Item = (&Flight, Thread, Vec<f64>)> {
        let plan = self.plan.get_or_init(|| {
            let to: Vec<Strand> = to().into_iter().map(Into::into).collect();
            plan(&self.from, &to)
        });
        plan.iter().map(|flight| {
            let (thread, progress) = (0..POINTS)
                .map(|i| {
                    let along = i as f64 / (POINTS - 1) as f64;
                    let local = (self.t - flight.delay - RIPPLE * along) / (1.0 - STAGGER - RIPPLE);
                    let local = local.clamp(0.0, 1.0);
                    (flight.at(i, ease(local)), local)
                })
                .unzip();
            (flight, thread, progress)
        })
    }

    /// The ink on screen now.
    pub fn threads<T: Into<Strand>>(&self, to: impl FnOnce() -> Vec<T>) -> Vec<Strand> {
        let late = usize::from(self.t > 0.5);
        self.frame(to)
            .map(|(flight, thread, _)| Strand {
                thread,
                tint: flight.tints[late],
            })
            .collect()
    }

    /// The ink as a shape. Points in flight take a liquid tint, `cool` at the head of a stroke
    /// to `warm` at its tail.
    pub fn shape<T: Into<Strand>>(
        &self,
        to: impl FnOnce() -> Vec<T>,
        ink: Color,
        cool: Color,
        warm: Color,
    ) -> Shape {
        let mut shape = Shape::new();
        for (flight, thread, progress) in self.frame(to) {
            let [from, to] = flight.tints.map(|tint| tint.unwrap_or(ink));
            let ink = from.mix(to, self.t as f32);
            for i in 1..thread.len() {
                let [a, b] = [thread[i - 1], thread[i]].map(|p| p.map(|v| v as f32));
                let width = a[2] + b[2];
                if width <= 0.1 {
                    continue;
                }
                let along = i as f32 / (POINTS - 1) as f32;
                let wash = (progress[i] * PI).sin() as f32 * 0.9;
                let mix = |ink: f32, cool: f32, warm: f32| {
                    ink + (cool + (warm - cool) * along - ink) * wash
                };
                let color = Color {
                    r: mix(ink.r, cool.r, warm.r),
                    g: mix(ink.g, cool.g, warm.g),
                    b: mix(ink.b, cool.b, warm.b),
                    a: ink.a,
                };
                shape = shape.segment([a[0], a[1]], [b[0], b[1]], width, LineCap::Round, color);
            }
        }
        shape
    }
}

/// Smooth at both ends, running a touch past the mark before settling on it.
fn ease(t: f64) -> f64 {
    let smooth = t * t * t * (t * (6.0 * t - 15.0) + 10.0);
    smooth + 0.07 * t * (t * TAU / 2.0).sin().powi(2)
}

/// Who flies where. Closest pairs are matched first; whoever is left over on the fuller page
/// joins the nearest stroke of the other.
fn plan(from: &[Strand], to: &[Strand]) -> Vec<Flight> {
    let speck = |of: &Strand| Strand {
        thread: {
            let [x, y] = middle(&of.thread);
            vec![[x, y, 0.0]]
        },
        tint: of.tint,
    };
    let mut pairs: Vec<(Strand, Strand)> = if from.is_empty() {
        to.iter().map(|b| (speck(b), b.clone())).collect()
    } else if to.is_empty() {
        from.iter().map(|a| (a.clone(), speck(a))).collect()
    } else {
        matched(from, to)
            .into_iter()
            .map(|(i, j)| (from[i].clone(), to[j].clone()))
            .collect()
    };
    pairs.sort_by(|a, b| middle(&a.1.thread)[0].total_cmp(&middle(&b.1.thread)[0]));
    let count = pairs.len() as f64;
    pairs
        .iter()
        .enumerate()
        .map(|(n, (a, b))| Flight {
            tints: [a.tint, b.tint],
            ..Flight::new(&a.thread, &b.thread, STAGGER * n as f64 / count)
        })
        .collect()
}

/// Indices into two pages with ink, using every stroke of both at least once.
fn matched(from: &[Strand], to: &[Strand]) -> Vec<(usize, usize)> {
    let count = from.len().max(to.len());
    if from.len() * to.len() > MATCH_LIMIT {
        return (0..count)
            .map(|n| (n * from.len() / count, n * to.len() / count))
            .collect();
    }
    let measure = |t: &Strand| {
        let t = &t.thread;
        let length: f64 = t
            .windows(2)
            .map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]))
            .sum();
        (middle(t), length)
    };
    let (a, b): (Vec<_>, Vec<_>) = (
        from.iter().map(measure).collect(),
        to.iter().map(measure).collect(),
    );
    let cost = |i: usize, j: usize| {
        let ((p, m), (q, n)) = (a[i], b[j]);
        (p[0] - q[0]).hypot(p[1] - q[1]) + 0.25 * (m - n).abs()
    };
    let mut all: Vec<_> = (0..a.len())
        .flat_map(|i| (0..b.len()).map(move |j| (i, j)))
        .collect();
    all.sort_by(|&(i, j), &(k, l)| cost(i, j).total_cmp(&cost(k, l)));
    let (mut used_a, mut used_b) = (vec![false; a.len()], vec![false; b.len()]);
    let mut out = Vec::with_capacity(count);
    for &(i, j) in &all {
        if !used_a[i] && !used_b[j] {
            (used_a[i], used_b[j]) = (true, true);
            out.push((i, j));
        }
    }
    // Sorted by cost, so the first hit for a leftover is its nearest.
    for &(i, j) in &all {
        if !used_a[i] || !used_b[j] {
            (used_a[i], used_b[j]) = (true, true);
            out.push((i, j));
        }
    }
    out
}

fn middle(thread: &[[f64; 3]]) -> V {
    let n = thread.len().max(1) as f64;
    [0, 1].map(|k| thread.iter().map(|p| p[k]).sum::<f64>() / n)
}

/// `n` points evenly spaced along a thread of at least one point.
fn resample(thread: &[[f64; 3]], n: usize) -> Thread {
    let mut far = 0.0;
    let lengths: Vec<f64> = std::iter::once(0.0)
        .chain(thread.windows(2).map(|w| {
            far += (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
            far
        }))
        .collect();
    let mut i = 0;
    (0..n)
        .map(|j| {
            let goal = far * j as f64 / (n - 1) as f64;
            while i + 2 < thread.len() && lengths[i + 1] < goal {
                i += 1;
            }
            let (a, b) = (thread[i], thread[(i + 1).min(thread.len() - 1)]);
            let span = lengths.get(i + 1).map_or(0.0, |l| l - lengths[i]);
            let t = if span > 0.0 {
                (goal - lengths[i]) / span
            } else {
                0.0
            };
            std::array::from_fn(|k| lerp(a[k], b[k], t))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(a: V, b: V) -> Thread {
        vec![[a[0], a[1], 2.0], [b[0], b[1], 2.0]]
    }

    fn ends(t: &Thread) -> [V; 2] {
        [t[0], t[t.len() - 1]].map(|p| [p[0].round(), p[1].round()])
    }

    fn at(from: Vec<Thread>, to: &[Thread], share: f64) -> Vec<Thread> {
        let mut morph = Morph::new(from);
        morph.step(0.0);
        morph.step(DURATION * share);
        let strands = morph.threads(|| to.to_vec());
        strands.into_iter().map(|s| s.thread).collect()
    }

    #[test]
    fn ink_starts_as_one_page_and_lands_as_the_other() {
        let from = vec![line([0.0, 0.0], [100.0, 0.0])];
        let to = [line([0.0, 300.0], [100.0, 300.0])];
        assert_eq!(ends(&at(from.clone(), &to, 0.0)[0]), ends(&from[0]));
        assert_eq!(ends(&at(from, &to, 1.0)[0]), ends(&to[0]));
    }

    #[test]
    fn a_turning_stroke_keeps_its_length_instead_of_collapsing() {
        let from = vec![line([0.0, 50.0], [100.0, 50.0])];
        let to = [line([50.0, 0.0], [50.0, 100.0])];
        let mid = &at(from, &to, 0.5)[0];
        let [a, b] = [mid[0], mid[mid.len() - 1]];
        let reach = (b[0] - a[0]).hypot(b[1] - a[1]);
        assert!(reach > 85.0, "{reach}");
    }

    #[test]
    fn extra_strokes_split_from_the_nearest_and_merge_back() {
        let one = vec![line([0.0, 0.0], [100.0, 0.0])];
        let two = [
            line([0.0, 10.0], [100.0, 10.0]),
            line([0.0, 200.0], [100.0, 200.0]),
        ];
        for thread in at(one.clone(), &two, 0.0) {
            assert_eq!(ends(&thread), ends(&one[0]), "both set off from the one");
            assert!(thread.iter().all(|p| p[2] > 0.0), "in full ink");
        }
        for thread in at(two.to_vec(), &one, 1.0) {
            assert_eq!(ends(&thread), ends(&one[0]), "both arrive in the one");
        }
    }

    #[test]
    fn a_blank_page_blooms_and_gathers() {
        let ink = [line([0.0, 0.0], [100.0, 0.0])];
        assert!(at(Vec::new(), &ink, 0.0)[0].iter().all(|p| p[2] == 0.0));
        assert!(
            at(ink.to_vec(), &[], 1.0)[0]
                .iter()
                .all(|p| p[2] == 0.0 && (p[0] - 50.0).abs() < 0.01)
        );
        assert!(at(Vec::new(), &[], 0.5).is_empty());
    }
}
