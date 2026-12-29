//! Markdown as things on the board and back. Headings, paragraphs, lists and quotes become texts,
//! tables become tables, and what a text cannot show is kept as the words it was written with.

use crate::formats::{Brought, Kind, Notes, Refused, Sheet};
use crate::object::data::{self, DataBody, MAX_COLS, MAX_ROWS};
use crate::object::frame::Frame;
use crate::object::link::Link;
use crate::object::text::parts::{Parts, Style};
use crate::object::text::{self, List, Sizing, TextBody};
use crate::object::{AlignX, Body, Object};
use crate::pages::layers::Stack;
use crate::pages::paper::Paper;
use rune_markdown::{Alignment, CodeBlockKind, Event, Options, Parser, Tag, TagEnd};
use std::sync::Arc;

/// The largest file that is read, in bytes. Longer than any book.
const MOST: usize = 8 << 20;
/// How long a text may get before the next paragraph begins another one, in bytes.
const LONG: usize = 4000;
/// How much larger than the words below it a heading is, from the first level on.
const LEVELS: [f64; 6] = [2.0, 1.6, 1.35, 1.2, 1.1, 1.05];
/// How wide a column is, in the size of its letters.
const COLUMN: f64 = 34.0;
/// What a list inside another one is moved in by.
const STEP: &str = "   ";
/// What a quote has behind it, in percent of the ink.
const SHADE: f64 = 8.0;

/// One thing of a document.
#[derive(Debug, PartialEq)]
pub enum Piece {
    /// Its level is 0 to 5.
    Heading(usize, String, Parts),
    Words(String, Parts),
    List(List, String, Parts),
    Quote(String, Parts),
    /// The language and the lines.
    Code(String, String),
    Table(Vec<Vec<String>>, Vec<Option<AlignX>>),
}

fn options() -> Options {
    Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_AUTOLINKS
}

/// Whether words from the clipboard were written as Markdown. Only what is hardly ever meant
/// another way counts, so that a script with comments or a sum with stars stays as it is.
pub fn looks(words: &str) -> bool {
    if words.len() > MOST {
        return false;
    }
    let lines: Vec<&str> = words.lines().collect();
    let alone = |at: usize| lines.get(at + 1).is_none_or(|next| next.trim().is_empty());
    // A heading stands alone, and a comment above its code.
    let heading = (lines.iter().enumerate()).any(|(i, line)| {
        let marks = line.len() - line.trim_start_matches('#').len();
        (1..=6).contains(&marks) && line[marks..].starts_with(' ') && alone(i)
    });
    if heading {
        return true;
    }
    let mut items = 0;
    for event in Parser::new_ext(words, options()) {
        match event {
            Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(_)) | Tag::Table(_))
            | Event::Start(Tag::Strong)
            | Event::TaskListMarker(_)
            | Event::Code(_) => return true,
            // An address alone is one as it is.
            Event::Start(Tag::Link { .. }) if words.contains("](") => return true,
            Event::Start(Tag::Strikethrough) if words.contains("~~") => return true,
            Event::Start(Tag::Item) => items += 1,
            Event::Start(Tag::BlockQuote(_)) if lines.iter().all(|l| l.starts_with("> ")) => {
                return true;
            }
            _ => {}
        }
    }
    items > 1
}

