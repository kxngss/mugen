//! What a setting does, on a small board of its own: in a clip under the setting, or over those that
//! say where the bars are, to put them there by hand. The board is the app
//! once more: a second canvas in a runtime of its own, with its own pages, camera and undo, that keeps
//! nothing and that the open board knows nothing of. It goes by the same settings, so whatever is
//! set shows there as it will be, and a demo works it with a pointer like a user does. What a part of
//! Mugen adds shows there too, as if that part were on.

pub mod compositor;
mod demo_scripts;
mod sample_board;

use super::area_face::Face;
use super::arrange_layout::{self, Held, Piece};
use super::window::Dialog;
use super::{COUNT, NOW, Set, Tab, get, show};
use crate::app::features::on_and_off;
use crate::app::window_effects::{self, Intro, Step};
use crate::app::{window_close, window_maximize};
use crate::canvas::{self, Canvas};
use crate::file::Board;
use crate::interface::pointers::{self, Look};
use crate::interface::theme::area::Area;
use crate::interface::theme::starter;
use crate::interface::motion;
use crate::object;
use crate::pages::layers::panel;
use crate::toolbar::dock::Item;
use crate::tools::Tool;
use demo_scripts::{Act, Script, Spot};
pub use demo_scripts::{Clip, has_clip};
use rune::{
    Color, Cursor, Easing, El, Env, KeyEvent, LineCap, MagnifyEvent, Mods, Pixels, PointerButton,
    PointerKind, PointerMetrics, Runtime, Shape, WheelEvent, el,
};

/// How wide and high the board is at least in its own points. It is drawn as large as there is room.
const LEAST: [f32; 2] = [730.0, 500.0];
/// One notch of a wheel, in points.
const NOTCH: f32 = 120.0;
/// The number of the demo's pen among pointers.
const PEN: u64 = 1;
/// Seconds a part of the board is pointed out for, where that is all there is to show.
const ONCE: f64 = 2.5;
/// The longest step it takes at once.
const STALL: f64 = 0.1;
const HAND: Easing = Easing::cubic(0.4, 0.0, 0.2, 1.0);

/// What can be done to the bars on the board.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Nothing. A clip plays.
    Plain,
    /// They are dragged to their places.
    Places,
    /// The items of the toolbar are.
    Items,
}

impl Mode {
    pub fn of(dialog: &Dialog) -> Self {
        match dialog.face() {
            Face::Area(Tab::Layout) => Self::Places,
            Face::Area(Tab::Toolbar) => Self::Items,
            _ => Self::Plain,
        }
    }
}

/// An item of the toolbar in the hand.
pub struct Sorting {
    pub item: Item,
    /// The items as they are kept.
    pub had: Vec<(Item, bool)>,
    pub at: [f32; 2],
    /// The item whose place it would take.
    pub to: Item,
    pub lifted: bool,
}

impl Sorting {
    pub fn order(&self, items: &[(Item, bool)]) -> Vec<(Item, bool)> {
        let mut items = items.to_vec();
        let place = |item: Item| items.iter().position(|(other, _)| *other == item);
        if let (Some(from), Some(to)) = (place(self.item), place(self.to)) {
            let item = items.remove(from);
            items.insert(to, item);
        }
        items
    }
}

/// The room there is for the board.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    /// Its own points, and how much smaller they are drawn.
    pub size: [f32; 2],
    pub scale: f32,
    /// Pixels to one of its points, and in all.
    dense: f32,
    pixels: [u32; 2],
}

impl Room {
    pub fn of(room: [f32; 2]) -> Self {
        let window = pointers::scale();
        let scale = (room[0] / LEAST[0]).min(room[1] / LEAST[1]).max(0.05);
        let dense = scale * window;
        // Whole pixels, so none of them is smeared over two.
        let pixels = room.map(|v| (v * window).round().max(1.0));
        Self {
            size: pixels.map(|v| v / dense),
            scale,
            dense,
            pixels: pixels.map(|v| v as u32),
        }
    }
}

/// Everything the board takes over from the window it is in. It is drawn again where that changes.
#[derive(Clone, PartialEq)]
struct Told {
    values: [f64; COUNT],
    items: Vec<(Item, bool)>,
    bar: (usize, bool, (f32, f32)),
    layers: (bool, Option<[f32; 2]>),
    window: (f32, f32),
    color: u32,
    gliding: bool,
    filled: bool,
    carried: Option<(Piece, [f32; 2])>,
    sorted: Option<(Item, [f32; 2])>,
}

/// The window's edges on their way, in shares of the board.
#[derive(Clone, Copy)]
struct Grow {
    from: f32,
    to: f32,
    since: f64,
}

/// The logo opens the window, or something takes it away.
#[derive(Clone, Copy, PartialEq)]
enum Way {
    Opens,
    Closes([f32; 2], usize),
}

struct Effect {
    way: Way,
    /// Nothing before there is a picture of the window.
    since: Option<f64>,
}

struct Demo {
    script: Script,
    since: f64,
    next: usize,
    /// Where the pointer sets off, where it goes, since when and for how long.
    lead: Option<([f32; 2], [f32; 2], f64, f64)>,
    /// What it was to go to is not on the board, as a tool the user took off the bar. It presses
    /// nothing else instead.
    lost: bool,
    /// The pages as the user left them, and the colour of the paper then.
    kept: (Board, u32),
    /// The settings it needs otherwise than they are.
    values: Vec<(Set, f64)>,
}

