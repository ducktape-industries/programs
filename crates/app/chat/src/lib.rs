//! The `chat` program: channels, messages, threads, reactions, and members.
//!
//! A write is an [`Op`], a read a [`Query`] answered by a [`Reply`], all
//! borsh, the same types `chat-view` links. The acting [`Principal`] is the
//! sender the host resolved (`ctx.sender()`): a signed frame is the account its
//! key holds (a key that holds none writes nothing). The layout, in reading order:
//!
//! - `lib.rs` (here): the types on the wire and the rows they carry
//! - `program.rs`: [`Chat`], the program: the signer resolved, then one match
//!   over every op and one over every query
//! - `state.rs`: every table the program keeps, declared once, and how a
//!   message row is stored
//! - `rules.rs`: the checks an op passes before it writes
//! - `ops.rs`: one short function per op
//! - `origin.rs`: the identity role's roster
//! - `queries.rs`: one short function per question
//! - `text.rs`: what search and tags read out of a message, at read time
//! - `mentions.rs`: a typed `@name` made the mention of the one account
//!   that holds the name, as a message is posted or edited
//! - `view.rs`: the reads a view makes of chat, folded into [`view::Names`]
//! - `description.rs`: [`describe()`], an op in a person's words
//!
//! The program runs over `program`'s contexts, so a native test runs it over
//! [`program::MockHost`] exactly as the host does. The `program` feature adds
//! its wasm exports.
mod adopt;
mod answers;
pub use answers::Answer;
mod arrivals;
pub use arrivals::{JOINED, joined_by};
pub mod asking;
mod attached;
pub mod attributed;
pub mod citations;
mod concerned;
mod custom_emoji;
mod description;
#[cfg(feature = "document")]
pub mod document;
mod emoji;
mod examples;
mod gate;
mod index;
mod joined;
mod leases;
mod linked;
mod listen;
mod live;
mod mentions;
pub use mentions::names_an_account;
pub mod message;
pub mod notice;
pub mod open_asks;
mod unjoined;
pub use open_asks::AskPlace;
pub mod read;
pub use read::{ReadCount, ReadPosition, UnreadPlace};
mod ops;
mod order;
mod origin;
mod previews;
mod program;
mod queries;
mod quoted;
mod reader;
mod room_names;
mod rules;
mod saved;
pub use saved::SavedMessage;
mod sealed;
mod state;
#[cfg(test)]
mod tests;
mod text;
mod unspaced;
pub mod view;

use std::collections::BTreeMap;

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use serde::{Deserialize, Serialize};

pub use ::program::{AccountNumber, BlobId, NetworkId, Principal};
pub use abi::hex;
pub use abi::role::crosspond::LinkId;
pub use abi::role::identity::{Category, FOREIGN, Kind, Profile, Standing};
pub use description::describe;
pub use gate::message_key;
pub use linked::{copied, copy_id, foreign_handle, foreign_of, is_foreign};
pub use live::typing_room;
pub use message::{
    Block, Citation, CitationSource, EveryBlock, ListMarker, Mark, Notice, RoomMention, Span,
    every_block, list_depths, list_item, parse_message,
};
pub use program::Chat;
pub use queries::{replies_after, roots_below, text_search_after};
pub use store::{Cursor, PageRequest, PageResponse};
pub use text::{
    around_matches, notice_text, plain_text, search_terms, sentences_holding, tag_ranges, tags,
};

/// Every table chat keeps, as a block's writes name them: what a follower
/// of `program.changes` plays back in a test to say which a block touched.
pub mod tables {
    pub use crate::state::{
        ANSWERED, ANSWERS, ASK_THREADS, CHANNEL_META, CHANNELS, COMMITS, EMOJIS, GROUPS, HEADS,
        INDEX_BUILT, KEY_PACKAGES, LEASES, LISTENERS, LISTENING, MEMBERS, MENTIONED, MESSAGE_IDS,
        MESSAGES, MLS_BODIES, NOTICES, OPEN_ASKS, PARTICIPANTS, PEERS, PLACE_WATCHERS, POSTED,
        POSTED_IN, POSTED_IN_FILLED, REACTIONS, REPLIES, ROOM_EPOCHS, ROOM_NAMES, ROOM_WORDS,
        ROOTS, SAVED, SAVED_AT, SEALED_BODIES, SWEPT, WAITING_SINCE, WELCOMES, WORDS, WRAPS,
    };
}

/// The name this program runs under.
pub const PROGRAM: &str = "chat";

pub const ROLE: &str = "chat";

// The channel meta key a room's rules sit under: the text itself, or a files path whose file
// holds them (README, "Channel meta"). Readers respect them; nothing enforces them.
pub const RULES: &str = "rules";

pub const LISTED: &str = "listed";

pub const INVOLVED: &str = "involved";

pub const SEALED: &str = "🔒 Sealed message";

pub use ::program::view_sign::VIEW_SIGN;

pub fn group_id(chain_id: &[u8], channel_id: &str) -> Vec<u8> {
    abi::encode(&(chain_id.to_vec(), channel_id.to_owned()))
}

pub fn credential(chain_id: &[u8], account: AccountNumber) -> Vec<u8> {
    abi::encode(&(chain_id.to_vec(), account))
}

