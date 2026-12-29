//! The state of the open board, `Canvas`, and its pages. What is done with it is in the files of
//! `canvas/`, one job each.

mod board_drawing;
pub(crate) mod camera;
#[cfg(test)]
pub mod crowd_test;
mod cursors;
pub(crate) mod frame_loop;
pub mod helpers;
pub mod minimap;
mod history;
pub(crate) mod notices;
mod page_content;
mod page_list;
pub mod page_morph;
mod page_paper;
mod shared_edits;
mod split_view;
pub(crate) mod window_view;

use crate::app::features::Part::{
    self, FocusMode, LayersPanel, PomodoroTimer, PresentMode, SplitBelow, SplitBeside,
};
use crate::app::features::owners::Owned;
use crate::app::{features, window_placement};
use crate::app_settings::{self, Piece, Set};
use crate::canvas::page_morph::Morph;
use crate::file::import;
use crate::file::{self, Board};
use crate::interface::motion;
use crate::interface::theme::Theme;
use crate::interface::{self, loading_indicator};
use crate::object::ink::Stroke;
use crate::object::{self, Guard, Object};
use crate::pages::layers::{Layer, Stack};
use crate::pages::page_tint::Tint;
use crate::pages::paper::Paper;
use crate::pages::paper_presets::Presets;
use crate::pages::paper_shader::{Look, Tide};
use crate::pages::present::Talk;
use crate::pages::{find, page_settings, pages_bar};
use crate::together;
use crate::together::shared_document::Doc;
pub use crate::tools::Tool;
use crate::tools::kept_settings::Kit;
use crate::tools::{self, Work, convert_speech, data, eraser, image, math, select, shapes, text};
use crate::{export, toolbar};
use camera::{Camera, Glide, HOME};
use history::Edit;
use notices::Notice;
use page_content::Boxed;
use rune::{Color, Tx};
use std::cell::{Cell, RefCell};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DragMode {
    /// The tool has it.
    Work,
    Pan,
}

/// Each page owns its objects and camera: `screen = origin + world * zoom`.
pub struct Page {
    pub id: usize,
    pub name: String,
    pub origin: [f64; 2],
    pub zoom: f64,
    /// Everything on it, the lowest first, layer by layer.
    pub objects: Vec<Arc<Object>>,
    pub stack: Stack,
    /// Differs after every change to them, so a cached drawing is never mistaken for a later one.
    pub version: u64,
    pub paper: Paper,
    /// Its color in the pages bar.
    pub tint: Tint,
    /// What it has for presenting it.
    pub talk: Talk,
}

impl Page {
    pub fn new(id: usize, paper: Paper) -> Self {
        Self {
            id,
            name: tr!("canvas.page_id", id = id),
            origin: HOME.0,
            zoom: HOME.1,
            objects: Vec::new(),
            stack: Stack::default(),
            version: 0,
            paper,
            tint: Tint::None,
            talk: Talk::default(),
        }
    }

    /// What is on it, without what is on hidden layers.
    pub fn shown(&self) -> Vec<Arc<Object>> {
        self.stack.shown(&self.objects)
    }

    #[cfg(test)]
    pub fn strokes(&self) -> Vec<Stroke> {
        self.objects.iter().filter_map(|o| o.stroke()).collect()
    }
}

/// Asks the window for a frame, from any thread. Pictures do, once they are decoded.
pub static WAKE: std::sync::OnceLock<rune::Waker> = std::sync::OnceLock::new();
/// Mugen's window, to ask which screen it is on.
pub static WINDOW: std::sync::OnceLock<rune::WindowHandle> = std::sync::OnceLock::new();

/// The cameras of all pages and the other view, as they were before presenting.
pub struct Views {
    cameras: Vec<(usize, Camera)>,
    split: Option<split_view::Split>,
}

