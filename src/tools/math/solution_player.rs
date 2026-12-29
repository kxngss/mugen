//! Solves a formula on the board, where it is, one step after the other. Until something is chosen at
//! the end, the board itself is as it was.

use super::solution_animation::{Show, anchor};
use super::{GAP, choice};
use crate::app_settings::{self, Set};
use crate::canvas::{Canvas, WAKE};
use crate::formats::scene::{Matrix, P, Path};
use crate::interface::icons;
use crate::interface::motion::{self, Paced, SETTLE, SETTLED};
use crate::interface::panel_controls::{CLOSE, icon_button, label, off, pressable};
use crate::interface::surfaces::card;
use crate::interface::theme::{STEP_DARK, STEP_LIGHT};
use crate::math::solver::{self, Line, Solution, Style, Task};
use crate::object::frame::Frame;
use crate::object::math::{Look, MathBody, Style as Room, cut, lit, set};
use crate::object::{Body, Object};
use crate::tools::Tool;
use rune::{
    Color, El, InlineBox, ScrollSpec, Shape, TextStyle, Transition, Tx, col, el, row, text,
};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Duration;

/// Seconds to read what happens before anything moves, and those the move takes.
const LEAD: f64 = 0.9;
const MOVE: f64 = 2.0;
const WIDTH: f32 = 380.0;
const PAD: f32 = 12.0;
const HEADER: f32 = 38.0;
const FOOTER: f32 = 46.0;
/// Height of the words in between, with explanations and without.
const WORDS: [f32; 2] = [96.0, 136.0];
const SPEEDS: [f64; 5] = [0.5, 1.0, 1.5, 2.0, 3.0];

// Lucide (ISC): skip-back, play, pause, skip-forward.
const BACK: icons::Icon = &["M19 20 9 12l10-8zM5 19V5"];
const PLAY: icons::Icon = &["M6 3l14 9-14 9z"];
const PAUSE: icons::Icon = &["M7 4h3v16H7zM14 4h3v16h-3z"];
const NEXT: icons::Icon = &["M5 4l10 8-10 8zM19 5v14"];

/// A formula that is being solved.
pub struct Solving {
    object: Arc<Object>,
    page: usize,
    task: Task,
    coming: Option<Receiver<Result<Ready, String>>>,
    ready: Option<Ready>,
    /// The step that shows. After the last one comes the choice of what to do with the answer.
    step: usize,
    /// Seconds in this step, and the clock they were counted by.
    clock: f64,
    last: Option<f64>,
    /// Whether it goes on to the next step by itself.
    playing: bool,
}

struct Ready {
    solution: Solution,
    show: Show,
    /// The place that stays still, from the middle of the formula's frame.
    home: P,
}

/// What becomes of the answer.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Goes {
    Replace,
    Below,
    All,
}

pub fn style() -> Style {
    Style::ALL[app_settings::pick(Set::SolveStyle)]
}

/// Starts to solve a formula. It is worked out away from the window.
pub fn start(c: &mut Canvas, object: &Arc<Object>, task: Task, tx: &mut Tx) {
    let Body::Math(body) = &object.body else {
        return;
    };
    c.finish_work();
    c.settle_tools();
    c.dock.close();
    c.set_tool(Tool::Select);
    // Its handles would stay where the formula is not.
    c.selection.clear();
    let (send, coming) = channel();
    let (body, style, own) = (body.clone(), style(), task.clone());
    let work = move || {
        let _ = send.send(ready(&body, &own, style));
        if let Some(wake) = WAKE.get() {
            wake();
        }
    };
    if std::thread::Builder::new()
        .name("solve".into())
        .spawn(work)
        .is_err()
    {
        return c.say(tr!("tools.math.player.there_is_no_room_to_solve_this"));
    }
    c.math.solving = Some(Solving {
        object: object.clone(),
        page: c.active_page_id(),
        task,
        coming: Some(coming),
        ready: None,
        step: 0,
        clock: 0.0,
        last: None,
        playing: app_settings::on(Set::SolvePlays),
    });
    tx.focus_when_shown("solve-play", tx.focus_visible());
}