/// Reads a document. Where something had to change, `notes` tells.
pub fn read(words: &str, notes: &mut Notes) -> Vec<Piece> {
    let words = words.replace("\r\n", "\n");
    let mut reader = Reader {
        all: Vec::new(),
        text: String::new(),
        parts: Parts::default(),
        styles: vec![Style::default()],
        away: Vec::new(),
        lists: Vec::new(),
        quotes: 0,
        plain: true,
        notes,
    };
    let mut events = Parser::new_ext(&words, options()).into_offset_iter();
    while let Some((event, range)) = events.next() {
        match event {
            Event::Start(Tag::CodeBlock(kind)) => {
                let mut code = String::new();
                for (event, _) in events.by_ref() {
                    match event {
                        Event::Text(words) => code.push_str(&words),
                        Event::End(TagEnd::CodeBlock) => break,
                        _ => {}
                    }
                }
                let kind = match &kind {
                    CodeBlockKind::Fenced(info) => info.split([' ', ',', '{']).next(),
                    CodeBlockKind::Indented => None,
                };
                let kind = kind.unwrap_or_default().to_owned();
                reader.code(kind, code.trim_end_matches('\n').to_owned());
            }
            Event::Start(Tag::Table(aligns)) => {
                let mut rows: Vec<Vec<String>> = Vec::new();
                for (event, _) in events.by_ref() {
                    match event {
                        Event::Start(Tag::TableHead | Tag::TableRow) => rows.push(Vec::new()),
                        Event::Start(Tag::TableCell) => {
                            if let Some(row) = rows.last_mut() {
                                row.push(String::new());
                            }
                        }
                        Event::Start(Tag::Link { .. } | Tag::Image { .. }) => {
                            let what = tr!("markdown.a_link_in_a_table_became_its_words");
                            reader.notes.add(what);
                        }
                        Event::End(TagEnd::Table) => break,
                        Event::Text(words) | Event::Code(words) | Event::InlineHtml(words) => {
                            if let Some(cell) = rows.last_mut().and_then(|row| row.last_mut()) {
                                let breaks = words.starts_with("<br");
                                cell.push_str(if breaks { "\n" } else { &words });
                            }
                        }
                        _ => {}
                    }
                }
                reader.table(rows, &aligns, &words[range]);
            }
            event => reader.event(event),
        }
    }
    reader.finish();
    reader.all
}

struct Reader<'a> {
    all: Vec<Piece>,
    text: String,
    parts: Parts,
    /// How words show that come next, with what they are inside of.
    styles: Vec<Style>,
    /// Addresses that cannot be opened, to go behind the words that lead there.
    away: Vec<String>,
    /// The lists it is in: the number of the next item, if they have numbers.
    lists: Vec<Option<u64>>,
    quotes: usize,
    /// Whether each item of the outermost list is one line with the usual mark.
    plain: bool,
    notes: &'a mut Notes,
}

