//! What whoever shares a board has set for everybody at it, and what goes on beside the drawing: the
//! frozen board, the timer and the votes. The one truth is the `Floor`, with whoever shares the
//! board. Everybody else gets a `State` of it that holds only what they may know.

use super::room::HOST;
use super::shared_document::Level;
use crate::object::fresh;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

/// The least and the most a timer runs, in milliseconds.
pub const SHORTEST: u64 = 1000;
pub const LONGEST: u64 = 24 * 60 * 60 * 1000;
/// The most votes one person can have.
pub const MOST_VOTES: u32 = 20;

/// Who may start something for everybody.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Who {
    #[default]
    Host,
    Editors,
}

/// Whether the others go where whoever shares the board goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Lead {
    #[default]
    Off,
    Offered,
    Forced,
}

/// Who may take the board or parts of it out of Mugen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Takes {
    #[default]
    Everyone,
    Editors,
    Host,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rules {
    pub timers: Who,
    pub votes: Who,
    pub freezing: Who,
    /// Everybody sees only their own new notes.
    pub private: bool,
    pub no_cursors: bool,
    pub lead: Lead,
    pub takes: Takes,
    /// Whether guests keep the board when their part ends.
    pub keeps: bool,
}

impl Default for Rules {
    fn default() -> Self {
        Self {
            timers: Who::default(),
            votes: Who::default(),
            freezing: Who::default(),
            private: false,
            no_cursors: false,
            lead: Lead::default(),
            takes: Takes::default(),
            keeps: true,
        }
    }
}

/// How long is left, in milliseconds, rather than when it ends: clocks do not agree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timer {
    pub left: u64,
    pub running: bool,
}

/// How many votes an object got, and who gave them if the vote has names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tally {
    pub object: u64,
    pub count: u32,
    pub voters: Vec<(u64, u32)>,
}

/// A vote as one person knows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Vote {
    pub id: u64,
    pub each: u32,
    pub named: bool,
    pub open: bool,
    /// One's own votes, by object.
    pub mine: Vec<(u64, u32)>,
    /// Empty as long as it is open.
    pub results: Vec<Tally>,
}

impl Vote {
    /// How many votes one has yet to give.
    pub fn left(&self) -> u32 {
        let given = self.mine.iter().map(|(_, count)| count).sum();
        self.each.saturating_sub(given)
    }
}

/// All of it as one person knows it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub rules: Rules,
    pub frozen: bool,
    pub timer: Option<Timer>,
    pub vote: Option<Vote>,
}

/// What somebody does beside drawing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Freeze(bool),
    /// For so many milliseconds.
    Start(u64),
    Pause,
    Resume,
    Add(u64),
    Stop,
    Open {
        each: u32,
        named: bool,
    },
    /// Gives an object a vote, or takes one back.
    Put(u64),
    Take(u64),
    Close,
    Clear,
}

impl Rules {
    /// Whether somebody may do this at all. Guests have the level they were given.
    pub fn may(&self, act: Act, guest: Option<Level>) -> bool {
        let who = match act {
            Act::Freeze(_) => self.freezing,
            Act::Start(_) | Act::Pause | Act::Resume | Act::Add(_) | Act::Stop => self.timers,
            Act::Open { .. } | Act::Close | Act::Clear => self.votes,
            Act::Put(_) | Act::Take(_) => return true,
        };
        guest.is_none_or(|level| who == Who::Editors && level == Level::Edit)
    }

    /// Whether a guest of this level may take the board out of Mugen.
    pub fn lets_out(&self, level: Level) -> bool {
        match self.takes {
            Takes::Everyone => true,
            Takes::Editors => level == Level::Edit,
            Takes::Host => false,
        }
    }
}

/// The time left when it was last set, and since when it has been running.
struct Clock {
    left: Duration,
    since: Option<Instant>,
}

impl Clock {
    fn left(&self, now: Instant) -> Duration {
        let gone = self.since.map_or(Duration::ZERO, |since| now - since);
        self.left.saturating_sub(gone)
    }
}

struct Ballot {
    id: u64,
    each: u32,
    named: bool,
    open: bool,
    /// The votes of each person. They stay when the person leaves.
    cast: BTreeMap<u64, BTreeMap<u64, u32>>,
}

#[derive(Default)]
pub struct Floor {
    pub rules: Rules,
    pub frozen: bool,
    clock: Option<Clock>,
    ballot: Option<Ballot>,
}

impl Floor {
    /// Does what somebody asks for, if they may. `there` tells whether an object can be voted for.
    pub fn act(
        &mut self,
        who: u64,
        level: Level,
        act: Act,
        there: impl Fn(u64) -> bool,
        now: Instant,
    ) -> bool {
        let guest = (who != HOST).then_some(level);
        self.rules.may(act, guest) && self.done(who, act, there, now).is_some()
    }