/// A write. The enum only grows at its end (see `op_variants_only_append`).
#[derive(
    BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq, ::program::Described,
)]
#[tool_about(
    "Channels, direct rooms, messages, threads, reactions and who hears each room. A message is markdown blocks; read one back as `text`."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(description = "Open a channel you own, and join it (a seat). channel_id has no '/', and an id with ':' belongs to the program its prefix names; `dm-` ids open only through CreateDmChannel. Open lets anyone post; MembersOnly lets you and its members. Once the network names its rooms (SetRoomNames), name matches one of its patterns, unless channel_id is a program's own.", example = examples::create)]
    CreateChannel {
        channel_id: String,
        name: String,
        post_policy: PostPolicy,
    },
    /// A members-only room between the actor's account and `counterpart`,
    /// id [`dm_channel_id`]; creating it twice is a no-op. The only way a
    /// dm id opens.
    #[tool_op(description = "Open the members-only room between you and counterpart, id `dm-<lower>-<higher>`. Only the two of you see it in the app, but its text is public on chain like every message's: a secret never goes in a plain post. Only a sealed room (SealGroup, PostMls) hides one. Opening it again does nothing.", example = examples::dm)]
    CreateDmChannel {
        counterpart: AccountNumber,
        name: String,
    },
    #[tool_op(description = "Rename a channel. Its owner, or whom the owner lists; never a direct room. Once the network names its rooms (SetRoomNames), name matches one of its patterns, unless the channel's id is a program's own.", example = examples::rename)]
    RenameChannel { channel_id: String, name: String },
    #[tool_op(description = "Archive a channel (no one posts there) or bring it back. Archiving ends every hold in it. Its owner, or whom the owner lists; never a direct room.", example = examples::archive)]
    SetChannelArchived { channel_id: String, archived: bool },
    /// `thread` names the root this message replies to.
    #[tool_op(description = "Post in a channel, or reply in a thread when thread is its root's seq or a reply's in it, which lands under the root. message_id is yours to choose, unique across chat, no '/'; a second post with it is refused. blocks are markdown as Paragraph spans with marks (Bold, Italic, Code, Link, Mention), Quote, Code, Divider. Posting needs the room open to you and not archived.", example = examples::post)]
    PostMessage {
        channel_id: String,
        message_id: String,
        blocks: Vec<Block>,
        thread: Option<u64>,
    },
    /// `base_rev` is what the editor started from, recorded, never judged.
    #[tool_op(description = "Replace a message's blocks. Its author, or whom the author lists. base_rev is the rev you edited from, recorded and never judged.", example = examples::edit)]
    EditMessage {
        channel_id: String,
        seq: u64,
        blocks: Vec<Block>,
        base_rev: Option<u32>,
    },
    #[tool_op(description = "Delete a message, leaving a tombstone. Its author, or the channel's owner.", example = examples::delete)]
    DeleteMessage { channel_id: String, seq: u64 },
    #[tool_op(description = "React to a message as yourself with one emoji: a fully-qualified Unicode emoji, like 👍, or a custom emoji the network holds (Emojis lists them), written :name:. A held emoji's bare name is taken as :name:; anything else is refused, saying why. A sealed room takes only Unicode's.", example = examples::react)]
    AddReaction {
        channel_id: String,
        seq: u64,
        emoji: String,
    },
    #[tool_op(description = "Take back your own reaction: named as it reads, or in a form AddReaction takes.", example = examples::unreact)]
    RemoveReaction {
        channel_id: String,
        seq: u64,
        emoji: String,
    },
    #[tool_op(description = "Seat or unseat a principal in a channel's members: a seat is having joined the room. Anyone seats anyone in a room open to every poster (an invite); seating in a members-only room, and unseating another, are its owner's, or whom the owner lists. Unseating takes off what the room's notify level was for the principal, and ends the holds of someone who may then no longer post there. Join is how an account joins or leaves by itself. Seating someone new writes a line in the room's timeline that they joined and who added them, told to no one. In a sealed room only a person is seated, and a seat or an unseat of a reader holding a leaf marks the room Behind until a Commit. Never a direct room.", example = examples::seat)]
    SetMembership {
        channel_id: String,
        principal: Principal,
        member: bool,
    },
    #[tool_op(description = "CreateChannel with its meta set at once: text keys to text values, such as rules.", example = examples::create_with_meta)]
    CreateChannelWithMeta {
        channel_id: String,
        name: String,
        post_policy: PostPolicy,
        meta: BTreeMap<String, String>,
    },
    #[tool_op(description = "Set one meta key of a channel, such as rules: how to talk there, as the text or a files path holding it. Whoever may rename it.", example = examples::set_meta)]
    SetChannelMeta {
        channel_id: String,
        key: String,
        value: String,
    },
    #[tool_op(description = "Remove one meta key. Whoever may rename the channel.", example = examples::remove_meta)]
    RemoveChannelMeta { channel_id: String, key: String },
    #[tool_op(description = "Set your notify level for a channel to All: every new message tells you (or stop: back to Mentions, the default). In a room open to every poster it joins you too. It takes off what SetNotices set there.", example = examples::listen)]
    Listen { channel_id: String, listening: bool } = 14,
    #[tool_op(description = "Set your notify level for a channel below All: Mentions, the default (null too), tells you what mentions you or calls the room (@channel, @here, @all), what is written to you in a direct room, and replies in threads you are in; Off tells you nothing. It stops your listening there.", example = examples::notices)]
    SetNotices {
        channel_id: String,
        notices: Option<Notices>,
    } = 16,
    #[tool_op(description = "One-time backfill of owners for chat's rows with no owner record, or left on their owner's built-in Open, linked as the access program enforces them now. It walks on by itself, one page a block from after; returns the key the next page starts after, or null when that was the last.", returns = Option<Vec<u8>>, example = examples::adopt)]
    AdoptOwners {
        kind: String,
        after: Option<Vec<u8>>,
        limit: u64,
    },
    // hears every new message of `channel_id` for the sender's wait (a `watch` relation), leaving
    // what it chose for the room as it is
    #[tool_op(description = "Hear every new message of a channel for a wait, leaving what you chose for the room as it is.", example = examples::watch)]
    Watch { channel_id: String, watching: bool } = 20,
    // `PostMessage` with its blocks parsed here from `text` (`parse_message`), for a writer that
    // has text in hand
    #[tool_op(description = "Post text in a channel, or reply in a thread when thread is its root's seq or a reply's in it, which lands under the root. text is markdown as chat's composer writes it: **bold**, *italic*, `code`, fenced code, > quotes, --- dividers, links, and <@N> to mention account N; each line is its own paragraph. message_id is yours to choose, unique across chat, no '/'; a second post with it is refused. Posting needs the room open to you and not archived.", example = examples::post_text)]
    Post {
        channel_id: String,
        message_id: String,
        text: String,
        thread: Option<u64>,
    } = 24,
    #[tool_op(description = "Choose for several accounts at once what a channel tells them: listening true hears every message, else notices cuts it as SetNotices does (null: chat's default). Each account is you or one you manage in identity; all are written or none, and listening with notices set is refused.", example = examples::choose_for_many)]
    ChooseForMany {
        accounts: Vec<AccountNumber>,
        channel_id: String,
        listening: bool,
        notices: Option<Notices>,
    },
    #[tool_op(description = "Post a notice: a module's status line (a pod ended, a check failed, a change merged) told only to the accounts it concerns, and to a wait watching the room; everyone else sees it in the room and is not told. notice is kind (the module's word for what it reports, such as pod), group (notices of one author in one room under one group are one thing's states, such as a run's start and end), subject (what it is about, in words), link (a whole link to it, or a path on the reader's own chain, <program>/<tail>, which the reader puts its chain in front of; or null), status (Note, Running, Passed or Failed), detail (one line) and concerns (account numbers). A notice is never edited: post its next state as a new notice under the same group. message_id and thread are as PostMessage's, and it needs the room open to you and not archived.", example = examples::notify)]
    Notify {
        channel_id: String,
        message_id: String,
        thread: Option<u64>,
        notice: Notice,
    },
    #[tool_op(description = "Hold a place: a channel's foot, or a thread when thread is its root's seq (a reply's stands for its root). Granted while no one else holds that exact place; taking one you already hold is ok, and one anyone else holds is refused busy, naming who. Allowed where you may post. Your post there, Release, Break, an archive of the room or an unseat that takes your posting there ends it, and it never stops anyone posting.", example = examples::take)]
    Take {
        channel_id: String,
        thread: Option<u64>,
    },
    #[tool_op(description = "Let go of a place you hold: a channel's foot, or a thread when thread is its root's seq (a reply's stands for its root). Letting go of one you do not hold does nothing.", example = examples::release)]
    Release {
        channel_id: String,
        thread: Option<u64>,
    },
    #[tool_op(description = "From a program only: be told each time a hold ends in any place (a Release, a Break, an archive or an unseat that ends it, or a post that ends its author's hold there), each as a message of deliver followed by PlaceEvent::Cleared { channel_id, thread } in borsh. An empty deliver stops it.", example = examples::watch_places)]
    WatchPlaces { deliver: Vec<u8> },
    #[tool_op(description = "End whatever holds a place, a channel's foot or a thread when thread is its root's seq (a reply's stands for its root): its hold, whoever took it. Whoever may rename the channel.", example = examples::break_place)]
    Break {
        channel_id: String,
        thread: Option<u64>,
    },
    #[tool_op(description = "Set who may post in a channel: Open lets anyone, MembersOnly its owner and its seated members. Going members-only ends the holds of everyone it shuts out. Whoever may rename the channel; never a direct room.", example = examples::set_post_policy)]
    SetPostPolicy {
        channel_id: String,
        post_policy: PostPolicy,
    },
    #[tool_op(description = "Link a channel to its peer, a channel on another network crosspond links this one to (link is crosspond's open link to that network), or unlink it with null. Every post, notice, edit, delete and reaction an account of this network makes in the channel is then sent to the peer through crosspond, as that account; what arrives from another network is never sent on. Each side's owner links their own side. Whoever may rename the channel; never a direct room.", example = examples::link)]
    Link {
        channel_id: String,
        peer: Option<Peer>,
    } = 33,
    #[tool_op(description = "One write a linked channel on another network sends here, run as its author there: a post kept as chat:<link>:<its message_id>, a notice, an edit, a delete or a reaction. A message is named by its id here (Here) or by its id on the sending network (There). Only the account identity issued a user of another network sends it, through crosspond.", example = examples::from_peer)]
    FromPeer {
        channel_id: String,
        write: PeerWrite,
    } = 34,
    #[tool_op(description = "Post a notice as Notify does, with what a person wrote under its line and who acted. text is markdown as Post takes it, written as the blocks after the notice's own (null or blank: the notice alone); a mention in it tells no one, since a notice is told only to its concerns. by, when given, names the account that did what the line reports (an account that exists; never root): it then follows the line's thread as if it had replied there, so it hears the replies under it by chat's own rule, and it is not told of the notice itself. It reaches no one a mention in a reply could not: allowed where Notify is.", example = examples::notify_with)]
    NotifyWith {
        channel_id: String,
        message_id: String,
        thread: Option<u64>,
        notice: Notice,
        by: Option<Principal>,
        text: Option<String>,
    } = 35,
    #[tool_op(description = "Index the messages chat kept before it kept its word index, so a search reads only the messages holding its words: indexes the next limit messages after after (null: the first) and walks on by itself, a run a block, until the last, after which search reads the index. Anyone may; a message indexed twice is indexed as it stands. Returns the key the next run starts after, or null when that was the last.", returns = Option<Vec<u8>>, example = examples::index_text)]
    IndexText { after: Option<Vec<u8>>, limit: u64 } = 43,
    #[tool_op(description = "Refresh the room’s offchain typing permissions from its current read and post policy. Anyone may; this changes no membership or hearing.", example = examples::prepare_live)]
    PrepareLive { channel_id: String },
    #[tool_op(description = "Reply in a thread and show the same message in the channel's timeline too: one message in both, so its edits, delete and reactions are one. thread is its root's seq or a reply's in it, which lands under the root. message_id and blocks are as PostMessage's.", example = examples::post_also_in_channel)]
    PostAlsoInChannel {
        channel_id: String,
        message_id: String,
        blocks: Vec<Block>,
        thread: u64,
    },
    #[tool_op(description = "Open the members-only room between you and a user of another network crosspond holds a confirmed open link to (counterpart: the account identity issued them here), id `dm-<you>-<their account there>@<link>`. What either of you writes there reaches the other through crosspond, and the first write to arrive opens the room on their side. Only the two of you see it in the app, but its text is public on both chains: a secret never goes in a plain post. Opening it again does nothing.", example = examples::foreign_dm)]
    CreateForeignDm {
        counterpart: AccountNumber,
        name: String,
    } = 47,
    #[tool_op(description = "Add a custom emoji to the network's set: :name: then names the picture image, a blob the network holds (put it first), and a view draws it in reactions and message text. name is lowercase letters, digits, _ and -, and names one emoji: one already there is refused. Anyone may; the emoji is its adder's. A reaction names it :name: (its bare name is taken as that), and so does message text.", example = examples::add_emoji)]
    AddEmoji { name: String, image: BlobId },
    #[tool_op(description = "Remove a custom emoji: only whoever added it may. Reactions and text naming it read as :name: again.", example = examples::remove_emoji)]
    RemoveEmoji { name: String },
    #[tool_op(description = "Rewrite the program ids chat stores by the programs role's Renames at height: each renamed place watcher (WatchPlaces) hears places clear under its new id (a watch set there already is kept), over the watchers first..=last (each a program id; null: from the first, or to the last). Anyone: it reads the renames from the programs role, never from its sender, so running it again changes nothing.", example = examples::migrate)]
    Migrate {
        height: u64,
        first: Option<::program::ProgramId>,
        last: Option<::program::ProgramId>,
    },
    #[tool_op(description = "List in PostedIn the rooms accounts wrote in before chat kept that list: reads the first posts chat keeps of the next limit (room, author) pairs after after (null: the first), adds each author account's room PostedIn misses, and walks on by itself, a run a block, until the last, which marks the list filled: a run after that does nothing. Anyone may; running it again adds nothing. Returns the key the next run starts after, or null when that was the last.", returns = Option<Vec<u8>>, example = examples::fill_posted_in)]
    FillPostedIn { after: Option<Vec<u8>>, limit: u64 },
    #[tool_op(description = "Set the names this network's rooms take: each pattern an exact name, or one where * stands for any run of characters (draft/*). CreateChannel, CreateChannelWithMeta and RenameChannel then refuse a name no pattern matches, naming the patterns. A direct room, and a room whose id is a program's own (a ':' id such as forge:<repo>:<n>), is named by what opens it and never checked. The empty list, the default, takes any name. Only the validators' vote or an account holding chat's name (programs Owner) may.", example = examples::set_room_names)]
    SetRoomNames { patterns: Vec<String> },
    #[tool_op(description = "Save a message for yourself, or take it back out (saved: false): Saved lists your saved messages newest saved first, and SavedIn the ones of a room. Saving one already saved, or unsaving one not saved, does nothing; a message chat does not hold is refused. Any account may, for itself.", example = examples::save_message)]
    SaveMessage {
        channel_id: String,
        seq: u64,
        saved: bool,
    },
    #[tool_op(description = "Fold each reaction kept under a custom emoji's bare name, from before AddReaction took one form, into its :name: (a linked room's are left as its peer keeps them): reads the next limit reactions after after (null: the first) and walks on by itself, a run a block, until the last. Anyone may; once folded, a run changes nothing. Returns the key the next run starts after, or null when that was the last.", returns = Option<Vec<u8>>, example = examples::fold_reactions)]
    FoldReactions { after: Option<Vec<u8>>, limit: u64 },
    #[tool_op(description = "Set each thread root's reply_count to its live replies, for roots kept from before a reply's delete lowered it: reads the next limit replies after after (null: the first), recounts the root of each, and walks on by itself, a run a block, until the last. Anyone may; once counted, a run changes nothing. Returns the key the next run starts after, or null when that was the last.", returns = Option<Vec<u8>>, example = examples::count_replies)]
    CountReplies { after: Option<Vec<u8>>, limit: u64 },
    #[tool_op(description = "Note the asks accounts answered before chat kept them (Answered): reads the next limit messages after after (null: the first), and for each ask among them and each account it names that is not its asker and no longer holds it open, notes the first reply that account wrote after it in its thread that is no notice and asks its asker nothing back; walks on by itself, a run a block, until the last. Anyone may; running it again notes nothing new. Returns the key the next run starts after, or null when that was the last.", returns = Option<Vec<u8>>, example = examples::fill_answered)]
    FillAnswered { after: Option<Vec<u8>>, limit: u64 },
    #[tool_op(description = "Join a channel (take a seat), or leave it (joined: false): any account, for itself. A room open to every poster takes anyone; a members-only room seats only whom its owner, or whom the owner lists, seats (SetMembership). Leaving is always yours, and takes off your notify level there. Joining writes a line in the room's timeline that you joined, told to no one. Never a direct room.", example = examples::join)]
    Join { channel_id: String, joined: bool },
    #[tool_op(description = "CreateChannelWithMeta that also seats each of invited at once, beside you: they have joined the room as it opens.", example = examples::create_inviting)]
    CreateChannelInviting {
        channel_id: String,
        name: String,
        post_policy: PostPolicy,
        meta: BTreeMap<String, String>,
        invited: Vec<Principal>,
    },
    #[tool_op(description = "Join every user account that holds a key (identity's users; agents join where they post or listen) to each room open to every poster, and each room's owner to its own, leaving archived and direct rooms unjoined and seating no one but the owner in a room whose meta says listed = involved, and count every non-direct room's seats for MemberCounts: the next limit rooms after where chat's own walk stopped, walking on by itself, a run a block, until the last, which marks it done: a run after that does nothing. Anyone may. Returns whether the walk goes on.", returns = bool, example = examples::join_everyone)]
    JoinEveryone { limit: u64 },
    #[tool_op(description = "Take back the seats JoinEveryone took in rooms whose meta says listed = involved, open to every poster and not archived: each seat taken in a block since..=until, of an account that never wrote in the room's timeline or a thread there, was never mentioned in its threads nor in any of its messages posted since since, does not own it and does not listen to it. Its first run is the validators' vote's or chat's name holder's and fixes since and until; it then walks on by itself from chat's own cursor, a run a block, until the last, which marks it done: a run after that does nothing. Returns whether the walk goes on.", returns = bool, example = examples::unjoin_uninvolved)]
    UnjoinUninvolved { since: u64, until: u64, limit: u64 },
    #[tool_op(description = "Take back the seats JoinEveryone gave user accounts that hold no key (identity's revoked users) in rooms open to every poster and not archived: each such seat taken in a block since..=until, the room's owner's left. Its first run is the validators' vote's or chat's name holder's and fixes since and until; it then walks on by itself from chat's own cursor, a run a block, until the last, which marks it done: a run after that does nothing. Returns whether the walk goes on.", returns = bool, example = examples::unjoin_revoked)]
    UnjoinRevoked { since: u64, until: u64, limit: u64 },
    #[tool_op(description = "Take an ask put to you off your open asks without replying in its thread: the ask at seq in channel_id is no longer open for you, so Asks leaves it out; nothing is posted and Answered notes nothing. A message chat does not hold is refused; an ask not open for you is left as it is. Any account may, for itself.", example = examples::dismiss_ask)]
    DismissAsk { channel_id: String, seq: u64 },
    #[tool_op(description = "What became of a post or notice sent to a linked channel's peer, for message_id in channel_id: delivery is crosspond's Delivery of its packet, Ok once the peer took it, the peer's refusal otherwise. Deliveries reads it back. Only crosspond sends it, once the packet's ack lands.", example = examples::delivered)]
    Delivered {
        channel_id: String,
        message_id: String,
        delivery: abi::role::crosspond::Delivery,
    },
    #[tool_op(description = "Open the pond room of a link another network joined here over: pond@<link>, linked to pond@<their link> on that network, open to every poster, and post greeting there as crosspond, which carries it to the other network like any linked room's post. Only crosspond sends it, as its door's welcome once a Join is admitted, with the new link's handle appended (pond_welcome builds the welcome's op). A pond room opened already is left as it is.", example = examples::pond)]
    Pond { greeting: Vec<Block>, link: LinkId },
    #[tool_op(description = "Close an ask you put for every account it names, as when its answer reached you somewhere other than its thread: the ask at seq in channel_id is no longer open for any of them, so Asks leaves it out; nothing is posted and Answered notes nothing. A message chat does not hold is refused; an ask open for no one is left as it is. Whoever may edit the message: its author, or whom its access list names.", example = examples::close_ask)]
    CloseAsk { channel_id: String, seq: u64 },
    #[tool_op(description = "Publish one-time MLS KeyPackages, and optionally a last-resort one that replaces the device's last, for the device whose key signs this frame: a person's key holding a live chat entry in identity (identity PublishDeviceEntry). Each is a bare RFC 9420 KeyPackage of cipher suite 1 whose leaf signature key is that entry's MLS key and whose basic credential is chat::credential(chain id, account). An add takes a one-time one up; it takes the last-resort one only once none is left.", example = examples::publish_key_packages)]
    PublishKeyPackages {
        key_packages: Vec<Vec<u8>>,
        last_resort: Option<Vec<u8>>,
    },
    #[tool_op(description = "Seal a room for good, or give a room sealed before MLS its group: a direct room, or a members-only room whose readers (its owner and every seated account) are all people. The device whose key signs this frame, a reader's with a live chat entry in identity, becomes leaf 0 at epoch 0 of the group chat::group_id(chain id, channel id); the other readers count as seated, so the room takes no post until a Commit adds their devices.", example = examples::seal_group)]
    SealGroup { channel_id: String },
    #[tool_op(description = "Move a sealed room's group to its next epoch. commit is an RFC 9420 PublicMessage commit at the current epoch from the leaf of the device whose key signs this frame; its path leaf, if any, signs with that device's chat MLS key in identity, and its proposals are by value, adds and removes only. Each add is a KeyPackage a reader's device published here, used up. After it every leaf is a reader's live device, and each device holding KeyPackages of an account seated since the last commit is a leaf. welcome is the Welcome for the devices it adds, needed when it adds any. It clears the room's Behind mark.", example = examples::commit)]
    Commit {
        channel_id: String,
        commit: Vec<u8>,
        welcome: Option<Vec<u8>>,
    },
    #[tool_op(description = "Read up to limit entries of identity's removal log past chat's cursor, and mark Behind each sealed room a gone device's leaf sits in (at most limit rooms of one device a run), so that room takes no post until a Commit removes the leaf. Anyone may. Returns whether the log goes on past where this run stopped.", returns = bool, example = examples::sweep)]
    Sweep { limit: u32 },
    #[tool_op(description = "Post in a sealed room: message is an RFC 9420 PrivateMessage application message to the room's group at its current epoch. Refused 'commit first' while the room is Behind, and 'sweep first' while chat has not swept identity's removal log to its head. message_id and thread are as PostMessage's.", example = examples::post_mls)]
    PostMls {
        channel_id: String,
        message_id: String,
        thread: Option<u64>,
        message: Vec<u8>,
    },
    #[tool_op(description = "PostMls for a reply the sealed room's timeline shows too, as PostAlsoInChannel shows one.", example = examples::post_mls_also_in_channel)]
    PostMlsAlsoInChannel {
        channel_id: String,
        message_id: String,
        thread: u64,
        message: Vec<u8>,
    },
    #[tool_op(description = "Ask to be added to a sealed room's group again, from a device holding a leaf there whose Welcome or state doesn't open: chat marks the leaf rejoining and the room Behind, so the next Commit removes that leaf, and may add the same device again in it by a KeyPackage it holds.", example = examples::rejoin)]
    Rejoin { channel_id: String },
}

