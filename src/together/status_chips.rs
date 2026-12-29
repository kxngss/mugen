//! What goes on for everybody, over the board: the timer, a vote, and whether the board is frozen,
//! private or led by the host. The user's own Pomodoro timer is beside it. Nothing of it is there
//! otherwise.

use super::host_controls::{act, set};
use super::room::HOST;
use super::rules::{Act, Lead};
use super::{Session, live};
use crate::app::pomodoro;
use crate::canvas::Canvas;
use crate::interface::icons::line_icon;
use crate::interface::layout;
use crate::interface::motion::{HOVER, LEAVE, Paced, SETTLE, SETTLED};
use crate::interface::panel_controls::{CLOSE, icon_button, pressable};
use crate::interface::surfaces::card;
use crate::interface::theme::Theme;
use rune::{El, LiveRegion, TextStyle, Transition, Tx, el, row, text};

const HIGH: f32 = 34.0;
const GAP: f32 = 6.0;
/// Around the words of a chip, and of a button in one.
const PAD: f32 = 12.0;
const BUTTON: f32 = 10.0;
/// What a button that only has an icon takes.
const SMALL: f32 = 26.0;

type Icon = &'static [&'static str];

// From Lucide: timer, vote, snowflake, eye-off, navigation, pause and play.
pub const TIMER: Icon = &["M10 2h4M12 14l3-3", "M12 6a8 8 0 1 0 0 16 8 8 0 1 0 0-16z"];
const VOTE: Icon = &[
    "m9 12 2 2 4-4",
    "M5 7c0-1.1.9-2 2-2h10a2 2 0 0 1 2 2v12H5z",
    "M22 19H2",
];
const FROZEN: Icon = &["M2 12h20M12 2v20", "m20 16-4-4 4-4M4 8l4 4-4 4M16 4l-4 4-4-4M8 20l4-4 4 4"];
const PRIVATE: Icon = &[
    "M10.6 6.1A9.5 9.5 0 0 1 12 6c5 0 8.5 3.8 9.7 6a13 13 0 0 1-2.4 3M6.5 7.7A13 13 0 0 0 2.3 12C3.5 14.2 7 18 12 18a9.6 9.6 0 0 0 4.5-1.1",
    "M4 4l16 16",
];
const LEADS: Icon = &["M3 11 22 2l-9 19-2-8z"];
pub const PAUSE: Icon = &["M8 5v14M16 5v14"];
pub const PLAY: Icon = &["M7 4l12 8-12 8z"];
pub const SKIP: Icon = &["M5 4l10 8-10 8zM19 5v14"];

/// Seconds as a clock shows them.
pub fn length(seconds: u64) -> String {
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes:02}:{seconds:02}")
    }
}

struct Chip {
    key: &'static str,
    icon: Icon,
    words: String,
    /// Each with its width.
    buttons: Vec<(f32, El)>,
}

impl Chip {
    fn new(key: &'static str, icon: Icon, words: impl Into<String>) -> Self {
        let (words, buttons) = (words.into(), Vec::new());
        Self { key, icon, words, buttons }
    }

    fn button(
        &mut self,
        key: &'static str,
        words: &'static str,
        t: &Theme,
        press: impl Fn(&mut Canvas, &mut Tx) + 'static,
    ) {
        let button = pressable(key, words, t, press)
            .h(SMALL)
            .px(BUTTON)
            .radius(SMALL / 2.0)
            .child(text(words).font(TextStyle::new(13.0, 560.0)).color(t.ink));
        self.buttons.push((crate::interface::i18n::width(words, 13.5) + 2.0 * BUTTON, button));
    }

    fn sign(
        &mut self,
        key: &'static str,
        name: &'static str,
        icon: Icon,
        t: &Theme,
        press: impl Fn(&mut Canvas, &mut Tx) + 'static,
    ) {
        let button = icon_button(key, name, icon, SMALL, t, press).radius(SMALL / 2.0);
        self.buttons.push((SMALL, button));
    }

    fn width(&self) -> f32 {
        // Digits are all as wide as a zero, so a clock that runs keeps its place.
        let zeros: String =
            self.words.chars().map(|c| if c.is_ascii_digit() { '0' } else { c }).collect();
        let buttons: f32 = self.buttons.iter().map(|(width, _)| width + 4.0).sum();
        let end = if self.buttons.is_empty() { PAD } else { 4.0 };
        PAD + 16.0 + 7.0 + crate::interface::i18n::width(&zeros, 13.0) + 4.0 + buttons + end
    }

