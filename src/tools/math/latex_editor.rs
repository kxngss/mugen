//! The box LaTeX is typed in, with what comes of it under the field and things to insert.

use super::symbols::{self, TABS, sample};
use super::{
    GAP, Turn, beside, choice, convert, drawn, floating, formula_menu, paper, solution_player,
};
use crate::canvas::Canvas;
use crate::interface::motion::{PRESS, RELEASE};
use crate::interface::panel_controls::{hairline, picked_fill, pressable, well};
use crate::interface::theme::Theme;
use crate::math::solver::graph::plan;
use crate::object::frame::Frame;
use crate::object::math::{Look, MathBody, Set, Wrong, bare, lit, macros, set};
use crate::object::{Body, Object, fresh};
use crate::tools::{Enter, Tool};
use rune::{
    Color, Drag, El, Family, Key, KeyEvent, Mods, Phase, ScrollSpec, Span, TextEdit, TextStyle, Tx,
    col, el, row, text, text_input,
};
use std::cell::RefCell;
use std::sync::Arc;

/// Key of the field. It begins like those of the bar's settings, so the keys typed there do nothing
/// else.
pub const FIELD: &str = "type-latex";
const WIDE: f32 = 420.0;
const PAD: f32 = 10.0;
/// The most the field grows to before it scrolls, and the room a preview gets.
const FIELD_HIGH: f32 = 180.0;
const PREVIEW: [f32; 2] = [60.0, 150.0];
/// Height of what can be inserted, and the size of one of them.
const GRID: f32 = 108.0;
const CELL: [f32; 2] = [36.0, 34.0];

/// What the box is for.
pub enum For {
    /// A new formula, where the user clicked or in the middle of the view.
    New(Option<[f64; 2]>),
    /// This one on the board.
    Old(Arc<Object>),
    /// Something that was read and is not quite right.
    Read(Turn),
}

pub struct Sheet {
    pub edit: TextEdit,
    what: For,
    /// The id of a new formula, and where its middle goes.
    id: u64,
    at: [f64; 2],
    /// What is wrong, once it was to be placed, and the LaTeX it is wrong in.
    wrong: Option<(String, Wrong)>,
    /// The kind of things to insert that shows. The first are the recent formulas.
    tab: usize,
    /// The last preview there was, for while something is only half typed.
    shown: RefCell<Option<Arc<Set>>>,
}

impl Sheet {
    /// The LaTeX without the signs around it, and where in the field it begins.
    fn source(&self) -> (&str, usize) {
        let part = bare(&self.edit.text);
        (&self.edit.text[part.clone()], part.start)
    }

    /// The formula it is for as it is on the board now, however it was changed since.
    fn old(&self, c: &Canvas) -> Option<Arc<Object>> {
        let For::Old(object) = &self.what else {
            return None;
        };
        let there = c.objects().iter().find(|o| o.id == object.id);
        Some(there.unwrap_or(object).clone())
    }

    fn look(&self, c: &Canvas) -> Look {
        match self.old(c).as_ref().map(|object| &object.body) {
            Some(Body::Math(body)) => body.look.clone(),
            Some(Body::Graph(_)) => Look::default(),
            _ => c.kit.now.math.look.clone(),
        }
    }

    /// The user's own commands, and those that came with the formula.
    fn macros(&self, c: &Canvas) -> Vec<[String; 2]> {
        let (mut all, _) = macros(&c.kit.now.math.latex.macros);
        let old = self.old(c);
        let own = match old.as_ref().map(|object| &object.body) {
            Some(Body::Math(body)) => &body.macros[..],
            Some(Body::Graph(body)) => &body.macros[..],
            _ => &[],
        };
        for own in own {
            if all.iter().all(|one| one[0] != own[0]) {
                all.push(own.clone());
            }
        }
        all
    }

    /// Why the graph the box is for would show nothing.
    fn undrawn(&self, c: &Canvas) -> Option<String> {
        let old = self.old(c)?;
        let Body::Graph(_) = &old.body else {
            return None;
        };
        let (source, _) = self.source();
        let plan = (!source.is_empty()).then(|| plan(source, solution_player::style(), &[]))?;
        plan.err().map(|why| why.replace('$', ""))
    }

