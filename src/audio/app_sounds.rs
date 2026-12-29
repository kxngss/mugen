//! The sounds Mugen opens and closes with: its own, or files of the user's. The first is loaded before
//! the window is there, so it is heard from `window_effects::chrome::SOUND` on. The other may outlast the window.
//! The bell of the Pomodoro timer is made here.

use crate::app_settings::{self, Set};
use crate::canvas::{Canvas, WAKE};
use rune::prefs::Prefs;
use rune::{FileDialogOptions, MediaStream, Player, PlayerState, Tx};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// When a sound is heard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    Opens,
    Closes,
}

impl When {
    pub const ALL: [Self; 2] = [Self::Opens, Self::Closes];

    /// Mugen's own.
    fn usual(self) -> &'static [u8] {
        match self {
            Self::Opens => include_bytes!("../../assets/sounds/opening.mp3"),
            Self::Closes => include_bytes!("../../assets/sounds/closing.mp3"),
        }
    }

    /// What the user's file is kept under.
    fn key(self) -> &'static str {
        match self {
            Self::Opens => "app.start.sound.file",
            Self::Closes => "app.close.sound.file",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Opens => tr!("sound.opening_sound"),
            Self::Closes => tr!("sound.closing_sound"),
        }
    }
}

/// How long the closing sound may go on once the window is gone.
const LINGER: Duration = Duration::from_secs(3);
const TYPES: [&str; 5] = ["mp3", "wav", "m4a", "aac", "flac"];

#[derive(Default)]
struct Sound {
    /// The user's own, in the order of `When::ALL`.
    files: [Option<PathBuf>; 2],
    /// Whether those were not there when they were last needed.
    gone: [bool; 2],
    /// Waits for the opening.
    opening: Option<Player>,
    playing: Option<(When, Player)>,
    /// Kept for as long as it rings.
    bell: Option<Player>,
    /// Whether the closing sound had its turn.
    closed: bool,
    /// What the settings last showed of it.
    shown: Option<PlayerState>,
}

thread_local! {
    static SOUND: RefCell<Sound> = RefCell::default();
}

fn volume() -> f32 {
    (app_settings::get(Set::Volume) / 100.0) as f32
}

impl Sound {
    /// Without the user's file, the usual sound stands in.
    fn player(&mut self, when: When) -> Player {
        let file = &self.files[when as usize];
        let gone = file.as_ref().is_some_and(|file| !file.is_file());
        self.gone[when as usize] = gone;
        let player = match file {
            Some(file) if !gone => Player::audio(file.clone()),
            _ => {
                let bytes = Arc::from(when.usual());
                Player::audio_stream(MediaStream::from_bytes(bytes, "audio/mpeg", "mp3"))
            }
        };
        player.set_volume(volume());
        if let Some(wake) = WAKE.get() {
            player.set_waker(wake.clone());
        }
        player
    }

    fn play(&mut self, when: When) {
        let player = self.player(when);
        player.play();
        self.playing = Some((when, player));
    }
}

pub fn load(prefs: &Prefs) {
    let files = When::ALL.map(|when| prefs.get::<String>(when.key()).map(PathBuf::from));
    SOUND.with_borrow_mut(|s| s.files = files);
}

/// Opens the file ahead of time, so nothing is late when Mugen opens.
pub fn prepare() {
    if !app_settings::on(Set::Mute) {
        SOUND.with_borrow_mut(|s| s.opening = Some(s.player(When::Opens)));
    }
}

/// Mugen opens now. Only the first call is heard.
pub fn open() {
    SOUND.with_borrow_mut(|s| {
        if let Some(player) = s.opening.take() {
            player.play();
            s.playing = Some((When::Opens, player));
        }
    });
}

/// Mugen closes now. Only the first call is heard.
pub fn close() {
    SOUND.with_borrow_mut(|s| {
        if !std::mem::replace(&mut s.closed, true) && !app_settings::on(Set::Mute) {
            s.play(When::Closes);
        }
    });
}

