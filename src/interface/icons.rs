//! Icons of the bar and its menus, from Lucide, in a box of 24 units.

use crate::object::data::Form;
use crate::tools::data::Op;
use crate::tools::select::arrange::Action;
use crate::tools::{Side, Source, Tool};
use rune::{Color, El, LineCap, LineJoin, Shape, StrokeStyle, el};

pub type Icon = &'static [&'static str];

pub const PLUS: Icon = &["M12 5.5v13", "M5.5 12h13"];
pub const MINUS: Icon = &["M5.5 12h13"];
pub const UNDO: Icon = &["M9 14 4 9l5-5", "M4 9h10.5a5.5 5.5 0 0 1 0 11H11"];
pub const REDO: Icon = &["m15 14 5-5-5-5", "M20 9H9.5a5.5 5.5 0 0 0 0 11H13"];
pub const ZOOM: Icon = &["M19 11a8 8 0 1 1-16 0 8 8 0 0 1 16 0z", "m21 21-4.3-4.3"];
pub const COG: Icon = &[
    "M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z",
    "M15 12a3 3 0 1 1-6 0 3 3 0 0 1 6 0z",
];
pub const STAR: Icon =
    &["M12 2.6l2.9 5.9 6.5.9-4.7 4.6 1.1 6.5L12 17.4l-5.8 3.1 1.1-6.5L2.6 9.4l6.5-.9z"];
pub const EYE: Icon = &[
    "M2.06 12.35a1 1 0 0 1 0-.7 10.75 10.75 0 0 1 19.88 0 1 1 0 0 1 0 .7 10.75 10.75 0 0 1-19.88 0",
    "M15 12a3 3 0 1 1-6 0 3 3 0 0 1 6 0z",
];
pub const EYE_OFF: Icon = &[
    "M2.06 12.35a1 1 0 0 1 0-.7 10.75 10.75 0 0 1 19.88 0 1 1 0 0 1 0 .7 10.75 10.75 0 0 1-19.88 0",
    "M15 12a3 3 0 1 1-6 0 3 3 0 0 1 6 0z",
    "m3 3 18 18",
];
pub const GRIP: Icon = &["M9 5h.01M9 12h.01M9 19h.01M15 5h.01M15 12h.01M15 19h.01"];
pub const BOLD: Icon = &["M6 12h9a4 4 0 0 1 0 8H7a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1h7a4 4 0 0 1 0 8"];
pub const LETTER: Icon = &["m4 20 8-16 8 16", "M7 14h10"];
pub const HIGHLIGHTER: Icon = &[
    "m9 11-6 6v3h9l3-3",
    "m22 12-4.6 4.6a2 2 0 0 1-2.8 0l-5.2-5.2a2 2 0 0 1 0-2.8L14 4",
];
/// Takes styles off again.
pub const CLEAR: Icon = &[
    "M4 7V4h16v3",
    "M5 20h6",
    "M13 4 8 20",
    "m15 15 5 5",
    "m20 15-5 5",
];
pub const LEFT: Icon = &["M3 6h18", "M3 12h12", "M3 18h15"];
pub const CENTER: Icon = &["M3 6h18", "M6 12h12", "M4.5 18h15"];
pub const RIGHT: Icon = &["M3 6h18", "M9 12h12", "M6 18h15"];
pub const SLASH: Icon = &["M5 19 19 5"];
pub const SEPARATOR: Icon = &["M12 4v16"];
pub const PICTURE: &[&str] = &[
    "M5 4h14a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2z",
    "M8.5 8a1.5 1.5 0 1 0 0 3 1.5 1.5 0 1 0 0-3zM21 15l-4.5-4.5L7 20",
];
pub const SEARCH: Icon = ZOOM;
pub const PAGE: Icon = &["M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8zM14 2v6h6"];
pub const LINK: Icon = &[
    "M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71",
    "M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71",
];
pub const UNLINK: Icon = &[
    "m18.84 12.25 1.72-1.71a5 5 0 0 0-7.07-7.07l-1.72 1.71",
    "m5.17 11.75-1.71 1.71a5 5 0 0 0 7.07 7.07l1.71-1.71",
    "M8 2v3M2 8h3M16 19v3M19 16h3",
];
/// An arrow out of a box.
pub const OPEN: Icon = &[
    "M15 3h6v6M10 14 21 3",
    "M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6",
];