impl Reader<'_> {
    fn event(&mut self, event: Event) {
        match event {
            Event::Start(tag) => self.start(tag),
            Event::End(tag) => self.end(tag),
            Event::Text(words) | Event::Html(words) | Event::InlineHtml(words) => {
                if words.starts_with("<br") {
                    self.text.push('\n');
                } else {
                    self.push(&words);
                }
            }
            Event::Code(words) => {
                self.nest(|style| style.code = true);
                self.push(&words);
                self.styles.pop();
            }
            Event::SoftBreak => self.push(" "),
            Event::HardBreak => {
                self.plain = false;
                let step = STEP.repeat(self.lists.len());
                self.text.push('\n');
                self.text.push_str(&step);
            }
            Event::TaskListMarker(done) => {
                // In the place of the bullet.
                let mark = if done { "☑ " } else { "☐ " };
                if self.text.ends_with("• ") {
                    self.text.truncate(self.text.len() - "• ".len());
                }
                self.text.push_str(mark);
            }
            Event::Rule => {
                if self.lists.is_empty() && self.quotes == 0 {
                    self.finish();
                }
                self.apart();
                self.push("⸻");
            }
            Event::InlineMath(words) | Event::DisplayMath(words) => self.push(&words),
            Event::FootnoteReference(_) => {}
        }
    }

    fn start(&mut self, tag: Tag) {
        match tag {
            Tag::Paragraph | Tag::HtmlBlock => self.apart(),
            Tag::Heading { .. } => {
                if self.lists.is_empty() && self.quotes == 0 {
                    self.finish();
                } else {
                    self.apart();
                    self.nest(|style| style.bold = true);
                }
            }
            Tag::BlockQuote(_) => {
                if self.lists.is_empty() && self.quotes == 0 {
                    self.finish();
                }
                self.quotes += 1;
            }
            Tag::List(from) => {
                if self.lists.is_empty() && self.quotes == 0 {
                    self.finish();
                    self.plain = matches!(from, None | Some(1));
                } else {
                    self.plain = false;
                }
                self.lists.push(from);
            }
            Tag::Item => {
                if !self.text.is_empty() && !self.text.ends_with('\n') {
                    self.text.push('\n');
                }
                let step = STEP.repeat(self.lists.len().saturating_sub(1));
                self.text.push_str(&step);
                match self.lists.last_mut() {
                    Some(Some(n)) => {
                        self.text.push_str(&format!("{n}. "));
                        *n += 1;
                    }
                    _ => self.text.push_str("• "),
                }
            }
            Tag::Emphasis => self.nest(|style| style.italic = true),
            Tag::Strong => self.nest(|style| style.bold = true),
            Tag::Strikethrough => self.nest(|style| style.strike = true),
            Tag::Link { dest_url, .. } => self.lead(&dest_url),
            Tag::Image { dest_url, .. } => {
                self.notes.add(tr!("markdown.a_picture_became_a_link_to_it"));
                self.lead(&dest_url);
            }
            _ => {}
        }
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Heading(level) => {
                if self.lists.is_empty() && self.quotes == 0 {
                    let (text, parts) = self.take();
                    if !text.is_empty() {
                        let level = (level as usize).clamp(1, 6) - 1;
                        self.all.push(Piece::Heading(level, text, parts));
                    }
                } else {
                    self.styles.pop();
                }
            }
            TagEnd::BlockQuote(_) => {
                self.quotes = self.quotes.saturating_sub(1);
                if self.quotes == 0 && self.lists.is_empty() {
                    let (text, parts) = self.take();
                    if !text.is_empty() {
                        self.all.push(Piece::Quote(text, parts));
                    }
                }
            }
            TagEnd::List(_) => {
                let numbers = self.lists.pop().flatten().is_some();
                if self.lists.is_empty() && self.quotes == 0 {
                    let (text, parts) = self.take();
                    self.list(text, parts, numbers);
                }
            }
            TagEnd::Emphasis | TagEnd::Strong | TagEnd::Strikethrough => {
                self.styles.pop();
            }
            TagEnd::Link | TagEnd::Image => {
                self.styles.pop();
                if let Some(address) = self.away.pop().filter(|address| !address.is_empty()) {
                    self.push(&format!(" ({address})"));
                }
            }
            _ => {}
        }
    }

    fn nest(&mut self, change: impl Fn(&mut Style)) {
        let mut style = self.styles.last().cloned().unwrap_or_default();
        change(&mut style);
        self.styles.push(style);
    }

    /// The words that follow lead somewhere. An address that cannot be opened follows them.
    fn lead(&mut self, address: &str) {
        let whole = address.contains(':') || address.starts_with("www.");
        let link = Link::typed(address).filter(|_| whole);
        self.away.push(if link.is_none() {
            address.to_owned()
        } else {
            String::new()
        });
        self.nest(|style| style.link = link.clone().or(style.link.take()));
    }

    fn push(&mut self, words: &str) {
        let from = self.text.len();
        self.text.push_str(words);
        if let Some(style) = self.styles.last()
            && *style != Style::default()
        {
            let to = self.text.len();
            self.parts.restyle(from, to, |own| own.clone_from(style));
        }
    }

    /// Begins another paragraph.
    fn apart(&mut self) {
        let begun = self.text.ends_with("• ")
            || self.text.ends_with(". ")
            || self.text.trim_end_matches(' ').ends_with('\n');
        if self.text.is_empty() || begun {
            return;
        }
        if !self.lists.is_empty() {
            self.plain = false;
            let step = STEP.repeat(self.lists.len());
            self.text.push('\n');
            self.text.push_str(&step);
        } else if self.quotes == 0 && self.text.len() > LONG {
            self.finish();
        } else {
            self.text.push_str("\n\n");
        }
    }

    fn take(&mut self) -> (String, Parts) {
        let mut text = std::mem::take(&mut self.text);
        let mut parts = std::mem::take(&mut self.parts);
        text.truncate(text.trim_end().len());
        let rest = text.len();
        parts = parts.part(0..rest);
        (text, parts)
    }

    fn finish(&mut self) {
        let (text, parts) = self.take();
        if !text.is_empty() {
            self.all.push(Piece::Words(text, parts));
        }
    }

    /// A list whose items are lines gets its marks from the look of its text. Any other keeps them
    /// among its words.
    fn list(&mut self, mut text: String, mut parts: Parts, numbers: bool) {
        let mark = |i: usize| match numbers {
            true => format!("{}. ", i + 1),
            false if text.starts_with('☐') => "☐ ".into(),
            false => "• ".into(),
        };
        let lines = text.split('\n').enumerate();
        let usual = self.plain && lines.clone().all(|(i, line)| line.starts_with(&mark(i)));
        if !usual {
            if !text.is_empty() {
                self.all.push(Piece::List(List::None, text, parts));
            }
            return;
        }
        let kind = match text.chars().next() {
            _ if numbers => List::Number,
            Some('☐') => List::Check,
            _ => List::Bullet,
        };
        let marks: Vec<usize> = lines.map(|(i, _)| mark(i).len()).collect();
        let mut at = 0;
        for len in marks {
            text.replace_range(at..at + len, "");
            parts.replaced(at, at + len, 0);
            at += text[at..].find('\n').map_or(0, |end| end + 1);
        }
        self.all.push(Piece::List(kind, text, parts));
    }

    fn code(&mut self, kind: String, code: String) {
        if self.lists.is_empty() && self.quotes == 0 {
            self.finish();
            self.all.push(Piece::Code(kind, code));
            return;
        }
        // It stays with the item it belongs to.
        self.apart();
        self.plain = false;
        let step = STEP.repeat(self.lists.len());
        self.nest(|style| style.code = true);
        self.push(&code.replace('\n', &format!("\n{step}")));
        self.styles.pop();
    }

    fn table(&mut self, rows: Vec<Vec<String>>, aligns: &[Alignment], source: &str) {
        let wide = rows.iter().map(Vec::len).max().unwrap_or(0);
        if rows.len() > MAX_ROWS || wide > MAX_COLS || !self.lists.is_empty() || self.quotes > 0 {
            self.notes.add(tr!("markdown.a_table_that_does_not_fit_stayed_text"));
            return self.code("markdown".into(), source.trim_end().to_owned());
        }
        self.finish();
        let aligns = aligns.iter().map(|align| match align {
            Alignment::Left => Some(AlignX::Left),
            Alignment::Center => Some(AlignX::Center),
            Alignment::Right => Some(AlignX::Right),
            _ => None,
        });
        self.all.push(Piece::Table(rows, aligns.collect()));
    }
}