/// The board, and what is going on there.
pub struct Stage {
    guest: Option<Box<Runtime<Canvas>>>,
    /// Whether something was done to it since it was last drawn.
    stirred: bool,
    pub sorting: Option<Sorting>,
    /// What is being shown, and since when.
    playing: Option<(Clip, f64)>,
    demo: Option<Demo>,
    /// Whether the board is another one than was last drawn.
    renewed: bool,
    /// How hard the demo presses its pen, where it has one in place of a mouse.
    force: Option<f32>,
    clock: f64,
    room: Option<Room>,
    told: Option<Told>,
    color: u32,
    grow: Grow,
    /// Whether the window is there.
    there: bool,
    effect: Option<Effect>,
    intro: Option<Box<Runtime<Intro>>>,
    /// The demo's pointer, on the board.
    pointer: Option<[f32; 2]>,
    /// Differs between any two pictures of any board, for the window and for what is over it.
    pub(super) drawn: [u64; 2],
    /// Whether a picture of the window is wanted, and the picture.
    wanted: bool,
    picture: Option<Pixels>,
    /// What the demos did not find.
    #[cfg(test)]
    missed: Vec<Spot>,
}

/// What the board has to know to come to a moment.
pub struct Now<'a> {
    pub c: &'a Canvas,
    pub room: Option<[f32; 2]>,
    pub mode: Mode,
    /// The colour of the page where the bars are arranged on it.
    pub paper: Color,
    pub held: Option<&'a Held>,
    pub clock: f64,
}

/// Puts settings in the place of others until it goes.
struct Instead(Vec<(Set, f64)>);

impl Instead {
    fn of(values: &[(Set, f64)]) -> Self {
        let had = values.iter().map(|(set, _)| (*set, get(*set))).collect();
        for (set, value) in values {
            show(*set, *value);
        }
        Self(had)
    }
}

impl Drop for Instead {
    fn drop(&mut self) {
        for (set, had) in &self.0 {
            show(*set, *had);
        }
    }
}

/// Has the board go by what a clip shows until this goes: the part of Mugen it is about is on, and
/// some settings are as it needs them. Nothing of that is kept, and nothing outside of the board
/// hears of it.
struct Lent {
    had: [f64; COUNT],
    _part: Option<on_and_off::Lent>,
}

impl Lent {
    fn of(playing: Option<(Clip, f64)>, demo: Option<&Demo>) -> Self {
        let had = NOW.get();
        let part = match playing {
            Some((Clip::Part(part), _)) => Some(on_and_off::Lent::of(part)),
            _ => None,
        };
        for (set, value) in demo.iter().flat_map(|demo| &demo.values) {
            lend(*set, *value);
        }
        Self { had, _part: part }
    }
}

impl Drop for Lent {
    fn drop(&mut self) {
        NOW.set(self.had);
    }
}

/// Sets a value without what else happens when the user does.
fn lend(set: Set, value: f64) {
    let mut all = NOW.get();
    all[set as usize] = value;
    NOW.set(all);
}

/// A new board for the preview. On its own, as building it takes hundreds of kilobytes of stack
/// that `Stage::step` would otherwise hold while the board runs.
#[inline(never)]
fn invite(color: u32, room: Room) -> Box<Runtime<Canvas>> {
    let mut board = Canvas::guest(sample_board::board(color, room.size));
    // The board is so small that it would lie over what the clips show. Its own clip shows it.
    board.dock.minimap = false;
    let env = Env::new(true, room.dense);
    let mut guest = Runtime::new(board, canvas::window_view::view, room.size.into(), env);
    guest.poll = Some(canvas::frame_loop::poll);
    guest.hooks.on_key_capture = Some(crate::commands::shortcuts::press);
    Box::new(guest)
}

fn packed(color: Color) -> u32 {
    u32::from_str_radix(&color.hex()[1..7], 16).unwrap_or(0)
}

impl Stage {
    pub fn new() -> Self {
        Self {
            guest: None,
            stirred: false,
            sorting: None,
            playing: None,
            demo: None,
            renewed: false,
            force: None,
            clock: 0.0,
            room: None,
            told: None,
            color: 0,
            grow: Grow {
                from: 1.0,
                to: 1.0,
                since: f64::MIN,
            },
            there: true,
            effect: None,
            intro: None,
            pointer: None,
            drawn: [0; 2],
            wanted: false,
            picture: None,
            #[cfg(test)]
            missed: Vec::new(),
        }
    }

    /// Shows what a setting does or a part adds, from the beginning.
    pub fn play(&mut self, clip: Clip) {
        self.stop();
        self.playing = Some((clip, self.clock));
    }

    /// Ends what is being shown, and leaves the board as the user had it.
    pub fn stop(&mut self) {
        let playing = self.playing.take();
        if matches!(playing, Some((Clip::Part(_), _))) {
            // What that did to the board goes with it.
            (self.demo, self.guest, self.told) = (None, None, None);
            self.clear();
        } else if let Some(demo) = self.demo.take() {
            self.tidy(demo.kept);
        }
    }

    #[cfg(test)]
    pub fn plays(&self) -> Option<Clip> {
        self.playing.map(|(clip, _)| clip)
    }

    /// The canvas of the board.
    pub fn board(&self) -> Option<&Canvas> {
        self.guest.as_ref().map(|guest| &guest.state)
    }

