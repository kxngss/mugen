//! What the user chose for the whole app, listed once: every setting's name, range and usual value
//! stand in the table below, and the window, search, resets and storage all work from it. The page's
//! own settings are in `page_settings`.

mod area_face;
mod arrange_layout;
pub mod categories;
mod color;
mod features_page;
mod nav;
mod pointer_gallery;
mod preview;
mod rows;
pub mod setting_list;
mod toolbar_editor;
pub mod window;

use crate::app::window_placement::remember;
use crate::commands::key_bindings;
use crate::interface::dialog_backdrop;
pub use arrange_layout::Piece;
pub use preview::compositor::Easel;

use crate::app::{crash_log, features};
use crate::audio::{app_sounds, speech};
use crate::canvas::Canvas;
use crate::interface::pointers::Look;
use crate::interface::theme::area;
use rune::prefs::Prefs;
use rune::Color;
use std::cell::Cell;

/// An area of the settings, in the order they are listed in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Features,
    Toolbar,
    Layout,
    Interface,
    Theme,
    Cursor,
    Navigation,
    Animations,
    Saving,
    Audio,
    Clock,
    Startup,
    Shortcuts,
    About,
}

impl Tab {
    pub const ALL: [Self; 14] = [
        Self::Features,
        Self::Toolbar,
        Self::Layout,
        Self::Interface,
        Self::Theme,
        Self::Cursor,
        Self::Navigation,
        Self::Animations,
        Self::Saving,
        Self::Audio,
        Self::Clock,
        Self::Startup,
        Self::Shortcuts,
        Self::About,
    ];

    /// Those with anything in them, given the features that are on.
    pub fn shown() -> impl Iterator<Item = Self> {
        let all = Self::ALL.into_iter();
        all.filter(|tab| setting_list::Told::of(*tab).next().is_some())
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Features => "Features",
            Self::Animations => "Animations",
            Self::Cursor => "Cursor",
            Self::Navigation => "Navigation",
            Self::Interface => "Interface",
            Self::Theme => "Theme",
            Self::Toolbar => "Toolbar",
            Self::Layout => "Layout",
            Self::Saving => "Saving",
            Self::Audio => "Audio",
            Self::Clock => "Clock",
            Self::Startup => "Startup",
            Self::Shortcuts => "Shortcuts",
            Self::About => "About",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Kind {
    Switch,
    /// One of these, kept as its place among them.
    Choice(&'static [&'static str]),
    /// One of these pointers of the system's, or a drawing from `pointers`.
    Pointer(&'static [&'static str]),
    Slide {
        min: f64,
        max: f64,
        step: f64,
        unit: &'static str,
    },
    /// Any colour, kept as the number of its hex code.
    Color,
}

pub struct Entry {
    pub set: Set,
    /// Its name in the store.
    pub key: &'static str,
    pub tab: Tab,
    pub group: &'static str,
    pub name: &'static str,
    pub about: &'static str,
    pub kind: Kind,
    usual: f64,
}

const fn slide(min: f64, max: f64, step: f64, unit: &'static str) -> Kind {
    Kind::Slide {
        min,
        max,
        step,
        unit,
    }
}

impl Entry {
    /// What it is set to, in words.
    pub fn says(&self) -> String {
        self.words(get(self.set))
    }

    fn words(&self, value: f64) -> String {
        match self.kind {
            Kind::Switch if value != 0.0 => tr!("common.on").into(),
            Kind::Switch => tr!("common.off").into(),
            Kind::Choice(names) if self.set == Set::Language => names[value as usize].into(),
            Kind::Choice(names) => crate::interface::i18n::label(names[value as usize]).into(),
            Kind::Pointer(names) => match Look::of(value) {
                Some(look) => crate::interface::i18n::label(look.art().name).into(),
                None => crate::interface::i18n::label(names[value as usize]).into(),
            },
            Kind::Slide { unit, .. } => format!(
                "{value}{}{}",
                if unit.starts_with(' ') { " " } else { "" },
                crate::interface::i18n::label(unit.trim())
            ),
            Kind::Color => format!("#{:06X}", value as u32),
        }
    }
}

