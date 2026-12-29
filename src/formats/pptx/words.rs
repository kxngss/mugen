//! The words of a presentation. What a letter looks like is said in up to six places, from the
//! letter itself down to the presentation, and the first that says it counts.
//!
//! A text in Mugen has one size, one font and one side it keeps to, so the paragraphs of a box
//! that differ in these become texts of their own, one under the other.

use super::super::Notes;
use super::pack::{Node, Part};
use super::paint::{Ink, Paint, Palette, UNIT};
use crate::formats::object_builders::{self, HAND, MONO, SERIF};
use crate::object::frame::Frame;
use crate::object::link::Link;
use crate::object::text::parts::{Parts, Style};
use crate::object::text::{List, Look, Sizing, TextBody};
use crate::object::{AlignX, AlignY, Body, Object};
use std::collections::HashMap;

/// Pixels in a point.
const POINT: f64 = 96.0 / 72.0;
/// How high a line is, as a share of its letters, where nothing else is said.
const LINE: f64 = 1.2;

/// A place that says what words look like.
#[derive(Clone, Copy)]
pub enum Say<'a> {
    /// Lists by level, as shapes, layouts and masters have them.
    Levels(&'a Node),
    /// The font and colour that come with the style of a shape.
    Style(&'a Node),
}

/// Everything that says what the words of a box look like, the strongest first.
pub struct Voice<'a> {
    pub says: Vec<Say<'a>>,
    pub palette: &'a Palette<'a>,
    /// Where the links of the words lead.
    pub part: &'a Part,
    /// What a slide of this name has for a place among the pages.
    pub pages: &'a HashMap<String, usize>,
}

#[derive(Clone, Copy)]
enum Run<'a> {
    Own(&'a Node),
    Style(&'a Node),
}

/// Those that say more than a font and a colour.
fn owned<'a>(says: &[Run<'a>]) -> Vec<&'a Node> {
    let own = |run: &Run<'a>| match run {
        Run::Own(node) => Some(*node),
        Run::Style(_) => None,
    };
    says.iter().filter_map(own).collect()
}

/// Paragraphs that look alike.
#[derive(Clone)]
struct Block {
    words: String,
    styles: Vec<(usize, usize, Letters)>,
    size: f64,
    font: String,
    align: AlignX,
    list: List,
    /// Where the marks of the list begin and where the words do.
    left: [f64; 2],
    line: f64,
    gap: f64,
    /// Room over and under it.
    before: f64,
    after: f64,
    count: usize,
    /// Whether there is nothing to see of it.
    bare: bool,
}

#[derive(Clone, Debug, PartialEq)]
struct Letters {
    size: f64,
    font: String,
    ink: Ink,
    spread: f64,
    bold: bool,
    italic: bool,
    under: bool,
    strike: bool,
    back: Option<u32>,
    link: Option<Link>,
    /// Raised or lowered.
    off: bool,
}

/// Words that all look the same.
pub struct Plain {
    pub words: String,
    pub size: f64,
    pub font: String,
    pub bold: bool,
    pub ink: Ink,
    pub align: AlignX,
}

impl Plain {
    /// Whether they look like others where a table has one look for all.
    pub fn like(&self, other: &Self) -> bool {
        (self.size, &self.font, self.ink) == (other.size, &other.font, other.ink)
    }
}

/// How the words of a box lie in it.
#[derive(Clone, Copy)]
pub struct Setting {
    /// Left, top, right and bottom.
    pub room: [f64; 4],
    pub down: AlignY,
    pub wraps: bool,
    /// What the letters and the lines between them are made smaller by, to fit.
    pub shrink: [f64; 2],
    /// Clockwise, in degrees.
    pub turn: f64,
}