    pub fn room(&self) -> Option<Room> {
        self.room
    }

    /// The board, to do something to it.
    fn stir(&mut self) -> Option<&mut Runtime<Canvas>> {
        self.stirred = true;
        self.guest.as_deref_mut()
    }

    /// Puts another board there, as it comes.
    fn renew(&mut self, color: u32, room: Room) {
        self.guest = Some(invite(color, room));
        (self.color, self.told, self.renewed) = (color, None, true);
    }

    /// The window fills the board, and no pointer is on it.
    fn clear(&mut self) {
        self.lead_off();
        self.grow = Grow {
            from: 1.0,
            to: 1.0,
            since: f64::MIN,
        };
        (self.there, self.effect, self.wanted) = (true, None, false);
    }

    /// Puts the pages back, and away with whatever a demo opened over them.
    fn tidy(&mut self, (pages, color): (Board, u32)) {
        self.clear();
        let now = self.color;
        let Some(guest) = self.stir() else { return };
        guest.update(|c, _| {
            c.file.menu = false;
            c.app_settings = None;
            c.app_shell = Default::default();
            c.kit.now.ink.size = crate::object::ink::NIB;
            c.replace(pages);
            c.dye(color, now);
            c.set_tool(Tool::Pencil);
        });
    }

    /// Takes the demo's pointer off the board, and lets go of what it holds.
    fn lead_off(&mut self) {
        (self.pointer, self.force) = (None, None);
        if let Some(guest) = self.stir() {
            guest.cancel_pointer();
            guest.pointer_leave();
        }
    }

    /// The share of the board its window takes, and whether that changes.
    fn grown(&self) -> (f32, bool) {
        let Grow { from, to, since } = self.grow;
        let long = if motion::moves(Set::Maximize) {
            f64::from(window_maximize::DURATION) / motion::rate()
        } else {
            0.0
        };
        let past = self.clock - since;
        if past >= long || from == to {
            return (to, false);
        }
        let share = window_maximize::eased((past / long) as f32);
        (from + (to - from) * share, true)
    }

    /// The window on the board: its corner and size in points of the board, and how clear it is.
    /// Nothing while it is gone.
    pub fn window(&self) -> Option<([f32; 4], f32)> {
        let full = self.frame()?;
        if !self.there {
            return None;
        }
        let Some(Effect {
            way: Way::Closes(_, super::COLLAPSE),
            since: Some(since),
        }) = self.effect
        else {
            return Some((full, 1.0));
        };
        let past = (self.clock - since) * motion::rate();
        let open = window_close::closing(past as f32 / window_close::CLOSE);
        let [x, y, w, h] = full;
        let edges = [x, y, x + w, y + h].map(|v| v.round() as i32);
        // It goes to the middle of the screen, which is the board here.
        let middle = self.room?.size.map(|v| v / 2.0);
        let ([l, t, r, b], shown) = window_close::pose(edges, middle, open);
        let rect = [l, t, r - l, b - t].map(|v| v as f32);
        Some((rect, f32::from(shown) / 255.0))
    }

    /// Where the window is while nothing takes it away. Whole pixels wide.
    fn frame(&self) -> Option<[f32; 4]> {
        let room = self.room?;
        let (share, _) = self.grown();
        let whole = |v: f32| (v * room.dense).round() / room.dense;
        let [w, h] = room.size.map(|v| whole(v * share));
        let [x, y] = [room.size[0] - w, room.size[1] - h].map(|v| whole(v / 2.0));
        Some([x, y, w, h])
    }

    /// Whether anything is over the window.
    pub fn over(&self) -> bool {
        matches!(&self.effect, Some(effect) if effect.way != Way::Closes([0.0; 2], 0) && self.intro.is_some())
            && !matches!(
                self.effect,
                Some(Effect {
                    way: Way::Closes(_, super::COLLAPSE),
                    ..
                })
            )
    }

