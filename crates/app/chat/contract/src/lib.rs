//! The `chat` program's contract: the ops it takes, the questions it answers and the rows
//! it keeps, for whoever speaks to it without its code.
#![allow(deprecated)]
mod delivery;
mod discussed;
mod examples;
mod state;
pub mod tool;

pub use ::program::view_sign::VIEW_SIGN;
pub use ::program::{AccountNumber, BlobId, NetworkId, Principal};
pub use abi::hex;
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use conversations_contract::link::{CHAT_AT, CHAT_EMBEDDED, of_chat};
use conversations_contract::{Block, NewsTold, Undone};
pub use conversations_contract::{FILES_ROOT, foreign_of, is_foreign};
pub use crosspond_trait::LinkId;
pub use discussed::{
    ROOM, address_of_place, address_of_root_key, place, resource, resource as room, room_of,
};
pub use identity_role::{Category, FOREIGN, Kind, Known, Profile, Standing};
pub use mls_groups::{Group, Leaf, credential};
pub use rooms_trait::RoomName;
pub use rooms_trait::direct::{
    across as foreign_dm_channel_id, between as dm_channel_id, is_direct, offers as offers_dm,
    peers as dm_peers, peers_across as foreign_dm_peers, with as direct_room,
};
pub use rooms_trait::lines::{HEARD, JOINED, heard_from, heard_id, joined_by};
use serde::{Deserialize, Serialize};
pub use state::{CHANNELS, ChannelId};
use std::collections::BTreeMap;
pub use store::{PageRequest, PageResponse, PageRows};

pub const PROGRAM: &str = "ducktape-industries/chat";

pub fn owned_key(channel_id: &str) -> Vec<u8> {
    state::CHANNELS.key(&channel_id.to_owned())
}

pub fn conversation_path(at: &conversations_contract::Address, seq: u64) -> Vec<String> {
    conversations_contract::link::chat_path(CHAT_AT, at, seq)
}

pub const RULES: &str = "rules";

pub fn group_id(chain_id: &[u8], channel_id: &str) -> Vec<u8> {
    abi::encode(&(chain_id.to_vec(), channel_id.to_owned()))
}

