//! Converting what is selected: recordings into text and text into recordings. One thing is
//! converted after the other, and each lands beside what it was made from.

use super::image::picture_menu::{self, SLIDERS};
use super::{Tool, select};
use crate::app::features;
use crate::app::features::owners::Owned;
use crate::app_settings::{self, Set, pick, window};
use crate::audio::speech::{self, Answer, Which, read_aloud, transcribe};
use crate::canvas::Canvas;
use crate::commands::key_bindings::{self, Command};
use crate::file::Coming;
use crate::file::progress::Now;
use crate::interface::icons;
use crate::interface::menu_parts::{menu_item, menu_surface};
use crate::interface::motion::HOVER;
use crate::interface::panel_controls::{hairline, off};
use crate::object::audio::{SIZE, Sound};
use crate::object::frame::{Frame, join};
use crate::object::text::{Sizing, TextBody};
use crate::object::{Body, Object};
use crate::tools::select::arrange::Action;
use rune::{Align, El, MediaStream, Player, Side, TextStyle, Tx, el, text};
use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::TryRecvError;

/// What the loader knows a conversion and a download by.
pub const CONVERT: &str = "convert speech";
pub const FETCH: &str = "fetch speech";
/// The most letters that are read aloud at once, about half an hour.
const LETTERS: usize = 12_000;
/// Units of the board between something and what was made of it.
const GAP: f64 = 24.0;
/// How wide a text is on the board before its lines break.
const WIDE: f64 = 480.0;

/// What is under way.
#[derive(Default)]
pub struct Desk {
    waiting: VecDeque<Turn>,
    now: Option<Running>,
    /// What is made and waits for its page, or for a layer it can go on.
    made: Vec<Made>,
    fetching: Option<Fetching>,
    /// Models that are fetched after that one.
    queue: Vec<Which>,
    /// The model that did not come, and why.
    pub failed: Option<(Which, String)>,
    /// The model something was asked for that is not here.
    pub missing: Option<Which>,
    /// Whether the settings are to open at it.
    leads: bool,
    sample: Option<(Player, bool)>,
    /// Where the menu opened, and what was clicked.
    menu: Option<([f32; 2], u64)>,
}

struct Fetching {
    which: Which,
    coming: Coming<Result<(), String>>,
    stop: Arc<AtomicBool>,
}

/// One thing to convert.
enum Turn {
    Write { id: u64, sound: Arc<Sound> },
    Read { ids: Vec<u64>, text: String },
    Sample,
}

enum Work {
    Words(Coming<Answer<String>>),
    Sound(Coming<Answer<Arc<Sound>>>),
}

struct Running {
    turn: Turn,
    work: Work,
    stop: Arc<AtomicBool>,
}

struct Made {
    /// What it was made from.
    ids: Vec<u64>,
    what: Thing,
    /// Whether it was said that it waits.
    told: bool,
}

enum Thing {
    Words(String),
    Sound(Arc<Sound>),
}

/// The text of the selected boxes, from the top to the bottom.
fn words(c: &Canvas) -> (Vec<u64>, String) {
    let mut all: Vec<(u64, [f64; 4], String)> = (c.selected().iter())
        .filter_map(|o| match &o.body {
            Body::Text(body) if !body.words.trim().is_empty() => {
                Some((o.id, o.bounds(), body.words.trim().to_owned()))
            }
            _ => None,
        })
        .collect();
    all.sort_by(|(_, a, _), (_, b, _)| a[1].total_cmp(&b[1]).then(a[0].total_cmp(&b[0])));
    let ids = all.iter().map(|(id, ..)| *id).collect();
    let words: Vec<String> = all.into_iter().map(|(_, _, words)| words).collect();
    (ids, words.join("\n"))
}

pub fn can_write(c: &Canvas) -> bool {
    c.selected().iter().any(|o| o.sound().is_some())
}

pub fn can_read(c: &Canvas) -> bool {
    let read = |o: &Arc<Object>| matches!(&o.body, Body::Text(b) if !b.words.trim().is_empty());
    c.selected().iter().any(read)
}

