//! Everything the palette can run. It has no list of its own: tools and commands come from the
//! shortcuts, the rest from the cogwheel's menu, what can be done to a selection, the pages and the
//! app's settings.

use super::rank;
use crate::app::features;
use crate::app::features::owners::Owned;
use crate::app_settings::categories::{face, tab_icon};
use crate::app_settings::{self, ENTRIES, Kind, Set, Tab, window};
use crate::canvas::Canvas;
use crate::commands::cog_menu::entries::Leaf;
use crate::commands::key_bindings::{self, Command};
use crate::commands::{cog_menu, shortcuts};
use crate::interface::icons::{self, Icon};
use crate::interface::panel_controls::PENCIL;
use crate::pages::pages_bar;
use crate::tools::Tool;
use crate::tools::image::picture_menu::SLIDERS;
use crate::tools::select::arrange::Action;
use rune::Tx;

// From Lucide: scissors, clipboard and zoom-out.
const CUT: Icon = &[
    "M9 6a3 3 0 1 1-6 0 3 3 0 0 1 6 0zM9 18a3 3 0 1 1-6 0 3 3 0 0 1 6 0z",
    "M8.12 8.12 20 20M20 4 8.12 15.88",
];
const PASTE: Icon = &[
    "M9 2h6a1 1 0 0 1 1 1v2a1 1 0 0 1-1 1H9a1 1 0 0 1-1-1V3a1 1 0 0 1 1-1z",
    "M16 4h2a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h2",
];
const ZOOM_OUT: Icon = &["M11 3a8 8 0 1 0 0 16 8 8 0 1 0 0-16zM21 21l-4.3-4.3M8 11h6"];

#[derive(Clone, Copy)]
pub enum What {
    Command(Command),
    /// What has no shortcut.
    Action(Action),
    Menu(Leaf),
    /// By its id.
    Page(usize),
    Tab(Tab),
    Setting(Set),
}

/// What stands at the end of a row.
#[derive(Clone, Debug, PartialEq)]
pub enum End {
    Keys(Vec<String>),
    Says(String),
}

/// One row of the palette.
#[derive(Clone)]
pub struct Entry {
    pub what: What,
    /// Its name among the recent ones, and its row's.
    pub id: String,
    pub name: String,
    pub kind: String,
    /// Words it is found by besides its name.
    more: String,
    pub icon: Icon,
    pub end: End,
    pub works: bool,
    /// The bytes of the name that answer what was typed.
    pub marks: Vec<(usize, usize)>,
}

fn action(command: Command) -> Option<Action> {
    let mut all = Action::ALL.into_iter();
    all.find(|action| action.command() == Some(command))
}

/// A command's own icon, or that of its group in the shortcut settings.
fn icon(command: Command) -> Icon {
    if let Some(action) = action(command) {
        return icons::action(action);
    }
    if let Some(tool) = Tool::ALL.into_iter().find(|t| t.command() == command) {
        return icons::tool(tool);
    }
    match command {
        Command::Undo => icons::UNDO,
        Command::Redo => icons::REDO,
        Command::Settings => icons::COG,
        Command::NewBoard => &key_bindings::NEW,
        Command::Save | Command::SaveAs => &key_bindings::SAVE,
        Command::Edit => PENCIL,
        Command::Properties => SLIDERS,
        Command::Copy => icons::action(Action::Duplicate),
        Command::Cut => CUT,
        Command::Paste => PASTE,
        Command::SelectAll => icons::tool(Tool::Select),
        Command::ZoomOut => ZOOM_OUT,
        Command::OpenLink => icons::OPEN,
        Command::Replace => icons::SEARCH,
        Command::CopyMarkdown => icons::action(Action::Duplicate),
        Command::Stamp => &cog_menu::entries::CLOCK,
        Command::SplitBeside | Command::OtherView => &cog_menu::entries::BESIDE_VIEWS,
        Command::SplitBelow => &cog_menu::entries::BELOW_VIEWS,
        Command::Code => &crate::tools::clipboard::CODE,
        Command::Present | Command::PresentHere => &crate::pages::present::ICON,
        Command::Notes => &crate::pages::present::NOTES,
        Command::LeaveOut => &crate::pages::present::SKIPPED,
        Command::Keep | Command::Components => &crate::tools::components::ICON,
        Command::MindMap | Command::Fold => &crate::tools::mind_map::ICON,
        _ => crate::pages::layers::panel::icon(command)
            .unwrap_or_else(|| face(Tab::Shortcuts, command.group()).0),
    }
}

