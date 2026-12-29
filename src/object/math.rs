//! Formulas. Only the LaTeX and the look are kept. The outlines are made from them whenever they are
//! drawn, so a formula is sharp at every size and can be changed at any time.

pub mod letters;
mod set;
pub mod tags;

pub use set::{Mark, Set, UNITS, Wrong, bare, cut, lit, set};

use super::AlignX;
use super::blend::Blend;
use super::data::over;
use super::frame::{Frame, View};
use super::text::places;
use crate::canvas::page_morph::Thread;
use crate::formats::scene::Matrix;
use crate::tools::field::choices;
use rune::{Color, El, Shape, el};
use std::sync::Arc;

choices!(
    /// The letters of a formula.
    Face {
        Classic = "Classic", Bold = "Bold", Upright = "Upright", Sans = "Sans serif",
        SansBold = "Bold sans", Typewriter = "Typewriter",
    }
);
choices!(
    /// Whether sums and fractions take all the room they like, or as little as in a line of words.
    Style { Display = "Display", Inline = "Inline" }
);

/// Everything about a formula but its LaTeX. Lengths are board points, shares are percentages.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub size: f64,
    pub color: Option<u32>,
    pub face: Face,
    pub style: Style,
    /// Where lines lie that are shorter than the longest.
    pub align: AlignX,
    pub line_gap: f64,
    pub padding: f64,
    pub fill: Option<u32>,
    pub fill_opacity: f64,
    pub border: f64,
    pub border_color: Option<u32>,
    pub radius: f64,
    pub shadow: bool,
    pub shadow_opacity: f64,
    pub shadow_blur: f64,
    pub shadow_y: f64,
    pub opacity: f64,
    pub blend: Blend,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            size: 32.0,
            color: None,
            face: Face::Classic,
            style: Style::Display,
            align: AlignX::Center,
            line_gap: 100.0,
            padding: 6.0,
            fill: Some(0xff_ffff),
            fill_opacity: 0.0,
            border: 0.0,
            border_color: None,
            radius: 0.0,
            shadow: false,
            shadow_opacity: 25.0,
            shadow_blur: 18.0,
            shadow_y: 6.0,
            opacity: 100.0,
            blend: Blend::Normal,
        }
    }
}

impl Look {
    /// Makes everything about it larger, as when it is dragged by a corner.
    pub fn scale(&mut self, by: f64) {
        for long in [
            &mut self.size,
            &mut self.padding,
            &mut self.border,
            &mut self.radius,
        ] {
            *long *= by;
        }
    }

    /// The colour of its letters. An automatic one keeps clear of the background.
    pub fn ink(&self, ink: Color) -> Color {
        match self.color {
            Some(own) => Color::srgb(own),
            None if self.fill_opacity > 50.0 => over(self.fill.map_or(ink, Color::srgb), ink),
            None => ink,
        }
    }
}

/// A colour for one letter, wherever it is in a formula.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Highlight {
    /// As it is in the LaTeX: `x`, or `\alpha`.
    pub letter: String,
    pub color: u32,
}

crate::file::stored!(Highlight { letter, color } or Self { letter: String::new(), color: 0 });

#[derive(Clone)]
pub struct MathBody {
    pub source: String,
    /// The commands of the user's own that are in it, so it reads the same on every computer.
    pub macros: Vec<[String; 2]>,
    pub look: Look,
    pub highlights: Vec<Highlight>,
}

crate::file::stored!(
    MathBody { source, macros, look, highlights } or Self::new("", &[], Look::default())
);

impl MathBody {
    /// `macros` are all there are. Those the formula uses go with it.
    pub fn new(source: &str, macros: &[[String; 2]], look: Look) -> Self {
        let mut used: Vec<[String; 2]> = Vec::new();
        let mut look_in = vec![source.to_owned()];
        while let Some(words) = look_in.pop() {
            for one in macros {
                if !used.contains(one) && says(&words, &one[0]) {
                    used.push(one.clone());
                    look_in.push(one[1].clone());
                }
            }
        }
        Self {
            source: source.into(),
            macros: used,
            look,
            highlights: Vec::new(),
        }
    }

    pub fn set(&self) -> Arc<Set> {
        lit(&self.source, &self.macros, &self.look, &self.highlights)
            .unwrap_or_else(|_| set::unset(&self.source))
    }