/// What a document is set in.
pub struct Looks {
    pub text: text::Look,
    pub data: data::Look,
}

/// Lays a document out below each other, from the origin on.
pub fn lay(pieces: Vec<Piece>, looks: &Looks, notes: &mut Notes) -> Vec<Arc<Object>> {
    let base = text::Look {
        sizing: Sizing::Height,
        align: AlignX::Left,
        list: List::None,
        ..looks.text.clone()
    };
    let (size, wide) = (base.size, base.size * COLUMN);
    let mut top = 0.0;
    let mut all: Vec<Arc<Object>> = Vec::new();
    for piece in pieces {
        if let Piece::Code(kind, code) = &piece
            && kind.eq_ignore_ascii_case("mermaid")
        {
            top += diagram(code, top, notes, &mut all) + size * 0.75;
            continue;
        }
        let heading = matches!(piece, Piece::Heading(..));
        if heading && !all.is_empty() {
            top += size * 0.6;
        }
        let frame = Frame::around([0.0, top, wide, top + 1.0]);
        let text = |look: text::Look, words: String, parts: Parts| {
            let mut body = TextBody::new(words, look);
            body.parts = parts;
            let mut frame = body.fit(&frame);
            // It grows from its middle or its bottom where its words are held there.
            frame.center[1] = top + frame.size[1] / 2.0;
            (frame, Body::Text(body))
        };
        let (frame, body) = match piece {
            Piece::Words(words, parts) => text(base.clone(), words, parts),
            Piece::Heading(level, words, parts) => {
                let look = text::Look {
                    size: (size * LEVELS[level]).round(),
                    weight: base.weight.max(700.0),
                    ..base.clone()
                };
                text(look, words, parts)
            }
            Piece::List(list, words, parts) => {
                let look = text::Look {
                    list,
                    ..base.clone()
                };
                text(look, words, parts)
            }
            Piece::Quote(words, parts) => {
                let look = text::Look {
                    italic: true,
                    fill: true,
                    fill_color: None,
                    fill_opacity: SHADE,
                    padding: (size * 0.6).round(),
                    radius: 6.0,
                    ..base.clone()
                };
                text(look, words, parts)
            }
            Piece::Code(kind, code) => {
                let mut body = TextBody::code(code, &kind, (size * 0.8).round());
                let frame = body.fit(&Frame::around([0.0, top, 1.0, top + 1.0]));
                (frame, Body::Text(body))
            }
            Piece::Table(rows, aligns) => {
                let mut look = looks.data.clone();
                look.form = data::Form::Table;
                (look.header_row, look.header_col) = (true, false);
                let mut body = DataBody::new(look);
                let count = rows.len();
                body.put(rows);
                for (col, align) in aligns.iter().enumerate().filter(|(_, a)| a.is_some()) {
                    for row in 0..count {
                        if let Some(cell) = body.cell_mut([row, col]) {
                            cell.align = *align;
                        }
                    }
                }
                let width = body.natural();
                let frame = body.fit(&Frame::around([0.0, top, width, top + 1.0]));
                (frame, Body::Data(body))
            }
        };
        top += frame.size[1] + size * if heading { 0.35 } else { 0.75 };
        all.push(Arc::new(Object::new(frame, body)));
    }
    all
}

