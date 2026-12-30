//! Whether code on a computer can follow what a program answers (`crates/traits/followed`): the answer names
//! the rows it was read from, and whatever makes it another writes one of them.
use std::fmt::Debug;

use borsh::BorshSerialize;
use program::followed::{Answered, NAME, Query, Rows, answered_in};
use program::implements::Called;
use program::{Env, MockHost, Program, Range};

/// What `P` answers in `env`, with the rows it was read from. Panics where nobody could follow it.
#[track_caller]
pub fn followed<P: Program>(host: &MockHost, env: &Env, query: &P::Query) -> (Answered, Vec<Rows>)
where
    P::Query: BorshSerialize + Debug,
{
    let of = abi::encode(query);
    let asked = Called::sealed(NAME, &Query::Ask { of });
    if let Err(refused) = program::query::<P>(&host.query(env.clone()), &asked) {
        panic!("{} is not asked by the trait {NAME}: {refused}", P::NAME);
    }
    let answered = answered_in(&host.take_response()).expect("the trait's own reply reads");
    match answered.from.clone() {
        Ok(rows) => (answered, rows),
        Err(why) => panic!("nobody can follow {query:?} of {}: {why}", P::NAME),
    }
}

/// Holds that `change` makes the answer another, and writes a row that whoever follows the question follows.
#[track_caller]
pub fn heard_to_change<P: Program>(
    host: &MockHost,
    env: &Env,
    query: &P::Query,
    change: impl FnOnce(),
) where
    P::Query: BorshSerialize + Debug,
{
    let (before, from) = followed::<P>(host, env, query);
    let kept = own(host, env, &from);
    change();
    let (now, _) = followed::<P>(host, env, query);
    assert_ne!(
        before.answer, now.answer,
        "what happened changes nothing of {query:?}"
    );
    assert_ne!(
        kept,
        own(host, env, &from),
        "{} answers {query:?} otherwise, and whoever follows it hears nothing",
        P::NAME
    );
}

/// The program's own rows among those an answer was read from.
fn own(host: &MockHost, env: &Env, from: &[Rows]) -> Vec<(Vec<u8>, Vec<u8>)> {
    let ctx = host.query(env.clone());
    let own = from.iter().filter(|rows| rows.program == env.program);
    let ranges = own.flat_map(|rows| rows.under.iter().map(Range::prefix));
    let entries = ranges.flat_map(|range| ctx.scan(range));
    entries.map(|entry| (entry.key, entry.value)).collect()
}
