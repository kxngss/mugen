//! The categories the settings are divided into, each of which folds. A new one works as soon as a
//! setting or shortcut names it; its icon and what it is about are a line in `face`.

use super::Tab;
use super::setting_list::Cat;
use crate::canvas::Canvas;
use crate::interface::icons;
use crate::interface::panel_controls::{CLOSE, LAYERS, PENCIL};
use crate::tools::Tool;
use crate::tools::select::arrange::Action;

type Icon = &'static [&'static str];

pub const SEARCH: Icon = &["M11 4a7 7 0 1 0 0 14 7 7 0 1 0 0-14zM21 21l-4.9-4.9"];
const POINTER: Icon = &["M5 3l5.5 16 2.7-6.8L20 9.5z"];
const MOVE: Icon = &["M12 2v20M2 12h20M15 19l-3 3-3-3M19 9l3 3-3 3M5 9l-3 3 3 3M9 5l3-3 3 3"];
const WINDOW: Icon =
    &["M5 4h14a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2zM3 9h18"];
/// Something is broken.
pub const ALERT: Icon = &["M12 3.5 2.5 20h19zM12 10v4.5M12 17.2h.1"];
const PAGE: Icon = &["M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8zM14 2v6h6"];
const INFO: Icon = &["M12 3a9 9 0 1 0 0 18 9 9 0 1 0 0-18zM12 16.5v-5M12 8h.1"];
const SOUND: Icon = &["M11 5 6 9H2v6h4l5 4zM15.5 8.5a5 5 0 0 1 0 7M19 5a10 10 0 0 1 0 14"];
const POWER: Icon = &["M12 2v10M18.4 6.6a9 9 0 1 1-12.8 0"];
const ZOOM: Icon = &["M11 3a8 8 0 1 0 0 16 8 8 0 1 0 0-16zM21 21l-4.3-4.3M11 8v6M8 11h6"];

pub fn tab_icon(tab: Tab) -> Icon {
    match tab {
        // From Lucide: layout-grid, with a plus in its last corner.
        Tab::Features => &["M4 4h6v6H4zM14 4h6v6h-6zM4 14h6v6H4z", "M17 14v6M14 17h6"],
        Tab::Animations => &["M13 2 4 14h7l-1 8 9-12h-7z"],
        Tab::Cursor => POINTER,
        Tab::Navigation => MOVE,
        Tab::Interface => &[
            "M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2zM3 9h18M9 21V9",
        ],
        Tab::Toolbar => &[
            "M5 13h14a2 2 0 0 1 2 2v3a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-3a2 2 0 0 1 2-2z",
            "M7.5 16.5h.1M12 16.5h.1M16.5 16.5h.1M3 4h18M3 8.5h18",
        ],
        Tab::Layout => &[
            "M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z",
            "M8.5 17h7M6.5 7H10",
        ],
        Tab::Saving => &crate::commands::key_bindings::SAVE,
        Tab::Audio => SOUND,
        Tab::Clock => &crate::commands::cog_menu::entries::CLOCK,
        Tab::About => INFO,
        Tab::Startup => POWER,
        Tab::Theme => &[
            "M12 22a10 10 0 1 1 10-10c0 2.8-2.2 4-4.5 4H15a2 2 0 0 0-1.5 3.3A1.7 1.7 0 0 1 12 22z",
            "M7 12h.1M9 8h.1M14 7h.1M17.5 10.5h.1",
        ],
        Tab::Shortcuts => &[
            "M4 5h16a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2z",
            "M6 9h.1M10 9h.1M14 9h.1M18 9h.1M6 12h.1M10 12h.1M14 12h.1M18 12h.1M8 15.5h8",
        ],
    }
}