    fn done(
        &mut self,
        who: u64,
        act: Act,
        there: impl Fn(u64) -> bool,
        now: Instant,
    ) -> Option<()> {
        let (least, most) = (
            Duration::from_millis(SHORTEST),
            Duration::from_millis(LONGEST),
        );
        match act {
            Act::Freeze(on) => self.frozen = on,
            Act::Start(time) => {
                let left = Duration::from_millis(time).clamp(least, most);
                let since = Some(now);
                self.clock = Some(Clock { left, since });
            }
            Act::Pause => {
                let clock = self.clock.as_mut()?;
                let left = clock.left(now);
                clock.since.filter(|_| !left.is_zero())?;
                *clock = Clock { left, since: None };
            }
            Act::Resume => {
                let clock = self.clock.as_mut().filter(|clock| clock.since.is_none())?;
                clock.since = Some(now);
            }
            Act::Add(time) => {
                let clock = self.clock.as_mut()?;
                let left = clock.left(now) + Duration::from_millis(time.min(LONGEST));
                clock.left = left.clamp(least, most);
                clock.since = clock.since.map(|_| now);
            }
            Act::Stop => drop(self.clock.take()?),
            Act::Open { each, named } => {
                if self.ballot.as_ref().is_some_and(|ballot| ballot.open) {
                    return None;
                }
                self.ballot = Some(Ballot {
                    id: fresh(),
                    each: each.clamp(1, MOST_VOTES),
                    named,
                    open: true,
                    cast: BTreeMap::new(),
                });
            }
            Act::Put(object) => {
                let ballot = self.ballot.as_mut().filter(|ballot| ballot.open)?;
                if !there(object) {
                    return None;
                }
                let own = ballot.cast.entry(who).or_default();
                let given = |own: &BTreeMap<u64, u32>| own.values().sum::<u32>();
                if given(own) >= ballot.each {
                    // Votes for what has been deleted can be given again.
                    own.retain(|object, _| there(*object));
                }
                if given(own) >= ballot.each {
                    return None;
                }
                *own.entry(object).or_default() += 1;
            }
            Act::Take(object) => {
                let ballot = self.ballot.as_mut().filter(|ballot| ballot.open)?;
                let own = ballot.cast.get_mut(&who)?;
                let count = own.get_mut(&object)?;
                *count -= 1;
                if *count == 0 {
                    own.remove(&object);
                }
            }
            Act::Close => {
                let ballot = self.ballot.as_mut().filter(|ballot| ballot.open)?;
                ballot.open = false;
            }
            Act::Clear => drop(self.ballot.take()?),
        }
        Some(())
    }

