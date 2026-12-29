//! The window turning to liquid. A swell runs over it from where it was clicked; behind the swell
//! the picture swims, then the sheet pulls itself together into drops, which shrink to nothing.
//! All of it is worked out per pixel, in `liquify.wgsl`; here is what it moves by.

use super::shards::LIGHT;

type Point = [f32; 2];

/// Seconds from the click on close until the last drop is gone.
pub const SECONDS: f32 = 0.64;
/// Seconds the swell takes to the far corner. What is left is how long each place takes to go.
const LAG: f32 = 0.20;
/// How far the swell pushes the picture aside, in points.
const SWELL: f32 = 34.0;
/// How far the liquid sways, its outline with it, and how much more the picture swirls in it, in
/// points.
const SWAY: f32 = 24.0;
const SWIRL: f32 = 80.0;
/// How far it sinks, in points.
const SINK: f32 = 46.0;
/// About how many drops the window falls into.
const DROPS: f32 = 26.0;
/// How strongly light and shade model the liquid.
const SHADE: f32 = 0.42;
const _: () = assert!(LAG > 0.0 && LAG < SECONDS && DROPS >= 1.0 && DROPS * 2.0 <= MOST as f32);

/// How far below nothing a drop shrinks, in points.
const GONE: f32 = 3.0;
/// How many drops there is room for.
const MOST: usize = 64;
/// How many numbers the shader reads before the drops, and how many the drops are.
pub const LOOK: usize = 12;
pub const ROOM: usize = MOST * 4;

pub struct Liquify {
    size: Point,
    /// Where it was clicked, in points from the window's middle.
    from: Point,
    /// How far that is from the farthest corner.
    reach: f32,
    /// Drops in a row, and rows of them.
    grid: [usize; 2],
}

impl Liquify {
    /// For a window of this size clicked at `from`, in points from its middle.
    pub fn new(from: Point, size: Point) -> Self {
        // The pointer can be anywhere when a key closes the window, but the swell starts on it.
        let from = [0, 1].map(|i| from[i].clamp(-size[i] / 2.0, size[i] / 2.0));
        let far = |i: usize| from[i].abs() + size[i] / 2.0;
        let apart = (size[0] * size[1] / DROPS).sqrt();
        Self {
            size,
            from,
            reach: far(0).hypot(far(1)),
            // A window as thin as a line has fewer of them.
            grid: size.map(|v| ((v / apart).round() as usize).clamp(1, MOST / 2)),
        }
    }

    /// The middle and the radius of each drop after `t` seconds, row by row. At first they are so
    /// large that they are one sheet.
    pub fn drops(&self, t: f32) -> [f32; ROOM] {
        let [columns, rows] = self.grid;
        let cell = [self.size[0] / columns as f32, self.size[1] / rows as f32];
        let whole = 1.25 * (cell[0] * cell[1]).sqrt();
        let mut drops = [0.0; ROOM];
        for (i, drop) in drops.chunks_exact_mut(4).take(columns * rows).enumerate() {
            let at = [i % columns, i / columns];
            // Every other row and column is set off, so that they do not show.
            let off = [1 - 2 * (at[1] as i32 % 2), 2 * (at[0] as i32 % 2) - 1];
            let middle = [0, 1].map(|k| {
                let place = at[k] as f32 + 0.5 + 0.17 * off[k] as f32 + 0.40 * (chance(i, k) - 0.5);
                place * cell[k] - self.size[k] / 2.0
            });
            let away = (middle[0] - self.from[0]).hypot(middle[1] - self.from[1]);
            let life = (SECONDS - LAG) * (0.80 + 0.20 * chance(i, 2));
            let age = ((t - LAG * away / self.reach) / life).clamp(0.0, 1.0);
            // Past nothing at the end: a drop without any size would still tint a pixel.
            let radius = whole * (1.0 - age.powf(1.25)).powf(0.85) - GONE * age;
            drop.copy_from_slice(&[middle[0], middle[1], radius, 0.0]);
        }
        drops
    }

    /// The liquid `t` seconds after the window was told to close, with the window's middle at `at`
    /// on a layer with `scale` pixels in a point.
    pub fn look(&self, t: f32, at: Point, scale: f32, shadow: bool) -> [f32; LOOK] {
        [
            at[0],
            at[1],
            self.size[0] / 2.0,
            self.size[1] / 2.0,
            self.from[0],
            self.from[1],
            self.grid[0] as f32,
            self.grid[1] as f32,
            self.reach,
            t,
            scale,
            f32::from(u8::from(shadow)),
        ]
    }
}

/// A number from 0 to 1 that is always the same for the same drop.
fn chance(drop: usize, which: usize) -> f32 {
    ((drop * 3 + which) as f32 * 0.618_034 + 0.37 * drop as f32).fract()
}

pub fn shader() -> String {
    let [x, y, z] = LIGHT;
    format!(
        "const MOST: u32 = {MOST}u;\nconst SECONDS: f32 = {SECONDS:?};\nconst LAG: f32 = {LAG:?};\nconst SWELL: f32 = {SWELL:?};\n\
         const SWAY: f32 = {SWAY:?};\nconst SWIRL: f32 = {SWIRL:?};\nconst SINK: f32 = {SINK:?};\n\
         const SHADE: f32 = {SHADE:?};\nconst LIGHT: vec3<f32> = vec3<f32>({x:?}, {y:?}, {z:?});\n{}",
        include_str!("liquify.wgsl")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn any_window_falls_into_drops_and_the_swell_reaches_all_of_it() {
        for size in [
            [1200.0, 800.0],
            [3840.0, 2160.0],
            [2000.0, 40.0],
            [1.0, 1.0],
        ] {
            for from in [[0.0, 0.0], [577.0, -382.0], [-9000.0, 10.0]] {
                let liquid = Liquify::new(from, size);
                let [columns, rows] = liquid.grid;
                assert!(columns * rows >= 1 && columns * rows <= MOST);
                let radii = |t| liquid.drops(t).into_iter().skip(2).step_by(4);
                assert_eq!(radii(0.0).filter(|r| *r > 0.0).count(), columns * rows);
                assert!(
                    radii(SECONDS).take(columns * rows).all(|r| r < -1.0),
                    "something is left"
                );
                let far = [0, 1].map(|i: usize| liquid.from[i].abs() + size[i] / 2.0);
                assert!(f32::hypot(far[0], far[1]) <= liquid.reach + 0.01);
                assert!(far[0] <= size[0] && far[1] <= size[1], "it starts on it");
                let look = liquid.look(0.1, [960.0, 540.0], 1.0, true);
                assert!(look.iter().all(|v| v.is_finite()));
            }
        }
    }
}
