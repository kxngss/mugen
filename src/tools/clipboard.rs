//! Copying and pasting: objects among themselves, and pictures and words with other programs.

use super::{Tool, data, image, select, text, word_format_bar};
use crate::app::features;
use crate::canvas::Canvas;
use crate::export::print;
use crate::formats::{Notes, markdown};
use crate::object::data::cells;
use crate::object::frame::Frame;
use crate::object::text::{List, Sizing, TextBody};
use crate::object::{Body, Object, fresh};
use rune::{ClipboardContent, ClipboardImage, Image, Tx};
use std::sync::Arc;

/// Angle brackets, for code.
pub const CODE: [&str; 2] = ["m16 18 6-6-6-6", "m8 6-6 6 6 6"];
/// Marks what this window copied, so it is pasted as the objects it was.
const MIME: &str = "application/x-mugen-objects";
/// Most pixels of a picture handed to other programs, so copying one is not felt.
pub const PIXELS: u32 = 4_000_000;

/// Copies what is selected, and its words or picture for other programs.
pub fn copy(c: &mut Canvas, tx: &mut Tx) -> bool {
    if crate::together::withholds(c) || !select::copy(c) {
        return false;
    }
    let selected = c.selected();
    let words: Vec<String> = selected.iter().filter_map(|o| said(o)).collect();
    let since = std::time::SystemTime::UNIX_EPOCH.elapsed();
    let stamp = format!("{}-{}", since.map_or(0, |t| t.as_nanos()), fresh());
    c.copied = (stamp.clone().into_bytes(), words.join("\n\n"));
    let mut content = ClipboardContent::new(c.copied.1.clone()).with_type(MIME, stamp);
    if let [one] = &selected[..]
        && let Body::Image(body) = &one.body
    {
        let image = &body.picture.image;
        let small = |&level: &usize| {
            image
                .with_mip(level, |w, h, _| w * h <= PIXELS)
                .unwrap_or(false)
        };
        let level = (0..image.mip_count()).find(small);
        let pixels = level.and_then(|level| image.mip_to_rgba(level));
        if let Some(png) = pixels.and_then(|(w, h, rgba)| ClipboardImage::from_rgba(w, h, &rgba)) {
            content = content.with_image(png);
        }
    }
    tx.copy_rich(content);
    true
}

/// Copies a picture of the whole page.
pub fn copy_page(c: &mut Canvas, tx: &mut Tx) {
    if crate::together::withholds(c) {
        return;
    }
    let name = c.page().name.clone();
    copy_picture(c, tx, name);
}

/// Copies a picture of the box around what is selected.
// shortcut: whatever else lies in the box is in the picture too. Draw only the selection when
// that gets in the way.
pub fn copy_selection_picture(c: &mut Canvas, tx: &mut Tx) {
    if crate::together::withholds(c) {
        return;
    }
    let Some([l, t, r, b]) = crate::object::extent(&c.selected()) else {
        return;
    };
    c.printing_part = Some([l - 16.0, t - 16.0, r + 16.0, b + 16.0]);
    let name = tr!("canvas.helpers.selection").into();
    copy_picture(c, tx, name);
}

fn copy_picture(c: &mut Canvas, tx: &mut Tx, name: String) {
    print::picture(c, tx, f64::from(PIXELS), move |c, picture, tx| {
        let picture = match picture {
            Ok(picture) => picture,
            Err(why) => {
                return c.say(tr!(
                    "tools.clipboard.the_canvas_was_not_copied_why",
                    why = why
                ));
            }
        };
        let (w, h) = picture.size();
        let image = c.images.rgba(w, h, picture.rgba());
        c.copying = Some((image, name));
        tx.wake_after(std::time::Duration::ZERO);
    });
}

/// Hands the picture of a page over as soon as it is ready. It becomes a PNG away from the window.
pub fn step(c: &mut Canvas, tx: &mut Tx) {
    let ready = |(image, _): &mut (Image, String)| image.is_ready() || image.error().is_some();
    let Some((image, name)) = c.copying.take_if(ready) else {
        return;
    };
    if crate::together::withholds(c) {
        return;
    }
    tx.copy_image_then(&image, move |c: &mut Canvas, done, _| {
        c.say(match done {
            Ok(()) => tr!("tools.clipboard.copied_name_as_png", name = name),
            Err(why) => tr!(
                "tools.clipboard.name_was_not_copied_why",
                name = name,
                why = why
            ),
        });
    });
}

/// What an object says, if it is about words.
pub fn said(object: &Object) -> Option<String> {
    let words = match &object.body {
        Body::Text(text) => text.words.clone(),
        Body::Shape(shape) => shape.words.clone(),
        Body::Data(data) => data.tabbed(),
        Body::Math(math) => math.source.clone(),
        Body::Graph(graph) => graph.source.clone(),
        Body::Ink { .. } | Body::Image(_) | Body::Audio(_) => return None,
    };
    (!words.is_empty()).then_some(words)
}

/// Pastes what was copied last, here or anywhere else. The answer comes a frame later.
pub fn paste(tx: &mut Tx) {
    tx.read_clipboard_format(MIME, |c: &mut Canvas, stamp, tx| {
        if stamp.is_some_and(|stamp| stamp == c.copied.0) {
            objects(c);
        } else {
            tx.read_clipboard(|c: &mut Canvas, content, _| take(c, content));
        }
    });
}

fn objects(c: &mut Canvas) {
    c.set_tool(Tool::Select);
    select::paste(c);
}