#[derive(
    BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq, ::program::Described,
)]
#[tool_about(
    "Where people and agents talk: rooms for a team, a subject or a piece of work, and direct rooms between two. Use it to find the room something belongs in (rooms_named), open one with everyone it is for in it, whoever asked too (create_channel_inviting), say who may post, set its rules, keep a live list or figure of any program in sight beside it (guide: ## Keep something in sight beside a room), have it told what another program does (hear), or close it (set_channel_archived). No setting makes a room private: everyone on the network reads every room but a direct one or one that its people, all of them people, encrypted from their own devices. Posting, reading and searching are conversations', calls huddle's. The people of a linked network are reached in the one room shared with it (open_pond). Guide: ## Open a room, ## Have an agent answer in a room, ## Links."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(ends = at_once, description = "Open a room you own, you alone seated in it. For a room others are meant to be in, CreateChannelInviting seats them as it opens. channel_id is the room's place in links and never changes, name is what people see and may: any text that is not blank. An id has no '/', and one with a ':' belongs to the program its prefix names, so write neither. post_policy says who posts, never who reads: open lets anyone, members_only you and whom you seat, and everyone on the network reads both. The room is yours until ownership's Transfer hands it on (its key there: the bytes of `channel/<channel_id>` and two zero bytes). Refused already_exists where the id is taken. The people of a linked network are not in it: OpenPond opens the room shared with them.", example = examples::create)]
    CreateChannel {
        channel_id: String,
        name: String,
        post_policy: PostPolicy,
    } = 0,
    #[tool_op(ends = at_once, description = "Open the direct room between you, the account that sends this, and counterpart: `dm-<lower>-<higher>`. It answers the room's id and the two in it, each by name, and answers the same where the room is open already: nothing starts over (harness's NewThread gives someone a fresh conversation with an agent). A direct room between two others is theirs to open. Between two people it takes only what their own devices encrypted, which their app does by itself, and the command ducktape-sealed on a computer without it, once each of the two has run one of them; conversations' guide, A sealed room's protocol, is for whoever writes another client. With an agent in it the room gets a key that the person's own devices make and alone open, where a program fills the role encryption: what the person writes from the app or with ducktape-sealed is encrypted, and so is what the agent answers there. What an agent posts there from other work stands in the clear. (A members-only room of people alone is encrypted at their word: Seal this channel in its details, or ducktape-sealed encrypt.) For someone of another network, by the number identity issued them here, it opens what CreateForeignDm does. Refused where counterpart blocks you (identity's Block).", returns = OpenedRoom, example = examples::dm)]
    CreateDmChannel {
        counterpart: AccountNumber,
        name: String,
    } = 1,
    #[tool_op(ends = at_once, description = "Give a room another name; its id and its links stay. Its owner, or whom the owner lets write it (ownership); never a direct room. A blank name is refused.", example = examples::rename)]
    RenameChannel { channel_id: String, name: String } = 2,
    #[tool_op(ends = at_once, description = "Close a room whose work is over, or open it again (archived: false). Nobody posts in an archived room, its owner included, and it leaves every list of rooms, and the workspace with everything filed under it, while all that was said in it stays to read and link to and links_found still finds it by its name; opened again, it is back in its place with all of it. Holds in it end. Its owner, or whom the owner lets write it; never a direct room.", example = examples::archive)]
    SetChannelArchived { channel_id: String, archived: bool } = 3,
    #[tool_op(ends = at_once, description = "Seat an account in a room, or take its seat away (member: false); a seat is having joined. Anyone may seat anyone in a room open to every poster. Seating in a members-only room, and unseating somebody else from any, is for its owner or whom the owner lets write it. A line in the room says that they joined and who added them; it rings nobody, so tell them in a message what they are wanted for. Unseating also ends what they chose to hear there, and their holds where they may no longer post. An encrypted room seats people alone. Never a direct room; Join is for yourself.", example = examples::seat)]
    SetMembership {
        channel_id: String,
        principal: Principal,
        member: bool,
    } = 9,
    #[tool_op(ends = at_once, description = "CreateChannel with its meta set at once: text keys to text values, such as rules.", example = examples::create_with_meta)]
    CreateChannelWithMeta {
        channel_id: String,
        name: String,
        post_policy: PostPolicy,
        meta: BTreeMap<String, String>,
    } = 10,
    #[tool_op(ends = at_once, description = "Set one of a room's texts, such as its rules (how to talk there: the text, or the files path of one) or its description, over whatever stands. Where people may be writing it too, SetChannelMetaOver keeps what both wrote. The keys that mean something stand in the guide, What a room says of itself. Its owner, or whom the owner lets write it; never a direct room.", example = examples::set_meta)]
    SetChannelMeta {
        channel_id: String,
        key: String,
        value: String,
    } = 11,
    #[tool_op(ends = at_once, description = "Take one of a room's texts away. A key that is not there changes nothing. Its owner, or whom the owner lets write it; never a direct room.", example = examples::remove_meta)]
    RemoveChannelMeta { channel_id: String, key: String } = 12,
    #[deprecated(
        note = "a room has its owner on record at ownership as it is made, so nothing is sent in this one's place"
    )]
    #[tool_op(ends = at_once, description = "Refused: it gave rooms from before ownership kept owners a record there, and a room has one as it is made.", returns = Option<Vec<u8>>)]
    AdoptOwners {
        kind: String,
        after: Option<Vec<u8>>,
        limit: u64,
    } = 17,
    #[tool_op(ends = at_once, description = "Say who may post in a room: open lets anyone, members_only its owner and the seated. It changes nothing of who reads, which is everyone, and closes no room (SetChannelArchived does). Going members-only ends the holds of whom it shuts out. Its owner, or whom the owner lets write it; never a direct room, and an encrypted room stays members-only.", example = examples::set_post_policy)]
    SetPostPolicy {
        channel_id: String,
        post_policy: PostPolicy,
    } = 31,
    #[tool_op(ends = at_once, description = "Join a room of yours to a room of a linked network, so what is said in either stands in both, or part them again (peer: null). link is crosspond's number for the network, which must be open, and channel_id the room's id there. Each side sends this for its own room, and until the other has, it refuses what you send. From then on every post, notice, edit, delete, reaction and seat of an account of this network crosses as that account's; nothing said before does, and what came from another network is never sent on. Deliveries and Untaken say what the other side did not take. Its owner, or whom the owner lets write it; never a direct room. A network just linked has a room for both already: OpenPond.", example = examples::link)]
    Link {
        channel_id: String,
        peer: Option<Peer>,
    } = 33,
    #[tool_op(ends = at_once, description = "Open the direct room between you and someone of a linked network, counterpart being the number identity issued them here: `dm-<you>-<their account there>@<link>`. The room opens on their side with the first message that arrives, where their network lets the people of this one write directly (LetDirect, sent there); else that message is refused with this as the reason (Deliveries), and the room both networks share (OpenPond) is the way to them. As in CreateDmChannel, between two people it takes only what their devices encrypted, and with an agent on either end its words stand on both chains in the clear. It answers the room's id and the two in it, and the same where it is open already. Refused where the link is closed or not confirmed yet.", returns = OpenedRoom, example = examples::foreign_dm)]
    CreateForeignDm {
        counterpart: AccountNumber,
        name: String,
    } = 47,
    #[tool_op(ends = at_once, description = "Take a seat in a room, or give yours up (joined: false), for yourself. A room open to every poster takes anyone; a members-only one is refused with who can seat you. Posting in an open room seats you by itself. Joining leaves a line that you came, which rings nobody. Leaving takes off what you chose to hear there. Never a direct room.", example = examples::join)]
    Join { channel_id: String, joined: bool } = 57,
    #[tool_op(ends = at_once, description = "Open a room you own with its texts set and everyone it is for seated in it. Put whoever asked you for it in invited too: only you and the invited sit there, and a person's list shows the rooms they sit in. It answers the room's id and who sits in it, each by name, so a guessed number or someone left out shows: read it, and put it right with SetMembership. channel_id, name and post_policy are as CreateChannel says; meta is text keys to text values, such as rules and description.", returns = OpenedRoom, example = examples::create_inviting)]
    CreateChannelInviting {
        channel_id: String,
        name: String,
        post_policy: PostPolicy,
        meta: BTreeMap<String, String>,
        invited: Vec<Principal>,
    } = 58,
    #[tool_op(ends = at_once, description = "From crosspond only: what became of a post or notice sent to a linked room's other side. Deliveries reads it.", example = examples::delivered)]
    Delivered {
        channel_id: String,
        message_id: String,
        delivery: crosspond_trait::Delivery,
    } = 63,
    #[tool_op(ends = at_once, description = "From crosspond only: a network joined this one's door, so its pond room opens and greeting is posted there.", example = examples::pond)]
    Pond { greeting: Vec<Block>, link: LinkId } = 64,
    #[deprecated(
        note = "whoever keeps a room's messages tells of each write by the trait `written`"
    )]
    #[tool_op(ends = at_once, description = "Refused: whoever keeps a room's messages tells chat of each write by the trait written, not by an op of chat's own.")]
    Told(conversations_contract::Told) = 73,
    #[deprecated(
        note = "chat holds no messages: whoever keeps its rooms' conversations has them all"
    )]
    #[tool_op(ends = at_once, description = "Changes nothing: it told chat which of the messages it once kept itself had been taken over.")]
    Handed { through: Vec<u8> } = 75,
    #[tool_op(ends = at_once, description = "Delete somebody else's message in a room you moderate: its owner, or whom the owner lets write it. Your own you delete with conversations' Delete, anywhere.", example = examples::delete_message)]
    DeleteMessage { channel_id: String, seq: u64 } = 76,
    #[tool_op(ends = at_once, description = "Open the room shared with a linked network, `pond@<link>` on each side: the same words in both, open to every poster. link is crosspond's number for the network, open and confirmed. Anyone may send it. The room belongs to whoever holds this network's links at crosspond, who is seated in it, or the owners of the network where the validators' vote holds them; seat the others yourself (SetMembership). Where it is open already it stays as it is. It opens by itself once this network lets that one use messages by name and the two are connected, and for one the door let in, with the first message from there. Refused, naming whom to ask, where its owner parted it from its other side.", example = examples::open_pond)]
    OpenPond { link: LinkId } = 77,
    #[tool_op(ends = at_once, description = "From crosspond only: what became of a page of a linked room's seats, after which chat sends the next.", example = examples::seats_delivered)]
    SeatsDelivered {
        channel_id: String,
        account: AccountNumber,
        after: AccountNumber,
        delivery: crosspond_trait::Delivery,
    } = 78,
    #[tool_op(ends = at_once, description = "From crosspond only: what became of a part of a file that a message from another network attaches.", example = examples::fetched)]
    Fetched {
        link: LinkId,
        request: u64,
        blob: BlobId,
        state: crosspond_trait::Carrying,
    } = 80,
    #[tool_op(ends = at_once, description = "From crosspond only: what became of an edit, delete, reaction or seat sent to a linked room's other side. Untaken reads what was refused.", example = examples::write_delivered)]
    WriteDelivered {
        channel_id: String,
        write: SentWrite,
        delivery: crosspond_trait::Delivery,
    } = 82,
    #[deprecated(
        note = "whoever keeps a room's messages tells of each write by the trait `written`"
    )]
    #[tool_op(ends = at_once, description = "Refused: whoever keeps a room's messages tells chat of each write by the trait written, not by an op of chat's own.")]
    Written(conversations_contract::Written) = 83,
    #[tool_op(ends = at_once, description = "Chat's own after a room is unlinked: takes back the files its messages offered the other side, a page a block. From anyone else it takes back only what no link still needs.", example = examples::withdraw_offers)]
    WithdrawOffers {
        channel_id: String,
        after: Option<String>,
    } = 84,
    #[tool_op(
        ends = at_once,
        description = "Chat's own after an upgrade: the next page of what older rows need. Anyone may send it; nobody has to."
    )]
    CarryOn = 85,
    #[tool_op(ends = at_once, description = "Name the one room each new person is seated in as their account is made, so nobody arrives to an empty list and the people there see who came; null names none. From then on, not for those who came before; leaving is theirs. While the room is archived or members-only nobody is seated, and one that is so now is refused, as is a direct one. A member of the network's owners group (ownership's NameOwners), or the validators' vote.", example = examples::set_newcomers_room)]
    SetNewcomersRoom { channel_id: Option<String> } = 86,
    #[tool_op(
        ends = at_once,
        description = "From the program at the subscriptions role only: something happened at an address a room hears, or identity made an account."
    )]
    Announced(subscriber_trait::Announcement) = 87,
    #[tool_op(ends = at_once, description = "Write one of a room's texts over the one you read: over is that text as Channel answered it, null where there was none, and value null takes it away. Where someone changed it since, both changes are kept, and where both changed the same words both stand, the earlier first, so read the room again to see what stands. Its owner, or whom the owner lets write it; never a direct room.", example = examples::set_meta_over)]
    SetChannelMetaOver {
        channel_id: String,
        key: String,
        value: Option<String>,
        over: Option<String>,
    } = 88,
    #[tool_op(ends = at_once, description = "What an ownership program that was built before the trait `resource` told it (changed_hands) sends as a room is handed to another owner there, for chat to read whose it is now from ownership's record. Anyone may; it changes nothing the record doesn't say.", example = examples::transferred)]
    Transferred { event: KeyEvent } = 89,
    #[tool_op(ends = at_once, description = "From conversations only: what an encrypted direct room tells the other person's network, carried over the link.", example = examples::news)]
    News(NewsTold) = 90,
    #[tool_op(ends = at_once, description = "From crosspond only: what became of such news, handed on to conversations.", example = examples::news_delivered)]
    NewsDelivered {
        channel_id: String,
        undone: Undone,
        delivery: ::crosspond_trait::Delivery,
    } = 91,
    #[tool_op(ends = at_once, description = "Have a room told what happens at another program's address, or no more (on: false). address is a duck:// path without the network: one thing (@ducktape-industries/forge/programs/change/12), or what stands above it, to hear all below (@ducktape-industries/feeds/library-releases is every feed below that path). Each thing its program announces there that anyone may read becomes one line in the room: what it is called, linked, and what happened. The line rings nobody and gives no agent a turn. It is chat's own, so a members-only room shows it too. A busy address fills a room, so name the narrowest that says what the room wants. Hears lists what a room hears. Its owner, or whom the owner lets write it; refused for a direct, encrypted or archived room, for an address no program runs at, and for conversations' own addresses, where the room would hear itself.", example = examples::hear)]
    Hear {
        channel_id: String,
        address: String,
        on: bool,
    } = 92,
    #[tool_op(ends = at_once, description = "Say whether the people and agents of another network write to people and agents here directly, or in the room the two networks share alone, which is how it starts. network is the other one's id, as crosspond's Connections answers it, connected already or not. It needs messages on for that network (crosspond's Accept), and goes off again by itself as they are turned off. A direct room that is open stays so: identity's Block keeps one person out. Whoever holds this network's links at crosspond (Holder), or the validators' vote.", example = examples::let_direct)]
    LetDirect { network: NetworkId, may: bool } = 93,
}

