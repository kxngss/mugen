//! Tables and charts on the board: placing them, typing in their cells, and adding, moving and
//! taking away rows and columns. A table is typed in where it lies, a chart in a sheet beside it.

pub(crate) mod cell_controls;

use super::text::{Editing, FIELD, swap};
use super::{Tool, Work, select, text};
use crate::app::features;
use crate::canvas::Canvas;
use crate::interface::theme::Theme;
use crate::object::data::{Cell, DataBody, Form, MAX_COLS, MAX_ROWS, cells};
use crate::object::frame::{Frame, View};
use crate::object::text::parts::Parts;
use crate::object::{Body, Object};
use cell_controls::sheet_key;
use rune::{
    Color, Cursor, Drag, El, Key, KeyEvent, Mods, Phase, TextEdit, TextStyle, Tx, el, text_input,
};
use std::sync::Arc;

/// Points a press moves before it drags out a box.
const SLOP: f64 = 5.0;
/// Points around a border in which it can be dragged.
const REACH: f64 = 4.0;
/// Between a bar and what it belongs to, and between it and the window's edge.
const GAP: f32 = 12.0;

/// A table or chart being dragged out, in the world.
pub struct Draft {
    from: [f64; 2],
    moved: bool,
    pub object: Arc<Object>,
}

/// A border between two columns or under a row being dragged.
pub struct Border {
    which: (usize, usize),
    from: [f64; 2],
    before: Arc<Object>,
}

fn body(object: &Object) -> Option<&DataBody> {
    match &object.body {
        Body::Data(body) => Some(body),
        _ => None,
    }
}

/// The one table or chart that is selected, unless it is locked.
fn only(c: &Canvas) -> Option<Arc<Object>> {
    let [id] = c.selection[..] else {
        return None;
    };
    let own = |o: &&Arc<Object>| o.id == id && !o.locked && body(o).is_some();
    c.objects().iter().find(own).cloned()
}

/// The cell being typed in, and the object it is in.
fn open(c: &Canvas) -> Option<(Arc<Object>, [usize; 2])> {
    let editing = c.editing.as_ref()?;
    let cell = editing.cell?;
    let object = c.objects().iter().find(|o| o.id == editing.id)?;
    body(object)?.cell(cell)?;
    Some((object.clone(), cell))
}

fn blank(c: &Canvas, rect: [f64; 4]) -> Object {
    let mut body = DataBody::starter(c.kit.now.data.clone());
    let frame = body.fit(&Frame::around(rect));
    Object::new(frame, Body::Data(body))
}

/// How large one is that was placed with a click.
fn natural(c: &Canvas) -> [f64; 2] {
    let look = &c.kit.now.data;
    match look.form {
        Form::Table => [look.cols * 130.0, 10.0],
        Form::Pie | Form::Donut | Form::Radar => [400.0, 280.0],
        _ => [480.0, 300.0],
    }
}

/// A press or drag on the board with the tool.
pub fn drag(c: &mut Canvas, d: &Drag, tx: &mut Tx) {
    if press(c, d, tx) {
        return;
    }
    let at = c.world([d.x, d.y]);
    match d.phase {
        Phase::Down => {
            c.finish_editing();
            c.selection.clear();
            if under(c, at).is_none() && c.barred() {
                return;
            }
            let object = Arc::new(blank(c, [at[0], at[1], at[0] + 1.0, at[1] + 1.0]));
            c.work = Work::Data(Draft {
                from: at,
                moved: false,
                object,
            });
        }
        Phase::Move => {
            let zoom = c.zoom();
            if let Work::Data(draft) = &mut c.work {
                let from = draft.from;
                draft.moved |= (at[0] - from[0]).hypot(at[1] - from[1]) * zoom > SLOP;
                let rect = [
                    from[0].min(at[0]),
                    from[1].min(at[1]),
                    from[0].max(at[0]),
                    from[1].max(at[1]),
                ];
                draft.object = draft.object.with(|o| fill(o, rect));
            }
        }
        Phase::Up => {
            let Work::Data(draft) = std::mem::take(&mut c.work) else {
                return;
            };
            if d.escaped() || d.cancelled() {
                return;
            }
            if draft.moved {
                place(c, draft.object, tx);
                return;
            }
            if let Some(id) = under(c, at) {
                c.set_tool(Tool::Select);
                enter(c, id, Some(at), tx);
                return;
            }
            let [w, h] = natural(c);
            let rect = [at[0], at[1], at[0] + w, at[1] + h];
            let mut object = blank(c, rect);
            // The pointer ends up in its middle, as for a shape.
            object.frame.center = at;
            place(c, Arc::new(object), tx);
        }
    }
}