    /// Brings the board to this moment. After how many seconds it wants to be brought on, if at all.
    pub fn step(&mut self, now: &Now) -> Option<f64> {
        let past = (now.clock - self.clock).clamp(0.0, STALL);
        self.clock = now.clock;
        let Some(room) = now.room.map(Room::of) else {
            self.room = None;
            return None;
        };
        let resized = self.room.is_some_and(|had| had != room);
        self.room = Some(room);
        // A clip plays on the paper of the Whiteboard preset, which stands out from the settings
        // around it whatever colour they have.
        let color = match now.mode {
            Mode::Plain => starter::BOARD,
            Mode::Places | Mode::Items => packed(now.paper),
        };
        let about = matches!(self.playing, Some((Clip::Part(_), _)));
        if about && resized {
            // It is laid out for the room it began in.
            self.demo = None;
            self.clear();
        }
        let _lent = Lent::of(self.playing, self.demo.as_ref());
        if self.guest.is_none() {
            self.renew(color, room);
        } else if resized && !about {
            // Each area leaves the board another room.
            if let Some(demo) = &mut self.demo {
                sample_board::fit(&mut demo.kept.0.pages, room.size);
            }
            if let Some(guest) = self.stir() {
                guest.update(|c, _| sample_board::fit(c.guest_pages(), room.size));
            }
        }
        self.act(false);
        let new = about && self.told.is_none();
        let (_, moving) = self.grown();
        let [_, _, w, h] = self.frame()?;
        let window = (w, h);

        // Where the bars are to be moved, all of them are in sight.
        let mut instead = Vec::new();
        if now.mode != Mode::Plain {
            instead.push((Set::HideTools, 0.0));
        }
        if now.mode == Mode::Places {
            instead.push((Set::WindowButtons, 1.0));
        }
        let held = now.held.filter(|held| held.lifted);
        if let Some(held) = held.filter(|held| held.piece != Piece::Layers) {
            instead.push((held.piece.set(), held.nearest as f64));
        }
        let _instead = Instead::of(&instead);

        let c = now.c;
        let sorting = self.sorting.as_ref().filter(|sorting| sorting.lifted);
        let (wide, high) = c.viewport();
        let share = |v: f32, whole: f32, own: f32| if whole > 0.0 { v * own / whole } else { v };
        let mut told = Told {
            values: NOW.get(),
            items: sorting.map_or_else(|| c.dock.items.clone(), |s| s.order(&c.dock.items)),
            bar: (
                c.dock.size,
                c.dock.labels,
                // The same part of the screen is the same size of the bar.
                (
                    share(c.dock.screen.0, wide, room.size[0]),
                    share(c.dock.screen.1, high, room.size[1]),
                ),
            ),
            layers: panel::placement::lies(c),
            window,
            color,
            gliding: moving || resized || self.told.as_ref().is_some_and(|t| t.window != window),
            filled: self.grow.to == 1.0 && self.demo.is_some(),
            carried: None,
            sorted: sorting.map(|s| (s.item, s.at)),
        };
        let guest = self.guest.as_mut()?;
        let mut dirty = std::mem::take(&mut self.stirred);
        if self.told.as_ref().is_none_or(|had| {
            // The same but for what is in the hand, which needs the rest to be known.
            told.carried = had.carried;
            *had != told
        }) {
            guest.set_viewport(window, room.dense);
            let (from, told) = (self.color, told.clone());
            guest.update(|c, _| {
                c.dock.items = told.items;
                (c.dock.size, c.dock.labels, c.dock.screen) = told.bar;
                c.dye(from, color);
                panel::placement::lay(c, told.layers, window);
                if let Some(guest) = &mut c.guest {
                    (guest.gliding, guest.filled) = (told.gliding, told.filled);
                    guest.sorted = told.sorted;
                }
            });
            self.color = color;
            dirty = true;
        }
        let carried = held.and_then(|held| {
            let place = arrange_layout::place(&guest.state, held.piece, window)?;
            Some((held.piece, held.away(place)))
        });
        if guest
            .state
            .guest
            .as_ref()
            .is_some_and(|g| g.carried != carried)
        {
            guest.update(|c, _| {
                if let Some(guest) = &mut c.guest {
                    guest.carried = carried;
                }
            });
            dirty = true;
        }
        told.carried = carried;
        self.told = Some(told);
        let settled = !dirty && !guest.animating() && guest.next_wake().is_none();
        if guest.frame(past) || !settled {
            self.drawn[0] = object::fresh();
        }
        if new {
            // Only now does the board have a size and buttons, which the first acts go by. It is
            // laid out again so that nobody sees it without what they did.
            self.act(true);
            self.guest.as_mut()?.frame(0.0);
        }
        let guest = self.guest.as_mut()?;
        let wait = match guest.next_wake() {
            _ if guest.animating() || dirty => Some(0.0),
            wait => wait.map(|wait| wait.as_secs_f64()),
        };
        let shows = self.effect(room);
        let busy = shows || moving || self.playing.is_some() || self.demo.is_some();
        if busy { Some(0.0) } else { wait }
    }

    /// Does what is due in the demo. That of a part begins only on a new board that is `ready`.
    fn act(&mut self, ready: bool) {
        let Some((clip, since)) = self.playing else {
            return;
        };
        let about = matches!(clip, Clip::Part(_));
        if self.demo.is_none() {
            let Some(script) = demo_scripts::script(clip) else {
                if self.clock - since >= ONCE {
                    self.playing = None;
                }
                return;
            };
            // A part does so much to the board that it gets a new one each time.
            if about && !ready {
                if let (true, Some(room)) = (self.told.is_some(), self.room) {
                    self.renew(self.color, room);
                }
                return;
            }
            let Some(guest) = &self.guest else { return };
            self.demo = Some(Demo {
                script,
                since: self.clock,
                next: 0,
                lead: None,
                lost: false,
                kept: (guest.state.board(), self.color),
                values: Vec::new(),
            });
            self.lead_off();
            // It begins with the pencil, whatever the user had in hand.
            if let Some(guest) = self.stir() {
                guest.update(|c, _| c.set_tool(Tool::Pencil));
            }
        }
        let Some(mut demo) = self.demo.take() else {
            return;
        };
        let now = self.clock - demo.since;
        if now >= demo.script.long && about {
            // It begins again in the next step, which has the settings as they are.
            return self.clear();
        }
        if now >= demo.script.long {
            // From the beginning, and with the settings as they are by then.
            self.tidy(demo.kept);
            return self.act(false);
        }
        while let Some((_, act)) = demo.script.acts.get(demo.next).filter(|(at, _)| *at <= now) {
            demo.next += 1;
            if let Act::Lead(spot, long) = act {
                let to = self.spot(*spot);
                demo.lost = to.is_none();
                #[cfg(test)]
                if demo.lost {
                    self.missed.push(*spot);
                }
                if let Some(to) = to {
                    // It comes in from the middle of the board.
                    let from = self.pointer.unwrap_or_else(|| self.middle());
                    demo.lead = Some((from, to, self.clock, *long));
                }
            } else if let Act::Set(set, value) = act {
                demo.values.push((*set, *value));
                lend(*set, *value);
            } else if !demo.lost || !matches!(act, Act::Down | Act::Up | Act::Second(_)) {
                self.perform(act);
            }
        }
        if let Some((from, to, since, long)) = demo.lead {
            let share = ((self.clock - since) / long).min(1.0) as f32;
            let share = HAND.eval(share);
            let at = [0, 1].map(|i| from[i] + (to[i] - from[i]) * share);
            self.pointer = Some(at);
            let pen = self.pen();
            self.send(at, |guest, x, y| match pen {
                Some(_) => guest.pointer_move_with(x, y, PointerKind::Pen, PEN, pen),
                None => guest.pointer_move(x, y),
            });
            if share >= 1.0 {
                demo.lead = None;
            }
        }
        self.demo = Some(demo);
    }