pub struct Canvas {
    pub images: rune::ImageCache,
    /// Pictures on their way to the page.
    pub loading: Vec<image::Loading>,
    /// The picture being cropped. `image::cropped` tells whether it still is.
    pub cropping: Option<u64>,
    /// The menu and the properties of a picture on the board.
    pub photo: image::picture_menu::Editing,
    /// What is being converted between speech and text, and the models for it.
    pub speech: convert_speech::Desk,
    /// Whether the right button went down on the board and has not moved it since.
    clicking: bool,
    /// Files are held over the board.
    dropping: bool,
    /// The stamp and the words of what was copied last.
    pub copied: (Vec<u8>, String),
    /// A picture of the page called this, on its way to the clipboard.
    pub copying: Option<(rune::Image, String)>,
    pub sidebar: crate::pages::pages_bar::Sidebar,
    /// Whether every page shows at once, over the board and its bars.
    pub overview: bool,
    /// The other view of the board, while the window has two.
    split: Option<split_view::Split>,
    /// The page settings panel, while open.
    pub settings: Option<page_settings::Panel>,
    /// The user's components and their panel, which has the place of the page settings.
    pub stock: crate::tools::components::Stock,
    /// The presentation under way, and the notes for one.
    pub stage: crate::pages::present::Stage,
    /// The window with the app's own settings, while open. Never at the same time.
    pub app_settings: Option<app_settings::window::Dialog>,
    /// How far it has come out of the menu button.
    pub app_shell: interface::dialog_frame::Shell,
    /// The window that exports the pages, while open.
    pub export: Option<export::Dialog>,
    pub export_shell: interface::dialog_frame::Fold<export::Dialog>,
    /// The window that picks a file to bring in, while open.
    pub import: Option<import::Picker>,
    pub import_shell: interface::dialog_frame::Fold<import::Picker>,
    /// The window to work on a board with others, while open.
    pub together: Option<together::Dialog>,
    pub together_shell: interface::dialog_frame::Fold<together::Dialog>,
    /// The connection to them, while there is one.
    pub session: Option<together::Session>,
    /// The user's own timer, from its start until it is stopped.
    pub pomodoro: Option<crate::app::pomodoro::Pomodoro>,
    /// What the board was after the last edit, once it has been shared.
    shared: Option<Doc>,
    pub loader: loading_indicator::Loader,
    /// The file the board is kept in.
    pub file: file::Current,
    /// Counts what was done to the board, undone and redone.
    edits: u64,
    /// Counts what was shown on the way to that.
    tries: u64,
    /// Where the window stands on the screen.
    pub stand: window_placement::Stand,
    pages: Vec<Page>,
    active: usize,
    next_id: usize,
    theme: Theme,
    /// When the theme last moved towards the page it is made for.
    tinted: Option<f64>,
    tool: Tool,
    /// The one that was picked before it.
    pub(crate) previous: Tool,
    /// Space is down, lending the Hand.
    space: bool,
    /// The key that did it, wherever it is on the keyboard.
    pub lent: Option<rune::PhysicalKeyCode>,
    drag_mode: Option<DragMode>,
    /// Ink being drawn.
    pub live: Option<Stroke>,
    /// What the pointer is doing with a tool.
    pub work: Work,
    /// The page's objects as a gesture or a control being dragged has them, until it is done.
    pub preview: Option<Vec<Arc<Object>>>,
    pub selection: Vec<u64>,
    /// Words being typed on the board.
    pub editing: Option<text::Editing>,
    /// The box a link is given in, while open.
    pub linking: Option<tools::link::Linking>,
    /// The list of languages for code.
    pub picking_code: Option<tools::code::Picking>,
    /// The light of the laser pointer.
    pub laser: tools::laser::Glow,
    /// Formulas being typed, written by hand and read.
    pub math: math::Desk,
    pub clipboard: Vec<Arc<Object>>,
    /// The object whose look was copied.
    pub manner: Option<Arc<Object>>,
    /// How often the clipboard was pasted.
    pub pasted: u32,
    /// Lines from what is dragged to what it lines up with.
    pub guides: Vec<[[f64; 2]; 2]>,
    /// The tools' settings.
    pub kit: Kit,
    /// The bar and its menus.
    pub dock: toolbar::Dock,
    /// The pointer while it is over the board.
    pub hover: Option<[f32; 2]>,
    /// Which way the last page change went in page order: 1 forward, -1 back.
    dir: f32,
    done: Vec<Edit>,
    undone: Vec<Edit>,
    glide: Option<Glide>,
    /// What the window was last told of the wheel in lists: whether it glides, and for how long.
    wheel: Option<(bool, f64)>,
    /// One page's ink on its way into another's.
    morph: Option<Morph>,
    /// The colour of the ink a morph set off from.
    morph_ink: Color,
    /// The page a morph set off from, for what is more than lines.
    morph_from: (Vec<Arc<Object>>, Camera),
    /// One page's paper on its way into another's.
    tide: Option<Tide>,
    /// The page whose settings follow a control being dragged, and what they were before.
    trying: Option<(usize, Paper)>,
    /// The same for a page's layers.
    trying_stack: Option<(usize, Stack)>,
    /// Whether only the active layer shows. A way of looking at the page, not part of it.
    solo: bool,
    /// The panel with the layers.
    pub layers: crate::pages::layers::panel::Panel,
    /// The settings new pages start with.
    template: Paper,
    pub presets: Presets,
    notice: Option<Notice>,
    /// Which features were on when it last saw to them.
    heeded: features::on_and_off::Switches,
    /// Page whose ink went out of view, and the clock when it did.
    away: Option<(usize, f64)>,
    /// Whether Back to content shows: the ink has been out of view long enough, so
    /// panning past it never flickers.
    back: bool,
    /// The pointer while it is near the top of the window, which the titlebar's light follows.
    pub glow: Option<[f32; 2]>,
    /// What is out of the way of the work.
    pub calm: crate::interface::auto_hide::Calm,
    /// The search for words on the page, while open.
    pub find: Option<find::Find>,
    pub palette: Option<crate::commands::command_palette::Palette>,
    /// Whether a picture of the page is being taken for the printer.
    pub printing: bool,
    /// The part of the board being pictured, if it is not the whole page.
    pub printing_part: Option<[f64; 4]>,
    pub aids: helpers::Aids,
    /// Whether the window was maximized, and its size, as last laid out.
    frame: Option<(bool, [f32; 2])>,
    /// Window size and reduced motion as last drawn, which key handlers cannot ask for.
    window: Cell<((f32, f32), bool)>,
    painted: Cell<bool>,
    /// The boxes around the objects, in their order, for finding what is at a point.
    boxes: RefCell<(Boxed, Arc<[[f64; 4]]>)>,
    /// Only for the board in the settings' preview: what the preview does to it.
    pub guest: Option<Guest>,
}