fn ready(body: &MathBody, task: &Task, style: Style) -> Result<Ready, String> {
    let solution = solver::solve(&body.source, task, style)?;
    let wrong = |_| tr!("tools.math.player.i_can_t_draw_one_of_the").to_owned();
    let mut sets = vec![body.set()];
    for step in &solution.steps {
        let set = lit(&step.after.tex, &[], &body.look, &body.highlights);
        sets.push(set.map_err(wrong)?);
    }
    Ok(Ready {
        show: Show::new(&solution.steps, &sets),
        home: held(body),
        solution,
    })
}

/// The place in a formula that stays still, from the middle of its frame.
fn held(body: &MathBody) -> P {
    let set = body.set();
    let at = anchor(&set);
    [0, 1].map(|i| (at[i] - set.size[i] / 2.0) * body.look.size)
}

/// Ends it, and leaves everything as it was. Tells whether there was anything to end.
pub fn close(c: &mut Canvas) -> bool {
    let Some(solving) = c.math.solving.take() else {
        return false;
    };
    let id = solving.object.id;
    let there = |o: &Arc<Object>| o.id == id && c.reaches(o);
    if c.selection.is_empty() && c.tool() == Tool::Select && c.objects().iter().any(there) {
        c.selection = vec![id];
    }
    true
}

/// Whether an object moves over the board instead of lying on it.
pub fn hides(c: &Canvas, object: &Object) -> bool {
    let solving = c.math.solving.as_ref().filter(|s| s.ready.is_some());
    solving.is_some_and(|s| s.object.id == object.id && s.page == c.active_page_id())
}

/// Whether steps appear at once.
fn still(c: &Canvas) -> bool {
    c.reduced_motion() || !motion::any()
}

impl Solving {
    fn count(&self) -> usize {
        self.ready
            .as_ref()
            .map_or(0, |ready| ready.solution.steps.len())
    }

    fn done(&self) -> bool {
        self.ready.is_some() && self.step >= self.count()
    }

    fn enter(&mut self, step: usize) {
        self.step = step.min(self.count());
        self.clock = 0.0;
        self.last = None;
    }

    /// Seconds a step stays once everything has moved.
    fn reading(&self) -> f64 {
        let step = self
            .ready
            .as_ref()
            .and_then(|r| r.solution.steps.get(self.step));
        let long = step.map_or(0, |step| {
            let why = if app_settings::on(Set::SolveWhy) {
                step.why.len()
            } else {
                0
            };
            step.what.len() + why
        });
        (long as f64 * 0.045 - MOVE).max(1.5)
    }
}

/// Runs each frame: takes in what was worked out, and moves on.
pub fn poll(c: &mut Canvas, clock: f64, tx: &mut Tx) -> bool {
    let still = still(c);
    let page = c.active_page_id();
    let Some(mut solving) = c.math.solving.take() else {
        return false;
    };
    // Changed, deleted or undone meanwhile, here or by somebody else.
    let own = |o: &&Arc<Object>| o.id == solving.object.id;
    let now = c.objects().iter().find(own);
    if solving.page != page || now.is_none_or(|now| now.rev != solving.object.rev) {
        return true;
    }
    if let Some(coming) = &solving.coming {
        let answer = match coming.try_recv() {
            Ok(answer) => answer,
            Err(TryRecvError::Empty) => {
                c.math.solving = Some(solving);
                return false;
            }
            Err(TryRecvError::Disconnected) => {
                Err(tr!("tools.math.player.something_went_wrong_while_solving").into())
            }
        };
        solving.coming = None;
        match answer {
            Ok(ready) => solving.ready = Some(ready),
            Err(why) => {
                c.math.solving = Some(solving);
                close(c);
                c.say(why.replace('$', ""));
                return true;
            }
        }
    }
    let moving = !still && solving.clock < LEAD + MOVE;
    if solving.done() || !(moving || solving.playing || still && solving.clock == 0.0) {
        solving.last = None;
        c.math.solving = Some(solving);
        return false;
    }
    let since = clock - solving.last.replace(clock).unwrap_or(clock);
    // A stall while something moves does not make it leap.
    let since = if moving { since.min(0.1) } else { since };
    let rate = app_settings::get(Set::SolveSpeed) * motion::rate();
    solving.clock += since * rate;
    if still && solving.clock < LEAD + MOVE {
        solving.clock = LEAD + MOVE;
    }
    let left = LEAD + MOVE + solving.reading() + if still { LEAD + MOVE } else { 0.0 };
    let left = left - solving.clock;
    if solving.playing && left <= 0.0 {
        solving.enter(solving.step + 1);
        tx.wake_after(Duration::ZERO);
    } else if moving {
        tx.wake_after(Duration::ZERO);
    } else if solving.playing {
        tx.wake_after(Duration::from_secs_f64(left / rate));
    }
    c.math.solving = Some(solving);
    true
}