    fn view(self, [x, y, width]: [f32; 3], t: &Theme) -> El {
        card(self.key, [width, HIGH], HIGH / 2.0, t)
            .absolute(x, y)
            .items_center()
            .pl(PAD)
            .pr(if self.buttons.is_empty() { PAD } else { 4.0 })
            .gap(4.0)
            .transition(
                Transition::offset(0.0, -8.0)
                    .combined(Transition::opacity())
                    .paced(SETTLE, SETTLED),
            )
            .child(line_icon(self.icon, 16.0, t.icon).mr(3.0))
            .child(
                text(self.words)
                    .font(TextStyle::new(13.0, 540.0).features("'tnum' 1"))
                    .color(t.ink)
                    .grow(1.0)
                    .shrink()
                    .truncate(),
            )
            .children(self.buttons.into_iter().map(|(_, button)| button))
    }
}

fn timer(session: &Session, t: &Theme) -> Option<Chip> {
    let timer = session.state.timer?;
    let left = session.ticked.unwrap_or_default();
    let words = if left == 0 {
        tr!("together.bar.time_is_up").to_owned()
    } else {
        length(left)
    };
    let mut chip = Chip::new("together-clock", TIMER, words);
    if session.may(Act::Stop) {
        if left > 0 && timer.running {
            chip.sign("together-pause", tr!("tools.math.player.pause"), PAUSE, t, |c, _| {
                act(c, Act::Pause);
            });
        } else if left > 0 {
            chip.sign("together-resume", tr!("together.bar.resume"), PLAY, t, |c, _| {
                act(c, Act::Resume);
            });
        }
        chip.button("together-longer", tr!("together.bar.one_more_minute"), t, |c, _| {
            act(c, Act::Add(60_000));
        });
        chip.sign("together-clock-stop", tr!("together.bar.stop_the_timer"), CLOSE, t, |c, _| {
            act(c, Act::Stop);
        });
    }
    Some(chip)
}

fn vote(session: &Session, t: &Theme) -> Option<Chip> {
    let vote = session.state.vote.as_ref()?;
    if !vote.open {
        let mut chip = Chip::new("together-ballot", VOTE, tr!("together.bar.vote_results"));
        if session.may(Act::Clear) {
            chip.button("together-clear", tr!("file.menu.clear"), t, |c, _| act(c, Act::Clear));
        }
        return Some(chip);
    }
    let words = tr!("together.bar.votes_left", left = vote.left(), each = vote.each);
    let mut chip = Chip::new("together-ballot", VOTE, words);
    let words = if session.votes {
        tr!("tools.math.sheet.done")
    } else {
        tr!("together.bar.vote")
    };
    chip.button("together-cast", words, t, |c, _| {
        c.finish_work();
        c.selection.clear();
        if let Some(session) = &mut c.session {
            session.votes = !session.votes;
        }
    });
    if session.may(Act::Close) {
        chip.button("together-close-vote", tr!("together.bar.end_vote"), t, |c, _| {
            act(c, Act::Close);
        });
    }
    Some(chip)
}

fn course(session: &Session, t: &Theme) -> Option<Chip> {
    let lead = session.state.rules.lead;
    if session.hosting {
        let mut chip = Chip::new("together-lead", LEADS, tr!("together.bar.guests_follow_you"));
        chip.button("together-lead-end", tr!("together.host.end"), t, |c, _| {
            set(c, |rules| rules.lead = Lead::Off);
        });
        return (lead == Lead::Forced).then_some(chip);
    }
    let host = session.people.iter().find(|person| person.id == HOST);
    let name = host.map_or("", |host| &host.name);
    let follows = session.course.follows;
    let choose = |follows| {
        move |c: &mut Canvas, _: &mut Tx| {
            if let Some(session) = &mut c.session {
                session.course.follows = follows;
            }
        }
    };
    let words = match lead {
        Lead::Off => return None,
        Lead::Offered if !follows => tr!("together.bar.name_offers_to_lead", name = name),
        _ => tr!("together.bar.following_name", name = name),
    };
    let mut chip = Chip::new("together-lead", LEADS, words);
    match lead {
        Lead::Offered if follows => {
            chip.button("together-lead-end", tr!("settings.rows.stop"), t, choose(false));
        }
        Lead::Offered => {
            chip.button("together-follow", tr!("together.bar.follow"), t, choose(true));
        }
        _ => {}
    }
    Some(chip)
}

