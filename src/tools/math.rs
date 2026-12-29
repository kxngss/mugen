//! Formulas on the board: typed as LaTeX in a box, written by hand, or read off what is there
//! already. All three end as the same kind of object.

pub mod formula_menu;
pub mod handwriting;
pub mod latex_editor;
pub mod place_graph;
pub mod read_area;
mod solution_animation;
pub mod solution_player;
mod symbols;

use super::{After, Goes, Lines, Side, Source, Tool, Work};
use crate::app::features;
use crate::canvas::Canvas;
use crate::file::Coming;
use crate::file::progress::{Doing, Now};
use crate::interface::motion::{PRESS, Paced, RELEASE, SETTLE, SETTLED};
use crate::interface::panel_controls::{hairline, picked_fill, pressable};
use crate::interface::surfaces::card;
use crate::interface::theme::Theme;
use crate::math::recognition::{self, Ask, Found, Reading};
use crate::math::solver::symbolic;
use crate::object::frame::{Frame, join};
use crate::object::math::{Look, MathBody, Set, macros, set};
use crate::object::{Body, Object};
use crate::pages::layers::Layer;
use rune::{Color, Drag, El, Shape, TextStyle, Transition, Tx, col, el, row, text};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::TryRecvError;

/// The layer originals go to that are to be hidden.
const HIDDEN: &str = "Handwriting";
/// Points on screen between a formula and what it is put beside, and around what floats.
const GAP: f32 = 12.0;
/// What the loader knows the two kinds of waiting by.
pub const FETCH: &str = "fetch math";
pub const READ: &str = "read math";
pub const FETCH_ENGINE: &str = "fetch math engine";

/// What the tool has open and under way.
#[derive(Default)]
pub struct Desk {
    /// The box LaTeX is typed in.
    pub sheet: Option<latex_editor::Sheet>,
    /// LaTeX that was left with a mistake in it, and the formula it is for.
    draft: Option<(Option<u64>, String)>,
    trace: handwriting::Groups,
    /// What is being read, or waits for the model.
    asked: Vec<Asked>,
    /// What was read and waits for a yes.
    offers: Vec<Turn>,
    fetching: Option<Fetching>,
    /// The engine for what the rules cannot solve, on its way.
    engine: Option<Fetching>,
    /// The model was not wanted or could not be had, so nothing gets it without being told to.
    refused: bool,
    /// The menu of a formula, while it is open.
    pub menu: Option<formula_menu::Menu>,
    /// The formula that is being solved on the board.
    pub solving: Option<solution_player::Solving>,
    /// A formula a picture is being taken of.
    pub picture: Option<Arc<Object>>,
    /// How many plots of graphs had come when it was last looked.
    plots: u64,
}

/// The model on its way to this computer.
struct Fetching {
    coming: Coming<Result<(), String>>,
    stop: Arc<AtomicBool>,
}

/// Something on the board that turns into formulas.
#[derive(Clone)]
pub struct Turn {
    source: Source,
    ids: Vec<u64>,
    /// The part of the world that is read.
    area: [f64; 4],
    found: Vec<Found>,
}

struct Asked {
    turn: Turn,
    /// Nothing while the model is not here yet.
    reading: Option<Reading>,
}

/// A press or drag on the board with the tool.
pub fn drag(c: &mut Canvas, d: &Drag, tx: &mut Tx) {
    if c.kit.now.math.side == Side::Visualization || matches!(c.work, Work::Graph(_)) {
        return place_graph::drag(c, d, tx);
    }
    match c.kit.now.math.source {
        Source::Latex => latex_editor::drag(c, d, tx),
        Source::Trace => super::pencil::drag(c, d, tx),
        Source::Select => read_area::drag(c, d, tx),
    }
}

