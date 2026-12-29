//! The camera: from window to world and back, zooming, panning, framing and gliding.

use super::Canvas;
use crate::app_settings::{self, Set};
use crate::interface::{layout, motion};
use crate::object;
use crate::object::frame::View;
use crate::pages::paper::SPACING;
use rune::{Spring, Tx, WheelCurve};
use std::time::Duration;

pub const MIN_ZOOM: f64 = 0.05;
pub const MAX_ZOOM: f64 = 20.0;
/// The least height on screen, in points, of words the view goes to.
const READABLE: f64 = 16.0;
/// One 120 pt wheel notch zooms by 1.2, as Rune's Ctrl + wheel does.
pub(super) const WHEEL_ZOOM: f64 = 0.00152;

/// Seconds a camera jump takes.
const GLIDE: f64 = 0.25;

/// Half a step in, so the window edge does not cut the first dots.
pub(super) const HOME: Camera = ([SPACING / 2.0; 2], 1.0);

/// Origin and zoom: `screen = origin + world * zoom`.
pub(super) type Camera = ([f64; 2], f64);

/// The camera under way. The page's own camera moves, so whatever interrupts it starts there.
pub(super) enum Glide {
    Jump {
        from: Camera,
        to: Camera,
        /// Clock at the first step.
        start: Option<f64>,
    },
    Wheel(Coast),
}

/// What the wheel asked for and the camera has yet to do.
#[derive(Default)]
pub(super) struct Coast {
    /// Points across and down, and the logarithm of the zoom.
    left: [f64; 3],
    /// How fast each changes, a second.
    speed: [f64; 3],
    /// Where on screen it zooms about.
    at: [f32; 2],
    /// Clock at the last step.
    since: Option<f64>,
}

impl Glide {
    /// Where it takes `camera`.
    pub(super) fn end(&self, camera: Camera) -> Camera {
        match self {
            Glide::Jump { to, .. } => *to,
            Glide::Wheel(coast) => shifted(camera, coast.at, coast.left),
        }
    }
}

impl Canvas {
    /// Whether to offer the way back to ink that is out of view.
    pub fn back_to_content(&self) -> bool {
        self.back
    }

/// A window point on the board.
    pub fn world(&self, at: [f32; 2]) -> [f64; 2] {
        let (origin, zoom) = self.camera();
        [0, 1].map(|i| (f64::from(at[i]) - origin[i]) / zoom)
    }

    /// The part of the board in the view in use: left, top, right, bottom.
    pub fn world_view(&self) -> [f64; 4] {
        let [l, t, r, b] = self.pane(self.viewport());
        let ([l, t], [r, b]) = (self.world([l, t]), self.world([r, b]));
        [l, t, r, b]
    }

    /// The camera as objects are drawn through it.
    pub fn board_view(&self) -> View {
        let (origin, zoom) = self.camera();
        let (w, h) = self.viewport();
        View {
            origin,
            zoom,
            size: [w.into(), h.into()],
        }
    }

    #[cfg(test)]
    pub fn set_viewport(&mut self, size: (f32, f32)) {
        self.window.set((size, false));
    }

pub fn zoom(&self) -> f64 {
        self.page().zoom
    }

/// Window size as last drawn.
    pub fn viewport(&self) -> (f32, f32) {
        self.window.get().0
    }

    /// Fills the view with what is selected.
    pub fn zoom_to_selection(&mut self, viewport: (f32, f32)) {
        if let Some(rect) = object::extent(&self.selected()) {
            // It is asked to fill the view, whatever fitting a page may do.
            self.jump_to(self.framed(rect, viewport, MAX_ZOOM));
        }
    }

    pub fn zoom_in(&mut self, viewport: (f32, f32)) {
        self.zoom_at(self.middle(viewport), app_settings::get(Set::ZoomStep));
    }

    pub fn zoom_out(&mut self, viewport: (f32, f32)) {
        self.zoom_at(
            self.middle(viewport),
            1.0 / app_settings::get(Set::ZoomStep),
        );
    }

    /// Frames the sheet, or on an endless page all of its ink, or goes back to the start.
    pub fn zoom_to_fit(&mut self, viewport: (f32, f32)) {
        let sheet = self.paper().sheet();
        match sheet.or_else(|| object::extent(&self.page().shown())) {
            Some(rect) => self.jump_to(self.framing(rect, viewport)),
            None => self.jump_to(HOME),
        }
    }

    /// Glides to a view the user asked for, and keeps the one before to go back to. Asked for
    /// again, it is not a view before.
    pub(super) fn jump_to(&mut self, to: Camera) {
        let camera = self.camera();
        let (origin, zoom) = self.glide.as_ref().map_or(camera, |g| g.end(camera));
        let there = (0..2).all(|i| (to.0[i] - origin[i]).abs() < 0.5) && (to.1 - zoom).abs() < 1e-3;
        if !there {
            self.remember_view();
        }
        self.glide_to(to);
    }