/// What ownership told of an item handed to another owner before it told so by the trait `resource`.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum KeyEvent {
    Transferred { key: Vec<u8> },
}

#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
pub enum SentWrite {
    Edit {
        message_id: String,
    },
    Delete {
        message_id: String,
    },
    Reaction {
        message_id: String,
        account: AccountNumber,
        emoji: String,
    },
    Seat {
        account: AccountNumber,
    },
    Seats,
}

#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
pub struct UntakenWrite {
    pub write: SentWrite,
    pub link: LinkId,
    pub refusal: abi::Refusal,
}

#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
pub enum PeerDelivery {
    Owed,
    Delivered,
    Refused(abi::Refusal),
}

#[derive(
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Debug,
    Clone,
    PartialEq,
    Eq,
    ::program::Ask,
    ::program::Described,
)]
#[ask(Contract)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    #[ask(Reply::Channels(PageResponse<ChannelInfo>))]
    #[tool_query(description = "Every room a page at a time, archived ones and direct ones too: id, name, who posts, owner, archived and texts. A null limit is 20 rows; next goes on. To find one, ask RoomsNamed; for one account's list, Rooms.", example = examples::channels)]
    Channels { page: PageRequest } = 0,
    #[ask(Reply::Channel(Option<ChannelInfo>))]
    #[tool_query(description = "One room by its id, with its texts (its rules among them), or null.", example = examples::channel)]
    Channel { channel_id: String } = 1,
    #[ask(Reply::Members(PageResponse<MemberRow>))]
    #[tool_query(description = "Who sits in a room, a page at a time. A direct room answers its two alone.", example = examples::members)]
    Members {
        channel_id: String,
        page: PageRequest,
    } = 7,
    #[ask(Reply::Accounts(PageResponse<Profile>))]
    #[tool_query(description = "Every account's profile as identity keeps it, a page at a time by number. To find somebody by name ask identity's Find.", example = examples::accounts)]
    Accounts { page: PageRequest } = 10,
    #[ask(Reply::Names(Vec<(String, String)>))]
    #[tool_query(description = "The names of the rooms ids names, each as (id, name); an id no room has is left out.", example = examples::names)]
    Names { ids: Vec<String> } = 19,
    #[ask(Reply::Seated(Vec<String>))]
    #[tool_query(description = "Which of channel_ids principal sits in, in the order asked. An owner may post in their room without a seat, so a room missing here may still take their words.", example = examples::seated)]
    Seated {
        principal: Principal,
        channel_ids: Vec<String>,
    } = 28,
    #[ask(Reply::Peer(Option<crate::Peer>))]
    #[tool_query(description = "The room of another network a room is linked to, or null.", example = examples::peer)]
    Peer { channel_id: String } = 30,
    #[ask(as query)]
    #[tool_query(description = "For programs: one chat query, given as its borsh bytes, answered as reader would be, where chat's params list the asking program; from any other asker, as that asker. An As inside an As is refused.", example = examples::as_reader)]
    As { reader: Principal, query: Vec<u8> } = 32,
    #[ask(Reply::LinkPreviews(::store::labels::Labels))]
    #[tool_query(description = "For views: the one-line label of each link path, [room] or [room, seq], a page at a time, sorted and without repeats: a room as #name, a message as its room, author and first line. null where it is missing, deleted or not the reader's to read.", example = examples::link_previews)]
    LinkPreviews(::store::labels::LinkPreviews) = 38,
    #[ask(Reply::MemberCounts(Vec<u64>))]
    #[tool_query(description = "How many sit in each of channel_ids, in the order asked; 0 for a room there is not.", example = examples::member_counts)]
    MemberCounts { channel_ids: Vec<String> } = 50,
    #[ask(Reply::LinkPreview(Option<::program::preview::Preview>))]
    #[tool_query(description = "For views: what a link's path, [room] or [room, seq], shows on hover: the room's name, or a message's room, author and first lines, cut at 512 characters. null where it is missing, deleted or not the reader's to read.", example = examples::link_preview)]
    LinkPreview { path: Vec<String>, lines: u64 } = 51,
    #[ask(Reply::Deliveries(Vec<(String, PeerDelivery)>))]
    #[tool_query(description = "What became of messages posted here in a linked room, by message id, in the order asked: owed while the other side has not answered, delivered once it took it, refused with its reason, also where it took the message but not an edit, delete or reaction made since (Untaken lists those). Nothing is sent again by itself: write once more when the reason is gone. An id that was never sent is left out.", example = examples::deliveries)]
    Deliveries {
        channel_id: String,
        message_ids: Vec<String>,
    } = 52,
    #[ask(Reply::Discussable(Option<conversations_contract::Access>))]
    #[tool_query(description = "For conversations: who reads and who posts in a room, or null where there is none.", example = examples::discussable)]
    Discussable { kind: String, id: String } = 59,
    #[ask(Reply::MayPost(bool))]
    #[tool_query(description = "For conversations: whether a sender may post in a room kept to its members.", example = examples::may_post)]
    MayPost {
        kind: String,
        id: String,
        sender: Principal,
    } = 60,
    #[ask(Reply::Link(Option<conversations_contract::Linked>))]
    #[tool_query(description = "For conversations: the room, and the message's seq, that the end of a chat link names.", example = examples::link_tail)]
    Link { tail: Vec<String> } = 61,
    #[deprecated(
        note = "chat holds no messages: ask whoever keeps its rooms' conversations for them"
    )]
    #[ask(Reply::Held(conversations_contract::Held))]
    #[tool_query(
        description = "Answers no rows: it handed over the messages chat once kept itself."
    )]
    Held { limit: u32 } = 62,
    #[ask(Reply::Label(Option<conversations_contract::Label>))]
    #[tool_query(description = "For conversations: what a room is called, and the path of its link.", example = examples::label)]
    Label { kind: String, id: String } = 63,
    #[deprecated(
        note = "chat holds no messages: ask whoever keeps its rooms' conversations for them"
    )]
    #[ask(Reply::Holds(bool))]
    #[tool_query(
        description = "Answers false: it said whether chat still kept a message by this id itself."
    )]
    Holds { message_id: String } = 64,
    #[ask(Reply::Member(Option<MemberRow>))]
    #[tool_query(description = "One account's seat in a room with when it was taken, or null.", example = examples::member)]
    Member {
        channel_id: String,
        principal: Principal,
    } = 65,
    #[ask(Reply::Hearing(Option<conversations_contract::Hearing>))]
    #[tool_query(description = "For conversations: who hears a room whole by default, a direct room's one agent; null for any other.", example = examples::hearing)]
    Hearing { kind: String, id: String } = 66,
    #[ask(Reply::DeliveredOver(Vec<(String, LinkId)>))]
    #[tool_query(description = "The link each of message_ids went to the other side over, as crosspond numbers it, in the order asked: a room linked again keeps each older message's own. One still owed or never sent is left out.", example = examples::delivered_over)]
    DeliveredOver {
        channel_id: String,
        message_ids: Vec<String>,
    } = 67,
    #[ask(Reply::InRoom(Vec<AccountNumber>))]
    #[tool_query(description = "For conversations: which of accounts sit in a room, in the order asked.", example = examples::in_room)]
    InRoom {
        kind: String,
        id: String,
        accounts: Vec<AccountNumber>,
    } = 68,
    #[ask(Reply::Nameable(Vec<AccountNumber>))]
    #[tool_query(description = "For conversations: which of accounts a message in a room may mention: everyone here, and someone of another network only in a room linked to it.", example = examples::nameable)]
    Nameable {
        kind: String,
        id: String,
        accounts: Vec<AccountNumber>,
    } = 69,
    #[ask(Reply::Rooms(PageResponse<Room>))]
    #[tool_query(description = "One account's rooms as its list shows them, a page at a time: every room that is not archived, a direct one only where reader is one of the two, each with its row, its texts, whether reader sits in it (seated) and, with heads true, the number of its newest message (0 for none). With reader null no direct room is there and seated is false.", example = examples::rooms)]
    Rooms {
        reader: Option<Principal>,
        page: PageRequest,
        heads: bool,
    } = 70,
    #[ask(Reply::RoomsOf(Vec<Room>))]
    #[tool_query(description = "The rooms ids names, archived or not, as Rooms lists each with its newest message's number; an id no room has is left out.", example = examples::rooms_of)]
    RoomsOf {
        reader: Option<Principal>,
        ids: Vec<String>,
    } = 71,
    #[ask(Reply::Untaken(PageResponse<UntakenWrite>))]
    #[tool_query(description = "What the other side of a linked room refused of what accounts here wrote, a page at a time: the newest refused edit and delete of each message, each reaction, each seat, with the link and why. A row goes once a later write of its kind is taken. A refused post is in Deliveries.", example = examples::untaken)]
    Untaken {
        channel_id: String,
        page: PageRequest,
    } = 72,
    #[ask(Reply::RoomNames(PageRows<RoomName>))]
    #[tool_query(description = "Find a room by name: each open room whose name has a word that starts so, whatever its case, as its id and name. Archived and direct rooms are left out: links_found finds those. A page may hold few or none and still have next.", example = examples::rooms_named)]
    RoomsNamed { starts: String, page: PageRequest } = 73,
    #[ask(Reply::RoomNames(PageRows<RoomName>))]
    #[tool_query(description = "The rooms whose id starts so, by id, each as its id and name; archived ones are left out.", example = examples::rooms_under)]
    RoomsUnder { starts: String, page: PageRequest } = 74,
    #[ask(Reply::NewcomersRoom(Option<String>))]
    #[tool_query(
        description = "The id of the room each new person is seated in (SetNewcomersRoom), or null where the network names none."
    )]
    NewcomersRoom = 75,
    #[ask(Reply::RoomNames(PageRows<RoomName>))]
    #[tool_query(description = "The direct rooms one account sits in, by id, each as its id (`dm-<a>-<b>`, its two accounts) and name.", example = examples::directs)]
    Directs {
        reader: Principal,
        page: PageRequest,
    } = 76,
    #[ask(Reply::SealedOnly(bool))]
    #[tool_query(description = "For conversations: whether a room takes encrypted posts alone from its first one: a direct room of two people does.", example = examples::sealed_only)]
    SealedOnly { kind: String, id: String } = 77,
    #[ask(Reply::SealsAcross(Option<Open<SealsAcross>>))]
    #[tool_query(description = "Whether the other network of a direct room has told that it can take an encrypted one: ready, untold, or closed where the link is. Nothing waits on it. null for a room of this network alone.", example = examples::seals_across)]
    SealsAcross { channel_id: String } = 78,
    #[ask(Reply::Hears(PageResponse<String>))]
    #[tool_query(description = "The addresses a room is told of (Hear), a page at a time.", example = examples::hears)]
    Hears {
        channel_id: String,
        page: PageRequest,
    } = 79,
    #[ask(Reply::RoomNames(PageRows<RoomName>))]
    #[tool_query(description = "The rooms told of exactly this address (Hear), each as its id and name. One that hears an address above it is told too, and listed there.", example = examples::heard_in)]
    HeardIn { address: String, page: PageRequest } = 80,
    #[ask(Reply::LinksFound(::store::found::Found))]
    #[tool_query(description = "For whoever searches the whole network at once: the open rooms whose name has a word that starts with text, then the reader's direct rooms with someone called so, then the archived rooms named so, each as its link and name, with Archived beside an archived one's. A page may hold few or none and still have next.", example = examples::links_found)]
    LinksFound(::store::found::LinksFound) = 81,
    #[ask(Reply::LinkThings(::store::things::Things))]
    #[tool_query(description = "The room each link into chat is in, as a line of a list keeps it for whoever asks, a page at a time: a room and a message in it answer that room, called as link_previews calls it. An archived room leaves lists, and so does a direct room the asker is no peer of, which is not named. Null for a room there is none by.", example = examples::link_things)]
    LinkThings(::store::things::LinkThings) = 82,
    #[ask(Reply::LinksListed(::store::things::Listed))]
    #[tool_query(description = "The rooms chat lists for whoever asks, a page at a time: the shared ones they sit in by id, then their direct ones, the one last spoken in first (conversations says when), an open room each. Nothing for an asker with no account. A page may hold fewer than its limit, or none, and still have next. Rooms answers every room with its head.", example = examples::links_listed)]
    LinksListed(::store::things::LinksListed) = 83,
    #[ask(Reply::Tool { json: String, found_nothing: bool })]
    #[tool_query(description = "What a chat_* tool that reads rooms asks: its arguments as the tool takes them (a page's next as cursor), answered as the JSON text the tool shows (json), and whether no room was found by the name given (found_nothing). Channels lists the rooms, or those a name finds, each with whether account, else the reader, holds a seat there; Members is who sits in one. What is said in a room is conversations' Tool.", example = examples::tool)]
    Tool(tool::ToolQuery) = 84,
    #[ask(Reply::WritesDirectly(bool))]
    #[tool_query(description = "Whether the people and agents of another network, by its id, write to people and agents here directly (LetDirect).", example = examples::writes_directly)]
    WritesDirectly { network: NetworkId } = 85,
}