/// The tool was picked: the box opens in the middle of the view, unless the settings are open there.
pub fn start(c: &mut Canvas, tx: &mut Tx) {
    let now = &c.kit.now.math;
    let typed = now.side == Side::Typing && now.source == Source::Latex;
    if typed && c.math.sheet.is_none() && !crate::toolbar::panel::is_open(c) {
        latex_editor::open(c, latex_editor::For::New(None), tx);
    }
}

/// Opens the LaTeX of a formula or a graph on the board.
pub fn enter(c: &mut Canvas, id: u64, tx: &mut Tx) {
    let own = |o: &&Arc<Object>| o.id == id && matches!(o.body, Body::Math(_) | Body::Graph(_));
    let Some(object) = c.objects().iter().find(own).cloned() else {
        return;
    };
    if crate::together::barred(c) || !features::on_and_off::edits(c, &object) {
        return;
    }
    c.set_tool(Tool::Select);
    c.selection = vec![id];
    latex_editor::open(c, latex_editor::For::Old(object), tx);
}

/// Escape ends one thing at a time: a menu, a solution, the box, a question, what is being read.
pub fn escape(c: &mut Canvas, tx: &mut Tx) -> bool {
    if formula_menu::back(c) || solution_player::close(c) {
        // One of them was there.
    } else if c.math.sheet.is_some() {
        latex_editor::cancel(c, tx);
    } else if !c.math.offers.is_empty() {
        c.math.offers.remove(0);
    } else if c.math.asked.iter().any(|asked| asked.reading.is_some()) {
        c.math.asked.retain(|asked| asked.reading.is_none());
    } else {
        return false;
    }
    true
}

/// Something covers the board, or another page comes.
pub fn put_down(c: &mut Canvas) {
    c.math.menu = None;
    solution_player::close(c);
}

/// Another board takes the place of this one.
pub fn forget(c: &mut Canvas) {
    let fetching = c.math.fetching.take();
    let engine = c.math.engine.take();
    c.math = Desk {
        fetching,
        engine,
        refused: c.math.refused,
        ..Desk::default()
    };
}

/// Starts to download the model.
pub fn fetch(c: &mut Canvas) {
    if c.math.fetching.is_some() || recognition::MODEL.here() {
        return;
    }
    let stop = Arc::<AtomicBool>::default();
    c.math.refused = false;
    c.math.fetching = Some(Fetching {
        coming: recognition::MODEL.fetch(stop.clone()),
        stop,
    });
}

/// Stops the download. What waited for the model stays as it is.
pub fn stop_fetching(c: &mut Canvas) {
    if let Some(fetching) = c.math.fetching.take() {
        fetching.stop.store(true, Ordering::Relaxed);
    }
    c.math.refused = true;
    c.math.asked.retain(|asked| asked.reading.is_some());
}

/// Starts to download the engine for what the rules cannot solve.
pub fn fetch_engine(c: &mut Canvas) {
    if c.math.engine.is_some() || symbolic::here() {
        return;
    }
    let stop = Arc::<AtomicBool>::default();
    c.math.engine = Some(Fetching {
        coming: symbolic::fetch(stop.clone()),
        stop,
    });
}

pub fn stop_fetching_engine(c: &mut Canvas) {
    if let Some(fetching) = c.math.engine.take() {
        fetching.stop.store(true, Ordering::Relaxed);
    }
}

pub fn fetching_engine(c: &Canvas) -> bool {
    c.math.engine.is_some()
}

/// Deletes the engine from this computer.
pub fn forget_engine(c: &mut Canvas) {
    if symbolic::ENGINE.forget().is_err() {
        c.say(tr!("tools.speech.it_is_in_use_try_again_in"));
    }
}

/// Whether the engine came, or something went wrong with it.
fn engine_arrived(c: &mut Canvas) -> bool {
    let Some(fetching) = &c.math.engine else {
        return false;
    };
    let done = match fetching.coming.done.try_recv() {
        Ok(done) => done,
        Err(TryRecvError::Empty) => return false,
        Err(TryRecvError::Disconnected) => Err(tr!("tools.math.the_download_broke_off").into()),
    };
    c.math.engine = None;
    match done {
        Ok(()) => c.say(tr!("engine.it_is_ready")),
        Err(why) => c.say(tr!("engine.it_was_not_downloaded_why", why = why)),
    }
    true
}

