//! What the menu of the cogwheel offers: every entry with its name, command, icon and what it does.

use super::Icon;
use crate::app::{features, pomodoro};
use crate::app_settings::{Tab, window};
use crate::canvas::Canvas;
use crate::commands::command_palette;
use crate::commands::key_bindings::{self, Command};
use crate::export::{self, print};
use crate::file::{import, previous_versions, recovery};
use crate::interface::panel_controls::CLOSE;
use crate::interface::{auto_hide, icons, menu_parts};
use crate::pages::{find, pages_bar};
use crate::together;
use crate::together::status_chips::{PAUSE, PLAY, SKIP, TIMER};
use crate::tools::clipboard;
use Does::{Act, Open};
use rune::Tx;

/// Lucide "columns-2" and "rows-2".
pub const BESIDE_VIEWS: [&str; 2] = [
    "M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z",
    "M12 3v18",
];
pub const BELOW_VIEWS: [&str; 2] = [
    "M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z",
    "M3 12h18",
];

const PRESENT: [Entry; 3] = [
    Entry {
        key: "menu-present-first",
        name: "From the first page",
        full: "Present from the first page",
        command: Some(Command::Present),
        icon: &crate::pages::present::ICON,
        does: Act(crate::pages::present::from_first, NEVER),
    },
    Entry {
        key: "menu-present-here",
        name: "From this page",
        full: "Present from this page",
        command: Some(Command::PresentHere),
        icon: &crate::pages::present::ICON,
        does: Act(crate::pages::present::from_here, NEVER),
    },
    Entry {
        key: "menu-notes",
        name: "Presenter notes",
        full: "Presenter notes",
        command: Some(Command::Notes),
        icon: &crate::pages::present::NOTES,
        does: Act(crate::pages::present::notes, NEVER),
    },
];

pub struct Entry {
    pub key: &'static str,
    /// What it is called among those beside it, and what it is called alone.
    pub(super) name: &'static str,
    pub full: &'static str,
    /// The shortcut that does the same.
    pub command: Option<Command>,
    pub icon: Icon,
    pub(super) does: Does,
}

impl Entry {
    /// Whether it belongs to something that is on. A group does while anything in it does.
    pub(super) fn shows(&self) -> bool {
        match self.does {
            Open(_, inside) => inside.iter().any(Self::shows),
            Act(..) => features::places::has(self.key),
        }
    }
}

/// An entry that does something, and the group at the top that leads to it.
#[derive(Clone, Copy)]
pub struct Leaf {
    pub group: &'static str,
    pub entry: &'static Entry,
}

/// Everything the menu can do, in its order, whatever is on.
pub fn leaves() -> Vec<Leaf> {
    fn into(group: &'static str, entry: &'static Entry, all: &mut Vec<Leaf>) {
        match entry.does {
            Open(_, inside) => inside.iter().for_each(|entry| into(group, entry, all)),
            Act(..) => all.push(Leaf { group, entry }),
        }
    }
    let mut all = Vec::new();
    for entry in &MENU {
        into(entry.name, entry, &mut all);
    }
    all
}

/// Does what an entry is for, unless it opens others.
pub fn act(entry: &Entry, c: &mut Canvas, tx: &mut Tx) {
    if let Act(act, _) = entry.does {
        act(c, tx);
    }
}

pub(super) enum Does {
    /// What it does, and whether there is nothing for it to do.
    Act(fn(&mut Canvas, &mut Tx), fn(&Canvas) -> bool),
    /// The key of its own menu, and what is in there.
    Open(&'static str, &'static [Entry]),
}

const NEVER: fn(&Canvas) -> bool = |_| false;
const SETTINGS: &str = "menu-settings";
const PALETTE: &str = "menu-palette";

