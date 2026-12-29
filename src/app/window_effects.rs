//! The opening. Liquid metal pours into Mugen's sign in the middle of the screen, grows spikes and is
//! pressed flat into the window, a picture of the real first frame. It plays on a see-through layer
//! over the screen, with the window itself out of sight until the picture lies exactly on it. The
//! metal reflects a still picture of the screen.
//!
//! Closing plays on the same layer with a picture of the window. It is the opening backwards, or it
//! turns to liquid from where it
//! was clicked and falls into drops that shrink to nothing, or is pulled away like a silk cloth
//! through that place, or folds up like a paper fan into the nearest
//! corner, or the window breaks where it was clicked, and its shards drift
//! apart and shrink to nothing.

#![cfg_attr(not(windows), allow(dead_code))]

mod chrome;
#[cfg(windows)]
mod desktop_picture;
mod gpu;
mod liquify;
mod paper;
mod shards;
mod silk;

use crate::app_settings::{EXPLODING, LIQUID_CHROME, LIQUIFY, PAPER, SILK};
pub use gpu::Glass;
use liquify::Liquify;
use paper::{OUTLINE, Paper};
use rune::{Cx, El, ElementShader, Pixels, ShaderSpec, el};
use shards::{SHUT, Shards, Vertex};
use silk::Silk;
use std::cell::{Cell, OnceCell};

/// The picture stays over the window it has become for a moment, then lets it through.
const COVER: f64 = 0.05;
const LEAVE: f64 = 0.12;
/// How long the finished sign waits for the interface before the window opens without it.
const PATIENCE: f64 = 1.0;
/// Frames of the unbroken picture over the window before the window goes out of sight.
const LAID: u32 = 2;
/// Seconds a sound takes from being started to being heard.
const HEARD: f64 = 0.03;

/// How long opening takes when nothing has to be waited for.
pub const OPENING: f64 = chrome::OPENS as f64 + COVER + LEAVE;

/// Seconds closing takes in a way that was picked among the choices of `Set::Closing`.
pub fn lasts(way: usize) -> f32 {
    match way {
        LIQUIFY => liquify::SECONDS,
        SILK => silk::SECONDS,
        PAPER => paper::SECONDS,
        EXPLODING => SHUT,
        LIQUID_CHROME => chrome::SECONDS / chrome::BACK,
        _ => crate::app::window_close::CLOSE,
    }
}

thread_local! {
    static SPEC: OnceCell<ShaderSpec> = const { OnceCell::new() };
}

pub fn spec() -> ShaderSpec {
    SPEC.with(|spec| {
        spec.get_or_init(|| ShaderSpec::new(include_str!("window_effects/shadow.wgsl")))
            .clone()
    })
}

/// What the layer has to do after a step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Wait,
    Play,
    /// The picture lies on the window: show the window under it.
    Land,
    Over,
    /// Closing: the picture lies on the window, so hide the window under it.
    Hide,
    /// Closing: nothing is left on screen.
    Gone,
}

#[derive(Default)]
pub struct Intro {
    /// The window's place on the layer, and a picture of it.
    window: Option<[f32; 4]>,
    ui: Option<Pixels>,
    /// The screen without the window, for the metal to reflect.
    desk: Option<Pixels>,
    /// Closing: the window in shards, if it breaks.
    shards: Option<Shards>,
    /// Closing: the window as a fan, if it folds instead of breaking.
    paper: Option<Paper>,
    /// Closing: the window as a cloth, if it is pulled away.
    silk: Option<Silk>,
    /// Closing: the window as a liquid, if it melts.
    liquid: Option<Liquify>,
    /// Counts openings and closings, so one's picture is never taken for another's.
    act: u32,
    /// Closing: whether the opening plays backwards.
    back: bool,
    /// Frames drawn in this act.
    drawn: u32,
    /// Closing: where the window was clicked, in points from its middle.
    closing: Option<[f32; 2]>,
    /// The layer's size, as last drawn.
    layer: Cell<(f32, f32)>,
    /// The window to show once the picture lies on it.
    #[cfg(windows)]
    target: Option<rune::WindowHandle>,
    /// Whether everything that draws has been made.
    drawable: bool,
    /// How many times faster than usual it plays.
    rate: f64,
    clock: f64,
    began: Option<f64>,
    /// When the sign had both been poured and got its picture of the window.
    opened: Option<f64>,
    landed: Option<f64>,
}

