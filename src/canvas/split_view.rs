//! Two views of the board at once. All tools work in the one that was used last, whose page is the
//! open one, and the camera still places things in the whole window. The other view is only drawn,
//! from the same pages, until something is done in it. Then the two trade places.

use super::Canvas;
use super::camera::Camera;
use crate::interface::icons::line_icon;
use crate::interface::motion::{HOVER, LEAVE};
use crate::interface::panel_controls::{CLOSE, pressable};
use crate::interface::pointers::dress;
use crate::interface::theme::Theme;
use crate::object::frame::View;
use crate::object::{Object, graph};
use crate::pages::overview;
use crate::tools::{data, math, shapes, text};
use rune::{Cursor, Drag, El, Key, KeyEvent, Phase, Tx, el, memo};
use std::sync::Arc;

/// Left, top, right and bottom in the window.
type Rect = [f32; 4];

/// How wide the divider is, and how much of it can be held.
const GAP: f32 = 6.0;
const GRIP: f32 = 14.0;
/// The least share of the window a view has.
const LEAST: f32 = 0.15;
const STEP: f32 = 0.05;

pub struct Split {
    /// Side by side, or one above the other.
    pub beside: bool,
    /// How much of the window the first view has.
    share: f32,
    /// Whether the view in use is the second one.
    second: bool,
    /// What the other one shows. A page that is gone stands for the open one.
    page: usize,
    camera: Camera,
}

impl Split {
    fn rects(&self, (w, h): (f32, f32)) -> [Rect; 2] {
        let whole = if self.beside { w } else { h };
        let at = (whole * self.share).round();
        let (to, from) = (at - GAP / 2.0, at + GAP / 2.0);
        if self.beside {
            [[0.0, 0.0, to, h], [from, 0.0, w, h]]
        } else {
            [[0.0, 0.0, w, to], [0.0, from, w, h]]
        }
    }
}

/// How far the middle of one rect is from that of another.
fn between(from: Rect, to: Rect) -> [f64; 2] {
    let middle = |r: Rect, i: usize| f64::from(r[i] + r[i + 2]) / 2.0;
    [0, 1].map(|i| middle(to, i) - middle(from, i))
}

fn moved(origin: &mut [f64; 2], by: [f64; 2]) {
    origin.iter_mut().zip(by).for_each(|(v, by)| *v += by);
}

impl Canvas {
    /// Where the view in use and the other one are. Each is the whole window if it is not split.
    fn panes(&self, window: (f32, f32)) -> [Rect; 2] {
        let whole = [0.0, 0.0, window.0, window.1];
        self.split.as_ref().map_or([whole; 2], |split| {
            let [first, second] = split.rects(window);
            if split.second {
                [second, first]
            } else {
                [first, second]
            }
        })
    }

    /// The part of the window that the view in use has.
    pub fn pane(&self, window: (f32, f32)) -> Rect {
        self.panes(window)[0]
    }

    /// The middle of it.
    pub(super) fn middle(&self, window: (f32, f32)) -> [f32; 2] {
        let [l, t, r, b] = self.pane(window);
        [(l + r) / 2.0, (t + b) / 2.0]
    }

    /// How far cameras are from where they would be in a window that is not split.
    pub(super) fn astray(&self) -> [f64; 2] {
        let (w, h) = self.viewport();
        between([0.0, 0.0, w, h], self.pane((w, h)))
    }

    /// Lets the camera arrive where it is headed.
    fn arrive(&mut self) {
        if let Some(glide) = self.glide.take() {
            self.set_camera(glide.end(self.camera()));
        }
    }

    /// Changes the views, with the middle of each staying in its middle.
    fn repane(&mut self, change: impl FnOnce(&mut Self)) {
        let window = self.viewport();
        self.arrive();
        let before = self.panes(window);
        change(self);
        let after = self.panes(window);
        self.shift_panes([0, 1].map(|i| between(before[i], after[i])));
    }

    /// Moves what each view shows by points in the window.
    fn shift_panes(&mut self, [here, there]: [[f64; 2]; 2]) {
        self.morph = None;
        // The pages that do not show go along, so each opens where it was left.
        self.pages.iter_mut().for_each(|p| moved(&mut p.origin, here));
        if let Some(split) = &mut self.split {
            moved(&mut split.camera.0, there);
        }
    }

    /// Splits the window one way or the other, or makes it one again if it is split that way.
    pub fn split(&mut self, beside: bool) {
        self.finish_work();
        self.refit(|c| {
            c.repane(|c| match &mut c.split {
                Some(split) if split.beside == beside => c.split = None,
                Some(split) => split.beside = beside,
                None => {
                    c.split = Some(Split {
                        beside,
                        share: 0.5,
                        second: false,
                        page: c.active_page_id(),
                        camera: c.camera(),
                    });
                }
            });
        });
    }

