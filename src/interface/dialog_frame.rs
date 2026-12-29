//! How the settings, Export, Import and Realtime collaboration come out of the toolbar's cogwheel. The sides that have farther to go set off first and
//! the others follow, so the button stretches into the window. Its glyph turns and dissolves on
//! the way while the settings come up in its place. Leaving is the same backwards, from wherever it
//! had got to.

use super::dialog_parts::ROUND;
use super::dialog_backdrop;
use crate::app_settings::window::Dialog;
use crate::app_settings::{Set, Tab};
use crate::canvas::Canvas;
use crate::interface::motion;
use crate::interface::pointers::dress;
use crate::interface::theme::area::Area;
use crate::interface::icons;
use crate::interface::icons::line_icon_w;
use rune::{Cursor, El, TextEdit, Transition, Tx, el};
use crate::app::features;
use rune::prefs::Prefs;
use std::f32::consts::FRAC_PI_2;
use std::time::Duration;

/// Seconds the way out takes, and the way back.
const OUT: f64 = 0.52;
const BACK: f64 = 0.36;

/// Where the filter and the folded sections of the features are kept.
const FEATURES: &str = "features-list";

/// How far a window has come out of the button.
#[derive(Default)]
pub struct Way {
    /// From 0, in the button, to 1, open.
    share: f64,
    since: Option<f64>,
}

/// The way of a window that has nothing else to remember, and the window itself while it folds
/// back. It only shows then.
pub struct Fold<D> {
    pub way: Way,
    pub leaving: Option<D>,
}

impl<D> Default for Fold<D> {
    fn default() -> Self {
        Self {
            way: Way::default(),
            leaving: None,
        }
    }
}

#[derive(Default)]
pub struct Shell {
    pub(crate) way: Way,
    /// The tab it was closed on, which it opens on again.
    pub(crate) tab: Tab,
    /// Categories the user folded or unfolded, here and among the page's settings.
    turned: Vec<String>,
    /// Whether the features list only what is on.
    pub(crate) only_on: bool,
    /// The window while it folds back. It only shows.
    pub(crate) leaving: Option<Dialog>,
    /// Where its search fields' text goes when there is no window at all.
    search: TextEdit,
}

/// What to draw of the window at one moment.
#[derive(Debug, PartialEq)]
pub(super) struct Shape {
    pub rect: [f32; 4],
    pub radius: f32,
    pub shown: f32,
    pub shade: f32,
    /// The settings: how clear, and how large.
    pub content: f32,
    pub scale: f32,
    /// The button's glyph: how clear, how large, and how far turned.
    pub glyph: f32,
    pub glyph_size: f32,
    pub turn: f32,
}

/// The part of `share` from `from` to `to`, as 0 to 1, soft at both ends.
fn part(share: f64, from: f64, to: f64) -> f32 {
    let t = ((share - from) / (to - from)).clamp(0.0, 1.0) as f32;
    t * t * (3.0 - 2.0 * t)
}

