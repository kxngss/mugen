//! The window folding up like a hand fan. It creases into pleats around the corner nearest to the
//! click; the free side swings round to the top or bottom edge, gathering the pleats on its way,
//! and the slim shard that is left slips into the corner. Every pleat is a stiff piece of the
//! picture: it turns in space but never stretches.

use super::shards::{EYE, LIGHT, Vertex};
use super::smooth;
use std::f32::consts::FRAC_PI_2;

type Point = [f32; 2];

/// Seconds from the click on close until nothing is left. The three below are shares of it.
pub const SECONDS: f32 = 0.50;
/// How long each crease takes to close, and how much later than the free side the last one starts.
/// Together at most 1, or the fan is still open when it is gone.
const SWING: f32 = 0.84;
const LAG: f32 = 0.12;
/// When the fan starts to slip into its corner, closing on the way.
const PULL: f32 = 0.26;
/// More pleats are slimmer and stand out less from the screen. Even, so that both sides of the fan
/// lie in front.
const PLEATS: usize = 6;
const _: () = assert!(PLEATS % 2 == 0 && SWING + LAG <= 1.0);
/// How much of its width the closed fan keeps, so that it ends as a shard and not as a hair.
const THIN: f32 = 0.05;
/// How much of the light a pleat turned away from it loses, and how much darker it is along the
/// crease that points away from the eye. Both are soft, as on paper.
const SHADE: f32 = 0.55;
const CREASE: f32 = 0.22;
/// Below about this many points across, the fan's shadow fades with it.
const SLIGHT: f32 = 60.0;

/// The corner the fan hangs on, and one point where each crease meets the window's edge, with the
/// window's far corner among them.
pub const OUTLINE: usize = PLEATS + 3;

pub struct Paper {
    size: Point,
    /// Which corner it folds into, as signs from the window's middle.
    corner: Point,
    /// Along the edge from the side that stays to the free one: the pleat that starts there, and
    /// the place, from the corner inwards.
    rim: Vec<(usize, Point)>,
}

/// The fan at one moment.
struct Pose {
    /// Where each crease points, from the corner inwards and towards the eye.
    creases: [[f32; 3]; PLEATS + 1],
    /// How far it leans back, so that no crease comes out of the screen and makes it look larger.
    lean: f32,
    /// How far round it still reaches, in radians, and its size.
    reach: f32,
    scale: f32,
}

fn angle(crease: usize) -> f32 {
    FRAC_PI_2 * crease as f32 / PLEATS as f32
}

/// Off at once and soon at its fastest, then settling.
fn swing(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (6.0 - 8.0 * t + 3.0 * t * t)
}

impl Paper {
    /// For a window of this size clicked at `from`, in points from its middle.
    pub fn new(from: Point, size: Point) -> Self {
        let [w, h] = size;
        let far = h.atan2(w);
        let mut rim = Vec::with_capacity(PLEATS + 2);
        for k in 0..=PLEATS {
            let (sin, cos) = angle(k).sin_cos();
            let long = (w / cos.max(1e-6)).min(h / sin.max(1e-6));
            rim.push((k.min(PLEATS - 1), [cos * long, sin * long]));
            if k < PLEATS && (angle(k)..angle(k + 1)).contains(&far) {
                rim.push((k, size));
            }
        }
        Self {
            size,
            corner: from.map(|v| if v < 0.0 { -1.0 } else { 1.0 }),
            rim,
        }
    }

    fn pose(t: f32) -> Pose {
        let t = t / SECONDS;
        let pleat = angle(1);
        // Creases rise and sink in turn, by half a pleat when it is shut.
        let tilts: [f32; PLEATS + 1] = std::array::from_fn(|k| {
            let late = LAG * (PLEATS - k) as f32 / PLEATS as f32;
            let open = 1.0 - (1.0 - THIN) * swing((t - late) / SWING);
            let up = if k % 2 == 0 { 0.5 } else { -0.5 };
            up * pleat * (1.0 - open * open).max(0.0).sqrt()
        });
        let mut round = 0.0;
        let creases = std::array::from_fn(|k| {
            let (sin, cos) = tilts[k].sin_cos();
            if k > 0 {
                // As far from the last crease as a stiff pleat between the two allows.
                let (before, beside) = tilts[k - 1].sin_cos();
                round += ((pleat.cos() - sin * before) / (cos * beside))
                    .clamp(-1.0, 1.0)
                    .acos();
            }
            [cos * round.cos(), cos * round.sin(), sin]
        });
        Pose {
            creases,
            lean: tilts[PLEATS].sin(),
            reach: round,
            scale: 1.0 - smooth(PULL, 1.0, t),
        }
    }