    /// What the demo's pen reports, if it has one.
    fn pen(&self) -> Option<PointerMetrics> {
        self.force
            .map(|force| PointerMetrics::new().with_pressure(force))
    }

    fn middle(&self) -> [f32; 2] {
        self.room
            .map_or([0.0; 2], |room| room.size.map(|v| v / 2.0))
    }

    fn spot(&self, spot: Spot) -> Option<[f32; 2]> {
        let [x, y, w, h] = self.frame()?;
        Some(match spot {
            Spot::Key(key) => {
                let (at_x, at_y) = self.guest.as_ref()?.find(key)?;
                [x + at_x, y + at_y]
            }
            Spot::Find(key) => {
                let guest = self.guest.as_ref()?;
                let (at_x, at_y) = guest.find(&key(&guest.state))?;
                [x + at_x, y + at_y]
            }
            Spot::World(at_x, at_y) => {
                let [at_x, at_y] = self.board()?.board_view().point([at_x, at_y]);
                [x + at_x, y + at_y]
            }
            Spot::Minimap(at_x, at_y) => {
                let [at_x, at_y] = canvas::minimap::spot(self.board()?, [at_x, at_y]);
                [x + at_x, y + at_y]
            }
            Spot::Middle(at_x, at_y) => [x + w / 2.0 + at_x, y + h / 2.0 + at_y],
            Spot::Share(at_x, at_y) => [x + w * at_x, y + h * at_y],
        })
    }

    /// Hands the board something that happens at this place on it.
    fn send(&mut self, at: [f32; 2], event: impl FnOnce(&mut Runtime<Canvas>, f32, f32)) {
        let Some([x, y, ..]) = self.frame() else {
            return;
        };
        if let Some(guest) = self.stir() {
            event(guest, at[0] - x, at[1] - y);
        }
    }

    fn perform(&mut self, act: &Act) {
        let at = self.pointer.unwrap_or_else(|| self.middle());
        match act {
            Act::Lead(..) | Act::Set(..) => {}
            Act::Down => {
                let pen = self.pen();
                self.send(at, |guest, x, y| match pen {
                    Some(_) => guest.pointer_down_with(x, y, PointerKind::Pen, PEN, pen),
                    None => guest.pointer_down(x, y),
                });
            }
            Act::Up => {
                let pen = self.pen();
                self.send(at, |guest, x, y| match pen {
                    Some(_) => guest.pointer_up_with(x, y, PointerKind::Pen, PEN, pen),
                    None => guest.pointer_up(x, y),
                });
            }
            Act::Force(force) => self.force = Some(*force),
            Act::Key(key) => {
                if let Some(guest) = self.stir() {
                    guest.key(KeyEvent {
                        key: key.clone(),
                        mods: Mods::NONE,
                    });
                }
            }
            Act::Second(true) => {
                self.send(at, |guest, x, y| {
                    guest.button_down(x, y, PointerButton::Secondary);
                });
            }
            Act::Second(false) => {
                self.send(at, |guest, x, y| {
                    guest.button_up(x, y, PointerButton::Secondary);
                });
            }
            Act::Notch(way) => self.send(at, |guest, x, y| {
                guest.wheel_event(WheelEvent::new(0.0, way * NOTCH).at(x, y).notch(true));
            }),
            Act::Push([dx, dy]) => self.send(at, |guest, x, y| {
                guest.wheel_event(WheelEvent::new(*dx, *dy).at(x, y).precise(true));
            }),
            Act::Pinch(by) => self.send(at, |guest, x, y| {
                guest.magnify_event(MagnifyEvent::new(*by).at(x, y));
            }),
            Act::Do(change) => {
                if let Some(guest) = self.stir() {
                    guest.update(|c, tx| change(c, tx));
                }
            }
            Act::Grow(to) => {
                self.grow = Grow {
                    from: self.grown().0,
                    to: *to,
                    since: self.clock,
                };
            }
            Act::Show(there) => self.there = *there,
            Act::Open => self.begin(Way::Opens),
            Act::Close => {
                let middle = self.middle();
                let from = [0, 1].map(|i| at[i] - middle[i]);
                self.begin(Way::Closes(from, super::pick(Set::Closing)));
            }
        }
    }