/// What the preview in the settings does to its board that nobody can do to the open one.
#[derive(Default)]
pub struct Guest {
    /// Its window's edges are moving.
    pub gliding: bool,
    /// Its window fills the screen.
    pub filled: bool,
    /// A bar in the hand, and how far that is from its place.
    pub carried: Option<(Piece, [f32; 2])>,
    /// An item of the toolbar in the hand, and where in the bar it is.
    pub sorted: Option<(toolbar::dock::Item, [f32; 2])>,
}

impl Default for Canvas {
    fn default() -> Self {
        let presets = Presets::open();
        app_settings::load(presets.prefs());
        Self::of(presets)
    }
}

impl Canvas {
    /// A board for the settings' preview. It goes by the settings as they are and keeps nothing.
    pub fn guest(board: file::Board) -> Self {
        let mut canvas = Self {
            guest: Some(Guest::default()),
            ..Self::of(Presets::apart())
        };
        canvas.replace(board);
        canvas
    }

    fn of(presets: Presets) -> Self {
        Self {
            images: rune::ImageCache::new(Arc::new(|| {
                if let Some(wake) = WAKE.get() {
                    wake();
                }
            })),
            loading: Vec::new(),
            cropping: None,
            photo: Default::default(),
            speech: Default::default(),
            clicking: false,
            dropping: false,
            copied: Default::default(),
            copying: None,
            sidebar: pages_bar::Sidebar::new(app_settings::on(Set::FirstSidebar)),
            overview: false,
            stock: crate::tools::components::Stock::default(),
            stage: crate::pages::present::Stage::default(),
            split: None,
            settings: None,
            app_settings: None,
            app_shell: interface::dialog_frame::Shell::read(presets.prefs()),
            export: None,
            export_shell: Default::default(),
            import: None,
            import_shell: Default::default(),
            together: None,
            together_shell: Default::default(),
            session: None,
            pomodoro: None,
            shared: None,
            loader: loading_indicator::Loader::default(),
            file: Default::default(),
            edits: 0,
            tries: 0,
            stand: Default::default(),
            pages: vec![Page::new(1, Paper::default())],
            active: 0,
            next_id: 2,
            theme: Theme::default(),
            tinted: None,
            tool: Tool::ALL[app_settings::pick(Set::FirstTool)],
            previous: Tool::ALL[app_settings::pick(Set::FirstTool)],
            space: false,
            lent: None,
            drag_mode: None,
            live: None,
            work: Work::None,
            preview: None,
            selection: Vec::new(),
            editing: None,
            linking: None,
            picking_code: None,
            laser: Default::default(),
            math: Default::default(),
            clipboard: Vec::new(),
            manner: None,
            pasted: 0,
            guides: Vec::new(),
            hover: None,
            dir: 1.0,
            done: Vec::new(),
            undone: Vec::new(),
            glide: None,
            wheel: None,
            morph: None,
            morph_ink: Color::TRANSPARENT,
            morph_from: (Vec::new(), HOME),
            tide: None,
            trying: None,
            trying_stack: None,
            solo: false,
            layers: crate::pages::layers::panel::Panel::read(presets.prefs()),
            template: Paper::default(),
            kit: Kit::read(presets.prefs()),
            dock: toolbar::Dock::read(presets.prefs()),
            presets,
            notice: None,
            heeded: features::on_and_off::now(),
            away: None,
            back: false,
            glow: None,
            calm: Default::default(),
            find: None,
            palette: None,
            printing: false,
            printing_part: None,
            aids: Default::default(),
            frame: None,
            painted: Cell::new(false),
            boxes: Default::default(),
            window: Default::default(),
            guest: None,
        }
    }
}

