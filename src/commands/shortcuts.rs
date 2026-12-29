//! What keys do: open dialogs and editors come first, then the commands of the board, and tools
//! that are held for a moment.

use crate::tools::eyedropper;
use crate::app::features::owners::Owned;
use crate::app_settings::{self, Set, window};
use crate::canvas::{Canvas, Tool};
use crate::commands::command_palette;
use crate::commands::key_bindings::{self, Chord, Command};
use crate::file::{self, import};
use crate::interface::auto_hide;
use crate::pages::{find, layers, overview, page_settings, pages_bar, present};
use crate::tools::select::arrange::Action;
use crate::tools::{audio, clipboard, code, image, link, math, mind_map, select, shapes, text};
use crate::{export, together, toolbar};
use rune::{Key, KeyEvent, Mods, PhysicalKeyCode, Tx};

/// Keys that work from anywhere in the window, except while a name or a setting is being typed.
pub fn press(c: &mut Canvas, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if c.stage.show.is_some() {
        return present::press(c, ev, tx);
    }
    if c.palette.is_some() {
        return command_palette::press(c, ev, tx);
    }
    if c.file.asks() || c.file.menu {
        return file::press(c, ev, tx);
    }
    if c.app_settings.is_some() {
        return window::press(c, ev, tx);
    }
    if c.export.is_some() {
        return export::press(c, ev, tx);
    }
    if c.import.is_some() {
        return import::press(c, ev, tx);
    }
    if c.together.is_some() {
        return together::press(c, ev, tx);
    }
    if c.layers.has_menu() {
        return layers::panel::menu::menu_keys(c, ev, tx);
    }
    if c.picking_code.is_some() {
        return code::list_keys(c, ev, tx);
    }
    if c.linking.is_some() {
        return link::press(c, ev, tx);
    }
    let pressed = Chord::of(ev, tx.physical_key());
    let command = pressed.and_then(key_bindings::find);
    // Even from a field, unless the keys would type something there.
    if command == Some(Command::Settings) && (ev.mods.cmd || ev.mods.alt) {
        window::open(c, tx);
        return true;
    }
    if command == Some(Command::Palette) && (ev.mods.cmd || ev.mods.alt) {
        command_palette::open(c, tx);
        return true;
    }
    if let Some(command @ (Command::NewBoard | Command::Save | Command::SaveAs)) = command
        && (ev.mods.cmd || ev.mods.alt)
    {
        return act(c, command, pressed, tx);
    }
    // A field on the board copies by itself, whatever the host says.
    let typing = c.editing.is_some() || c.math.sheet.is_some();
    if typing && matches!(ev.edit_command(), Some('c' | 'x')) && together::withholds(c) {
        return true;
    }
    if c.overview {
        return overview::press(c, ev, tx);
    }
    if c.sidebar.renaming() || c.settings.as_ref().is_some_and(page_settings::Panel::typing) {
        return false;
    }
    if c.editing.is_some() {
        if mind_map::typing(c, ev, tx) || code::press(c, ev, tx) {
            return true;
        }
        // Everything typed belongs to the words.
        if ev.key == Key::Escape {
            c.finish_editing();
            tx.blur();
            return true;
        }
        // Except what is about those words.
        return match command {
            Some(command) if (ev.mods.cmd || ev.mods.alt) && on_words(command) => {
                works(c, command) && act(c, command, pressed, tx)
            }
            _ => false,
        };
    }
    if find::press(c, ev, tx) {
        return true;
    }
    // The same goes for the fields of the bar's settings.
    if tx
        .focused()
        .is_some_and(|key| key.starts_with(toolbar::TYPING))
    {
        return false;
    }
    // An open menu hears Escape first and closes alone. Its keys are its own.
    if c.settings.as_ref().is_some_and(page_settings::Panel::has_popup) && !ev.mods.cmd {
        return false;
    }
    if c.settings.is_some() && ev.key == Key::Escape && ev.mods == Mods::NONE {
        page_settings::close(c, tx);
        return true;
    }
    if ev.key == Key::Escape && !ev.mods.cmd {
        return c.settings.is_none() && (escape(c, ev, tx) || crate::tools::components::press(c, tx));
    }
    if mind_map::press(c, ev, tx) {
        return true;
    }
    match (command, pressed) {
        (Some(command), Some(pressed)) => run(c, command, pressed, tx),
        _ => false,
    }
}