/// Whether the model is on its way.
pub fn fetching(c: &Canvas) -> bool {
    c.math.fetching.is_some()
}

/// What takes a while, by the names the loader knows it by, and how far it is.
pub fn waits(c: &Canvas) -> Vec<(String, Now)> {
    let fetching = (c.math.fetching.iter()).map(|f| (FETCH.into(), f.coming.progress.now()));
    let engine = (c.math.engine.iter()).map(|f| (FETCH_ENGINE.into(), f.coming.progress.now()));
    let reads = c.math.asked.iter().any(|asked| asked.reading.is_some());
    let reading = reads.then(|| (READ.into(), Now::new(Doing::Looking, 0, 0)));
    fetching.chain(engine).chain(reading).collect()
}

/// Runs each frame: takes in the model and what was read, and has handwriting read once the pen
/// rests.
pub fn poll(c: &mut Canvas, clock: f64, tx: &mut Tx) -> bool {
    // The board in the settings only shows things, and reads nothing.
    if c.guest.is_some() {
        return solution_player::poll(c, clock, tx) | plotted(c);
    }
    arrived(c)
        | engine_arrived(c)
        | answered(c, tx)
        | handwriting::poll(c, clock, tx)
        | formula_menu::poll(c)
        | solution_player::poll(c, clock, tx)
        | plotted(c)
}

/// Whether a graph has something new to show.
fn plotted(c: &mut Canvas) -> bool {
    let now = crate::object::graph::plot::made();
    std::mem::replace(&mut c.math.plots, now) != now
}

/// Whether the model came, or something went wrong with it.
fn arrived(c: &mut Canvas) -> bool {
    let Some(fetching) = &c.math.fetching else {
        return false;
    };
    let done = match fetching.coming.done.try_recv() {
        Ok(done) => done,
        Err(TryRecvError::Empty) => return false,
        Err(TryRecvError::Disconnected) => Err(tr!("tools.math.the_download_broke_off").into()),
    };
    c.math.fetching = None;
    match done {
        Ok(()) => {
            for i in 0..c.math.asked.len() {
                if c.math.asked[i].reading.is_none() {
                    let reading = begin(c, &c.math.asked[i].turn);
                    c.math.asked[i].reading = reading;
                }
            }
        }
        Err(why) => {
            c.math.refused = true;
            c.say(tr!(
                "tools.math.the_math_recognizer_was_not_downloaded_why",
                why = why
            ));
        }
    }
    // What waited for it is gone from the board, or stays as it is.
    c.math.asked.retain(|asked| asked.reading.is_some());
    true
}

/// Has some objects read. The model is fetched first if it is not here.
fn ask(c: &mut Canvas, source: Source, ids: Vec<u64>, area: [f64; 4]) {
    let turn = Turn {
        source,
        ids,
        area,
        found: Vec::new(),
    };
    let here = recognition::MODEL.here();
    let reading = here.then(|| begin(c, &turn)).flatten();
    if here && reading.is_none() {
        return;
    }
    c.math.asked.push(Asked { turn, reading });
    if !here {
        fetch(c);
    }
}

fn begin(c: &Canvas, turn: &Turn) -> Option<Reading> {
    let objects: Vec<_> = read(c, turn).cloned().collect();
    if objects.is_empty() {
        return None;
    }
    let (paper, t) = (c.paper(), c.theme());
    let lines = c.kit.now.math.area.lines;
    Some(recognition::read(Ask {
        objects,
        area: turn.area,
        paper: paper.fill(t),
        ink: paper.ink(t),
        each: turn.source == Source::Select && lines == Lines::Each,
    }))
}

