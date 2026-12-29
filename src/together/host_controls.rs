//! What the window has under the people: what one sees oneself, what there is to do together, and
//! what whoever shares the board decides for everybody.

use super::net::Ask;
use super::rules::{Act, Lead, MOST_VOTES, Rules, Takes, Who};
use super::status_chips::length;
use super::window::{Dialog, note, tell};
use super::{Pointers, Session, follow_host, withheld};
use crate::app::features;
use crate::canvas::Canvas;
use crate::interface::dialog_controls::{icon_button, idle, switch};
use crate::interface::dialog_parts::{Group, Icon, segmented, soft};
use crate::interface::icons::{COG, EYE};
use crate::interface::panel_controls::label;
use crate::interface::theme::area::Area;
use rune::{Align, El, TextStyle, col, row, text};

/// The room at the sides of a tray.
const SIDE: f32 = 14.0;
/// The least room for the words beside a control.
const WORDS: f32 = 190.0;

const MINUS: Icon = &["M5 12h14"];
const PLUS: Icon = &["M5 12h14M12 5v14"];
/// Two people, from Lucide.
const PEOPLE: Icon = &[
    "M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2M9 3a4 4 0 1 0 0 8 4 4 0 1 0 0-8z",
    "M22 21v-2a4 4 0 0 0-3-3.9M16 3.1a4 4 0 0 1 0 7.8",
];

pub(super) fn act(c: &Canvas, act: Act) {
    if let Some(session) = &c.session {
        session.ask(Ask::Act(act));
    }
}

/// Has other rules hold. Only whoever shares the board can.
pub(super) fn set(c: &Canvas, change: impl FnOnce(&mut Rules)) {
    if let Some(session) = c.session.as_ref().filter(|session| session.hosting) {
        let mut rules = session.state.rules.clone();
        change(&mut rules);
        session.ask(Ask::Rules(rules));
    }
}

/// What belongs together, under a name that folds it. `opens` is how it starts out.
fn tray(c: &Canvas, id: &str, name: &'static str, icon: Icon, opens: bool, lines: Vec<El>) -> Group {
    let id = format!("Together-{id}");
    let open = c.app_shell.turned(&id) != opens;
    Group { id, name, icon, note: String::new(), open, lines }
}

/// Something to set: what it is called and does, and its control, beside that or under it.
fn line(name: &str, about: &str, control: El, takes: f32, wide: f32, a: &Area) -> El {
    let inner = (wide - 2.0 * SIDE).max(0.0);
    let beside = inner - takes - 16.0 >= WORDS;
    let room = if beside { inner - takes - 16.0 } else { inner };
    let name = text(name.to_owned())
        .font(TextStyle::new(14.0, 500.0))
        .color(a.ink)
        .w(room)
        .wrap();
    let about = (!about.is_empty()).then(|| label(about, 12.5, a.quiet).w(room).wrap());
    let told = col().w(room).gap(3.0).child(name).children(about);
    if beside {
        row().w(inner).justify_between().items_center().child(told).child(control)
    } else {
        col().w(inner).gap(9.0).child(told).child(control)
    }
}

/// One of a few, as wide as there is room for.
fn pick<const N: usize>(
    name: &'static str,
    about: &str,
    options: [(&'static str, &'static str); N],
    on: usize,
    [each, wide]: [f32; 2],
    a: &Area,
    choose: impl Fn(&mut Canvas, usize) + Clone + 'static,
) -> El {
    let takes = (each * N as f32).min(wide - 2.0 * SIDE).max(0.0);
    let control = segmented(name, options, on, takes, a, choose);
    line(name, about, control, takes, wide, a)
}

fn flip(
    key: &'static str,
    name: &'static str,
    about: &str,
    on: bool,
    wide: f32,
    a: &Area,
    flip: fn(&mut Canvas),
) -> El {
    let control = switch(key, name, on, 0.0, a, move |c, _| flip(c));
    line(name, about, control, 42.0, wide, a)
}

