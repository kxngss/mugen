//! The settings window, worked as the user does.

use super::preview::{Clip, Stage};
use super::setting_list::Told;
use super::window::{self, Dialog};
use super::*;
use crate::app::features::Part;
use crate::canvas::Canvas;
use rune::{Env, Key, KeyEvent, Mods, Runtime};

type App = Runtime<Canvas>;

fn run(app: &mut App, frames: usize) {
    for _ in 0..frames {
        app.frame(1.0 / 60.0);
    }
}

fn opened(size: (f32, f32)) -> App {
    let mut app = Runtime::new(
        Canvas::default(),
        crate::canvas::window_view::view,
        size,
        Env::new(true, 1.0),
    );
    system_pointers();
    app.poll = Some(crate::canvas::frame_loop::poll);
    app.hooks.on_key_capture = Some(crate::commands::shortcuts::press);
    app.update(window::open);
    run(&mut app, 60);
    app
}

fn dialog(app: &App) -> &Dialog {
    app.state.app_settings.as_ref().expect("the window is open")
}

fn stage(app: &App) -> &Stage {
    &dialog(app).stage
}

fn click(app: &mut App, key: &str) {
    app.update(|_, tx| tx.scroll_into_view(key));
    run(app, 40);
    let (x, y) = app.find(key).unwrap_or_else(|| panic!("no {key}"));
    app.pointer_move(x, y);
    app.pointer_down(x, y);
    app.pointer_up(x, y);
    run(app, 40);
}

fn press(app: &mut App, key: Key, mods: Mods) {
    app.key(KeyEvent { key, mods });
    run(app, 40);
}

fn write(app: &mut App, words: &str) {
    app.update(|_, tx| tx.focus("app-search", true));
    run(app, 2);
    press(app, Key::Text(words.into()), Mods::NONE);
}

#[test]
fn resting_on_a_setting_takes_it_in_hand_and_passing_over_does_not() {
    let mut app = opened((1300.0, 900.0));
    click(&mut app, "app-tab-Navigation");
    let first = dialog(&app).told;
    assert!(first.is_some(), "an area opens with something to show");
    let over = |app: &mut App, key: &str| {
        let [x, y, _, h] = app.presented(key).unwrap().0;
        app.pointer_move(x + 30.0, y + h / 2.0);
    };
    let speed = format!("row-{}", Set::WheelSpeed.entry().key);
    over(&mut app, &speed);
    run(&mut app, 2);
    assert_eq!(dialog(&app).told, first);
    run(&mut app, 60);
    assert_eq!(dialog(&app).told, Some(Told::Set(Set::WheelSpeed)));

    // The keyboard does the same at once, and so does a change.
    app.update(|_, tx| tx.focus(Set::PanSpeed.entry().key, true));
    run(&mut app, 2);
    assert_eq!(dialog(&app).told, Some(Told::Set(Set::PanSpeed)));
    click(&mut app, Set::SmoothBoard.entry().key);
    assert!(!on(Set::SmoothBoard));
    assert_eq!(dialog(&app).told, Some(Told::Set(Set::SmoothBoard)));
}

#[test]
fn a_clip_opens_under_its_setting_and_goes_with_the_page() {
    for size in [(1300.0, 900.0), (900.0, 620.0), (500.0, 600.0)] {
        let mut app = opened(size);
        app.update(|c, _| window::go(c, Tab::Navigation));
        run(&mut app, 60);
        assert!(app.presented("arrange-window").is_none(), "nothing plays by itself");
        let had = (app.state.zoom(), app.state.can_undo());
        let key = Set::PinchSpeed.entry().key;
        let button = format!("clip-{key}");
        click(&mut app, &button);
        assert_eq!(stage(&app).plays(), Some(Clip::Set(Set::PinchSpeed)), "{size:?}");
        let [_, y, _, h] = app.presented(&format!("row-{key}")).expect("the row").0;
        let [_, top, _, tall] = app.presented("arrange-window").expect("the clip").0;
        assert!(top > y && top + tall < y + h + 1.0, "{size:?}: {top} {tall} in {y} {h}");
        assert!(top + tall < size.1, "all of it is in sight at {size:?}");
        // It goes on while the pointer rests elsewhere.
        let [x, y, _, h] = app.presented("app-tabs").unwrap().0;
        app.pointer_move(x + 5.0, y + h / 2.0);
        run(&mut app, 60);
        assert_eq!(stage(&app).plays(), Some(Clip::Set(Set::PinchSpeed)));
        assert_eq!((app.state.zoom(), app.state.can_undo()), had);

        // Another takes its place, and the button closes it.
        let other = format!("clip-{}", Set::ZoomStep.entry().key);
        click(&mut app, &other);
        assert_eq!(stage(&app).plays(), Some(Clip::Set(Set::ZoomStep)));
        click(&mut app, &other);
        assert!(app.presented("arrange-window").is_none(), "the button closes it at {size:?}");
        click(&mut app, &button);
        app.update(|c, _| window::go(c, Tab::Saving));
        run(&mut app, 60);
        assert!(app.presented("arrange-window").is_none(), "it went with its page");
    }
}