pub(super) static MENU: [Entry; 6] = [
    Entry {
        key: "menu-file",
        name: "File",
        full: "File",
        command: None,
        icon: &FILE,
        does: Open(
            "menu-file-entries",
            &[
                Entry {
                    key: "menu-new",
                    name: "New board",
                    full: "New board",
                    command: Some(Command::NewBoard),
                    icon: &key_bindings::NEW,
                    does: Act(crate::file::new_board, NEVER),
                },
                Entry {
                    key: "menu-save",
                    name: "Save",
                    full: "Save",
                    command: Some(Command::Save),
                    icon: &key_bindings::SAVE,
                    does: Act(crate::file::save_now, NEVER),
                },
                Entry {
                    key: "menu-save-as",
                    name: "Save as",
                    full: "Save as",
                    command: Some(Command::SaveAs),
                    icon: &SAVE_AS,
                    does: Act(
                        |c, tx| crate::file::save_elsewhere(c, crate::file::Why::Asked, tx),
                        NEVER,
                    ),
                },
                Entry {
                    key: "menu-import",
                    name: "Import",
                    full: "Import",
                    command: None,
                    icon: &IMPORT,
                    does: Act(import::open, NEVER),
                },
                Entry {
                    key: "menu-export",
                    name: "Export",
                    full: "Export",
                    command: None,
                    icon: &EXPORT,
                    does: Act(export::open, NEVER),
                },
                Entry {
                    key: "menu-print",
                    name: "Print",
                    full: "Print",
                    command: None,
                    icon: &PRINT,
                    does: Act(print::page, NEVER),
                },
                Entry {
                    key: "menu-copy-png",
                    name: "Copy as PNG",
                    full: "Copy page as PNG",
                    command: None,
                    icon: icons::PICTURE,
                    does: Act(clipboard::copy_page, NEVER),
                },
                Entry {
                    key: "menu-older",
                    name: "Older versions",
                    full: "Older versions",
                    command: None,
                    icon: &OLDER,
                    does: Act(previous_versions::show, previous_versions::none),
                },
                Entry {
                    key: "menu-recover",
                    name: "Recover",
                    full: "Recover a board",
                    command: None,
                    icon: &RESET,
                    does: Act(recovery::offer, |c| c.file.recovery.lost().is_empty()),
                },
            ],
        ),
    },
    Entry {
        key: "menu-canvas",
        name: "Canvas",
        full: "Canvas",
        command: None,
        icon: &CANVAS,
        does: Open(
            "menu-canvas-entries",
            &[
                Entry {
                    key: "menu-find",
                    name: "Find",
                    full: "Find",
                    command: None,
                    icon: icons::SEARCH,
                    does: Open("menu-find-entries", &FIND),
                },
                Entry {
                    key: "menu-code",
                    name: "Insert code",
                    full: "Insert code",
                    command: Some(Command::Code),
                    icon: &clipboard::CODE,
                    does: Act(crate::tools::code::place, NEVER),
                },
                Entry {
                    key: "menu-mind-map",
                    name: "Mind map",
                    full: "Mind map",
                    command: Some(Command::MindMap),
                    icon: &crate::tools::mind_map::ICON,
                    does: Act(crate::tools::mind_map::start, NEVER),
                },
                Entry {
                    key: "menu-components",
                    name: "Components",
                    full: "Components",
                    command: Some(Command::Components),
                    icon: &crate::tools::components::ICON,
                    does: Act(crate::tools::components::open, NEVER),
                },
                Entry {
                    key: "menu-clear",
                    name: "Clear",
                    full: "Clear",
                    command: None,
                    icon: &RESET,
                    does: Open("menu-clear-entries", &CLEAR),
                },
                Entry {
                    key: "menu-views",
                    name: "Two views",
                    full: "Two views",
                    command: None,
                    icon: &BESIDE_VIEWS,
                    does: Open("menu-views-entries", &VIEWS),
                },
                Entry {
                    key: "menu-present",
                    name: "Presentation",
                    full: "Presentation",
                    command: None,
                    icon: &crate::pages::present::ICON,
                    does: Open("menu-present-entries", &PRESENT),
                },
                Entry {
                    key: "menu-focus",
                    name: "Focus mode",
                    full: "Focus mode",
                    command: None,
                    icon: &FOCUS,
                    does: Act(
                        |c, tx| {
                            c.put_down();
                            auto_hide::focus(c, true, tx);
                        },
                        NEVER,
                    ),
                },
            ],
        ),
    },
    Entry {
        key: "menu-together",
        name: "Realtime collaboration",
        full: "Realtime collaboration",
        command: None,
        icon: &PEOPLE,
        does: Act(together::open, NEVER),
    },
    Entry {
        key: "menu-clock",
        name: "Clock",
        full: "Clock",
        command: None,
        icon: &CLOCK,
        does: Open(
            "menu-clock-entries",
            &[
                Entry {
                    key: "menu-pomodoro",
                    name: "Pomodoro timer",
                    full: "Pomodoro timer",
                    command: None,
                    icon: TIMER,
                    does: Open("menu-pomodoro-entries", &POMODORO),
                },
                Entry {
                    key: "menu-date",
                    name: "Paste date",
                    full: "Paste date",
                    command: None,
                    icon: &CALENDAR,
                    does: Act(clipboard::date, NEVER),
                },
                Entry {
                    key: "menu-time",
                    name: "Paste time",
                    full: "Paste time",
                    command: None,
                    icon: &CLOCK,
                    does: Act(clipboard::time, NEVER),
                },
                Entry {
                    key: "menu-stamp",
                    name: "Paste date and time",
                    full: "Paste date and time",
                    command: Some(Command::Stamp),
                    icon: &CALENDAR,
                    does: Act(clipboard::stamp, NEVER),
                },
                Entry {
                    key: "menu-clock-settings",
                    name: "Clock settings",
                    full: "Date, time and timer settings",
                    command: None,
                    icon: icons::COG,
                    does: Act(|c, tx| window::open_at(c, Tab::Clock, None, tx), NEVER),
                },
            ],
        ),
    },
    Entry {
        key: PALETTE,
        name: "Command palette",
        full: "Command palette",
        command: Some(Command::Palette),
        icon: &COMMAND,
        does: Act(command_palette::open, NEVER),
    },
    Entry {
        key: SETTINGS,
        name: "Settings",
        full: "Settings",
        command: Some(Command::Settings),
        icon: icons::COG,
        does: Act(window::open, NEVER),
    },
];