fn go(c: &mut Canvas, by: isize) {
    if let Some(solving) = &mut c.math.solving {
        solving.playing = false;
        solving.enter(solving.step.saturating_add_signed(by));
    }
}

fn play(c: &mut Canvas) {
    if let Some(solving) = &mut c.math.solving {
        solving.playing = !solving.playing || solving.done();
        solving.last = None;
        if solving.done() {
            solving.enter(0);
        }
    }
}

/// From the size of its letters, around the place that stays still, to the window.
fn place(c: &Canvas, object: &Object, body: &MathBody, home: P) -> Matrix {
    let view = c.board_view();
    let frame = Frame {
        flip: [false; 2],
        ..object.frame
    };
    Matrix::moved(view.origin)
        .after(&Matrix::scaled([view.zoom; 2]))
        .after(&Matrix::of(&frame))
        .after(&Matrix::moved(home))
        .after(&Matrix::scaled([body.look.size; 2]))
}

/// The formula on its way to the answer, as large as the window.
pub fn scene(c: &Canvas) -> Option<El> {
    let solving = c.math.solving.as_ref()?;
    let ready = solving.ready.as_ref()?;
    let Body::Math(body) = &solving.object.body else {
        return None;
    };
    let t = c.theme();
    let place = place(c, &solving.object, body, ready.home);
    let page = c.paper().ink(t);
    let tints = if page.luminance() > 0.35 {
        STEP_DARK
    } else {
        STEP_LIGHT
    };
    let mut shape = Shape::new();
    let look = &body.look;
    if look.fill_opacity > 0.0 {
        let pad = look.padding / look.size;
        let [l, top, r, b] = ready.show.rect;
        let back = Path::rect([l - pad, top - pad, r + pad, b + pad]);
        let unit = Matrix::scaled([1.0 / crate::object::math::UNITS; 2]);
        let to = place.after(&unit).0.map(|v| v as f32);
        let fill = look.fill.map_or(page, Color::srgb);
        shape = shape.fill_area(
            &cut(&back, place.scale()).transformed(to),
            fill.alpha((look.fill_opacity / 100.0) as f32),
        );
    }
    let (step, share) = if solving.done() {
        (solving.step.checked_sub(1)?, 1.0)
    } else {
        (
            solving.step,
            ((solving.clock - LEAD) / MOVE).clamp(0.0, 1.0),
        )
    };
    let shape = ready.show.paint(
        shape,
        step,
        share,
        &place,
        look.ink(page),
        tints.map(Color::srgb),
    );
    Some(
        el().absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .opacity((look.opacity / 100.0) as f32)
            .instant_changes()
            .shape(shape),
    )
}

/// A sentence whose parts between `$` are math.
pub fn spoken(words: &str, style: TextStyle, size: f32, color: Color) -> El {
    let look = Look {
        style: Room::Inline,
        ..Look::default()
    };
    let mut plain = String::new();
    let mut read = String::new();
    let mut boxes = Vec::new();
    for (i, part) in words.split('$').enumerate() {
        read.push_str(part);
        match (i % 2 == 1).then(|| set(part, &[], &look)) {
            Some(Ok(set)) => {
                let tall = f64::from(size) * 1.08;
                let [w, h] = set.size.map(|v| (v * tall) as f32);
                let drawn = set.paint(Shape::new(), &Matrix::scaled([tall; 2]), color);
                let slot = InlineBox::new(w, h).baseline((set.base * tall) as f32);
                boxes.push((plain.len(), slot, el().shape(drawn).a11y_hidden()));
            }
            _ => plain.push_str(part),
        }
    }
    let line = text(plain).font(style).color(color).wrap().label(read);
    (boxes.into_iter()).fold(line, |line, (at, slot, math)| line.inline(at, slot, math))
}