/// Puts a diagram below what is there, and gives its height.
fn diagram(source: &str, top: f64, notes: &mut Notes, all: &mut Vec<Arc<Object>>) -> f64 {
    let (made, said) = crate::formats::mermaid::draw(source);
    if let Some(said) = said {
        notes.add(said);
    }
    let rects = made.iter().map(|o| o.frame.bounds(0.0));
    let Some([l, t, _, b]) = rects.reduce(crate::object::frame::join) else {
        return 0.0;
    };
    // The lines hold on to what moves along with them.
    all.extend(made.into_iter().map(|o| {
        o.with(|o| {
            o.frame.center[0] -= l;
            o.frame.center[1] += top - t;
        })
    }));
    b - t
}

/// Reads a file as one page.
pub fn open(bytes: &[u8], name: &str, kind: Kind) -> Result<Brought, Refused> {
    if bytes.len() > MOST {
        return Err(Refused::Huge);
    }
    let words = std::str::from_utf8(bytes).map_err(|_| Refused::Not(kind))?;
    let words = words.trim_start_matches('\u{feff}');
    let mut notes = Notes::default();
    let pieces = match kind {
        _ if words.trim().is_empty() => Vec::new(),
        Kind::Mermaid => vec![Piece::Code("mermaid".into(), words.into())],
        _ => read(words, &mut notes),
    };
    if pieces.is_empty() {
        return Err(Refused::Empty);
    }
    let looks = Looks {
        text: text::Look::default(),
        data: data::Look::default(),
    };
    let sheet = Sheet {
        name: name.to_owned(),
        paper: Paper::default(),
        objects: lay(pieces, &looks, &mut notes),
        stack: Stack::default(),
        tint: Default::default(),
        talk: Default::default(),
    };
    Ok(Brought {
        sheets: vec![sheet],
        notes,
    })
}