/// Choices of `Set::Motion`.
pub const FOLLOW: usize = 0;
pub const OFF: usize = 2;
/// Choices of `Set::Closing`. They are saved as these numbers, so a new one goes to the end.
pub const LIQUIFY: usize = 0;
pub const COLLAPSE: usize = 1;
pub const AT_ONCE: usize = 2;
pub const EXPLODING: usize = 3;
pub const PAPER: usize = 4;
pub const SILK: usize = 5;
pub const LIQUID_CHROME: usize = 6;

/// In the order of the toolbar's, whose last one is `dock::AUTO`.
const SIZES: &[&str] = &["Small", "Medium", "Large", "Auto"];
const BRUSH: &[&str] = &["Brush outline", "Crosshair", "Arrow"];
const PLAIN: &[&str] = &["Crosshair", "Arrow"];
/// In the order of `Tool::ALL`.
const TOOLS: &[&str] = &[
    "Pencil", "Text", "Eraser", "Select", "Shapes", "Image", "Data", "Hand", "Math", "Audio",
    "Laser pointer",
];
/// The pointers Mugen comes with, by their places in `pointers::ALL`. The tests have their names.
const fn ink(art: usize) -> f64 {
    Look { art, finish: 0 }.value()
}
const SILVER_PEN: f64 = Look { art: 53, finish: 3 }.value();
const ON: f64 = 1.0;
const NO: f64 = 0.0;

macro_rules! settings {
    ($($tab:ident $group:literal { $($set:ident $key:literal $name:literal $about:literal $kind:expr, $usual:expr;)* })*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Set { $($($set,)*)* }

        pub static ENTRIES: [Entry; COUNT] = [$($(Entry {
            set: Set::$set,
            key: concat!("app.", $key),
            tab: Tab::$tab,
            group: $group,
            name: $name,
            about: $about,
            kind: $kind,
            usual: $usual,
        },)*)*];

        const COUNT: usize = [$($(Set::$set,)*)*].len();
        const USUAL: [f64; COUNT] = [$($($usual,)*)*];
    };
}

