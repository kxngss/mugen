//! The menu a right click on a formula or its graph opens: what can be done with its math, and then
//! what can be done with everything on the board.

use super::solution_player::{self, spoken, style};
use super::{choice, drawn, place_graph};
use crate::app::features;
use crate::app::features::owners::Owned;
use crate::canvas::{Canvas, WAKE};
use crate::commands::key_bindings::{self, Command};
use crate::interface::icons;
use crate::interface::icons::line_icon;
use crate::interface::menu_parts::{menu_item, menu_surface};
use crate::interface::motion::{HOVER, LEAVE, PRESS, RELEASE};
use crate::interface::panel_controls::{hairline, off, picked_fill, pressable, well};
use crate::interface::theme::{INKS, Theme};
use crate::math::solver::graph::{Plan, plan};
use crate::math::solver::{self, Style, Task, said, symbolic};
use crate::object::data::Form;
use crate::object::frame::View;
use crate::object::graph::{FORMS, GraphBody, fits};
use crate::object::math::{Look, MathBody, set};
use crate::object::{Body, Object};
use crate::toolbar::{TYPING, panel};
use crate::tools::image::picture_menu::SLIDERS;
use crate::tools::select::arrange::Action;
use crate::tools::{Tool, clipboard, select};
use rune::{
    Align, Color, El, ScrollSpec, Side, SubtreeCaptureOptions, TextEdit, TextStyle, Tx, col, el,
    row, text, text_input,
};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Duration;

const WIDTH: f32 = 264.0;
/// What the picture that is copied is known by.
const PICTURE: &str = "math-picture";
/// Points around the formula in it, and how many times larger it is than on the board.
const MARGIN: f64 = 8.0;
const SHARP: f64 = 4.0;

// Lucide (ISC): square-function, highlighter, replace, text-cursor-input, code, image, copy,
// chevron-left, eraser.
const SOLVE: icons::Icon = &[
    "M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z",
    "M9 17c2 0 2.8-1 2.8-2.8V10c0-2 1-3.3 3.2-3M9 11.2h5.7",
];
const NUMBER: icons::Icon = &["M4 9h16M4 15h16M10 3 8 21M16 3l-2 18"];
const NAME: icons::Icon = &["M12 4v16M4 7V5a1 1 0 0 1 1-1h14a1 1 0 0 1 1 1v2M9 20h6"];
const CODE: icons::Icon = &["m16 18 6-6-6-6M8 6l-6 6 6 6"];
const SHOT: icons::Icon = &[
    "M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z",
    "M9 7a2 2 0 1 0 0 4 2 2 0 1 0 0-4zM21 15l-3.1-3.1a2 2 0 0 0-2.8 0L6 21",
];
const COPY: icons::Icon = &[
    "M15 2H6a2 2 0 0 0-2 2v13",
    "M9 6h9a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H9a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2z",
];
// Lucide (ISC): download.
const FETCH: icons::Icon = &["M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4M7 10l5 5 5-5M12 15V3"];
const RETURN: icons::Icon = &["m15 18-6-6 6-6"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    All,
    Highlight,
    Number,
    Name,
    /// The styles a graph can have.
    Graph,
    /// What the letters of a graph stand for.
    Values,
}

/// The menu while it is open.
pub struct Menu {
    at: [f32; 2],
    id: u64,
    page: Page,
    /// The letters of the formula, the one that was clicked first.
    letters: Vec<String>,
    clicked: bool,
    /// The letter a number or name is being typed for.
    letter: String,
    typed: TextEdit,
    wrong: bool,
    asked: Option<Receiver<Result<Vec<Task>, String>>>,
    /// What can be done, or why nothing can. Nothing while that is being found out.
    tasks: Option<Result<Vec<Task>, String>>,
    /// What a graph of it shows, or why there is none.
    plan: Result<Plan, String>,
    /// The style that was picked, while the graph waits for numbers.
    form: Option<Form>,
    /// The letters that need a number, and what is typed for them.
    values: Vec<(String, TextEdit)>,
    /// The one with something in it that is no number.
    odd: Option<usize>,
}

/// The formula or graph it is about: the only thing selected.
pub fn subject(c: &Canvas) -> Option<Arc<Object>> {
    match &c.selected()[..] {
        [one] if matches!(one.body, Body::Math(_) | Body::Graph(_)) => Some(one.clone()),
        _ => None,
    }
}

/// The letter of a formula at a place in the world.
fn letter_at(object: &Object, body: &MathBody, at: [f64; 2]) -> Option<String> {
    let set = body.set();
    let [x, y] = object.frame.to_local(at);
    let x = x / body.look.size + set.size[0] / 2.0;
    let y = y / body.look.size + set.size[1] / 2.0;
    let near =
        |[l, t, r, b]: [f64; 4]| x > l - 0.08 && x < r + 0.08 && y > t - 0.08 && y < b + 0.08;
    let mut marks = set.marks.iter().filter(|mark| near(mark.rect));
    marks.find_map(|mark| mark.letter.clone())
}