/// Objects as Markdown, from the top down. Pictures, sounds and ink have no words to give.
pub fn write(objects: &[Arc<Object>]) -> String {
    let mut all: Vec<&Arc<Object>> = objects.iter().collect();
    let corner = |o: &Object| {
        let [l, t, ..] = o.frame.bounds(0.0);
        [t, l]
    };
    all.sort_by(|a, b| {
        let ([at, al], [bt, bl]) = (corner(a), corner(b));
        at.total_cmp(&bt).then(al.total_cmp(&bl))
    });
    // What most of it is set in tells how large a heading is.
    let body = (all.iter()).filter_map(|o| match &o.body {
        Body::Text(text) if text.look.weight < 600.0 && text.lang.is_none() => {
            Some(text.look.size)
        }
        _ => None,
    });
    let size = body.fold(None, |least: Option<f64>, size| {
        Some(least.map_or(size, |least| least.min(size)))
    });
    let size = size.unwrap_or(text::Look::default().size);
    let blocks = all.into_iter().filter_map(|o| block(o, size));
    let mut words = blocks.collect::<Vec<_>>().join("\n\n");
    if !words.is_empty() {
        words.push('\n');
    }
    words
}

fn block(object: &Object, size: f64) -> Option<String> {
    let words = match &object.body {
        Body::Text(text) if text.lang.is_some() => {
            let lang = text.lang.as_deref().unwrap_or_default();
            fenced(&text.words, lang)
        }
        Body::Text(text) => {
            let look = &text.look;
            let ratio = look.size / size;
            if text.words.trim().is_empty() {
                return None;
            }
            if look.weight >= 600.0 && ratio > 1.02 && !text.words.contains('\n') {
                let off = |level: &usize| (LEVELS[*level] - ratio).abs();
                let level = (0..LEVELS.len()).min_by(|a, b| off(a).total_cmp(&off(b)))?;
                let words = inline(&text.words, &text.parts);
                format!("{} {words}", "#".repeat(level + 1))
            } else {
                let words = lines(&text.words, &text.parts, look.list);
                if look.fill && look.italic {
                    let quoted = |line: &str| format!("> {line}").trim_end().to_owned();
                    words.lines().map(quoted).collect::<Vec<_>>().join("\n")
                } else {
                    words
                }
            }
        }
        Body::Shape(shape) => lines(&shape.words, &shape.parts, List::None),
        Body::Data(data) => table(data),
        Body::Math(math) => format!("$$\n{}\n$$", math.source),
        Body::Graph(graph) => format!("$$\n{}\n$$", graph.source),
        Body::Ink { .. } | Body::Image(_) | Body::Audio(_) => return None,
    };
    (!words.trim().is_empty()).then(|| match object.link.as_ref().and_then(Link::address) {
        Some(address) if !words.contains('\n') && !words.contains("](") => {
            format!("[{words}](<{address}>)")
        }
        _ => words,
    })
}

/// Code between more marks than there are in it.
fn fenced(code: &str, lang: &str) -> String {
    let most = code.split(|c| c != '`').map(str::len).max().unwrap_or(0);
    let fence = "`".repeat((most + 1).max(3));
    format!("{fence}{lang}\n{code}\n{fence}")
}

/// Whether a line begins with a mark of its own, and what comes after it.
fn marked(line: &str) -> Option<(String, usize)> {
    let inner = line.trim_start_matches(' ');
    let step = &line[..line.len() - inner.len()];
    for (own, mark) in [("• ", "- "), ("☐ ", "- [ ] "), ("☑ ", "- [x] ")] {
        if inner.starts_with(own) {
            return Some((format!("{step}{mark}"), step.len() + own.len()));
        }
    }
    let digits = inner.len() - inner.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    ((1..10).contains(&digits) && inner[digits..].starts_with(". ")).then(|| {
        let to = step.len() + digits + 2;
        (line[..to].to_owned(), to)
    })
}