impl Canvas {
    /// Whether the edges of the window are moving, which the view then follows as they come.
    fn gliding(&self) -> bool {
        let guest = self.guest.as_ref();
        guest.map_or_else(crate::app::window_maximize::gliding, |guest| guest.gliding)
    }

    /// Whether the window fills the screen in a way the platform does not know of.
    fn filled(&self) -> bool {
        let guest = self.guest.as_ref();
        guest.map_or_else(crate::app::window_maximize::filled, |guest| guest.filled)
    }

    /// As last drawn.
    pub fn reduced_motion(&self) -> bool {
        self.window.get().1
    }

    /// Whether an animation of the board's own plays.
    pub fn plays(&self, set: Set) -> bool {
        !self.reduced_motion() && motion::moves(set)
    }

    pub fn page(&self) -> &Page {
        &self.pages[self.active]
    }

    /// For the board in the settings, whose pages are only shown.
    pub fn guest_pages(&mut self) -> &mut [Page] {
        &mut self.pages
    }

    pub fn pages(&self) -> &[Page] {
        &self.pages
    }

    /// Which way the last page change went in page order: 1 forward, -1 back.
    pub fn dir(&self) -> f32 {
        self.dir
    }

    pub fn active_page_id(&self) -> usize {
        self.page().id
    }

