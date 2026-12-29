//! Drawing steps as the objects of a PDF file.

use super::font::Subset;
use super::pixels::{self, Packed, Part};
use super::{LONGEST, POINTS, Packing, Page, Settings, Watch};
use crate::formats::Notes;
use crate::formats::scene::pixels::stroked;
use crate::formats::scene::{
    Area, Corner, End, Glyph, Group, Item, Matrix, Mix, Paint, Path, Pen, Photo, Ramp, Run, Soft,
    Step, Tone,
};
use std::collections::{BTreeSet, HashMap};
use std::fmt::Write as _;
use std::sync::Arc;

/// Writes pages as a file, or nothing if `watch` says to stop.
pub fn write(pages: &[Page], settings: &Settings, watch: &Watch) -> Option<(Vec<u8>, Notes)> {
    let mut w = Writer {
        file: File::default(),
        fonts: Vec::new(),
        states: HashMap::new(),
        photos: HashMap::new(),
        settings,
        watch,
        notes: Notes::default(),
        per: 1.0,
        span: (0.0, 0.0),
    };
    let root = w.file.reserve();
    let tree = w.file.reserve();
    let date = date();
    let mut kids = Vec::new();
    for (i, page) in pages.iter().enumerate() {
        let id = w.page(page, tree, &date, (i, pages.len()))?;
        kids.push(id);
    }
    w.fonts();
    let list: String = kids.iter().map(|id| format!("{id} 0 R ")).collect();
    let count = kids.len();
    w.file.put(
        tree,
        format!("<</Type/Pages/Count {count}/Kids[{list}]>>").into_bytes(),
    );
    let mut about = format!("<</Type/Catalog/Pages {tree} 0 R");
    if settings.contents && count > 1 {
        let id = w.contents(pages, &kids);
        let _ = write!(about, "/Outlines {id} 0 R");
    }
    if !settings.title.is_empty() {
        about += "/ViewerPreferences<</DisplayDocTitle true>>";
    }
    w.file.put(root, (about + ">>").into_bytes());
    let mut info = String::from("<<");
    let facts = [
        ("Title", &settings.title),
        ("Author", &settings.author),
        ("Subject", &settings.subject),
        ("Keywords", &settings.keywords),
    ];
    for (name, value) in facts {
        if !value.trim().is_empty() {
            let _ = write!(info, "/{name}{}", words(value.trim()));
        }
    }
    let _ = write!(
        info,
        "/Creator(Mugen)/Producer(Mugen Infinity)/CreationDate({date})>>"
    );
    let info = w.file.add(info.into_bytes());
    watch.tell(1.0);
    (!watch.stopped()).then(|| (w.file.bound(root, info), w.notes))
}

/// The objects of a file. Their numbers start at one.
#[derive(Default)]
struct File(Vec<Vec<u8>>);

impl File {
    fn reserve(&mut self) -> usize {
        self.add(b"null".to_vec())
    }

    fn put(&mut self, id: usize, bytes: Vec<u8>) {
        self.0[id - 1] = bytes;
    }

    fn add(&mut self, bytes: Vec<u8>) -> usize {
        self.0.push(bytes);
        self.0.len()
    }

    /// A stream whose bytes are packed already.
    fn stream(&mut self, about: &str, bytes: &[u8]) -> usize {
        let mut out = format!("<<{about}/Length {}>>\nstream\n", bytes.len()).into_bytes();
        out.extend_from_slice(bytes);
        out.extend_from_slice(b"\nendstream");
        self.add(out)
    }

    fn pack(&mut self, about: &str, bytes: &[u8]) -> usize {
        let packed = rune_deflate::compress_zlib(bytes, 6);
        self.stream(&format!("{about}/Filter/FlateDecode"), &packed)
    }

    fn bound(&self, root: usize, info: usize) -> Vec<u8> {
        // The odd bytes tell programs that move files about that this is no text.
        let mut out = b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n".to_vec();
        let mut places = Vec::new();
        for (i, object) in self.0.iter().enumerate() {
            places.push(out.len());
            out.extend(format!("{} 0 obj\n", i + 1).bytes());
            out.extend_from_slice(object);
            out.extend_from_slice(b"\nendobj\n");
        }
        let start = out.len();
        let count = self.0.len() + 1;
        let mut end = format!("xref\n0 {count}\n0000000000 65535 f \n");
        for place in places {
            let _ = write!(end, "{place:010} 00000 n \n");
        }
        let id = crate::file::sum(&out);
        let _ = write!(
            end,
            "trailer\n<</Size {count}/Root {root} 0 R/Info {info} 0 R/ID[<{id:016x}><{id:016x}>]>>\n\
             startxref\n{start}\n%%EOF\n"
        );
        out.extend(end.bytes());
        out
    }
}

