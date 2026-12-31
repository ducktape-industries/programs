//! The `hierarchy` program's contract: the ops it takes, the questions it answers and the rows
//! it keeps, for whoever speaks to it without its code.
mod examples;
mod state;

pub use ::program::AccountNumber;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use hierarchy_trait::{Fate, Sends};
pub use store::{PageRequest, PageResponse};

pub const PROGRAM: &str = "ducktape-industries/hierarchy";

pub const ROLE: &str = "hierarchy";

pub type FolderId = u64;

/// What a folder or an entry sits under.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Parent {
    /// The top of the hierarchy.
    Top,
    /// A folder, by number.
    Folder(FolderId),
    /// An entry, by its address.
    Entry(String),
}

/// One thing a level holds: a folder by number or an entry by its address.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Child {
    /// A folder, by number.
    Folder(FolderId),
    /// An entry, by its address.
    Entry(String),
}

/// Where among its siblings, folders and entries alike, a folder or an entry goes.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Spot {
    /// Before every sibling.
    First,
    /// After every sibling.
    Last,
    /// Right after this sibling.
    After(Child),
    /// Right before this sibling.
    Before(Child),
}

/// Who last placed or changed a row, and in which block.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Stamp {
    pub by: AccountNumber,
    pub height: u64,
}

/// A folder: its name, its one-line description, what it sits under and its place there.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Folder {
    pub id: FolderId,
    pub name: String,
    pub description: String,
    pub parent: Option<FolderId>,
    pub position: Vec<u8>,
    pub changed: Stamp,
}

/// A resource filed in the hierarchy: its address, what it sits under and its place there.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Entry {
    pub address: String,
    pub parent: Parent,
    pub position: Vec<u8>,
    pub changed: Stamp,
}

/// One row of a level: a folder or an entry.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Placed {
    /// A folder.
    Folder(Folder),
    /// An entry.
    Entry(Entry),
}

/// One row that sits in a level, and whether it is over, so that no list shows it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Sits {
    pub placed: Placed,
    pub is_over: bool,
}

/// One thing in a folder, or the folder itself, and what an account sends of it to delete that folder.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Leaving {
    pub child: Child,
    pub fate: Fate,
    /// Sent of it, in this order, to delete the folder with everything in it. None where it keeps the
    /// folder from being deleted that way.
    pub with_all: Option<Vec<Sends>>,
    /// Sent of it to delete the folder alone and keep every thing. None likewise.
    pub alone: Option<Vec<Sends>>,
}

/// One resource to file: its address, what it goes under and where among its siblings.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Filing {
    pub address: String,
    pub parent: Parent,
    pub spot: Spot,
}

/// What a [`Op::FileKept`] left for everyone to read, by address.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Shown {
    pub read_by_everyone: Vec<String>,
}

/// One level an address sits within, read from the top down: a folder with its name, or an entry
/// by its address.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Step {
    /// A folder, by number, with its name.
    Folder { folder: FolderId, name: String },
    /// An entry, by its address.
    Entry(String),
}

/// A resource its own program registers: its address, the accounts it is for alone (none: everyone's), and what it goes under last where the shared hierarchy holds it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Registration {
    pub address: String,
    pub members: Vec<AccountNumber>,
    pub under: Option<Parent>,
}

/// The variant tags of one of a program's own queries: the tag it is asked by and the tag it answers with.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Tags {
    pub query: u8,
    pub reply: u8,
}

/// What a program names, as itself, so its resources go into kept folders: its query asked whether one account alone holds one, and its op sent when one goes in or comes out.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Hooks {
    pub alone: Tags,
    pub kept: u8,
}

pub use op::Op;

#[allow(deprecated)]
mod op {
    use super::*;