/// Has the selected recordings written down.
pub fn write(c: &mut Canvas) {
    let which = ears(c);
    if c.barred() || lacks(c, which) {
        return;
    }
    for object in c.selected() {
        if let Some(body) = object.sound()
            && !c.speech.busy_with(object.id)
        {
            let sound = body.sound.clone();
            c.speech.waiting.push_back(Turn::Write {
                id: object.id,
                sound,
            });
        }
    }
}

/// Has the selected text read aloud, all of it as one recording.
pub fn read(c: &mut Canvas) {
    if c.barred() || lacks(c, Which::Voice) {
        return;
    }
    let (ids, text) = words(c);
    let many = text.chars().count();
    if many > LETTERS {
        return c.say(tr!(
            "tools.speech.this_is_too_long_to_read_aloud",
            many = many,
            LETTERS = LETTERS
        ));
    }
    if ids.iter().any(|id| !c.speech.busy_with(*id)) {
        c.speech.waiting.push_back(Turn::Read { ids, text });
    }
}

/// The model that listens: the one that was picked, or the other if only that one is here.
fn ears(c: &mut Canvas) -> Which {
    let picked = Which::HEAR[pick(Set::HearModel)];
    let here = |which: &Which| which.model().here();
    if !here(&picked)
        && let Some(other) = Which::HEAR.iter().position(here)
    {
        app_settings::put(c, Set::HearModel, other as f64);
        return Which::HEAR[other];
    }
    picked
}

/// Whether a model is not here. Then the settings open where it can be had.
fn lacks(c: &mut Canvas, which: Which) -> bool {
    let lacks = !which.model().here();
    if lacks {
        c.speech.missing = Some(which);
        c.speech.leads = true;
    }
    lacks
}

impl Desk {
    fn busy_with(&self, id: u64) -> bool {
        let about = |turn: &Turn| match turn {
            Turn::Write { id: own, .. } => *own == id,
            Turn::Read { ids, .. } => ids.contains(&id),
            Turn::Sample => false,
        };
        self.waiting.iter().any(about) || self.now.as_ref().is_some_and(|now| about(&now.turn))
    }

    /// Whether a sample is being made, or heard.
    pub fn sampling(&self) -> bool {
        let sample = |turn: &Turn| matches!(turn, Turn::Sample);
        self.waiting.iter().any(sample)
            || self.now.as_ref().is_some_and(|now| sample(&now.turn))
            || self
                .sample
                .as_ref()
                .is_some_and(|(player, _)| player.is_playing())
    }

    pub fn fetches(&self, which: Which) -> bool {
        self.fetching.as_ref().is_some_and(|f| f.which == which)
    }

    pub fn queued(&self, which: Which) -> bool {
        self.queue.contains(&which)
    }
}

/// Plays a few words in the voice that is set, or stops that.
pub fn sample(c: &mut Canvas) {
    if c.speech.sampling() {
        c.speech.sample = None;
        c.speech
            .waiting
            .retain(|turn| !matches!(turn, Turn::Sample));
        if matches!(&c.speech.now, Some(now) if matches!(now.turn, Turn::Sample)) {
            stop(c);
        }
    } else if Which::Voice.model().here() {
        c.speech.waiting.push_back(Turn::Sample);
    } else {
        c.speech.missing = Some(Which::Voice);
        c.speech.leads = true;
    }
}

/// Stops what is being converted. What waits behind it goes on.
pub fn stop(c: &mut Canvas) {
    if let Some(now) = c.speech.now.take() {
        now.stop.store(true, Ordering::Relaxed);
    }
}

/// Another board takes the place of this one. Downloads go on.
pub fn forget(c: &mut Canvas) {
    stop(c);
    let old = std::mem::take(&mut c.speech);
    c.speech = Desk {
        fetching: old.fetching,
        queue: old.queue,
        failed: old.failed,
        ..Desk::default()
    };
}

/// Downloads a model, after those that are on their way.
pub fn fetch(c: &mut Canvas, which: Which) {
    let desk = &mut c.speech;
    if which.model().here() || desk.fetches(which) || desk.queued(which) {
        return;
    }
    desk.failed.take_if(|(failed, _)| *failed == which);
    desk.queue.push(which);
}

