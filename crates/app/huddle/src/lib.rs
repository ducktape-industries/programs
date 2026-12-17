//! The `huddle` program: calls between people over the node's live tracks.
//! A call is a room of this program, named by an id its caller mints; the
//! program keeps who was rung and when, who joined and who declined, and
//! writes one grant row for each person asked in, so only they publish in
//! the room, each their own camera and microphone, and hear everyone.
//! Pictures and voices never touch the chain: the hosts publish and play
//! them through the node, from the pieces the view places. The layout, in
//! reading order:
//!
//! - `lib.rs` (here): the types on the wire, all borsh, a call's clock
//!   ([`Call::over`]), and [`describe()`]
//! - `state.rs`: the tables, among them the door's: who knocks at a call
//!   (an account with its link that was not asked in), how long a call
//!   waits for knocks, and what stands asked of each person until it ends
//! - `program.rs`: [`Huddle`], the program (its name and types, which a
//!   view names it by) and its dispatch: one match over every op and one
//!   over every query
//! - `rules.rs`: what each op checks and writes
//! - `queries.rs`: one function per question
//! - `tests.rs`: the program natively over `::program::MockHost`
mod examples;
mod program;
mod queries;
mod rules;
pub mod state;
#[cfg(test)]
mod tests;

pub use program::Huddle;

use ::program::Env;
use ::program::live::Grant;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::{PageRequest, PageResponse};

pub const PROGRAM: &str = "ducktape-industries/huddle";

pub const RING_BLOCKS: u64 = 45;

pub const KNOCK_BLOCKS: u64 = 60;

pub const LET_IN_BLOCKS: u64 = 600;

/// How long a call with fewer than two in it waits for knocks, in seconds,
/// from its start, its last knock, its last Join and a Leave that leaves
/// someone in it: ten minutes. A view in the call sends Join again well
/// inside it, so one unheard this long keeps the call live no more, and a
/// call is over this long after its people are gone without a Leave.
pub const WAIT_SECONDS: u64 = 600;

/// The most people a call holds, its caller among them.
pub const MAX_PEOPLE: usize = 16;

/// The longest call id, in bytes.
pub const MAX_CALL_ID: usize = 64;

/// The track `account`'s camera publishes into in a call.
pub fn camera_track(account: u64) -> String {
    format!("cam/{account}")
}

/// The start of every microphone's track: what a voice called into a call
/// hears.
pub const MICROPHONES: &str = "mic/";

/// The track `account`'s microphone publishes into in a call: while it is
/// up, they are in the call (muted, it stays up and sends nothing).
pub fn microphone_track(account: u64) -> String {
    format!("{MICROPHONES}{account}")
}

pub fn screen_track(account: u64) -> String {
    format!("screen/{account}")
}

/// The track the sound of `account`'s shared screen publishes into.
pub fn sound_track(account: u64) -> String {
    format!("sound/{account}")
}

/// The track a voice `account` called into the call speaks on, which
/// `account`'s host publishes.
pub fn voice_track(account: u64) -> String {
    format!("voice/{account}")
}

pub fn words_track(account: u64) -> String {
    format!("words/{account}")
}

