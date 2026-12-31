//! The shelves are laid a piece at a time: they hold what laying the whole day over would put there,
//! and of all that is read each move stands again the pieces it may move and no other.
use identity_role::{Kind, Known, Profile};
use store::standings::On;

use super::*;

const NOW: u64 = 500_000 * HOUR;
const EDDY: u64 = 18;
const TASK: &str = "ducktape-industries/task/task/";

fn at_a_task(task: u64) -> About {
    About::Resource(format!("{TASK}{task}"))
}

/// Three in four are at one of a few tasks, and the rest are what they are about themselves.
fn seat(conversation: u64, last_time: u64) -> Seat {
    let about = match conversation % 4 {
        0 => About::Conversation(conversation),
        _ => at_a_task(conversation % 13),
    };
    let channel = format!("room-{}", conversation % 2);
    let room = conversation.is_multiple_of(8);
    Seat {
        conversation,
        agent: 1 + conversation % 3,
        place: room.then_some(Place::Channel { channel }),
        about,
        link: None,
        hours: Hourly::from([(last_time / HOUR * HOUR, 1)]),
        open: Some(OpenSeat {
            last_time,
            hold: None,
        }),
    }
}

/// All a day is laid from, as its owners say it.
#[derive(Default)]
struct Told {
    seats: Seats,
    agent: Option<u64>,
    revoked: Option<u64>,
    at_work: BTreeSet<u64>,
    failing: BTreeMap<u64, Stands>,
    failed_at: BTreeMap<u64, u64>,
    due: BTreeSet<u64>,
    owners: BTreeMap<About, Standing>,
    closed: BTreeMap<About, u64>,
    is_eddy_known: bool,
    me: Option<u64>,
}

impl Told {
    fn of(conversations: impl Iterator<Item = u64>) -> Told {
        let seats = conversations.map(|conversation| {
            let last = NOW - conversation * 1000;
            (conversation, seat(conversation, last))
        });
        Told {
            seats: seats.collect(),
            ..Told::default()
        }
    }

    fn names(&self) -> Names {
        let eddy = Known::from(Profile {
            number: EDDY,
            name: "Eddy".to_owned(),
            kind: Kind::User,
        });
        Names::of(self.is_eddy_known.then_some(eddy))
    }

    fn basis(&self, state: &State) -> Basis {
        Basis {
            page: self.agent.map_or(Page::Everyones, Page::Agents),
            is_laid: true,
            from: 0,
            listed: (1..=3)
                .filter(|agent| Some(*agent) != self.revoked)
                .collect(),
            at_work: self.at_work.clone(),
            failing: self.failing.clone(),
            failed_at: self.failed_at.clone(),
            due: self.due.clone(),
            me: self.me,
            people: state.people(&self.names()),
            closed: self.closed.clone(),
        }
    }

    fn land(&self, state: &mut State) {
        let named = self
            .seats
            .keys()
            .map(|conversation| Block::of(*conversation));
        let blocks: BTreeSet<u64> = state.blocks.keys().copied().chain(named).collect();
        for at in blocks {
            let its = |conversation: &u64| Block::of(*conversation) == at;
            let its = self
                .seats
                .iter()
                .filter(|(conversation, _)| its(conversation));
            let its: Seats = its.map(|(at, seat)| (*at, seat.clone())).collect();
            let hours = its.iter().map(|(at, seat)| (*at, seat.hours.clone()));
            state.blocks.entry(at).or_default().moved = hours.collect();
            state.block_landed(at, Ok(its));
        }
        let abouts: Vec<About> = state.pieces.of.keys().cloned().collect();
        for about in abouts {
            let said = self.owners.get(&about).cloned();
            state.owner_says(about, Some(said));
        }
    }

    fn lay(&self, state: &mut State) {
        self.land(state);
        let basis = self.basis(state);
        state.lay(basis, &self.names(), NOW);
    }

    /// The pieces a view that stands on what this was looks at again.
    fn looks_at(&self, state: &mut State) -> BTreeSet<About> {
        self.land(state);
        let basis = self.basis(state);
        let looked_at = state.moved_by(&basis);
        state.pieces.moved.extend(looked_at.iter().cloned());
        looked_at
    }