/// A category's icon, and what it is about.
pub fn face(tab: Tab, group: &str) -> (Icon, &'static str) {
    match group {
        "Drawing and style" => (icons::tool(Tool::Pencil), ""),
        "Organizing" => (LAYERS, ""),
        "Subjects and work" => (icons::tool(Tool::Math), ""),
        "Showing and sharing" => (&crate::pages::present::ICON, ""),
        "Focus and time" => (&crate::commands::cog_menu::entries::CLOCK, ""),
        "Make it yours" => (tab_icon(Tab::Theme), ""),
        "Language" => (
            tab_icon(tab),
            tr!("settings.choose_the_language_for_menus_and_controls"),
        ),
        "All animations" => (
            &["M4 21v-7M4 10V3M12 21v-9M12 8V3M20 21v-5M20 12V3M1 14h6M9 8h6M17 16h6"],
            tr!("settings.groups.on_off_and_how_fast"),
        ),
        "App window" => (
            WINDOW,
            tr!("settings.groups.opening_closing_and_maximizing_mugen"),
        ),
        "Pages and paper" => (
            PAGE,
            tr!("settings.groups.going_from_page_to_page_and_around"),
        ),
        "Toolbar" => (
            &[
                "M5 14h14a2 2 0 0 1 2 2v2a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-2a2 2 0 0 1 2-2z",
                "M7.5 17h.1M12 17h.1M16.5 17h.1M12 3v7M9 7l3 3 3-3",
            ],
            tr!("settings.groups.tools_rising_opening_and_getting_out_of"),
        ),
        "Sidebar and settings" => (
            &["M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2zM9 3v18"],
            tr!("settings.groups.panels_coming_and_going"),
        ),
        "Menus and feedback" => (
            &["M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"],
            tr!("settings.groups.menus_messages_and_what_buttons_do_under"),
        ),
        "Pointer for each tool" | "Drawn pointers" => {
            (POINTER, tr!("settings.groups.picked_on_the_cursor_tab"))
        }
        "Brush outline" => (
            &["M12 4a8 8 0 1 0 0 16 8 8 0 1 0 0-16zM12 12h.1"],
            tr!("settings.groups.the_ring_that_shows_how_large_a"),
        ),
        "Mouse wheel" => (
            &["M12 2a6 6 0 0 1 6 6v8a6 6 0 0 1-12 0V8a6 6 0 0 1 6-6zM12 6v4"],
            tr!("settings.groups.what_turning_it_does"),
        ),
        "Smooth scrolling" => (
            &["M7 6l5 5 5-5M7 13l5 5 5-5"],
            tr!("settings.groups.the_wheel_glides_instead_of_jumping"),
        ),
        "Trackpad" => (
            &[
                "M5 4h14a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2zM3 15h18M12 15v5",
            ],
            tr!("settings.groups.speed_of_two_fingers"),
        ),
        "Zoom" if tab == Tab::Shortcuts => (ZOOM, tr!("settings.groups.closer_farther_and_back")),
        "Zoom" => (ZOOM, tr!("settings.groups.steps_and_zooming_to_fit")),
        "Moving the board" => (MOVE, tr!("settings.groups.other_ways_to_pan")),
        "Out of your way" => (
            &[
                "M6.6 6.6A14 14 0 0 0 2 12s3 7 10 7a10 10 0 0 0 5.4-1.6M10 5.2A9 9 0 0 1 12 5c7 0 10 7 10 7a15 15 0 0 1-2.2 3.2M2 2l20 20",
            ],
            tr!("settings.groups.bars_that_hide_while_you_work"),
        ),
        "Title bar" => (WINDOW, tr!("settings.groups.the_strip_at_the_top_of_the")),
        "Background" => (
            &["M12 3s6.5 6.6 6.5 11.2a6.5 6.5 0 0 1-13 0C5.5 9.6 12 3 12 3z"],
            tr!("settings.groups.the_color_or_picture_behind_settings_export"),
        ),
        "Mugen" => (
            INFO,
            tr!("settings.groups.what_you_are_running_and_what_it"),
        ),
        "Crash logs" => (
            ALERT,
            tr!("settings.groups.what_to_send_along_when_you_report"),
        ),
        "Tooltips" => (
            INFO,
            tr!("settings.groups.names_of_buttons_under_the_pointer"),
        ),
        "On the board" => (
            LAYERS,
            tr!("settings.groups.messages_and_measures_over_the_page"),
        ),
        "Solving formulas" => (
            &["M4 5h7M7.5 1.5v7M14 5h6M4 16l5 5M9 16l-5 5M14 17h6M14 20.5h6"],
            tr!("settings.groups.steps_on_the_board_from_a_right"),
        ),
        "What it holds" => (
            tab_icon(Tab::Toolbar),
            tr!("settings.groups.its_tools_and_buttons_and_their_order"),
        ),
        "How it looks" => (
            LAYERS,
            tr!("settings.groups.how_large_it_is_and_whether_it"),
        ),
        "Where the bars are" => (
            tab_icon(Tab::Layout),
            tr!("settings.groups.the_same_picked_from_lists"),
        ),
        "Board file" => (
            PAGE,
            tr!("settings.groups.saving_it_closing_it_and_opening_it"),
        ),
        "Autosave" => (
            &["M21 12a9 9 0 0 1-15.5 6.2L3 16M3 21v-5h5M3 12a9 9 0 0 1 15.5-6.2L21 8M21 3v5h-5"],
            tr!("settings.groups.saving_without_being_asked"),
        ),
        "Older versions" => (
            &["M12 3a9 9 0 1 0 0 18 9 9 0 1 0 0-18zM12 7v5l3.5 2"],
            tr!("settings.groups.what_the_file_held_before_you_saved"),
        ),
        "Crash recovery" => (
            &["M12 3l8 3v6c0 4.5-3.2 7.8-8 9-4.8-1.2-8-4.5-8-9V6zM8.5 12l2.5 2.5 4.5-5"],
            tr!("settings.groups.work_that_is_in_no_file_yet"),
        ),
        "File" => (&crate::commands::key_bindings::SAVE, tr!("settings.groups.saving_the_board")),
        "When Mugen opens" => (POWER, tr!("settings.groups.what_you_start_with")),
        "Speech to text models" => (
            icons::action(Action::Write),
            tr!("settings.groups.write_down_what_is_said_on_this"),
        ),
        "Text to speech models" => (
            icons::action(Action::Read),
            tr!("settings.groups.read_text_aloud_on_this_computer"),
        ),
        "Speech to text" => (
            icons::action(Action::Write),
            tr!("settings.groups.how_convert_to_text_works"),
        ),
        "Text to speech" => (
            icons::action(Action::Read),
            tr!("settings.groups.how_convert_to_audio_sounds"),
        ),
        "Playback" => (
            &["M7 4l13 8-13 8z"],
            tr!("settings.groups.how_audio_on_the_board_is_played"),
        ),
        "Sounds" => (
            SOUND,
            tr!("settings.groups.what_you_hear_as_mugen_opens_and"),
        ),
        "Date and time" => (
            tab_icon(Tab::Clock),
            tr!("settings.groups.how_a_pasted_date_and_time_are"),
        ),
        "Pomodoro timer" => (
            crate::together::status_chips::TIMER,
            tr!("settings.groups.focus_and_breaks_in_turn"),
        ),
        "Tools" => (PENCIL, tr!("settings.groups.one_key_for_each_tool")),
        "Pages and settings" => (PAGE, tr!("settings.groups.getting_from_page_to_page")),
        "Edit" => (
            &["M9 14 4 9l5-5M4 9h10.5a5.5 5.5 0 0 1 0 11H11"],
            tr!("settings.groups.undo_the_clipboard_and_deleting"),
        ),
        "Move and flip" => (MOVE, tr!("settings.groups.placing_what_is_selected")),
        "Sizes" => (
            WINDOW,
            tr!("settings.groups.how_large_the_pages_bar_and_the"),
        ),
        "Layers panel" => (
            LAYERS,
            tr!("settings.groups.the_layers_of_the_page_over_the"),
        ),
        "Layers" => (LAYERS, tr!("settings.groups.the_sheets_a_page_is_made_of")),
        "Groups and layers" => (
            LAYERS,
            tr!("settings.groups.what_belongs_together_and_what_lies_on"),
        ),
        "Always" => (CLOSE, tr!("settings.groups.keys_that_cannot_be_changed")),
        _ => (tab_icon(tab), ""),
    }
}

