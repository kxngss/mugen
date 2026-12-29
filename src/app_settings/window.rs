//! The app's settings over the board. Each area is a page with its own paper and ink: on the left
//! where you are, and beside that the settings there, each with what it does. A clip under one shows
//! how something moves. Everything in it works at once and is kept.

use super::area_face::Face;
use super::arrange_layout::{self, Held};
use super::categories;
use super::color;
use super::nav;
use super::pointer_gallery::{self, Gallery};
use super::preview::{Clip, Mode, Now, Stage};
use super::rows;
use super::setting_list::{Cat, SIZES, Told, WORN};
use super::{COUNT, Kind, NOW, Set, Tab};
use crate::app::features::owners::Owned;
use crate::app::features::places::Place;
use crate::app::features::{self, Feature, Part};
use crate::app::titlebar::BAND;
use crate::audio::app_sounds::When;
use crate::audio::speech::Which;
use crate::app::features::on_and_off::Switches;
use crate::canvas::Canvas;
use crate::commands::key_bindings::{self, Chord, Command};
use crate::interface::color_wheel::Hsv;
use crate::interface::dialog_controls::{icon, raised};
use crate::interface::dialog_frame::Window;
use crate::interface::dialog_parts::{SMALL, TITLE};
use crate::interface::languages::LANGUAGES;
use crate::interface::motion::{self, FALL, HOVER, Paced};
use crate::interface::panel_controls::{CHECK, pressable};
use crate::interface::theme::area::Area;
use crate::together::country;
use crate::toolbar::dock::{Item, change};
use crate::tools::Tool;
use rune::{
    Align, Color, Easing, El, Key, KeyEvent, ScrollPos, ScrollSource, ScrollSpec, Side, TextEdit,
    TextStyle, Transition, Tx, col, el, row, text,
};
use std::time::Duration;

pub(super) const SEARCH: &str = "app-search";
const DIALOG: &str = "app-settings";
pub(super) const BODY: &str = "app-body";
/// What the settings scroll in, whose top their places are measured from.
pub(super) const FLOW: &str = "app-flow";

/// The bar at the top of a large window.
const HEAD: f32 = 84.0;
/// Seconds the pointer rests on a setting, and on a shortcut, before that is the one at hand.
const REST: f64 = 0.16;
const REST_KEY: f64 = 0.12;
/// How long the colours take to change, and a category of switches to go over.
const TINT: f32 = 0.6;
const WAVE: f32 = 0.7;

/// A shortcut waiting for its new keys.
pub(super) struct Recording {
    pub command: Command,
    /// Which of its chords they replace, or none for one more.
    pub index: Option<usize>,
    /// What was pressed, if it cannot be taken as it is.
    pub refused: Option<Chord>,
}

/// How everything that can be set was set when the window last looked.
#[derive(PartialEq)]
struct Seen {
    features: features::on_and_off::Switches,
    values: [f64; COUNT],
    bar: (Vec<(Item, bool)>, usize, bool),
    keys: Vec<Vec<Chord>>,
    sounds: [bool; 2],
    moved: bool,
}

impl Seen {
    fn now(c: &Canvas) -> Self {
        Self {
            features: features::on_and_off::now(),
            values: NOW.get(),
            bar: (c.dock.items.clone(), c.dock.size, c.dock.labels),
            keys: key_bindings::ALL.iter().map(|one| key_bindings::chords(*one)).collect(),
            sounds: When::ALL.map(crate::audio::app_sounds::is_own),
            moved: c.layers.moved(),
        }
    }

    /// What differs, if it is one thing.
    fn only(&self, now: &Self) -> Option<Told> {
        let sets = super::ENTRIES.iter().map(|e| e.set as usize);
        let sets = sets.filter(|i| self.values[*i] != now.values[*i]);
        let sets = sets.map(|i| Told::Set(super::ENTRIES[i].set));
        let keys = key_bindings::ALL.iter().zip(self.keys.iter().zip(&now.keys));
        let keys = keys.filter(|(_, (had, has))| had != has);
        let keys = keys.map(|(command, _)| Told::Key(*command));
        let bar = [
            (self.bar.0 != now.bar.0, Told::BarItems),
            (self.bar.1 != now.bar.1, Told::BarSize),
            (self.bar.2 != now.bar.2, Told::BarLabels),
            (self.moved != now.moved, Told::Set(Set::LayersAt)),
        ];
        let bar = bar
            .into_iter()
            .filter_map(|(new, told)| new.then_some(told));
        let sounds = When::ALL
            .into_iter()
            .filter(|w| self.sounds[*w as usize] != now.sounds[*w as usize]);
        let sounds = sounds.map(Told::Sound);
        let mut all: Vec<Told> = sets.chain(keys).chain(bar).chain(sounds).collect();
        all.dedup();
        (all.len() == 1).then(|| all[0])
    }
}

