//! Looking where whoever shares the board looks: always, for as long as one likes, or once.

use super::net::Ask;
use super::rules::Lead;
use super::wire::{FAR, View};
use crate::canvas::Canvas;
use rune::Tx;
use std::time::Duration;

/// Seconds between two times the others are told where the host looks.
const APART: f64 = 1.0 / 15.0;

type Camera = ([f64; 2], f64);

#[derive(Default)]
pub struct Course {
    /// What the others were last told, for the host, and the clock then.
    told: Option<(View, f64)>,
    /// Where the host looks, for a guest, and where everybody was called to but is not yet.
    pub view: Option<View>,
    pub call: Option<View>,
    /// Whether a guest who may choose goes along.
    pub follows: bool,
    /// Where that led last: the camera it takes, and where it was then headed.
    went: Option<(u64, Camera, Camera)>,
}

/// What the host looks at now.
fn looks(c: &Canvas, all: bool) -> Option<View> {
    let area = c.world_view();
    let [l, t, r, b] = area;
    let fits = l < r && t < b && area.iter().all(|v| v.abs() <= FAR);
    let page = c.active_page_id() as u64;
    fits.then_some(View { page, area, all })
}

/// Brings everybody to where the host looks, and then lets them go.
pub fn call(c: &mut Canvas) {
    if let (Some(view), Some(session)) = (looks(c, true), &c.session) {
        session.ask(Ask::View(view));
    }
}

/// Runs each frame, after the camera has moved.
pub fn step(c: &mut Canvas, clock: f64, tx: &mut Tx) -> bool {
    let Some(session) = c.session.as_mut().filter(|session| session.live()) else {
        return false;
    };
    let lead = session.state.rules.lead;
    if lead == Lead::Off {
        let course = &mut session.course;
        (course.told, course.view, course.went, course.follows) = (None, None, None, false);
        if course.call.is_none() {
            return false;
        }
    }
    if session.hosting {
        let told = session.course.told;
        let Some(view) = looks(c, false).filter(|now| told.is_none_or(|(view, _)| view != *now))
        else {
            return false;
        };
        let left = told.map_or(0.0, |(_, at)| APART - (clock - at));
        if left > 0.0 {
            tx.wake_after(Duration::from_secs_f64(left));
        } else if let Some(session) = &mut c.session {
            session.course.told = Some((view, clock));
            session.ask(Ask::View(view));
        }
        return false;
    }
    let course = &mut session.course;
    let called = course.call.take();
    let leads = lead == Lead::Forced || lead == Lead::Offered && course.follows;
    let went = course.went;
    let Some(view) = called.or(course.view.filter(|_| leads)) else {
        course.went = None;
        return false;
    };
    let page = view.page as usize;
    if c.pages().iter().all(|one| one.id != page) {
        return false;
    }
    let turned = c.active_page_id() != page || c.overview;
    if let Some((last, to, headed)) = went.filter(|_| called.is_none())
        && (last, to) == (view.page, c.aimed(view.area))
    {
        if !turned && c.headed() == headed {
            return false;
        }
        // Whoever goes elsewhere by themselves no longer follows, unless they have to.
        if lead == Lead::Offered {
            if let Some(session) = &mut c.session {
                session.course.follows = false;
                session.course.went = None;
            }
            return true;
        }
    }
    c.overview = false;
    c.select_page(page);
    let to = c.aimed(view.area);
    let fresh = went.is_none_or(|(last, before, _)| (last, before) != (view.page, to));
    c.go_to(to, called.is_some() || fresh);
    let headed = c.headed();
    if let Some(session) = &mut c.session {
        session.course.went = leads.then_some((view.page, to, headed));
    }
    true
}