#[test]
fn every_part_of_a_feature_shows_what_it_adds_and_stays_as_it_is() {
    for size in [(1300.0, 900.0), (500.0, 600.0)] {
        let mut app = opened(size);
        let feature = Part::Stars.feature();
        let parts = feature.parts();
        let had = parts.iter().map(|part| part.is_on()).collect::<Vec<_>>();
        app.update(|c, tx| window::visit(c, feature, tx));
        run(&mut app, 60);
        assert_eq!(stage(&app).plays(), Some(Clip::Part(parts[0])), "the first plays by itself");
        for part in &parts[1..] {
            let button = format!("clip-{}", part.row());
            click(&mut app, &button);
            assert_eq!(stage(&app).plays(), Some(Clip::Part(*part)));
            let [_, y, _, h] = app.presented(&format!("row-{}", part.row())).expect("the card").0;
            let [_, top, _, tall] = app.presented("arrange-window").expect("the clip").0;
            assert!(top > y && top + tall < y + h, "{size:?}: {top} {tall} in {y} {h}");
        }
        assert_eq!(had, parts.iter().map(|part| part.is_on()).collect::<Vec<_>>());
        assert!(app.state.objects().is_empty(), "nothing of it is on the user's board");
        app.update(|c, _| window::go(c, Tab::Saving));
        run(&mut app, 60);
        assert!(!matches!(stage(&app).plays(), Some(Clip::Part(_))), "it went with its page");
        assert!(app.presented("arrange-window").is_none(), "nothing of it shows");
    }
}

#[test]
fn features_and_the_parts_of_one_can_be_searched() {
    let mut app = opened((1300.0, 900.0));
    app.update(|c, _| window::go(c, Tab::Features));
    run(&mut app, 60);
    let shows = |app: &App, part: Part| app.presented(&format!("row-{}", part.row())).is_some();
    let look_for = |app: &mut App, words: &str| {
        app.update(|_, tx| tx.focus(features_page::SIFT, true));
        run(app, 2);
        press(app, Key::Text(words.into()), Mods::NONE);
    };
    assert!(!shows(&app, Part::Stars));
    look_for(&mut app, Part::Stars.name());
    assert!(shows(&app, Part::Stars), "a part is found among the features");
    press(&mut app, Key::Escape, Mods::NONE);
    assert!(dialog(&app).sifted().is_empty() && !shows(&app, Part::Stars));

    let feature = Part::Stars.feature();
    app.update(|c, tx| window::visit(c, feature, tx));
    run(&mut app, 60);
    look_for(&mut app, Part::Stars.name());
    let others = feature.parts().iter().filter(|part| **part != Part::Stars);
    assert!(shows(&app, Part::Stars));
    assert!(others.clone().any(|part| !shows(&app, *part)));
    press(&mut app, Key::Escape, Mods::NONE);
    look_for(&mut app, "no such thing");
    assert!(app.presented("app-none").is_some());
}

#[test]
fn a_click_on_the_words_opens_the_clip_and_a_change_plays_it_again() {
    let mut app = opened((1300.0, 900.0));
    click(&mut app, "app-tab-Navigation");
    let [x, y, _, h] = app
        .presented(&format!("row-{}", Set::Wheel.entry().key))
        .expect("the row")
        .0;
    let (x, y) = (x + 30.0, y + h / 2.0);
    app.pointer_move(x, y);
    app.pointer_down(x, y);
    app.pointer_up(x, y);
    run(&mut app, 60);
    assert_eq!(stage(&app).plays(), Some(Clip::Set(Set::Wheel)));
    click(&mut app, Set::WheelReversed.entry().key);
    assert!(on(Set::WheelReversed));
    assert_eq!(stage(&app).plays(), Some(Clip::Set(Set::Wheel)));
}