/// What is left on the page of the objects that are read, the lowest first.
fn read<'a>(c: &'a Canvas, turn: &'a Turn) -> impl Iterator<Item = &'a Arc<Object>> {
    c.objects().iter().filter(|o| turn.ids.contains(&o.id))
}

/// Takes in what was read by now.
fn answered(c: &mut Canvas, tx: &mut Tx) -> bool {
    // A change to the board would get in the way of one that is still in the hand, and a stroke that
    // is being drawn may belong to what was read.
    if !matches!(c.work, Work::None | Work::Area(_)) || c.preview.is_some() {
        return false;
    }
    let mut done = Vec::new();
    for asked in std::mem::take(&mut c.math.asked) {
        match asked.reading.as_ref().and_then(Reading::answer) {
            Some(answer) => done.push((asked.turn, answer)),
            None => c.math.asked.push(asked),
        }
    }
    let any = !done.is_empty();
    for (turn, answer) in done {
        settle(c, turn, answer, tx);
    }
    any
}

fn settle(c: &mut Canvas, mut turn: Turn, answer: Result<Vec<Found>, String>, tx: &mut Tx) {
    // Undone or deleted meanwhile, or on a page that is not open any more.
    if read(c, &turn).next().is_none() {
        return;
    }
    turn.found = match answer {
        Ok(found) => found,
        Err(why) => return c.say(tr!("tools.math.this_could_not_be_read_why", why = why)),
    };
    if turn.found.is_empty() {
        return c.say(tr!("tools.math.no_math_was_found_there"));
    }
    let now = &c.kit.now.math;
    let (asks, least) = match turn.source {
        Source::Select => (now.area.confirm, now.area.sure),
        _ => (now.trace.confirm, now.trace.sure),
    };
    let sure =
        |found: &Found| found.sure * 100.0 >= least && set(&found.source, &[], &now.look).is_ok();
    if asks || !turn.found.iter().all(sure) {
        c.math.offers.push(turn);
    } else {
        convert(c, turn, tx);
    }
}