    fn moves(&mut self, chance: &mut Chance) {
        let conversation = chance.of(240);
        let last = NOW - chance.of(2000) * 60_000;
        let about = at_a_task(chance.of(13));
        let account = [EDDY, 1][chance.of(2) as usize];
        let held = self.seats.get_mut(&conversation);
        match (chance.of(13), held) {
            (0..=2, held) => {
                let waiting = held.and_then(|seat| seat.open.take()?.hold);
                let mut seat = seat(conversation, last);
                seat.open.as_mut().expect("it is open").hold = waiting;
                self.seats.insert(conversation, seat);
            }
            (3 | 4, Some(seat)) => {
                let on = Hold::Words("compute".to_owned());
                if let Some(open) = &mut seat.open {
                    open.hold = open.hold.is_none().then_some(on);
                }
            }
            (5, Some(seat)) => seat.open = None,
            (6, _) if !self.at_work.remove(&conversation) => {
                self.at_work.insert(conversation);
            }
            (7, _) if self.failing.remove(&conversation).is_none() => {
                let reason = "No room".to_owned();
                let stands = match chance.of(2) {
                    0 => Stands::Failing(reason),
                    _ => Stands::Again(reason),
                };
                self.failing.insert(conversation, stands);
            }
            (8, _) => {
                let stage = match chance.of(3) {
                    0 => Stage::UnderWay,
                    1 => Stage::Waiting {
                        on: On::Account(account),
                    },
                    _ => Stage::Over {
                        word: "done".to_owned(),
                        tone: Tone::Good,
                    },
                };
                self.owners.insert(about, Standing { stage, since: 1 });
            }
            (9, _) if self.closed.remove(&about).is_none() => {
                self.closed.insert(about, last);
            }
            (10, Some(_)) => {
                self.seats.remove(&conversation);
            }
            (12, _) if !self.due.remove(&conversation) => {
                self.due.insert(conversation);
            }
            (11, _) => match chance.of(7) {
                2 => self.me = [None, Some(EDDY)][chance.of(2) as usize],
                0 => self.agent = [None, Some(1), Some(2)][chance.of(3) as usize],
                1 => self.revoked = [None, Some(3)][chance.of(2) as usize],
                _ => self.is_eddy_known = !self.is_eddy_known,
            },
            _ => {}
        }
    }
}

/// The same run of moves every time.
struct Chance(u64);

impl Chance {
    fn of(&mut self, bound: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        (self.0 >> 33) % bound
    }
}

type Laid = Vec<(Shelf, Vec<(About, Work)>, bool)>;

fn laid(state: &State, rows: usize) -> Laid {
    let shelves = state.shelves.top(|_| rows, None).map(|top| {
        let works = top.works.into_iter();
        let works = works.map(|(about, work)| (about.clone(), work.clone()));
        (top.shelf, works.collect(), top.more)
    });
    shelves.collect()
}

#[test]
fn laid_a_piece_at_a_time_the_shelves_stand_as_the_whole_day_laid_over_does() {
    let mut told = Told::of((0..240).step_by(3));
    let mut state = State::default();
    let mut chance = Chance(7);
    let mut shelves = BTreeSet::new();
    for step in 0..2000 {
        told.moves(&mut chance);
        told.lay(&mut state);
        let mut whole = State::default();
        told.lay(&mut whole);
        let stands = laid(&state, usize::MAX);
        assert_eq!(stands, laid(&whole, usize::MAX), "after move {step}");
        assert_eq!(laid(&state, 3), laid(&whole, 3), "after move {step}");
        assert_eq!(state.people(&told.names()), whole.people(&told.names()));
        let finished = |state: &State| {
            let hours = (NOW - DAY..=NOW).step_by(HOUR as usize);
            let counts = hours.map(|began| state.shelves.finished_in(began, NOW - DAY));
            counts.collect::<Vec<_>>()
        };
        assert_eq!(finished(&state), finished(&whole), "after move {step}");
        shelves.extend(stands.into_iter().map(|(shelf, _, _)| shelf));
    }
    assert_eq!(shelves.len(), 7, "every shelf held a piece at some time");
}

