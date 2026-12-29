//! The icon that each section of a tool's settings goes by, after Lucide's.

const BRUSH: &[&str] = &["m14 4 6 6-8 8-6-6z", "M6 12c-3 1-2 6-4 8 4 1 8 0 10-2"];
const OUTLINE: &[&str] = &["M12 4a8 8 0 1 0 0 16a8 8 0 1 0 0-16"];
const SHAPE: &[&str] = &["M3 3h11v11H3z", "M15.5 10a5.5 5.5 0 1 1-5.5 5.5"];
const WAVE: &[&str] = &["M3 17c4-12 8 4 12-6 1-3 3-4 6-4"];
const PRESSURE: &[&str] = &["M12 3v12", "m7 10 5 5 5-5", "M4 21h16"];
const GRAIN: &[&str] = &["M5 5h.01M12 5h.01M19 5h.01M8.5 12h.01M15.5 12h.01M5 19h.01M12 19h.01M19 19h.01"];
const LINE: &[&str] = &["M4 20 20 4"];
const MAGNET: &[&str] = &["M6 3v9a6 6 0 0 0 12 0V3", "M6 7h4V3M14 3v4h4M10 7v5a2 2 0 0 0 4 0V7"];
const TEXT: &[&str] = &["M5 7V5h14v2", "M12 5v14", "M9 19h6"];
const LINES: &[&str] = &["M4 6h16M4 12h10M4 18h14"];
const BOX: &[&str] = &["M4 6a2 2 0 0 1 2-2h12a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2z"];
const COLOR: &[&str] = &["M12 3s7 7 7 11a7 7 0 0 1-14 0c0-4 7-11 7-11z"];
const EFFECT: &[&str] = &["m12 3 2 7 7 2-7 2-2 7-2-7-7-2 7-2z"];
const ARROW: &[&str] = &["M5 19 19 5", "M9 5h10v10"];
const SIZE: &[&str] = &["M15 4h5v5M9 20H4v-5", "m20 4-7 7M4 20l7-7"];
const SELECT: &[&str] = &["m4 4 6 16 3-7 7-3z"];
const ERASER: &[&str] = &["m7 20-4-4L14 5l6 6-9 9z", "M7 20h13", "m9 10 6 6"];
const PLAY: &[&str] = &["M7 4l13 8-13 8z"];
const GRID: &[&str] = &["M4 4h16v16H4z", "M4 12h16M12 4v16"];
const TAG: &[&str] = &["M3 3h8l10 10-8 8L3 11z", "M7.5 7.5h.01"];
/// What a section without an icon of its own gets.
const SLIDERS: &[&str] = &["M4 7h10M18 7h2M4 17h4M12 17h8", "M16 5v4M10 15v4"];

pub(super) fn of(section: &str) -> &'static [&'static str] {
    match section {
        "Brush" | "Tip" | "Head" | "Ink while writing" | "Drawing" => BRUSH,
        "Outline" => OUTLINE,
        "Shape" | "Kind" | "Sides" | "Points" | "Teeth" | "Notch" | "Peak" => SHAPE,
        "Smoothing" | "Curl" | "Sweep" | "Trace" | "Connector" => WAVE,
        "Pressure" | "Pressure and speed" => PRESSURE,
        "Texture" | "Dabs" => GRAIN,
        "Line" | "Lines" | "Taper" | "Shaft" | "Slant" | "Thickness" => LINE,
        "Snapping" => MAGNET,
        "Font" | "Letters" | "Words" | "Typing" | "Text inside" | "Title" => TEXT,
        "Paragraph" => LINES,
        "Box" | "Frame" | "Card" | "Background and border" => BOX,
        "Fill" | "Colours" | "Appearance" | "Adjust" => COLOR,
        "Effects" | "Light" | "Depth" => EFFECT,
        "Arrowheads" | "Tail across" | "Tail down" | "Start angle" => ARROW,
        "Position and size" | "Transform" | "Arrange" | "Crop" => SIZE,
        "Select" | "Selecting" | "Selects" | "Reads" | "Mode" => SELECT,
        "Eraser" | "Erases" => ERASER,
        "Playback" => PLAY,
        "Axes" | "Cells" => GRID,
        "Labels" | "Names" | "Marks" => TAG,
        _ => SLIDERS,
    }
}