#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
pub enum PeerDelivery {
    Owed,
    Delivered,
    Refused(abi::Refusal),
}

/// A read. `viewer` is the reader's principals: they decide
/// [`Reaction::reacted_by_me`]. Every list takes a [`PageRequest`] and answers a
/// [`PageResponse`] whose `next` resumes it. Each variant names the tables
/// it is answered from (`#[reads]`, [`program::Reads`]), so a view following
/// `program.changes` re-reads it only for a block that wrote to one of them;
/// a read of message rows follows `REACTIONS` too, since the viewer's own
/// reactions are read onto the rows.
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
#[ask(Chat)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    #[ask(Reply::Channels(PageResponse<ChannelInfo>))]
    #[reads(state::CHANNELS, state::HEADS, state::CHANNEL_META)]
    #[tool_query(description = "Every channel a page at a time: id, name, post policy, owner, archived, meta and head_seq (its newest message's seq). A page with limit null is every row.", example = examples::channels)]
    Channels { page: PageRequest },
    #[ask(Reply::Channel(Option<ChannelInfo>))]
    #[reads(state::CHANNELS, state::HEADS, state::CHANNEL_META)]
    #[tool_query(description = "One channel by id, with its meta (rules among them), or null.", example = examples::channel)]
    Channel { channel_id: String },
    /// The message an emitted id names (forge finds its own posts so).
    #[ask(Reply::Message(Option<MsgRow>))]
    #[reads(state::MESSAGE_IDS, state::MESSAGES, state::REACTIONS)]
    #[tool_query(description = "The message a message_id names, or null.", example = examples::by_id)]
    MessageById { message_id: String },
    /// The author's most recently answered thread in this channel, if any.
    #[ask(Reply::Attention(Option<MsgRow>))]
    #[reads(state::ANSWERED, state::MESSAGES, state::REACTIONS)]
    #[tool_query(description = "The author's most recently answered thread in a channel, or null.", example = examples::attention)]
    ThreadAttention {
        channel_id: String,
        author: Principal,
    },
    /// One page of timeline roots, newest first.
    #[ask(Reply::Roots(PageResponse<MsgRow>))]
    #[reads(state::ROOTS, state::MESSAGES, state::REACTIONS)]
    #[tool_query(description = "A channel's timeline, newest first, without thread replies. viewer is the principals reading, which decide reacted_by_me on each reaction.", example = examples::roots)]
    Roots {
        channel_id: String,
        viewer: Vec<Principal>,
        page: PageRequest,
    },
    // the seqs from seq - page.limit / 2 through seq + page.limit / 2: a window symmetric about
    // seq, so an even limit holds limit + 1 seqs; page.after is not read
    #[ask(Reply::Messages(Vec<MsgRow>))]
    #[reads(state::MESSAGES, state::REACTIONS)]
    #[tool_query(description = "The messages from seq - page.limit/2 through seq + page.limit/2 (integer halves): a window symmetric about seq, so an even limit gives up to limit + 1 messages. page.after is not read.", example = examples::around)]
    MessagesAround {
        channel_id: String,
        seq: u64,
        viewer: Vec<Principal>,
        page: PageRequest,
    },
    /// The root plus one page of replies, in post order.
    #[ask(Reply::Thread { root: Option<MsgRow>, replies: PageResponse<MsgRow> })]
    #[reads(state::REPLIES, state::MESSAGES, state::REACTIONS)]
    #[tool_query(description = "A thread's root and a page of its replies, in post order.", example = examples::thread)]
    Thread {
        channel_id: String,
        root_seq: u64,
        viewer: Vec<Principal>,
        page: PageRequest,
    },
    #[ask(Reply::Members(PageResponse<MemberRow>))]
    #[reads(state::MEMBERS)]
    #[tool_query(description = "A channel's seated members, a page at a time.", example = examples::members)]
    Members {
        channel_id: String,
        page: PageRequest,
    },
    // One page of the messages whose `#tags` hold `tag`, newest first.
    #[ask(Reply::TagHits(PageResponse<MsgRow>))]
    #[reads(
        state::HEADS,
        state::MESSAGES,
        state::REACTIONS,
        state::WORDS,
        state::ROOM_WORDS,
        state::INDEX_BUILT
    )]
    #[tool_query(description = "Messages whose #tags hold tag, newest first.", example = examples::tagged)]
    TagSearch {
        tag: String,
        viewer: Vec<Principal>,
        channel_id: Option<String>,
        page: PageRequest,
    } = 9,
    /// Every account's profile, ascending by number, a page at a time:
    /// the program asks the identity role, so a view links one program. It
    /// reads nothing of chat's: it moves with identity's blocks, which a
    /// view follows apart.
    #[ask(Reply::Accounts(PageResponse<Profile>))]
    #[tool_query(description = "Every account's profile by number, as identity keeps them, a page at a time.", example = examples::accounts)]
    Accounts { page: PageRequest },
    // Who chose each reaction on the messages at `seqs`: one entry per
    // message and emoji, each in key order.
    #[ask(Reply::Reactors(Vec<ReactedBy>))]
    #[reads(state::REACTIONS)]
    #[tool_query(description = "Who chose each reaction on the messages at seqs: one entry per message and emoji.", example = examples::reactors)]
    Reactors { channel_id: String, seqs: Vec<u64> },
    #[ask(Reply::Listening(PageResponse<String>))]
    #[reads(state::LISTENING)]
    #[tool_query(description = "The channels an account listens to.", example = examples::listening)]
    Listening {
        account: AccountNumber,
        page: PageRequest,
    } = 13,
    /// Where `account` is in `channel_id`, for its notices: the seq it came
    /// into the room at, and into each thread of `roots` it is in.
    #[ask(Reply::Followed(Followed))]
    #[reads(
        state::CHANNELS,
        state::MEMBERS,
        state::MESSAGES,
        state::POSTED,
        state::PARTICIPANTS,
        state::MENTIONED
    )]
    #[tool_query(description = "Where an account is in a channel, for its notices: 0 when it has joined the room (sits there), and the seq it came into each thread of roots it is in at.", example = examples::followed)]
    Followed {
        channel_id: String,
        account: AccountNumber,
        roots: Vec<u64>,
    },
    /// The rooms `account` cut the notices of (`Op::SetNotices`), each with
    /// what still tells it, a page at a time.
    #[ask(Reply::Notices(PageResponse<(String, Notices)>))]
    #[reads(state::NOTICES)]
    #[tool_query(description = "The channels an account cut the notices of, each with what still tells it.", example = examples::cut)]
    Notices {
        account: AccountNumber,
        page: PageRequest,
    },
    // the rooms `account` watches for a wait (`Op::Watch`)
    #[ask(Reply::Watching(PageResponse<String>))]
    #[reads(state::WATCHING)]
    #[tool_query(description = "The channels an account watches for a wait.", example = examples::watching)]
    Watching {
        account: AccountNumber,
        page: PageRequest,
    },
    // what `account` chose for `channel_id`: whether it listens there, and what of it still tells
    // it when cut
    #[ask(Reply::Chosen { listening: bool, notices: Option<Notices> })]
    #[reads(state::LISTENING, state::NOTICES)]
    #[tool_query(description = "What an account chose for a channel: whether it listens, and what still tells it when cut.", example = examples::chosen)]
    Chosen {
        account: AccountNumber,
        channel_id: String,
    },
    // the names of the rooms `ids` names, each as (id, name), with nothing else of a room's: a
    // reader names the rooms it holds ids of in one read; an id no room has is left out
    #[ask(Reply::Names(Vec<(String, String)>))]
    #[reads(state::CHANNELS)]
    #[tool_query(description = "The names of the channels ids names, each as (id, name) and nothing else of the channel; an id no channel has is left out.", example = examples::names)]
    Names { ids: Vec<String> } = 19,
    // the channels `account` wrote in the timeline of
    #[ask(Reply::PostedIn(PageResponse<String>))]
    #[reads(state::POSTED_IN)]
    #[tool_query(description = "The channels an account has written in.", example = examples::posted_in)]
    PostedIn {
        account: AccountNumber,
        page: PageRequest,
    } = 21,
    #[ask(Reply::ChosenBy(Vec<AccountChoice>))]
    #[reads(state::LISTENING, state::NOTICES)]
    #[tool_query(description = "What each of several accounts chose for a channel, in the order asked: whether it listens, and what still tells it when cut.", example = examples::chosen_by)]
    ChosenBy {
        channel_id: String,
        accounts: Vec<AccountNumber>,
    },
    // for each `(channel_id, since)` of `rooms`, what came after `since` that is meant for
    // `account` (`notice::why`), less what its choice for the room leaves out: the head counted to
    // and how many, in the order asked; a room no channel has counts nothing
    #[ask(Reply::Unread(Vec<UnreadCount>))]
    #[reads(
        state::HEADS,
        state::MESSAGES,
        state::CHANNELS,
        state::MEMBERS,
        state::POSTED,
        state::PARTICIPANTS,
        state::MENTIONED,
        state::LISTENING,
        state::NOTICES
    )]
    #[tool_query(description = "For each (channel_id, since) of rooms, how many messages after since are meant for account: in its direct rooms, mentioning it, replies in threads it is in, or in the timeline of rooms it is in, as its choice for each room allows. Answers each room's head counted to and the count, in the order asked.", example = examples::unread)]
    Unread {
        account: AccountNumber,
        rooms: Vec<(String, u64)>,
    },
    #[ask(Reply::TextHits(PageResponse<MsgRow>))]
    #[reads(
        state::HEADS,
        state::MESSAGES,
        state::REACTIONS,
        state::WORDS,
        state::ROOM_WORDS,
        state::INDEX_BUILT
    )]
    #[tool_query(description = "Messages holding every word of text (case folded), newest first, in one channel or all, a page at a time. Words are whole, but the last may be only begun; a word inside Chinese, Japanese, Korean or Thai text is found where it stands.", example = examples::text_search)]
    TextSearch {
        text: String,
        viewer: Vec<Principal>,
        channel_id: Option<String>,
        page: PageRequest,
    },
    #[ask(Reply::Busy(Option<Holder>))]
    #[reads(state::LEASES)]
    #[tool_query(description = "Who else is in a place, a channel's foot or a thread when thread is its root's seq: its holder (Lease, from Take), by anyone but for_account, with the block each began; null when the place is free for for_account.", example = examples::busy)]
    Busy {
        channel_id: String,
        thread: Option<u64>,
        for_account: AccountNumber,
    },
    #[ask(Reply::Holders(PageResponse<Holder>))]
    #[reads(state::LEASES)]
    #[tool_query(description = "Everyone in a place, a channel's foot or a thread when thread is its root's seq: its explicit holder (Lease, from Take), with the block it began; empty when no one is there. Pages resume with next.", example = examples::holders)]
    Holders {
        channel_id: String,
        thread: Option<u64>,
        page: PageRequest,
    },
    #[ask(Reply::Clients(Vec<(u64, Option<String>)>))]
    #[reads(state::CLIENTS)]
    #[tool_query(description = "The software each message at seqs was posted from, as its poster's signed frame named it (such as ducktape-app/0.1.0+437f749 (linux; cef)), or null where the frame named none: for showing, never for deciding who may act.", example = examples::clients)]
    Clients { channel_id: String, seqs: Vec<u64> },
    #[ask(Reply::Seated(Vec<String>))]
    #[reads(state::MEMBERS)]
    #[tool_query(description = "Which of channel_ids principal holds a member seat in, in the order asked; an id no seat names is left out. A room's owner posts there seated or not.", example = examples::seated)]
    Seated {
        principal: Principal,
        channel_ids: Vec<String>,
    },
    #[ask(Reply::Repliers(Vec<(u64, Vec<MsgRow>)>))]
    #[reads(state::REPLIES, state::MESSAGES)]
    #[tool_query(description = "For each thread of roots, by its root's seq and in the order asked, the first reply each account wrote in it that is no notice, in reply order (a deleted one included, marked deleted): who has answered which thread, and in what words, in one read. A seq no thread has answers no replies.", example = examples::repliers)]
    Repliers { channel_id: String, roots: Vec<u64> },
    #[ask(Reply::Peer(Option<crate::Peer>))]
    #[reads(state::PEERS)]
    #[tool_query(description = "The channel on another network a channel is linked to, or null.", example = examples::peer)]
    Peer { channel_id: String },
    #[tool_query(description = "One chat query, given as its borsh bytes, asked for reader. From a program chat's params list as a proxy (a borsh Vec of program ids), a direct room reads as if reader asked; from any other program it reads as that program's own account, and from a signed key as that key's account. It answers what the query inside answers. An As inside an As is refused.", example = examples::as_reader)]
    As { reader: Principal, query: Vec<u8> } = 32,
    #[ask(Reply::Sealing(Vec<(String, u64)>))]
    #[reads(state::ROOM_EPOCHS)]
    #[tool_query(description = "Which of channel_ids were sealed before MLS, each with the last epoch its wraps reached, in the order asked; any other is left out. Group answers a room's MLS group.", example = examples::sealing)]
    Sealing { channel_ids: Vec<String> } = 34,
    #[ask(Reply::Wraps(Vec<WrapRow>))]
    #[reads(state::WRAPS)]
    #[tool_query(description = "Every wrap a sealed room holds for each of devices, by device then epoch, with whether it was marked unopenable.", example = examples::wraps)]
    Wraps {
        channel_id: String,
        devices: Vec<[u8; 32]>,
    },
    #[ask(Reply::Sealed(Vec<SealedRow>))]
    #[reads(state::SEALED_BODIES, state::MESSAGES)]
    #[tool_query(description = "The sealed bodies of the posts at seqs, in the order asked: author, message_id, epoch, nonce and ciphertext; a seq with none is left out.", example = examples::sealed)]
    Sealed { channel_id: String, seqs: Vec<u64> },
    #[ask(Reply::Quoted(PageResponse<((String, u64), Option<MsgRow>)>))]
    #[reads(state::MESSAGES, state::CHANNELS, state::MEMBERS)]
    #[tool_query(description = "Resolve (channel_id, seq) quote references as the caller's reader, sorted and deduplicated, a page at a time. Missing, deleted or unreadable sources return null without an excerpt. An omitted limit returns one row; resume with next.", example = examples::quotes)]
    Quotes {
        sources: Vec<(String, u64)>,
        page: PageRequest,
    },
    #[ask(Reply::LinkPreviews(PageResponse<(Vec<String>, Option<String>)>))]
    #[tool_query(description = "Plain-text labels for [channel, message seq] link paths, sorted and deduplicated, a page at a time. Missing, deleted, unsupported or unreadable messages have a null label. Reads as the current reader. An omitted limit returns one reference; resume the same paths with next.", example = examples::link_previews)]
    LinkPreviews {
        paths: Vec<Vec<String>>,
        page: store::PageRequest,
    },
    #[ask(Reply::ReadCounts(Vec<ReadCount>))]
    #[reads(
        state::HEADS,
        state::MESSAGES,
        state::ROOTS,
        state::REPLIES,
        state::ANSWERED,
        state::CHANNELS,
        state::MEMBERS,
        state::POSTED,
        state::PARTICIPANTS,
        state::MENTIONED,
        state::LISTENING,
        state::NOTICES
    )]
    #[tool_query(description = "Unread and meant-for-reader message counts for the supplied per-room timeline and thread read positions, in the order asked. Each count includes its channel head; bodies stay on the server.", example = examples::read_counts)]
    ReadCounts {
        account: AccountNumber,
        rooms: Vec<(String, ReadPosition)>,
    },
    #[ask(Reply::InTimeline(Vec<u64>))]
    #[reads(state::ROOTS)]
    #[tool_query(description = "Which of seqs a channel's timeline shows, in the order asked: its roots, and the replies posted also in the channel.", example = examples::in_timeline)]
    InTimeline { channel_id: String, seqs: Vec<u64> },
    #[ask(Reply::Emojis(PageResponse<Emoji>))]
    #[reads(state::EMOJIS)]
    #[tool_query(description = "The network's custom emoji a page at a time, by name: each one's name, picture blob, who added it and when.", example = examples::emojis)]
    Emojis { page: PageRequest },
    #[ask(Reply::Unreads(PageResponse<UnreadPlace>))]
    #[reads(
        state::HEADS,
        state::MESSAGES,
        state::ROOTS,
        state::REPLIES,
        state::ANSWERED,
        state::CHANNELS,
        state::MEMBERS,
        state::POSTED,
        state::PARTICIPANTS,
        state::MENTIONED,
        state::LISTENING,
        state::NOTICES
    )]
    #[tool_query(description = "Every place holding unread messages for the supplied per-room read positions, a room's timeline or one thread each, a page of at most limit unread messages at a time: the room with the newest message first and, within a room, the newest unread first. Each place carries this page's unread and meant-for-reader counts of it (a place a page boundary cuts comes again on the next page with the rest), its oldest unread seq on the page, its thread's root and its newest rows unread messages.", example = examples::unreads)]
    Unreads {
        account: AccountNumber,
        rooms: Vec<(String, ReadPosition)>,
        rows: u32,
        page: PageRequest,
    },
    #[ask(Reply::Attached(Option<BlobId>))]
    #[reads(state::ATTACHED)]
    #[tool_query(description = "The file object chat holds for an attachment naming path at snapshot, or null. Chat holds it and its chunks while a message names them, so the file reads by blob after files lets that snapshot go.", example = examples::attached)]
    Attached { path: String, snapshot: [u8; 32] },
    #[ask(Reply::Asks(PageResponse<AskPlace>))]
    #[reads(
        state::WAITING_SINCE,
        state::OPEN_ASKS,
        state::MESSAGES,
        state::REPLIES,
        state::CHANNELS,
        state::MEMBERS
    )]
    #[tool_query(description = "The asks still open for account, one place per asking thread, the thread waiting longest first, a page at a time. An ask is open for an account it names, in a room that account may post in, from when it is posted, or edited to name them, until they reply in its thread with anything but an ask back to its asker, or dismiss it (DismissAsk); reading it leaves it open. Each place holds its thread's root, the open asks put to account there, since the time the oldest was put, and rows the thread's newest rows replies after that one. A room its reader may not read, or account may not post in (archived, or members only and account unseated), is left out.", example = examples::asks)]
    Asks {
        account: AccountNumber,
        rows: u32,
        page: PageRequest,
    },
    #[ask(Reply::ForMe(PageResponse<UnreadPlace>))]
    #[reads(
        state::HEADS,
        state::MESSAGES,
        state::CHANNELS,
        state::MEMBERS,
        state::POSTED,
        state::PARTICIPANTS,
        state::MENTIONED,
        state::LISTENING,
        state::NOTICES
    )]
    #[tool_query(description = "Unreads with only the unread messages meant for account, by the rule ReadCounts' meant counts by: a mention, a reply in a thread account follows, a notice whose concerns name account, a direct message, or a post in a room account listens to or follows. A page holds at most limit of those messages, walked as Unreads walks; each place's unread and meant count them, first is its oldest on the page and rows its newest rows of them.", example = examples::for_me)]
    ForMe {
        account: AccountNumber,
        rooms: Vec<(String, ReadPosition)>,
        rows: u32,
        page: PageRequest,
    },
    #[ask(Reply::Concerned(PageResponse<AccountNumber>))]
    #[reads(
        state::HEADS,
        state::MESSAGES,
        state::CHANNELS,
        state::MEMBERS,
        state::POSTED,
        state::PARTICIPANTS,
        state::MENTIONED,
        state::LISTENERS
    )]
    #[tool_query(description = "Every account a room's messages after seq after may be meant for, by ReadCounts' rule, in number order a page at a time: a direct room's peers; otherwise each message's mentioned accounts and notice concerns, each replied thread's root author, mentions and repliers, the room's listeners and, for a message that calls the room (@channel, @here, @all), its members. Some may find nothing meant for them; none it leaves out does.", example = examples::concerned)]
    Concerned {
        channel_id: String,
        after: u64,
        page: PageRequest,
    },
    #[ask(Reply::Saved(PageResponse<SavedMessage>))]
    #[reads(state::SAVED, state::MESSAGES, state::CHANNELS, state::MEMBERS)]
    #[tool_query(description = "The messages account saved (SaveMessage), newest saved first, a page at a time, each with when it was saved; a deleted one stays as its tombstone. One in a direct room its reader is no peer of is left out.", example = examples::saved)]
    Saved {
        account: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::SavedIn(PageResponse<u64>))]
    #[reads(state::SAVED_AT, state::CHANNELS, state::MEMBERS)]
    #[tool_query(description = "The seqs of the messages of channel_id that account saved, in seq order, a page at a time: the ones a room marks saved. A direct room reads only for its peers here; its text is still public on chain.", example = examples::saved_in)]
    SavedIn {
        account: AccountNumber,
        channel_id: String,
        page: PageRequest,
    },
    #[ask(Reply::Answered(PageResponse<Answer>))]
    #[reads(state::ANSWERS, state::MESSAGES, state::CHANNELS, state::MEMBERS)]
    #[tool_query(description = "The asks account answered, one item per reply of theirs that answered asks put to them, the newest answer first, a page at a time: each with its thread's root, the asks it answered and the reply. A reply answers every ask open for its author in its thread unless it asks that ask's asker back, as Asks closes them; asks answered before chat kept the list come in once FillAnswered has walked. A room its reader may not read is left out; an archived room's stay.", example = examples::answered)]
    Answered {
        account: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::MemberCounts(Vec<u64>))]
    #[reads(state::SEAT_COUNTS)]
    #[tool_query(description = "How many have joined (sit in) each of channel_ids, in the order asked: what a list of rooms shows beside each. A room chat does not hold counts 0.", example = examples::member_counts)]
    MemberCounts { channel_ids: Vec<String> },
    #[ask(Reply::LinkPreview(Option<::program::preview::Preview>))]
    #[reads(state::MESSAGES, state::CHANNELS, state::MEMBERS)]
    #[tool_query(description = "A preview of the link to path (its decoded components), read as the current reader: a [channel, message seq] message's room, author and at most lines of its first lines; a [channel] room's name; null for a missing, deleted or unreadable target.", example = examples::link_preview)]
    LinkPreview { path: Vec<String>, lines: u64 },
    #[ask(Reply::Deliveries(Vec<(String, PeerDelivery)>))]
    #[reads(state::DELIVERIES)]
    #[tool_query(description = "What became of each of message_ids this network's accounts posted in a linked channel, in the order asked: Owed while crosspond waits for the peer's ack, Delivered once the peer took it, Refused with the peer's reason. An id never sent to a peer is left out.", example = examples::deliveries)]
    Deliveries {
        channel_id: String,
        message_ids: Vec<String>,
    },
    #[ask(Reply::Group(Option<Group>))]
    #[reads(state::GROUPS)]
    #[tool_query(description = "A sealed room's MLS group: its group id, epoch, leaves (each its device key, account, MLS key, the epoch whose commit added it, the Welcome a joining device takes, and whether its device asked to rejoin; null for a blank leaf), whether it is Behind, and the accounts seated since its last commit; null for a room with no group.", example = examples::group)]
    Group { channel_id: String },
    #[ask(Reply::Commits(Vec<(u64, Vec<u8>)>))]
    #[reads(state::COMMITS)]
    #[tool_query(description = "A sealed room's commits from epoch from on, each with the epoch it was made at, at most limit of them: what a member applies, in order, to reach the room's epoch.", example = examples::commits)]
    Commits {
        channel_id: String,
        from: u64,
        limit: u32,
    },
    #[ask(Reply::Welcome(Option<Vec<u8>>))]
    #[reads(state::WELCOMES)]
    #[tool_query(description = "The Welcome the commit made at epoch carried, or null.", example = examples::welcome)]
    Welcome { channel_id: String, epoch: u64 },
    #[ask(Reply::KeyPackages(Vec<(Vec<u8>, Option<Vec<u8>>)>))]
    #[reads(state::KEY_PACKAGES)]
    #[tool_query(description = "One KeyPackage an add may take for each of devices, in the order asked: one under the device's current chat MLS key, a one-time one while any is left, else the last-resort one, else null.", example = examples::key_packages)]
    KeyPackages { devices: Vec<Vec<u8>> },
    #[ask(Reply::MlsSealed(Vec<MlsRow>))]
    #[reads(state::MLS_BODIES, state::MESSAGES)]
    #[tool_query(description = "A sealed room's MLS application messages past seq after, in seq order with thread replies among them, at most limit of them, each with its seq, author, message_id and epoch: how a member device reads the room on from where it stopped, every post of an epoch before that epoch's commit.", example = examples::mls_sealed)]
    MlsSealed {
        channel_id: String,
        after: u64,
        limit: u32,
    },
    #[ask(Reply::Swept { swept: u64, head: u64 })]
    #[tool_query(description = "How far chat has swept identity's removal log (swept) and where the log ends (head). A sealed post is refused 'sweep first' while swept is below head, so a device sends Sweep only then.", example = examples::swept)]
    Swept,
}

