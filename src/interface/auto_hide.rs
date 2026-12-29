//! What keeps the controls out of the way of the work: the toolbar leaving over its edge while the
//! pointer is elsewhere, and the pages bar and the layers fading while the user draws. Each comes back when it is wanted.
//! In focus mode all of them are gone until the user leaves it, with a button in
//! the corner or Escape.

use crate::app_settings::{self, Set};
use crate::canvas::Canvas;
use crate::interface::layout;
use crate::interface::motion::{Paced, RISE, SETTLE, SETTLED, TUCK};
use crate::interface::menu_parts::{button, tip};
use crate::interface::icons::line_icon;
use crate::interface::surfaces::card;
use crate::tools::{Tool, Work};
use rune::{El, TextStyle, Transition, Tx, el, text};
use std::time::Duration;

/// Seconds of drawing on a page before its bar fades, and the longest rest between two strokes that
/// still counts as drawing on.
const DRAWN: f64 = 5.0;
const REST: f64 = 3.0;

/// The button that leaves focus mode.
const EXIT: &str = "focus-exit";
// Lucide (ISC): minimize.
const SHRINK: [&str; 4] = [
    "M8 3v3a2 2 0 0 1-2 2H3",
    "M21 8h-3a2 2 0 0 1-2-2V3",
    "M3 16h3a2 2 0 0 1 2 2v3",
    "M16 21v-3a2 2 0 0 1 2-2h3",
];

const ENTERED: &str = "Focus mode is on. Press Esc to leave it.";

#[derive(Default)]
pub struct Calm {
    /// Focus mode: only the canvas shows. Every launch starts without it.
    pub focus: bool,
    /// The pointer in the window, as it last moved without a button held on the board.
    pub pointer: Option<[f32; 2]>,
    /// Whether there has been a pointer at all. Nothing hides from someone who has none.
    met: bool,
    /// Since when the pointer has been away from the toolbar, and the tool there was then.
    away: Option<(f64, Tool)>,
    tucked: bool,
    pages: Fade,
    layers: Fade,
    others: Fade,
}

/// What fades while the user draws.
#[derive(Default)]
struct Fade {
    /// When drawing began and last went on, and on which page with which tool.
    drawn: Option<(f64, f64, (usize, Tool))>,
    faded: bool,
}

/// Enters or leaves focus mode.
pub fn focus(c: &mut Canvas, on: bool, tx: &mut Tx) {
    c.refit(|c| c.calm.focus = on);
    // Out of it the toolbar is there at once, wherever the pointer is.
    c.calm.tucked = false;
    c.calm.away = None;
    if on {
        // The handles around what is selected are not the canvas either.
        c.selection.clear();
        c.say(crate::interface::i18n::label(ENTERED));
        // The menu gave the keyboard to its button, which goes away.
        if tx.focus_visible() {
            tx.focus(crate::file::prompts::BUTTON, false);
        }
    } else {
        tx.blur();
        if c.said() == Some(crate::interface::i18n::label(ENTERED)) {
            c.dismiss_notice();
        }
    }
}

/// Decides what is out of the way now, and asks to be woken when that will change.
pub fn step(c: &mut Canvas, clock: f64, tx: &mut Tx) -> bool {
    c.calm.met |= c.calm.pointer.is_some();
    let now = |c: &Canvas| {
        let calm = &c.calm;
        let faded = [&calm.pages, &calm.layers, &calm.others].map(|fade| fade.faded);
        (calm.tucked, faded)
    };
    let was = now(c);
    tuck(c, clock, tx);
    fade(c, clock, tx);
    let changed = was != now(c);
    if changed {
        // What no input caused lands at once unless it asks to move.
        tx.animated();
    }
    changed
}

/// Where the button that leaves focus mode is: in the corner, or under the window's buttons there.
pub fn exit_rect() -> [f32; 4] {
    let y = if layout::buttons_left() {
        layout::UNDER
    } else {
        14.0
    };
    [14.0, y, 158.0, 38.0]
}

