//! The window breaking into shards. It breaks where it was clicked, and its shards drift apart and
//! shrink to nothing.

use super::smooth;
use std::f32::consts::TAU;

type Point = [f32; 2];

const ALONG: usize = 24;
const ACROSS: usize = 21;
const COLUMNS: usize = 28;
const ROWS: usize = 18;
pub const COUNT: usize = ALONG * ACROSS * 2;
const _: () = assert!(ALONG * ACROSS == COLUMNS * ROWS);

/// The charge that throws the shards: a slanted block, as its top and left corners from its middle.
/// Each shard flies off from its own piece of it, so these decide which way they all go.
const CHARGE: [Point; 2] = [[54.058_594, -128.789_06], [-71.093_75, -22.394_531]];
/// Seconds from the click on close until the last shard is gone.
pub const SHUT: f32 = 0.50;
/// The break takes this long to cross the window, and each shard may lag this much behind it.
const SPREAD: f32 = 0.14;
const LOOSE: f32 = 0.04;
const DRIFT: f32 = SHUT - SPREAD - LOOSE;
/// How far the blow that breaks the window kicks a shard, in points.
const KICK: f32 = 90.0;
/// The eye's distance from the screen, in points.
pub const EYE: f32 = 1500.0;
/// Where the light comes from, and halfway between it and the eye.
pub const LIGHT: [f32; 3] = [-0.447, -0.646, 0.619];
const HALFWAY: [f32; 3] = [-0.248, -0.359, 0.900];

/// Clip position, place on the interface, light (shade, glint, bevel), tint.
pub type Vertex = [f32; 10];

struct Shard {
    /// The middle of its piece of the window, and the corners around that.
    window: Point,
    corners: [Point; 3],
    /// Where the blast throws it.
    thrown: [f32; 3],
    axis: Point,
    turns: f32,
    tint: f32,
}

/// A shard at one moment.
struct Pose {
    at: [f32; 3],
    /// Its size against the hole it left.
    gap: f32,
    angle: f32,
    /// How much of the light plays on it, and how brightly its edges shine.
    stir: f32,
    bevel: f32,
}

pub struct Shards {
    size: Point,
    all: Vec<Shard>,
}

/// The same shards every time.
struct Dice(u32);

impl Dice {
    /// From 0 to 1.
    fn roll(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x9e37_79b9);
        let mut v = self.0;
        v = (v ^ (v >> 16)).wrapping_mul(0x85eb_ca6b);
        v = (v ^ (v >> 13)).wrapping_mul(0xc2b2_ae35);
        (v ^ (v >> 16)) as f32 / u32::MAX as f32
    }

    /// Passes over throws that decide nothing any more, so the others stay what they were.
    fn skip(&mut self, throws: usize) {
        for _ in 0..throws {
            self.roll();
        }
    }

    fn within(&mut self, reach: f32) -> f32 {
        (self.roll() * 2.0 - 1.0) * reach
    }
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn between(a: Point, b: Point, t: f32) -> Point {
    [mix(a[0], b[0], t), mix(a[1], b[1], t)]
}

/// Twice the signed area.
fn turn([a, b, c]: [Point; 3]) -> f32 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

fn middle(points: &[Point]) -> Point {
    let n = points.len() as f32;
    [0, 1].map(|i| points.iter().map(|p| p[i]).sum::<f32>() / n)
}

/// Cuts a quad, corners in order around it, along one of its diagonals.
fn halves([a, b, c, d]: [Point; 4], other: bool) -> [[Point; 3]; 2] {
    let halves = if other {
        [[a, b, d], [b, c, d]]
    } else {
        [[a, b, c], [a, c, d]]
    };
    halves.map(|[a, b, c]| {
        if turn([a, b, c]) < 0.0 {
            [a, c, b]
        } else {
            [a, b, c]
        }
    })
}

/// The charge's quads, in points around its middle.
fn cut_charge(dice: &mut Dice) -> Vec<[Point; 4]> {
    let [top, left] = CHARGE;
    let [bottom, right] = CHARGE.map(|p| p.map(|v| -v));
    let grid: Vec<Vec<Point>> = (0..=ALONG)
        .map(|i| {
            (0..=ACROSS)
                .map(|j| {
                    // Corners slide along the outline but never off it.
                    let mut slide = |at: usize, last: usize| {
                        let off = dice.within(0.24);
                        let off = if at == 0 || at == last { 0.0 } else { off };
                        (at as f32 + off) / last as f32
                    };
                    let (u, v) = (slide(i, ALONG), slide(j, ACROSS));
                    between(between(top, left, u), between(right, bottom, u), v)
                })
                .collect()
        })
        .collect();
    (0..ALONG)
        .flat_map(|i| (0..ACROSS).map(move |j| (i, j)))
        .map(|(i, j)| {
            [
                grid[i][j],
                grid[i + 1][j],
                grid[i + 1][j + 1],
                grid[i][j + 1],
            ]
        })
        .collect()
}