/// The icon of a setting that shows as one.
pub fn mark(id: &str) -> Icon {
    match id {
        "text.italic" => &["M19 4h-9", "M14 20H5", "M15 4 9 20"],
        "text.underline" => &["M6 4v6a6 6 0 0 0 12 0V4", "M4 20h16"],
        "text.strike" => &[
            "M16 4H9a3 3 0 0 0-2.83 4",
            "M14 12a4 4 0 0 1 0 8H6",
            "M4 12h16",
        ],
        _ => &[],
    }
}

/// The kinds of tables and charts.
pub fn form(form: Form) -> Icon {
    match form {
        Form::Table => &[
            "M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z",
            "M3 9h18",
            "M3 15h18",
            "M12 3v18",
        ],
        Form::Columns => &[
            "M3 3v16a2 2 0 0 0 2 2h16",
            "M18 17V9",
            "M13 17V5",
            "M8 17v-3",
        ],
        Form::Bars => &["M3 3v16a2 2 0 0 0 2 2h16", "M7 16h8", "M7 11h12", "M7 6h3"],
        Form::Line => &["M3 3v16a2 2 0 0 0 2 2h16", "m19 9-5 5-4-4-3 3"],
        Form::Area => &[
            "M3 3v16a2 2 0 0 0 2 2h16",
            "M7 11.2a.5.5 0 0 1 .15-.35l2-2a.5.5 0 0 1 .7 0l3.3 3.3a.5.5 0 0 0 .7 0l4.3-4.3a.5.5 0 0 1 .85.35V16a1 1 0 0 1-1 1H8a1 1 0 0 1-1-1z",
        ],
        Form::Pie => &[
            "M21 12c.55 0 1-.45.95-1a10 10 0 0 0-8.95-8.95c-.55-.05-1 .4-1 .95v8a1 1 0 0 0 1 1z",
            "M21.2 15.9A10 10 0 1 1 8 2.83",
        ],
        Form::Donut => &[
            "M22 12a10 10 0 1 1-20 0 10 10 0 0 1 20 0z",
            "M16 12a4 4 0 1 1-8 0 4 4 0 0 1 8 0z",
            "M12 2v6",
            "m15.5 14 5.2 3",
        ],
        Form::Scatter => &[
            "M3 3v16a2 2 0 0 0 2 2h16",
            "M8 14.5h.01",
            "M11.5 9.5h.01",
            "M14.5 14h.01",
            "M18.5 6.5h.01",
            "M18 11h.01",
        ],
        Form::Radar => &[
            "M12 2.5 21.5 9.4 17.9 20.5H6.1L2.5 9.4z",
            "M12 8l5 3.2-1.8 5.3H8.5L6.5 10.8z",
        ],
    }
}

/// What can be done to rows and columns.
pub fn op(op: Op) -> Icon {
    match op {
        Op::RowAbove => &["M4 14h16v6H4z", "M12 3v7", "M8.5 6.5h7"],
        Op::RowBelow => &["M4 4h16v6H4z", "M12 14v7", "M8.5 17.5h7"],
        Op::RowGone => &["M4 14h16v6H4z", "m9.5 4 5 5", "m14.5 4-5 5"],
        Op::ColLeft => &["M14 4h6v16h-6z", "M3 12h7", "M6.5 8.5v7"],
        Op::ColRight => &["M4 4h6v16H4z", "M14 12h7", "M17.5 8.5v7"],
        Op::ColGone => &["M4 4h6v16H4z", "m15 9.5 5 5", "m20 9.5-5 5"],
        Op::Rising => &[
            "m3 8 4-4 4 4",
            "M7 4v16",
            "M11 12h4",
            "M11 16h7",
            "M11 20h10",
        ],
        Op::Falling => &[
            "m3 16 4 4 4-4",
            "M7 20V4",
            "M11 4h10",
            "M11 8h7",
            "M11 12h4",
        ],
        Op::Turn => &[
            "m17 2 4 4-4 4",
            "M3 11v-1a4 4 0 0 1 4-4h14",
            "m7 22-4-4 4-4",
            "M21 13v1a4 4 0 0 1-4 4H3",
        ],
    }
}

/// A curve between its axes.
pub const GRAPH: Icon = &[
    "M3 3v16a2 2 0 0 0 2 2h16",
    "M7 16c.5-2 1.5-7 4-7 2 0 2 3 4 3 2.5 0 4.5-5 5-7",
];

/// The two sides of the Math tool.
pub fn side(side: Side) -> Icon {
    match side {
        Side::Typing => tool(Tool::Math),
        Side::Visualization => GRAPH,
    }
}