/// The window is gone and the app is about to be: lets the closing sound end.
pub fn finish() {
    let until = Instant::now() + LINGER;
    let sounds = || {
        SOUND.with_borrow(|s| {
            s.playing.as_ref().is_some_and(|(when, player)| {
                *when == When::Closes
                    && matches!(player.state(), PlayerState::Loading | PlayerState::Playing)
            })
        })
    };
    while sounds() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Rings the bell once.
pub fn ring() {
    let bytes = Arc::from(bell());
    let player = Player::audio_stream(MediaStream::from_bytes(bytes, "audio/wav", "wav"));
    player.set_volume(volume());
    player.play();
    SOUND.with_borrow_mut(|s| s.bell = Some(player));
}

/// Two strokes of a bell, as a WAV file.
fn bell() -> Vec<u8> {
    const RATE: u32 = 44_100;
    /// When each stroke comes, in seconds, and how high it is.
    const STROKES: [(f32, f32); 2] = [(0.0, 880.0), (0.35, 1174.7)];
    let count = RATE * 9 / 5;
    let size = count * 2;
    let mut file = Vec::with_capacity(44 + size as usize);
    file.extend(b"RIFF");
    file.extend((36 + size).to_le_bytes());
    file.extend(b"WAVEfmt ");
    file.extend(16u32.to_le_bytes());
    // Plain samples, one channel.
    file.extend([1, 0, 1, 0]);
    file.extend(RATE.to_le_bytes());
    file.extend((RATE * 2).to_le_bytes());
    // Two bytes a sample, of 16 bits.
    file.extend([2, 0, 16, 0]);
    file.extend(b"data");
    file.extend(size.to_le_bytes());
    for i in 0..count {
        let now = i as f32 / RATE as f32;
        let rings = STROKES.map(|(from, pitch)| {
            let past = (now - from).max(0.0);
            // It swells for a moment, so that it does not click.
            (past * 200.0).min(1.0) * (-4.0 * past).exp() * (past * pitch * std::f32::consts::TAU).sin()
        });
        let loud = rings.iter().sum::<f32>() * 0.4;
        file.extend(((loud * f32::from(i16::MAX)) as i16).to_le_bytes());
    }
    file
}

/// Plays it from the start, or stops it.
pub fn toggle(when: When) {
    let stops = is_playing(when);
    SOUND.with_borrow_mut(|s| {
        s.playing = None;
        if !stops {
            s.play(when);
        }
    });
}

/// The volume or mute changed: what plays follows at once.
pub fn follow() {
    SOUND.with_borrow_mut(|s| {
        if app_settings::on(Set::Mute) {
            s.playing = None;
        } else if let Some((_, player)) = &s.playing {
            player.set_volume(volume());
        }
    });
}

/// Whether it started, ended or failed since the last frame.
pub fn step() -> bool {
    SOUND.with_borrow_mut(|s| {
        let now = s.playing.as_ref().map(|(_, player)| player.state());
        let changed = now != s.shown;
        s.shown = now;
        changed
    })
}

pub fn is_playing(when: When) -> bool {
    SOUND.with_borrow(|s| {
        let playing = s.playing.as_ref();
        playing.is_some_and(|(which, player)| *which == when && player.is_playing())
    })
}

/// Whether the user picked a file.
pub fn is_own(when: When) -> bool {
    SOUND.with_borrow(|s| s.files[when as usize].is_some())
}

/// A name that fits beside the buttons, without its middle if it is long.
pub fn short(name: &str) -> String {
    let letters: Vec<char> = name.chars().collect();
    if letters.len() <= 40 {
        return name.into();
    }
    let part = |letters: &[char]| letters.iter().collect::<String>();
    let (start, end) = (&letters[..26], &letters[letters.len() - 12..]);
    format!("{}…{}", part(start), part(end))
}

/// The file's name, and what is wrong with it.
pub fn about(when: When) -> String {
    SOUND.with_borrow(|s| {
        let Some(file) = &s.files[when as usize] else {
            return tr!("settings.liquid_chrome").into();
        };
        let name = short(&file.file_name().unwrap_or_default().to_string_lossy());
        let failed = |(which, player): &(When, Player)| {
            *which == when && matches!(player.state(), PlayerState::Failed(_))
        };
        if s.gone[when as usize] {
            tr!("sound.name_is_gone_the_usual_sound_plays", name = name)
        } else if s.playing.as_ref().is_some_and(failed) {
            tr!("sound.name_cannot_be_played", name = name)
        } else {
            name
        }
    })
}

/// Asks for a file, and plays it to show what it is like.
pub fn pick(when: When, tx: &mut Tx) {
    let options = FileDialogOptions {
        title: when.name().into(),
        ..Default::default()
    }
    .filter(tr!("settings.sounds"), &TYPES);
    tx.open_file(options, move |c: &mut Canvas, answer, _| match answer {
        Ok(Some(path)) => {
            put(c, when, Some(&path));
            if !app_settings::on(Set::Mute) {
                toggle(when);
            }
        }
        Ok(None) => {}
        Err(_) => c.say(tr!("sound.the_file_window_could_not_open")),
    });
}

/// Keeps `file` as the sound, or goes back to the usual one.
pub fn put(c: &mut Canvas, when: When, file: Option<&Path>) {
    let prefs = c.presets.prefs_mut();
    if let Some(file) = file {
        let _ = prefs.set(when.key(), &*file.to_string_lossy());
    } else if prefs.contains(when.key()) {
        let _ = prefs.remove(when.key());
    }
    SOUND.with_borrow_mut(|s| {
        s.files[when as usize] = file.map(Path::to_owned);
        s.gone[when as usize] = false;
        s.playing = None;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_users_files_are_kept_apart_and_a_missing_one_gives_way() {
        let mut c = Canvas::default();
        let [opens, closes] = When::ALL;
        for (when, other) in [(opens, closes), (closes, opens)] {
            put(&mut c, when, Some(Path::new("no/such/song.mp3")));
            load(c.presets.prefs());
            assert!(is_own(when) && !is_own(other));
            assert_eq!(about(when), "song.mp3");
            toggle(when);
            assert!(about(when).contains("gone") && is_playing(when) && !is_playing(other));
            toggle(when);
            assert!(!is_playing(when));
            put(&mut c, when, None);
            load(c.presets.prefs());
            assert!(!is_own(when));
        }
        assert_eq!(short(&"è".repeat(90)).chars().count(), 39);
    }

    #[test]
    fn each_is_heard_once_and_never_while_muted() {
        let mut c = Canvas::default();
        app_settings::put(&mut c, Set::Volume, 5.0);
        prepare();
        assert!(!is_playing(When::Opens));
        open();
        assert!(is_playing(When::Opens));
        close();
        assert!(is_playing(When::Closes) && !is_playing(When::Opens));
        toggle(When::Closes);
        assert!(!is_playing(When::Closes));
        // Nothing sounds, so nothing holds the app.
        let start = Instant::now();
        finish();
        assert!(start.elapsed() < LINGER / 2);
        close();
        assert!(!is_playing(When::Closes), "only once");
        toggle(When::Closes);
        app_settings::put(&mut c, Set::Mute, 1.0);
        assert!(!is_playing(When::Closes), "muting stops it");
        prepare();
        open();
        SOUND.with_borrow_mut(|s| s.closed = false);
        close();
        assert!(When::ALL.iter().all(|when| !is_playing(*when)));
    }
}