fn smooth(from: f32, to: f32, v: f32) -> f32 {
    let t = ((v - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Intro {
    /// Begins to open a window at this place, `rate` times as fast as usual.
    pub fn open(&mut self, window: [f32; 4], rate: f64) {
        *self = Self {
            window: Some(window),
            act: self.act + 1,
            drawable: self.drawable,
            rate,
            ..Self::default()
        };
    }

    /// Plays so many times as fast as usual.
    pub fn pace(&mut self, rate: f64) {
        self.rate = rate;
    }

    /// The window is there, at this place on the layer, and this is the screen without it.
    pub fn place(&mut self, window: [f32; 4], desk: Option<Pixels>) {
        self.window = Some(window);
        self.desk = desk;
    }

    /// The window's first frame.
    pub fn show(&mut self, ui: Pixels) {
        self.ui = Some(ui);
    }

    /// The window at `window` on the layer, which looks like `ui`, is closing in the way that
    /// was picked among the choices of `Set::Closing`.
    pub fn close(&mut self, window: [f32; 4], ui: Pixels, from: [f32; 2], way: usize) {
        let size = [window[2], window[3]];
        *self = Self {
            window: Some(window),
            ui: Some(ui),
            shards: (way == EXPLODING).then(|| Shards::new(size)),
            paper: (way == PAPER).then(|| Paper::new(from, size)),
            silk: (way == SILK).then(|| Silk::new(from, size)),
            liquid: (way == LIQUIFY).then(|| Liquify::new(from, size)),
            act: self.act + 1,
            closing: Some(from),
            back: way == LIQUID_CHROME,
            drawable: self.drawable,
            rate: self.rate,
            #[cfg(windows)]
            target: self.target.take(),
            ..Self::default()
        };
    }

    /// Seconds the window takes to go.
    fn shut(&self) -> f32 {
        lasts(if self.liquid.is_some() {
            LIQUIFY
        } else if self.silk.is_some() {
            SILK
        } else if self.paper.is_some() {
            PAPER
        } else if self.back {
            LIQUID_CHROME
        } else {
            EXPLODING
        })
    }

    fn step_closing(&mut self) -> Step {
        if self.drawn < LAID {
            return Step::Play;
        }
        match self.began {
            None => {
                self.began = Some(self.clock);
                Step::Hide
            }
            Some(began) if self.clock - began >= f64::from(self.shut()) => Step::Gone,
            Some(_) => Step::Play,
        }
    }

    pub fn step(&mut self, clock: f64) -> Step {
        let clock = clock * self.rate;
        self.clock = clock;
        if self.closing.is_some() {
            return self.step_closing();
        }
        if self.window.is_none() || !self.drawable {
            return Step::Wait;
        }
        let began = *self.began.get_or_insert(clock);
        if let Some(landed) = self.landed {
            return if clock - landed >= COVER + LEAVE {
                Step::Over
            } else {
                Step::Play
            };
        }
        let poured = began + f64::from(chrome::HOLD);
        if self.opened.is_none() && self.ui.is_some() && clock >= poured {
            self.opened = Some(clock);
        }
        let done = match self.opened {
            Some(_) => self.moment().film >= chrome::OPENS,
            // The interface takes as long to be ready however fast this plays.
            None => clock >= poured + PATIENCE * self.rate,
        };
        if done {
            self.landed = Some(clock);
            return Step::Land;
        }
        Step::Play
    }

    /// Where the film is now. It waits at the whole sign for the picture of the window.
    fn moment(&self) -> chrome::Moment {
        if self.closing.is_some() {
            let film = (chrome::SECONDS - self.closed() * chrome::BACK).max(0.0);
            return chrome::Moment {
                film,
                sway: film,
                sooner: 0.0,
            };
        }
        let sway = self.began.map_or(0.0, |began| (self.clock - began) as f32);
        let film = match self.opened {
            Some(opened) => (chrome::HOLD + (self.clock - opened) as f32).min(chrome::OPENS),
            None => sway.min(chrome::HOLD),
        };
        chrome::Moment {
            film,
            sway,
            sooner: chrome::SOONER,
        }
    }

    /// Whether to start the sound, for it to be heard at `chrome::SOUND`.
    fn sounds(&self) -> bool {
        let heard = f64::from(self.moment().film) + HEARD * self.rate;
        self.closing.is_none() && self.began.is_some() && heard >= f64::from(chrome::SOUND)
    }

    /// Seconds since the window began to close.
    fn closed(&self) -> f32 {
        self.began.map_or(0.0, |began| (self.clock - began) as f32)
    }

    fn flying(&self) -> bool {
        let still = match self.closing {
            Some(_) => self.closed() >= self.shut(),
            None => self.began.is_none() || self.moment().film >= chrome::OPENS,
        };
        let any = self.closing.is_none()
            || self.back
            || self.shards.is_some()
            || self.paper.is_some()
            || self.silk.is_some()
            || self.liquid.is_some();
        any && !still
    }

    /// The shards or the pleats now, once there are any.
    fn corners(&self) -> Option<Vec<Vertex>> {
        let ([x, y, w, h], size) = (self.window?, self.layer.get());
        let at = [x + w / 2.0, y + h / 2.0];
        if let Some(paper) = &self.paper {
            let t = self.closed();
            return (t < paper::SECONDS).then(|| paper.at(t, at, [size.0, size.1]));
        }
        let (shards, from, t) = (self.shards.as_ref()?, self.closing?, self.closed());
        (t < SHUT).then(|| shards.closing(t, from, at, [size.0, size.1]))
    }

    /// What `chrome.wgsl` reads, if there is metal now, for a layer with this many pixels in a point.
    fn metal(&self, scale: f32) -> Option<[f32; chrome::LOOK]> {
        let window = self.window?;
        let here = match self.closing {
            Some(_) => self.back && self.closed() < self.shut(),
            None => self.began.is_some(),
        };
        let layer = self.layer.get();
        let place = chrome::Place {
            window,
            layer: [layer.0, layer.1],
            scale,
            alpha: self.alpha(),
            // The window has a shadow of its own until it is hidden under its picture.
            shadow: self.began.is_some(),
            desk: self.desk.is_some(),
        };
        here.then(|| chrome::look(self.moment(), &place))
    }

    /// What `silk.wgsl` reads, if the window is a cloth now, for a layer with this many pixels in a
    /// point.
    fn cloth(&self, scale: f32) -> Option<[f32; silk::LOOK]> {
        let [x, y, w, h] = self.window?;
        let t = self.closed();
        let silk = self.silk.as_ref().filter(|_| t < silk::SECONDS)?;
        // The window has a shadow of its own until it is hidden under its picture.
        let shadow = self.began.is_some();
        Some(silk.look(t, [x + w / 2.0, y + h / 2.0], scale, shadow))
    }

    /// What `liquify.wgsl` reads, if the window is a liquid now, for a layer with this many pixels in
    /// a point.
    fn liquid(&self, scale: f32) -> Option<([f32; liquify::LOOK], [f32; liquify::ROOM])> {
        let [x, y, w, h] = self.window?;
        let t = self.closed();
        let liquid = self.liquid.as_ref().filter(|_| t < liquify::SECONDS)?;
        let shadow = self.began.is_some();
        let look = liquid.look(t, [x + w / 2.0, y + h / 2.0], scale, shadow);
        Some((look, liquid.drops(t)))
    }

    /// The outline of the folding window on the layer, and how strong a shadow it casts: none while
    /// the window itself is still there under its picture, with its own.
    fn outline(&self) -> Option<([[f32; 2]; OUTLINE], f32)> {
        let [x, y, w, h] = self.window?;
        let at = [x + w / 2.0, y + h / 2.0];
        let (outline, shadow) = self.paper.as_ref()?.outline(self.closed(), at);
        Some((outline, if self.began.is_some() { shadow } else { 0.0 }))
    }

    fn alpha(&self) -> f32 {
        self.landed.map_or(1.0, |landed| {
            (1.0 - (self.clock - landed - COVER) / LEAVE).clamp(0.0, 1.0) as f32
        })
    }
}

pub fn view(intro: &Intro, cx: &mut Cx<Intro>) -> El {
    intro.layer.set(cx.window_size());
    // The others' shadows follow their outlines, in shaders of their own.
    let shadow = intro.shards.is_some().then(|| {
        let shader = ElementShader::new(spec())
            .hide_while_compiling()
            .uniform_vec4(intro.window.unwrap_or([0.0, 0.0, 1.0, 1.0]))
            // On its way out.
            .uniform_vec4([1.0 - smooth(0.0, 0.20, intro.closed()), 0.0, 0.0, 0.0]);
        el().absolute(0.0, 0.0).w_full().h_full().shader(shader)
    });
    el().w_full().h_full().children(shadow)
}

#[cfg(windows)]
pub use win::{closing, created, layer, ready};

#[cfg(windows)]
mod win {
    use super::{Glass, Intro, OPENING, Step, desktop_picture, lasts, spec, view};
    use crate::app_settings::{LIQUID_CHROME, Set};
    use crate::canvas::Canvas;
    use crate::interface::motion;
    use crate::app::window_close;
    use crate::audio::app_sounds;
    use rune::{
        AppHandle, DisplayTarget, NativeDisplayId, OverlayHandle, OverlayInput, OverlayLevel,
        OverlayOptions, OverlayPlacement, OverlaySpec, Tx, WindowHandle,
    };
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    static CREATED: AtomicBool = AtomicBool::new(false);
    const CLIENT_AREA_ANIMATION: u32 = 0x1042;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn SystemParametersInfoW(what: u32, n: u32, out: *mut c_void, flags: u32) -> i32;
    }

    /// Whether the system wants animations.
    fn animated() -> bool {
        let mut on = 0i32;
        // SAFETY: writes one BOOL.
        let read =
            unsafe { SystemParametersInfoW(CLIENT_AREA_ANIMATION, 0, (&raw mut on).cast(), 0) };
        read != 0 && on != 0
    }

    /// The see-through layer over the main screen. Clicks fall through it.
    pub fn layer() -> OverlaySpec<Intro> {
        OverlaySpec::new("intro", (1.0, 1.0), view)
            .options(OverlayOptions {
                placement: Some(OverlayPlacement::FullScreen),
                level: OverlayLevel::AboveOverlays,
                input: OverlayInput::None,
                ..OverlayOptions::default()
            })
            .prewarm_shaders([spec()])
            .compositor(Glass::default())
            .release_gpu_when_hidden()
            .poll(poll)
    }

    fn poll(intro: &mut Intro, clock: f64, tx: &mut Tx) -> bool {
        let step = intro.step(clock);
        if intro.sounds() {
            app_sounds::open();
        }
        match step {
            // Asleep before it is needed and once it is over.
            Step::Wait if intro.window.is_none() => return false,
            Step::Wait => tx.wake_after(Duration::from_millis(4)),
            Step::Play => tx.wake_after(Duration::ZERO),
            Step::Land => {
                if let Some(window) = &intro.target {
                    reveal(window);
                }
                tx.wake_after(Duration::ZERO);
            }
            Step::Over => {
                intro.window = None;
                intro.ui = None;
                intro.desk = None;
                tx.close_window();
            }
            // Too late: the window is collapsing already.
            Step::Hide if !window_close::claim() => {
                intro.shards = None;
                intro.paper = None;
                intro.silk = None;
                intro.liquid = None;
                intro.back = false;
                intro.desk = None;
                intro.target = None;
                tx.close_window();
            }
            Step::Hide => {
                if let Some(window) = &intro.target {
                    window.set_concealed(true);
                }
                tx.wake_after(Duration::ZERO);
            }
            Step::Gone => {
                if let Some(window) = intro.target.take() {
                    window.close();
                }
                intro.desk = None;
                tx.close_window();
            }
        }
        true
    }

    fn reveal(window: &WindowHandle) {
        // The window may open without the metal.
        app_sounds::open();
        if window.is_concealed() {
            window.set_concealed(false);
            window.focus();
        }
    }

    /// The window exists but has not been seen: keeps it out of sight and pours the metal in
    /// the middle of it. The layer covers the main screen only, so elsewhere the window just opens.
    pub fn created(window: &WindowHandle, layer: &OverlayHandle<Intro>) {
        if !CREATED.swap(true, Ordering::AcqRel) && !begin(window, layer) {
            app_sounds::open();
        }
    }

    /// Returns false if the window opens without the metal.
    fn begin(window: &WindowHandle, layer: &OverlayHandle<Intro>) -> bool {
        let reduced = motion::overruled().unwrap_or_else(|| !animated());
        if reduced || !motion::moves(Set::Startup) {
            return false;
        }
        let Some((client, screen)) = window_close::hwnd(window).and_then(window_close::place) else {
            return false;
        };
        if screen.monitor[..2] != [0, 0] || !window.set_concealed(true) {
            return false;
        }
        let scale = window.scale().unwrap_or(1.0) as f32;
        let [left, top, right, bottom] = client.map(|v| v as f32 / scale);
        let (target, rate, layer) = (window.clone(), motion::rate(), layer.clone());
        // Beside the window, which goes on getting ready.
        std::thread::spawn(move || {
            // Before the layer is there, or it would be in it.
            let desk = desktop_picture::screen(screen.monitor);
            layer.update(move |intro, _| {
                intro.target = Some(target);
                intro.rate = rate;
                intro.place([left, top, right - left, bottom - top], desk);
            });
            layer.show();
        });
        true
    }

    /// Waits for the shaders of the paper and the glass, or the metal would become a picture
    /// without them, and takes it.
    fn picture(app: AppHandle<Canvas>, layer: OverlayHandle<Intro>, tries: u32) {
        let again = app.clone();
        app.update(move |canvas, tx| {
            if !canvas.painted() {
                // Never captures early: that would hold this thread, and the metal with it, until
                // the shaders are there. Without a picture the window opens plainly.
                if tries > 0 {
                    std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_millis(8));
                        picture(again, layer, tries - 1);
                    });
                }
                return;
            }
            tx.capture_subtree("root", move |_: &mut Canvas, picture, _| {
                if let Ok(picture) = picture {
                    layer.update(move |intro, _| intro.show(picture));
                }
            });
        });
    }

    /// Takes the window away on the screen it is on, from where the pointer is on it, in one of the
    /// ways that need a picture of it, and closes it. Returns false if it cannot.
    pub fn closing(
        window: &WindowHandle,
        pointer: Option<[f32; 2]>,
        tx: &mut Tx,
        layer: &OverlayHandle<Intro>,
        rate: f64,
        way: usize,
    ) -> bool {
        let Some(id) = window_close::hwnd(window) else {
            return false;
        };
        let Some((client, screen)) = window_close::place(id) else {
            return false;
        };
        let scale = window.scale().unwrap_or(1.0) as f32;
        let at = |v: i32, i: usize| (v - screen.monitor[i]) as f32 / scale;
        let [x, y] = [at(client[0], 0), at(client[1], 1)];
        let [w, h] = [at(client[2], 0) - x, at(client[3], 1) - y];
        // Without the pointer up there it was a key or the taskbar: the close button stands in.
        let [px, py] = pointer.unwrap_or([w - 23.0, 18.0]);
        let from = [px - w / 2.0, py - h / 2.0];
        layer.set_display(DisplayTarget::Native(NativeDisplayId::Windows(
            screen.handle,
        )));
        let desk = (way == LIQUID_CHROME)
            .then(|| std::thread::spawn(move || desktop_picture::behind(id, screen.monitor)));
        let (target, shown) = (window.clone(), layer.clone());
        tx.capture_subtree("root", move |_: &mut Canvas, picture, _| {
            // Without a picture the window collapses instead, below.
            let Ok(picture) = picture else { return };
            // Taken before the layer is there, or it would be in it.
            let desk = desk.and_then(|taken| taken.join().ok().flatten());
            shown.update(move |intro, tx| {
                intro.target = Some(target);
                intro.rate = rate;
                intro.close([x, y, w, h], picture, from, way);
                intro.desk = desk;
                tx.wake_after(Duration::ZERO);
            });
            shown.show();
        });
        // Whatever becomes of the layer, a closed window must close.
        let (window, layer) = (window.clone(), layer.clone());
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(1200));
            if window_close::claim() {
                // The picture never made it to the screen.
                layer.hide();
                return window_close::collapse(window, id, rate);
            }
            std::thread::sleep(Duration::from_secs_f32(lasts(way) + 1.0).div_f64(rate.min(1.0)));
            window.close();
        });
        true
    }

    /// The first frame is drawn: hands a picture of it to the layer.
    pub fn ready(window: &WindowHandle, app: &AppHandle<Canvas>, layer: &OverlayHandle<Intro>) {
        if !window.is_concealed() {
            return;
        }
        picture(app.clone(), layer.clone(), 600);
        // Whatever becomes of the layer, the window must not stay hidden.
        let (window, app) = (window.clone(), app.clone());
        let patience = Duration::from_secs_f64(OPENING + 2.7).div_f64(motion::rate().min(1.0));
        std::thread::spawn(move || {
            std::thread::sleep(patience);
            app.update(move |_, _| {
                // Hidden on purpose once it is closing.
                if !window_close::is_closing() {
                    reveal(&window);
                }
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOW: [f32; 4] = [360.0, 140.0, 1200.0, 800.0];

    const FILM: f64 = chrome::OPENS as f64;
    const HOLD: f64 = chrome::HOLD as f64;

    fn started() -> Intro {
        let mut intro = Intro {
            rate: 1.0,
            drawable: true,
            ..Intro::default()
        };
        intro.place(WINDOW, None);
        intro
    }

    #[test]
    fn the_sign_waits_for_the_interface_then_opens_and_leaves() {
        assert_eq!(Intro::default().step(0.0), Step::Wait);
        let mut intro = started();
        assert_eq!(intro.step(1.0), Step::Play);
        assert_eq!(intro.step(1.5 + HOLD), Step::Play);
        let held = intro.moment();
        assert!(intro.opened.is_none() && held.film == chrome::HOLD);
        assert!(held.sway > held.film, "the metal goes on swaying");
        intro.show(Pixels::new());
        let from = 1.6 + HOLD;
        assert_eq!(intro.step(from), Step::Play);
        assert_eq!(intro.moment().film, chrome::HOLD, "it goes on from there");
        let landed = from + FILM - HOLD + 0.001;
        assert_eq!(intro.step(landed), Step::Land);
        assert_eq!((intro.alpha(), intro.moment().film), (1.0, chrome::OPENS));
        assert!(!intro.flying(), "it lies still");
        assert_eq!(intro.step(landed + COVER), Step::Play);
        assert_eq!(intro.step(landed + COVER + LEAVE + 0.01), Step::Over);
        assert_eq!(intro.alpha(), 0.0);
    }

    #[test]
    fn the_sound_starts_with_the_film_and_never_while_closing() {
        let mut intro = started();
        intro.drawable = false;
        intro.step(0.0);
        assert!(!intro.sounds(), "nothing is to be seen yet");
        intro.drawable = true;
        intro.step(0.1);
        assert!(intro.sounds());
        intro.close(WINDOW, Pixels::new(), [0.0; 2], LIQUID_CHROME);
        assert!(!intro.sounds());
    }

    #[test]
    fn the_film_goes_backwards_from_the_window_to_nothing() {
        let mut intro = started();
        intro.close(WINDOW, Pixels::new(), [0.0; 2], LIQUID_CHROME);
        assert_eq!(intro.step(5.0), Step::Play);
        assert_eq!(intro.moment().film, chrome::SECONDS);
        let shadow = |intro: &Intro| intro.metal(1.0).map(|look| look[13]);
        assert_eq!(shadow(&intro), Some(0.0), "the window has its own");
        intro.drawn = LAID;
        assert_eq!(intro.step(5.5), Step::Hide);
        assert_eq!(shadow(&intro), Some(1.0));
        assert!(intro.flying() && intro.corners().is_none());
        assert_eq!(intro.step(6.5), Step::Play);
        assert!((intro.moment().film - (chrome::SECONDS - chrome::BACK)).abs() < 1e-3);
        let shut = f64::from(lasts(LIQUID_CHROME));
        assert_eq!(intro.step(5.5 + shut + 0.001), Step::Gone);
        assert!(!intro.flying() && intro.metal(1.0).is_none());
    }

    #[test]
    fn closing_hides_the_window_only_under_its_picture_and_leaves_nothing() {
        let mut intro = started();
        assert_eq!(intro.step(0.0), Step::Play);
        intro.close(WINDOW, Pixels::new(), [0.0; 2], EXPLODING);
        // However long the first frames take, nothing moves before they are on screen.
        assert_eq!(intro.step(5.0), Step::Play);
        assert_eq!(intro.step(5.4), Step::Play);
        assert_eq!(intro.closed(), 0.0);
        intro.drawn = LAID;
        assert_eq!(intro.step(5.5), Step::Hide);
        assert!(intro.flying() && intro.corners().is_some());
        assert_eq!(intro.step(5.5 + f64::from(SHUT) / 2.0), Step::Play);
        assert_eq!(intro.step(5.5 + f64::from(SHUT) + 0.001), Step::Gone);
        assert!(!intro.flying() && intro.corners().is_none());
    }

    #[test]
    fn a_folding_window_keeps_its_own_shadow_until_it_is_hidden() {
        let mut intro = started();
        intro.close(WINDOW, Pixels::new(), [577.0, -382.0], PAPER);
        assert_eq!(intro.step(5.0), Step::Play);
        assert_eq!(intro.outline().map(|(_, shadow)| shadow), Some(0.0));
        assert!(intro.flying() && intro.corners().is_some());
        intro.drawn = LAID;
        assert_eq!(intro.step(5.5), Step::Hide);
        assert!(intro.outline().is_some_and(|(_, shadow)| shadow > 0.99));
        let shut = f64::from(paper::SECONDS);
        assert_eq!(intro.step(5.5 + shut / 2.0), Step::Play);
        assert_eq!(intro.step(5.5 + shut + 0.001), Step::Gone);
        assert!(!intro.flying() && intro.corners().is_none());
    }

    #[test]
    fn a_cloth_lies_still_until_the_window_is_hidden_and_is_gone_at_the_end() {
        let mut intro = started();
        intro.close(WINDOW, Pixels::new(), [577.0, -382.0], SILK);
        assert_eq!(intro.step(5.0), Step::Play);
        let shadow = |intro: &Intro| intro.cloth(1.0).map(|look| look[silk::LOOK - 1]);
        assert_eq!(shadow(&intro), Some(0.0));
        intro.drawn = LAID;
        assert_eq!(intro.step(5.5), Step::Hide);
        assert_eq!(shadow(&intro), Some(1.0));
        assert!(intro.flying() && intro.corners().is_none());
        let shut = f64::from(silk::SECONDS);
        assert_eq!(intro.step(5.5 + shut / 2.0), Step::Play);
        assert_eq!(intro.step(5.5 + shut + 0.001), Step::Gone);
        assert!(!intro.flying() && intro.cloth(1.0).is_none());
    }

    #[test]
    fn a_liquid_lies_still_until_the_window_is_hidden_and_is_gone_at_the_end() {
        let mut intro = started();
        intro.close(WINDOW, Pixels::new(), [577.0, -382.0], LIQUIFY);
        assert_eq!(intro.step(5.0), Step::Play);
        let shadow = |intro: &Intro| intro.liquid(1.0).map(|(look, _)| look[liquify::LOOK - 1]);
        assert_eq!(shadow(&intro), Some(0.0));
        intro.drawn = LAID;
        assert_eq!(intro.step(5.5), Step::Hide);
        assert_eq!(shadow(&intro), Some(1.0));
        assert!(intro.flying() && intro.corners().is_none() && intro.cloth(1.0).is_none());
        let shut = f64::from(liquify::SECONDS);
        assert_eq!(intro.step(5.5 + shut / 2.0), Step::Play);
        assert_eq!(intro.step(5.5 + shut + 0.001), Step::Gone);
        assert!(!intro.flying() && intro.liquid(1.0).is_none());
    }

    #[test]
    fn the_window_opens_even_without_a_picture() {
        let mut intro = started();
        assert_eq!(intro.step(0.0), Step::Play);
        assert_eq!(intro.step(HOLD + PATIENCE + 0.001), Step::Land);
    }
}