/// A right click on the board that did not move: on a formula or a graph, it opens the menu of that.
pub fn click(c: &mut Canvas, at: [f32; 2], tx: &mut Tx) {
    let world = c.world(at);
    let Some(object) = select::top(c, world) else {
        return;
    };
    if !matches!(object.body, Body::Math(_) | Body::Graph(_)) {
        return;
    }
    solution_player::close(c);
    c.finish_work();
    c.set_tool(Tool::Select);
    c.selection = vec![object.id];
    let body = match &object.body {
        Body::Math(body) => body,
        Body::Graph(body) => {
            c.math.menu = Some(about(at, object.id, body));
            let first = if features::places::has("math-edit") { "math-edit" } else { "math-shot" };
            return tx.focus(first, tx.focus_visible());
        }
        _ => return,
    };
    let mut letters = body.letters();
    let clicked = letter_at(&object, body, world);
    if let Some(letter) = &clicked {
        letters.retain(|own| own != letter);
        letters.insert(0, letter.clone());
    }
    let (send, asked) = channel();
    let (source, style) = (body.source.clone(), style());
    let plan = plan(&source, style, &[]);
    let find = move || {
        let _ = send.send(solver::offers(&source, style));
        if let Some(wake) = WAKE.get() {
            wake();
        }
    };
    let found = std::thread::Builder::new()
        .name("offers".into())
        .spawn(find);
    // It nearly always takes less than a frame, and then the menu opens with all it has.
    let tasks = match found {
        Ok(_) => asked.recv_timeout(Duration::from_millis(8)).ok(),
        Err(_) => Some(Err(
            tr!("tools.math.edit.there_is_no_room_to_solve_this").into()
        )),
    };
    c.math.menu = Some(Menu {
        at,
        id: object.id,
        page: Page::All,
        letters,
        clicked: clicked.is_some(),
        letter: String::new(),
        typed: TextEdit::default(),
        wrong: false,
        asked: tasks.is_none().then_some(asked),
        tasks,
        plan,
        form: None,
        values: Vec::new(),
        odd: None,
    });
    let first = [("math-do-", "math-do-0"), ("math-graph", "math-graph")];
    let first = first.into_iter().find(|(key, _)| features::places::has(key));
    tx.focus(first.map_or("math-shot", |(_, key)| key), tx.focus_visible());
}

/// The menu of a graph.
fn about(at: [f32; 2], id: u64, body: &GraphBody) -> Menu {
    Menu {
        at,
        id,
        page: Page::All,
        letters: Vec::new(),
        clicked: false,
        letter: String::new(),
        typed: TextEdit::default(),
        wrong: false,
        asked: None,
        tasks: None,
        plan: body.plan(),
        form: None,
        values: Vec::new(),
        odd: None,
    }
}

/// Asks what the letters of a graph stand for, if it has some that nobody gave a number yet.
pub fn ask(c: &mut Canvas, id: u64, tx: &mut Tx) {
    let Some(object) = c.objects().iter().find(|o| o.id == id).cloned() else {
        return;
    };
    let Body::Graph(body) = &object.body else {
        return;
    };
    if body.plan().is_ok_and(|plan| !plan.asks.is_empty()) {
        let at = c.board_view().point(object.frame.center);
        c.selection = vec![id];
        c.math.menu = Some(about(at, id, body));
        values(c, tx);
    }
}

/// Goes to the page on which the letters get their numbers.
fn values(c: &mut Canvas, tx: &mut Tx) {
    let object = subject(c);
    let Some(menu) = &mut c.math.menu else {
        return;
    };
    let Ok(plan) = &menu.plan else {
        return;
    };
    let known = |letter: &str| match object.as_ref().map(|object| &object.body) {
        Some(Body::Graph(body)) => body.number(letter).map(|number| match body.style {
            Style::European => number.to_string().replace('.', ","),
            Style::American => number.to_string(),
        }),
        _ => None,
    };
    let all = plan.others.iter().map(|letter| {
        let mut edit = TextEdit::new(known(letter).unwrap_or_default());
        (edit.anchor, edit.focus) = (0, edit.text.len());
        (letter.clone(), edit)
    });
    menu.values = all.collect();
    menu.odd = None;
    menu.page = Page::Values;
    let first = menu
        .values
        .iter()
        .position(|(_, edit)| edit.text.is_empty());
    tx.focus_when_shown(value_key(first.unwrap_or(0)), true);
}

fn value_key(i: usize) -> String {
    format!("{TYPING}math-value-{i}")
}

/// Takes the numbers of all letters. One that is missing or is no number is asked for again.
fn give(c: &mut Canvas, tx: &mut Tx) {
    let Some(menu) = &mut c.math.menu else {
        return;
    };
    let read =
        |(letter, edit): &(String, TextEdit)| Some((letter.clone(), solver::amount(&edit.text)?));
    let numbers: Vec<Option<(String, f64)>> = menu.values.iter().map(read).collect();
    if let Some(i) = numbers.iter().position(Option::is_none) {
        menu.odd = Some(i);
        return tx.focus(value_key(i), true);
    }
    let numbers: Vec<(String, f64)> = numbers.into_iter().flatten().collect();
    let form = menu.form;
    c.math.menu = None;
    let Some(object) = subject(c) else {
        return;
    };
    match form {
        Some(form) => place_graph::show(c, &object, form, &numbers),
        None => regraph(c, |body| {
            for (letter, number) in &numbers {
                body.give(letter, *number);
            }
        }),
    }
}

