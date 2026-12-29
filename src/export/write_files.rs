//! Writing the files of an export, away from the window.

use super::choices::{Choices, Format};
use super::output_sheets::{Layer, Source, thinned};
use crate::file::{Beside, plain};
use crate::formats::pdf::{self, Page, Watch};
use crate::formats::print_layout::{self, Back};
use crate::formats::scene::pixels::Canvas;
use crate::formats::scene::{Matrix, Painter};
use crate::formats::{self, Drawn, Leaf, Notes, svg};
use crate::pages::paper::Model;
use std::collections::HashSet;
use std::ops::Range;
use std::path::{Path, PathBuf};

/// The most pixels in one picture. While it is drawn each takes sixteen bytes.
const PIXELS: f64 = 16e6;

/// Where files go.
#[derive(Clone, Debug, PartialEq)]
pub enum Place {
    /// All pages in this one.
    File(PathBuf),
    /// One for each page, named after it.
    Folder(PathBuf),
}

pub struct Done {
    pub files: Vec<PathBuf>,
    pub notes: Notes,
}

/// Why nothing was written.
#[derive(Debug, PartialEq)]
pub enum Failed {
    Stopped,
    Because(String),
}

/// Writes `sources` as `choices` say. Every file is finished next to its place before the first
/// one goes there, so whatever goes wrong until then leaves everything as it was.
pub fn run(
    sources: &[Source],
    choices: &Choices,
    place: &Place,
    watch: &Watch,
) -> Result<Done, Failed> {
    let paths = match place {
        Place::File(path) => vec![path.clone()],
        Place::Folder(folder) => names(folder, sources, choices.format.ending()),
    };
    // Laying the pages out is one more piece of work before the files.
    watch.file(0, paths.len() + 1);
    let mut notes = Notes::default();
    let mut sheets = if choices.format == Format::Pdf || choices.format.is_picture() {
        lay(sources, choices, watch, &mut notes)?
    } else {
        Vec::new()
    };
    let mut painter = Painter::new();
    let mut finished = Vec::new();
    for (i, path) in paths.iter().enumerate() {
        watch.file(i + 1, paths.len() + 1);
        let part = match place {
            Place::Folder(_) => i..i + 1,
            Place::File(_) => 0..sources.len(),
        };
        let mut pages = |part: Range<usize>| -> Vec<Page> {
            part.flat_map(|i| std::mem::take(&mut sheets[i])).collect()
        };
        let written = match choices.format {
            Format::Pdf => {
                let name = path.file_stem().unwrap_or_default().to_string_lossy();
                pdf::write(&pages(part), &choices.settings(&name), watch)
            }
            Format::Png => pages(part)
                .first()
                .and_then(|sheet| picture(sheet, choices.dpi, watch)),
            Format::Svg => pages(part)
                .first()
                .and_then(|sheet| svg::write(sheet, &choices.settings(""), watch)),
            _ => bytes(&mut painter, &sources[part], choices, watch),
        };
        if watch.stopped() {
            return Err(Failed::Stopped);
        }
        let because =
            || Failed::Because(tr!("export.job.one_of_the_pages_cannot_be_written").into());
        let (bytes, own) = written.ok_or_else(because)?;
        notes.extend(own);
        finished.push(Beside::new(&bytes, path).map_err(|e| Failed::Because(plain(&e)))?);
    }
    if watch.stopped() {
        return Err(Failed::Stopped);
    }
    let count = finished.len();
    for (i, file) in finished.into_iter().enumerate() {
        file.settle().map_err(|error| {
            let why = plain(&error);
            Failed::Because(match i {
                0 => why,
                _ => tr!(
                    "export.job.why_i_of_count_files_were_written",
                    why = why,
                    i = i,
                    count = count
                ),
            })
        })?;
    }
    Ok(Done {
        files: paths,
        notes,
    })
}

