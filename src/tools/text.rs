//! Writing on the board: placing boxes and typing in them, and in shapes.

use super::{Tool, Work, data, math};
use crate::app::features;
use crate::canvas::Canvas;
use crate::object::frame::{Frame, View};
use crate::object::text::{Sizing, TextBody};
use crate::object::{Body, Kind, Object};
use rune::{Drag, El, Phase, TextEdit, Tx, el, text_input};
use std::sync::Arc;

/// Key of the field words are typed in.
pub const FIELD: &str = "board-text";
/// Points a press moves before it drags out a box.
const SLOP: f64 = 6.0;

/// A box being dragged out, in the world.
pub struct Boxing {
    pub from: [f64; 2],
    pub to: [f64; 2],
}

/// Words being typed, in a box or a shape.
pub struct Editing {
    pub id: u64,
    pub edit: TextEdit,
    /// The cell they are in, for a table or chart.
    pub cell: Option<[usize; 2]>,
}

pub fn drag(c: &mut Canvas, d: &Drag, tx: &mut Tx) {
    let at = c.world([d.x, d.y]);
    match d.phase {
        Phase::Down => {
            c.finish_editing();
            c.selection.clear();
            c.work = Work::Text(Boxing { from: at, to: at });
        }
        Phase::Move => {
            if let Work::Text(work) = &mut c.work {
                work.to = at;
            }
        }
        Phase::Up => {
            let Work::Text(Boxing { from, .. }) = std::mem::take(&mut c.work) else {
                return;
            };
            if d.cancelled() {
                return;
            }
            let zoom = c.zoom();
            let dragged = (at[0] - from[0]).abs() * zoom > SLOP * 2.0;
            let there = c
                .near(at, 2.0 / zoom)
                .find(|o| !o.locked && c.reaches(o) && writable(o) && o.hit(at, 2.0 / zoom))
                .map(|o| o.id);
            match there.filter(|_| !dragged) {
                Some(id)
                    if c.objects()
                        .iter()
                        .any(|o| o.id == id && o.kind() == Kind::Data) =>
                {
                    c.set_tool(Tool::Select);
                    data::enter(c, id, Some(at), tx);
                }
                Some(id) => edit(c, id, tx),
                None => place(c, from, dragged.then_some(at), tx),
            }
        }
    }
}

/// Whether words can be typed in it.
pub fn writable(object: &Object) -> bool {
    match &object.body {
        Body::Text(_) | Body::Data(_) | Body::Math(_) | Body::Graph(_) => true,
        Body::Shape(shape) => shape.entry.has_text(),
        Body::Ink { .. } | Body::Image(_) | Body::Audio(_) => false,
    }
}

/// Puts a new box at `from`, as wide as a drag to `to` made it, and starts typing.
fn place(c: &mut Canvas, from: [f64; 2], to: Option<[f64; 2]>, tx: &mut Tx) {
    if c.barred() {
        return;
    }
    let mut look = c.kit.now.text.clone();
    let line = look.size * look.line_gap / 100.0 + 2.0 * look.padding;
    let rect = match to {
        Some(to) => {
            if look.sizing == Sizing::Auto {
                look.sizing = Sizing::Height;
            }
            let [l, r] = [from[0].min(to[0]), from[0].max(to[0])];
            let [t, b] = [from[1].min(to[1]), from[1].max(to[1])];
            [l, t, r, b.max(t + line)]
        }
        // A click is where the first line begins.
        None => {
            let wide = if look.sizing == Sizing::Auto {
                1.0
            } else {
                look.size * 10.0
            };
            let left = from[0]
                - look.padding
                - [0.0, 0.5, 1.0][look.align as usize] * (wide - 2.0 * look.padding);
            [
                left,
                from[1] - line / 2.0,
                left + wide,
                from[1] + line / 2.0,
            ]
        }
    };
    let mut frame = Frame::around(rect);
    frame.angle = look.angle.to_radians();
    let mut body = TextBody::new(String::new(), look);
    frame = body.fit(&frame);
    let object = Arc::new(Object::new(frame, Body::Text(body)));
    let id = object.id;
    let mut list = c.objects().to_vec();
    list.push(object);
    c.try_objects(list);
    edit(c, id, tx);
}

/// Starts typing in an object. Everything up to `Canvas::finish_editing` is one step to undo.
pub fn edit(c: &mut Canvas, id: u64, tx: &mut Tx) {
    let Some(object) = c.objects().iter().find(|o| o.id == id) else {
        return;
    };
    let object = object.clone();
    if crate::together::barred(c) || !features::on_and_off::edits(c, &object) {
        return;
    }
    match object.kind() {
        Kind::Data => return data::enter(c, id, None, tx),
        Kind::Math | Kind::Graph => return math::enter(c, id, tx),
        _ => {}
    }
    let words = words(&object, None).unwrap_or_default().to_owned();
    let mut edit = TextEdit::new(words);
    // The caret starts at the end.
    edit.focus = edit.text.len();
    edit.anchor = edit.focus;
    c.selection = vec![id];
    c.editing = Some(Editing {
        id,
        edit,
        cell: None,
    });
    tx.focus_when_shown(FIELD, false);
}

fn words(object: &Object, cell: Option<[usize; 2]>) -> Option<&str> {
    match &object.body {
        Body::Text(text) => Some(&text.words),
        Body::Shape(shape) => Some(&shape.words),
        Body::Data(data) => data.cell(cell?).map(|cell| cell.words.as_str()),
        // A formula has a box of its own.
        Body::Ink { .. } | Body::Image(_) | Body::Math(_) | Body::Graph(_) | Body::Audio(_) => None,
    }
}