/// The row each person asked into a call has in its room: they publish
/// their own camera, microphone, shared screen and its sound, and the voice
/// they called in and its transcript, under their number
/// (`{account}`), so no one speaks as another, and hear every track.
pub fn seat() -> Grant {
    Grant {
        publish: vec![
            "cam/{account}".into(),
            "mic/{account}".into(),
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

/// One call, as `call/<id>` keeps it. Times are the chain's, in seconds.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Call {
    /// Who started it.
    pub caller: u64,
    pub invited: Vec<Invitee>,
    /// Who is in it, as the program heard: in by `Join` (the caller by
    /// `Start`), out by `Leave`. The room's live tracks say who is there
    /// now; this lags them by a block and never hears a crash, so one
    /// unheard for [`WAIT_SECONDS`] (no `Join` since) keeps the call live
    /// no more.
    pub joined: Vec<u64>,
    /// Who said no.
    pub declined: Vec<u64>,
    pub started: u64,
    /// When the last person left or the caller ended it.
    pub ended: Option<u64>,
}

/// A person asked into a call, and when.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Invitee {
    pub account: u64,
    pub at: u64,
}

impl Call {
    pub fn people(&self) -> impl Iterator<Item = u64> + '_ {
        std::iter::once(self.caller)
            .chain(self.invited.iter().map(|invitee| invitee.account))
            .chain(
                self.joined
                    .iter()
                    .copied()
                    .filter(|account| !self.asked(*account)),
            )
    }

    pub fn asked(&self, account: u64) -> bool {
        if self.caller == account {
            return true;
        }
        self.invited
            .iter()
            .any(|invitee| invitee.account == account)
    }

    pub fn active(
        &self,
        public: bool,
        rung_or_knocking: bool,
        waits_until: Option<u64>,
        present: usize,
        now: u64,
    ) -> bool {
        if public {
            return self.ended.is_none() && present > 0;
        }
        !self.over(rung_or_knocking, waits_until, present, now)
    }

    pub fn over(
        &self,
        rung_or_knocking: bool,
        waits_until: Option<u64>,
        present: usize,
        now: u64,
    ) -> bool {
        let waited_out = waits_until.is_none_or(|until| now >= until);
        let left_alone = present < 2 && !rung_or_knocking && waited_out;
        self.ended.is_some() || left_alone
    }
}

/// One knock at a call's door, as `knock/<call>/<account>` keeps it: when,
/// and what was answered, until the knocker knocks again, withdraws or
/// joins.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Knock {
    pub at: u64,
    pub answer: Option<Answer>,
}

/// What someone in the call answered a knock.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Answer {
    Admitted,
    TurnedAway,
}

/// A knock as a list names it: whose, and the knock.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Knocker {
    pub account: u64,
    pub knock: Knock,
}

/// Where a knock stands at the chain's time, as a list says it so no
/// reader needs the chain's clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Standing {
    /// Unanswered, and standing.
    Waiting,
    /// Unanswered, and run out: the knocker may knock again.
    RanOut,
    Admitted,
    TurnedAway,
}

/// What stands asked between a person and a call until something ends it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Asking {
    /// Rung: asked in by Start or Invite.
    Ring,
    /// Knocking at the door, unanswered.
    Knock,
    /// Let in at the door, not joined yet.
    LetIn,
}

/// An ask as `ask/<call>/<account>` keeps it: what, and the block it was asked at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Ask {
    pub asking: Asking,
    pub height: u64,
}

/// A knock as a reader gets it: whose, and where it stands at the chain's
/// time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Knocking {
    pub account: u64,
    pub standing: Standing,
}

/// A call as a list names it: its id, and the call.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Listed {
    pub id: String,
    pub call: Call,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct PublicRoom {
    pub id: String,
    pub title: Option<String>,
    pub creator: u64,
    pub participants: u64,
}

/// Where a call is held: a chat channel, or the thread under one of its
/// messages, by its root's seq.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Place {
    pub channel: String,
    pub thread: Option<u64>,
}

/// The call live at a place, as a room's header shows it: whose, how many
/// the program heard join, and since when.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Placed {
    pub call: String,
    pub caller: u64,
    pub joined: u64,
    pub started: u64,
}