/// Draws the formula in a style, or a graph in another one. Letters get their numbers first.
fn pick(c: &mut Canvas, form: Form, tx: &mut Tx) {
    let (Some(object), Some(menu)) = (subject(c), &mut c.math.menu) else {
        return;
    };
    if matches!(object.body, Body::Graph(_)) {
        c.math.menu = None;
        return regraph(c, |body| body.look.chart.form = form);
    }
    if menu.plan.as_ref().is_ok_and(|plan| !plan.asks.is_empty()) {
        menu.form = Some(form);
        return values(c, tx);
    }
    c.math.menu = None;
    place_graph::show(c, &object, form, &[]);
}

/// Changes the graph that is selected, as one step to undo.
fn regraph(c: &mut Canvas, by: impl FnOnce(&mut GraphBody)) {
    let Some(object) = subject(c).filter(|o| !o.locked) else {
        return;
    };
    if crate::together::barred(c) {
        return;
    }
    let next = object.with(|o| {
        if let Body::Graph(body) = &mut o.body {
            by(body);
        }
    });
    let list = c.objects().iter();
    let list = list.map(|o| {
        if o.id == next.id {
            next.clone()
        } else {
            o.clone()
        }
    });
    c.commit_objects(list.collect());
}

/// Takes in what can be done, if it took longer.
pub fn poll(c: &mut Canvas) -> bool {
    let gone = c
        .math
        .menu
        .as_ref()
        .is_some_and(|menu| subject(c).is_none_or(|object| object.id != menu.id));
    if gone {
        c.math.menu = None;
        return true;
    }
    let Some(menu) = &mut c.math.menu else {
        return false;
    };
    let Some(asked) = &menu.asked else {
        return false;
    };
    menu.tasks = match asked.try_recv() {
        Ok(tasks) => Some(tasks),
        Err(TryRecvError::Empty) => return false,
        Err(TryRecvError::Disconnected) => Some(Err(tr!(
            "object.graph.plot.something_went_wrong_with_this_one"
        )
        .into())),
    };
    menu.asked = None;
    true
}

/// Escape goes back to the whole menu, and then closes it.
pub fn back(c: &mut Canvas) -> bool {
    let Some(menu) = &mut c.math.menu else {
        return false;
    };
    match menu.page {
        Page::All => c.math.menu = None,
        // The numbers were asked for once a style was picked.
        Page::Values if menu.form.take().is_some() => menu.page = Page::Graph,
        _ => menu.page = Page::All,
    }
    true
}

/// Opens the settings of the formula or graph that is selected.
pub fn properties(c: &mut Canvas) -> bool {
    if subject(c).is_none() {
        return false;
    }
    if !features::on_and_off::granted(c, Tool::Math.home()) {
        return true;
    }
    if !panel::is_open(c) {
        panel::toggle(c, Tool::Select);
    }
    true
}

/// Changes the formula the menu is about, as one step to undo.
fn change(c: &mut Canvas, by: impl FnOnce(&MathBody) -> MathBody) {
    let Some(object) = subject(c).filter(|o| !o.locked) else {
        return;
    };
    let Body::Math(body) = &object.body else {
        return;
    };
    if crate::together::barred(c) {
        return;
    }
    let body = by(body);
    let next = object.with(|o| {
        o.frame = body.fit(&o.frame);
        o.body = Body::Math(body);
    });
    let list = c.objects().iter();
    let list = list.map(|o| {
        if o.id == next.id {
            next.clone()
        } else {
            o.clone()
        }
    });
    c.commit_objects(list.collect());
}

fn turn(c: &mut Canvas, page: Page, letters: &[String], tx: &mut Tx) {
    if let Some(menu) = &mut c.math.menu {
        menu.page = page;
        menu.letter = letters.first().cloned().unwrap_or_default();
        menu.typed = TextEdit::default();
        menu.wrong = false;
        if matches!(page, Page::Number | Page::Name) {
            tx.focus_when_shown(field_key(), true);
        }
    }
}

fn field_key() -> String {
    format!("{TYPING}math-letter")
}

/// Takes the number or the name that was typed.
fn take(c: &mut Canvas, _: &mut Tx) {
    let Some(menu) = &mut c.math.menu else {
        return;
    };
    let (letter, typed) = (menu.letter.clone(), menu.typed.text.clone());
    let next = match menu.page {
        Page::Number => solver::typed(&typed, style()),
        _ => solver::letter(&typed),
    };
    let Some(next) = next else {
        menu.wrong = true;
        return;
    };
    let number = menu.page == Page::Number;
    c.math.menu = None;
    change(c, |body| {
        if number {
            body.replaced(&letter, &next)
        } else {
            body.renamed(&letter, &next)
        }
    });
}

