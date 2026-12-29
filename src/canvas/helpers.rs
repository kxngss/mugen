//! Small aids for looking and drawing: locking the zoom, going back to the view before, saved
//! views, the ruler and keeping the window on top.

use super::Canvas;
use super::camera::Camera;
use crate::app::features::Part;
use crate::interface::surfaces::{self, words};
use rune::{Drag, El, Phase, Shape, Tx, WheelEvent, col, el, row};

/// Half the width of the ruler, in points.
const HALF: f32 = 22.0;
/// How far from its middle line a stroke may start and still run along it.
const REACH: f32 = 42.0;
/// How far one notch of the wheel turns it, in degrees.
const TURN: f32 = 5.0;

/// None of it is saved: it lasts while the app runs.
#[derive(Default)]
pub struct Aids {
    pub zoom_locked: bool,
    on_top: bool,
    /// The page and camera from before the last jump.
    before: Option<(usize, Camera)>,
    /// The saved views, each with the page it is on.
    views: Vec<(usize, Camera)>,
    pub ruler: Option<Ruler>,
}

/// A straight edge in the window.
#[derive(Clone, Copy)]
pub struct Ruler {
    middle: [f32; 2],
    degrees: f32,
    /// Which edge the stroke under way runs along: -1, 1 or neither.
    side: f32,
    /// Where its middle was when it was taken hold of.
    grip: [f32; 2],
}

impl Ruler {
    /// Its direction and the direction across it.
    fn axes(&self) -> ([f32; 2], [f32; 2]) {
        let (sin, cos) = self.degrees.to_radians().sin_cos();
        ([cos, sin], [-sin, cos])
    }

    /// The point `along` it and `across` from its middle.
    fn at(&self, along: f32, across: f32) -> [f32; 2] {
        let (way, out) = self.axes();
        [0, 1].map(|i| self.middle[i] + way[i] * along + out[i] * across)
    }

    /// How far a point is along it and across it.
    fn split(&self, p: [f32; 2]) -> (f32, f32) {
        let (way, out) = self.axes();
        let from = [p[0] - self.middle[0], p[1] - self.middle[1]];
        (
            from[0] * way[0] + from[1] * way[1],
            from[0] * out[0] + from[1] * out[1],
        )
    }
}

/// Where the pointer of a pencil drag draws: on the ruler's edge if the stroke began beside it.
pub fn ruled(c: &mut Canvas, d: &Drag) -> [f32; 2] {
    let at = [d.x, d.y];
    let allowed = Part::Ruler.is_on();
    let Some(ruler) = c.aids.ruler.as_mut().filter(|_| allowed) else {
        return at;
    };
    let (along, across) = ruler.split(at);
    if d.phase == Phase::Down {
        ruler.side = if across.abs() <= REACH {
            if across < 0.0 { -1.0 } else { 1.0 }
        } else {
            0.0
        };
    }
    if ruler.side == 0.0 {
        at
    } else {
        ruler.at(along, ruler.side * HALF)
    }
}

impl Aids {
    /// Lets go of what belongs to a board that is being left.
    pub(super) fn forget(&mut self) {
        self.before = None;
        self.views.clear();
    }
}

impl Canvas {
    /// Keeps the view that is about to be left, to go back to.
    pub(super) fn remember_view(&mut self) {
        self.aids.before = Some((self.page().id, self.camera()));
    }

    /// To the view from before the last jump. Pressed again, it returns.
    pub fn view_back(&mut self) {
        let Some((page, to)) = self.aids.before else {
            return;
        };
        if page == self.page().id {
            self.remember_view();
            self.glide_to(to);
        }
    }

    pub fn save_view(&mut self) {
        let view = (self.page().id, self.camera());
        self.aids.views.push(view);
        self.say(tr!("canvas.helpers.view_saved"));
    }

    pub fn lock_zoom(&mut self) {
        self.aids.zoom_locked = !self.aids.zoom_locked;
        self.say(if self.aids.zoom_locked {
            tr!("canvas.helpers.zoom_locked")
        } else {
            tr!("canvas.helpers.zoom_unlocked")
        });
    }

    pub fn toggle_ruler(&mut self) {
        let (w, h) = self.viewport();
        self.aids.ruler = match self.aids.ruler {
            Some(_) => None,
            None => Some(Ruler {
                middle: [w / 2.0, h / 2.0],
                degrees: 0.0,
                side: 0.0,
                grip: [0.0; 2],
            }),
        };
    }

