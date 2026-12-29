//! What the settings do and what the parts of Mugen add, as a script for the preview's board: where
//! the pointer goes, what it presses, and when. The board is the app itself, so how all that looks and
//! moves is not said here.

mod feature_scripts;
mod scene_objects;

use super::super::{AT_ONCE, OFF, Set, Tab, get, on, pick};
use crate::app::features::Part;
use crate::canvas::Canvas;
use crate::app::window_effects;
use crate::interface::layout;
use crate::interface::motion;
use crate::interface::theme::starter;
use crate::tools::Tool;
use crate::object::Object;
use rune::{Key, Tx};
use std::rc::Rc;
use std::sync::Arc;

/// What a clip is of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clip {
    /// What a setting does, as it is set.
    Set(Set),
    /// What a part of Mugen adds, whether or not it is on.
    Part(Part),
}

/// A place in the window on the board.
#[derive(Clone, Copy, Debug)]
pub enum Spot {
    /// The middle of what has this key. The pointer stays where it is if there is no such thing.
    Key(&'static str),
    /// The same for a key that goes by what is on the board.
    Find(fn(&Canvas) -> String),
    /// Where this place of the page is in the window.
    World(f64, f64),
    /// Where this place of the page is on the minimap.
    Minimap(f64, f64),
    /// Points from the middle of the window.
    Middle(f32, f32),
    /// Shares of the window.
    Share(f32, f32),
}

type Do = Box<dyn Fn(&mut Canvas, &mut Tx)>;

/// Something that happens on the board.
pub enum Act {
    /// The pointer goes there, within so many seconds.
    Lead(Spot, f64),
    Down,
    Up,
    /// The other button.
    Second(bool),
    /// Notches of the wheel.
    Notch(f32),
    /// Two fingers push the board.
    Push([f32; 2]),
    Pinch(f32),
    /// A key is pressed.
    Key(Key),
    /// From now on the pointer is a pen, pressed this hard.
    Force(f32),
    /// What no pointer does.
    Do(Do),
    /// The board goes by this value of a setting from now on, whatever the user has.
    Set(Set, f64),
    /// The window's edges go to this share of the board, as fast as maximizing takes them.
    Grow(f32),
    /// The window opens out of the logo.
    Open,
    /// It closes in the way that is picked.
    Close,
    /// It is gone or there at once.
    Show(bool),
}

/// What happens when, in seconds since the beginning.
pub struct Script {
    pub acts: Vec<(f64, Act)>,
    /// How far it has been told, and in the end how long it is.
    pub long: f64,
}

/// Seconds a hand takes to somewhere else.
const HAND: f64 = 0.42;
/// How small a window is that does not fill the screen.
const SMALL: f32 = 0.74;
/// Between two events of a finger on a trackpad.
const EVENT: f64 = 1.0 / 60.0;

impl Script {
    fn act(&mut self, act: Act) {
        self.acts.push((self.long, act));
    }

    fn wait(&mut self, seconds: f64) {
        self.long += seconds;
    }

    fn run(&mut self, act: impl Fn(&mut Canvas, &mut Tx) + 'static) {
        self.act(Act::Do(Box::new(act)));
    }

    fn lead(&mut self, to: Spot) {
        self.act(Act::Lead(to, HAND));
        self.wait(HAND + 0.06);
    }

    fn press(&mut self) {
        self.act(Act::Down);
        self.wait(0.11);
        self.act(Act::Up);
    }

    fn click(&mut self, key: &'static str) {
        self.lead(Spot::Key(key));
        self.press();
    }

    fn tool(&mut self, tool: Tool) {
        self.click(tool.key());
    }

    /// Draws or pulls from where the pointer is.
    fn drag(&mut self, way: &[Spot], each: f64) {
        self.act(Act::Down);
        for to in way {
            self.act(Act::Lead(*to, each));
            self.wait(each);
        }
        self.wait(0.05);
        self.act(Act::Up);
    }

    fn turn(&mut self, notches: f32, times: usize) {
        for _ in 0..times {
            self.act(Act::Notch(notches));
            self.wait(0.24);
        }
    }

    /// Fingers push the board by this in all.
    fn push(&mut self, by: [f32; 2], long: f64) {
        let steps = (long / EVENT).round().max(1.0);
        for _ in 0..steps as usize {
            self.act(Act::Push(by.map(|v| v / steps as f32)));
            self.wait(EVENT);
        }
    }

    fn pinch(&mut self, by: f32, long: f64) {
        let steps = (long / EVENT).round().max(1.0);
        for _ in 0..steps as usize {
            self.act(Act::Pinch(by / steps as f32));
            self.wait(EVENT);
        }
    }