/// The player, clear of the formula and of the bars.
pub fn view(c: &Canvas, window: (f32, f32)) -> Option<El> {
    let solving = c.math.solving.as_ref()?;
    let ready = solving.ready.as_ref()?;
    let Body::Math(body) = &solving.object.body else {
        return None;
    };
    let t = c.theme();
    let explains = app_settings::on(Set::SolveWhy);
    let width = WIDTH.min(window.0 - 2.0 * GAP);
    let words = WORDS[usize::from(explains)];
    let size = [width, HEADER + words + FOOTER];
    let place = place(c, &solving.object, body, ready.home);
    let [l, top, r, b] = ready.show.rect;
    let corners = [[l, top], [r, top], [r, b], [l, b]].map(|corner| place.at(corner));
    let [l, top, r, b] = crate::object::frame::around(corners)?.map(|v| v as f32);
    let want = [(l + r - size[0]) / 2.0, b + GAP, size[0], size[1]];
    let taken = Some([l, top, r - l, b - top]);
    let [x, y] = crate::interface::layout::clear_of(c, want, taken, GAP, window);

    let inner = width - 2.0 * PAD;
    let bold = TextStyle::new(13.5, 580.0);
    let calm = TextStyle::new(12.5, 460.0);
    let count = solving.count();
    let done = solving.done();
    let mut said = col().w(inner).gap(5.0);
    if done {
        let solution = &ready.solution;
        said = said.children(solution.answer.as_ref().map(|answer| {
            spoken(
                &tr!("tools.math.player.answer_name", name = answer.tex),
                bold.clone(),
                13.5,
                t.ink,
            )
        }));
        said = said.children(
            solution
                .note
                .as_ref()
                .map(|note| spoken(note, calm.clone(), 12.5, t.readout)),
        );
    } else {
        let step = &ready.solution.steps[solving.step];
        said = said.child(spoken(&step.what, bold, 13.5, t.ink));
        said = said.children(explains.then(|| spoken(&step.why, calm, 12.5, t.readout)));
    }
    let lines = col()
        .key(format!("solve-words-{}", solving.step))
        .w(inner)
        .grow(1.0)
        .shrink()
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .scroll_edge_fade(12.0)
        .child(said.role("status"));
    let answer = ready.solution.answer.is_some();
    let locked = solving.object.locked;
    let choices = done.then(|| {
        row()
            .h(36.0)
            .gap(6.0)
            .items_center()
            .children(answer.then(|| {
                let button = choice(
                    "solve-replace",
                    tr!("file.view.replace"),
                    !locked,
                    t,
                    |c, _| {
                        choose(c, Goes::Replace);
                    },
                );
                off(button, locked)
            }))
            .children(answer.then(|| {
                choice(
                    "solve-below",
                    tr!("tools.math.player.put_below"),
                    locked,
                    t,
                    |c, _| choose(c, Goes::Below),
                )
            }))
            .child(choice(
                "solve-all",
                tr!("tools.math.player.put_all_steps"),
                !answer,
                t,
                |c, _| {
                    choose(c, Goes::All);
                },
            ))
            .child(el().grow(1.0))
            .child(choice(
                "solve-close",
                tr!("common.close"),
                false,
                t,
                |c, _| {
                    close(c);
                },
            ))
    });
    let speed = app_settings::get(Set::SolveSpeed);
    let button = |key: &'static str, name: &'static str, icon, press: fn(&mut Canvas)| {
        icon_button(key, name, icon, 30.0, t, move |c, _| press(c)).radius(8.0)
    };
    let (play_name, play_icon) = if solving.playing && !done {
        (tr!("tools.math.player.pause"), PAUSE)
    } else {
        (tr!("settings.rows.play"), PLAY)
    };
    let controls = row()
        .w(inner)
        .h(FOOTER)
        .gap(2.0)
        .items_center()
        .child(off(
            button("solve-back", tr!("tools.math.player.back"), BACK, |c| {
                go(c, -1)
            }),
            solving.step == 0,
        ))
        .child(button("solve-play", play_name, play_icon, play))
        .child(off(
            button("solve-next", tr!("tools.math.player.next"), NEXT, |c| {
                go(c, 1)
            }),
            done,
        ))
        .child(
            label(
                tr!(
                    "tools.math.player.step_current_of_count",
                    current = (solving.step + 1).min(count),
                    count = count
                ),
                12.5,
                t.quiet,
            )
            .ml(8.0)
            .grow(1.0),
        )
        .child(
            pressable(
                "solve-speed",
                tr!("tools.math.player.speed_speed", speed = speed),
                t,
                |c, _| faster(c),
            )
            .h(28.0)
            .px(9.0)
            .radius(8.0)
            .help(tr!("settings.speed"))
            .child(label(format!("{speed}×"), 12.5, t.ink)),
        );
    let header = row()
        .w(inner)
        .h(HEADER)
        .items_center()
        .child(
            text(solving.task.name())
                .font(TextStyle::new(12.5, 540.0))
                .color(t.quiet)
                .role("heading")
                .grow(1.0),
        )
        .child(
            icon_button("solve-end", tr!("common.close"), CLOSE, 28.0, t, |c, _| {
                close(c);
            })
            .radius(8.0),
        );
    Some(
        card("solve-player", size, 14.0, t)
            .role("region")
            .label(tr!("tools.math.player.solution"))
            .absolute(x, y)
            .instant_changes()
            .transition(Transition::opacity().paced(SETTLE, SETTLED))
            .child(
                col()
                    .absolute(PAD, 0.0)
                    .w(inner)
                    .child(header)
                    .child(col().w(inner).h(words).child(lines).children(choices))
                    .child(controls),
            ),
    )
}