/// What the file has been told to draw with. Said again only when it changes.
#[derive(Clone, Default, PartialEq)]
struct State {
    fill: Option<u32>,
    line: Option<u32>,
    alpha: Option<usize>,
    pen: Option<Pen>,
}

/// The drawing of a page or a group, and what it uses, as a letter and an object.
struct Content {
    out: String,
    uses: BTreeSet<(char, usize)>,
    state: State,
    saved: Vec<State>,
}

impl Content {
    fn new() -> Self {
        Self {
            out: String::new(),
            uses: BTreeSet::new(),
            state: State::default(),
            saved: Vec::new(),
        }
    }

    fn save(&mut self) {
        self.saved.push(self.state.clone());
        self.out += "q\n";
    }

    fn back(&mut self) {
        self.state = self.saved.pop().unwrap_or_default();
        self.out += "Q\n";
    }

    fn numbers(&mut self, all: impl IntoIterator<Item = f64>) {
        for v in all {
            number(&mut self.out, v);
            self.out.push(' ');
        }
    }

    fn place(&mut self, by: &Matrix) {
        self.numbers(by.0);
        self.out += "cm\n";
    }

    fn path(&mut self, path: &Path) {
        let mut last = [0.0; 2];
        for step in &path.0 {
            match *step {
                Step::Move(p) => {
                    self.numbers(p);
                    self.out += "m\n";
                    last = p;
                }
                Step::Line(p) => {
                    self.numbers(p);
                    self.out += "l\n";
                    last = p;
                }
                Step::Curve(a, b, p) => {
                    self.numbers([a, b, p].into_iter().flatten());
                    self.out += "c\n";
                    last = p;
                }
                Step::Close => self.out += "h\n",
            }
        }
        debug_assert!(last.iter().all(|v| v.is_finite()));
    }

    fn clip(&mut self, area: &Area) {
        if area.path.0.is_empty() {
            self.out += "0 0 0 0 re W n\n";
            return;
        }
        self.path(&area.path);
        self.out += if area.even { "W* n\n" } else { "W n\n" };
    }

    fn color(&mut self, rgb: u32, fill: bool) {
        let now = if fill {
            &mut self.state.fill
        } else {
            &mut self.state.line
        };
        if now.replace(rgb) == Some(rgb) {
            return;
        }
        let [_, r, g, b] = rgb.to_be_bytes();
        if r == g && g == b {
            self.numbers([f64::from(r) / 255.0]);
            self.out += if fill { "g\n" } else { "G\n" };
        } else {
            self.numbers([r, g, b].map(|v| f64::from(v) / 255.0));
            self.out += if fill { "rg\n" } else { "RG\n" };
        }
    }

    fn pen(&mut self, pen: &Pen) {
        let had = self.state.pen.replace(pen.clone());
        let new = |same: &dyn Fn(&Pen) -> bool| had.as_ref().is_none_or(|had| !same(had));
        if new(&|had| had.width == pen.width) {
            self.numbers([pen.width]);
            self.out += "w\n";
        }
        if new(&|had| had.end == pen.end) {
            let kind = match pen.end {
                End::Flat => 0,
                End::Round => 1,
                End::Square => 2,
            };
            let _ = writeln!(self.out, "{kind} J");
        }
        if new(&|had| had.corner == pen.corner) {
            let kind = match pen.corner {
                Corner::Sharp => 0,
                Corner::Round => 1,
                Corner::Bevel => 2,
            };
            let _ = writeln!(self.out, "{kind} j");
        }
        if pen.corner == Corner::Sharp && new(&|had| had.miter == pen.miter) {
            self.numbers([pen.miter.max(1.0)]);
            self.out += "M\n";
        }
        if new(&|had| had.dashes == pen.dashes && had.start == pen.start) {
            self.out += "[";
            self.numbers(pen.dashes.iter().copied());
            self.out += "] ";
            self.numbers([pen.start]);
            self.out += "d\n";
        }
    }