impl Setting {
    /// From the settings of a box and of what it takes after, the strongest first.
    pub fn of(all: &[&Node]) -> Self {
        let first = |key: &str| all.iter().find_map(|node| node.get(key));
        let inset = |key: &str, usual: f64| {
            let own = all.iter().find_map(|node| node.number(key));
            own.unwrap_or(usual) * UNIT
        };
        let shrink = (all.iter())
            .find(|node| ["normAutofit", "spAutoFit", "noAutofit"].iter().any(|n| node.child(n).is_some()))
            .and_then(|node| node.child("normAutofit"));
        let turn = all.iter().find_map(|node| node.number("rot")).unwrap_or(0.0) / 60_000.0;
        Self {
            room: [
                inset("lIns", 91_440.0),
                inset("tIns", 45_720.0),
                inset("rIns", 91_440.0),
                inset("bIns", 45_720.0),
            ],
            down: match first("anchor") {
                Some("ctr") => AlignY::Middle,
                Some("b") => AlignY::Bottom,
                _ => AlignY::Top,
            },
            wraps: first("wrap") != Some("none"),
            shrink: [
                shrink.and_then(|one| one.share("fontScale")).unwrap_or(1.0),
                1.0 - shrink.and_then(|one| one.share("lnSpcReduction")).unwrap_or(0.0),
            ],
            turn: turn
                + match first("vert") {
                    Some("vert" | "eaVert") => 90.0,
                    Some("vert270") => 270.0,
                    _ => 0.0,
                },
        }
    }
}