impl What {
    fn entry(self, c: &Canvas) -> Entry {
        let (id, name, kind, more, icon, end, works) = match self {
            Self::Command(command) => {
                // Up to the comma is what it does. The rest is about its keys.
                let named = command.name().split(',').next().unwrap_or_default();
                let action = action(command);
                (
                    command.key().to_owned(),
                    action.map_or(named, |action| action.name(c)).to_owned(),
                    crate::interface::i18n::label(command.group()).to_owned(),
                    format!("{} {}", command.name(), command.group()),
                    icon(command),
                    End::Keys(key_bindings::caps(command)),
                    shortcuts::works(c, command),
                )
            }
            Self::Action(action) => (
                format!("action-{action:?}"),
                action.name(c).to_owned(),
                tr!("tools.selection").to_owned(),
                match action {
                    Action::Write => "selection speech transcribe transcript recording",
                    Action::Read => "selection speech read aloud voice say",
                    _ => "selection",
                }
                .to_owned(),
                icons::action(action),
                End::Keys(Vec::new()),
                action.works(c),
            ),
            Self::Menu(leaf) => (
                leaf.entry.key.to_owned(),
                crate::interface::i18n::label(leaf.entry.full).to_owned(),
                crate::interface::i18n::label(leaf.group).to_owned(),
                crate::interface::i18n::label(leaf.group).to_owned(),
                leaf.entry.icon,
                End::Keys(Vec::new()),
                !cog_menu::idle(leaf.entry, c),
            ),
            Self::Page(id) => {
                let at = c.pages().iter().position(|page| page.id == id);
                let at = at.unwrap_or_default();
                let open = id == c.active_page_id();
                (
                    format!("page-{id}"),
                    c.pages()[at].name.clone(),
                    if open {
                        tr!("palette.open_page")
                    } else {
                        tr!("settings.page")
                    }
                    .to_owned(),
                    format!("page canvas {}", at + 1),
                    icons::PAGE,
                    End::Says((at + 1).to_string()),
                    true,
                )
            }
            Self::Tab(tab) => (
                format!("tab-{}", tab.name()),
                tr!(
                    "palette.entries.name_settings",
                    name = crate::interface::i18n::label(tab.name())
                ),
                tr!("settings.title").to_owned(),
                String::new(),
                tab_icon(tab),
                End::Keys(Vec::new()),
                true,
            ),
            Self::Setting(set) => {
                let entry = set.entry();
                let mut more = format!(
                    "{} {} {} settings",
                    crate::interface::i18n::label(entry.tab.name()),
                    crate::interface::i18n::label(entry.group),
                    crate::interface::i18n::label(entry.about)
                );
                if let Kind::Choice(names) = entry.kind {
                    more = format!(
                        "{more} {}",
                        names
                            .iter()
                            .map(|n| crate::interface::i18n::label(n))
                            .collect::<Vec<_>>()
                            .join(" ")
                    );
                }
                (
                    entry.key.to_owned(),
                    crate::interface::i18n::label(entry.name).to_owned(),
                    tr!(
                        "palette.entries.name_settings",
                        name = crate::interface::i18n::label(entry.tab.name())
                    ),
                    more,
                    face(entry.tab, entry.group).0,
                    End::Says(entry.says()),
                    app_settings::works(set),
                )
            }
        };
        Entry {
            what: self,
            id: format!("palette-{id}"),
            name,
            kind,
            more,
            icon,
            end,
            works,
            marks: Vec::new(),
        }
    }

    /// Does it. Settings that are only on or off stay in the palette's hands.
    pub fn run(self, c: &mut Canvas, tx: &mut Tx) {
        match self {
            Self::Command(command) => {
                shortcuts::act(c, command, None, tx);
            }
            Self::Action(action) => action.run(c),
            Self::Menu(leaf) => cog_menu::entries::act(leaf.entry, c, tx),
            Self::Page(id) => {
                c.select_page(id);
                pages_bar::reveal_active(c, tx);
            }
            Self::Tab(tab) => window::open_at(c, tab, None, tx),
            Self::Setting(set) => window::open_at(c, set.entry().tab, Some(set), tx),
        }
    }

    /// The setting it turns on or off in place.
    pub fn switch(self) -> Option<Set> {
        match self {
            Self::Setting(set) if matches!(set.entry().kind, Kind::Switch) => Some(set),
            _ => None,
        }
    }
}

