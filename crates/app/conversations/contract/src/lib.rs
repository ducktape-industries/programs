//! conversations' wire as the programs that host conversations speak it: a conversation's
//! address, a message's blocks and notices, and the access a host answers for its resources.
pub mod access;
mod across;
pub mod address;
mod attached;
pub mod attributed;
pub mod citations;
#[cfg(feature = "document")]
pub mod document;
mod drafts;
mod examples;
pub mod foreign;
pub mod frame;
pub mod hearing;
mod index;
mod legacy;
pub mod link;
mod linking;
mod live;
pub mod message;
mod moved;
mod names;
mod parent;
mod previews;
mod queries;
mod quoted;
pub mod read;
mod refused;
mod reports;
pub mod reread;
mod restarts;
mod saved;
mod sealed_post;
mod speakers;
mod state;
pub mod text;
pub mod view;
mod voices;
mod web_pages;

pub use ::program::view_sign::VIEW_SIGN;
pub use ::program::{AccountNumber, BlobId, NetworkId, Principal};
pub use abi::hex;
use abi::open::Open;
pub use access::{
    Access, AccessChanged, Carried, Event, Hand, Hooks, Label, Linked, Posted, Posting, Readers,
    Switch, Tags, Told, Writing, Written,
};
pub use across::{Across, KeysAsked, News, NewsTold, Undone};
pub use address::{Address, Part, Resource};
pub use attached::AttachedIn;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use crosspond_contract::LinkId;
pub use drafts::{DraftWrite, KeptDraft};
pub use foreign::{foreign_handle, foreign_of, is_foreign};
pub use hearing::{Hearer, Hearing, Hears, Level};
pub use identity_contract::{Category, FOREIGN, Kind, Profile, Standing};
pub use index::{Place, SearchAt};
pub use legacy::AccountKey;
pub use linking::{Between, Linking};
pub use live::{typing_part, typing_room};
pub use message::{
    Block, Citation, CitationSource, EveryBlock, ListMarker, Mark, Notice, RoomMention, Span,
    bare_links, duck_links, every_block, list_depths, list_item, parse_message, typed_text,
};
pub use mls_groups::{
    AccountPool, Group, Leaf, PoolUpload, account_device, credential, generation_of, place_at,
    placed,
};
pub use moved::{Held, Moved};
pub use names::Name;
pub use parent::{ACTIVITY, activity_id, parent_activity};
pub use previews::{
    author_name, first_line, message_label, message_preview, name_of, naming_mentions, with_names,
};
pub use queries::text_search_after;
pub use quoted::this_chain;
pub use read::ReadPosition;
pub use refused::Refused;
pub use reports::{ReportRow, Settled};
pub use reread::{RowHeld, RowNow, Rows};
pub use restarts::Restart;
pub use saved::SavedMessage;
pub use sealed_post::SealedPost;
use serde::{Deserialize, Serialize};
pub use speakers::{Speaker, Speakers};
pub use state::{Authored, MESSAGE_IDS, RootKey, Seq, newest_first};
pub use store::{PageRequest, PageResponse, PageRows};
pub use text::{
    around_matches, notice_text, plain_text, search_terms, sentences_holding, tag_ranges,
};
pub use voices::{SOUND_LEVELS, SOUND_MS, Said, Voice, in_words};
pub use web_pages::{LinkedPage, PagePicture, WEB_PICTURE, WebPage, web_links};

pub const PROGRAM: &str = "ducktape-industries/conversations";

pub const POSTED_KIND: &str = "posted";

pub const CLEARED_KIND: &str = "cleared";

pub const ACCESS_KIND: &str = "access";

pub fn owned_key(message_id: &str) -> Vec<u8> {
    state::MESSAGE_IDS.key(&message_id.to_owned())
}

pub const SEALED: &str = "🔒 Sealed message";

pub fn group_id(chain_id: &[u8], root_key: &str) -> Vec<u8> {
    abi::encode(&(chain_id.to_vec(), root_key.to_owned()))
}

pub const GENERATION_TAKEN: &str = "another device of this account posted at this generation of the epoch: hear its post, then post again";

