//! conversations' wire as the programs that host conversations speak it: a conversation's
//! address, a message's blocks and notices, and the access a host answers for its resources.
pub mod access;
pub mod address;
pub mod attributed;
pub mod citations;
#[cfg(feature = "document")]
pub mod document;
mod examples;
pub mod foreign;
pub mod frame;
pub mod hearing;
mod index;
mod legacy;
pub mod link;
mod live;
pub mod message;
mod moved;
mod names;
mod parent;
mod previews;
mod queries;
mod quoted;
pub mod read;
pub mod reread;
mod roster;
mod saved;
mod seats;
mod state;
pub mod text;
mod thread_links;
pub mod view;

pub use ::program::view_sign::VIEW_SIGN;
pub use ::program::{AccountNumber, BlobId, NetworkId, Principal};
pub use abi::hex;
pub use access::{
    Access, Carried, Event, Hand, Hooks, Label, Linked, Posted, Posting, Readers, Switch, Tags,
    Told,
};
pub use address::{Address, Part, Resource};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use crosspond_contract::LinkId;
pub use foreign::{foreign_handle, foreign_of, is_foreign};
pub use hearing::{Hearer, Hearing, Hears, Level};
pub use identity_contract::{Category, FOREIGN, Kind, Profile, Standing};
pub use index::Place;
pub use legacy::{ACCOUNT_KEYS, ACCOUNT_UPLOADS, AccountKey, SWEPT};
pub use live::typing_room;
pub use message::{
    Block, Citation, CitationSource, EveryBlock, ListMarker, Mark, Notice, RoomMention, Span,
    every_block, list_depths, list_item, parse_message,
};
pub use mls_groups::{AccountPool, Group, Leaf, PoolUpload, account_device, credential};
pub use moved::{Held, Moved};
pub use names::Name;
pub use parent::{ACTIVITY, activity_id, parent_activity};
pub use previews::{author_name, first_line, message_label, message_preview};
pub use queries::{replies_after, roots_below, text_search_after};
pub use quoted::this_chain;
pub use read::ReadPosition;
pub use reread::{RowHeld, RowNow, Rows};
pub use saved::SavedMessage;
pub use seats::SEATS;
use serde::{Deserialize, Serialize};
pub use state::{
    ACCESS, ANSWERED, ARCHIVE, ARCHIVE_CHAINS, ATTACHED, Body, CLIENTS, DEVICE_GENERATIONS, EMOJIS,
    FOLLOWED, FOLLOWING, HEADS, HEARING, HOOKS, INVOLVED_BY_TIP, LEASES, LISTENERS, LISTENING,
    Lease, MEMBERSHIP, MESSAGE_IDS, MESSAGES, MLS_BODIES, NAMES, NAMING, NOTICES, PART_HEADS,
    PART_LABELS, PLACE_WATCHERS, PLACES_OF, POSTED, POSTED_IN, REACTIONS, REPLIES, ROOM_EPOCHS,
    ROOM_WORDS, ROOTS, RootKey, SAVED, SAVED_AT, SEALED_BODIES, SEQ_PLACES, SWITCHES, Seq, Stored,
    TAKING_PART, WATCHING, WORDS, WRAPS, Wrapping, newest_first, seq_key,
};
pub use store::{Cursor, PageRequest, PageResponse};
pub use text::{
    around_matches, notice_text, plain_text, search_terms, sentences_holding, tag_ranges, tags,
};
pub use thread_links::THREAD_LINKS;

pub mod tables {
    pub use crate::state::{
        ACCESS, ANSWERED, COMMITS, EMOJIS, FOLLOWED, FOLLOWING, GROUPS, HEADS, HOOKS, KEY_PACKAGES,
        LEASES, LISTENERS, LISTENING, MESSAGE_IDS, MESSAGES, MLS_BODIES, NOTICES, PLACE_WATCHERS,
        POSTED, POSTED_IN, REACTIONS, REPLIES, ROOM_EPOCHS, ROOM_WORDS, ROOTS, SAVED, SAVED_AT,
        SEALED_BODIES, SWEPT, TAKING_PART, WELCOMES, WORDS, WRAPS,
    };
    pub use crate::state::{
        ARCHIVE, ARCHIVE_CHAINS, DEVICE_GENERATIONS, NAMES, NAMING, PART_HEADS, SEATS, SWITCHES,
    };
    pub use crate::thread_links::THREAD_LINKS;
}

pub const PROGRAM: &str = "ducktape-industries/conversations";

pub const POSTED_KIND: &str = "posted";

pub const CLEARED_KIND: &str = "cleared";

pub const SEALED: &str = "🔒 Sealed message";

pub fn group_id(chain_id: &[u8], root_key: &str) -> Vec<u8> {
    abi::encode(&(chain_id.to_vec(), root_key.to_owned()))
}

pub const GENERATION_TAKEN: &str = "another device of this account posted at this generation of the epoch: hear its post, then post again";