/// Copies a picture of the formula, with the page's colour behind it.
fn picture(c: &mut Canvas, tx: &mut Tx) {
    let Some(object) = subject(c) else {
        return;
    };
    let object = object.with(|o| o.frame.angle = 0.0);
    let [w, h] = size(&object);
    let sharp = SHARP.min((f64::from(clipboard::PIXELS) / (w * h)).sqrt());
    c.math.picture = Some(object);
    let options = SubtreeCaptureOptions::new().scale(sharp as f32);
    tx.capture_subtree_with(PICTURE, options, |c: &mut Canvas, picture, tx| {
        c.math.picture = None;
        let picture = match picture {
            Ok(picture) => picture,
            Err(why) => {
                return c.say(tr!(
                    "tools.math.edit.the_picture_was_not_copied_why",
                    why = why
                ));
            }
        };
        let (w, h) = picture.size();
        let image = c.images.rgba(w, h, picture.rgba());
        c.copying = Some((image, tr!("tools.formula").into()));
        tx.wake_after(Duration::ZERO);
    });
}

fn size(object: &Object) -> [f64; 2] {
    let [l, t, r, b] = object.bounds();
    [r - l, b - t].map(|v| v + 2.0 * MARGIN)
}

/// The formula or graph while a picture is taken of it. Nobody sees or reaches it.
pub fn room(c: &Canvas) -> Option<El> {
    let object = c.math.picture.as_ref()?;
    let [l, t, ..] = object.bounds();
    let size = size(object);
    let view = View {
        origin: [MARGIN - l, MARGIN - t],
        zoom: 1.0,
        size,
    };
    let theme = c.theme();
    let ink = c.paper().ink(theme);
    let sheet = el()
        .key(PICTURE)
        .absolute(1.0, 1.0)
        .size(size[0] as f32, size[1] as f32)
        .fill(c.paper().fill(theme))
        .children(object.layer(&view, [0.0, 0.0, size[0], size[1]], ink, false));
    Some(
        el().key("math-room")
            .absolute(0.0, 0.0)
            .size(1.0, 1.0)
            .clip_rounded(0.0)
            .inert()
            .a11y_hidden()
            .child(sheet),
    )
}

/// A letter drawn as it is in formulas.
fn sign(letter: &str, t: &Theme) -> El {
    match set(letter, &[], &Look::default()) {
        Ok(set) => drawn(&set, t.ink, [30.0, 26.0], 19.0),
        Err(_) => text(said(letter)).color(t.ink),
    }
}

/// The menu, drawn over everything on the board.
pub fn menu(c: &Canvas) -> Option<El> {
    let menu = c.math.menu.as_ref()?;
    let object = subject(c).filter(|o| o.id == menu.id)?;
    let t = c.theme();
    let name = match &object.body {
        Body::Graph(_) => tr!("tools.math.edit.graph_actions"),
        _ => tr!("tools.math.edit.formula_actions"),
    };
    let surface = menu_surface("math-menu", name, t)
        .w(WIDTH)
        .modal(true, |c: &mut Canvas| c.math.menu = None);
    let surface = match (menu.page, &object.body) {
        (Page::All, _) => whole(c, menu, &object, surface),
        (Page::Graph, _) => styles(menu, &object, surface, t),
        (Page::Values, _) => numbers(menu, surface, t),
        (Page::Highlight, Body::Math(body)) => colors(menu, body, surface, t),
        (Page::Number | Page::Name, Body::Math(body)) => typing(menu, body, surface, t),
        _ => return None,
    };
    let [x, y] = menu.at;
    Some(surface.anchored_rect_fit([x, y, 0.0, 0.0], Side::Bottom, Align::Start, 2.0))
}

/// Puts rows into the menu, with a line between those of one kind and the next.
fn ruled(surface: El, parts: Vec<Vec<El>>, t: &Theme) -> El {
    let line = || el().h(1.0).mx(8.0).my(4.0).fill(hairline(t));
    let parts = parts.into_iter().filter(|part| !part.is_empty()).enumerate();
    parts.fold(surface, |surface, (i, part)| {
        surface.children((i > 0).then(line)).children(part)
    })
}