settings! {
    Animations "All animations" {
        Motion "motion" "Animations" "Follow system reduces motion when Windows asks for it"
            Kind::Choice(&["Follow system", "On", "Off"]), 0.0;
        Speed "speed" "Speed" "How fast everything below moves" slide(0.25, 3.0, 0.05, "×"), 1.0;
    }
    Animations "App window" {
        Startup "motion.startup" "Startup" "Liquid metal pours into the logo and is pressed flat into the window" Kind::Switch, ON;
        Closing "motion.closing" "Closing" "How the window goes"
            Kind::Choice(&["Liquify", "Collapse", "None", "Exploding", "Paper", "Silk", "Liquid Chrome"]), LIQUID_CHROME as f64;
        Maximize "motion.maximize" "Maximize and restore" "The window glides to its new size" Kind::Switch, ON;
    }
    Animations "Pages and paper" {
        InkMorph "motion.ink" "Ink between pages" "Lines fly from one page into the next" Kind::Switch, ON;
        PaperPages "motion.paper-page" "Paper between pages" "The paper sweeps over to the next page's" Kind::Switch, ON;
        PaperSettings "motion.paper-setting" "Paper settings" "The paper eases into a changed page setting" Kind::Switch, ON;
        ThemeFade "motion.theme" "Color of the controls" "They fade over to the color of another page" Kind::Switch, ON;
        CameraGlide "motion.camera" "View" "Zoom to fit and reset zoom glide there" Kind::Switch, ON;
    }
    Animations "Toolbar" {
        Toolbar "motion.toolbar" "Toolbar" "The mark under the picked tool, and moving items" Kind::Switch, ON;
        ToolLift "motion.lift" "Tool lift" "The picked tool rises over the bar" Kind::Switch, ON;
        Tray "motion.tray" "Tool settings tray" "The toolbar opening into a tool's settings" Kind::Switch, ON;
        Tuck "motion.tuck" "Hiding the toolbar" "It slides out over its edge of the window and springs back" Kind::Switch, ON;
    }
    Animations "Sidebar and settings" {
        Sidebar "motion.sidebar" "Sidebar" "Opening, closing and reordering pages" Kind::Switch, ON;
        Panel "motion.panel" "Page settings panel" "Docking at the side" Kind::Switch, ON;
        AppWindow "motion.app-settings" "Settings window" "It grows out of the menu button, and folds back into it" Kind::Switch, ON;
        Tabs "motion.tabs" "Settings categories" "Tabs changing, and categories folding" Kind::Switch, ON;
        MakeWay "motion.make-way" "Bars behind settings" "The toolbar and pages slide away while settings are open" Kind::Switch, ON;
    }
    Animations "Menus and feedback" {
        Menus "motion.menus" "Menus" "Menus and pickers unfolding" Kind::Switch, ON;
        Bars "motion.bars" "Messages and floating bars" "Notices, and the bars beside selected words and cells" Kind::Switch, ON;
        Feedback "motion.feedback" "Hover and press" "Light under the pointer, and buttons giving way" Kind::Switch, ON;
    }
    Cursor "Pointer for each tool" {
        ArrowCursor "cursor.arrow" "Arrow" "With Select, and wherever there is nothing to press. Tools have their own" Kind::Pointer(&["Arrow"]), ink(1);
        ButtonCursor "cursor.button" "Buttons" "Over everything that can be pressed" Kind::Pointer(&["Pointing hand"]), ink(4);
        HandCursor "cursor.hand" "Hand" "Moving the board, and what can be dragged" Kind::Pointer(&["Hand"]), ink(35);
        PencilCursor "cursor.pencil" "Pencil" "The outline itself is set with the pencil" Kind::Pointer(BRUSH), SILVER_PEN;
        EraserCursor "cursor.eraser" "Eraser" "The outline itself is set with the eraser" Kind::Pointer(BRUSH), ink(54);
        TextCursor "cursor.text" "Text" "Before you start to write" Kind::Pointer(&["Text cursor", "Crosshair", "Arrow"]), ink(63);
        ShapesCursor "cursor.shapes" "Shapes" "While you place a shape" Kind::Pointer(PLAIN), ink(69);
        ImageCursor "cursor.image" "Image" "While you place a picture or a sound" Kind::Pointer(PLAIN), ink(72);
        DataCursor "cursor.data" "Data" "While you place a table" Kind::Pointer(PLAIN), ink(73);
        MathCursor "cursor.math" "Math" "While you place a formula. Handwriting has the pencil's" Kind::Pointer(PLAIN), ink(98);
    }
    Cursor "Drawn pointers" {
        CursorSize "cursor.size" "Size" "" slide(20.0, 72.0, 2.0, " pt"), 24.0;
    }
    Cursor "Brush outline" {
        SmallNib "cursor.small" "Smallest outline" "Smaller brushes show a crosshair" slide(0.0, 40.0, 1.0, " pt"), 7.0;
        NibWidth "cursor.width" "Thickness" "" slide(0.5, 4.0, 0.25, " pt"), 1.0;
        NibContrast "cursor.contrast" "Contrast" "" slide(20.0, 100.0, 5.0, "%"), 70.0;
    }
    Navigation "Mouse wheel" {
        Wheel "wheel.action" "Wheel" "Ctrl with the wheel always zooms" Kind::Choice(&["Zooms", "Pans"]), 0.0;
        WheelReversed "wheel.reversed" "Reverse direction" "" Kind::Switch, NO;
        WheelSpeed "wheel.speed" "Zoom speed" "" slide(0.25, 4.0, 0.25, "×"), 1.0;
    }
    Navigation "Smooth scrolling" {
        SmoothBoard "smooth.board" "On the board" "Zooming and panning with the mouse wheel" Kind::Switch, ON;
        SmoothMenus "smooth.menus" "In menus and panels" "Lists, page settings and this window" Kind::Switch, ON;
        SmoothFor "smooth.seconds" "Glide" "Longer is softer, shorter is quicker" slide(0.1, 0.8, 0.05, " s"), 0.25;
    }
    Navigation "Trackpad" {
        PanSpeed "pan.speed" "Pan speed" "Also for a wheel that pans" slide(0.25, 4.0, 0.25, "×"), 1.0;
        PinchSpeed "pinch.speed" "Pinch zoom speed" "" slide(0.25, 4.0, 0.25, "×"), 1.0;
    }
    Navigation "Zoom" {
        ZoomStep "zoom.step" "Zoom step" "What the zoom buttons and keys multiply by" slide(1.05, 2.0, 0.05, "×"), 1.2;
        FitPadding "fit.padding" "Room around zoom to fit" "Less in a small window" slide(0.0, 200.0, 4.0, " pt"), 64.0;
        FitEnlarge "fit.enlarge" "Zoom to fit may enlarge" "Small drawings go past 100%" Kind::Switch, NO;
    }
    Navigation "Moving the board" {
        SpaceHand "space.hand" "Space lends the Hand" "Hold it to pan with any tool" Kind::Switch, ON;
        RightPans "right.pans" "Right button pans" "Drag with it to move the board" Kind::Switch, ON;
    }
    Interface "Language" {
        Language "language" "Interface language" "Choose the language for menus and controls"
            Kind::Choice(&crate::interface::i18n::NAMES), 0.0;
    }
    Interface "Title bar" {
        WindowButtons "titlebar.buttons" "Window buttons" "" Kind::Choice(&["On hover", "Always"]), 0.0;
        TitleLight "titlebar.light" "Light under the pointer" "" Kind::Switch, ON;
    }
    Interface "Tooltips" {
        Tooltips "tips" "Tooltips" "" Kind::Switch, ON;
        TipDelay "tips.delay" "Delay" "How long the pointer rests first" slide(0.0, 2.0, 0.1, " s"), 0.6;
    }
    Interface "On the board" {
        NoticeSecs "notice.seconds" "Messages stay for" "Such as the one after deleting a page" slide(2.0, 30.0, 1.0, " s"), 6.0;
        BackOffer "back" "Back to content" "Offered when everything is out of view" Kind::Switch, ON;
        BackDelay "back.delay" "Offer it after" "" slide(0.0, 5.0, 0.25, " s"), 0.5;
        SizeLabels "sizes" "Size labels" "Measures beside the pointer while you draw or resize" Kind::Switch, ON;
    }
    Interface "Solving formulas" {
        SolveStyle "solve.style" "Method and notation" "European moves terms over the equals sign and writes 1,5. American does the same on both sides and writes 1.5"
            Kind::Choice(crate::math::solver::Style::NAMES), 0.0;
        SolveSpeed "solve.speed" "Solving speed" "How fast the steps play" slide(0.5, 3.0, 0.25, "×"), 1.0;
        SolvePlays "solve.plays" "Play by itself" "Without it, every step waits for Next" Kind::Switch, ON;
        SolveWhy "solve.why" "Show explanations" "What happens in each step, and why" Kind::Switch, ON;
    }
    Theme "Background" {
        ColorfulPanels "theme.panels" "Colorful panels" "Every settings tab, Export and Import has a color of its own" Kind::Switch, NO;
        PanelColor "theme.color" "Background color" "Settings, Export and Import all have this one" Kind::Color, area::ALIKE as f64;
        Backdrop "theme.image" "Background image" "Your own picture, or a GIF or MP4 of up to 5 seconds, behind settings, Export and Import" Kind::Switch, NO;
        BackdropOpacity "theme.image.opacity" "Image opacity" "Less lets more of the background color through" slide(5.0, 100.0, 5.0, "%"), 30.0;
    }
    Layout "Sizes" {
        PagesSize "layout.pages.size" "Pages bar size" "Auto goes by how much of the screen the window fills" Kind::Choice(SIZES), 1.0;
        LayersSize "layout.layers.size" "Layers panel size" "Auto goes by how much of the screen the window fills" Kind::Choice(SIZES), 1.0;
    }
    Layout "Layers panel" {
        LayersPanel "layout.layers" "Show the layers panel" "Hiding it only takes the panel away. The layers and the page stay as they are" Kind::Switch, ON;
        LayersAt "layout.layers.at" "Layers panel corner" "Drag it on the board to leave it anywhere else"
            Kind::Choice(&["Top left", "Top right", "Bottom left", "Bottom right"]), 3.0;
    }
    Layout "Where the bars are" {
        ToolbarAt "layout.toolbar" "Toolbar" "The edge of the window it is on" Kind::Choice(&["Bottom", "Top", "Left", "Right"]), 0.0;
        PagesAt "layout.pages" "Pages bar" "The corner it is in. Page settings open on the same side"
            Kind::Choice(&["Top left", "Top right", "Bottom left", "Bottom right"]), 0.0;
        ButtonsAt "layout.buttons" "Window buttons side" "The top corner they are in" Kind::Choice(&["Right", "Left"]), 0.0;
    }
    Layout "Out of your way" {
        HideTools "calm.tools" "Hide the toolbar" "It leaves over its edge of the window once the pointer is away from it, and comes back when you get near" Kind::Switch, NO;
        HideAfter "calm.tools.after" "Hide it after" "" slide(1.0, 15.0, 0.5, " s"), 4.0;
        FadePages "calm.pages" "Fade the pages bar and layers" "After 5 seconds of drawing on a page, until you get near it" Kind::Switch, NO;
        FadeTo "calm.pages.opacity" "Faded opacity" "" slide(25.0, 90.0, 5.0, "%"), 60.0;
    }
    Saving "Board file" {
        UnsavedMark "save.mark" "Mark unsaved changes" "A dot on the menu button while the file lacks something" Kind::Switch, ON;
        SaveSay "save.say" "Say when it is saved" "A message each time you save" Kind::Switch, ON;
        SaveTo "save.place" "New boards go to" "Where the file window starts for a board without a file"
            Kind::Choice(&["Last used folder", "Desktop", "Documents", "Downloads"]), 0.0;
        SaveName "save.name" "Name of a new board" "What the file window suggests" Kind::Choice(&["Board", "First page's name"]), 0.0;
        Leaving "save.closing" "Closing with changes" "Save asks only for a board without a file. Keep opens the board as it was, next time"
            Kind::Choice(&["Ask", "Save", "Keep for next time"]), 0.0;
        Reopen "save.reopen" "Reopen the last board" "Mugen starts with the file that was open last" Kind::Switch, NO;
    }
    Saving "Autosave" {
        Autosave "autosave" "Autosave" "Changes go to the board's file shortly after you stop. Save a new board once first" Kind::Switch, NO;
        AutosaveRest "autosave.rest" "Autosave after a pause of" "Longer is easier on the disk with large boards" slide(0.5, 30.0, 0.5, " s"), 1.5;
        AutosaveMost "autosave.most" "Autosave without a pause" "Saves while you go on working"
            Kind::Choice(&["Never", "Every minute", "Every 5 minutes", "Every 10 minutes"]), 2.0;
        AutosaveLeave "autosave.leave" "Autosave when you leave the window" "At once, as another window comes to the front" Kind::Switch, ON;
        AutosavePage "autosave.page" "Autosave when you change the page" "At once, without waiting for the pause" Kind::Switch, NO;
        AutosaveSay "autosave.say" "Say when it autosaves" "" Kind::Switch, NO;
        AutosaveRetry "autosave.retry" "Try again after" "When the file could not be written" slide(5.0, 300.0, 5.0, " s"), 30.0;
    }
    Saving "Older versions" {
        Older "older" "Keep older versions" "Saving puts the version before aside. File, Older versions shows them" Kind::Switch, NO;
        OlderCount "older.count" "Versions to keep" "The oldest one is deleted when there are more" slide(1.0, 50.0, 1.0, ""), 5.0;
        OlderEvery "older.every" "Time between versions" "At 0 every save keeps one" slide(0.0, 120.0, 5.0, " min"), 10.0;
        OlderAt "older.place" "Keep them in" "" Kind::Choice(&["Mugen's own folder", "A folder beside the board"]), 0.0;
    }
    Saving "Crash recovery" {
        Recovery "recovery" "Recovery copy" "Unsaved changes are copied to Mugen's own folder, for after a crash or a power cut" Kind::Switch, ON;
        RecoverWhich "recovery.which" "Boards to copy" "" Kind::Choice(&["All", "Only without a file"]), 0.0;
        RecoverRest "recovery.rest" "Copy after a pause of" "What came later is lost in a crash" slide(0.5, 30.0, 0.5, " s"), 3.0;
        RecoverMost "recovery.most" "Copy at the latest after" "While you go on working without a pause" slide(10.0, 600.0, 10.0, " s"), 60.0;
        RecoverLeave "recovery.leave" "Copy when you leave the window" "At once, as another window comes to the front" Kind::Switch, ON;
        RecoverStart "recovery.start" "After a crash" "What Mugen does with the copy at the next start" Kind::Choice(&["Ask", "Open it"]), 0.0;
        RecoverDays "recovery.days" "Keep copies for" "Older ones are deleted as Mugen starts" slide(1.0, 90.0, 1.0, " days"), 30.0;
        RecoverCount "recovery.count" "Copies to keep" "The oldest are deleted as Mugen starts" slide(1.0, 50.0, 1.0, ""), 10.0;
    }
    Audio "Speech to text" {
        HearModel "audio.hear" "Model" "Nano is several times faster. The large one makes fewer mistakes" Kind::Choice(&["Transcribe 2 Nano", "Transcribe 2"]), 0.0;
        HearTongue "audio.hear.language" "Spoken language" "Automatic finds it out. Pick it for recordings of a few seconds" Kind::Choice(&speech::transcribe::NAMES), 0.0;
        HearClean "audio.hear.clean" "Leave out filler words" "No “uhm”, and no words said twice by mistake" Kind::Switch, NO;
    }
    Audio "Text to speech" {
        SayVoice "audio.say.voice" "Voice" "" Kind::Choice(&speech::read_aloud::CALLED), 0.0;
        SayTongue "audio.say.language" "Language of the text" "Automatic guesses it from the words. Picking it is a little more reliable" Kind::Choice(&speech::read_aloud::NAMES), 0.0;
        SaySpeed "audio.say.speed" "Speaking speed" "How fast the voice itself talks" slide(0.7, 1.6, 0.05, "×"), 1.0;
    }
    Audio "Playback" {
        AudioVolume "audio.volume" "Volume of new audio" "Each has its own from then on" slide(0.0, 100.0, 5.0, "%"), 100.0;
        AudioSpeed "audio.speed" "Speed of new audio" "Voices keep their pitch at any speed" slide(0.25, 4.0, 0.05, "×"), 1.0;
        OneSound "audio.one" "One sound at a time" "Starting one pauses the others" Kind::Switch, ON;
    }
    Clock "Date and time" {
        DateStyle "clock.date" "Date" "" Kind::Choice(&["In words", "Day/month/year", "Month/day/year", "Year-month-day"]), 0.0;
        HourStyle "clock.hours" "Time" "" Kind::Choice(&["24-hour", "12-hour"]), 0.0;
    }
    Clock "Pomodoro timer" {
        FocusFor "pomodoro.focus" "Focus" "How long you work at a time" slide(1.0, 90.0, 1.0, " min"), 25.0;
        ShortFor "pomodoro.short" "Short break" "" slide(1.0, 30.0, 1.0, " min"), 5.0;
        LongFor "pomodoro.long" "Long break" "" slide(1.0, 60.0, 1.0, " min"), 15.0;
        LongAfter "pomodoro.rounds" "Long break after" "How many times you focus before it" slide(1.0, 10.0, 1.0, ""), 4.0;
        PartsFlow "pomodoro.flow" "Start the next part by itself" "Without it, the next part waits for you" Kind::Switch, ON;
        PartsRing "pomodoro.ring" "Ring at the end of each part" "At the volume of the opening and closing sounds" Kind::Switch, ON;
    }
    Startup "When Mugen opens" {
        FirstTool "start.tool" "Tool" "" Kind::Choice(TOOLS), 0.0;
        FirstSidebar "start.sidebar" "Open the sidebar" "" Kind::Switch, NO;
        Remember "start.window" "Remember the window" "Opens maximized, or at the size and place it was left" Kind::Switch, ON;
    }
    Startup "Sounds" {
        Mute "start.sound.mute" "Mute" "Mugen opens and closes without a sound" Kind::Switch, NO;
        Volume "start.sound.volume" "Volume" "" slide(5.0, 100.0, 5.0, "%"), 25.0;
    }
    About "Crash logs" {
        CrashLog "crash.log" "Write crash logs" "A text file that says where Mugen broke. Nothing is sent" Kind::Switch, ON;
    }
}