/// The open window.
pub struct Dialog {
    pub(super) tab: Tab,
    /// The feature whose page is open, in place of the list of them.
    feature: Option<Feature>,
    /// What is looked for among the features, or among the parts of the open one.
    pub(super) sift: TextEdit,
    /// The switches before the last turning on or off of all, and as that left them.
    pub(super) undo: Option<[Switches; 2]>,
    /// The long lists on it that show all.
    pub(super) unfolded: Vec<(Part, Place)>,
    pub(super) search: TextEdit,
    /// Whether the search has the keyboard, for which a slim window makes room.
    pub(super) searching: bool,
    /// Whether it lists what is changed.
    pub(super) changes: bool,
    /// The setting whose choices are open. The toolbar's size is one that is none of the table's.
    pub(super) menu: Option<Told>,
    /// Asking whether to reset everything.
    pub(super) asking: bool,
    pub(super) recording: Option<Recording>,
    /// A slider in the hand, and its value when a drag of it began.
    held: Option<(Set, f64)>,
    pub(super) gallery: Gallery,
    /// The colour being picked, and its code as it is typed.
    pub(super) hsv: Hsv,
    pub(super) hex: TextEdit,
    /// The bar in the hand, on the board.
    pub(super) held_piece: Option<Held>,
    pub(super) stage: Stage,
    /// What the open clip shows. It is under the setting, or on the card of the part.
    clip: Option<Clip>,
    /// The category at hand, and the setting.
    pub(super) cat: Option<Cat>,
    pub(super) told: Option<Told>,
    /// Whether scrolling leaves those alone, until the user scrolls.
    hold: bool,
    /// What the pointer came over that is not at hand yet, and when it has rested there long enough.
    pointed: Option<(Told, f64)>,
    /// Whether the light jumps to its line, as the pointer or scrolling moves it, or glides there.
    pub(super) jumps: bool,
    /// Which switches go over one after another, and since when.
    wave: Option<(Cat, f64)>,
    clock: f64,
    /// What the window last was, how its colours were before that, and since when it is.
    face: Face,
    paged: Option<Feature>,
    query: String,
    tint: [Color; 2],
    /// The colours it had last, and since when they change.
    shown: [Color; 2],
    dyed: f64,
    /// The version was copied.
    pub copied: bool,
    came: f64,
    seen: Option<Seen>,
    /// Until when something moves by the clock.
    busy: f64,
}

impl Dialog {
    fn new(c: &Canvas) -> Self {
        // It may be gone with a feature.
        let tab = Tab::shown().find(|tab| *tab == c.app_shell.tab);
        let tab = tab.unwrap_or_default();
        let face = Face::Area(tab);
        Self {
            tab,
            feature: None,
            sift: TextEdit::default(),
            undo: None,
            unfolded: Vec::new(),
            search: TextEdit::default(),
            searching: false,
            changes: false,
            menu: None,
            asking: false,
            recording: None,
            held: None,
            gallery: Gallery::of(pointer_gallery::role(c.tool())),
            hsv: Hsv::default(),
            hex: TextEdit::default(),
            held_piece: None,
            stage: Stage::new(),
            clip: None,
            cat: None,
            told: None,
            hold: false,
            pointed: None,
            jumps: false,
            wave: None,
            clock: 0.0,
            face,
            paged: None,
            query: String::new(),
            tint: face.colors(),
            shown: face.colors(),
            dyed: f64::MIN,
            copied: false,
            // Until the first look at the clock.
            came: f64::MIN,
            seen: None,
            busy: 0.0,
        }
    }

    pub(super) fn query(&self) -> &str {
        self.search.text.trim()
    }

    /// The same among the features alone.
    pub(super) fn sifted(&self) -> &str {
        self.sift.text.trim()
    }

    /// What it shows.
    pub(super) fn face(&self) -> Face {
        if self.changes {
            Face::Changed
        } else if self.query().is_empty() {
            Face::Area(self.tab)
        } else {
            Face::Found
        }
    }

    /// The feature whose page shows.
    pub(super) fn page(&self) -> Option<Feature> {
        self.feature.filter(|_| self.face() == Face::Area(Tab::Features))
    }

    /// The clip that plays. There is nothing to see of a setting that does nothing now.
    pub(super) fn clip(&self) -> Option<Clip> {
        self.clip.filter(|clip| match clip {
            Clip::Set(set) => super::works(*set),
            Clip::Part(_) => true,
        })
    }