pub fn stop_fetching(c: &mut Canvas, which: Which) {
    c.speech.queue.retain(|one| *one != which);
    if let Some(fetching) = c.speech.fetching.take_if(|f| f.which == which) {
        fetching.stop.store(true, Ordering::Relaxed);
    }
}

/// Stops the download that runs.
pub fn stop_first(c: &mut Canvas) {
    if let Some(which) = c.speech.fetching.as_ref().map(|f| f.which) {
        stop_fetching(c, which);
    }
}

/// Deletes a model. One that is at work has it in memory, and finishes.
pub fn delete(c: &mut Canvas, which: Which) {
    if which.model().forget().is_err() {
        c.speech.failed = Some((which, tr!("tools.speech.it_is_in_use_try_again_in").into()));
    }
}

/// What takes a while, by the names the loader knows it by, and how far it is.
pub fn waits(c: &Canvas) -> Vec<(String, Now)> {
    let fetching = c.speech.fetching.as_ref();
    let fetching = fetching.map(|f| (FETCH.into(), f.coming.progress.now()));
    let now = c.speech.now.as_ref().map(|now| {
        let progress = match &now.work {
            Work::Words(coming) => coming.progress.now(),
            Work::Sound(coming) => coming.progress.now(),
        };
        (CONVERT.into(), progress)
    });
    fetching.into_iter().chain(now).collect()
}

/// What to call what takes long: what the loader knows it by, its name, and how to stop it.
pub fn awaited(c: &Canvas) -> Option<(String, String, String, fn(&mut Canvas))> {
    if let Some(now) = &c.speech.now
        && !matches!(now.turn, Turn::Sample)
        && c.loader.late(CONVERT)
    {
        let title = match &now.turn {
            Turn::Write { sound, .. } => {
                tr!("tools.speech.converting_name_to_text", name = sound.name)
            }
            _ => tr!("tools.speech.converting_to_audio").into(),
        };
        return Some((
            CONVERT.into(),
            title,
            tr!("tools.speech.cancel_converting").into(),
            stop,
        ));
    }
    let fetching = c.speech.fetching.as_ref()?;
    c.loader.late(FETCH).then(|| {
        let title = tr!(
            "tools.speech.downloading_name",
            name = fetching.which.name()
        );
        (
            FETCH.into(),
            title,
            tr!("toolbar.cancel_the_download").into(),
            stop_first as fn(&mut Canvas),
        )
    })
}

/// Runs each frame: takes in what is done, and starts what waits.
pub fn poll(c: &mut Canvas, tx: &mut Tx) -> bool {
    // The board in the settings only shows things.
    if c.guest.is_some() {
        return false;
    }
    if std::mem::take(&mut c.speech.leads)
        && let Some(which) = c.speech.missing
    {
        window::open_model(c, which, tx);
    }
    // What was asked for is said for as long as the settings are open.
    if c.app_settings.is_none() {
        c.speech.missing = None;
    }
    fetched(c) | next_fetch(c) | finished(c) | placed(c) | next(c) | heard(c)
}

fn fetched(c: &mut Canvas) -> bool {
    let Some(fetching) = &c.speech.fetching else {
        return false;
    };
    let done = match fetching.coming.done.try_recv() {
        Ok(done) => done,
        Err(TryRecvError::Empty) => return false,
        Err(TryRecvError::Disconnected) => Err(tr!("tools.math.the_download_broke_off").into()),
    };
    let which = fetching.which;
    c.speech.fetching = None;
    match done {
        Ok(()) => {
            c.speech.missing.take_if(|missing| *missing == which);
            ears(c);
            c.say(tr!("tools.speech.name_is_ready", name = which.name()));
        }
        Err(why) => {
            c.say(tr!(
                "tools.speech.name_was_not_downloaded_why",
                name = which.name(),
                why = why
            ));
            c.speech.failed = Some((which, tr!("tools.speech.not_downloaded_why", why = why)));
        }
    }
    true
}

fn next_fetch(c: &mut Canvas) -> bool {
    if c.speech.fetching.is_some() || c.speech.queue.is_empty() {
        return false;
    }
    let which = c.speech.queue.remove(0);
    let stop = Arc::<AtomicBool>::default();
    let coming = which.model().fetch(stop.clone());
    c.speech.fetching = Some(Fetching {
        which,
        coming,
        stop,
    });
    true
}

