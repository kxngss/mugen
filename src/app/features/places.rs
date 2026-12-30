//! Which part every menu entry, button and panel belongs to, where in Mugen things are, and so what
//! a part brings to each place.

use super::owners::Owned;
use super::on_and_off::{NOW, open, with, without};
use super::owners::{ALWAYS, DATA, Home, MATH, choice, of};
use crate::app_settings::Tab;
use crate::app_settings::setting_list::Told;
use crate::canvas::Canvas;
use crate::commands::{cog_menu, key_bindings};
use crate::export::choices::Format;
use crate::object::shape::Category;
use crate::pages::paper::Model;
use crate::tools::select::arrange::Action;
use crate::tools::{Tool, Value, fields, setting_notes};
use super::Part::*;
use super::Part;

/// A control that is no tool, command, action or setting: an entry of a menu, a button, a panel.
pub(super) struct Spot {
    key: &'static str,
    /// Where the page of its feature says it is, and what it is called there. Neither for what
    /// needs no telling.
    place: Place,
    pub(super) name: &'static str,
    home: Home,
}

const fn spot(key: &'static str, place: Place, name: &'static str, home: Home) -> Spot {
    Spot {
        key,
        place,
        name,
        home,
    }
}

/// Where in Mugen something is, in the order a feature's page tells it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Place {
    Toolbar,
    Menu,
    /// The menu of a right click on something.
    Clicked,
    Selection,
    Panels,
    Shapes,
    Paper,
    Export,
    Session,
    Pasting,
    Keys,
    ToolSettings,
    Settings,
}

impl Place {
    pub fn name(self) -> &'static str {
        match self {
            Self::Toolbar => tr!("settings.toolbar"),
            Self::Menu => tr!("toolbar.menu"),
            Self::Clicked => tr!("features.right_click"),
            Self::Selection => tr!("features.on_a_selection"),
            Self::Panels => tr!("features.panels"),
            Self::Shapes => tr!("features.shape_picker"),
            Self::Paper => tr!("settings.page_settings"),
            Self::Export => tr!("features.export_window"),
            Self::Session => tr!("features.while_sharing"),
            Self::Pasting => tr!("features.when_you_paste"),
            Self::Keys => tr!("settings.shortcuts"),
            Self::ToolSettings => tr!("features.tool_settings"),
            Self::Settings => tr!("settings.title"),
        }
    }
}

