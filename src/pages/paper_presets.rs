//! Named page settings: the ones Mugen comes with, and the user's own, kept between runs.

use crate::pages::paper::{FORMATS, Model, Paper, Unit};
use crate::interface::theme::starter;
use rune::prefs::Prefs;

const SAVED: &str = "presets";
const UNIT: &str = "unit";
const NAME_LIMIT: usize = 48;

#[derive(Clone, Debug, PartialEq)]
pub struct Preset {
    pub name: String,
    pub paper: Paper,
}

/// The user's presets and the unit lengths show in.
pub struct Presets {
    prefs: Prefs,
    saved: Vec<Preset>,
    /// Entries this version cannot read, written back untouched.
    unread: Vec<(String, Vec<f64>)>,
    unit: Unit,
}

impl Presets {
    /// Reads what is stored. Tests get an empty store that never touches the disk.
    pub fn open() -> Self {
        Self::read(Self::disk())
    }

    /// A store of its own that ends with the run.
    pub fn apart() -> Self {
        Self::read(Prefs::memory())
    }

    /// The store as it is on disk, for what has to be known before the window is there.
    pub fn disk() -> Prefs {
        if cfg!(test) {
            Prefs::memory()
        } else {
            Prefs::open("mugen")
        }
    }

    fn read(prefs: Prefs) -> Self {
        let stored: Vec<(String, Vec<f64>)> = prefs.get(SAVED).unwrap_or_default();
        let (mut saved, mut unread) = (Vec::new(), Vec::new());
        for (name, numbers) in stored {
            match Paper::load(&numbers) {
                Some(paper) => saved.push(Preset { name, paper }),
                None => unread.push((name, numbers)),
            }
        }
        let unit: Option<String> = prefs.get(UNIT);
        let unit = Unit::ALL
            .into_iter()
            .find(|u| unit.as_deref() == Some(u.name()))
            .unwrap_or_default();
        Self {
            prefs,
            saved,
            unread,
            unit,
        }
    }

    pub fn saved(&self) -> &[Preset] {
        &self.saved
    }

    pub fn unit(&self) -> Unit {
        self.unit
    }

    pub fn set_unit(&mut self, unit: Unit) {
        self.unit = unit;
        // The unit still holds for this run if the disk refuses, and `stored` tells.
        let _ = self.prefs.set(UNIT, unit.name());
    }

    /// The store everything Mugen remembers is kept in.
    pub fn prefs(&self) -> &Prefs {
        &self.prefs
    }

    pub fn prefs_mut(&mut self) -> &mut Prefs {
        &mut self.prefs
    }

    /// Whether the last change reached the disk.
    pub fn stored(&self) -> bool {
        self.prefs.last_save_ok()
    }

    /// Keeps `paper` as `name`. A preset of the user's with that name is replaced.
    pub fn save(&mut self, name: &str, paper: Paper) -> bool {
        let Some(name) = tidy(name) else {
            return false;
        };
        let paper = Paper {
            center: [0.0; 2],
            ..paper
        };
        match self.saved.iter_mut().find(|p| p.name == name) {
            Some(preset) => preset.paper = paper,
            None => self.saved.push(Preset { name, paper }),
        }
        self.store();
        true
    }

    /// Renames one, unless the name is empty or another has it.
    pub fn rename(&mut self, index: usize, name: &str) -> bool {
        let Some(name) = tidy(name) else {
            return false;
        };
        let taken = self.saved.iter().position(|p| p.name == name);
        if taken.is_some_and(|other| other != index) || index >= self.saved.len() {
            return false;
        }
        self.saved[index].name = name;
        self.store();
        true
    }

    pub fn remove(&mut self, index: usize) -> Option<(usize, Preset)> {
        if index >= self.saved.len() {
            return None;
        }
        let preset = self.saved.remove(index);
        self.store();
        Some((index, preset))
    }

    /// Puts back what `remove` took out.
    pub fn restore(&mut self, (index, preset): (usize, Preset)) {
        self.saved.insert(index.min(self.saved.len()), preset);
        self.store();
    }

    /// The name of the preset a page follows: the user's own first.
    pub fn named(&self, paper: &Paper) -> Option<String> {
        self.saved
            .iter()
            .find(|p| p.paper.same(paper))
            .map(|p| p.name.clone())
            .or_else(|| {
                starters()
                    .into_iter()
                    .find(|p| p.paper.same(paper))
                    .map(|p| crate::interface::i18n::label(&p.name).to_owned())
            })
    }

    fn store(&mut self) {
        let all: Vec<_> = self
            .saved
            .iter()
            .map(|p| (p.name.clone(), p.paper.save()))
            .chain(self.unread.iter().cloned())
            .collect();
        let _ = self.prefs.set(SAVED, &all);
    }
}