fn next(c: &mut Canvas) -> bool {
    if c.speech.now.is_some() {
        return false;
    }
    let Some(turn) = c.speech.waiting.pop_front() else {
        return false;
    };
    let stop = Arc::<AtomicBool>::default();
    let chosen = |set: Set| pick(set).checked_sub(1);
    let voice = read_aloud::How {
        voice: pick(Set::SayVoice),
        tongue: chosen(Set::SayTongue),
        speed: app_settings::get(Set::SaySpeed) as f32,
    };
    let work = match &turn {
        Turn::Write { sound, .. } => {
            let how = transcribe::How {
                tongue: chosen(Set::HearTongue),
                clean: app_settings::on(Set::HearClean),
            };
            let which = ears(c);
            Work::Words(speech::write(sound.clone(), which, how, stop.clone()))
        }
        Turn::Read { text, .. } => {
            let name = title(text);
            Work::Sound(speech::read(text.clone(), name, voice, stop.clone()))
        }
        Turn::Sample => {
            let line = read_aloud::LINES[voice.tongue.unwrap_or(read_aloud::ENGLISH)].to_owned();
            Work::Sound(speech::read(line, String::new(), voice, stop.clone()))
        }
    };
    c.speech.now = Some(Running { turn, work, stop });
    true
}

/// What a recording of a text is called: the words it begins with.
fn title(text: &str) -> String {
    let line = text.lines().next().unwrap_or_default().trim();
    let mut name = String::new();
    for word in line.split_whitespace() {
        if !name.is_empty() && name.chars().count() + word.chars().count() > 36 {
            return name + "…";
        }
        if !name.is_empty() {
            name.push(' ');
        }
        name.extend(word.chars().take(36));
    }
    name
}

fn finished(c: &mut Canvas) -> bool {
    fn answer<T>(coming: &Coming<Answer<T>>) -> Option<Answer<T>> {
        match coming.done.try_recv() {
            Ok(done) => Some(done),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                Some(Err(tr!("tools.speech.the_model_broke_off").into()))
            }
        }
    }
    let Some(now) = &c.speech.now else {
        return false;
    };
    let done = match &now.work {
        Work::Words(coming) => answer(coming).map(|done| done.map(|w| w.map(Thing::Words))),
        Work::Sound(coming) => answer(coming).map(|done| done.map(|s| s.map(Thing::Sound))),
    };
    let Some(done) = done else {
        return false;
    };
    let turn = c.speech.now.take().map(|now| now.turn);
    match (done, turn) {
        (Err(why), _) => c.say(tr!(
            "tools.speech.this_could_not_be_converted_why",
            why = why
        )),
        (Ok(Some(Thing::Words(words))), _) if words.is_empty() => {
            c.say(tr!("tools.speech.no_speech_was_found_in_this_recording"));
        }
        (Ok(Some(Thing::Sound(sound))), Some(Turn::Sample)) => {
            let stream = MediaStream::from_bytes(sound.bytes.clone(), "audio/wav", "wav");
            let player = Player::audio_stream(stream);
            if let Some(wake) = crate::canvas::WAKE.get() {
                player.set_waker(wake.clone());
            }
            player.play();
            c.speech.sample = Some((player, true));
        }
        (Ok(Some(what)), Some(turn)) => {
            let ids = match turn {
                Turn::Write { id, .. } => vec![id],
                Turn::Read { ids, .. } => ids,
                Turn::Sample => Vec::new(),
            };
            c.speech.made.push(Made {
                ids,
                what,
                told: false,
            });
        }
        _ => {}
    }
    true
}

/// Whether the sample that plays came to its end since the last frame.
fn heard(c: &mut Canvas) -> bool {
    let Some((player, played)) = &mut c.speech.sample else {
        return false;
    };
    let plays = player.is_playing();
    std::mem::replace(played, plays) != plays
}