/// Escape ends one thing at a time: a gesture, the eyedropper, the laser's ink, a crop, a formula, a search, the bar's settings, the
/// selection, focus mode.
fn escape(c: &mut Canvas, ev: &KeyEvent, tx: &mut Tx) -> bool {
    // Wherever the keyboard is and whatever is held.
    if !c.work.is_none() {
        c.cancel_work();
        return true;
    }
    if c.dock.dropping {
        eyedropper::stop(c);
        return true;
    }
    if crate::tools::laser::wipe(c) {
        return true;
    }
    if image::cropped(c).is_some() {
        c.cropping = None;
        return true;
    }
    if !matches!(ev.mods, Mods::NONE | Mods::SHIFT) {
        return false;
    }
    if math::escape(c, tx) {
        return true;
    }
    if c.find.is_some() {
        find::close(c, tx);
        return true;
    }
    let held = tx.focused().is_some() && tx.focus_visible();
    // Whatever the keyboard is on there has no use for it.
    if c.calm.focus && (held || c.selection.is_empty()) {
        auto_hide::focus(c, false, tx);
        return true;
    }
    if held {
        return false;
    }
    if c.photo.is_open() {
        image::picture_menu::close(c, tx);
    } else if toolbar::panel::is_open(c) {
        toolbar::panel::escape(c, tx);
    } else if !c.selection.is_empty() {
        c.selection.clear();
    } else {
        return false;
    }
    true
}

/// Whether it is for what is selected or being drawn, which the page settings put out of reach.
fn on_page(command: Command) -> bool {
    match command.group() {
        "Selection" => true,
        "Edit" => !matches!(command, Command::Undo | Command::Redo),
        _ => false,
    }
}

/// Whether it is of use in the middle of typing on the board.
fn on_words(command: Command) -> bool {
    matches!(
        command,
        Command::Link | Command::OpenLink | Command::CopyMarkdown | Command::Stamp
    )
}

fn run(c: &mut Canvas, command: Command, pressed: Chord, tx: &mut Tx) -> bool {
    if on_page(command) && c.settings.is_some() {
        return false;
    }
    if command == Command::Edit && image::cropped(c).is_some() {
        c.cropping = None;
        return true;
    }
    // A control the keyboard is on keeps its own keys. One merely clicked does not claim them.
    if (on_page(command) || pressed.stroke.presses())
        && !pressed.ctrl
        && tx.focused().is_some()
        && tx.focus_visible()
    {
        return false;
    }
    act(c, command, Some(pressed), tx)
}

/// Whether a command would do anything now.
pub fn works(c: &Canvas, command: Command) -> bool {
    if !command.allowed() {
        return false;
    }
    if on_page(command) && c.settings.is_some() {
        return false;
    }
    let mut actions = Action::ALL.into_iter();
    if let Some(action) = actions.find(|action| action.command() == Some(command)) {
        return action.works(c) || command == Command::Delete && c.unfinished();
    }
    let page = c.pages().iter().position(|p| p.id == c.active_page_id());
    let layer = c.stack().active;
    match command {
        Command::LendHand => app_settings::on(Set::SpaceHand),
        Command::ResetZoom => c.zoom() != 1.0,
        Command::OtherView => c.is_split(),
        Command::PreviousPage => page > Some(0),
        Command::NextPage => page.is_some_and(|at| at + 1 < c.pages().len()),
        Command::Undo => c.can_undo(),
        Command::Redo => c.can_redo(),
        Command::Copy | Command::Cut => !c.selection.is_empty(),
        Command::CopyMarkdown => !c.selection.is_empty() || c.editing.is_some(),
        Command::SelectAll => c.objects().iter().any(|o| c.reaches(o)),
        // Cropping and shapes have ways of their own.
        Command::Edit => {
            math::offers(c)
                || matches!(&c.selected()[..], [one] if !one.locked && text::writable(one))
        }
        Command::Properties => {
            image::picture_menu::subject(c).is_some() || math::formula_menu::subject(c).is_some()
        }
        Command::LayerAbove | Command::RaiseLayer => {
            c.stack().at(layer) < c.stack().all.len().checked_sub(1)
        }
        Command::LayerBelow | Command::LowerLayer => c.stack().at(layer) > Some(0),
        Command::OpenLink => link::opens(c),
        Command::Fold => mind_map::folds(c),
        Command::Keep => !c.selection.is_empty(),
        Command::RenameLayer => layers::panel::row_input::can_rename(c),
        Command::DeleteLayer => layers::can_delete(c),
        Command::SelectLayer => layers::can_select(c),
        Command::ToLayer => layers::can_take(c, layer),
        Command::MergeDown | Command::MergePicked | Command::MergeVisible => {
            layers::panel::menu::merge(command).is_some_and(|merge| merge.works(c))
        }
        Command::NudgeLeft | Command::NudgeRight | Command::NudgeUp | Command::NudgeDown => {
            Action::Duplicate.works(c)
        }
        _ => true,
    }
}

