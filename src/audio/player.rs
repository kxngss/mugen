//! What is heard of the sounds on the board, and where each of them is. This is of this window only:
//! neither the board's file nor the others at a shared board hear of it.

use super::stretch::Engine;
use super::{Pcm, Refused, decode};
use crate::app_settings::{self, Set};
use crate::canvas::Canvas;
use crate::file::{Coming, apart};
use crate::object::audio::{AudioBody, Look, Sound};
use crate::object::{Body, Object};
use rune::{AudioOutput, AudioOutputSpec, SampleFormat, Tx};
use std::cell::RefCell;
use std::sync::mpsc::TryRecvError;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

/// How often the place in a sound is drawn anew while it plays.
const FRAME: Duration = Duration::from_millis(33);

/// A sound of an object that was played or wound to a place.
struct Voice {
    id: u64,
    sound: Arc<Sound>,
    look: Look,
    /// Where it is while nothing is open.
    share: f64,
    stage: Stage,
}

enum Stage {
    Still,
    /// Its file is being decoded, to play right after.
    Opening(Coming<Result<Pcm, Refused>>),
    Open {
        engine: Arc<Mutex<Engine>>,
        output: AudioOutput,
        playing: bool,
    },
}

/// What an object shows of its playing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Now {
    pub share: f64,
    /// Plays, or is about to.
    pub playing: bool,
}

#[derive(Default)]
struct Deck {
    voices: Vec<Voice>,
    /// The samples decoded last, for as long as something holds on to them.
    kept: Vec<(Weak<Sound>, Arc<Pcm>)>,
}

/// Sounds whose samples stay in memory after they were played.
const KEPT: usize = 2;

thread_local! {
    static DECK: RefCell<Deck> = RefCell::default();
}

fn hold(engine: &Mutex<Engine>) -> MutexGuard<'_, Engine> {
    engine.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Where a sound starts.
fn start(look: &Look) -> f64 {
    if look.reverse { 1.0 } else { 0.0 }
}

impl Voice {
    fn share(&self) -> f64 {
        match &self.stage {
            Stage::Open { engine, .. } => hold(engine).share(),
            _ => self.share,
        }
    }

    fn plays(&self) -> bool {
        match &self.stage {
            Stage::Still => false,
            Stage::Opening(_) => true,
            Stage::Open { playing, .. } => *playing,
        }
    }

    fn seek(&mut self, share: f64) {
        self.share = share;
        if let Stage::Open { engine, .. } = &self.stage {
            hold(engine).seek(share);
        }
    }

    fn pause(&mut self) {
        match &mut self.stage {
            Stage::Still => {}
            Stage::Opening(_) => self.stage = Stage::Still,
            Stage::Open {
                output, playing, ..
            } => {
                output.pause();
                *playing = false;
            }
        }
    }

    fn follow(&mut self, look: &Look) {
        self.look = look.clone();
        if let Stage::Open { engine, output, .. } = &self.stage {
            tune(&mut hold(engine), look);
            output.set_volume((look.volume / 100.0) as f32);
        }
    }

    /// Plays samples from where it is.
    fn open(&mut self, pcm: Arc<Pcm>) -> bool {
        let rate = pcm.rate.clamp(8_000, 192_000);
        let mut engine = Engine::new(pcm, self.share);
        tune(&mut engine, &self.look);
        let engine = Arc::new(Mutex::new(engine));
        let heard = engine.clone();
        let spec = AudioOutputSpec::new(SampleFormat::F32, rate, 2)
            .volume((self.look.volume / 100.0) as f32)
            .app_name("Mugen")
            .stream_name(tr!("audio.player.audio_on_the_board"))
            .on_render(move |out, info| {
                let channels = usize::from(info.channels()).max(1);
                hold(&heard).render(out, info.sample_rate(), channels);
                out.len() / channels
            });
        let Ok(output) = AudioOutput::open(spec) else {
            self.stage = Stage::Still;
            return false;
        };
        output.play();
        self.stage = Stage::Open {
            engine,
            output,
            playing: true,
        };
        true
    }
}

fn tune(engine: &mut Engine, look: &Look) {
    engine.speed = look.speed.clamp(0.25, 4.0);
    engine.reverse = look.reverse;
    engine.looped = look.looped;
}

impl Deck {
    fn voice(&mut self, id: u64, body: &AudioBody) -> &mut Voice {
        let at = self.voices.iter().position(|v| v.id == id);
        let at = at.unwrap_or_else(|| {
            self.voices.push(Voice {
                id,
                sound: body.sound.clone(),
                look: body.look.clone(),
                share: start(&body.look),
                stage: Stage::Still,
            });
            self.voices.len() - 1
        });
        &mut self.voices[at]
    }

    fn samples(&self, sound: &Arc<Sound>) -> Option<Arc<Pcm>> {
        let own = |(of, _): &&(Weak<Sound>, _)| std::ptr::eq(of.as_ptr(), Arc::as_ptr(sound));
        self.kept.iter().find(own).map(|(_, pcm)| pcm.clone())
    }
}

/// What to show of an object's sound.
pub fn now(id: u64, look: &Look) -> Now {
    DECK.with_borrow(|deck| {
        let voice = deck.voices.iter().find(|v| v.id == id);
        voice.map_or(
            Now {
                share: start(look),
                playing: false,
            },
            |voice| Now {
                share: voice.share(),
                playing: voice.plays(),
            },
        )
    })
}