    fn set(&mut self, set: Set, value: f64) {
        self.act(Act::Set(set, value));
    }

    /// Presses a key.
    fn key(&mut self, key: Key) {
        self.act(Act::Key(key));
        self.wait(0.12);
    }

    /// Types letter by letter into what has the keyboard.
    fn typing(&mut self, words: &str) {
        for letter in words.chars() {
            self.act(Act::Key(match letter {
                '\n' => Key::Enter,
                _ => Key::Text(letter.into()),
            }));
            self.wait(0.06);
        }
        self.wait(0.2);
    }

    /// Presses what has this key once it has been scrolled into sight.
    fn reach(&mut self, key: &'static str) {
        self.run(move |_, tx| tx.scroll_into_view(key));
        self.wait(0.45);
        self.click(key);
    }

    /// Does something again and again on its way from 0 to 1.
    fn tween(&mut self, long: f64, act: impl Fn(&mut Canvas, f64) + 'static) {
        let act = Rc::new(act);
        let steps = (long * 30.0).round().max(1.0) as usize;
        for i in 1..=steps {
            let act = act.clone();
            let share = i as f64 / steps as f64;
            let share = share * share * (3.0 - 2.0 * share);
            self.run(move |c, _| act(c, share));
            self.wait(1.0 / 30.0);
        }
    }

    /// Changes the `i`th object of the page from the bottom, little by little.
    fn morph(&mut self, i: usize, long: f64, act: impl Fn(&mut Object, f64) + 'static) {
        self.tween(long, move |c, t| scene_objects::change(c, i, |o| act(o, t)));
    }

    /// Changes it at once.
    fn change(&mut self, i: usize, act: impl Fn(&mut Object) + 'static) {
        self.run(move |c, _| scene_objects::change(c, i, |o| act(o)));
    }

    /// Clears the page and puts these there.
    fn lay(&mut self, objects: impl Fn() -> Vec<Arc<Object>> + 'static) {
        self.run(move |c, _| scene_objects::lay(c, objects()));
    }

    /// The wheel towards the board and back.
    fn wheel(&mut self) {
        self.lead(Spot::Middle(-60.0, -40.0));
        self.turn(1.0, 3);
        self.wait(0.9);
        self.turn(-1.0, 3);
        self.wait(0.7);
    }

    /// Out of the menu under the cogwheel come the settings.
    fn settings(&mut self) {
        self.click(crate::file::prompts::BUTTON);
        self.wait(0.5);
        self.click("menu-settings");
        self.wait(1.2);
    }

    fn leave_settings(&mut self) {
        self.wait(0.5);
        self.run(super::super::window::close);
        self.wait(0.9);
    }

    fn page_settings(&mut self) {
        self.click("page-settings-closed");
        self.wait(1.0);
    }

    fn sidebar(&mut self) {
        self.click("show-pages");
        self.wait(1.1);
        self.click("hide-pages");
        self.wait(0.6);
    }

    fn maximize(&mut self, to: f32) {
        self.click("window-maximize");
        self.act(Act::Grow(to));
        self.wait(0.9);
    }

    /// Up to the window's own buttons and back.
    fn to_the_top(&mut self) {
        self.lead(Spot::Middle(0.0, 0.0));
        let x = if layout::buttons_left() { 0.2 } else { 0.8 };
        self.lead(Spot::Share(x, 0.012));
        self.wait(0.4);
        self.lead(Spot::Key("window-maximize"));
        self.wait(0.9);
        self.lead(Spot::Middle(0.0, 0.0));
        self.wait(0.5);
    }

    /// A brush that is large enough to show how far it reaches.
    fn outline(&mut self) {
        self.run(|c, _| c.kit.now.ink.size = (get(Set::SmallNib) * 1.6).max(22.0));
        for (x, y) in [(-150.0, 30.0), (-40.0, -60.0), (70.0, 30.0), (150.0, -40.0)] {
            self.lead(Spot::Middle(x, y));
            self.wait(0.15);
        }
    }