    pub fn is_split(&self) -> bool {
        self.split.is_some()
    }

    /// Goes on in the other view.
    pub fn turn_view(&mut self) {
        if self.split.is_none() {
            return;
        }
        self.finish_work();
        self.settle_paper();
        self.arrive();
        let window = self.viewport();
        let (page, camera, before) = (self.active_page_id(), self.camera(), self.pane(window));
        let Some(split) = &mut self.split else {
            return;
        };
        split.second = !split.second;
        let to = std::mem::replace(&mut split.page, page);
        let view = std::mem::replace(&mut split.camera, camera);
        let by = between(before, self.pane(window));
        self.pages.iter_mut().for_each(|p| moved(&mut p.origin, by));
        self.show_page(to);
        self.set_camera(view);
        self.hover = None;
    }

    /// Whether a window point is in the other view.
    pub(super) fn is_aside(&self, [x, y]: [f32; 2]) -> bool {
        let [l, t, r, b] = self.panes(self.viewport())[1];
        self.split.is_some() && x >= l && x < r && y >= t && y < b
    }

    /// Goes on in the view under a window point, unless a drag is under way.
    pub(crate) fn turn_to(&mut self, at: [f32; 2]) {
        if self.drag_mode.is_none() && self.is_aside(at) {
            self.turn_view();
        }
    }

    fn divide(&mut self, share: f32) {
        self.repane(|c| {
            if let Some(split) = &mut c.split {
                split.share = share.clamp(LEAST, 1.0 - LEAST);
            }
        });
    }

    /// Keeps the views in place in a window of another size: the middles of them, or else their
    /// corners. Returns whether there are two.
    pub(super) fn reframe(&mut self, old: [f32; 2], new: [f32; 2], middles: bool) -> bool {
        if self.split.is_none() {
            return false;
        }
        if old != new {
            self.arrive();
            let (before, after) = (self.panes(old.into()), self.panes(new.into()));
            self.shift_panes([0, 1].map(|i| {
                if middles {
                    between(before[i], after[i])
                } else {
                    [0, 1].map(|k| f64::from(after[i][k] - before[i][k]))
                }
            }));
        }
        true
    }
}

/// What the other view shows.
pub(super) fn aside(c: &Canvas) -> Option<El> {
    let split = c.split.as_ref()?;
    let [l, t, r, b] = c.panes(c.viewport())[1];
    let (w, h) = ((r - l).max(1.0), (b - t).max(1.0));
    let page = c.pages.iter().find(|p| p.id == split.page);
    let page = page.unwrap_or_else(|| c.page());
    // Changes under way show here too, up to the word or line being drawn.
    let list: Vec<Arc<Object>> = if page.id == c.active_page_id() {
        let mut list = text::written(c);
        let draft = shapes::draft(c).or_else(|| data::draft(c));
        list.extend(draft.or_else(|| math::place_graph::draft(c)).cloned());
        list.extend(c.live.clone().map(|stroke| Arc::new(Object::ink(stroke))));
        list
    } else {
        page.objects.clone()
    };
    let ([x, y], zoom) = split.camera;
    let view = View {
        origin: [x - f64::from(l), y - f64::from(t)],
        zoom,
        size: [w.into(), h.into()],
    };
    let look = (
        (page.id, page.version, graph::plot::made()),
        list.iter().map(|o| o.rev).collect::<Vec<_>>(),
        [view.origin[0], view.origin[1], zoom].map(f64::to_bits),
        [w, h].map(f32::to_bits),
        (page.paper.save().into_iter().map(f64::to_bits)).collect::<Vec<_>>(),
        page.paper.center.map(f64::to_bits),
    );
    let theme = Theme::on(page.paper.fill(&c.theme), page.paper.infinite);
    let back = if page.paper.infinite {
        page.paper.fill(&theme)
    } else {
        theme.desk
    };
    let drawn = memo("view-aside", look, || {
        overview::laid(page, &list, &view, true, &c.theme)
    });
    Some(
        el().key("aside")
            .absolute(l, t)
            .size(w, h)
            .clip_rounded(0.0)
            .instant_changes()
            .fill(back)
            .child(drawn),
    )
}

/// The line around the view in use.
pub(super) fn mark(c: &Canvas) -> Option<El> {
    c.split.as_ref()?;
    let [l, t, r, b] = c.pane(c.viewport());
    let mark = el()
        .key("view-in-use")
        .absolute(l, t)
        .size((r - l).max(0.0), (b - t).max(0.0))
        .border(2.0, c.theme.focus);
    Some(mark.instant_changes())
}

