//! Code on the board: placing a block, the keys that keep its lines in place while it is typed,
//! and the bar with its language and a button that copies it.

use super::text::{self as writing, Editing};
use super::{Tool, clipboard};
use crate::app::features;
use crate::canvas::Canvas;
use crate::interface::icons::line_icon;
use crate::interface::menu_parts::{menu_item, menu_surface};
use crate::interface::motion::{Paced, SETTLE, SETTLED};
use crate::interface::panel_controls::{CHEVRON, hairline, pressable, well};
use crate::interface::surfaces::card;
use crate::interface::{icons, layout};
use crate::object::frame::Frame;
use crate::object::text::{TextBody, code};
use crate::object::{Body, Object};
use crate::together;
use rune::{
    Align, El, Key, KeyEvent, Mods, ScrollSpec, Side, TextEdit, TextStyle, Transition, Tx, col,
    text, text_input,
};
use std::sync::Arc;

const FIELD: &str = "type-code-language";
const SIZE: f64 = 16.0;
const TAB: &str = "    ";
const HEIGHT: f32 = 36.0;
const GAP: f32 = 8.0;
const WIDTH: f32 = 216.0;
/// The most lines of the list at once.
const SHOWN: f32 = 8.0;

/// The list of languages, while open.
pub struct Picking {
    edit: TextEdit,
    fresh: bool,
}

/// The block that is selected or typed in, with its language.
fn subject(c: &Canvas) -> Option<(&Arc<Object>, &TextBody, &str)> {
    let id = match &c.editing {
        Some(Editing { id, .. }) => *id,
        None if c.tool() == Tool::Select && c.work.is_none() => match c.selection[..] {
            [one] => one,
            _ => return None,
        },
        None => return None,
    };
    let object = c.objects().iter().find(|o| o.id == id)?;
    match &object.body {
        Body::Text(body) => Some((object, body, body.lang.as_deref()?)),
        _ => None,
    }
}

/// Whether what is being typed in is code.
pub fn typing(c: &Canvas) -> bool {
    c.editing.is_some() && subject(c).is_some()
}

/// Puts an empty block in the middle of the view and starts typing in it.
pub fn place(c: &mut Canvas, tx: &mut Tx) {
    c.finish_work();
    if together::barred(c) {
        return;
    }
    let mut body = TextBody::code(String::new(), "", SIZE);
    let mut frame = body.fit(&Frame::around([0.0, 0.0, 1.0, 1.0]));
    let [l, t, r, b] = c.world_view();
    frame.center = [(l + r) / 2.0, (t + b) / 2.0];
    let object = Arc::new(Object::new(frame, Body::Text(body)));
    let id = object.id;
    c.set_tool(Tool::Select);
    let list = c.objects().iter().cloned().chain([object]).collect();
    c.try_objects(list);
    writing::edit(c, id, tx);
}

/// How far the line a byte is on is moved in.
fn indent(words: &str, at: usize) -> &str {
    let start = words[..at].rfind('\n').map_or(0, |i| i + 1);
    let line = &words[start..at];
    &line[..line.len() - line.trim_start_matches([' ', '\t']).len()]
}

/// What Enter puts in: a line that begins where this one does, or further in after what opens a
/// block.
fn broken(words: &str, at: usize) -> String {
    let own = indent(words, at);
    let opens = words[..at].trim_end_matches([' ', '\t']).ends_with(['{', '(', '[', ':']);
    let more = match (opens, own.starts_with('\t')) {
        (false, _) => "",
        (true, true) => "\t",
        (true, false) => TAB,
    };
    format!("\n{own}{more}")
}