    /// Sets off the opening or the closing, which both need a picture of the window. Collapsing is
    /// done with the window itself.
    #[inline(never)]
    fn begin(&mut self, way: Way) {
        let plain = matches!(way, Way::Closes(_, super::COLLAPSE));
        (self.wanted, self.picture) = (!plain, None);
        self.effect = Some(Effect {
            way,
            since: plain.then_some(self.clock),
        });
        let Some((room, window)) = self.room.zip(self.frame()) else {
            return;
        };
        if plain {
            return;
        }
        let new = || {
            let env = Env::new(true, room.dense);
            let mut layer = Runtime::new(Intro::default(), window_effects::view, room.size.into(), env);
            layer.set_transparent(true);
            Box::new(layer)
        };
        let layer = self.intro.get_or_insert_with(new);
        layer.set_viewport(room.size.into(), room.dense);
        if way == Way::Opens {
            layer.update(|intro, _| intro.open(window, motion::rate()));
        }
    }

    /// Brings what is over the window to this moment. Whether there is anything.
    fn effect(&mut self, room: Room) -> bool {
        let Some(effect) = &mut self.effect else {
            return false;
        };
        let collapses = matches!(effect.way, Way::Closes(_, super::COLLAPSE));
        if collapses {
            let past = effect.since.map_or(0.0, |since| self.clock - since);
            if past * motion::rate() >= f64::from(window_close::CLOSE) {
                (self.effect, self.there) = (None, false);
            }
            return true;
        }
        let Some(layer) = &mut self.intro else {
            return false;
        };
        let full = [0.0, 0.0, room.size[0], room.size[1]];
        if let Some(picture) = self.picture.take() {
            effect.since = Some(self.clock);
            let way = effect.way;
            let window = self.grow.to;
            let [w, h] = room
                .size
                .map(|v| (v * window * room.dense).round() / room.dense);
            let at = [(full[2] - w) / 2.0, (full[3] - h) / 2.0, w, h];
            layer.update(|intro, _| match way {
                Way::Opens => intro.show(picture),
                Way::Closes(from, way) => {
                    intro.close(at, picture, from, way);
                    intro.pace(motion::rate());
                }
            });
        }
        let clock = self.clock;
        let mut step = Step::Wait;
        layer.update(|intro, _| step = intro.step(clock));
        layer.frame(0.0);
        self.drawn[1] = object::fresh();
        match step {
            Step::Wait | Step::Play => {}
            Step::Land => self.there = true,
            Step::Hide => self.there = false,
            Step::Over | Step::Gone => self.effect = None,
        }
        true
    }

    /// Takes a tool in hand, on this board only.
    pub fn pick(&mut self, tool: Tool) {
        self.stop();
        if let Some(guest) = self.stir() {
            guest.update(|c, _| c.set_tool(tool));
        }
    }

    fn cursor(&self) -> Cursor {
        self.guest
            .as_ref()
            .map_or(Cursor::Default, |guest| guest.cursor())
    }

    /// How strongly the part of the board that a setting is about is pointed out.
    pub fn flash(&self, piece: Piece) -> f32 {
        use Set::{ButtonsAt, LayersAt, LayersPanel, LayersSize, PagesAt, PagesSize, ToolbarAt};
        let Some((Clip::Set(set), since)) = self.playing else {
            return 0.0;
        };
        let mine = match piece {
            Piece::Toolbar => set == ToolbarAt,
            Piece::Pages => matches!(set, PagesAt | PagesSize),
            Piece::Layers => matches!(set, LayersAt | LayersPanel | LayersSize),
            Piece::Buttons => set == ButtonsAt,
        };
        if !mine {
            return 0.0;
        }
        let past = (self.clock - since) as f32;
        (past / 0.3).min((ONCE as f32 - past) / 0.5).clamp(0.0, 1.0)
    }
}

/// The board in a box of `room` points.
pub fn view(dialog: &Dialog, area: &Area, room: [f32; 2]) -> El {
    let t = &area.theme;
    let stage = &dialog.stage;
    let ground = el()
        .size(room[0], room[1])
        .clip_rounded(crate::interface::dialog_parts::PANEL)
        .fill(t.titlebar);
    let Some(own) = stage.room else {
        return ground;
    };
    let whole = |key: &str| {
        el().key(key.to_owned())
            .absolute(0.0, 0.0)
            .size(own.size[0], own.size[1])
    };
    let window = stage.window().map(|([x, y, w, h], shown)| {
        let picture = el()
            .absolute(x, y)
            .size(w, h)
            .effect(compositor::WINDOW)
            .effect_data([compositor::told(stage.drawn[0]), 0.0, 0.0, 0.0])
            .effect_fallback(t.canvas);
        // What stands alone on the board has a shadow, as a window has.
        let picture = if w < own.size[0] {
            picture.shadow(10.0, 34.0, t.shadow.alpha(0.45))
        } else {
            picture
        };
        if shown < 1.0 {
            picture.layer_opacity(shown)
        } else {
            picture
        }
    });
    let over = stage.over().then(|| {
        whole("stage-effect")
            .effect(compositor::OVER)
            .effect_data([compositor::told(stage.drawn[1]), 0.0, 0.0, 0.0])
            .a11y_hidden()
    });
    let pointer = stage.pointer.map(|at| {
        let _lent = Lent::of(stage.playing, stage.demo.as_ref());
        pointer(stage.cursor(), at, t)
    });
    let scale = own.scale;
    let board = whole("arrange-window")
        .role("group")
        .label(tr!("settings.preview.the_window_small"))
        .origin(0.0, 0.0)
        .scale(scale)
        .instant_changes()
        .children(window)
        .children(over)
        .children(arrange_layout::view(dialog, t, Mode::of(dialog)))
        .children(pointer);
    ground.child(board)
}