/// Runs a command, `pressed` being the keys that asked for it.
pub fn act(c: &mut Canvas, command: Command, pressed: Option<Chord>, tx: &mut Tx) -> bool {
    let viewport = c.viewport();
    let first = pressed.is_none() || !tx.key_repeat();
    match command {
        Command::Pencil => c.set_tool(Tool::Pencil),
        Command::Text => c.set_tool(Tool::Text),
        Command::Eraser => c.set_tool(Tool::Eraser),
        Command::Select => c.set_tool(Tool::Select),
        Command::Shapes => c.set_tool(Tool::Shapes),
        // It has no button that could show it as picked, so the tool stays.
        Command::Image => image::open(c, None, tx),
        Command::Audio => audio::open(c, None, tx),
        Command::Data => c.set_tool(Tool::Data),
        Command::Math => c.pick(Tool::Math, tx),
        Command::Hand => c.set_tool(Tool::Hand),
        Command::Laser => c.set_tool(Tool::Laser),
        Command::LendHand if !app_settings::on(Set::SpaceHand) => return false,
        Command::LendHand => {
            if first {
                c.hold_space(true);
                c.lent = tx.physical_key();
            }
        }
        Command::ZoomIn => c.zoom_in(viewport),
        Command::ZoomOut => c.zoom_out(viewport),
        Command::ResetZoom => {
            if first {
                c.reset_zoom(viewport);
            }
        }
        Command::Fit => {
            if first {
                c.zoom_to_fit(viewport);
            }
        }
        Command::SplitBeside if first => c.split(true),
        Command::SplitBelow if first => c.split(false),
        Command::OtherView if first => {
            c.turn_view();
            pages_bar::reveal_active(c, tx);
        }
        Command::SplitBeside | Command::SplitBelow | Command::OtherView => {}
        Command::NewBoard if first => file::new_board(c, tx),
        Command::Save if first => file::save_now(c, tx),
        Command::SaveAs if first => file::save_elsewhere(c, file::Why::Asked, tx),
        // Held down, they do it once.
        Command::NewBoard | Command::Save | Command::SaveAs => {}
        Command::Settings => window::open(c, tx),
        Command::Palette => command_palette::open(c, tx),
        Command::Eyedropper if first => eyedropper::start(c),
        Command::CopyPicture if first => crate::tools::clipboard::copy_selection_picture(c, tx),
        Command::ViewBack if first => c.view_back(),
        Command::SaveView if first => c.save_view(),
        Command::LockZoom if first => c.lock_zoom(),
        Command::Ruler if first => c.toggle_ruler(),
        Command::OnTop if first => c.keep_on_top(),
        Command::PreviousTool if first => c.pick(c.previous, tx),
        Command::ZoomSelection if first => c.zoom_to_selection(viewport),
        Command::Minimap if first => {
            let on = !c.dock.minimap;
            c.dock.show_minimap(on, c.presets.prefs_mut());
        }
        Command::PreviousPage | Command::NextPage | Command::Undo | Command::Redo => {
            match command {
                Command::PreviousPage => c.step_page(-1),
                Command::NextPage => c.step_page(1),
                Command::Undo => c.undo(),
                _ => c.redo(),
            }
            // Each can change the page shown.
            pages_bar::reveal_active(c, tx);
        }
        Command::Copy => return clipboard::copy(c, tx),
        Command::Cut => {
            if clipboard::copy(c, tx) {
                Action::Delete.run(c);
            }
        }
        Command::Paste => clipboard::paste(tx),
        Command::SelectAll => {
            c.set_tool(Tool::Select);
            select::select_all(c);
        }
        Command::Delete => {
            if !shapes::back(c) {
                if c.selection.is_empty() {
                    return false;
                }
                Action::Delete.run(c);
            }
        }
        Command::Edit if math::offers(c) => math::accept(c, tx),
        Command::Edit => return edit(c, tx),
        Command::Properties => return image::picture_menu::open(c, tx) || math::formula_menu::properties(c),
        Command::NudgeLeft | Command::NudgeRight | Command::NudgeUp | Command::NudgeDown => {
            let way = match command {
                Command::NudgeLeft => [-1.0, 0.0],
                Command::NudgeRight => [1.0, 0.0],
                Command::NudgeUp => [0.0, -1.0],
                _ => [0.0, 1.0],
            };
            // With Shift on top of its keys it goes further.
            let far = pressed.is_some_and(|keys| !key_bindings::chords(command).contains(&keys));
            return select::transform::nudge(c, way, far);
        }
        Command::FlipX | Command::FlipY if c.selection.is_empty() => return false,
        Command::FlipX => Action::FlipX.run(c),
        Command::FlipY => Action::FlipY.run(c),
        Command::Link => Action::Link.run(c),
        Command::CopyLook => Action::CopyLook.run(c),
        Command::GiveLook => Action::GiveLook.run(c),
        Command::Hide => Action::Hide.run(c),
        Command::Replace => find::open_replace(c, tx),
        Command::OpenLink => return link::go(c, tx),
        Command::CopyMarkdown => return clipboard::copy_markdown(c, tx),
        Command::Stamp => clipboard::stamp(c, tx),
        Command::PageColor => pages_bar::pick_color(c, tx),
        Command::Code => code::place(c, tx),
        Command::MindMap => mind_map::start(c, tx),
        Command::Fold if !mind_map::folds(c) => return false,
        Command::Fold => mind_map::fold(c),
        Command::Keep if first => crate::tools::components::keep(c, tx),
        Command::Components if first => match c.stock.is_open() {
            true => crate::tools::components::shut(c, tx),
            false => crate::tools::components::open(c, tx),
        },
        Command::Keep | Command::Components => {}
        Command::Present if first => present::from_first(c, tx),
        Command::PresentHere if first => present::from_here(c, tx),
        Command::Notes if first => present::notes(c, tx),
        Command::LeaveOut if first => present::leave_out(c, c.active_page_id()),
        Command::Present | Command::PresentHere | Command::Notes | Command::LeaveOut => {}
        Command::Duplicate => Action::Duplicate.run(c),
        Command::Group => Action::Group.run(c),
        Command::Ungroup => Action::Ungroup.run(c),
        Command::Lock => Action::Lock.run(c),
        Command::Front => Action::Front.run(c),
        Command::Forward => Action::Forward.run(c),
        Command::Backward => Action::Backward.run(c),
        Command::Back => Action::Back.run(c),
        Command::LayersPanel => {
            let on = app_settings::on(Set::LayersPanel);
            app_settings::put(c, Set::LayersPanel, f64::from(u8::from(!on)));
        }
        _ => layer(c, command, tx),
    }
    true
}