static POMODORO: [Entry; 4] = [
    Entry {
        key: "menu-pomodoro-start",
        name: "Start or resume",
        full: "Start the Pomodoro timer",
        command: None,
        icon: PLAY,
        does: Act(pomodoro::start, pomodoro::runs),
    },
    Entry {
        key: "menu-pomodoro-pause",
        name: "Pause",
        full: "Pause the Pomodoro timer",
        command: None,
        icon: PAUSE,
        does: Act(pomodoro::pause, |c| !pomodoro::runs(c)),
    },
    Entry {
        key: "menu-pomodoro-skip",
        name: "Skip to the next part",
        full: "Skip to the next part",
        command: None,
        icon: SKIP,
        does: Act(pomodoro::skip, |c| c.pomodoro.is_none()),
    },
    Entry {
        key: "menu-pomodoro-stop",
        name: "Stop",
        full: "Stop the Pomodoro timer",
        command: None,
        icon: CLOSE,
        does: Act(pomodoro::stop, |c| c.pomodoro.is_none()),
    },
];

static FIND: [Entry; 4] = [
    Entry {
        key: "menu-find-this",
        name: "On this canvas",
        full: "Find on this canvas",
        command: None,
        icon: &THIS,
        does: Act(
            |c, tx| {
                c.put_down();
                find::open(c, tx);
            },
            NEVER,
        ),
    },
    Entry {
        key: "menu-find-all",
        name: "On all canvases",
        full: "Find on all canvases",
        command: None,
        icon: &ALL,
        does: Act(
            |c, tx| {
                c.put_down();
                find::open_all(c, tx);
            },
            NEVER,
        ),
    },
    Entry {
        key: "menu-replace-this",
        name: "Replace on this canvas",
        full: "Find and replace",
        command: Some(Command::Replace),
        icon: &REPLACE,
        does: Act(
            |c, tx| {
                c.put_down();
                find::open_replace(c, tx);
            },
            NEVER,
        ),
    },
    Entry {
        key: "menu-replace-all",
        name: "Replace on all canvases",
        full: "Replace on all canvases",
        command: None,
        icon: &REPLACE,
        does: Act(
            |c, tx| {
                c.put_down();
                find::open_all(c, tx);
                find::unfold(c);
            },
            NEVER,
        ),
    },
];

static VIEWS: [Entry; 2] = [
    Entry {
        key: "menu-split-beside",
        name: "Side by side",
        full: "Two views side by side",
        command: Some(Command::SplitBeside),
        icon: &BESIDE_VIEWS,
        does: Act(|c, _| c.split(true), NEVER),
    },
    Entry {
        key: "menu-split-below",
        name: "One above the other",
        full: "Two views one above the other",
        command: Some(Command::SplitBelow),
        icon: &BELOW_VIEWS,
        does: Act(|c, _| c.split(false), NEVER),
    },
];