#[test]
fn everything_is_searched_and_what_is_found_can_be_set_there() {
    let mut app = opened((1300.0, 900.0));
    write(&mut app, "tooltips");
    let key = Set::Tooltips.entry().key;
    assert!(app.presented(&format!("row-{key}")).is_some());
    click(&mut app, key);
    assert!(!on(Set::Tooltips));
    press(&mut app, Key::Escape, Mods::NONE);
    assert!(dialog(&app).query().is_empty(), "the search goes first");
    write(&mut app, "no such thing");
    assert!(app.presented("app-none").is_some());
    press(&mut app, Key::Escape, Mods::NONE);

    // What is changed is listed, until all of it is reset.
    click(&mut app, "app-changed");
    assert!(app.presented(&format!("row-{key}")).is_some());
    click(&mut app, "app-reset-all");
    click(&mut app, "app-reset-no");
    assert!(!on(Set::Tooltips));
    click(&mut app, "app-reset-all");
    click(&mut app, "app-reset-yes");
    assert!(on(Set::Tooltips));
    assert!(
        Tab::ALL
            .into_iter()
            .all(|tab| setting_list::changed(&app.state, tab) == 0)
    );
}

#[test]
fn a_switch_for_all_sets_each_of_them() {
    let mut app = opened((1300.0, 900.0));
    let own = || {
        let all = ENTRIES.iter();
        all.filter(|e| (e.tab, e.group) == (Tab::Animations, "Pages and paper"))
    };
    click(&mut app, "app-tab-Animations");
    click(&mut app, "all-Animations-Pages and paper");
    assert!(own().all(|e| !on(e.set)));
    click(&mut app, "all-Animations-Pages and paper");
    assert!(own().all(|e| on(e.set)));
}

#[test]
fn language_changes_the_open_window_and_survives_loading_preferences() {
    let mut app = opened((1200.0, 800.0));
    let key = Set::Language.entry().key;
    assert_eq!(crate::interface::i18n::language(), "en");
    click(&mut app, "app-tab-Interface");
    let tabs = |app: &App| app.presented("app-tabs").unwrap().0[0];
    let left = tabs(&app);
    click(&mut app, key);
    click(&mut app, "app-choice-12");
    assert_eq!(crate::interface::i18n::language(), "it");
    assert_eq!(Set::Language.entry().says(), "Italiano");
    // It keeps the number it had when there were more languages.
    assert_eq!(app.state.presets.prefs().get(key), Some(14.0));
    show(Set::Language, 0.0);
    load(app.state.presets.prefs());
    assert_eq!(crate::interface::i18n::language(), "it");
    // One that is gone is as usual.
    let _ = app.state.presets.prefs_mut().set(key, &4.0);
    load(app.state.presets.prefs());
    assert_eq!(crate::interface::i18n::language(), "en");
    click(&mut app, key);
    click(&mut app, "app-choice-9");
    assert_eq!(tr!("file.save"), "Speichern");
    assert!(Told::Set(Set::Language).found(&app.state, "Sprache"));
    assert!((tabs(&app) - left).abs() < 1.0);
    put(&mut app.state, Set::Language, 0.0);
    assert!(!app.state.presets.prefs().contains(key));
}

#[test]
fn controls_stay_beside_their_names_in_every_language() {
    for size in [(1300.0, 900.0), (900.0, 620.0)] {
        let mut app = opened(size);
        for i in 0..crate::interface::i18n::NAMES.len() {
            put(&mut app.state, Set::Language, i as f64);
            for set in [Set::Language, Set::SayVoice] {
                app.update(move |c, tx| window::find(c, Told::Set(set), tx));
                run(&mut app, 60);
                let key = set.entry().key;
                let row = app.presented(&format!("row-{key}")).expect("the row").0;
                let control = app.presented(key).expect("the control").0;
                let off = (control[1] + control[3] / 2.0) - (row[1] + row[3] / 2.0);
                assert!(off.abs() < 2.0, "{key} in language {i}: {off}");
            }
        }
    }
}

#[test]
fn a_choice_is_picked_from_its_menu() {
    let mut app = opened((1300.0, 900.0));
    click(&mut app, "app-tab-Navigation");
    let key = Set::Wheel.entry().key;
    click(&mut app, key);
    assert!(app.presented("app-choices").is_some());
    press(&mut app, Key::Escape, Mods::NONE);
    assert!(app.presented("app-choices").is_none() && app.state.app_settings.is_some());
    click(&mut app, key);
    let other = 1 - pick(Set::Wheel);
    click(&mut app, &format!("app-choice-{other}"));
    assert_eq!(pick(Set::Wheel), other);
}