    /// The line that is lit. It does not wait for the pointer to rest.
    pub(super) fn lit(&self) -> Option<Told> {
        self.pointed.map(|(told, _)| told).or(self.told)
    }

    pub(crate) fn holds(&self, set: Set) -> bool {
        self.held.is_some_and(|(held, _)| held == set)
    }

    pub(crate) fn hold(&mut self, set: Set, had: f64) {
        self.held = Some((set, had));
    }

    pub(crate) fn let_go(&mut self) -> Option<f64> {
        self.held.take().map(|(_, had)| had)
    }

    /// Seconds since `then` at the pace the user picked, or a long time where `set` does not move.
    pub(super) fn past(&self, c: &Canvas, then: f64, set: Set) -> f32 {
        if c.plays(set) {
            ((self.clock - then) * motion::rate()).clamp(0.0, 1e3) as f32
        } else {
            1e3
        }
    }

    /// Paper and ink, on their way from what was shown before.
    fn colors(&self, c: &Canvas) -> [Color; 2] {
        const EASE: Easing = Easing::cubic(0.25, 0.1, 0.25, 1.0);
        let share = EASE.eval((self.past(c, self.dyed, Set::Tabs) / TINT).min(1.0));
        let to = self.face.colors();
        [0, 1].map(|i| self.tint[i].mix(to[i], share))
    }

    /// Seconds the `i`th switch of `cat` waits for those before it.
    pub(super) fn waits(&self, cat: Cat, i: usize) -> f32 {
        match self.wave {
            Some((one, _)) if one == cat => motion::delay(Set::Feedback, 0.042 * i as f32),
            _ => 0.0,
        }
    }

    pub(super) fn wave(&mut self, cat: Cat) {
        self.wave = Some((cat, self.clock));
    }

    /// Something moves by the clock for so many seconds.
    fn stir(&mut self, long: f32) {
        self.busy = self.busy.max(self.clock + f64::from(long) / motion::rate());
    }

    /// Takes `told` as the setting at hand.
    fn tell(&mut self, told: Told) {
        if let Told::Set(set) = told
            && matches!(set.entry().kind, Kind::Pointer(_))
            && self.gallery.role() != set
        {
            self.gallery = Gallery::of(set);
        }
        self.told = Some(told);
        self.pointed = None;
        // It says something else now, so it has to be drawn.
        self.stir(0.0);
        // The board over the settings points out what they are about. A clip goes on by itself.
        if self.clip.is_some() {
            return;
        }
        match told {
            Told::Set(set) => self.stage.play(Clip::Set(set)),
            Told::BarSize | Told::BarLabels | Told::BarItems => {
                self.stage.play(Clip::Set(Set::ToolbarAt));
            }
            _ => self.stage.stop(),
        }
    }

    pub(super) fn shut_clip(&mut self) {
        self.clip = None;
        self.stage.stop();
    }

    /// Opens the clip of a part by itself, where things may move at all.
    fn roll(&mut self, c: &Canvas, part: Part) {
        if motion::any() && !c.reduced_motion() {
            let clip = Clip::Part(part);
            self.clip = Some(clip);
            self.stage.play(clip);
        }
    }

    /// Goes to a category, and takes the first in it that works as the one at hand.
    fn at(&mut self, c: &Canvas, cat: Cat) {
        if self.cat == Some(cat) {
            return;
        }
        self.cat = Some(cat);
        if cat == WORN && matches!(self.face(), Face::Area(_)) {
            self.tell(Told::Set(self.gallery.role()));
            return;
        }
        let all = rows::listed(c, self);
        let lines = || {
            all.iter()
                .filter(|(one, _)| *one == cat)
                .flat_map(|(_, all)| all)
        };
        let first = lines().find(|told| told.works()).or_else(|| lines().next());
        if let Some(told) = first {
            // The light stays under the pointer while the list scrolls.
            let pointed = self.pointed.filter(|(one, _)| one != told);
            self.tell(*told);
            self.pointed = pointed;
        }
    }

    /// Forgets where the user was, for what is shown now.
    fn anew(&mut self, c: &Canvas) {
        (self.hold, self.cat, self.told, self.pointed) = (false, None, None, None);
        self.jumps = false;
        self.unfolded.clear();
        self.sift = TextEdit::default();
        self.menu = None;
        self.recording = None;
        self.asking = false;
        self.shut_clip();
        if let Some(feature) = self.page() {
            let told = Told::Feature(feature);
            self.cat = Some(told.cat());
            self.tell(told);
            if let Some(part) = feature.parts().first() {
                self.roll(c, *part);
            }
            return;
        }
        let first = rows::listed(c, self).first().map(|(cat, _)| *cat);
        if let Some(cat) = first {
            self.at(c, cat);
        }
    }
}