    fn set(&self, c: &Canvas) -> Result<Arc<Set>, Wrong> {
        let (source, from) = self.source();
        let highlights = match self.old(c).as_ref().map(|object| &object.body) {
            Some(Body::Math(body)) => body.highlights.clone(),
            Some(Body::Graph(body)) => body.highlights.clone(),
            _ => Vec::new(),
        };
        lit(source, &self.macros(c), &self.look(c), &highlights).map_err(|wrong| Wrong {
            at: wrong.at.start + from..wrong.at.end + from,
            ..wrong
        })
    }
}

/// Whether what the box is for cannot go on the board, which is then said.
fn barred(c: &mut Canvas, what: &For) -> bool {
    match what {
        For::New(_) => c.barred(),
        _ => crate::together::barred(c),
    }
}

/// Opens the box, with what was left in it if that was for the same thing.
pub fn open(c: &mut Canvas, what: For, tx: &mut Tx) {
    c.finish_editing();
    if barred(c, &what) {
        return;
    }
    let [l, t, r, b] = c.world_view();
    let mut at = [(l + r) / 2.0, (t + b) / 2.0];
    let (words, id) = match &what {
        For::New(place) => {
            at = place.unwrap_or(at);
            (String::new(), Some(None))
        }
        For::Old(object) => match &object.body {
            Body::Math(body) => (body.source.clone(), Some(Some(object.id))),
            Body::Graph(body) => (body.source.clone(), Some(Some(object.id))),
            _ => return,
        },
        For::Read(turn) => (turn.found[0].source.clone(), None),
    };
    let left = c.math.draft.take_if(|(own, _)| Some(*own) == id);
    let mut edit = TextEdit::new(left.map_or(words, |(_, words)| words));
    edit.set_caret(edit.text.len());
    c.math.sheet = Some(Sheet {
        edit,
        what,
        id: fresh(),
        at,
        wrong: None,
        tab: usize::from(c.kit.recent_math.is_empty() || c.kit.now.math.latex.recent < 1.0),
        shown: RefCell::default(),
    });
    tx.focus_when_shown(FIELD, false);
}

/// Whether the box has something in it that is not on the board.
pub fn typing(c: &Canvas) -> bool {
    c.math.sheet.as_ref().is_some_and(|sheet| {
        let (source, _) = sheet.source();
        match sheet.old(c).as_ref().map(|object| &object.body) {
            Some(Body::Math(body)) => body.source != source,
            Some(Body::Graph(body)) => body.source != source,
            _ => !source.is_empty(),
        }
    })
}

/// Closes the box and leaves the board as it is.
pub fn cancel(c: &mut Canvas, tx: &mut Tx) {
    c.math.sheet = None;
    tx.blur();
}

/// A press on the board opens the box there. One that is open is done first, unless it only came up
/// by itself or has nothing in it: then it moves there.
pub fn drag(c: &mut Canvas, d: &Drag, tx: &mut Tx) {
    if d.phase != Phase::Up || d.cancelled() || d.escaped() {
        return;
    }
    let at = c.world([d.x, d.y]);
    if let Some(sheet) = &mut c.math.sheet
        && let For::New(place) = &mut sheet.what
        && (place.is_none() || sheet.edit.text.trim().is_empty())
    {
        *place = Some(at);
        sheet.at = at;
        return tx.focus_when_shown(FIELD, false);
    }
    if c.math.sheet.is_some() && !done(c, tx) {
        return;
    }
    let near = 2.0 / c.zoom();
    let own = |o: &&Arc<Object>| {
        matches!(o.body, Body::Math(_)) && !o.locked && c.reaches(o) && o.hit(at, near)
    };
    let id = c.near(at, near).find(own).map(|o| o.id);
    match id {
        Some(id) => super::enter(c, id, tx),
        None => open(c, For::New(Some(at)), tx),
    }
}

