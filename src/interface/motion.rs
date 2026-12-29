//! What everything around the tools moves by. Each movement belongs to a switch in the app's
//! settings, which is asked here and nowhere else whether it plays and how fast.

use crate::app_settings::{self, Set};
use rune::{Anim, Curve, Easing, Spring, SpringPair, Transition};

/// A movement, and the switch that turns it off.
#[derive(Clone, Copy)]
pub struct Timed {
    set: Set,
    curve: Curve,
}

const fn spring(set: Set, duration: f32, bounce: f32) -> Timed {
    Timed {
        set,
        curve: Curve::Spring(Spring::new(duration, bounce)),
    }
}

const fn tween(set: Set, duration: f32, easing: Easing) -> Timed {
    Timed {
        set,
        curve: Curve::tween(duration, easing),
    }
}

impl Timed {
    /// The same movement under another switch.
    pub const fn of(self, set: Set) -> Self {
        Self { set, ..self }
    }

    /// For what only takes springs. It does not move at all while its switch is off.
    pub fn spring(self) -> Spring {
        match self.curve {
            Curve::Spring(spring) if moves(self.set) => {
                Spring::new(spring.duration / rate() as f32, spring.bounce)
            }
            _ => Spring::NONE,
        }
    }

    /// Starts `seconds` later.
    pub fn after(self, seconds: f32) -> Anim {
        Anim {
            delay: delay(self.set, seconds),
            ..self.into()
        }
    }
}

impl From<Timed> for Anim {
    fn from(timed: Timed) -> Self {
        match timed.curve {
            _ if !moves(timed.set) => Self::INSTANT,
            Curve::Tween { duration, easing } => {
                Curve::tween(duration / rate() as f32, easing).into()
            }
            _ => timed.spring().into(),
        }
    }
}

pub trait Paced {
    /// Comes by `enter` and goes by `exit`, both under the switch of `enter`.
    fn paced(self, enter: Timed, exit: Timed) -> Self;
}

impl Paced for Transition {
    fn paced(self, enter: Timed, exit: Timed) -> Self {
        if moves(enter.set) {
            let exit = exit.of(enter.set);
            self.springs(SpringPair::new(enter.spring(), exit.spring()))
        } else {
            Self::none()
        }
    }
}

/// How many times faster than usual everything moves.
pub fn rate() -> f64 {
    app_settings::get(Set::Speed)
}

/// Whether the user lets this move. What the system asks for is Rune's to respect, or `plays`'.
pub fn moves(set: Set) -> bool {
    any() && app_settings::on(set)
}

/// Whether anything moves at all, as far as the user goes.
pub fn any() -> bool {
    app_settings::pick(Set::Motion) != app_settings::OFF
}

/// Whether to reduce motion, where the user overrules the system.
pub fn overruled() -> Option<bool> {
    match app_settings::pick(Set::Motion) {
        app_settings::FOLLOW => None,
        choice => Some(choice == app_settings::OFF),
    }
}

/// Seconds to wait before something under `set` starts.
pub fn delay(set: Set, seconds: f32) -> f32 {
    if moves(set) {
        seconds / rate() as f32
    } else {
        0.0
    }
}

