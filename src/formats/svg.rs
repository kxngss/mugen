//! Drawing steps as an SVG file: one page, drawn the same by browsers, Figma and Inkscape. So it
//! keeps to what all three know, and what none can be trusted with becomes a picture.

mod font;
#[cfg(test)]
mod tests;

use super::Notes;
use super::pdf::pixels::{self, Part};
use super::pdf::write::number;
use super::pdf::{POINTS, Page, Settings, Watch};
use super::scene::{
    Area, Corner, End, Font, Glyph, Group, Item, Matrix, Mix, Paint, Path, Pen, Photo, Pixels,
    Ramp, Run, Soft, Step, Tone,
};
use std::collections::{BTreeSet, HashMap};
use std::fmt::Write as _;
use std::sync::Arc;

/// Writes a page, or nothing if `watch` says to stop.
pub fn write(page: &Page, settings: &Settings, watch: &Watch) -> Option<(Vec<u8>, Notes)> {
    let mut w = Writer {
        defs: String::new(),
        ids: 0,
        faces: Vec::new(),
        photos: HashMap::new(),
        settings,
        watch,
        notes: Notes::default(),
        per: 1.0,
    };
    let [wide, high] = page.size;
    let mut out = String::new();
    for item in &page.items {
        let shows = item
            .bounds()
            .is_some_and(|[l, t, r, b]| l < wide && t < high && r > 0.0 && b > 0.0);
        if shows {
            w.item(&mut out, item)?;
        }
    }
    let fonts = w.fonts();
    // Pages are measured in points, and pixels are what all programs take a bare number for.
    let mut all = String::from(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\"",
    );
    attribute(&mut all, "width", wide * 96.0 / POINTS);
    attribute(&mut all, "height", high * 96.0 / POINTS);
    all += " viewBox=\"0 0 ";
    number(&mut all, wide);
    all.push(' ');
    number(&mut all, high);
    let _ = write!(all, "\"><title>{}</title>", plain(&page.name));
    if !fonts.is_empty() {
        let _ = write!(all, "<style>{fonts}</style>");
    }
    if !w.defs.is_empty() {
        let _ = write!(all, "<defs>{}</defs>", w.defs);
    }
    all += &out;
    all += "</svg>\n";
    watch.tell(1.0);
    (!watch.stopped()).then(|| (all.into_bytes(), w.notes))
}

/// A font of the file, and what of it is used.
struct Face {
    font: Arc<Font>,
    family: String,
    weight: u16,
    leans: bool,
    free: bool,
    glyphs: BTreeSet<u16>,
    letters: BTreeSet<char>,
}

struct Writer<'a> {
    /// What is referred to by its id.
    defs: String,
    ids: usize,
    faces: Vec<Face>,
    /// Pictures that are in the file, with their id and size.
    photos: HashMap<String, (usize, [usize; 2])>,
    settings: &'a Settings,
    watch: &'a Watch,
    notes: Notes,
    /// Points for each unit of what is being drawn.
    per: f64,
}

fn attribute(out: &mut String, name: &str, value: f64) {
    let _ = write!(out, " {name}=\"");
    number(out, value);
    out.push('"');
}

