//! The `huddle` program: calls between people over the node's live tracks.
//! A call is a room of this program, named by an id its caller mints; the
//! program keeps who was rung and when, who joined and who declined, and
//! writes one grant row for each person in it, so only they publish in
//! the room, each their own camera, microphone and pointer, and hear everyone.
//! Pictures and voices never touch the chain: the hosts publish and play
//! them through the node, from the pieces the view places. The layout, in
//! reading order:
//!
//! - `lib.rs` (here): the types on the wire, all borsh, and [`describe()`]
//! - `state.rs`: the tables, among them the door's: who knocks at a call
//!   (an account with its link that was not asked in) and what stands
//!   asked of each person until it ends
//! - `program.rs`: [`Huddle`], the program (its name and types, which a
//!   view names it by) and its dispatch: one match over every op and one
//!   over every query
//! - `rules.rs`: what each op checks and writes
//! - `places.rs`: the thing a call is held at, who may be there and what it is called
//! - `heard.rs`: what huddle hears of that thing
//! - `upgrade.rs`: the rows earlier builds kept, brought to what this one reads
//! - `queries.rs`: one function per question
//! - `tests.rs`: the program natively over `::program::MockHost`
mod by_trait;
mod heard;
mod places;
mod program;
mod queries;
mod rules;
pub mod state;
#[cfg(test)]
mod tests;
pub mod told;
mod upgrade;

use ::program::Env;
use ::program::live::Grant;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use huddle_contract::*;
pub use program::Huddle;

pub const RING_MS: u64 = 45 * 1000;

pub const KNOCK_MS: u64 = 60 * 1000;

pub const LET_IN_MS: u64 = 600 * 1000;

/// The most people a call holds: those in it and those rung or let in who may still come.
pub const MAX_PEOPLE: usize = 16;

/// The longest call id, in bytes.
pub const MAX_CALL_ID: usize = 64;

pub fn seat() -> Grant {
    Grant {
        publish: vec![
            "cam/{account}".into(),
            "mic/{account}".into(),
            "point/{account}".into(),
            "screen/{account}".into(),
            "sound/{account}".into(),
            "voice/{account}".into(),
            "words/{account}".into(),
        ],
        subscribe: vec!["*".into()],
    }
}

/// The chain's time in seconds, which is what a call keeps: the kernel's
/// block time is in milliseconds, and a notice's `until` is in seconds.
pub fn seconds(env: &Env) -> u64 {
    env.time / 1000
}

/// An ask as `ask/<call>/<account>` keeps it: what, and the block it was asked at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Ask {
    pub asking: Asking,
    pub height: u64,
}

/// An op as a person reads it: a title and its fields. The source of the
/// `ducktape.describe` module this program ships (`make wasm-programs`).
pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let accounts =
        |accounts: &[u64]| Value::List(accounts.iter().copied().map(Value::Account).collect());
    let (title, fields) = match op {
        Op::StartPublic { call, title } => (
            "Start a public Huddle".to_owned(),
            vec![
                field("call", Value::text(call)),
                field("title", Value::text(title.as_deref().unwrap_or_default())),
            ],
        ),
        Op::StartIn {
            call,
            place,
            invited,
        } => {
            let mut fields = vec![
                field("call", Value::text(call)),
                field("channel", Value::text(place.channel.clone())),
            ];
            if let Some(thread) = place.thread {
                fields.push(field("thread", Value::count(thread)));
            }
            fields.push(field("calling", accounts(invited)));
            ("Start a huddle in a room".to_owned(), fields)
        }
        Op::StartAt { call, at, invited } => (
            "Start a huddle on something".to_owned(),
            vec![
                field("call", Value::text(call)),
                field(
                    "at",
                    Value::text(messaging_trait::link::path(at, None).join("/")),
                ),
                field("calling", accounts(invited)),
            ],
        ),
        Op::Start { call, invited } => (
            "Call people".to_owned(),
            vec![
                field("call", Value::text(call)),
                field("calling", accounts(invited)),
            ],
        ),
        Op::Invite {
            call,
            accounts: asked,
        } => (
            "Ask people into a call".to_owned(),
            vec![
                field("call", Value::text(call)),
                field("asking", accounts(asked)),
            ],
        ),
        Op::Join { call } => (
            "Join a call".to_owned(),
            vec![field("call", Value::text(call))],
        ),
        Op::JoinThrough { call, node } | Op::JoinFrom { call, node, .. } => (
            "Join a call".to_owned(),
            vec![
                field("call", Value::text(call)),
                field("through the computer", Value::Key(node.to_vec())),
            ],
        ),
        Op::Leave { call } => (
            "Leave a call".to_owned(),
            vec![field("call", Value::text(call))],
        ),
        Op::LeaveHere { call } | Op::LeaveFrom { call, .. } => (
            "Leave a call on this device".to_owned(),
            vec![field("call", Value::text(call))],
        ),
        Op::Decline { call } => (
            "Decline a call".to_owned(),
            vec![field("call", Value::text(call))],
        ),
        Op::End { call } => (
            "End a call for everyone".to_owned(),
            vec![field("call", Value::text(call))],
        ),
        Op::Knock { call } => (
            "Ask to join a call".to_owned(),
            vec![field("call", Value::text(call))],
        ),
        Op::Admit { call, account } => (
            "Let someone into a call".to_owned(),
            vec![
                field("call", Value::text(call)),
                field("letting in", Value::Account(*account)),
            ],
        ),
        Op::TurnAway { call, account } => (
            "Turn someone away from a call".to_owned(),
            vec![
                field("call", Value::text(call)),
                field("turning away", Value::Account(*account)),
            ],
        ),
        Op::RunOut { call, account, .. } => (
            "Run out what was asked at a call".to_owned(),
            vec![
                field("call", Value::text(call)),
                field("of", Value::Account(*account)),
            ],
        ),
        Op::TakeOut { call, account } => (
            "Take someone out of a call".to_owned(),
            vec![
                field("call", Value::text(call)),
                field("taking out", Value::Account(*account)),
            ],
        ),
        Op::Announced(activity) => (
            "Hear what happened where a call is held".to_owned(),
            vec![field("what", Value::text(activity.text.clone()))],
        ),
        Op::CarryOn => ("Move the older rows of calls".to_owned(), Vec::new()),
    };
    describe::Description { title, fields }
}