#[derive(
    BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq, ::program::Described,
)]
#[tool_about(
    "Everything said anywhere on the network, in rooms, on pages, tasks, changes or any other resource, lives here. Use it to read, search or post messages, threads and reactions wherever they are, and to choose what you hear. Every conversation on the network, at the address of what it is about: a resource (program, kind, id) as its program names it, and a part inside it, such as a message's thread. Messages, threads, reactions, emoji, attachments, mentions, read state, who hears a conversation, search and sealing."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(description = "Post in the conversation at an address: a resource's own (anchor []) or a thread, anchor [{kind: message, id: <root seq>}], which lands under the root. message_id is yours to choose, unique across conversations, no '/'. blocks are markdown as Paragraph spans with marks (Bold, Italic, Code, Link, Mention), Quote, Code, Divider. in_timeline also shows a thread reply in the resource's timeline. Who may post is the resource's program's to say (its discussable answer): anyone who reads it unless it asks or is closed.", example = examples::post)]
    Post {
        at: Address,
        message_id: String,
        blocks: Vec<Block>,
        in_timeline: bool,
    } = 0,
    #[tool_op(description = "Post text, read as markdown, at an address as Post does.", example = examples::post_text)]
    PostText {
        at: Address,
        message_id: String,
        text: String,
    } = 1,
    #[tool_op(description = "Post a notice at an address: who it concerns, an optional line of text under it and an optional account by that acted, who then follows the thread.", example = examples::notify)]
    Notify {
        at: Address,
        message_id: String,
        notice: Notice,
        by: Option<Principal>,
        text: Option<String>,
    } = 2,
    #[tool_op(description = "Replace a message's blocks. Its author, or whom the author lists. base_rev is the rev you edited from, recorded and never judged.", example = examples::edit)]
    Edit {
        resource: Resource,
        seq: u64,
        blocks: Vec<Block>,
        base_rev: Option<u32>,
    } = 3,
    #[tool_op(description = "Delete a message, leaving a tombstone. Its author, or the resource's program, which carries its moderators' deletes (chat's DeleteMessage).", example = examples::delete)]
    Delete { resource: Resource, seq: u64 } = 4,
    #[tool_op(description = "React to a message as yourself with one emoji, or take your reaction back (on false): a fully-qualified Unicode emoji, like 👍, or a custom emoji the network holds (Emojis lists them), written :name:. A sealed conversation takes only Unicode's.", example = examples::react)]
    React {
        resource: Resource,
        seq: u64,
        emoji: String,
        on: bool,
    } = 5,
    #[tool_op(description = "Add a custom emoji :name: whose picture is a blob the network holds. The row is yours, so only you remove it. Refused while a program still hands its history over (Move), since its emoji come with it.", example = examples::add_emoji)]
    AddEmoji { name: String, image: BlobId } = 6,
    #[tool_op(description = "Remove a custom emoji you added.", example = examples::remove_emoji)]
    RemoveEmoji { name: String } = 7,
    #[tool_op(description = "Save a message for yourself, or take it back out.", example = examples::save)]
    Save {
        resource: Resource,
        seq: u64,
        saved: bool,
    } = 8,
    #[tool_op(description = "Hear every top-level message of a resource's conversation (listening), or stop, which keeps Mentions as your choice there; SetNotices none puts back the default.", example = examples::listen)]
    Listen { resource: Resource, listening: bool } = 9,
    #[tool_op(description = "Set your notify level in a resource's conversation: All, Mentions or Off; none puts back the default.", example = examples::set_notices)]
    SetNotices {
        resource: Resource,
        notices: Option<Notices>,
    } = 10,
    #[tool_op(description = "Be told every message of a resource's conversation without its counting as for you (watching), or stop.", example = examples::watch)]
    Watch { resource: Resource, watching: bool } = 11,
    #[tool_op(description = "Set listening and the notify level in a resource for many accounts at once, each yours or one you manage.", example = examples::choose_for_many)]
    ChooseForMany {
        accounts: Vec<AccountNumber>,
        resource: Resource,
        listening: bool,
        notices: Option<Notices>,
    } = 12,
    #[tool_op(description = "Follow a resource's conversation or stop: it lists in your conversations and its unread count, and never wakes you. You for yourself; a resource's own program for anyone in its resource.", example = examples::follow)]
    Follow {
        resource: Resource,
        account: AccountNumber,
        following: bool,
    } = 13,
    #[tool_op(description = "Hold a resource's timeline foot, or a thread (thread its root seq), while no one else holds it. Your post there, Release, Break or losing the right to post ends it.", example = examples::take)]
    Take {
        resource: Resource,
        thread: Option<u64>,
    } = 14,
    #[tool_op(description = "Let go of your hold on a place.", example = examples::release)]
    Release {
        resource: Resource,
        thread: Option<u64>,
    } = 15,
    #[tool_op(description = "End everyone's hold on a place you may post in.", example = examples::break_hold)]
    Break {
        resource: Resource,
        thread: Option<u64>,
    } = 16,
    #[tool_op(description = "From a program: drop the place watch it kept from before. conversations tells no watcher: a place whose holds and drafts all end is announced (cleared) at the subscriptions role at its own duck:// path. A non-empty deliver is refused.", example = examples::watch_places)]
    WatchPlaces { deliver: Vec<u8> } = 17,
    #[tool_op(description = "Publish your device's MLS key packages, and a last-resort one, signed under its identity entry for program, for the sealed conversations of that program's resources to add it.", example = examples::publish_key_packages)]
    PublishKeyPackages {
        program: String,
        key_packages: Vec<Vec<u8>>,
        last_resort: Option<Vec<u8>>,
    } = 18,
    #[tool_op(description = "Seal a resource's conversation to the group its program names (its discussable answer's seal): its posts from then on are MLS application messages to that group.", example = examples::seal_group)]
    SealGroup { resource: Resource } = 19,
    #[tool_op(description = "Commit an MLS change to a sealed conversation's group, with its welcome for added devices.", example = examples::commit)]
    Commit {
        resource: Resource,
        commit: Vec<u8>,
        welcome: Option<Vec<u8>>,
    } = 20,
    #[tool_op(description = "Post an MLS application message at an address of a sealed conversation; in_timeline as Post.", example = examples::post_mls)]
    PostMls {
        at: Address,
        message_id: String,
        message: Vec<u8>,
        in_timeline: bool,
    } = 21,
    #[tool_op(description = "Ask to be added again to a sealed conversation's group, from a device holding a leaf of its own there that fell out of it. A leaf an account holds takes none: each of its devices opens the group from the archive rows the others write.", example = examples::rejoin)]
    Rejoin { resource: Resource } = 22,
    #[tool_op(description = "Does nothing and returns false. A sealed conversation's group keeps identity's Departed counts of its accounts from its last commit and reads them again at each post, so no removal is swept. Kept for clients that still send it.", example = examples::sweep)]
    Sweep { limit: u32 } = 23,
    #[tool_op(description = "Open the live session a conversation's typing rides on.", example = examples::prepare_live)]
    PrepareLive { resource: Resource } = 24,
    #[tool_op(description = "From a program, as itself: make its resources discussable, naming the variant tags conversations asks it by (discussable, and may_post, posted and link if it answers them; link reads a message link of the program's own as the resource and seq it names).", example = examples::register)]
    Register { hooks: Hooks } = 25,
    #[tool_op(description = "From a resource's own program: its access changed (sealed, archived, its posting rule), so conversations asks discussable again.", example = examples::retell)]
    Retell { kind: String, id: String } = 26,
    #[tool_op(description = "From a resource's own program, as an author it carries writes for (a user of another network over a link, or someone a line of its own is about): post, a notice placed without telling anyone, an edit, a delete or a reaction, each message named by its id.", example = examples::relay)]
    Relay {
        resource: Resource,
        author: Principal,
        write: Carried,
    } = 27,
    #[tool_op(description = "Refused: conversations follows each program rename as the programs role's renamed hook lands it, keeping a renamed program's conversations under the name they were first written under, so there is nothing to migrate.", example = examples::migrate)]
    Migrate {
        height: u64,
        first: Option<::program::ProgramId>,
        last: Option<::program::ProgramId>,
    } = 28,
    #[tool_op(description = "Take over up to limit rows of the older history a program still holds for its resources, as its hand hook gives them, with the ownership records of their message ids and emoji (ownership Take, from what the program offered), and have it let them go. Returns whether the stream ended: send it again until it answers true. Its resources take posts and reads once it says they moved. Anyone may.", returns = bool, example = examples::move_history)]
    Move { program: String, limit: u32 } = 29,
    #[tool_op(description = "From a program, as itself: name the tags of the query its resources' hearing is asked by and of the reply it answers (Hearing: an owner and a default level). The owner of one of its resources then hears it at that level unless it chose otherwise there. A program that registers none states no default: its resources are heard by choice and mentions alone.", example = examples::register_hearing)]
    RegisterHearing { hearing: Tags } = 30,
    #[tool_op(description = "From a program, as itself: turn a switch of its resources' conversations on or off; sent again, it replaces the value. notify_parent (off unless turned on): a new message at a part of one of its resources also leaves an activity notice, as its author, in the conversation one part above, linking the message. threads (on unless turned off): off, a thread reply in any of its resources' conversations is refused, and the conversation at each place is one discussion, its last responder taking a person's untagged word.", example = examples::switch)]
    Switch { switch: Switch, on: bool } = 31,
    #[tool_op(description = "From a program: drop the post watch it kept from before. conversations tells no watcher: every post is announced (posted) at the subscriptions role at its place's own duck:// path, with the borsh of Posted as its event (not its blocks). A non-empty deliver is refused.", example = examples::watch_posts)]
    WatchPosts { deliver: Vec<u8> } = 32,
    #[tool_op(description = "From a program, as itself: name the tags of the query a part of one of its resources is labelled by and of the reply it answers (Label: what the part is called and the path of the program's own link to it), asked with the resource's kind and id and the part's anchor. Any program registers it for any kind of part; PlaceLabel brokers it.", example = examples::register_part_label)]
    RegisterPartLabel { part_label: Tags } = 33,
    #[tool_op(description = "Refused: an account's device group is identity's, founded with identity's FoundDeviceGroup. Kept so earlier clients read why.", example = examples::seal_devices)]
    SealDevices { program: String, generation: u64 } = 35,
    #[tool_op(description = "Refused: an account's device group is identity's, committed with identity's CommitDeviceGroup. Kept so earlier clients read why.", example = examples::commit_devices)]
    CommitDevices {
        program: String,
        commit: Vec<u8>,
        welcome: Option<Vec<u8>>,
        chain: Vec<u8>,
    } = 36,
    #[tool_op(description = "Keep a sealed conversation's group state on entering epoch, sealed under the archive key of devices_epoch of your current device group (generation), for your other devices to open that epoch's posts; the first row for the conversation, you and epoch stays.", example = examples::archive)]
    Archive {
        resource: Resource,
        epoch: u64,
        generation: u64,
        devices_epoch: u64,
        sealed: Vec<u8>,
    } = 37,
    #[tool_op(description = "Refused: an account's MLS key is identity's, set with identity's SetAccountMlsKey. Kept so earlier clients read why.", example = examples::account_key)]
    AccountKey {
        program: String,
        generation: u64,
        epoch: u64,
        mls_signature_key: [u8; 32],
        sealed: Vec<u8>,
    } = 38,
    #[tool_op(description = "Publish a batch of KeyPackages of your account leaf for program's sealed conversations, signed under the account MLS key identity keeps for it, from a device holding a live leaf of your device group in identity, with upload: the batch's KeyPackageUpload sealed under that group's archive key of its current epoch, for your other devices to open their Welcomes. The batch replaces every package your account leaf offered before, and AccountPool names the device group's generation and epoch it was made under.", example = examples::publish_account_key_packages)]
    PublishAccountKeyPackages {
        program: String,
        key_packages: Vec<Vec<u8>>,
        last_resort: Option<Vec<u8>>,
        upload: Vec<u8>,
    } = 39,
    #[tool_op(description = "Post an MLS application message of your account leaf at an address of a sealed conversation, from a device of your device group, with the generation id openmls gave it; the first post at a generation id of an epoch stays and another device of yours hears it before it posts again. in_timeline as Post.", example = examples::post_account_mls)]
    PostAccountMls {
        at: Address,
        message_id: String,
        message: Vec<u8>,
        in_timeline: bool,
        generation_id: Vec<u8>,
    } = 40,
    #[tool_op(description = "From a program, as itself: name the tags of the query that says which conversation place one of its objects sits at and of the reply it answers (an optional Address of one of the program's own resources), asked with the object's kind and id as the program tells attribution about it. Any program registers it; PlaceOf brokers it.", example = examples::register_place_of)]
    RegisterPlaceOf { place_of: Tags } = 42,
    #[tool_op(description = "Refused: conversations notes who takes part in each discussion as each message lands, and the messages kept before that were filled in once, so there is nothing to fill.", returns = Option<(String, u64)>, example = examples::fill_discussions)]
    FillDiscussions {
        from: Option<(String, u64)>,
        limit: u32,
    } = 45,
    #[tool_op(description = "Sent by anyone: removes a page of limit rows of the turn conversations decided before harness owned it (whom each message passed its turn to, each place's last responder, the owed lines and who said they answer where) and books the next page for the next block while a row is left.", example = examples::retire_turns)]
    RetireTurns { limit: u64 } = 48,
    #[tool_op(description = "From a program, as itself: name the tags of the query that says which accounts take part in one of its resources and of the reply it answers (those of the accounts asked that it counts as the resource's members), asked with the resource's kind and id and the accounts. A person's top-level @agents then calls only the agents among the resource's listeners and followers that it counts. A program that registers none counts every account asked.", example = examples::register_members)]
    RegisterMembers { members: Tags } = 49,
    #[tool_op(description = "From a program, as itself: name the tags of the query that says which accounts may be named in one of its resources and of the reply it answers (those of the accounts asked that a message there may mention), asked with the resource's kind and id and the accounts. As a message is posted or edited there, a typed name that resolves to an account it does not answer stays text and a marked mention of one becomes plain text, so the message lands. A program that registers none lets every account be named.", example = examples::register_naming)]
    RegisterNaming { naming: Tags } = 50,
    #[tool_op(description = "Refused: a device reads and posts in a sealed conversation by its account's leaf, once another device of the account adds it to the account's device group in identity, and enters no group by itself.", example = examples::enter)]
    Enter { resource: Resource, commit: Vec<u8> } = 51,
    #[tool_op(description = "Refused: a sealed conversation's group keeps no door, since no device enters it from outside.", example = examples::open_door)]
    OpenDoor {
        resource: Resource,
        group_info: Vec<u8>,
    } = 52,
    #[tool_op(description = "Sent by anyone: notes, for the sealed conversations kept before they were noted as they change, which MLS key each account leaf stands on (what OldSeats answers), limit groups a block, and lets go of the doors kept for them; then lets go of each account key kept here before identity owned it that no leaf stands on. Books its next page for the next block while a row is left, and does nothing once done.", example = examples::index_seats)]
    IndexSeats { limit: u64 } = 53,
    #[tool_op(description = "Sent by anyone: notes, for the messages kept before they were noted as they are written, the duck:// links each writes in its thread (what ThreadLinks answers), limit messages a block. Books its next page for the next block while a message is left, and does nothing once done.", example = examples::index_thread_links)]
    IndexThreadLinks { limit: u64 } = 54,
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
    #[ask(Reply::Message(Option<MsgRow>))]
    #[reads(state::MESSAGE_IDS, state::MESSAGES, state::REACTIONS)]
    #[tool_query(description = "The message a message_id names, if you may read its conversation.", example = examples::by_id)]
    #[reads(state::NAMES)]
    MessageById { message_id: String } = 0,
    #[ask(Reply::Attention(Option<MsgRow>))]
    #[reads(state::ANSWERED, state::MESSAGES, state::REACTIONS)]
    #[tool_query(description = "The newest of author's threads in a resource that someone else answered last.", example = examples::attention)]
    #[reads(state::NAMES)]
    ThreadAttention {
        resource: Resource,
        author: Principal,
    } = 1,
    #[ask(Reply::Roots(PageResponse<MsgRow>))]
    #[reads(state::ROOTS, state::MESSAGES, state::REACTIONS)]
    #[tool_query(description = "A page of the timeline at an address, newest first: a resource's own (anchor []) or a part's; viewer names who reads, for read marks.", example = examples::roots)]
    #[reads(state::NAMES)]
    Roots {
        at: Address,
        viewer: Vec<Principal>,
        page: PageRequest,
    } = 2,
    #[ask(Reply::Messages(Vec<MsgRow>))]
    #[reads(state::MESSAGES, state::REACTIONS)]
    #[tool_query(description = "The messages of a resource's own timeline around seq: half a page before seq and the rest from it on, in seq order. MessagesAroundAt reads a part's.", example = examples::around)]
    #[reads(state::NAMES)]
    MessagesAround {
        resource: Resource,
        seq: u64,
        viewer: Vec<Principal>,
        page: PageRequest,
    } = 3,
    #[ask(Reply::Thread { root: Option<MsgRow>, replies: PageResponse<MsgRow> })]
    #[reads(state::REPLIES, state::MESSAGES, state::REACTIONS)]
    #[tool_query(description = "A thread: its root and a page of its replies in post order.", example = examples::thread_page)]
    #[reads(state::NAMES)]
    Thread {
        resource: Resource,
        root_seq: u64,
        viewer: Vec<Principal>,
        page: PageRequest,
    } = 4,
    #[ask(Reply::TagHits(PageResponse<MsgRow>))]
    #[reads(
        state::HEADS,
        state::MESSAGES,
        state::REACTIONS,
        state::WORDS,
        state::ROOM_WORDS
    )]
    #[tool_query(description = "Messages holding #tag, newest first, in one resource's conversation or every one you read.", example = examples::tag_search)]
    #[reads(state::NAMES)]
    TagSearch {
        tag: String,
        viewer: Vec<Principal>,
        resource: Option<Resource>,
        page: PageRequest,
    } = 5,
    #[ask(Reply::TextHits(PageResponse<MsgRow>))]
    #[reads(
        state::HEADS,
        state::MESSAGES,
        state::REACTIONS,
        state::WORDS,
        state::ROOM_WORDS
    )]
    #[tool_query(description = "Messages holding every word of text, newest first, in one resource's conversation or every one you read.", example = examples::text_search)]
    #[reads(state::NAMES)]
    TextSearch {
        text: String,
        viewer: Vec<Principal>,
        resource: Option<Resource>,
        page: PageRequest,
    } = 6,
    #[ask(Reply::Reactors(Vec<ReactedBy>))]
    #[reads(state::REACTIONS)]
    #[tool_query(description = "Who chose each emoji on each of seqs in a resource.", example = examples::reactors)]
    #[reads(state::NAMES)]
    Reactors { resource: Resource, seqs: Vec<u64> } = 7,
    #[ask(Reply::Listening(PageResponse<Resource>))]
    #[reads(state::LISTENING)]
    #[tool_query(description = "The resources an account listens to.", example = examples::listening)]
    #[reads(state::NAMES)]
    Listening {
        account: AccountNumber,
        page: PageRequest,
    } = 8,
    #[ask(Reply::Followed(Followed))]
    #[reads(state::ACCESS, state::FOLLOWING, state::TAKING_PART)]
    #[tool_query(description = "Where account is in a resource's conversation: following it, and which of roots' threads it follows.", example = examples::followed)]
    #[reads(state::NAMES)]
    Followed {
        resource: Resource,
        account: AccountNumber,
        roots: Vec<u64>,
    } = 9,
    #[ask(Reply::Notices(PageResponse<(Resource, Notices)>))]
    #[reads(state::NOTICES)]
    #[tool_query(description = "The resources where account set a notify level, with each level.", example = examples::notices)]
    #[reads(state::NAMES)]
    Notices {
        account: AccountNumber,
        page: PageRequest,
    } = 10,
    #[ask(Reply::Watching(PageResponse<Resource>))]
    #[reads(state::WATCHING)]
    #[tool_query(description = "The resources an account watches.", example = examples::watching)]
    #[reads(state::NAMES)]
    Watching {
        account: AccountNumber,
        page: PageRequest,
    } = 11,
    #[ask(Reply::Chosen { listening: bool, notices: Option<Notices> })]
    #[reads(state::LISTENING, state::NOTICES)]
    #[tool_query(description = "What account chose in a resource: listening and its notify level.", example = examples::chosen)]
    #[reads(state::NAMES)]
    Chosen {
        account: AccountNumber,
        resource: Resource,
    } = 12,
    #[ask(Reply::ChosenBy(Vec<AccountChoice>))]
    #[reads(state::LISTENING, state::NOTICES)]
    #[tool_query(description = "What each of accounts chose in a resource.", example = examples::chosen_by)]
    #[reads(state::NAMES)]
    ChosenBy {
        resource: Resource,
        accounts: Vec<AccountNumber>,
    } = 13,
    #[ask(Reply::PostedIn(PageResponse<Resource>))]
    #[reads(state::POSTED_IN)]
    #[tool_query(description = "The resources whose timeline an account wrote in.", example = examples::posted_in)]
    #[reads(state::NAMES)]
    PostedIn {
        account: AccountNumber,
        page: PageRequest,
    } = 14,
    #[ask(Reply::Concerned(PageResponse<AccountNumber>))]
    #[reads(
        state::HEADS,
        state::MESSAGES,
        state::ACCESS,
        state::FOLLOWING,
        state::TAKING_PART,
        state::SWITCHES,
        state::LISTENERS
    )]
    #[tool_query(description = "Who a resource's messages after a seq may be meant for.", example = examples::concerned)]
    #[reads(state::NAMES)]
    Concerned {
        resource: Resource,
        after: u64,
        page: PageRequest,
    } = 19,
    #[ask(Reply::Busy(Option<Holder>))]
    #[reads(state::LEASES)]
    #[tool_query(description = "Who other than for_account holds a place, if anyone.", example = examples::busy)]
    #[reads(state::NAMES)]
    Busy {
        resource: Resource,
        thread: Option<u64>,
        for_account: AccountNumber,
    } = 20,
    #[ask(Reply::Holders(PageResponse<Holder>))]
    #[reads(state::LEASES)]
    #[tool_query(description = "Everyone holding a place.", example = examples::holders)]
    #[reads(state::NAMES)]
    Holders {
        resource: Resource,
        thread: Option<u64>,
        page: PageRequest,
    } = 21,
    #[ask(Reply::Clients(Vec<(u64, Option<String>)>))]
    #[reads(state::CLIENTS)]
    #[tool_query(description = "The client each of seqs in a resource was posted from.", example = examples::clients)]
    #[reads(state::NAMES)]
    Clients { resource: Resource, seqs: Vec<u64> } = 22,
    #[ask(Reply::Repliers(Vec<(u64, Vec<MsgRow>)>))]
    #[reads(state::REPLIES, state::MESSAGES)]
    #[tool_query(description = "For each of roots in a resource, the first replies of each who replied.", example = examples::repliers)]
    #[reads(state::NAMES)]
    Repliers { resource: Resource, roots: Vec<u64> } = 23,
    #[ask(Reply::InTimeline(Vec<u64>))]
    #[reads(state::ROOTS)]
    #[tool_query(description = "Which of seqs in a resource show in its own timeline. InTimelineAt asks at a part.", example = examples::in_timeline)]
    #[reads(state::NAMES)]
    InTimeline { resource: Resource, seqs: Vec<u64> } = 24,
    #[ask(Reply::Quoted(PageResponse<((Resource, u64), Option<MsgRow>)>))]
    #[reads(state::MESSAGES, state::ACCESS, state::FOLLOWING)]
    #[tool_query(description = "The messages each (resource, seq) of sources names, as a quote reads them.", example = examples::quotes)]
    #[reads(state::NAMES)]
    Quotes {
        sources: Vec<(Resource, u64)>,
        page: PageRequest,
    } = 25,
    #[ask(Reply::Saved(PageResponse<SavedMessage>))]
    #[reads(state::SAVED, state::MESSAGES, state::ACCESS, state::FOLLOWING)]
    #[tool_query(description = "The messages account saved, newest saved first.", example = examples::saved)]
    #[reads(state::NAMES)]
    Saved {
        account: AccountNumber,
        page: PageRequest,
    } = 26,
    #[ask(Reply::SavedIn(PageResponse<u64>))]
    #[reads(state::SAVED_AT, state::ACCESS, state::FOLLOWING)]
    #[tool_query(description = "The seqs account saved in one resource.", example = examples::saved_in)]
    #[reads(state::NAMES)]
    SavedIn {
        account: AccountNumber,
        resource: Resource,
        page: PageRequest,
    } = 27,
    #[ask(Reply::Attached(Option<BlobId>))]
    #[reads(state::ATTACHED)]
    #[tool_query(description = "The blob a message holds for the file at path and snapshot it attaches.", example = examples::attached)]
    Attached { path: String, snapshot: [u8; 32] } = 28,
    #[ask(Reply::Emojis(PageResponse<Emoji>))]
    #[reads(state::EMOJIS)]
    #[tool_query(description = "The network's custom emoji by name.", example = examples::emojis)]
    Emojis { page: PageRequest } = 29,
    #[ask(Reply::LinkPreviews(::store::labels::Labels))]
    #[tool_query(description = "A label for each message link path you may read.", example = examples::link_previews)]
    LinkPreviews(::store::labels::LinkPreviews) = 30,
    #[ask(Reply::LinkPreview(Option<::program::preview::Preview>))]
    #[reads(state::MESSAGES, state::ACCESS, state::FOLLOWING)]
    #[tool_query(description = "A message link's preview, lines of its text.", example = examples::link_preview)]
    #[reads(state::NAMES)]
    LinkPreview { path: Vec<String>, lines: u64 } = 31,
    #[ask(Reply::Access(Option<Access>))]
    #[reads(state::ACCESS)]
    #[tool_query(description = "What a resource's program said of it when its conversation was made, or last retold.", example = examples::access)]
    #[reads(state::NAMES)]
    Access { resource: Resource } = 32,
    #[tool_query(description = "One conversations query, given as its borsh bytes, asked for reader. From a program conversations' params list as a proxy, a peers-only conversation reads as if reader asked; from any other program it reads as that program's own account. It answers what the query inside answers. An As inside an As is refused.", example = examples::as_reader)]
    As { reader: Principal, query: Vec<u8> } = 33,
    #[ask(Reply::Sealing(Vec<(Resource, u64)>))]
    #[reads(state::ROOM_EPOCHS)]
    #[tool_query(description = "For each resource, the epoch of its sealed group, for the sealed ones.", example = examples::sealing)]
    #[reads(state::NAMES)]
    Sealing { resources: Vec<Resource> } = 34,
    #[ask(Reply::Wraps(Vec<WrapRow>))]
    #[reads(state::WRAPS)]
    #[tool_query(description = "A sealed conversation's wraps for each of devices.", example = examples::wraps)]
    #[reads(state::NAMES)]
    Wraps {
        resource: Resource,
        devices: Vec<[u8; 32]>,
    } = 35,
    #[ask(Reply::Sealed(Vec<SealedRow>))]
    #[reads(state::SEALED_BODIES, state::MESSAGES)]
    #[tool_query(description = "The sealed bodies of seqs in a resource.", example = examples::sealed)]
    #[reads(state::NAMES)]
    Sealed { resource: Resource, seqs: Vec<u64> } = 36,
    #[ask(Reply::Group(Option<Group>))]
    #[reads(state::GROUPS)]
    #[tool_query(description = "A sealed conversation's MLS group.", example = examples::group)]
    #[reads(state::NAMES)]
    Group { resource: Resource } = 37,
    #[ask(Reply::Commits(Vec<(u64, Vec<u8>)>))]
    #[reads(state::COMMITS)]
    #[tool_query(description = "A sealed group's commits from epoch from, at most limit.", example = examples::commits)]
    #[reads(state::NAMES)]
    Commits {
        resource: Resource,
        from: u64,
        limit: u32,
    } = 38,
    #[ask(Reply::Welcome(Option<Vec<u8>>))]
    #[reads(state::WELCOMES)]
    #[tool_query(description = "A sealed group's welcome at epoch.", example = examples::welcome)]
    #[reads(state::NAMES)]
    Welcome { resource: Resource, epoch: u64 } = 39,
    #[ask(Reply::KeyPackages(Vec<(Vec<u8>, Option<Vec<u8>>)>))]
    #[reads(state::KEY_PACKAGES)]
    #[tool_query(description = "The key packages each of devices published under its entry for program.", example = examples::key_packages)]
    #[reads(state::NAMES)]
    KeyPackages {
        program: String,
        devices: Vec<Vec<u8>>,
    } = 40,
    #[ask(Reply::MlsSealed(Vec<MlsRow>))]
    #[reads(state::MLS_BODIES, state::MESSAGES)]
    #[tool_query(description = "A sealed conversation's MLS messages after seq after, at most limit.", example = examples::mls_sealed)]
    #[reads(state::NAMES)]
    MlsSealed {
        resource: Resource,
        after: u64,
        limit: u32,
    } = 41,
    #[ask(Reply::Swept { swept: u64, head: u64 })]
    #[tool_query(description = "Answers 0 of 0: nothing is swept (see Sweep). Kept for clients that still ask.", example = examples::swept)]
    Swept = 42,
    #[ask(Reply::Heads(Vec<(Resource, u64)>))]
    #[reads(state::HEADS)]
    #[tool_query(description = "The newest seq of each of resources' conversations, replies counted; one with no message yet is left out.", example = examples::heads)]
    #[reads(state::NAMES)]
    Heads { resources: Vec<Resource> } = 43,
    #[ask(Reply::Label(Option<Label>))]
    #[reads(state::HOOKS)]
    #[tool_query(description = "What a resource is called and the path of its link, as its program names it (its label hook), answered to whoever may read its conversation; null where the program names none, and to anyone else.", example = examples::label)]
    #[reads(state::NAMES)]
    #[reads_every_block_of(resource.program)]
    Label { resource: Resource } = 44,
    #[ask(Reply::Parts(PageResponse<PartHead>))]
    #[reads(state::PART_HEADS)]
    #[tool_query(description = "Each part of a resource that holds a message: its anchor, how many messages show in its timeline and its newest seq, replies counted, at most page.limit.", example = examples::parts)]
    #[reads(state::NAMES)]
    Parts {
        resource: Resource,
        page: PageRequest,
    } = 45,
    #[ask(Reply::Messages(Vec<MsgRow>))]
    #[reads(state::MESSAGES, state::REACTIONS)]
    #[tool_query(description = "The messages at a place (a resource's own timeline or one of its parts) around seq: half a page before seq and the rest from it on, in seq order.", example = examples::around_at)]
    #[reads(state::NAMES)]
    MessagesAroundAt {
        at: Address,
        seq: u64,
        viewer: Vec<Principal>,
        page: PageRequest,
    } = 46,
    #[ask(Reply::InTimeline(Vec<u64>))]
    #[reads(state::ROOTS)]
    #[tool_query(description = "Which of seqs show in the timeline at a place: a resource's own (anchor []) or one of its parts.", example = examples::in_timeline_at)]
    #[reads(state::NAMES)]
    InTimelineAt { at: Address, seqs: Vec<u64> } = 47,
    #[ask(Reply::Switches(Vec<(Switch, bool)>))]
    #[reads(state::SWITCHES)]
    #[tool_query(description = "Each switch of a program's resources' conversations and whether it is on: the value the program turned, else the switch's default (notify_parent off, threads on).", example = examples::switches)]
    #[reads(state::NAMES)]
    Switches { program: String } = 48,
    #[ask(Reply::Linked(Option<(Resource, Option<u64>)>))]
    #[reads(state::HOOKS)]
    #[tool_query(description = "The resource a duck:// link of this network names, and the seq of the message it names where it names one: a message link as its program's link hook says, or a link in conversations' own form; null where it names none.", example = examples::linked)]
    #[reads(state::NAMES)]
    Linked { link: String } = 49,
    #[ask(Reply::Label(Option<Label>))]
    #[reads(state::HOOKS, state::PART_LABELS)]
    #[tool_query(description = "What a place is called and the path of the resource program's own link to it: the resource's label hook for its own timeline (anchor []), its program's part label hook for a part, answered to whoever may read the conversation there; null where the program names none, and to anyone else.", example = examples::place_label)]
    #[reads(state::NAMES)]
    #[reads_every_block_of(at.resource.program)]
    PlaceLabel { at: Address } = 50,
    #[ask(Reply::DeviceGroup(Option<(u64, Group)>))]
    #[reads(state::GROUPS, state::DEVICE_GENERATIONS)]
    #[tool_query(description = "An account's current device group for program's sealed conversations, with its generation.", example = examples::device_group)]
    #[reads(state::NAMES)]
    DeviceGroup {
        program: String,
        account: AccountNumber,
    } = 51,
    #[ask(Reply::Commits(Vec<(u64, Vec<u8>)>))]
    #[reads(state::COMMITS)]
    #[tool_query(description = "The commits of generation of an account's device group from epoch from, at most limit.", example = examples::device_commits)]
    #[reads(state::NAMES)]
    DeviceCommits {
        program: String,
        account: AccountNumber,
        generation: u64,
        from: u64,
        limit: u32,
    } = 52,
    #[ask(Reply::Welcome(Option<Vec<u8>>))]
    #[reads(state::WELCOMES)]
    #[tool_query(description = "The welcome at epoch of generation of an account's device group.", example = examples::device_welcome)]
    #[reads(state::NAMES)]
    DeviceWelcome {
        program: String,
        account: AccountNumber,
        generation: u64,
        epoch: u64,
    } = 53,
    #[ask(Reply::ArchiveChain(Vec<(u64, Vec<u8>)>))]
    #[reads(state::ARCHIVE_CHAINS)]
    #[tool_query(description = "The archive chain of generation of an account's device group from epoch from, at most limit: each epoch's sealed archive key of the epoch before it.", example = examples::archive_chain)]
    #[reads(state::NAMES)]
    ArchiveChain {
        program: String,
        account: AccountNumber,
        generation: u64,
        from: u64,
        limit: u32,
    } = 54,
    #[ask(Reply::Archived(Vec<ArchiveRow>))]
    #[reads(state::ARCHIVE)]
    #[tool_query(description = "An account's archive rows of a sealed conversation from epoch from, at most limit, to its readers.", example = examples::archived)]
    #[reads(state::NAMES)]
    Archived {
        resource: Resource,
        account: AccountNumber,
        from: u64,
        limit: u32,
    } = 55,
    #[ask(Reply::AccountKey(Option<AccountKey>))]
    #[reads(state::ACCOUNT_KEYS)]
    #[tool_query(description = "An account's account leaf key for program's sealed conversations: the device group and epoch it was set at, its MLS signature key, and whether it is retired (a device of that group was removed, and a device of the group sets a new one); null before one is set.", example = examples::account_key_query)]
    #[reads(state::NAMES)]
    AccountKey {
        program: String,
        account: AccountNumber,
    } = 56,
    #[ask(Reply::AccountUploads(Vec<(u64, u64, Vec<u8>)>))]
    #[reads(state::ACCOUNT_UPLOADS)]
    #[tool_query(description = "An account's account leaf KeyPackage uploads for program from number from, at most limit: each one's number, the device group epoch it was sealed at and the sealed upload.", example = examples::account_uploads)]
    #[reads(state::NAMES)]
    AccountUploads {
        program: String,
        account: AccountNumber,
        from: u64,
        limit: u32,
    } = 57,
    #[ask(Reply::Hearing(Option<Hearing>))]
    #[reads(state::HEARING)]
    #[tool_query(description = "Who hears a resource by default, as its program states it through its hearing hook: an owner and the level it hears at; null where the program registered no hearing or states none for the resource.", example = examples::hearing)]
    #[reads(state::NAMES)]
    Hearing { resource: Resource } = 58,
    #[ask(Reply::Reached(PageResponse<AccountNumber>))]
    #[reads(
        state::MESSAGE_IDS,
        state::MESSAGES,
        state::ACCESS,
        state::FOLLOWING,
        state::TAKING_PART,
        state::SWITCHES,
        state::LISTENERS,
        state::LISTENING,
        state::NOTICES
    )]
    #[tool_query(description = "Everyone the message of message_id reaches by itself: each person it relates to and each account it tags, none where they turned its place off.", example = examples::reached)]
    Reached {
        message_id: String,
        page: PageRequest,
    } = 59,
    #[ask(Reply::Place(Option<Address>))]
    #[reads(state::PLACES_OF)]
    #[tool_query(description = "Which conversation place an object of a program sits at, as its program states it through its place hook: an address of one of that program's own resources, answered to whoever may read the conversation there; null where the program registered no hook, states none, or names another program's resource, and to anyone else.", example = examples::place_of)]
    #[reads(state::NAMES)]
    PlaceOf { object: Resource } = 60,
    #[ask(Reply::Renamed(PageResponse<(String, Name)>))]
    #[reads(state::NAMES)]
    #[tool_query(description = "A page of the renamed programs' names: a current name with the name its conversations are kept under (StoredAs, the first it had), and that kept name with the current one (Now). A client that builds conversations' keys or cursors itself (a view matching written keys, a sealed client naming its device group) builds them from the kept name, which KeptAs answers for one program.", example = examples::renamed)]
    Renamed { page: PageRequest } = 61,
    #[ask(Reply::Newest(Vec<(Resource, u64, bool)>))]
    #[reads(state::HEADS, state::SEQ_PLACES, state::MESSAGES)]
    #[tool_query(description = "The newest seq of each of resources' conversations, replies counted, and whether the asking reader wrote that message; one with no message yet is left out.", example = examples::newest)]
    Newest { resources: Vec<Resource> } = 62,
    #[ask(Reply::Parts(PageResponse<PartHead>))]
    #[reads(state::PART_HEADS)]
    #[tool_query(description = "Of the parts of a resource given, by anchor, the ones that hold a message, in the order asked, a page at a time: each one's anchor, how many messages show in its timeline and its newest seq, replies counted. What a reader asks for the parts a block wrote.", example = examples::part_heads)]
    PartHeads {
        resource: Resource,
        parts: Vec<Vec<Part>>,
        page: PageRequest,
    } = 63,
    #[ask(Reply::Hears(Vec<(AccountNumber, Hears)>))]
    #[reads(state::HEARING, state::LISTENING, state::NOTICES)]
    #[tool_query(description = "What each of accounts hears at a resource, in the order asked: its own choice there (listens, mentions or off) over the default the resource's program states through its hearing hook, where its owner hears it whole and everyone else unchosen.", example = examples::hears)]
    #[reads(state::NAMES)]
    Hears {
        resource: Resource,
        accounts: Vec<AccountNumber>,
    } = 68,
    #[ask(Reply::Hearers(PageResponse<Hearer>))]
    #[reads(
        state::HEARING,
        state::LISTENING,
        state::NOTICES,
        state::LISTENERS,
        state::FOLLOWING
    )]
    #[tool_query(description = "The accounts that hear a resource's top level, a page at a time, each with what it hears there: first those hearing every top-level post (listening: its owner hearing it whole by default, then each listener in the order it chose to listen), then those that follow it.", example = examples::hearers)]
    #[reads(state::NAMES)]
    Hearers {
        resource: Resource,
        page: PageRequest,
    } = 69,
    #[ask(Reply::HasPosted(bool))]
    #[reads(state::POSTED_IN, state::NAMES)]
    #[tool_query(description = "Whether this account has written a top-level post in this resource, using the same record as PostedIn.", example = examples::has_posted)]
    HasPosted {
        account: AccountNumber,
        resource: Resource,
    } = 71,
    #[ask(Reply::KeptAs(::program::ProgramId))]
    #[reads(state::NAMES)]
    #[tool_query(description = "The name a program's conversations are kept under: the first name it had once conversations followed its renames, else the name asked. A client that keys conversations' places itself keys them by this name, so a key it wrote before a rename is the key it reads after one.", example = examples::kept_as)]
    KeptAs { program: ::program::ProgramId } = 72,
    #[ask(Reply::AccountPool(Option<AccountPool>))]
    #[reads(state::ACCOUNT_POOLS)]
    #[tool_query(description = "The KeyPackages an account offers for its account leaf in program's sealed conversations: the generation and epoch its device group in identity was at when one of its devices last published them, and how many batches it has published; null before any. A device of the account publishes a new batch, which replaces the one offered, when these are not its device group's.", example = examples::account_pool)]
    #[reads(state::NAMES)]
    AccountPool {
        program: String,
        account: AccountNumber,
    } = 73,
    #[ask(Reply::PoolUploads(Vec<(u64, PoolUpload)>))]
    #[reads(state::POOL_UPLOADS)]
    #[tool_query(description = "The uploads of an account's account leaf KeyPackage batches for program from number from, at most limit: each one's number, the generation and epoch of the account's device group in identity whose archive key seals it, and the sealed upload its other devices open their Welcomes by.", example = examples::pool_uploads)]
    #[reads(state::NAMES)]
    PoolUploads {
        program: String,
        account: AccountNumber,
        from: u64,
        limit: u32,
    } = 74,
    #[ask(Reply::LeafKeys(Vec<Option<[u8; 32]>>))]
    #[reads(state::ACCOUNT_KEYS, state::DEVICE_GENERATIONS)]
    #[tool_query(description = "For each of accounts, in their order, the MLS key its account leaf in program's sealed conversations stands on: identity's live account MLS key once the account founded its device group there, else the key kept here before identity owned it while identity counts no departure for the account; null where none stands. What a device seats each account's leaf under when it plans a commit.", example = examples::leaf_keys)]
    #[reads(state::NAMES)]
    LeafKeys {
        program: String,
        accounts: Vec<AccountNumber>,
    } = 75,
    #[ask(Reply::Members(Vec<AccountNumber>))]
    #[reads(state::MEMBERSHIP)]
    #[tool_query(description = "Of accounts, in the order asked, those that take part in a resource, as its program states it through its members hook; every account asked where the program registered none. The agents a person's top-level @agents calls at a resource are its listening and following agents that this answers.", example = examples::members)]
    #[reads(state::NAMES)]
    Members {
        resource: Resource,
        accounts: Vec<AccountNumber>,
    } = 76,
    #[ask(Reply::Unread(Vec<bool>))]
    #[reads(
        state::INVOLVED_BY_TIP,
        state::ROOTS,
        state::MESSAGES,
        state::SEQ_PLACES,
        state::FOLLOWING,
        state::ACCESS
    )]
    #[tool_query(description = "For each place, in the order asked, whether it holds a message from someone else past where the asking reader read it to (each place with its ReadPosition): the newest top-level post of a place the reader follows or is a direct peer of, or the newest message of a discussion the reader takes part in (wrote in, or was mentioned in), tagged or not. False where the reader may not read the place or no account asks.", example = examples::unread)]
    #[reads(state::NAMES)]
    Unread {
        places: Vec<(Address, ReadPosition)>,
    } = 77,
    #[ask(Reply::Nameable(Vec<AccountNumber>))]
    #[reads(state::NAMING)]
    #[tool_query(description = "Of accounts, in the order asked, those a message at a resource may mention, as its program states it through its naming hook; where the program registered none, this network's accounts and no user of another network. What a composer's @ offers of another network's users.", example = examples::nameable)]
    #[reads(state::NAMES)]
    Nameable {
        resource: Resource,
        accounts: Vec<AccountNumber>,
    } = 78,
    #[ask(Reply::Welcome(Option<Vec<u8>>))]
    #[tool_query(description = "Answers none: a sealed conversation's group keeps no door.", example = examples::door)]
    Door { resource: Resource } = 79,
    #[ask(Reply::OldSeats {
        seats: Vec<AccountSeat>,
        next: Option<AccountSeat>,
    })]
    #[reads(state::SEATS)]
    #[tool_query(description = "The sealed conversations of program the asking account sits in by an account leaf that stands on another MLS key than the account's current one in identity, each with the key it stands on, a page of limit at a time (next resumes after). No post lands in such a conversation until a commit moves the leaf to the current key; a device of the account that holds the key it stands on commits that. Empty where no account asks.", example = examples::old_seats)]
    #[reads(state::NAMES)]
    OldSeats {
        program: String,
        after: Option<AccountSeat>,
        limit: u32,
    } = 80,
    #[ask(Reply::ThreadLinks(PageResponse<(u64, String)>))]
    #[reads(thread_links::THREAD_LINKS)]
    #[tool_query(description = "The duck:// links the messages of one thread write, its first message (named by at's last part, message) and its replies, newest message first, each with the seq of the message that writes it: a link two messages write is answered for each. A link in a quote or in the summary of a fold is not the message's own and is left out. A deleted message writes none.", example = examples::thread_links)]
    #[reads(state::NAMES)]
    ThreadLinks { at: Address, page: PageRequest } = 81,
    #[ask(Reply::Reread { root: Option<RowNow>, rows: PageResponse<RowNow> })]
    #[reads(state::ROOTS, state::REPLIES, state::MESSAGES, state::REACTIONS)]
    #[tool_query(description = "A page of messages as Roots, Thread or MessagesAroundAt answers it (read), for a reader who still has some of them: held names each by its seq and the first 16 bytes of the SHA-256 of the borsh row it was answered with, and a row that is answered the same now comes as Held(seq), any other whole. With held empty every row is whole.", example = examples::reread)]
    #[reads(state::NAMES)]
    Reread { read: Rows, held: Vec<RowHeld> } = 82,
}