/// The topmost table or chart at a place that can be typed in.
fn under(c: &Canvas, at: [f64; 2]) -> Option<u64> {
    let free = |o: &Object| !o.locked && c.reaches(o) && body(o).is_some();
    let found = c.near(at, 0.0).find(|o| free(o) && o.hit(at, 0.0));
    found.map(|o| o.id)
}

/// Makes a new table or chart take up all of a box.
fn fill(o: &mut Object, rect: [f64; 4]) {
    let Body::Data(body) = &mut o.body else {
        return;
    };
    let frame = Frame::around(rect);
    if body.is_table() {
        // Rows start as high as their words and share what is left.
        body.stretch_rows(0.0);
        o.frame = body.fit(&frame);
        let by = frame.size[1] / o.frame.size[1].max(1e-9);
        if by > 1.0 {
            body.stretch_rows(by);
        }
    }
    o.frame = body.fit(&frame);
}

/// Puts one on the page and selects it. A table is typed in at once.
fn place(c: &mut Canvas, object: Arc<Object>, tx: &mut Tx) {
    let id = object.id;
    let table = body(&object).is_some_and(DataBody::is_table);
    put(c, object);
    if table {
        enter(c, id, None, tx);
    }
}

fn put(c: &mut Canvas, object: Arc<Object>) {
    if c.barred() {
        return;
    }
    c.set_tool(Tool::Select);
    c.selection = vec![object.id];
    let list = c.objects().iter().cloned().chain([object]).collect();
    c.commit_objects(list);
}

/// Puts what was dragged out so far on the page, as something else begins.
pub fn finish(c: &mut Canvas) {
    if let Work::Data(draft) = std::mem::take(&mut c.work)
        && draft.moved
    {
        put(c, draft.object);
    }
}

/// Puts rows of words on the page as a table.
pub fn table(c: &mut Canvas, rows: Vec<Vec<String>>, at: Option<[f64; 2]>) {
    c.finish_work();
    let [l, t, r, b] = c.world_view();
    let mut look = c.kit.now.data.clone();
    look.form = Form::Table;
    let mut body = DataBody::new(look);
    body.put(rows);
    let width = body.natural().min((r - l) * 0.8);
    let mut frame = body.fit(&Frame::around([0.0, 0.0, width, 1.0]));
    frame.center = at.unwrap_or([(l + r) / 2.0, (t + b) / 2.0]);
    put(c, Arc::new(Object::new(frame, Body::Data(body))));
}

/// Starts typing in a table or chart: in the cell under a point, or the first one.
pub fn enter(c: &mut Canvas, id: u64, at: Option<[f64; 2]>, tx: &mut Tx) {
    let Some(object) = c.objects().iter().find(|o| o.id == id).cloned() else {
        return;
    };
    if !features::on_and_off::edits(c, &object) {
        return;
    }
    let Some(body) = body(&object) else {
        return;
    };
    let cell = if body.is_table() {
        at.and_then(|at| body.cell_at(&object.frame, at))
            .unwrap_or([0, 0])
    } else {
        // The first number.
        body.size().map(|n| 1.min(n - 1))
    };
    write(c, id, cell, tx);
}

/// Moves the field to a cell, with all of its words selected.
fn write(c: &mut Canvas, id: u64, cell: [usize; 2], tx: &mut Tx) {
    text::poll(c);
    let object = c.objects().iter().find(|o| o.id == id);
    let Some(words) = object.and_then(|o| Some(body(o)?.cell(cell)?.words.clone())) else {
        return;
    };
    c.selection = vec![id];
    c.editing = Some(Editing {
        id,
        edit: selected(words),
        cell: Some(cell),
    });
    tx.focus_when_shown(FIELD, false);
    tx.scroll_into_view(sheet_key(cell));
}