    /// Whether there is anything to see of `set`.
    fn show(&mut self, set: Set) -> bool {
        use Set::*;
        match set {
            Motion | Speed => {
                self.tool(Tool::Eraser);
                self.wait(0.5);
                self.sidebar();
                self.tool(Tool::Pencil);
                self.wait(0.5);
            }
            Startup => {
                self.act(Act::Show(false));
                self.wait(0.3);
                if motion::moves(Startup) {
                    self.act(Act::Open);
                    self.wait(window_effects::OPENING / motion::rate() + 0.2);
                } else {
                    self.act(Act::Show(true));
                }
                self.wait(0.8);
            }
            Closing => {
                self.act(Act::Grow(SMALL));
                self.wait(0.7);
                self.click("window-close");
                if pick(Closing) == AT_ONCE || pick(Motion) == OFF {
                    self.act(Act::Show(false));
                } else {
                    self.act(Act::Close);
                    self.wait(f64::from(window_effects::lasts(pick(Closing))) / motion::rate());
                }
                self.wait(1.0);
            }
            Maximize => {
                self.maximize(SMALL);
                self.maximize(1.0);
            }
            InkMorph | PaperPages => {
                self.click("next-page");
                self.wait(1.4);
                self.click("previous-page");
                self.wait(1.2);
            }
            ThemeFade => {
                self.run(|c, _| {
                    let mut paper = *c.paper();
                    paper.color = Some(starter::BLUEPRINT[0]);
                    c.set_paper(paper);
                });
                self.wait(1.5);
                self.run(|c, _| c.undo());
                self.wait(1.2);
            }
            PaperSettings => {
                self.run(|c, _| {
                    let mut paper = *c.paper();
                    paper.cell = paper.cell.map(|v| v * 2.0);
                    c.set_paper(paper);
                });
                self.wait(1.3);
                self.run(|c, _| c.undo());
                self.wait(1.1);
            }
            CameraGlide => {
                self.run(|c, _| c.zoom_in(c.viewport()));
                self.wait(0.7);
                self.run(|c, _| c.zoom_in(c.viewport()));
                self.wait(0.7);
                self.run(|c, _| c.zoom_to_fit(c.viewport()));
                self.wait(1.0);
            }
            Toolbar => {
                for tool in [Tool::Text, Tool::Shapes, Tool::Select, Tool::Hand] {
                    self.tool(tool);
                    self.wait(0.3);
                }
            }
            ToolLift => {
                for tool in [Tool::Eraser, Tool::Pencil] {
                    self.tool(tool);
                    self.wait(0.7);
                }
            }
            Tray => {
                for _ in 0..2 {
                    self.lead(Spot::Key(Tool::Pencil.key()));
                    self.act(Act::Second(true));
                    self.wait(0.1);
                    self.act(Act::Second(false));
                    self.wait(1.3);
                }
            }
            Tuck => {
                self.lead(Spot::Key(Tool::Text.key()));
                self.wait(0.3);
                self.lead(Spot::Middle(0.0, -30.0));
                self.wait(get(HideAfter) + 1.1);
                let [x, y] = layout::Edge::now().out();
                self.lead(Spot::Share(0.5 + 0.49 * x, 0.5 + 0.49 * y));
                self.wait(1.0);
            }
            Sidebar => self.sidebar(),
            SmoothMenus => {
                self.page_settings();
                self.lead(Spot::Key("settings-body"));
                self.turn(-1.0, 3);
                self.wait(0.6);
                self.turn(1.0, 3);
                self.wait(0.6);
                self.click("settings-done");
                self.wait(0.6);
            }
            Panel => {
                self.page_settings();
                self.click("settings-done");
                self.wait(0.7);
            }
            AppWindow | MakeWay => {
                self.settings();
                self.leave_settings();
            }
            Tabs => {
                self.settings();
                for tab in [
                    "app-tab-Navigation",
                    "app-tab-Animations",
                    "app-tab-Startup",
                ] {
                    self.click(tab);
                    self.wait(0.9);
                }
                self.leave_settings();
            }
            Menus => {
                self.click(crate::file::prompts::BUTTON);
                self.wait(0.6);
                for group in ["menu-canvas", "menu-file"] {
                    self.lead(Spot::Key(group));
                    self.wait(0.8);
                }
                self.click(crate::file::prompts::BUTTON);
                self.wait(0.7);
            }
            Bars => {
                self.run(|c, _| c.delete_page(2));
                self.wait(1.6);
                self.run(|c, _| c.undo());
                self.wait(0.9);
            }
            Feedback => {
                for tool in [Tool::Text, Tool::Select, Tool::Hand] {
                    self.lead(Spot::Key(tool.key()));
                    self.wait(0.3);
                    self.press();
                    self.wait(0.3);
                }
            }
            Wheel | SmoothBoard | SmoothFor | WheelReversed | WheelSpeed => self.wheel(),
            PinchSpeed => {
                self.lead(Spot::Middle(-60.0, -40.0));
                self.pinch(0.5, 0.6);
                self.wait(0.7);
                self.pinch(-0.34, 0.6);
                self.wait(0.6);
            }
            ZoomStep => {
                self.run(|c, _| c.zoom_in(c.viewport()));
                self.wait(0.8);
                self.run(|c, _| c.zoom_in(c.viewport()));
                self.wait(1.0);
                for _ in 0..2 {
                    self.run(|c, _| c.zoom_out(c.viewport()));
                    self.wait(0.6);
                }
            }
            PanSpeed => {
                self.lead(Spot::Middle(0.0, 0.0));
                for by in [[-110.0, -40.0], [220.0, 80.0], [-110.0, -40.0]] {
                    self.push(by, 0.45);
                    self.wait(0.3);
                }
            }
            SpaceHand => {
                self.lead(Spot::Middle(0.0, -30.0));
                self.run(|c, _| c.hold_space(on(SpaceHand)));
                self.wait(0.3);
                let way = [(-110.0, 20.0), (110.0, -60.0), (0.0, -30.0)];
                self.drag(&way.map(|(x, y)| Spot::Middle(x, y)), 0.5);
                self.wait(0.2);
                self.run(|c, _| c.hold_space(false));
                self.wait(0.6);
            }
            RightPans => {
                self.lead(Spot::Middle(0.0, -30.0));
                self.act(Act::Second(true));
                for (x, y) in [(-110.0, 20.0), (110.0, -60.0), (0.0, -30.0)] {
                    self.act(Act::Lead(Spot::Middle(x, y), 0.5));
                    self.wait(0.5);
                }
                self.act(Act::Second(false));
                self.wait(0.6);
            }
            FitPadding | FitEnlarge => {
                for _ in 0..3 {
                    self.run(|c, _| c.zoom_out(c.viewport()));
                    self.wait(0.12);
                }
                self.wait(0.6);
                self.run(|c, _| c.zoom_to_fit(c.viewport()));
                self.wait(1.4);
            }
            WindowButtons | TitleLight => self.to_the_top(),
            Tooltips | TipDelay => {
                self.lead(Spot::Middle(0.0, 0.0));
                self.lead(Spot::Key(Tool::Text.key()));
                self.wait(get(TipDelay) + 1.7);
            }
            NoticeSecs => {
                self.run(|c, _| c.delete_page(2));
                self.wait(get(NoticeSecs) + 0.9);
            }
            BackOffer | BackDelay => {
                self.lead(Spot::Middle(120.0, 0.0));
                // As far whatever the speed is.
                let far = 1400.0 / get(PanSpeed).max(0.1) as f32;
                self.push([-far, -0.2 * far], 0.5);
                self.wait(get(BackDelay) + 1.1);
                if on(BackOffer) {
                    self.click("back-to-content");
                } else {
                    self.push([far, 0.2 * far], 0.5);
                }
                self.wait(0.9);
            }
            SizeLabels => {
                self.run(|c, _| c.set_tool(Tool::Shapes));
                self.lead(Spot::Middle(60.0, -180.0));
                self.act(Act::Down);
                for (x, y) in [(130.0, -130.0), (190.0, -110.0), (250.0, -40.0)] {
                    self.act(Act::Lead(Spot::Middle(x, y), 0.4));
                    self.wait(0.5);
                }
                self.wait(0.8);
                self.act(Act::Up);
                self.wait(0.7);
            }
            SolveStyle | SolveSpeed | SolvePlays | SolveWhy => self.solve(),
            CursorSize => {
                self.lead(Spot::Middle(-90.0, 40.0));
                self.lead(Spot::Middle(90.0, -30.0));
                self.lead(Spot::Key(crate::file::prompts::BUTTON));
                self.wait(0.6);
            }
            SmallNib | NibWidth | NibContrast => self.outline(),
            // Words say what the others do.
            _ => return false,
        }
        true
    }
}

/// Whether a setting has a clip. Those that have one can be seen at work on the board.
pub fn has_clip(set: Set) -> bool {
    use Set::*;
    matches!(set.entry().tab, Tab::Animations | Tab::Navigation)
        || matches!(
            set,
            WindowButtons
                | TitleLight
                | Tooltips
                | TipDelay
                | NoticeSecs
                | BackOffer
                | BackDelay
                | SizeLabels
                | SolveStyle
                | SolveSpeed
                | SolvePlays
                | SolveWhy
                | CursorSize
                | SmallNib
                | NibWidth
                | NibContrast
        )
}

/// What to do on the board to show a setting as it is now, or what a part adds. Nothing if there is
/// nothing to see, or if the board shows it as it stands.
pub fn script(clip: Clip) -> Option<Script> {
    let mut script = Script {
        acts: Vec::new(),
        long: 0.0,
    };
    // What a part shows is laid out before the first look at it.
    if let Clip::Part(part) = clip {
        script.part(part);
        script.wait(1.2);
        return Some(script);
    }
    let Clip::Set(set) = clip else { return None };
    script.wait(0.35);
    let shows = script.show(set);
    script.wait(0.6);
    shows.then_some(script)
}
