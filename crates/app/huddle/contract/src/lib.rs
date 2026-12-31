//! The `huddle` program's contract: the ops it takes, the questions it answers, and what a call and
//! the voice called into it say to each other (the lent room's route, the tracks, the transcript),
//! and what people point at on a shared screen (`pointing`).
//! Each only grows: a reader passes over what it does not know.
mod examples;
pub mod pointing;
pub mod told;

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use resource_trait::{Address, Label};
use store::{PageRequest, PageResponse, PageRows};

pub const PROGRAM: &str = "ducktape-industries/huddle";

pub const MICROPHONES: &str = "mic/";
const SCREEN_SOUNDS: &str = "sound/";
const AGENT_VOICES: &str = "voice/";

/// How the name of every track that is heard in a call starts.
pub const HEARD: [&str; 3] = [MICROPHONES, SCREEN_SOUNDS, AGENT_VOICES];

/// The tracks of `account` that the others in a call hear, one for each of [`HEARD`].
pub fn heard_tracks(account: u64) -> [String; 3] {
    HEARD.map(|start| format!("{start}{account}"))
}

pub fn microphone_track(account: u64) -> String {
    format!("{MICROPHONES}{account}")
}

pub fn voice_track(account: u64) -> String {
    format!("{AGENT_VOICES}{account}")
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
    format!("{SCREEN_SOUNDS}{account}")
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

/// A room a call is held in, by its id with whichever program keeps the rooms (the role `rooms`), or the
/// thread under one of its messages, by its root's seq.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Place {
    pub channel: String,
    pub thread: Option<u64>,
}

impl Place {
    /// The path of this program's screen that joins the call held there, or starts one.
    pub fn path(&self) -> Vec<String> {
        let mut path = vec!["place".to_owned(), self.channel.clone()];
        path.extend(self.thread.map(|thread| thread.to_string()));
        path
    }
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

/// Something a call is held at, or can be: a room, a page, a task, whatever a program keeps for people to
/// look at together.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct There {
    pub at: Address,
    /// The same as StartIn names it, where it is a room or a thread in one.
    pub place: Option<Place>,
    /// What it is called, and the rest of its program's link that opens it: none for whoever may not read it.
    pub label: Option<Label>,
    /// The call on there now.
    pub on: Option<Placed>,
    /// Whether whoever asks comes into that call with no knock, or may start one where none is on.
    pub lets_in: bool,
}