fn waits_on(account: u64) -> Standing {
    Standing {
        stage: Stage::Waiting {
            on: On::Account(account),
        },
        since: 1,
    }
}

#[test]
fn what_stopped_or_waits_on_the_reader_stands_whatever_day_it_last_moved() {
    let [stopped, on_eddy, on_an_agent, answered] = [5, 6, 7, 10];
    let mut told = Told {
        me: Some(EDDY),
        due: BTreeSet::from([on_eddy, on_an_agent]),
        failing: BTreeMap::from([(stopped, Stands::Failing("No room".to_owned()))]),
        owners: BTreeMap::from([
            (at_a_task(on_eddy), waits_on(EDDY)),
            (at_a_task(on_an_agent), waits_on(1)),
        ]),
        ..Told::default()
    };
    for conversation in [stopped, on_eddy, on_an_agent, answered] {
        let days_ago = seat(conversation, NOW - 3 * DAY);
        told.seats.insert(conversation, days_ago);
    }
    let mut state = State::default();
    told.lay(&mut state);
    let stand: Vec<(Shelf, Vec<u64>)> = laid(&state, usize::MAX)
        .into_iter()
        .map(|(shelf, works, _)| {
            let of = works.iter().map(|(_, work)| work.lead.conversation);
            (shelf, of.collect())
        })
        .collect();
    let stands = [
        (Shelf::Failing, vec![stopped]),
        (Shelf::Yours, vec![on_eddy]),
    ];
    assert_eq!(stand, stands);
}

#[test]
fn a_piece_at_rest_stands_nowhere_before_its_own_program_says_whose_move_it_is() {
    let mut told = Told::of(5..7);
    told.at_work.insert(6);
    let (at_rest, at_work) = (at_a_task(5), at_a_task(6));
    told.owners.insert(at_rest.clone(), waits_on(1));
    let mut state = State::default();
    told.land(&mut state);
    for about in [&at_rest, &at_work] {
        state.owner_says(about.clone(), None);
    }
    let basis = told.basis(&state);
    state.lay(basis, &told.names(), NOW);
    let shelf = |state: &State, about: &About| {
        let work = state.shelves.get(about);
        work.map(|(_, work)| work.shelf)
    };
    assert_eq!(shelf(&state, &at_rest), None);
    assert_eq!(shelf(&state, &at_work), Some(Shelf::Working));
    told.lay(&mut state);
    assert_eq!(shelf(&state, &at_rest), Some(Shelf::Waiting));
}

#[test]
fn finished_work_takes_turns_by_its_agent_and_room() {
    let mut told = Told::default();
    let chats = [(24, 9), (48, 8), (72, 7), (16, 3), (40, 2)];
    for (conversation, minute) in chats {
        let last = NOW - HOUR + minute * 60_000;
        told.seats.insert(conversation, seat(conversation, last));
    }
    let mut state = State::default();
    told.lay(&mut state);
    let finished = laid(&state, usize::MAX).remove(0);
    let (shelf, works, _) = finished;
    let order: Vec<u64> = works
        .iter()
        .map(|(_, work)| work.lead.conversation)
        .collect();
    assert_eq!((shelf, order), (Shelf::Finished, vec![24, 16, 48, 40, 72]));
}