fn selected(words: String) -> TextEdit {
    let mut edit = TextEdit::new(words);
    (edit.anchor, edit.focus) = (0, edit.text.len());
    edit
}

/// Takes typed words over into a cell. Words with tabs in them fill the cells around it.
pub fn typed(o: &mut Object, cell: [usize; 2], words: String) {
    let Body::Data(body) = &mut o.body else {
        return;
    };
    let before = body.size()[1];
    match cells::tabbed(&words) {
        Some(rows) => body.fill(cell, rows),
        None => {
            if let Some(cell) = body.cell_mut(cell) {
                cell.words = words;
            }
        }
    }
    let frame = if body.is_table() {
        body.widened(&o.frame, before)
    } else {
        o.frame
    };
    o.frame = body.fit(&frame);
}

/// Keys of the field that move between the cells.
fn key(c: &mut Canvas, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let shift = ev.mods == Mods::SHIFT;
    if ev.mods != Mods::NONE && !shift {
        return false;
    }
    text::poll(c);
    let Some((object, [r, k])) = open(c) else {
        return false;
    };
    let Some([rows, cols]) = body(&object).map(DataBody::size) else {
        return false;
    };
    let several = c
        .editing
        .as_ref()
        .is_some_and(|e| e.edit.text.contains('\n'));
    let to = match ev.key {
        Key::Tab if shift && [r, k] == [0, 0] => return true,
        Key::Tab if shift => [r - usize::from(k == 0), (k + cols - 1) % cols],
        Key::Tab if [r + 1, k + 1] == [rows, cols] => {
            if rows == MAX_ROWS {
                return true;
            }
            arrange(c, Op::RowBelow, tx);
            [rows, 0]
        }
        Key::Tab => [r + usize::from(k + 1 == cols), (k + 1) % cols],
        Key::Enter if !shift && r + 1 == rows => {
            c.finish_editing();
            tx.blur();
            return true;
        }
        Key::Enter if !shift => [r + 1, k],
        Key::Up if !several && !shift => [r.saturating_sub(1), k],
        Key::Down if !several && !shift => [(r + 1).min(rows - 1), k],
        _ => return false,
    };
    write(c, object.id, to, tx);
    true
}

/// What can be done to the row and column of a cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    RowAbove,
    RowBelow,
    RowGone,
    ColLeft,
    ColRight,
    ColGone,
    Rising,
    Falling,
    Turn,
}

impl Op {
    const ALL: [Self; 9] = [
        Self::RowAbove,
        Self::RowBelow,
        Self::RowGone,
        Self::ColLeft,
        Self::ColRight,
        Self::ColGone,
        Self::Rising,
        Self::Falling,
        Self::Turn,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::RowAbove => tr!("tools.data.add_a_row_above"),
            Self::RowBelow => tr!("tools.data.add_a_row_below"),
            Self::RowGone => tr!("tools.data.delete_the_row"),
            Self::ColLeft => tr!("tools.data.add_a_column_to_the_left"),
            Self::ColRight => tr!("tools.data.add_a_column_to_the_right"),
            Self::ColGone => tr!("tools.data.delete_the_column"),
            Self::Rising => tr!("tools.data.sort_by_this_column_rising"),
            Self::Falling => tr!("tools.data.sort_by_this_column_falling"),
            Self::Turn => tr!("tools.data.swap_rows_and_columns"),
        }
    }

    fn works(self, [rows, cols]: [usize; 2]) -> bool {
        match self {
            Self::RowAbove | Self::RowBelow => rows < MAX_ROWS,
            Self::ColLeft | Self::ColRight => cols < MAX_COLS,
            Self::RowGone | Self::Rising | Self::Falling => rows > 1,
            Self::ColGone => cols > 1,
            Self::Turn => rows <= MAX_COLS,
        }
    }

    /// Changes the cells and gives the one the field goes to.
    fn run(self, body: &mut DataBody, [r, k]: [usize; 2]) -> [usize; 2] {
        let mut cell = [r, k];
        match self {
            Self::RowAbove => body.insert_row(r),
            Self::RowBelow => {
                body.insert_row(r + 1);
                cell[0] += 1;
            }
            Self::RowGone => body.remove_row(r),
            Self::ColLeft => body.insert_col(k),
            Self::ColRight => {
                body.insert_col(k + 1);
                cell[1] += 1;
            }
            Self::ColGone => body.remove_col(k),
            Self::Rising => body.sort(k, false),
            Self::Falling => body.sort(k, true),
            Self::Turn => {
                body.turn();
                cell = [k, r];
            }
        }
        let [rows, cols] = body.size();
        [cell[0].min(rows - 1), cell[1].min(cols - 1)]
    }
}

