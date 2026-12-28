//! The `huddle` program's contract: the ops it takes, the questions it answers, and what a call and
//! the voice called into it say to each other (the lent room's route, the tracks, the transcript),
//! and what people point at on a shared screen (`pointing`).
//! Each only grows: a reader passes over what it does not know.
mod examples;
pub mod pointing;
pub mod told;
pub mod words;

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use serde::{Deserialize, Serialize};
use store::{PageRequest, PageResponse, PageRows};

pub const PROGRAM: &str = "ducktape-industries/huddle";
pub const VOICE: &str = "ducktape-industries/speech";

pub const MICROPHONES: &str = "mic/";

const LENT: &str = "huddle";

pub const VOICE_LEFT: &str = "huddle.voice.left";

pub fn microphone_track(account: u64) -> String {
    format!("{MICROPHONES}{account}")
}

pub fn voice_track(account: u64) -> String {
    format!("voice/{account}")
}

pub fn words_track(account: u64) -> String {
    format!("words/{account}")
}

/// The call whose room is lent and the thread it is held in, as the route the voice opens at.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lent {
    pub call: String,
    pub channel: String,
    pub thread: Option<u64>,
}

impl Lent {
    pub fn route(&self) -> Vec<String> {
        let mut route = vec![LENT.to_owned(), self.call.clone(), self.channel.clone()];
        route.extend(self.thread.map(|thread| thread.to_string()));
        route
    }

    pub fn read(route: &str) -> Option<Lent> {
        let mut parts = route.split('/').filter(|part| !part.is_empty());
        if parts.next() != Some(LENT) {
            return None;
        }
        Some(Lent {
            call: parts.next()?.to_owned(),
            channel: parts.next()?.to_owned(),
            thread: parts.next().and_then(|thread| thread.parse().ok()),
        })
    }
}

/// The track `account`'s camera publishes into in a call.
pub fn camera_track(account: u64) -> String {
    format!("cam/{account}")
}

pub fn screen_track(account: u64) -> String {
    format!("screen/{account}")
}

/// The track the sound of `account`'s shared screen publishes into.
pub fn sound_track(account: u64) -> String {
    format!("sound/{account}")
}

pub fn point_track(account: u64) -> String {
    format!("point/{account}")
}