pub fn open(c: &mut Canvas, tx: &mut Tx) {
    if c.settings.is_some() {
        crate::pages::page_settings::close(c, tx);
    }
    c.overview = false;
    c.put_down();
    c.app_shell.leaving = None;
    c.app_settings = Some(Dialog::new(c));
    tx.focus_when_shown(SEARCH, false);
}

/// Opens on a tab, at one of its settings if there is one.
pub fn open_at(c: &mut Canvas, tab: Tab, set: Option<Set>, tx: &mut Tx) {
    open(c, tx);
    tell(c, |d| {
        (d.tab, d.face) = (tab, Face::Area(tab));
        d.tint = d.face.colors();
    });
    if let Some(set) = set {
        find(c, Told::Set(set), tx);
        tx.focus_when_shown(set.entry().key, true);
    }
}

/// Opens where a model can be downloaded.
pub fn open_model(c: &mut Canvas, which: Which, tx: &mut Tx) {
    if c.app_settings.is_none() {
        open_at(c, Tab::Audio, None, tx);
    }
    find(c, Told::Model(which), tx);
    tx.focus_when_shown(which.key(), true);
}

/// Opens the page of a feature.
pub(super) fn visit(c: &mut Canvas, feature: Feature, tx: &mut Tx) {
    go(c, Tab::Features);
    tell(c, |d| d.feature = Some(feature));
    if settle_now(c) {
        tx.scroll_to_instant(BODY, 0.0, 0.0);
    }
    tx.focus_when_shown("app-feature-back", tx.focus_visible());
}

/// Goes to one line, wherever it is. One that belongs to something that is off is found where that
/// is turned on.
pub(super) fn find(c: &mut Canvas, told: Told, tx: &mut Tx) {
    let off = told.home().into_iter().find(|any| !open_any(any));
    let part = off.and_then(|any| any.first());
    reveal(c, part.map_or(told, |part| Told::Part(*part)), tx);
}

fn open_any(any: &[Part]) -> bool {
    any.is_empty() || any.iter().any(|part| part.is_on())
}

pub(super) fn reveal(c: &mut Canvas, told: Told, tx: &mut Tx) {
    let cat = told.cat();
    if c.app_settings.as_ref().map(Dialog::face) != Some(Face::Area(cat.0)) {
        go(c, cat.0);
    }
    tell(c, |d| {
        d.feature = match told {
            Told::Part(part) => Some(part.feature()),
            _ => None,
        };
    });
    categories::unfold(c, cat);
    settle_now(c);
    tell(c, |d| {
        (d.hold, d.cat, d.jumps) = (true, Some(cat), false);
        d.tell(told);
    });
    if let Told::Part(part) = told {
        with(c, |c, d| d.roll(c, part));
    }
    if cat != WORN {
        tx.scroll_center(format!("row-{}", told.key()));
    }
}

/// Opens an area.
pub(super) fn go(c: &mut Canvas, tab: Tab) {
    tell(c, |d| {
        d.tab = tab;
        d.feature = None;
        d.search = TextEdit::default();
        d.changes = false;
    });
}

/// Goes to a category of the area.
pub(super) fn jump(c: &mut Canvas, cat: Cat, tx: &mut Tx) {
    /// Its head stays below where the list fades out.
    const CLEAR: f32 = 12.0;
    let page = c.app_settings.as_ref().and_then(Dialog::page);
    if page.is_some() || c.app_settings.as_ref().map(Dialog::face) != Some(Face::Area(cat.0)) {
        go(c, cat.0);
    }
    categories::unfold(c, cat);
    settle_now(c);
    with(c, |c, d| {
        d.jumps = false;
        d.at(c, cat);
        d.hold = true;
    });
    let glides = c.plays(Set::Tabs);
    // Where it is in what scrolls is only known once it is laid out.
    tx.read_layout(FLOW, move |_: &mut Canvas, flow, tx| {
        tx.read_layout(rows::section_key(cat), move |_: &mut Canvas, at, tx| {
            if let (Some([_, top, ..]), Some([_, y, ..])) = (flow, at) {
                if glides {
                    tx.scroll_to(BODY, 0.0, y - top - CLEAR);
                } else {
                    tx.scroll_to_instant(BODY, 0.0, y - top - CLEAR);
                }
            }
        });
    });
}