#[test]
fn pressing_keys_finds_what_they_do_and_new_ones_are_recorded() {
    let mut app = opened((1300.0, 900.0));
    click(&mut app, "app-tab-Shortcuts");
    let ctrl = Mods {
        cmd: true,
        ..Mods::NONE
    };
    press(&mut app, Key::Text("z".into()), ctrl);
    assert_eq!(dialog(&app).told, Some(Told::Key(key_bindings::Command::Undo)));
    let key = key_bindings::Command::Undo.key();
    click(&mut app, &format!("{key}-0"));
    // Those of another are only taken when the user says so.
    press(&mut app, Key::Text("p".into()), Mods::NONE);
    assert_eq!(key_bindings::chords(key_bindings::Command::Undo).len(), 1);
    click(&mut app, "app-keys-take");
    assert_eq!(key_bindings::chords(key_bindings::Command::Undo)[0].to_string(), "P");
    assert!(key_bindings::altered(key_bindings::Command::Pencil));
    click(&mut app, &format!("{key}-reset"));
    assert_eq!(key_bindings::chords(key_bindings::Command::Undo)[0].to_string(), "Ctrl+Z");
}

#[test]
fn it_opens_at_a_setting_wherever_that_is() {
    for size in [(1300.0, 900.0), (900.0, 620.0), (500.0, 600.0)] {
        for set in [Set::BackDelay, Set::NibContrast, Set::ShapesCursor] {
            let mut app = opened(size);
            app.update(|c, tx| window::open_at(c, set.entry().tab, Some(set), tx));
            run(&mut app, 90);
            let key = set.entry().key;
            let [_, y, _, h] = app.presented(key).unwrap_or_else(|| panic!("{key}")).0;
            assert!(
                y > 0.0 && y + h < size.1,
                "{key} is out of sight at {size:?}"
            );
            assert_eq!(app.presented_focus_key(), Some(key), "{size:?}");
            assert_eq!(dialog(&app).told, Some(Told::Set(set)));
        }
    }
}

#[test]
fn the_usual_pointers_are_the_ones_that_were_picked() {
    for (set, name, finish) in [
        (Set::ArrowCursor, "Modern", "Ink"),
        (Set::ButtonCursor, "Paper plane", "Ink"),
        (Set::HandCursor, "Open hand", "Ink"),
        (Set::PencilCursor, "Mugen pen", "Silver"),
        (Set::EraserCursor, "Block", "Ink"),
        (Set::TextCursor, "Capsule", "Ink"),
        (Set::ShapesCursor, "Square", "Ink"),
        (Set::ImageCursor, "Picture", "Ink"),
        (Set::DataCursor, "Table", "Ink"),
        (Set::MathCursor, "Formula", "Ink"),
    ] {
        let look = Look::of(set.entry().usual).unwrap();
        let worn = crate::interface::theme::pointer::FINISHES[look.finish].0;
        assert_eq!((look.art().name, worn), (name, finish), "{set:?}");
    }
    assert_eq!(Set::CursorSize.entry().usual, 24.0);
}

#[test]
fn a_saved_way_of_closing_stays_what_it_was() {
    let entry = Set::Closing.entry();
    let Kind::Choice(names) = entry.kind else {
        panic!("closing is a choice");
    };
    assert_eq!(names[COLLAPSE], "Collapse");
    assert_eq!(names[AT_ONCE], "None");
    assert_eq!(names[EXPLODING], "Exploding");
    assert_eq!(names[PAPER], "Paper");
    assert_eq!(names[SILK], "Silk");
    assert_eq!(names[LIQUIFY], "Liquify");
    assert_eq!(names[LIQUID_CHROME], "Liquid Chrome");
    assert_eq!(entry.usual as usize, LIQUID_CHROME);
}

