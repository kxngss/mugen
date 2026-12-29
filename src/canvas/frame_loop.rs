//! Runs at the start of each frame and lets everything with pending work take a step.

use super::Canvas;
use super::camera::{back_step, glide_step, wheel_step};
use super::notices::notice_step;
use crate::app::{features, window_placement};
use crate::app_settings::{self, Set};
use crate::file::{self, import};
use crate::interface::motion;
use crate::interface::theme::Theme;
use crate::interface::{self, loading_indicator};
use crate::pages::{find, page_settings};
use crate::together;
use crate::tools::{self, clipboard, convert_speech, image, math, pencil, text};
use crate::{export, toolbar};
use rune::Tx;
use std::time::Duration;

/// Runs at the start of each frame: the camera jump, the deletion message and Back to content.
/// Each asks for a wake only when it has a deadline, so a waiting message costs no frames.
pub fn poll(canvas: &mut Canvas, clock: f64, tx: &mut Tx) -> bool {
    // The board in the settings learns of a change this way.
    let heeds = canvas.heeded != features::on_and_off::now();
    if heeds {
        canvas.heed(tx);
    }
    if canvas.work.is_none() && canvas.live.is_none() {
        canvas.free_layer();
    }
    wheel_step(canvas, tx);
    let glided = glide_step(canvas, clock, tx);
    let notice = notice_step(canvas, clock, tx);
    let back = back_step(canvas, clock, tx);
    let morphed = morph_step(canvas, clock, tx) | tide_step(canvas, clock, tx);
    window_placement::stand_step(canvas, clock, tx);
    let unfolded = interface::dialog_frame::step(canvas, clock, tx)
        | app_settings::window::step(canvas, clock, tx);
    let backed = interface::dialog_backdrop::step(canvas, tx);
    let calmed = crate::interface::auto_hide::step(canvas, clock, tx);
    let synced = page_settings::sync(canvas) | theme_step(canvas, clock, tx);
    let worked = together::poll(canvas, clock, tx)
        | crate::app::pomodoro::step(canvas, tx)
        | pencil::poll(canvas, clock, tx)
        | math::poll(canvas, clock, tx)
        | text::follow(canvas, tx)
        | tools::laser::step(canvas, clock, tx)
        | tools::link::poll(canvas, tx)
        | tools::code::poll(canvas, tx)
        | image::poll(canvas)
        | tools::audio::poll(canvas, tx)
        | convert_speech::poll(canvas, tx)
        | image::picture_menu::poll(canvas)
        | toolbar::panel::poll(canvas, tx)
        | file::poll(canvas, clock, tx)
        | export::poll(canvas, tx)
        | import::poll(canvas, tx)
        | loading_indicator::poll(canvas, clock, tx)
        | find::step(canvas, tx)
        | crate::tools::components::step(canvas)
        | crate::pages::present::step(canvas, tx)
        | crate::commands::command_palette::step(canvas, tx)
        | crate::pages::layers::panel::menu::step(canvas, clock, tx);
    clipboard::step(canvas, tx);
    let heard = crate::audio::app_sounds::step();
    heeds | glided | morphed | notice | back | unfolded | backed | calmed | synced | worked | heard
}

/// Brings the colours of the controls over to those for the page, without a jump when another page
/// or paper comes.
fn theme_step(canvas: &mut Canvas, clock: f64, tx: &mut Tx) -> bool {
    let paper = canvas.paper();
    let to = Theme::on(paper.fill(&canvas.theme), paper.infinite);
    let since = canvas.tinted.replace(clock);
    if canvas.theme == to {
        return false;
    }
    let share = match since {
        Some(since) if canvas.plays(Set::ThemeFade) => {
            1.0 - (-(clock - since).min(0.05) * motion::rate() / 0.09).exp()
        }
        // The first page, and without motion.
        _ => 1.0,
    };
    let next = canvas.theme.mix(&to, share as f32);
    canvas.theme = if share >= 1.0 || next.distance(&to) < 5e-4 {
        to
    } else {
        tx.wake_after(Duration::ZERO);
        next
    };
    true
}

fn morph_step(canvas: &mut Canvas, clock: f64, tx: &mut Tx) -> bool {
    let Some(morph) = &mut canvas.morph else {
        return false;
    };
    if morph.step(clock) {
        tx.wake_after(Duration::ZERO);
    } else {
        canvas.morph = None;
    }
    true
}

fn tide_step(canvas: &mut Canvas, clock: f64, tx: &mut Tx) -> bool {
    let Some(tide) = &mut canvas.tide else {
        return false;
    };
    if tide.step(clock) {
        tx.wake_after(Duration::ZERO);
    } else {
        canvas.tide = None;
    }
    true
}
