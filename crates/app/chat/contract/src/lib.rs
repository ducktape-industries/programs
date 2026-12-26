//! The `chat` program's contract: the ops it takes, the questions it answers and the rows
//! it keeps, for whoever speaks to it without its code.
mod arrivals;
mod delivery;
mod discussed;
mod examples;
mod state;

pub use ::program::view_sign::VIEW_SIGN;
pub use ::program::{AccountNumber, BlobId, NetworkId, Principal};
pub use abi::hex;
use abi::open::Open;
pub use arrivals::{JOINED, joined_by};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use conversations_contract::{Block, NewsTold, Notice, Undone};
pub use conversations_contract::{foreign_handle, foreign_of, is_foreign};
pub use crosspond_contract::LinkId;
pub use discussed::{
    ROOM, address_of_place, address_of_root_key, place, resource, resource as room, room_of,
};
pub use identity_contract::{Category, FOREIGN, Kind, Profile, Standing};
pub use mls_groups::{Group, Leaf, credential};
use serde::{Deserialize, Serialize};
pub use state::{CHANNELS, ChannelId};
use std::collections::BTreeMap;
pub use store::{PageRequest, PageResponse, PageRows};

pub const PROGRAM: &str = "ducktape-industries/chat";

pub fn owned_key(channel_id: &str) -> Vec<u8> {
    state::CHANNELS.key(&channel_id.to_owned())
}

pub const FILES_ROOT: &str = "chat";

pub fn conversation_path(at: &conversations_contract::Address, seq: u64) -> Vec<String> {
    conversations_contract::link::chat_path(conversations_contract::link::CHAT_AT, at, seq)
}

pub const RULES: &str = "rules";

pub fn group_id(chain_id: &[u8], channel_id: &str) -> Vec<u8> {
    abi::encode(&(chain_id.to_vec(), channel_id.to_owned()))
}