/// What a category is remembered by.
pub(super) fn id((tab, group): Cat) -> String {
    format!("{}-{group}", tab.name())
}

/// Unfolds a category, for a setting in it that is asked for.
pub(super) fn unfold(c: &mut Canvas, cat: Cat) {
    if c.app_shell.turned(&id(cat)) {
        c.app_shell.turn(&id(cat));
    }
}

#[cfg(test)]
mod tests {
    use super::super::{ENTRIES, window};
    use crate::commands::key_bindings;
    use super::*;
    use rune::{Env, Runtime};

    fn run(app: &mut Runtime<Canvas>, frames: usize) {
        for _ in 0..frames {
            app.frame(1.0 / 60.0);
        }
    }

    fn press(app: &mut Runtime<Canvas>, key: &str) {
        let (x, y) = app.find(key).unwrap_or_else(|| panic!("no {key}"));
        app.pointer_down(x, y);
        app.pointer_up(x, y);
    }

    fn opened() -> Runtime<Canvas> {
        let mut app = Runtime::new(
            Canvas::default(),
            crate::canvas::window_view::view,
            (1200.0, 900.0),
            Env::new(true, 1.0),
        );
        app.poll = Some(crate::canvas::frame_loop::poll);
        app.update(window::open);
        run(&mut app, 60);
        press(&mut app, "app-tab-Animations");
        run(&mut app, 60);
        app
    }

