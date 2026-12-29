//! A picture or a short clip of the user's behind the settings, Export, Import and Realtime
//! collaboration. It is read when the first of them opens, and let go when it is turned off.

use crate::app_settings::{Set, get, on, put as set};
use crate::audio::app_sounds::short;
use crate::canvas::{Canvas, WAKE};
use crate::file::{Coming, apart};
use crate::tools::image::{TYPES, decode, moves};
use rune::image::{Image, ImageLimits};
use rune::prefs::Prefs;
use rune::{
    El, FileDialogOptions, MediaInfo, Player, PlayerState, SurfaceFit, Tx, el, probe_media,
};
use std::cell::RefCell;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::TryRecvError;
use std::time::Duration;

/// What the user's file is kept under.
const KEY: &str = "app.theme.image.file";
const VIDEO: &str = "mp4";
/// Seconds a GIF or video may last. Files cut to 5 seconds are often a few frames over.
const LONGEST: f64 = 5.5;
/// Bytes of decoded frames that are kept. Past that a GIF is decoded as it plays, where one on the
/// board would stand still.
const FRAMES: u64 = 64 << 20;

const UNREADABLE: &str = "could not be opened";
const TOO_LONG: &str = "is longer than 5 seconds";

#[derive(Default)]
enum Stage {
    #[default]
    Idle,
    /// Its file is being read on a thread.
    Reading(Coming<io::Result<Vec<u8>>>),
    Decoding(Image),
    Shown(Image),
    /// A video whose length is being read on a thread.
    Measuring(Coming<Result<MediaInfo, String>>),
    Playing(Player),
    /// It cannot be shown, and why.
    Lost(&'static str),
}

#[derive(Default)]
struct Backdrop {
    file: Option<PathBuf>,
    stage: Stage,
}

thread_local! {
    static BACKDROP: RefCell<Backdrop> = RefCell::default();
}

pub fn load(prefs: &Prefs) {
    let file = prefs.get::<String>(KEY).map(PathBuf::from);
    BACKDROP.set(Backdrop {
        file,
        stage: Stage::Idle,
    });
}

/// Whether the user picked a file.
pub fn is_own() -> bool {
    BACKDROP.with_borrow(|b| b.file.is_some())
}

fn name(file: &Path) -> String {
    short(&file.file_name().unwrap_or_default().to_string_lossy())
}

fn is_video(file: &Path) -> bool {
    file.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(VIDEO))
}

/// Whether something that moves for this many seconds is too long. What stands still has none.
fn too_long(seconds: Option<f64>) -> bool {
    seconds.is_some_and(|seconds| seconds > LONGEST)
}

fn picture(c: &Canvas, bytes: Vec<u8>) -> Image {
    if moves(&bytes) {
        let limits = ImageLimits::new().with_stream_animations_over(FRAMES);
        c.images.load_with_limits(bytes, limits)
    } else {
        decode(&c.images, bytes.into())
    }
}

/// Plays without its sound, over and over.
fn clip(file: &Path) -> Player {
    let player = Player::video_only(file);
    player.set_looping(true);
    if let Some(wake) = WAKE.get() {
        player.set_waker(wake.clone());
    }
    player
}

/// The file's name, and what is wrong with it.
pub fn about() -> String {
    BACKDROP.with_borrow(|b| match (&b.file, &b.stage) {
        (None, _) => tr!("settings.backdrop.none_picked_yet").into(),
        (Some(file), Stage::Lost(why)) => format!("“{}” {why}", name(file)),
        (Some(file), _) => name(file),
    })
}

/// Asks for a file, and shows it. Without one, the background stays plain.
pub fn pick(tx: &mut Tx) {
    let mut types = TYPES.to_vec();
    types.push(VIDEO);
    let options = FileDialogOptions {
        title: tr!("settings.backdrop.background_image_or_a_gif_or_mp4").into(),
        ..Default::default()
    }
    .filter(tr!("settings.backdrop.pictures_and_videos"), &types);
    tx.open_file(options, |c: &mut Canvas, answer, _| {
        match answer {
            Ok(Some(path)) => put(c, Some(&path)),
            Ok(None) => {}
            Err(_) => c.say(tr!("sound.the_file_window_could_not_open")),
        }
        if !is_own() && on(Set::Backdrop) {
            set(c, Set::Backdrop, 0.0);
        }
    });
}

/// Keeps `file` as the picture and turns it on, or forgets the one there is.
pub fn put(c: &mut Canvas, file: Option<&Path>) {
    let prefs = c.presets.prefs_mut();
    if let Some(file) = file {
        let _ = prefs.set(KEY, &*file.to_string_lossy());
    } else if prefs.contains(KEY) {
        let _ = prefs.remove(KEY);
    }
    BACKDROP.set(Backdrop {
        file: file.map(Path::to_owned),
        stage: Stage::Idle,
    });
    set(c, Set::Backdrop, f64::from(u8::from(file.is_some())));
}