#[derive(
    BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq, ::program::Described,
)]
#[tool_about(
    "Where people and agents talk: rooms for a team, a topic or a job, and direct rooms between two. Use it to find the room a discussion belongs in, to open one and seat everyone it is for, whoever asked you for it too (create_channel_inviting), or to close one (set_channel_archived); what is said there is posted and read through conversations. A new room reaches this network's own accounts alone: the one shared with the people of a linked network is that link's pond, a room on each side with the same words in both (open_pond). Rooms and direct rooms: who sits in each, its name, owner, post policy, meta and archive, and the names the sidebar shows. Who may post in a room is its policy's to say, and everyone on the network reads every room but a direct or a sealed one. A room's messages are its conversation in the conversations program."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(ends = at_once, description = "Open a channel you own, you alone seated in it; CreateChannelInviting seats others with it. Its words stay on this network: the room shared with the people of a linked network is that link's pond, which OpenPond opens, and Link joins a room of yours to one there. It is yours until ownership's Transfer hands it to another, its key there being the bytes of `channel/<channel_id>` and two zero bytes. channel_id has no '/', and an id with ':' belongs to the program its prefix names; `dm-` ids open only through CreateDmChannel. Open lets anyone post; MembersOnly lets you and its members, and everyone on the network still reads it unless it is sealed. name is any text that is not blank.", example = examples::create)]
    CreateChannel {
        channel_id: String,
        name: String,
        post_policy: PostPolicy,
    } = 0,
    #[tool_op(ends = at_once, description = "Open the members-only room between you, the account that sends this, and counterpart, id `dm-<lower>-<higher>`: a room between two others is theirs to open, and opening one starts nothing over (harness's NewThread gives someone a fresh conversation with an agent). Only the two of you see it in the app, but its text is public on chain like every message's: a secret never goes in a plain post. Only a sealed room hides one, from whoever runs the network too, and only people's own devices seal: a direct room between two people seals by itself once both have opened chat in the app, and the people of a members-only room seal it there (Seal this channel, in its details). An agent holds no such keys, so no room with one in it is sealed. Returns the room's id and the two who sit in it, each by name; opening it again changes nothing. Refused when counterpart blocks you (identity's Block), and while either of the two blocks the other, the blocked one writes nothing there.", returns = OpenedRoom, example = examples::dm)]
    CreateDmChannel {
        counterpart: AccountNumber,
        name: String,
    } = 1,
    #[tool_op(ends = at_once, description = "Rename a channel. Its owner, or whom the owner lists; never a direct room. name is any text that is not blank.", example = examples::rename)]
    RenameChannel { channel_id: String, name: String } = 2,
    #[tool_op(ends = at_once, description = "Close a channel, or open it again (archived: false): once archived nobody posts there, its owner included, it leaves the lists of rooms and of rooms by name, and everything said in it stays to be read. Archiving ends every hold in it. Its owner, or whom the owner lists; never a direct room.", example = examples::archive)]
    SetChannelArchived { channel_id: String, archived: bool } = 3,
    #[tool_op(ends = at_once, description = "Seat or unseat a principal in a channel's members: a seat is having joined the room. Anyone seats anyone in a room open to every poster (an invite); seating in a members-only room, and unseating another, are its owner's, or whom the owner lists. Unseating takes off what the room's notify level was for the principal, and ends the holds of someone who may then no longer post there. Join is how an account joins or leaves by itself. Seating someone new writes a line in the room's timeline that they joined and who added them, told to no one. In a sealed room only a person is seated, and a seat or an unseat of a reader holding a leaf marks the room Behind until a Commit. Never a direct room.", example = examples::seat)]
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
    #[tool_op(ends = at_once, description = "Set one meta key of a channel, such as rules: how to talk there, as the text or a files path holding it. It writes over whatever stands: for a text someone writes at length, SetChannelMetaOver keeps what two wrote at once. Whoever may rename it.", example = examples::set_meta)]
    SetChannelMeta {
        channel_id: String,
        key: String,
        value: String,
    } = 11,
    #[tool_op(ends = at_once, description = "Remove one meta key. Whoever may rename the channel.", example = examples::remove_meta)]
    RemoveChannelMeta { channel_id: String, key: String } = 12,
    #[tool_op(ends = at_once, description = "One-time backfill of owners for chat's rows with no owner record, or left on their owner's built-in Open, linked as the access program enforces them now. It walks on by itself, one page a block from after; returns the key the next page starts after, or null when that was the last.", returns = Option<Vec<u8>>, example = examples::adopt)]
    AdoptOwners {
        kind: String,
        after: Option<Vec<u8>>,
        limit: u64,
    } = 17,
    #[tool_op(ends = at_once, description = "Set who may post in a channel: Open lets anyone, MembersOnly its owner and its seated members; who reads it stays as it is. It closes no room: SetChannelArchived ends all posting there. Going members-only ends the holds of everyone it shuts out. Whoever may rename the channel; never a direct room, and a sealed room is never opened.", example = examples::set_post_policy)]
    SetPostPolicy {
        channel_id: String,
        post_policy: PostPolicy,
    } = 31,
    #[tool_op(ends = at_once, description = "Link a channel to its peer, a channel on another network crosspond links this one to (link is crosspond's open link to that network), or unlink it with null. Every post, notice, edit, delete and reaction an account of this network makes in the channel is then sent to the peer through crosspond, as that account; what arrives from another network is never sent on. Each side's owner links their own side. Whoever may rename the channel; never a direct room.", example = examples::link)]
    Link {
        channel_id: String,
        peer: Option<Peer>,
    } = 33,
    #[tool_op(ends = at_once, description = "Retired, always refused: a linked channel's peer writes here in crosspond/messaging, the protocol the program filling that role on each network implements.", example = examples::from_peer)]
    FromPeer {
        channel_id: String,
        write: PeerWrite,
    } = 34,
    #[tool_op(ends = at_once, description = "Open the members-only room between you and a user of another network crosspond holds a confirmed open link to (counterpart: the account identity issued them here), id `dm-<you>-<their account there>@<link>`. What either of you writes there reaches the other through crosspond, and the first write to arrive opens the room on their side. Only the two of you see it in the app, but its text is public on both chains: a secret never goes in a plain post. Returns the room's id and the two who sit in it, each by name; opening it again changes nothing.", returns = OpenedRoom, example = examples::foreign_dm)]
    CreateForeignDm {
        counterpart: AccountNumber,
        name: String,
    } = 47,
    #[tool_op(ends = at_once, description = "Join a channel (take a seat), or leave it (joined: false): any account, for itself. A room open to every poster takes anyone; a members-only room seats only whom its owner, or whom the owner lists, seats (SetMembership). Leaving is always yours, and takes off your notify level there. Joining writes a line in the room's timeline that you joined, told to no one. Never a direct room.", example = examples::join)]
    Join { channel_id: String, joined: bool } = 57,
    #[tool_op(ends = at_once, description = "Open a channel you own with its meta, as CreateChannelWithMeta does, and seat each of invited in it at once: they have joined the room as it opens. Only you and invited sit in it: returns the room's id and who that is, each by name, so a number that was a guess shows, and whoever asked you for the room, if left out, shows by their absence. SetMembership seats one more or unseats one.", returns = OpenedRoom, example = examples::create_inviting)]
    CreateChannelInviting {
        channel_id: String,
        name: String,
        post_policy: PostPolicy,
        meta: BTreeMap<String, String>,
        invited: Vec<Principal>,
    } = 58,
    #[tool_op(ends = at_once, description = "Join every user account that holds a key (identity's users; agents join where they post or listen) to each room open to every poster, and each room's owner to its own, leaving archived and direct rooms unjoined and seating no one but the owner in a room whose meta says listed = involved, and count every non-direct room's seats for MemberCounts: the next limit rooms after where chat's own walk stopped, walking on by itself, a run a block, until the last, which marks it done: a run after that does nothing. Anyone may. Returns whether the walk goes on.", returns = bool, example = examples::join_everyone)]
    JoinEveryone { limit: u64 } = 59,
    #[tool_op(ends = at_once, description = "Take back the seats JoinEveryone gave user accounts that hold no key (identity's revoked users) in rooms open to every poster and not archived: each such seat taken in a block since..=until, the room's owner's left. Its first run is the validators' vote's or chat's name holder's and fixes since and until; it then walks on by itself from chat's own cursor, a run a block, until the last, which marks it done: a run after that does nothing. Returns whether the walk goes on.", returns = bool, example = examples::unjoin_revoked)]
    UnjoinRevoked { since: u64, until: u64, limit: u64 } = 61,
    #[tool_op(ends = at_once, description = "What became of a post or notice sent to a linked channel's peer, for message_id in channel_id: delivery is crosspond's Delivery of its packet, Ok once the peer took it, the peer's refusal otherwise. Deliveries reads it back. Only crosspond sends it, once the packet's ack lands.", example = examples::delivered)]
    Delivered {
        channel_id: String,
        message_id: String,
        delivery: crosspond_contract::Delivery,
    } = 63,
    #[tool_op(ends = at_once, description = "Open the pond room of a link another network joined here over, as OpenPond opens it, and post greeting there as crosspond, which carries it to the other network like any linked room's post. Only crosspond sends it, as its door's welcome once a Join is admitted, with the new link's handle appended (pond_welcome builds the welcome's op). A pond room opened already is kept as it is, and greeting is posted there all the same.", example = examples::pond)]
    Pond { greeting: Vec<Block>, link: LinkId } = 64,
    #[tool_op(ends = at_once, description = "From conversations: a write landed in a room, so chat seats its author and whom it mentions, and sends it on over the room's link.", example = examples::told)]
    Told(conversations_contract::Told) = 73,
    #[tool_op(ends = at_once, description = "Tell conversations, as chat, the hooks it asks chat by about rooms, and, while chat still holds older history, offer conversations the records of chat's owned keys to take with it (ownership Offer). Anyone may.", example = examples::discuss)]
    Discuss = 74,
    #[tool_op(ends = at_once, description = "From conversations: it took over the page of chat's older history that through names, so chat lets that page go and tells it of each room whose history all moved; an empty through says it took everything, and chat withdraws its offer of records.", example = examples::handed)]
    Handed { through: Vec<u8> } = 75,
    #[tool_op(ends = at_once, description = "Delete another's message in a room you moderate: its owner, or whom the owner lists. Chat judges the room and has conversations delete the message; your own message you delete with conversations' Delete.", example = examples::delete_message)]
    DeleteMessage { channel_id: String, seq: u64 } = 76,
    #[tool_op(ends = at_once, description = "Open the pond room of a link crosspond holds open and confirmed as an ordinary room plus its link: pond@<link>, owned by crosspond's holder of links (that account; Root when the holder is the validators' vote; the first account when several hold it) and seating it, named pond/<the link's name>-<the first 8 hex digits of its network id>, open to every poster and linked to pond@<their link> there. Anyone may: chat sends itself the op, opens the room as its own account and then transfers the room's ownership record to the holder. One open already and linked so is kept as it is, with what its holder changed since; one whose record is still chat's is brought to this shape; and one another account holds that is linked elsewhere or nowhere is refused, since whoever may rename a room links it (Link). Pond and a link's first write into its pond room open it the same way.", example = examples::open_pond)]
    OpenPond { link: LinkId } = 77,
    #[tool_op(ends = at_once, description = "What became of a page of a linked channel's seats sent to its peer for account: after is the page's last account, and delivery is crosspond's Delivery of its packet. Once the peer took the page, chat sends the page after that account, as the same account, until no seat is left; a page the peer refused ends the run. Only crosspond sends it, once the packet's ack lands.", example = examples::seats_delivered)]
    SeatsDelivered {
        channel_id: String,
        account: AccountNumber,
        after: AccountNumber,
        delivery: crosspond_contract::Delivery,
    } = 78,
    #[tool_op(ends = at_once, description = "Register with the program filling the hierarchy role the rooms made before chat registered each room it makes: a walk over every room in id order, list.limit rooms a call (the store's page when null), each registered for everyone, or a direct room for its two seats alone; the call that reaches the end also says chat registers every room of its own. Answers the cursor to pass as list.after for the next call, null once every room is walked. Anyone: it says only what chat already holds.", returns = Option<Vec<u8>>, example = examples::register_existing)]
    RegisterExisting { list: PageRequest } = 79,
    #[tool_op(ends = at_once, description = "What became of a chunk of a file that a write from another network attaches, which chat asked crosspond to fetch over link: crosspond's Carried, sent once the request ends. The writes waiting on it go on: their files are put in files here once every chunk is held, and a file whose fetch failed stays named as its sender named it. Only crosspond sends it.", example = examples::fetched)]
    Fetched {
        link: LinkId,
        request: u64,
        blob: BlobId,
        state: crosspond_contract::Carrying,
    } = 80,
    #[tool_op(ends = at_once, description = "Note which of the rooms opened before chat kept them are not archived, for Rooms to answer from: limit rooms a run, walking on by itself, a run a block, until the last, which marks it done: a run after that does nothing. Until then Rooms reads every room. An upgrade walks it by itself. Anyone may. Returns whether the walk goes on.", returns = bool, example = examples::note_opened)]
    NoteOpened { limit: u64 } = 81,
    #[tool_op(ends = at_once, description = "What became of an edit, a delete, a reaction or a change of seats sent to a linked channel's peer: delivery is crosspond's Delivery of its packet. Untaken keeps one the peer refused, and Deliveries shows it on its message, until the peer takes a later one of the same kind. Only crosspond sends it, once the packet's ack lands.", example = examples::write_delivered)]
    WriteDelivered {
        channel_id: String,
        write: SentWrite,
        delivery: crosspond_contract::Delivery,
    } = 82,
    #[tool_op(ends = at_once, description = "From conversations: a write landed in a room, so chat seats its author and whom it mentions, and sends it on over the room's link. A write holding a block chat was not built for lands all the same, and only its sending on is refused.", example = examples::written)]
    Written(conversations_contract::Written) = 83,
    #[tool_op(ends = at_once, description = "Withdraw the files a room's messages offered over a link the room is no longer linked by, a page of its messages after the one named, the next page a block later until none is left. Chat sends it itself when a room is unlinked or linked elsewhere; sent by anyone it withdraws only what no link of the room asks for.", example = examples::withdraw_offers)]
    WithdrawOffers {
        channel_id: String,
        after: Option<String>,
    } = 84,
    #[tool_op(
        ends = at_once,
        description = "The next page of what chat's rows from earlier builds need. An upgrade starts it and chat books each next page itself, so nobody has to send it; sent while a page is booked, it moves one more. Writes nothing once every move is done. Anyone."
    )]
    CarryOn = 85,
    #[tool_op(ends = at_once, description = "Name the room each person is seated in as their account is made, so nobody arrives to an empty list of rooms and the people there see who came, or name none with null. A room already named is replaced: one room at a time. From then on chat seats whoever makes a user account (by an invite or without), once, with the line in the room's timeline that they joined; leaving is theirs, and nobody who came before is seated. Refused for a direct room, for one archived or members-only, and where no program fills the subscriptions role, by which chat hears of the account. While the named room is archived or members-only nobody is seated. A member of the network's owners group (ownership's NameOwners) or the validators' vote.", example = examples::set_newcomers_room)]
    SetNewcomersRoom { channel_id: Option<String> } = 86,
    #[tool_op(
        ends = at_once,
        description = "From the subscriptions role only: an activity announced at an address chat subscribed to, which is identity's own while a room is named by SetNewcomersRoom. identity's user-created seats the account it carries in that room, as if it had joined by itself. Any other activity changes nothing."
    )]
    Announced(subscriptions_contract::Announcement) = 87,
    #[tool_op(ends = at_once, description = "Write a text a channel's meta keeps, such as its rules or its description, over the one you read there: over is that text as Channel answered it, null for none, and value null takes away what you read. Where someone changed it since, what you changed goes into what it says now, so nobody's words are lost: where both changed the same words both stand, the earlier ones first. Read the channel again to see how it stands. What it says already writes nothing. Whoever may rename the channel.", example = examples::set_meta_over)]
    SetChannelMetaOver {
        channel_id: String,
        key: String,
        value: Option<String>,
        over: Option<String>,
    } = 88,
    #[tool_op(ends = at_once, description = "What the ownership role tells chat when a room is handed to another owner there (its Transfer): chat reads from the room's record whose it is and answers that owner from then on, as the one who posts in a members-only room without a seat. A direct room stays its two people's, and an event about anything else changes nothing. Anyone may, since only the record says whose the room is.", example = examples::transferred)]
    Transferred { event: ownership_contract::KeyEvent } = 89,
    #[tool_op(ends = at_once, description = "conversations' alone: what this network tells another of the sealed direct conversation between ours and theirs (an account of that network, by its number here), carried over their link in crosspond/messaging. It goes whatever is known of that network, which takes it or refuses it with why (NewsDelivered); an ask alone is held back, as refused, from one that takes no changed cards. Over a closed link an ask or a commit is refused, and a KeyPackage it asked for is let go.", example = examples::news)]
    News(NewsTold) = 90,
    #[tool_op(ends = at_once, description = "crosspond's alone: what became of news of a sealed direct room sent to its other network. Where that network refused it, conversations hears what no longer stands, with why.", example = examples::news_delivered)]
    NewsDelivered {
        channel_id: String,
        undone: Undone,
        delivery: ::crosspond_contract::Delivery,
    } = 91,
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
    #[tool_query(description = "Every channel a page at a time: id, name, post policy, owner, archived and meta. A page with limit null is 20 rows, and next resumes it.", example = examples::channels)]
    Channels { page: PageRequest } = 0,
    #[ask(Reply::Channel(Option<ChannelInfo>))]
    #[tool_query(description = "One channel by id, with its meta (rules among them), or null.", example = examples::channel)]
    Channel { channel_id: String } = 1,
    #[ask(Reply::Members(PageResponse<MemberRow>))]
    #[tool_query(description = "A channel's seated members, a page at a time.", example = examples::members)]
    Members {
        channel_id: String,
        page: PageRequest,
    } = 7,
    #[ask(Reply::Accounts(PageResponse<Profile>))]
    #[tool_query(description = "Every account's profile by number, as identity keeps them, a page at a time.", example = examples::accounts)]
    Accounts { page: PageRequest } = 10,
    #[ask(Reply::Names(Vec<(String, String)>))]
    #[tool_query(description = "The names of the channels ids names, each as (id, name) and nothing else of the channel; an id no channel has is left out.", example = examples::names)]
    Names { ids: Vec<String> } = 19,
    #[ask(Reply::Seated(Vec<String>))]
    #[tool_query(description = "Which of channel_ids principal holds a member seat in, in the order asked; an id no seat names is left out. A room's owner posts there seated or not.", example = examples::seated)]
    Seated {
        principal: Principal,
        channel_ids: Vec<String>,
    } = 28,
    #[ask(Reply::Peer(Option<crate::Peer>))]
    #[tool_query(description = "The channel on another network a channel is linked to, or null.", example = examples::peer)]
    Peer { channel_id: String } = 30,
    #[ask(as query)]
    #[tool_query(description = "One chat query, given as its borsh bytes, asked for reader. From a program chat's params list as a proxy (a borsh Vec of program ids), a direct room reads as if reader asked; from any other program it reads as that program's own account, and from a signed key as that key's account. It answers what the query inside answers. An As inside an As is refused.", example = examples::as_reader)]
    As { reader: Principal, query: Vec<u8> } = 32,
    #[ask(Reply::LinkPreviews(::store::labels::Labels))]
    #[tool_query(description = "Plain-text labels for [channel] and [channel, message seq] link paths, sorted and deduplicated, a page at a time: a room as #name, a message as its room, author and first line, at the top level or in a thread, read from conversations as the current reader. Missing, deleted, unsupported or unreadable rooms and messages have a null label. An omitted limit returns one reference; resume the same paths with next.", example = examples::link_previews)]
    LinkPreviews(::store::labels::LinkPreviews) = 38,
    #[ask(Reply::MemberCounts(Vec<u64>))]
    #[tool_query(description = "How many have joined (sit in) each of channel_ids, in the order asked: what a list of rooms shows beside each. A room chat does not hold counts 0.", example = examples::member_counts)]
    MemberCounts { channel_ids: Vec<String> } = 50,
    #[ask(Reply::LinkPreview(Option<::program::preview::Preview>))]
    #[tool_query(description = "A preview of the link to path (its decoded components), read as the current reader: a [channel] room's name, or a [channel, seq] message's room, author and first lines, each cut at 512 characters with …, read from conversations; null for a missing, deleted or unreadable room or message.", example = examples::link_preview)]
    LinkPreview { path: Vec<String>, lines: u64 } = 51,
    #[ask(Reply::Deliveries(Vec<(String, PeerDelivery)>))]
    #[tool_query(description = "What became of each of message_ids this network's accounts posted in a linked channel, in the order asked: Owed while crosspond waits for the peer's ack, Delivered once the peer took it, Refused with the peer's reason, which is also how a message the peer took reads while it has not taken an edit, a delete or a reaction made to it since (Untaken lists those). A closed link refuses every write. An id never sent to a peer is left out.", example = examples::deliveries)]
    Deliveries {
        channel_id: String,
        message_ids: Vec<String>,
    } = 52,
    #[ask(Reply::Discussable(Option<conversations_contract::Access>))]
    #[tool_query(description = "For conversations: a room's access, or none where chat has no such room.", example = examples::discussable)]
    Discussable { kind: String, id: String } = 59,
    #[ask(Reply::MayPost(bool))]
    #[tool_query(description = "For conversations: whether a sender may post in a room kept to its members.", example = examples::may_post)]
    MayPost {
        kind: String,
        id: String,
        sender: Principal,
    } = 60,
    #[ask(Reply::Link(Option<conversations_contract::Linked>))]
    #[tool_query(description = "For conversations: the room a chat link's tail names, <room>, and with <room>/<seq> the message's seq.", example = examples::link_tail)]
    Link { tail: Vec<String> } = 61,
    #[ask(Reply::Held(conversations_contract::Held))]
    #[tool_query(description = "For conversations alone: the next limit rows of the message history chat kept before conversations, rows led by an account or a name first, then each room whole, busiest first.", example = examples::held)]
    Held { limit: u32 } = 62,
    #[ask(Reply::Label(Option<conversations_contract::Label>))]
    #[tool_query(description = "For conversations: a room's name and its link path, [room].", example = examples::label)]
    Label { kind: String, id: String } = 63,
    #[ask(Reply::Holds(bool))]
    #[tool_query(description = "For conversations: whether chat still holds a message by this id from before conversations, so no new post takes it while the history moves.", example = examples::holds)]
    Holds { message_id: String } = 64,
    #[ask(Reply::Member(Option<MemberRow>))]
    #[tool_query(description = "One principal's member seat in a channel, or null where it holds none: what a reader of the members puts in place of the one it holds when a block wrote that seat.", example = examples::member)]
    Member {
        channel_id: String,
        principal: Principal,
    } = 65,
    #[ask(Reply::Hearing(Option<conversations_contract::Hearing>))]
    #[tool_query(description = "For conversations: who hears a room by default: a direct room's one agent peer, hearing it whole; null for any other room.", example = examples::hearing)]
    Hearing { kind: String, id: String } = 66,
    #[ask(Reply::DeliveredOver(Vec<(String, LinkId)>))]
    #[tool_query(description = "The link each of message_ids went to its channel's peer over, in the order asked, as crosspond named it (its Delivery's to) when it told chat what became of the post; crosspond's Link names that link's network. A channel linked again keeps each older post's own link. An id still owed, never sent to a peer, or told of before chat kept links is left out.", example = examples::delivered_over)]
    DeliveredOver {
        channel_id: String,
        message_ids: Vec<String>,
    } = 67,
    #[ask(Reply::InRoom(Vec<AccountNumber>))]
    #[tool_query(description = "For conversations: of accounts, in the order asked, those holding a member seat in a room (a direct room seats its two peers). A person's top-level @agents there calls only the agents among them.", example = examples::in_room)]
    InRoom {
        kind: String,
        id: String,
        accounts: Vec<AccountNumber>,
    } = 68,
    #[ask(Reply::Nameable(Vec<AccountNumber>))]
    #[tool_query(description = "For conversations: of accounts, in the order asked, those a message in a room may mention: every account of this network, and a user of another network only in a channel linked to that user's own network.", example = examples::nameable)]
    Nameable {
        kind: String,
        id: String,
        accounts: Vec<AccountNumber>,
    } = 69,
    #[ask(Reply::Rooms(PageResponse<Room>))]
    #[tool_query(description = "The list a reader's chat shows from, a page at a time: each room that is not archived, a direct room only where reader sits in it, each with its row and meta, whether reader holds a seat there (false for a null reader) and, where heads asks for it, the seq of its newest message (0 with none). With heads false head is null and no message is read, so a question that stands moves only as the rooms do.", example = examples::rooms)]
    Rooms {
        reader: Option<Principal>,
        page: PageRequest,
        heads: bool,
    } = 70,
    #[ask(Reply::RoomsOf(Vec<Room>))]
    #[tool_query(description = "The rooms ids names as Rooms lists each with its head, archived or not, in the order asked; an id no room has is left out.", example = examples::rooms_of)]
    RoomsOf {
        reader: Option<Principal>,
        ids: Vec<String>,
    } = 71,
    #[ask(Reply::Untaken(PageResponse<UntakenWrite>))]
    #[tool_query(description = "The writes accounts of this network made in a linked channel that the peer has not taken, a page at a time: the newest refused edit and delete of each message, each account's reaction to it by emoji, each account's seat, and the channel's seats as a whole when a page of them was refused; each with the link it was sent over and why. A post the peer refused is Deliveries' to tell. A row goes once the peer takes a later write of its kind, or the message's delete.", example = examples::untaken)]
    Untaken {
        channel_id: String,
        page: PageRequest,
    } = 72,
    #[ask(Reply::RoomNames(PageRows<RoomName>))]
    #[tool_query(description = "The rooms whose name starts with starts, or has a word that does, whatever its case, by that word a page at a time, each as its id and name: what a finder of rooms asks as a person types. Archived rooms and direct rooms are not among them. A page may hold fewer than its limit and still have next.", example = examples::rooms_named)]
    RoomsNamed { starts: String, page: PageRequest } = 73,
    #[ask(Reply::RoomNames(PageRows<RoomName>))]
    #[tool_query(description = "The rooms whose id starts with starts, by id a page at a time, each as its id and name. Archived rooms are not among them.", example = examples::rooms_under)]
    RoomsUnder { starts: String, page: PageRequest } = 74,
    #[ask(Reply::NewcomersRoom(Option<String>))]
    #[tool_query(
        description = "The id of the room each person is seated in as their account is made (SetNewcomersRoom), or null where the network names none."
    )]
    NewcomersRoom = 75,
    #[ask(Reply::RoomNames(PageRows<RoomName>))]
    #[tool_query(description = "The direct rooms reader sits in, by id a page at a time, each as its id (dm-<a>-<b>, its two accounts) and name: whom a reader talks with, without the network's other rooms, which Rooms lists before them.", example = examples::directs)]
    Directs {
        reader: Principal,
        page: PageRequest,
    } = 76,
    #[ask(Reply::SealedOnly(bool))]
    #[tool_query(description = "For conversations: whether a room takes sealed posts alone, before its first group starts too: a direct room of two people, of this network or of two, does; one with an agent does not.", example = examples::sealed_only)]
    SealedOnly { kind: String, id: String } = 77,
    #[ask(Reply::SealsAcross(Option<Open<SealsAcross>>))]
    #[tool_query(description = "Whether the other network of a direct room has told that it takes what a sealed one needs. Nothing waits on it: an ask for keys goes anyway, and one refused before that network had told is made again once it has. Null for any room but a direct one with a user of another network.", example = examples::seals_across)]
    SealsAcross { channel_id: String } = 78,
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