/// The demo's pointer, which looks as the user's would there.
fn pointer(worn: Cursor, [x, y]: [f32; 2], t: &crate::interface::theme::Theme) -> El {
    let side = get(Set::CursorSize) as f32;
    let hot = match pointers::drawn(worn) {
        Some(look) => look.spot(),
        None if worn == Cursor::Default => [0.3, 0.2],
        None if worn == Cursor::Pointer => [0.4, 0.2],
        None => [0.5; 2],
    };
    el().key("stage-pointer")
        .absolute(x - hot[0] * side, y - hot[1] * side)
        .size(side, side)
        .pixel_snap(false)
        .a11y_hidden()
        .child(super::pointer_gallery::worn(worn, side, t))
}

/// Lines every `step` points from the middle on.
fn grid([w, h]: [f32; 2], step: f32, color: Color) -> Shape {
    let lines = |middle: f32, long: f32| {
        let first = middle.rem_euclid(step);
        (0..)
            .map(move |i| first + i as f32 * step)
            .take_while(move |v| *v < long)
    };
    let down = lines(w / 2.0, w).fold(Shape::new(), |shape, x| {
        shape.line([x, 0.0], [x, h], 1.0, LineCap::Butt, color)
    });
    lines(h / 2.0, h).fold(down, |shape, y| {
        shape.line([0.0, y], [w, y], 1.0, LineCap::Butt, color)
    })
}

/// Light or dark ground to try the pointer of a tool on, with its picture in the middle.
pub fn trial(dialog: &Dialog, area: &Area, [w, h]: [f32; 2], side: f32) -> El {
    use crate::interface::theme::area::{RULE, TRY};
    let role = dialog.gallery.role();
    let look = Look::of(get(role));
    let [light, dark] = TRY.map(Color::srgb);
    let rule = Color::srgb(RULE).alpha(0.17);
    let lines = grid([w, h], 26.0, rule);
    let art = super::pointer_gallery::pictured(role.entry(), side, area);
    let ground = el()
        .key("app-pointer-stage")
        .label(tr!("settings.preview.move_the_pointer_here_to_try_it"))
        .role("img")
        .size(w, h)
        .clip_rounded(0.0)
        .fill(light)
        .hit()
        .child(el().absolute(w / 2.0, 0.0).size(w / 2.0, h).fill(dark))
        .child(
            el().absolute(0.0, 0.0)
                .size(w, h)
                .shape(lines)
                .a11y_hidden(),
        )
        .child(el().absolute((w - side) / 2.0, (h - side) / 2.0).child(art));
    match look.and_then(pointers::cursor) {
        Some(cursor) => ground.cursor(cursor),
        None => ground,
    }
}

#[cfg(test)]
mod tests {
    use super::super::ENTRIES;
    use super::*;
    use crate::app::features::Part;
    use crate::interface::layout;
    use crate::object::Kind;

    const FRAME: f64 = 1.0 / 40.0;

    struct Show {
        c: Canvas,
        stage: Stage,
        clock: f64,
        room: [f32; 2],
    }

    impl Show {
        fn new() -> Self {
            let mut show = Self {
                c: Canvas::default(),
                stage: Stage::new(),
                clock: 0.0,
                room: [500.0, 680.0],
            };
            show.run(1.0);
            show
        }

        fn run(&mut self, seconds: f64) {
            for _ in 0..(seconds / FRAME) as usize {
                self.clock += FRAME;
                self.stage.step(&Now {
                    c: &self.c,
                    room: Some(self.room),
                    mode: Mode::Plain,
                    paper: Color::srgb(0x1b3a70),
                    held: None,
                    clock: self.clock,
                });
            }
        }

        /// What the user has on the board.
        fn board(&self) -> (Vec<usize>, usize, f64, usize) {
            let board = self.stage.board().unwrap();
            let lines = board.pages().iter().map(|page| page.objects.len());
            let lines = lines.collect();
            (
                lines,
                board.active_page_id(),
                board.zoom(),
                board.dock.items.len(),
            )
        }
    }

    /// Something a demo put on the board that is not all in view, or is behind the bars. The
    /// drawings of the sample are ink, and may leave the view as it moves.
    fn astray(c: &Canvas) -> Option<String> {
        let [l, t, r, b] = layout::free(c, c.viewport()).map(f64::from);
        let view = c.board_view();
        let mut all = c.objects().iter().filter(|o| o.kind() != Kind::Ink);
        all.find_map(|o| {
            let at = view.rect(o.frame.bounds(0.0));
            let over = (l - at[0]).max(t - at[1]).max(at[2] - r).max(at[3] - b);
            (over > 4.0).then(|| format!("{:?} at {at:.0?} is not in {:.0?}", o.kind(), [l, t, r, b]))
        })
    }