/// Puts what is made on the board, once its page is open and nothing is in the hand.
fn placed(c: &mut Canvas) -> bool {
    if c.speech.made.is_empty() || !c.work.is_none() || c.preview.is_some() {
        return false;
    }
    let mut any = false;
    for mut made in std::mem::take(&mut c.speech.made) {
        let own = |o: &Arc<Object>| made.ids.contains(&o.id);
        let page = c.pages().iter().find(|page| page.objects.iter().any(own));
        let layer = c.stack().active();
        let why = if page.is_some_and(|page| page.id != c.active_page_id()) {
            Some(tr!("tools.speech.what_you_converted_is_ready_open_its"))
        } else if !c.sees(layer) || layer.locked || crate::together::only_looks(c) {
            Some(tr!("tools.speech.what_you_converted_is_ready_but_this"))
        } else {
            None
        };
        if let Some(why) = why {
            if !std::mem::replace(&mut made.told, true) {
                c.say(why);
                any = true;
            }
            c.speech.made.push(made);
            continue;
        }
        place(c, made);
        any = true;
    }
    any
}

/// Puts something right of what it was made from, or in the middle of the view if that is gone.
fn place(c: &mut Canvas, made: Made) {
    let from: Vec<[f64; 4]> = (c.objects().iter())
        .filter(|o| made.ids.contains(&o.id))
        .map(|o| o.bounds())
        .collect();
    let (size, body) = match made.what {
        Thing::Words(words) => {
            let mut look = c.kit.now.text.clone();
            look.sizing = Sizing::Auto;
            let mut body = TextBody::new(words, look);
            let mut frame = body.fit(&Frame::around([0.0, 0.0, 1.0, 1.0]));
            if frame.size[0] > WIDE {
                body.look.sizing = Sizing::Height;
                frame.size[0] = WIDE;
                frame = body.fit(&frame);
            }
            (frame.size, Body::Text(body))
        }
        Thing::Sound(sound) => (SIZE, super::audio::body(c, sound)),
    };
    let [l, t] = match from.into_iter().reduce(join) {
        Some([_, t, r, _]) => [r + GAP, t],
        None => {
            let [l, t, r, b] = c.world_view();
            [(l + r - size[0]) / 2.0, (t + b - size[1]) / 2.0]
        }
    };
    let frame = Frame::around([l, t, l + size[0], t + size[1]]);
    let object = Arc::new(Object::new(frame, body));
    // Ready to go on with, unless something else is at hand by now.
    if c.selection.iter().all(|id| made.ids.contains(id)) && c.tool() == Tool::Select {
        c.selection = vec![object.id];
    }
    let list = c.objects().iter().cloned().chain([object]).collect();
    c.commit_objects(list);
}

/// A right click on the board that did not move: on a recording or a text, it opens their menu.
pub fn click(c: &mut Canvas, at: [f32; 2], tx: &mut Tx) {
    let Some(object) = select::top(c, c.world(at)) else {
        return;
    };
    if !matches!(object.body, Body::Audio(_) | Body::Text(_)) {
        return;
    }
    c.finish_work();
    c.set_tool(Tool::Select);
    if !c.selection.contains(&object.id) {
        c.selection = vec![object.id];
    }
    let converts = if object.sound().is_some() { Action::Write } else { Action::Read };
    c.speech.menu = Some((at, object.id));
    let first = if converts.allowed() { "speech-convert" } else { "speech-duplicate" };
    tx.focus(first, tx.focus_visible());
}

/// Something covers the board, or another page comes.
pub fn put_down(c: &mut Canvas) {
    c.speech.menu = None;
}