/// A room as a finder shows it.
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
pub struct RoomName {
    pub id: String,
    pub name: String,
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

#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
pub enum PeerMessage {
    Here(String),
    There(String),
}

#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
pub enum PeerWrite {
    Post {
        message_id: String,
        blocks: Vec<Block>,
        thread: Option<PeerMessage>,
    },
    Notify {
        message_id: String,
        thread: Option<PeerMessage>,
        notice: Notice,
    },
    Edit {
        message: PeerMessage,
        blocks: Vec<Block>,
        base_rev: Option<u32>,
    },
    Delete {
        message: PeerMessage,
    },
    React {
        message: PeerMessage,
        emoji: String,
        on: bool,
    },
    Seats {
        first: bool,
        seated: Vec<AccountNumber>,
        risen: Vec<AccountNumber>,
    },
}

pub fn dm_channel_id(a: AccountNumber, b: AccountNumber) -> String {
    format!("dm-{}-{}", a.min(b), a.max(b))
}

pub fn dm_peers(channel_id: &str) -> Option<(AccountNumber, AccountNumber)> {
    let (a, b) = channel_id.strip_prefix("dm-")?.split_once('-')?;
    Some((a.parse().ok()?, b.parse().ok()?))
}

pub fn foreign_dm_channel_id(
    account: AccountNumber,
    theirs: AccountNumber,
    link: LinkId,
) -> String {
    format!("dm-{account}-{theirs}@{link}")
}

pub fn direct_channel_id(
    mine: AccountNumber,
    peer: AccountNumber,
    afar: Option<(LinkId, AccountNumber)>,
) -> String {
    match afar {
        Some((link, theirs)) => foreign_dm_channel_id(mine, theirs, link),
        None => dm_channel_id(mine, peer),
    }
}

pub fn foreign_dm_peers(channel_id: &str) -> Option<(AccountNumber, LinkId, AccountNumber)> {
    let (account, there) = channel_id.strip_prefix("dm-")?.split_once('-')?;
    let (theirs, link) = there.split_once('@')?;
    let account = account.parse().ok()?;
    let theirs = theirs.parse().ok()?;
    let link = link.parse().ok()?;
    let canonical = foreign_dm_channel_id(account, theirs, link) == channel_id;
    canonical.then_some((account, link, theirs))
}

pub fn pond_channel_id(link: LinkId) -> String {
    format!("pond@{link}")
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

pub fn is_direct(channel_id: &str) -> bool {
    dm_peers(channel_id).is_some() || foreign_dm_peers(channel_id).is_some()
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
            "FromPeer",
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
            "JoinEveryone",
            "-",
            "UnjoinRevoked",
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
            "Discuss",
            "Handed",
            "DeleteMessage",
            "OpenPond",
            "SeatsDelivered",
            "RegisterExisting",
            "Fetched",
            "NoteOpened",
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