#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Channels(PageResponse<ChannelInfo>),
    Channel(Option<ChannelInfo>),
    Message(Option<MsgRow>),
    Attention(Option<MsgRow>),
    Roots(PageResponse<MsgRow>),
    Messages(Vec<MsgRow>),
    Thread {
        root: Option<MsgRow>,
        replies: PageResponse<MsgRow>,
    },
    Members(PageResponse<MemberRow>),
    TagHits(PageResponse<MsgRow>) = 9,
    Accounts(PageResponse<Profile>),
    Reactors(Vec<ReactedBy>),
    Listening(PageResponse<String>) = 13,
    Notices(PageResponse<(String, Notices)>),
    Followed(Followed),
    Watching(PageResponse<String>),
    Chosen {
        listening: bool,
        notices: Option<Notices>,
    },
    Names(Vec<(String, String)>) = 19,
    PostedIn(PageResponse<String>) = 21,
    ChosenBy(Vec<AccountChoice>),
    Unread(Vec<UnreadCount>),
    TextHits(PageResponse<MsgRow>),
    Busy(Option<Holder>),
    Holders(PageResponse<Holder>),
    Clients(Vec<(u64, Option<String>)>),
    Seated(Vec<String>),
    Repliers(Vec<(u64, Vec<MsgRow>)>),
    Peer(Option<Peer>),
    Sealing(Vec<(String, u64)>) = 33,
    Wraps(Vec<WrapRow>),
    Sealed(Vec<SealedRow>),
    Quoted(PageResponse<((String, u64), Option<MsgRow>)>),
    LinkPreviews(PageResponse<(Vec<String>, Option<String>)>),
    ReadCounts(Vec<ReadCount>),
    InTimeline(Vec<u64>),
    Emojis(PageResponse<Emoji>),
    Unreads(PageResponse<UnreadPlace>),
    Attached(Option<BlobId>),
    Asks(PageResponse<AskPlace>),
    ForMe(PageResponse<UnreadPlace>),
    Concerned(PageResponse<AccountNumber>),
    Saved(PageResponse<SavedMessage>),
    SavedIn(PageResponse<u64>),
    Answered(PageResponse<Answer>),
    MemberCounts(Vec<u64>),
    LinkPreview(Option<::program::preview::Preview>),
    Deliveries(Vec<(String, PeerDelivery)>),
    Group(Option<Group>),
    Commits(Vec<(u64, Vec<u8>)>),
    Welcome(Option<Vec<u8>>),
    KeyPackages(Vec<(Vec<u8>, Option<Vec<u8>>)>),
    MlsSealed(Vec<MlsRow>),
    Swept { swept: u64, head: u64 },
}