/// Does something to the active layer, or to those picked with it.
fn layer(c: &mut Canvas, command: Command, tx: &mut Tx) {
    if !works(c, command) || c.layers.lifting() {
        return;
    }
    let id = c.stack().active;
    match command {
        Command::NewLayer => layers::add(c),
        Command::DuplicateLayer => layers::duplicate(c),
        Command::DeleteLayer => layers::delete(c),
        Command::RenameLayer => return layers::panel::row_input::rename(c, tx),
        Command::RaiseLayer | Command::LowerLayer => {
            return layers::panel::row_input::shift(c, command == Command::RaiseLayer, tx);
        }
        Command::LayerAbove | Command::LayerBelow => {
            let at = c.stack().at(id).unwrap_or(0);
            let next = if command == Command::LayerAbove {
                at + 1
            } else {
                at.saturating_sub(1)
            };
            let next = c.stack().all[next].id;
            c.layers.picked.clear();
            c.set_layer(next);
            if !layers::panel::placement::shown() {
                // Nothing else tells where one is.
                let name = c.stack().active().name.clone();
                c.say(tr!("shortcuts.on_name", name = name));
            }
        }
        Command::HideLayer => layers::change(c, id, |layer| layer.hidden = !layer.hidden),
        Command::LockLayer => layers::change(c, id, |layer| layer.locked = !layer.locked),
        Command::SoloLayer => c.set_solo(!c.solo()),
        Command::SelectLayer => layers::select(c),
        Command::ToLayer => layers::take(c, id),
        _ => {
            if let Some(merge) = layers::panel::menu::merge(command) {
                merge.run(c);
            }
        }
    }
    layers::panel::row_input::reveal(c, tx);
}