    fn uses(&mut self, kind: char, id: usize) -> String {
        self.uses.insert((kind, id));
        format!("/{kind}{id} ")
    }

    /// The dictionary of what it uses.
    fn resources(&self) -> String {
        let mut all = String::from("<<");
        for (kind, name) in [
            ('F', "Font"),
            ('G', "ExtGState"),
            ('S', "Shading"),
            ('X', "XObject"),
        ] {
            let mut own = self.uses.iter().filter(|(k, _)| *k == kind).peekable();
            if own.peek().is_some() {
                let _ = write!(all, "/{name}<<");
                own.for_each(|(k, id)| {
                    let _ = write!(all, "/{k}{id} {id} 0 R");
                });
                all += ">>";
            }
        }
        all + ">>"
    }
}

/// A number with as many places as show.
pub fn number(out: &mut String, v: f64) {
    let v = if v.is_finite() {
        v.clamp(-1e6, 1e6)
    } else {
        0.0
    };
    let at = out.len();
    let _ = if v.abs() < 1.0 {
        write!(out, "{v:.6}")
    } else {
        write!(out, "{v:.3}")
    };
    let short = out[at..].trim_end_matches('0').trim_end_matches('.').len();
    out.truncate(at + short);
    if &out[at..] == "-0" {
        out.truncate(at);
        out.push('0');
    }
}

pub fn list(all: impl IntoIterator<Item = f64>) -> String {
    let mut out = String::new();
    for v in all {
        number(&mut out, v);
        out.push(' ');
    }
    out.truncate(out.trim_end().len());
    out
}

/// Words as the file writes them outside of its pages.
pub fn words(words: &str) -> String {
    let mut out = String::from("<FEFF");
    for unit in words.encode_utf16() {
        let _ = write!(out, "{unit:04X}");
    }
    out + ">"
}

fn date() -> String {
    let [year, month, day, hour, minute, second] = crate::app::clock::utc();
    format!("D:{year:04}{month:02}{day:02}{hour:02}{minute:02}{second:02}Z")
}

struct Writer<'a> {
    file: File,
    fonts: Vec<Subset>,
    states: HashMap<String, usize>,
    /// Pictures that are in the file, so that the next use of one costs nothing.
    photos: HashMap<String, usize>,
    settings: &'a Settings,
    watch: &'a Watch,
    notes: Notes,
    /// Points for each unit of what is being drawn.
    per: f64,
    /// Where the work on the page at hand begins, and how much of it all that is.
    span: (f64, f64),
}