/// What the other network of a sealed direct room has told of taking what one needs.
#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, Copy, PartialEq, Eq)]
pub enum SealsAcross {
    /// It speaks a version that carries sealed rooms and takes changed cards.
    Ready,
    /// It has not told that it does.
    Untold,
    /// The link to it is closed.
    Closed,
}

#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Channels(PageResponse<ChannelInfo>) = 0,
    Channel(Option<ChannelInfo>) = 1,
    Members(PageResponse<MemberRow>) = 7,
    Accounts(PageResponse<Profile>) = 10,
    Names(Vec<(String, String)>) = 19,
    Seated(Vec<String>) = 28,
    Peer(Option<Peer>) = 30,
    LinkPreviews(::store::labels::Labels) = 37,
    MemberCounts(Vec<u64>) = 49,
    LinkPreview(Option<::program::preview::Preview>) = 50,
    Deliveries(Vec<(String, PeerDelivery)>) = 51,
    Discussable(Option<conversations_contract::Access>) = 58,
    MayPost(bool) = 59,
    Link(Option<conversations_contract::Linked>) = 60,
    Held(conversations_contract::Held) = 61,
    Label(Option<conversations_contract::Label>) = 62,
    Holds(bool) = 63,
    Member(Option<MemberRow>) = 64,
    Hearing(Option<conversations_contract::Hearing>) = 65,
    DeliveredOver(Vec<(String, LinkId)>) = 66,
    InRoom(Vec<AccountNumber>) = 67,
    Nameable(Vec<AccountNumber>) = 68,
    Rooms(PageResponse<Room>) = 69,
    RoomsOf(Vec<Room>) = 70,
    Untaken(PageResponse<UntakenWrite>) = 71,
    RoomNames(PageRows<RoomName>) = 72,
    NewcomersRoom(Option<String>) = 73,
    SealedOnly(bool) = 74,
    SealsAcross(Option<Open<SealsAcross>>) = 75,
    Hears(PageResponse<String>) = 76,
    LinksFound(::store::found::Found) = 77,
    LinkThings(::store::things::Things) = 78,
    LinksListed(::store::things::Listed) = 79,
    Tool { json: String, found_nothing: bool } = 80,
    WritesDirectly(bool) = 81,
}

