//! Everything the settings window lists, in its order: the settings of the table, those the toolbar
//! and the sounds keep for themselves, and the shortcuts.

use super::{ENTRIES, Kind, Set, Tab, get, put};
use crate::app::crash_log;
use crate::app::features::owners::Owned;
use crate::app::features::{Feature, Part};
use crate::audio::app_sounds::{self, When};
use crate::audio::speech::Which;
use crate::canvas::Canvas;
use crate::commands::key_bindings::{self, Command};
use crate::interface::dialog_backdrop;
use crate::math::solver::symbolic;
use crate::toolbar::dock::{AUTO, Dock, change};

/// One line of the window, which can be the one at hand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Told {
    Feature(Feature),
    /// Listed only where something is looked for. Otherwise it is on the page of its feature.
    Part(Part),
    Set(Set),
    BarSize,
    BarLabels,
    BarItems,
    Sound(When),
    /// A model that is downloaded.
    Model(Which),
    /// A few words in the voice that is set.
    Sample,
    /// The math engine that is downloaded.
    Engine,
    /// The file of the background image.
    Picture,
    Key(Command),
    /// Escape, which cannot be changed.
    Leave,
    Version,
    Licenses,
    /// The folder with the crash logs.
    Logs,
}

/// The names of the toolbar's sizes, whose last is `AUTO`.
pub const SIZES: [&str; 4] = ["Small", "Medium", "Large", "Auto"];

