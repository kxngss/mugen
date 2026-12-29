//! Which part every tool, command, action, format and setting belongs to, and so shows with.

use super::YOURS;
use super::on_and_off::{NOW, open};
use crate::app_settings::Set;
use crate::app_settings::setting_list::Told;
use crate::audio::app_sounds::When;
use crate::audio::speech::Which;
use crate::commands::key_bindings::Command;
use crate::export::choices::Format;
use crate::object::data::Form;
use crate::object::shape::{self, Category};
use crate::object::{Body, Object};
use crate::pages::paper::Model;
use crate::toolbar::dock::Item;
use crate::tools::select::arrange::Action;
use crate::tools::{EraserMode, Field, Side, Source, Tool, Value};
use super::Part::*;
use super::Part;

/// Whose something is. It shows while a part of each list is on, and an empty list asks for nothing.
pub type Home = [&'static [Part]; 2];

pub const ALWAYS: Home = [&[], &[]];

pub(super) const fn of(parts: &'static [Part]) -> Home {
    [parts, &[]]
}

/// The ways to get a formula, and all that the Math tool is for.
const FORMULAS: &[Part] = &[TypedMath, HandMath, ReadMath];
pub(super) const MATH: &[Part] = &[TypedMath, HandMath, ReadMath, Graphs];
pub(super) const DATA: &[Part] = &[Tables, BarCharts, LineCharts, PieCharts, PointCharts];
const CHARTS: &[Part] = &[BarCharts, LineCharts, PieCharts, PointCharts];
/// Charts with a scale beside them.
const PLOTS: &[Part] = &[BarCharts, LineCharts, PointCharts];

/// Something that shows only while what it belongs to is on.
pub trait Owned {
    fn home(&self) -> Home;

    /// Whether it shows.
    fn allowed(&self) -> bool {
        NOW.with(|now| open(self.home(), &now.get().on))
    }
}

impl Owned for Tool {
    fn home(&self) -> Home {
        match self {
            Self::Pencil | Self::Text | Self::Eraser | Self::Select | Self::Shapes | Self::Image
            | Self::Hand => ALWAYS,
            Self::Data => of(DATA),
            Self::Math => of(MATH),
            Self::Audio => of(&[BoardSounds]),
            Self::Laser => of(&[LaserPointer]),
        }
    }
}

impl Owned for Item {
    fn home(&self) -> Home {
        match self {
            Self::Tool(tool) => tool.home(),
            Self::Mind => of(&[MindMaps]),
            Self::Undo | Self::Redo | Self::Zoom | Self::Gap(_) => ALWAYS,
        }
    }
}

impl Owned for Action {
    fn home(&self) -> Home {
        match self {
            Self::Left | Self::Center | Self::Right | Self::Top | Self::Middle | Self::Bottom
            | Self::SpreadX | Self::SpreadY => of(&[Aligning]),
            Self::Front | Self::Forward | Self::Backward | Self::Back | Self::FlipX | Self::FlipY
            | Self::Group | Self::Ungroup | Self::Lock | Self::Crop | Self::Duplicate
            | Self::Delete => ALWAYS,
            Self::LockGuests => of(&[HostJoin]),
            Self::Write => of(&[SpeechToText]),
            Self::Read => of(&[TextToSpeech]),
            Self::Link => of(&[WebLinks, PageLinks]),
            Self::CopyLook | Self::GiveLook => of(&[Part::CopyLook]),
            Self::Hide => of(&[HideMarker]),
        }
    }
}

impl Owned for Command {
    fn home(&self) -> Home {
        match self {
            Self::Pencil | Self::Text | Self::Eraser | Self::Select | Self::Shapes | Self::Image
            | Self::Hand => ALWAYS,
            Self::Audio => Tool::Audio.home(),
            Self::Data => Tool::Data.home(),
            Self::Math => Tool::Math.home(),
            Self::Laser => Tool::Laser.home(),
            // Holding it to pan is as basic as the Hand itself. Only its setting is not.
            Self::LendHand => ALWAYS,
            Self::ZoomIn | Self::ZoomOut | Self::ResetZoom | Self::Fit => ALWAYS,
            Self::SplitBeside => of(&[Part::SplitBeside]),
            Self::SplitBelow => of(&[Part::SplitBelow]),
            Self::OtherView => of(&[Part::SplitBeside, Part::SplitBelow]),
            Self::NewBoard | Self::Save | Self::SaveAs => ALWAYS,
            Self::PreviousPage | Self::NextPage | Self::Settings => ALWAYS,
            Self::Present | Self::PresentHere | Self::LeaveOut => of(&[PresentMode]),
            Self::Notes => of(&[PresentNotes]),
            Self::PageColor => of(&[PageColors]),
            Self::Palette => of(&[Part::Palette]),
            Self::Eyedropper => of(&[Part::Eyedropper]),
            Self::PreviousTool => of(&[Part::PreviousTool]),
            Self::ZoomSelection => of(&[Part::ZoomSelection]),
            Self::Minimap => of(&[Part::Minimap]),
            Self::CopyPicture => of(&[Part::CopyPicture]),
            Self::ViewBack => of(&[Part::ViewBack]),
            Self::SaveView => of(&[Part::SavedViews]),
            Self::LockZoom => of(&[Part::LockZoom]),
            Self::Ruler => of(&[Part::Ruler]),
            Self::OnTop => of(&[Part::OnTop]),
            Self::Undo | Self::Redo | Self::Copy | Self::Cut | Self::Paste | Self::SelectAll
            | Self::Duplicate | Self::Delete | Self::Edit | Self::Properties => ALWAYS,
            // A link that is there can still be followed.
            Self::OpenLink => ALWAYS,
            Self::Replace => of(&[ReplaceHere, ReplaceAll]),
            Self::CopyLook | Self::GiveLook => of(&[Part::CopyLook]),
            Self::CopyMarkdown => of(&[Part::CopyMarkdown]),
            Self::Stamp => of(&[PasteDate]),
            Self::Code => of(&[CodeBlocks]),
            Self::MindMap | Self::Fold => of(&[MindMaps]),
            Self::Hide => of(&[HideMarker]),
            Self::Link => of(&[WebLinks, PageLinks]),
            Self::NudgeLeft | Self::NudgeRight | Self::NudgeUp | Self::NudgeDown | Self::FlipX
            | Self::FlipY => ALWAYS,
            Self::Group | Self::Ungroup | Self::Lock | Self::Front | Self::Forward
            | Self::Backward | Self::Back => ALWAYS,
            Self::Keep | Self::Components => of(&[OwnComponents]),
            Self::NewLayer | Self::LayerAbove | Self::LayerBelow | Self::RenameLayer
            | Self::DuplicateLayer | Self::DeleteLayer | Self::RaiseLayer | Self::LowerLayer
            | Self::HideLayer | Self::LockLayer | Self::SoloLayer | Self::SelectLayer
            | Self::ToLayer | Self::LayersPanel => of(&[Part::LayersPanel]),
            Self::MergeDown | Self::MergePicked | Self::MergeVisible => of(&[LayerMerging]),
        }
    }
}

impl Owned for Category {
    fn home(&self) -> Home {
        match self {
            Self::Lines | Self::Arrows | Self::Basic => ALWAYS,
            Self::Polygons => of(&[Part::Polygons]),
            Self::Stars => of(&[Part::Stars]),
            Self::Flowchart => of(&[Part::Flowchart]),
            Self::Callouts => of(&[Part::Callouts]),
            Self::Brackets => of(&[Part::Brackets]),
            Self::Symbols => of(&[Part::Symbols]),
        }
    }
}

impl Owned for Model {
    fn home(&self) -> Home {
        match self {
            Self::None | Self::Dots | Self::Lines | Self::Grid => ALWAYS,
            Self::Graph | Self::Cross => of(&[GraphPaper]),
            Self::Isometric | Self::Polar => of(&[AnglePaper]),
            Self::Hexagons | Self::Pentagons => of(&[ChemistryPaper]),
            Self::Notebook | Self::Cornell | Self::Handwriting | Self::Calligraphy => {
                of(&[WritingPaper])
            }
            Self::Music => of(&[MusicPaper]),
        }
    }
}

impl Owned for Form {
    fn home(&self) -> Home {
        match self {
            Self::Table => of(&[Tables]),
            Self::Columns | Self::Bars => of(&[BarCharts]),
            Self::Line | Self::Area => of(&[LineCharts]),
            Self::Pie | Self::Donut => of(&[PieCharts]),
            Self::Scatter | Self::Radar => of(&[PointCharts]),
        }
    }
}

impl Owned for Format {
    fn home(&self) -> Home {
        match self {
            Self::Pdf | Self::Png | Self::Mugen => ALWAYS,
            Self::Excalidraw => of(&[ToExcalidraw]),
            Self::Tldraw => of(&[ToTldraw]),
            Self::Svg => of(&[ToSvg]),
            // They are read, never written.
            Self::Markdown | Self::PowerPoint => ALWAYS,
        }
    }
}

impl Owned for Set {
    fn home(&self) -> Home {
        use Set::*;
        match self {
            Language | Tooltips | TipDelay | Motion | Mute | Wheel | FirstTool | FirstSidebar
            | Remember | CrashLog => ALWAYS,
            UnsavedMark | SaveSay | SaveTo | SaveName | Leaving | Reopen | Autosave
            | AutosaveRest | AutosaveMost | AutosaveLeave | AutosavePage | AutosaveSay
            | AutosaveRetry | Older | OlderCount | OlderEvery | OlderAt | Recovery
            | RecoverWhich | RecoverRest | RecoverMost | RecoverLeave | RecoverStart
            | RecoverDays | RecoverCount => ALWAYS,
            Speed => of(&[MotionSpeed]),
            Startup | Closing | Maximize => of(&[WindowEffects]),
            InkMorph | PaperPages | PaperSettings | ThemeFade | CameraGlide | Toolbar | ToolLift
            | Tray | Sidebar | Panel | AppWindow | Tabs | MakeWay | Menus | Bars | Feedback => {
                of(&[EachMotion])
            }
            Tuck => [&[EachMotion], &[HidingBars]],
            ArrowCursor | ButtonCursor | HandCursor | PencilCursor | EraserCursor | TextCursor
            | ShapesCursor | ImageCursor => of(&[ToolPointers]),
            DataCursor => [&[ToolPointers], DATA],
            MathCursor => [&[ToolPointers], MATH],
            CursorSize => of(&[PointerSize]),
            SmallNib | NibWidth | NibContrast => of(&[BrushOutline]),
            WheelReversed | WheelSpeed | PanSpeed | PinchSpeed => of(&[WheelSpeeds]),
            SmoothBoard | SmoothMenus | SmoothFor => of(&[SmoothScroll]),
            ZoomStep | FitPadding | FitEnlarge => of(&[ZoomSteps]),
            SpaceHand | RightPans => of(&[PanWays]),
            WindowButtons | TitleLight => of(&[TitleBar]),
            NoticeSecs | BackOffer | BackDelay => of(&[BoardMessages]),
            SizeLabels => of(&[ExactPlace]),
            SolveStyle | SolveSpeed | SolvePlays | SolveWhy => of(&[SolveMath]),
            // One color for all does nothing until this is off.
            Set::ColorfulPanels => of(&[Part::ColorfulPanels, BackColor]),
            PanelColor => of(&[BackColor]),
            Backdrop | BackdropOpacity => of(&[BackPicture]),
            PagesSize => of(&[BarSizes]),
            LayersSize | Set::LayersPanel | LayersAt => of(&[Part::LayersPanel]),
            ToolbarAt | PagesAt | ButtonsAt => of(&[BarPlaces]),
            HideTools | HideAfter | FadePages | FadeTo => of(&[HidingBars]),
            HearModel | HearTongue | HearClean => of(&[SpeechToText]),
            SayVoice | SayTongue | SaySpeed => of(&[TextToSpeech]),
            AudioVolume | AudioSpeed | OneSound => of(&[BoardSounds]),
            Set::DateStyle | HourStyle => of(&[Part::DateStyle]),
            FocusFor | ShortFor | LongFor | LongAfter | PartsFlow | PartsRing => {
                of(&[PomodoroTimer])
            }
            Volume => of(&[SoundVolume]),
        }
    }
}

impl Owned for Told {
    fn home(&self) -> Home {
        match self {
            Self::Set(set) => set.home(),
            Self::BarSize | Self::BarLabels => of(&[BarSizes]),
            Self::BarItems => of(&[ArrangeBar]),
            Self::Sound(When::Opens | When::Closes) => of(&[OwnSounds]),
            Self::Model(Which::Nano | Which::Large) => of(&[SpeechToText]),
            Self::Model(Which::Voice) | Self::Sample => of(&[TextToSpeech]),
            Self::Engine => of(&[SolveMath]),
            Self::Picture => of(&[BackPicture]),
            // A command has one list of parts, so there is room for the page they are changed on.
            Self::Key(command) => [&[OwnKeys], command.home()[0]],
            Self::Leave => of(&[OwnKeys]),
            Self::Version | Self::Licenses | Self::Logs => ALWAYS,
            // The page that has all the switches.
            Self::Feature(_) | Self::Part(_) => ALWAYS,
        }
    }
}

/// The part of a setting of a tool, whatever is with the tool. `None` for one nobody placed.
pub(super) fn setting(id: &str) -> Option<&'static [Part]> {
    let (tool, name) = id.split_once('.')?;
    // What several tools have in common.
    let shared: Option<&[Part]> = match name {
        "blend" => Some(&[BlendModes]),
        _ if name.starts_with("shadow") => Some(&[Shadows]),
        "opacity" if tool != "ink" && tool != "eraser" && tool != "trace" => Some(&[Transparency]),
        _ => None,
    };
    if shared.is_some() {
        return shared;
    }
    Some(match tool {
        "ink" => match name {
            "size" | "color" | "opacity" => &[],
            "flow" | "hardness" => &[BrushFlow],
            "tip" | "roundness" | "angle" => &[BrushTip],
            "taper_in" | "taper_out" => &[BrushTaper],
            "grain" | "grain_strength" | "grain_size" => &[BrushTexture],
            "spacing" | "scatter" | "size_jitter" | "angle_jitter" | "flow_jitter" => &[BrushDabs],
            "line" | "dash" | "gap" => &[BrushDashes],
            _ => return None,
        },
        "pencil" => match name {
            "outline" | "outline_color" => &[BrushOutline],
            "smoothing" | "catch_up" => &[BrushSmoothing],
            "pressure" | "pressure_curve" | "speed" => &[BrushPressure],
            "steps" | "step" => &[BrushSteps],
            "neaten" => &[CleanShapes],
            _ => return None,
        },
        "text" => match name {
            "font" | "italic" | "underline" | "strike" | "size" | "weight" | "color" | "align"
            | "list" | "indent" => &[],
            "case" => &[LetterCase],
            "line_gap" | "letter_gap" | "paragraph_gap" => &[TextSpacing],
            "sizing" | "overflow" | "down" => &[TextBoxes],
            "angle" => &[TextRotation],
            "padding" | "fill" | "fill_color" | "fill_opacity" | "border" | "border_color"
            | "radius" => &[TextBackdrop],
            "outline" | "outline_color" => &[LetterOutlines],
            _ => return None,
        },
        "eraser" => match name {
            "size" => &[],
            "mode" => &[EraseStrokes, EraseObjects, EraseAreas],
            "region" | "reach" => &[EraseAreas],
            "outline" | "outline_color" => &[BrushOutline],
            "hardness" | "opacity" | "tip" | "roundness" | "angle" | "pressure"
            | "pressure_curve" | "smoothing" => &[EraserTip],
            "ink" | "text" | "shapes" | "images" | "data" | "math" | "audio" | "spare_locked" => {
                &[EraserFilter]
            }
            _ => return None,
        },
        "place" => &[ExactPlace],
        "select" => match name {
            "arrange" => &[],
            "region" | "combine" | "reach" => &[Lasso],
            "ink" | "text" | "shapes" | "images" | "data" | "math" | "audio" => &[SelectFilter],
            "aspect" | "turn_step" | "nudge" | "big_nudge" => &[ExactPlace],
            "snap" | "snap_sheet" | "snap_grid" | "snap_reach" | "guides" => &[Snapping],
            "handle" | "handles" | "outline" | "weight" | "accent" | "readout" => &[SelectLook],
            _ => return None,
        },
        "shapes" => match name {
            "sides" => &[Part::Polygons],
            "points" => &[Part::Stars],
            "depth" => &[Part::Stars, Part::Callouts, Part::Symbols],
            "teeth" => &[Part::Stars, Part::Symbols],
            "tail_x" | "tail_y" => &[Part::Callouts],
            "kind" | "head_length" | "shaft" | "notch" | "slant" | "peak" | "thick" | "start"
            | "sweep" | "fold" | "curl" | "radius" | "fill" | "color" | "stroke"
            | "stroke_color" | "width" | "dash" | "dash_on" | "dash_off" | "cap" | "join"
            | "head_start" | "head_end" | "head_size" | "connect" | "gap" | "bend" | "label_side"
            | "label_at" | "text_font" | "text_family" | "text_weight" | "text_italic"
            | "text_color" | "text_align" | "text_down" | "text_padding" | "center"
            | "constrain" | "close" | "then_select" => &[],
            "fill_opacity" | "stroke_opacity" => &[Transparency],
            "ramp" | "color2" | "ramp_angle" | "balance" | "spread" => &[Gradients],
            "pattern" | "pattern_color" | "pattern_back" | "pattern_gap" | "pattern_weight"
            | "pattern_angle" => &[Patterns],
            _ => return None,
        },
        "image" => match name {
            "crop_left" | "crop_right" | "crop_top" | "crop_bottom" => &[],
            "brightness" | "contrast" | "saturation" | "warmth" | "invert" | "pixels" => {
                &[PictureAdjust]
            }
            "radius" | "border" | "border_color" => &[PictureFrame],
            _ => return None,
        },
        "data" => match name {
            "kind" | "rows" | "cols" | "header_row" | "header_col" | "title" | "title_size"
            | "title_align" | "font" | "size" | "weight" | "color" | "fill" | "fill_opacity"
            | "border" | "border_color" | "radius" => &[],
            "italic" | "align" | "down" | "numbers" | "header_weight" | "header_ink"
            | "header_fill" | "header_opacity" | "lines" | "line_width" | "line_color"
            | "line_opacity" | "stripes" | "stripe_color" | "stripe_opacity" | "padding" => {
                &[Tables]
            }
            "palette" | "hue" | "own1" | "own2" | "own3" | "own4" | "own5" | "own6" | "own7"
            | "own8" | "values" | "legend" | "before" | "after" | "places" | "short" => CHARTS,
            "names" | "scale" | "grid" | "min" | "max" | "title_x" | "title_y" => PLOTS,
            "stack" => &[BarCharts, LineCharts],
            "bar" | "bar_radius" => &[BarCharts],
            "smooth" => &[LineCharts],
            "stroke" | "markers" | "marker" | "shade" | "zero" => &[LineCharts, PointCharts],
            "hole" | "start" | "percent" => &[PieCharts],
            _ => return None,
        },
        "math" => match name {
            "side" | "source" => &[],
            "size" | "style" | "color" | "face" | "align" | "line_gap" | "padding"
            | "fill_opacity" | "fill" | "border" | "border_color" | "radius" => FORMULAS,
            _ => return None,
        },
        "latex" => match name {
            "macros" => &[MathCommands],
            "preview" | "stay" | "brackets" | "symbols" | "enter" | "recent" | "size" => {
                &[TypedMath]
            }
            _ => return None,
        },
        "trace" => &[HandMath],
        "read" => &[ReadMath],
        "graph" => &[Graphs],
        "audio" | "laser" => &[],
        _ => return None,
    })
}