/// The words with every line that is selected moved in or back, and where the selection is then.
fn shifted(words: &str, from: usize, to: usize, back: bool) -> (String, usize, usize) {
    let first = words[..from].rfind('\n').map_or(0, |i| i + 1);
    let mut all = words[..first].to_owned();
    let (mut start, mut end) = (from, to);
    let mut at = first;
    for (i, line) in words[first..].split('\n').enumerate() {
        // A line the selection only just reaches stays.
        let own = at <= to && (at < to || i == 0);
        if i > 0 {
            all.push('\n');
        }
        if own && back {
            let spaces = line.len() - line.trim_start_matches(' ').len();
            let less = if line.starts_with('\t') { 1 } else { spaces.min(TAB.len()) };
            all.push_str(&line[less..]);
            if i == 0 {
                start = start.saturating_sub(less).max(first);
            }
            end -= less.min(to - at);
        } else if own {
            all.push_str(TAB);
            all.push_str(line);
            if i == 0 {
                start += TAB.len();
            }
            end += TAB.len();
        } else {
            all.push_str(line);
        }
        at += line.len() + 1;
    }
    let end = end.max(start).min(all.len());
    (all, start, end)
}

/// The keys that mean something else in code than in other words.
pub fn press(c: &mut Canvas, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if !typing(c) || !matches!(ev.mods, Mods::NONE | Mods::SHIFT) {
        return false;
    }
    let Some(Editing { edit, .. }) = &mut c.editing else {
        return false;
    };
    let (from, to) = (edit.anchor.min(edit.focus), edit.anchor.max(edit.focus));
    let back = ev.mods == Mods::SHIFT;
    match ev.key {
        Key::Enter if !back => {
            let words = broken(&edit.text, from);
            edit.insert(&words);
        }
        Key::Tab if !back && !edit.text[from..to].contains('\n') => edit.insert(TAB),
        Key::Tab => {
            let (words, start, end) = shifted(&edit.text, from, to, back);
            edit.replace_text_recorded(words);
            (edit.anchor, edit.focus) = (start, end);
        }
        _ => return false,
    }
    writing::follow(c, tx);
    true
}

fn copy(c: &mut Canvas, tx: &mut Tx) {
    if together::withholds(c) {
        return;
    }
    writing::poll(c);
    if let Some((_, body, _)) = subject(c) {
        let words = body.words.clone();
        tx.copy(words);
        c.say(tr!("tools.code.code_copied"));
    }
}

/// Opens the list of languages.
fn choose(c: &mut Canvas, _: &mut Tx) {
    if !together::barred(c) {
        c.picking_code = Some(Picking {
            edit: TextEdit::default(),
            fresh: true,
        });
    }
}

/// Hands the keyboard to a list that has just opened.
pub fn poll(c: &mut Canvas, tx: &mut Tx) -> bool {
    match &mut c.picking_code {
        Some(picking) if picking.fresh => {
            picking.fresh = false;
            tx.focus_when_shown(FIELD, true);
            true
        }
        _ => false,
    }
}

/// The keys while the list is open.
pub fn list_keys(c: &mut Canvas, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if ev.key == Key::Escape {
        shut(c, tx);
        return true;
    }
    false
}

fn shut(c: &mut Canvas, tx: &mut Tx) {
    c.picking_code = None;
    if c.editing.is_some() {
        tx.focus_when_shown(writing::FIELD, false);
    } else {
        tx.blur();
    }
}

fn give(c: &mut Canvas, lang: &str, tx: &mut Tx) {
    shut(c, tx);
    writing::poll(c);
    let Some((object, ..)) = subject(c).filter(|(object, ..)| !object.locked) else {
        return;
    };
    let next = object.with(|o| {
        if let Body::Text(body) = &mut o.body {
            body.lang = Some(lang.into());
        }
    });
    if together::barred(c) {
        return;
    }
    if c.editing.is_some() {
        writing::swap(c, next);
    } else {
        let list = c.objects().iter();
        let list = list.map(|o| if o.id == next.id { next.clone() } else { o.clone() });
        c.commit_objects(list.collect());
    }
}