fn tidy(name: &str) -> Option<String> {
    let name: String = name.trim().chars().take(NAME_LIMIT).collect();
    (!name.is_empty()).then_some(name)
}

/// The presets Mugen comes with.
pub fn starters() -> Vec<Preset> {
    let blank = Paper::default();
    let mm = Unit::Mm.pixels(blank.dpi);
    let page = |name: &str, format: &str, wide: bool| {
        let format = FORMATS.iter().find(|f| f.name == format);
        let mut size = format.map_or(blank.size, |f| f.pixels(blank.dpi));
        if wide {
            size.reverse();
        }
        let paper = Paper {
            infinite: false,
            size,
            ..blank
        };
        (name.to_owned(), paper)
    };
    let endless = |name: &str| (name.to_owned(), blank);
    let printed =
        |(name, paper): (String, Paper), model: Model, cell: f64, look: [u32; 2]| Preset {
            name,
            paper: Paper {
                color: Some(look[0]),
                model_color: Some(look[1]),
                model,
                cell: [cell * mm; 2],
                ..paper
            },
        };
    let mut music = printed(
        page("Sheet music", "A4", false),
        Model::Music,
        2.0,
        starter::MUSIC,
    );
    music.paper.cell = Model::Music.usual(blank.dpi);
    vec![
        Preset {
            name: "Whiteboard".into(),
            paper: Paper {
                color: Some(starter::BOARD),
                ..blank
            },
        },
        Preset {
            name: "Dark Whiteboard".into(),
            paper: blank,
        },
        Preset {
            name: "Midnight".into(),
            paper: Paper {
                color: None,
                model: Model::Dots,
                cell: Model::Dots.usual(blank.dpi),
                ..blank
            },
        },
        printed(endless("Blueprint"), Model::Graph, 4.0, starter::BLUEPRINT),
        printed(
            endless("Chalkboard"),
            Model::Grid,
            12.0,
            starter::CHALKBOARD,
        ),
        printed(
            page("Lab notebook", "A4", false),
            Model::Graph,
            2.0,
            starter::LAB,
        ),
        printed(
            page("Chemistry", "A4", false),
            Model::Hexagons,
            5.0,
            starter::CHEMISTRY,
        ),
        Preset {
            paper: Paper {
                model_color: None,
                ..printed(page("", "A4", false), Model::Notebook, 7.1, starter::ESSAY).paper
            },
            name: "Essay".into(),
        },
        printed(
            page("Lecture notes", "Letter", false),
            Model::Cornell,
            7.1,
            starter::LECTURE,
        ),
        music,
        printed(
            page("Isometric sketch", "A3", true),
            Model::Isometric,
            8.0,
            starter::ISOMETRIC,
        ),
        printed(
            page("Slide", "Full HD", true),
            Model::Cross,
            30.0,
            starter::SLIDE,
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_outlive_the_app_and_unreadable_ones_are_kept() {
        let mut prefs = Prefs::memory();
        let odd = ("From the future".to_owned(), vec![1.0, 2.0]);
        prefs.set(SAVED, &vec![odd.clone()]).unwrap();
        let mut presets = Presets::read(prefs);
        assert!(presets.saved().is_empty());
        let paper = Paper {
            model: Model::Hexagons,
            center: [500.0, 40.0],
            ..Paper::default()
        };
        assert!(presets.save("  Organic  ", paper));
        assert!(!presets.save("   ", paper));
        presets.set_unit(Unit::In);

        let again = Presets::read(presets.prefs);
        assert_eq!(again.saved()[0].name, "Organic");
        assert!(again.saved()[0].paper.same(&paper));
        assert_eq!(again.unit(), Unit::In);
        assert_eq!(again.unread, [odd]);
        assert_eq!(again.named(&paper).as_deref(), Some("Organic"));
    }

    #[test]
    fn names_stay_unique_and_a_removed_preset_comes_back_in_place() {
        let mut presets = Presets::open();
        let paper = Paper::default();
        for name in ["A", "B", "C", "B"] {
            presets.save(name, paper);
        }
        assert_eq!(presets.saved().len(), 3);
        assert!(!presets.rename(0, "C") && !presets.rename(0, " "));
        assert!(presets.rename(0, "A") && presets.rename(0, "Z"));
        let removed = presets.remove(1).unwrap();
        assert_eq!(removed.1.name, "B");
        presets.restore(removed);
        let names: Vec<_> = presets.saved().iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["Z", "B", "C"]);
        assert!(presets.remove(9).is_none());
    }

    #[test]
    fn starters_are_distinct_and_survive_saving() {
        let all = starters();
        for (i, a) in all.iter().enumerate() {
            assert_eq!(Paper::load(&a.paper.save()), Some(a.paper), "{}", a.name);
            for b in &all[i + 1..] {
                assert!(a.name != b.name && !a.paper.same(&b.paper));
            }
        }
    }
}