/// The tool a setting is one of.
fn tool_of(id: &str) -> Tool {
    match id.split('.').next().unwrap_or_default() {
        "text" => Tool::Text,
        "eraser" => Tool::Eraser,
        "place" | "select" => Tool::Select,
        "shapes" => Tool::Shapes,
        "image" => Tool::Image,
        "data" => Tool::Data,
        "math" | "latex" | "trace" | "read" | "graph" => Tool::Math,
        "audio" => Tool::Audio,
        "laser" => Tool::Laser,
        _ => Tool::Pencil,
    }
}

impl Owned for Field {
    fn home(&self) -> Home {
        [setting(self.id).unwrap_or(&[]), tool_of(self.id).home()[0]]
    }
}

/// The part of one of a setting's choices, besides that of the setting itself.
pub(super) fn choice(id: &str, value: &Value) -> Home {
    match (id, value) {
        ("eraser.mode", Value::Pick(i)) => match EraserMode::ALL.get(*i) {
            Some(EraserMode::Stroke) => of(&[EraseStrokes]),
            Some(EraserMode::Object) => of(&[EraseObjects]),
            Some(EraserMode::Area) => of(&[EraseAreas]),
            Some(EraserMode::Pixel) | None => ALWAYS,
        },
        ("shapes.fill", Value::Pick(i)) => match shape::Fill::ALL.get(*i) {
            Some(shape::Fill::Gradient) => of(&[Gradients]),
            Some(shape::Fill::Pattern) => of(&[Patterns]),
            Some(shape::Fill::None | shape::Fill::Solid) | None => ALWAYS,
        },
        ("shapes.kind", Value::Text(id)) => {
            shape::known(id).map_or(ALWAYS, |entry| entry.category.home())
        }
        ("data.kind", Value::Pick(i)) => Form::ALL.get(*i).map_or(ALWAYS, Form::home),
        ("math.side", Value::Pick(i)) => match Side::ALL.get(*i) {
            Some(Side::Typing) => of(FORMULAS),
            Some(Side::Visualization) => of(&[Graphs]),
            None => ALWAYS,
        },
        ("math.source", Value::Pick(i)) => match Source::ALL.get(*i) {
            Some(Source::Latex) => of(&[TypedMath]),
            Some(Source::Trace) => of(&[HandMath]),
            Some(Source::Select) => of(&[ReadMath]),
            None => ALWAYS,
        },
        _ => ALWAYS,
    }
}