/// Enter: the formula takes the place of the box. With the box set to stay, the next one opens under
/// it.
fn enter(c: &mut Canvas, tx: &mut Tx) {
    let new = match &c.math.sheet {
        Some(sheet) => {
            let blank = sheet.source().0.is_empty();
            (matches!(sheet.what, For::New(_)) && !blank).then_some((sheet.id, sheet.at))
        }
        None => return,
    };
    let old = c.math.sheet.as_ref().and_then(|sheet| sheet.old(c));
    if !done(c, tx) {
        return;
    }
    tx.blur();
    if let Some(old) = old {
        formula_menu::ask(c, old.id, tx);
    }
    let Some((id, [x, y])) = new else { return };
    let Some(placed) = c.objects().iter().find(|o| o.id == id) else {
        return;
    };
    if c.kit.now.math.latex.stay {
        let down = placed.frame.size[1] + f64::from(GAP) / c.zoom();
        open(c, For::New(Some([x, y + down])), tx);
    } else {
        c.set_tool(Tool::Select);
        c.selection = vec![id];
    }
}

/// Makes a formula of what is in the box and closes it. If there is a mistake in it, the box stays
/// and tells what is wrong.
fn done(c: &mut Canvas, tx: &mut Tx) -> bool {
    let Some(mut sheet) = c.math.sheet.take() else {
        return true;
    };
    let source = sheet.source().0.to_owned();
    if !source.is_empty()
        && let Err(wrong) = sheet.set(c)
    {
        sheet.edit.set_selection(wrong.at.start, wrong.at.end);
        sheet.wrong = Some((sheet.edit.text.clone(), wrong));
        c.math.sheet = Some(sheet);
        tx.focus_when_shown(FIELD, false);
        return false;
    }
    if barred(c, &sheet.what) {
        c.math.sheet = Some(sheet);
        return false;
    }
    if let For::Read(turn) = &mut sheet.what {
        if !source.is_empty() {
            turn.found[0].source = source;
            convert(c, turn.clone(), tx);
        }
    } else {
        put(c, &sheet);
    }
    true
}

/// Puts what is in the box on the board. An old formula with nothing left in it goes away.
fn put(c: &mut Canvas, sheet: &Sheet) {
    let (source, _) = sheet.source();
    let macros = sheet.macros(c);
    let mut list = c.objects().to_vec();
    if let Some(old) = sheet.old(c) {
        let there = list.iter().position(|o| o.id == old.id);
        let (before, frame, body) = match &old.body {
            Body::Math(body) => {
                let next = body.rewritten(source, &macros);
                (&body.source, next.fit(&old.frame), Body::Math(next))
            }
            // A graph is more than its formula, so without one it stays as it was.
            Body::Graph(_) if source.is_empty() => return,
            Body::Graph(body) => {
                let next = body.rewritten(source, &macros, solution_player::style());
                (&body.source, old.frame, Body::Graph(next))
            }
            _ => return,
        };
        if there.is_some() && before == source {
            return;
        }
        let next = old.with(|o| {
            o.frame = frame;
            o.body = body;
        });
        match there {
            Some(at) if source.is_empty() => _ = list.remove(at),
            Some(at) => list[at] = next,
            None if source.is_empty() => {}
            None => list.push(next),
        }
    } else if !source.is_empty() {
        let body = MathBody::new(source, &macros, c.kit.now.math.look.clone());
        let mut frame = body.fit(&Frame::around([0.0; 4]));
        frame.center = sheet.at;
        let mut object = Object::new(frame, Body::Math(body));
        object.id = sheet.id;
        list.push(Arc::new(object));
    }
    c.commit_objects(list);
    if !source.is_empty() {
        c.kit.recall(source);
    }
}

/// Something else begins on the board. What is typed is placed, or kept for the next time the box
/// opens if there is a mistake in it.
pub fn leave(c: &mut Canvas) {
    let Some(sheet) = c.math.sheet.take() else {
        return;
    };
    if !matches!(sheet.what, For::Read(_)) && (sheet.source().0.is_empty() || sheet.set(c).is_ok())
    {
        return put(c, &sheet);
    }
    let id = match &sheet.what {
        For::Old(object) => Some(object.id),
        _ => None,
    };
    c.math.draft = Some((id, sheet.edit.text.clone()));
    c.say(tr!("tools.math.sheet.the_latex_is_not_finished_it_waits"));
}