pub fn close(c: &mut Canvas, tx: &mut Tx) {
    c.dock.lift = None;
    let dialog = c.app_settings.take();
    if let Some(dialog) = &dialog {
        c.app_shell.tab = dialog.tab;
    }
    c.app_shell.leaving = dialog.map(|mut dialog| {
        dialog.stage.stop();
        Dialog {
            menu: None,
            recording: None,
            held_piece: None,
            searching: false,
            ..dialog
        }
    });
    crate::file::prompts::back_to_button(tx);
}

pub(crate) fn tell(c: &mut Canvas, change: impl FnOnce(&mut Dialog)) {
    if let Some(dialog) = &mut c.app_settings {
        change(dialog);
    }
}

/// The same for a change that has to look at the rest.
fn with(c: &mut Canvas, change: impl FnOnce(&Canvas, &mut Dialog)) {
    if let Some(mut dialog) = c.app_settings.take() {
        change(c, &mut dialog);
        c.app_settings = Some(dialog);
    }
}

/// The setting at hand is this one, at once.
pub(super) fn point(c: &mut Canvas, told: Told) {
    tell(c, |d| {
        d.hold = true;
        d.cat = Some(told.cat());
        if d.told != Some(told) {
            d.jumps = false;
            d.tell(told);
        }
    });
}

/// Opens the clip of a setting or a part under it, or closes it.
pub(super) fn toggle_clip(c: &mut Canvas, clip: Clip, tx: &mut Tx) {
    let told = match clip {
        Clip::Set(set) => Told::Set(set),
        Clip::Part(part) => Told::Part(part),
    };
    point(c, told);
    tell(c, |d| {
        if d.clip == Some(clip) {
            d.shut_clip();
        } else {
            d.clip = Some(clip);
            d.stage.play(clip);
            // It is still growing. Rune follows it until it is all there.
            let key = told.key();
            tx.scroll_into_view(match clip {
                Clip::Set(_) => format!("row-{key}"),
                Clip::Part(_) => format!("seen-{key}"),
            });
        }
    });
}

/// The pointer came over a line, or left it. What it rests on is the setting at hand.
pub(super) fn hover(c: &mut Canvas, told: Told, over: bool, tx: &mut Tx) {
    tell(c, |d| {
        d.jumps = true;
        if !over {
            d.pointed = d.pointed.filter(|(one, _)| *one != told);
        } else if d.told == Some(told) {
            d.pointed = None;
        } else if d.held.is_none() {
            let rest = if matches!(told, Told::Key(_) | Told::Leave) {
                REST_KEY
            } else {
                REST
            };
            d.pointed = Some((told, d.clock + rest));
            tx.wake_after(Duration::from_secs_f64(rest));
        }
    });
}

/// The settings scrolled. The category at the top is the one at hand.
pub(super) fn scrolled(c: &mut Canvas, pos: ScrollPos, cats: &[Cat], top: f32, tx: &mut Tx) {
    /// How far below the top a category begins to count.
    const NEAR: f32 = 90.0;
    if pos.source == ScrollSource::Direct {
        tell(c, |d| (d.hold, d.jumps) = (false, true));
    }
    if c.app_settings.as_ref().is_none_or(|d| d.hold) {
        return;
    }
    let Some((&last, before)) = cats.split_last() else {
        return;
    };
    if pos.offset[1] > 0.0 && pos.offset[1] >= pos.max[1] - 2.0 {
        with(c, |c, d| d.at(c, last));
        return;
    }
    // From the last to the first: the lowest that is near enough has it.
    look(before.to_vec(), last, top + NEAR, tx);

    fn look(mut before: Vec<Cat>, cat: Cat, line: f32, tx: &mut Tx) {
        tx.read_layout(rows::section_key(cat), move |c: &mut Canvas, at, tx| {
            let near = at.is_some_and(|[_, y, ..]| y < line);
            match before.pop() {
                Some(next) if !near => look(before, next, line, tx),
                _ => with(c, |c, d| {
                    if !d.hold {
                        d.at(c, cat);
                    }
                }),
            }
        });
    }
}

/// The same between two frames, once the window has been drawn.
fn settle_now(c: &mut Canvas) -> bool {
    c.app_settings.as_ref().is_some_and(|d| d.came != f64::MIN) && settle(c)
}