/// What to call a language.
fn title(name: &str) -> String {
    let own = match name {
        "" => tr!("tools.code.automatic"),
        "plain" => tr!("tools.code.plain_text"),
        "cpp" => "C++",
        "csharp" => "C#",
        "css" | "html" | "http" | "json" | "sql" | "xml" | "yaml" | "php" | "toml" | "csv" | "glsl"
        | "hlsl" | "wgsl" | "jsx" | "tsx" | "vhdl" | "llvm" | "abap" | "scss" | "tsv" | "jsonl"
        | "mdx" | "ini" => return name.to_uppercase(),
        "fsharp" => "F#",
        "graphql" => "GraphQL",
        "javascript" => "JavaScript",
        "typescript" => "TypeScript",
        "latex" => "LaTeX",
        "objective-c" => "Objective-C",
        "powershell" => "PowerShell",
        "shellscript" => "Shell",
        "vb" => "Visual Basic",
        "viml" => "Vim script",
        _ => {
            let words = name.split('-').map(|word| {
                let mut letters = word.chars();
                let first = letters.next().map(|c| c.to_ascii_uppercase());
                first.into_iter().chain(letters).collect::<String>()
            });
            return words.collect::<Vec<_>>().join(" ");
        }
    };
    own.into()
}

/// The languages a search finds, those that begin like it first.
fn found(query: &str) -> Vec<&'static str> {
    let query = query.trim().to_lowercase();
    let mut all: Vec<&str> = ["", "plain"].into_iter().chain(code::languages()).collect();
    let known = code::named(&query);
    let rank = |name: &&str| {
        let title = title(name).to_lowercase();
        if query.is_empty() || Some(*name) == known || title == query {
            0
        } else if title.starts_with(&query) || name.starts_with(&query) {
            1
        } else if title.contains(&query) {
            2
        } else {
            3
        }
    };
    all.retain(|name| rank(name) < 3);
    all.sort_by_key(rank);
    all
}

fn submit(c: &mut Canvas, tx: &mut Tx) {
    let first = c.picking_code.as_ref().map(|picking| found(&picking.edit.text));
    if let Some(lang) = first.and_then(|all| all.first().copied()) {
        give(c, lang, tx);
    }
}

/// Where the bar lies: over the block, at its right end.
fn spot(c: &Canvas, wide: f32, viewport: (f32, f32)) -> Option<[f32; 2]> {
    let (object, ..) = subject(c)?;
    let [l, t, r, b] = c.board_view().rect(object.frame.bounds(0.0));
    let [l, t, r, b] = [l, t, r, b].map(|v| v as f32);
    let [left, highest, right, lowest] = layout::over_page(c, GAP, viewport);
    if r < left || l > right || b < highest || t > lowest {
        return None;
    }
    let y = if t - GAP - HEIGHT > highest {
        t - GAP - HEIGHT
    } else {
        highest
    };
    Some([(r - wide).clamp(left, (right - wide).max(left)), y])
}

/// The bar of a block: its language, and a button that copies it.
pub fn bar(c: &Canvas, viewport: (f32, f32)) -> Option<El> {
    if c.palette.is_some() {
        return None;
    }
    if !features::places::has("code-bar") {
        return None;
    }
    let (.., lang) = subject(c)?;
    let t = c.theme();
    let name = title(lang);
    let letters = crate::interface::i18n::width(&name, 12.5).min(150.0);
    let wide = letters + 78.0;
    let [x, y] = spot(c, wide, viewport)?;
    let language = pressable(
        "code-language",
        tr!("tools.code.language_name", name = name.clone()),
        t,
        choose,
    )
    .preserve_focus_on_press(true)
    .expanded(c.picking_code.is_some())
    .h(26.0)
    .px(8.0)
    .gap(4.0)
    .radius(8.0)
    .grow(1.0)
    .shrink()
    .child(
        text(name)
            .font(TextStyle::new(12.5, 500.0))
            .color(t.ink)
            .grow(1.0)
            .shrink()
            .truncate(),
    )
    .child(line_icon(CHEVRON, 12.0, t.quiet));
    let copies = pressable("code-copy", tr!("tools.code.copy_code"), t, copy)
        .preserve_focus_on_press(true)
        .help(tr!("tools.code.copy_code"))
        .size(28.0, 26.0)
        .radius(8.0)
        .center()
        .child(line_icon(
            icons::action(super::select::arrange::Action::Duplicate),
            14.0,
            t.icon,
        ));
    Some(
        card("code-bar", [wide, HEIGHT], 12.0, t)
            .absolute(x, y)
            .role("toolbar")
            .label(tr!("tools.code.code"))
            .px(5.0)
            .gap(2.0)
            .items_center()
            .instant_changes()
            .transition(Transition::opacity().paced(SETTLE, SETTLED))
            .child(language)
            .child(copies),
    )
}

