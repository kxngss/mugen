//! Which parts are on: keeping that between runs, turning parts on with what they need, and
//! offering what is missing.

use super::needs;
use super::owners::{Home, editor};
use crate::canvas::Canvas;
use crate::object::Object;
use super::Part::*;
use super::{Feature, Part};
use rune::Tx;
use rune::prefs::Prefs;
use std::cell::Cell;
use std::collections::BTreeMap;

/// One for each part.
pub type Switches = [bool; Part::ALL.len()];

pub(super) fn open(home: Home, on: &Switches) -> bool {
    home.iter().all(|any| any.is_empty() || any.iter().any(|part| on[*part as usize]))
}

/// Which parts are on, and which come back with a feature that is not.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct State {
    pub(super) on: Switches,
    pub(super) last: Switches,
}

const NEW: State = State {
    on: [false; Part::ALL.len()],
    // The first time a feature is turned on, all of it is.
    last: [true; Part::ALL.len()],
};

thread_local! {
    /// The window's thread is the only one that asks, as with the settings.
    pub(super) static NOW: Cell<State> = const { Cell::new(NEW) };
}

const STORE: &str = "features";
type Stored = (Vec<String>, BTreeMap<String, Vec<String>>);

/// Reads which parts are on. Nobody has any until they turn them on.
pub fn read(prefs: &Prefs) {
    let (on, last): Stored = prefs.get(STORE).unwrap_or_default();
    let mut state = NEW;
    for part in Part::ALL {
        let named = |keys: &[String]| keys.iter().any(|key| key == part.key());
        state.on[*part as usize] = named(&on);
        if let Some(keys) = last.get(part.feature().key()) {
            state.last[*part as usize] = named(keys);
        }
    }
    NOW.set(state);
}

#[cfg(not(test))]
pub fn load(prefs: &Prefs) {
    read(prefs);
}

/// Most tests are about what a feature does, so they start with all of them on. Those about being
/// off call `read` or `only`.
#[cfg(test)]
pub fn load(prefs: &Prefs) {
    read(prefs);
    if !prefs.contains(STORE) {
        only(Part::ALL);
    }
}

/// Has exactly these on.
#[cfg(test)]
pub fn only(parts: &[Part]) {
    let mut state = NEW;
    for part in parts {
        state.on[*part as usize] = true;
    }
    NOW.set(state);
}

/// It holds for this run even if the disk refuses.
fn save(prefs: &mut Prefs) {
    let state = NOW.get();
    let keys = |parts: &[Part], own: &Switches| -> Vec<String> {
        let mine = parts.iter().filter(|part| own[**part as usize]);
        mine.map(|part| part.key().to_owned()).collect()
    };
    let last = Feature::ALL.iter().filter_map(|feature| {
        let own = keys(feature.parts(), &state.last);
        // All of it is what comes anyway.
        (own.len() < feature.parts().len()).then(|| (feature.key().to_owned(), own))
    });
    let stored: Stored = (keys(Part::ALL, &state.on), last.collect());
    let _ = prefs.set(STORE, &stored);
}

/// Which parts are on, to compare with later.
pub fn now() -> Switches {
    NOW.get().on
}

/// Why a part cannot be turned off now.
pub fn held(c: &Canvas, part: Part) -> Option<&'static str> {
    let live = c.session.is_some() && part == HostJoin && part.is_on();
    live.then(|| tr!("features.leave_the_shared_board_first"))
}

/// The same for a feature.
pub fn stuck(c: &Canvas, feature: Feature) -> Option<&'static str> {
    feature.parts().iter().find_map(|part| held(c, *part))
}

pub(super) fn with(mut on: Switches, part: Part) -> Switches {
    on[part as usize] = true;
    needs(part).iter().fold(on, |on, other| with(on, *other))
}

pub(super) fn without(mut on: Switches, part: Part) -> Switches {
    on[part as usize] = false;
    let lost = Part::ALL.iter().filter(|other| needs(**other).contains(&part));
    for other in lost {
        on[*other as usize] = false;
    }
    on
}

/// Has a part on, with what it needs, until this goes. It is for the board of the settings' clips,
/// which shows what a part adds to those who have it off. Nothing of it is kept.
pub struct Lent(State);

impl Lent {
    pub fn of(part: Part) -> Self {
        let had = NOW.get();
        NOW.set(State {
            on: with(had.on, part),
            ..had
        });
        Self(had)
    }
}

impl Drop for Lent {
    fn drop(&mut self) {
        NOW.set(self.0);
    }
}

/// Turns a part on with what it needs, or off with what needs it.
pub fn set(c: &mut Canvas, part: Part, on: bool, tx: &mut Tx) {
    if !on && held(c, part).is_some() {
        return;
    }
    let now = NOW.get().on;
    apply(c, if on { with(now, part) } else { without(now, part) }, tx);
}

/// Turns a feature off, or on with the parts it had last.
pub fn flip(c: &mut Canvas, feature: Feature, tx: &mut Tx) {
    let state = NOW.get();
    let mut next = state.on;
    if feature.is_on() {
        if stuck(c, feature).is_some() {
            return;
        }
        feature.parts().iter().for_each(|part| next[*part as usize] = false);
    } else {
        let back = feature.parts().iter().filter(|part| state.last[**part as usize]);
        next = back.fold(next, |on, part| with(on, *part));
    }
    apply(c, next, tx);
}

/// Puts the switches back as `now` once gave them.
pub fn restore(c: &mut Canvas, had: Switches, tx: &mut Tx) {
    apply(c, had, tx);
}

/// Turns every part on, or off all that nothing holds.
pub fn all(c: &mut Canvas, on: bool, tx: &mut Tx) {
    let mut next = [on; Part::ALL.len()];
    if !on {
        let kept = Part::ALL.iter().filter(|part| held(c, **part).is_some());
        next = kept.fold(next, |next, part| with(next, *part));
    }
    apply(c, next, tx);
}

fn apply(c: &mut Canvas, next: Switches, tx: &mut Tx) {
    let mut state = NOW.get();
    let had = std::mem::replace(&mut state.on, next);
    for feature in Feature::ALL {
        let any = |on: &Switches| feature.parts().iter().any(|part| on[*part as usize]);
        // What it had as it went is what it comes back with.
        if any(&had) && !any(&next) {
            for part in feature.parts() {
                state.last[*part as usize] = had[*part as usize];
            }
        }
    }
    let lost = Part::ALL.iter().any(|part| had[*part as usize] && !next[*part as usize]);
    if lost {
        // While it is still on: ending a gesture or closing an editor may need its settings.
        c.put_down();
    }
    NOW.set(state);
    save(c.presets.prefs_mut());
    c.heed(tx);
}

/// Turns on what somebody was offered.
pub fn accept(c: &mut Canvas, tx: &mut Tx) {
    if let Some(parts) = c.offered() {
        c.dismiss_notice();
        parts.iter().for_each(|part| set(c, *part, true, tx));
    }
}

/// Whether what `home` asks for is there. If not, offers to turn on what is missing.
pub fn granted(c: &mut Canvas, home: Home) -> bool {
    if NOW.with(|now| open(home, &now.get().on)) {
        return true;
    }
    let on = NOW.get().on;
    let missing = home.iter().filter(|any| !open([any, &[]], &on));
    let parts: Vec<Part> = missing.filter_map(|any| any.first().copied()).collect();
    c.offer(parts);
    false
}

/// Whether an object can be edited. If not, offers to turn on what that takes.
pub fn edits(c: &mut Canvas, object: &Object) -> bool {
    granted(c, editor(object))
}
