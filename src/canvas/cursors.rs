//! The pointer over the page and beside it, and the outlines of the eraser and the nib.

use super::Canvas;
use super::DragMode;
use crate::app_settings::{self, Set};
use crate::interface::pointers::{dress, picked};
use crate::tools::Tool;
use crate::tools::{self, Work, eraser, math, pencil, select};
use rune::{Cursor, El, Shape, Transition};

/// The pointer over the page and beside it. A tool that draws only does so on the page: around
/// it, a press moves the board.
pub(super) fn cursors(canvas: &Canvas, sheet: bool) -> (Cursor, Cursor) {
    let (over, beside) = plain_cursors(canvas, sheet);
    (dress(over), dress(beside))
}

fn plain_cursors(canvas: &Canvas, sheet: bool) -> (Cursor, Cursor) {
    if canvas.drag_mode == Some(DragMode::Pan) {
        return (Cursor::Grabbing, Cursor::Grabbing);
    }
    let tool = if canvas.drag_mode.is_some() {
        canvas.working_tool()
    } else {
        canvas.tool()
    };
    // Formulas are written with the pencil.
    let writes = tool == Tool::Math && math::handwriting::traces(canvas);
    let over = match if writes { Tool::Pencil } else { tool } {
        Tool::Hand if tools::link::under(canvas) => return (Cursor::Pointer, Cursor::Pointer),
        Tool::Hand => return (Cursor::Grab, Cursor::Grab),
        // Its dot is the pointer.
        Tool::Laser if canvas.hover.is_some() => return (Cursor::Hidden, Cursor::Hidden),
        Tool::Laser => return (Cursor::Default, Cursor::Default),
        Tool::Select => {
            let at = canvas.hover.map(|at| canvas.world(at));
            let cursor = at.map_or(Cursor::Default, |at| select::handles::cursor(canvas, at));
            return (cursor, cursor);
        }
        // A small outline stays, and gets a crosshair to be found by.
        Tool::Pencil
            if app_settings::pick(Set::PencilCursor) == 0
                && nib(canvas).is_some()
                && pencil::size(canvas) >= app_settings::get(Set::SmallNib) =>
        {
            Cursor::Hidden
        }
        Tool::Eraser
            if app_settings::pick(Set::EraserCursor) == 0
                && erasing(canvas).is_some()
                && eraser::size(canvas) >= app_settings::get(Set::SmallNib) =>
        {
            Cursor::Hidden
        }
        Tool::Text => {
            let plain = [Cursor::Text, Cursor::Crosshair, Cursor::Default];
            picked(Set::TextCursor, &plain)
        }
        Tool::Pencil => brush_cursor(Set::PencilCursor),
        Tool::Eraser => brush_cursor(Set::EraserCursor),
        Tool::Shapes => plain_cursor(Set::ShapesCursor),
        Tool::Image | Tool::Audio => plain_cursor(Set::ImageCursor),
        Tool::Data => plain_cursor(Set::DataCursor),
        Tool::Math => plain_cursor(Set::MathCursor),
    };
    let beside = if sheet && canvas.drag_mode.is_none() {
        Cursor::Grab
    } else {
        over
    };
    (over, beside)
}

/// The pointer of a brush that shows no outline: a crosshair stands in for one too small to see.
fn brush_cursor(set: Set) -> Cursor {
    picked(
        set,
        &[Cursor::Crosshair, Cursor::Crosshair, Cursor::Default],
    )
}

fn plain_cursor(set: Set) -> Cursor {
    picked(set, &[Cursor::Crosshair, Cursor::Default])
}

/// What the eraser would take away at the pointer.
pub(super) fn erasing(canvas: &Canvas) -> Option<El> {
    let at = canvas.hover?;
    let set = &canvas.kit.now.eraser;
    let held = match canvas.work {
        Work::Erase(_) => true,
        Work::Pencil(_) => false,
        _ => canvas.tool() == Tool::Eraser,
    };
    if !held
        || !set.outline
        || set.mode == tools::EraserMode::Area
        || canvas.drag_mode == Some(DragMode::Pan)
        || !canvas.on_page(at)
    {
        return None;
    }
    let ink = canvas.paper().ink(&canvas.theme);
    let at = at.map(f64::from);
    let shape = eraser::outline(Shape::new(), set, eraser::size(canvas), at, ink);
    Some(
        select::handles::layer(shape)
            .key("eraser-outline")
            .transition(Transition::none()),
    )
}

/// The outline of the pencil's tip at the pointer.
pub(super) fn nib(canvas: &Canvas) -> Option<El> {
    let at = canvas.hover?;
    let held = match canvas.work {
        Work::Pencil(_) => true,
        Work::Erase(_) => false,
        _ => match canvas.tool() {
            Tool::Math => math::handwriting::traces(canvas),
            tool => tool == Tool::Pencil,
        },
    };
    if !held
        || !canvas.kit.now.pencil.outline
        || canvas.drag_mode == Some(DragMode::Pan)
        || !canvas.on_page(at)
    {
        return None;
    }
    let ink = canvas.paper().ink(&canvas.theme);
    let at = at.map(f64::from);
    let set = tools::tool_options::Tools {
        ink: pencil::ink(canvas),
        ..canvas.kit.now.clone()
    };
    let shape = pencil::outline(Shape::new(), &set, pencil::size(canvas), at, ink);
    Some(
        select::handles::layer(shape)
            .key("nib")
            .transition(Transition::none()),
    )
}
