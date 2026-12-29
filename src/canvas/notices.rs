//! The messages of the board: what was deleted, with its Undo, and what there is to say or offer.

use super::Canvas;
use crate::app::features::Part;
use crate::app_settings::{self, Set};
use rune::Tx;
use std::time::Duration;

/// Key of the deletion message, which holds it while the pointer or keyboard is on it.
pub const DELETED: &str = "deleted";
/// The key of any other message.
pub const SAID: &str = "said";

/// The message after pages are deleted or cleared. Any other edit, undo or redo removes it, so its
/// Undo can only ever bring back those.
pub(super) struct Notice {
    /// What is gone, or what there is to say.
    name: String,
    /// What happened to it and what to call taking that back, if it can be undone.
    gone: Option<[&'static str; 2]>,
    /// Seconds still to show, counted while nothing holds it.
    left: f64,
    /// Clock when counting last resumed.
    since: Option<f64>,
    /// The parts of features it offers to turn on.
    offers: Vec<Part>,
}

impl Canvas {
    /// What was just deleted or cleared, while its message shows: a page by its name, or how many.
    pub fn deleted(&self) -> Option<&str> {
        self.gone().map(|(_, what)| what)
    }

    /// The same with the words for it.
    pub fn gone(&self) -> Option<([&'static str; 2], &str)> {
        let notice = self.notice.as_ref()?;
        Some((notice.gone?, notice.name.as_str()))
    }

    /// What went wrong, while its message shows.
    pub fn said(&self) -> Option<&str> {
        let notice = self.notice.as_ref().filter(|n| n.gone.is_none());
        notice.map(|n| n.name.as_str())
    }

    pub fn say(&mut self, words: impl Into<String>) {
        self.notice = Some(Notice {
            name: words.into(),
            gone: None,
            left: app_settings::get(Set::NoticeSecs),
            since: None,
            offers: Vec::new(),
        });
    }

    /// Tells that something is off, with a button that turns it on.
    pub fn offer(&mut self, parts: Vec<Part>) {
        /// There is something to decide.
        const LEAST: f64 = 8.0;
        let names: Vec<&str> = parts.iter().map(|part| part.name()).collect();
        self.say(tr!("features.turn_on_name_to_edit_this", name = names.join(", ")));
        if let Some(notice) = &mut self.notice {
            notice.left = notice.left.max(LEAST);
            notice.offers = parts;
        }
    }

    /// What the message on the board offers to turn on.
    pub fn offered(&self) -> Option<Vec<Part>> {
        let offers = &self.notice.as_ref()?.offers;
        (!offers.is_empty()).then(|| offers.clone())
    }

pub fn dismiss_notice(&mut self) {
        self.notice = None;
    }

pub fn tell_gone(&mut self, words: [&'static str; 2], name: String) {
        self.notice = Some(Notice {
            name,
            gone: Some(words),
            left: app_settings::get(Set::NoticeSecs),
            since: None,
            offers: Vec::new(),
        });
    }
}

/// Counts down the deletion message unless the pointer or keyboard is on it.
pub(super) fn notice_step(canvas: &mut Canvas, clock: f64, tx: &mut Tx) -> bool {
    let Some(notice) = &mut canvas.notice else {
        return false;
    };
    let held = [DELETED, SAID].iter().any(|key| tx.is_hovered(key) || tx.focus_within(key));
    if held {
        notice.since = None;
        return false;
    }
    notice.left -= clock - notice.since.replace(clock).unwrap_or(clock);
    if notice.left <= 0.0 {
        canvas.notice = None;
        return true;
    }
    tx.wake_after(Duration::from_secs_f64(notice.left));
    false
}
