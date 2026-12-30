//! How much of a room its reader, or an agent of theirs, hears: read and set as the `messaging` trait
//! has it, whichever program keeps what is said there.
pub(crate) use messaging_trait::Level as Choice;
use messaging_trait::{Hears, Which, act, ask};

pub(crate) fn asked(room: &str, accounts: Vec<u64>) -> ask::Hearers {
    ask::Hearers {
        resource: crate::place::resource(room),
        which: Which::These(accounts),
    }
}

pub(crate) fn read(heard: Vec<(u64, Hears)>) -> Vec<(u64, Choice)> {
    let heard = heard.into_iter();
    heard.map(|(account, hears)| (account, of(hears))).collect()
}

fn of(hears: Hears) -> Choice {
    match hears {
        Hears::Listens | Hears::Whole => Choice::All,
        Hears::Unchosen | Hears::Mentions => Choice::Mentions,
        Hears::Off => Choice::Off,
    }
}

pub(crate) fn hear(accounts: Vec<u64>, room: &str, level: Choice) -> act::Hear {
    act::Hear {
        accounts,
        resource: crate::place::resource(room),
        level,
    }
}