/// The ways a formula comes about: typed, written by hand and marked on the board.
pub fn source(source: Source) -> Icon {
    match source {
        Source::Latex => &["m8 7-5 5 5 5", "m16 7 5 5-5 5", "M12 9v6"],
        Source::Trace => tool(Tool::Pencil),
        Source::Select => &[
            "M4 8V6a2 2 0 0 1 2-2h2M16 4h2a2 2 0 0 1 2 2v2M20 16v2a2 2 0 0 1-2 2h-2M8 20H6a2 2 0 0 1-2-2v-2",
            "M8 9.5h8M10 9.5V15M14 9.5V15",
        ],
    }
}

pub fn tool(tool: Tool) -> Icon {
    match tool {
        Tool::Pencil => &["M12 20h9", "M16.5 3.5a2.12 2.12 0 1 1 3 3L7 19l-4 1 1-4Z"],
        Tool::Text => &["M4 7V4h16v3", "M9 20h6", "M12 4v16"],
        Tool::Eraser => &[
            "m7 21-4.3-4.3c-1-1-1-2.5 0-3.4l9.6-9.6c1-1 2.5-1 3.4 0l5.6 5.6c1 1 1 2.5 0 3.4L13 21",
            "M22 21H7",
            "m5 11 9 9",
        ],
        Tool::Select => &[
            "M4.04 4.69a.5.5 0 0 1 .65-.65l16 6.5a.5.5 0 0 1-.06.95l-6.13 1.58a2 2 0 0 0-1.43 1.43l-1.58 6.13a.5.5 0 0 1-.95.06z",
        ],
        Tool::Shapes => &[
            "M8.3 10a.7.7 0 0 1-.63-1.08L11.4 3a.7.7 0 0 1 1.2-.04L16.3 8.9a.7.7 0 0 1-.57 1.1z",
            "M4 14h5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1v-5a1 1 0 0 1 1-1z",
            "M21 17.5a3.5 3.5 0 1 1-7 0 3.5 3.5 0 0 1 7 0z",
        ],
        Tool::Image => &[
            "M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z",
            "M11 9a2 2 0 1 1-4 0 2 2 0 0 1 4 0z",
            "m21 15-3.09-3.09a2 2 0 0 0-2.82 0L6 21",
        ],
        Tool::Audio => &["M3 10v4M7.5 6v12M12 3v18M16.5 7v10M21 10v4"],
        Tool::Data => form(Form::Columns),
        Tool::Math => &[
            "M9 4v16",
            "M4 7c0-1.7 1.3-3 3-3h13",
            "M18 20c-1.7 0-3-1.3-3-3V4",
        ],
        // A point of light with rays.
        Tool::Laser => &[
            "M4 20l9-9",
            "M16 5V2.5M19 8h2.5M18.1 5.9l1.8-1.8M13 5.5l-1-1.2M18.5 11l1.2 1",
            "M17.5 8a1.5 1.5 0 1 1-3 0 1.5 1.5 0 0 1 3 0z",
        ],
        // An open hand, its palm in the middle of the box.
        Tool::Hand => &[
            "M18 11V6a2 2 0 0 0-4 0M14 10V4a2 2 0 0 0-4 0v2M10 10.5V6a2 2 0 0 0-4 0v8M18 8a2 2 0 1 1 4 0v6a8 8 0 0 1-8 8h-2c-2.8 0-4.5-.86-5.99-2.34l-3.6-3.6a2 2 0 0 1 2.83-2.82L7 15",
        ],
    }
}

