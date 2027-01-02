//! Things on the days, as the program tells of them.
use abi::open::Open;
use calendar_contract::{
    Due, Event, Listed, Moved, Said, Sealed, Seat, Shift, Shown, Stamp, Stands, Step, Stretch,
    There, Time, When, Whole, Words,
};
use store::standings::Stage;

use crate::days::At;
use crate::held::Thing;

const MINUTE: u64 = 60_000;

pub(crate) const FIRST: Time = Time { rule: 1, n: 1 };

/// What a clock at UTC says then, in Unix ms; of whole days the end is the end of the last.
fn moments(starts: &str, ends: &str) -> (u64, u64) {
    let (starts, ends) = (At::read(starts).unwrap(), At::read(ends).unwrap());
    let last = if ends.minute.is_none() {
        At::whole(ends.day + 1)
    } else {
        ends
    };
    (starts.count() as u64 * MINUTE, last.count() as u64 * MINUTE)
}

fn of(title: &str, starts: &str, ends: &str) -> Shown {
    let (from, to) = moments(starts, ends);
    Shown {
        event: 1,
        time: FIRST,
        title: title.into(),
        is_private: false,
        sealed: None,
        starts: starts.into(),
        ends: ends.into(),
        from,
        to,
        is_whole_days: !starts.contains(' '),
        repeats: false,
        is_moved: false,
        stands: Stands::On,
        is_over: false,
        place: String::new(),
        people: Vec::new(),
        in_it: 0,
        due: None,
        after: Vec::new(),
        over: 0,
        is_early: false,
        holds: 0,
    }
}

pub(crate) fn shown(title: &str, starts: &str, ends: &str) -> Thing {
    Thing::Event(of(title, starts, ends))
}

/// An agent has not answered yet. An older calendar tells only `why`.
pub(crate) fn waiting(why: &str, booked_for: Option<u64>) -> Thing {
    use abi::open::Later;
    use calendar_contract::{Came, Far};

    let mut check = of("Stock check", "2027-02-03 11:30", "2027-02-03 12:30");
    let came = Came {
        asked: check.from,
        far: Far::Waits,
        said: None,
        seq: None,
        why: Some(why.into()),
        booked_for: Later(booked_for),
    };
    check.people.push(Open::from(There {
        account: super::JUN,
        answer: None,
        does: Some("Count the bags of flour".into()),
        came: Some(Open::from(came)),
    }));
    check.in_it = 1;
    Thing::Event(check)
}

pub(crate) fn due(title: &str, day: &str) -> Thing {
    Thing::Event(Shown {
        due: Some(Open::from(Due {
            with: None,
            stands: Open::from(Stage::Unstarted {
                word: String::new(),
            }),
            by_the_thing: false,
            marked: None,
        })),
        ..of(title, day, day)
    })
}

/// The same under a number of its own, after others.
pub(crate) fn joined(item: Thing, event: u64, after: &[u64]) -> Thing {
    let Thing::Event(shown) = item else {
        panic!("only events come after one another");
    };
    Thing::Event(Shown {
        event,
        after: after.to_vec(),
        ..shown
    })
}

pub(crate) fn with(item: Thing, people: &[u64]) -> Thing {
    let Thing::Event(shown) = item else {
        panic!("only events have people in them");
    };
    let there = people.iter().map(|account| There {
        account: *account,
        answer: None,
        does: None,
        came: None,
    });
    Thing::Event(Shown {
        people: there.map(Open::from).collect(),
        in_it: people.len() as u32,
        ..shown
    })
}

/// The same as one time of what repeats by this rule, which it goes by from there on.
pub(crate) fn repeating(item: Thing, rule: &str) -> (Thing, Whole) {
    let Thing::Event(shown) = item else {
        panic!("only events repeat here");
    };
    let item = Thing::Event(Shown {
        repeats: true,
        ..shown
    });
    let mut whole = whole(&item, Vec::new());
    whole.goes_on = whole.goes_on.map(|when| When {
        repeats: Some(rule.into()),
        ..when
    });
    (item, whole)
}

/// The same as one that only its people read.
pub(crate) fn private(item: Thing, sealed: Option<Sealed>) -> Thing {
    let Thing::Event(shown) = item else {
        panic!("only events are private");
    };
    Thing::Event(Shown {
        title: String::new(),
        is_private: true,
        sealed,
        ..shown
    })
}

pub(crate) fn listed(list: &str, title: &str, day: &str) -> Thing {
    let (from, to) = moments(day, day);
    Thing::Listed(Listed {
        list: format!("@ducktape-industries/tables/{list}"),
        address: format!("@ducktape-industries/tables/{list}/{title}"),
        title: title.into(),
        starts: day.into(),
        ends: day.into(),
        from,
        to,
        is_whole_days: true,
        moves: true,
        unread: None,
        whose: Vec::new(),
        due: None,
    })
}

/// The event with all that is told of it once it is open.
pub(super) fn whole(item: &Thing, before: Vec<Step>) -> Whole {
    let Thing::Event(shown) = item.clone() else {
        panic!("only an event opens here");
    };
    let when = When {
        starts: shown.starts.clone(),
        ends: Some(shown.ends.clone()).filter(|_| shown.due.is_none()),
        zone: Some("Europe/London".into()),
        repeats: None,
    };
    let stretch = Stretch {
        rule: 1,
        first: 1,
        when: when.clone(),
        until: None,
    };
    let seats = shown
        .people
        .iter()
        .filter_map(|there| there.read())
        .map(|there| Seat {
            account: there.account,
            by: super::MINA,
            answer: there.answer,
            work: None,
            zone: None,
        });
    let event = Event {
        event: shown.event,
        said: Open::from(match shown.is_private {
            true => Said::Private(shown.sealed.clone()),
            false => Said::Open(Words {
                title: shown.title.clone(),
                about: String::new(),
                place: String::new(),
                links: vec!["https://example.org/plan".into()],
            }),
        }),
        revision: 1,
        worded: Stamp::default(),
        made: Stamp::default(),
        from: None,
        stretches: vec![Open::from(stretch)],
        off: None,
        people: seats.map(Open::from).collect(),
        in_it: shown.in_it,
        is_due: shown.due.is_some(),
        with: None,
        after: shown.after.clone(),
        later: Vec::new(),
    };
    Whole {
        shown,
        event,
        changed: None,
        before: before.into_iter().map(Open::from).collect(),
        later: Vec::new(),
        goes_on: Some(when),
    }
}

pub(super) fn step(item: &Thing) -> Step {
    let Thing::Event(shown) = item.clone() else {
        panic!("only an event leads to another");
    };
    Step {
        event: shown.event,
        time: shown.time,
        title: shown.title,
        starts: shown.starts,
        from: shown.from,
        to: shown.to,
        is_whole_days: shown.is_whole_days,
        due: shown.due,
        is_over: false,
        people: Vec::new(),
    }
}

/// Where an event would go that comes too early.
pub(super) fn shift(item: &Thing, starts: &str, ends: &str) -> Shift {
    let Thing::Event(shown) = item.clone() else {
        panic!("only an event waits for another");
    };
    Shift {
        to: Moved {
            event: shown.event,
            time: shown.time,
            starts: starts.into(),
            ends: Some(ends.into()),
            zone: Some("Europe/London".into()),
        },
        title: shown.title,
        starts: shown.starts,
        from: shown.from,
        at: moments(starts, ends).0,
        is_whole_days: shown.is_whole_days,
        people: vec![super::MINA],
        busy: Vec::new(),
        kept_by: None,
    }
}