/// Changes a table or chart as `op` does at a cell. Columns of a table keep their width.
fn changed(object: &Object, op: Op, cell: [usize; 2]) -> (Arc<Object>, [usize; 2]) {
    let mut to = cell;
    let next = object.with(|o| {
        let Body::Data(body) = &mut o.body else {
            return;
        };
        let before = body.size()[1];
        if !op.works(body.size()) {
            return;
        }
        let gone = if body.is_table() {
            body.cell_box([0, cell[1]], o.frame.size[0])[2]
        } else {
            0.0
        };
        to = op.run(body, cell);
        let frame = if body.is_table() && op != Op::Turn {
            match op {
                // The width that is gone is no longer among the columns to compare with.
                Op::ColGone => broader(&o.frame, -gone),
                Op::ColLeft | Op::ColRight => broader(&o.frame, o.frame.size[0] / before as f64),
                _ => o.frame,
            }
        } else {
            o.frame
        };
        o.frame = body.fit(&frame);
    });
    (next, to)
}

/// A frame that reaches `by` points further to the right.
fn broader(frame: &Frame, by: f64) -> Frame {
    let still = Frame {
        flip: [false; 2],
        ..*frame
    };
    Frame {
        center: still.to_world([by / 2.0, 0.0]),
        size: [frame.size[0] + by, frame.size[1]],
        ..still
    }
}

/// Runs `op` where the field is. It is part of the same step as the typing.
fn arrange(c: &mut Canvas, op: Op, tx: &mut Tx) {
    text::poll(c);
    let Some((object, cell)) = open(c) else {
        return;
    };
    let (next, to) = changed(&object, op, cell);
    let words = body(&next).and_then(|b| Some(b.cell(to)?.words.clone()));
    if let Some(editing) = &mut c.editing {
        editing.cell = Some(to);
        editing.edit = selected(words.unwrap_or_default());
    }
    swap(c, next);
    // Other words in the field let go of the keyboard.
    tx.focus_when_shown(FIELD, false);
}

/// Changes how the cell the field is in looks.
fn restyle(c: &mut Canvas, at: [usize; 2], change: impl Fn(&mut Cell)) {
    text::poll(c);
    let Some((object, _)) = open(c) else {
        return;
    };
    let next = object.with(|o| {
        if let Body::Data(body) = &mut o.body {
            if let Some(cell) = body.cell_mut(at) {
                change(cell);
            }
            o.frame = body.fit(&o.frame);
        }
    });
    swap(c, next);
}

/// Takes a drag over from the Selector: on a border of the selected table, or in its cells
/// while one is typed in.
pub fn press(c: &mut Canvas, d: &Drag, tx: &mut Tx) -> bool {
    let at = c.world([d.x, d.y]);
    if d.phase != Phase::Down {
        let Work::Border(Border {
            which,
            from,
            before,
        }) = &c.work
        else {
            // The rest of a press that moved the field.
            return c.work.is_none() && open(c).is_some();
        };
        let (a, b) = (before.frame.to_local(*from), before.frame.to_local(at));
        let by = b[which.0] - a[which.0];
        let next = before.with(|o| {
            if let Body::Data(body) = &mut o.body {
                o.frame = body.move_border(&o.frame, *which, by);
            }
        });
        let next = if d.escaped() || d.cancelled() {
            before.clone()
        } else {
            next
        };
        swap(c, next);
        if d.phase == Phase::Up {
            c.work = Work::None;
            if c.editing.is_none() {
                c.settle_objects();
            }
        }
        return true;
    }
    let Some(object) = only(c) else {
        return false;
    };
    if c.editing.is_none() && select::handles::gripping(c, at) {
        return false;
    }
    let Some(body) = body(&object).filter(|body| body.is_table()) else {
        return false;
    };
    let border = body.border_at(&object.frame, at, REACH / c.zoom());
    if let Some(which) = border.filter(|_| d.clicks < 2 && c.picked() == Tool::Select) {
        text::poll(c);
        let before = only(c).unwrap_or(object);
        c.work = Work::Border(Border {
            which,
            from: at,
            before,
        });
        return true;
    }
    if open(c).is_none() {
        return false;
    }
    let Some(cell) = body.cell_at(&object.frame, at) else {
        return false;
    };
    write(c, object.id, cell, tx);
    true
}