    pub fn keep_on_top(&mut self) {
        self.aids.on_top = !self.aids.on_top;
        #[cfg(windows)]
        crate::app::window_close::keep_on_top(self.aids.on_top);
        self.say(if self.aids.on_top {
            tr!("canvas.helpers.on_top")
        } else {
            tr!("canvas.helpers.not_on_top")
        });
    }
}

/// The ruler, which lies on the board under the bars.
pub fn ruler(c: &Canvas, size: (f32, f32)) -> Vec<El> {
    let t = c.theme();
    let mut out = Vec::new();
    if let Some(ruler) = c.aids.ruler.filter(|_| Part::Ruler.is_on()) {
        let long = size.0 + size.1;
        let quad = |a: f32, b: f32| {
            vec![
                ruler.at(-long, a),
                ruler.at(long, a),
                ruler.at(long, b),
                ruler.at(-long, b),
            ]
        };
        let shape = Shape::new()
            .fill(quad(-HALF, HALF), t.ink.alpha(0.08))
            .fill(quad(-HALF, -HALF + 1.0), t.ink.alpha(0.5))
            .fill(quad(HALF - 1.0, HALF), t.ink.alpha(0.5));
        out.push(el().absolute(0.0, 0.0).size(size.0, size.1).shape(shape));
        // Only the knob takes the pointer, so that drawing beside the ruler works.
        out.push(
            surfaces::floating(col(), HALF, t)
                .key("ruler-knob")
                .role("slider")
                .label(tr!("canvas.helpers.ruler"))
                .help(tr!("canvas.helpers.ruler_help"))
                .absolute(ruler.middle[0] - HALF, ruler.middle[1] - HALF)
                .size(2.0 * HALF, 2.0 * HALF)
                .center()
                .hit()
                .child(words(format!("{}°", ruler.degrees as i32), 11.0, t.ink))
                .on_drag(|c: &mut Canvas, d: &mut Drag, _: &mut Tx| {
                    let Some(ruler) = c.aids.ruler.as_mut() else {
                        return;
                    };
                    if d.phase == Phase::Down {
                        ruler.grip = ruler.middle;
                    } else {
                        // Not from `d.x`, which lags behind when moves come faster than frames.
                        ruler.middle = [ruler.grip[0] + d.dx, ruler.grip[1] + d.dy];
                    }
                })
                .on_wheel(|c: &mut Canvas, wheel: WheelEvent, _: &mut Tx| {
                    if let Some(ruler) = c.aids.ruler.as_mut()
                        && wheel.dy != 0.0
                    {
                        let step = if wheel.mods.shift { 1.0 } else { TURN };
                        ruler.degrees =
                            (ruler.degrees + step * wheel.dy.signum()).rem_euclid(180.0);
                    }
                    true
                }),
        );
    }
    out
}

/// The buttons of the saved views.
pub fn views(c: &Canvas, corner: [f32; 2]) -> Vec<El> {
    let t = c.theme();
    let mut out = Vec::new();
    if Part::SavedViews.is_on() {
        let page = c.page().id;
        let here = c.aids.views.iter().enumerate().filter(|(_, v)| v.0 == page);
        let rows = here.enumerate().map(|(n, (at, _))| {
            let button = |key: String, name: String, shown: String| {
                surfaces::floating(col(), 8.0, t)
                    .key(key)
                    .role("button")
                    .label(name.clone())
                    .help(name)
                    .size(26.0, 26.0)
                    .center()
                    .hit()
                    .focusable(true)
                    .focus_ring(1.5, 2.0, t.focus)
                    .child(words(shown, 12.0, t.ink))
            };
            let number = (n + 1).to_string();
            row()
                .gap(4.0)
                .child(
                    button(
                        format!("view-{at}"),
                        tr!("canvas.helpers.go_to_view", number = number.clone()),
                        number,
                    )
                    .on_press(move |c: &mut Canvas| {
                        if let Some(&(_, to)) = c.aids.views.get(at) {
                            c.jump_to(to);
                        }
                    }),
                )
                .child(
                    button(
                        format!("forget-view-{at}"),
                        tr!("canvas.helpers.forget_view").into(),
                        "×".into(),
                    )
                    .on_press(move |c: &mut Canvas| {
                        if at < c.aids.views.len() {
                            c.aids.views.remove(at);
                        }
                    }),
                )
        });
        let rows: Vec<El> = rows.collect();
        if !rows.is_empty() {
            // Over the minimap, growing upwards.
            let height = rows.len() as f32 * 30.0;
            out.push(
                col()
                    .absolute(corner[0] - 68.0, (corner[1] - 140.0 - height).max(8.0))
                    .gap(4.0)
                    .children(rows),
            );
        }
    }
    out
}