#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Message(Option<MsgRow>) = 0,
    Attention(Option<MsgRow>) = 1,
    Roots(PageResponse<MsgRow>) = 2,
    Messages(Vec<MsgRow>) = 3,
    Thread {
        root: Option<MsgRow>,
        replies: PageResponse<MsgRow>,
    } = 4,
    TagHits(PageResponse<MsgRow>) = 5,
    TextHits(PageResponse<MsgRow>) = 6,
    Reactors(Vec<ReactedBy>) = 7,
    Listening(PageResponse<Resource>) = 8,
    Followed(Followed) = 9,
    Notices(PageResponse<(Resource, Notices)>) = 10,
    Watching(PageResponse<Resource>) = 11,
    Chosen {
        listening: bool,
        notices: Option<Notices>,
    } = 12,
    ChosenBy(Vec<AccountChoice>) = 13,
    PostedIn(PageResponse<Resource>) = 14,
    Concerned(PageResponse<AccountNumber>) = 19,
    Busy(Option<Holder>) = 20,
    Holders(PageResponse<Holder>) = 21,
    Clients(Vec<(u64, Option<String>)>) = 22,
    Repliers(Vec<(u64, Vec<MsgRow>)>) = 23,
    InTimeline(Vec<u64>) = 24,
    Quoted(PageResponse<((Resource, u64), Option<MsgRow>)>) = 25,
    Saved(PageResponse<SavedMessage>) = 26,
    SavedIn(PageResponse<u64>) = 27,
    Attached(Option<BlobId>) = 28,
    Emojis(PageResponse<Emoji>) = 29,
    LinkPreviews(::store::labels::Labels) = 30,
    LinkPreview(Option<::program::preview::Preview>) = 31,
    Access(Option<Access>) = 32,
    Sealing(Vec<(Resource, u64)>) = 33,
    Wraps(Vec<WrapRow>) = 34,
    Sealed(Vec<SealedRow>) = 35,
    Group(Option<Group>) = 36,
    Commits(Vec<(u64, Vec<u8>)>) = 37,
    Welcome(Option<Vec<u8>>) = 38,
    KeyPackages(Vec<(Vec<u8>, Option<Vec<u8>>)>) = 39,
    MlsSealed(Vec<MlsRow>) = 40,
    Swept {
        swept: u64,
        head: u64,
    } = 41,
    Heads(Vec<(Resource, u64)>) = 42,
    Label(Option<Label>) = 43,
    Parts(PageResponse<PartHead>) = 44,
    Switches(Vec<(Switch, bool)>) = 45,
    Linked(Option<(Resource, Option<u64>)>) = 46,
    ArchiveChain(Vec<(u64, Vec<u8>)>) = 47,
    Archived(Vec<ArchiveRow>) = 48,
    DeviceGroup(Option<(u64, Group)>) = 49,
    AccountKey(Option<AccountKey>) = 50,
    AccountUploads(Vec<(u64, u64, Vec<u8>)>) = 51,
    Hearing(Option<Hearing>) = 52,
    Reached(PageResponse<AccountNumber>) = 53,
    Place(Option<Address>) = 54,
    Renamed(PageResponse<(String, Name)>) = 55,
    Newest(Vec<(Resource, u64, bool)>) = 56,
    Hears(Vec<(AccountNumber, Hears)>) = 61,
    Hearers(PageResponse<Hearer>) = 62,
    HasPosted(bool) = 64,
    KeptAs(::program::ProgramId) = 65,
    AccountPool(Option<AccountPool>) = 66,
    PoolUploads(Vec<(u64, PoolUpload)>) = 67,
    LeafKeys(Vec<Option<[u8; 32]>>) = 68,
    Members(Vec<AccountNumber>) = 69,
    Unread(Vec<bool>) = 70,
    Nameable(Vec<AccountNumber>) = 71,
    OldSeats {
        seats: Vec<AccountSeat>,
        next: Option<AccountSeat>,
    } = 72,
    ThreadLinks(PageResponse<(u64, String)>) = 73,
    Reread {
        root: Option<RowNow>,
        rows: PageResponse<RowNow>,
    } = 74,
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
    pub direct: bool,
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
pub enum Notices {
    Mentions,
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
pub struct MsgRow {
    pub root_key: String,
    pub seq: u64,
    pub message_id: String,
    pub author: Principal,
    pub height: u64,
    pub time: u64,
    pub blocks: Vec<Block>,
    pub text: String,
    pub deleted: bool,
    pub edited: bool,
    pub rev: u32,
    pub edited_at: Option<u64>,
    pub base_rev: Option<u32>,
    pub thread: Option<u64>,
    pub reply_count: u64,
    pub last_reply_seq: Option<u64>,
    pub reactions: Vec<Reaction>,
    pub tags: Vec<String>,
}

impl MsgRow {
    pub fn by(author: Principal) -> MsgRow {
        MsgRow {
            root_key: String::new(),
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
    pub reacted_by_me: bool,
}

#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
pub struct Emoji {
    pub name: String,
    pub image: BlobId,
    pub added_by: Principal,
    pub added_at: u64,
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
pub struct PartHead {
    pub anchor: Vec<Part>,
    pub count: u64,
    pub head: u64,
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
        root_key: String,
        thread: Option<u64>,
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
pub struct ArchiveRow {
    pub epoch: u64,
    pub generation: u64,
    pub devices_epoch: u64,
    pub sealed: Vec<u8>,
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
pub struct AccountSeat {
    pub resource: Resource,
    pub mls_signature_key: [u8; 32],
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
            "Post",
            "PostText",
            "Notify",
            "Edit",
            "Delete",
            "React",
            "AddEmoji",
            "RemoveEmoji",
            "Save",
            "Listen",
            "SetNotices",
            "Watch",
            "ChooseForMany",
            "Follow",
            "Take",
            "Release",
            "Break",
            "WatchPlaces",
            "PublishKeyPackages",
            "SealGroup",
            "Commit",
            "PostMls",
            "Rejoin",
            "Sweep",
            "PrepareLive",
            "Register",
            "Retell",
            "Relay",
            "Migrate",
            "Move",
            "RegisterHearing",
            "Switch",
            "WatchPosts",
            "RegisterPartLabel",
            "-",
            "SealDevices",
            "CommitDevices",
            "Archive",
            "AccountKey",
            "PublishAccountKeyPackages",
            "PostAccountMls",
            "-",
            "RegisterPlaceOf",
            "-",
            "-",
            "FillDiscussions",
            "-",
            "-",
            "RetireTurns",
            "RegisterMembers",
            "RegisterNaming",
            "Enter",
            "OpenDoor",
            "IndexSeats",
            "IndexThreadLinks",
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
        root_key: channel.into(),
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

pub struct Contract;

impl ::program::Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
}
