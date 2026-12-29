//! Checks that everything has a place among the features, and that turning them on and off hides
//! and shows it.

use super::on_and_off::{flip, now, only, read, set};
use super::owners::{Owned, setting};
use super::places::{SPOTS, brings, placed};
use super::*;
use crate::canvas::Canvas;
use crate::commands::key_bindings;
use crate::commands::key_bindings::Command;
use crate::tools::fields;
use crate::tools::kept_settings::Kit;
use rune::prefs::Prefs;
use rune::{Env, Runtime};

/// A board of somebody who opens Mugen for the first time.
fn fresh() -> Runtime<Canvas> {
    let size = (1200.0, 900.0);
    let mut app = Runtime::new(
        Canvas::default(),
        crate::canvas::window_view::view,
        size,
        Env::new(true, 1.0),
    );
    app.poll = Some(crate::canvas::frame_loop::poll);
    read(app.state.presets.prefs());
    app.frame(1.0 / 60.0);
    app
}

/// Tools, commands, actions, preferences, shapes, papers, charts and formats are matched one by
/// one above, so leaving one of them out does not compile. This is about the rest.
#[test]
fn everything_is_always_on_or_part_of_a_feature() {
    for field in Tool::ALL.into_iter().flat_map(fields) {
        assert!(setting(field.id).is_some(), "place {} in `setting`", field.id);
    }
    for leaf in cog_menu::entries::leaves() {
        assert!(placed(leaf.entry.key), "place {} in `SPOTS`", leaf.entry.key);
    }
}

#[test]
fn every_name_can_be_translated() {
    let known: Vec<&str> = crate::interface::i18n::english().values().map(String::as_str).collect();
    let features = Feature::ALL.iter().flat_map(|f| [f.section(), f.name(), f.about()]);
    let parts = Part::ALL.iter().flat_map(|part| [part.name(), part.about()]);
    let spots = SPOTS.iter().map(|spot| spot.name).filter(|name| !name.is_empty());
    for name in features.chain(parts).chain(spots) {
        assert!(known.contains(&name), "{name} is not in languages/en.json");
    }
}

#[test]
fn every_setting_a_part_brings_says_what_it_does() {
    let known: Vec<&str> = crate::interface::i18n::english().values().map(String::as_str).collect();
    for field in Tool::ALL.into_iter().flat_map(fields) {
        if field.home().iter().all(|any| any.is_empty()) {
            continue;
        }
        let about = crate::tools::setting_notes::about(field.id);
        let about = about.unwrap_or_else(|| panic!("tell what {} does", field.id));
        assert!(known.contains(&about), "{about} is not in languages/en.json");
    }
}

#[test]
fn a_part_hides_just_what_it_adds() {
    let c = Canvas::default();
    for part in Part::ALL {
        let mut parts = needs(*part).to_vec();
        only(&parts);
        let adds = brings(&c, *part);
        assert!(!adds.is_empty(), "{part:?} does nothing");
        parts.push(*part);
        only(&parts);
        assert_eq!(brings(&c, *part), adds, "{part:?}");
    }
}

#[test]
fn a_feature_starts_off_and_comes_back_with_the_parts_it_had() {
    let mut app = fresh();
    assert!(Part::ALL.iter().all(|part| !part.is_on()));
    assert!(!Tool::Math.allowed() && Tool::Pencil.allowed());
    app.update(|c, tx| {
        flip(c, Feature::Math, tx);
        assert_eq!(Feature::Math.count(), Feature::Math.parts().len());
        c.set_tool(Tool::Math);
        // The parts that need it go with it.
        set(c, TypedMath, false, tx);
        assert!(!SolveMath.is_on() && Graphs.is_on());
        let had = now();
        flip(c, Feature::Math, tx);
        assert!(!Feature::Math.is_on());
        assert_eq!(c.tool(), Tool::Pencil);
        flip(c, Feature::Math, tx);
        assert!(now() == had);
        // As after a restart.
        only(&[]);
        read(c.presets.prefs());
        assert!(now() == had);
        set(c, SolveMath, true, tx);
        assert!(TypedMath.is_on());

        set(c, CodeBlocks, true, tx);
        set(c, CodeBlocks, false, tx);
        assert!(!Feature::Code.is_on() && Feature::Code.comes() == 1);
    });
}

#[test]
fn the_keys_of_what_is_off_are_free_and_stay_with_whoever_took_them() {
    let mut c = Canvas::default();
    let chord = key_bindings::chords(Command::Palette)[0];
    assert_eq!(key_bindings::find(chord), Some(Command::Palette));
    only(&[]);
    assert_eq!(key_bindings::find(chord), None);
    assert_eq!(key_bindings::clash(Command::Pencil, chord), None);
    only(Part::ALL);
    assert_eq!(key_bindings::find(chord), Some(Command::Palette), "they were only asleep");
    only(&[]);
    key_bindings::give(&mut c, Command::Pencil, None, chord);
    only(Part::ALL);
    assert_eq!(key_bindings::find(chord), Some(Command::Pencil));
}

#[test]
fn a_hidden_setting_is_as_usual_and_is_not_forgotten() {
    let mut c = Canvas::default();
    let usual = c.kit.now.ink.hardness;
    c.kit.now.ink.hardness = 20.0;
    c.kit.touch();
    only(&[]);
    c.kit.follow();
    assert_eq!(c.kit.now.ink.hardness, usual);
    let mut prefs = Prefs::memory();
    c.kit.save(&mut prefs);
    only(Part::ALL);
    c.kit.follow();
    assert_eq!(c.kit.now.ink.hardness, 20.0);
    assert_eq!(Kit::read(&prefs).now.ink.hardness, 20.0);
}

#[test]
fn a_pen_only_has_the_look_of_a_preset_that_was_picked() {
    let mut c = Canvas::default();
    let plain = c.kit.now.ink.clone();
    let mut all = c.kit.presets_of(Tool::Pencil).into_iter();
    let pencil = all.find(|(preset, _)| preset.name == "Pencil").unwrap().0;
    only(&[]);
    c.kit.follow();
    assert_eq!(c.kit.now.ink, plain);
    c.use_preset(&pencil);
    assert_eq!(c.kit.now.ink.hardness, 70.0);
    let again = Kit::read(c.presets.prefs());
    assert_eq!(again.now.ink.hardness, 70.0);
    only(Part::ALL);
}

#[test]
fn a_locked_layer_nobody_can_see_does_not_stop_the_pen() {
    let mut c = Canvas::default();
    crate::pages::layers::add(&mut c);
    let mut stack = c.stack().clone();
    let active = stack.active;
    stack.get_mut(active).unwrap().locked = true;
    c.try_stack(stack);
    c.settle_stack();
    c.free_layer();
    assert_eq!(c.stack().active, active, "with the panel one can see why");
    only(&[]);
    c.free_layer();
    assert!(!c.stack().active().locked);
}