    fn page_index(&self, id: usize) -> Option<usize> {
        self.pages.iter().position(|page| page.id == id)
    }

/// Closes whatever belongs to a feature that is off by now, and takes up the settings of those
    /// that are back.
    pub fn heed(&mut self, tx: &mut Tx) {
        self.heeded = features::on_and_off::now();
        self.kit.follow();
        // What is offered may be on by now.
        if self.offered().is_some_and(|parts| parts.iter().all(|part| part.is_on())) {
            self.notice = None;
        }
        if !self.tool.allowed() {
            self.set_tool(Tool::Pencil);
        }
        let split = self.split.as_ref().map(|split| split.beside);
        if split.is_some_and(|beside| !if beside { SplitBeside } else { SplitBelow }.is_on()) {
            self.split(split == Some(true));
        }
        if self.stock.is_open() && !features::places::has("stock") {
            crate::tools::components::shut(self, tx);
        }
        if !PresentMode.is_on() {
            crate::pages::present::finish(self);
        }
        if self.stage.is_noting() && !features::places::has("notes-card") {
            crate::pages::present::shut(self, tx);
        }
        self.overview &= features::places::has("all-pages");
        if self.calm.focus && !FocusMode.is_on() {
            crate::interface::auto_hide::focus(self, false, tx);
        }
        if !PomodoroTimer.is_on() {
            self.pomodoro = None;
        }
        if let Some(find) = &mut self.find {
            find.settle();
        }
        if self.solo && !LayersPanel.is_on() {
            self.set_solo(false);
        }
        if !Part::Palette.is_on() {
            self.palette = None;
        }
    }

    /// Without the layers panel nobody could tell why nothing can be drawn, so new objects then go
    /// to a layer that shows and is free, if there is one.
    pub(crate) fn free_layer(&mut self) {
        let shut = |layer: &Layer| layer.hidden || layer.locked;
        if LayersPanel.is_on() || !shut(self.stack().active()) {
            return;
        }
        let free = self.stack().all.iter().rev().find(|layer| !shut(layer));
        if let Some(id) = free.map(|layer| layer.id) {
            self.set_layer(id);
        }
    }

    /// Whether the board is being drawn or pulled on right now.
    pub fn held(&self) -> bool {
        self.live.is_some() || self.drag_mode.is_some() || !self.work.is_none()
    }

/// Whether the pointer is dragging something on the board, or the board.
    pub fn dragging(&self) -> bool {
        self.drag_mode.is_some()
    }

/// How much has been done to the board, and shown on the way to more.
    pub fn stamp(&self) -> (u64, u64) {
        (self.edits, self.tries)
    }

    /// Whether the board shows a change that is not an edit yet, such as words being typed.
    pub fn tentative(&self) -> bool {
        let objects = self.preview.is_some() && {
            let (now, before) = (text::written(self), &self.page().objects);
            now.len() != before.len() || now.iter().zip(before).any(|(a, b)| a.rev != b.rev)
        };
        let paper = self.trying.as_ref().is_some_and(|(id, before)| {
            let page = self.pages.iter().find(|page| page.id == *id);
            page.is_some_and(|page| page.paper != *before)
        });
        let stack = self.trying_stack.as_ref().is_some_and(|(id, before)| {
            let page = self.pages.iter().find(|page| page.id == *id);
            page.is_some_and(|page| page.stack != *before)
        });
        objects || paper || stack
    }

    /// Whether something is on its way to the board that is no part of it yet.
    pub fn unfinished(&self) -> bool {
        self.live.is_some()
            || !self.loading.is_empty()
            || matches!(self.work, Work::Shape(_) | Work::Data(_) | Work::Graph(_))
            || math::latex_editor::typing(self)
    }