/// Brings the picture on its way. Whether something is new.
pub fn step(c: &mut Canvas, tx: &mut Tx) -> bool {
    // The board in the preview shows the picture of the window it is in.
    if c.guest.is_some() {
        return false;
    }
    let open = c.app_settings.is_some()
        || c.export.is_some()
        || c.import.is_some()
        || c.together.is_some();
    let (moved, lost) = BACKDROP.with_borrow_mut(|b| {
        let Some(file) = b.file.as_ref().filter(|_| on(Set::Backdrop)) else {
            b.stage = Stage::Idle;
            return (false, None);
        };
        let next = match &b.stage {
            Stage::Idle if open => {
                let file = file.clone();
                if is_video(&file) {
                    Stage::Measuring(apart(move || probe_media(file)))
                } else {
                    Stage::Reading(apart(move || std::fs::read(file)))
                }
            }
            Stage::Reading(coming) => match coming.done.try_recv() {
                Err(TryRecvError::Empty) => return (false, None),
                Ok(Ok(bytes)) => Stage::Decoding(picture(c, bytes)),
                Ok(Err(_)) | Err(TryRecvError::Disconnected) => {
                    Stage::Lost(crate::interface::i18n::label(UNREADABLE))
                }
            },
            Stage::Decoding(image) if image.error().is_some() => {
                Stage::Lost(crate::interface::i18n::label(UNREADABLE))
            }
            Stage::Decoding(image) if image.is_ready() && too_long(image.duration()) => {
                Stage::Lost(crate::interface::i18n::label(TOO_LONG))
            }
            Stage::Decoding(image) if image.is_ready() => Stage::Shown(image.clone()),
            Stage::Measuring(coming) => match coming.done.try_recv() {
                Err(TryRecvError::Empty) => return (false, None),
                Ok(Ok(info)) if too_long(info.duration) => {
                    Stage::Lost(crate::interface::i18n::label(TOO_LONG))
                }
                Ok(Ok(info)) if info.natural_size.is_some() => Stage::Playing(clip(file)),
                _ => Stage::Lost(crate::interface::i18n::label(UNREADABLE)),
            },
            Stage::Playing(player) if matches!(player.state(), PlayerState::Failed(_)) => {
                Stage::Lost(crate::interface::i18n::label(UNREADABLE))
            }
            Stage::Playing(player) => {
                // It rests while no window shows it.
                if open && !player.is_playing() {
                    player.play();
                } else if !open && player.is_playing() {
                    player.pause();
                }
                return (false, None);
            }
            _ => return (false, None),
        };
        let lost = match &next {
            Stage::Lost(why) => Some(format!("“{}” {why}", name(file))),
            _ => None,
        };
        b.stage = next;
        (true, lost)
    });
    if let Some(lost) = lost {
        c.say(lost);
    }
    if moved {
        // A picture that was decoded before is ready without another word.
        tx.wake_after(Duration::ZERO);
    }
    moved
}

/// The picture or clip across a window of this size, or nothing without one. `clear` is how far the
/// window has come. The board in the settings has a picture to show even if the user has none.
pub fn view(c: &Canvas, [width, height]: [f32; 2], clear: f32) -> Option<El> {
    if !on(Set::Backdrop) {
        return None;
    }
    let sheet = el().size(width, height);
    let shown = BACKDROP.with_borrow(|b| match &b.stage {
        Stage::Shown(image) => Some(sheet.pixels_fit(image.pixels(), SurfaceFit::Fill)),
        Stage::Playing(player) => Some(sheet.video(player, SurfaceFit::Fill)),
        _ if c.guest.is_some() => {
            let sample = crate::toolbar::panel::landscape();
            Some(sheet.pixels_fit(sample.image.pixels(), SurfaceFit::Fill))
        }
        _ => None,
    })?;
    let opacity = (get(Set::BackdropOpacity) / 100.0) as f32 * clear;
    Some(shown.opacity(opacity).a11y_hidden())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_off_until_one_is_picked_and_goes_when_it_is_forgotten() {
        let mut c = Canvas::default();
        assert!(!on(Set::Backdrop) && !is_own());
        put(&mut c, Some(Path::new("no/such/picture.png")));
        load(c.presets.prefs());
        assert!(on(Set::Backdrop) && is_own());
        assert_eq!(about(), "picture.png");
        assert!(view(&c, [100.0, 100.0], 1.0).is_none(), "it is not read yet");
        put(&mut c, None);
        load(c.presets.prefs());
        assert!(!on(Set::Backdrop) && !is_own());
    }

    #[test]
    fn clips_of_five_seconds_are_taken_and_longer_ones_are_not() {
        assert!(!too_long(None) && !too_long(Some(5.04)));
        assert!(too_long(Some(6.0)));
        assert!(is_video(Path::new("a/Waves.MP4")) && !is_video(Path::new("waves.gif")));
    }
}