    /// The frame that holds it. The middle stays, or the side its lines keep to.
    pub fn fit(&self, frame: &Frame) -> Frame {
        let size = self.set().size;
        let size = size.map(|v| v * self.look.size + 2.0 * self.look.padding);
        let still = Frame {
            flip: [false; 2],
            ..*frame
        };
        let hold = [-0.5, 0.0, 0.5][self.look.align as usize];
        let by = (frame.size[0] - size[0]) * hold;
        Frame {
            center: still.to_world([by, 0.0]),
            size,
            ..still
        }
    }

    /// How far it is painted past its frame.
    pub fn reach(&self) -> f64 {
        let look = &self.look;
        let shadow = if look.shadow {
            look.shadow_blur * 1.5 + look.shadow_y.abs()
        } else {
            0.0
        };
        shadow + (self.set().spill * look.size - look.padding).max(0.0) + 1.0
    }

    /// From the outlines to the top left corner of the frame, `zoom` as large.
    pub fn place(&self, zoom: f64) -> Matrix {
        let [size, pad] = [self.look.size, self.look.padding].map(|v| v * zoom);
        Matrix([size, 0.0, 0.0, size, pad, pad])
    }

    pub fn view(&self, frame: &Frame, view: &View, ink: Color) -> El {
        let look = &self.look;
        let z = view.zoom;
        let [x, y] = view.point(frame.center);
        let [w, h] = frame.size.map(|v| (v * z) as f32);
        let radius = ((look.radius * z) as f32).min(w.min(h) / 2.0);
        let backed = look.fill_opacity > 0.0;
        let shade = Color::BLACK.alpha((look.shadow_opacity / 100.0) as f32);
        let [down, blur] = [look.shadow_y, look.shadow_blur].map(|v| (v * z) as f32);
        let mut back = el().absolute(0.0, 0.0).size(w, h).radius(radius);
        if backed {
            let fill = look.fill.map_or(ink, Color::srgb);
            back = back.fill(fill.alpha((look.fill_opacity / 100.0) as f32));
            if look.shadow {
                back = back.box_shadow(rune::Shadow {
                    x: 0.0,
                    y: down,
                    blur,
                    spread: 0.0,
                    color: shade,
                    inset: false,
                });
            }
        }
        let letters = self
            .set()
            .paint(Shape::new(), &self.place(z), look.ink(ink));
        let mut place = el()
            .absolute(x - w / 2.0, y - h / 2.0)
            .size(w, h)
            .rotate(frame.angle as f32)
            .child(back)
            .child(el().absolute(0.0, 0.0).size(w, h).shape(letters));
        if look.border > 0.0 {
            let color = look.border_color.map_or(look.ink(ink), Color::srgb);
            place = place.child(
                el().absolute(0.0, 0.0)
                    .size(w, h)
                    .radius(radius)
                    .border((look.border * z) as f32, color),
            );
        }
        if look.shadow && !backed {
            place = place.drop_shadow(0.0, down, blur, shade);
        }
        place
    }

    /// A stroke through the middle of every line, standing in for the letters.
    pub fn lines(&self, frame: &Frame) -> Vec<Thread> {
        let to = Matrix::of(frame)
            .after(&Matrix::moved(frame.size.map(|v| -v / 2.0)))
            .after(&self.place(1.0));
        let line = |&[from, end, y]: &[f64; 3]| -> Thread {
            let ends = [from, end].map(|x| to.at([x, y]));
            ends.map(|[x, y]| [x, y, self.look.size * 0.16]).to_vec()
        };
        self.set().rows.iter().map(line).collect()
    }

    /// The whole formula, if its LaTeX says `folded`. Spaces make no difference in LaTeX.
    pub fn found(&self, size: [f64; 2], folded: &[char]) -> Vec<Vec<[f64; 4]>> {
        let close = |words: &[char]| words.iter().filter(|c| !c.is_whitespace()).collect();
        let source: String = close(&self.source.chars().collect::<Vec<_>>());
        let wanted: String = close(folded);
        if places(&source, &wanted.chars().collect::<Vec<_>>()).is_empty() {
            return Vec::new();
        }
        vec![vec![[0.0, 0.0, size[0], size[1]]]]
    }

    /// Its letters where they lie in the world, for a small preview.
    pub fn sketch(
        &self,
        shape: Shape,
        frame: &Frame,
        origin: [f64; 2],
        zoom: f64,
        ink: Color,
    ) -> Shape {
        let to = Matrix::moved(origin)
            .after(&Matrix::scaled([zoom; 2]))
            .after(&Matrix::of(frame))
            .after(&Matrix::moved(frame.size.map(|v| -v / 2.0)))
            .after(&self.place(1.0));
        self.set().paint(shape, &to, self.look.ink(ink))
    }
}