/// A category: its area, and its name there.
pub type Cat = (Tab, &'static str);

/// Where every pointer is picked by its picture.
pub const WORN: Cat = (Tab::Cursor, "Pointer for each tool");

impl Told {
    /// All of an area that belongs to nothing that is off.
    pub fn of(tab: Tab) -> impl Iterator<Item = Self> {
        Self::every(tab).filter(Owned::allowed)
    }

    /// All of an area, whatever is on.
    pub fn every(tab: Tab) -> impl Iterator<Item = Self> {
        let features = Feature::ALL.iter().filter(move |_| tab == Tab::Features);
        let features = features.flat_map(|feature| {
            let parts = feature.parts().iter().map(|part| Self::Part(*part));
            [Self::Feature(*feature)].into_iter().chain(parts)
        });
        let own = ENTRIES.iter().filter(move |e| e.tab == tab);
        let more: &[Self] = match tab {
            Tab::Toolbar => &[Self::BarSize, Self::BarLabels, Self::BarItems],
            Tab::Startup => &[Self::Sound(When::Opens), Self::Sound(When::Closes)],
            Tab::Theme => &[Self::Picture],
            Tab::Shortcuts => &[Self::Leave],
            Tab::About => &[Self::Logs],
            _ => &[],
        };
        let first: &[Self] = match tab {
            Tab::About => &[Self::Version, Self::Licenses],
            Tab::Audio => &[
                Self::Model(Which::Nano),
                Self::Model(Which::Large),
                Self::Model(Which::Voice),
            ],
            _ => &[],
        };
        let keys = key_bindings::ALL.iter().filter(move |_| tab == Tab::Shortcuts);
        // The sample is heard with what is set right over it.
        let own = own.flat_map(|e| {
            let sample = (e.set == Set::SaySpeed).then_some(Self::Sample);
            let engine = (e.set == Set::SolveWhy && symbolic::WORKS).then_some(Self::Engine);
            [Some(Self::Set(e.set)), sample, engine].into_iter().flatten()
        });
        features
            .chain(first.iter().copied())
            .chain(own)
            .chain(keys.map(|command| Self::Key(*command)))
            .chain(more.iter().copied())
    }

    pub fn cat(self) -> Cat {
        match self {
            Self::Feature(feature) => (Tab::Features, feature.section()),
            Self::Part(part) => (Tab::Features, part.feature().section()),
            Self::Set(set) => (set.entry().tab, set.entry().group),
            Self::BarSize | Self::BarLabels => (Tab::Toolbar, "How it looks"),
            Self::BarItems => (Tab::Toolbar, "What it holds"),
            // Belongs to the last category of the table.
            Self::Sound(_) => (Tab::Startup, "Sounds"),
            Self::Model(Which::Voice) => (Tab::Audio, "Text to speech models"),
            Self::Model(_) => (Tab::Audio, "Speech to text models"),
            Self::Sample => (Tab::Audio, "Text to speech"),
            Self::Engine => (Tab::Interface, "Solving formulas"),
            Self::Picture => (Tab::Theme, "Background"),
            Self::Key(command) => (Tab::Shortcuts, command.group()),
            Self::Leave => (Tab::Shortcuts, "Always"),
            Self::Version | Self::Licenses => (Tab::About, "Mugen"),
            Self::Logs => (Tab::About, "Crash logs"),
        }
    }

    /// What its line and its control are called.
    pub fn key(self) -> &'static str {
        match self {
            Self::Feature(feature) => feature.row(),
            Self::Part(part) => part.row(),
            Self::Set(set) => set.entry().key,
            Self::BarSize => "bar-size",
            Self::BarLabels => "bar-labels",
            Self::BarItems => "bar-items",
            Self::Sound(When::Opens) => "app-sound",
            Self::Sound(When::Closes) => "app-closing-sound",
            Self::Model(which) => which.key(),
            Self::Sample => "speech-sample",
            Self::Engine => "math-engine-model",
            Self::Picture => "app-backdrop",
            Self::Key(command) => command.key(),
            Self::Leave => "app-leave",
            Self::Version => "app-version",
            Self::Licenses => "app-licenses",
            Self::Logs => "app-logs",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Feature(feature) => feature.name(),
            Self::Part(part) => part.name(),
            Self::Set(set) => crate::interface::i18n::label(set.entry().name),
            Self::BarSize => tr!("settings.told.icon_size"),
            Self::BarLabels => tr!("tools.labels"),
            Self::BarItems => tr!("settings.told.tools_and_buttons"),
            Self::Sound(when) => when.name(),
            Self::Model(which) => which.name(),
            Self::Sample => tr!("settings.told.try_the_voice"),
            Self::Engine => tr!("engine.name"),
            Self::Picture => tr!("settings.told.image_file"),
            Self::Key(command) => command.name(),
            Self::Leave => tr!("settings.told.leave"),
            Self::Version => tr!("settings.told.version"),
            Self::Licenses => tr!("settings.told.licenses"),
            Self::Logs => tr!("settings.told.crash_log_folder"),
        }
    }

    pub fn about(self) -> String {
        match self {
            Self::Feature(feature) => feature.about().into(),
            Self::Part(part) => part.about().into(),
            Self::Set(set) => crate::interface::i18n::label(set.entry().about).into(),
            Self::BarSize => tr!("settings.told.auto_goes_by_the_size_of_the").into(),
            Self::BarLabels => tr!("settings.told.the_name_of_each_tool_with_its").into(),
            Self::BarItems => tr!("settings.told.what_the_bar_shows_and_in_which").into(),
            Self::Sound(when) => app_sounds::about(when),
            Self::Model(which) => which.about().into(),
            Self::Sample => tr!("settings.told.a_few_words_as_they_would_sound").into(),
            Self::Engine => tr!("engine.about").into(),
            Self::Picture => dialog_backdrop::about(),
            Self::Key(_) => String::new(),
            Self::Leave => tr!("settings.told.cancels_closes_and_deselects_it_always_does").into(),
            Self::Version => crash_log::details(),
            Self::Licenses => tr!("settings.told.rune_the_inter_typeface_the_lucide_icons").into(),
            Self::Logs => tr!("settings.told.the_last_10_are_kept_they_can").into(),
        }
    }

    pub fn changed(self, c: &Canvas) -> bool {
        match self {
            // Carried off its corner it is not where it usually is.
            Self::Set(Set::LayersAt) if c.layers.moved() => true,
            Self::Set(set) => get(set) != set.entry().usual,
            Self::BarSize => c.dock.size != AUTO,
            Self::BarLabels => c.dock.labels,
            Self::BarItems => c.dock.rearranged(),
            Self::Sound(when) => app_sounds::is_own(when),
            Self::Picture => dialog_backdrop::is_own(),
            Self::Key(command) => key_bindings::altered(command),
            // There is no usual set of them to go back to.
            Self::Feature(_)
            | Self::Part(_)
            | Self::Model(_)
            | Self::Sample
            | Self::Engine
            | Self::Leave
            | Self::Version
            | Self::Licenses
            | Self::Logs => false,
        }
    }

    pub fn reset(self, c: &mut Canvas) {
        if !self.changed(c) {
            return;
        }
        match self {
            Self::Set(set) => put(c, set, set.entry().usual),
            Self::BarSize => change(c, |dock| dock.size = AUTO),
            Self::BarLabels => change(c, |dock| dock.labels = false),
            Self::BarItems => change(c, Dock::put_back),
            Self::Sound(when) => app_sounds::put(c, when, None),
            Self::Picture => dialog_backdrop::put(c, None),
            Self::Key(command) => key_bindings::reset(c, command),
            Self::Feature(_)
            | Self::Part(_)
            | Self::Model(_)
            | Self::Sample
            | Self::Engine
            | Self::Leave
            | Self::Version
            | Self::Licenses
            | Self::Logs => {}
        }
    }

    /// Whether it is a switch, and on.
    pub fn switch(self, c: &Canvas) -> Option<bool> {
        match self {
            Self::Set(set) => matches!(set.entry().kind, Kind::Switch).then(|| super::on(set)),
            Self::BarLabels => Some(c.dock.labels),
            _ => None,
        }
    }

    pub fn works(self) -> bool {
        match self {
            Self::Set(set) => super::works(set),
            _ => true,
        }
    }

    /// What it usually is, in words.
    pub fn usual(self) -> Option<String> {
        match self {
            Self::Set(set) => match set.entry().kind {
                Kind::Switch => Some(
                    if set.entry().usual != 0.0 {
                        tr!("common.on")
                    } else {
                        tr!("common.off")
                    }
                    .into(),
                ),
                _ => Some(set.entry().words(set.entry().usual)),
            },
            Self::BarSize => Some(crate::interface::i18n::label(SIZES[AUTO]).into()),
            Self::BarLabels => Some(tr!("common.off").into()),
            _ => None,
        }
    }

    /// Whether every word of `search` is about it.
    pub fn found(self, c: &Canvas, search: &str) -> bool {
        match self {
            Self::Key(command) => return key_bindings::matches(command, search),
            Self::Feature(feature) => return feature.found(search),
            Self::Part(part) => return part.found(search),
            _ => {}
        }
        let (tab, group) = self.cat();
        let about = self.about();
        let mut words = vec![
            crate::interface::i18n::label(tab.name()),
            crate::interface::i18n::label(group),
            self.name(),
            &about,
        ];
        match self {
            Self::Set(set) => match set.entry().kind {
                Kind::Choice(names) | Kind::Pointer(names) => {
                    words.extend(names.iter().map(|s| crate::interface::i18n::label(s)))
                }
                Kind::Color => words.push("colour theme hex"),
                Kind::Switch | Kind::Slide { .. } => {}
            },
            Self::BarSize => words.extend(SIZES.map(crate::interface::i18n::label)),
            Self::BarItems => {
                words.push("order show hide");
                words.extend(c.dock.items.iter().map(|(item, _)| item.name()));
            }
            Self::Sound(_) => words.push("play choose own music file"),
            Self::Model(which) => {
                words.extend(which.facts());
                words.push("download delete model license size language");
            }
            Self::Sample => words.push("play listen sample"),
            Self::Engine => words.push("download delete sympy python license size"),
            Self::Picture => {
                words.push("choose own picture photo wallpaper transparency gif mp4 video animated")
            }
            Self::Leave => words.push("Esc Escape cancel close"),
            _ => {}
        }
        let all = words.join(" ").to_lowercase();
        let search = search.to_lowercase();
        search.split_whitespace().all(|word| all.contains(word))
    }
}