thread_local! {
    /// The window's thread is the only one that asks. What other threads need is handed to them.
    static NOW: Cell<[f64; COUNT]> = const { Cell::new(USUAL) };
}

impl Set {
    pub fn entry(self) -> &'static Entry {
        &ENTRIES[self as usize]
    }
}

/// What a setting is at. One that belongs to a feature that is off works as if nobody had touched
/// it, and has its own value again with the feature.
pub fn get(set: Set) -> f64 {
    let value = NOW.get()[set as usize];
    if features::owners::sleeps(set, value) {
        return set.entry().usual;
    }
    value
}

pub fn on(set: Set) -> bool {
    get(set) != 0.0
}

/// The place of what is picked among a setting's choices.
pub fn pick(set: Set) -> usize {
    get(set) as usize
}

impl Kind {
    fn takes(self, value: f64) -> bool {
        match self {
            Self::Switch => value == 0.0 || value == 1.0,
            Self::Choice(names) => {
                value.fract() == 0.0 && (0.0..names.len() as f64).contains(&value)
            }
            Self::Pointer(names) => Self::Choice(names).takes(value) || Look::of(value).is_some(),
            Self::Slide { min, max, .. } => (min..=max).contains(&value),
            Self::Color => value.fract() == 0.0 && (0.0..=f64::from(0xff_ffff)).contains(&value),
        }
    }
}