/// Each link path asked, with its label or `None`, a page at a time.
pub type Labels = ::store::labels::Labels;

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "Calls between people over the node's live tracks: who was rung and when, who joined, declined or knocked, and a grant row for each person asked in, so only they publish their camera and microphone in the call's room. Pictures and voices never touch the chain."
)]
pub enum Op {
    #[tool_op(description = "Start call `call` (an id the caller mints, unused before) with the sender in it, ringing each of `invited` for RING_BLOCKS blocks. Each of them and the sender gets their row in the room. With no one invited the call waits for knocks (WAIT_SECONDS): its caller shares its link.", example = examples::start)]
    Start { call: String, invited: Vec<u64> },
    #[tool_op(description = "Ask `accounts` into a call the sender is in, each rung from now: one asked before rings again, one who declined is asked again, one in the call already is left as they are. A call that is over but not ended (the sender alone, no one rung) rings again.", example = examples::invite)]
    Invite { call: String, accounts: Vec<u64> },
    #[tool_op(description = "The sender is in the call: its caller, one asked in, or one who may post at the place it is held. Sent again it says they are still there, so a view sends it on each `Waiting` its tracks hear and every half WAIT_SECONDS while in the call; one unheard for WAIT_SECONDS keeps it live no more. From one in it already, refused only once the call has ended.", example = examples::join)]
    Join { call: String },
    #[tool_op(description = "The sender is out of the call, their row taken back; the last one out ends it, and every row goes. A sender who was knocking, not in it, withdraws their knock; let in already, they decline.", example = examples::leave)]
    Leave { call: String },
    #[tool_op(description = "The sender, asked in, says no: their ring stops, their row goes.", example = examples::decline)]
    Decline { call: String },
    #[tool_op(description = "The caller ends the call for everyone: every row goes.", example = examples::end)]
    End { call: String },
    #[tool_op(description = "The sender, not asked into a call that is not over, asks to join it: their knock waits KNOCK_BLOCKS blocks for someone in the call to answer. Knocked again, it waits anew.", example = examples::knock)]
    Knock { call: String },
    #[tool_op(description = "Someone in the call lets `account`, whose knock waits, in: they are asked in as an invite asks, their row written, but not rung (they asked), and have LET_IN_BLOCKS blocks to join.", example = examples::admit)]
    Admit { call: String, account: u64 },
    #[tool_op(description = "Someone in the call turns `account`'s waiting knock away.", example = examples::turn_away)]
    TurnAway { call: String, account: u64 },
    #[tool_op(description = "Start call `call` as Start does, as a public room titled `title`: anyone joins it unasked, and it is listed while someone in it is heard.", example = examples::start_public)]
    StartPublic { call: String, title: Option<String> },
    #[tool_op(description = "Start call `call` as Start does, held at `place`: a chat channel the sender may post in, or a thread there. Whoever may post there joins it unasked. One call is live at a place at a time; one that is over leaves the place to the next.", example = examples::start_in)]
    StartIn {
        call: String,
        place: Place,
        invited: Vec<u64>,
    },
    #[tool_op(description = "End what was asked of `account` at call `call` at block `height`, `asking` (a ring, a knock or a let in), when its RING_BLOCKS, KNOCK_BLOCKS or LET_IN_BLOCKS are out, unless something ended it first. This program's own scheduled run alone, which the op that asked books.", example = examples::run_out)]
    RunOut {
        call: String,
        account: u64,
        asking: Asking,
        height: u64,
    },
}