/// Words as they may stand anywhere in the file.
fn plain(words: &str) -> String {
    let mut out = String::new();
    for c in words.chars() {
        match c {
            '&' => out += "&amp;",
            '<' => out += "&lt;",
            '>' => out += "&gt;",
            '"' => out += "&quot;",
            c if c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}') => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

/// A place, with more digits than lengths have, as they are multiplied by what lies far out.
fn matrix(by: &Matrix) -> String {
    let all = by.0.map(|v| {
        let v = if v.is_finite() { v } else { 0.0 };
        let long = format!("{v:.7}");
        long.trim_end_matches('0').trim_end_matches('.').to_owned()
    });
    format!("matrix({})", all.join(" "))
}

fn drawn(path: &Path) -> String {
    let mut out = String::from(" d=\"");
    let mut put = |letter: char, points: &[[f64; 2]]| {
        out.push(letter);
        for (i, v) in points.iter().flatten().enumerate() {
            if i > 0 {
                out.push(' ');
            }
            number(&mut out, *v);
        }
    };
    for step in &path.0 {
        match *step {
            Step::Move(p) => put('M', &[p]),
            Step::Line(p) => put('L', &[p]),
            Step::Curve(a, b, p) => put('C', &[a, b, p]),
            Step::Close => put('Z', &[]),
        }
    }
    out.push('"');
    out
}

impl Writer<'_> {
    fn id(&mut self) -> usize {
        self.ids += 1;
        self.ids
    }

    fn items(&mut self, out: &mut String, items: &[Item]) -> Option<()> {
        items.iter().try_for_each(|item| self.item(out, item))
    }

    fn item(&mut self, out: &mut String, item: &Item) -> Option<()> {
        if self.watch.stopped() {
            return None;
        }
        match item {
            Item::Fill(area, paint) => self.fill(out, area, paint),
            Item::Line(path, pen, paint) => self.line(out, path, pen, paint),
            Item::Letters(run) => self.letters(out, run),
            Item::Photo(photo, place) => self.photo(out, photo, place),
            Item::Soft(soft) => self.soft(out, item, soft),
            Item::Group(group) => self.group(out, group)?,
            Item::Placed(items, place) => {
                let _ = write!(out, "<g transform=\"{}\">", matrix(place));
                let per = self.per;
                self.per = per * place.scale();
                for (i, item) in items.iter().enumerate() {
                    self.watch.tell(0.95 * i as f64 / items.len() as f64);
                    self.item(out, item)?;
                }
                self.per = per;
                *out += "</g>";
            }
        }
        Some(())
    }

    /// `fill` or `stroke` with its colour, or nothing if it does not show. `back` takes the board
    /// to where the element that has it is.
    fn paint(&mut self, name: &str, paint: &Paint, back: &Matrix) -> Option<String> {
        match paint {
            Paint::Plain(tone) if tone.alpha <= 0.0 => None,
            Paint::Plain(tone) => {
                let mut out = format!(" {name}=\"#{:06x}\"", tone.rgb);
                if tone.alpha < 0.9995 {
                    attribute(&mut out, &format!("{name}-opacity"), tone.alpha);
                }
                Some(out)
            }
            Paint::Ramp(ramp) => {
                let id = self.ramp(ramp, back);
                Some(format!(" {name}=\"url(#i{id})\""))
            }
        }
    }

    fn ramp(&mut self, ramp: &Ramp, back: &Matrix) -> usize {
        let id = self.id();
        let mut stops = ramp.stops.clone();
        let kind = match ramp.radii {
            None => "linearGradient",
            Some(_) => "radialGradient",
        };
        let place = matrix(&back.after(&ramp.place));
        let mut about = format!(
            "<{kind} id=\"i{id}\" gradientUnits=\"userSpaceOnUse\" gradientTransform=\"{place}\""
        );
        let ([x, y], [u, v]) = (ramp.from, ramp.to);
        let mut on = ramp.on;
        match ramp.radii {
            None => {
                for (name, v) in [("x1", x), ("y1", y), ("x2", u), ("y2", v)] {
                    attribute(&mut about, name, v);
                }
            }
            Some([a, b]) => {
                // The larger circle is the outer one, and not every program knows an inner one.
                let (inner, outer, center, focus) = if a <= b {
                    (a, b, [u, v], [x, y])
                } else {
                    stops = stops.iter().rev().map(|(at, tone)| (1.0 - at, *tone)).collect();
                    on.reverse();
                    (b, a, [x, y], [u, v])
                };
                let share = inner / outer.max(1e-9);
                for (at, _) in &mut stops {
                    *at = share + *at * (1.0 - share);
                }
                let all = [
                    ("cx", center[0]),
                    ("cy", center[1]),
                    ("r", outer),
                    ("fx", focus[0]),
                    ("fy", focus[1]),
                ];
                for (name, v) in all {
                    attribute(&mut about, name, v);
                }
            }
        }
        about.push('>');
        // Past its ends a gradient goes on with the last colour, so a clear one ends it.
        let clear = |tone: Tone| Tone { alpha: 0.0, ..tone };
        if !on[0] {
            stops.insert(0, (stops[0].0, clear(stops[0].1)));
        }
        if !on[1] {
            let last = stops[stops.len() - 1];
            stops.push((last.0, clear(last.1)));
        }
        for (at, tone) in stops {
            about += "<stop";
            attribute(&mut about, "offset", at.clamp(0.0, 1.0));
            let _ = write!(about, " stop-color=\"#{:06x}\"", tone.rgb);
            if tone.alpha < 0.9995 {
                attribute(&mut about, "stop-opacity", tone.alpha);
            }
            about += "/>";
        }
        let _ = write!(about, "</{kind}>");
        self.defs += &about;
        id
    }

    fn fill(&mut self, out: &mut String, area: &Area, paint: &Paint) {
        if area.path.0.is_empty() {
            return;
        }
        let Some(paint) = self.paint("fill", paint, &Matrix::SAME) else {
            return;
        };
        let rule = if area.even { " fill-rule=\"evenodd\"" } else { "" };
        let _ = write!(out, "<path{}{paint}{rule}/>", drawn(&area.path));
    }

    fn line(&mut self, out: &mut String, path: &Path, pen: &Pen, paint: &Paint) {
        if path.0.is_empty() || pen.width <= 0.0 {
            return;
        }
        let Some(paint) = self.paint("stroke", paint, &Matrix::SAME) else {
            return;
        };
        let _ = write!(out, "<path{} fill=\"none\"{paint}", drawn(path));
        attribute(out, "stroke-width", pen.width);
        match pen.end {
            End::Flat => {}
            End::Round => *out += " stroke-linecap=\"round\"",
            End::Square => *out += " stroke-linecap=\"square\"",
        }
        match pen.corner {
            Corner::Sharp => attribute(out, "stroke-miterlimit", pen.miter.max(1.0)),
            Corner::Round => *out += " stroke-linejoin=\"round\"",
            Corner::Bevel => *out += " stroke-linejoin=\"bevel\"",
        }
        if !pen.dashes.is_empty() {
            *out += " stroke-dasharray=\"";
            for (i, dash) in pen.dashes.iter().enumerate() {
                if i > 0 {
                    out.push(' ');
                }
                number(out, dash.max(0.0));
            }
            out.push('"');
            if pen.start != 0.0 {
                attribute(out, "stroke-dashoffset", pen.start);
            }
        }
        *out += "/>";
    }

    fn clip(&mut self, area: &Area) -> String {
        let id = self.id();
        let rule = if area.even { " clip-rule=\"evenodd\"" } else { "" };
        let path = drawn(&area.path);
        let _ = write!(self.defs, "<clipPath id=\"i{id}\"><path{path}{rule}/></clipPath>");
        format!(" clip-path=\"url(#i{id})\"")
    }

    fn mask(&mut self, inside: &str, [l, t, r, b]: [f64; 4], kind: &str) -> String {
        let id = self.id();
        let mut about = format!("<mask id=\"i{id}\" maskUnits=\"userSpaceOnUse\"");
        for (name, v) in [("x", l), ("y", t), ("width", r - l), ("height", b - t)] {
            attribute(&mut about, name, v);
        }
        let _ = write!(about, " style=\"mask-type:{kind}\">{inside}</mask>");
        self.defs += &about;
        format!(" mask=\"url(#i{id})\"")
    }

    fn group(&mut self, out: &mut String, group: &Group) -> Option<()> {
        // One around the other, as no element may have two of a kind.
        let mut around: Vec<String> = group.clip.iter().map(|area| self.clip(area)).collect();
        if !group.holes.is_empty() || group.mask.is_some() {
            let Some(bounds) = group.bounds() else {
                return Some(());
            };
            if !group.holes.is_empty() {
                // White stays, and what the rubber covered is painted black on it.
                let mut inside = String::new();
                let white = Tone {
                    rgb: 0xff_ffff,
                    alpha: 1.0,
                };
                self.item(&mut inside, &Item::fill(Path::rect(bounds), Paint::Plain(white)))?;
                self.items(&mut inside, &group.holes)?;
                around.push(self.mask(&inside, bounds, "luminance"));
            }
            if let Some((items, bright)) = &group.mask {
                let mut inside = String::new();
                self.items(&mut inside, items)?;
                around.push(if *bright {
                    self.mask(&inside, bounds, "luminance")
                } else {
                    // Painted white, brightness and opacity are the same, whichever a program
                    // goes by.
                    let id = self.id();
                    let _ = write!(
                        self.defs,
                        "<filter id=\"i{id}\" color-interpolation-filters=\"sRGB\"><feColorMatrix \
                         values=\"0 0 0 0 1 0 0 0 0 1 0 0 0 0 1 0 0 0 1 0\"/></filter>"
                    );
                    let white = format!("<g filter=\"url(#i{id})\">{inside}</g>");
                    self.mask(&white, bounds, "alpha")
                });
            }
        }
        let mix = match group.mix {
            Mix::Normal => "",
            Mix::Multiply => "multiply",
            Mix::Screen => "screen",
            Mix::Overlay => "overlay",
            Mix::Darken => "darken",
            Mix::Lighten => "lighten",
            Mix::Dodge => "color-dodge",
            Mix::Burn => "color-burn",
            Mix::HardLight => "hard-light",
            Mix::SoftLight => "soft-light",
            Mix::Difference => "difference",
            Mix::Exclusion => "exclusion",
            Mix::Hue => "hue",
            Mix::Saturation => "saturation",
            Mix::Color => "color",
            Mix::Luminosity => "luminosity",
            Mix::Add => {
                self.notes.add(tr!("infinity.svg.add_became_screen"));
                "screen"
            }
        };
        let mut look = String::new();
        if group.alpha < 0.9995 {
            attribute(&mut look, "opacity", group.alpha);
        }
        if !mix.is_empty() {
            let _ = write!(look, " style=\"mix-blend-mode:{mix}\"");
        }
        if !look.is_empty() {
            match around.first_mut() {
                Some(first) => *first += &look,
                None => around.push(look),
            }
        }
        for about in &around {
            let _ = write!(out, "<g{about}>");
        }
        self.items(out, &group.items)?;
        around.iter().for_each(|_| *out += "</g>");
        Some(())
    }

    /// Which of the file's fonts this is, or nothing if its letters have to be shapes.
    fn face(&mut self, font: &Arc<Font>) -> Option<usize> {
        if self.settings.outlines {
            return None;
        }
        let at = self.faces.iter().position(|face| *face.font == **font);
        let at = at.unwrap_or_else(|| {
            let (name, weight, leans) = font::named(font);
            // Two fonts that would answer to the same description need a name each.
            let taken = |family: &str| {
                let same = |f: &&Face| (f.weight, f.leans) == (weight, leans);
                self.faces.iter().filter(same).any(|f| f.family == family)
            };
            let family = if taken(&name) {
                (2..).map(|i| format!("{name} {i}")).find(|name| !taken(name))
            } else {
                Some(name)
            };
            let free = font::free(font);
            if !free {
                self.notes.add(tr!("infinity.svg.a_font_became_shapes"));
            }
            self.faces.push(Face {
                font: font.clone(),
                family: family.unwrap_or_default(),
                weight,
                leans,
                free,
                glyphs: BTreeSet::new(),
                letters: BTreeSet::new(),
            });
            self.faces.len() - 1
        });
        self.faces[at].free.then_some(at)
    }

    fn letters(&mut self, out: &mut String, run: &Run) {
        // Something else paints these.
        if run.hidden {
            return;
        }
        let shapes = run.shapes();
        let face = self.face(&run.font);
        // An outline lies behind the letters, so it is drawn on its own.
        let behind = usize::from(run.outline.is_some()).min(shapes.len());
        let count = if face.is_some() { behind } else { shapes.len() };
        for item in &shapes[..count] {
            match item {
                Item::Fill(area, paint) => self.fill(out, area, paint),
                Item::Line(path, pen, paint) => self.line(out, path, pen, paint),
                _ => {}
            }
        }
        let Some(at) = face else { return };
        let back = run.place.back().unwrap_or(Matrix::SAME);
        let Some(mut about) = self.paint("fill", &run.paint, &back) else {
            return;
        };
        let heavy = run.font.weight(run.size) * run.size;
        if heavy > 0.0
            && let Some(line) = self.paint("stroke", &run.paint, &back)
        {
            about += &line;
            about += " stroke-linejoin=\"round\"";
            attribute(&mut about, "stroke-width", heavy);
        }
        let face = &mut self.faces[at];
        for glyph in &run.glyphs {
            face.glyphs.insert(glyph.id);
            face.letters.extend(glyph.text.chars());
        }
        let _ = write!(
            about,
            " font-family=\"{}\" font-weight=\"{}\"",
            quoted(&face.family),
            face.weight
        );
        if face.leans {
            about += " font-style=\"italic\"";
        }
        attribute(&mut about, "font-size", run.size);
        let place = matrix(&run.place);
        let level = |a: &Glyph, b: &Glyph| (a.at[1] - b.at[1]).abs() < 1e-3;
        for line in run.glyphs.chunk_by(level) {
            let (spans, gap) = spans(run, line);
            if spans.is_empty() {
                continue;
            }
            let _ = write!(out, "<text transform=\"{place}\"{about} xml:space=\"preserve\"");
            if gap != 0.0 {
                attribute(out, "letter-spacing", gap);
            }
            out.push('>');
            for ([x, y], words) in spans {
                *out += "<tspan";
                attribute(out, "x", x);
                attribute(out, "y", y);
                let _ = write!(out, ">{}</tspan>", plain(&words));
            }
            *out += "</text>";
        }
    }

    /// The fonts with the letters that turned out to be used.
    fn fonts(&mut self) -> String {
        let mut out = String::new();
        for face in &self.faces {
            if face.glyphs.is_empty() {
                continue;
            }
            // Where it is missing, a program still finds an installed font by its name.
            let Some(bytes) = font::woff(&face.font, &face.glyphs, &face.letters) else {
                continue;
            };
            let style = if face.leans { "italic" } else { "normal" };
            let _ = write!(
                out,
                "@font-face{{font-family:'{}';font-weight:{};font-style:{style};\
                 src:url(data:font/woff;base64,{}) format('woff')}}",
                face.family,
                face.weight,
                rune_base64::STANDARD.encode(bytes)
            );
        }
        out
    }

    fn photo(&mut self, out: &mut String, photo: &Photo, place: &Matrix) {
        let Some(part) = Part::of(photo, place) else {
            return;
        };
        let size = part.size(photo, self.settings.dpi / POINTS * self.per);
        let key = format!(
            "{:p} {part:?} {size:?} {:?} {} {}",
            Arc::as_ptr(&photo.picture),
            photo.adjust,
            photo.invert,
            photo.hard
        );
        let kept = self.photos.get(&key).copied();
        let kept = kept.or_else(|| {
            let (kind, bytes) = match part.untouched(photo, size) {
                Some((bytes, _)) => ("jpeg", bytes),
                None => packed(&part.pixels(photo, size)?, pixels::was_jpeg(photo))?,
            };
            let made = (self.picture(kind, &bytes, size, photo.hard), size);
            self.photos.insert(key, made);
            Some(made)
        });
        let Some((id, size)) = kept else {
            self.notes
                .add(tr!("infinity.pdf.write.a_picture_that_could_not_be_read"));
            return;
        };
        let cuts = part.cuts(photo).then(|| {
            let path = Path::rect([0.0, 0.0, 1.0, 1.0]).placed(place);
            self.clip(&Area { path, even: false })
        });
        if let Some(clip) = &cuts {
            let _ = write!(out, "<g{clip}>");
        }
        shown(out, id, size, &place.after(&part.spot()));
        if cuts.is_some() {
            *out += "</g>";
        }
    }

    /// Puts a picture among what is referred to.
    fn picture(&mut self, kind: &str, bytes: &[u8], [w, h]: [usize; 2], hard: bool) -> usize {
        let id = self.id();
        let hard = if hard { " style=\"image-rendering:pixelated\"" } else { "" };
        let _ = write!(
            self.defs,
            "<image id=\"i{id}\" width=\"{w}\" height=\"{h}\" preserveAspectRatio=\"none\"{hard} \
             xlink:href=\"data:image/{kind};base64,{}\"/>",
            rune_base64::STANDARD.encode(bytes)
        );
        id
    }

    /// What has no outline becomes pixels, and only that.
    fn soft(&mut self, out: &mut String, item: &Item, soft: &Soft) {
        let scale = self.settings.dpi / POINTS * self.per;
        let Some(made) = pixels::soft(item, soft, scale, &self.watch.stop) else {
            return;
        };
        if made.coarse {
            self.notes
                .add(tr!("infinity.pdf.write.a_very_large_shadow_or_soft_stroke"));
        }
        if let Some((kind, bytes)) = packed(&made.pixels, false) {
            let id = self.picture(kind, &bytes, made.pixels.size, false);
            shown(out, id, made.pixels.size, &made.place);
        }
    }
}

/// Draws a picture that is in the file where `place` puts the unit square.
fn shown(out: &mut String, id: usize, size: [usize; 2], place: &Matrix) {
    let place = matrix(&place.after(&Matrix::scaled(size.map(|v| 1.0 / v as f64))));
    let _ = write!(out, "<use xlink:href=\"#i{id}\" transform=\"{place}\"/>");
}

/// Pixels as a file: a photo that has nothing to see through as the JPEG it was.
fn packed(pixels: &Pixels, photo: bool) -> Option<(&'static str, Vec<u8>)> {
    let [w, h] = pixels.size.map(|v| v as u32);
    if photo && pixels.rgba.chunks_exact(4).all(|p| p[3] == 255) {
        let all = pixels.rgba.chunks_exact(4);
        let rgb: Vec<u8> = all.flat_map(|p| p[..3].iter().copied()).collect();
        if let Ok(bytes) = rune::encode_jpeg_rgb8(w, h, &rgb, 90) {
            return Some(("jpeg", bytes));
        }
    }
    Some(("png", rune::encode_png_rgba8(w, h, &pixels.rgba).ok()?))
}

/// A family's name as an attribute has it. Words that begin with a digit need quotes.
fn quoted(family: &str) -> String {
    let odd = |word: &str| !word.starts_with(char::is_alphabetic);
    if family.split(' ').any(odd) {
        format!("'{family}'")
    } else {
        family.to_owned()
    }
}

/// Letters on one line as words that each begin where they have to, and how far the letters are
/// apart. A program with another version of the font is then at most a word off.
fn spans(run: &Run, line: &[Glyph]) -> (Vec<([f64; 2], String)>, f64) {
    let rtl = |c: char| matches!(c, '\u{590}'..='\u{8ff}' | '\u{fb1d}'..='\u{fdff}' | '\u{fe70}'..='\u{fefc}');
    if line.iter().any(|glyph| glyph.text.contains(rtl)) {
        // Letters come from left to right, and are read the other way.
        let words: String = line.iter().rev().map(|glyph| &glyph.text[..]).collect();
        let first = line.iter().find(|glyph| !glyph.text.trim().is_empty());
        let all = first.map(|glyph| (glyph.at, words.trim().to_owned()));
        return (all.into_iter().collect(), 0.0);
    }
    let long = |glyph: &Glyph| run.font.advance(glyph.id) * run.size;
    let mut gaps: Vec<f64> = (line.windows(2))
        .map(|pair| pair[1].at[0] - pair[0].at[0] - long(&pair[0]))
        .collect();
    gaps.sort_by(f64::total_cmp);
    let far = 0.01 * run.size;
    let spaced = |gaps: &[f64]| gaps[0] > far || gaps[gaps.len() - 1] < -far;
    let gap = if gaps.len() > 1 && spaced(&gaps) { gaps[gaps.len() / 2] } else { 0.0 };
    let mut all: Vec<([f64; 2], String)> = Vec::new();
    let (mut pen, mut begins) = (0.0, true);
    for glyph in line {
        let blank = glyph.text.chars().all(char::is_whitespace) && !glyph.text.is_empty();
        // What letters that move closer add up to is taken back with every word.
        if all.is_empty() || begins && !blank && (glyph.at[0] - pen).abs() > far {
            all.push((glyph.at, String::new()));
            pen = glyph.at[0];
        }
        if let Some((_, words)) = all.last_mut() {
            *words += &glyph.text;
        }
        begins = blank;
        pen += long(glyph) + gap;
    }
    all.retain(|(_, words)| !words.trim().is_empty());
    (all, gap)
}