/// One call, as `call/<id>` keeps it: `joined` is who is in it, which ops alone move, never the
/// clock. Times are the chain's, in seconds.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Call {
    /// Who started it.
    pub caller: u64,
    pub invited: Vec<Invitee>,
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

    pub fn over(&self) -> bool {
        self.ended.is_some()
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
/// are in it, and since when.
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
    "Live voice and video calls. Use it to ring someone, start a call in a room or place, open one anyone may walk into (StartPublic), ask to come into one you were not asked into (Knock), let people in, or see whether a room has a call on now (InPlace) and who is in it (Call). Calls between people over the node's live tracks: who was rung and when, who joined, declined or knocked, and a grant row for each person in it, so only they hear it and publish their camera and microphone in the call's room. Pictures and voices never touch the chain."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(ends = later, description = "Start call `call` (an id the caller makes up from letters, digits, `-` and `_`, never used before) with the sender in it, ringing each of `invited` for 45 seconds. The sender is in it at once, with their row in the room, and stays in it until they send Leave; each of the others gets theirs when they Join, and hears nothing before. An account that is not there, or is a program's, a resource's or a computer's, is refused by name, and nobody is rung. With no one invited its caller shares its link; the call stays open while anyone is in it. Its end comes once each one it rang joined, declined, did not answer in time or can no longer, and says so of each.", example = examples::start)]
    Start { call: String, invited: Vec<u64> },
    #[tool_op(ends = later, description = "Ask `accounts` into a call the sender is in, each rung from now: one asked before rings again, one who declined is asked again, one in the call already is left as they are. An account that is not there, or is a program's, a resource's or a computer's, is refused by name, and nobody is rung. Its end comes once each one it rang joined, declined, did not answer in time or can no longer, and says so of each.", example = examples::invite)]
    Invite { call: String, accounts: Vec<u64> },
    #[tool_op(ends = at_once, description = "The sender is in the call: one asked in, one who may post now at the place it is held, any account where it is public, or its caller where it is held at no place. They stay in it until they Leave, their last device in it is gone (LeaveFrom from the window it joined from, or LeaveHere, which names none), the caller Ends it or takes them out (TakeOut), or, not asked in, they may no longer post at that place. An app that died says so as it next runs, so its person stays in until then. Sent again by one in it already it changes nothing, and is refused only once the call has ended. One the caller took out is refused saying so, until someone in the call asks them in again.", example = examples::join)]
    Join { call: String },
    #[tool_op(ends = at_once, description = "The sender is out of the call, their row taken back; the last one out ends it, and every row goes. A sender who was knocking, not in it, withdraws their knock; let in already, they decline. Out of it already, or the call over, nothing changes. Answers in words that the sender is out and who is still in it.", returns = String, example = examples::leave)]
    Leave { call: String },
    #[tool_op(ends = at_once, description = "The sender, asked in, says no: their ring stops, their row goes. Said already, taken out of it or the call over, nothing changes; one in the call already, from another device, is refused and leaves it instead.", example = examples::decline)]
    Decline { call: String },
    #[tool_op(ends = at_once, description = "The caller ends the call for everyone: every row goes. Ended already, nothing changes.", example = examples::end)]
    End { call: String },
    #[tool_op(ends = later, description = "The sender, not asked into a call that has not ended, asks to join it: their knock waits 60 seconds for someone in the call to answer. Knocked again, it waits anew. Its end says whether someone let the sender in, someone turned them away or nobody answered.", example = examples::knock)]
    Knock { call: String },
    #[tool_op(ends = at_once, description = "Someone in the call lets `account`, whose knock waits, in: they are asked in as an invite asks, but not rung (they asked), and have 600 seconds to join. Let in, asked in or in the call already, nothing changes; turned away by someone else first, it is refused naming who, until they knock again. One who is not at the door is refused, naming who waits there.", example = examples::admit)]
    Admit { call: String, account: u64 },
    #[tool_op(ends = at_once, description = "Someone in the call turns `account`'s waiting knock away. Run out or turned away already, nothing changes; let in by someone else first, it is refused naming who. One who is not at the door, their knock taken back among them, is refused, naming who waits there.", example = examples::turn_away)]
    TurnAway { call: String, account: u64 },
    #[tool_op(ends = at_once, description = "Start call `call` for anyone on the network, as a public room titled `title`: this one op starts it, with the sender in it, so send no Start before it. Any account joins it unasked, and it is listed while someone is in it. `call` is an id as Start takes it.", example = examples::start_public)]
    StartPublic { call: String, title: Option<String> },
    #[tool_op(ends = later, description = "Start call `call` as Start does, held at `place`: a chat channel the sender may post in, or a thread there. Whoever may post there joins it unasked, and is out of it when they no longer may, unless they were asked in. One call is live at a place at a time; once it ends the place takes the next. Its end comes once each one it rang joined, declined, did not answer in time or can no longer, and says so of each.", example = examples::start_in)]
    StartIn {
        call: String,
        place: Place,
        invited: Vec<u64>,
    },
    #[tool_op(ends = at_once, description = "End what was asked of `account` at call `call` at block `height`, `asking` (a ring, a knock or a let in), when its 45, 60 or 600 seconds are out, unless something ended it first. This program's own scheduled run alone, which the op that asked books.", example = examples::run_out)]
    RunOut {
        call: String,
        account: u64,
        asking: Asking,
        height: u64,
    },
    #[tool_op(ends = at_once, description = "The sender is in the call as Join puts them, and speaks and hears in it through `node` alone: the key of the node their app is connected to. A node they signed in at some other time then does neither for them in this call. Sent again from another node, that one is named too; Leave forgets them all.", example = examples::join_through)]
    JoinThrough { call: String, node: [u8; 32] } = 14,
    #[tool_op(ends = at_once, description = "The call's caller takes `account` out of it, in it or only asked in: their row and what was asked of them go, and they join again only once someone in the call asks them in or lets their knock in. One who has just left stays out the same way. Refused for the caller themselves, who leaves or ends it.", example = examples::take_out)]
    TakeOut { call: String, account: u64 },
    #[tool_op(ends = at_once, description = "From the subscriptions role alone: an activity announced at the conversation of a room a call is held in, which huddle subscribes to while one is. Where conversations announces that who may post there may have changed (kind access), whoever is in a call held there without having been asked in, and may no longer post there, is taken out of it; any other activity changes nothing.", example = examples::announced)]
    Announced(subscriptions_contract::Announcement),
    #[tool_op(ends = at_once, description = "The device whose key signs this is out of the call: as Leave where no other device of the sender's joined it and has not left it so, and nothing for the others where one did. For a device that goes without its person saying they leave: a window closed, an app that quit or died.", example = examples::leave_here)]
    LeaveHere { call: String },
    #[tool_op(ends = at_once, description = "The sender is in the call as JoinThrough puts them, from the window `window` of the device whose key signs this: a name the window makes up for itself, of 1 to 64 letters, digits, `-` and `_`. A device is in a call from one window at a time, the one that joined last, so what LeaveFrom says of an earlier one changes nothing. For an app that shows the call in a window that may go without its person saying they leave.", example = examples::join_from)]
    JoinFrom {
        call: String,
        node: [u8; 32],
        window: String,
    },
    #[tool_op(ends = at_once, description = "The window `window` of the device whose key signs this is gone: the device is out of the call as LeaveHere takes it out, unless it joined the call from another window since, or is not in it; then nothing changes. A window's app may say it late, or twice.", example = examples::leave_from)]
    LeaveFrom { call: String, window: String },
}