/// A read. Each variant names the reply that answers it, so a view asks it
/// alone (`host.query(huddle::ask::Mine { .. })`) and gets that reply, and
/// the tables it reads, so a view asks again only when a block wrote one.
#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    ::program::Ask,
    ::program::Described,
)]
#[ask(Huddle)]
pub enum Query {
    #[ask(Reply::Call(Option<Call>))]
    #[reads(state::CALLS)]
    #[tool_query(description = "The call `id`, over or not.", example = examples::of_call)]
    Call { id: String },
    #[ask(Reply::Calls(Vec<Listed>))]
    #[reads(
        state::CALLS,
        state::MINE,
        state::KNOCKS,
        state::WAITS,
        state::PUBLIC,
        state::SEEN,
        state::ASKS
    )]
    #[tool_query(description = "The calls `account` is in, or asked into and has not declined, that are not over at the chain's time; newest first.", example = examples::mine)]
    Mine { account: u64 },
    #[ask(Reply::Calls(Vec<Listed>))]
    #[reads(state::CALLS, state::MINE, state::ASKS)]
    #[tool_query(description = "The calls ringing `account`, newest first: each from the Start or Invite that asked them until they join or decline, the call ends or its RING_BLOCKS run out. A call that let `account` in at its door does not ring them: they asked.", example = examples::ringing)]
    Ringing { account: u64 },
    #[ask(Reply::Knocks(Option<Vec<Knocking>>))]
    #[reads(state::CALLS, state::KNOCKS, state::ASKS)]
    #[tool_query(description = "Everyone who knocked at call `call` and has not knocked again, withdrawn or joined since, each where their knock stands; null for no such call.", example = examples::knocks)]
    Knocks { call: String },
    #[ask(Reply::Doors(Vec<Door>))]
    #[reads(state::CALLS, state::MINE, state::KNOCKS, state::ASKS)]
    #[tool_query(description = "The knocks waiting at the doors of the calls `account` is in, each call with its knockers; newest call first.", example = examples::doors)]
    Doors { account: u64 },
    #[ask(Reply::Calls(Vec<Listed>))]
    #[reads(
        state::CALLS,
        state::MINE,
        state::KNOCKS,
        state::WAITS,
        state::PUBLIC,
        state::SEEN,
        state::ASKS
    )]
    #[tool_query(description = "The calls that let `account` in at their door and that they have not joined, declined, withdrawn from or seen go over since, inside LET_IN_BLOCKS of being let in; newest first. Not in Ringing: they asked, so nothing rings them.", example = examples::let_in)]
    LetIn { account: u64 },
    #[ask(Reply::PublicRooms(PageResponse<PublicRoom>))]
    #[reads(
        state::PUBLIC,
        state::CALLS,
        state::WAITS,
        state::KNOCKS,
        state::SEEN,
        state::ASKS
    )]
    #[tool_query(description = "The public rooms someone in is heard in, with their title, creator and how many are heard, a page at a time.", example = examples::public_rooms)]
    PublicRooms { page: PageRequest },
    #[ask(Reply::PublicRoom(Option<PublicRoom>))]
    #[reads(
        state::PUBLIC,
        state::CALLS,
        state::WAITS,
        state::KNOCKS,
        state::SEEN,
        state::ASKS
    )]
    #[tool_query(description = "Public room `id` while someone in it is heard; null otherwise.", example = examples::public_room)]
    PublicRoom { id: String },
    #[ask(Reply::Placed(Option<Placed>))]
    #[reads(
        state::HERE,
        state::CALLS,
        state::KNOCKS,
        state::WAITS,
        state::PUBLIC,
        state::SEEN,
        state::ASKS
    )]
    #[tool_query(description = "The call live at `place` (a chat channel, or a thread there) at the chain's time: its id, caller, how many are heard in it and when it started; null for none.", example = examples::in_place)]
    InPlace { place: Place },
    #[ask(Reply::LiveChannels(Vec<String>))]
    #[reads(
        state::HERE,
        state::CALLS,
        state::KNOCKS,
        state::WAITS,
        state::PUBLIC,
        state::SEEN,
        state::ASKS
    )]
    #[tool_query(description = "Which of `channels` hold a live call in the channel itself, not in a thread, in the order asked.", example = examples::in_channels)]
    InChannels { channels: Vec<String> },
    #[ask(Reply::HeldAt(Option<Place>))]
    #[reads(state::PLACES)]
    #[tool_query(description = "Where call `call` is held; null for one held at no place.", example = examples::held_at)]
    HeldAt { call: String },
    #[ask(Reply::LinkPreviews(Labels))]
    #[reads(
        state::CALLS,
        state::KNOCKS,
        state::WAITS,
        state::PUBLIC,
        state::SEEN,
        state::ASKS
    )]
    #[tool_query(description = "A label for each link path [\"call\", id], as chat shows a link: live with how many are heard in it, or ended with how long it ran.", example = examples::link_previews)]
    LinkPreviews(::store::labels::LinkPreviews),
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Call(Option<Call>),
    Calls(Vec<Listed>),
    Knocks(Option<Vec<Knocking>>),
    Doors(Vec<Door>),
    PublicRooms(PageResponse<PublicRoom>),
    PublicRoom(Option<PublicRoom>),
    Placed(Option<Placed>),
    LiveChannels(Vec<String>),
    HeldAt(Option<Place>),
    LinkPreviews(Labels),
}

/// A call's door as someone in it reads it: the call, and the knocks waiting at it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Door {
    pub call: String,
    pub waiting: Vec<Knocker>,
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
        Op::Leave { call } => (
            "Leave a call".to_owned(),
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
    };
    describe::Description { title, fields }
}

/// Old op bytes are described with the current code (`describe`): the op
/// enum only grows at its end. Append a new variant here; never reorder.
#[test]
fn op_variants_only_append() {
    assert_eq!(
        describe::variants::<Op>(),
        [
            "Start",
            "Invite",
            "Join",
            "Leave",
            "Decline",
            "End",
            "Knock",
            "Admit",
            "TurnAway",
            "StartPublic",
            "StartIn",
            "RunOut"
        ]
    );
}