    /// Glides until the world `rect` shows clear of the toolbar, or beside the settings panel.
    pub(super) fn frame_world(&mut self, rect: [f64; 4], viewport: (f32, f32)) {
        self.glide_to(self.framing(rect, viewport));
    }

    /// Glides until the middle of the world `rect` is in the middle of the free space, as close as
    /// before unless it would not fit or its words would be too small to read.
    pub fn look_at(&mut self, [l, t, r, b]: [f64; 4]) {
        let camera = self.camera();
        let (_, zoom) = self.glide.as_ref().map_or(camera, |g| g.end(camera));
        let [left, top, right, bottom] = layout::free(self, self.viewport()).map(f64::from);
        let size = [(r - l).max(1.0), (b - t).max(1.0)];
        let most = ((right - left) / size[0]).min((bottom - top) / size[1]) * 0.8;
        let zoom = zoom.max(READABLE / size[1]).min(most);
        let zoom = zoom.clamp(MIN_ZOOM, MAX_ZOOM);
        let middle = [(left + right) / 2.0, (top + bottom) / 2.0];
        let origin = [
            middle[0] - (l + r) / 2.0 * zoom,
            middle[1] - (t + b) / 2.0 * zoom,
        ];
        self.jump_to((origin, zoom));
    }

    /// Makes a change to the controls around the board, keeping every sheet that filled the free
    /// space framed in what is free afterwards. Views chosen by hand stay as they are.
    pub fn refit(&mut self, change: impl FnOnce(&mut Self)) {
        let view = self.viewport();
        let headed = self.glide.as_ref().map(|g| g.end(self.camera()));
        let fitted: Vec<bool> = (0..self.pages.len())
            .map(|i| {
                let page = &self.pages[i];
                let (origin, zoom) = headed
                    .filter(|_| i == self.active)
                    .unwrap_or((page.origin, page.zoom));
                page.paper.sheet().is_some_and(|sheet| {
                    let (at, scale) = self.framing(sheet, view);
                    (0..2).all(|i| (at[i] - origin[i]).abs() < 0.5) && (scale - zoom).abs() < 1e-3
                })
            })
            .collect();
        change(self);
        for (i, _) in fitted.into_iter().enumerate().filter(|(_, fitted)| *fitted) {
            let Some(sheet) = self.pages[i].paper.sheet() else {
                continue;
            };
            let to = self.framing(sheet, view);
            if i == self.active {
                self.glide_to(to);
            } else {
                (self.pages[i].origin, self.pages[i].zoom) = to;
            }
        }
    }

    pub(super) fn framing(&self, rect: [f64; 4], viewport: (f32, f32)) -> Camera {
        let most = if app_settings::on(Set::FitEnlarge) {
            MAX_ZOOM
        } else {
            1.0
        };
        self.framed(rect, viewport, most)
    }

    /// The same, `most` being as close as it goes.
    fn framed(&self, [l, t, r, b]: [f64; 4], viewport: (f32, f32), most: f64) -> Camera {
        // The usual room also clears the closed pages capsule.
        let pad = (app_settings::get(Set::FitPadding) as f32).min(viewport.0.min(viewport.1) / 8.0);
        let [left, top, right, bottom] = layout::free(self, viewport);
        let area = [right - left, bottom - top].map(|v| f64::from(v - 2.0 * pad).max(1.0));
        let zoom = (area[0] / (r - l))
            .min(area[1] / (b - t))
            .clamp(MIN_ZOOM, most);
        let middle = [(l + r) / 2.0, (t + b) / 2.0];
        let start = [left + pad, top + pad].map(f64::from);
        (
            [0, 1].map(|i| start[i] + area[i] / 2.0 - middle[i] * zoom),
            zoom,
        )
    }

    /// Back to 100%, keeping the middle of the window in place.
    pub fn reset_zoom(&mut self, viewport: (f32, f32)) {
        let center = self.middle(viewport);
        self.jump_to(zoomed(self.camera(), center, 1.0));
    }

    /// Whether the page has ink and none of it, or none of its sheet, shows in the window.
    // shortcut: tests the box around each stroke, so a large open shape around the window counts
    // as showing, test the samples too if people get lost inside one.
    pub fn ink_out_of_view(&self, viewport: (f32, f32)) -> bool {
        let ([x, y], zoom) = self.camera();
        let [l, t, r, b] = self.pane(viewport).map(f64::from);
        let (origin, size) = ([x - l, y - t], [r - l, b - t]);
        if let Some([l, t, r, b]) = self.paper().sheet() {
            let past = |i: usize, near: f64, far: f64| {
                origin[i] + far * zoom <= 0.0 || origin[i] + near * zoom >= size[i]
            };
            return past(0, l, r) || past(1, t, b);
        }
        let view = View { origin, zoom, size };
        let live = self
            .live
            .as_ref()
            .is_some_and(|s| s.in_view(origin, zoom, size));
        let mut shown = self.objects().iter().filter(|o| self.shows(o)).peekable();
        shown.peek().is_some() && !live && !shown.any(|o| view.shows(o.bounds()))
    }