/// Each link path asked, with its label or `None`, a page at a time.
pub type Labels = ::store::labels::Labels;

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "Voice and video calls between people, in the app. Use it when somebody has to talk with somebody now: ring them, put people in a call with each other, start one in a room or on the page, the task or whatever else they are looking at, open one anyone may walk into, or see who is talking and where (OnAt, InPlace, Call). An agent can start and end a call and read who is in it, but hears and says nothing in one: a person who wants to talk with an agent by voice wants speech. Nothing said in a call is kept. The guide's ## Put people in a call has the order that works."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(ends = later, description = "Call people: each of `invited` is rung for 45 seconds, phones too. The sender is in the call at once and until they send Leave, an agent as well; each of the others comes in by answering. `call` is an id you make up, of letters, digits, `-` and `_`, never used before. With nobody invited it is a call whose link you share. Refused by name for a number nobody has, a program's, a resource's or a computer's, and then nobody is rung; whoever blocks the sender is passed over. Its end comes once each one rung joined, declined, or did not answer, and says so of each; Call says who did so far. To let two people talk without you, see the guide's ## Put people in a call.", example = examples::start)]
    Start { call: String, invited: Vec<u64> },
    #[tool_op(ends = later, description = "Ring more people into a call you are in, for 45 seconds each. Someone who declined or did not answer is rung again; someone in it already is left alone. Refused by name as Start does. Its end comes as Start's does.", example = examples::invite)]
    Invite { call: String, accounts: Vec<u64> },
    #[tool_op(ends = at_once, description = "Come into a call: one you were asked into, one held where you may post, a public one, or your own. You stay in it until you Leave, the caller ends it or takes you out. In it already, nothing changes. Refused where nobody asked you in: Knock. An app sends JoinFrom instead.", example = examples::join)]
    Join { call: String },
    #[tool_op(ends = at_once, description = "Be out of a call yourself, on every device. The last one out ends it for everybody it still rings, so an agent that called two people together leaves once one of them is in. One who was knocking takes the knock back. Out of it already, nothing changes. Answers who is still in it.", returns = String, example = examples::leave)]
    Leave { call: String },
    #[tool_op(ends = at_once, description = "Say no to a call you were asked into: it stops ringing on all your devices. Said already, or the call over, nothing changes. Refused once you are in it: Leave.", example = examples::decline)]
    Decline { call: String },
    #[tool_op(ends = at_once, description = "End a call you started, for everyone in it. Refused for anyone else, who may Leave. Over already, nothing changes.", example = examples::end)]
    End { call: String },
    #[tool_op(ends = later, description = "Ask to come into a call nobody asked you into. Everyone in it is told and has 60 seconds to answer; knock again and it waits anew. Its end says who let you in, who turned you away, or that nobody answered; KnockOf says how it stands.", example = examples::knock)]
    Knock { call: String },
    #[tool_op(ends = at_once, description = "From someone in the call: let in the account that knocks. They have 10 minutes to Join. Refused naming who waits there where that account is not at the door, and naming who turned it away first.", example = examples::admit)]
    Admit { call: String, account: u64 },
    #[tool_op(ends = at_once, description = "From someone in the call: turn away the account that knocks. Refused naming who let it in first, and for an account not at the door.", example = examples::turn_away)]
    TurnAway { call: String, account: u64 },
    #[tool_op(ends = at_once, description = "Open a room anyone on the network can walk into, with a title, for office hours or a call whose people you can't name yet. It rings nobody and is listed while somebody is in it, the sender being the first. `call` as in Start. This one op starts it, with no Start before it.", example = examples::start_public)]
    StartPublic { call: String, title: Option<String> },
    #[tool_op(ends = later, description = "Start a call held at a room or one of its threads, which everyone who may post there can walk into, rung or not. `invited` may be empty, so that the room shows the call and no phone rings. Else as Start. A place has one call at a time: refused while one is on, which InPlace answers, to be joined instead. Who may no longer post there is out of it, unless somebody in the call asked them in.", example = examples::start_in)]
    StartIn {
        call: String,
        place: Place,
        invited: Vec<u64>,
    },
    #[tool_op(ends = at_once, description = "From this program's own booked run alone: the time a ring, a knock or a let in had is over.", example = examples::run_out)]
    RunOut {
        call: String,
        account: u64,
        asking: Asking,
        height: u64,
    },
    #[tool_op(ends = at_once, description = "From an app: Join, and be heard only through `node`, the key of the node this app is connected to. Sent again as it moves to another. Apps from before JoinFrom send it.", example = examples::join_through)]
    JoinThrough { call: String, node: [u8; 32] } = 14,
    #[tool_op(ends = at_once, description = "From the call's caller: put somebody out, in it or only asked. They come back only once somebody in the call asks them in again or answers their knock. Refused for the caller themselves, who leaves or ends it.", example = examples::take_out)]
    TakeOut { call: String, account: u64 },
    #[tool_op(ends = at_once, description = "From the subscriptions role alone: who may post in a room a call is held in may have changed, so whoever is in it by that right alone and has lost it is out.", example = examples::announced)]
    Announced(subscriber_trait::Announcement),
    #[tool_op(ends = at_once, description = "From an app: this device is out of the call, and its person too where no other device of theirs is in it. For a device that goes without its person saying they leave.", example = examples::leave_here)]
    LeaveHere { call: String },
    #[tool_op(ends = at_once, description = "From an app: Join through `node`, from the window named `window`, a name it makes up of 1 to 64 letters, digits, `-` and `_`. A device is in a call from the window that joined last, so what an earlier one says as it closes changes nothing.", example = examples::join_from)]
    JoinFrom {
        call: String,
        node: [u8; 32],
        window: String,
    },
    #[tool_op(ends = at_once, description = "From an app, late or twice if need be: this window is gone. Its device is out of the call, unless it came in by another window since.", example = examples::leave_from)]
    LeaveFrom { call: String, window: String },
    #[tool_op(ends = later, description = "Start a call held at something people here look at together, whichever program keeps it: a page, a task, an order in somebody's own app. `at` is its address, the program's id, the kind and the id, and `anchor` empty for the whole of it. Everyone who may post there walks in, rung or not, and whoever has it open sees the call on it. Leave `invited` empty and no phone rings. Else as StartIn, which is this for a room: one call at a time, refused while one is on, which OnAt answers. Once nobody may post there any more, as when a task is done, those in the call stay.", example = examples::start_at)]
    StartAt {
        call: String,
        at: Address,
        invited: Vec<u64>,
    } = 20,
    #[tool_op(ends = at_once, description = "For huddle itself after an upgrade: the next page of moving older rows. Nobody has to send it.")]
    CarryOn,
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
    #[tool_query(description = "One call by its id: who started it, who was asked, who is in it and who declined, when it began and ended. Null for none.", example = examples::of_call)]
    Call { id: String },
    #[ask(Reply::Calls(Vec<Listed>))]
    #[tool_query(description = "As CallsOf with open, among the account's 32 newest calls only.", example = examples::mine)]
    Mine { account: u64 },
    #[ask(Reply::Calls(Vec<Listed>))]
    #[tool_query(description = "As CallsOf with ringing, among the account's 32 newest calls only.", example = examples::ringing)]
    Ringing { account: u64 },
    #[ask(Reply::Knocks(Option<Vec<Knocking>>))]
    #[tool_query(description = "Every knock at a call still kept, answered ones too. AtDoor answers those that wait.", example = examples::knocks)]
    Knocks { call: String },
    #[ask(Reply::Doors(Vec<Door>))]
    #[tool_query(description = "As DoorsOf, among the account's 32 newest calls only.", example = examples::doors)]
    Doors { account: u64 },
    #[ask(Reply::Calls(Vec<Listed>))]
    #[tool_query(description = "As CallsOf with let_in, among the account's 32 newest calls only.", example = examples::let_in)]
    LetIn { account: u64 },
    #[ask(Reply::PublicRooms(PageResponse<PublicRoom>))]
    #[tool_query(description = "The public rooms somebody is in now, with title, who opened it and how many are there, a page at a time.", example = examples::public_rooms)]
    PublicRooms { page: PageRequest },
    #[ask(Reply::PublicRoom(Option<PublicRoom>))]
    #[tool_query(description = "One public room while somebody is in it; null else.", example = examples::public_room)]
    PublicRoom { id: String },
    #[ask(Reply::Placed(Option<Placed>))]
    #[tool_query(description = "The call on now in a room, or in one of its threads: its id, who started it, how many are in it, since when; null for none. Call names them. Ask it before StartIn.", example = examples::in_place)]
    InPlace { place: Place },
    #[ask(Reply::LiveChannels(Vec<String>))]
    #[tool_query(description = "Which of these rooms have a call on now, threads aside.", example = examples::in_channels)]
    InChannels { channels: Vec<String> },
    #[ask(Reply::HeldAt(Option<Place>))]
    #[tool_query(description = "The room or thread a call is held at; null for one held nowhere, and for one held at anything else, which HeldOn answers.", example = examples::held_at)]
    HeldAt { call: String },
    #[ask(Reply::LinkPreviews(Labels))]
    #[tool_query(description = "For whoever shows a link to a call: on, with how many are in it, or over, with how long it was.", example = examples::link_previews)]
    LinkPreviews(::store::labels::LinkPreviews),
    #[ask(Reply::Discussable(Option<resource_trait::before::Access>))]
    #[tool_query(description = "For conversations: nobody posts at a call, so it always answers null.", example = examples::discussable)]
    Discussable { kind: String, id: String },
    #[ask(Reply::Label(Option<resource_trait::Label>))]
    #[tool_query(description = "For conversations: what was asked of an account at a call, as a notice names it.", example = examples::label)]
    Label { kind: String, id: String },
    #[ask(Reply::Words(Option<Box<notifier_trait::Words>>))]
    #[tool_query(description = "For the notifications role alone: the words of a ring's, a knock's or a let in's notice.", example = examples::words)]
    Words {
        change: Box<notifier_trait::Reported>,
    },
    #[ask(Reply::LinkProgress(::store::progress::Progresses))]
    #[tool_query(description = "How a call goes, for a card that shows it outside the app: its title, who called, who is in it, since when, and that it ended. Null for no such call.", example = examples::link_progress)]
    LinkProgress(::store::progress::LinkProgress),
    #[ask(Reply::CallsOf(PageRows<Listed>))]
    #[tool_query(description = "One account's calls, newest first, a page at a time: `open` it is in or may still answer, `ringing` now, `let_in` at a door it knocked on and not yet joined. A page may hold few or none and still have next.", example = examples::calls_of)]
    CallsOf {
        account: u64,
        which: Which,
        page: PageRequest,
    },
    #[ask(Reply::DoorsOf(PageRows<Door>))]
    #[tool_query(description = "Who knocks now at the calls an account is in, newest call first, a page at a time, which may hold few or none and still have next.", example = examples::doors_of)]
    DoorsOf { account: u64, page: PageRequest },
    #[ask(Reply::AtDoor(Vec<Knocker>))]
    #[tool_query(description = "Who waits at the door of one call now.", example = examples::at_door)]
    AtDoor { call: String },
    #[ask(Reply::KnockOf(Option<Standing>))]
    #[tool_query(description = "How one account's knock at a call stands: waiting, let in, turned away or run out. Null for one who has not knocked, took it back, or came in since.", example = examples::knock_of)]
    KnockOf { call: String, account: u64 },
    #[ask(Reply::StillRung(Vec<u64>))]
    #[tool_query(description = "Whom one call rings now: asked in, and neither in it, declined nor rung out yet.", example = examples::still_rung)]
    StillRung { call: String },
    #[ask(Reply::There(Option<There>))]
    #[tool_query(description = "The call on now at something people look at together, a page, a task or whatever else a program keeps, by its address: `on` is null where none is, and `label` says what the thing is called and `lets_in` whether you come in without a knock. All of it is null where no call can be held: there is no such thing, you may not read it, or nobody may post there now. Ask it before StartAt.", example = examples::on_at)]
    OnAt { at: Address },
    #[ask(Reply::There(Option<There>))]
    #[tool_query(description = "What a call is held at, a room or anything else, with what that is called and the call on there now; null for one held nowhere.", example = examples::held_on)]
    HeldOn { call: String },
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
    Discussable(Option<resource_trait::before::Access>),
    Label(Option<resource_trait::Label>),
    Words(Option<Box<notifier_trait::Words>>),
    LinkProgress(::store::progress::Progresses),
    CallsOf(PageRows<Listed>),
    DoorsOf(PageRows<Door>),
    AtDoor(Vec<Knocker>),
    KnockOf(Option<Standing>),
    StillRung(Vec<u64>),
    There(Option<There>),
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
            "LeaveFrom",
            "StartAt",
            "CarryOn"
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