fn whole(c: &Canvas, menu: &Menu, object: &Object, surface: El) -> El {
    let t = c.theme();
    let item = |key: String,
                name: String,
                icon: icons::Icon,
                hint: String,
                works: bool,
                run: Box<dyn Fn(&mut Canvas, &mut Tx)>| {
        let colors = if key == "math-delete" {
            (t.danger, t.danger)
        } else {
            (t.ink, t.icon)
        };
        debug_assert!(features::places::placed(&key), "{key} has no place in src/app/features/places.rs");
        let row = menu_item(key, name, colors, icon, t)
            .on_press(move |c: &mut Canvas, tx: &mut Tx| run(c, tx))
            .child(
                text(hint)
                    .font(TextStyle::new(12.0, 450.0))
                    .color(t.readout.alpha(0.5)),
            );
        off(row, !works)
    };
    // What is off is not there.
    let has = features::places::has;

    let reason = |why: &str| {
        let why = spoken(why, TextStyle::new(11.5, 460.0), 11.5, t.quiet);
        el().pl(36.0).pr(10.0).pb(6.0).child(why.w(WIDTH - 54.0))
    };
    let styles = |name: &str| {
        let run = |c: &mut Canvas, tx: &mut Tx| turn(c, Page::Graph, &[], tx);
        let works = menu.plan.is_ok() && (matches!(object.body, Body::Math(_)) || !object.locked);
        item(
            "math-graph".into(),
            name.into(),
            icons::GRAPH,
            "›".into(),
            works,
            Box::new(run),
        )
    };
    let undrawn = menu.plan.as_ref().err().map(|why| reason(why));
    let mut first: Vec<El> = Vec::new();

    // What is only for a formula or only for a graph.
    let body = match &object.body {
        Body::Math(body) => Some(body),
        _ => None,
    };
    match &menu.tasks {
        _ if body.is_none() => {
            let edit = |c: &mut Canvas, tx: &mut Tx| {
                c.math.menu = None;
                if let Some(object) = subject(c) {
                    super::enter(c, object.id, tx);
                }
            };
            let (key, name) = (
                "math-edit".into(),
                tr!("tools.math.edit.edit_the_formula").into(),
            );
            let free = !object.locked;
            if has("math-edit") {
                first.push(item(key, name, SOLVE, String::new(), free, Box::new(edit)));
            }
            let letters = menu.plan.as_ref().map_or(&[][..], |plan| &plan.others[..]);
            if !letters.is_empty() && has("math-values") {
                let names: Vec<String> = letters.iter().map(|letter| said(letter)).collect();
                let name = tr!("tools.math.edit.set_name", name = names.join(", "));
                let run = Box::new(|c: &mut Canvas, tx: &mut Tx| values(c, tx));
                let key = "math-values".into();
                first.push(item(key, name, NUMBER, "›".into(), free, run));
            }
        }
        _ if !has("math-do-") => {}
        Some(Ok(tasks)) => {
            first.extend(tasks.iter().enumerate().map(|(i, task)| {
                let own = task.clone();
                let run = move |c: &mut Canvas, tx: &mut Tx| {
                    c.math.menu = None;
                    if let Some(object) = subject(c) {
                        solution_player::start(c, &object, own.clone(), tx);
                    }
                };
                let (key, none) = (format!("math-do-{i}"), String::new());
                item(key, task.name(), SOLVE, none, true, Box::new(run))
            }));
        }
        waits => {
            let nothing = Box::new(|_: &mut Canvas, _: &mut Tx| {});
            let none = String::new();
            let solve = item(
                "math-do-0".into(),
                tr!("tools.math.edit.solve").into(),
                SOLVE,
                none,
                false,
                nothing,
            );
            let why = match waits {
                Some(Err(why)) => why,
                _ => tr!("tools.math.edit.looking_at_it"),
            };
            let failed = matches!(waits, Some(Err(_)));
            first.extend([solve, reason(why)]);
            if failed
                && symbolic::WORKS
                && has("math-engine")
                && !symbolic::here()
                && !super::fetching_engine(c)
            {
                let size = crate::file::import::weight(symbolic::ENGINE.size());
                let get = |c: &mut Canvas, _: &mut Tx| {
                    c.math.menu = None;
                    super::fetch_engine(c);
                };
                let name = tr!("engine.get_a_stronger_one").into();
                first.push(item("math-engine".into(), name, FETCH, size, true, Box::new(get)));
            }
        }
    }
    let name = if body.is_some() {
        tr!("tools.math.edit.show_as_graph")
    } else {
        tr!("tools.math.edit.change_the_style")
    };
    if has("math-graph") {
        first.push(styles(name));
        first.extend(undrawn);
    }

    // With one letter, or one that was clicked, it says which.
    let page = |key: &str, page: Page, letters: Vec<String>, names: [&str; 2], icon| {
        let first = letters.first().map(|letter| said(letter));
        let first = first.filter(|_| {
            menu.clicked && letters.first() == menu.letters.first() || letters.len() == 1
        });
        let name = first.map_or_else(
            || names[0].to_owned(),
            |own| crate::interface::i18n::interpolate(names[1], &[("letter", own.to_string())]),
        );
        let works = !letters.is_empty() && !object.locked;
        let run = move |c: &mut Canvas, tx: &mut Tx| turn(c, page, &letters, tx);
        item(key.into(), name, icon, "›".into(), works, Box::new(run))
    };
    let those = |fits: fn(&MathBody, &str) -> bool| -> Vec<String> {
        let all = menu
            .letters
            .iter()
            .filter(|letter| body.is_some_and(|body| fits(body, letter)));
        all.cloned().collect()
    };
    let act = |key: &str, action: Action| {
        item(
            key.into(),
            action.name(c).into(),
            icons::action(action),
            action.keys().join("+"),
            action.works(c),
            Box::new(move |c, _| {
                c.math.menu = None;
                action.run(c);
            }),
        )
    };
    let hint = |command| key_bindings::caps(command).join("+");
    let mut second: Vec<El> = Vec::new();
    if body.is_some() && has("math-highlight") {
        second.extend([
            page(
                "math-highlight",
                Page::Highlight,
                menu.letters.clone(),
                [
                    tr!("tools.words.highlight"),
                    tr!("tools.math.edit.highlight"),
                ],
                icons::HIGHLIGHTER,
            ),
            page(
                "math-number",
                Page::Number,
                those(MathBody::counts),
                [
                    tr!("tools.math.edit.replace_a_letter_with_a_number"),
                    tr!("tools.math.edit.replace_with_a_number"),
                ],
                NUMBER,
            ),
            page(
                "math-name",
                Page::Name,
                those(MathBody::changes),
                [
                    tr!("tools.math.edit.rename_a_letter"),
                    tr!("tools.math.edit.rename"),
                ],
                NAME,
            ),
        ]);
    }
    if has("math-latex") {
        second.push(item(
            "math-latex".into(),
            tr!("tools.math.edit.copy_as_latex").into(),
            CODE,
            String::new(),
            true,
            Box::new(|c, tx| {
                c.math.menu = None;
                let source = match subject(c).as_deref().map(|o| &o.body) {
                    Some(Body::Math(body)) => body.source.clone(),
                    Some(Body::Graph(body)) => body.source.clone(),
                    _ => return,
                };
                if crate::together::withholds(c) {
                    return;
                }
                tx.copy(source);
                c.say(tr!("tools.math.latex_copied"));
            }),
        ));
    }
    second.push(item(
            "math-shot".into(),
            tr!("tools.math.edit.copy_as_picture").into(),
            SHOT,
            String::new(),
            true,
            Box::new(|c, tx| {
                c.math.menu = None;
                picture(c, tx);
            }),
        ));
    let third = vec![
        item(
            "math-copy".into(),
            tr!("edit.copy").into(),
            COPY,
            hint(Command::Copy),
            true,
            Box::new(|c, tx| {
                c.math.menu = None;
                clipboard::copy(c, tx);
            }),
        ),
        act("math-duplicate", Action::Duplicate),
        act("math-front", Action::Front),
        act("math-back", Action::Back),
        act("math-lock", Action::Lock),
    ];
    let properties = has("math-properties").then(|| {
        item(
            "math-properties".into(),
            tr!("tools.image.edit.properties").into(),
            SLIDERS,
            hint(Command::Properties),
            true,
            Box::new(|c, _| {
                c.math.menu = None;
                properties(c);
            }),
        )
    });
    let last = vec![act("math-delete", Action::Delete)];
    ruled(surface, vec![first, second, third, properties.into_iter().collect(), last], t)
}