    pub(super) fn camera(&self) -> Camera {
        (self.page().origin, self.page().zoom)
    }

    pub(super) fn set_camera(&mut self, (origin, zoom): Camera) {
        // A morph flies between fixed places on screen.
        self.morph = None;
        let page = &mut self.pages[self.active];
        (page.origin, page.zoom) = (origin, zoom);
    }

    /// Keeps the drawing in the middle of a window that is maximizing or restoring: it tracks
    /// each size while the edges are gliding, and glides itself after the platform's own jump.
    /// Dragging an edge leaves it where it is.
    pub(super) fn settle_frame(&mut self, maximized: bool, size: [f32; 2], gliding: bool) {
        let Some((was, old)) = self.frame.replace((maximized, size)) else {
            return;
        };
        if self.reframe(old, size, was != maximized || gliding) {
            return;
        }
        if was == maximized && !gliding {
            return;
        }
        let shift = [0, 1].map(|i| f64::from(size[i] - old[i]) / 2.0);
        let moved = |origin: [f64; 2]| [0, 1].map(|i| origin[i] + shift[i]);
        let active = self.active;
        // The other pages move too, so restoring puts every page back.
        for (i, page) in self.pages.iter_mut().enumerate() {
            if i != active {
                page.origin = moved(page.origin);
            }
        }
        let camera = self.camera();
        let (target, zoom) = self.glide.as_ref().map_or(camera, |g| g.end(camera));
        if gliding || !self.plays(Set::Maximize) {
            self.glide = None;
            self.set_camera((moved(target), zoom));
        } else {
            self.glide_to((moved(target), zoom));
        }
    }

    pub(super) fn glide_to(&mut self, to: Camera) {
        let from = self.camera();
        if !self.plays(Set::CameraGlide) {
            self.glide = None;
            self.set_camera(to);
        } else {
            self.glide = Some(Glide::Jump {
                from,
                to,
                start: None,
            });
        }
    }

    pub(super) fn pan_by(&mut self, dx: f32, dy: f32) {
        self.glide = None;
        let page = &mut self.pages[self.active];
        page.origin[0] += f64::from(dx);
        page.origin[1] += f64::from(dy);
    }