/// Every control with a key of its own that is not a tool, a command, an action or a setting. The
/// app's menu tells its own names. Numbers at the end of a key are left out.
pub(super) static SPOTS: &[Spot] = &[
    // The app's menu.
    spot("menu-new", Place::Menu, "", ALWAYS),
    spot("menu-save", Place::Menu, "", ALWAYS),
    spot("menu-save-as", Place::Menu, "", ALWAYS),
    spot("menu-import", Place::Menu, "", ALWAYS),
    spot("menu-export", Place::Menu, "", ALWAYS),
    spot("menu-print", Place::Menu, "", of(&[PrintPages])),
    spot("menu-copy-png", Place::Menu, "", ALWAYS),
    spot("menu-older", Place::Menu, "", ALWAYS),
    spot("menu-recover", Place::Menu, "", ALWAYS),
    spot("menu-find-this", Place::Menu, "", ALWAYS),
    spot("menu-find-all", Place::Menu, "", ALWAYS),
    spot("menu-replace-this", Place::Menu, "", of(&[ReplaceHere])),
    spot("menu-replace-all", Place::Menu, "", of(&[Part::ReplaceAll])),
    spot("menu-code", Place::Menu, "", of(&[CodeBlocks])),
    spot("menu-mind-map", Place::Menu, "", of(&[MindMaps])),
    spot("menu-components", Place::Menu, "", of(&[OwnComponents])),
    spot("menu-clear-this", Place::Menu, "", of(&[ClearPages])),
    spot("menu-clear-all", Place::Menu, "", of(&[ClearPages])),
    spot("menu-clear-empty", Place::Menu, "", of(&[ClearPages])),
    spot("menu-split-beside", Place::Menu, "", of(&[Part::SplitBeside])),
    spot("menu-split-below", Place::Menu, "", of(&[Part::SplitBelow])),
    spot("menu-present-first", Place::Menu, "", of(&[PresentMode])),
    spot("menu-present-here", Place::Menu, "", of(&[PresentMode])),
    spot("menu-notes", Place::Menu, "", of(&[PresentNotes])),
    spot("menu-focus", Place::Menu, "", of(&[FocusMode])),
    spot("menu-together", Place::Menu, "", of(&[HostJoin])),
    spot("menu-pomodoro-start", Place::Menu, "", of(&[PomodoroTimer])),
    spot("menu-pomodoro-pause", Place::Menu, "", of(&[PomodoroTimer])),
    spot("menu-pomodoro-skip", Place::Menu, "", of(&[PomodoroTimer])),
    spot("menu-pomodoro-stop", Place::Menu, "", of(&[PomodoroTimer])),
    spot("menu-date", Place::Menu, "", of(&[PasteDate])),
    spot("menu-time", Place::Menu, "", of(&[PasteDate])),
    spot("menu-stamp", Place::Menu, "", of(&[PasteDate])),
    spot("menu-clock-settings", Place::Menu, "", of(&[Part::DateStyle, PomodoroTimer])),
    spot("menu-palette", Place::Menu, "", of(&[Part::Palette])),
    spot("menu-settings", Place::Menu, "", ALWAYS),
    // The menu of a page in the pages bar.
    spot("menu-rename", Place::Clicked, "", ALWAYS),
    spot("menu-delete", Place::Clicked, "", ALWAYS),
    spot("menu-leave-out", Place::Clicked, "Leave out of the presentation", of(&[PresentMode])),
    spot("page-tint", Place::Clicked, "Colors in the pages bar", of(&[PageColors])),
    // The menu of a picture or a sound.
    spot("image-crop", Place::Clicked, "", ALWAYS),
    spot("image-flip-x", Place::Clicked, "", ALWAYS),
    spot("image-flip-y", Place::Clicked, "", ALWAYS),
    spot("image-copy", Place::Clicked, "", ALWAYS),
    spot("image-duplicate", Place::Clicked, "", ALWAYS),
    spot("image-front", Place::Clicked, "", ALWAYS),
    spot("image-back", Place::Clicked, "", ALWAYS),
    spot("image-lock", Place::Clicked, "", ALWAYS),
    spot("image-properties", Place::Clicked, "", ALWAYS),
    spot("image-delete", Place::Clicked, "", ALWAYS),
    // The menu of a formula or a graph.
    spot("math-do-", Place::Clicked, "Step-by-step solving", of(&[SolveMath])),
    spot("math-engine", Place::Clicked, "Get the math engine", of(&[SolveMath])),
    spot("math-graph", Place::Clicked, "Show as a graph", of(&[Graphs])),
    spot("math-values", Place::Clicked, "Values of the letters", of(&[MathLetters])),
    spot("math-highlight", Place::Clicked, "Highlight a letter", of(&[MathLetters])),
    spot("math-number", Place::Clicked, "Letters that stand for numbers", of(&[MathLetters])),
    spot("math-name", Place::Clicked, "Names of the letters", of(&[MathLetters])),
    spot("math-edit", Place::Clicked, "Edit a formula", of(&[TypedMath, Graphs])),
    spot("math-latex", Place::Clicked, "Copy LaTeX", of(&[TypedMath])),
    spot("math-shot", Place::Clicked, "", ALWAYS),
    spot("math-copy", Place::Clicked, "", ALWAYS),
    spot("math-duplicate", Place::Clicked, "", ALWAYS),
    spot("math-front", Place::Clicked, "", ALWAYS),
    spot("math-back", Place::Clicked, "", ALWAYS),
    spot("math-lock", Place::Clicked, "", ALWAYS),
    spot("math-properties", Place::Clicked, "Formula properties", of(MATH)),
    spot("math-delete", Place::Clicked, "", ALWAYS),
    // The menu of a sound or of words. What it converts is an action.
    spot("speech-convert", Place::Clicked, "", ALWAYS),
    spot("speech-duplicate", Place::Clicked, "", ALWAYS),
    spot("speech-front", Place::Clicked, "", ALWAYS),
    spot("speech-back", Place::Clicked, "", ALWAYS),
    spot("speech-lock", Place::Clicked, "", ALWAYS),
    spot("speech-properties", Place::Clicked, "", of(&[BoardSounds])),
    spot("speech-delete", Place::Clicked, "", ALWAYS),
    // Panels, bars and buttons.
    spot("all-pages", Place::Panels, "Overview button in the pages bar", of(&[Part::Overview])),
    spot("layers", Place::Panels, "Layers panel", of(&[Part::LayersPanel])),
    spot("layer-opacity", Place::Panels, "Opacity of a layer", of(&[LayerBlending])),
    spot("layer-blend", Place::Panels, "Blend mode of a layer", of(&[LayerBlending])),
    spot("layer-merge", Place::Panels, "Merge in the menu of a layer", of(&[LayerMerging])),
    spot("stock", Place::Panels, "Components panel", of(&[OwnComponents])),
    spot("replace-row", Place::Panels, "Replace in the Find bar", of(&[ReplaceHere, Part::ReplaceAll])),
    spot("replace-everywhere", Place::Panels, "", of(&[Part::ReplaceAll])),
    spot("link-address", Place::Panels, "Field for a web address", of(&[WebLinks])),
    spot("link-pages", Place::Panels, "List of pages to link to", of(&[PageLinks])),
    spot("link-edit", Place::Panels, "", of(&[WebLinks, PageLinks])),
    spot("mind-bar", Place::Panels, "Buttons beside a mind map", of(&[MindMaps])),
    spot("data-bar", Place::Panels, "Buttons beside a table or chart", of(DATA)),
    spot("code-bar", Place::Panels, "Language and style of a code block", of(&[CodeBlocks])),
    spot("notes-card", Place::Panels, "Card for presenter notes", of(&[PresentNotes])),
    spot("preset-save", Place::Panels, "Save a preset in the tool settings", of(&[ToolPresets])),
    // Comforts of the tool settings and of the list of features.
    spot("panel-fold-all", Place::Panels, "Expand and collapse all", of(&[FoldAll])),
    spot("panel-keep-sections", Place::Panels, "Remember open sections", of(&[KeepSections])),
    spot("panel-grip", Place::Panels, "Adjustable height", of(&[PanelHeight])),
    spot("reset-section-", Place::Panels, "Reset a section", of(&[SectionReset])),
    spot("pin-", Place::Panels, "Pinned settings", of(&[PinSettings])),
    spot("tool-scroll", Place::Panels, "Scroll to change size", of(&[ScrollSize])),
    spot("features-keep", Place::Panels, "Remember the filter", of(&[KeepFilter])),
    spot("features-undo-all", Place::Panels, "Undo turning all on or off", of(&[UndoAll])),
    spot("recent-", Place::Panels, "Recent colors", of(&[RecentColors])),
    // It has no control, only lines that show while something is moved.
    spot("even-spacing", Place::Selection, "Equal spacing guides", of(&[EvenSpacing])),
    // The shape picker.
    spot("shape-favorite", Place::Shapes, "Favorite shapes", of(&[FavoriteShapes])),
    // The settings of a page.
    spot("settings-preset", Place::Paper, "Paper presets", of(&[PaperPresets])),
    spot("settings-size", Place::Paper, "Endless or a page, its format and its size", of(&[PageSize])),
    spot("settings-unit", Place::Paper, "Units", of(&[Part::Resolution])),
    spot("settings-dpi", Place::Paper, "Resolution", of(&[Part::Resolution])),
    // Exporting.
    spot("export-preset", Place::Export, "Export presets", of(&[Part::ExportPresets])),
    spot("export-bleed", Place::Export, "Bleed", of(&[CropMarks])),
    spot("export-crop", Place::Export, "Crop marks", of(&[CropMarks])),
    spot("export-numbers", Place::Export, "Page numbers", of(&[PageNumbers])),
    spot("export-contents", Place::Export, "Table of contents", of(&[Contents])),
    // At a shared board.
    spot("together-timer", Place::Session, "Start a timer", of(&[TogetherTimer])),
    spot("together-vote", Place::Session, "Start a vote", of(&[TogetherVote])),
    spot("together-freeze", Place::Session, "Freeze editing", of(&[TogetherFreeze])),
    spot("together-lead", Place::Session, "Follow me, and bring everyone here", of(&[TogetherLead])),
    spot("together-private", Place::Session, "Private mode", of(&[TogetherPrivate])),
    spot("together-labels", Place::Session, "Author labels", of(&[AuthorLabels])),
    // What the clipboard brings.
    spot("paste-table", Place::Pasting, "Cells from a spreadsheet become a table", of(&[Tables])),
    spot("paste-markdown", Place::Pasting, "Markdown becomes objects", of(&[Part::PasteMarkdown])),
    spot("paste-mermaid", Place::Pasting, "Mermaid becomes a diagram", of(&[Part::PasteMermaid])),
];

