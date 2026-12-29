//! Text on the board: how it looks, how much room it takes and how it is painted. Shapes use the
//! same code for the words inside them.

pub mod code;
pub mod parts;

use super::blend::Blend;
use super::frame::{Frame, View};
use super::link::{self, Link};
use super::{AlignX, AlignY};
use crate::canvas::page_morph::Thread;
use crate::tools::field::choices;
use parts::{Parts, Style};
use rune::{Color, El, Family, Shadow, Span, TextDecoration, TextStyle, col, el, row, text};
use std::sync::OnceLock;

choices!(
    /// How a box and its words agree on a size.
    Sizing { Auto = "Fit text", Height = "Fixed width", Fixed = "Fixed box" }
);
choices!(
    /// What happens to words that do not fit a fixed box.
    Overflow { Show = "Show", Clip = "Clip", Ellipsis = "Ellipsis", Shrink = "Shrink text" }
);
choices!(List { None = "None", Bullet = "Bullets", Dash = "Dashes", Number = "1. 2. 3.", Letter = "a. b. c.", Check = "Boxes" });
choices!(Case { Typed = "As typed", Upper = "UPPER", Lower = "lower", Title = "Title Case", Sentence = "Sentence" });

/// Everything about a text but its words. Lengths are board points, shares are percentages.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub font: String,
    pub size: f64,
    pub weight: f64,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub color: Option<u32>,
    pub case: Case,
    pub align: AlignX,
    pub down: AlignY,
    pub line_gap: f64,
    pub letter_gap: f64,
    pub paragraph_gap: f64,
    pub list: List,
    pub indent: f64,
    pub fill: bool,
    pub fill_color: Option<u32>,
    pub fill_opacity: f64,
    pub border: f64,
    pub border_color: Option<u32>,
    pub radius: f64,
    pub padding: f64,
    pub shadow: bool,
    pub shadow_color: Option<u32>,
    pub shadow_opacity: f64,
    pub shadow_blur: f64,
    pub shadow_x: f64,
    pub shadow_y: f64,
    pub outline: f64,
    pub outline_color: Option<u32>,
    pub sizing: Sizing,
    pub overflow: Overflow,
    /// Degrees, for new boxes. A box on the board keeps its own in its frame.
    pub angle: f64,
    pub opacity: f64,
    pub blend: Blend,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            font: BUILT_IN.into(),
            size: 24.0,
            weight: 400.0,
            italic: false,
            underline: false,
            strike: false,
            color: None,
            case: Case::Typed,
            align: AlignX::Left,
            down: AlignY::Top,
            line_gap: 125.0,
            letter_gap: 0.0,
            paragraph_gap: 0.0,
            list: List::None,
            indent: 100.0,
            fill: false,
            fill_color: Some(crate::interface::theme::starter::NOTE),
            fill_opacity: 100.0,
            border: 0.0,
            border_color: None,
            radius: 0.0,
            padding: 6.0,
            shadow: false,
            shadow_color: Some(0),
            shadow_opacity: 35.0,
            shadow_blur: 12.0,
            shadow_x: 0.0,
            shadow_y: 4.0,
            outline: 0.0,
            outline_color: Some(0xff_ffff),
            sizing: Sizing::Auto,
            overflow: Overflow::Show,
            angle: 0.0,
            opacity: 100.0,
            blend: Blend::Normal,
        }
    }
}

/// The family that is built in.
const BUILT_IN: &str = "Inter";

/// The families this computer can show: the one built in, then what is installed, by name.
pub fn fonts() -> &'static [&'static str] {
    static FOUND: OnceLock<Vec<&'static str>> = OnceLock::new();
    FOUND.get_or_init(|| {
        let installed = rune::text::installed_families().iter().map(|f| f.name());
        std::iter::once(BUILT_IN)
            .chain(installed.filter(|name| *name != BUILT_IN))
            .collect()
    })
}