/// Every page's sheets for a PDF or pictures, in a PDF with the page as a board of its own if it is to come back.
fn lay(
    sources: &[Source],
    choices: &Choices,
    watch: &Watch,
    notes: &mut Notes,
) -> Result<Vec<Vec<Page>>, Failed> {
    let picked = vec![true; sources.len()];
    let mut done = 0.0;
    let laid = Layer::new().lay(sources, &picked, choices, &watch.stop, |_| {
        done += 1.0;
        watch.tell(done / sources.len() as f64);
    });
    let (laid, own) = laid.ok_or(Failed::Stopped)?;
    notes.extend(own);
    let linked = |o: &std::sync::Arc<crate::object::Object>| o.link.is_some() || o.parts().is_some_and(|p| p.linked());
    if matches!(choices.format, Format::Pdf | Format::Svg) && sources.iter().any(|s| s.leaf.objects.iter().any(linked)) {
        notes.add(tr!("export.job.links_show_but_do_not_open"));
    }
    let mut sheets: Vec<Vec<Page>> = sources.iter().map(|_| Vec::new()).collect();
    for one in laid {
        let mut sheet = one.sheet;
        // Colours that were taken out must not come back by themselves.
        let pdf = choices.format == Format::Pdf;
        if pdf && choices.keep && !choices.grey && one.of == 1 {
            let copy = copy(&sources[one.page].leaf, choices);
            sheet.board = print_layout::board(&[copy], |_, _| true);
        }
        sheets[one.page].push(sheet);
    }
    Ok(sheets)
}

/// What a PDF keeps of a page for Mugen: nothing that was left out of what it shows.
fn copy(leaf: &Leaf, choices: &Choices) -> Leaf {
    let mut leaf = thinned(leaf, choices).shown(&mut Notes::default());
    if !choices.pattern {
        leaf.paper.model = Model::None;
    }
    if choices.back == Back::None {
        leaf.paper.color = Some(0xff_ffff);
    }
    leaf
}

/// A sheet as a PNG, see-through where nothing is on it.
fn picture(sheet: &Page, dpi: f64, watch: &Watch) -> Option<(Vec<u8>, Notes)> {
    let mut notes = Notes::default();
    let [w, h] = sheet.size.map(|v| v.max(1e-3));
    let most = (PIXELS / (w * h)).sqrt();
    let mut scale = dpi / 72.0;
    if scale > most {
        scale = most;
        notes.add(tr!("export.job.a_page_is_too_large_for_this"));
    }
    let size = [w, h].map(|v| ((v * scale).round() as usize).max(1));
    let mut canvas = Canvas::new(size);
    let to = [size[0] as f64 / w, 0.0, 0.0, size[1] as f64 / h, 0.0, 0.0];
    canvas.draw(&sheet.items, &Matrix(to), &watch.stop);
    if watch.stopped() {
        return None;
    }
    let [w, h] = size.map(|v| v as u32);
    let png = rune::encode_png_rgba8(w, h, &canvas.pixels().rgba).ok()?;
    Some((png, notes))
}

/// A file of any format but PDF, PNG and SVG.
fn bytes(
    painter: &mut Painter,
    sources: &[Source],
    choices: &Choices,
    watch: &Watch,
) -> Option<(Vec<u8>, Notes)> {
    let leaves = sources.iter().map(|s| thinned(&s.leaf, choices));
    let mut notes = Notes::default();
    let Some(kind) = choices.format.kind() else {
        let leaves: Vec<Leaf> = leaves.collect();
        return Some((print_layout::board(&leaves, |_, _| true)?, notes));
    };
    let leaves: Vec<Leaf> = leaves.map(|leaf| leaf.flat(&mut notes)).collect();
    let mut drawn = Drawn::new();
    for (i, leaf) in leaves.iter().enumerate() {
        let leaf = std::slice::from_ref(leaf);
        let own = print_layout::pictures(painter, leaf, choices.effects, choices.dpi, &watch.stop);
        drawn.extend(own);
        watch.tell((i + 1) as f64 / leaves.len() as f64);
        if watch.stopped() {
            return None;
        }
    }
    let (bytes, own) = formats::write(kind, &leaves, choices.options(), &drawn)?;
    notes.extend(own);
    Some((bytes, notes))
}

/// A file for each page, with names that no file there has yet.
fn names(folder: &Path, sources: &[Source], ending: &str) -> Vec<PathBuf> {
    let mut taken = HashSet::new();
    let mut free = |source: &Source| {
        let name = tame(&source.leaf.name);
        let all = (1..).map(|n| match n {
            1 => format!("{name}.{ending}"),
            _ => format!("{name} ({n}).{ending}"),
        });
        let mut all =
            all.filter(|file| !folder.join(file).exists() && taken.insert(file.to_lowercase()));
        folder.join(all.next().unwrap_or_default())
    };
    sources.iter().map(&mut free).collect()
}