/// Takes in that something else is shown, and lets the colours change over.
fn settle(c: &mut Canvas) -> bool {
    let mut new = false;
    with(c, |c, d| {
        let (face, query) = (d.face(), d.query().to_owned());
        let first = d.came == f64::MIN;
        if !first && face == d.face && query == d.query && d.feature == d.paged {
            return;
        }
        new = !first;
        d.query = query;
        d.paged = d.feature;
        if first || face != d.face {
            d.tint = d.colors(c);
            // The window has to be there first.
            let wait = if first { 0.24 } else { 0.0 };
            (d.face, d.came) = (face, d.clock + wait / motion::rate());
            d.dyed = d.came;
            d.stir(TINT + wait as f32);
        }
        if first && d.told.is_some() {
            return;
        }
        d.anew(c);
    });
    new
}

/// Brings the window to this moment. Whether it looks different then.
pub fn step(c: &mut Canvas, clock: f64, tx: &mut Tx) -> bool {
    let window = c.viewport();
    tell(c, |d| {
        d.clock = clock;
        // Typing puts an end to looking at what is changed.
        d.changes &= d.query() == d.query || d.query().is_empty();
    });
    if settle(c) {
        tx.scroll_to_instant(BODY, 0.0, 0.0);
    }
    let now = Seen::now(c);
    let mut moves = false;
    with(c, |c, d| {
        if let Some((told, _)) = d.pointed.filter(|(_, due)| clock >= *due) {
            (d.hold, d.cat) = (true, Some(told.cat()));
            d.tell(told);
        }
        let own = Set::ColorfulPanels as usize;
        if d.seen
            .as_ref()
            .is_some_and(|seen| seen.values[own] != now.values[own])
        {
            (d.tint, d.dyed) = (d.shown, clock);
            d.stir(TINT);
        }
        let news = d.seen.as_ref().filter(|seen| **seen != now);
        if let Some(only) = news.map(|seen| seen.only(&now)) {
            if let Some(told) = only.or(d.told) {
                // While a slider is held the board goes along with it.
                if d.held.is_some() && d.told == Some(told) {
                    d.pointed = None;
                } else {
                    d.cat = Some(told.cat());
                    d.tell(told);
                    // The clip shows it from the beginning.
                    if let Some(clip) = d.clip {
                        d.stage.play(clip);
                    }
                }
            }
        }
        d.seen = Some(now);
        if let Some((_, since)) = d.wave
            && d.past(c, since, Set::Feedback) > WAVE
        {
            d.wave = None;
        }
        d.shown = d.colors(c);
        let paper = Area::new(d.shown).theme.canvas;
        let had = d.stage.drawn;
        // The board in the preview shows no preview of its own. Stepping one inside the other
        // would also take more stack than the main thread has.
        let wait = if c.guest.is_none() {
            d.stage.step(&Now {
                c,
                room: rows::stage_room(d, &Sizes::of(window)),
                mode: Mode::of(d),
                paper,
                held: d.held_piece.as_ref(),
                clock,
            })
        } else {
            None
        };
        moves = d.stage.drawn != had || wait == Some(0.0) || clock <= d.busy;
        if let Some(wait) = wait {
            tx.wake_after(Duration::from_secs_f64(wait));
        }
        if let Some((_, due)) = d.pointed {
            tx.wake_after(Duration::from_secs_f64((due - clock).max(0.0)));
        }
    });
    if moves {
        tx.wake_after(Duration::ZERO);
    }
    moves
}

/// Every key goes through here while the window is open, so none reaches the board.
pub fn press(c: &mut Canvas, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let chord = Chord::of(ev, tx.physical_key());
    let Some(dialog) = &mut c.app_settings else {
        return false;
    };
    if let Some(recording) = &dialog.recording {
        // While it asks, these work its buttons.
        let asks = recording.refused.is_some()
            && tx.focused().is_some_and(|key| key.starts_with("app-keys-"));
        let works = matches!(ev.key, Key::Tab | Key::Enter) || ev.key == Key::Text(" ".into());
        if asks && works {
            return false;
        }
        // A key still held from starting it is not an answer.
        if !tx.key_repeat() {
            record(c, chord, ev, tx);
        }
        return true;
    }
    // A number being typed hears it first.
    if c.dock.typing.is_some() {
        return false;
    }
    if ev.key == Key::Escape {
        if arrange_layout::cancel(dialog) {
            // Only what was in the hand goes back.
        } else if let Some(told) = dialog.menu.take() {
            tx.focus(told.key(), tx.focus_visible());
        } else if dialog.asking {
            dialog.asking = false;
            tx.focus_when_shown("app-reset-all", tx.focus_visible());
        } else if dialog.changes || !dialog.search.text.is_empty() {
            dialog.changes = false;
            dialog.search = TextEdit::default();
            dialog.search.focused = tx.focused() == Some(SEARCH);
        } else if !dialog.sift.text.is_empty() {
            dialog.sift = TextEdit::default();
            dialog.sift.focused = tx.focused() == Some(super::features_page::SIFT);
        } else if let Some(feature) = dialog.page() {
            super::features_page::leave(c, feature, tx);
        } else {
            close(c, tx);
        }
        return true;
    }
    let hit = chord.and_then(key_bindings::find);
    if (ev.mods.cmd || ev.mods.alt) && hit == Some(Command::Settings) {
        close(c, tx);
        return true;
    }
    // Among the shortcuts, pressing keys finds what they do.
    let finds = dialog.face() == Face::Area(Tab::Shortcuts)
        && dialog.menu.is_none()
        && tx.focused() != Some(SEARCH);
    // These work the window itself.
    let own = matches!(ev.key, Key::Enter | Key::Tab | Key::PageUp | Key::PageDown)
        || matches!(ev.key, Key::Up | Key::Down)
        || ev.key == Key::Text(" ".into());
    if let Some(command) = hit.filter(|command| finds && !own && *command != Command::Settings) {
        find(c, Told::Key(command), tx);
        return true;
    }
    false
}