#[derive(
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
)]
pub enum PostPolicy {
    Open,
    MembersOnly,
}

#[derive(
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
    Debug,
    Clone,
    PartialEq,
    Eq,
)]
pub struct ChannelRow {
    pub id: String,
    pub name: String,
    pub created_at: u64,
    pub post_policy: PostPolicy,
    pub owner: Principal,
    pub archived: bool,
}

impl ChannelRow {
    pub fn members_only(&self) -> bool {
        self.post_policy == PostPolicy::MembersOnly
    }

    pub fn admits(&self, principal: &Principal, seated: bool) -> bool {
        !self.members_only() || self.owner == *principal || seated
    }
}

#[derive(
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
    Debug,
    Clone,
    PartialEq,
    Eq,
)]
pub struct ChannelInfo {
    pub channel: ChannelRow,
    #[serde(default)]
    pub meta: BTreeMap<String, String>,
}

#[derive(
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
    Debug,
    Clone,
    PartialEq,
    Eq,
)]
pub struct Room {
    pub info: ChannelInfo,
    pub head: Option<u64>,
    pub seated: bool,
}

#[derive(
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
    Debug,
    Clone,
    PartialEq,
    Eq,
)]
pub struct OpenedRoom {
    pub channel_id: String,
    pub seated: Vec<String>,
}