    #[derive(
        Clone,
        Debug,
        PartialEq,
        Eq,
        BorshSerialize,
        BorshDeserialize,
        BorshSchema,
        ::program::Described,
    )]
    #[tool_about(
        "Where people find things: the folder tree the app shows as Workspace, one for the whole network, with its rooms, pages, tasks and files in it. For an import or a move from Slack, Notion, Google or another tool, read `## Move a team in` before even asking for files. File each room or page you make for others as you make it, or it stands loose at the top among all that nobody placed, and look here for where related work lives. Read {\"level\": {\"parent\": \"top\"}} for folders and what belongs in each. Use file_by_path with folder names only. Under a page or room use file with \"parent\": {\"entry\": \"<address>\"} instead. An address is the link without duck:// and the network. Check where it went with trails. What is over (a room archived, a task done) is listed nowhere, and neither is anything filed under it, until it goes on again and is back in its place with all of it: so file what still goes on somewhere else. Filing decides where a thing is found and never who reads it, except in a Personal Workspace, a folder its maker alone sees, which a person makes themselves. What a thing is called and says is its own program's. Guide: ## File what you make, ## Lay out a new network's Workspace, ## Tidy up."
    )]
    #[borsh(use_discriminant = true)]
    #[repr(u8)]
    pub enum Op {
        #[tool_op(ends = at_once, description = "Make a folder at the top (parent null) or in a folder, at spot among what sits there: first, last, or after or before a folder or an entry, refused as stale where that one no longer sits there. Give it a description of one line that says what belongs in it, since that is what the next one who files something goes by. The name cannot be blank, a duck:// link or a path like chat/general naming a program that runs here. In a Personal Workspace its owner alone makes one. Returns its number. Any account of this network; one of a linked network is refused.", returns = u64, example = crate::examples::create_folder)]
        CreateFolder {
            name: String,
            description: String,
            parent: Option<FolderId>,
            spot: Spot,
        },
        #[tool_op(ends = at_once, description = "Rename a folder by number. The new name cannot be blank, a duck:// link or a path like chat/general naming a program that runs here. Repeating a valid name writes nothing. Within a kept folder, its owner alone renames it. Any account of this network; one of a linked network is refused.", example = crate::examples::rename_folder)]
        RenameFolder { folder: FolderId, name: String },
        #[tool_op(ends = at_once, description = "Set a folder's description, the one line that says what belongs in it; the same text writes nothing. Folders that FileByPath made have none yet. In a Personal Workspace its owner alone sets it. Any account of this network; one of a linked network is refused.", example = crate::examples::describe_folder)]
        DescribeFolder {
            folder: FolderId,
            description: String,
        },
        #[tool_op(ends = at_once, description = "Move a folder under the top (parent null) or another folder, at spot among what sits there, folders and entries alike; one that sits there already goes to that spot, which is how what a folder holds is put in another order; next to a sibling that has moved away or is gone it is refused as stale, and a folder is never moved into itself or a folder it holds. A kept folder stays at the top, no folder goes into or out of one, and within one its owner alone moves. Any account of this network; one of a linked network is refused.", example = crate::examples::move_folder)]
        MoveFolder {
            folder: FolderId,
            parent: Option<FolderId>,
            spot: Spot,
        },
        #[tool_op(ends = at_once, description = "Delete a folder that holds no folder; one that does is refused, and one already deleted writes nothing. The entries it held are taken out, so they are Ungrouped, and filing one again places it anew. Within a kept folder, its owner alone deletes, and only a folder holding nothing, not even what is over (whole_level lists it), so nothing in it is shown to others. Any account of this network; one of a linked network is refused.", example = crate::examples::delete_folder)]
        DeleteFolder { folder: FolderId },
        #[tool_op(ends = at_once, description = "File resources, in order: each address goes under its parent (the top, a folder, or an entry) at its spot among what sits there, folders and entries alike; one already filed moves. To file under a page or room, give just its address as the parent, e.g. \"parent\": {\"entry\": \"@ducktape-industries/pages/7\"}. Write addresses without duck:// and the network. An entry named by a part of it, a message in a room or a block of a page, is taken as the room or the page. Under an entry that is over (a room archived, a task done), or anywhere below one, it is listed nowhere until that one goes on again. A spot next to a sibling that has moved away or is gone refuses the whole as stale. An address not in its one spelling, a folder that does not exist, an entry put under itself or an entry it holds, a resource registered for its members alone, an address of the workspace's own (a folder is named by its number, never by an address), or, of a program that registers every resource, an address or entry parent no registration covers refuses the whole. Into, within or out of a kept folder its owner alone files; an entry going in or out holds no entries (not even one that is over, which whole_level lists), one going in is what that owner made, holds itself and nobody else has changed, as its program says (its keep hooks), so nothing an agent made for them, and its program is told. Any account of this network; one of a linked network is refused.", example = crate::examples::file)]
        File { filings: Vec<Filing> },
        #[tool_op(ends = at_once, description = "Take resources out of the hierarchy: each is Ungrouped again, and the entries filed under it stay under it. One not filed writes nothing. Out of a kept folder its owner alone takes one, holding no entries, and its program is told. Any account of this network; one of a linked network is refused.", example = crate::examples::unfile)]
        Unfile { addresses: Vec<String> },
        #[tool_op(ends = at_once, description = "File a resource last in the folder a path of folder names leads to from the top, read as they are written, and make each that is not there, with no description: a name spelled otherwise makes a second folder, so copy it from Level. Give only folder names, never duck:// links or paths naming programs that run here. Under a page or room use file with \"parent\": {\"entry\": \"<address>\"} instead. With no names it goes last at the top, and one filed already moves. Where two folders share a name, the one made first is taken; another account's Personal Workspaces are passed over. Any account of this network; one of a linked network is refused.", example = crate::examples::file_by_path)]
        FileByPath {
            address: String,
            folders: Vec<String>,
        },
        #[tool_op(ends = at_once, description = "Sent by the program that keeps a resource, never by an account. Register resources of the sending program's own as it makes them: each address names that program, and members are the accounts a resource is for alone (none: it is everyone's). One for everyone and filed nowhere is Ungrouped; one for its members alone is never placed in the shared hierarchy, is taken out if it was, and is listed by personal for each member. Registering again replaces the members, and asks the program again whether the resource is over, by its answers to link_standings (over) and link_things (it leaves lists, and is named): send it as one is over and as it goes on again, since what is over keeps its place and is listed nowhere until then, nor is anything filed under it. under, when given, files a resource for everyone that is filed nowhere last under that parent where File would take it, and under the room or the page where it names a message or a block; where File would refuse (a deleted folder, a parent for its members alone, of a program that registers every resource a parent no registration covers, an account of a linked network), it stays Ungrouped and the registration still stands. Under a parent nobody filed, whose program registers nothing, it would be met nowhere, so it goes last at the top. An under entry not in its one spelling refuses the whole. Only the program each address names.", example = crate::examples::register)]
        Register { resources: Vec<Registration> } = 9,
        #[tool_op(ends = at_once, description = "Sent by the program that keeps a resource, never by an account. End resources of the sending program's own as it removes them: each address and every address under it (its path followed by /) is no longer registered, each filed one among them is taken out, and the entries filed right under them are Ungrouped, keeping what sits under those; one within a kept folder stays kept for its owner alone though it is gone, and what it held takes its place there, so ending shows nothing to others. Only the program each address names.", example = crate::examples::end)]
        End { addresses: Vec<String> },
        #[tool_op(ends = at_once, description = "Sent by a program for itself. Say the sending program registers every resource of its own, the ones made before included: from then on an address of it, or an entry parent of it, is filed only while a registration for everyone covers it (its own, or one of an address above it), and sweep ends its entries no registration covers. Only a program, for itself.", example = crate::examples::registers_all)]
        RegistersAll,
        #[tool_op(ends = at_once, description = "Clean up a program that registers every resource of its own: a walk over its filed entries in address order, page.limit a call (the store's page when null), ending each that no registration covers (removed before its program ended what it removes) and taking out each left in a deleted folder. Answers the cursor to pass as page.after for the next call, null once every entry is walked. Any account: it writes only what the program's registrations already say. A program that has not said it registers every resource is refused.", returns = Option<Vec<u8>>, example = crate::examples::sweep)]
        Sweep { program: String, page: PageRequest },
        #[tool_op(ends = at_once, description = "Sent by the program that keeps a resource, never by an account. Carry resources of the sending program's own as it moves them: for each (from, to), whatever is at to and under its path is ended first, as end ends it; then from and every address under its path (from followed by /) take the new path, keeping where each is filed, its place, what is filed under it and its registration. Both addresses name the sending program, and only it sends this.", example = crate::examples::moved)]
        Moved { moves: Vec<(String, String)> },
        #[tool_op(ends = at_once, description = "Make a Personal Workspace, a folder kept for its maker, at the top at spot among what sits there: only the account that makes it reads and changes it and everything within it, and every other account's reads of the workspace leave it out. It hides, and is not secret: every node holds the chain, with what is in this folder. It is its maker's: one an agent makes for a person is the agent's, and that person cannot open it, so a person's own is an op to ask that person to sign. The name cannot be blank, a duck:// link or a path like chat/general naming a program that runs here. Returns its number. Any account of this network; one of a linked network is refused.", returns = u64, example = crate::examples::create_kept)]
        CreateKept {
            name: String,
            description: String,
            spot: Spot,
        },
        #[tool_op(ends = at_once, description = "Sent by a program for itself. From a program, as itself: name the query the workspace asks before one of its resources goes into a kept folder, [alone.query] ++ borsh((rest of its address, account)) answered [alone.reply] ++ borsh(bool), whether that account alone holds it; and the op it is sent when one goes in or comes out, [kept] ++ borsh(rest of its address). A program that names none keeps its resources out of kept folders.", example = crate::examples::keep)]
        Keep { hooks: Hooks },
        #[tool_op(ends = at_once, description = "Sent by the program that keeps a resource, never by an account. Register a resource of the sending program's own as the account by makes it under a parent, or at the top where they named no place for it, and file it there last, in the one act: for everyone, or, within by's own kept folder, for by alone from its first moment, as its program's keep hooks say. The program names who made it; where File would refuse by that filing, the whole is refused, and the making with it, so what is made under a kept parent is never read by anyone else. Send register for one made before, or told of again, which this would move. An account of a linked network changes nothing here: what it makes under a parent everyone reads is registered and left Ungrouped. Only the program address names.", example = crate::examples::register_made)]
        RegisterMade {
            address: String,
            by: AccountNumber,
            parent: Parent,
        },
        #[tool_op(
        ends = at_once,
        description = "The next page of what the workspace's rows from earlier builds need. An upgrade starts it and hierarchy books each next page itself, so nobody has to send it; sent while a page is booked, it moves one more. Writes nothing once every move is done. Any account."
    )]
        CarryOn,
        #[tool_op(ends = at_once, description = "Move what is private already without showing it to others. It makes nothing private: a resource everyone reads is still read by everyone after it, unless what it goes under is, or is within, the sender's own kept folder (a Personal Workspace). It files as file does, but never out of a kept folder: where one sits within the sender's and what it goes under does not, or no longer does because another device of the account moved it, the whole is refused as stale and nothing is shown to others. For moving something private that is meant to stay so; file shows it to everyone. Returns the addresses everyone still reads, none where all of it is the sender's alone. Any account of this network; one of a linked network is refused.", returns = Shown, example = crate::examples::file_kept)]
        FileKept { filings: Vec<Filing> },
        #[tool_op(ends = at_once, description = "Take resources out of what each is filed under, as unfile does, but never out of a kept folder (a Personal Workspace): one within the sender's goes last to the top of that folder, with what is filed under it, and nothing is shown to others. One already at its top, or not filed, writes nothing. Any account of this network; one of a linked network is refused.", example = crate::examples::unfile_kept)]
        UnfileKept { addresses: Vec<String> },
        #[tool_op(ends = at_once, description = "Sent by the program that keeps a resource, never by an account. Undo the end of a resource of the sending program's own, as it brings the resource back: the address is registered for everyone again, or stays the account's alone whose kept folder (Personal Workspace) it ended in, and it goes back where it sat, in its place there, with every address under its path that was filed and ended with it; one that ended by itself before stays ended. The entries end took from under it go back under it in their order, but for one somebody filed since, which stays there. Where what it sat under is gone, or is read by others than it was, it is Ungrouped, or for one kept goes last into that account's own Personal Workspace, made anew where the account has none, so nobody else ever reads it. What it sat under coming back later takes it back too, until somebody files it. One that is registered already stays as it is. For a resource registered for its members alone, which sits nowhere, send register instead. Only the program address names.", example = crate::examples::bring_back)]
        BringBack { address: String },
    }
}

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
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    #[ask(Reply::Level(PageResponse<Placed>))]
    #[tool_query(description = "A page of what sits at the top, in a folder ({\"folder\": 3}) or under an entry, in order: each folder with its number, name and the line that says what belongs in it, each entry with its address. What is over (a room archived, a task done, as its program says) is left out, and what is filed under it, over or not, is read only by asking of that one; whole_level lists what is over too. Read it before you file anything. A folder that does not exist is refused, and so is a level within another account's kept folder; at the top, another account's kept folders are left out.", example = crate::examples::level)]
    Level { parent: Parent, page: PageRequest },
    #[ask(Reply::Where(Vec<(String, Option<Parent>)>))]
    #[tool_query(description = "Where each address asked is filed, in the order asked: what it sits under, or null for one that is Ungrouped (never filed, unfiled, or in a folder since deleted), and for one within another account's kept folder.", example = crate::examples::where_filed)]
    Where { addresses: Vec<String> },
    #[ask(Reply::Folder(Option<Folder>))]
    #[tool_query(description = "One folder by number; null for none, and for one within another account's kept folder.", example = crate::examples::folder)]
    Folder { folder: FolderId },
    #[ask(Reply::Holds(Vec<(String, bool)>))]
    #[tool_query(description = "Whether level lists anything right under each address asked, in the order asked: under a page with sub-pages it does, under a resource nothing is filed under, or only what is over, it does not. One within another account's kept folder answers false.", example = crate::examples::holds)]
    Holds { addresses: Vec<String> },
    #[ask(Reply::Trails(Vec<(String, Option<Vec<Step>>)>))]
    #[tool_query(description = "Where each address asked sits, in the order asked: every folder (with its name) and entry it is within, from the top down, the one it sits right under last; empty for one filed at the top, null for one that is Ungrouped. An entry filed under an Ungrouped entry answers from that entry down. Null for one within another account's kept folder.", example = crate::examples::trails)]
    Trails { addresses: Vec<String> } = 5,
    #[ask(Reply::Ungrouped(PageResponse<String>))]
    #[tool_query(description = "A page of a program's resources that it registered for everyone and that are filed nowhere, by address in order. One that is over is left out.", example = crate::examples::ungrouped)]
    Ungrouped { program: String, page: PageRequest },
    #[ask(Reply::Personal(PageResponse<String>))]
    #[tool_query(description = "A page of the resources registered for an account among their few members alone (a direct room), newest registered first, by address.", example = crate::examples::personal)]
    Personal {
        account: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::Kept(Vec<(Child, Option<AccountNumber>)>))]
    #[tool_query(description = "For each folder or entry asked, in the order asked, the account whose kept folder (Personal Workspace) it sits within, or sat within as its program ended it, or null: what that account alone reads and changes. Answered for anyone.", example = crate::examples::kept)]
    Kept { children: Vec<Child> },
    #[ask(Reply::IsUngrouped(Vec<(String, bool)>))]
    #[tool_query(description = "Whether each address asked is Ungrouped, in the order asked: its program registered it for everyone and it is filed nowhere, so `file` puts it somewhere. False for one filed anywhere, one that is over, one registered for a few members alone (a direct room) and one no program registered, which `where` answers null for alike.", example = crate::examples::is_ungrouped)]
    IsUngrouped { addresses: Vec<String> },
    #[ask(Reply::LinksFound(::store::found::Found))]
    #[tool_query(description = "What sits in a folder that text finds by the folder's name, for whoever looks for something without saying which program keeps it: each resource level lists in a folder whose name has a word that starts so, in its order there, as its link and, for its name, the folder's and what its own program calls it: engineering / all. What a folder within it holds is found by that folder's own name. A Personal Workspace and what is within it are left out, and so is what its program gives no name. A page may hold fewer than its limit, or none, and still have next.", example = crate::examples::links_found)]
    LinksFound(::store::found::LinksFound),
    #[ask(Reply::WholeLevel(PageResponse<Sits>))]
    #[tool_query(description = "A page of every row that sits right under the top, a folder or an entry, in its one order, each with whether it is over: what level leaves out, for whoever tidies a level or looks for what was finished there. What sits under one that is over is read by asking this of that one. A folder that does not exist is refused, and so is a level within another account's kept folder; at the top, another account's kept folders are left out.", example = crate::examples::whole_level)]
    WholeLevel { parent: Parent, page: PageRequest },
    #[ask(Reply::Emptying(PageResponse<Leaving>))]
    #[tool_query(description = "How an account deletes a folder, with what is in it or without: a page of everything in the folder, in the folders within it and under each entry, whatever stands under another before that one, and the folder itself last. Each names the ops for that account to send itself. with_all is what it sends to delete the folder with everything in it: the op by which the thing's own program takes it away, where that account made or owns it (a page is deleted, a task cancelled, a room archived), and one that takes out of the folder what still stands there after. fate says what becomes of the thing then: gone, ended, over_already, or stays, which is another's. alone is what it sends to delete the folder and the folders in it but keep every thing: what is taken out is Ungrouped, or, from a folder within a Personal Workspace, at the top of that one. Read every page first and say what goes and what stays to whoever decides it; then send either with_all of each or alone of each, in this order and those of a page in one request. Null keeps the folder from being deleted that way, so send nothing and say what has to be moved first: a Personal Workspace holds something that would still stand, and outside it everyone would read it. Refused within another account's.", example = crate::examples::emptying)]
    Emptying {
        folder: FolderId,
        by: AccountNumber,
        page: PageRequest,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Level(PageResponse<Placed>),
    Where(Vec<(String, Option<Parent>)>),
    Folder(Option<Folder>),
    Holds(Vec<(String, bool)>),
    Trails(Vec<(String, Option<Vec<Step>>)>) = 5,
    Ungrouped(PageResponse<String>),
    Personal(PageResponse<String>),
    Kept(Vec<(Child, Option<AccountNumber>)>),
    IsUngrouped(Vec<(String, bool)>),
    LinksFound(::store::found::Found),
    WholeLevel(PageResponse<Sits>),
    Emptying(PageResponse<Leaving>),
}

