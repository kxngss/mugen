//! The window as a silk cloth, pulled away through the place that was clicked. What has not gone
//! through yet gathers around that place in soft folds, narrows into a stream and trails behind in
//! a curve. All of it is worked out per pixel, in `silk.wgsl`; here is what it moves by.

use super::shards::LIGHT;

type Point = [f32; 2];

/// Seconds from the click on close until the last corner has gone through.
pub const SECONDS: f32 = 0.56;
/// How the pull gathers speed: 1 is even, more starts softer and ends faster.
const PULL: f32 = 2.0;
/// Seconds the far corner takes to feel the pull.
const LAG: f32 = 0.09;
/// How narrow the stream gets, from 0, as wide as the window, to just below 1, a thread.
const NARROW: f32 = 0.80;
/// How far the trailing end swings down, in radians.
const SWAY: f32 = 0.42;
/// Folds all the way round the place it goes through, and how steep they get.
const FOLDS: u32 = 17;
const STEEP: f32 = 1.5;
/// How strongly light and shade model the folds.
const SHADE: f32 = 0.46;
/// Seconds of movement that blur into one frame.
const SHUTTER: f32 = 0.012;
const _: () = assert!(PULL >= 1.0 && PULL * LAG < SECONDS && NARROW < 0.95);

/// How many numbers the shader reads.
pub const LOOK: usize = 12;

pub struct Silk {
    size: Point,
    /// Where it goes through, in points from the window's middle.
    from: Point,
    /// How far that is from the farthest corner.
    reach: f32,
}

impl Silk {
    /// For a window of this size clicked at `from`, in points from its middle.
    pub fn new(from: Point, size: Point) -> Self {
        // The pointer can be anywhere when a key closes the window, but the cloth has to be there.
        let from = [0, 1].map(|i| from[i].clamp(-size[i] / 2.0, size[i] / 2.0));
        let far = |i: usize| from[i].abs() + size[i] / 2.0;
        Self {
            size,
            from,
            reach: far(0).hypot(far(1)),
        }
    }

    /// The cloth `t` seconds after the window was told to close, with the window's middle at `at`
    /// on a layer with `scale` pixels in a point.
    pub fn look(&self, t: f32, at: Point, scale: f32, shadow: bool) -> [f32; LOOK] {
        let [x, y] = self.from;
        let [w, h] = self.size.map(|v| v / 2.0);
        // Pulled through its middle it comes in from all sides, through a corner as one stream.
        let aside = (x / w).hypot(y / h).min(1.0);
        let axis = if aside > 0.0 { (-y).atan2(-x) } else { 0.0 };
        [
            at[0],
            at[1],
            w,
            h,
            x,
            y,
            axis,
            // Down is to the other side for a cloth that trails to the left.
            aside * if x > 0.0 { -1.0 } else { 1.0 },
            self.reach,
            t,
            scale,
            f32::from(u8::from(shadow)),
        ]
    }
}

pub fn shader() -> String {
    let [x, y, z] = LIGHT;
    format!(
        "const SECONDS: f32 = {SECONDS:?};\nconst PULL: f32 = {PULL:?};\nconst LAG: f32 = {LAG:?};\n\
         const NARROW: f32 = {NARROW:?};\nconst SWAY: f32 = {SWAY:?};\nconst FOLDS: f32 = {FOLDS}.0;\n\
         const STEEP: f32 = {STEEP:?};\nconst SHADE: f32 = {SHADE:?};\nconst SHUTTER: f32 = {SHUTTER:?};\n\
         const LIGHT: vec3<f32> = vec3<f32>({x:?}, {y:?}, {z:?});\n{}",
        include_str!("silk.wgsl")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_all_goes_through_wherever_it_was_clicked() {
        let size = [1200.0, 800.0];
        for from in [[577.0, -382.0], [-577.0, 382.0], [0.0, 0.0], [5000.0, 10.0]] {
            let silk = Silk::new(from, size);
            for corner in [
                [-600.0, -400.0],
                [600.0, -400.0],
                [-600.0, 400.0],
                [600.0, 400.0],
            ] {
                let [x, y] = [0, 1].map(|i: usize| corner[i] - silk.from[i]);
                assert!(f32::hypot(x, y) <= silk.reach + 0.01);
            }
            let look = silk.look(0.1, [960.0, 540.0], 1.0, true);
            assert!(look.iter().all(|v| v.is_finite()));
            assert!(look[7].abs() <= 1.0);
        }
    }
}
