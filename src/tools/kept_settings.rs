//! The tools' settings, the user's presets, favorites and recent choices, as they are kept between
//! runs.

use super::Side;
use super::Tool;
use super::field;
use super::field::{Field, Value};
use super::fields;
use super::presets::{Preset, built_in, by_shape, whole};
use super::tool_options::Tools;
use crate::app::features;
use crate::app::features::owners::Owned;
use rune::prefs::Prefs;

pub(super) type Values = Vec<(String, String)>;

/// The tools' settings and what is kept with them.
pub struct Kit {
    pub now: Tools,
    pub presets: Vec<Preset>,
    pub favorites: Vec<String>,
    pub recent: Vec<String>,
    pub recent_fonts: Vec<String>,
    /// The LaTeX of the formulas placed last.
    pub recent_math: Vec<String>,
    /// The built-in preset of the pencil that was picked last, which is what the bar draws it as.
    /// Settings changed by hand leave it alone.
    pub pen: String,
    /// Whether its look comes from that preset. Until one is picked, only its picture in the bar does.
    pub(super) picked: bool,
    /// What the user has for settings that are off, while those are at their usual in `now`.
    kept: Values,
    /// Changed since it was last written.
    dirty: bool,
}

const RECENT: usize = 12;
const RECENT_FONTS: usize = 5;
/// What the pencil looks like until a preset is picked.
pub(super) const PEN: &str = "Pencil";
/// Where one of the user's own presets keeps what it was made from. It is no setting.
pub(super) const MADE_FROM: &str = "made-from";
/// The setting for what the Math tool does.
pub const SIDE: &str = "math.side";

impl Kit {
    pub fn read(prefs: &Prefs) -> Self {
        let mut now = Tools::default();
        let kept: Vec<(String, Vec<f64>)> = prefs.get("shape-values").unwrap_or_default();
        for (id, values) in kept {
            if let [a, b, c, radius] = values[..]
                && values.iter().all(|v| v.is_finite())
            {
                now.shapes.values.insert(id, ([a, b, c], radius));
            }
        }
        let stored: Values = prefs.get("tools").unwrap_or_default();
        for (id, value) in &stored {
            if let (Some(field), Some(value)) = (field(id), Value::load(value))
                && !id.starts_with("place.")
            {
                field.put(&mut now, &value);
            }
        }
        let pen = prefs.get("pen").unwrap_or_else(|| PEN.to_owned());
        // Before this was kept, a size of its own is what tells that the first one was picked.
        let sized = || stored.iter().any(|(id, _)| id == "ink.size");
        let picked = prefs.get("pen-picked").unwrap_or_else(|| pen != PEN || sized());
        let presets: Vec<(String, String, Values)> = prefs.get("tool-presets").unwrap_or_default();
        let presets = presets
            .into_iter()
            .filter_map(|(tool, name, values)| {
                let tool = Tool::ALL.into_iter().find(|t| t.key() == tool)?;
                Some(Preset { tool, name, values })
            })
            .collect();
        let mut kit = Self {
            now,
            presets,
            favorites: prefs.get("shape-favorites").unwrap_or_default(),
            recent: prefs.get("shape-recent").unwrap_or_default(),
            recent_fonts: prefs.get("font-recent").unwrap_or_default(),
            recent_math: prefs.get("math-recent").unwrap_or_default(),
            pen,
            picked,
            kept: Vec::new(),
            dirty: false,
        };
        kit.follow();
        kit
    }

    /// Puts every setting of a feature that is off to its usual, so that nothing new gets an effect
    /// without a control, and gives those that are back on what the user had.
    pub fn follow(&mut self) {
        for (id, saved) in std::mem::take(&mut self.kept) {
            match (field(&id), Value::load(&saved)) {
                (Some(field), Some(value)) if field.allowed() && features::owners::takes(field, &value) => {
                    field.put(&mut self.now, &value);
                }
                _ => self.kept.push((id, saved)),
            }
        }
        for field in Tool::ALL.into_iter().flat_map(fields) {
            let value = (field.get)(&self.now);
            // What a shape of its own kind has goes with that kind.
            if field.id.starts_with("place.")
                || by_shape(field)
                || features::owners::keeps(field)
                || field.allowed() && features::owners::takes(field, &value)
            {
                continue;
            }
            let usual = self.usual(field);
            if value != usual {
                if !self.kept.iter().any(|(id, _)| id == field.id) {
                    self.kept.push((field.id.to_owned(), value.save()));
                }
                field.put(&mut self.now, &usual);
            }
        }
    }