/// The pointer over the selected table, where it is not that of the Selector.
pub fn cursor(c: &Canvas, at: [f64; 2]) -> Option<Cursor> {
    let object = only(c)?;
    let body = body(&object)?;
    let border = match &c.work {
        Work::Border(border) => Some(border.which),
        Work::None if c.editing.is_none() && select::handles::gripping(c, at) => None,
        Work::None => body.border_at(&object.frame, at, REACH / c.zoom()),
        _ => return None,
    };
    if let Some((axis, _)) = border {
        let [x, y] = [[1.0, 0.0], [0.0, 1.0]][axis];
        return Some(select::handles::edge_cursor(x, y, object.frame.angle));
    }
    let typing = open(c).is_some() && body.is_table();
    (typing && object.frame.contains(at, 0.0)).then_some(Cursor::Text)
}

/// The field, set like the cell it is in.
fn input(edit: &TextEdit, style: TextStyle, color: Color, t: &Theme) -> El {
    text_input(edit, style)
        .key(FIELD)
        .color(color)
        .caret_color(color)
        .selection_color(t.accent.alpha(0.35))
        .label(tr!("tools.data.cell"))
        .instant_changes()
        .on_edit_opt(|c: &mut Canvas| c.editing.as_mut().map(|e| &mut e.edit))
        .on_key_preview(key)
}

/// The field over a table's cell, which is painted without its words meanwhile.
pub fn field(c: &Canvas, view: &View, object: &Object, editing: &Editing) -> Option<El> {
    let (body, cell) = (body(object)?, editing.cell?);
    if !body.is_table() || body.cell(cell).is_none() {
        return None;
    }
    let t = c.theme();
    let (look, ink) = body.writing(cell, c.paper().ink(t));
    let z = view.zoom;
    let frame = object.frame;
    let [x, y] = view.point(frame.center);
    let [w, h] = frame.size.map(|v| (v * z) as f32);
    let [left, top, wide, tall] = body.cell_box(cell, frame.size[0]).map(|v| (v * z) as f32);
    let pad = (look.padding * z) as f32;
    let room = (wide - 2.0 * pad).max(2.0);
    let edit = &editing.edit;
    let high = look.typing(&edit.text, &Parts::default(), Some(f64::from(room) / z)) * z;
    let high = (high as f32).max(1.0);
    let free = (tall - 2.0 * pad - high).max(0.0);
    let down = pad + free * [0.0, 0.5, 1.0][look.down as usize];
    // Room for the caret after the last letter.
    let field = input(edit, look.style(z), ink, t)
        .absolute(left + pad, top + down)
        .size(room + 2.0, high)
        .align(look.align.align());
    Some(
        el().key("board-cell-place")
            .absolute(x - w / 2.0, y - h / 2.0)
            .size(w, h)
            .rotate(frame.angle as f32)
            .instant_changes()
            .child(
                el().absolute(left, top)
                    .size(wide, tall)
                    .border(1.5, t.accent),
            )
            .child(field),
    )
}

/// The table or chart being dragged out.
pub fn draft(c: &Canvas) -> Option<&Arc<Object>> {
    match &c.work {
        Work::Data(draft) if draft.moved => Some(&draft.object),
        _ => None,
    }
}

const CELL: [f32; 2] = [92.0, 28.0];
const PAD: f32 = 10.0;