fn key(c: &mut Canvas, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let set = &c.kit.now.math.latex;
    let (adds, brackets) = (set.enter == Enter::Line, set.brackets);
    let Some(sheet) = &mut c.math.sheet else {
        return false;
    };
    let edit = &mut sheet.edit;
    match &ev.key {
        Key::Escape => cancel(c, tx),
        Key::Enter if adds != ev.mods.shift && !ev.mods.cmd => line(edit),
        Key::Enter => enter(c, tx),
        Key::Tab if matches!(ev.mods, Mods::NONE | Mods::SHIFT) => {
            let Some(at) = gap(&edit.text, edit.focus, ev.mods.shift) else {
                return false;
            };
            edit.set_caret(at);
        }
        Key::Backspace if brackets && ev.mods == Mods::NONE => return unpair(edit),
        Key::Text(typed) if brackets => return pair(edit, typed),
        _ => return false,
    }
    true
}

fn selection(edit: &TextEdit) -> (usize, usize) {
    (edit.anchor.min(edit.focus), edit.anchor.max(edit.focus))
}

/// Begins another line, in the field and in the formula.
fn line(edit: &mut TextEdit) {
    let before = edit.text[..selection(edit).0].trim_end();
    let last = before.rsplit('\n').next().unwrap_or_default().trim_start();
    let begins = last.starts_with(r"\begin{") && last.ends_with('}');
    let ended = before.is_empty() || before.ends_with(r"\\") || begins;
    edit.insert(if ended { "\n" } else { " \\\\\n" });
}

/// Whether the sign after this belongs to a backslash.
fn escaped(before: &str) -> bool {
    (before.len() - before.trim_end_matches('\\').len()) % 2 == 1
}

/// Closes a bracket along with opening it, and steps over one that is there already.
fn pair(edit: &mut TextEdit, typed: &str) -> bool {
    let (from, to) = selection(edit);
    let escaped = escaped(&edit.text[..from]);
    let next = edit.text[to..].chars().next();
    let close = match typed {
        "{" if escaped => r"\}",
        "{" => "}",
        "(" if !escaped => ")",
        "[" if !escaped => "]",
        "}" | ")" | "]" if from == to && !escaped && next == typed.chars().next() => {
            edit.set_caret(to + 1);
            return true;
        }
        _ => return false,
    };
    // In front of something it is there to go around that.
    if from == to && next.is_some_and(|c| c.is_alphanumeric() || c == '\\') {
        return false;
    }
    let held = edit.text[from..to].to_owned();
    edit.insert(&format!("{typed}{held}{close}"));
    edit.set_selection(from + 1, from + 1 + held.len());
    true
}

/// Takes both brackets away when there is nothing between them.
fn unpair(edit: &mut TextEdit) -> bool {
    let (from, to) = selection(edit);
    let empty = |pair: &str| {
        from == to
            && edit.text[..from].ends_with(&pair[..1])
            && edit.text[to..].starts_with(&pair[1..])
            && !escaped(&edit.text[..from - 1])
    };
    if !["{}", "()", "[]"].into_iter().any(empty) {
        return false;
    }
    edit.set_selection(from - 1, from + 1);
    edit.insert("");
    true
}

/// The next place that waits to be filled, or the one before: between empty brackets, or in a cell
/// with nothing in it. Without one, what is behind the next closing bracket.
fn gap(source: &str, from: usize, back: bool) -> Option<usize> {
    let empty = |at: usize| {
        let around = source.get(at.checked_sub(1)?..at + 1)?;
        matches!(around, "{}" | "[]" | "  ").then_some(at)
    };
    if back {
        return (1..from).rev().find_map(empty);
    }
    let close = || {
        let after = source.get(from..)?;
        after.find(['}', ')', ']']).map(|at| from + at + 1)
    };
    (from + 1..source.len()).find_map(empty).or_else(close)
}