/// The same, but quick to set off and slow to land.
fn reach(share: f64, from: f64, to: f64) -> f32 {
    let t = ((share - from) / (to - from)).clamp(0.0, 1.0);
    part(1.0 - (1.0 - t).powf(1.9), 0.0, 1.0)
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

impl Shell {
    /// What of the list of features stays between runs.
    pub fn read(prefs: &Prefs) -> Self {
        let (only_on, turned) = prefs.get::<(bool, Vec<String>)>(FEATURES).unwrap_or_default();
        Self {
            only_on,
            turned,
            ..Self::default()
        }
    }

    pub fn save(&self, prefs: &mut Prefs) {
        if !features::places::has("features-keep") {
            let _ = prefs.set(FEATURES, &(false, Vec::<String>::new()));
            return;
        }
        let own = format!("{}-", Tab::Features.name());
        let turned = self.turned.iter().filter(|one| one.starts_with(&own));
        let _ = prefs.set(FEATURES, &(self.only_on, turned.cloned().collect::<Vec<_>>()));
    }

    pub fn turn(&mut self, card: &str) {
        let had = self.turned.len();
        self.turned.retain(|one| one != card);
        if self.turned.len() == had {
            self.turned.push(card.into());
        }
    }

    /// Whether a card is folded where it starts unfolded, or the other way round.
    pub fn turned(&self, card: &str) -> bool {
        self.turned.iter().any(|one| one == card)
    }

    pub(crate) fn left(&mut self, field: fn(&mut Dialog) -> &mut TextEdit) -> &mut TextEdit {
        match &mut self.leaving {
            Some(dialog) => field(dialog),
            None => &mut self.search,
        }
    }
}

impl Way {
    /// Goes on, and lets go of what is `leaving` once that is back in the button.
    fn step<D>(
        &mut self,
        (open, leaving): (bool, &mut Option<D>),
        plays: bool,
        clock: f64,
        tx: &mut Tx,
    ) -> bool {
        let to = if open { 1.0 } else { 0.0 };
        if self.share == to && leaving.is_none() {
            self.since = None;
            return false;
        }
        // One late frame does not skip the way.
        let passed = (clock - self.since.replace(clock).unwrap_or(clock)).min(0.05);
        let passed = passed * motion::rate();
        self.share = if !plays {
            to
        } else if open {
            (self.share + passed / OUT).min(to)
        } else {
            (self.share - passed / BACK).max(to)
        };
        if self.share != to {
            tx.wake_after(Duration::ZERO);
        } else if !open {
            *leaving = None;
        }
        true
    }

    fn shape(&self, button: [f32; 4], icon: f32, full: [f32; 4]) -> Shape {
        let share = self.share;
        let (lead, trail) = (reach(share, 0.0, 0.82), reach(share, 0.16, 1.0));
        let side = |i: usize| {
            let (from, to) = (button[i], full[i]);
            let ends = [(from, to), (from + button[i + 2], to + full[i + 2])];
            // Whichever end has farther to go leads.
            let [low, high] = ends.map(|(a, b)| (b - a).abs());
            let [a, b] = if low > high {
                [lead, trail]
            } else {
                [trail, lead]
            };
            let start = mix(ends[0].0, ends[0].1, a);
            (start, mix(ends[1].0, ends[1].1, b) - start)
        };
        let ((x, w), (y, h)) = (side(0), side(1));
        let round = mix(44.0, ROUND, reach(share, 0.25, 1.0));
        Shape {
            rect: [x, y, w, h],
            radius: round.min(w / 2.0).min(h / 2.0),
            shown: part(share, 0.0, 0.1),
            shade: part(share, 0.0, 0.7),
            content: part(share, 0.42, 0.84),
            scale: mix(0.93, 1.0, reach(share, 0.3, 1.0)),
            glyph: 1.0 - part(share, 0.18, 0.5),
            glyph_size: mix(icon, 72.0, part(share, 0.0, 0.5)),
            turn: FRAC_PI_2 * part(share, 0.0, 0.6),
        }
    }
}

/// Brings the windows on their way.
pub fn step(c: &mut Canvas, clock: f64, tx: &mut Tx) -> bool {
    let plays = c.plays(Set::AppWindow);
    let shell = &mut c.app_shell;
    let left = shell.leaving.is_some();
    let settings = (c.app_settings.is_some(), &mut shell.leaving);
    let settings = shell.way.step(settings, plays, clock, tx);
    if left && shell.leaving.is_none() {
        crate::interface::pointers::forget();
    }
    let Fold { way, leaving } = &mut c.export_shell;
    let export = way.step((c.export.is_some(), leaving), plays, clock, tx);
    let Fold { way, leaving } = &mut c.import_shell;
    let import = way.step((c.import.is_some(), leaving), plays, clock, tx);
    let Fold { way, leaving } = &mut c.together_shell;
    let together = (c.together.is_some(), leaving);
    let together = way.step(together, plays, clock, tx);
    settings | export | import | together
}

/// A window of the app over the darkened board.
pub struct Window<'a> {
    pub key: &'static str,
    pub name: &'static str,
    pub way: &'a Way,
    /// Whether it is open, and not folding back.
    pub open: bool,
    /// Where it is once it is out.
    pub rect: [f32; 4],
    pub content: El,
}