/// A read. Each variant names the reply that answers it, so a view asks it
/// alone (`host.query(huddle::ask::Mine { .. })`) and gets that reply.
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
#[ask(Contract)]
pub enum Query {
    #[ask(Reply::Call(Option<Call>))]
    #[tool_query(description = "The call `id`, over or not.", example = examples::of_call)]
    Call { id: String },
    #[ask(Reply::Calls(Vec<Listed>))]
    #[tool_query(description = "The calls `account` is in, or asked into and has not declined, that have not ended; newest first, among its 32 newest: CallsOf pages every one.", example = examples::mine)]
    Mine { account: u64 },
    #[ask(Reply::Calls(Vec<Listed>))]
    #[tool_query(description = "The calls ringing `account`, newest first: each from the Start or Invite that asked them until they join or decline, the call ends or its 45 seconds run out. A call that let `account` in at its door does not ring them: they asked. It looks among the account's 32 newest calls: CallsOf pages every one.", example = examples::ringing)]
    Ringing { account: u64 },
    #[ask(Reply::Knocks(Option<Vec<Knocking>>))]
    #[tool_query(description = "Everyone who knocked at call `call` and has not knocked again, withdrawn or joined since, each where their knock stands; null for no such call. It answers every knock kept, answered ones too: AtDoor answers those still waiting, KnockOf one account's.", example = examples::knocks)]
    Knocks { call: String },
    #[ask(Reply::Doors(Vec<Door>))]
    #[tool_query(description = "The knocks waiting at the doors of the calls `account` is in, each call with its knockers; newest call first, among its 32 newest calls: DoorsOf pages every one.", example = examples::doors)]
    Doors { account: u64 },
    #[ask(Reply::Calls(Vec<Listed>))]
    #[tool_query(description = "The calls that let `account` in at their door and that they have not joined, declined, withdrawn from or seen end since, inside 600 seconds of being let in; newest first. Not in Ringing: they asked, so nothing rings them. It looks among the account's 32 newest calls: CallsOf pages every one.", example = examples::let_in)]
    LetIn { account: u64 },
    #[ask(Reply::PublicRooms(PageResponse<PublicRoom>))]
    #[tool_query(description = "The public rooms someone is in, with their title, creator and how many are in each, a page at a time.", example = examples::public_rooms)]
    PublicRooms { page: PageRequest },
    #[ask(Reply::PublicRoom(Option<PublicRoom>))]
    #[tool_query(description = "Public room `id` while someone is in it; null otherwise.", example = examples::public_room)]
    PublicRoom { id: String },
    #[ask(Reply::Placed(Option<Placed>))]
    #[tool_query(description = "The call live at `place` (a chat channel, or a thread there): its id, caller, how many are in it and when it started; null for none. Who they are, Call names by that id.", example = examples::in_place)]
    InPlace { place: Place },
    #[ask(Reply::LiveChannels(Vec<String>))]
    #[tool_query(description = "Which of `channels` hold a live call in the channel itself, not in a thread, in the order asked.", example = examples::in_channels)]
    InChannels { channels: Vec<String> },
    #[ask(Reply::HeldAt(Option<Place>))]
    #[tool_query(description = "Where call `call` is held; null for one held at no place.", example = examples::held_at)]
    HeldAt { call: String },
    #[ask(Reply::LinkPreviews(Labels))]
    #[tool_query(description = "A label for each link path [\"call\", id], as chat shows a link: live with how many are in it, or ended with how long it ran.", example = examples::link_previews)]
    LinkPreviews(::store::labels::LinkPreviews),
    #[ask(Reply::Discussable(Option<conversations_contract::Access>))]
    #[tool_query(description = "For conversations: always null, since nothing of huddle's is a place people post at.", example = examples::discussable)]
    Discussable { kind: String, id: String },
    #[ask(Reply::Label(Option<conversations_contract::Label>))]
    #[tool_query(description = "For conversations: what is asked of an account at a call (kind ask, id <call>:<account>) as a notice names it, and the call's link path, [\"call\", <call>]; null once the ask ended.", example = examples::label)]
    Label { kind: String, id: String },
    #[ask(Reply::Words(Option<Box<notifications_contract::Words>>))]
    #[tool_query(description = "For the notifications role alone, which hands it on to the one a notice concerns: the words of the notice change names, as this program reported it (a ring, a knock or a letting in: who it is and the call it opens, and for a ring the link that leaves it); null where it words none.", example = examples::words)]
    Words {
        change: Box<notifications_contract::Reported>,
    },
    #[ask(Reply::LinkProgress(::store::progress::Progresses))]
    #[tool_query(description = "How each call a link path [\"call\", id] names is going: its room's title or Huddle, its caller, the names of who is in it, since when it runs, and that it ended; null for no such call. What a card outside the app shows, and, where one link alone is asked, how it looks in each size there (drawn). huddle announces at the call's own address whoever comes in or goes out, and its end. An omitted limit returns one reference.", example = examples::link_progress)]
    LinkProgress(::store::progress::LinkProgress),
    #[ask(Reply::CallsOf(PageRows<Listed>))]
    #[tool_query(description = "The calls of `account` that are `which` (open: it is in or asked into, not declined and not ended; ringing: ring it now; let_in: let it in at their door and wait for it), newest first, a page at a time. A page looks through that many of its open calls, so it may hold fewer than its limit, or none, and still have next.", example = examples::calls_of)]
    CallsOf {
        account: u64,
        which: Which,
        page: PageRequest,
    },
    #[ask(Reply::DoorsOf(PageRows<Door>))]
    #[tool_query(description = "The knocks waiting at the doors of the calls `account` is in, each call with its knockers, newest call first, a page at a time. A page looks through that many of its open calls, so it may hold fewer than its limit, or none, and still have next.", example = examples::doors_of)]
    DoorsOf { account: u64, page: PageRequest },
    #[ask(Reply::AtDoor(Vec<Knocker>))]
    #[tool_query(description = "Who waits at the door of call `call` now; none for a call that ended or never was. At most as many wait as a call holds.", example = examples::at_door)]
    AtDoor { call: String },
    #[ask(Reply::KnockOf(Option<Standing>))]
    #[tool_query(description = "Where the knock of `account` at call `call` stands; null for one who has not knocked, or withdrew it, or joined since.", example = examples::knock_of)]
    KnockOf { call: String, account: u64 },
}