/// How many of an area's lines are not as usual.
pub fn changed(c: &Canvas, tab: Tab) -> usize {
    Told::of(tab).filter(|told| told.changed(c)).count()
}

pub fn reset(c: &mut Canvas, tab: Tab) {
    for told in Told::of(tab) {
        told.reset(c);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_is_listed_once_and_found_by_its_name() {
        let mut c = Canvas::default();
        let all: Vec<Told> = Tab::ALL.into_iter().flat_map(Told::of).collect();
        let features = Feature::ALL.len() + Part::ALL.len();
        assert_eq!(all.len(), features + ENTRIES.len() + key_bindings::ALL.len() + 14 + usize::from(symbolic::WORKS));
        // Shortcuts are looked for by whole words, which has its own test.
        for told in all.iter().filter(|told| !matches!(told, Told::Key(_))) {
            assert!(told.found(&c, told.name()), "{}", told.key());
        }
        let hits = |c: &Canvas, words: &str| all.iter().filter(|t| t.found(c, words)).count();
        assert!(Told::Key(Command::Undo).found(&c, "ctrl z"));
        assert!(!Told::Key(Command::ZoomIn).found(&c, "ctrl z"));
        assert_eq!(hits(&c, "nothing like that"), 0);

        // Each is told apart from the usual, and goes back.
        put(&mut c, Set::LayersPanel, 0.0);
        change(&mut c, |dock| dock.labels = true);
        key_bindings::put(&mut c, Command::Undo, Vec::new());
        assert_eq!(
            Tab::ALL.map(|tab| changed(&c, tab)).iter().sum::<usize>(),
            3
        );
        for tab in Tab::ALL {
            reset(&mut c, tab);
        }
        assert_eq!(
            Tab::ALL.map(|tab| changed(&c, tab)).iter().sum::<usize>(),
            0
        );
    }
}