/// The way back to the whole menu, over a page of it.
fn heading(name: &'static str, t: &Theme) -> El {
    menu_item("math-return", name, (t.ink, t.icon), RETURN, t).on_press(
        |c: &mut Canvas, _: &mut Tx| {
            back(c);
        },
    )
}

fn colors(menu: &Menu, body: &MathBody, surface: El, t: &Theme) -> El {
    /// Letters that show without scrolling.
    const MOST: usize = 7;
    const HIGH: f32 = 32.0;
    let rows = menu.letters.iter().map(|letter| {
        let own = body.highlights.iter().find(|one| one.letter == *letter);
        let now = own.map(|one| one.color);
        let choices = std::iter::once((tr!("tools.words.no_highlight"), None))
            .chain(INKS[3..].iter().map(|&(name, rgb)| (name, Some(rgb))));
        row()
            .h(HIGH)
            .px(8.0)
            .gap(7.0)
            .items_center()
            .role("radiogroup")
            .label(tr!("tools.math.edit.highlight_name", name = said(letter)))
            .child(sign(letter, t))
            .child(el().grow(1.0))
            .children(choices.map(|(name, rgb)| {
                let on = now == rgb;
                let id = rgb.map_or("none".into(), |rgb| format!("{rgb:06x}"));
                let letter = letter.clone();
                pressable(format!("math-light-{letter}-{id}"), name, t, move |c, _| {
                    change(c, |body| {
                        let mut body = body.clone();
                        body.highlight(&letter, rgb);
                        body
                    });
                })
                .role("radio")
                .checked(on)
                .help(name)
                .center()
                .size(20.0, 20.0)
                .radius(7.0)
                .fill(rgb.map_or(t.highlight.alpha(0.0), Color::srgb))
                .border(
                    if on { 2.0 } else { 1.0 },
                    if on {
                        t.on_selected
                    } else {
                        t.highlight.alpha(0.18)
                    },
                )
                .hover_scale(1.1)
                .press_scale(0.9)
                .hover_motion(HOVER, LEAVE)
                .press_motion(PRESS, RELEASE)
                .children((rgb.is_none()).then(|| line_icon(icons::SLASH, 12.0, t.quiet)))
            }))
    });
    let clear = menu_item(
        "math-light-clear",
        tr!("tools.math.edit.clear_all_highlights"),
        (t.ink, t.icon),
        icons::CLEAR,
        t,
    )
    .on_press(|c: &mut Canvas, _: &mut Tx| {
        change(c, |body| MathBody {
            highlights: Vec::new(),
            ..body.clone()
        });
    });
    surface
        .child(heading(tr!("tools.words.highlight"), t))
        .child(
            col()
                .key("math-lights")
                .h(HIGH * menu.letters.len().min(MOST) as f32)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .children(rows),
        )
        .child(el().h(1.0).mx(8.0).my(4.0).fill(hairline(t)))
        .child(off(clear, body.highlights.is_empty()))
}