/// Differs whenever an object's sound shows differently.
pub fn stamp(id: u64) -> u64 {
    DECK.with_borrow(|deck| {
        let voice = deck.voices.iter().find(|v| v.id == id);
        voice.map_or(0, |voice| {
            let place = (voice.share() * 1e9) as u64;
            place * 2 + u64::from(voice.plays()) + 1
        })
    })
}

/// Plays an object's sound, or pauses it.
pub fn toggle(c: &mut Canvas, id: u64, body: &AudioBody) {
    let opened = DECK.with_borrow_mut(|deck| {
        if deck.voice(id, body).plays() {
            deck.voice(id, body).pause();
            return true;
        }
        if app_settings::on(Set::OneSound) {
            deck.voices.iter_mut().for_each(Voice::pause);
        }
        let pcm = deck.samples(&body.sound);
        let voice = deck.voice(id, body);
        voice.follow(&body.look);
        // From its end it goes again from its start.
        let share = voice.share();
        let ended = if body.look.reverse {
            share <= 0.0
        } else {
            share >= 1.0
        };
        if ended {
            voice.seek(start(&body.look));
        }
        if let Stage::Open {
            output, playing, ..
        } = &mut voice.stage
        {
            output.play();
            *playing = true;
            return true;
        }
        if let Some(pcm) = pcm {
            return voice.open(pcm);
        }
        let bytes = body.sound.bytes.clone();
        voice.stage = Stage::Opening(apart(move || decode(&bytes)));
        true
    });
    if !opened {
        c.say(crate::interface::i18n::label(SILENT));
    }
}

const SILENT: &str = "No sound can be played: Windows has no speaker ready";

/// Goes to a place in an object's sound, whether it plays or not.
pub fn seek(id: u64, body: &AudioBody, share: f64) {
    DECK.with_borrow_mut(|deck| deck.voice(id, body).seek(share.clamp(0.0, 1.0)));
}

/// Silence, as another board comes.
pub fn forget() {
    DECK.take();
}

/// Follows the board: settings that changed, objects that are gone, sounds that are decoded or over.
pub fn poll(c: &mut Canvas, tx: &mut Tx) -> bool {
    let mut said = None;
    let changed = DECK.with_borrow_mut(|deck| {
        let mut changed = false;
        let mut decoded = Vec::new();
        deck.voices.retain_mut(|voice| {
            let own = |o: &&Arc<Object>| o.id == voice.id;
            let here = c.objects().iter().find(own);
            let elsewhere = || c.pages().iter().flat_map(|page| &page.objects).find(own);
            let away = here.is_none();
            let body = here.or_else(elsewhere).and_then(|o| o.sound());
            let Some(body) = body.filter(|b| Arc::ptr_eq(&b.sound, &voice.sound)) else {
                changed = true;
                return false;
            };
            // Another page has no button to stop it with.
            if away && voice.plays() {
                voice.pause();
                changed = true;
            }
            if body.look != voice.look {
                let turned = body.look.reverse != voice.look.reverse;
                // One that waits at its start waits at the other end when it is turned around.
                if turned && !voice.plays() && voice.share() == start(&voice.look) {
                    voice.seek(start(&body.look));
                }
                voice.follow(&body.look);
                changed = true;
            }
            let answer = match &voice.stage {
                Stage::Opening(coming) => match coming.done.try_recv() {
                    Err(TryRecvError::Empty) => None,
                    Err(TryRecvError::Disconnected) => Some(Err(Refused::Damaged)),
                    Ok(answer) => Some(answer),
                },
                _ => None,
            };
            match answer {
                None => {}
                Some(Ok(pcm)) => {
                    let pcm = Arc::new(pcm);
                    decoded.push((Arc::downgrade(&voice.sound), pcm.clone()));
                    if !voice.open(pcm) {
                        said = Some(crate::interface::i18n::label(SILENT).to_owned());
                    }
                    changed = true;
                }
                Some(Err(why)) => {
                    voice.stage = Stage::Still;
                    said = Some(why.about(&voice.sound.name));
                    changed = true;
                }
            }
            if let Stage::Open {
                engine,
                output,
                playing: playing @ true,
            } = &mut voice.stage
            {
                changed = true;
                let over = hold(engine).over();
                if over {
                    output.pause();
                    *playing = false;
                    // Back where it began, ready to go again.
                    hold(engine).seek(start(&voice.look));
                } else {
                    tx.wake_after(FRAME);
                }
            }
            true
        });
        deck.kept.extend(decoded);
        deck.kept.retain(|(sound, _)| sound.strong_count() > 0);
        let spare = deck.kept.len().saturating_sub(KEPT);
        deck.kept.drain(..spare);
        // What paused long ago lets go of its samples, and opens them again when it plays.
        for voice in &mut deck.voices {
            let kept = |sound: &Arc<Sound>| {
                let mut all = deck.kept.iter();
                all.any(|(of, _)| std::ptr::eq(of.as_ptr(), Arc::as_ptr(sound)))
            };
            if matches!(voice.stage, Stage::Open { playing: false, .. }) && !kept(&voice.sound) {
                voice.share = voice.share();
                voice.stage = Stage::Still;
            }
        }
        changed
    });
    if let Some(said) = said {
        c.say(said);
    }
    changed
}

impl Object {
    /// Its sound, if it is one.
    pub fn sound(&self) -> Option<&AudioBody> {
        match &self.body {
            Body::Audio(body) => Some(body),
            _ => None,
        }
    }
}