/// The list of languages.
pub fn view(c: &Canvas, viewport: (f32, f32)) -> Option<El> {
    let picking = c.picking_code.as_ref()?;
    let (.., now) = subject(c)?;
    let t = c.theme();
    let [x, y] = spot(c, WIDTH, viewport)?;
    let input = text_input(&picking.edit, TextStyle::new(13.0, 480.0))
        .single_line()
        .key(FIELD)
        .label(tr!("tools.code.find_a_language"))
        .placeholder(tr!("tools.code.find_a_language"), t.quiet)
        .max_len(40)
        .w_full()
        .h(30.0)
        .padding(7.0)
        .radius(8.0)
        .color(t.ink)
        .fill(well(t))
        .border(1.0, hairline(t))
        .on_edit_opt(|c: &mut Canvas| c.picking_code.as_mut().map(|picking| &mut picking.edit))
        .on_submit(submit);
    let all = found(&picking.edit.text);
    let count = all.len() as f32;
    let rows = all.into_iter().map(|lang| {
        let on = lang == now;
        let ink = if on { t.accent } else { t.ink };
        menu_item(
            format!("code-lang-{lang}"),
            title(lang),
            (ink, if on { t.accent } else { t.quiet }),
            &clipboard::CODE,
            t,
        )
        .role("menuitemradio")
        .checked(on)
        .on_press(move |c: &mut Canvas, tx: &mut Tx| give(c, lang, tx))
    });
    Some(
        menu_surface("code-languages", tr!("tools.code.language"), t)
            .w(WIDTH)
            .modal(true, |c: &mut Canvas| c.picking_code = None)
            .child(col().padding(4.0).child(input))
            .child(
                col()
                    .key("code-language-list")
                    .h(count.clamp(1.0, SHOWN) * 30.0)
                    .scroll(ScrollSpec {
                        stick_bottom: false,
                    })
                    .scroll_edge_fade(12.0)
                    .children(rows),
            )
            .anchored_rect_fit([x, y, WIDTH, HEIGHT], Side::Bottom, Align::End, 4.0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_line_begins_where_the_last_one_did() {
        assert_eq!(broken("  a", 3), "\n  ");
        assert_eq!(broken("\tif x {", 7), "\n\t\t");
        assert_eq!(broken("def a():", 8), "\n    ");
        assert_eq!(broken("a", 0), "\n");
    }

    #[test]
    fn lines_move_in_and_back_together() {
        let words = "a\nb\nc";
        let (moved, from, to) = shifted(words, 0, 3, false);
        assert_eq!((moved.as_str(), from, to), ("    a\n    b\nc", 4, 11));
        let (back, from, to) = shifted(&moved, from, to, true);
        assert_eq!((back.as_str(), from, to), (words, 0, 3));
        assert_eq!(shifted("  a", 3, 3, true), ("a".into(), 1, 1));
        assert_eq!(shifted("a", 0, 0, true), ("a".into(), 0, 0));
    }

    #[test]
    fn a_language_is_found_by_any_of_its_names() {
        assert_eq!(found("rs")[0], "rust");
        assert_eq!(found("c++")[0], "cpp");
        assert_eq!(found("Java")[0], "java");
        assert!(found("zzzz").is_empty() && found("").len() > 150);
    }
}