/// Paper and ink of a panel whose `own` are these, or of all of them where they are to be alike.
pub fn colors(own: [u32; 2]) -> [Color; 2] {
    if on(Set::ColorfulPanels) {
        return own.map(Color::srgb);
    }
    let paper = Color::srgb(get(Set::PanelColor) as u32);
    [paper, area::ink(paper)]
}

/// Reads everything. What is missing or makes no sense is as usual.
pub fn load(prefs: &Prefs) {
    features::on_and_off::load(prefs);
    NOW.set(std::array::from_fn(|i| {
        let entry = &ENTRIES[i];
        let mut value: Option<f64> = prefs.get(entry.key);
        if entry.set == Set::Language {
            value = value.and_then(crate::interface::i18n::place);
        }
        value
            .filter(|value| entry.kind.takes(*value))
            .unwrap_or(entry.usual)
    }));
    show(Set::Language, get(Set::Language));
    key_bindings::load(prefs);
    app_sounds::load(prefs);
    dialog_backdrop::load(prefs);
    crash_log::follow();
}

/// Shows a value without keeping it, as a slider does while it is dragged.
pub fn show(set: Set, value: f64) {
    let value = match set.entry().kind {
        // Counted from the start of the range, and without what adding steps leaves behind.
        Kind::Slide { min, max, step, .. } => {
            let value = min + ((value - min) / step).round() * step;
            ((value * 1000.0).round() / 1000.0).clamp(min, max)
        }
        _ => value,
    };
    if set.entry().kind.takes(value) {
        let mut all = NOW.get();
        all[set as usize] = if set == Set::Language {
            crate::interface::i18n::select(value as usize) as f64
        } else {
            value
        };
        NOW.set(all);
        if matches!(set, Set::Mute | Set::Volume) {
            app_sounds::follow();
        }
        if set == Set::CrashLog {
            crash_log::follow();
        }
    }
}