    /// Scales by `factor`, keeping the world point under `at` in place.
    pub(super) fn zoom_at(&mut self, at: [f32; 2], factor: f64) {
        self.glide = None;
        let zoom = (self.zoom() * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        self.set_camera(zoomed(self.camera(), at, zoom));
    }

    /// Pans by points and zooms by a factor's logarithm, as the wheel asks: in a glide if that is on.
    pub(super) fn wheel_by(&mut self, at: [f32; 2], by: [f64; 3]) {
        // What is being drawn or dragged stays under the pointer.
        if self.drag_mode.is_some() || !self.plays(Set::SmoothBoard) {
            self.glide = None;
            self.set_camera(shifted(self.camera(), at, by));
            return;
        }
        let mut coast = match self.glide.take() {
            Some(Glide::Wheel(coast)) => coast,
            _ => Coast::default(),
        };
        coast.at = at;
        for (left, by) in coast.left.iter_mut().zip(by) {
            *left += by;
        }
        // Turning on at the end of the range leaves nothing to turn back.
        let zoom = self.zoom().ln();
        coast.left[2] = (zoom + coast.left[2]).clamp(MIN_ZOOM.ln(), MAX_ZOOM.ln()) - zoom;
        self.glide = Some(Glide::Wheel(coast));
    }

    /// Whether a window point is on the page, which one without edges always is.
    pub(super) fn on_page(&self, [x, y]: [f32; 2]) -> bool {
        sheet_rect(self).is_none_or(|[l, t, w, h]| x >= l && y >= t && x < l + w && y < t + h)
    }
}

/// `camera` at another `zoom`, keeping the world point under `at` in place.
fn zoomed((origin, from): Camera, at: [f32; 2], zoom: f64) -> Camera {
    let applied = zoom / from;
    let at = at.map(f64::from);
    ([0, 1].map(|i| at[i] + (origin[i] - at[i]) * applied), zoom)
}

/// `camera` panned by points and zoomed about `at` by a factor's logarithm.
fn shifted(camera: Camera, at: [f32; 2], [x, y, zoom]: [f64; 3]) -> Camera {
    let to = (camera.1 * zoom.exp()).clamp(MIN_ZOOM, MAX_ZOOM);
    // The logarithm leaves a trace of the ends of the range.
    let ends = [MIN_ZOOM, MAX_ZOOM];
    let to = ends
        .into_iter()
        .find(|end| (to / end - 1.0).abs() < 1e-9)
        .unwrap_or(to);
    let (origin, zoom) = zoomed(camera, at, to);
    ([origin[0] + x, origin[1] + y], zoom)
}

/// Hands the window what the settings say of the wheel in lists.
pub(super) fn wheel_step(canvas: &mut Canvas, tx: &mut Tx) {
    let wheel = (
        canvas.plays(Set::SmoothMenus),
        app_settings::get(Set::SmoothFor),
    );
    if canvas.wheel.replace(wheel) != Some(wheel) {
        tx.set_wheel_glide(wheel.0);
        tx.set_wheel_curve(WheelCurve::Spring(Spring::new(wheel.1 as f32, 0.0)));
    }
}

/// Shows Back to content once the page's ink has been out of view for long enough.
pub(super) fn back_step(canvas: &mut Canvas, clock: f64, tx: &mut Tx) -> bool {
    let page = canvas.active_page_id();
    let out = app_settings::on(Set::BackOffer)
        && !canvas.busy()
        && canvas.ink_out_of_view(canvas.viewport());
    let shown = if out {
        let away = canvas.away.filter(|&(p, _)| p == page);
        let (_, since) = *canvas.away.insert(away.unwrap_or((page, clock)));
        let wait = app_settings::get(Set::BackDelay) - (clock - since);
        if wait > 0.0 {
            tx.wake_after(Duration::from_secs_f64(wait));
        }
        wait <= 0.0
    } else {
        canvas.away = None;
        false
    };
    std::mem::replace(&mut canvas.back, shown) != shown
}

/// Steps a camera jump, easing out, and asks for the next frame.
pub(super) fn glide_step(canvas: &mut Canvas, clock: f64, tx: &mut Tx) -> bool {
    let Some(glide) = &mut canvas.glide else {
        return false;
    };
    let (from, to, start) = match glide {
        Glide::Jump { from, to, start } => (*from, *to, start),
        Glide::Wheel(_) => return coast_step(canvas, clock, tx),
    };
    let t = (clock - *start.get_or_insert(clock)) / (GLIDE / motion::rate());
    let camera = if t < 1.0 {
        tx.wake_after(Duration::ZERO);
        let eased = 1.0 - (1.0 - t).powi(3);
        // Origin and zoom together move every point of the board in a straight line.
        let mix = |a: f64, b: f64| a + (b - a) * eased;
        ([0, 1].map(|i| mix(from.0[i], to.0[i])), mix(from.1, to.1))
    } else {
        to
    };
    if t >= 1.0 {
        canvas.glide = None;
    }
    canvas.set_camera(camera);
    true
}

/// Steps what the wheel asked for along a spring that never swings past it.
fn coast_step(canvas: &mut Canvas, clock: f64, tx: &mut Tx) -> bool {
    let camera = canvas.camera();
    let Some(Glide::Wheel(coast)) = &mut canvas.glide else {
        return false;
    };
    // The first step counts as a frame, and one after a stall does not leap.
    let since = coast.since.replace(clock);
    let dt = since.map_or(1.0 / 60.0, |since| (clock - since).clamp(0.0, 0.05));
    let pull = std::f64::consts::TAU / app_settings::get(Set::SmoothFor);
    let fade = (-pull * dt).exp();
    let before = coast.left;
    for (left, speed) in coast.left.iter_mut().zip(&mut coast.speed) {
        let push = *speed + pull * *left;
        *left = (*left + push * dt) * fade;
        *speed = (*speed - pull * push * dt) * fade;
    }
    let near = [0.05, 0.05, 1e-4];
    let done =
        (0..3).all(|i| coast.left[i].abs() < near[i] && coast.speed[i].abs() < near[i] * 20.0);
    let by = [0, 1, 2].map(|i| before[i] - if done { 0.0 } else { coast.left[i] });
    let at = coast.at;
    if done {
        canvas.glide = None;
    } else {
        tx.wake_after(Duration::ZERO);
    }
    canvas.set_camera(shifted(camera, at, by));
    true
}

/// Where the finite sheet is on screen, as `[x, y, width, height]`.
pub(super) fn sheet_rect(canvas: &Canvas) -> Option<[f32; 4]> {
    let [l, t, r, b] = canvas.paper().sheet()?;
    let (origin, zoom) = canvas.camera();
    let at = |i: usize, v: f64| (origin[i] + v * zoom) as f32;
    Some([at(0, l), at(1, t), at(0, r) - at(0, l), at(1, b) - at(1, t)])
}
