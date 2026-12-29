//! Taking a colour from an object on the board, and the colours that were used last.

use crate::canvas::Canvas;
use crate::tools::{Control, Value};

/// Waits for a click on the object whose colour is wanted.
pub fn start(c: &mut Canvas) {
    c.dock.dropping = true;
    c.say(tr!("tools.eyedropper.click_an_object"));
}

/// Waits no longer, if it did.
pub fn stop(c: &mut Canvas) {
    if std::mem::take(&mut c.dock.dropping) {
        c.dismiss_notice();
    }
}

/// Gives the picked tool the colour of the topmost object at the window point `at`.
pub fn take(c: &mut Canvas, at: [f32; 2]) {
    stop(c);
    let world = c.world(at);
    let slack = 4.0 / c.zoom();
    let shown = c.page().shown();
    // shortcut: the object's own colour, not the pixel under the pointer, so a picture gives its
    // average tone. Read the pixel once Rune can.
    let found = shown.iter().rev().find(|o| o.hit(world, slack));
    let Some(rgb) = found.and_then(|o| o.own_color()) else {
        return;
    };
    // The first that shows: a shape without a fill takes it for its outline.
    let tools = c.shown();
    let mut tables = c.tables(c.picked()).into_iter();
    if let Some(field) =
        tables.find(|field| matches!(field.control, Control::Color) && (field.shown)(&tools))
    {
        c.set_tool_value(field, &Value::Color(Some(rgb)));
        c.settle_tools();
        c.dock.remember_color(rgb, c.presets.prefs_mut());
    }
}
