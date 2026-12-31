//! The network's calendar: when people meet, when agents work, what has to be done by when, and what takes
//! place. `made` makes an event and changes what it says, `seated` who is in it, `moving` when it takes
//! place, `rules` what each of them has to leave it as; `times` reads the patterns it takes place by, `filed`
//! keeps it where a question finds it, `due` does what a moment brings, `ended` says when a time is over,
//! `talked` is the talk about one time and where an agent is asked, `telling` who hears of all that, `notices` in which words; `queries`, `days`,
//! `shown`, `free` and `joined` answer, `listed` what other programs keep with a date, `links` what an event
//! is about, `accounts` who may be in it, and `keys` what a private one is encrypted under.
mod accounts;
mod by_trait;
mod days;
mod due;
mod ended;
mod filed;
mod free;
mod joined;
mod keys;
mod links;
mod listed;
mod made;
mod moving;
mod notices;
mod on;
mod program;
mod queries;
mod rules;
mod said;
mod seated;
mod shown;
pub mod state;
mod talked;
mod telling;
#[cfg(test)]
mod tests;
mod times;

pub use calendar_contract::*;
pub use program::{Calendar, describe};