#[test]
fn op_variants_only_append() {
    assert_eq!(
        describe::variants::<Op>(),
        [
            "CreateFolder",
            "RenameFolder",
            "DescribeFolder",
            "MoveFolder",
            "DeleteFolder",
            "File",
            "Unfile",
            "FileByPath",
            "-",
            "Register",
            "End",
            "RegistersAll",
            "Sweep",
            "Moved",
            "CreateKept",
            "Keep",
            "RegisterMade",
            "CarryOn",
            "FileKept",
            "UnfileKept",
            "BringBack"
        ]
    );
}

#[test]
fn query_and_reply_variants_only_append() {
    assert_eq!(
        describe::variants::<Query>(),
        [
            "Level",
            "Where",
            "Folder",
            "Holds",
            "-",
            "Trails",
            "Ungrouped",
            "Personal",
            "Kept",
            "IsUngrouped",
            "LinksFound",
            "WholeLevel",
            "Emptying"
        ]
    );
    assert_eq!(
        describe::variants::<Reply>(),
        [
            "Level",
            "Where",
            "Folder",
            "Holds",
            "-",
            "Trails",
            "Ungrouped",
            "Personal",
            "Kept",
            "IsUngrouped",
            "LinksFound",
            "WholeLevel",
            "Emptying"
        ]
    );
    assert_eq!(describe::variants::<Step>(), ["Folder", "Entry"]);
    assert_eq!(describe::variants::<Parent>(), ["Top", "Folder", "Entry"]);
    assert_eq!(describe::variants::<Child>(), ["Folder", "Entry"]);
    assert_eq!(
        describe::variants::<Spot>(),
        ["First", "Last", "After", "Before"]
    );
    assert_eq!(describe::variants::<Placed>(), ["Folder", "Entry"]);
    assert_eq!(
        describe::variants::<Fate>(),
        ["Gone", "Ended", "OverAlready", "Stays", "Recoverable"]
    );
}

pub struct Contract;

impl ::program::Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ROLE: Option<&'static str> = Some(ROLE);
    const RETURNS: &'static [::program::schema::Return] =
        <Op as ::program::tools::Described>::RETURNS;
}