/// The window's quads by column, in points around its middle.
fn cut_window(size: Point, dice: &mut Dice) -> Vec<[Point; 4]> {
    let grid: Vec<Vec<Point>> = (0..=COLUMNS)
        .map(|i| {
            (0..=ROWS)
                .map(|j| {
                    // Corners slide along the window's edges but never off them.
                    let mut slide = |at: usize, last: usize| {
                        let off = dice.within(0.24);
                        let off = if at == 0 || at == last { 0.0 } else { off };
                        (at as f32 + off) / last as f32 - 0.5
                    };
                    [slide(i, COLUMNS) * size[0], slide(j, ROWS) * size[1]]
                })
                .collect()
        })
        .collect();
    (0..COLUMNS)
        .flat_map(|i| (0..ROWS).map(move |j| (i, j)))
        .map(|(i, j)| {
            [
                grid[i][j],
                grid[i + 1][j],
                grid[i + 1][j + 1],
                grid[i][j + 1],
            ]
        })
        .collect()
}

impl Shards {
    /// For a window of this size.
    pub fn new(size: Point) -> Self {
        let mut dice = Dice(7);
        let mut pieces = cut_charge(&mut dice);
        // Left goes to the left and top to the top, so the shards fly apart instead of crossing.
        pieces.sort_by(|a, b| middle(a)[0].total_cmp(&middle(b)[0]));
        for column in pieces.chunks_mut(ROWS) {
            column.sort_by(|a, b| middle(a)[1].total_cmp(&middle(b)[1]));
        }
        let all = pieces
            .into_iter()
            .zip(cut_window(size, &mut dice))
            .flat_map(|(piece, pane)| {
                let from = halves(piece, dice.roll() < 0.5);
                let to = halves(pane, dice.roll() < 0.5);
                [0, 1].map(|half| Shard::new(middle(&from[half]), to[half], &mut dice))
            })
            .collect();
        Self { size, all }
    }

    /// Every shard's corners `t` seconds after the window was told to close, on a layer of `layer`
    /// points with the window's middle at `at`. It breaks at `from` first, in points from its middle.
    pub fn closing(&self, t: f32, from: Point, at: Point, layer: Point) -> Vec<Vertex> {
        let [w, h] = self.size;
        let reach = (from[0].abs() + w / 2.0).hypot(from[1].abs() + h / 2.0);
        self.all
            .iter()
            .flat_map(|shard| shard.corners(&shard.closing(t, from, reach), self.size, at, layer))
            .collect()
    }
}

impl Shard {
    /// Thrown from this place of the charge, with these corners on the window.
    fn new(from: Point, to: [Point; 3], dice: &mut Dice) -> Self {
        let window = middle(&to);
        let out = from[1].atan2(from[0]) + dice.within(1.1);
        // Fills the whole cloud, its middle too, with a few that go far.
        let force = 520.0 * dice.roll().powf(0.8) - 60.0;
        let spin = dice.roll() * TAU;
        dice.skip(1);
        let thrown = [
            out.cos() * force * 1.35,
            out.sin() * force,
            -120.0 + 720.0 * dice.roll().powf(1.4),
        ];
        dice.skip(1);
        let turns = if dice.roll() < 0.6 { 1.0 } else { 2.0 };
        dice.skip(2);
        Self {
            window,
            corners: to.map(|[x, y]| [x - window[0], y - window[1]]),
            thrown,
            axis: [spin.cos(), spin.sin()],
            turns,
            tint: dice.roll(),
        }
    }

    /// Out of the window, which breaks at `from`, into nothing. `reach` is how far from there the
    /// window goes.
    fn closing(&self, t: f32, from: Point, reach: f32) -> Pose {
        let away = [0, 1].map(|i| self.window[i] - from[i]);
        let distance = away[0].hypot(away[1]).max(1.0);
        let far = distance / reach;
        let gone = ((t - SPREAD * far - LOOSE * self.tint) / DRIFT).clamp(0.0, 1.0);
        // Out at once, then slower and slower.
        let out = 1.0 - (1.0 - gone).powi(3);
        let kick = KICK * (1.25 - far);
        let on =
            |i: usize| self.window[i] + (away[i] / distance * kick + self.thrown[i] * 0.16) * out;
        let stir = smooth(0.0, 0.15, gone);
        Pose {
            at: [on(0), on(1), self.thrown[2].abs() * 0.2 * out],
            gap: (1.0 - 0.05 * stir) * (1.0 - smooth(0.10, 1.0, gone)),
            angle: 0.9 * self.turns * out,
            // Only a hint of light: the pieces stay the interface.
            stir: 0.5 * stir,
            bevel: 0.12 * stir,
        }
    }