// One room's count ([`Query::Unread`]): what came after the cursor asked, up to `to`, meant for
// the reader.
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
pub struct UnreadCount {
    pub channel_id: String,
    pub to: u64,
    pub meant: u64,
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
pub struct AccountChoice {
    pub account: AccountNumber,
    pub listening: bool,
    pub notices: Option<Notices>,
}

/// Where an account is in a room ([`Query::Followed`]): what comes after the
/// seq it came in at is meant for it.
#[derive(
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
)]
pub struct Followed {
    pub room: Option<u64>,
    /// Each thread asked about that it is in, by root: the first message it
    /// wrote or was mentioned in there.
    pub threads: Vec<(u64, u64)>,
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

/// What of a room still tells an account that cut its notices
/// (`Op::SetNotices`); listening (`Op::Listen`) is the other way, every
/// message.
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
pub enum Notices {
    /// The default: mentions, room mentions, direct rooms and threads it is in.
    Mentions,
    /// Nothing.
    Off,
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

    /// Whether the room lets `principal` post, `seated` saying whether it holds
    /// a member seat: posting is open, or it owns the room or sits in it.
    /// Archiving aside; the program and the view ask this one rule.
    pub fn admits(&self, principal: &Principal, seated: bool) -> bool {
        !self.members_only() || self.owner == *principal || seated
    }
}

/// A channel and the seq of its newest message.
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
    pub head_seq: u64,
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
pub struct MsgRow {
    pub channel_id: String,
    pub seq: u64,
    pub message_id: String,
    pub author: Principal,
    pub height: u64,
    pub time: u64,
    pub blocks: Vec<Block>,
    // the blocks as one line of text ([`plain_text`]), derived at read;
    // a tombstone's is empty
    pub text: String,
    pub deleted: bool,
    pub edited: bool,
    pub rev: u32,
    pub edited_at: Option<u64>,
    /// what the last edit claimed to be based on, recorded, never judged
    pub base_rev: Option<u32>,
    /// `Some(root_seq)` marks a thread reply
    pub thread: Option<u64>,
    pub reply_count: u64,
    pub last_reply_seq: Option<u64>,
    pub reactions: Vec<Reaction>,
    // the `#tags` in the blocks ([`tags`]), derived at read
    pub tags: Vec<String>,
}

impl MsgRow {
    /// A row with nothing yet but its author: a view's pending post before
    /// the program serves it, a test's base row.
    pub fn by(author: Principal) -> MsgRow {
        MsgRow {
            channel_id: String::new(),
            seq: 0,
            message_id: String::new(),
            author,
            height: 0,
            time: 0,
            blocks: Vec::new(),
            text: String::new(),
            deleted: false,
            edited: false,
            rev: 0,
            edited_at: None,
            base_rev: None,
            thread: None,
            reply_count: 0,
            last_reply_seq: None,
            reactions: Vec::new(),
            tags: Vec::new(),
        }
    }