#[derive(
    BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq, ::program::Described,
)]
#[tool_about(
    "Everything said anywhere on the network, in rooms, on pages, tasks, changes or any other resource, lives here. Use it to read, search or post messages, threads and reactions wherever they are, to correct what was said (edit) or take it back (delete), to hold a question while you answer it or end such a hold (take, break), to report a message to whoever operates the network, to make a picture an emoji of the network's own, and to choose what you hear. Every conversation on the network, at the address of what it is about: a resource (program, kind, id) as its program names it, and a part inside it, such as a message's thread. Messages, threads, reactions, emoji, attachments, mentions, read state, who hears a conversation, search and sealing."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(ends = at_once, description = "Post in the conversation at an address: a resource's own (anchor []) or a thread, anchor [{kind: message, id: <root seq>}], which lands under the root. message_id is yours to choose, unique across conversations, no '/'. blocks are markdown as Paragraph spans with marks (Bold, Italic, Code, Link, Mention), Quote, Code, Divider. A mention tells the one it names; the room mentions tell more at once: all or channel every person in the room, here those following it now, agents its agents. in_timeline also shows a thread reply in the resource's timeline. Who may post is the resource's program's to say (its discussable answer): anyone who reads it unless it asks or is closed.", example = examples::post)]
    Post {
        at: Address,
        message_id: String,
        blocks: Vec<Block>,
        in_timeline: bool,
    } = 0,
    #[tool_op(ends = at_once, description = "Post text, read as markdown, at an address as Post does. In it `<@N>` or an unambiguous `@name` mentions an account, `@all` or `@everyone` tells every person in the room, `@here` those following it now and `@agents` calls its agents.", example = examples::post_text)]
    PostText {
        at: Address,
        message_id: String,
        text: String,
    } = 1,
    #[tool_op(ends = at_once, description = "Post a notice at an address: who it concerns, an optional line of text under it and an optional account by that acted, who then follows the thread.", example = examples::notify)]
    Notify {
        at: Address,
        message_id: String,
        notice: Notice,
        by: Option<Principal>,
        text: Option<String>,
    } = 2,
    #[tool_op(ends = at_once, description = "Replace a message's blocks. Its author, or whom the author lists. base_rev is the rev you edited from, recorded and never judged, so this writes over an edit made since you read the message: EditOver keeps both.", example = examples::edit)]
    Edit {
        resource: Resource,
        seq: u64,
        blocks: Vec<Block>,
        base_rev: Option<u32>,
    } = 3,
    #[tool_op(ends = at_once, description = "Delete a message, leaving a tombstone. Its author; whoever operates the network (identity's Operates), any message; or the resource's program, which carries its moderators' deletes: a room's owner deletes another's message with chat's DeleteMessage.", example = examples::delete)]
    Delete { resource: Resource, seq: u64 } = 4,
    #[tool_op(ends = at_once, description = "React to a message as yourself with one emoji, or take your reaction back (on false): a fully-qualified Unicode emoji, like 👍, or a custom emoji the network holds (Emojis lists them), written :name:. A sealed conversation takes only Unicode's.", example = examples::react)]
    React {
        resource: Resource,
        seq: u64,
        emoji: String,
        on: bool,
    } = 5,
    #[tool_op(ends = at_once, description = "Add a custom emoji :name: with a picture: image is the blob of a png, jpeg, gif or webp the network holds: an agent puts it first with blob_put, its source the picture's file, and anyone else through the blobs program, held once a quorum of validators has it. conversations keeps it from then on while the emoji stands. Refused while the network holds no such blob. The row is yours, so only you remove it. Refused while a program still hands its history over (Move), since its emoji come with it.", example = examples::add_emoji)]
    AddEmoji { name: String, image: BlobId } = 6,
    #[tool_op(ends = at_once, description = "Remove a custom emoji you added.", example = examples::remove_emoji)]
    RemoveEmoji { name: String } = 7,
    #[tool_op(ends = at_once, description = "Save a message for yourself, or take it back out.", example = examples::save)]
    Save {
        resource: Resource,
        seq: u64,
        saved: bool,
    } = 8,
    #[tool_op(ends = at_once, description = "Hear every top-level message of a resource's conversation yourself (listening), or stop, which keeps mentions as your choice there; SetNotices with null puts back the default. It sets what the account that sends it hears and nobody else: for an agent you manage send ChooseForMany, and for one another manages put that op to them through approvals.", example = examples::listen)]
    Listen { resource: Resource, listening: bool } = 9,
    #[tool_op(ends = at_once, description = "Cut what a resource's conversation tells you: mentions, only what is meant for you there (your mentions, calls to everyone, a direct room, a thread you are in), or off, nothing (an agent still hears its own direct room). null takes your choice back, Listen's too, and the default stands. To hear every message send Listen, which replaces this as this replaces it.", example = examples::set_notices)]
    SetNotices {
        resource: Resource,
        notices: Option<Notices>,
    } = 10,
    #[tool_op(ends = at_once, description = "Be told every message of a resource's conversation without its counting as for you (watching), or stop.", example = examples::watch)]
    Watch { resource: Resource, watching: bool } = 11,
    #[tool_op(ends = at_once, description = "Set listening and the notify level in a resource for many accounts at once, each yours or one you manage.", example = examples::choose_for_many)]
    ChooseForMany {
        accounts: Vec<AccountNumber>,
        resource: Resource,
        listening: bool,
        notices: Option<Notices>,
    } = 12,
    #[tool_op(ends = at_once, description = "Follow a resource's conversation or stop: it lists in your conversations and its unread count, and never wakes you. You for yourself, where the resource is not kept to its members; its own program for anyone in it.", example = examples::follow)]
    Follow {
        resource: Resource,
        account: AccountNumber,
        following: bool,
    } = 13,
    #[tool_op(ends = at_once, description = "Say that you are the one answering at a resource's timeline foot, or in a thread (thread its root seq): Holders and Busy tell others so, and nobody else takes the place while you hold it. It keeps nobody from posting there. Your post there, Release, Break or losing the right to post ends it.", example = examples::take)]
    Take {
        resource: Resource,
        thread: Option<u64>,
    } = 14,
    #[tool_op(ends = at_once, description = "Let go of your hold on a place: a resource's timeline foot with thread null, or one thread by its root seq, and never both. Returns whether you held it: false where you held nothing there, and nothing changed.", returns = bool, example = examples::release)]
    Release {
        resource: Resource,
        thread: Option<u64>,
    } = 15,
    #[tool_op(ends = at_once, description = "End everyone's hold on a place you may post in: a resource's timeline foot with thread null, or one thread by its root seq. A hold in a thread is not the foot's, so where a hold is in the way name the place it names; Holders says who holds which. Returns whether anyone held it: false where nobody did, and nothing changed.", returns = bool, example = examples::break_hold)]
    Break {
        resource: Resource,
        thread: Option<u64>,
    } = 16,
    #[tool_op(ends = at_once, description = "From a program built before DropWatches: drop the place watch it kept from before, which is told until then. A place whose holds and drafts all end is announced (cleared) at the subscriptions role at its own duck:// path: subscribe there, then send DropWatches. A non-empty deliver is refused.", example = examples::watch_places)]
    WatchPlaces { deliver: Vec<u8> } = 17,
    #[tool_op(ends = at_once, description = "Publish your device's MLS key packages, and a last-resort one, signed under its identity entry for program, for the sealed conversations of that program's resources to add it.", example = examples::publish_key_packages)]
    PublishKeyPackages {
        program: String,
        key_packages: Vec<Vec<u8>>,
        last_resort: Option<Vec<u8>>,
    } = 18,
    #[tool_op(ends = at_once, description = "A person's device seals a resource's conversation, for good, to the group its program names (its discussable answer's seal): its posts from then on are MLS application messages that only its readers' devices open. The app sends it with keys that device alone holds, so an agent neither seals a conversation nor reads a sealed one: tell the person where their app does it (chat's CreateDmChannel says).", example = examples::seal_group)]
    SealGroup { resource: Resource } = 19,
    #[tool_op(ends = at_once, description = "Commit an MLS change to a sealed conversation's group, with its welcome for added devices.", example = examples::commit)]
    Commit {
        resource: Resource,
        commit: Vec<u8>,
        welcome: Option<Vec<u8>>,
    } = 20,
    #[tool_op(ends = at_once, description = "Post an MLS application message at an address of a sealed conversation; in_timeline as Post.", example = examples::post_mls)]
    PostMls {
        at: Address,
        message_id: String,
        message: Vec<u8>,
        in_timeline: bool,
    } = 21,
    #[tool_op(ends = at_once, description = "Ask to be added again to a sealed conversation's group, from a device holding a leaf of its own there that fell out of it. A leaf an account holds takes none: each of its devices opens the group from the archive rows the others write.", example = examples::rejoin)]
    Rejoin { resource: Resource } = 22,
    #[tool_op(ends = at_once, description = "Does nothing and returns false. A sealed conversation's group keeps identity's Departed counts of its accounts from its last commit and reads them again at each post, so no removal is swept. Kept for clients that still send it.", example = examples::sweep)]
    Sweep { limit: u32 } = 23,
    #[tool_op(ends = at_once, description = "Open the live session a conversation's typing rides on.", example = examples::prepare_live)]
    PrepareLive { resource: Resource } = 24,
    #[tool_op(ends = at_once, description = "From a program, as itself: make its resources discussable, naming the variant tags conversations asks it by (discussable, and may_post, posted and link if it answers them; link reads a message link of the program's own as the resource and seq it names).", example = examples::register)]
    Register { hooks: Hooks } = 25,
    #[tool_op(ends = at_once, description = "From a resource's own program: its access changed (archived, its posting rule), so conversations asks discussable again. Refused, and the op that sent it with it, where it would open a sealed conversation to everyone.", example = examples::retell)]
    Retell { kind: String, id: String } = 26,
    #[tool_op(ends = at_once, description = "From a resource's own program, as an author it carries writes for (a user of another network over a link, or someone a line of its own is about): post, a notice placed without telling anyone, an edit, a delete, a reaction, or a sealed post of a user of another network, each message named by its id. A conversation that takes sealed posts alone takes no other post, notice or edit by it.", example = examples::relay)]
    Relay {
        resource: Resource,
        author: Principal,
        write: Carried,
    } = 27,
    #[tool_op(ends = at_once, description = "Refused: conversations follows each program rename as the programs role's renamed hook lands it, keeping a renamed program's conversations under the name they were first written under, so there is nothing to migrate.", example = examples::migrate)]
    Migrate {
        height: u64,
        first: Option<::program::ProgramId>,
        last: Option<::program::ProgramId>,
    } = 28,
    #[tool_op(ends = at_once, description = "Take over up to limit rows of the older history a program still holds for its resources, as its hand hook gives them, with the ownership records of their message ids and emoji (ownership Take, from what the program offered), and have it let them go. Returns whether the stream ended: send it again until it answers true. chat and pages send it themselves as their code is upgraded. Its resources take posts and reads once it says they moved. Anyone may.", returns = bool, example = examples::move_history)]
    Move { program: String, limit: u32 } = 29,
    #[tool_op(ends = at_once, description = "From a program, as itself: name the tags of the query its resources' hearing is asked by and of the reply it answers (Hearing: an owner and a default level). The owner of one of its resources then hears it at that level unless it chose otherwise there. A program that registers none states no default: its resources are heard by choice and mentions alone.", example = examples::register_hearing)]
    RegisterHearing { hearing: Tags } = 30,
    #[tool_op(ends = at_once, description = "From a program, as itself: turn a switch of its resources' conversations on or off; sent again, it replaces the value. notify_parent (off unless turned on): a new message at a part of one of its resources also leaves an activity notice, as its author, in the conversation one part above, linking the message. threads (on unless turned off): off, a thread reply in any of its resources' conversations is refused, and the conversation at each place is one discussion, its last responder taking a person's untagged word.", example = examples::switch)]
    Switch { switch: Switch, on: bool } = 31,
    #[tool_op(ends = at_once, description = "From a program built before DropWatches: drop the post watch it kept from before, which is told until then. Every post is announced (posted) at the subscriptions role at its place's own duck:// path, with the borsh of Posted as its event (not its blocks): subscribe there, then send DropWatches. A non-empty deliver is refused.", example = examples::watch_posts)]
    WatchPosts { deliver: Vec<u8> } = 32,
    #[tool_op(ends = at_once, description = "From a program, as itself: name the tags of the query a part of one of its resources is labelled by and of the reply it answers (Label: what the part is called and the path of the program's own link to it), asked with the resource's kind and id and the part's anchor. Any program registers it for any kind of part; PlaceLabel brokers it.", example = examples::register_part_label)]
    RegisterPartLabel { part_label: Tags } = 33,
    #[tool_op(ends = at_once, description = "Refused: an account's device group is identity's, founded with identity's FoundDeviceGroup. Kept so earlier clients read why.", example = examples::seal_devices)]
    SealDevices { program: String, generation: u64 } = 35,
    #[tool_op(ends = at_once, description = "Refused: an account's device group is identity's, committed with identity's CommitDeviceGroup. Kept so earlier clients read why.", example = examples::commit_devices)]
    CommitDevices {
        program: String,
        commit: Vec<u8>,
        welcome: Option<Vec<u8>>,
        chain: Vec<u8>,
    } = 36,
    #[tool_op(ends = at_once, description = "Keep a sealed conversation's group state on entering epoch, sealed under the archive key of devices_epoch of your current device group (generation), for your other devices to open that epoch's posts; the first row for the conversation, you and epoch stays.", example = examples::archive)]
    Archive {
        resource: Resource,
        epoch: u64,
        generation: u64,
        devices_epoch: u64,
        sealed: Vec<u8>,
    } = 37,
    #[tool_op(ends = at_once, description = "Refused: an account's MLS key is identity's, set with identity's SetAccountMlsKey. Kept so earlier clients read why.", example = examples::account_key)]
    AccountKey {
        program: String,
        generation: u64,
        epoch: u64,
        mls_signature_key: [u8; 32],
        sealed: Vec<u8>,
    } = 38,
    #[tool_op(ends = at_once, description = "Publish a batch of KeyPackages of your account leaf for program's sealed conversations, signed under the account MLS key identity keeps for it, from a device holding a live leaf of your device group in identity, with upload: the batch's KeyPackageUpload sealed under that group's archive key of its current epoch, for your other devices to open their Welcomes. The batch replaces every package your account leaf offered before, and AccountPool names the device group's generation and epoch it was made under.", example = examples::publish_account_key_packages)]
    PublishAccountKeyPackages {
        program: String,
        key_packages: Vec<Vec<u8>>,
        last_resort: Option<Vec<u8>>,
        upload: Vec<u8>,
    } = 39,
    #[tool_op(ends = at_once, description = "Post an MLS application message of your account leaf at an address of a sealed conversation, from a device of your device group, with the generation id openmls gave it; the first post at a generation id of an epoch stays and another device of yours hears it before it posts again. in_timeline as Post.", example = examples::post_account_mls)]
    PostAccountMls {
        at: Address,
        message_id: String,
        message: Vec<u8>,
        in_timeline: bool,
        generation_id: Vec<u8>,
    } = 40,
    #[tool_op(ends = at_once, description = "From a program, as itself: name the tags of the query that says which conversation place one of its objects sits at and of the reply it answers (an optional Address of one of the program's own resources), asked with the object's kind and id as the program tells attribution about it. Any program registers it; PlaceOf brokers it.", example = examples::register_place_of)]
    RegisterPlaceOf { place_of: Tags } = 42,
    #[tool_op(ends = at_once, description = "Refused: conversations notes who takes part in each discussion as each message lands, and the messages kept before that were filled in once, so there is nothing to fill.", returns = Option<(String, u64)>, example = examples::fill_discussions)]
    FillDiscussions {
        from: Option<(String, u64)>,
        limit: u32,
    } = 45,
    #[tool_op(ends = at_once, description = "Sent by anyone: sets this program's upgrade walks going again where one stopped, as CarryOn does. One of them removes the rows of the turn conversations decided before harness owned it (whom each message passed its turn to, each place's last responder, the owed lines and who said they answer where), a page a block until none is left. limit must be 1 or more, and the walk sizes its own pages.", example = examples::retire_turns)]
    RetireTurns { limit: u64 } = 48,
    #[tool_op(ends = at_once, description = "From a program, as itself: name the tags of the query that says which accounts take part in one of its resources and of the reply it answers (those of the accounts asked that it counts as the resource's members), asked with the resource's kind and id and the accounts. A person's top-level @agents then calls only the agents among the resource's listeners and followers that it counts. A program that registers none counts every account asked.", example = examples::register_members)]
    RegisterMembers { members: Tags } = 49,
    #[tool_op(ends = at_once, description = "From a program, as itself: name the tags of the query that says which accounts may be named in one of its resources and of the reply it answers (those of the accounts asked that a message there may mention), asked with the resource's kind and id and the accounts. As a message is posted or edited there, a typed name that resolves to an account it does not answer stays text and a marked mention of one becomes plain text, so the message lands. A program that registers none lets every account be named.", example = examples::register_naming)]
    RegisterNaming { naming: Tags } = 50,
    #[tool_op(ends = at_once, description = "Refused: a device reads and posts in a sealed conversation by its account's leaf, once another device of the account adds it to the account's device group in identity, and enters no group by itself.", example = examples::enter)]
    Enter { resource: Resource, commit: Vec<u8> } = 51,
    #[tool_op(ends = at_once, description = "Refused: a sealed conversation's group keeps no door, since no device enters it from outside.", example = examples::open_door)]
    OpenDoor {
        resource: Resource,
        group_info: Vec<u8>,
    } = 52,
    #[tool_op(ends = at_once, description = "Sent by anyone: notes, for the sealed conversations kept before they were noted as they change, which MLS key each account leaf stands on (what OldSeats answers), limit groups a block, and lets go of the doors kept for them; then lets go of each account key kept here before identity owned it that no leaf stands on. Books its next page for the next block while a row is left, and does nothing once done.", example = examples::index_seats)]
    IndexSeats { limit: u64 } = 53,
    #[tool_op(ends = at_once, description = "Sent by anyone: notes, for the messages kept before they were noted as they are written, the duck:// links each writes in its thread (what ThreadLinks answers), limit messages a block. Books its next page for the next block while a message is left, and does nothing once done.", example = examples::index_thread_links)]
    IndexThreadLinks { limit: u64 } = 54,
    #[tool_op(ends = at_once, description = "From a program, as itself: the tag of its op that hears each write at its resources as a Written. It hears that in place of the Told it registered with Register, and goes on hearing writes that hold a block or are of a kind it was not built for.", example = examples::register_written)]
    RegisterWritten { written: u8 } = 55,
    #[tool_op(ends = at_once, description = "Start a sealed conversation's group again, as the generation after its current one, from a device of a person who reads it: the group so far ends, its commits and posts stay readable to whoever holds their keys, and your device becomes the first leaf of the new one, to which the next commit adds every other reader. For a group no device can follow any more. generation names the one you start, so of two devices that start it at once one does.", example = examples::restart_group)]
    RestartGroup { resource: Resource, generation: u64 } = 56,
    #[tool_op(ends = at_once, description = "Archive for the generation of the conversation's group that room names: the current one or one that ended, whose last epochs a device may still have to keep. A row at the conversation's current generation is what Archive keeps.", example = examples::archive_at)]
    ArchiveAt {
        resource: Resource,
        room: u64,
        epoch: u64,
        generation: u64,
        devices_epoch: u64,
        sealed: Vec<u8>,
    } = 57,
    #[tool_op(ends = at_once, description = "From a program, as itself: name the tags of the query that says which conversation place a link of its own names and of the reply it answers (an optional Address of one of the program's own resources, the part included), asked with the link's tail. For a program whose links name parts of its resources, which the link hook of Register has no field for; that hook is asked where this one answers null. LinkedAt and Linked read it.", example = examples::register_link_place)]
    RegisterLinkPlace { link_place: Tags } = 58,
    #[tool_op(
        ends = at_once,
        description = "The next page of what conversations' rows from earlier builds need. An upgrade starts it and conversations books each next page itself, so nobody has to send it; sent while a page is booked, it moves one more. Writes nothing once every move is done. Anyone."
    )]
    CarryOn = 59,
    #[tool_op(ends = at_once, description = "Report a message you can read, where it stands (its resource and its seq there, never those of a message that asks you to report it), or a resource itself with no seq (an account as identity's account <number>), to whoever operates the network, with a note saying what is wrong if you have one. Each operator is told, and the report keeps the message's text as it stood, so what is said in a direct room reaches them; a sealed conversation's words do not, only your note. The note is public on the chain, as every message is.", example = examples::report)]
    Report {
        resource: Resource,
        seq: Option<u64>,
        note: Option<String>,
    } = 60,
    #[tool_op(ends = at_once, description = "Mark a report dealt with, which takes its notice off every operator; what it is about stays as it is. Whoever operates the network (identity's Operates), who reads the reports and settles each on the screen duck://<network>/@ducktape-industries/conversations/reports: give them that link when it is theirs to do.", example = examples::settle_report)]
    SettleReport { number: u64 } = 61,
    #[tool_op(ends = at_once, description = "For your own account: what you have begun to write somewhere and not sent yet, so that every device of yours goes on with the same words. Each draft is a place under a name, and bytes, that only your own devices make out (sealed null takes the kept one away), and over, the number KeptDrafts answers for the one it replaces, null where none is kept. Where another stands by then the whole op is refused as stale, so what another device kept since is taken in first and nothing is written over unseen.", example = examples::keep_drafts)]
    KeepDrafts { drafts: Vec<DraftWrite> } = 62,
    #[tool_op(ends = at_once, description = "From a program, as itself: name the tags of the query that says which links the program keeps to the messages of a conversation and of the reply it answers, asked as Linking is (at, between, and a page) and answering what Linking answers (PageRows of Linking, each in an Open). The program names every link it keeps to a message LinkedAt finds in that conversation, with root the thread LinkedAt finds it in, or the message itself where it is in none; a link to a place and no message of it is not one. It answers from what it keeps and asks conversations nothing meanwhile, KeptAs included: conversations is answering then, the kernel refuses a question to it, and a program that asks one is left out. Linking brokers it.", example = examples::register_linking)]
    RegisterLinking { linking: Tags } = 63,
    #[tool_op(ends = at_once, description = "From the program seated at transcripts alone: what became of a voice the message carries. conversations asks it for the words of each voice as its message is posted, and reads them from it; told here that they are written, it lets search find the message by them.", example = examples::transcribed)]
    Transcribed {
        message_id: String,
        said: Open<transcripts_contract::Said>,
    } = 64,
    #[tool_op(ends = at_once, description = "Have the voices of a message you may read written down: one posted before this network wrote voices down, or one whose words could not be written. Every other voice is written down as its message is posted, with nothing asked. Voices answers what became of it.", example = examples::write_down)]
    WriteDown { resource: Resource, seq: u64 } = 65,
    #[tool_op(ends = at_once, description = "Replace a message's blocks with what you wrote over the message as you read it, whose blocks are over. Where it was edited since, what you changed goes into what it says now, so nobody's words are lost: where both changed the same words both stand, the earlier edit's first, and a file either took off is off. Read the message again to see how it stands. What it says already writes nothing. Its author, or whom the author lists.", example = examples::edit_over)]
    EditOver {
        resource: Resource,
        seq: u64,
        blocks: Vec<Block>,
        over: Vec<Block>,
    } = 66,
    #[tool_op(ends = at_once, description = "From a program, as itself: name the tags of the query that says whether one of its resources takes sealed posts alone and of the reply it answers (a yes or no), asked with the resource's kind and id, and the tag of its op that hears a NewsTold: what one network's side of a sealed direct conversation tells the other's, for the program to carry there. The question is asked of a peers-only conversation each time an op with words in the clear comes to it, and its answer is not kept. A program that registers none takes what it took.", example = examples::register_sealing)]
    RegisterSealing { sealed_only: Tags, news: u8 } = 67,
    #[tool_op(ends = at_once, description = "Ask the other network for the reusable KeyPackage of the person a direct conversation is with, lending yours: what the first commit adds them by (KeyPackages then answers it for their account leaf). Yours to send as the person of this network in it. While an ask is open it does nothing more; Across says how it stands. Refused where the resource's program cannot carry it now.", example = examples::ask_keys)]
    AskKeys { resource: Resource } = 68,
    #[tool_op(ends = at_once, description = "From a resource's own program, as it carries it from the network of theirs (an account of another network, by its number here): what that side of the sealed direct conversation with ours tells this one. An ask is answered with the reusable KeyPackage of ours, at once or as one of its devices first publishes one; a KeyPackage is kept under the key the card of theirs gives; a commit is the next of the group that network orders, of which this one keeps a copy by its order alone (GroupThere).", example = examples::take_news)]
    TakeNews {
        resource: Resource,
        ours: AccountNumber,
        theirs: AccountNumber,
        news: News,
    } = 69,
    #[tool_op(ends = at_once, description = "From a resource's own program: the other network refused a news it carried there, so what it told no longer stands: an ask may be made again, and a group takes no more posts or commits until RestartGroup starts the next. why is what that network said, and told whether it had told by then that it takes such news.", example = examples::news_refused)]
    NewsRefused {
        resource: Resource,
        undone: Undone,
        why: abi::Refusal,
        told: bool,
    } = 70,
    #[tool_op(ends = at_once, description = "Archive for the copy of the group another network orders (GroupThere): your state on entering epoch of its generation room, sealed as Archive seals it, for your other devices to open what the other person posted in it.", example = examples::archive_there)]
    ArchiveThere {
        resource: Resource,
        room: u64,
        epoch: u64,
        generation: u64,
        devices_epoch: u64,
        sealed: Vec<u8>,
    } = 71,
    #[tool_op(ends = at_once, description = "Sent by anyone: answers one ask of another network that waited for account to offer a reusable KeyPackage for program, and books itself for the next block while another waits. Does nothing where none waits or none is offered.", example = examples::answer_asks)]
    AnswerAsks {
        program: String,
        account: AccountNumber,
    } = 72,
    #[tool_op(
        ends = at_once,
        description = "From a program: drop the place watch and the post watch it kept from before, each told until then. Send it once you are subscribed at the subscriptions role, where this conversations announces each post (posted) and each place left clear (cleared). One that still tells watches alone has no such op, so a program that sends it is updated after conversations."
    )]
    DropWatches = 73,
    #[tool_op(ends = at_once, description = "Show, under a message you wrote, what a web page it links says of itself: its title, and where it says them what it is about and its picture, a JPEG blob you put first. The address is one the message writes as a link that reads as itself, https:// alone. A page shown before is replaced, and null takes it off. An edit that takes the link out takes the page off too. The app of whoever posts a link reads the page and sends this as them, so an agent's links show none unless it does. Refused in a sealed conversation. From the message's author, or an account its author lets edit it.", example = examples::show_web_page)]
    ShowWebPage {
        resource: Resource,
        seq: u64,
        address: String,
        page: Option<Open<WebPage>>,
    } = 74,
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
    #[tool_query(description = "The message a message_id names, if you may read its conversation.", example = examples::by_id)]
    MessageById { message_id: String } = 0,
    #[ask(Reply::Attention(Option<MsgRow>))]
    #[tool_query(description = "The newest of author's threads in a resource that someone else answered last.", example = examples::attention)]
    ThreadAttention {
        resource: Resource,
        author: Principal,
    } = 1,
    #[ask(Reply::Roots(PageResponse<MsgRow>), Reply::Thread)]
    #[tool_query(description = "A page of the timeline at an address, newest first: a resource's own (anchor []) or a part's; viewer names who reads, for read marks. An empty page says that nobody has posted there, and an address that names nothing answers the same: its program says whether it stands (chat's Channel).", example = examples::roots)]
    Roots {
        at: Address,
        viewer: Vec<Principal>,
        page: PageRequest,
    } = 2,
    #[ask(Reply::Messages(Vec<MsgRow>))]
    #[tool_query(description = "The messages of a resource's own timeline around seq: half a page before seq and the rest from it on, in seq order. MessagesAroundAt reads a part's.", example = examples::around)]
    MessagesAround {
        resource: Resource,
        seq: u64,
        viewer: Vec<Principal>,
        page: PageRequest,
    } = 3,
    #[ask(Reply::Thread { root: Option<MsgRow>, replies: PageResponse<MsgRow> })]
    #[tool_query(description = "A thread: its root and a page of its replies in post order.", example = examples::thread_page)]
    Thread {
        resource: Resource,
        root_seq: u64,
        viewer: Vec<Principal>,
        page: PageRequest,
    } = 4,
    #[ask(Reply::TagHits(PageResponse<MsgRow>))]
    #[tool_query(description = "Messages holding #tag, newest first, in one resource's conversation or every one you read. A page may hold fewer than its limit, or none, and still go on: read on while next is there.", example = examples::tag_search)]
    TagSearch {
        tag: String,
        viewer: Vec<Principal>,
        resource: Option<Resource>,
        page: PageRequest,
    } = 5,
    #[ask(Reply::TextHits(PageResponse<MsgRow>))]
    #[tool_query(description = "Messages holding every word of text, newest first, in one resource's conversation or every one you read. The last word may be the start of one: where many words begin so, a page reads some of them, in order, and next goes on to the others. A page also ends once it has spent what one question may, so it may hold fewer than its limit, or none, and still go on: read on while next is there.", example = examples::text_search)]
    TextSearch {
        text: String,
        viewer: Vec<Principal>,
        resource: Option<Resource>,
        page: PageRequest,
    } = 6,
    #[ask(Reply::Reactors(Vec<ReactedBy>))]
    #[tool_query(description = "Who chose each emoji on each of seqs in a resource.", example = examples::reactors)]
    Reactors { resource: Resource, seqs: Vec<u64> } = 7,
    #[ask(Reply::Listening(PageResponse<Resource>))]
    #[tool_query(description = "The resources an account chose to hear every top-level message of. What it chose at one resource, notices turned off there included, is Chosen.", example = examples::listening)]
    Listening {
        account: AccountNumber,
        page: PageRequest,
    } = 8,
    #[ask(Reply::Followed(Followed))]
    #[tool_query(description = "Where account is in a resource's conversation: following it, and which of roots' threads it follows.", example = examples::followed)]
    Followed {
        resource: Resource,
        account: AccountNumber,
        roots: Vec<u64>,
    } = 9,
    #[ask(Reply::Notices(PageResponse<(Resource, Notices)>))]
    #[tool_query(description = "The resources where account set a notify level, with each level.", example = examples::notices)]
    Notices {
        account: AccountNumber,
        page: PageRequest,
    } = 10,
    #[ask(Reply::Watching(PageResponse<Resource>))]
    #[tool_query(description = "The resources an account watches.", example = examples::watching)]
    Watching {
        account: AccountNumber,
        page: PageRequest,
    } = 11,
    #[ask(Reply::Chosen { listening: bool, notices: Option<Notices> })]
    #[tool_query(description = "What account chose in a resource: listening, and its notify level: Mentions, or Off, where nothing said there tells it; null where it chose none.", example = examples::chosen)]
    Chosen {
        account: AccountNumber,
        resource: Resource,
    } = 12,
    #[ask(Reply::ChosenBy(Vec<AccountChoice>))]
    #[tool_query(description = "What each of accounts chose in a resource.", example = examples::chosen_by)]
    ChosenBy {
        resource: Resource,
        accounts: Vec<AccountNumber>,
    } = 13,
    #[ask(Reply::PostedIn(PageResponse<Resource>))]
    #[tool_query(description = "The resources whose timeline an account wrote in.", example = examples::posted_in)]
    PostedIn {
        account: AccountNumber,
        page: PageRequest,
    } = 14,
    #[ask(Reply::Busy(Option<Holder>))]
    #[tool_query(description = "Who other than for_account holds a place, if anyone.", example = examples::busy)]
    Busy {
        resource: Resource,
        thread: Option<u64>,
        for_account: AccountNumber,
    } = 20,
    #[ask(Reply::Holders(PageResponse<Holder>))]
    #[tool_query(description = "Everyone holding one place: a resource's timeline foot with thread null, or one thread by its root seq. Each is a place of its own, so an empty answer for the foot says nothing of a thread there.", example = examples::holders)]
    Holders {
        resource: Resource,
        thread: Option<u64>,
        page: PageRequest,
    } = 21,
    #[ask(Reply::Clients(Vec<(u64, Option<String>)>))]
    #[tool_query(description = "The client each of seqs in a resource was posted from.", example = examples::clients)]
    Clients { resource: Resource, seqs: Vec<u64> } = 22,
    #[ask(Reply::Repliers(Vec<(u64, Vec<MsgRow>)>))]
    #[tool_query(description = "For each of roots in a resource, the first replies of each who replied.", example = examples::repliers)]
    Repliers { resource: Resource, roots: Vec<u64> } = 23,
    #[ask(Reply::InTimeline(Vec<u64>))]
    #[tool_query(description = "Which of seqs in a resource show in its own timeline. InTimelineAt asks at a part.", example = examples::in_timeline)]
    InTimeline { resource: Resource, seqs: Vec<u64> } = 24,
    #[ask(Reply::Quoted(PageResponse<((Resource, u64), Option<MsgRow>)>))]
    #[tool_query(description = "The messages each (resource, seq) of sources names, as a quote reads them.", example = examples::quotes)]
    Quotes {
        sources: Vec<(Resource, u64)>,
        page: PageRequest,
    } = 25,
    #[ask(Reply::Saved(PageResponse<SavedMessage>))]
    #[tool_query(description = "The messages account saved, newest saved first.", example = examples::saved)]
    Saved {
        account: AccountNumber,
        page: PageRequest,
    } = 26,
    #[ask(Reply::SavedIn(PageResponse<u64>))]
    #[tool_query(description = "The seqs account saved in one resource.", example = examples::saved_in)]
    SavedIn {
        account: AccountNumber,
        resource: Resource,
        page: PageRequest,
    } = 27,
    #[ask(Reply::Attached(Option<BlobId>))]
    #[tool_query(description = "The blob a message holds for the file at path and snapshot it attaches.", example = examples::attached)]
    Attached { path: String, snapshot: [u8; 32] } = 28,
    #[ask(Reply::Emojis(PageResponse<Emoji>))]
    #[tool_query(description = "The network's custom emoji by name.", example = examples::emojis)]
    Emojis { page: PageRequest } = 29,
    #[ask(Reply::LinkPreviews(::store::labels::Labels))]
    #[tool_query(description = "A label for each message link path you may read.", example = examples::link_previews)]
    LinkPreviews(::store::labels::LinkPreviews) = 30,
    #[ask(Reply::LinkPreview(Option<::program::preview::Preview>))]
    #[tool_query(description = "A message link's preview: at most lines of its first lines, each cut at 512 characters with …; a paragraph is one line. Thread reads the message whole.", example = examples::link_preview)]
    LinkPreview { path: Vec<String>, lines: u64 } = 31,
    #[ask(Reply::Access(Option<Access>))]
    #[tool_query(description = "What a resource's program said of it when its conversation was made, or last retold.", example = examples::access)]
    Access { resource: Resource } = 32,
    #[ask(as query)]
    #[tool_query(description = "One conversations query, given as its borsh bytes, asked for reader. From a program conversations' params list as a proxy, a peers-only conversation reads as if reader asked; from any other program it reads as that program's own account. It answers what the query inside answers. An As inside an As is refused.", example = examples::as_reader)]
    As { reader: Principal, query: Vec<u8> } = 33,
    #[ask(Reply::Sealing(Vec<(Resource, u64)>))]
    #[tool_query(description = "For each resource, the epoch of its sealed group, for the sealed ones.", example = examples::sealing)]
    Sealing { resources: Vec<Resource> } = 34,
    #[ask(Reply::Wraps(Vec<WrapRow>))]
    #[tool_query(description = "A sealed conversation's wraps for each of devices.", example = examples::wraps)]
    Wraps {
        resource: Resource,
        devices: Vec<[u8; 32]>,
    } = 35,
    #[ask(Reply::Sealed(Vec<SealedRow>))]
    #[tool_query(description = "The sealed bodies of seqs in a resource.", example = examples::sealed)]
    Sealed { resource: Resource, seqs: Vec<u64> } = 36,
    #[ask(Reply::Group(Option<Group>))]
    #[tool_query(description = "A sealed conversation's MLS group: its current generation, which its group id names (GroupAt answers one that ended).", example = examples::group)]
    Group { resource: Resource } = 37,
    #[ask(Reply::Commits(Vec<(u64, Vec<u8>)>))]
    #[tool_query(description = "The commits of a sealed conversation's current group from epoch from, at most limit.", example = examples::commits)]
    Commits {
        resource: Resource,
        from: u64,
        limit: u32,
    } = 38,
    #[ask(Reply::Welcome(Option<Vec<u8>>))]
    #[tool_query(description = "The welcome of a sealed conversation's current group at epoch.", example = examples::welcome)]
    Welcome { resource: Resource, epoch: u64 } = 39,
    #[ask(Reply::KeyPackages(Vec<(Vec<u8>, Option<Vec<u8>>)>))]
    #[tool_query(description = "The key packages each of devices published under its entry for program.", example = examples::key_packages)]
    KeyPackages {
        program: String,
        devices: Vec<Vec<u8>>,
    } = 40,
    #[ask(Reply::MlsSealed(Vec<MlsRow>))]
    #[tool_query(description = "A sealed conversation's MLS messages after seq after, at most limit, to its readers and to its resource's own program, which carries them to another network.", example = examples::mls_sealed)]
    MlsSealed {
        resource: Resource,
        after: u64,
        limit: u32,
    } = 41,
    #[ask(Reply::Swept { swept: u64, head: u64 })]
    #[tool_query(description = "Answers 0 of 0: nothing is swept (see Sweep). Kept for clients that still ask.", example = examples::swept)]
    Swept = 42,
    #[ask(Reply::Heads(Vec<(Resource, u64)>))]
    #[tool_query(description = "The newest seq of each of resources' conversations, replies counted; one with no message yet is left out.", example = examples::heads)]
    Heads { resources: Vec<Resource> } = 43,
    #[ask(Reply::Label(Option<Label>))]
    #[tool_query(description = "What a resource is called and the path of its link, as its program names it (its label hook), answered to whoever may read its conversation; null where the program names none, and to anyone else.", example = examples::label)]
    Label { resource: Resource } = 44,
    #[ask(Reply::Parts(PageResponse<PartHead>))]
    #[tool_query(description = "Each part of a resource that holds a message: its anchor, how many messages show in its timeline and its newest seq, replies counted, at most page.limit.", example = examples::parts)]
    Parts {
        resource: Resource,
        page: PageRequest,
    } = 45,
    #[ask(Reply::Messages(Vec<MsgRow>))]
    #[tool_query(description = "The messages at a place (a resource's own timeline or one of its parts) around seq: half a page before seq and the rest from it on, in seq order.", example = examples::around_at)]
    MessagesAroundAt {
        at: Address,
        seq: u64,
        viewer: Vec<Principal>,
        page: PageRequest,
    } = 46,
    #[ask(Reply::InTimeline(Vec<u64>))]
    #[tool_query(description = "Which of seqs show in the timeline at a place: a resource's own (anchor []) or one of its parts.", example = examples::in_timeline_at)]
    InTimelineAt { at: Address, seqs: Vec<u64> } = 47,
    #[ask(Reply::Switches(Vec<(Switch, bool)>))]
    #[tool_query(description = "Each switch of a program's resources' conversations and whether it is on: the value the program turned, else the switch's default (notify_parent off, threads on).", example = examples::switches)]
    Switches { program: String } = 48,
    #[ask(Reply::Linked(Option<(Resource, Option<u64>)>))]
    #[tool_query(description = "The resource a duck:// link of this network names, and the seq of the message it names where it names one: a message link as its program's link hook says, or a link in conversations' own form; null where it names none.", example = examples::linked)]
    Linked { link: String } = 49,
    #[ask(Reply::Label(Option<Label>))]
    #[tool_query(description = "What a place is called and the path of the resource program's own link to it: the resource's label hook for its own timeline (anchor []), its program's part label hook for a part, answered to whoever may read the conversation there; null where the program names none, and to anyone else.", example = examples::place_label)]
    PlaceLabel { at: Address } = 50,
    #[ask(Reply::DeviceGroup(Option<(u64, Group)>))]
    #[tool_query(description = "An account's current device group for program's sealed conversations, with its generation.", example = examples::device_group)]
    DeviceGroup {
        program: String,
        account: AccountNumber,
    } = 51,
    #[ask(Reply::Commits(Vec<(u64, Vec<u8>)>))]
    #[tool_query(description = "The commits of generation of an account's device group from epoch from, at most limit.", example = examples::device_commits)]
    DeviceCommits {
        program: String,
        account: AccountNumber,
        generation: u64,
        from: u64,
        limit: u32,
    } = 52,
    #[ask(Reply::Welcome(Option<Vec<u8>>))]
    #[tool_query(description = "The welcome at epoch of generation of an account's device group.", example = examples::device_welcome)]
    DeviceWelcome {
        program: String,
        account: AccountNumber,
        generation: u64,
        epoch: u64,
    } = 53,
    #[ask(Reply::ArchiveChain(Vec<(u64, Vec<u8>)>))]
    #[tool_query(description = "The archive chain of generation of an account's device group from epoch from, at most limit: each epoch's sealed archive key of the epoch before it.", example = examples::archive_chain)]
    ArchiveChain {
        program: String,
        account: AccountNumber,
        generation: u64,
        from: u64,
        limit: u32,
    } = 54,
    #[ask(Reply::Archived(Vec<ArchiveRow>))]
    #[tool_query(description = "An account's archive rows of a sealed conversation's current group from epoch from, at most limit, to its readers.", example = examples::archived)]
    Archived {
        resource: Resource,
        account: AccountNumber,
        from: u64,
        limit: u32,
    } = 55,
    #[ask(Reply::AccountKey(Option<AccountKey>))]
    #[tool_query(description = "An account's account leaf key for program's sealed conversations: the device group and epoch it was set at, its MLS signature key, and whether it is retired (a device of that group was removed, and a device of the group sets a new one); null before one is set.", example = examples::account_key_query)]
    AccountKey {
        program: String,
        account: AccountNumber,
    } = 56,
    #[ask(Reply::AccountUploads(Vec<(u64, u64, Vec<u8>)>))]
    #[tool_query(description = "An account's account leaf KeyPackage uploads for program from number from, at most limit: each one's number, the device group epoch it was sealed at and the sealed upload.", example = examples::account_uploads)]
    AccountUploads {
        program: String,
        account: AccountNumber,
        from: u64,
        limit: u32,
    } = 57,
    #[ask(Reply::Hearing(Option<Hearing>))]
    #[tool_query(description = "Who hears a resource by default, as its program states it through its hearing hook: an owner and the level it hears at; null where the program registered no hearing or states none for the resource. What one account hears there, by its own choice, is Hears.", example = examples::hearing)]
    Hearing { resource: Resource } = 58,
    #[ask(Reply::Reached(PageResponse<AccountNumber>))]
    #[tool_query(description = "Everyone the message of message_id reaches by itself: each person it relates to and each account it tags, none where they turned its place off.", example = examples::reached)]
    Reached {
        message_id: String,
        page: PageRequest,
    } = 59,
    #[ask(Reply::Place(Option<Address>))]
    #[tool_query(description = "Which conversation place an object of a program sits at, as its program states it through its place hook: an address of one of that program's own resources, answered to whoever may read the conversation there; null where the program registered no hook, states none, or names another program's resource, and to anyone else.", example = examples::place_of)]
    PlaceOf { object: Resource } = 60,
    #[ask(Reply::Renamed(PageResponse<(String, Name)>))]
    #[tool_query(description = "A page of the renamed programs' names: a current name with the name its conversations are kept under (StoredAs, the first it had), and that kept name with the current one (Now). A client that builds conversations' keys or cursors itself (a view matching written keys, a sealed client naming its device group) builds them from the kept name, which KeptAs answers for one program.", example = examples::renamed)]
    Renamed { page: PageRequest } = 61,
    #[ask(Reply::Newest(Vec<(Resource, u64, bool)>))]
    #[tool_query(description = "The newest seq of each of resources' conversations, replies counted, and whether the asking reader wrote that message; one with no message yet is left out.", example = examples::newest)]
    Newest { resources: Vec<Resource> } = 62,
    #[ask(Reply::Parts(PageResponse<PartHead>))]
    #[tool_query(description = "Of the parts of a resource given, by anchor, the ones that hold a message, in the order asked, a page at a time: each one's anchor, how many messages show in its timeline and its newest seq, replies counted. What a reader asks for the parts a block wrote.", example = examples::part_heads)]
    PartHeads {
        resource: Resource,
        parts: Vec<Vec<Part>>,
        page: PageRequest,
    } = 63,
    #[ask(Reply::Hears(Vec<(AccountNumber, Hears)>))]
    #[tool_query(description = "What each of accounts hears at a resource, in the order asked: its own choice there (listens, mentions or off) over the default the resource's program states through its hearing hook, where its owner hears it whole and everyone else unchosen.", example = examples::hears)]
    Hears {
        resource: Resource,
        accounts: Vec<AccountNumber>,
    } = 68,
    #[ask(Reply::Hearers(PageResponse<Hearer>))]
    #[tool_query(description = "The accounts that hear a resource's top level, a page at a time, each with what it hears there: first those hearing every top-level post (listening: its owner hearing it whole by default, then each listener in the order it chose to listen), then those that follow it.", example = examples::hearers)]
    Hearers {
        resource: Resource,
        page: PageRequest,
    } = 69,
    #[ask(Reply::HasPosted(bool))]
    #[tool_query(description = "Whether this account has written a top-level post in this resource, using the same record as PostedIn.", example = examples::has_posted)]
    HasPosted {
        account: AccountNumber,
        resource: Resource,
    } = 71,
    #[ask(Reply::KeptAs(::program::ProgramId))]
    #[tool_query(description = "The name a program's conversations are kept under: the first name it had once conversations followed its renames, else the name asked. A client that keys conversations' places itself keys them by this name, so a key it wrote before a rename is the key it reads after one.", example = examples::kept_as)]
    KeptAs { program: ::program::ProgramId } = 72,
    #[ask(Reply::AccountPool(Option<AccountPool>))]
    #[tool_query(description = "The KeyPackages an account offers for its account leaf in program's sealed conversations: the generation and epoch its device group in identity was at when one of its devices last published them, and how many batches it has published; null before any. A device of the account publishes a new batch, which replaces the one offered, when these are not its device group's.", example = examples::account_pool)]
    AccountPool {
        program: String,
        account: AccountNumber,
    } = 73,
    #[ask(Reply::PoolUploads(Vec<(u64, PoolUpload)>))]
    #[tool_query(description = "The uploads of an account's account leaf KeyPackage batches for program from number from, at most limit: each one's number, the generation and epoch of the account's device group in identity whose archive key seals it, and the sealed upload its other devices open their Welcomes by.", example = examples::pool_uploads)]
    PoolUploads {
        program: String,
        account: AccountNumber,
        from: u64,
        limit: u32,
    } = 74,
    #[ask(Reply::LeafKeys(Vec<Option<[u8; 32]>>))]
    #[tool_query(description = "For each of accounts, in their order, the MLS key its account leaf in program's sealed conversations stands on: identity's live account MLS key once the account founded its device group there, else the key kept here before identity owned it while identity counts no departure for the account; null where none stands. What a device seats each account's leaf under when it plans a commit.", example = examples::leaf_keys)]
    LeafKeys {
        program: String,
        accounts: Vec<AccountNumber>,
    } = 75,
    #[ask(Reply::Members(Vec<AccountNumber>))]
    #[tool_query(description = "Of accounts, in the order asked, those that take part in a resource, as its program states it through its members hook; every account asked where the program registered none. The agents a person's top-level @agents calls at a resource are its listening and following agents that this answers.", example = examples::members)]
    Members {
        resource: Resource,
        accounts: Vec<AccountNumber>,
    } = 76,
    #[ask(Reply::Unread(Vec<bool>))]
    #[tool_query(description = "For each place, in the order asked, whether it holds a message from someone else past where the asking reader read it to (each place with its ReadPosition): the newest top-level post of a place the reader follows or is a direct peer of, or the newest message of a discussion the reader takes part in (wrote in, or was mentioned in), tagged or not. False where the reader may not read the place or no account asks.", example = examples::unread)]
    Unread {
        places: Vec<(Address, ReadPosition)>,
    } = 77,
    #[ask(Reply::Nameable(Vec<AccountNumber>))]
    #[tool_query(description = "Of accounts, in the order asked, those a message at a resource may mention, as its program states it through its naming hook; where the program registered none, this network's accounts and no user of another network. What a composer's @ offers of another network's users.", example = examples::nameable)]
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
    #[tool_query(description = "The sealed conversations of program the asking account sits in by an account leaf that stands on another MLS key than the account's current one in identity, each with the key it stands on, a page of limit at a time (next resumes after). No post lands in such a conversation until a commit moves the leaf to the current key; a device of the account that holds the key it stands on commits that. Empty where no account asks.", example = examples::old_seats)]
    OldSeats {
        program: String,
        after: Option<AccountSeat>,
        limit: u32,
    } = 80,
    #[ask(Reply::ThreadLinks(PageResponse<(u64, String)>))]
    #[tool_query(description = "The duck:// links the messages of one thread write, its first message (named by at's last part, message) and its replies, newest message first, each with the seq of the message that writes it: a link two messages write is answered for each. A link in a quote or in the summary of a fold is not the message's own and is left out. A deleted message writes none.", example = examples::thread_links)]
    ThreadLinks { at: Address, page: PageRequest } = 81,
    #[ask(Reply::Reread { root: Option<RowNow>, rows: PageResponse<RowNow> })]
    #[tool_query(description = "A page of messages as Roots, Thread, MessagesAroundAt, RootsBetween, RepliesBetween or RepliesFrom answers it (read), for a reader who still has some of them: held names each by its seq and the first 16 bytes of the SHA-256 of the borsh row it was answered with, and a row that is answered the same now comes as Held(seq), any other whole. With held empty every row is whole.", example = examples::reread)]
    Reread { read: Rows, held: Vec<RowHeld> } = 82,
    #[ask(Reply::SpokenAt(Vec<(Resource, u64)>))]
    #[tool_query(description = "When each conversation was last spoken in: the time its newest message was said, its replies counted, in the order asked, leaving out one with no message yet. What orders a list of rooms by who spoke last.", example = examples::spoken_at)]
    SpokenAt { resources: Vec<Resource> } = 83,
    #[ask(Reply::Roots(PageResponse<MsgRow>))]
    #[tool_query(description = "The messages of a timeline numbered from `from` up to, and not including, `before` (left out: up to its newest), newest first, at most limit of them; next is set while older ones of that range remain. What a reader asks who names messages by number: everything from the oldest message it holds, or the page before that one. Replies are read with Thread.", example = examples::roots_between)]
    RootsBetween {
        at: Address,
        viewer: Vec<Principal>,
        from: u64,
        before: Option<u64>,
        limit: u64,
    } = 84,
    #[ask(Reply::Words(Option<Box<notifications_contract::Words>>))]
    #[tool_query(description = "For the notifications role alone, which hands it on to the one a notice concerns: the words of the notice change names, as this program reported it (a message: its conversation's name, who said it and its first line, and its link); null where it words none.", example = examples::words)]
    Words {
        change: Box<notifications_contract::Reported>,
    } = 85,
    #[ask(Reply::Refused(Vec<Refused>))]
    #[tool_query(description = "What another program refused of what a message asked of it, the message standing all the same: a refusal with no files is the notifications program's, so the people the message concerns were not told; one naming files is the files program's, so those files the message no longer names are still there. Each says why. Empty where nothing was refused, and once the same ask is taken.", example = examples::refused)]
    Refused { message_id: String } = 86,
    #[ask(Reply::Group(Option<Group>))]
    #[tool_query(description = "The MLS group of one generation of a sealed conversation: 0 the first, each RestartGroup starting the next; an ended one as it ended, null for one never started.", example = examples::group_at)]
    GroupAt { resource: Resource, generation: u64 } = 87,
    #[ask(Reply::Commits(Vec<(u64, Vec<u8>)>))]
    #[tool_query(description = "The commits of one generation of a sealed conversation's group from epoch from, at most limit.", example = examples::commits_at)]
    CommitsAt {
        resource: Resource,
        generation: u64,
        from: u64,
        limit: u32,
    } = 88,
    #[ask(Reply::Welcome(Option<Vec<u8>>))]
    #[tool_query(description = "The welcome at epoch of one generation of a sealed conversation's group.", example = examples::welcome_at)]
    WelcomeAt {
        resource: Resource,
        generation: u64,
        epoch: u64,
    } = 89,
    #[ask(Reply::Archived(Vec<ArchiveRow>))]
    #[tool_query(description = "An account's archive rows of one generation of a sealed conversation's group (room) from epoch from, at most limit, to its readers.", example = examples::archived_at)]
    ArchivedAt {
        resource: Resource,
        room: u64,
        account: AccountNumber,
        from: u64,
        limit: u32,
    } = 90,
    #[ask(Reply::Restarts(Vec<Open<Restart>>))]
    #[tool_query(description = "Where a sealed conversation's group was started again, generation from first, at most limit: each generation begun with the seq of the newest message before it. A message past that seq is sealed under that generation or a later one.", example = examples::restarts)]
    Restarts {
        resource: Resource,
        from: u64,
        limit: u32,
    } = 91,
    #[ask(Reply::LinkedAt(Option<(Address, Option<u64>)>))]
    #[tool_query(description = "The conversation place a duck:// link of this network names, and the seq of the message it names where it names one. A link to a resource or a part of one is that place; a link to a message is the discussion it was said in, where an answer to it is said: its thread, as the place's last part (message:<seq of the thread's first message>), or the place alone where the program uses no threads. Null where the link names no place, or a message that was never said. A post in the place is announced at the place's own duck:// path, so whoever waits for an answer to a link listens there.", example = examples::linked_at)]
    LinkedAt { link: String } = 92,
    #[ask(Reply::Drawn(Option<Open<notifications_contract::Drawn>>))]
    #[tool_query(description = "For the notifications role alone, which hands it on to the one a notice concerns: the notice change names, in words as Words gives them and as what it is made of, for a reader that draws it: whose face, the room unless it was said to the recipient alone, the text alone, the first picture's blobs, and the post a typed answer goes out as, whole but for its text; no answer where they may not post there or answered already. Null where the message words none.", example = examples::drawn)]
    Drawn {
        change: Box<notifications_contract::Reported>,
    } = 93,
    #[ask(Reply::Reports(PageResponse<ReportRow>))]
    #[tool_query(description = "What was reported to whoever operates the network, newest first, a page at a time: what each is about with its author and text as it stood, the note, who reported it and when, and who settled it. Refused to anyone who does not operate the network (identity's Operators lists who does): they read them and settle each on the screen duck://<network>/@ducktape-industries/conversations/reports, so a refused reader gives one of them that link.", example = examples::reports)]
    Reports { page: PageRequest } = 94,
    #[ask(Reply::NewReports(u64))]
    #[tool_query(description = "How many reports nobody has settled yet. Refused to anyone who does not operate the network.", example = examples::new_reports)]
    NewReports = 95,
    #[ask(Reply::Speakers(Open<Speakers>))]
    #[tool_query(description = "Who has spoken in one thread, or at a place or a part of it with no thread named, and how recently: opened, the seq of the message it opens with (null while nothing is said there), and speakers, each account with the seq of the newest message it wrote there, newest first, a page at a time. The message a thread opens with is opened alone, never its author's row. A deleted message and an automatic notice still stand as their author's newest. What a reader asks who needs the last word of someone, say of a person among agents, without reading the messages.", example = examples::speakers)]
    Speakers { at: Address, page: PageRequest } = 96,
    #[ask(Reply::Started(Vec<u64>))]
    #[tool_query(description = "The seqs of the posts started at a place's top level, or at one part of it, later than the message numbered after and, where before is given, earlier than that one, newest first, at most limit of them: ask again with before the last of them for older ones. A post that starts there is one a reader meets going down the place: a reply, one shown in the timeline too, an automatic notice (an edit, an activity) and a deleted message are none. Seqs run through a whole resource, so a message of a thread or of a part is compared with the top level's by its number.", example = examples::started)]
    Started {
        at: Address,
        after: u64,
        before: Option<u64>,
        limit: u64,
    } = 97,
    #[ask(Reply::SomeReactors(Vec<SomeReactors>))]
    #[tool_query(description = "Who chose each emoji on each of seqs in a resource, at most `each` of them an emoji, with whether more chose it: what a reader names beside many messages at once. ReactorsOf pages through everyone who chose one.", example = examples::some_reactors)]
    SomeReactors {
        resource: Resource,
        seqs: Vec<u64>,
        each: u64,
    } = 98,
    #[ask(Reply::ReactorsOf(PageRows<Principal>))]
    #[tool_query(description = "Everyone who chose emoji on one message of a resource, a page at a time.", example = examples::reactors_of)]
    ReactorsOf {
        resource: Resource,
        seq: u64,
        emoji: String,
        page: PageRequest,
    } = 99,
    #[ask(Reply::Writers(PageRows<Writer>))]
    #[tool_query(description = "Who wrote at a place, its threads counted, a page at a time: each once, with the number of its first message there. A deleted message counts for nobody.", example = examples::writers)]
    Writers { at: Address, page: PageRequest } = 100,
    #[ask(Reply::Thread { root: Option<MsgRow>, replies: PageResponse<MsgRow> })]
    #[tool_query(description = "A thread's root and its replies numbered from `from` up to, and not including, `before` (left out: up to its newest), newest first, a page at a time. What a reader asks who names replies by number: the newest page, everything from the oldest reply it holds, or the page before that one.", example = examples::replies_between)]
    RepliesBetween {
        resource: Resource,
        root_seq: u64,
        viewer: Vec<Principal>,
        from: u64,
        before: Option<u64>,
        page: PageRequest,
    } = 101,
    #[ask(Reply::KeptDrafts(Vec<Option<KeptDraft>>))]
    #[tool_query(description = "What an account's devices keep of what it has begun to write (KeepDrafts), one answer for each place asked, in order: the number it was kept as and its sealed bytes, null where none is kept. For that account alone.", example = examples::kept_drafts)]
    KeptDrafts {
        account: AccountNumber,
        places: Vec<[u8; 32]>,
    } = 102,
    #[ask(Reply::Linking(PageRows<Open<Linking>>))]
    #[tool_query(description = "What links the messages of a conversation, though no message there writes its link: for each link a program keeps to one of them (a task to the message it was asked for in), the message's seq, its root (the message its thread opened on, itself where it opened one or is in none) and the duck:// link of the thing that links it. at names a conversation you may read, a resource or a part of one, and no thread of it. between names stretches of its timeline, each from a seq on and up to, not including, before (null: to the newest), and answers for the messages there with everything said in their threads. Each program that registered RegisterLinking answers for its own things, in the programs' order, and one that does not answer is left out. A page may hold few or none and still have next.", example = examples::linking)]
    Linking {
        at: Address,
        between: Vec<Between>,
        page: PageRequest,
    } = 103,
    #[ask(Reply::AttachedIn(PageRows<Open<AttachedIn>>))]
    #[tool_query(description = "The files the messages of a resource's conversation attach, its threads and parts counted, newest message first and each message's own in the order it carries them: each with the seq of the message, the file as that message names it, and chunks, the blobs its bytes are in: the same for two files of the same bytes, and what a files Commit puts under a new message's own path to attach one again with nothing sent. A file is listed while the message holds it, whatever files has let go since; one of a sealed folder never is, since its chunks open only by the key its own meta has. A page counts messages, so it may hold more files than asked, or fewer where the reader blocks an author, and still have next.", example = examples::attached_in)]
    AttachedIn {
        resource: Resource,
        page: PageRequest,
    } = 104,
    #[ask(Reply::Voices(Vec<Open<Voice>>))]
    #[tool_query(description = "What the voices these messages of a resource carry say (a voice is a recording its recorder sent as one, not any sound file): for each the seq of its message, its file, sound, the blobs its bytes are in, as transcripts names it, and said, what became of writing it down: its words, which a machine heard and may have wrong, nothing where nobody speaks in it, being written, or why it has none; null where nobody asked yet (WriteDown asks). None at all where the network has no program at transcripts, so writes no voice down. A message that carries a voice reads as its words in text everywhere else, and search finds it by them.", example = examples::voices)]
    Voices { resource: Resource, seqs: Vec<u64> } = 105,
    #[ask(Reply::Thread { root: Option<MsgRow>, replies: PageResponse<MsgRow> })]
    #[tool_query(description = "A thread's root and its replies numbered `from` and on, oldest first, a page at a time; next is set while newer ones remain. What a reader asks who opens a thread on one of its replies, or reads on past the newest reply it holds: the thread is read around that place, however long it is. RepliesBetween answers the replies before one, newest first.", example = examples::replies_from)]
    RepliesFrom {
        resource: Resource,
        root_seq: u64,
        viewer: Vec<Principal>,
        from: u64,
        page: PageRequest,
    } = 106,
    #[ask(Reply::LinkEnds(::store::ends::Endings))]
    #[tool_query(description = "What ends a wait at each of the link paths given, for whoever is about to wait there, a page at a time: a place, or the message a thread hangs under, answers AnAct, since a post is announced and never as settling, so a wait there names the account whose post ends it; Came where it takes no posts now. Null for a path where nothing ends a wait. An omitted limit answers one path.", example = examples::link_ends)]
    LinkEnds(::store::ends::LinkEnds) = 107,
    #[ask(Reply::Across(Option<Open<Across>>))]
    #[tool_query(description = "The other side of a direct conversation with a person of another network: both accounts, the link and that network's chain name, the id the next group started here takes, how the last ask for their KeyPackage stands, and whether that network refused the group this one orders. Null for a conversation held here alone.", example = examples::across)]
    Across { resource: Resource } = 108,
    #[ask(Reply::Group(Option<Group>))]
    #[tool_query(description = "This network's copy of the MLS group the other network orders in a sealed direct conversation, in which its person posts: of one generation, or the current one where none is named. Its leaves are whom that network's commits added; null before its first.", example = examples::group_there)]
    GroupThere {
        resource: Resource,
        generation: Option<u64>,
    } = 109,
    #[ask(Reply::Commits(Vec<(u64, Vec<u8>)>))]
    #[tool_query(description = "The commits of one generation of the group another network orders (GroupThere) from epoch from, at most limit.", example = examples::commits_there)]
    CommitsThere {
        resource: Resource,
        generation: u64,
        from: u64,
        limit: u32,
    } = 110,
    #[ask(Reply::Welcome(Option<Vec<u8>>))]
    #[tool_query(description = "The welcome at epoch of one generation of the group another network orders (GroupThere).", example = examples::welcome_there)]
    WelcomeThere {
        resource: Resource,
        generation: u64,
        epoch: u64,
    } = 111,
    #[ask(Reply::Archived(Vec<ArchiveRow>))]
    #[tool_query(description = "An account's archive rows of one generation of the group another network orders (ArchiveThere) from epoch from, at most limit, to the conversation's readers.", example = examples::archived_there)]
    ArchivedThere {
        resource: Resource,
        room: u64,
        account: AccountNumber,
        from: u64,
        limit: u32,
    } = 112,
    #[ask(Reply::LastResort(Option<Vec<u8>>))]
    #[tool_query(description = "The reusable KeyPackage an account offers for its account leaf in program's sealed conversations, under the key it holds now: what another network is lent for a direct conversation with it. Null where none is offered.", example = examples::last_resort)]
    LastResort {
        program: String,
        account: AccountNumber,
    } = 113,
    #[ask(Reply::WebPages(Vec<Open<LinkedPage>>))]
    #[tool_query(description = "The web pages these messages of a resource link that say something of themselves: for each the seq of its message, the address as the message writes it, and the page's title, with what it is about and its picture where it has them. What a page says is what the app of whoever wrote the message read there (ShowWebPage), and nobody checked it.", example = examples::web_pages)]
    WebPages { resource: Resource, seqs: Vec<u64> } = 114,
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
    SpokenAt(Vec<(Resource, u64)>) = 75,
    Words(Option<Box<notifications_contract::Words>>) = 76,
    Refused(Vec<Refused>) = 77,
    Restarts(Vec<Open<Restart>>) = 78,
    LinkedAt(Option<(Address, Option<u64>)>) = 79,
    Drawn(Option<Open<notifications_contract::Drawn>>) = 80,
    Reports(PageResponse<ReportRow>) = 81,
    NewReports(u64) = 82,
    Speakers(Open<Speakers>) = 83,
    Started(Vec<u64>) = 84,
    SomeReactors(Vec<SomeReactors>) = 85,
    ReactorsOf(PageRows<Principal>) = 86,
    Writers(PageRows<Writer>) = 87,
    KeptDrafts(Vec<Option<KeptDraft>>) = 88,
    Linking(PageRows<Open<Linking>>) = 89,
    AttachedIn(PageRows<Open<AttachedIn>>) = 90,
    Voices(Vec<Open<Voice>>) = 91,
    LinkEnds(::store::ends::Endings) = 92,
    Across(Option<Open<Across>>) = 93,
    LastResort(Option<Vec<u8>>) = 94,
    WebPages(Vec<Open<LinkedPage>>) = 95,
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

    pub fn is_a_notice_alone(&self) -> bool {
        self.notice().is_some() && self.reply_count == 0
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

/// Some of those who chose one emoji on one message, and whether more did.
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
pub struct SomeReactors {
    pub seq: u64,
    pub emoji: String,
    pub by: Vec<Principal>,
    pub more: bool,
}

/// One who wrote at a place, and its first message there.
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
pub struct Writer {
    pub who: Principal,
    pub first: u64,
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
            "RegisterWritten",
            "RestartGroup",
            "ArchiveAt",
            "RegisterLinkPlace",
            "CarryOn",
            "Report",
            "SettleReport",
            "KeepDrafts",
            "RegisterLinking",
            "Transcribed",
            "WriteDown",
            "EditOver",
            "RegisterSealing",
            "AskKeys",
            "TakeNews",
            "NewsRefused",
            "ArchiveThere",
            "AnswerAsks",
            "DropWatches",
            "ShowWebPage",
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
    const RETURNS: &'static [::program::schema::Return] =
        <Op as ::program::tools::Described>::RETURNS;
}