/// Puts what was read on the board as formulas, in one step to undo.
fn convert(c: &mut Canvas, turn: Turn, tx: &mut Tx) {
    let now = c.kit.now.math.clone();
    let (goes, after, match_size, match_color) = match turn.source {
        Source::Select => {
            let set = &now.area;
            (set.goes, set.after, set.match_size, set.match_color)
        }
        _ => {
            let set = &now.trace;
            (Goes::Place, set.after, set.match_size, set.match_color)
        }
    };
    let sources: Vec<String> = turn.found.iter().map(|f| f.source.clone()).collect();
    if goes == Goes::Copy {
        if crate::together::withholds(c) {
            return;
        }
        c.say(tr!("tools.math.latex_copied"));
        sources.iter().rev().for_each(|source| c.kit.recall(source));
        return tx.copy(sources.join("\n"));
    }
    if crate::together::barred(c) {
        return;
    }
    let read: Vec<Arc<Object>> = read(c, &turn).cloned().collect();
    // What the area lies on was read with the rest, and stays under the formula.
    let under = |o: &Object| {
        let ([l, t, r, b], [x, y, u, v]) = (o.bounds(), turn.area);
        l < x && t < y && r > u && b > v
    };
    let free = |o: &Arc<Object>| !o.locked && c.reaches(o) && !under(o);
    let gone: Vec<u64> = (read.iter())
        .filter(|o| goes == Goes::Place && after != After::Keep && free(o))
        .map(|o| o.id)
        .collect();

    let mut look = now.look;
    if match_color && let Some(color) = inked(&read) {
        look.color = color;
    }
    let (macros, _) = macros(&now.latex.macros);
    // Next to what stays, so neither covers the other.
    let away = f64::from(GAP) * 2.0 / c.zoom();
    let [l, t, r, b] = (turn.found.iter()).fold(turn.found[0].at, |all, f| join(all, f.at));
    let by = match (goes, turn.source) {
        (Goes::Beside, _) => [r - l + away, 0.0],
        (_, Source::Trace) if after == After::Keep => [0.0, b - t + away],
        _ => [0.0; 2],
    };
    let mut new: Vec<Object> = (turn.found.iter())
        .map(|found| {
            let [l, t, r, b] = found.at;
            let at = [l + by[0], t + by[1], r + by[0], b + by[1]];
            formula(&found.source, &macros, look.clone(), at, match_size)
        })
        .collect();

    // On the layer of the topmost thing it stands for, right over it.
    let mut list = c.objects().to_vec();
    let top = list.iter().rposition(|o| gone.contains(&o.id));
    if top.is_none() && c.barred() {
        return;
    }
    if let Some(top) = top {
        new.iter_mut().for_each(|o| o.layer = list[top].layer);
    }
    let at = top.map_or(list.len(), |top| top + 1);
    list.splice(at..at, new.into_iter().map(Arc::new));
    c.selection.retain(|id| !gone.contains(id));
    if after == After::Hide && !gone.is_empty() {
        let mut stack = c.stack().clone();
        let own = |layer: &&Layer| layer.hidden && layer.name == HIDDEN;
        let layer = match stack.all.iter().find(own) {
            Some(layer) => layer.id,
            None => {
                let layer = Layer {
                    hidden: true,
                    ..Layer::new(HIDDEN.into())
                };
                let id = layer.id;
                stack.all.insert(0, layer);
                id
            }
        };
        for object in list.iter_mut().filter(|o| gone.contains(&o.id)) {
            *object = object.with(|o| o.layer = layer);
        }
        c.restack(stack, Some(list));
    } else {
        list.retain(|o| !gone.contains(&o.id));
        c.commit_objects(list);
    }
    sources.iter().rev().for_each(|source| c.kit.recall(source));
}

/// A formula where something was in the world, and about as large if it is to match that.
fn formula(
    source: &str,
    macros: &[[String; 2]],
    look: Look,
    [l, t, r, b]: [f64; 4],
    matches: bool,
) -> Object {
    let mut body = MathBody::new(source, macros, look);
    let [wide, high] = body.set().size.map(|v| v.max(1e-3));
    if matches {
        let [across, down] = [(r - l) / wide, (b - t) / high];
        // Inside the box, but a lone dash is not as small as it is thin.
        let size = across.min(down).max(across.max(down) * 0.35);
        body.look.size = size.clamp(2.0, 4000.0);
    }
    let pad = body.look.padding;
    let size = [wide, high].map(|v| v * body.look.size + 2.0 * pad);
    // It begins where the writing did, so lines under each other stay in line.
    let mut frame = Frame::around([0.0, 0.0, size[0], size[1]]);
    frame.center = [l - pad + size[0] / 2.0, (t + b) / 2.0];
    Object::new(frame, Body::Math(body))
}

/// The colour most of the lines and words have, if there are any.
fn inked(objects: &[Arc<Object>]) -> Option<Option<u32>> {
    let mut seen: HashMap<Option<u32>, usize> = HashMap::new();
    for object in objects {
        let (color, much) = match &object.body {
            Body::Ink { stroke, .. } => (stroke.look.color, stroke.count()),
            Body::Text(body) => (body.look.color, body.words.len() * 8),
            Body::Math(body) => (body.look.color, body.source.len() * 8),
            _ => continue,
        };
        *seen.entry(color).or_default() += much;
    }
    let most = seen.into_iter().max_by_key(|(color, much)| (*much, *color));
    most.map(|(color, _)| color)
}