impl<'a> Voice<'a> {
    /// What the lists say about paragraphs of a level.
    fn levels(&self, level: usize) -> Vec<Run<'a>> {
        let own = format!("lvl{}pPr", level + 1);
        let mut all = Vec::new();
        for say in &self.says {
            match say {
                Say::Levels(list) => {
                    let both = [list.child(&own), list.child("defPPr")];
                    all.extend(both.into_iter().flatten().map(Run::Own));
                }
                Say::Style(font) => all.push(Run::Style(font)),
            }
        }
        all
    }

    /// The family a name in the file stands for.
    fn font(&self, name: &str, notes: &mut Notes) -> String {
        let (scheme, rest) = match name.strip_prefix('+') {
            Some(rest) => (Some(if rest.starts_with("mj") { "majorFont" } else { "minorFont" }), rest),
            None => (None, name),
        };
        let latin = |scheme: &str| {
            let fonts = self.palette.theme.root.down(&["themeElements", "fontScheme", scheme])?;
            let kind = if rest.ends_with("ea") { "ea" } else { "latin" };
            let own = fonts.child(kind).and_then(|one| one.get("typeface"));
            own.filter(|name| !name.is_empty())
                .or_else(|| fonts.child("latin")?.get("typeface"))
        };
        let name = scheme.map_or(Some(name), latin).unwrap_or_default();
        let mut wanted = vec![name];
        wanted.extend::<&[&str]>(match object_builders::face(name) {
            object_builders::Face::Serif => &SERIF,
            object_builders::Face::Mono => &MONO,
            object_builders::Face::Hand => &HAND,
            object_builders::Face::Sans => &["Aptos", "Calibri", "Carlito", "Arial", "Helvetica Neue", "Liberation Sans"],
        });
        let font = object_builders::font(&wanted);
        if !name.is_empty() && !font.eq_ignore_ascii_case(name) {
            notes.add(tr!("infinity.excalidraw.a_font_this_computer_does_not_have"));
        }
        font.to_owned()
    }

    fn letters(&self, says: &[Run], notes: &mut Notes) -> Letters {
        let nodes = owned(says);
        let first = |key: &str| nodes.iter().find_map(|node| node.get(key));
        let number = |key: &str| nodes.iter().find_map(|node| node.number(key));
        let link = nodes.first().and_then(|node| self.link(node, notes));
        let ink = says.iter().find_map(|run| match run {
            Run::Own(node) => match self.palette.paint(node, None)? {
                Paint::Solid(ink) => Some(ink),
                Paint::Ramp([ink, _], ..) => Some(ink),
                Paint::Pattern(_, [ink, _]) => Some(ink),
                Paint::None => Some(Ink { rgb: 0, alpha: 0.0 }),
                Paint::Picture(_) | Paint::Group => None,
            },
            Run::Style(font) => self.palette.color(font, None),
        });
        let face = says.iter().find_map(|run| match run {
            Run::Own(node) => node.child("latin")?.get("typeface"),
            Run::Style(font) => match font.get("idx") {
                Some("major") => Some("+mj-lt"),
                Some("minor") => Some("+mn-lt"),
                _ => None,
            },
        });
        let mut ink = ink
            .or_else(|| self.palette.scheme("tx1"))
            .unwrap_or(Ink { rgb: 0, alpha: 1.0 });
        if link.is_some() {
            ink = self.palette.scheme("hlink").unwrap_or(ink);
        }
        Letters {
            size: (number("sz").unwrap_or(1800.0) / 100.0 * POINT).clamp(1.0, 4000.0),
            font: self.font(face.unwrap_or("+mn-lt"), notes),
            ink,
            spread: number("spc").unwrap_or(0.0) / 100.0 * POINT,
            bold: matches!(first("b"), Some("1" | "true")),
            italic: matches!(first("i"), Some("1" | "true")),
            under: first("u").is_some_and(|kind| kind != "none"),
            strike: first("strike").is_some_and(|kind| kind != "noStrike"),
            back: nodes
                .iter()
                .find_map(|node| self.palette.color(node.child("highlight")?, None))
                .map(|ink| ink.rgb),
            link,
            off: number("baseline").is_some_and(|by| by != 0.0),
        }
    }

    /// Where a click on something leads.
    pub fn link(&self, holder: &Node, notes: &mut Notes) -> Option<Link> {
        let click = holder.child("hlinkClick")?;
        let relation = click.get("r:id").and_then(|id| self.part.relation(id));
        let link = relation.and_then(|to| match to.outside {
            true => Link::typed(&to.target),
            false => self.pages.get(&to.target.to_lowercase()).map(|at| Link::Page(*at as u64)),
        });
        if link.is_none() {
            notes.add(tr!("infinity.excalidraw.a_link_was_left_out"));
        }
        link
    }

    /// The paragraphs of a box, those that look alike together.
    fn blocks(&self, body: &Node, shrink: [f64; 2], notes: &mut Notes) -> Vec<Block> {
        let mut all: Vec<Block> = Vec::new();
        // How far each level has counted.
        let mut counted = [0_usize; 9];
        for paragraph in body.all("p") {
            let own = paragraph.child("pPr");
            let level = own.and_then(|own| own.number("lvl")).unwrap_or(0.0).clamp(0.0, 8.0) as usize;
            let levels = self.levels(level);
            let nodes: Vec<&Node> = own.into_iter().chain(owned(&levels)).collect();
            let first = |key: &str| nodes.iter().find_map(|node| node.get(key));
            let number = |key: &str| nodes.iter().find_map(|node| node.number(key));
            // The usual letters of the paragraph, under those of a run.
            let usual: Vec<Run> = levels
                .iter()
                .filter_map(|run| match run {
                    Run::Own(node) => node.child("defRPr").map(Run::Own),
                    style => Some(*style),
                })
                .collect();
            let letters = |own: Option<&Node>, notes: &mut Notes| {
                let says: Vec<Run> = own.map(Run::Own).into_iter().chain(usual.iter().copied()).collect();
                let mut letters = self.letters(&says, notes);
                letters.size *= shrink[0];
                letters
            };

            let mark = nodes.iter().find_map(|node| {
                node.kids.iter().find(|kid| {
                    matches!(kid.name.as_str(), "buNone" | "buChar" | "buAutoNum" | "buBlip")
                })
            });
            let list = match mark.map(|mark| (mark.name.as_str(), mark)) {
                Some(("buChar", mark)) => match mark.get("char").unwrap_or_default() {
                    "-" | "–" | "—" => List::Dash,
                    "☐" | "□" | "❑" | "q" => List::Check,
                    _ => List::Bullet,
                },
                Some(("buBlip", _)) => List::Bullet,
                Some(("buAutoNum", mark)) => match mark.get("type") {
                    Some(kind) if kind.starts_with("alpha") => List::Letter,
                    _ => List::Number,
                },
                _ => List::None,
            };

            let (mut words, mut styles) = (String::new(), Vec::new());
            for piece in &paragraph.kids {
                let said = match piece.name.as_str() {
                    // A new line within a paragraph would start another in a list.
                    "br" if list == List::None => "\n".to_owned(),
                    "br" => " ".to_owned(),
                    "r" | "fld" => piece.child("t").map_or(String::new(), |t| {
                        let plain = t.text.replace("_x000B_", "\n").replace(['\u{b}', '\u{2028}'], "\n");
                        plain.chars().filter(|c| !c.is_control() || *c == '\n').collect()
                    }),
                    _ => continue,
                };
                let own = piece.child("rPr");
                let mut all = own.into_iter().chain(owned(&usual));
                let capitals = all.find_map(|node| node.get("cap"));
                let said = match capitals {
                    Some("all") => said.to_uppercase(),
                    _ => said,
                };
                let from = words.len();
                words.push_str(&said);
                if !said.trim().is_empty() {
                    styles.push((from, words.len(), letters(own, notes)));
                }
            }
            let bare = styles.is_empty();
            let list = if bare { List::None } else { list };
            if list == List::None && !bare {
                counted[level..].fill(0);
            } else if !bare {
                counted[level + 1..].fill(0);
                let from = mark.and_then(|mark| mark.number("startAt")).unwrap_or(1.0);
                if counted[level] == 0 {
                    counted[level] = from.clamp(1.0, 1e4) as usize - 1;
                }
                counted[level] += 1;
            }

            // The size and font of most of its letters are those of all.
            let lead = most(&styles).unwrap_or_else(|| letters(paragraph.child("endParaRPr"), &mut Notes::default()));
            let mixed = |one: &Letters| (one.size - lead.size).abs() > 0.5 || one.font != lead.font;
            if styles.iter().any(|(.., one)| mixed(one) || one.off) {
                notes.add(tr!("infinity.pptx.letters_of_another_size_or_font_became"));
            }
            let spacing = |key: &str, whole: f64| {
                let held = nodes.iter().find_map(|node| node.child(key))?;
                match held.kids.first()? {
                    one if one.name == "spcPts" => one.number("val").map(|v| v / 100.0 * POINT),
                    one => one.share("val").map(|share| share * whole),
                }
            };
            let line = spacing("lnSpc", lead.size * LINE).unwrap_or(lead.size * LINE) * shrink[1];
            let left = number("marL").unwrap_or(0.0) * UNIT;
            let mark = if list == List::None {
                left
            } else {
                (left + number("indent").unwrap_or(0.0) * UNIT).max(0.0)
            };
            let block = Block {
                styles,
                size: lead.size,
                font: lead.font,
                align: match first("algn") {
                    Some("ctr") => AlignX::Center,
                    Some("r") => AlignX::Right,
                    _ => AlignX::Left,
                },
                list,
                left: [mark, left.max(mark)],
                line: (line / lead.size * 100.0).clamp(50.0, 500.0),
                gap: 0.0,
                before: spacing("spcBef", lead.size * LINE).unwrap_or(0.0),
                after: spacing("spcAft", lead.size * LINE).unwrap_or(0.0),
                count: 1,
                bare,
                words,
            };
            let at = counted[level];
            join(&mut all, block, at);
        }
        all
    }

    /// The words of a box where they all have to look alike, as in a table.
    pub fn plain(&self, body: &Node, notes: &mut Notes) -> Option<Plain> {
        let blocks = self.blocks(body, [1.0; 2], notes);
        let first = blocks.iter().find(|block| !block.bare)?;
        let (_, _, look) = first.settled(true);
        let words: Vec<&str> = blocks.iter().map(|block| block.words.as_str()).collect();
        Some(Plain {
            words: words.join("\n").trim_end().to_owned(),
            size: look.size,
            font: look.font,
            bold: look.weight > 400.0,
            ink: Ink {
                rgb: look.color.unwrap_or(0),
                alpha: 1.0,
            },
            align: look.align,
        })
    }

    /// The texts of a box, lying in `frame`, which is turned as they are. `held` is a shape that
    /// takes the words itself if they are one text in the middle of it.
    pub fn say(
        &self,
        body: &Node,
        frame: Frame,
        setting: &Setting,
        mut held: Option<&mut Object>,
        notes: &mut Notes,
    ) -> Vec<Object> {
        let mut blocks = self.blocks(body, setting.shrink, notes);
        // Lines without a word at the end only take room there.
        while blocks.last().is_some_and(|block| block.bare) {
            blocks.pop();
        }
        let mut frame = Frame {
            angle: frame.angle + setting.turn.to_radians(),
            flip: [false; 2],
            ..frame
        };
        let quarter = (setting.turn / 90.0).round().rem_euclid(2.0) == 1.0;
        if quarter {
            frame.size.reverse();
        }
        let [w, h] = frame.size;
        let [l, t, r, b] = setting.room;
        let wide = (w - l - r).max(1.0);

        if let ([block], Some(object)) = (&blocks[..], held.as_deref_mut())
            && let Body::Shape(shape) = &mut object.body
            && shape.entry.has_text()
            && !shape.entry.is_path()
            && setting.turn == 0.0
            && (block.align, setting.down, block.list) == (AlignX::Center, AlignY::Middle, List::None)
        {
            let (words, parts, look) = block.settled(setting.wraps);
            let broke = setting.wraps && look.measure(&words, &parts, None)[0] > wide;
            shape.look.text = Look {
                down: AlignY::Middle,
                padding: 0.0,
                ..look
            };
            (shape.words, shape.parts) = (words, parts);
            object_builders::label(object, broke);
            return Vec::new();
        }

        let sized: Vec<(TextBody, f64, f64, [f64; 2])> = blocks
            .iter()
            .map(|block| {
                let (words, parts, mut look) = block.settled(setting.wraps);
                let room = (wide - block.left[0]).max(1.0);
                let free = look.measure(&words, &parts, None)[0];
                // Another font can be a little wider. One line stays one then.
                if look.sizing != Sizing::Auto && free > room && free < room * 1.08 && block.count == 1 {
                    look.sizing = Sizing::Auto;
                }
                let wrap = (look.sizing != Sizing::Auto).then_some(room);
                let high = look.measure(&words, &parts, wrap)[1];
                let mut body = TextBody::new(words, look);
                body.parts = parts;
                (body, room, high, [block.before, block.after])
            })
            .collect();
        let mut whole = 0.0;
        for (i, (_, _, high, [before, _])) in sized.iter().enumerate() {
            let over = if i == 0 { 0.0 } else { before + sized[i - 1].3[1] };
            whole += high + over;
        }
        let mut y = match setting.down {
            AlignY::Top => t - h / 2.0,
            AlignY::Middle => (t - b) / 2.0 - whole / 2.0,
            AlignY::Bottom => h / 2.0 - b - whole,
        };
        let mut all = Vec::new();
        let mut under = 0.0;
        for (i, ((mut body, room, high, [before, after]), block)) in sized.into_iter().zip(&blocks).enumerate() {
            y += if i == 0 { 0.0 } else { before + under };
            under = after;
            if !block.bare {
                let middle = [l + block.left[0] + room / 2.0 - w / 2.0, y + high / 2.0];
                let place = Frame {
                    center: frame.to_world(middle),
                    size: [room, high],
                    ..frame
                };
                let place = body.fit(&place);
                all.push(Object::new(place, Body::Text(body)));
            }
            y += high;
        }
        all
    }
}