/// The bar between the views, which can be dragged, with a button that leaves only the one in use.
pub(super) fn divider(c: &Canvas) -> Option<El> {
    let split = c.split.as_ref()?;
    let t = &c.theme;
    let (w, h) = c.viewport();
    let beside = split.beside;
    let whole = if beside { w } else { h };
    let at = (whole * split.share).round() - GRIP / 2.0;
    let start = split.share;
    let (bar, line) = if beside {
        (el().absolute(at, 0.0).size(GRIP, h), el().size(GAP, h))
    } else {
        (el().absolute(0.0, at).size(w, GRIP), el().size(w, GAP))
    };
    let close = tr!("canvas.split.close_the_other_view");
    let bar = bar
        .key("view-divider")
        .role("separator")
        .label(tr!("canvas.split.resize_the_views"))
        .focusable(true)
        .hit()
        .focus_ring(2.0, -2.0, t.focus)
        .center()
        .instant_changes()
        .cursor(dress(if beside {
            Cursor::ResizeEw
        } else {
            Cursor::ResizeNs
        }))
        .on_drag(move |c: &mut Canvas, drag: &mut Drag, _: &mut Tx| {
            if drag.phase == Phase::Down {
                drag.set_data_xy([start, 0.0]);
                return;
            }
            let from = drag.data_xy()[0];
            let by = if beside { drag.dx } else { drag.dy };
            c.divide(if drag.cancelled() { from } else { from + by / whole.max(1.0) });
        })
        .on_double_press(|c: &mut Canvas, _: &mut Tx| c.divide(0.5))
        .on_key(move |c: &mut Canvas, key: &KeyEvent, _: &mut Tx| {
            let by = match key.key {
                Key::Left if beside => -STEP,
                Key::Right if beside => STEP,
                Key::Up if !beside => -STEP,
                Key::Down if !beside => STEP,
                _ => return false,
            };
            c.divide(start + by);
            true
        })
        .child(line.fill(t.surface).border(1.0, t.rim_base.alpha(0.3)).center());
    let middle = if beside {
        [at + GRIP / 2.0, h / 2.0]
    } else {
        [w / 2.0, at + GRIP / 2.0]
    };
    let button = pressable("close-other-view", close, t, move |c, _| c.split(beside))
        .help(close)
        .absolute(middle[0] - 11.0, middle[1] - 11.0)
        .size(22.0, 22.0)
        .radius(11.0)
        .center()
        .fill(t.surface)
        .border(1.0, t.rim_base.alpha(0.3))
        .hover_motion(HOVER, LEAVE)
        .instant_changes()
        .child(line_icon(CLOSE, 12.0, t.quiet));
    Some(
        el().key("views")
            .absolute(0.0, 0.0)
            .size(w, h)
            .child(bar)
            .child(button),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOW: (f32, f32) = (1000.0, 600.0);

    fn canvas() -> Canvas {
        let mut c = Canvas::default();
        c.set_viewport(WINDOW);
        c
    }

    #[test]
    fn each_view_keeps_its_page_and_camera() {
        let mut c = canvas();
        let first = c.active_page_id();
        let middle = c.world([500.0, 300.0]);
        c.split(true);
        assert_eq!(c.pane(WINDOW), [0.0, 0.0, 497.0, 600.0]);
        let near = |a: [f64; 2], b: [f64; 2]| (0..2).all(|i| (a[i] - b[i]).abs() < 1.0);
        assert!(near(c.world(c.middle(WINDOW)), middle));
        // Both show the same place at first.
        c.turn_view();
        assert_eq!(c.pane(WINDOW)[0], 503.0);
        assert!(near(c.world(c.middle(WINDOW)), middle));
        c.add_page();
        let second = c.active_page_id();
        c.set_camera(([700.0, 40.0], 2.0));
        assert!(c.is_aside([10.0, 10.0]) && !c.is_aside([900.0, 10.0]));
        c.turn_to([10.0, 10.0]);
        assert_eq!(c.active_page_id(), first);
        assert!(near(c.world(c.middle(WINDOW)), middle));
        c.turn_view();
        assert_eq!((c.active_page_id(), c.camera()), (second, ([700.0, 40.0], 2.0)));
    }

    #[test]
    fn a_file_does_not_know_of_the_split() {
        let mut c = canvas();
        let was = c.board().pages[0].origin;
        c.split(false);
        c.divide(0.3);
        let now = c.board().pages[0].origin;
        assert!((0..2).all(|i| (was[i] - now[i]).abs() < 1e-6));
        c.split(false);
        assert!(c.split.is_none());
        assert!((0..2).all(|i| (was[i] - c.page().origin[i]).abs() < 1e-6));
    }
}