/// Families of `all` a search finds, best first.
pub fn found(all: &[&'static str], query: &str) -> Vec<&'static str> {
    let query = query.trim().to_lowercase();
    let tokens: Vec<&str> = query.split_whitespace().collect();
    let mut hits: Vec<(usize, &str)> = all
        .iter()
        .filter_map(|&font| {
            let name = font.to_lowercase();
            let starts = |token: &&str| name.split([' ', '-']).any(|word| word.starts_with(*token));
            let rank = if name.starts_with(&query) {
                0
            } else if tokens.iter().all(starts) {
                1
            } else if tokens.iter().all(|token| name.contains(token)) {
                2
            } else {
                return None;
            };
            Some((rank, font))
        })
        .collect();
    hits.sort_by_key(|(rank, _)| *rank);
    hits.into_iter().map(|(_, font)| font).collect()
}

pub fn family(name: &str) -> Family {
    if name == BUILT_IN {
        Family::Sans
    } else {
        Family::intern(name)
    }
}

/// The family that shows the name of one of [`fonts`]. Rune interns only so many names, and a
/// long list would use them up.
pub fn listed(name: &'static str) -> Family {
    // Symbol fonts draw signs for letters, which no one can read. They keep them at U+F020 and
    // on, as icon fonts do too, but have none of the punctuation of a font for words.
    let maps = |sign| rune::text::family_maps(name, sign) == Some(true);
    if name == BUILT_IN || maps('\u{f057}') && !maps('\u{2019}') {
        Family::Sans
    } else {
        Family::Named(name)
    }
}

/// The part of a box that lies in one of `size`.
fn within([x, y, w, h]: [f64; 4], size: [f64; 2]) -> Option<[f64; 4]> {
    let (l, t) = (x.max(0.0), y.max(0.0));
    let (r, b) = ((x + w).min(size[0]), (y + h).min(size[1]));
    (l < r && t < b).then_some([l, t, r - l, b - t])
}

/// Words without their case, for `places`.
pub fn folded(words: &str) -> Vec<char> {
    words.chars().flat_map(char::to_lowercase).collect()
}

/// The bytes of `line` that say `folded`, wherever they do, whatever their case.
pub fn places(line: &str, folded: &[char]) -> Vec<(usize, usize)> {
    // Letter by letter, as another case can take another number of bytes.
    let end = |from: usize| {
        let (mut left, mut at) = (folded, from);
        for letter in line[from..].chars() {
            if left.is_empty() {
                break;
            }
            for low in letter.to_lowercase() {
                match left.split_first() {
                    Some((next, rest)) if *next == low => left = rest,
                    Some(_) => return None,
                    None => break,
                }
            }
            at += letter.len_utf8();
        }
        (left.is_empty() && at > from).then_some(at)
    };
    let (mut all, mut past) = (Vec::new(), 0);
    for (from, _) in line.char_indices() {
        if from >= past
            && let Some(to) = end(from)
        {
            all.push((from, to));
            past = to;
        }
    }
    all
}

/// Puts `with` where the lines of `words` say `folded`: everywhere, or only at the `only`th place,
/// counted on in `met`. The styles around it stay. Returns how often.
pub fn swapped(
    words: &mut String,
    mut parts: Option<&mut Parts>,
    folded: &[char],
    with: &str,
    met: &mut usize,
    only: Option<usize>,
) -> usize {
    let (mut all, mut start) = (Vec::new(), 0);
    for line in words.split('\n') {
        all.extend((places(line, folded).into_iter()).map(|(a, b)| (start + a, start + b)));
        start += line.len() + 1;
    }
    let first = *met;
    *met += all.len();
    let picked = |i: &usize| only.is_none_or(|only| only == first + i);
    let picked: Vec<_> = (all.iter().enumerate())
        .filter(|(i, _)| picked(i))
        .map(|(_, place)| *place)
        .collect();
    // From the end, so that the places before stay right.
    for &(from, to) in picked.iter().rev() {
        words.replace_range(from..to, with);
        if let Some(parts) = &mut parts {
            parts.replaced(from, to, with.len());
        }
    }
    picked.len()
}

/// A highlight as it is painted: the page and dark or light words show through.
pub fn highlight(rgb: u32) -> Color {
    Color::srgb(rgb).alpha(0.42)
}

/// A line of a text as it breaks, measured from the top left of its box.
pub struct Row {
    /// What stands before it in a list.
    pub mark: Option<String>,
    /// The paragraph it is part of, in its case.
    pub line: std::sync::Arc<String>,
    pub range: std::ops::Range<usize>,
    /// Where the marks begin.
    pub left: f64,
    pub top: f64,
    /// Of the letters, which may have shrunk to fit.
    pub size: f64,
}

/// A paragraph where it stands in its box, measured from the box's top left.
pub struct Block {
    /// What stands before it in a list, at its left.
    pub mark: Option<String>,
    /// The words in their case, with their styled parts.
    pub words: String,
    pub spans: Vec<Span>,
    pub strokes: Vec<TextDecoration>,
    pub left: f64,
    pub top: f64,
    /// How much room the marks take, and the words after them.
    pub hang: f64,
    pub room: f64,
    /// The most lines that show.
    pub most: usize,
}

#[derive(Clone)]
pub struct TextBody {
    pub words: String,
    /// Words that look different from the rest.
    pub parts: Parts,
    pub look: Look,
    /// The language, if this is code. Empty stands for one that nobody named.
    pub lang: Option<String>,
    /// How far words that do not fit run past the box.
    spill: f64,
}

crate::file::stored!(TextBody { words, parts, look, lang, spill } or Self::new(String::new(), Look::default()), |it| it.parts.suit(&it.words));

impl TextBody {
    pub fn new(words: String, look: Look) -> Self {
        Self {
            words,
            parts: Parts::default(),
            look,
            lang: None,
            spill: 0.0,
        }
    }

    pub fn reach(&self) -> f64 {
        let look = &self.look;
        let shadow = if look.shadow {
            look.shadow_blur + look.shadow_x.abs().max(look.shadow_y.abs())
        } else {
            0.0
        };
        // Slanted and swashed letters lean out of their box.
        look.border + look.outline + self.spill + look.size * 0.25 + shadow
    }

    /// The frame that suits the words, holding the edge or corner they are aligned to.
    pub fn fit(&mut self, frame: &Frame) -> Frame {
        let look = &self.look;
        let pad = 2.0 * look.padding;
        let mut size = frame.size;
        let wrap = (look.sizing != Sizing::Auto).then(|| (size[0] - pad).max(1.0));
        let [w, h] = look.measure(&self.words, &self.parts, wrap);
        self.spill = 0.0;
        match look.sizing {
            Sizing::Auto => size = [w + pad, h + pad],
            Sizing::Height => size[1] = h + pad,
            Sizing::Fixed => {
                if look.overflow == Overflow::Show {
                    self.spill = (h + pad - size[1]).max(w + pad - size[0]).max(0.0);
                }
            }
        }
        let hold = [
            [-0.5, 0.0, 0.5][look.align as usize],
            [-0.5, 0.0, 0.5][look.down as usize],
        ];
        let still = Frame {
            flip: [false; 2],
            ..*frame
        };
        let kept = still.to_world([hold[0] * frame.size[0], hold[1] * frame.size[1]]);
        let next = Frame { size, ..still };
        let now = next.to_world([hold[0] * size[0], hold[1] * size[1]]);
        Frame {
            center: [0, 1].map(|i| next.center[i] + kept[i] - now[i]),
            ..next
        }
    }

    pub fn view(&self, frame: &Frame, view: &View, ink: Color) -> El {
        let look = &self.look;
        let z = view.zoom as f32;
        let [x, y] = view.point(frame.center);
        let [w, h] = frame.size.map(|v| (v * view.zoom) as f32);
        let shade = look
            .shadow_color
            .map_or(ink, Color::srgb)
            .alpha((look.shadow_opacity / 100.0) as f32);
        let mut place = el()
            .absolute(x - w / 2.0, y - h / 2.0)
            .size(w, h)
            .rotate(frame.angle as f32)
            .radius((look.radius * view.zoom) as f32);
        if look.fill {
            place = place.fill(
                look.fill_color
                    .map_or(ink, Color::srgb)
                    .alpha((look.fill_opacity / 100.0) as f32),
            );
        }
        if look.border > 0.0 {
            place = place.border(
                look.border as f32 * z,
                look.border_color.map_or(ink, Color::srgb),
            );
        }
        // A box casts the shadow. Without one, the letters do.
        let boxed = look.fill;
        if look.shadow && boxed {
            place = place.box_shadow(Shadow {
                x: look.shadow_x as f32 * z,
                y: look.shadow_y as f32 * z,
                blur: look.shadow_blur as f32 * z,
                spread: 0.0,
                color: shade,
                inset: false,
            });
        }
        let letters = (look.shadow && !boxed).then_some(shade);
        place.child(look.lay(
            &self.words,
            &self.shown(&self.words, &self.parts, ink),
            frame.size,
            view.zoom,
            self.word_ink(ink),
            letters,
        ))
    }

    pub fn lines(&self, frame: &Frame) -> Vec<Thread> {
        self.look.lines(&self.words, &self.parts, frame)
    }
}

impl Look {
    pub fn style(&self, zoom: f64) -> TextStyle {
        let size = self.size * zoom;
        let mut style = TextStyle::new(size as f32, self.weight as f32)
            .family(family(&self.font))
            .lh((size * self.line_gap / 100.0) as f32)
            .tracking((self.letter_gap * size / 100.0) as f32);
        style.italic = self.italic;
        style
    }

    /// Height of the words as they are typed: without lists or room between paragraphs.
    pub fn typing(&self, words: &str, parts: &Parts, wrap: Option<f64>) -> f64 {
        let spans = self.spans(words, parts, false);
        let words = if words.is_empty() || words.ends_with('\n') {
            format!("{words} ")
        } else {
            words.to_owned()
        };
        f64::from(rune::text::measure(&words, &spans, self.style(1.0), wrap.map(|w| w as f32)).1)
    }

    /// The styled parts of `words`, counted in the words as they show: in their case if `cased`.
    pub fn spans(&self, words: &str, parts: &Parts, cased: bool) -> Vec<Span> {
        self.stretches(words, parts, cased)
            .map(|(from, to, style)| Span {
                weight: style
                    .bold
                    .then(|| (self.weight + 200.0).clamp(700.0, 900.0) as f32),
                italic: style.italic,
                color: (style.color)
                    .or(style.link.is_some().then_some(link::INK))
                    .map(Color::srgb),
                mono: style.code,
                bg: (style.back.map(highlight))
                    .or(style.code.then(|| Color::srgb(0x808080).alpha(0.18))),
                ..Span::new(from, to)
            })
            .collect()
    }

    /// The lines under and through the styled parts, counted like `spans`.
    pub fn strokes(&self, words: &str, parts: &Parts, cased: bool) -> Vec<TextDecoration> {
        self.stretches(words, parts, cased)
            .flat_map(|(from, to, style)| {
                let under = (style.underline || style.link.is_some()) && !self.underline;
                let through = style.strike && !self.strike;
                [
                    under.then(|| TextDecoration::underline(from..to)),
                    through.then(|| TextDecoration::strikethrough(from..to)),
                ]
            })
            .flatten()
            .collect()
    }

    fn stretches<'a>(
        &'a self,
        words: &'a str,
        parts: &'a Parts,
        cased: bool,
    ) -> impl Iterator<Item = (usize, usize, Style)> + 'a {
        // Changing the case can change how many bytes a letter takes.
        let at = move |i: usize| {
            if cased && self.case != Case::Typed {
                self.cased(&words[..i]).len()
            } else {
                i
            }
        };
        parts
            .within(0, words.len())
            .map(move |(from, to, style)| (at(from), at(to), style))
    }

    fn cased(&self, words: &str) -> String {
        match self.case {
            Case::Typed => words.to_owned(),
            Case::Upper => words.to_uppercase(),
            Case::Lower => words.to_lowercase(),
            Case::Title => {
                let mut start = true;
                words
                    .chars()
                    .flat_map(|c| {
                        let first =
                            std::mem::replace(&mut start, !c.is_alphanumeric() && c != '\'');
                        let up: Vec<char> = if first {
                            c.to_uppercase().collect()
                        } else {
                            c.to_lowercase().collect()
                        };
                        up
                    })
                    .collect()
            }
            Case::Sentence => {
                let mut start = true;
                words
                    .chars()
                    .flat_map(|c| {
                        let first = start && c.is_alphabetic();
                        if c.is_alphanumeric() {
                            start = false;
                        } else if matches!(c, '.' | '!' | '?' | '\n') {
                            start = true;
                        }
                        let up: Vec<char> = if first {
                            c.to_uppercase().collect()
                        } else {
                            c.to_lowercase().collect()
                        };
                        up
                    })
                    .collect()
            }
        }
    }

    /// Room for list marks before every line.
    fn hang(&self) -> f64 {
        if self.list == List::None {
            0.0
        } else {
            self.size * 1.5 * self.indent / 100.0
        }
    }

    fn mark(&self, i: usize) -> String {
        match self.list {
            List::None => String::new(),
            List::Bullet => "•".into(),
            List::Dash => "–".into(),
            List::Check => "☐".into(),
            List::Number => format!("{}.", i + 1),
            List::Letter => {
                let (mut n, mut letters) = (i + 1, String::new());
                while n > 0 {
                    n -= 1;
                    letters.insert(0, char::from(b'a' + (n % 26) as u8));
                    n /= 26;
                }
                letters + "."
            }
        }
    }

    /// Width and height of the words, wrapped at `wrap`, without padding.
    pub fn measure(&self, words: &str, parts: &Parts, wrap: Option<f64>) -> [f64; 2] {
        let (style, hang) = (self.style(1.0), self.hang());
        let (mut width, mut height) = (0.0_f64, 0.0);
        for (i, (line, spans, _)) in self.paragraphs(words, parts).into_iter().enumerate() {
            let limit = wrap.map(|w| (w - hang).max(1.0) as f32);
            let (w, h) = rune::text::measure(&line, &spans, style, limit);
            width = width.max(f64::from(w) + hang);
            height += f64::from(h) + if i > 0 { self.paragraph_gap } else { 0.0 };
        }
        // Another zoom may round a letter up. A point to spare keeps the last word on its line.
        [width.ceil() + 1.0, height]
    }

    /// Every paragraph in its case, with its styled parts.
    fn paragraphs(
        &self,
        words: &str,
        parts: &Parts,
    ) -> Vec<(String, Vec<Span>, Vec<TextDecoration>)> {
        let mut start = 0;
        self.cased(words)
            .split('\n')
            .zip(words.split('\n'))
            .map(|(line, typed)| {
                let range = start..start + typed.len();
                start = range.end + 1;
                let line = if line.is_empty() { " " } else { line };
                let own = parts.part(range);
                (
                    line.to_owned(),
                    self.spans(typed, &own, true),
                    self.strokes(typed, &own, true),
                )
            })
            .collect()
    }

    /// The words inside a box of `size`, painted `zoom` as large.
    pub fn lay(
        &self,
        words: &str,
        parts: &Parts,
        size: [f64; 2],
        zoom: f64,
        ink: Color,
        shadow: Option<Color>,
    ) -> El {
        let pad = self.padding.min(size[0] / 2.0).min(size[1] / 2.0);
        let room = size.map(|v| (v - 2.0 * pad).max(1.0));
        let wrap = self.sizing != Sizing::Auto;
        let mut look = self.clone();
        if self.sizing == Sizing::Fixed && self.overflow == Overflow::Shrink {
            look.shrink(words, parts, room);
        }
        let look = &look;
        let z = zoom as f32;
        let style = look.style(zoom);
        let color = self.color.map_or(ink, Color::srgb);
        let hang = (look.hang() * zoom) as f32;
        let ellipsis = self.sizing == Sizing::Fixed && self.overflow == Overflow::Ellipsis;
        let mut left = room[1];
        let paragraphs = look.paragraphs(words, parts).into_iter().enumerate();
        let paragraphs = paragraphs.map(|(i, (line, spans, strokes))| {
            let words = |line: &str| {
                let mut words = text(line.to_owned())
                    .font(style)
                    .color(color)
                    .align(self.align.align());
                if self.underline {
                    words = words.text_decoration(TextDecoration::underline(0..line.len()));
                }
                if self.strike {
                    words = words.text_decoration(TextDecoration::strikethrough(0..line.len()));
                }
                if self.outline > 0.0 {
                    words = words.text_stroke(
                        self.outline as f32 * z,
                        self.outline_color.map_or(ink, Color::srgb),
                    );
                }
                if let Some(shade) = shadow {
                    words = words.text_shadow(
                        self.shadow_x as f32 * z,
                        self.shadow_y as f32 * z,
                        self.shadow_blur as f32 * z,
                        shade,
                    );
                }
                words
            };
            let tall = ellipsis.then(|| {
                let limit = Some((room[0] - look.hang()).max(1.0) as f32);
                f64::from(rune::text::measure(&line, &spans, look.style(1.0), limit).1)
            });
            let mut body = words(&line).spans(spans).text_decorations(strokes);
            if wrap {
                body = body.wrap();
            }
            if let Some(tall) = tall {
                let height = look.size * look.line_gap / 100.0;
                let fits = (left / height).floor().max(if i == 0 { 1.0 } else { 0.0 });
                left -= tall + look.paragraph_gap;
                if fits < 1.0 {
                    return el();
                }
                body = body.max_lines(fits as usize);
            }
            if hang > 0.0 {
                row()
                    .w_full()
                    .child(words(&look.mark(i)).w(hang).align(rune::Align::Start))
                    .child(body.grow(1.0).shrink())
            } else {
                body.w_full()
            }
        });
        let gap = (look.paragraph_gap * zoom) as f32;
        let column = col().w_full().gap(gap).children(paragraphs);
        let holder = col()
            .absolute(0.0, 0.0)
            .size((size[0] * zoom) as f32, (size[1] * zoom) as f32)
            .padding((pad * zoom) as f32);
        let holder = match self.down {
            AlignY::Top => holder,
            AlignY::Middle => holder.justify_center(),
            AlignY::Bottom => holder.justify_end(),
        };
        let clips = self.sizing == Sizing::Fixed
            && matches!(self.overflow, Overflow::Clip | Overflow::Ellipsis);
        let holder = holder.child(column.shrink_by(0.0));
        if clips {
            holder.clip_rounded(0.0)
        } else {
            holder
        }
    }

    /// The look the words have in a box of `size`, where they may be smaller, and its paragraphs.
    pub fn blocks(&self, words: &str, parts: &Parts, size: [f64; 2]) -> (Self, Vec<Block>) {
        // The same steps as in `lay`.
        let pad = self.padding.min(size[0] / 2.0).min(size[1] / 2.0);
        let room = size.map(|v| (v - 2.0 * pad).max(1.0));
        let mut look = self.clone();
        if self.sizing == Sizing::Fixed && self.overflow == Overflow::Shrink {
            look.shrink(words, parts, room);
        }
        let hang = look.hang();
        let ellipsis = self.sizing == Sizing::Fixed && self.overflow == Overflow::Ellipsis;
        let limit = look.wraps().then(|| (room[0] - hang).max(1.0) as f32);
        let line = look.size * look.line_gap / 100.0;
        let (mut left, mut y) = (room[1], 0.0);
        let mut all = Vec::new();
        for (i, (words, spans, strokes)) in look.paragraphs(words, parts).into_iter().enumerate() {
            let tall = f64::from(rune::text::measure(&words, &spans, look.style(1.0), limit).1);
            let (mut most, mut shown) = (usize::MAX, tall);
            if ellipsis {
                let fits = (left / line).floor().max(if i == 0 { 1.0 } else { 0.0 });
                left -= tall + look.paragraph_gap;
                most = fits as usize;
                shown = tall.min(fits * line);
            }
            all.push(Block {
                mark: (self.list != List::None).then(|| look.mark(i)),
                words,
                spans,
                strokes,
                left: pad,
                top: y,
                hang,
                room: room[0] - hang,
                most,
            });
            y += shown + look.paragraph_gap;
        }
        let free = room[1] - (y - look.paragraph_gap).max(0.0);
        let from = pad + free * [0.0, 0.5, 1.0][self.down as usize];
        all.iter_mut().for_each(|block| block.top += from);
        all.retain(|block| block.most > 0);
        (look, all)
    }

    /// Whether lines break to fit their box.
    pub fn wraps(&self) -> bool {
        self.sizing != Sizing::Auto
    }

    /// Every line as it breaks in a box of `size`, from the top. What the box hides is left out.
    pub fn rows(&self, words: &str, parts: &Parts, size: [f64; 2]) -> Vec<Row> {
        let (look, blocks) = self.blocks(words, parts, size);
        let mut all = Vec::new();
        for block in blocks {
            let limit = look.wraps().then(|| block.room.max(1.0) as f32);
            let broken = rune::text::measure_line_metrics_styled(
                &block.words,
                &block.spans,
                look.style(1.0),
                limit,
                Default::default(),
            );
            let line = std::sync::Arc::new(block.words);
            let mut mark = block.mark;
            all.extend(broken.into_iter().take(block.most).map(|row| Row {
                mark: mark.take(),
                line: line.clone(),
                range: row.range,
                left: block.left,
                top: block.top + f64::from(row.block_min),
                size: look.size,
            }));
        }
        all
    }

    /// Where a box of `size` says `folded`: for each time the boxes around it, one for every line
    /// it runs over, as `[x, y, width, height]` from the top left.
    pub fn found(
        &self,
        words: &str,
        parts: &Parts,
        size: [f64; 2],
        folded: &[char],
    ) -> Vec<Vec<[f64; 4]>> {
        let paragraphs = self.paragraphs(words, parts);
        let all: Vec<_> = (paragraphs.iter())
            .map(|(line, ..)| places(line, folded))
            .collect();
        self.boxed(words, parts, size, &all)
    }

    /// The words of a box of `size` that lead somewhere, with the boxes around them.
    pub fn linked(
        &self,
        words: &str,
        parts: &Parts,
        size: [f64; 2],
    ) -> Vec<(Link, Vec<[f64; 4]>)> {
        let (mut links, mut all, mut start) = (Vec::new(), Vec::new(), 0);
        for typed in words.split('\n') {
            let own = parts.part(start..start + typed.len());
            start += typed.len() + 1;
            let mut ranges: Vec<(usize, usize)> = Vec::new();
            for (from, to, style) in self.stretches(typed, &own, true) {
                let Some(link) = style.link else {
                    continue;
                };
                // Words of one link that look different are still one.
                match ranges.last_mut() {
                    Some(last) if last.1 == from && links.last() == Some(&link) => last.1 = to,
                    _ => {
                        ranges.push((from, to));
                        links.push(link);
                    }
                }
            }
            all.push(ranges);
        }
        let boxes = self.boxed(words, parts, size, &all);
        links.into_iter().zip(boxes).collect()
    }

    /// The boxes around stretches of the paragraphs, which are counted in the words in their case.
    // shortcut: takes every line to run from left to right, so in Arabic or Hebrew the box is on the
    // right line but may be beside the word, use the laid out text's own boxes once Rune shares them.
    fn boxed(
        &self,
        words: &str,
        parts: &Parts,
        size: [f64; 2],
        ranges: &[Vec<(usize, usize)>],
    ) -> Vec<Vec<[f64; 4]>> {
        if ranges.iter().all(Vec::is_empty) {
            return Vec::new();
        }
        let paragraphs = self.paragraphs(words, parts);
        // The same steps as in `lay`.
        let pad = self.padding.min(size[0] / 2.0).min(size[1] / 2.0);
        let room = size.map(|v| (v - 2.0 * pad).max(1.0));
        let mut look = self.clone();
        if self.sizing == Sizing::Fixed && self.overflow == Overflow::Shrink {
            look.shrink(words, parts, room);
        }
        let (style, hang) = (look.style(1.0), look.hang());
        let wrap = (self.sizing != Sizing::Auto).then_some(room[0]);
        let limit = wrap.map(|w| (w - hang).max(1.0) as f32);
        let [_, height] = look.measure(words, parts, wrap);
        let mut y = pad + (room[1] - height) * [0.0, 0.5, 1.0][self.down as usize];
        let hides = self.sizing == Sizing::Fixed
            && matches!(self.overflow, Overflow::Clip | Overflow::Ellipsis);
        let mut all = Vec::new();
        for ((line, spans, _), ranges) in paragraphs.into_iter().zip(ranges) {
            let wide = |from: usize, to: usize| {
                let own: Vec<Span> = spans
                    .iter()
                    .map(|s| Span {
                        start: s.start.clamp(from as u32, to as u32) - from as u32,
                        end: s.end.clamp(from as u32, to as u32) - from as u32,
                        ..s.clone()
                    })
                    .filter(|s| s.start < s.end)
                    .collect();
                f64::from(rune::text::measure(&line[from..to], &own, style, None).0)
            };
            let rows = rune::text::measure_line_metrics_styled(
                &line,
                &spans,
                style,
                limit,
                Default::default(),
            );
            for &(from, to) in ranges {
                let boxes = rows.iter().filter_map(|row| {
                    let (start, end) = (row.range.start, row.range.end);
                    let (from, to) = (from.max(start), to.min(end));
                    if from >= to {
                        return None;
                    }
                    let full = wide(start, start + line[start..end].trim_end().len());
                    let free = (room[0] - hang - full) * [0.0, 0.5, 1.0][self.align as usize];
                    // From the end back: spaces at the end of what is measured may not count.
                    let (right, width) = (wide(start, to), wide(from, to));
                    let top = f64::from(row.block_min);
                    let tall = f64::from(row.block_max) - top;
                    Some([pad + hang + free + right - width, y + top, width, tall])
                });
                let shown: Vec<_> = if hides {
                    boxes.filter_map(|b| within(b, size)).collect()
                } else {
                    boxes.collect()
                };
                // What the box hides is marked as the whole box.
                all.push(if shown.is_empty() {
                    vec![[0.0, 0.0, size[0], size[1]]]
                } else {
                    shown
                });
            }
            let (_, tall) = rune::text::measure(&line, &spans, style, limit);
            y += f64::from(tall) + look.paragraph_gap;
        }
        all
    }

    /// Makes the letters as large as the box allows, but no larger than they are.
    fn shrink(&mut self, words: &str, parts: &Parts, room: [f64; 2]) {
        let full = self.clone();
        let fits = |by: f64| {
            let mut look = full.clone();
            look.scale(by);
            look.measure(words, parts, Some(room[0]))[1] <= room[1]
        };
        if fits(1.0) {
            return;
        }
        let (mut low, mut high) = (0.05, 1.0);
        for _ in 0..7 {
            let middle = (low + high) / 2.0;
            if fits(middle) {
                low = middle
            } else {
                high = middle
            }
        }
        self.scale(low);
    }

    /// Makes everything about the letters `by` as large.
    pub fn scale(&mut self, by: f64) {
        self.size *= by;
        self.paragraph_gap *= by;
    }

    /// A stroke through the middle of every line, standing in for the words.
    pub fn lines(&self, words: &str, parts: &Parts, frame: &Frame) -> Vec<Thread> {
        let pad = self.padding;
        let room = (frame.size[0] - 2.0 * pad).max(1.0);
        let wrap = (self.sizing != Sizing::Auto).then_some(room);
        let [_, height] = self.measure(words, parts, wrap);
        let free = (frame.size[1] - 2.0 * pad - height).max(0.0);
        let mut y = pad - frame.size[1] / 2.0 + free * [0.0, 0.5, 1.0][self.down as usize];
        let tall = self.size * self.line_gap / 100.0;
        let mut lines = Vec::new();
        for (paragraph, spans, _) in self.paragraphs(words, parts) {
            if !paragraph.trim().is_empty() {
                let limit = wrap.map(|w| (w - self.hang()).max(1.0) as f32);
                let (w, h) = rune::text::measure(&paragraph, &spans, self.style(1.0), limit);
                let wide = f64::from(w).min(room);
                let x = -room / 2.0 + (room - wide) * [0.0, 0.5, 1.0][self.align as usize];
                for i in 0..(f64::from(h) / tall).round().max(1.0) as usize {
                    let at = y + tall * (i as f64 + 0.5);
                    lines.push(
                        [x, x + wide]
                            .map(|x| {
                                let [x, y] = frame.to_world([x, at]);
                                [x, y, self.size * 0.16]
                            })
                            .to_vec(),
                    );
                }
                y += f64::from(h);
            } else {
                y += tall;
            }
            y += self.paragraph_gap;
        }
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame() -> Frame {
        Frame::around([0.0, 0.0, 100.0, 40.0])
    }

    #[test]
    fn a_box_grows_with_its_words_from_the_edge_they_hold() {
        let mut body = TextBody::new("Hello".into(), Look::default());
        let small = body.fit(&frame());
        body.words = "Hello, wide world".into();
        let wide = body.fit(&small);
        assert!(wide.size[0] > small.size[0]);
        let left = |f: &Frame| f.center[0] - f.size[0] / 2.0;
        assert!(left(&small).abs() < 1e-6 && left(&wide).abs() < 1e-6);
        body.words = "One\nTwo\nThree".into();
        assert!(body.fit(&wide).size[1] > 2.5 * small.size[1] - 30.0);
    }

    #[test]
    fn a_fixed_width_wraps_and_a_fixed_box_spills() {
        let mut body = TextBody::new("several words that need to wrap".into(), Look::default());
        body.look.sizing = Sizing::Height;
        let fitted = body.fit(&frame());
        assert_eq!(fitted.size[0], 100.0);
        assert!(fitted.size[1] > 80.0);
        body.look.sizing = Sizing::Fixed;
        assert_eq!(body.fit(&frame()).size, [100.0, 40.0]);
        assert!(body.spill > 20.0);
        body.look
            .shrink(&body.words.clone(), &Parts::default(), [88.0, 28.0]);
        assert!(body.look.size < 24.0);
    }

    #[test]
    fn styled_words_keep_their_place_in_another_case_and_make_room() {
        let mut body = TextBody::new("straße\nis wide".into(), Look::default());
        let plain = body.fit(&frame()).size[0];
        let from = body.words.find("wide").unwrap();
        body.parts.restyle(3, 6, |s| s.back = Some(0xffff00));
        body.parts.restyle(from, from + 4, |s| s.bold = true);
        assert!(body.fit(&frame()).size[0] >= plain);
        body.look.case = Case::Upper;
        let lines = body.look.paragraphs(&body.words, &body.parts);
        // "ß" becomes "SS", which is as many bytes, and the second line counts from its own start.
        assert_eq!(&lines[0].0[3..6], "ASS");
        assert_eq!((lines[0].1[0].start, lines[0].1[0].end), (3, 6));
        assert_eq!((lines[1].1[0].start, lines[1].1[0].end), (3, 7));
        assert!(lines[1].1[0].weight.is_some() && lines[0].1[0].bg.is_some());
    }

    #[test]
    fn cases_and_list_marks() {
        let look = |case| Look {
            case,
            ..Look::default()
        };
        let words = "hello WORLD. it's me";
        assert_eq!(look(Case::Upper).cased(words), "HELLO WORLD. IT'S ME");
        assert_eq!(look(Case::Title).cased(words), "Hello World. It's Me");
        assert_eq!(look(Case::Sentence).cased(words), "Hello world. It's me");
        let letters = Look {
            list: List::Letter,
            ..Look::default()
        };
        assert_eq!(
            [0, 25, 26, 51].map(|i| letters.mark(i)),
            ["a.", "z.", "aa.", "az."]
        );
    }
}