    /// Plays what there is for a setting to its end, and says what is wrong then.
    fn trouble(show: &mut Show, clip: Clip) -> Vec<String> {
        let (had, settings, parts) = (show.board(), NOW.get(), on_and_off::now());
        show.stage.missed.clear();
        show.stage.play(clip);
        let long = demo_scripts::script(clip).map_or(0.0, |script| script.long) + 0.2;
        let mut wrong = Vec::new();
        for _ in 0..(long / 0.2).ceil() as usize {
            show.run(0.2);
            if wrong.is_empty() {
                wrong.extend(astray(show.stage.board().unwrap()).map(|o| format!("{clip:?}: {o}")));
            }
        }
        show.stage.stop();
        show.run(0.1);
        if !show.stage.missed.is_empty() {
            wrong.push(format!("{clip:?} misses {:?}", show.stage.missed));
        }
        if show.board() != had {
            wrong.push(format!("{clip:?} leaves {:?}, not {had:?}", show.board()));
        }
        if show.stage.board().unwrap().app_settings.is_some() {
            wrong.push(format!("{clip:?} leaves the settings open"));
        }
        if NOW.get() != settings || on_and_off::now() != parts {
            wrong.push(format!("{clip:?} changes settings"));
        }
        wrong
    }

    #[test]
    fn every_demo_finds_its_way_and_leaves_the_board_as_it_was() {
        // The settings are each thread's own, so the demos can be tried side by side.
        let sets = ENTRIES.iter().map(|entry| Clip::Set(entry.set));
        let all: Vec<Clip> = sets.chain(Part::ALL.iter().map(|part| Clip::Part(*part))).collect();
        let parts = all.chunks(all.len().div_ceil(4));
        let wrong: Vec<String> = std::thread::scope(|scope| {
            let parts = parts.map(|part| {
                scope.spawn(|| {
                    let mut show = Show::new();
                    show.room = super::super::rows::screen(500.0);
                    part.iter().flat_map(|clip| trouble(&mut show, *clip)).collect()
                })
            });
            let parts: Vec<_> = parts.collect();
            let parts = parts.into_iter().map(|part| part.join().unwrap());
            parts.collect::<Vec<Vec<String>>>().concat()
        });
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    #[test]
    fn a_demo_goes_by_the_settings() {
        let mut show = Show::new();
        let zoomed = |show: &mut Show| {
            show.stage.play(Clip::Set(Set::ZoomStep));
            show.run(1.0);
            let zoom = show.stage.board().unwrap().zoom();
            show.stage.stop();
            zoom
        };
        let had = zoomed(&mut show);
        super::super::show(Set::ZoomStep, get(Set::ZoomStep) + 0.3);
        assert!(zoomed(&mut show) > had + 0.1);
    }

    #[test]
    fn a_part_that_is_off_is_on_in_its_clip_alone() {
        let mut show = Show::new();
        on_and_off::only(&[]);
        let off = on_and_off::now();
        assert!(!Part::Stars.is_on());
        show.stage.play(Clip::Part(Part::Stars));
        show.run(3.0);
        let board = show.stage.board().unwrap();
        assert!(!board.objects().is_empty(), "the shapes are drawn");
        assert_eq!(on_and_off::now(), off);
    }

    #[test]
    fn the_clips_of_the_helpers_show_what_they_do() {
        use crate::tools::Tool::Pencil;
        type Seen = fn(&Canvas) -> bool;
        let at_home = |c: &Canvas| (c.world_view()[0] + c.world_view()[2]).abs() < 4.0;
        let clips: [(Part, Seen); 7] = [
            (Part::PinSettings, |c| c.dock.pinned(Pencil, "ink.size")),
            (Part::RecentColors, |c| {
                c.picked() == Pencil && c.kit.now.ink.color == Some(0x3f9468)
            }),
            (Part::Minimap, at_home),
            (Part::SavedViews, at_home),
            (Part::ZoomSelection, |c| c.zoom() > 2.0),
            (Part::LockZoom, |c| c.zoom() > 1.1),
            (Part::EvenSpacing, |c| c.objects()[2].frame.center[0].abs() < 0.1),
        ];
        let mut show = Show::new();
        show.room = super::super::rows::screen(500.0);
        for alone in [false, true] {
            on_and_off::only(if alone { &[] } else { Part::ALL });
            for (part, seen) in clips {
                show.stage.play(Clip::Part(part));
                let long = demo_scripts::script(Clip::Part(part)).unwrap().long;
                show.run(long - 0.3);
                assert!(seen(show.stage.board().unwrap()), "{part:?}, alone: {alone}");
                show.stage.stop();
                show.run(0.1);
            }
        }
    }

    #[test]
    fn a_line_shows_while_it_is_drawn() {
        let mut show = Show::new();
        show.run(2.0);
        show.stage
            .send([300.0, 300.0], |guest, x, y| guest.pointer_down(x, y));
        for i in 1..6 {
            show.run(FRAME * 1.5);
            let drawn = show.stage.drawn[0];
            let at = [300.0 + 20.0 * i as f32, 320.0];
            show.stage.send(at, |guest, x, y| guest.pointer_move(x, y));
            show.run(FRAME * 1.5);
            assert_ne!(show.stage.drawn[0], drawn, "the {i}th piece of it");
        }
    }

    #[test]
    fn the_board_comes_to_rest() {
        let mut show = Show::new();
        show.run(2.0);
        let drawn = show.stage.drawn;
        show.run(1.0);
        assert_eq!(
            show.stage.drawn, drawn,
            "nothing is drawn while nothing moves"
        );
    }

    #[test]
    fn colours_come_out_as_they_went_in() {
        assert_eq!(packed(Color::srgb(0x1b3a70)), 0x1b3a70);
    }
}