#[derive(
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
    Debug,
    Clone,
    PartialEq,
    Eq,
)]
pub struct MemberRow {
    pub principal: Principal,
    pub height: u64,
    pub time: u64,
}

#[derive(
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
    Debug,
    Clone,
    PartialEq,
    Eq,
)]
pub struct Peer {
    pub link: LinkId,
    pub channel_id: String,
}

pub fn pond_channel_id(link: LinkId) -> String {
    format!("pond@{link}")
}

/// The start of [`Op::Pond`] as crosspond keeps it for a link still to come: it appends the link.
pub fn pond_welcome(greeting: Vec<Block>) -> Vec<u8> {
    let whole = abi::encode(&Op::Pond { greeting, link: 0 });
    let tail = abi::encode(&LinkId::default()).len();
    whole[..whole.len() - tail].to_vec()
}

pub fn pond_link(channel_id: &str) -> Option<LinkId> {
    let link = channel_id.strip_prefix("pond@")?.parse().ok()?;
    let canonical = pond_channel_id(link) == channel_id;
    canonical.then_some(link)
}

pub fn copy_id(chat: &str, link: LinkId, message_id: &str) -> String {
    namespace::id(chat, &format!("{link}:{message_id}"))
}

pub fn copied_from(message_id: &str) -> Option<(LinkId, &str)> {
    let (_, copy) = message_id.split_once(':')?;
    let (link, there) = copy.split_once(':')?;
    let number: LinkId = link.parse().ok()?;
    let canonical = number.to_string() == link;
    canonical.then_some((number, there))
}