#[test]
fn a_move_stands_again_the_pieces_it_may_move_and_no_other() {
    let mut told = Told::of(0..240);
    told.is_eddy_known = true;
    let mut state = State::default();
    told.lay(&mut state);
    let again = |told: &Told, state: &mut State| {
        let looked_at = told.looks_at(state);
        told.lay(state);
        looked_at
    };
    assert_eq!(again(&told, &mut state), BTreeSet::new(), "nothing moved");

    let one = |about: &About| BTreeSet::from([about.clone()]);
    let (at_work, at_rest) = (at_a_task(5), About::Conversation(8));
    told.seats.insert(5, seat(5, NOW - 1));
    assert_eq!(again(&told, &mut state), one(&at_work), "it moved");
    told.at_work.insert(8);
    assert_eq!(again(&told, &mut state), one(&at_rest), "it is at work");
    told.at_work.remove(&8);
    assert_eq!(again(&told, &mut state), one(&at_rest), "it is no longer");
    told.failing
        .insert(5, Stands::Failing("No room".to_owned()));
    assert_eq!(again(&told, &mut state), one(&at_work), "it failed");
    told.failing.clear();
    let on = On::Account(EDDY);
    let held = Standing {
        stage: Stage::Waiting { on },
        since: 1,
    };
    told.owners.insert(at_work.clone(), held);
    again(&told, &mut state);
    told.is_eddy_known = false;
    assert_eq!(
        again(&told, &mut state),
        one(&at_work),
        "who it waits for is read"
    );
    told.closed.insert(at_rest.clone(), 1);
    assert_eq!(
        again(&told, &mut state),
        one(&at_rest),
        "when it was over is read"
    );
    told.due.insert(8);
    assert_eq!(again(&told, &mut state), one(&at_rest), "it is due");
    told.due.clear();
    again(&told, &mut state);
    told.seats.remove(&8);
    assert_eq!(again(&told, &mut state), one(&at_rest), "it left the day");
    assert!(state.shelves.get(&at_rest).is_none());
}

#[test]
fn an_hour_that_lands_dates_the_conversations_it_says_otherwise_of() {
    let (from, to) = (NOW - 23 * HOUR, NOW + HOUR);
    let mut state = State::default();
    let day = Day {
        agents: vec![1],
        working: BTreeSet::new(),
        failing: BTreeSet::new(),
        from,
        to,
    };
    let hours = |from, to| Hours { agent: 1, from, to };
    let (over, now) = (hours(from, NOW), hours(NOW, to));
    assert_eq!(day.parts(), BTreeSet::from([over, now]));
    state.asked = Some(day);
    state.hours.insert(over, Slot::default());
    state.hours.insert(now, Slot::default());

    let moved = |conversations: &[u64], hour: u64| -> Moved {
        let hours = conversations.iter();
        hours.map(|at| (*at, Hourly::from([(hour, 1)]))).collect()
    };
    state.hours_landed(over, Ok(moved(&[4, 5], from)));
    assert!(!state.is_in(), "the hour under way is not read");
    state.hours_landed(now, Ok(Moved::new()));
    assert_eq!(
        state.date(),
        BTreeSet::from([Block::of(4)]),
        "they are asked of"
    );
    let seats = [4, 5].map(|conversation| (conversation, seat(conversation, NOW)));
    state.block_landed(Block::of(4), Ok(Seats::from(seats)));
    state.pieces.moved.clear();

    state.hours_landed(now, Ok(moved(&[5], NOW)));
    assert_eq!(
        state.date(),
        BTreeSet::new(),
        "the block is of the same ones"
    );
    assert_eq!(state.pieces.moved, BTreeSet::from([at_a_task(5)]));
    let dated = state.seat(5).map(|seat| seat.hours.clone());
    assert_eq!(dated, Some(Hourly::from([(from, 1), (NOW, 1)])));

    state.hours_landed(over, Ok(moved(&[4], from)));
    state.hours_landed(now, Ok(Moved::new()));
    assert_eq!(state.date(), BTreeSet::from([Block::of(4)]), "one left it");
}

#[test]
fn a_call_more_in_a_known_hour_dates_its_conversation_and_moves_no_piece() {
    let (from, to) = (NOW, NOW + HOUR);
    let now = Hours { agent: 1, from, to };
    let mut state = State {
        asked: Some(Day {
            agents: vec![1],
            working: BTreeSet::new(),
            failing: BTreeSet::new(),
            from,
            to,
        }),
        hours: BTreeMap::from([(now, Slot::default())]),
        ..State::default()
    };
    let made = |calls: u64| -> Result<Moved, Error> {
        Ok(Moved::from([(5, Hourly::from([(NOW, calls)]))]))
    };
    assert_eq!(state.hours_landed(now, made(1)), Otherwise::Hours);
    state.date();
    let seats = Seats::from([(5, seat(5, NOW))]);
    state.block_landed(Block::of(5), Ok(seats));
    state.pieces.moved.clear();
    state.is_stale = false;

    assert_eq!(state.hours_landed(now, made(1)), Otherwise::Nothing);
    assert_eq!(state.hours_landed(now, made(2)), Otherwise::Calls);
    assert_eq!(state.date(), BTreeSet::new(), "no block is of others");
    assert_eq!(state.pieces.moved, BTreeSet::new());
    assert!(!state.is_stale, "no shelf is laid again");
    let hours = state.seat(5).map(|seat| seat.hours.clone());
    assert_eq!(hours, Some(Hourly::from([(NOW, 2)])));
}