    /// What a setting is at while nobody can change it. A pen keeps the look it comes with.
    fn usual(&self, field: &Field) -> Value {
        let inked = field.id.starts_with("ink.") || field.id.starts_with("pencil.");
        let pen = (inked && self.picked)
            .then(|| built_in(Tool::Pencil).into_iter().find(|pen| pen.name == self.pen))
            .flatten();
        let own = pen.and_then(|pen| {
            let value = pen.values.iter().find(|(id, _)| id == field.id);
            value.and_then(|(_, value)| Value::load(value))
        });
        let value = own.unwrap_or_else(|| (field.get)(&self.now.base()));
        if features::owners::takes(field, &value) {
            return value;
        }
        let mut others = (0..field.choices().len()).map(Value::Pick);
        others.find(|other| features::owners::takes(field, other)).unwrap_or(value)
    }

    /// Sets what comes next, which is then also what a setting that was put aside has.
    pub(super) fn put(&mut self, field: &Field, value: &Value) {
        self.kept.retain(|(id, _)| id != field.id);
        field.put(&mut self.now, value);
        self.touch();
    }

    pub fn touch(&mut self) {
        self.dirty = true;
    }

    /// Writes what changed. The settings hold for this run even if the disk refuses.
    pub fn save(&mut self, prefs: &mut Prefs) {
        if !std::mem::take(&mut self.dirty) {
            return;
        }
        let base = Tools::default();
        // Only what differs is kept, so better defaults reach whoever never touched a setting.
        let changed: Values = Tool::ALL
            .into_iter()
            .flat_map(fields)
            .filter(|f| !f.id.starts_with("place.") && !by_shape(f))
            .map(|f| {
                let kept = self.kept.iter().find(|(id, _)| id == f.id);
                let kept = kept.and_then(|(_, value)| Value::load(value));
                (f, kept.unwrap_or_else(|| (f.get)(&self.now)))
            })
            .filter(|(f, value)| *value != (f.get)(&base))
            .map(|(f, value)| (f.id.to_owned(), value.save()))
            .collect();
        let values: Vec<(String, Vec<f64>)> = self
            .now
            .shapes
            .values
            .iter()
            .map(|(id, ([a, b, c], radius))| (id.clone(), vec![*a, *b, *c, *radius]))
            .collect();
        let presets: Vec<(String, String, Values)> = self
            .presets
            .iter()
            .map(|p| (p.tool.key().to_owned(), p.name.clone(), p.values.clone()))
            .collect();
        let _ = prefs.set("tools", &changed);
        let _ = prefs.set("shape-values", &values);
        let _ = prefs.set("tool-presets", &presets);
        let _ = prefs.set("shape-favorites", &self.favorites);
        let _ = prefs.set("shape-recent", &self.recent);
        let _ = prefs.set("font-recent", &self.recent_fonts);
        let _ = prefs.set("math-recent", &self.recent_math);
        let _ = prefs.set("pen", &self.pen);
        let _ = prefs.set("pen-picked", &self.picked);
    }

    pub fn used(&mut self, shape: &str) {
        self.recent.retain(|id| id != shape);
        self.recent.insert(0, shape.to_owned());
        self.recent.truncate(RECENT);
        self.touch();
    }

    pub fn used_font(&mut self, font: &str) {
        self.recent_fonts.retain(|name| name != font);
        self.recent_fonts.insert(0, font.to_owned());
        self.recent_fonts.truncate(RECENT_FONTS);
        self.touch();
    }

    /// Remembers the LaTeX of a formula, as many as the tool is set to.
    pub fn recall(&mut self, source: &str) {
        self.recent_math.retain(|known| known != source);
        self.recent_math.insert(0, source.to_owned());
        self.recent_math
            .truncate(self.now.math.latex.recent as usize);
        self.touch();
    }

    pub fn favor(&mut self, shape: &str) {
        if self.favorites.iter().any(|id| id == shape) {
            self.favorites.retain(|id| id != shape);
        } else {
            self.favorites.push(shape.to_owned());
        }
        self.touch();
    }

    /// Presets of a tool: what comes with it, then the user's own.
    pub fn presets_of(&self, tool: Tool) -> Vec<(Preset, bool)> {
        built_in(tool)
            .into_iter()
            .map(|p| (p, false))
            .chain(
                self.presets
                    .iter()
                    .filter(|p| p.tool == tool)
                    .map(|p| (p.clone(), true)),
            )
            .filter(|(p, own)| self.offers(p) && if *own { features::places::has("preset-save") } else { whole(p) })
            .collect()
    }

    /// Whether a preset is for the side of its tool that is picked. Only Math has sides.
    pub(super) fn offers(&self, preset: &Preset) -> bool {
        let graphs = self.now.math.side == Side::Visualization;
        preset.tool != Tool::Math || preset.graphs() == graphs
    }
}