    /// What somebody may know. Nobody gets the totals of a vote that is open or the names of one
    /// without names, not even whoever shares the board.
    pub fn seen_by(&self, who: u64, now: Instant) -> State {
        let timer = self.clock.as_ref().map(|clock| Timer {
            left: clock.left(now).as_millis() as u64,
            running: clock.since.is_some(),
        });
        let vote = self.ballot.as_ref().map(|ballot| {
            let mut results = BTreeMap::<u64, Tally>::new();
            let cast = ballot.cast.iter().filter(|_| !ballot.open);
            for (voter, (object, count)) in
                cast.flat_map(|(voter, own)| own.iter().map(move |one| (*voter, one)))
            {
                let tally = results.entry(*object).or_insert_with(|| Tally {
                    object: *object,
                    count: 0,
                    voters: Vec::new(),
                });
                tally.count += count;
                if ballot.named {
                    tally.voters.push((voter, *count));
                }
            }
            let own = ballot.cast.get(&who).into_iter().flatten();
            Vote {
                id: ballot.id,
                each: ballot.each,
                named: ballot.named,
                open: ballot.open,
                mine: own.map(|(object, count)| (*object, *count)).collect(),
                results: results.into_values().collect(),
            }
        });
        State {
            rules: self.rules.clone(),
            frozen: self.frozen,
            timer,
            vote,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANN: u64 = 1;
    const BEN: u64 = 2;
    const SECOND: u64 = 1000;

    fn does(floor: &mut Floor, who: u64, level: Level, act: Act) -> bool {
        floor.act(who, level, act, |object| object < 100, Instant::now())
    }

    #[test]
    fn only_those_who_may_start_things() {
        let kinds: [(fn(&mut Rules) -> &mut Who, Act); 3] = [
            (|r| &mut r.freezing, Act::Freeze(true)),
            (|r| &mut r.timers, Act::Start(SECOND)),
            (
                |r| &mut r.votes,
                Act::Open {
                    each: 1,
                    named: true,
                },
            ),
        ];
        for (rule, act) in kinds {
            for who in [Who::Host, Who::Editors] {
                for level in Level::ALL {
                    let mut floor = Floor::default();
                    *rule(&mut floor.rules) = who;
                    let may = who == Who::Editors && level == Level::Edit;
                    assert_eq!(does(&mut floor, ANN, level, act), may, "{act:?} {level:?}");
                    let mut floor = Floor::default();
                    assert!(does(&mut floor, HOST, Level::View, act));
                }
            }
        }
        // What one may start by oneself says nothing about the rest.
        let mut floor = Floor::default();
        floor.rules.timers = Who::Editors;
        assert!(does(&mut floor, ANN, Level::Edit, Act::Start(SECOND)));
        assert!(!does(&mut floor, ANN, Level::Edit, Act::Freeze(true)));
        assert!(!does(&mut floor, BEN, Level::Draw, Act::Stop));
    }

    #[test]
    fn the_timer_counts_only_while_it_runs() {
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        let mut floor = Floor::default();
        let act = |floor: &mut Floor, act, seconds| {
            floor.act(HOST, Level::Edit, act, |_| true, at(seconds))
        };
        let left = |floor: &Floor, seconds| {
            let timer = floor.seen_by(ANN, at(seconds)).timer.unwrap();
            (timer.left / SECOND, timer.running)
        };
        assert!(!act(&mut floor, Act::Pause, 0) && !act(&mut floor, Act::Add(SECOND), 0));
        assert!(act(&mut floor, Act::Start(60 * SECOND), 0));
        assert_eq!(left(&floor, 10), (50, true));
        assert!(act(&mut floor, Act::Pause, 10) && !act(&mut floor, Act::Pause, 11));
        assert_eq!(left(&floor, 500), (50, false));
        assert!(act(&mut floor, Act::Add(60 * SECOND), 500));
        assert!(act(&mut floor, Act::Resume, 500) && !act(&mut floor, Act::Resume, 501));
        assert_eq!(left(&floor, 510), (100, true));
        // It stays at nothing until somebody adds to it, and then begins there.
        assert_eq!(left(&floor, 9000), (0, true));
        assert!(!act(&mut floor, Act::Pause, 9000));
        assert!(act(&mut floor, Act::Add(60 * SECOND), 9000));
        assert_eq!(left(&floor, 9020), (40, true));
        assert!(act(&mut floor, Act::Stop, 9020));
        assert!(floor.seen_by(ANN, at(9020)).timer.is_none());
        // Never longer than a day, whatever was asked for.
        assert!(act(&mut floor, Act::Start(u64::MAX), 0) && act(&mut floor, Act::Add(u64::MAX), 0));
        assert_eq!(left(&floor, 0), (LONGEST / SECOND, true));
    }

    #[test]
    fn votes_stay_hidden_until_the_end() {
        for named in [false, true] {
            let mut floor = Floor::default();
            let mut act = |who, act| does(&mut floor, who, Level::View, act);
            assert!(!act(ANN, Act::Put(1)));
            assert!(act(HOST, Act::Open { each: 2, named }));
            assert!(!act(HOST, Act::Open { each: 9, named }));
            assert!(act(ANN, Act::Put(1)) && act(ANN, Act::Put(1)));
            assert!(!act(ANN, Act::Put(2)) && !act(BEN, Act::Put(100)));
            assert!(act(BEN, Act::Put(1)) && act(BEN, Act::Put(3)));
            assert!(act(BEN, Act::Take(3)) && !act(BEN, Act::Take(3)));
            assert!(!act(ANN, Act::Close));
            let now = Instant::now();
            for (who, mine) in [(HOST, vec![]), (ANN, vec![(1, 2)]), (BEN, vec![(1, 1)])] {
                let vote = floor.seen_by(who, now).vote.unwrap();
                assert!(vote.open && vote.results.is_empty());
                assert_eq!(vote.mine, mine);
            }
            assert!(does(&mut floor, HOST, Level::Edit, Act::Close));
            assert!(!does(&mut floor, BEN, Level::View, Act::Put(3)));
            // Also for whoever left meanwhile, and whoever came only now.
            let vote = floor.seen_by(7, now).vote.unwrap();
            let voters = if named { vec![(ANN, 2), (BEN, 1)] } else { vec![] };
            let all = [Tally {
                object: 1,
                count: 3,
                voters,
            }];
            assert!(!vote.open && vote.results == all && vote.mine.is_empty());
            assert!(does(&mut floor, HOST, Level::Edit, Act::Clear));
            assert!(floor.seen_by(ANN, now).vote.is_none());
        }
    }

    #[test]
    fn votes_for_what_is_gone_come_back() {
        let mut floor = Floor::default();
        let now = Instant::now();
        let open = Act::Open {
            each: 1,
            named: false,
        };
        assert!(floor.act(HOST, Level::Edit, open, |_| true, now));
        assert!(floor.act(ANN, Level::View, Act::Put(1), |_| true, now));
        assert!(!floor.act(ANN, Level::View, Act::Put(2), |_| true, now));
        assert!(floor.act(ANN, Level::View, Act::Put(2), |id| id != 1, now));
        assert_eq!(floor.seen_by(ANN, now).vote.unwrap().mine, [(2, 1)]);
    }
}