/// Puts LaTeX where the caret is, around what is selected.
fn insert(edit: &mut TextEdit, piece: &str) {
    let (from, to) = selection(edit);
    let held = edit.text[from..to].to_owned();
    let Some((before, after)) = piece.split_once(symbols::GAP) else {
        // A command ends where the next letter does not go on with it.
        let ends = piece.ends_with(|c: char| c.is_ascii_alphabetic());
        return edit.insert(&format!("{piece}{}", if ends { " " } else { "" }));
    };
    edit.insert(&format!("{before}{held}{after}"));
    let at = from + before.len() + held.len();
    // With its first gap filled, the next one is up.
    let next = || gap(&edit.text[..at + after.len()], at, false);
    let at = if held.is_empty() {
        at
    } else {
        next().unwrap_or(at)
    };
    edit.set_caret(at);
}

/// Where in the LaTeX something is, for people.
fn place(source: &str, at: usize) -> String {
    let before = source.get(..at).unwrap_or(source);
    let line = before.matches('\n').count() + 1;
    let letter = before.chars().rev().take_while(|c| *c != '\n').count() + 1;
    if source.trim_end().contains('\n') {
        tr!(
            "tools.math.sheet.line_line_character_letter",
            line = line,
            letter = letter
        )
    } else {
        tr!("tools.math.sheet.character_letter", letter = letter)
    }
}

pub fn view(c: &Canvas, window: (f32, f32)) -> Option<El> {
    let sheet = c.math.sheet.as_ref()?;
    let t = c.theme();
    let latex = &c.kit.now.math.latex;
    let [left, highest, right, lowest] = crate::interface::layout::over_page(c, GAP, window);
    let wide = WIDE.min(right - left);
    let inner = wide - 2.0 * PAD;
    let done = (!sheet.source().0.is_empty()).then(|| sheet.set(c));

    let (field, field_high) = field(sheet, latex.size as f32, inner, t);
    let look = sheet.look(c);
    let ink = look.ink(c.paper().ink(t));
    let preview = latex.preview.then(|| {
        let now = done.as_ref().and_then(|done| done.as_ref().ok());
        if let Some(set) = now {
            *sheet.shown.borrow_mut() = Some(set.clone());
        } else if done.is_none() {
            *sheet.shown.borrow_mut() = None;
        }
        let shown = sheet.shown.borrow().clone();
        let high = shown.as_ref().map_or(0.0, |set| set.size[1] as f32 * 28.0);
        let high = (high + 24.0).clamp(PREVIEW[0], PREVIEW[1]).round();
        let formula = shown.map(|set| {
            drawn(&set, ink, [inner - 24.0, high - 16.0], 28.0)
                .absolute(12.0, 8.0)
                .layer_opacity(if now.is_some() { 1.0 } else { 0.4 })
        });
        let nothing = formula.is_none().then(|| {
            let ink = c.paper().ink(t).alpha(0.45);
            row().absolute(0.0, 0.0).size(inner, high).center().child(
                text(tr!("export.window.preview"))
                    .font(TextStyle::new(12.5, 460.0))
                    .color(ink),
            )
        });
        let paper = paper(c, &look, [inner, high])
            .key("math-preview")
            .role("img")
            .label(tr!("export.window.preview"))
            .children(formula)
            .children(nothing);
        (paper, high)
    });

    let feet = 34.0;
    let mut size = [wide, 2.0 * PAD + field_high + 8.0 + feet];
    size[1] += preview.as_ref().map_or(0.0, |(_, high)| high + 8.0);
    let tools = 26.0 + 6.0 + GRID + 8.0;
    let tools_fit = latex.symbols && size[1] + tools <= lowest - highest;
    size[1] += if tools_fit { tools } else { 0.0 };

    let [x, y] = match &sheet.what {
        For::New(_) => {
            let [x, y] = c.board_view().point(sheet.at);
            [
                (x - wide / 2.0).clamp(left, (right - wide).max(left)),
                (y - size[1] / 2.0).clamp(highest, (lowest - size[1]).max(highest)),
            ]
        }
        For::Old(object) => {
            let area = sheet.old(c).as_ref().unwrap_or(object).frame.bounds(0.0);
            beside(c, area, size, window)
        }
        For::Read(turn) => beside(c, turn.area, size, window),
    };
    let foot = row()
        .h(feet)
        .items_center()
        .gap(6.0)
        .child(
            message(c, sheet, done.and_then(Result::err), t)
                .w(inner - 146.0)
                .shrink(),
        )
        .child(el().grow(1.0))
        .child(choice(
            "math-cancel",
            tr!("common.cancel"),
            false,
            t,
            cancel,
        ))
        .child(choice(
            "math-place",
            if matches!(sheet.what, For::New(_)) {
                tr!("tools.math.sheet.place")
            } else {
                tr!("tools.math.sheet.done")
            },
            true,
            t,
            enter,
        ));
    let card = floating("math-sheet", "LaTeX", size, [x, y], t).child(
        col()
            .absolute(PAD, PAD)
            .w(inner)
            .gap(8.0)
            .child(field)
            .children(preview.map(|(preview, _)| preview))
            .children(tools_fit.then(|| palette(c, sheet, inner, t)))
            .child(foot),
    );
    Some(card)
}