/// Light coming on under the pointer, and going again.
pub const HOVER: Timed = spring(Set::Feedback, 0.14, 0.0);
pub const LEAVE: Timed = spring(Set::Feedback, 0.20, 0.0);
pub const PRESS: Timed = spring(Set::Feedback, 0.12, 0.0);
pub const RELEASE: Timed = spring(Set::Feedback, 0.23, 0.24);
/// The block behind a choice in the settings, and what turns or slides with it.
pub const SLIDE: Timed = spring(Set::Feedback, 0.32, 0.1);
/// Things that change places: the picked tool's pill, bar items, blocks behind a choice.
pub const GLIDE: Timed = spring(Set::Toolbar, 0.28, 0.2);
/// A picked tool rising over the bar, and going back down.
pub const LIFT: Timed = spring(Set::ToolLift, 0.34, 0.0);
/// The rows of the command palette changing places as they are found, and the light on the picked one.
pub const SORT: Timed = spring(Set::Menus, 0.24, 0.0);
/// What a menu holds going back.
pub const CLOSE: Timed = spring(Set::Menus, 0.15, 0.0);
/// A menu dropping from its control in the settings.
pub const DROP: Timed = spring(Set::Menus, 0.3, 0.0);
/// The bar opening into the settings, and folding back. It sets off softly, and lands without
/// passing its place or creeping up to it.
pub const UNFOLD: Timed = tween(Set::Tray, 0.50, Easing::cubic(0.35, 0.0, 0.15, 1.0));
pub const REFOLD: Timed = tween(Set::Tray, 0.38, Easing::cubic(0.4, 0.0, 0.2, 1.0));
/// The tray showing in the bar as it opens, and melting into it as it folds.
pub const SHOW: Timed = tween(Set::Tray, 0.20, Easing::EASE_OUT);
pub const MELT: Timed = tween(Set::Tray, 0.32, Easing::EASE_IN);
/// The settings coming to rest in the open tray, one row after another, and leaving it together.
pub const ARRIVE: Timed = tween(Set::Tray, 0.36, Easing::cubic(0.2, 0.5, 0.2, 1.0));
pub const DEPART: Timed = tween(Set::Tray, 0.14, Easing::EASE_OUT);
/// Seconds until the first of those rows, and from one to the next.
pub const LEAD: f32 = 0.15;
pub const CASCADE: f32 = 0.03;
/// Settings that come and go while the tray is open.
pub const SURFACE: Timed = spring(Set::Tray, 0.38, 0.0);
/// Sections and pickers folding out.
pub const FOLD: Timed = spring(Set::Tray, 0.24, 0.0);
/// Seconds between one row of a menu and the next.
pub const STAGGER: f32 = 0.018;
/// The sidebar growing and shrinking, and its rows changing places.
pub const SHIFT: Timed = spring(Set::Sidebar, 0.27, 0.06);
/// The page's name in the closed sidebar making way for the next one.
pub const SWITCH: Timed = spring(Set::Sidebar, 0.3, 0.0);
/// The page settings docking and leaving, and their sections settling in.
pub const DOCK: Timed = spring(Set::Panel, 0.38, 0.0);
pub const UNDOCK: Timed = spring(Set::Panel, 0.3, 0.0);
pub const ENTER: Timed = spring(Set::Panel, 0.42, 0.0);
/// The toolbar going over its edge while nobody needs it, and coming back with a little life.
pub const TUCK: Timed = tween(Set::Tuck, 0.46, Easing::cubic(0.5, 0.0, 0.2, 1.0));
pub const RISE: Timed = spring(Set::Tuck, 0.42, 0.22);
/// The pages bar fading while the user draws, slowly enough not to draw the eye, and coming back.
pub const DIM: Timed = tween(Set::Sidebar, 1.4, Easing::cubic(0.45, 0.0, 0.35, 1.0));
pub const CLEAR: Timed = tween(Set::Sidebar, 0.35, Easing::cubic(0.2, 0.0, 0.2, 1.0));
/// A category of them unfolding.
pub const SPREAD: Timed = spring(Set::Tabs, 0.36, 0.0);
/// The bars making way for any settings, and coming back.
pub const CHROME: Timed = spring(Set::MakeWay, 0.34, 0.08);
/// Rune's own way in and out, for what fades with nothing special about it.
pub const SETTLE: Timed = spring(Set::Bars, 0.3, 0.0);
pub const SETTLED: Timed = spring(Set::Bars, 0.24, 0.0);

/// The settings window sets off at once and lands softly.
const SOFT: Easing = Easing::cubic(0.2, 0.8, 0.2, 1.0);
/// The highlight going to the setting at hand.
pub const LIGHT: Timed = tween(Set::Feedback, 0.26, SOFT);
/// A switch going over.
pub const FLIP: Timed = tween(Set::Feedback, 0.2, SOFT);
/// A chevron turning, and what follows a setting to its place.
pub const FOLLOW: Timed = tween(Set::Feedback, 0.3, SOFT);
/// The categories of an area unfolding, the marker going to one, and one of them folding.
pub const BRANCH: Timed = tween(Set::Tabs, 0.4, SOFT);
pub const MARK: Timed = tween(Set::Tabs, 0.42, SOFT);
pub const CREASE: Timed = tween(Set::Tabs, 0.38, SOFT);
/// A title and what is said of a setting coming in, and categories rising into place.
pub const SAY: Timed = tween(Set::Tabs, 0.42, SOFT);
pub const COME: Timed = tween(Set::Tabs, 0.5, SOFT);
/// The choices of a setting coming down.
pub const FALL: Timed = tween(Set::Menus, 0.2, SOFT);