/// Whether a setting may be given this value.
pub fn takes(field: &Field, value: &Value) -> bool {
    NOW.with(|now| open(choice(field.id, value), &now.get().on))
}

/// Whether the `i`th choice of a setting shows.
pub fn offers(field: &Field, i: usize) -> bool {
    takes(field, &Value::Pick(i))
}

/// Whether hiding a setting of a tool leaves it working: how one's own window looks is not
/// something that can surprise anybody on the board.
pub fn keeps(field: &Field) -> bool {
    is_yours(field.home())
}

fn is_yours(home: Home) -> bool {
    let first = home[0].first();
    first.is_some_and(|part| part.feature().section() == YOURS)
}

/// Whether a setting of the app is hidden, and so works as if nobody had touched it. The tool to
/// start with is also put aside while that tool is off.
pub fn sleeps(set: Set, value: f64) -> bool {
    if set == Set::FirstTool {
        let tool = Tool::ALL.get(value as usize);
        return tool.is_some_and(|tool| !tool.allowed());
    }
    let home = set.home();
    !home[0].is_empty() && !is_yours(home) && !set.allowed()
}

/// What editing an object takes. Everything else can be done to it whatever is on.
pub(super) fn editor(object: &Object) -> Home {
    match &object.body {
        Body::Data(body) => body.look.form.home(),
        Body::Math(_) => of(&[TypedMath]),
        Body::Graph(_) => of(&[Graphs]),
        Body::Audio(_) => of(&[BoardSounds]),
        Body::Text(body) if body.lang.is_some() => of(&[CodeBlocks]),
        _ if crate::tools::mind_map::is_node(object) => of(&[MindMaps]),
        _ => ALWAYS,
    }
}