/// The field, and how high it is.
fn field(sheet: &Sheet, size: f32, inner: f32, t: &Theme) -> (El, f32) {
    const IN: [f32; 2] = [10.0, 8.0];
    let edit = &sheet.edit;
    let line = (size * 1.5).round();
    let font = TextStyle::new(size, 440.0)
        .family(Family::SystemMono)
        .lh(line);
    let room = inner - 2.0 * IN[0];
    let words = if edit.text.is_empty() || edit.text.ends_with('\n') {
        format!("{} ", edit.text)
    } else {
        edit.text.clone()
    };
    // The caret needs a little room after the last letter.
    let high = rune::text::measure(&words, &[], font, Some(room - 2.0)).1;
    let high = high.max(line);
    let shown = (high + 2.0 * IN[1]).min(FIELD_HIGH);
    let wrong = sheet.wrong.iter().filter(|(words, _)| *words == edit.text);
    let marks = wrong.map(|(_, wrong)| Span {
        color: Some(t.danger),
        ..Span::new(wrong.at.start, wrong.at.end)
    });
    let input = text_input(edit, font)
        .key(FIELD)
        .size(room, high)
        .color(t.ink)
        .caret_color(t.ink)
        .selection_color(t.accent.alpha(0.35))
        .spans(marks.collect::<Vec<_>>())
        .placeholder(r"\frac{a}{b}", t.quiet)
        .label("LaTeX")
        .autocorrect(false)
        .instant_changes()
        .on_edit_opt(|c: &mut Canvas| c.math.sheet.as_mut().map(|sheet| &mut sheet.edit))
        .on_key_preview(key);
    let field = col()
        .key("math-field")
        .size(inner, shown)
        .radius(8.0)
        .fill(well(t))
        .border(1.0, hairline(t))
        .scroll(ScrollSpec::default())
        .child(
            col()
                .w(inner)
                .h(high + 2.0 * IN[1])
                .px(IN[0])
                .py(IN[1])
                .child(input),
        );
    (field, shown)
}