#[test]
fn all_panels_have_one_color_where_they_are_to_be_alike() {
    let own = |tab: Tab| crate::interface::theme::area::PAPERS[tab as usize].map(rune::Color::srgb);
    let [theme, cursor] = [Tab::Theme, Tab::Cursor].map(|tab| super::area_face::Face::Area(tab));
    let mut app = opened((1300.0, 900.0));
    let usual = rune::Color::srgb(crate::interface::theme::area::ALIKE);
    assert_eq!(theme.colors()[0], usual);
    click(&mut app, "app-tab-Theme");
    let key = Set::PanelColor.entry().key;
    click(&mut app, Set::ColorfulPanels.entry().key);
    assert!(!works(Set::PanelColor), "each has its own");
    assert_eq!(theme.colors(), own(Tab::Theme));
    click(&mut app, Set::ColorfulPanels.entry().key);
    assert!(works(Set::PanelColor));
    assert_eq!(theme.colors(), cursor.colors());

    // Its code is typed, and one that makes no sense changes nothing.
    let mut write = |code: &str| {
        click(&mut app, key);
        app.update(|c, tx| {
            c.app_settings.as_mut().unwrap().hex = rune::TextEdit::new("");
            tx.focus("app-hex", true);
        });
        run(&mut app, 2);
        press(&mut app, Key::Text(code.into()), Mods::NONE);
        press(&mut app, Key::Enter, Mods::NONE);
        let color = theme.colors()[0];
        press(&mut app, Key::Escape, Mods::NONE);
        assert!(app.presented("app-choices").is_none());
        assert!(app.state.app_settings.is_some(), "only the picker went");
        color
    };
    assert_eq!(write("#f5efe0"), rune::Color::srgb(0xf5efe0));
    assert_eq!(write("nothing"), rune::Color::srgb(0xf5efe0));

    // The plane is picked from by hand.
    click(&mut app, key);
    let [x, y, w, h] = app.presented("color-plane").unwrap().0;
    app.pointer_down(x + w * 0.5, y + h * 0.5);
    app.pointer_move(x + w - 1.0, y + h * 0.5);
    app.pointer_up(x + w - 1.0, y + h * 0.5);
    run(&mut app, 5);
    assert_ne!(get(Set::PanelColor), f64::from(0xf5efe0));
    press(&mut app, Key::Escape, Mods::NONE);
    click(&mut app, "app-reset-tab");
    assert_eq!(theme.colors()[0], usual);
}

#[test]
fn the_light_is_under_the_pointer_before_it_rests() {
    let mut app = opened((1300.0, 900.0));
    click(&mut app, "app-tab-Navigation");
    let first = dialog(&app).told;
    for set in [Set::WheelSpeed, Set::PanSpeed] {
        let row = format!("row-{}", set.entry().key);
        let [x, y, _, h] = app.presented(&row).unwrap().0;
        app.pointer_move(x + 30.0, y + h / 2.0);
        run(&mut app, 2);
        let ([_, top, ..], opacity) = app.presented("app-lit").expect("the light");
        assert!((top - y).abs() < 1.0 && opacity > 0.99, "{top} {y} {opacity}");
        assert_eq!(dialog(&app).told, first);
    }
    // Over a title it is back at once, without a flight across the list.
    let first = first.expect("an area opens with something to show");
    let [x, y, ..] = app.presented(&super::rows::section_key(first.cat())).unwrap().0;
    app.pointer_move(x + 30.0, y + 15.0);
    run(&mut app, 2);
    let y = app.presented(&format!("row-{}", first.key())).unwrap().0[1];
    let ([_, top, ..], opacity) = app.presented("app-lit").expect("the light");
    assert!((top - y).abs() < 1.0 && opacity > 0.99, "{top} {y} {opacity}");
}

#[test]
fn features_can_be_filtered_to_those_on_and_all_turned_on_and_off() {
    let mut app = opened((1300.0, 900.0));
    let feature = Part::Stars.feature();
    crate::app::features::on_and_off::only(&[]);
    app.update(|c, _| window::go(c, Tab::Features));
    run(&mut app, 60);
    click(&mut app, "features-show-on");
    assert!(app.presented("app-none").is_some(), "nothing is on");
    click(&mut app, "features-turn-all");
    assert!(Part::ALL.iter().all(|part| part.is_on()));
    assert!(app.presented(&format!("row-{}", feature.row())).is_some());
    click(&mut app, "features-turn-all");
    assert!(Part::ALL.iter().all(|part| !part.is_on()));
    click(&mut app, "features-undo-all");
    assert!(Part::ALL.iter().all(|part| part.is_on()), "undo brings them back");
    click(&mut app, "features-show-all");
    click(&mut app, "features-show-on");
    let kept = crate::interface::dialog_frame::Shell::read(app.state.presets.prefs());
    assert!(kept.only_on, "the filter is kept");

    click(&mut app, "features-show-all");
    let id = super::categories::id((Tab::Features, feature.section()));
    click(&mut app, "features-fold-all");
    assert!(app.state.app_shell.turned(&id), "every section is folded");
    click(&mut app, "features-fold-all");
    assert!(!app.state.app_shell.turned(&id));
}