    pub fn notice(&self) -> Option<&Notice> {
        match self.blocks.as_slice() {
            [Block::Notice(notice), ..] => Some(notice),
            _ => None,
        }
    }

    pub fn stands(&self) -> bool {
        !self.deleted || self.reply_count > 0
    }
}

/// One emoji on a message: how many principals chose it.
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
pub struct Reaction {
    pub emoji: String,
    pub count: u64,
    /// filled per reader from the query's `viewer`
    pub reacted_by_me: bool,
}

/// One custom emoji: `:name:` draws as the picture `image` holds.
#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
pub struct Emoji {
    pub name: String,
    pub image: BlobId,
    pub added_by: Principal,
    pub added_at: u64,
}

// Who chose one emoji on one message.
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
pub struct ReactedBy {
    pub seq: u64,
    pub emoji: String,
    pub by: Vec<Principal>,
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
pub struct Holder {
    pub principal: Principal,
    pub kind: Holding,
    pub height: u64,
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
#[borsh(use_discriminant = true)]
pub enum Holding {
    Lease = 0,
    Draft = 1,
}

#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
pub enum PlaceEvent {
    Cleared {
        channel_id: String,
        thread: Option<u64>,
    },
}

/// A channel on another network that a channel here is linked to.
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

/// A message a linked channel names: by its id on the network the write is sent to, or by its id
/// on the network that sends it.
#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
pub enum PeerMessage {
    /// Its id on the network the write is sent to, where it began.
    Here(String),
    /// Its id on the network that sends the write, where it began.
    There(String),
}

/// One write a linked channel on another network sends to its peer, as its author there.
#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
pub enum PeerWrite {
    /// A post, by its id on the sending network, in a thread when it names its root.
    Post {
        message_id: String,
        blocks: Vec<Block>,
        thread: Option<PeerMessage>,
    },
    /// A notice, by its id on the sending network, in a thread when it names its root.
    Notify {
        message_id: String,
        thread: Option<PeerMessage>,
        notice: Notice,
    },
    /// A message's blocks replaced.
    Edit {
        message: PeerMessage,
        blocks: Vec<Block>,
        base_rev: Option<u32>,
    },
    /// A message deleted.
    Delete { message: PeerMessage },
    /// A reaction added, or taken back when `on` is false.
    React {
        message: PeerMessage,
        emoji: String,
        on: bool,
    },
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
pub struct Leaf {
    pub device: Vec<u8>,
    pub account: AccountNumber,
    pub mls_signature_key: [u8; 32],
    pub added: u64,
    pub rejoining: bool,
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
pub struct Group {
    pub group_id: Vec<u8>,
    pub epoch: u64,
    pub leaves: Vec<Option<Leaf>>,
    pub behind: bool,
    pub seated: Vec<AccountNumber>,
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
pub struct MlsRow {
    pub seq: u64,
    pub message_id: String,
    pub author: Principal,
    pub epoch: u64,
    pub message: Vec<u8>,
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
pub struct WrapRow {
    pub device: [u8; 32],
    pub epoch: u64,
    pub wrapped: Vec<u8>,
    pub unopenable: bool,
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
pub struct SealedRow {
    pub seq: u64,
    pub message_id: String,
    pub author: Principal,
    pub epoch: u64,
    pub nonce: [u8; 24],
    pub ct: Vec<u8>,
}

/// The room two accounts share: `dm-<lower>-<higher>`.
pub fn dm_channel_id(a: AccountNumber, b: AccountNumber) -> String {
    format!("dm-{}-{}", a.min(b), a.max(b))
}

/// The two accounts of a dm room id, or `None` for any other channel.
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

pub fn pond_welcome(greeting: Vec<Block>) -> Vec<u8> {
    let whole = abi::encode(&Op::Pond { greeting, link: 0 });
    let tail = abi::encode(&LinkId::default()).len();
    whole[..whole.len() - tail].to_vec()
}

pub fn is_direct(channel_id: &str) -> bool {
    dm_peers(channel_id).is_some() || foreign_dm_peers(channel_id).is_some()
}

pub mod namespace {
    /// `program`'s id `name`: `forge:web:3`.
    pub fn id(program: &str, name: &str) -> String {
        format!("{}:{name}", ::program::slug(program))
    }