/// The styles of a graph. Those that would mislead cannot be picked.
fn styles(menu: &Menu, object: &Object, surface: El, t: &Theme) -> El {
    let (name, now) = match &object.body {
        Body::Graph(body) => (
            tr!("tools.math.edit.change_the_style"),
            Some(body.look.chart.form),
        ),
        _ => (tr!("tools.math.edit.show_as_graph"), None),
    };
    let rows = FORMS.into_iter().map(|form| {
        let name = crate::interface::i18n::label(Form::NAMES[form as usize]);
        let on = now == Some(form);
        let works = |plan: &Plan| fits(form, plan.curves(), plan.shaded());
        let works = menu.plan.as_ref().is_ok_and(works);
        let colors = (t.ink, if on { t.ink } else { t.icon });
        let row = menu_item(
            format!("math-graph-{name}"),
            name,
            colors,
            icons::form(form),
            t,
        )
        .checked(on)
        .on_press(move |c: &mut Canvas, tx: &mut Tx| pick(c, form, tx));
        off(row, !works)
    });
    surface.child(heading(name, t)).children(rows)
}

/// Asks for a number for each letter that is not along an axis.
fn numbers(menu: &Menu, surface: El, t: &Theme) -> El {
    let rows = menu.values.iter().enumerate().map(|(i, (letter, edit))| {
        let wrong = menu.odd == Some(i);
        let input = text_input(edit, TextStyle::new(13.5, 500.0))
            .single_line()
            .key(value_key(i))
            .label(tr!("tools.math.edit.number_for_name", name = said(letter)))
            .placeholder(tr!("tools.math.edit.number"), t.quiet)
            .invalid(wrong)
            .grow(1.0)
            .h(32.0)
            .padding(8.0)
            .radius(8.0)
            .color(t.ink)
            .fill(well(t))
            .border(1.0, if wrong { t.danger } else { hairline(t) })
            .on_edit_opt(move |c: &mut Canvas| {
                let menu = c.math.menu.as_mut()?;
                menu.odd = None;
                menu.values.get_mut(i).map(|(_, edit)| edit)
            })
            .on_submit(move |c: &mut Canvas, tx: &mut Tx| {
                // Enter goes on to the next one that is still empty.
                let menu = c.math.menu.as_ref();
                let mut later = menu
                    .into_iter()
                    .flat_map(|menu| &menu.values)
                    .enumerate()
                    .skip(i + 1);
                match later.find(|(_, (_, edit))| edit.text.is_empty()) {
                    Some((next, _)) => tx.focus(value_key(next), true),
                    None => give(c, tx),
                }
            });
        row()
            .gap(6.0)
            .items_center()
            .child(sign(letter, t))
            .child(text("=").color(t.ink))
            .child(input)
    });
    let wrong = menu.odd.is_some().then(|| {
        text(tr!("tools.math.edit.type_a_number_such_as_3_2"))
            .font(TextStyle::new(11.5, 460.0))
            .color(t.danger)
            .role("alert")
            .wrap()
    });
    surface
        .child(heading(
            tr!("tools.math.edit.what_do_the_letters_stand_for"),
            t,
        ))
        .child(
            col()
                .px(8.0)
                .pb(8.0)
                .pt(4.0)
                .gap(8.0)
                .children(rows)
                .children(wrong)
                .child(row().child(el().grow(1.0)).child(choice(
                    "math-give",
                    tr!("tools.math.edit.draw"),
                    true,
                    t,
                    give,
                ))),
        )
}

/// Picks a letter, and what is to stand in its place.
fn typing(menu: &Menu, body: &MathBody, surface: El, t: &Theme) -> El {
    let number = menu.page == Page::Number;
    let (name, hint, main) = if number {
        (
            tr!("tools.math.edit.replace_with_a_number_2"),
            tr!("tools.math.edit.number"),
            tr!("file.view.replace"),
        )
    } else {
        (
            tr!("tools.math.edit.rename_a_letter"),
            tr!("tools.math.edit.new_letter"),
            tr!("sidebar.rename"),
        )
    };
    let fits = |letter: &&String| {
        if number {
            body.counts(letter)
        } else {
            body.changes(letter)
        }
    };
    let letters = menu.letters.iter().filter(fits).map(|letter| {
        let on = *letter == menu.letter;
        let own = letter.clone();
        pressable(
            format!("math-letter-{letter}"),
            said(letter),
            t,
            move |c, tx| {
                if let Some(menu) = &mut c.math.menu {
                    menu.letter.clone_from(&own);
                }
                tx.focus(field_key(), true);
            },
        )
        .role("radio")
        .checked(on)
        .center()
        .size(34.0, 30.0)
        .radius(8.0)
        .fill(if on { picked_fill(t)[0] } else { well(t) })
        .child(sign(letter, t))
    });
    let letters: Vec<El> = letters.collect();
    let input = text_input(&menu.typed, TextStyle::new(13.5, 500.0))
        .single_line()
        .key(field_key())
        .label(hint)
        .placeholder(hint, t.quiet)
        .invalid(menu.wrong)
        .grow(1.0)
        .h(32.0)
        .padding(8.0)
        .radius(8.0)
        .color(t.ink)
        .fill(well(t))
        .border(1.0, if menu.wrong { t.danger } else { t.focus })
        .on_edit_opt(|c: &mut Canvas| {
            let menu = c.math.menu.as_mut()?;
            menu.wrong = false;
            Some(&mut menu.typed)
        })
        .on_submit(take);
    let wrong = if number {
        tr!("tools.math.edit.type_a_number_such_as_3_2")
    } else {
        tr!("tools.math.edit.type_one_letter_or_a_greek_one")
    };
    let wrong = menu.wrong.then(|| {
        text(wrong)
            .font(TextStyle::new(11.5, 460.0))
            .color(t.danger)
            .role("alert")
            .wrap()
    });
    surface.child(heading(name, t)).child(
        col()
            .px(8.0)
            .pb(8.0)
            .pt(4.0)
            .gap(8.0)
            .child(
                row()
                    .gap(5.0)
                    .flex_wrap()
                    .role("radiogroup")
                    .label(tr!("paper.letter"))
                    .children(letters),
            )
            .child(row().gap(6.0).items_center().child(input).child(choice(
                "math-take",
                main,
                true,
                t,
                take,
            )))
            .children(wrong),
    )
}