/// Takes the keys pressed for a shortcut, unless they are another's: then it asks first.
fn record(c: &mut Canvas, chord: Option<Chord>, ev: &KeyEvent, tx: &mut Tx) {
    let Some(recording) = c.app_settings.as_mut().and_then(|d| d.recording.as_mut()) else {
        return;
    };
    if ev.key == Key::Escape {
        let command = recording.command;
        stop(c, command, tx);
        return;
    }
    let Some(chord) = chord else { return };
    let (command, index) = (recording.command, recording.index);
    if chord.reserved() || key_bindings::clash(command, chord).is_some() {
        recording.refused = Some(chord);
        let answer = if chord.reserved() {
            "app-keys-cancel"
        } else {
            "app-keys-take"
        };
        tx.focus_when_shown(answer, tx.focus_visible());
        return;
    }
    assign(c, command, index, chord, tx);
}

/// Done with the keys of `command`. Focus stays with it.
pub(super) fn stop(c: &mut Canvas, command: Command, tx: &mut Tx) {
    tell(c, |d| d.recording = None);
    tx.focus(format!("{}-add", command.key()), tx.focus_visible());
}

pub(super) fn assign(
    c: &mut Canvas,
    command: Command,
    index: Option<usize>,
    chord: Chord,
    tx: &mut Tx,
) {
    key_bindings::give(c, command, index, chord);
    stop(c, command, tx);
}

/// Where everything in the window goes.
pub(super) struct Sizes {
    pub at: [f32; 2],
    pub width: f32,
    pub height: f32,
    pub nav: f32,
    pub main: f32,
    /// Too narrow for the names of the areas.
    pub slim: bool,
    /// Too small for a large title.
    pub low: bool,
    /// Too narrow for a control beside its name.
    pub stacked: bool,
}

impl Sizes {
    pub fn of((w, h): (f32, f32)) -> Self {
        let slim = w <= 640.0;
        let margin = if slim { [8.0, 12.0] } else { [20.0, 28.0] };
        // The window's own buttons stay free.
        let top = BAND + 4.0;
        let width = (w - 2.0 * margin[0]).clamp(0.0, 960.0);
        let height = (h - top - margin[1]).clamp(0.0, 780.0);
        let nav = match w {
            _ if slim => 58.0,
            _ if w <= 1040.0 => 200.0,
            _ => 216.0,
        };
        Self {
            at: [
                ((w - width) / 2.0).round(),
                ((h - height) / 2.0).max(top).round(),
            ],
            width,
            height,
            nav,
            main: (width - nav).max(0.0),
            slim,
            low: slim || h <= 640.0,
            stacked: w <= 540.0,
        }
    }

    pub fn head(&self) -> f32 {
        if self.low { TITLE } else { HEAD }
    }
}

pub fn view(c: &Canvas, (w, h): (f32, f32)) -> Option<El> {
    let leaving = c.app_shell.leaving.as_ref();
    let dialog = c.app_settings.as_ref().or(leaving)?;
    let sizes = Sizes::of((w, h));
    let area = &Area::new(dialog.colors(c));
    let (width, height) = (sizes.width, sizes.height);
    let content = row()
        .child(nav::view(c, dialog, area, &sizes))
        .child(rows::view(c, dialog, area, &sizes))
        // In a slim window the search opens over what is beside it.
        .children(sizes.slim.then(|| nav::search(dialog, area, &sizes)));
    let window = Window {
        key: DIALOG,
        name: tr!("settings.title"),
        way: &c.app_shell.way,
        open: c.app_settings.is_some(),
        rect: [sizes.at[0], sizes.at[1], width, height],
        content,
    };
    Some(window.view(c, (w, h), area))
}