/// Whether LaTeX has a command in it, and not only one that begins like it.
fn says(source: &str, name: &str) -> bool {
    source.match_indices(name).any(|(at, _)| {
        let rest = &source[at + name.len()..];
        !name.ends_with(char::is_alphabetic) || !rest.starts_with(char::is_alphabetic)
    })
}

/// The user's own commands, one in each line: `\R = \mathbb{R}`, or the way LaTeX has it. Lines
/// that define nothing are given back with their numbers.
pub fn macros(words: &str) -> (Vec<[String; 2]>, Vec<usize>) {
    let mut all: Vec<[String; 2]> = Vec::new();
    let mut odd = Vec::new();
    for (i, line) in words.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('%') {
            continue;
        }
        match defined(line) {
            // The last of two with the same name counts.
            Some(one) => {
                all.retain(|have| have[0] != one[0]);
                all.push(one);
            }
            None => odd.push(i),
        }
    }
    (all, odd)
}

fn defined(line: &str) -> Option<[String; 2]> {
    let named = |name: &str| -> Option<String> {
        let name = name.trim().trim_start_matches('{').trim_end_matches('}');
        let letters = name.trim().strip_prefix('\\')?;
        let word = !letters.is_empty() && letters.chars().all(|c| c.is_ascii_alphabetic());
        let sign = letters.chars().count() == 1 && !letters.starts_with(char::is_whitespace);
        (word || sign).then(|| format!("\\{letters}"))
    };
    let braced = |rest: &str| -> Option<String> {
        let inside = rest.trim().strip_prefix('{')?.strip_suffix('}')?;
        Some(inside.trim().to_owned())
    };
    for command in [
        r"\newcommand",
        r"\renewcommand",
        r"\providecommand",
        r"\DeclareMathOperator",
    ] {
        let Some(rest) = line.strip_prefix(command) else {
            continue;
        };
        let rest = rest.trim_start_matches('*').trim_start();
        let to = if rest.starts_with('{') {
            rest.find('}')? + 1
        } else {
            rest.find(['{', '['])?
        };
        let (name, mut body) = rest.split_at(to);
        // How many arguments there are shows in the body.
        if body.trim_start().starts_with('[') {
            body = &body[body.find(']')? + 1..];
        }
        let body = braced(body)?;
        let body = match command {
            r"\DeclareMathOperator" => format!(r"\operatorname{{{body}}}"),
            _ => body,
        };
        return Some([named(name)?, body]);
    }
    if let Some(rest) = line.strip_prefix(r"\def") {
        let (name, body) = rest.split_at(rest.find('{')?);
        return Some([named(name.split('#').next()?)?, braced(body)?]);
    }
    let (name, body) = line.split_once('=')?;
    let body = body.trim();
    (!body.is_empty()).then_some([named(name)?, body.to_owned()])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_formula_takes_along_the_commands_it_uses() {
        let words = "\\R = \\mathbb{R}\n\\Rn=\\R^n\n% a note\n\\newcommand{\\pair}[2]{(#1, #2)}\nodd\n\\DeclareMathOperator{\\rank}{rank}\n\\def\\half{\\frac12}";
        let (all, odd) = macros(words);
        assert_eq!(all.len(), 5);
        assert_eq!(odd, [4]);
        assert_eq!(all[2], [r"\pair", "(#1, #2)"]);
        assert_eq!(all[3], [r"\rank", r"\operatorname{rank}"]);
        let used = |source: &str| -> Vec<String> {
            let body = MathBody::new(source, &all, Look::default());
            body.macros.into_iter().map(|[name, _]| name).collect()
        };
        assert_eq!(used(r"x \in \Rn"), [r"\Rn", r"\R"], "and those they use");
        assert_eq!(used(r"\half"), [r"\half"]);
        assert!(used("x+1").is_empty());
        let body = MathBody::new(r"\pair{a}{b}", &all, Look::default());
        assert!(set(&body.source, &body.macros, &body.look).is_ok());
    }

    #[test]
    fn a_frame_grows_from_the_middle_or_the_side_its_lines_keep_to() {
        let old = Frame::around([0.0, 0.0, 100.0, 40.0]);
        let fit = |align| {
            let look = Look {
                align,
                ..Look::default()
            };
            MathBody::new("a+b+c+d+e+f+g", &[], look).fit(&old)
        };
        let middle = fit(AlignX::Center);
        assert!(middle.size[0] > 150.0);
        assert_eq!(middle.center, old.center);
        assert!(fit(AlignX::Left).bounds(0.0)[0].abs() < 1e-9);
    }
}