#[cfg(test)]
mod tests {
    use super::super::tests::{app, sources, wait, write};
    use super::*;
    use crate::object::frame::Frame;
    use crate::tools::Source;
    use rune::{PointerButton, Runtime};

    fn board(source: &str) -> Runtime<Canvas> {
        let mut app = app(Source::Trace);
        app.update(|c, _| {
            let body = MathBody::new(source, &[], Look::default());
            let mut frame = body.fit(&Frame::around([0.0; 4]));
            frame.center = c.world([500.0, 300.0]);
            c.commit_objects(vec![Arc::new(Object::new(frame, Body::Math(body)))]);
            c.set_tool(Tool::Select);
        });
        wait(&mut app, 0.1);
        app
    }

    fn press(app: &mut Runtime<Canvas>, key: &str) {
        let (x, y) = app.find(key).unwrap_or_else(|| panic!("no {key}"));
        app.pointer_down(x, y);
        app.pointer_up(x, y);
        wait(app, 0.4);
    }

    fn right(app: &mut Runtime<Canvas>, from: [f32; 2], to: [f32; 2]) {
        app.pointer_move(from[0], from[1]);
        app.button_down(from[0], from[1], PointerButton::Secondary);
        if from != to {
            app.pointer_move(to[0], to[1]);
        }
        app.button_up(to[0], to[1], PointerButton::Secondary);
        wait(app, 0.4);
    }

    #[test]
    fn a_right_click_opens_the_menu_and_a_right_drag_still_pans() {
        let mut app = board("3x+5=20");
        let id = app.state.objects()[0].id;
        let origin = app.state.board_view().origin;
        right(&mut app, [500.0, 300.0], [560.0, 340.0]);
        assert!(app.state.math.menu.is_none());
        assert_ne!(app.state.board_view().origin, origin);
        right(&mut app, [560.0, 340.0], [560.0, 340.0]);
        assert_eq!(app.state.selection, [id]);
        assert!(app.find("math-menu").is_some());
        assert!(app.find("math-do-0").is_some());
        app.update(|c, _| assert!(back(c)));
        assert!(app.state.math.menu.is_none());
    }

    #[test]
    fn a_formula_becomes_a_graph_once_its_letters_have_numbers() {
        let mut app = board("y = ax");
        right(&mut app, [500.0, 300.0], [500.0, 300.0]);
        press(&mut app, "math-graph");
        press(&mut app, "math-graph-Line");
        assert_eq!(app.state.objects().len(), 1, "it asks for a first");
        write(&mut app, "-2");
        press(&mut app, "math-give");
        assert!(app.state.math.menu.is_none());
        let Body::Graph(body) = &app.state.objects()[1].body else {
            panic!("a graph");
        };
        assert_eq!(body.number("a"), Some(-2.0));
        app.update(|c, _| c.undo());
        assert_eq!(app.state.objects().len(), 1);
    }

    #[test]
    fn a_highlight_and_a_number_are_steps_to_undo() {
        let mut app = board("3x+5=20");
        right(&mut app, [500.0, 300.0], [500.0, 300.0]);
        press(&mut app, "math-highlight");
        press(&mut app, "math-light-x-c94f4a");
        let lights = |c: &Canvas| match &c.objects()[0].body {
            Body::Math(body) => body.highlights.len(),
            _ => 0,
        };
        assert_eq!(lights(&app.state), 1);
        press(&mut app, "math-light-clear");
        assert_eq!(lights(&app.state), 0);
        app.update(|c, _| c.undo());
        assert_eq!(lights(&app.state), 1);
        press(&mut app, "math-return");
        press(&mut app, "math-number");
        write(&mut app, "3");
        press(&mut app, "math-take");
        assert_eq!(sources(&app.state), [r"3 \cdot 3+5=20"]);
        app.update(|c, _| c.undo());
        assert_eq!(sources(&app.state), ["3x+5=20"]);
    }
}