    /// Whether there is anything to lose on any page.
    pub fn has_content(&self) -> bool {
        self.pages.iter().any(|page| !page.objects.is_empty())
            || self.tentative()
            || self.unfinished()
    }

    /// Everything a file keeps, as it shows now.
    pub fn board(&self) -> Board {
        // Cameras are kept as in a window with one view.
        let astray = self.astray();
        let page = |(i, page): (usize, &Page)| {
            let mut camera = (page.origin, page.zoom);
            let mut objects = page.objects.clone();
            if i == self.active {
                objects = text::written(self);
                if let Some(glide) = &self.glide {
                    camera = glide.end(camera);
                }
            }
            // Whoever shares the board saves the hidden notes, not what stands in for them.
            if let Some(hidden) = together::hidden(self) {
                for object in objects.iter_mut().filter(|o| o.guard == Guard::Cover) {
                    if let Some(real) = shared_edits::uncovered(object, hidden) {
                        *object = real;
                    }
                }
            }
            Page {
                id: page.id,
                name: page.name.clone(),
                origin: [0, 1].map(|i| camera.0[i] - astray[i]),
                zoom: camera.1,
                objects,
                stack: page.stack.clone(),
                version: page.version,
                paper: page.paper,
                tint: page.tint,
                talk: page.talk.clone(),
            }
        };
        Board {
            pages: self.pages.iter().enumerate().map(page).collect(),
            active: self.active,
            next: self.next_id,
            template: self.template,
        }
    }

    /// Puts another board in the place of this one, and lets go of all that refers to the old.
    pub fn replace(&mut self, board: Board) {
        // Whoever is on the old one does not come along.
        together::leave(self);
        self.shared = None;
        math::forget(self);
        convert_speech::forget(self);
        self.cancel_work();
        self.put_down();
        self.settings = None;
        self.overview = false;
        self.split = None;
        self.sidebar.forget();
        self.layers.forget();
        self.trying = None;
        self.trying_stack = None;
        self.solo = false;
        self.loading.clear();
        crate::audio::player::forget();
        self.cropping = None;
        self.aids.forget();
        crate::tools::eyedropper::stop(self);
        self.selection.clear();
        self.done.clear();
        self.undone.clear();
        self.notice = None;
        self.glide = None;
        self.morph = None;
        self.morph_from = (Vec::new(), HOME);
        self.tide = None;
        self.away = None;
        self.back = false;
        // What was copied may still lead to pages of the board before.
        for object in &mut self.clipboard {
            *object = object.with(|o| o.relink(|link| link.repaged(|_| None)));
        }
        self.pages = board.pages;
        self.active = board.active;
        self.next_id = board.next;
        self.template = board.template;
        self.edits += 1;
    }

    /// Whether something is under way that is not an edit yet.
    fn busy(&self) -> bool {
        self.live.is_some() || !self.work.is_none() || self.preview.is_some()
    }

/// Ends whatever is under way on the board and in its bars, before something covers them.
    pub fn put_down(&mut self) {
        pages_bar::settle(self);
        self.sidebar.menu = None;
        self.layers.forget();
        self.finish_work();
        self.settle_tools();
        self.dock.close();
        self.photo = Default::default();
        math::put_down(self);
        convert_speech::put_down(self);
        self.hold_space(false);
        self.hover = None;
        self.linking = None;
        self.picking_code = None;
        self.find = None;
    }

/// The colour of finished ink, on its way between two pages' while one morphs into the other.
    fn ink_color(&self) -> Color {
        let ink = self.paper().ink(&self.theme);
        match &self.morph {
            Some(morph) => self.morph_ink.mix(ink, morph.progress()),
            None => ink,
        }
    }

    /// The current page's paper as it sits in the window.
    fn look(&self) -> Look {
        Look::new(self.paper(), &self.theme, self.camera(), self.viewport())
    }