pub mod namespace {

    pub fn id(program: &str, name: &str) -> String {
        format!("{}:{name}", ::program::slug(program))
    }

    pub fn program(id: &str) -> Option<&str> {
        id.split_once(':').map(|(program, _)| program)
    }

    pub fn is_of(id: &str, program_id: &str) -> bool {
        program(id) == Some(::program::slug(program_id).as_str())
    }
}

#[test]
fn op_variants_only_append() {
    assert_eq!(
        describe::variants::<Op>(),
        [
            "CreateChannel",
            "CreateDmChannel",
            "RenameChannel",
            "SetChannelArchived",
            "-",
            "-",
            "-",
            "-",
            "-",
            "SetMembership",
            "CreateChannelWithMeta",
            "SetChannelMeta",
            "RemoveChannelMeta",
            "-",
            "-",
            "-",
            "-",
            "AdoptOwners",
            "-",
            "-",
            "-",
            "-",
            "-",
            "-",
            "-",
            "-",
            "-",
            "-",
            "-",
            "-",
            "-",
            "SetPostPolicy",
            "-",
            "Link",
            "-",
            "-",
            "-",
            "-",
            "-",
            "-",
            "-",
            "-",
            "-",
            "-",
            "-",
            "-",
            "-",
            "CreateForeignDm",
            "-",
            "-",
            "-",
            "-",
            "-",
            "-",
            "-",
            "-",
            "-",
            "Join",
            "CreateChannelInviting",
            "-",
            "-",
            "-",
            "-",
            "Delivered",
            "Pond",
            "-",
            "-",
            "-",
            "-",
            "-",
            "-",
            "-",
            "-",
            "Told",
            "-",
            "Handed",
            "DeleteMessage",
            "OpenPond",
            "SeatsDelivered",
            "-",
            "Fetched",
            "-",
            "WriteDelivered",
            "Written",
            "WithdrawOffers",
            "CarryOn",
            "SetNewcomersRoom",
            "Announced",
            "SetChannelMetaOver",
            "Transferred",
            "News",
            "NewsDelivered",
            "Hear",
            "LetDirect",
        ]
    );
}

pub struct Contract;

impl ::program::Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ROLE: Option<&'static str> = Some("chat");
    const RETURNS: &'static [::program::schema::Return] =
        <Op as ::program::tools::Described>::RETURNS;
}