static CLEAR: [Entry; 3] = [
    Entry {
        key: "menu-clear-this",
        name: "This canvas",
        full: "Clear this canvas",
        command: None,
        icon: &THIS,
        does: Act(
            |c, _| {
                c.put_down();
                c.clear_page();
            },
            |c| !c.objects().iter().any(|o| c.reaches(o)) && !c.unfinished(),
        ),
    },
    Entry {
        key: "menu-clear-all",
        name: "All canvases",
        full: "Clear all canvases",
        command: None,
        icon: &ALL,
        does: Act(
            |c, _| {
                c.put_down();
                c.clear_all();
            },
            |c| !c.has_content(),
        ),
    },
    Entry {
        key: "menu-clear-empty",
        name: "Delete empty canvases",
        full: "Delete empty canvases",
        command: None,
        icon: &menu_parts::DELETE,
        does: Act(
            |c, tx| {
                c.put_down();
                c.delete_empty();
                pages_bar::reveal_active(c, tx);
            },
            |c| c.empty_pages().is_empty(),
        ),
    },
];

/// An arrow into a tray, and one out of it.
const IMPORT: [&str; 2] = ["M12 4v11M7.5 10.5 12 15l4.5-4.5", "M4.5 14.5V19h15v-4.5"];
pub const EXPORT: [&str; 2] = ["M12 15V4M7.5 8.5 12 4l4.5 4.5", "M4.5 14.5V19h15v-4.5"];
// From Lucide: file, frame, square, square-stack, printer, scan and rotate-ccw.
const FILE: [&str; 2] = [
    "M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z",
    "M14 2v4a2 2 0 0 0 2 2h4",
];
const CANVAS: [&str; 2] = ["M22 6H2M22 18H2", "M6 2v20M18 2v20"];
const THIS: [&str; 1] = ["M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2Z"];
pub const ALL: [&str; 3] = [
    "M4 10a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2",
    "M10 16a2 2 0 0 1-2-2v-4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2",
    "M16 14h4a2 2 0 0 1 2 2v4a2 2 0 0 1-2 2h-4a2 2 0 0 1-2-2v-4a2 2 0 0 1 2-2Z",
];
/// A clock.
pub const CLOCK: [&str; 2] = [
    "M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18Z",
    "M12 7v5l3.5 2",
];
/// From Lucide: calendar.
pub const CALENDAR: [&str; 2] = [
    "M5 4h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2z",
    "M8 2v4M16 2v4M3 10h18",
];
/// One word for another.
pub const REPLACE: [&str; 3] = [
    "M3 7h13M12.5 3.5 16 7l-3.5 3.5",
    "M21 17H8",
    "M11.5 13.5 8 17l3.5 3.5",
];
pub const PRINT: [&str; 3] = [
    "M6 18H4a2 2 0 0 1-2-2v-5a2 2 0 0 1 2-2h16a2 2 0 0 1 2 2v5a2 2 0 0 1-2 2h-2",
    "M6 9V3a1 1 0 0 1 1-1h10a1 1 0 0 1 1 1v6",
    "M7 14h10a1 1 0 0 1 1 1v6a1 1 0 0 1-1 1H7a1 1 0 0 1-1-1v-6a1 1 0 0 1 1-1z",
];
pub const FOCUS: [&str; 4] = [
    "M3 7V5a2 2 0 0 1 2-2h2",
    "M17 3h2a2 2 0 0 1 2 2v2",
    "M21 17v2a2 2 0 0 1-2 2h-2",
    "M7 21H5a2 2 0 0 1-2-2v-2",
];
const SAVE_AS: [&str; 2] = [
    "M12 20H4V5a1 1 0 0 1 1-1h11l4 4v4M8 4v5h7V4",
    "M18 15v6M15 18h6",
];
/// Somebody, and somebody else behind them.
pub const PEOPLE: [&str; 3] = [
    "M9 4a4 4 0 1 0 0 8 4 4 0 1 0 0-8z",
    "M2.5 20c0-3.6 2.9-6 6.5-6s6.5 2.4 6.5 6",
    "M16 4.4a4 4 0 0 1 0 7.2M18 14.6c2.1.8 3.5 2.7 3.5 5.4",
];
/// A clock.
const OLDER: [&str; 1] = ["M12 3a9 9 0 1 0 0 18 9 9 0 1 0 0-18zM12 7v5l3.5 2"];
/// A sign to type after, and what is typed.
pub const COMMAND: [&str; 2] = ["m5 8 5 4-5 4", "M13 17h6"];
const RESET: [&str; 2] = [
    "M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8",
    "M3 3v5h5",
];