/// What is wrong once it was to be placed, or else what is not right yet, or what the keys do.
fn message(c: &Canvas, sheet: &Sheet, now: Option<Wrong>, t: &Theme) -> El {
    let latex = &c.kit.now.math.latex;
    let told = |wrong: &Wrong| {
        let at = place(&sheet.edit.text, wrong.at.start);
        format!("{at}: {}", wrong.what)
    };
    let known = sheet
        .wrong
        .iter()
        .find(|(words, _)| *words == sheet.edit.text);
    let (_, odd) = macros(&latex.macros);
    let (words, color) = if let Some((_, wrong)) = known {
        (told(wrong), t.danger)
    } else if let Some(wrong) = now.filter(|_| latex.preview) {
        (told(&wrong), t.quiet)
    } else if let Some(why) = sheet.undrawn(c) {
        (why, t.quiet)
    } else if let Some(line) = odd.first() {
        let line = line + 1;
        (
            tr!(
                "tools.math.sheet.line_line_of_your_own_commands_defines",
                line = line
            ),
            t.quiet,
        )
    } else {
        let words = match latex.enter {
            Enter::Place => tr!("tools.math.sheet.enter_places_it_shift_enter_adds_a"),
            Enter::Line => "Shift+Enter places it, Enter adds a line",
        };
        (words.to_owned(), t.quiet)
    };
    text(words)
        .font(TextStyle::new(12.0, 460.0).lh(15.0))
        .color(color)
        .wrap()
        .max_lines(2)
        .role("status")
        .live_region(rune::LiveRegion::Polite)
}

/// Things to insert, in kinds: the recent formulas, templates, letters and signs.
fn palette(c: &Canvas, sheet: &Sheet, inner: f32, t: &Theme) -> El {
    let recent = &c.kit.recent_math;
    let recent = &recent[..recent.len().min(c.kit.now.math.latex.recent as usize)];
    let names = std::iter::once("Recent").chain(TABS.iter().map(|(name, _)| *name));
    let tabs = names.enumerate().map(|(i, name)| {
        let on = i == sheet.tab;
        let tab = pressable(
            format!("math-tab-{name}"),
            crate::interface::i18n::label(name),
            t,
            move |c, _| {
                if let Some(sheet) = &mut c.math.sheet {
                    sheet.tab = i;
                }
            },
        )
        .role("radio")
        .checked(on)
        .preserve_focus_on_press(true)
        .h(24.0)
        .px(7.0)
        .radius(7.0)
        .center()
        .child(
            text(crate::interface::i18n::label(name))
                .font(TextStyle::new(11.5, 540.0))
                .color(if on { t.ink } else { t.icon }),
        );
        if on { tab.fill(picked_fill(t)[0]) } else { tab }
    });
    let cells: Vec<El> = if sheet.tab == 0 {
        let look = Look::default();
        let own = sheet.macros(c);
        let cells = recent.iter().enumerate().map(|(i, source)| {
            let set = set(source, &own, &look).ok();
            let wide = set
                .as_ref()
                .map_or(40.0, |set| set.size[0] as f32 * 16.0 + 18.0);
            let size = [wide.clamp(CELL[0], inner - 12.0), CELL[1]];
            let piece = source.clone();
            sign(
                format!("math-recent-{i}"),
                source.clone(),
                set,
                size,
                t,
                move |c| {
                    put_in(c, &piece);
                },
            )
        });
        cells.collect()
    } else {
        let (tab, signs) = TABS[sheet.tab - 1];
        let look = Look {
            style: crate::object::math::Style::Inline,
            ..Look::default()
        };
        let cells = signs.iter().map(|one| {
            let (name, piece, _) = *one;
            let set = set(sample(one), &[], &look).ok();
            let key = format!("math-sign-{tab}-{name}");
            sign(
                key,
                crate::interface::i18n::label(name).into(),
                set,
                CELL,
                t,
                move |c| put_in(c, piece),
            )
        });
        cells.collect()
    };
    let nothing = cells.is_empty().then(|| {
        text(tr!("tools.math.sheet.formulas_you_place_show_up_here"))
            .font(TextStyle::new(12.0, 460.0))
            .color(t.quiet)
            .padding(8.0)
    });
    col()
        .gap(6.0)
        .child(
            row()
                .role("radiogroup")
                .label(tr!("tools.kind"))
                .h(26.0)
                .w(inner)
                .items_center()
                .scroll_x()
                .children(tabs),
        )
        .child(
            col()
                // Each kind begins at its top.
                .key(format!("math-signs-{}", sheet.tab))
                .role("group")
                .label(tr!("tools.math.sheet.insert"))
                .size(inner, GRID)
                .radius(8.0)
                .fill(well(t))
                .scroll(ScrollSpec::default())
                .child(row().w(inner).px(2.0).py(3.0).flex_wrap().children(cells))
                .children(nothing),
        )
}