    /// The paper mostly on screen, which may still be the one being left.
    fn showing(&self) -> Look {
        let look = self.look();
        self.tide.as_ref().map_or(look, |tide| tide.showing(look))
    }

    /// Ends whatever a tool is in the middle of, keeping what it got to, and ignores the rest of
    /// its drag.
    pub fn finish_work(&mut self) {
        if !self.work.is_none() {
            self.drag_mode = None;
        }
        if let Some(stroke) = self.live.take() {
            self.drag_mode = None;
            let id = match std::mem::take(&mut self.work) {
                Work::Pencil(state) => state.id,
                _ => object::fresh(),
            };
            self.keep(stroke, id);
        }
        match &self.work {
            Work::Erase(_) => eraser::settle(self),
            Work::Select(_) => select::settle(self),
            Work::Shape(shapes::Draft::Drag { moved: false, .. }) => self.work = Work::None,
            Work::Shape(_) => shapes::finish(self),
            Work::Data(_) => data::finish(self),
            Work::Graph(_) => math::place_graph::finish(self),
            Work::None
            | Work::Pencil(_)
            | Work::Text(_)
            | Work::Crop(_)
            | Work::Border(_)
            | Work::Audio(_)
            | Work::Area(_) => {
                self.work = Work::None;
            }
        }
        self.finish_editing();
        self.settle_objects();
    }

    /// Drops whatever a tool is in the middle of, and ignores the rest of its drag.
    pub fn cancel_work(&mut self) {
        self.drag_mode = None;
        self.work = Work::None;
        self.live = None;
        self.guides.clear();
        self.drop_objects();
    }

/// Whether the last frame waited for no shader: each was there, or had failed for good.
    pub fn painted(&self) -> bool {
        self.painted.get()
    }

    /// Where the pointer is, while it is near the window's top.
    pub fn pointer(&self) -> Option<[f32; 2]> {
        self.glow
    }

pub fn theme(&self) -> &Theme {
        &self.theme
    }

/// The tool in effect, which is the Hand while Space is held.
    pub fn tool(&self) -> Tool {
        if self.space { Tool::Hand } else { self.tool }
    }

    /// Picks a tool. It also ends a Space hold, so a lost key release can never stick.
    pub fn set_tool(&mut self, tool: Tool) {
        self.space = false;
        crate::tools::eyedropper::stop(self);
        if tool == self.tool {
            return;
        }
        // A drag under way stays with the tool that began it. The rest ends here.
        self.finish_editing();
        if matches!(self.work, Work::Shape(shapes::Draft::Points { .. })) {
            self.finish_work();
        }
        self.settle_tools();
        self.selection.clear();
        self.previous = self.tool;
        self.tool = tool;
    }

    /// Picks a tool as its button and its key do.
    pub fn pick(&mut self, tool: Tool, tx: &mut Tx) {
        self.set_tool(tool);
        if tool == Tool::Math {
            math::start(self, tx);
        }
    }

    /// The tool that is picked, whatever Space lends meanwhile.
    pub fn picked(&self) -> Tool {
        self.tool
    }

    /// The tool a gesture belongs to, whatever is picked by now.
    pub fn working_tool(&self) -> Tool {
        match self.work {
            Work::None => self.tool,
            Work::Pencil(_) => Tool::Pencil,
            Work::Text(_) => Tool::Text,
            Work::Erase(_) => Tool::Eraser,
            Work::Select(_) | Work::Crop(_) | Work::Border(_) | Work::Audio(_) => Tool::Select,
            Work::Data(_) => Tool::Data,
            Work::Shape(_) => Tool::Shapes,
            Work::Area(_) | Work::Graph(_) => Tool::Math,
        }
    }

    /// Lends the Hand while Space is held. A drag under way keeps its mode.
    pub fn hold_space(&mut self, held: bool) {
        self.space = held;
    }
}

#[cfg(test)]
mod tests;