impl Writer<'_> {
    fn page(
        &mut self,
        page: &Page,
        tree: usize,
        date: &str,
        (i, count): (usize, usize),
    ) -> Option<usize> {
        let [w, h] = page.size;
        // Beyond this no program has to show it.
        self.per = (LONGEST / w.max(h)).min(1.0);
        if self.per < 1.0 {
            self.notes
                .add(tr!("infinity.pdf.write.a_very_large_page_was_made_smaller"));
        }
        let size = page.size.map(|v| v * self.per);
        let mut c = Content::new();
        c.place(&Matrix([self.per, 0.0, 0.0, -self.per, 0.0, size[1]]));
        self.span = (0.95 * i as f64 / count as f64, 0.95 / count as f64);
        self.watch.tell(self.span.0);
        for item in &page.items {
            // What is off the sheet stays out of the file.
            let shows = item
                .bounds()
                .is_some_and(|[l, t, r, b]| l < w && t < h && r > 0.0 && b > 0.0);
            if shows {
                self.item(&mut c, item)?;
            }
        }
        let content = self.file.pack("", c.out.as_bytes());
        let mut about = format!(
            "<</Type/Page/Parent {tree} 0 R/MediaBox[0 0 {}]/Contents {content} 0 R/Resources{}\
             /Group<</S/Transparency/CS/DeviceRGB>>",
            list(size),
            c.resources()
        );
        if let Some([l, t, r, b]) = page.trim {
            let area = [l, h - b, r, h - t].map(|v| v * self.per);
            let _ = write!(about, "/TrimBox[{}]", list(area));
        }
        if let Some(board) = &page.board {
            // Only good for as long as the page still looks like this.
            let sum = crate::file::sum(c.out.as_bytes());
            let board = self.file.pack("/Type/MugenBoard", board);
            let _ = write!(
                about,
                "/LastModified({date})/PieceInfo<</Mugen<</LastModified({date})\
                 /Private<</Board {board} 0 R/Sum<{sum:016x}>>>>>>>"
            );
        }
        Some(self.file.add((about + ">>").into_bytes()))
    }

    fn contents(&mut self, pages: &[Page], kids: &[usize]) -> usize {
        let root = self.file.reserve();
        let ids: Vec<usize> = kids.iter().map(|_| self.file.reserve()).collect();
        for (i, (page, kid)) in pages.iter().zip(kids).enumerate() {
            let mut about = format!(
                "<</Title{}/Parent {root} 0 R/Dest[{kid} 0 R/Fit]",
                words(&page.name)
            );
            if i > 0 {
                let _ = write!(about, "/Prev {} 0 R", ids[i - 1]);
            }
            if let Some(next) = ids.get(i + 1) {
                let _ = write!(about, "/Next {next} 0 R");
            }
            self.file.put(ids[i], (about + ">>").into_bytes());
        }
        let (first, last, count) = (ids[0], ids[ids.len() - 1], ids.len());
        self.file.put(
            root,
            format!("<</Type/Outlines/First {first} 0 R/Last {last} 0 R/Count {count}>>")
                .into_bytes(),
        );
        root
    }

    fn items(&mut self, c: &mut Content, items: &[Item]) -> Option<()> {
        items.iter().try_for_each(|item| self.item(c, item))
    }

    fn item(&mut self, c: &mut Content, item: &Item) -> Option<()> {
        if self.watch.stopped() {
            return None;
        }
        match item {
            Item::Fill(area, paint) => self.fill(c, area, paint),
            Item::Line(path, pen, paint) => self.line(c, path, pen, paint),
            Item::Letters(run) => self.letters(c, run),
            Item::Photo(photo, place) => self.photo(c, photo, place),
            Item::Soft(soft) => self.soft(c, item, soft),
            Item::Group(group) => self.group(c, group)?,
            Item::Placed(items, place) => {
                c.save();
                c.place(place);
                let per = self.per;
                self.per = per * place.scale();
                let total = items.len().max(1);
                let (from, span) = self.span;
                for (i, item) in items.iter().enumerate() {
                    self.watch.tell(from + span * i as f64 / total as f64);
                    self.item(c, item)?;
                }
                self.per = per;
                c.back();
            }
        }
        Some(())
    }

    /// How see-through what follows is.
    fn alpha(&mut self, c: &mut Content, alpha: f64) {
        let mut both = String::new();
        number(&mut both, (alpha * 1000.0).round() / 1000.0);
        let id = self.state(format!("<</ca {both}/CA {both}>>"));
        if c.state.alpha.is_none() && alpha >= 0.9995 {
            return;
        }
        if c.state.alpha.replace(id) != Some(id) {
            let name = c.uses('G', id);
            c.out += &name;
            c.out += "gs\n";
        }
    }

    fn state(&mut self, about: String) -> usize {
        if let Some(id) = self.states.get(&about) {
            return *id;
        }
        let id = self.file.add(about.clone().into_bytes());
        self.states.insert(about, id);
        id
    }

    fn fill(&mut self, c: &mut Content, area: &Area, paint: &Paint) {
        if area.path.0.is_empty() {
            return;
        }
        match paint {
            Paint::Plain(tone) if tone.alpha > 0.0 => {
                self.alpha(c, tone.alpha);
                c.color(tone.rgb, true);
                c.path(&area.path);
                c.out += if area.even { "f*\n" } else { "f\n" };
            }
            Paint::Plain(_) => {}
            Paint::Ramp(ramp) => {
                c.save();
                c.clip(area);
                self.ramp(c, ramp, area.path.bounds());
                c.back();
            }
        }
    }

    fn line(&mut self, c: &mut Content, path: &Path, pen: &Pen, paint: &Paint) {
        if path.0.is_empty() || pen.width <= 0.0 {
            return;
        }
        match paint {
            Paint::Plain(tone) if tone.alpha > 0.0 => {
                self.alpha(c, tone.alpha);
                c.color(tone.rgb, false);
                c.pen(pen);
                c.path(path);
                c.out += "S\n";
            }
            Paint::Plain(_) => {}
            Paint::Ramp(_) => {
                // In the detail of a printer, as this is the outline of a line and no line.
                let fine = 300.0 / POINTS * self.per;
                let mut outline = Path::default();
                for points in stroked(path, pen, &Matrix::scaled([fine; 2])) {
                    outline.push(points.iter().map(|p| p.map(|v| v / fine)), true);
                }
                let area = Area {
                    path: outline,
                    even: false,
                };
                self.fill(c, &area, paint);
            }
        }
    }

    /// Fills what is clipped with colours that change on the way.
    fn ramp(&mut self, c: &mut Content, ramp: &Ramp, around: Option<[f64; 4]>) {
        let first = ramp.stops[0].1.alpha;
        let even = ramp.stops.iter().all(|s| (s.1.alpha - first).abs() < 1e-3);
        if even {
            self.alpha(c, first);
        } else if let Some(around) = around {
            // Opacity that changes is a grey picture of its own.
            let mut own = Content::new();
            own.place(&ramp.place);
            let id = self.shading(ramp, true);
            let name = own.uses('S', id);
            own.out += &format!("{name}sh\n");
            let form = self.form(&own, around, true);
            let id = self.state(format!(
                "<</ca 1/CA 1/SMask<</S/Luminosity/G {form} 0 R>>>>"
            ));
            let name = c.uses('G', id);
            c.out += &format!("{name}gs\n");
        }
        let id = self.shading(ramp, false);
        c.place(&ramp.place);
        let name = c.uses('S', id);
        c.out += &format!("{name}sh\n");
    }

    fn shading(&mut self, ramp: &Ramp, alpha: bool) -> usize {
        let color = |tone: &Tone| {
            if alpha {
                list([tone.alpha])
            } else {
                list([16, 8, 0].map(|by| f64::from(tone.rgb >> by & 255) / 255.0))
            }
        };
        let mut stops = ramp.stops.clone();
        let (first, last) = (stops[0], stops[stops.len() - 1]);
        if first.0 > 0.0 {
            stops.insert(0, (0.0, first.1));
        }
        if last.0 < 1.0 {
            stops.push((1.0, last.1));
        }
        let parts: String = stops
            .windows(2)
            .map(|s| {
                let (a, b) = (color(&s[0].1), color(&s[1].1));
                format!("<</FunctionType 2/Domain[0 1]/N 1/C0[{a}]/C1[{b}]>>")
            })
            .collect();
        // Places have to rise, if only by a hair.
        let mut at = 0.0;
        let inner = stops[1..stops.len() - 1].iter().map(|s| {
            at = s.0.clamp(at + 1e-6, 1.0);
            at
        });
        let inner = list(inner);
        let turns = "0 1 ".repeat(stops.len() - 1);
        let points = match ramp.radii {
            None => list(ramp.from.into_iter().chain(ramp.to)),
            Some([a, b]) => list([ramp.from[0], ramp.from[1], a, ramp.to[0], ramp.to[1], b]),
        };
        let kind = if ramp.radii.is_some() { 3 } else { 2 };
        let space = if alpha { "Gray" } else { "RGB" };
        let about = format!(
            "<</ShadingType {kind}/ColorSpace/Device{space}/Coords[{points}]/Extend[{} {}]\
             /Function<</FunctionType 3/Domain[0 1]/Functions[{parts}]/Bounds[{inner}]\
             /Encode[{turns}]>>>>",
            ramp.on[0], ramp.on[1]
        );
        self.state(about)
    }

    /// A drawing of its own that is mixed with the page as a whole.
    fn form(&mut self, own: &Content, around: [f64; 4], grey: bool) -> usize {
        let space = if grey { "Gray" } else { "RGB" };
        let about = format!(
            "/Type/XObject/Subtype/Form/BBox[{}]/Resources{}\
             /Group<</S/Transparency/I true/CS/Device{space}>>",
            list(around),
            own.resources()
        );
        self.file.pack(&about, own.out.as_bytes())
    }

    fn group(&mut self, c: &mut Content, group: &Group) -> Option<()> {
        let plain = group.mix == Mix::Normal && group.holes.is_empty() && group.mask.is_none();
        if plain && group.alpha >= 0.9995 {
            if group.clip.is_empty() {
                return self.items(c, &group.items);
            }
            c.save();
            group.clip.iter().for_each(|area| c.clip(area));
            self.items(c, &group.items)?;
            c.back();
            return Some(());
        }
        if plain && let Some(item) = faded(group) {
            return self.item(c, &item);
        }
        let Some(around) = Item::Group(Box::new(group.clone())).bounds() else {
            return Some(());
        };
        let mut own = Content::new();
        group.clip.iter().for_each(|area| own.clip(area));
        self.items(&mut own, &group.items)?;
        let form = self.form(&own, around, false);
        let mix = match group.mix {
            Mix::Normal => "Normal",
            Mix::Multiply => "Multiply",
            Mix::Screen => "Screen",
            Mix::Overlay => "Overlay",
            Mix::Darken => "Darken",
            Mix::Lighten => "Lighten",
            Mix::Dodge => "ColorDodge",
            Mix::Burn => "ColorBurn",
            Mix::HardLight => "HardLight",
            Mix::SoftLight => "SoftLight",
            Mix::Difference => "Difference",
            Mix::Exclusion => "Exclusion",
            Mix::Hue => "Hue",
            Mix::Saturation => "Saturation",
            Mix::Color => "Color",
            Mix::Luminosity => "Luminosity",
            Mix::Add => {
                self.notes.add(tr!(
                    "infinity.pdf.write.the_blend_mode_add_became_screen_the"
                ));
                "Screen"
            }
        };
        let mut about = String::from("<</ca ");
        number(&mut about, group.alpha);
        let _ = write!(about, "/BM/{mix}");
        if !group.holes.is_empty() {
            // White stays, and what the rubber covered is painted black on it.
            let mut mask = Content::new();
            let white = Paint::Plain(Tone {
                rgb: 0xff_ffff,
                alpha: 1.0,
            });
            self.item(&mut mask, &Item::fill(Path::rect(around), white))?;
            self.items(&mut mask, &group.holes)?;
            let mask = self.form(&mask, around, false);
            let _ = write!(about, "/SMask<</S/Luminosity/G {mask} 0 R>>");
        }
        if let Some((items, bright)) = &group.mask {
            let mut mask = Content::new();
            self.items(&mut mask, items)?;
            let mask = self.form(&mask, around, false);
            let kind = if *bright { "Luminosity" } else { "Alpha" };
            let _ = write!(about, "/SMask<</S/{kind}/G {mask} 0 R>>");
        }
        let state = self.state(about + ">>");
        c.save();
        let (state, form) = (c.uses('G', state), c.uses('X', form));
        c.out += &format!("{state}gs\n{form}Do\n");
        c.back();
        Some(())
    }

    fn letters(&mut self, c: &mut Content, run: &Run) {
        let at = self.fonts.iter().position(|own| *own.font == *run.font);
        let at = at.unwrap_or_else(|| {
            let id = self.file.reserve();
            self.fonts.push(Subset::new(run.font.clone(), id));
            self.fonts.len() - 1
        });
        let outlines = self.settings.outlines || !self.fonts[at].free;
        if !self.settings.outlines && !self.fonts[at].free && !run.hidden {
            self.notes
                .add(tr!("infinity.pdf.write.a_font_whose_maker_does_not_let"));
        }
        let plain = match &run.paint {
            Paint::Plain(tone) => (!outlines && !run.hidden).then_some(*tone),
            Paint::Ramp(_) => None,
        };
        // An outline lies behind the letters, so it is drawn on its own.
        let shapes = run.shapes();
        let behind = usize::from(run.outline.is_some() && !run.hidden);
        let drawn = if plain.is_some() {
            &shapes[..behind.min(shapes.len())]
        } else {
            &shapes[..]
        };
        for item in drawn {
            match item {
                Item::Fill(area, paint) => self.fill(c, area, paint),
                Item::Line(path, pen, paint) => self.line(c, path, pen, paint),
                _ => {}
            }
        }
        if self.settings.outlines || plain.is_some_and(|tone| tone.alpha <= 0.0) {
            return;
        }
        let heavy = run.font.weight(run.size) * run.size;
        if let Some(tone) = plain {
            self.alpha(c, tone.alpha);
            c.color(tone.rgb, true);
            if heavy > 0.0 {
                c.color(tone.rgb, false);
                // Lines around letters are as wide as they are said to be, whatever their size.
                c.pen(&Pen::round(heavy * run.place.scale()));
            }
        }
        let mode = match plain {
            None => 3,
            Some(_) if heavy > 0.0 => 2,
            Some(_) => 0,
        };
        let id = self.fonts[at].id;
        let name = c.uses('F', id);
        c.out += "BT\n";
        c.out += &name;
        c.numbers([run.size]);
        c.out += "Tf\n";
        if mode != 0 {
            c.out += &format!("{mode} Tr\n");
        }
        let blank = plain.is_none();
        let mut rest = &run.glyphs[..];
        while let Some(first) = rest.first() {
            let line = |g: &&Glyph| (g.at[1] - first.at[1]).abs() < 1e-3;
            let count = rest.iter().take_while(line).count();
            let (now, next) = rest.split_at(count);
            rest = next;
            self.row(c, run, now, at, blank);
        }
        if mode != 0 {
            c.out += "0 Tr\n";
        }
        c.out += "ET\n";
    }

    /// Letters on one line. Where the font would not put one, it is said how far it is off.
    fn row(&mut self, c: &mut Content, run: &Run, glyphs: &[Glyph], font: usize, blank: bool) {
        let [x, y] = glyphs[0].at;
        let place = run.place.after(&Matrix([1.0, 0.0, 0.0, -1.0, x, y]));
        c.numbers(place.0);
        c.out += "Tm\n[<";
        let mut pen = x;
        for glyph in glyphs {
            let Some(number) = self.fonts[font].number(glyph.id, &glyph.text, blank) else {
                self.notes
                    .add(tr!("infinity.pdf.write.a_font_has_more_letters_than_fit"));
                break;
            };
            let off = (glyph.at[0] - pen) / run.size * 1000.0;
            if off.abs() > 0.5 {
                c.out += ">";
                self::number(&mut c.out, -off);
                c.out += "<";
                pen = glyph.at[0];
            }
            let _ = write!(c.out, "{number:04X}");
            pen += self.fonts[font].width(number) / 1000.0 * run.size;
        }
        c.out += ">]TJ\n";
    }

    fn photo(&mut self, c: &mut Content, photo: &Photo, place: &Matrix) {
        let Some(part) = Part::of(photo, place) else {
            return;
        };
        let size = part.size(photo, self.settings.dpi / POINTS * self.per);
        let key = format!(
            "{:p} {part:?} {size:?} {:?} {}",
            Arc::as_ptr(&photo.picture),
            photo.adjust,
            photo.invert
        );
        let id = match self.photos.get(&key) {
            Some(id) => *id,
            None => {
                let Some(id) = self.picture(photo, &part, size) else {
                    self.notes
                        .add(tr!("infinity.pdf.write.a_picture_that_could_not_be_read"));
                    return;
                };
                self.photos.insert(key, id);
                id
            }
        };
        let name = c.uses('X', id);
        self.alpha(c, 1.0);
        c.save();
        if part.cuts(photo) {
            let path = Path::rect([0.0, 0.0, 1.0, 1.0]).placed(place);
            c.clip(&Area { path, even: false });
        }
        // Pictures stand on their feet in a PDF.
        let whole = place.after(&part.spot());
        c.place(&whole.after(&Matrix([1.0, 0.0, 0.0, -1.0, 0.0, 1.0])));
        c.out += &format!("{name}Do\n");
        c.back();
    }

    fn picture(&mut self, photo: &Photo, part: &Part, size: [usize; 2]) -> Option<usize> {
        let packing = self.settings.packing;
        if packing != Packing::Jpeg
            && let Some((bytes, parts)) = part.untouched(photo, size)
        {
            return Some(self.image(pixels::jpeg(bytes, size, parts), None, !photo.hard));
        }
        let cut = part.pixels(photo, size)?;
        let packing = match packing {
            Packing::Auto if pixels::was_jpeg(photo) => Packing::Jpeg,
            other => other,
        };
        let (color, clear) = pixels::packed(&cut, packing, self.settings.quality);
        Some(self.image(color, clear, !photo.hard))
    }

    fn image(&mut self, color: Packed, clear: Option<Packed>, smooth: bool) -> usize {
        let mut about = color.about;
        if smooth {
            about += "/Interpolate true";
        }
        if let Some(clear) = clear {
            let id = self.file.stream(&clear.about, &clear.bytes);
            let _ = write!(about, "/SMask {id} 0 R");
        }
        self.file.stream(&about, &color.bytes)
    }

    /// What has no outline becomes pixels, and only that.
    fn soft(&mut self, c: &mut Content, item: &Item, soft: &Soft) {
        let scale = self.settings.dpi / POINTS * self.per;
        let Some(made) = pixels::soft(item, soft, scale, &self.watch.stop) else {
            return;
        };
        if made.coarse {
            self.notes
                .add(tr!("infinity.pdf.write.a_very_large_shadow_or_soft_stroke"));
        }
        let (color, clear) = pixels::packed(&made.pixels, Packing::Exact, 100);
        let id = self.image(color, clear, true);
        let name = c.uses('X', id);
        self.alpha(c, 1.0);
        c.save();
        c.place(&made.place.after(&Matrix([1.0, 0.0, 0.0, -1.0, 0.0, 1.0])));
        c.out += &format!("{name}Do\n");
        c.back();
    }

    /// Writes the fonts, now that it is known which letters are used.
    fn fonts(&mut self) {
        for font in std::mem::take(&mut self.fonts) {
            let facts = font.facts();
            let name = &facts.name;
            let program = self
                .file
                .pack(&format!("/Length1 {}", facts.program.len()), &facts.program);
            let slant = if font.font.slant { -12 } else { 0 };
            let about = self.file.add(
                format!(
                    "<</Type/FontDescriptor/FontName/{name}/Flags 4/FontBBox[{}]\
                     /ItalicAngle {slant}/Ascent {}/Descent {}/CapHeight {}/StemV 80\
                     /FontFile2 {program} 0 R>>",
                    list(facts.bounds),
                    list([facts.ascent]),
                    list([facts.descent]),
                    list([facts.ascent * 0.75]),
                )
                .into_bytes(),
            );
            let widths = list(facts.widths);
            let kid = self.file.add(
                format!(
                    "<</Type/Font/Subtype/CIDFontType2/BaseFont/{name}/CIDToGIDMap/Identity\
                     /CIDSystemInfo<</Registry(Adobe)/Ordering(Identity)/Supplement 0>>\
                     /FontDescriptor {about} 0 R/DW 0/W[1[{widths}]]>>"
                )
                .into_bytes(),
            );
            let map = self.file.pack("", meanings(&font.glyphs).as_bytes());
            self.file.put(
                font.id,
                format!(
                    "<</Type/Font/Subtype/Type0/BaseFont/{name}/Encoding/Identity-H\
                     /DescendantFonts[{kid} 0 R]/ToUnicode {map} 0 R>>"
                )
                .into_bytes(),
            );
        }
    }
}