/// The one control there is in focus mode.
pub fn exit(c: &Canvas) -> El {
    let t = c.theme();
    let [x, y, w, h] = exit_rect();
    let button = button(EXIT, tr!("calm.exit_focus_mode"), t, |c, tx| {
        c.finish_work();
        focus(c, false, tx);
    })
    .press_on_return()
    .size(w, h)
    .radius(h / 2.0)
    .press_scale(0.97)
    .gap(8.0)
    .child(line_icon(&SHRINK, 16.0, t.icon))
    .child(
        text(tr!("calm.exit_focus_mode"))
            .font(TextStyle::new(13.0, 520.0))
            .color(t.ink),
    );
    card("focus-exit-card", [w, h], h / 2.0, t)
        .absolute(x, y)
        .transition(Transition::opacity().paced(SETTLE, SETTLED))
        .child(tip(button, tr!("calm.exit_focus_mode"), vec!["Esc".into()]))
}

fn tuck(c: &mut Canvas, clock: f64, tx: &mut Tx) {
    if c.calm.focus {
        return;
    }
    // A stroke that runs past the bar's place does not call it up under the pen.
    if c.calm.tucked && !c.work.is_none() {
        return;
    }
    let after = app_settings::get(Set::HideAfter);
    let tool = c.picked();
    let wanted = !app_settings::on(Set::HideTools)
        || !c.calm.met
        || c.settings.is_some()
        || c.stock.is_open()
        || c.app_settings.is_some()
        || c.export.is_some()
        || c.import.is_some()
        || c.together.is_some()
        || c.file.menu
        || c.dock.open
        // A button that was merely clicked does not hold it.
        || tx.focus_within("toolbar-surface") && tx.focus_visible()
        || c.calm
            .pointer
            .is_some_and(|at| layout::of(c, c.viewport()).near_bar(at, c.viewport()));
    // A tool picked by its key shows for as long.
    let since = c.calm.away.filter(|(_, had)| *had == tool);
    if wanted || since.is_none() {
        c.calm.away = (!wanted).then_some((clock, tool));
        c.calm.tucked = false;
        if !wanted {
            tx.wake_after(Duration::from_secs_f64(after));
        }
    } else if let Some((since, _)) = since
        && !c.calm.tucked
    {
        let left = after - (clock - since);
        c.calm.tucked = left <= 0.0;
        if left > 0.0 {
            tx.wake_after(Duration::from_secs_f64(left));
        }
    }
}

fn fade(c: &mut Canvas, clock: f64, tx: &mut Tx) {
    let place = (c.active_page_id(), c.picked());
    let drawing = matches!(c.work, Work::Pencil(_) | Work::Erase(_) | Work::Shape(_));
    let viewport = c.viewport();
    let stays = !app_settings::on(Set::FadePages) || c.settings.is_some() || c.stock.is_open();
    let at = c.calm.pointer.filter(|_| !drawing);
    let pages = stays
        || c.sidebar.is_open()
        || tx.focus_within("pages")
        || at.is_some_and(|at| layout::of(c, viewport).pages.near(at, viewport));
    // Unlike the list of pages, the layers are open all the time, so that keeps nothing in sight.
    let layers = stays
        || c.layers.busy()
        || tx.focus_within("layers") && tx.focus_visible()
        || at.is_some_and(|[x, y]| {
            crate::pages::layers::panel::placement::spot(c, viewport).is_some_and(|spot| {
                let [l, t, w, h] = spot.rect;
                let near = layout::NEAR_PAGES;
                layout::overlap(
                    [x, y, 0.0, 0.0],
                    [l - near, t - near, w + 2.0 * near, h + 2.0 * near],
                )
            })
        });
    c.calm.pages.step(pages, drawing, place, clock, tx);
    c.calm.layers.step(layers, drawing, place, clock, tx);
    let alone = c.session.is_none();
    c.calm
        .others
        .step(stays || alone, drawing, place, clock, tx);
}

impl Fade {
    fn step(&mut self, wanted: bool, drawing: bool, place: (usize, Tool), clock: f64, tx: &mut Tx) {
        let same = self.drawn.filter(|(_, _, had)| *had == place);
        if wanted || same.is_none() {
            self.faded = false;
            self.drawn = (!wanted && drawing).then_some((clock, clock, place));
            if self.drawn.is_some() {
                tx.wake_after(Duration::from_secs_f64(DRAWN));
            }
            return;
        }
        let Some((since, last, _)) = &mut self.drawn else {
            return;
        };
        // Once faded it stays so until it is wanted: coming back between strokes would only
        // distract.
        if self.faded {
            return;
        }
        if drawing {
            *last = clock;
        } else if clock - *last > REST {
            self.drawn = None;
            return;
        }
        let left = DRAWN - (clock - *since);
        self.faded = left <= 0.0;
        if left > 0.0 {
            tx.wake_after(Duration::from_secs_f64(left));
        }
    }