/// What most letters look like.
fn most(styles: &[(usize, usize, Letters)]) -> Option<Letters> {
    let share = |one: &Letters| -> usize {
        let same = styles.iter().filter(|(.., other)| (other.size, &other.font) == (one.size, &one.font));
        same.map(|(from, to, _)| to - from).sum()
    };
    let all = styles.iter().map(|(.., one)| one);
    // The first of several with as many.
    all.rev().max_by_key(|one| share(one)).cloned()
}

/// Adds a paragraph to the block before if it looks like that, or else as one of its own. `at` is
/// what it counts as in its list.
fn join(all: &mut Vec<Block>, mut next: Block, at: usize) {
    let counts = matches!(next.list, List::Number | List::Letter);
    if let Some(last) = all.last_mut() {
        let alike = (last.size, &last.font, last.align, last.list) == (next.size, &next.font, next.align, next.list)
            && last.left == next.left
            && (last.line - next.line).abs() < 0.5
            && (!counts || at == last.count + 1);
        let gap = last.after + next.before;
        // A block has the same room between all of its paragraphs.
        if alike && (last.count == 1 || (gap - last.gap).abs() < 0.5) {
            last.gap = gap;
            last.words.push('\n');
            let from = last.words.len();
            last.words.push_str(&next.words);
            let moved = next.styles.into_iter().map(|(a, b, one)| (a + from, b + from, one));
            last.styles.extend(moved);
            last.after = next.after;
            last.count += 1;
            last.bare &= next.bare;
            return;
        }
    }
    if counts && at != 1 {
        // Lists here begin at one, so a later number is written out.
        let sign = match next.list {
            List::Letter => format!("{}. ", char::from(b'a' + ((at - 1) % 26) as u8)),
            _ => format!("{at}. "),
        };
        for (from, to, _) in &mut next.styles {
            (*from, *to) = (*from + sign.len(), *to + sign.len());
        }
        next.words.insert_str(0, &sign);
        next.list = List::None;
    }
    all.push(next);
}