/// A page's name as one that every system takes for a file.
pub fn tame(name: &str) -> String {
    let safe = |c: char| match c {
        '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => ' ',
        c if c.is_control() => ' ',
        c => c,
    };
    let name: String = name.chars().map(safe).take(100).collect();
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let name = name.trim_matches(['.', ' ']);
    // Windows keeps these for devices, whatever follows a dot.
    let stem = name.split('.').next().unwrap_or_default().trim_end();
    let stem = stem.to_ascii_uppercase();
    let numbered = |of: &str| {
        let rest = stem.strip_prefix(of);
        rest.is_some_and(|n| n.len() == 1 && n.chars().all(|c| c.is_ascii_digit()))
    };
    let device = ["CON", "PRN", "AUX", "NUL"].contains(&&*stem);
    match name {
        "" => tr!("settings.page").into(),
        _ if device || numbered("COM") || numbered("LPT") => {
            tr!("export.job.page_name", name = name)
        }
        _ => name.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::super::choices::{Endless, Files};
    use super::*;
    use crate::formats::Kind;
    use crate::formats::tests::board;
    use std::sync::Arc;
    use std::sync::atomic::Ordering;

    fn sources() -> Vec<Source> {
        let all = board().into_iter().enumerate();
        all.map(|(id, leaf)| Source {
            id,
            version: 1,
            leaf: Arc::new(leaf),
        })
        .collect()
    }

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let name = format!("mugen-export-{}-{name}", std::process::id());
            let folder = std::env::temp_dir().join(name);
            std::fs::create_dir_all(&folder).unwrap();
            Self(folder)
        }

        fn names(&self) -> Vec<String> {
            let all = std::fs::read_dir(&self.0).unwrap();
            let name = |entry: std::io::Result<std::fs::DirEntry>| {
                entry.unwrap().file_name().into_string().unwrap()
            };
            let mut all: Vec<String> = all.map(name).collect();
            all.sort();
            all
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn of(format: Format) -> Choices {
        Choices {
            format,
            dpi: 72.0,
            ..Choices::default()
        }
    }

    #[test]
    fn every_format_is_written_and_read_back() {
        let folder = Folder::new("all");
        let sources = sources();
        for format in Format::read().filter(|format| Format::WRITTEN.contains(format)) {
            let path = folder.0.join(format!("Board.{}", format.ending()));
            let place = Place::File(path.clone());
            let watch = Watch::default();
            let done = run(&sources, &of(format), &place, &watch).ok().unwrap();
            assert_eq!(done.files, [path.clone()]);
            let bytes = std::fs::read(&path).unwrap();
            let pages: Vec<_> = match format.kind() {
                None => {
                    let pages = crate::file::decode(&bytes).unwrap().pages;
                    pages.into_iter().map(|p| (p.name, p.objects)).collect()
                }
                Some(kind) => {
                    let sheets = formats::read(kind, &bytes, "x").unwrap().sheets;
                    sheets.into_iter().map(|s| (s.name, s.objects)).collect()
                }
            };
            assert_eq!(pages.len(), 2, "{format:?}");
            for ((name, objects), source) in pages.iter().zip(&sources) {
                assert_eq!(name, &source.leaf.name);
                assert_eq!(objects.len(), source.leaf.objects.len(), "{format:?}");
            }
        }
        assert_eq!(folder.names().len(), 4, "nothing else is left lying around");
    }

    #[test]
    fn a_file_for_each_page_never_replaces_another() {
        let folder = Folder::new("each");
        let mut sources = sources();
        let named = |source: &mut Source, name: &str| {
            Arc::make_mut(&mut source.leaf).name = name.into();
        };
        named(&mut sources[0], "Plan: a/b");
        named(&mut sources[1], "plan a b");
        std::fs::write(folder.0.join("Plan a b.pdf"), b"mine").unwrap();
        let choices = Choices {
            files: Files::Each,
            ..of(Format::Pdf)
        };
        let place = Place::Folder(folder.0.clone());
        run(&sources, &choices, &place, &Watch::default())
            .ok()
            .unwrap();
        assert_eq!(folder.names().len(), 3);
        assert_eq!(
            std::fs::read(folder.0.join("Plan a b.pdf")).unwrap(),
            b"mine"
        );
        for name in folder.names().iter().filter(|name| name.contains('(')) {
            let bytes = std::fs::read(folder.0.join(name)).unwrap();
            assert_eq!(
                formats::read(Kind::Pdf, &bytes, "x").unwrap().sheets.len(),
                1
            );
        }
        assert_eq!(tame("  ..  "), "Page");
        assert_eq!(tame("con.txt"), "Page con.txt");
        assert_eq!(tame("COM1"), "Page COM1");
        assert_eq!(tame("Console\n1"), "Console 1");
    }

    #[test]
    fn every_page_becomes_a_picture_of_its_own() {
        let folder = Folder::new("png");
        let mut sources = sources();
        let sheet = Arc::make_mut(&mut sources[1].leaf);
        (sheet.name, sheet.paper.infinite) = ("Sheet".into(), false);
        (sheet.paper.size, sheet.paper.dpi) = ([800.0, 600.0], 96);
        let place = Place::Folder(folder.0.clone());
        let made = |choices: &Choices| {
            let done = run(&sources, choices, &place, &Watch::default()).ok();
            let done = done.unwrap();
            assert_eq!(done.files.len(), 2);
            let png = std::fs::read(&done.files[1]).unwrap();
            let image = rune::ImageCache::new(Arc::new(|| {})).load(png);
            image.wait().unwrap();
            let (w, h, rgba) = image.mip_to_rgba(0).unwrap();
            let corner = [rgba[0], rgba[1], rgba[2], rgba[3]];
            ([w, h], corner, done.notes.lines().len())
        };
        // 800 pixels at 96 to the inch are 600 points.
        let (size, corner, notes) = made(&of(Format::Png));
        assert_eq!((size, corner[3], notes), ([600, 450], 255, 0));
        let bare = Choices {
            paper: false,
            pattern: false,
            kinds: [false; 7],
            dpi: 144.0,
            ..of(Format::Png)
        };
        let (size, corner, _) = made(&bare);
        assert_eq!((size, corner[3]), ([1200, 900], 0));
        assert_eq!(folder.names().len(), 4);

        // One that would take too much memory gets fewer pixels, and that is said.
        let huge = Page {
            size: [14_400.0, 7_200.0],
            items: Vec::new(),
            ..lay(&sources, &bare, &Watch::default(), &mut Notes::default())
                .ok()
                .unwrap()
                .remove(1)
                .remove(0)
        };
        let (png, notes) = picture(&huge, 1200.0, &Watch::default()).unwrap();
        let side = |at: usize| u32::from_be_bytes(png[at..at + 4].try_into().unwrap());
        assert!(side(16) * side(20) <= 16_010_000 && side(16) > 5_600);
        assert_eq!(notes.lines().len(), 1);
    }

    #[test]
    fn stopping_or_failing_leaves_what_was_there() {
        let folder = Folder::new("stop");
        let path = folder.0.join("Board.pdf");
        std::fs::write(&path, b"before").unwrap();
        let watch = Watch::default();
        watch.stop.store(true, Ordering::Relaxed);
        for format in &Format::WRITTEN {
            let place = Place::File(path.clone());
            let why = run(&sources(), &of(*format), &place, &watch).err();
            assert_eq!(why, Some(Failed::Stopped));
        }
        let gone = Place::File(folder.0.join("no such folder").join("Board.pdf"));
        let why = run(&sources(), &of(Format::Pdf), &gone, &Watch::default());
        assert!(matches!(why.err(), Some(Failed::Because(_))));
        assert_eq!(std::fs::read(&path).unwrap(), b"before");
        assert_eq!(folder.names(), ["Board.pdf"]);
    }

    #[test]
    fn a_copy_for_mugen_has_nothing_that_was_left_out() {
        let choices = Choices {
            kinds: [false, false, true, false, false, false, false],
            pattern: false,
            ..of(Format::Pdf)
        };
        let mut notes = Notes::default();
        let all = |choices: &Choices, notes: &mut Notes| {
            lay(&sources(), choices, &Watch::default(), notes).unwrap()
        };
        let sheets = all(&choices, &mut notes);
        let board = crate::file::decode(sheets[0][0].board.as_ref().unwrap()).unwrap();
        assert_eq!(board.pages[0].paper.model, Model::None);
        let shapes = |o: &Arc<crate::object::Object>| o.kind() == crate::object::Kind::Shape;
        assert!(board.pages[0].objects.iter().all(shapes));
        for choices in [
            Choices {
                keep: false,
                ..choices.clone()
            },
            Choices {
                grey: true,
                ..choices.clone()
            },
            Choices {
                sheet: 5,
                endless: Endless::Several,
                ..choices
            },
        ] {
            assert!(all(&choices, &mut notes)[0][0].board.is_none());
        }
    }
}
