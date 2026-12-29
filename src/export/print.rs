//! Printing a page. It is drawn once more out of sight, at the size and sharpness of paper, and that
//! picture goes to the system's print dialog, or to whoever else asks for it.

use crate::canvas::{Canvas, Page};
use crate::object;
use crate::object::frame::View;
use crate::pages::overview;
use rune::print::{PageOrientation, PrintJob, PrintMargins, PrintOutcome, PrintResult};
use rune::{El, Pixels, SubtreeCaptureOptions, Tx, el};

const KEY: &str = "print-page";
/// Points to the inch, as the page is laid out for it.
const INCH: f64 = 96.0;
/// Dots to the inch in the picture, at least.
const DOTS: f64 = 300.0;
/// The longest side in points. Everything on a larger page is drawn smaller.
const LONGEST: f64 = 4096.0;
/// The most dots in one picture, which are four bytes each.
const MOST: f64 = 32.0 * 1024.0 * 1024.0;
/// Room around what is on an endless page.
const MARGIN: f64 = 32.0;

/// Takes a picture of the current page, as sharp as paper unless that is more than `most` dots.
pub fn picture(
    c: &mut Canvas,
    tx: &mut Tx,
    most: f64,
    then: impl FnOnce(&mut Canvas, Result<Pixels, String>, &mut Tx) + 'static,
) {
    // What is being typed or drawn is on it too.
    c.finish_work();
    c.settle_paper();
    let [w, h] = framed(c).size;
    let sharp = (f64::from(c.paper().dpi).max(DOTS) / INCH).min((most / (w * h)).sqrt());
    c.printing = true;
    let options = SubtreeCaptureOptions::new().scale(sharp as f32);
    tx.capture_subtree_with(KEY, options, move |c: &mut Canvas, picture, tx| {
        c.printing = false;
        c.printing_part = None;
        then(c, picture, tx);
    });
}

/// Prints the current page.
pub fn page(c: &mut Canvas, tx: &mut Tx) {
    if crate::together::withholds(c) {
        return;
    }
    picture(c, tx, MOST, |c, picture, _| {
        if crate::together::withholds(c) {
            return;
        }
        let failed = match picture {
            Ok(picture) => {
                let (w, h) = picture.size();
                let turned = if w > h {
                    PageOrientation::Landscape
                } else {
                    PageOrientation::Portrait
                };
                let job = PrintJob::pixels(picture)
                    .job_name(c.page().name.clone())
                    .orientation(turned)
                    .margins(PrintMargins::none());
                match send(&job) {
                    Ok(PrintOutcome::Submitted | PrintOutcome::Cancelled) => return,
                    Ok(PrintOutcome::Unsupported) => tr!("print.this_system_cannot_print").into(),
                    Err(error) => error.to_string(),
                }
            }
            Err(error) => error,
        };
        c.say(tr!(
            "print.the_page_was_not_printed_failed",
            failed = failed
        ));
    });
}

/// Rune keeps its own tests from the printer, but not those of an app.
fn send(job: &PrintJob) -> PrintResult {
    if cfg!(test) {
        return Ok(PrintOutcome::Unsupported);
    }
    job.print()
}

/// The part of the board to print: the sheet, or on an endless page all that is on it, or what the
/// window shows of an empty one.
fn place(page: &Page, window: [f64; 4]) -> View {
    let paper = &page.paper;
    let ([l, t, r, b], zoom) = match (paper.sheet(), object::extent(&page.shown())) {
        (Some(sheet), _) => (sheet, INCH / f64::from(paper.dpi.max(1))),
        (None, Some([l, t, r, b])) => ([l - MARGIN, t - MARGIN, r + MARGIN, b + MARGIN], 1.0),
        (None, None) => (window, 1.0),
    };
    let zoom = zoom.min(LONGEST / (r - l).max(b - t).max(1.0));
    View {
        origin: [-l * zoom, -t * zoom],
        zoom,
        size: [r - l, b - t].map(|v| (v * zoom).max(1.0)),
    }
}

/// What the picture shows: the page, or the part of it asked for.
fn framed(c: &Canvas) -> View {
    let Some([l, t, r, b]) = c.printing_part else {
        return place(c.page(), c.world_view());
    };
    let zoom = (LONGEST / (r - l).max(b - t).max(1.0)).min(1.0);
    View {
        origin: [-l * zoom, -t * zoom],
        zoom,
        size: [r - l, b - t].map(|v| (v * zoom).max(1.0)),
    }
}

/// The page while a picture is taken of it. Nobody sees, hears or reaches it.
pub fn view(c: &Canvas) -> Option<El> {
    c.printing.then(|| {
        let picture = overview::drawn(c.page(), &framed(c), false, c.theme());
        el().key("print-room")
            .absolute(0.0, 0.0)
            .size(1.0, 1.0)
            .clip_rounded(0.0)
            .inert()
            .a11y_hidden()
            .child(picture.key(KEY).absolute(1.0, 1.0))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas;
    use crate::pages::paper::Paper;
    use rune::{Env, Runtime};

    #[test]
    fn a_picture_of_the_page_is_taken_once_and_gone_again() {
        let mut app = Runtime::new(
            Canvas::default(),
            canvas::window_view::view,
            (800.0, 600.0),
            Env::new(true, 1.0),
        );
        app.poll = Some(canvas::frame_loop::poll);
        app.frame(0.0);
        app.update(page);
        assert!(app.state.printing);
        for _ in 0..5 {
            app.frame(0.02);
        }
        assert!(!app.state.printing && app.find(KEY).is_none());
        // It got as far as the printer, which tests have none of.
        let said = app.state.said().unwrap();
        assert!(said.ends_with("This system cannot print."), "{said}");
    }

    #[test]
    fn the_sheet_fills_the_picture_and_an_endless_page_ends_around_its_ink() {
        let mut c = Canvas::default();
        let sheet = Paper {
            infinite: false,
            size: [2480.0, 3508.0],
            dpi: 300,
            ..*c.paper()
        };
        c.set_paper(sheet);
        let view = place(c.page(), [0.0; 4]);
        assert!((view.size[0] - 793.6).abs() < 0.1, "{:?}", view.size);
        // Its middle lies where the page puts it.
        let shown = view.rect(c.paper().sheet().unwrap());
        for (a, b) in shown
            .into_iter()
            .zip([0.0, 0.0, view.size[0], view.size[1]])
        {
            assert!((a - b).abs() < 1e-6, "{shown:?}");
        }

        let mut c = Canvas::default();
        let window = [10.0, 20.0, 810.0, 620.0];
        assert_eq!(place(c.page(), window).size, [800.0, 600.0]);
        c.set_tool(canvas::Tool::Pencil);
        let mut stroke = crate::object::ink::Stroke::new([0.0, 0.0], None, 4.0, 0.0);
        stroke.extend([90_000.0, 100.0], None, 1.0);
        c.keep(stroke, 1);
        let view = place(c.page(), window);
        assert!((view.size[0] - LONGEST).abs() < 1.0, "{:?}", view.size);
        let [l, t, r, b] = view.rect(object::extent(&c.page().objects).unwrap());
        assert!(l > 0.0 && t > 0.0 && r < view.size[0] && b < view.size[1]);
    }
}