/// One thing to insert, as it looks in a formula.
fn sign(
    key: String,
    name: String,
    set: Option<Arc<Set>>,
    size: [f32; 2],
    t: &Theme,
    press: impl Fn(&mut Canvas) + 'static,
) -> El {
    let ink: Color = t.ink;
    let shown = set.map(|set| drawn(&set, ink, [size[0] - 6.0, size[1] - 8.0], 16.0));
    pressable(key, name.clone(), t, move |c, tx| {
        press(c);
        tx.focus_when_shown(FIELD, false);
    })
    .keyboard_focus_only()
    .preserve_focus_on_press(true)
    .help(name)
    .size(size[0], size[1])
    .center()
    .radius(7.0)
    .press_scale(0.92)
    .press_motion(PRESS, RELEASE)
    .children(shown)
}

fn put_in(c: &mut Canvas, piece: &str) {
    if let Some(sheet) = &mut c.math.sheet {
        insert(&mut sheet.edit, piece);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(words: &str) -> TextEdit {
        let caret = words.find('|').unwrap();
        let mut edit = TextEdit::new(words.replacen('|', "", 1));
        edit.set_caret(caret);
        edit
    }

    fn told(edit: &TextEdit) -> String {
        let mut words = edit.text.clone();
        words.insert(edit.focus, '|');
        words
    }

    #[test]
    fn brackets_close_and_go_together() {
        let mut edit = at(r"\sqrt|");
        assert!(pair(&mut edit, "{"));
        assert_eq!(told(&edit), r"\sqrt{|}");
        assert!(pair(&mut edit, "}"));
        assert_eq!(told(&edit), r"\sqrt{}|");
        edit.set_caret(6);
        assert!(unpair(&mut edit));
        assert_eq!(told(&edit), r"\sqrt|");
        // One in front of something, and the signs that begin a formula, stay alone.
        assert!(!pair(&mut at("|x"), "("));
        assert!(!pair(&mut at(r"\|"), "("));
        let mut set = at(r"\|");
        assert!(pair(&mut set, "{"));
        assert_eq!(told(&set), r"\{|\}");
        // What is selected ends up inside.
        let mut edit = at("a+b|");
        edit.set_selection(0, 3);
        assert!(pair(&mut edit, "("));
        assert_eq!(edit.text, "(a+b)");
    }

    #[test]
    fn a_piece_goes_around_what_is_selected_and_the_caret_to_the_next_gap() {
        let mut edit = at("x+|");
        insert(&mut edit, r"\frac{•}{}");
        assert_eq!(told(&edit), r"x+\frac{|}{}");
        let next = gap(&edit.text, edit.focus, false).unwrap();
        edit.set_caret(next);
        assert_eq!(told(&edit), r"x+\frac{}{|}");
        assert_eq!(gap(&edit.text, edit.focus, true), Some(8));
        let mut edit = at("ab|");
        edit.set_selection(0, 2);
        insert(&mut edit, r"\frac{•}{}");
        assert_eq!(told(&edit), r"\frac{ab}{|}");
        insert(&mut edit, r"\alpha");
        assert_eq!(told(&edit), r"\frac{ab}{\alpha |}");
    }

    #[test]
    fn another_line_is_one_in_the_formula_too() {
        let mut edit = at("a = 1|");
        line(&mut edit);
        assert_eq!(told(&edit), "a = 1 \\\\\n|");
        line(&mut edit);
        assert_eq!(told(&edit), "a = 1 \\\\\n\n|");
        let mut edit = at(r"\begin{aligned}|");
        line(&mut edit);
        assert_eq!(told(&edit), "\\begin{aligned}\n|");
    }

    #[test]
    fn a_mistake_is_told_with_its_place() {
        assert_eq!(place("a + \\foo", 4), "Character 5");
        assert_eq!(place("a \\\\\nb + \\foo", 9), "Line 2, character 5");
    }
}