/// Takes the typed words over to the board each frame.
pub fn follow(c: &mut Canvas, tx: &mut Tx) -> bool {
    let typed = |c: &Canvas| c.editing.as_ref().map(|e| e.edit.text.clone());
    let before = typed(c);
    let changed = poll(c);
    let after = typed(c);
    if after.is_some() && after != before {
        // Other words in the field let go of the keyboard.
        tx.focus_when_shown(FIELD, false);
    }
    changed
}

/// Takes the typed words over to the board.
pub fn poll(c: &mut Canvas) -> bool {
    let Some(Editing { id, edit, cell }) = &c.editing else {
        return false;
    };
    let (id, typed, cell) = (*id, edit.text.clone(), *cell);
    let Some(object) = c.objects().iter().find(|o| o.id == id) else {
        // Undone or deleted from under the caret.
        c.editing = None;
        return true;
    };
    match words(object, cell) {
        Some(words) if words == typed => return false,
        Some(_) => {}
        None => {
            // There are fewer rows or columns now.
            c.editing = None;
            c.settle_objects();
            return true;
        }
    }
    let spreads = cell.is_some() && typed.contains('\t');
    let next = object.with(|o| match &mut o.body {
        Body::Text(body) => {
            body.parts.typed(&body.words, &typed);
            body.words = typed;
            o.frame = body.fit(&o.frame);
        }
        Body::Shape(shape) => {
            shape.parts.typed(&shape.words, &typed);
            shape.words = typed;
        }
        Body::Data(_) => data::typed(o, cell.unwrap_or_default(), typed),
        Body::Ink { .. } | Body::Image(_) | Body::Math(_) | Body::Graph(_) | Body::Audio(_) => {}
    });
    if spreads && let Some(editing) = &mut c.editing {
        // The field keeps what is its cell's part of a pasted table.
        editing.edit = TextEdit::new(words(&next, cell).unwrap_or_default().to_owned());
    }
    swap(c, next);
    true
}

/// Shows a changed version of an object in its place.
pub fn swap(c: &mut Canvas, next: Arc<Object>) {
    let list = c
        .objects()
        .iter()
        .map(|o| if o.id == next.id { &next } else { o }.clone())
        .collect();
    c.try_objects(list);
}

/// The page's objects, but for a box being typed in while there is nothing in it.
pub fn written(c: &Canvas) -> Vec<Arc<Object>> {
    let empty = |o: &Object| {
        c.editing.as_ref().is_some_and(|e| e.id == o.id)
            && o.kind() == Kind::Text
            && words(o, None).is_some_and(|w| w.trim().is_empty())
    };
    c.objects().iter().filter(|o| !empty(o)).cloned().collect()
}

impl Canvas {
    /// Ends typing. A box nothing was written in goes away again.
    pub fn finish_editing(&mut self) {
        math::latex_editor::leave(self);
        poll(self);
        let list = written(self);
        if self.editing.take().is_none() {
            return;
        }
        if list.len() != self.objects().len() {
            self.try_objects(list);
        }
        if self.tool() != Tool::Select {
            self.selection.clear();
        }
        self.settle_objects();
    }
}

/// The field over the object being written in, which is painted without its words meanwhile.
pub fn field(c: &Canvas, view: &View) -> Option<El> {
    let editing = c.editing.as_ref()?;
    let Editing { id, edit, .. } = editing;
    let object = c.objects().iter().find(|o| o.id == *id)?;
    let ink = c.paper().ink(c.theme());
    let (frame, look, ink, parts) = match &object.body {
        Body::Text(text) => (object.frame, &text.look, text.word_ink(ink), &text.parts),
        Body::Shape(shape) => (
            shape.text_frame(&object.frame),
            &shape.look.text,
            shape.text_ink(ink),
            &shape.parts,
        ),
        Body::Data(_) => return data::field(c, view, object, editing),
        Body::Ink { .. } | Body::Image(_) | Body::Math(_) | Body::Graph(_) | Body::Audio(_) => {
            return None;
        }
    };
    // The field may be a letter ahead of the board.
    let mut parts = parts.clone();
    parts.typed(words(object, None)?, &edit.text);
    if let Body::Text(text) = &object.body {
        parts = text.shown(&edit.text, &parts, c.paper().ink(c.theme()));
    }
    let color = look.color.map_or(ink, rune::Color::srgb);
    let zoom = view.zoom;
    let [x, y] = view.point(frame.center);
    let [w, h] = frame.size.map(|v| (v * zoom) as f32);
    let pad = (look.padding * zoom) as f32;
    // Room for the caret after the last letter.
    let wide = (w - 2.0 * pad).max(2.0) + 2.0;
    let tall = {
        let wrap = (look.sizing != Sizing::Auto).then_some(f64::from(wide - 2.0) / zoom);
        (look.typing(&edit.text, &parts, wrap) * zoom) as f32
    };
    let free = (h - 2.0 * pad - tall).max(0.0);
    let top = pad + free * [0.0, 0.5, 1.0][look.down as usize];
    let input = text_input(edit, look.style(zoom))
        .key(FIELD)
        .absolute(pad, top)
        .size(wide, tall.max(1.0))
        .color(color)
        .spans(look.spans(&edit.text, &parts, false))
        .text_decorations(look.strokes(&edit.text, &parts, false))
        .align(look.align.align())
        .caret_color(color)
        .selection_color(c.theme().accent.alpha(0.35))
        .label(tr!("tools.text.text_on_the_board"))
        .instant_changes()
        .on_edit_opt(|c: &mut Canvas| c.editing.as_mut().map(|e| &mut e.edit));
    Some(
        el().key("board-text-place")
            .absolute(x - w / 2.0, y - h / 2.0)
            .size(w, h)
            .rotate(frame.angle as f32)
            .instant_changes()
            .child(input),
    )
}