    /// The program an id belongs to, or `None` for one people made.
    pub fn program(id: &str) -> Option<&str> {
        id.split_once(':').map(|(program, _)| program)
    }

    pub fn is_of(id: &str, program_id: &str) -> bool {
        program(id) == Some(::program::slug(program_id).as_str())
    }
}

// A program's own post, in any room: its own account's message of one code block in that
// program's language (`author_program`: the program the author's account is, from identity's
// profiles), such as forge's `opened` and `review 7` in a change's room, or `opened programs
// 213` in a job's room. The code is the program's to word; a reader shows it as that program's
// event and points to where the program itself shows it. `(program, code)`.
pub fn program_post<'a>(
    row: &'a MsgRow,
    author_program: Option<&str>,
) -> Option<(&'a str, &'a str)> {
    match row.blocks.as_slice() {
        [
            Block::Code {
                lang: Some(lang),
                text,
            },
        ] if author_program == Some(lang.as_str()) => Some((lang, text)),
        _ => None,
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
            "PostMessage",
            "EditMessage",
            "DeleteMessage",
            "AddReaction",
            "RemoveReaction",
            "SetMembership",
            "CreateChannelWithMeta",
            "SetChannelMeta",
            "RemoveChannelMeta",
            "-",
            "Listen",
            "-",
            "SetNotices",
            "AdoptOwners",
            "-",
            "-",
            "Watch",
            "-",
            "-",
            "-",
            "Post",
            "ChooseForMany",
            "Notify",
            "Take",
            "Release",
            "WatchPlaces",
            "Break",
            "SetPostPolicy",
            "-",
            "Link",
            "FromPeer",
            "NotifyWith",
            "-",
            "-",
            "-",
            "-",
            "-",
            "-",
            "-",
            "IndexText",
            "PrepareLive",
            "PostAlsoInChannel",
            "-",
            "CreateForeignDm",
            "AddEmoji",
            "RemoveEmoji",
            "Migrate",
            "FillPostedIn",
            "SetRoomNames",
            "SaveMessage",
            "FoldReactions",
            "CountReplies",
            "FillAnswered",
            "Join",
            "CreateChannelInviting",
            "JoinEveryone",
            "UnjoinUninvolved",
            "UnjoinRevoked",
            "DismissAsk",
            "Delivered",
            "Pond",
            "CloseAsk",
            "PublishKeyPackages",
            "SealGroup",
            "Commit",
            "Sweep",
            "PostMls",
            "PostMlsAlsoInChannel",
            "Rejoin",
        ]
    );
}

#[test]
fn a_programs_own_code_block_is_its_post_in_any_room() {
    let code = |lang: &str| Block::Code {
        lang: Some(lang.into()),
        text: "review 7".into(),
    };
    let row = |channel: &str, author: Principal, blocks| MsgRow {
        channel_id: channel.into(),
        blocks,
        ..MsgRow::by(author)
    };
    let forge = || Principal::Account(9);
    let program_of = |row: &MsgRow| (row.author == forge()).then_some("forge");
    let post = row("forge:web:3", forge(), vec![code("forge")]);
    assert_eq!(
        program_post(&post, program_of(&post)),
        Some(("forge", "review 7"))
    );
    // a job's room hears of a change there
    for elsewhere in [
        row("j-101", forge(), vec![code("forge")]),
        row("chess:1", forge(), vec![code("forge")]),
    ] {
        assert_eq!(
            program_post(&elsewhere, program_of(&elsewhere)),
            Some(("forge", "review 7"))
        );
    }
    for other in [
        row("forge:web:3", Principal::Account(1), vec![code("forge")]),
        row("forge:web:3", forge(), vec![code("rust")]),
        row("forge:web:3", forge(), vec![code("forge"), Block::Divider]),
    ] {
        assert_eq!(program_post(&other, program_of(&other)), None, "{other:?}");
    }
}

pub type QuoteRow = ((String, u64), Option<MsgRow>);