impl Block {
    /// Its words, what sets some of them apart, and the look of all.
    fn settled(&self, wraps: bool) -> (String, Parts, Look) {
        let all = |is: fn(&Letters) -> bool| {
            !self.styles.is_empty() && self.styles.iter().all(|(.., one)| is(one))
        };
        let (bold, italic) = (all(|one| one.bold), all(|one| one.italic));
        let (under, strike) = (all(|one| one.under), all(|one| one.strike));
        let widest = self.styles.iter().max_by_key(|(from, to, _)| to - from);
        let ink = widest.map_or(Ink { rgb: 0, alpha: 1.0 }, |(.., one)| one.ink);
        let mut parts = Parts::default();
        for (from, to, one) in &self.styles {
            parts.restyle(*from, *to, |style| {
                *style = Style {
                    color: (one.ink.rgb != ink.rgb || one.link.is_some()).then_some(one.ink.rgb),
                    back: one.back,
                    bold: one.bold && !bold,
                    italic: one.italic && !italic,
                    underline: one.under && !under,
                    strike: one.strike && !strike,
                    code: false,
                    link: one.link.clone(),
                };
            });
        }
        let hang = self.left[1] - self.left[0];
        let look = Look {
            font: self.font.clone(),
            size: self.size,
            weight: if bold { 700.0 } else { 400.0 },
            italic,
            underline: under,
            strike,
            color: Some(ink.rgb),
            opacity: ink.alpha * 100.0,
            align: self.align,
            line_gap: self.line,
            letter_gap: widest.map_or(0.0, |(.., one)| one.spread / self.size * 100.0),
            paragraph_gap: self.gap,
            list: self.list,
            indent: if self.list == List::None {
                100.0
            } else {
                (hang / (self.size * 1.5) * 100.0).clamp(50.0, 400.0)
            },
            padding: 0.0,
            sizing: if wraps { Sizing::Height } else { Sizing::Auto },
            ..Look::default()
        };
        (self.words.clone(), parts, look)
    }
}