    fn clear(&self) -> f32 {
        if self.faded {
            (app_settings::get(Set::FadeTo) / 100.0) as f32
        } else {
            1.0
        }
    }
}

/// The toolbar, over its edge of the window while it is out of the way. It is still there for the
/// keyboard, which brings it back.
pub fn tools(c: &Canvas, (w, h): (f32, f32), bar: El) -> El {
    let places = layout::of(c, (w, h));
    let (by, motion) = if c.calm.tucked {
        // Its shadow and a tool that stands over it go too.
        (places.reach((w, h)) + 40.0, TUCK)
    } else {
        (0.0, RISE)
    };
    let [x, y] = places.bar.edge.out();
    el().key("tools-place")
        .absolute(0.0, 0.0)
        .size(w, h)
        .offset(x * by, y * by)
        .offset_motion(motion)
        .child(bar)
}

/// How clear the pages bar is.
pub fn pages(c: &Canvas) -> f32 {
    c.calm.pages.clear()
}

/// How clear the layers are.
pub fn layers(c: &Canvas) -> f32 {
    c.calm.layers.clear()
}

/// How clear the pointers of the others are.
pub fn others(c: &Canvas) -> f32 {
    c.calm.others.clear()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime};

    const SIZE: (f32, f32) = (1200.0, 800.0);

    fn app() -> Runtime<Canvas> {
        let mut app = Runtime::new(
            Canvas::default(),
            crate::canvas::window_view::view,
            SIZE,
            Env::new(true, 1.0),
        );
        app.poll = Some(crate::canvas::frame_loop::poll);
        app.update(|c, _| {
            app_settings::put(c, Set::HideTools, 1.0);
            app_settings::put(c, Set::FadePages, 1.0);
        });
        // As in a real window, where what no input caused lands at once.
        app.core_mut().enable_motion_needs_cause();
        run(&mut app, 0.5);
        app
    }

    fn run(app: &mut Runtime<Canvas>, seconds: f64) {
        for _ in 0..(seconds * 30.0).round() as usize {
            app.frame(1.0 / 30.0);
        }
    }

    fn bar(app: &Runtime<Canvas>) -> f32 {
        app.presented("toolbar-surface").unwrap().0[1]
    }

    fn stroke(app: &mut Runtime<Canvas>, to: [f32; 2]) {
        app.pointer_down(600.0, 300.0);
        app.frame(1.0 / 30.0);
        app.pointer_move(to[0], to[1]);
        app.frame(1.0 / 30.0);
    }

    #[test]
    fn the_toolbar_goes_down_and_comes_back_to_the_pointer() {
        let mut app = app();
        let rest = bar(&app);
        run(&mut app, 4.0);
        assert_eq!(bar(&app), rest, "nobody has moved a pointer yet");
        app.pointer_move(600.0, 300.0);
        run(&mut app, 3.7);
        assert_eq!(bar(&app), rest);
        run(&mut app, 1.5);
        assert!(bar(&app) > SIZE.1, "{}", bar(&app));

        // Drawing down there does not call it, coming there does.
        stroke(&mut app, [620.0, 780.0]);
        run(&mut app, 0.5);
        assert!(bar(&app) > SIZE.1);
        app.pointer_up(620.0, 780.0);
        app.pointer_move(620.0, 781.0);
        run(&mut app, 1.5);
        assert!((bar(&app) - rest).abs() < 0.5);
        run(&mut app, 6.0);
        assert!((bar(&app) - rest).abs() < 0.5, "it stays under the pointer");

        // Another tool shows for a moment.
        app.pointer_move(600.0, 300.0);
        run(&mut app, 6.0);
        app.update(|c, _| c.set_tool(Tool::Eraser));
        run(&mut app, 3.0);
        assert!((bar(&app) - rest).abs() < 0.5);
        run(&mut app, 2.0);
        assert!(bar(&app) > SIZE.1);
        app.update(|c, _| app_settings::put(c, Set::HideTools, 0.0));
        run(&mut app, 1.5);
        assert!((bar(&app) - rest).abs() < 0.5);
    }

    #[test]
    fn the_pages_bar_fades_while_drawing_on_one_page() {
        let mut app = app();
        let clear = |app: &Runtime<Canvas>| pages(&app.state);
        for i in 0..6 {
            stroke(&mut app, [700.0, 320.0 + i as f32]);
            app.pointer_up(700.0, 320.0 + i as f32);
            assert_eq!(clear(&app), 1.0, "stroke {i}");
            run(&mut app, 0.8);
        }
        run(&mut app, 1.0);
        assert_eq!(clear(&app), 0.6);
        run(&mut app, 8.0);
        assert_eq!(clear(&app), 0.6, "it does not flicker between strokes");
        app.pointer_move(60.0, 60.0);
        run(&mut app, 0.2);
        assert_eq!(clear(&app), 1.0);

        // One stroke and a long rest is not drawing.
        stroke(&mut app, [700.0, 400.0]);
        app.pointer_up(700.0, 400.0);
        run(&mut app, 8.0);
        assert_eq!(clear(&app), 1.0);
    }

    #[test]
    fn focus_mode_leaves_only_the_canvas_until_escape() {
        let mut app = app();
        app.hooks.on_key_capture = Some(crate::commands::shortcuts::press);
        app.update(|c, _| app_settings::put(c, Set::WindowButtons, 1.0));
        let buttons = |app: &Runtime<Canvas>| {
            let row = app.presented("window-controls").unwrap().0;
            let all = app.elements();
            let row = all.iter().find(|e| e.key.is_none() && e.rect == row);
            row.unwrap().opacity
        };
        let press = |app: &mut Runtime<Canvas>, key| {
            app.key(rune::KeyEvent {
                key,
                mods: Default::default(),
            });
            run(app, 1.0);
        };
        app.pointer_move(600.0, 300.0);
        run(&mut app, 1.0);
        assert!(buttons(&app) > 0.4, "they always show");
        // By keys alone, which leaves none of the buttons in focus.
        app.update(|_, tx| tx.focus(crate::file::prompts::BUTTON, true));
        use rune::Key::{Down, Enter, Right, Up};
        for key in [Enter, Down, Right, Up] {
            press(&mut app, key);
        }
        assert_eq!(app.presented_focus_key(), Some("menu-focus"));
        press(&mut app, rune::Key::Enter);
        assert!(app.state.calm.focus && app.state.said() == Some(crate::interface::i18n::label(ENTERED)));
        for key in ["toolbar-surface", "pages", "app-menu"] {
            assert!(app.presented(key).is_none(), "{key}");
        }
        assert!(app.presented("said").is_some());
        assert!(buttons(&app) < 0.02);
        app.pointer_move(600.0, 4.0);
        run(&mut app, 1.0);
        assert!(buttons(&app) > 0.4, "the top edge brings them back");

        app.pointer_move(600.0, 300.0);
        press(&mut app, rune::Key::Escape);
        assert!(!app.state.calm.focus && app.state.said().is_none());
        assert!(bar(&app) < SIZE.1 - 40.0 && app.presented("pages").is_some());
        assert!(buttons(&app) > 0.4);
    }

    #[test]
    fn a_button_in_the_corner_leaves_focus_mode() {
        for left in [0.0, 1.0] {
            let mut app = app();
            app.update(|c, _| app_settings::put(c, Set::ButtonsAt, left));
            // The toolbar was away before.
            app.pointer_move(600.0, 300.0);
            run(&mut app, 6.0);
            assert!(bar(&app) >= SIZE.1 && app.presented(EXIT).is_none());
            app.update(|c, tx| {
                focus(c, true, tx);
                crate::pages::find::open(c, tx);
            });
            run(&mut app, 1.0);
            let button = app.presented(EXIT).unwrap().0;
            assert!(button[0] < 20.0 && button[1] < 60.0);
            let find = app.presented("find").unwrap().0;
            assert!(!layout::overlap(find, button));
            if left == 1.0 {
                let close = app.presented("window-close").unwrap().0;
                assert!(!layout::overlap(close, button));
            }
            let (x, y) = app.find(EXIT).unwrap();
            app.pointer_down(x, y);
            app.pointer_up(x, y);
            run(&mut app, 1.0);
            assert!(!app.state.calm.focus && app.presented(EXIT).is_none());
            assert!(app.state.objects().is_empty(), "nothing drawn under it");
            assert!(bar(&app) < SIZE.1 - 40.0 && app.presented("pages").is_some());
        }
    }

    #[test]
    fn the_toolbar_still_leaves_after_its_menu_was_used() {
        let mut app = app();
        app.hooks.on_key_capture = Some(crate::commands::shortcuts::press);
        let (x, y) = app.find(crate::file::prompts::BUTTON).unwrap();
        // Put away by a press outside, and by Escape.
        for outside in [true, false] {
            app.pointer_move(x, y);
            run(&mut app, 1.0);
            app.pointer_down(x, y);
            app.pointer_up(x, y);
            app.pointer_move(600.0, 300.0);
            run(&mut app, 6.0);
            assert!(app.state.file.menu && bar(&app) < SIZE.1, "it waits");
            if outside {
                app.pointer_down(600.0, 300.0);
                app.pointer_up(600.0, 300.0);
            } else {
                app.key(rune::KeyEvent {
                    key: rune::Key::Escape,
                    mods: Default::default(),
                });
            }
            run(&mut app, 6.0);
            assert!(!app.state.file.menu && bar(&app) >= SIZE.1, "{outside}");
        }
    }

    #[test]
    fn trace() {
        let mut app = app();
        app.pointer_move(600.0, 300.0);
        run(&mut app, 1.8);
        let mut v = vec![];
        for _ in 0..30 {
            app.frame(1.0 / 60.0);
            v.push((app.state.calm.tucked, bar(&app)));
        }
        println!("DOWN {v:?}");
        run(&mut app, 1.0);
        app.pointer_move(600.0, 795.0);
        let mut v = vec![];
        for _ in 0..30 {
            app.frame(1.0 / 60.0);
            v.push(bar(&app));
        }
        println!("UP {v:?}");
        let (x, y) = app.find("show-pages").unwrap();
        app.pointer_move(x, y);
        app.pointer_down(x, y);
        app.pointer_up(x, y);
        run(&mut app, 1.0);
        println!(
            "FOCUS {:?} visible {:?}",
            app.presented_focus_key(),
            app.elements()
                .iter()
                .filter(|e| e.focused)
                .map(|e| format!("{:?}", e.key))
                .collect::<Vec<_>>()
        );
        app.pointer_move(600.0, 300.0);
        for i in 0..12 {
            stroke(&mut app, [700.0, 320.0 + i as f32]);
            app.pointer_up(700.0, 320.0 + i as f32);
            run(&mut app, 0.8);
        }
        println!(
            "OPEN {} shown {:?}",
            pages(&app.state),
            app.presented("pages").map(|p| p.1)
        );
    }

    #[test]
    fn both_move_gradually() {
        let gradual = |seen: &[f32]| {
            let all = (seen[0] - seen[seen.len() - 1]).abs();
            let most = seen.windows(2).map(|w| (w[1] - w[0]).abs());
            all > 0.0 && most.fold(0.0, f32::max) < all * 0.35
        };
        let mut app = app();
        app.pointer_move(600.0, 300.0);
        app.frame(1.0 / 60.0);
        for back in [false, true] {
            let mut seen = vec![bar(&app)];
            if back {
                app.pointer_move(600.0, 790.0);
            }
            for _ in 0..300 {
                seen.push(bar(&app));
                app.frame(1.0 / 60.0);
            }
            assert!(gradual(&seen), "{seen:?}");
        }

        let shown = |app: &Runtime<Canvas>| app.presented("pages").unwrap().1;
        stroke(&mut app, [700.0, 320.0]);
        let mut seen = vec![1.0];
        for _ in 0..420 {
            seen.push(shown(&app));
            app.frame(1.0 / 60.0);
        }
        assert!(gradual(&seen), "{seen:?}");
        assert!((seen[420] - 0.6).abs() < 0.01, "{seen:?}");
    }
}