/// Words of any number of lines.
pub fn lines(words: &str, parts: &Parts, list: List) -> String {
    let mut all = String::new();
    let mut at = 0;
    // Whether the line before was one a next line would run into.
    let mut open = false;
    for (i, line) in words.split('\n').enumerate() {
        let (mark, from) = match list {
            List::None => marked(line).unwrap_or_default(),
            List::Number | List::Letter => (format!("{}. ", i + 1), 0),
            List::Check => ("- [ ] ".into(), 0),
            List::Bullet | List::Dash => ("- ".into(), 0),
        };
        if i > 0 {
            all.push_str(if open && mark.is_empty() && !line.trim().is_empty() {
                "\\\n"
            } else {
                "\n"
            });
        }
        let rest = &line[from..];
        all.push_str(&mark);
        let own = parts.part(at + from..at + line.len());
        all.push_str(&inline(rest, &own));
        open = !line.trim().is_empty();
        at += line.len() + 1;
    }
    all
}

/// The words of one line with the marks around those that look different.
fn inline(words: &str, parts: &Parts) -> String {
    let mut all = String::new();
    let mut at = 0;
    let mut put = |from: usize, to: usize, style: &Style| {
        let piece = &words[from..to];
        // Marks hold on to letters, not to spaces.
        let inner = piece.trim();
        let start = piece.len() - piece.trim_start().len();
        if inner.is_empty() {
            all.push_str(piece);
            return;
        }
        all.push_str(&piece[..start]);
        let mut said = if style.code {
            let most = inner.split(|c| c != '`').map(str::len).max().unwrap_or(0);
            let fence = "`".repeat(most + 1);
            let room = if most > 0 { " " } else { "" };
            format!("{fence}{room}{inner}{room}{fence}")
        } else {
            escaped(inner, from + start == 0)
        };
        for (on, mark) in [(style.italic, "*"), (style.bold, "**"), (style.strike, "~~")] {
            if on {
                said = format!("{mark}{said}{mark}");
            }
        }
        if let Some(address) = style.link.as_ref().and_then(Link::address) {
            let address = address.replace('<', "%3C").replace('>', "%3E");
            said = format!("[{said}](<{address}>)");
        }
        all.push_str(&said);
        all.push_str(&piece[start + inner.len()..]);
    };
    for (from, to, style) in parts.within(0, words.len()) {
        put(at, from, &Style::default());
        put(from, to, &style);
        at = to;
    }
    put(at, words.len(), &Style::default());
    all
}

/// Words that mean nothing but themselves.
fn escaped(words: &str, begins: bool) -> String {
    let mut all = String::with_capacity(words.len());
    let digits = words.len() - words.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    for (i, c) in words.char_indices() {
        let first = begins && i == 0 && matches!(c, '#' | '>' | '-' | '+' | '=');
        let number = begins && digits > 0 && i == digits && matches!(c, '.' | ')');
        if first || number || matches!(c, '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '~' | '|') {
            all.push('\\');
        }
        all.push(c);
    }
    all
}