    fn corners(&self, pose: &Pose, size: Point, at: Point, layer: Point) -> [Vertex; 3] {
        let [x, y, z] = pose.at;
        let (sin, cos) = pose.angle.sin_cos();
        let [ax, ay] = self.axis;

        // The side that faces the eye.
        let side = if cos < 0.0 { -1.0 } else { 1.0 };
        let normal = [ay * sin * side, -ax * sin * side, cos * side];
        let toward = |v: [f32; 3]| (0..3).map(|i| normal[i] * v[i]).sum::<f32>().max(0.0);
        let shade = (0.06 + 1.12 * toward(LIGHT).powf(1.3)).min(1.0);
        let shade = mix(1.0, shade, pose.stir);
        let glint = toward(HALFWAY).powi(26) * pose.stir * 0.85;

        [0, 1, 2].map(|i| {
            let [px, py] = self.corners[i].map(|v| v * pose.gap);
            // Around the axis, which lies in the plane of the screen.
            let along = px * ax + py * ay;
            let off = -px * ay + py * ax;
            let sx = x + along * ax - off * cos * ay;
            let sy = y + along * ay + off * cos * ax;
            let sz = z + off * sin;
            let w = 1.0 - sz / EYE;
            [
                (2.0 * at[0] / layer[0] - 1.0) * w + 2.0 * sx / layer[0],
                (1.0 - 2.0 * at[1] / layer[1]) * w - 2.0 * sy / layer[1],
                (0.5 - sz / 4000.0) * w,
                w,
                (self.window[0] + self.corners[i][0]) / size[0] + 0.5,
                (self.window[1] + self.corners[i][1]) / size[1] + 0.5,
                shade,
                glint,
                pose.bevel,
                self.tint,
            ]
        })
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

    fn seen_closing(t: f32) -> Vec<[Point; 3]> {
        on_screen(&Shards::new(WINDOW).closing(t, CLICK, AT, LAYER))
    }

    /// Corners in points around the window's middle, as seen.
    fn on_screen(all: &[Vertex]) -> Vec<[Point; 3]> {
        assert!(all.iter().flatten().all(|v| v.is_finite()));
        assert!(all.iter().all(|v| v[3] > 0.2), "nothing reaches the eye");
        let on = |v: &Vertex| {
            [
                (v[0] / v[3] + 1.0) / 2.0 * LAYER[0] - AT[0],
                (1.0 - v[1] / v[3]) / 2.0 * LAYER[1] - AT[1],
            ]
        };
        let corners: Vec<Point> = all.iter().map(on).collect();
        corners.chunks(3).map(|c| [c[0], c[1], c[2]]).collect()
    }

    fn area(shards: &[[Point; 3]]) -> f32 {
        shards.iter().map(|&s| turn(s) / 2.0).sum()
    }

    #[test]
    fn closing_leaves_from_the_window_and_ends_as_nothing() {
        let whole = seen_closing(0.0);
        assert_eq!(whole.len(), COUNT);
        assert!(whole.iter().all(|&s| turn(s) > 1.0), "none overlaps");
        assert!((area(&whole) - WINDOW[0] * WINDOW[1]).abs() < 40.0);
        for v in Shards::new(WINDOW).closing(0.0, CLICK, AT, LAYER) {
            assert_eq!(v[6..9], [1.0, 0.0, 0.0], "the interface, untouched");
            // Each point shows the place of the interface it lies on.
            let x = (v[0] + 1.0) / 2.0 * LAYER[0] - AT[0];
            assert!((x / WINDOW[0] + 0.5 - v[4]).abs() < 1e-4);
        }
        assert!(area(&seen_closing(SHUT)).abs() < 0.01, "nothing is left");
    }

    #[test]
    fn the_window_cracks_where_it_was_clicked_first() {
        let (whole, cracked) = (seen_closing(0.0), seen_closing(0.09));
        let moved = |at: Point| {
            let i = (0..whole.len())
                .min_by(|&a, &b| {
                    let far = |i: usize| {
                        let m = middle(&whole[i]);
                        (m[0] - at[0]).hypot(m[1] - at[1])
                    };
                    far(a).total_cmp(&far(b))
                })
                .unwrap();
            area(&[whole[i]]) - area(&[cracked[i]])
        };
        assert!(moved(CLICK) > 1.0);
        assert!(moved([-590.0, 390.0]).abs() < 0.1);
    }

    #[test]
    fn it_never_jumps() {
        let shards = Shards::new(WINDOW);
        let frame = 1.0 / 240.0;
        let mut last = shards.closing(0.0, CLICK, AT, LAYER);
        for step in 1..=(SHUT / frame) as usize + 1 {
            let now = shards.closing(step as f32 * frame, CLICK, AT, LAYER);
            for (a, b) in last.iter().zip(&now) {
                assert!((a[0] / a[3] - b[0] / b[3]).abs() < 0.06, "at frame {step}");
            }
            last = now;
        }
    }
}
