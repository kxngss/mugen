//! Settings described as data. One table per tool drives its panel, search,
//! reset, presets and what is kept between runs, so none of them can disagree.

use super::tool_options::Tools;

/// An enum whose variants have a name to show, in the order they are offered. New variants go
/// last: the position is what is stored.
macro_rules! choices {
    ($(#[$doc:meta])* $name:ident { $first:ident = $first_label:literal $(, $variant:ident = $label:literal)* $(,)? }) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
        pub enum $name { #[default] $first $(, $variant)* }
        impl $name {
            pub const ALL: &'static [Self] = &[Self::$first $(, Self::$variant)*];
            #[allow(dead_code)]
            pub const NAMES: &'static [&'static str] = &[$first_label $(, $label)*];
        }
        impl $crate::file::Stored for $name {
            fn store(&self) -> rune::rune_json::Value {
                $crate::file::Stored::store(&(*self as usize))
            }
            fn restore(from: &rune::rune_json::Value) -> Option<Self> {
                Self::ALL.get(<usize as $crate::file::Stored>::restore(from)?).copied()
            }
        }
    };
}
pub(crate) use choices;

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Num(f64),
    Flag(bool),
    Pick(usize),
    /// `None` follows the page's ink.
    Color(Option<u32>),
    Text(String),
}

impl Value {
    pub fn save(&self) -> String {
        match self {
            Self::Num(n) => format!("n{n}"),
            Self::Flag(on) => format!("b{}", u8::from(*on)),
            Self::Pick(i) => format!("p{i}"),
            Self::Color(None) => "c".into(),
            Self::Color(Some(rgb)) => format!("c{rgb:06x}"),
            Self::Text(text) => format!("t{text}"),
        }
    }

    pub fn load(saved: &str) -> Option<Self> {
        let kind = saved.chars().next()?;
        let rest = &saved[kind.len_utf8()..];
        Some(match kind {
            'n' => Self::Num(rest.parse().ok().filter(|n: &f64| n.is_finite())?),
            'b' => Self::Flag(rest == "1"),
            'p' => Self::Pick(rest.parse().ok()?),
            'c' if rest.is_empty() => Self::Color(None),
            'c' => Self::Color(Some(u32::from_str_radix(rest, 16).ok()? & 0xff_ffff)),
            't' => Self::Text(rest.to_owned()),
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Control {
    /// `curve` above 1 gives the low end of the range more room.
    Slider {
        min: f64,
        max: f64,
        step: f64,
        unit: &'static str,
        curve: f64,
    },
    Toggle,
    /// A switch that shows as an icon, in one strip with the ones next to it in the table.
    Mark,
    Choice(&'static [&'static str]),
    /// A choice with an icon over each name.
    Tiles(&'static [&'static str]),
    Color,
    Font,
    /// Words to type, with what stands there while there are none.
    Text(&'static str),
    /// The same over several lines.
    Lines(&'static str),
    /// The shape picker.
    Shapes,
    /// Buttons that arrange the selection.
    Actions,
}

pub struct Field {
    pub id: &'static str,
    pub label: &'static str,
    pub section: &'static str,
    /// More words search finds it by.
    pub words: &'static str,
    pub control: Control,
    pub get: fn(&Tools) -> Value,
    pub set: fn(&mut Tools, &Value),
    /// Whether it has an effect right now.
    pub shown: fn(&Tools) -> bool,
}

impl Field {
    /// Sets a value of the right kind, kept within the control's range.
    pub fn put(&self, tools: &mut Tools, value: &Value) {
        match (&self.control, value) {
            (Control::Slider { min, max, step, .. }, Value::Num(n)) if n.is_finite() => {
                let n = (n / step).round() * step;
                // Steps like 0.1 leave dust behind.
                let n = (n.clamp(*min, *max) * 1e4).round() / 1e4;
                (self.set)(tools, &Value::Num(n));
            }
            (Control::Choice(names) | Control::Tiles(names), Value::Pick(i))
                if *i < names.len() =>
            {
                (self.set)(tools, value)
            }
            (Control::Toggle | Control::Mark, Value::Flag(_))
            | (Control::Color, Value::Color(_))
            | (
                Control::Font | Control::Shapes | Control::Text(_) | Control::Lines(_),
                Value::Text(_),
            ) => (self.set)(tools, value),
            _ => {}
        }
    }

    /// The names of what can be picked.
    pub fn choices(&self) -> &'static [&'static str] {
        match self.control {
            Control::Choice(names) | Control::Tiles(names) => names,
            _ => &[],
        }
    }

    pub fn changed(&self, tools: &Tools) -> bool {
        (self.get)(tools) != (self.get)(&tools.base())
    }

    pub fn finds(&self, query: &str) -> bool {
        let all = format!(
            "{} {} {}",
            crate::interface::i18n::label(self.label),
            crate::interface::i18n::label(self.section),
            self.words
        )
        .to_lowercase();
        query
            .to_lowercase()
            .split_whitespace()
            .all(|word| all.contains(word))
    }
}

/// `min..max step unit` as a slider.
pub const fn slide(min: f64, max: f64, step: f64, unit: &'static str) -> Control {
    Control::Slider {
        min,
        max,
        step,
        unit,
        curve: 1.0,
    }
}

/// A slider with more room for small values.
pub const fn fine(min: f64, max: f64, step: f64, unit: &'static str) -> Control {
    Control::Slider {
        min,
        max,
        step,
        unit,
        curve: 2.5,
    }
}

/// One row of a table: `field!(id, label, section, words, control, kind path.to.value, |t| shown)`.
macro_rules! field {
    ($id:literal, $label:literal, $section:literal, $words:literal, $control:expr, num $($path:ident).+, $shown:expr) => {
        field!(@ $id, $label, $section, $words, $control, $shown,
            |t| Value::Num(t.$($path).+), |t, v| if let Value::Num(n) = v { t.$($path).+ = *n })
    };
    ($id:literal, $label:literal, $section:literal, $words:literal, flag $($path:ident).+, $shown:expr) => {
        field!(@ $id, $label, $section, $words, Control::Toggle, $shown,
            |t| Value::Flag(t.$($path).+), |t, v| if let Value::Flag(on) = v { t.$($path).+ = *on })
    };
    ($id:literal, $label:literal, $section:literal, $words:literal, mark $($path:ident).+, $shown:expr) => {
        field!(@ $id, $label, $section, $words, Control::Mark, $shown,
            |t| Value::Flag(t.$($path).+), |t, v| if let Value::Flag(on) = v { t.$($path).+ = *on })
    };
    ($id:literal, $label:literal, $section:literal, $words:literal, color $($path:ident).+, $shown:expr) => {
        field!(@ $id, $label, $section, $words, Control::Color, $shown,
            |t| Value::Color(t.$($path).+), |t, v| if let Value::Color(c) = v { t.$($path).+ = *c })
    };
    ($id:literal, $label:literal, $section:literal, $words:literal, pick $kind:ty, $($path:ident).+, $shown:expr) => {
        field!(@ $id, $label, $section, $words, Control::Choice(<$kind>::NAMES), $shown,
            |t| Value::Pick(t.$($path).+ as usize),
            |t, v| if let Value::Pick(i) = v && let Some(one) = <$kind>::ALL.get(*i) { t.$($path).+ = *one })
    };
    (@ $id:literal, $label:literal, $section:literal, $words:literal, $control:expr, $shown:expr, $get:expr, $set:expr) => {
        Field { id: $id, label: $label, section: $section, words: $words, control: $control, get: $get, set: $set, shown: $shown }
    };
}
pub(crate) use field;