/// Goes into what is selected, or finishes a shape placed point by point.
fn edit(c: &mut Canvas, tx: &mut Tx) -> bool {
    if c.selection.len() == 1 && c.selected().iter().any(|o| !o.locked && text::writable(o)) {
        let id = c.selection[0];
        text::edit(c, id, tx);
    } else if Action::Crop.works(c) {
        Action::Crop.run(c);
    } else if c.tool() == Tool::Shapes {
        shapes::enter(c);
    } else {
        return false;
    }
    true
}

/// Shift, Alt and Ctrl change a drag at once, before the pointer moves again.
pub fn modifiers(c: &mut Canvas, mods: Mods, _: &mut Tx) {
    select::step(c, mods);
    shapes::step(c, mods);
}

/// The key that lends the Hand coming up returns the tool it borrowed, whatever else is held or
/// focused by now.
pub fn release(c: &mut Canvas, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let same: Option<PhysicalKeyCode> = tx.physical_key();
    if key_bindings::lends(ev) || same.is_some() && same == c.lent {
        c.hold_space(false);
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Cursor, Env, PointerButton, Runtime, WheelEvent};

    fn app() -> Runtime<Canvas> {
        let mut app = Runtime::new(
            Canvas::default(),
            crate::canvas::window_view::view,
            (800.0, 600.0),
            Env::new(true, 1.0),
        );
        crate::app_settings::system_pointers();
        // These draw all over the window. The panel has tests of its own.
        app_settings::show(Set::LayersPanel, 0.0);
        app.poll = Some(crate::canvas::frame_loop::poll);
        app.hooks.on_key_capture = Some(press);
        app.hooks.on_key_up_capture = Some(release);
        app.window_focus(true);
        app.frame(0.0);
        app.pointer_move(400.0, 300.0);
        app
    }

    fn event(key: &str, mods: Mods) -> KeyEvent {
        let key = match key.chars().next() {
            Some(c) if mods.cmd => Key::Command(c),
            _ => Key::Text(key.into()),
        };
        KeyEvent { key, mods }
    }

    fn key(app: &mut Runtime<Canvas>, key: &str, mods: Mods) {
        app.key(event(key, mods));
        settle(app);
    }

    fn settle(app: &mut Runtime<Canvas>) {
        for _ in 0..20 {
            app.frame(0.05);
        }
    }

    fn space(app: &mut Runtime<Canvas>, down: bool) {
        let space = event(" ", Mods::NONE);
        if down {
            app.key(space);
        } else {
            app.key_up(space);
        }
        app.frame(0.02);
    }

    fn click(app: &mut Runtime<Canvas>, key: &str) {
        let (x, y) = app.find(key).unwrap_or_else(|| panic!("missing {key}"));
        app.pointer_down(x, y);
        app.pointer_up(x, y);
        settle(app);
    }

    fn dot(app: &mut Runtime<Canvas>) {
        app.pointer_down(500.0, 400.0);
        app.pointer_up(500.0, 400.0);
        app.frame(0.02);
    }

    const CTRL: Mods = Mods {
        cmd: true,
        ctrl: true,
        ..Mods::NONE
    };
    const CTRL_SHIFT: Mods = Mods {
        shift: true,
        ..CTRL
    };

    #[test]
    fn keys_undo_redo_and_pick_tools() {
        let mut app = app();
        let strokes = |app: &Runtime<Canvas>| app.state.page().strokes().len();
        for (redo, mods) in [("z", CTRL_SHIFT), ("y", CTRL)] {
            dot(&mut app);
            let drawn = strokes(&app);
            key(&mut app, "z", CTRL);
            assert_eq!(strokes(&app), drawn - 1);
            key(&mut app, redo, mods);
            assert_eq!(strokes(&app), drawn);
        }
        for (letter, tool) in [
            ("h", Tool::Hand),
            ("p", Tool::Pencil),
            ("H", Tool::Hand),
            ("d", Tool::Pencil),
        ] {
            key(&mut app, letter, Mods::NONE);
            assert_eq!(app.state.tool(), tool);
        }
        let alt = Mods {
            alt: true,
            ..Mods::NONE
        };
        key(&mut app, "h", alt);
        key(&mut app, "h", CTRL);
        assert_eq!(app.state.tool(), Tool::Pencil, "chords are not letters");
    }

    #[test]
    fn keys_zoom_about_the_middle_and_fit() {
        let mut app = app();
        dot(&mut app);
        let middle = |app: &Runtime<Canvas>| {
            let page = app.state.page();
            [400.0 - page.origin[0], 300.0 - page.origin[1]].map(|v| v / page.zoom)
        };
        let before = middle(&app);
        for (name, zoom) in [
            ("=", 1.2),
            ("+", 1.44),
            ("-", 1.2),
            ("0", 1.0),
            ("-", 1.0 / 1.2),
        ] {
            key(&mut app, name, CTRL);
            assert!((app.state.zoom() - zoom).abs() < 1e-9, "{name}");
            let after = middle(&app);
            assert!((0..2).all(|i| (after[i] - before[i]).abs() < 1e-6));
        }
        app.wheel_event(WheelEvent::new(5000.0, 0.0).at(400.0, 300.0).precise(true));
        app.frame(0.02);
        assert!(app.state.ink_out_of_view((800.0, 600.0)));
        // Shift+1 types "!" on a US layout, "1" on a French one and "+" on some others.
        for typed in ["!", "1", "+"] {
            app.wheel_event(WheelEvent::new(5000.0, 0.0).at(400.0, 300.0).precise(true));
            app.key_with(
                event(typed, Mods::SHIFT),
                PhysicalKeyCode::Digit1,
                Some('1'),
            );
            settle(&mut app);
            assert!(!app.state.ink_out_of_view((800.0, 600.0)), "{typed}");
            assert_eq!(app.state.zoom(), 1.0);
        }
    }

    #[test]
    fn space_lends_the_hand_until_released() {
        let mut app = app();
        space(&mut app, true);
        app.repeat_key(event(" ", Mods::NONE));
        app.frame(0.02);
        assert_eq!((app.state.tool(), app.cursor()), (Tool::Hand, Cursor::Grab));
        let origin = app.state.page().origin;
        app.pointer_down(400.0, 300.0);
        app.pointer_move(450.0, 320.0);
        app.frame(0.02);
        // Released mid-drag, the pan goes on and the next drag draws.
        space(&mut app, false);
        assert_eq!(
            (app.state.tool(), app.cursor()),
            (Tool::Pencil, Cursor::Grabbing)
        );
        app.pointer_move(500.0, 340.0);
        app.pointer_up(500.0, 340.0);
        app.frame(0.02);
        assert_eq!(
            app.state.page().origin,
            [origin[0] + 100.0, origin[1] + 40.0]
        );
        assert!(app.state.page().strokes().is_empty());
        assert_eq!(app.cursor(), Cursor::Crosshair);
        dot(&mut app);
        assert_eq!(app.state.page().strokes().len(), 1);

        // Pressed mid-stroke, the stroke goes on.
        app.pointer_down(400.0, 300.0);
        space(&mut app, true);
        assert_eq!(app.cursor(), Cursor::Crosshair);
        app.pointer_move(450.0, 300.0);
        app.pointer_up(450.0, 300.0);
        app.frame(0.02);
        space(&mut app, false);
        assert_eq!(app.state.page().strokes().len(), 2);

        // The Hand stays the Hand.
        key(&mut app, "h", Mods::NONE);
        space(&mut app, true);
        space(&mut app, false);
        assert_eq!(app.state.tool(), Tool::Hand);
    }

    #[test]
    fn a_lost_space_release_does_not_stick() {
        let mut app = app();
        space(&mut app, true);
        app.window_focus(false);
        app.frame(0.02);
        assert_eq!(app.state.tool(), Tool::Pencil);
        // Still down on return, it only repeats.
        app.window_focus(true);
        app.repeat_key(event(" ", Mods::NONE));
        app.frame(0.02);
        assert_eq!(app.state.tool(), Tool::Pencil);

        // With the release lost outright, picking a tool or pressing Space again recovers.
        space(&mut app, true);
        key(&mut app, "p", Mods::NONE);
        assert_eq!(app.state.tool(), Tool::Pencil);
        space(&mut app, true);
        space(&mut app, true);
        space(&mut app, false);
        assert_eq!(app.state.tool(), Tool::Pencil);

        // The release counts whatever else is held by then.
        space(&mut app, true);
        app.key_up(KeyEvent {
            key: Key::Text(" ".into()),
            mods: CTRL,
        });
        app.frame(0.02);
        assert_eq!(app.state.tool(), Tool::Pencil);
    }

    #[test]
    fn space_presses_the_control_the_keyboard_is_on() {
        let mut app = app();
        for name in ["tool-pencil", "tool-hand", "zoom-out", "zoom-in"] {
            while app.presented_focus_key() != Some(name) {
                app.key(Key::Tab.into());
                app.frame(0.02);
            }
        }
        space(&mut app, true);
        space(&mut app, false);
        assert!((app.state.zoom() - 1.2).abs() < 1e-9);
        assert_eq!(app.state.tool(), Tool::Pencil);

        // Clicking a control and going back to the board leaves Space to the Hand.
        click(&mut app, "zoom-out");
        let zoom = app.state.zoom();
        space(&mut app, true);
        assert_eq!((app.state.tool(), app.state.zoom()), (Tool::Hand, zoom));
        space(&mut app, false);
        assert_eq!(app.state.tool(), Tool::Pencil);
    }

    #[test]
    fn keys_belong_to_a_name_being_edited() {
        let mut app = app();
        dot(&mut app);
        click(&mut app, "show-pages");
        click(&mut app, "more-1");
        click(&mut app, "menu-rename");
        for letter in ["h", " ", "d"] {
            key(&mut app, letter, Mods::NONE);
        }
        app.key_with(event("!", Mods::SHIFT), PhysicalKeyCode::Digit1, Some('1'));
        app.frame(0.02);
        assert_eq!(app.state.tool(), Tool::Pencil);
        for (name, mods) in [("z", CTRL), ("y", CTRL), ("z", CTRL_SHIFT), ("=", CTRL)] {
            key(&mut app, name, mods);
        }
        assert_eq!(app.state.page().strokes().len(), 1);
        assert_eq!((app.state.zoom(), app.state.tool()), (1.0, Tool::Pencil));
        assert!(app.state.sidebar.renaming());
        app.key(Key::Enter.into());
        settle(&mut app);
        assert_eq!(app.state.page().name, "h d!");
        assert_eq!(app.state.page().strokes().len(), 1);
    }

    #[test]
    fn a_middle_drag_still_pans_while_space_is_held() {
        let mut app = app();
        space(&mut app, true);
        let origin = app.state.page().origin;
        app.button_down(400.0, 300.0, PointerButton::Middle);
        app.pointer_move(420.0, 300.0);
        app.button_up(420.0, 300.0, PointerButton::Middle);
        app.frame(0.02);
        assert_eq!(app.state.page().origin, [origin[0] + 20.0, origin[1]]);
    }
}