/// Which of an account's calls a list holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Which {
    Open,
    Ringing,
    LetIn,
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
    Discussable(Option<conversations_contract::Access>),
    Label(Option<conversations_contract::Label>),
    Words(Option<Box<notifications_contract::Words>>),
    LinkProgress(::store::progress::Progresses),
    CallsOf(PageRows<Listed>),
    DoorsOf(PageRows<Door>),
    AtDoor(Vec<Knocker>),
    KnockOf(Option<Standing>),
}

/// A call's door as someone in it reads it: the call, and the knocks waiting at it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Door {
    pub call: String,
    pub waiting: Vec<Knocker>,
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
            "RunOut",
            "-",
            "-",
            "JoinThrough",
            "TakeOut",
            "Announced",
            "LeaveHere",
            "JoinFrom",
            "LeaveFrom"
        ]
    );
}

pub struct Contract;

impl ::program::Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const RETURNS: &'static [::program::schema::Return] =
        <Op as ::program::tools::Described>::RETURNS;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lent_room_reads_back_from_its_route_whatever_a_later_huddle_adds() {
        for thread in [None, Some(40)] {
            let lent = Lent {
                call: "call-1".into(),
                channel: "team".into(),
                thread,
            };
            let route = lent.route().join("/");
            assert_eq!(Lent::read(&route), Some(lent.clone()));
            assert_eq!(Lent::read(&format!("{route}/lang=ko")), Some(lent));
        }
        assert_eq!(Lent::read("huddle/call-1"), None);
        assert_eq!(Lent::read("dm-7-18"), None);
    }
}