#[test]
fn an_agents_day_is_counted_from_its_own_conversations_and_by_when_one_failed() {
    let from = NOW - 23 * HOUR;
    let mut told = Told {
        agent: Some(1),
        ..Told::default()
    };
    let hours: [(u64, &[(u64, u64)]); 4] = [
        (3, &[(from, 5), (NOW, 1)]),
        (6, &[(from, 2)]),
        (9, &[(NOW, 4)]),
        (4, &[(from, 90)]),
    ];
    for (conversation, hours) in hours {
        let hours = hours.iter().copied().collect();
        let seat = Seat {
            hours,
            ..seat(conversation, NOW)
        };
        told.seats.insert(conversation, seat);
    }
    told.failing
        .insert(6, Stands::Failing("No room".to_owned()));
    told.failed_at.insert(6, from + HOUR);
    let mut state = State {
        page: Some(Page::Agents(1)),
        opened: Loadable::Ready(()),
        asked: Some(Day {
            agents: vec![1],
            working: BTreeSet::new(),
            failing: BTreeSet::new(),
            from,
            to: NOW + HOUR,
        }),
        ..State::default()
    };
    told.lay(&mut state);
    let day = |kept: Option<u64>| state.day_of(1, kept).expect("it worked");
    let drawn = |kept: Option<u64>| -> Vec<About> {
        let rows = day(kept).rows;
        rows.into_iter().map(|row| row.about).collect()
    };
    let tasks = |tasks: &[u64]| -> Vec<About> { tasks.iter().map(|at| at_a_task(*at)).collect() };
    let whole = day(None);
    assert_eq!((whole.calls(), whole.pieces.all()), (12, 3));
    assert_eq!(whole.pieces.failed, 1);
    let calls = [0, 1, 23].map(|hour| whole.hours[hour].calls.all());
    assert_eq!(calls, [7, 0, 5]);
    let failed = [0, 1, 23].map(|hour| whole.hours[hour].pieces.failed);
    assert_eq!(failed, [0, 1, 0]);
    assert_eq!(drawn(None), tasks(&[6, 3, 9]));
    assert_eq!(drawn(Some(NOW)), tasks(&[9, 3]));
    assert_eq!(drawn(Some(from + HOUR)), tasks(&[6]));
    assert_eq!(drawn(Some(from + 2 * HOUR)), tasks(&[]));
    let gone = day(Some(from - HOUR));
    assert_eq!(gone, whole, "an hour that left the day is let go");
}

#[test]
fn the_tasks_own_link_takes_precedence_over_a_booking() {
    let mut seat = seat(1, NOW);
    let stage = |stage| Standing { stage, since: NOW };
    let standing = |seat: &Seat, owner| {
        stood(
            &[seat],
            &BTreeSet::new(),
            &BTreeMap::new(),
            Some(&stage(owner)),
        )
        .0
    };
    assert_eq!(standing(&seat, Stage::UnderWay), Stands::Stopped);
    let booked = Hold::Words("2026-12-31 23:15 UTC".into());
    seat.open.as_mut().unwrap().hold = Some(booked.clone());
    assert_eq!(standing(&seat, Stage::UnderWay), Stands::Held(booked));
    let on = On::Link("duck://garage-0a1b2c3d/@ducktape-industries/task/3302".into());
    let expected = Stands::Held(Hold::by(&on));
    assert_eq!(standing(&seat, Stage::Waiting { on }), expected);
}