/// The flag beside the `i`th language. Its line keeps white ones apart from light paper.
pub(super) fn flag(i: usize, a: &Area) -> El {
    const WIDE: f32 = 20.0;
    let place = el().w(WIDE).a11y_hidden();
    match country::flag(LANGUAGES[i].3) {
        Some((pixels, wide)) => place
            .h((WIDE / wide).round())
            .radius(2.0)
            .pixels(&pixels)
            .border(1.0, a.line()),
        None => place,
    }
}

/// The open choices of a setting, drawn at the window's root so scrolling leaves them whole.
pub fn popup(c: &Canvas) -> Option<El> {
    // The most lines that show at once.
    let many = ((c.viewport().1 - 100.0) / 34.0).floor().clamp(2.0, 11.0) as usize;
    let dialog = c.app_settings.as_ref()?;
    let told = dialog.menu?;
    let a = &Area::new(dialog.colors(c));
    let (names, on): (&[&str], usize) = match told {
        Told::Set(set) => match set.entry().kind {
            Kind::Color => {
                let wide = c.viewport().0 >= 500.0;
                return Some(hung(told, a).child(color::picker(dialog, set, wide, a)));
            }
            Kind::Choice(names) => (names, super::pick(set)),
            _ => return None,
        },
        Told::BarSize => (&SIZES, c.dock.size),
        _ => return None,
    };
    let of = if told == Told::BarSize {
        "bar-size"
    } else {
        "app-choice"
    };
    // The tools of features that are off are not there to start with.
    let offered = |i: &usize| {
        let tool = (told == Told::Set(Set::FirstTool)).then(|| Tool::ALL[*i]);
        tool.is_none_or(|tool| tool.allowed())
    };
    let speaks = told == Told::Set(Set::Language);
    let names = names
        .iter()
        .map(|&name| {
            if speaks {
                name
            } else {
                crate::interface::i18n::label(name)
            }
        })
        .collect::<Vec<_>>();
    // Beside the words: the edges, the mark, and a flag.
    let beside = if speaks { 90.0 } else { 60.0 };
    let width = names
        .iter()
        .map(|name| crate::interface::i18n::width(name, 13.5) + beside)
        .fold(190.0, f32::max)
        .min((c.viewport().0 - 20.0).max(0.0));
    let rows = names.iter().enumerate().filter(|(i, _)| offered(i));
    let rows = rows.map(|(i, &name)| {
        let mark = el().size(15.0, 15.0);
        pressable(format!("{of}-{i}"), name, a, move |c, tx| {
            match told {
                Told::Set(set) => super::put(c, set, i as f64),
                _ => change(c, |dock| dock.size = i),
            }
            tell(c, |d| d.menu = None);
            tx.focus(told.key(), tx.focus_visible());
        })
        .role("option")
        .checked(i == on)
        .h(34.0)
        .px(11.0)
        .gap(10.0)
        .radius(SMALL)
        .children(speaks.then(|| flag(i, a)))
        .child(
            text(name)
                .lang(if speaks {
                    LANGUAGES[i].0
                } else {
                    crate::interface::i18n::language()
                })
                .font(TextStyle::new(13.5, 500.0))
                .color(if i == on { a.ink } else { a.icon })
                .grow(1.0),
        )
        .child(if i == on {
            mark.child(icon(CHECK, 15.0, a.accent))
        } else {
            mark
        })
    });
    let list = col().w(width).padding(4.0).children(rows);
    Some(
        hung(told, a)
            .role("listbox")
            .focus_group()
            .w(width)
            .child(if (0..names.len()).filter(offered).count() > many {
                list.h(many as f32 * 34.0).scroll(ScrollSpec {
                    stick_bottom: false,
                })
            } else {
                list
            }),
    )
}

/// What opens under the control of `told`, over the window.
fn hung(told: Told, a: &Area) -> El {
    raised(a)
        .key("app-choices")
        .label(told.name())
        .modal(true, |c: &mut Canvas| {
            color::take(c);
            tell(c, |d| d.menu = None);
        })
        .focus_return(told.key())
        .transition(
            Transition::offset(0.0, -8.0)
                .combined(Transition::opacity())
                .paced(HOVER.of(Set::Menus), HOVER),
        )
        .transition_motion(FALL, HOVER.of(Set::Menus))
        .anchored_fit(told.key(), Side::Bottom, Align::End, 4.0)
}