/// Which letters each number in the text stands for.
fn meanings(glyphs: &[(u16, String, bool)]) -> String {
    let mut out = String::from(
        "/CIDInit/ProcSet findresource begin\n12 dict begin\nbegincmap\n\
         /CIDSystemInfo<</Registry(Adobe)/Ordering(UCS)/Supplement 0>>def\n\
         /CMapName/Adobe-Identity-UCS def\n/CMapType 2 def\n\
         1 begincodespacerange\n<0000><FFFF>\nendcodespacerange\n",
    );
    let known: Vec<(usize, &str)> = glyphs
        .iter()
        .enumerate()
        .filter(|(_, glyph)| !glyph.1.is_empty())
        .map(|(i, glyph)| (i + 1, &glyph.1[..]))
        .collect();
    for part in known.chunks(100) {
        let _ = writeln!(out, "{} beginbfchar", part.len());
        for (number, text) in part {
            let _ = write!(out, "<{number:04X}><");
            for unit in text.encode_utf16() {
                let _ = write!(out, "{unit:04X}");
            }
            out += ">\n";
        }
        out += "endbfchar\n";
    }
    out + "endcmap\nCMapName currentdict/CMap defineresource pop\nend\nend"
}

/// A group that only makes one step fainter, as that step.
fn faded(group: &Group) -> Option<Item> {
    let ([item], []) = (&group.items[..], &group.clip[..]) else {
        return None;
    };
    let less = |paint: &Paint| match paint {
        Paint::Plain(tone) => Some(Paint::Plain(Tone {
            alpha: tone.alpha * group.alpha,
            ..*tone
        })),
        Paint::Ramp(_) => None,
    };
    match item {
        Item::Fill(area, paint) => Some(Item::Fill(area.clone(), less(paint)?)),
        Item::Line(path, pen, paint) => Some(Item::Line(path.clone(), pen.clone(), less(paint)?)),
        _ => None,
    }
}