fn known(key: &str) -> Option<&'static Spot> {
    let bare = key.trim_end_matches(|c: char| c.is_ascii_digit());
    SPOTS.iter().find(|spot| spot.key == bare)
}

/// Whether a control has a place here. What draws the menus asks, so a test that opens one with an
/// entry nobody placed fails.
pub fn placed(key: &str) -> bool {
    known(key).is_some()
}

/// Whether the control with this key shows. One nobody placed does, and the tests complain.
pub fn has(key: &str) -> bool {
    debug_assert!(placed(key), "{key} has no place in src/app/features/places.rs");
    known(key).is_none_or(|spot| NOW.with(|now| open(spot.home, &now.get().on)))
}

/// What a part brings to one place.
#[derive(Clone, Debug, PartialEq)]
pub struct Brought {
    pub place: Place,
    /// Whose settings they are, if they are a tool's.
    pub tools: Vec<Tool>,
    pub names: Vec<Named>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Named {
    pub name: String,
    /// What it does, if it is a setting.
    pub about: String,
    /// Its keys, if it is a shortcut.
    pub keys: Vec<String>,
}

/// What a part brings, by where it is: all that shows with it and would not without. While it is
/// off this is what turning it on adds, and while it is on what turning it off hides.
pub fn brings(c: &Canvas, part: Part) -> Vec<Brought> {
    let now = NOW.get().on;
    let (with, without) = if part.is_on() {
        (now, without(now, part))
    } else {
        (with(now, part), now)
    };
    let new = |home: Home| open(home, &with) && !open(home, &without);
    let mut all: Vec<Brought> = Vec::new();
    let mut put = |place: Place, name: &str, about: String, keys: Vec<String>| {
        if name.is_empty() {
            return;
        }
        let at = all.iter().position(|one| one.place == place).unwrap_or_else(|| {
            all.push(Brought {
                place,
                tools: Vec::new(),
                names: Vec::new(),
            });
            all.len() - 1
        });
        if !all[at].names.iter().any(|one| one.name == name) {
            all[at].names.push(Named {
                name: name.to_owned(),
                about,
                keys,
            });
        }
    };
    let mut tell = |place: Place, name: &str| put(place, name, String::new(), Vec::new());
    // One that somebody hid in the bar stays hidden, so it is not promised.
    for (item, shown) in &c.dock.items {
        if *shown && new(item.home()) {
            tell(Place::Toolbar, item.name());
        }
    }
    let entries = cog_menu::entries::leaves();
    for spot in SPOTS.iter().filter(|spot| new(spot.home)) {
        let entry = entries.iter().find(|leaf| leaf.entry.key == spot.key);
        let name = entry.map_or(spot.name, |leaf| leaf.entry.full);
        tell(spot.place, crate::interface::i18n::label(name));
    }
    for action in Action::ALL.into_iter().filter(|action| new(action.home())) {
        tell(Place::Selection, action.name(c));
    }
    for category in Category::ALL.iter().filter(|category| new(category.home())) {
        tell(Place::Shapes, crate::interface::i18n::label(category.name()));
    }
    for model in Model::ALL.iter().filter(|model| new(model.home())) {
        tell(Place::Paper, crate::interface::i18n::label(model.name()));
    }
    for format in Format::WRITTEN.iter().filter(|format| new(format.home())) {
        tell(Place::Export, Format::NAMES[*format as usize]);
    }
    for command in key_bindings::ALL.iter().filter(|command| new(command.home())) {
        let caps = key_bindings::caps(*command);
        if !caps.is_empty() {
            put(Place::Keys, command.name(), String::new(), caps);
        }
    }
    let mut tools: Vec<Tool> = Vec::new();
    for tool in Tool::ALL {
        for field in fields(tool) {
            let choices = field.choices().iter().enumerate().filter(|(i, _)| {
                open(field.home(), &with) && new(choice(field.id, &Value::Pick(*i)))
            });
            let label = crate::interface::i18n::label;
            let own = new(field.home()).then(|| {
                let about = setting_notes::about(field.id).unwrap_or_default();
                (label(field.label), label(about).to_owned())
            });
            let choices = choices.map(|(_, name)| {
                let about = tr!("features.a_choice_under_name", name = label(field.label));
                (label(name), about)
            });
            for (name, about) in own.into_iter().chain(choices) {
                put(Place::ToolSettings, name, about, Vec::new());
                if !tools.contains(&tool) {
                    tools.push(tool);
                }
            }
        }
    }
    for told in Tab::ALL.into_iter().flat_map(Told::every).filter(|told| new(told.home())) {
        match told {
            // Their page has a hundred of them, so its groups are named.
            Told::Key(command) if part == OwnKeys => {
                let group = crate::interface::i18n::label(command.group());
                put(Place::Settings, group, String::new(), Vec::new());
            }
            Told::Key(_) | Told::Leave => {}
            _ => put(Place::Settings, told.name(), told.about(), Vec::new()),
        }
    }
    if let Some(settings) = all.iter_mut().find(|one| one.place == Place::ToolSettings) {
        settings.tools = tools;
    }
    all.sort_by_key(|one| one.place);
    all
}
