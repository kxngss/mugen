//! Sounds: opening them, and playing one and going to a place in it on its own card.

use super::Work;
use crate::app_settings::{self, Set};
use crate::audio::player::{self, seek, toggle};
use crate::audio::{MOST_BYTES, Refused, TYPES, decode};
use crate::canvas::Canvas;
use crate::file::{Coming, apart};
use crate::object::audio::{AudioBody, Look, Part, Sound};
use crate::object::{Body, Object};
use crate::file::progress::{self, Doing};
use rune::{Cursor, Drag, FileDialogOptions, Phase, Tx};
use std::path::PathBuf;
use std::sync::Arc;

/// A press on a part of a card that has not ended.
pub struct Pressing {
    id: u64,
    part: Part,
}

/// Asks for files and puts them at `at`.
pub fn open(c: &mut Canvas, at: Option<[f64; 2]>, tx: &mut Tx) {
    if c.barred() {
        return;
    }
    let options = FileDialogOptions {
        title: tr!("tools.audio.add_audio").into(),
        ..Default::default()
    }
    .filter(tr!("settings.audio"), &TYPES);
    tx.open_files(options, move |c: &mut Canvas, answer, _| match answer {
        Ok(Some(paths)) => super::image::take_files(c, &paths, at),
        Ok(None) => {}
        Err(_) => c.say(tr!("sound.the_file_window_could_not_open")),
    });
}

/// Reads and decodes a file away from the window.
pub fn listen(path: PathBuf, name: String) -> Coming<Result<Arc<Sound>, Refused>> {
    apart(move || {
        let mut file = std::fs::File::open(path).map_err(|_| Refused::Gone)?;
        let size = file.metadata().map_or(0, |about| about.len());
        if size > MOST_BYTES as u64 {
            return Err(Refused::Large);
        }
        let mut bytes = Vec::new();
        progress::read(&mut file, size, &mut bytes).map_err(|_| Refused::Gone)?;
        progress::tell(Doing::Sounds, 0, 1);
        let pcm = decode(&bytes)?;
        Ok(Arc::new(Sound::new(name, bytes.into(), &pcm)))
    })
}

/// A new sound, played as the settings of the app say.
pub fn body(c: &Canvas, sound: Arc<Sound>) -> Body {
    let look = Look {
        speed: app_settings::get(Set::AudioSpeed),
        volume: app_settings::get(Set::AudioVolume),
        reverse: false,
        looped: false,
        ..c.kit.now.audio.clone()
    };
    Body::Audio(AudioBody { sound, look })
}

/// The part of a card that is at a point of the board, unless something lies over it.
fn part(c: &Canvas, at: [f64; 2]) -> Option<(Arc<Object>, Part)> {
    let object = super::select::top(c, at)?;
    let part = object.sound()?.part(&object.frame, at, false)?;
    Some((object, part))
}

/// Takes a press on the button or the waveform of a card. Everywhere else it is moved as anything.
pub fn press(c: &mut Canvas, d: &Drag) -> bool {
    let at = c.world([d.x, d.y]);
    if d.phase == Phase::Down {
        // The handles of what is selected lie over everything.
        if super::select::handles::gripping(c, at) {
            return false;
        }
        let Some((object, part)) = part(c, at) else {
            return false;
        };
        c.finish_editing();
        if let (Part::Wave(share), Some(body)) = (part, object.sound()) {
            seek(object.id, body, share);
        }
        c.work = Work::Audio(Pressing {
            id: object.id,
            part,
        });
        return true;
    }
    let Work::Audio(Pressing { id, part }) = c.work else {
        return false;
    };
    let object = c.objects().iter().find(|o| o.id == id).cloned();
    if let Some(object) = object
        && let Some(body) = object.sound()
    {
        match part {
            Part::Wave(_) => {
                if let Some(Part::Wave(share)) = body.part(&object.frame, at, true) {
                    seek(id, body, share);
                }
            }
            Part::Button => {
                let still = body.part(&object.frame, at, false) == Some(Part::Button);
                if d.phase == Phase::Up && !d.cancelled() && still {
                    toggle(c, id, body);
                }
            }
        }
    }
    if d.phase == Phase::Up {
        c.work = Work::None;
    }
    true
}

/// The pointer over what a card can be pressed on.
pub fn cursor(c: &Canvas, at: [f64; 2]) -> Option<Cursor> {
    let held = matches!(c.work, Work::Audio(_));
    let free = c.work.is_none() && !super::select::handles::gripping(c, at) && part(c, at).is_some();
    (held || free).then_some(Cursor::Pointer)
}

/// A click with the tool asks for a sound for that spot.
pub fn drag(c: &mut Canvas, d: &Drag, tx: &mut Tx) {
    match d.phase {
        Phase::Down => c.finish_editing(),
        Phase::Up if !d.cancelled() => {
            let at = c.world([d.x, d.y]);
            open(c, Some(at), tx);
        }
        _ => {}
    }
}

pub fn poll(c: &mut Canvas, tx: &mut Tx) -> bool {
    player::poll(c, tx)
}