/// What floats over the board for the tool.
pub fn view(c: &Canvas, window: (f32, f32)) -> Vec<El> {
    if let Some(sheet) = latex_editor::view(c, window) {
        return vec![sheet];
    }
    let mut all: Vec<El> = solution_player::view(c, window).into_iter().collect();
    all.extend(formula_menu::menu(c));
    if let Some(turn) = c.math.offers.first() {
        all.push(offer(c, turn, window));
    } else {
        all.extend(handwriting::view(c, window));
    }
    if c.loader.late(READ) {
        let reading = |asked: &&Asked| asked.reading.is_some();
        all.extend((c.math.asked.iter().find(reading)).map(|asked| busy(c, &asked.turn, window)));
    }
    all
}

/// Where something as large as `size` floats under a part of the world, or over it if there is no
/// room.
fn beside(c: &Canvas, area: [f64; 4], size: [f32; 2], window: (f32, f32)) -> [f32; 2] {
    let [l, t, r, b] = c.board_view().rect(area).map(|v| v as f32);
    let [left, highest, right, lowest] = crate::interface::layout::over_page(c, GAP, window);
    let x = ((l + r - size[0]) / 2.0).clamp(left, (right - size[0]).max(left));
    let y = if b + GAP + size[1] <= lowest {
        b + GAP
    } else {
        t - GAP - size[1]
    };
    [x, y.clamp(highest, (lowest - size[1]).max(highest))]
}

/// Tells that something is being read.
fn busy(c: &Canvas, turn: &Turn, window: (f32, f32)) -> El {
    const SIZE: [f32; 2] = [104.0, 32.0];
    let t = c.theme();
    let [x, y] = beside(c, turn.area, SIZE, window);
    floating("math-busy", tr!("progress.reading"), SIZE, [x, y], t)
        .role("status")
        .items_center()
        .justify_center()
        .gap(8.0)
        .child(c.loader.mark(18.0))
        .child(
            text(tr!("progress.reading"))
                .font(TextStyle::new(12.5, 520.0))
                .color(t.ink),
        )
}

fn floating(key: &'static str, name: &'static str, size: [f32; 2], at: [f32; 2], t: &Theme) -> El {
    card(key, size, size[1].min(28.0) / 2.0, t)
        .absolute(at[0], at[1])
        .preserve_focus_on_press(true)
        .role("group")
        .label(name)
        .instant_changes()
        .transition(Transition::opacity().paced(SETTLE, SETTLED))
}

/// A button with a word on it. The main one of a card is filled.
fn choice(
    key: &'static str,
    word: &'static str,
    main: bool,
    t: &Theme,
    press: fn(&mut Canvas, &mut Tx),
) -> El {
    let button = pressable(key, word, t, press)
        .preserve_focus_on_press(true)
        .center()
        .h(28.0)
        .px(12.0)
        .radius(9.0)
        .press_scale(0.96)
        .press_motion(PRESS, RELEASE)
        .child(text(word).font(TextStyle::new(12.5, 560.0)).color(t.ink));
    if main {
        let [rest, hover, press] = picked_fill(t);
        button.fill(rest).hover_fill(hover).press_fill(press)
    } else {
        button
    }
}

/// A formula as large as fits in a room, but no larger than letters of `most` points make it.
pub fn drawn(set: &Set, ink: Color, room: [f32; 2], most: f64) -> El {
    let [w, h] = room.map(f64::from);
    let [wide, high] = set.size.map(|v| v.max(0.1));
    let size = most.min(w / wide).min(h / high);
    let place = crate::formats::scene::Matrix([
        size,
        0.0,
        0.0,
        size,
        (w - wide * size) / 2.0,
        (h - high * size) / 2.0,
    ]);
    el().size(room[0], room[1])
        .shape(set.paint(Shape::new(), &place, ink))
        .a11y_hidden()
}

/// The paper with a formula's own background on it, to show the formula on.
pub fn paper(c: &Canvas, look: &Look, size: [f32; 2]) -> El {
    let t = c.theme();
    let own = look.fill.map_or(c.paper().ink(t), Color::srgb);
    el().size(size[0], size[1])
        .clip_rounded(8.0)
        .fill(c.paper().fill(t))
        .border(1.0, hairline(t))
        .child(
            el().absolute(0.0, 0.0)
                .size(size[0], size[1])
                .fill(own.alpha((look.fill_opacity / 100.0) as f32)),
        )
}