/// The next speed, and the slowest one after the fastest.
fn faster(c: &mut Canvas) {
    let now = app_settings::get(Set::SolveSpeed);
    let next = SPEEDS.into_iter().find(|speed| *speed > now);
    app_settings::put(c, Set::SolveSpeed, next.unwrap_or(SPEEDS[0]));
}

/// The formula with another line in it, so that what stays still does so on the board as well.
/// `top` is where it begins, from the middle of the old frame, or nothing to stay on its line.
fn written(object: &Object, body: &MathBody, line: &Line, top: Option<f64>) -> (Frame, MathBody) {
    let next = body.rewritten(&line.tex, &[]);
    let still = Frame {
        flip: [false; 2],
        ..object.frame
    };
    let mut frame = next.fit(&still);
    let (old, new) = (held(body), held(&next));
    let y = match top {
        Some(top) => top + frame.size[1] / 2.0,
        None => old[1] - new[1],
    };
    frame.center = still.to_world([old[0] - new[0], y]);
    (frame, next)
}

/// Puts the answer on the board, as one step to undo.
fn choose(c: &mut Canvas, goes: Goes) {
    let Some(solving) = &c.math.solving else {
        return;
    };
    let object = solving.object.clone();
    let (Body::Math(body), Some(ready)) = (&object.body, &solving.ready) else {
        return;
    };
    let answer = ready.solution.answer.clone();
    let steps = ready.solution.steps.iter().map(|step| step.after.clone());
    let lines: Vec<Line> = match goes {
        Goes::All => steps.collect(),
        _ => answer.into_iter().collect(),
    };
    if lines.is_empty() || goes == Goes::Replace && object.locked || crate::together::barred(c) {
        return;
    }
    if !c.reaches(&object) {
        return c.say(tr!("tools.math.graph.the_layer_of_this_formula_is_locked"));
    }
    let mut list = c.objects().to_vec();
    let Some(at) = list.iter().position(|o| o.id == object.id) else {
        return;
    };
    let mut chosen = Vec::new();
    if goes == Goes::Replace {
        let (frame, next) = written(&object, body, &lines[0], None);
        list[at] = object.with(|o| {
            o.frame = frame;
            o.body = Body::Math(next);
        });
        chosen.push(object.id);
    } else {
        let gap = body.look.size * 0.15;
        let mut bottom = object.frame.size[1] / 2.0;
        for (i, line) in lines.iter().enumerate() {
            let (frame, next) = written(&object, body, line, Some(bottom + gap));
            bottom += gap + frame.size[1];
            let mut new = Object::new(frame, Body::Math(next));
            new.layer = object.layer;
            chosen.push(new.id);
            list.insert(at + 1 + i, Arc::new(new));
        }
    }
    c.math.solving = None;
    c.commit_objects(list);
    c.set_tool(Tool::Select);
    c.selection = chosen;
}