pub fn menu(c: &Canvas) -> Option<El> {
    let t = c.theme();
    let ([x, y], clicked) = c.speech.menu?;
    let main = match (can_write(c), can_read(c)) {
        (true, _) => Action::Write,
        (_, true) => Action::Read,
        _ => return None,
    };
    let main = main.allowed().then_some(main);
    let act = |key: &'static str, action: Action| {
        let danger = action == Action::Delete;
        let colors = if danger {
            (t.danger, t.danger)
        } else {
            (t.ink, t.icon)
        };
        debug_assert!(features::places::placed(key), "{key} has no place in src/app/features/places.rs");
        let row = menu_item(key, action.name(c), colors, icons::action(action), t)
            .on_press(move |c: &mut Canvas| {
                c.speech.menu = None;
                action.run(c);
            })
            .child(
                text(action.keys().join("+"))
                    .font(TextStyle::new(12.0, 450.0))
                    .color(t.readout.alpha(0.5)),
            );
        off(row, !action.works(c)).opacity_motion(HOVER)
    };
    let line = || el().h(1.0).mx(8.0).my(4.0).fill(hairline(t));
    let sound = c.objects().iter().any(|o| o.id == clicked && o.sound().is_some());
    let properties = (sound && features::places::has("speech-properties")).then(|| {
        menu_item(
            "speech-properties",
            tr!("tools.speech.change_properties"),
            (t.ink, t.icon),
            SLIDERS,
            t,
        )
        .on_press(move |c: &mut Canvas, tx: &mut Tx| {
            c.speech.menu = None;
            // They are about the sound that was clicked, whatever else is selected.
            c.selection = vec![clicked];
            picture_menu::open(c, tx);
        })
        .child(
            text(key_bindings::caps(Command::Properties).join("+"))
                .font(TextStyle::new(12.0, 450.0))
                .color(t.readout.alpha(0.5)),
        )
    });
    Some(
        menu_surface("speech-menu", tr!("tools.speech.actions"), t)
            .w(236.0)
            .modal(true, |c: &mut Canvas| c.speech.menu = None)
            .children(main.into_iter().flat_map(|main| [act("speech-convert", main), line()]))
            .child(act("speech-duplicate", Action::Duplicate))
            .child(act("speech-front", Action::Front))
            .child(act("speech-back", Action::Back))
            .child(act("speech-lock", Action::Lock))
            .child(line())
            .children(properties.into_iter().flat_map(|item| [item, line()]))
            .child(act("speech-delete", Action::Delete))
            .anchored_rect_fit([x, y, 0.0, 0.0], Side::Bottom, Align::Start, 2.0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn boxed(words: &str, at: [f64; 2]) -> Arc<Object> {
        let frame = Frame::around([at[0], at[1], at[0] + 100.0, at[1] + 20.0]);
        let body = TextBody::new(words.into(), Default::default());
        Arc::new(Object::new(frame, Body::Text(body)))
    }

    #[test]
    fn text_is_read_from_the_top_and_what_is_made_lands_beside_it() {
        let mut c = Canvas::default();
        let all = vec![boxed("second", [0.0, 50.0]), boxed("first", [0.0, 0.0])];
        c.selection = all.iter().map(|o| o.id).collect();
        c.commit_objects(all);
        assert!(can_read(&c) && !can_write(&c));
        let (ids, text) = words(&c);
        assert_eq!(text, "first\nsecond");

        let long = "word ".repeat(200);
        let what = Thing::Words(long.trim().into());
        c.speech.made.push(Made {
            ids,
            what,
            told: false,
        });
        assert!(placed(&mut c));
        let new = c.objects().last().unwrap();
        let [l, t, r, _] = new.frame.bounds(0.0);
        // Beside all that is painted of it, which is a little more than its box.
        let [_, top, right, _] = c.objects()[1].bounds();
        assert!((l - right - GAP).abs() < 0.5 && (t - top).abs() < 0.5 && r - l <= WIDE + 0.5);
        assert_eq!(c.objects().len(), 3);
    }

    #[test]
    fn without_the_model_nothing_starts_and_the_settings_are_to_open() {
        let mut c = Canvas::default();
        let all = vec![boxed("words", [0.0, 0.0])];
        c.selection = vec![all[0].id];
        c.commit_objects(all);
        read(&mut c);
        assert!(c.speech.waiting.is_empty() && c.speech.leads);
        assert_eq!(c.speech.missing, Some(Which::Voice));
    }

    #[test]
    fn a_recording_is_called_what_it_begins_with() {
        assert_eq!(title("Hello there\nmore"), "Hello there");
        let name = title("one two three four five six seven eight nine ten");
        assert!(name.starts_with("one two") && name.ends_with('…'));
        assert_eq!(title(&"a".repeat(90)).chars().count(), 36);
    }
}