pub fn action(action: Action) -> Icon {
    match action {
        Action::Left => &["M2 2v20", "M6 4h16v6H6z", "M6 14h9v6H6z"],
        Action::Center => &["M12 2v2M12 10v4M12 20v2", "M3 4h18v6H3z", "M7 14h10v6H7z"],
        Action::Right => &["M22 2v20", "M2 4h16v6H2z", "M9 14h9v6H9z"],
        Action::Top => &["M2 2h20", "M4 6h6v16H4z", "M14 6h6v9h-6z"],
        Action::Middle => &["M2 12h2M10 12h4M20 12h2", "M4 3h6v18H4z", "M14 7h6v10h-6z"],
        Action::Bottom => &["M2 22h20", "M4 2h6v16H4z", "M14 9h6v9h-6z"],
        Action::SpreadX => &["M3 3v18M21 3v18", "M9 7h6v10H9z"],
        Action::SpreadY => &["M3 3h18M3 21h18", "M7 9h10v6H7z"],
        Action::Front => &[
            "M8 8h8v8H8z",
            "M4 10a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2",
            "M14 20a2 2 0 0 0 2 2h4a2 2 0 0 0 2-2v-4a2 2 0 0 0-2-2",
        ],
        Action::Forward => &["m5 12 7-7 7 7", "M12 19V5"],
        Action::Backward => &["m19 12-7 7-7-7", "M12 5v14"],
        Action::Back => &[
            "M14 14h8v8h-8z",
            "M2 2h8v8H2z",
            "M7 14v1a2 2 0 0 0 2 2h1",
            "M14 7h1a2 2 0 0 1 2 2v1",
        ],
        Action::FlipX => &[
            "m3 7 5 5-5 5V7",
            "m21 7-5 5 5 5V7",
            "M12 20v2M12 14v2M12 8v2M12 2v2",
        ],
        Action::FlipY => &[
            "m17 3-5 5-5-5h10",
            "m17 21-5-5-5 5h10",
            "M4 12H2M10 12H8M16 12h-2M22 12h-2",
        ],
        Action::Group => &[
            "M3 7V5a2 2 0 0 1 2-2h2M17 3h2a2 2 0 0 1 2 2v2M21 17v2a2 2 0 0 1-2 2h-2M7 21H5a2 2 0 0 1-2-2v-2",
            "M7 7h6v5H7z",
            "M11 15v2h6v-6h-1",
        ],
        Action::Ungroup => &["M3 4h8v6H3z", "M13 14h8v6h-8z"],
        Action::Link => LINK,
        // From Lucide: pipette and paintbrush.
        Action::CopyLook => &[
            "m12 9-8.41 8.41A2 2 0 0 0 3 18.83v1.34a2 2 0 0 1-.59 1.42A2 2 0 0 1 3.83 21h1.34a2 2 0 0 0 1.42-.59L15 12",
            "m18 9 .4.4a1 1 0 1 1-3 3l-3.8-3.8a1 1 0 1 1 3-3l.4.4 3.4-3.4a1 1 0 1 1 3 3z",
        ],
        Action::Hide => EYE_OFF,
        Action::GiveLook => &[
            "m14.62 9.38 6.1-6.1a1.7 1.7 0 0 1 2.4 2.4l-6.1 6.1",
            "m11 7 6 6-4.5 4.5a3 3 0 0 1-2.1.9H8l-3.5 3.1L2 19l3.1-3.5v-2.4A3 3 0 0 1 6 11z",
        ],
        Action::Lock => &[
            "M5 11h14a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-7a2 2 0 0 1 2-2z",
            "M7 11V7a5 5 0 0 1 10 0v4",
        ],
        // Lucide's shield, with a keyhole.
        Action::LockGuests => &[
            "M20 13c0 5-3.5 7.5-7.7 8.9a1 1 0 0 1-.6 0C7.5 20.5 4 18 4 13V6a1 1 0 0 1 1-1c2 0 4.5-1.2 6.2-2.7a1.2 1.2 0 0 1 1.6 0C14.5 3.8 17 5 19 5a1 1 0 0 1 1 1z",
            "M12 9.5a1 1 0 1 0 0 2 1 1 0 1 0 0-2zM12 11.5V15",
        ],
        Action::Crop => &["M6 2v14a2 2 0 0 0 2 2h14", "M18 22V8a2 2 0 0 0-2-2H2"],
        // From Lucide: captions and audio-lines.
        Action::Write => &[
            "M5 5h14a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2z",
            "M7 15h4M15 15h2M7 11h2M13 11h4",
        ],
        Action::Read => &["M2 10v3M6 6v11M10 3v18M14 8v7M18 5v13M22 10v3"],
        Action::Duplicate => &[
            "M10 8h10a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H10a2 2 0 0 1-2-2V10a2 2 0 0 1 2-2z",
            "M4 16a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2",
        ],
        Action::Delete => crate::interface::panel_controls::BIN,
    }
}

pub(crate) fn line_icon(paths: &'static [&'static str], size: f32, color: Color) -> El {
    line_icon_w(paths, size, color, 1.75)
}

/// `line_icon` with its own stroke width, in the 24 unit box.
pub(crate) fn line_icon_w(
    paths: &'static [&'static str],
    size: f32,
    color: Color,
    width: f32,
) -> El {
    let style = StrokeStyle::new()
        .with_cap(LineCap::Round)
        .with_join(LineJoin::Round);
    let shape = paths
        .iter()
        .fold(Shape::new(), |shape, d| {
            shape.stroke_svg_styled(d, width, &style, color)
        })
        .view_box(24.0, 24.0);
    el().size(size, size).shape(shape).a11y_hidden()
}