    /// Where a place on a pleat is now, in points from the corner on the screen, and how far behind
    /// the middle of the pleats.
    fn folded(&self, pose: &Pose, pleat: usize, [x, y]: Point) -> [f32; 4] {
        let ((s0, c0), (s1, c1)) = (angle(pleat).sin_cos(), angle(pleat + 1).sin_cos());
        let whole = angle(1).sin();
        let (a, b) = ((x * s1 - y * c1) / whole, (y * c0 - x * s0) / whole);
        let [first, last] = [pose.creases[pleat], pose.creases[pleat + 1]];
        let on = |i: usize| (first[i] * a + last[i] * b) * pose.scale;
        let lean = pose.lean * (a + b) * pose.scale;
        [
            -self.corner[0] * on(0),
            -self.corner[1] * on(1),
            on(2) - lean,
            -on(2),
        ]
    }

    /// The corner on the layer, with the window's middle at `at`.
    fn hinge(&self, at: Point) -> Point {
        [0, 1].map(|i| at[i] + self.corner[i] * self.size[i] / 2.0)
    }

    /// The light on a pleat against that on the flat window. Paper does not get brighter than it is.
    fn light(&self, pose: &Pose, pleat: usize) -> f32 {
        let [a, b] = [pleat, pleat + 1].map(|k| {
            let [x, y, z] = pose.creases[k];
            [-self.corner[0] * x, -self.corner[1] * y, z]
        });
        let normal = [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ];
        let long = normal.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-9) * normal[2].signum();
        let lit: f32 = (0..3).map(|i| normal[i] / long * LIGHT[i]).sum();
        1.0 - SHADE * (1.0 - (lit / LIGHT[2]).clamp(0.0, 1.0))
    }

    /// Every pleat's triangles `t` seconds after the window was told to close, on a layer of
    /// `layer` points with the window's middle at `at`.
    pub fn at(&self, t: f32, at: Point, layer: Point) -> Vec<Vertex> {
        let pose = Self::pose(t);
        let hinge = self.hinge(at);
        let deepest = (angle(1) / 2.0).sin() * pose.scale;
        self.rim
            .windows(2)
            .flat_map(|side| {
                let pleat = side[0].0;
                let light = self.light(&pose, pleat);
                [[0.0; 2], side[0].1, side[1].1].map(|flat| {
                    let [x, y, z, behind] = self.folded(&pose, pleat, flat);
                    let depth = flat[0].hypot(flat[1]) * deepest;
                    let hollow = if depth > 0.0 {
                        (behind / depth).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let w = 1.0 - z / EYE;
                    let on = |i: usize| 0.5 + self.corner[i] * (0.5 - flat[i] / self.size[i]);
                    [
                        (2.0 * hinge[0] / layer[0] - 1.0) * w + 2.0 * x / layer[0],
                        (1.0 - 2.0 * hinge[1] / layer[1]) * w - 2.0 * y / layer[1],
                        (0.5 - z / 4000.0) * w,
                        w,
                        on(0),
                        on(1),
                        light * (1.0 - CREASE * hollow),
                        0.0,
                        0.0,
                        0.0,
                    ]
                })
            })
            .collect()
    }

    /// The fan's outline on the layer, in points, and how strong a shadow it casts.
    pub fn outline(&self, t: f32, at: Point) -> ([Point; OUTLINE], f32) {
        let pose = Self::pose(t);
        let hinge = self.hinge(at);
        let mut outline = [hinge; OUTLINE];
        for (to, &(pleat, flat)) in outline[1..].iter_mut().zip(&self.rim) {
            let [x, y, z, _] = self.folded(&pose, pleat, flat);
            *to = [
                hinge[0] + x / (1.0 - z / EYE),
                hinge[1] + y / (1.0 - z / EYE),
            ];
        }
        let across = self.size[0].hypot(self.size[1]) * pose.scale * pose.reach;
        (outline, 1.0 - (-across / SLIGHT).exp())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOW: Point = [1200.0, 800.0];
    const AT: Point = [960.0, 540.0];
    const LAYER: Point = [1920.0, 1080.0];
    /// Clicked on the close button.
    const CLICK: Point = [577.0, -382.0];

    fn seen(paper: &Paper, t: f32) -> Vec<Point> {
        let all = paper.at(t, AT, LAYER);
        assert!(all.iter().flatten().all(|v| v.is_finite()));
        assert!(all.iter().all(|v| v[3] > 0.2), "nothing reaches the eye");
        all.iter()
            .map(|v| {
                [
                    (v[0] / v[3] + 1.0) / 2.0 * LAYER[0],
                    (1.0 - v[1] / v[3]) / 2.0 * LAYER[1],
                ]
            })
            .collect()
    }

    fn area(corners: &[Point]) -> f32 {
        corners
            .chunks(3)
            .map(|c| {
                let side = |i: usize| [c[i][0] - c[0][0], c[i][1] - c[0][1]];
                let (a, b) = (side(1), side(2));
                (a[0] * b[1] - a[1] * b[0]).abs() / 2.0
            })
            .sum()
    }

    #[test]
    fn it_leaves_from_the_window_exactly_and_ends_as_nothing_in_the_corner() {
        for from in [CLICK, [-577.0, -382.0], [300.0, 390.0], [-10.0, 20.0]] {
            for size in [WINDOW, [700.0, 700.0], [500.0, 900.0]] {
                let paper = Paper::new(from, size);
                assert_eq!(paper.rim.len() + 1, OUTLINE);
                let flat = seen(&paper, 0.0);
                assert!((area(&flat) - size[0] * size[1]).abs() < 40.0);
                for (v, p) in paper.at(0.0, AT, LAYER).iter().zip(&flat) {
                    assert_eq!(v[6..9], [1.0, 0.0, 0.0], "the interface, untouched");
                    for i in 0..2 {
                        let lies = (p[i] - AT[i]) / size[i] + 0.5;
                        assert!(
                            (lies - v[4 + i]).abs() < 1e-4,
                            "each point where it belongs"
                        );
                    }
                }
                let hinge = paper.hinge(AT);
                for p in seen(&paper, SECONDS) {
                    assert!((p[0] - hinge[0]).hypot(p[1] - hinge[1]) < 0.01);
                }
                assert_eq!(paper.outline(SECONDS, AT).1, 0.0, "nor a shadow");
            }
        }
    }

    #[test]
    fn pleats_are_stiff() {
        let paper = Paper::new(CLICK, WINDOW);
        for step in 0..=50 {
            let pose = Paper::pose(SECONDS * step as f32 / 50.0);
            for pleat in 0..PLEATS {
                let [a, b] = [pose.creases[pleat], pose.creases[pleat + 1]];
                let between = (0..3).map(|i| a[i] * b[i]).sum::<f32>();
                assert!((between - angle(1).cos()).abs() < 1e-4);
            }
            assert!(pose.reach <= FRAC_PI_2 + 1e-3);
        }
        assert!(
            paper.light(&Paper::pose(SECONDS * 0.4), 0)
                != paper.light(&Paper::pose(SECONDS * 0.4), 1)
        );
    }

    #[test]
    fn it_only_ever_gets_smaller_without_a_jump_and_answers_at_once() {
        let paper = Paper::new(CLICK, WINDOW);
        let frame = 1.0 / 240.0;
        let mut last = seen(&paper, 0.0);
        let whole = area(&last);
        for step in 1..=(SECONDS / frame) as usize + 1 {
            let now = seen(&paper, (step as f32 * frame).min(SECONDS));
            assert!(area(&now) <= area(&last) + 1.0, "at frame {step}");
            for (a, b) in last.iter().zip(&now) {
                assert!((a[0] - b[0]).hypot(a[1] - b[1]) < 60.0, "at frame {step}");
            }
            last = now;
        }
        let free = |t: f32| seen(&paper, t).last().copied().unwrap();
        let moved = free(2.0 / 60.0)[0] - free(0.0)[0];
        assert!(moved < -4.0, "two frames in: {moved}");
        assert!(area(&seen(&paper, SECONDS * 0.9)) < whole * 0.02);
    }
}