impl Window<'_> {
    pub fn view(self, c: &Canvas, (w, h): (f32, f32), a: &Area) -> El {
        let Self { key, way, open, .. } = self;
        let [_, _, width, height] = self.rect;
        let bar = crate::interface::layout::of(c, (w, h)).bar;
        let shape = way.shape(bar.cog_rect(), bar.icon, self.rect);
        let [x, y, now_w, now_h] = shape.rect;
        let shade = |share: f32| a.shade.alpha(share);
        let mut surface = el()
            .key(key)
            .role("dialog")
            .label(self.name)
            .absolute(x, y)
            .size(now_w, now_h)
            .radius(shape.radius)
            .fill(a.paper)
            .shadow(2.0, 6.0, shade(0.3))
            .shadow(30.0, 80.0, shade(0.5))
            .layer_opacity(shape.shown)
            .hit()
            .cursor(dress(Cursor::Default))
            .child(
                el().absolute(0.0, 0.0)
                    .size(now_w, now_h)
                    .clip_rounded(shape.radius)
                    .children(
                        dialog_backdrop::view(c, [width, height], shape.content).map(|picture| {
                            picture.absolute((now_w - width) / 2.0, (now_h - height) / 2.0)
                        }),
                    )
                    .child(
                        self.content
                            .key(format!("{key}-content"))
                            .absolute((now_w - width) / 2.0, (now_h - height) / 2.0)
                            .size(width, height)
                            .scale(shape.scale)
                            .layer_opacity(shape.content),
                    ),
            )
            .child(
                el().absolute(0.0, 0.0)
                    .size(now_w, now_h)
                    .radius(shape.radius)
                    .border(1.0, a.line())
                    .a11y_hidden(),
            );
        if shape.glyph > 0.0 {
            let size = shape.glyph_size;
            surface = surface.child(
                line_icon_w(icons::COG, size, a.ink, size * 0.095)
                    .key(format!("{key}-glyph"))
                    .absolute((now_w - size) / 2.0, (now_h - size) / 2.0)
                    .rotate(shape.turn)
                    .layer_opacity(shape.glyph)
                    .a11y_hidden(),
            );
        }
        if open {
            surface = surface.modal_trap();
        }
        let room = el()
            .key(format!("{key}-room"))
            .absolute(0.0, 0.0)
            .size(w, h)
            // The shell has played its way out by the time this goes.
            .transition(Transition::none())
            // Only paint: the trap is what keeps the pointer and drops from the board.
            .child(
                el().key(format!("{key}-shade"))
                    .absolute(0.0, 0.0)
                    .size(w, h)
                    .fill(shade(0.5 * shape.shade))
                    .a11y_hidden(),
            )
            .child(surface);
        // On its way it is where each frame puts it, and once it leaves the board has the pointer
        // back.
        let on_its_way = way.share > 0.0 && way.share < 1.0 || !open;
        let room = if on_its_way {
            room.instant_changes()
        } else {
            room
        };
        if open { room } else { room.inert() }
    }
}

#[cfg(test)]
mod tests {
    use crate::app_settings::{put, window};
    use super::*;
    use rune::{Env, Runtime};

    fn app() -> Runtime<Canvas> {
        let mut app = Runtime::new(
            Canvas::default(),
            crate::canvas::window_view::view,
            (1200.0, 900.0),
            Env::new(true, 1.0),
        );
        app.poll = Some(crate::canvas::frame_loop::poll);
        run(&mut app, 2);
        app
    }