fn take(c: &mut Canvas, content: &ClipboardContent) {
    let words = content.text();
    if !content.files().is_empty() {
        image::take_files(c, content.files(), None);
    } else if words.trim().is_empty()
        && let Some(picture) = content.image()
    {
        image::take(
            c,
            picture.png().to_vec(),
            tr!("tools.clipboard.pasted_picture").into(),
            None,
        );
    } else if words.trim().is_empty() || words == c.copied.1 {
        objects(c);
    } else if let Some(rows) = cells::tabbed(words).filter(|_| features::places::has("paste-table")) {
        data::table(c, rows, None);
    } else {
        words_at(c, words, None);
    }
}

/// Puts words from elsewhere on the page, as what they were written to be.
pub fn words_at(c: &mut Canvas, words: &str, at: Option<[f64; 2]>) {
    let diagram = features::places::has("paste-mermaid") && crate::formats::mermaid::looks(words);
    if !diagram && !(features::places::has("paste-markdown") && markdown::looks(words)) {
        return write(c, words, at);
    }
    let mut notes = Notes::default();
    let looks = markdown::Looks {
        text: c.kit.now.text.clone(),
        data: c.kit.now.data.clone(),
    };
    let pieces = if diagram {
        vec![markdown::Piece::Code("mermaid".into(), words.into())]
    } else {
        markdown::read(words, &mut notes)
    };
    let all = markdown::lay(pieces, &looks, &mut notes);
    if all.is_empty() {
        return write(c, words, at);
    }
    put(c, all, at);
    if !c.barred() && !notes.lines().is_empty() {
        c.say(notes.lines().join(" "));
    }
}

/// Puts new objects on the page as they lie to each other and selects them. What is too high for
/// the window begins at its top.
pub fn put(c: &mut Canvas, all: Vec<Arc<Object>>, at: Option<[f64; 2]>) {
    c.finish_work();
    if c.barred() || all.is_empty() {
        return;
    }
    let far = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    let [l, t, r, b] = all.iter().fold(far, |[l, t, r, b], o| {
        let own = o.frame.bounds(0.0);
        [l.min(own[0]), t.min(own[1]), r.max(own[2]), b.max(own[3])]
    });
    let view = c.world_view();
    let at = at.unwrap_or([(view[0] + view[2]) / 2.0, (view[1] + view[3]) / 2.0]);
    let room = view[3] - view[1];
    let top = (at[1] - (b - t) / 2.0).max(view[1] + room * 0.12);
    let by = [at[0] - (l + r) / 2.0, top - t];
    let moved = |o: Arc<Object>| {
        o.with(|o| {
            o.frame.center[0] += by[0];
            o.frame.center[1] += by[1];
        })
    };
    let all: Vec<_> = all.into_iter().map(moved).collect();
    c.set_tool(Tool::Select);
    c.selection = all.iter().map(|o| o.id).collect();
    let list = c.objects().iter().cloned().chain(all).collect();
    c.commit_objects(list);
}

/// Copies the selected words, or what the selected objects say, as Markdown.
pub fn copy_markdown(c: &mut Canvas, tx: &mut Tx) -> bool {
    if crate::together::withholds(c) {
        return false;
    }
    text::poll(c);
    let said = match word_format_bar::chosen(c) {
        Some((id, from, to)) => {
            let object = c.objects().iter().find(|o| o.id == id);
            object.and_then(|o| {
                let (words, parts) = match &o.body {
                    Body::Text(body) => (&body.words, &body.parts),
                    Body::Shape(body) => (&body.words, &body.parts),
                    _ => return None,
                };
                let part = parts.part(from..to);
                Some(markdown::lines(words.get(from..to)?, &part, List::None))
            })
        }
        None => Some(markdown::write(&c.selected())),
    };
    let Some(said) = said.filter(|said| !said.is_empty()) else {
        return false;
    };
    tx.copy(said);
    c.say(tr!("tools.clipboard.copied_as_markdown"));
    true
}

pub fn stamp(c: &mut Canvas, tx: &mut Tx) {
    insert(c, &crate::app::clock::stamp(), tx);
}

pub fn date(c: &mut Canvas, tx: &mut Tx) {
    insert(c, &crate::app::clock::date(), tx);
}

pub fn time(c: &mut Canvas, tx: &mut Tx) {
    insert(c, &crate::app::clock::time(), tx);
}

/// Writes words where the caret is, or in a text of their own.
fn insert(c: &mut Canvas, words: &str, tx: &mut Tx) {
    if let Some(editing) = &mut c.editing {
        editing.edit.insert(words);
        text::follow(c, tx);
    } else {
        write(c, words, None);
    }
}

/// Puts words on the page in a box of their own.
pub fn write(c: &mut Canvas, words: &str, at: Option<[f64; 2]>) {
    c.finish_work();
    if c.barred() {
        return;
    }
    let [l, t, r, b] = c.world_view();
    let mut look = c.kit.now.text.clone();
    let words = words.replace("\r\n", "\n").trim_end().to_owned();
    let mut frame = Frame::around([0.0, 0.0, 1.0, 1.0]);
    let mut body = TextBody::new(words, look.clone());
    body.look.sizing = Sizing::Auto;
    frame = body.fit(&frame);
    let most = (r - l) * 0.5;
    if frame.size[0] > most {
        look.sizing = Sizing::Height;
        frame.size[0] = most;
        body.look = look;
        frame = body.fit(&frame);
    }
    frame.center = at.unwrap_or([(l + r) / 2.0, (t + b) / 2.0]);
    let object = Arc::new(Object::new(frame, Body::Text(body)));
    c.set_tool(Tool::Select);
    c.selection = vec![object.id];
    let list = c.objects().iter().cloned().chain([object]).collect();
    c.commit_objects(list);
}