/// Writes a setting as it is. Only what differs from the usual is kept. It holds for this run even
/// if the disk refuses.
pub fn keep(c: &mut Canvas, set: Set) {
    let (key, value) = (set.entry().key, NOW.get()[set as usize]);
    let prefs = c.presets.prefs_mut();
    if value != set.entry().usual {
        let value = if set == Set::Language {
            crate::interface::i18n::saved(value as usize)
        } else {
            value
        };
        let _ = prefs.set(key, &value);
    } else if prefs.contains(key) {
        let _ = prefs.remove(key);
    }
    if set == Set::Remember {
        remember(c);
    }
}

pub fn put(c: &mut Canvas, set: Set, value: f64) {
    let change = |c: &mut Canvas| {
        show(set, value);
        keep(c, set);
    };
    // Where the bars go decides what is free for the page.
    if matches!(set, Set::ToolbarAt | Set::PagesAt | Set::ButtonsAt) {
        c.refit(change);
    } else {
        change(c);
    }
    if set == Set::LayersAt {
        crate::pages::layers::panel::placement::dock(c);
    }
}

/// Why a setting does nothing now, and the setting to blame.
fn why(set: Set) -> Option<(&'static str, Set)> {
    let still = pick(Set::Motion) == OFF;
    let (idle, why, blame) = match set {
        Set::Motion => return None,
        Set::TipDelay => (
            !on(Set::Tooltips),
            tr!("settings.tooltips_are_off"),
            Set::Tooltips,
        ),
        Set::BackDelay => (
            !on(Set::BackOffer),
            tr!("settings.back_to_content_is_off"),
            Set::BackOffer,
        ),
        Set::HideAfter | Set::Tuck if !(still && set == Set::Tuck) => (
            !on(Set::HideTools),
            tr!("settings.the_toolbar_never_hides"),
            Set::HideTools,
        ),
        Set::SmoothBoard | Set::SmoothMenus => {
            (still, tr!("settings.animations_are_off"), Set::Motion)
        }
        Set::SmoothFor if still => (true, tr!("settings.animations_are_off"), Set::Motion),
        Set::SmoothFor => (
            !on(Set::SmoothBoard) && !on(Set::SmoothMenus),
            tr!("settings.nothing_glides"),
            Set::SmoothBoard,
        ),
        Set::AutosaveRest
        | Set::AutosaveMost
        | Set::AutosaveLeave
        | Set::AutosavePage
        | Set::AutosaveSay
        | Set::AutosaveRetry => (
            !on(Set::Autosave),
            tr!("settings.autosave_is_off"),
            Set::Autosave,
        ),
        Set::OlderCount | Set::OlderEvery | Set::OlderAt => (
            !on(Set::Older),
            tr!("settings.no_older_versions_are_kept"),
            Set::Older,
        ),
        Set::RecoverWhich | Set::RecoverRest | Set::RecoverMost | Set::RecoverLeave => (
            !on(Set::Recovery),
            tr!("settings.there_is_no_recovery_copy"),
            Set::Recovery,
        ),
        Set::RecoverStart => (
            pick(Set::Leaving) == crate::file::recovery::KEEP,
            tr!("settings.boards_are_kept_for_next_time"),
            Set::Leaving,
        ),
        Set::PanelColor => (
            on(Set::ColorfulPanels),
            tr!("settings.every_panel_has_its_own_color"),
            Set::ColorfulPanels,
        ),
        Set::BackdropOpacity => (
            !on(Set::Backdrop),
            tr!("settings.there_is_no_background_image"),
            Set::Backdrop,
        ),
        Set::FadeTo => (
            !on(Set::FadePages),
            tr!("settings.nothing_fades"),
            Set::FadePages,
        ),
        Set::LayersAt | Set::LayersSize => {
            let hidden = !crate::pages::layers::panel::placement::shown();
            (
                hidden,
                tr!("settings.the_layers_panel_is_hidden"),
                Set::LayersPanel,
            )
        }
        Set::Volume => (on(Set::Mute), tr!("settings.the_sound_is_muted"), Set::Mute),
        Set::CursorSize => (
            ENTRIES.iter().all(|e| Look::of(get(e.set)).is_none()),
            tr!("settings.all_pointers_are_the_system_s"),
            Set::ArrowCursor,
        ),
        Set::WheelSpeed => (
            pick(Set::Wheel) != 0,
            tr!("settings.the_wheel_pans"),
            Set::Wheel,
        ),
        Set::SmallNib => (
            pick(Set::PencilCursor) != 0 && pick(Set::EraserCursor) != 0,
            tr!("settings.no_tool_has_its_outline_for_a"),
            Set::PencilCursor,
        ),
        _ => (
            still && set.entry().tab == Tab::Animations,
            tr!("settings.animations_are_off"),
            Set::Motion,
        ),
    };
    idle.then_some((why, blame))
}

/// Whether a setting does anything, given the others.
pub fn works(set: Set) -> bool {
    why(set).is_none()
}

/// Seconds the pointer rests before a tooltip shows. Turned off, it never rests that long, and the
/// words stay there for assistive technology.
pub fn tip_delay() -> f64 {
    if on(Set::Tooltips) {
        get(Set::TipDelay)
    } else {
        1e9
    }
}

/// Puts the system's own pointers on, which tests can tell apart.
#[cfg(test)]
pub fn system_pointers() {
    for entry in ENTRIES.iter() {
        if matches!(entry.kind, Kind::Pointer(_)) {
            show(entry.set, 0.0);
        }
    }
}

#[cfg(test)]
mod tests;