fn own(c: &Canvas, t: &Theme) -> Option<Chip> {
    let words = c.pomodoro.as_ref()?.says();
    let mut chip = Chip::new("pomodoro", TIMER, words);
    if pomodoro::runs(c) {
        chip.sign("pomodoro-pause", tr!("pomodoro.pause"), PAUSE, t, pomodoro::pause);
    } else {
        chip.sign("pomodoro-start", tr!("pomodoro.start"), PLAY, t, pomodoro::start);
    }
    chip.sign("pomodoro-skip", tr!("pomodoro.skip"), SKIP, t, pomodoro::skip);
    chip.sign("pomodoro-stop", tr!("pomodoro.stop"), CLOSE, t, pomodoro::stop);
    Some(chip)
}

fn chips(session: &Session, t: &Theme) -> Vec<Chip> {
    let state = &session.state;
    let frozen = state.frozen.then(|| {
        let mut chip = Chip::new("together-frozen", FROZEN, tr!("together.bar.frozen"));
        if session.may(Act::Freeze(false)) {
            chip.button("together-thaw", tr!("together.bar.unfreeze"), t, |c, _| {
                act(c, Act::Freeze(false));
            });
        }
        chip
    });
    let private = state.rules.private.then(|| {
        let mut chip = Chip::new("together-secret", PRIVATE, tr!("together.host.private_mode"));
        if session.hosting {
            chip.button("together-reveal", tr!("together.bar.reveal_all"), t, |c, _| {
                set(c, |rules| rules.private = false);
            });
        }
        chip
    });
    [timer(session, t), vote(session, t), frozen, private, course(session, t)]
        .into_iter()
        .flatten()
        .collect()
}

/// The chips in lines at the top, clear of the bars where there is room.
pub fn view(c: &Canvas, viewport: (f32, f32)) -> Option<El> {
    let session = live(c);
    let t = c.theme();
    let shared = session.map_or_else(Vec::new, |session| chips(session, t));
    let room = (viewport.0 - 2.0 * PAD).clamp(0.0, 760.0);
    let mut lines: Vec<(f32, Vec<(f32, Chip)>)> = Vec::new();
    for chip in shared.into_iter().chain(own(c, t)) {
        let width = chip.width().min(room);
        match lines.last_mut() {
            Some((taken, line)) if *taken + GAP + width <= room => {
                *taken += GAP + width;
                line.push((width, chip));
            }
            _ => lines.push((width, vec![(width, chip)])),
        }
    }
    let wide = lines.iter().map(|(width, _)| *width).reduce(f32::max)?;
    let high = lines.len() as f32 * (HIGH + GAP) - GAP;
    let want = [(viewport.0 - wide) / 2.0, layout::UNDER, wide, high];
    let [x, y] = layout::clear(c, want, 8.0, viewport);
    let mut all = Vec::new();
    for (i, (taken, line)) in lines.into_iter().enumerate() {
        let mut at = (wide - taken) / 2.0;
        for (width, chip) in line {
            all.push(chip.view([at, i as f32 * (HIGH + GAP), width], t));
            at += width + GAP;
        }
    }
    Some(
        el().key("together-bar")
            .absolute(x.round(), y.round())
            .size(wide, high)
            .role("group")
            .label(if session.is_some() {
                tr!("together.host.at_the_board")
            } else {
                tr!("pomodoro.timer")
            })
            .live_region(LiveRegion::Off)
            .transition(Transition::opacity().paced(HOVER, LEAVE))
            .children(all),
    )
}

/// A short label that lies on the board.
pub(super) fn tag(words: String, icon: Option<Icon>, [ground, ink]: [rune::Color; 2]) -> El {
    row()
        .h(20.0)
        .px(7.0)
        .gap(4.0)
        .items_center()
        .radius(6.0)
        .fill(ground)
        .instant_changes()
        .children(icon.map(|icon| line_icon(icon, 11.0, ink)))
        .child(
            text(words)
                .font(TextStyle::new(11.5, 560.0).features("'tnum' 1"))
                .color(ink)
                .max_w(220.0)
                .truncate(),
        )
}