/// Asks whether what was read is right.
fn offer(c: &Canvas, turn: &Turn, window: (f32, f32)) -> El {
    /// Formulas that show at most.
    const MOST: usize = 4;
    const WIDE: f32 = 300.0;
    const PAD: f32 = 10.0;
    let t = c.theme();
    let now = &c.kit.now.math;
    let inner = WIDE - 2.0 * PAD;
    let each = if turn.found.len() > 1 { 44.0 } else { 76.0 };
    let shown = &turn.found[..turn.found.len().min(MOST)];
    let high = shown.len() as f32 * each + 4.0;
    let ink = now.look.ink(c.paper().ink(t));
    let mut whole = true;
    let sets = shown.iter().map(|found| {
        let set = set(&found.source, &[], &now.look).unwrap_or_else(|_| {
            whole = false;
            MathBody::new(&found.source, &[], now.look.clone()).set()
        });
        drawn(&set, ink, [inner - 20.0, each - 8.0], 30.0)
    });
    let sets: Vec<El> = sets.collect();
    let asks = match turn.source {
        Source::Select => now.area.confirm,
        _ => now.trace.confirm,
    };
    let words = match (whole, asks) {
        (false, _) => tr!("tools.math.there_is_a_mistake_in_what_was"),
        (true, true) => tr!("tools.math.is_this_what_it_says"),
        (true, false) => tr!("tools.math.not_sure_about_this_one_is_it"),
    };
    let main = match (turn.source, now.area.goes) {
        (Source::Select, Goes::Copy) => tr!("edit.copy"),
        (Source::Select, Goes::Beside) => tr!("object.add"),
        _ => tr!("file.view.replace"),
    };
    let size = [WIDE, high + 82.0];
    let at = beside(c, turn.area, size, window);
    let one = turn.found.len() == 1;
    floating("math-offer", tr!("tools.math.what_was_read"), size, at, t).child(
        col()
            .absolute(PAD, PAD)
            .w(inner)
            .gap(8.0)
            .child(
                paper(c, &now.look, [inner, high])
                    .role("img")
                    .label(turn.found[0].source.clone())
                    .child(col().absolute(10.0, 6.0).gap(8.0).children(sets)),
            )
            .child(
                text(words)
                    .font(TextStyle::new(12.5, 480.0))
                    .color(t.quiet)
                    .role("status"),
            )
            .child(
                row()
                    .gap(6.0)
                    .items_center()
                    .children(whole.then(|| choice("math-yes", main, true, t, accept)))
                    .children(one.then(|| {
                        choice("math-edit", tr!("settings.keys.edit"), !whole, t, correct)
                    }))
                    .child(el().grow(1.0))
                    .child(choice(
                        "math-no",
                        tr!("tools.math.leave_it"),
                        false,
                        t,
                        |c, _| {
                            c.math.offers.remove(0);
                        },
                    )),
            ),
    )
}

/// What was read is right.
pub fn accept(c: &mut Canvas, tx: &mut Tx) {
    if !c.math.offers.is_empty() {
        let turn = c.math.offers.remove(0);
        convert(c, turn, tx);
    }
}

/// Opens the box with what was read, to put it right first.
fn correct(c: &mut Canvas, tx: &mut Tx) {
    if !c.math.offers.is_empty() {
        let turn = c.math.offers.remove(0);
        latex_editor::open(c, latex_editor::For::Read(turn), tx);
    }
}

/// Whether a question waits that Enter answers with yes.
pub fn offers(c: &Canvas) -> bool {
    c.math.sheet.is_none() && !c.math.offers.is_empty()
}

#[cfg(test)]
mod tests;