    fn run(app: &mut Runtime<Canvas>, frames: usize) -> Vec<[f32; 4]> {
        (0..frames)
            .filter_map(|_| {
                app.frame(1.0 / 60.0);
                app.presented("app-settings").map(|(rect, _)| rect)
            })
            .collect()
    }

    #[test]
    fn settings_grow_out_of_the_cogwheel_and_fold_back() {
        let mut app = app();
        app.update(window::open);
        let seen = run(&mut app, 45);
        let bar = crate::interface::layout::of(&app.state, (1200.0, 900.0)).bar;
        assert_eq!(seen[0], bar.cog_rect());
        let full = *seen.last().unwrap();
        assert!(full[2] > 800.0 && full[3] > 600.0, "{full:?}");
        let growing = seen
            .windows(2)
            .all(|w| w[1][2] > w[0][2] - 2.0 && w[1][3] > w[0][3] - 2.0);
        assert!(growing, "{seen:?}");
        assert!(app.presented("toolbar").is_none(), "the bars made way");

        // Turned back halfway, it goes on from where it is, and the board is free at once.
        app.update(window::close);
        let mut seen = run(&mut app, 8);
        assert!(app.state.app_settings.is_none());
        app.update(window::open);
        seen.extend(run(&mut app, 45));
        let steps = seen.windows(2).map(|w| (w[1][2] - w[0][2]).abs());
        assert!(steps.fold(0.0, f32::max) < 200.0, "no jump: {seen:?}");
        assert_eq!(*seen.last().unwrap(), full);
        app.update(window::close);
        run(&mut app, 60);
        assert!(app.presented("app-settings").is_none());
        assert!(app.presented("toolbar").is_some());
    }

    #[test]
    fn export_grows_out_of_the_cogwheel_and_folds_back() {
        let mut app = app();
        app.update(crate::export::open);
        app.frame(1.0 / 60.0);
        let bar = crate::interface::layout::of(&app.state, (1200.0, 900.0)).bar;
        assert_eq!(app.presented("export").unwrap().0, bar.cog_rect());
        run(&mut app, 45);
        let full = app.presented("export").unwrap().0;
        assert!(full[2] > 800.0 && full[3] > 600.0, "{full:?}");
        app.update(crate::export::close);
        assert!(app.state.export.is_none(), "the board is free at once");
        run(&mut app, 4);
        assert!(app.presented("export").is_some(), "it still folds");
        run(&mut app, 60);
        assert!(app.presented("export").is_none());
        assert!(app.state.export_shell.leaving.is_none());
    }

    #[test]
    fn settings_open_on_the_tab_they_were_closed_on() {
        let mut app = app();
        app.update(window::open);
        run(&mut app, 45);
        let (x, y) = app.find("app-tab-Cursor").unwrap();
        app.pointer_down(x, y);
        app.pointer_up(x, y);
        run(&mut app, 2);
        assert!(app.find("app-pointer-roles").is_some(), "the press");
        app.update(window::close);
        run(&mut app, 60);
        app.update(window::open);
        run(&mut app, 45);
        assert_eq!(app.state.app_shell.tab, Tab::Cursor);
        assert!(app.find("app-pointer-roles").is_some());
    }

    #[test]
    fn each_of_the_two_can_be_turned_off() {
        let mut app = app();
        app.update(|c, _| {
            put(c, Set::AppWindow, 0.0);
            put(c, Set::MakeWay, 0.0);
        });
        run(&mut app, 1);
        app.update(window::open);
        let seen = run(&mut app, 2);
        assert!(seen[0][2] > 800.0, "{seen:?}");
        assert!(app.presented("toolbar").is_none());
        app.update(window::close);
        run(&mut app, 1);
        assert!(run(&mut app, 1).is_empty());
        assert!(app.presented("toolbar").is_some());
    }
}