    #[test]
    fn every_category_says_what_it_is_about_and_stays_together() {
        let own = ENTRIES.iter().map(|e| (e.tab, e.group));
        let keys = key_bindings::ALL.iter().map(|k| (Tab::Shortcuts, k.group()));
        let mut met: Vec<(Tab, &str)> = Vec::new();
        for one in own.chain(keys) {
            assert!(!face(one.0, one.1).1.is_empty(), "{}", one.1);
            if met.last() != Some(&one) {
                assert!(!met.contains(&one), "{} is in two parts", one.1);
                met.push(one);
            }
        }
    }

    #[test]
    fn a_category_folds_and_stays_so_after_another_area() {
        let mut app = opened();
        let tall = |app: &Runtime<Canvas>| app.presented("sec-Animations-App window").unwrap().0[3];
        let fold = "fold-Animations-App window";
        let open = tall(&app);
        press(&mut app, fold);
        run(&mut app, 5);
        let midway = tall(&app);
        run(&mut app, 60);
        let folded = tall(&app);
        assert!(folded < midway && midway < open, "{folded} {midway} {open}");
        press(&mut app, "app-tab-Interface");
        run(&mut app, 60);
        press(&mut app, "app-tab-Animations");
        run(&mut app, 60);
        assert!((tall(&app) - folded).abs() < 0.5);
        press(&mut app, fold);
        run(&mut app, 60);
        assert!((tall(&app) - open).abs() < 0.5);
    }

    #[test]
    fn a_folded_category_opens_for_the_one_who_goes_there() {
        let mut app = opened();
        press(&mut app, "fold-Animations-Toolbar");
        run(&mut app, 60);
        press(&mut app, "app-cat-Animations-Toolbar");
        run(&mut app, 90);
        assert!(!app.state.app_shell.turned("Animations-Toolbar"));
        // It has come to the top, and is the one at hand.
        let top = |app: &Runtime<Canvas>, key: &str| app.presented(key).unwrap().0[1];
        let body = top(&app, "app-body");
        assert!((top(&app, "sec-Animations-Toolbar") - body).abs() < 40.0);
        let cat = app.state.app_settings.as_ref().and_then(|d| d.cat);
        assert_eq!(cat, Some((Tab::Animations, "Toolbar")));
    }
}