/// Everything there is, in the order that settles a tie.
fn all(c: &Canvas) -> Vec<Entry> {
    // The Hand is lent for as long as a key is down, which no row can be.
    let commands = key_bindings::ALL
        .iter()
        .filter(|command| !matches!(command, Command::LendHand | Command::Palette))
        .filter(|command| command.allowed());
    let actions = (Action::ALL.into_iter()).filter(|a| a.command().is_none() && a.offered(c));
    let leaves = cog_menu::entries::leaves()
        .into_iter()
        .filter(|leaf| leaf.entry.command.is_none() && features::places::has(leaf.entry.key));
    let settings = ENTRIES.iter().map(|entry| entry.set).filter(Owned::allowed);
    commands
        .map(|command| What::Command(*command))
        .chain(actions.map(What::Action))
        .chain(leaves.map(What::Menu))
        .chain(c.pages().iter().map(|page| What::Page(page.id)))
        .chain(Tab::shown().map(What::Tab))
        .chain(settings.map(What::Setting))
        .map(|what| what.entry(c))
        .collect()
}

/// The most rows an answer has. What is wanted is at the top or better asked for again.
const MOST: usize = 40;

/// The rows for what was typed, the best first.
pub fn search(c: &Canvas, typed: &str, recent: &[String]) -> Vec<Entry> {
    let mut found: Vec<(f32, bool, Entry)> = Vec::new();
    for mut entry in all(c) {
        let mut hit = rank::rank(typed, &entry.name, &entry.more);
        if hit.is_none()
            && let What::Command(command) = entry.what
            && key_bindings::matches(command, typed)
        {
            // By its keys.
            hit = Some(rank::Match {
                score: 40.0,
                sure: true,
                ..Default::default()
            });
        }
        let Some(hit) = hit else { continue };
        let known = recent.iter().position(|id| *id == entry.id);
        // What cannot run goes under what can, less so when it is called by its whole name: Enter
        // must not do something else then.
        let named = typed.trim().to_lowercase() == entry.name.to_lowercase();
        let idle = if named { 10.0 } else { 30.0 };
        let score = hit.score + known.map_or(0.0, |at| 6.0 - at as f32 * 0.5)
            - if entry.works { 0.0 } else { idle }
            // Of two that fit as well, a command is likelier meant than how it is set.
            - if matches!(entry.what, What::Setting(_)) { 4.0 } else { 0.0 };
        entry.marks = hit.marks;
        found.push((score, hit.sure, entry));
    }
    // Guesses are for when nothing is called that.
    if found.iter().any(|(score, sure, _)| *sure && *score > 50.0) {
        found.retain(|(_, sure, _)| *sure);
    }
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    found.truncate(MOST);
    found.into_iter().map(|(_, _, entry)| entry).collect()
}

/// What suits a selection, the likeliest first.
const SUITS: [What; 16] = [
    What::Command(Command::Properties),
    What::Command(Command::Edit),
    What::Action(Action::Crop),
    What::Action(Action::Write),
    What::Action(Action::Read),
    What::Command(Command::Group),
    What::Command(Command::Ungroup),
    What::Command(Command::Duplicate),
    What::Command(Command::Lock),
    What::Command(Command::Front),
    What::Command(Command::Back),
    What::Action(Action::Center),
    What::Action(Action::Middle),
    What::Command(Command::FlipX),
    What::Command(Command::FlipY),
    What::Command(Command::Delete),
];
const SUITING: usize = 5;
pub const RECENT: usize = 6;

/// Before anything is typed: what suits the selection, then what was run lately, then the menu.
/// Each part has its heading.
pub fn offer(c: &Canvas, recent: &[String]) -> Vec<(&'static str, Vec<Entry>)> {
    let mut parts: Vec<(&'static str, Vec<Entry>)> = Vec::new();
    if !c.selection.is_empty() {
        let suits = SUITS.iter().filter(|what| match what {
            What::Command(command) => command.allowed(),
            What::Action(action) => action.offered(c),
            _ => true,
        });
        let suits = suits.map(|what| what.entry(c));
        let mut suits: Vec<Entry> = suits.filter(|entry| entry.works).collect();
        suits.truncate(SUITING);
        parts.push((tr!("palette.entries.for_the_selection"), suits));
    }
    let mut every = all(c);
    every.retain(|entry| entry.works && !parts.iter().flat_map(|p| &p.1).any(|e| e.id == entry.id));
    let lately = recent
        .iter()
        .filter_map(|id| every.iter().find(|entry| entry.id == *id).cloned())
        .collect();
    parts.push((tr!("import.recent"), lately));
    if parts.iter().map(|(_, rows)| rows.len()).sum::<usize>() < 4 {
        every.retain(|entry| matches!(entry.what, What::Menu(_)) && !recent.contains(&entry.id));
        every.truncate(RECENT);
        parts.push((tr!("palette.entries.suggested"), every));
    }
    parts.retain(|(_, rows)| !rows.is_empty());
    parts
}