fn table(data: &DataBody) -> String {
    let [rows, cols] = data.size();
    let line = |cells: Vec<String>| format!("| {} |", cells.join(" | "));
    let cell = |r: usize, c: usize| {
        let words = data.cell([r, c]).map_or("", |cell| cell.words.as_str());
        escaped(words.trim(), false).replace('\n', "<br>")
    };
    let aligns = (0..cols).map(|c| {
        // The first row may be centred as names are.
        let align = data.cell([rows.min(2) - 1, c]).and_then(|cell| cell.align);
        match align {
            Some(AlignX::Left) => ":--",
            Some(AlignX::Center) => ":-:",
            Some(AlignX::Right) => "--:",
            _ => "---",
        }
        .to_owned()
    });
    let mut all = vec![
        line((0..cols).map(|c| cell(0, c)).collect()),
        line(aligns.collect()),
    ];
    all.extend((1..rows).map(|r| line((0..cols).map(|c| cell(r, c)).collect())));
    all.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pieces(words: &str) -> Vec<Piece> {
        read(words, &mut Notes::default())
    }

    #[test]
    fn a_document_becomes_its_pieces() {
        let all = pieces(
            "# One\n\nSome **bold** and\n*slanted* [words](https://a.b).\n\nMore ~~gone~~ `x*y`.\n\n\
             - a\n- b\n\n1. c\n2. d\n\n> said\n\n```rust\nfn x() {\n    1\n}\n```\n\n\
             | a | b |\n|---|--:|\n| c | d |\n",
        );
        let Piece::Words(words, parts) = &all[1] else {
            panic!("{all:?}");
        };
        assert_eq!(words, "Some bold and slanted words.\n\nMore gone x*y.");
        let styles: Vec<_> = parts.within(0, words.len()).collect();
        assert_eq!(styles.len(), 5);
        assert!(styles[0].2.bold && styles[1].2.italic && styles[3].2.strike);
        assert_eq!(styles[2].2.link, Link::typed("https://a.b"));
        assert!(styles[4].2.code);
        let none = Parts::default;
        assert_eq!(all[0], Piece::Heading(0, "One".into(), none()));
        assert_eq!(all[2], Piece::List(List::Bullet, "a\nb".into(), none()));
        assert_eq!(all[3], Piece::List(List::Number, "c\nd".into(), none()));
        assert_eq!(all[4], Piece::Quote("said".into(), none()));
        let code = "fn x() {\n    1\n}";
        assert_eq!(all[5], Piece::Code("rust".into(), code.into()));
        let cells = [["a", "b"], ["c", "d"]].map(|row| row.map(str::to_owned).to_vec());
        let aligns = vec![None, Some(AlignX::Right)];
        assert_eq!(all[6], Piece::Table(cells.to_vec(), aligns));
        assert_eq!(all.len(), 7);
    }

    #[test]
    fn lists_in_lists_and_marks_keep_their_marks() {
        let all = pieces("- a\n  - b\n- [x] c\n");
        let words = "• a\n   • b\n☑ c";
        assert_eq!(all, [Piece::List(List::None, words.into(), Parts::default())]);
        assert_eq!(lines(words, &Parts::default(), List::None), "- a\n   - b\n- [x] c");
    }

    #[test]
    fn an_address_that_is_never_opened_stays_words() {
        let all = pieces("[x](javascript:alert) [y](notes/a.md)");
        let words = "x (javascript:alert) y (notes/a.md)";
        assert_eq!(all, [Piece::Words(words.into(), Parts::default())]);
    }

    #[test]
    fn only_what_is_markdown_is_taken_for_it() {
        for words in ["# One\n\nTwo", "a **b** c", "- a\n- b", "```\nx\n```", "[a](b.c)"] {
            assert!(looks(words), "{words}");
        }
        for words in ["# note\nimport x", "2*3*4", "one - two", "https://a.b/c_d_e", "a\n\n    b"] {
            assert!(!looks(words), "{words}");
        }
    }

    #[test]
    fn it_goes_there_and_back() {
        let words = "# One\n\nSome **bold** 1\\*2 and [words](<https://a.b>).\n\n- a\n- b\n\n\
                     ```rust\nfn x() {}\n```\n\n| a | b |\n| --- | --- |\n| c | d |\n";
        let looks = Looks {
            text: text::Look::default(),
            data: data::Look::default(),
        };
        assert_eq!(write(&lay(pieces(words), &looks, &mut Notes::default())), words);
    }
}