/// A number with a button on either side.
fn stepper(
    keys: [&'static str; 2],
    shown: String,
    a: &Area,
    step: fn(&mut Dialog, bool),
) -> El {
    let button = |up: bool| {
        let (name, drawn) = if up {
            (tr!("together.host.more"), PLUS)
        } else {
            (tr!("together.host.less"), MINUS)
        };
        let press = move |c: &mut Canvas, _: &mut _| tell(c, |dialog| step(dialog, up));
        icon_button(keys[usize::from(up)], name, drawn, [30.0, 14.0], a, press)
    };
    let shown = label(shown, 13.5, a.ink).w(64.0).align(Align::Center);
    row().items_center().child(button(false)).child(shown).child(button(true))
}

/// Everything beside the people, or under them in a narrow window.
pub(super) fn sections(c: &Canvas, dialog: &Dialog, session: &Session, wide: f32, a: &Area) -> Vec<El> {
    let own = own(session, wide, a);
    let mut all = vec![tray(c, "own", tr!("together.host.on_your_screen"), EYE, true, own)];
    let together = together(dialog, session, wide, a);
    if !together.is_empty() {
        all.push(tray(c, "board", tr!("together.host.at_the_board"), PEOPLE, true, together));
    }
    if session.hosting {
        // There are many, and nobody needs them to share a board.
        let controls = controls(session, wide, a);
        all.push(tray(c, "host", tr!("together.host.host_controls"), COG, false, controls));
    }
    let groups = all.into_iter().enumerate().map(|(i, group)| group.view(i, wide, a));
    let withheld = withheld(c).then(|| note(tr!("together.the_host_does_not_allow_copies"), a).w(wide));
    groups.chain(withheld).collect()
}

/// What only changes this screen.
fn own(session: &Session, wide: f32, a: &Area) -> Vec<El> {
    let rules = &session.state.rules;
    let hidden = rules.no_cursors || rules.private;
    let about = if rules.private {
        tr!("together.host.hidden_in_private_mode")
    } else if rules.no_cursors {
        tr!("together.host.the_host_has_hidden_them")
    } else {
        ""
    };
    const ALL: [Pointers; 3] = [Pointers::All, Pointers::Nameless, Pointers::None];
    let on = ALL.iter().position(|one| *one == session.pointers).unwrap_or(0);
    let pointers = pick(
        tr!("together.host.pointers"),
        about,
        [
            ("together-pointers-all", tr!("together.host.show_all")),
            ("together-pointers-nameless", tr!("together.host.hide_names")),
            ("together-pointers-none", tr!("together.host.hide_all")),
        ],
        on,
        [100.0, wide],
        a,
        |c, i| {
            if let Some(session) = &mut c.session {
                session.pointers = ALL[i];
            }
        },
    );
    let labels = flip(
        "together-labels",
        tr!("together.host.author_labels"),
        tr!("together.host.shows_who_made_what"),
        session.labels,
        wide,
        a,
        |c| {
            if let Some(session) = &mut c.session {
                session.labels = !session.labels;
            }
        },
    );
    let labels = features::places::has("together-labels").then_some(labels);
    [Some(idle(pointers, hidden)), labels].into_iter().flatten().collect()
}

/// What whoever is here may start for everybody. The rest is not there at all.
fn together(dialog: &Dialog, session: &Session, wide: f32, a: &Area) -> Vec<El> {
    let state = &session.state;
    let mut all = Vec::new();
    // What is under way can be ended, whoever began it.
    if session.may(Act::Freeze(true)) && (state.frozen || features::places::has("together-freeze")) {
        all.push(flip(
            "together-freeze",
            tr!("together.host.freeze_editing"),
            tr!("together.host.guests_can_change_nothing_until"),
            state.frozen,
            wide,
            a,
            |c| {
                let frozen = c.session.as_ref().is_some_and(|session| session.state.frozen);
                act(c, Act::Freeze(!frozen));
            },
        ));
    }
    if session.may(Act::Stop) && features::places::has("together-timer") {
        let minutes = u64::from(dialog.minutes);
        let steps = stepper(
            ["together-minutes-less", "together-minutes-more"],
            length(minutes * 60),
            a,
            |dialog, up| {
                // One minute at a time, and five where that would take long.
                let now = dialog.minutes;
                let by = if now + u32::from(up) > 10 { 5 } else { 1 };
                dialog.minutes = if up { now + by } else { now - by }.clamp(1, 180);
            },
        );
        let start = soft("together-timer", tr!("tools.start"), a, |c, _| {
            let minutes = c.together.as_ref().map_or(1, |dialog| dialog.minutes);
            act(c, Act::Start(u64::from(minutes) * 60_000));
        });
        let control = row().gap(10.0).items_center().child(steps).child(start);
        let name = tr!("together.host.timer");
        all.push(line(name, tr!("together.host.everybody_sees_it"), control, 230.0, wide, a));
    }
    let open = state.vote.as_ref().is_some_and(|vote| vote.open);
    if session.may(Act::Close) && (open || features::places::has("together-vote")) {
        let steps = stepper(
            ["together-votes-less", "together-votes-more"],
            dialog.each.to_string(),
            a,
            |dialog, up| {
                let next = if up { dialog.each + 1 } else { dialog.each - 1 };
                dialog.each = next.clamp(1, MOST_VOTES);
            },
        );
        let start = if open {
            soft("together-vote", tr!("together.host.end"), a, |c, _| act(c, Act::Close))
        } else {
            soft("together-vote", tr!("tools.start"), a, |c, _| {
                if let Some(dialog) = &c.together {
                    let (each, named) = (dialog.each, !dialog.nameless);
                    act(c, Act::Open { each, named });
                }
            })
        };
        let control = row().gap(10.0).items_center().child(idle(steps, open)).child(start);
        let (name, about) = (tr!("together.host.vote"), tr!("together.host.votes_for_each_person"));
        all.push(line(name, about, control, 230.0, wide, a));
        if !open {
            all.push(flip(
                "together-nameless",
                tr!("together.host.anonymous_vote"),
                tr!("together.host.nobody_learns_who_voted"),
                dialog.nameless,
                wide,
                a,
                |c| tell(c, |dialog| dialog.nameless = !dialog.nameless),
            ));
        }
    }
    if session.hosting && features::places::has("together-lead") {
        let name = tr!("together.host.bring_everyone_here");
        let about = tr!("together.host.to_your_page_and_view_once");
        let button = soft("together-call", tr!("together.host.bring"), a, |c, _| follow_host::call(c));
        all.push(line(name, about, button, 110.0, wide, a));
    }
    all
}

/// What only whoever shares the board decides.
fn controls(session: &Session, wide: f32, a: &Area) -> Vec<El> {
    const WHO: [Who; 2] = [Who::Host, Who::Editors];
    const LEADS: [Lead; 3] = [Lead::Off, Lead::Offered, Lead::Forced];
    const TAKES: [Takes; 3] = [Takes::Everyone, Takes::Editors, Takes::Host];
    let rules = &session.state.rules;
    let may = |name, keys: [&'static str; 2], now: Who, to: fn(&mut Rules) -> &mut Who| {
        let options = [
            (keys[0], tr!("together.host.only_the_host")),
            (keys[1], tr!("together.host.people_who_can_edit")),
        ];
        let choose = move |c: &mut Canvas, i: usize| set(c, |rules| *to(rules) = WHO[i]);
        pick(name, "", options, now as usize, [150.0, wide], a, choose)
    };
    let about = if rules.private {
        tr!("together.host.turning_it_off_reveals_all")
    } else {
        tr!("together.host.everybody_sees_only_their_own_new_notes")
    };
    let has = features::places::has;
    let all = [
        has("together-timer").then(|| may(
            tr!("together.host.who_can_start_timers"),
            ["together-timers-host", "together-timers-editors"],
            rules.timers,
            |rules| &mut rules.timers,
        )),
        has("together-vote").then(|| may(
            tr!("together.host.who_can_start_votes"),
            ["together-votes-host", "together-votes-editors"],
            rules.votes,
            |rules| &mut rules.votes,
        )),
        has("together-freeze").then(|| may(
            tr!("together.host.who_can_freeze"),
            ["together-freezing-host", "together-freezing-editors"],
            rules.freezing,
            |rules| &mut rules.freezing,
        )),
        (rules.private || has("together-private")).then(|| flip(
            "together-private",
            tr!("together.host.private_mode"),
            about,
            rules.private,
            wide,
            a,
            |c| set(c, |rules| rules.private = !rules.private),
        )),
        Some(flip(
            "together-no-pointers",
            tr!("together.host.hide_all_pointers"),
            tr!("together.host.for_everybody_whatever_they_chose"),
            rules.no_cursors,
            wide,
            a,
            |c| set(c, |rules| rules.no_cursors = !rules.no_cursors),
        )),
        (rules.lead != Lead::Off || has("together-lead")).then(|| pick(
            tr!("together.host.follow_me"),
            match rules.lead {
                Lead::Off => "",
                Lead::Offered => tr!("together.host.guests_can_go_where_you_look"),
                Lead::Forced => tr!("together.host.guests_stay_where_you_look"),
            },
            [
                ("together-lead-off", tr!("common.off")),
                ("together-lead-offered", tr!("together.host.optional")),
                ("together-lead-forced", tr!("together.host.forced")),
            ],
            rules.lead as usize,
            [100.0, wide],
            a,
            |c, i| set(c, |rules| rules.lead = LEADS[i]),
        )),
        Some(pick(
            tr!("together.host.export_and_copy"),
            tr!("together.host.screenshots_cannot_be_stopped"),
            [
                ("together-takes-all", tr!("together.host.everyone")),
                ("together-takes-editors", tr!("together.host.people_who_can_edit")),
                ("together-takes-host", tr!("together.host.only_the_host")),
            ],
            rules.takes as usize,
            [150.0, wide],
            a,
            |c, i| set(c, |rules| rules.takes = TAKES[i]),
        )),
        Some(flip(
            "together-keeps",
            tr!("together.host.guests_keep_a_copy"),
            match (rules.keeps, rules.takes) {
                (true, Takes::Everyone) => tr!("together.host.the_board_stays_with_them"),
                (true, _) => tr!("together.host.a_kept_copy_can_be_exported"),
                (false, _) => tr!("together.host.the_board_closes_when_they_leave"),
            },
            rules.keeps,
            wide,
            a,
            |c| set(c, |rules| rules.keeps = !rules.keeps),
        )),
    ];
    let mut all: Vec<El> = all.into_iter().flatten().collect();
    let limit = tr!("together.host.private_notes_and_votes_are_on_your_computer");
    all.push(label(limit, 12.5, a.quiet).w((wide - 2.0 * SIDE).max(0.0)).wrap());
    all
}