#[cfg(test)]
mod tests {
    use super::super::tests::{app, key, sources, wait};
    use super::*;
    use crate::object::math::Highlight;
    use crate::tools::Source;
    use rune::{Key, Mods, Runtime};

    /// A board with one formula, solved to the end.
    fn solved(source: &str, locked: bool) -> Runtime<Canvas> {
        let mut app = app(Source::Trace);
        app.update(|c, tx| {
            let mut body = MathBody::new(source, &[], Look::default());
            body.highlights = vec![Highlight {
                letter: "x".into(),
                color: 0xc94f4a,
            }];
            let frame = body.fit(&Frame::around([200.0, 200.0, 300.0, 240.0]));
            let mut object = Object::new(frame, Body::Math(body));
            object.locked = locked;
            let object = Arc::new(object);
            c.commit_objects(vec![object.clone()]);
            start(c, &object, Task::Solve("x".into()), tx);
        });
        for _ in 0..200 {
            wait(&mut app, 0.05);
            if app
                .state
                .math
                .solving
                .as_ref()
                .is_some_and(|s| s.ready.is_some())
            {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        app.update(|c, _| go(c, 100));
        wait(&mut app, 0.1);
        app
    }

    #[test]
    fn nothing_changes_until_something_is_chosen() {
        let mut app = solved("3x+5=20", false);
        let before = app.state.stamp();
        app.update(|c, _| go(c, -2));
        wait(&mut app, 4.0);
        assert_eq!(sources(&app.state), ["3x+5=20"]);
        assert_eq!(app.state.stamp(), before);
        assert!(app.find("solve-player").is_some());
        key(&mut app, Key::Escape, Mods::NONE);
        assert!(app.state.math.solving.is_none());
        assert_eq!(app.state.stamp(), before);
    }

    #[test]
    fn each_choice_is_one_step_that_undo_takes_back() {
        for (goes, after) in [
            (Goes::Replace, &["x=5"][..]),
            (Goes::Below, &["3x+5=20", "x=5"]),
            (
                Goes::All,
                &["3x+5=20", "3x=20-5", "3x=15", r"x=\frac{15}{3}", "x=5"],
            ),
        ] {
            let mut app = solved("3x+5=20", false);
            app.update(|c, _| choose(c, goes));
            assert_eq!(sources(&app.state), after, "{goes:?}");
            assert!(app.state.math.solving.is_none());
            // The equals signs stand under each other, and the colour goes along.
            let signs = app.state.objects().iter().map(|o| {
                let Body::Math(body) = &o.body else { panic!() };
                assert_eq!(body.highlights.len(), 1);
                o.frame.to_world(held(body))[0]
            });
            let signs: Vec<f64> = signs.collect();
            assert!(
                signs.iter().all(|x| (x - signs[0]).abs() < 1e-6),
                "{signs:?}"
            );
            app.update(|c, _| c.undo());
            assert_eq!(sources(&app.state), ["3x+5=20"], "{goes:?}");
            app.update(|c, _| c.redo());
            assert_eq!(sources(&app.state), after, "{goes:?}");
        }
    }

    #[test]
    fn a_locked_formula_is_solved_but_not_replaced() {
        let mut app = solved("3x+5=20", true);
        app.update(|c, _| choose(c, Goes::Replace));
        assert_eq!(sources(&app.state), ["3x+5=20"]);
        assert!(app.state.math.solving.is_some());
        app.update(|c, _| choose(c, Goes::Below));
        assert_eq!(sources(&app.state), ["3x+5=20", "x=5"]);
    }
}
