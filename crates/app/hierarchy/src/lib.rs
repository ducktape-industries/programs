//! The `ducktape-industries/hierarchy` program, shown to people as Workspace: the one hierarchy every
//! account of the network shares, of folders and of entries (resources by address), each under the
//! top, a folder or another entry, in its place among its siblings (README.md).
mod address;
mod examples;
mod keep;
pub mod keeping;
mod now;
mod order;
mod program;
mod registered;
mod rules;
mod state;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_kept;
#[cfg(test)]
mod tests_registered;

pub use ::program::AccountNumber;
pub use order::between;
pub use program::Hierarchy;
pub use store::{PageRequest, PageResponse};

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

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

/// One resource to file: its address, what it goes under and where among its siblings.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Filing {
    pub address: String,
    pub parent: Parent,
    pub spot: Spot,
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

/// An entry's arrival: the number its first filing took, and its address.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Arrival {
    pub number: u64,
    pub address: String,
}

/// The arrivals after a number, oldest first, and the last number any entry has taken.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Arrivals {
    pub arrived: Vec<Arrival>,
    pub last: u64,
}

/// A resource its own program registers: its address, the accounts it is for alone (none: everyone's), and what it goes under last where the shared hierarchy holds it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Registration {
    pub address: String,
    pub members: Vec<AccountNumber>,
    pub under: Option<Parent>,
}

/// What the workspace keeps of a registration: the accounts it is for alone, and the number its registering took.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Registered {
    pub members: Vec<AccountNumber>,
    pub number: u64,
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

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "The folder tree people browse to find the network's rooms, pages and other resources. Use it whenever you make something others should find again, and to find where related work lives. Workspace: the one hierarchy every account of this network shares. Folders (a name, a one-line description) hold folders and entries; an entry is a resource by its duck:// path on this network without the network (chat/<room>, @ducktape-industries/pages/<id>), and any entry may hold entries under it, as a sub-page sits under its page. Each sits in its place among its siblings, folders and entries in one order. A resource no entry names is Ungrouped. A kept folder (a Personal Workspace) and what sits within it are read and changed by its owner alone. File a new resource where it belongs with file or file_by_path: read the folders' names and descriptions with level first, and make a folder only when none fits."
)]
pub enum Op {
    #[tool_op(description = "Make a folder under the top (parent null) or a folder, at spot among what sits there, folders and entries alike. A blank name is refused. Within a kept folder, its owner alone makes one. Returns its number. Any account of this network; one of a linked network is refused.", returns = u64, example = crate::examples::create_folder)]
    CreateFolder {
        name: String,
        description: String,
        parent: Option<FolderId>,
        spot: Spot,
    },
    #[tool_op(description = "Rename a folder; a blank name is refused, the same name writes nothing. Within a kept folder, its owner alone renames it. Any account of this network; one of a linked network is refused.", example = crate::examples::rename_folder)]
    RenameFolder { folder: FolderId, name: String },
    #[tool_op(description = "Set a folder's one-line description, what belongs in it; the same text writes nothing. Within a kept folder, its owner alone sets it. Any account of this network; one of a linked network is refused.", example = crate::examples::describe_folder)]
    DescribeFolder {
        folder: FolderId,
        description: String,
    },
    #[tool_op(description = "Move a folder under the top (parent null) or another folder, at spot among what sits there, folders and entries alike; a folder is never moved into itself or a folder it holds. A kept folder stays at the top, no folder goes into or out of one, and within one its owner alone moves. Any account of this network; one of a linked network is refused.", example = crate::examples::move_folder)]
    MoveFolder {
        folder: FolderId,
        parent: Option<FolderId>,
        spot: Spot,
    },
    #[tool_op(description = "Delete a folder that holds no folder; one that does is refused. The entries it held are taken out, so they are Ungrouped, and filing one again places it anew. Within a kept folder, its owner alone deletes, and only a folder holding nothing, so nothing in it is shown to others. Any account of this network; one of a linked network is refused.", example = crate::examples::delete_folder)]
    DeleteFolder { folder: FolderId },
    #[tool_op(description = "File resources, in order: each address goes under its parent (the top, a folder, or an entry) at its spot among what sits there, folders and entries alike; one already filed moves. An address not in its one spelling, a folder that does not exist, an entry put under itself or an entry it holds, a resource registered for its members alone, or, of a program that registers every resource, an address or entry parent no registration covers refuses the whole. Into, within or out of a kept folder its owner alone files; an entry going in or out holds no entries, one going in is its owner's alone as its program's keep hooks say, and its program is told. Any account of this network; one of a linked network is refused.", example = crate::examples::file)]
    File { filings: Vec<Filing> },
    #[tool_op(description = "Take resources out of the hierarchy: each is Ungrouped again, and the entries filed under it stay under it. One not filed writes nothing. Out of a kept folder its owner alone takes one, holding no entries, and its program is told. Any account of this network; one of a linked network is refused.", example = crate::examples::unfile)]
    Unfile { addresses: Vec<String> },
    #[tool_op(description = "File a resource last in the folder a path of folder names leads to from the top, making each folder the path names that does not exist yet, last among its siblings; with no names it goes last at the top. Where two folders share a name, the one made first is taken. Another account's kept folders are passed over. Any account of this network; one of a linked network is refused.", example = crate::examples::file_by_path)]
    FileByPath {
        address: String,
        folders: Vec<String>,
    },
    #[tool_op(description = "Retired, and refused: it once moved each level's rows, kept with the folders apart from the entries, into the one order of folders and entries; its place is kept so its number is never reused.", example = crate::examples::migrate_order)]
    MigrateOrder,
    #[tool_op(description = "Register resources of the sending program's own as it makes them: each address names that program, and members are the accounts a resource is for alone (none: it is everyone's). One for everyone and filed nowhere is Ungrouped; one for its members alone is never placed in the shared hierarchy, is taken out if it was, and is listed by personal for each member. Registering again replaces the members. under, when given, files a resource for everyone that is filed nowhere last under that parent where File would take it; where File would refuse (a deleted folder, a parent for its members alone, of a program that registers every resource a parent no registration covers, an account of a linked network), it stays Ungrouped and the registration still stands. An under entry not in its one spelling refuses the whole. Only the program each address names.", example = crate::examples::register)]
    Register { resources: Vec<Registration> },
    #[tool_op(description = "End resources of the sending program's own as it removes them: each address and every address under it (its path followed by /) is no longer registered, each filed one among them is taken out, and the entries filed right under them are Ungrouped, keeping what sits under those. Only the program each address names.", example = crate::examples::end)]
    End { addresses: Vec<String> },
    #[tool_op(description = "Say the sending program registers every resource of its own, the ones made before included: from then on an address of it, or an entry parent of it, is filed only while a registration for everyone covers it (its own, or one of an address above it), and sweep ends its entries no registration covers. Only a program, for itself.", example = crate::examples::registers_all)]
    RegistersAll,
    #[tool_op(description = "Clean up a program that registers every resource of its own: a walk over its filed entries in address order, page.limit a call (the store's page when null), ending each that no registration covers (removed before its program ended what it removes) and taking out each left in a deleted folder. Answers the cursor to pass as page.after for the next call, null once every entry is walked. Anyone: it writes only what the program's registrations already say. A program that has not said it registers every resource is refused.", returns = Option<Vec<u8>>, example = crate::examples::sweep)]
    Sweep { program: String, page: PageRequest },
    #[tool_op(description = "Carry resources of the sending program's own as it moves them: for each (from, to), whatever is at to and under its path is ended first, as end ends it; then from and every address under its path (from followed by /) take the new path, keeping where each is filed, its place, what is filed under it and its registration. Both addresses name the sending program, and only it sends this.", example = crate::examples::moved)]
    Moved { moves: Vec<(String, String)> },
    #[tool_op(description = "Make a kept folder, shown to people as a Personal Workspace, at the top at spot among what sits there: only the account that makes it reads and changes it and everything within it, and every other account's reads of the workspace leave it out. A blank name is refused. Returns its number. Any account of this network; one of a linked network is refused.", returns = u64, example = crate::examples::create_kept)]
    CreateKept {
        name: String,
        description: String,
        spot: Spot,
    },
    #[tool_op(description = "From a program, as itself: name the query the workspace asks before one of its resources goes into a kept folder, [alone.query] ++ borsh((rest of its address, account)) answered [alone.reply] ++ borsh(bool), whether that account alone holds it; and the op it is sent when one goes in or comes out, [kept] ++ borsh(rest of its address). A program that names none keeps its resources out of kept folders.", example = crate::examples::keep)]
    Keep { hooks: Hooks },
    #[tool_op(description = "Register a resource of the sending program's own as the account by makes it under a parent, and file it there last, in the one act: for everyone, or, within by's own kept folder, for by alone from its first moment, as its program's keep hooks say. The program names who made it; where File would refuse by that filing, the whole is refused, and the making with it, so what is made under a kept parent is never read by anyone else. An account of a linked network changes nothing here: what it makes under a parent everyone reads is registered and left Ungrouped. Only the program address names.", example = crate::examples::register_made)]
    RegisterMade {
        address: String,
        by: AccountNumber,
        parent: Parent,
    },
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
#[ask(Hierarchy)]
pub enum Query {
    #[ask(Reply::Level(PageResponse<Placed>))]
    #[reads(state::ORDER, state::FOLDERS, state::ENTRIES)]
    #[tool_query(description = "A page of what sits under the top, a folder or an entry, in its one order of folders and entries. A folder that does not exist is refused, and so is a level within another account's kept folder; at the top, another account's kept folders are left out.", example = crate::examples::level)]
    Level { parent: Parent, page: PageRequest },
    #[ask(Reply::Where(Vec<(String, Option<Parent>)>))]
    #[reads(state::ENTRIES, state::FOLDERS)]
    #[tool_query(description = "Where each address asked is filed, in the order asked: what it sits under, or null for one that is Ungrouped (never filed, unfiled, or in a folder since deleted), and for one within another account's kept folder.", example = crate::examples::where_filed)]
    Where { addresses: Vec<String> },
    #[ask(Reply::Folder(Option<Folder>))]
    #[reads(state::FOLDERS)]
    #[tool_query(description = "One folder by number; null for none, and for one within another account's kept folder.", example = crate::examples::folder)]
    Folder { folder: FolderId },
    #[ask(Reply::Holds(Vec<(String, bool)>))]
    #[reads(state::ORDER)]
    #[tool_query(description = "Whether each address asked holds entries under it, in the order asked: a page with sub-pages does, a resource nothing is filed under does not. One within another account's kept folder answers false.", example = crate::examples::holds)]
    Holds { addresses: Vec<String> },
    #[ask(Reply::Arrivals(Arrivals))]
    #[reads(state::ARRIVED, state::LAST_ARRIVAL)]
    #[tool_query(description = "The entries filed since arrival number after, oldest first, at most limit of them (the store's page if omitted), and last, the number the newest arrival took. An entry's first filing takes the next number; moving keeps it; unfiling drops it, and filing again takes a new one. limit 0 answers last alone. Entries within another account's kept folder are left out.", example = crate::examples::arrivals)]
    Arrivals { after: u64, limit: Option<u64> },
    #[ask(Reply::Trails(Vec<(String, Option<Vec<Step>>)>))]
    #[reads(state::ENTRIES, state::FOLDERS)]
    #[tool_query(description = "Where each address asked sits, in the order asked: every folder (with its name) and entry it is within, from the top down, the one it sits right under last; empty for one filed at the top, null for one that is Ungrouped. An entry filed under an Ungrouped entry answers from that entry down. Null for one within another account's kept folder.", example = crate::examples::trails)]
    Trails { addresses: Vec<String> },
    #[ask(Reply::Ungrouped(PageResponse<String>))]
    #[reads(state::UNGROUPED)]
    #[tool_query(description = "A page of a program's resources that it registered for everyone and that are filed nowhere, by address in order.", example = crate::examples::ungrouped)]
    Ungrouped { program: String, page: PageRequest },
    #[ask(Reply::Personal(PageResponse<String>))]
    #[reads(state::PERSONAL)]
    #[tool_query(description = "A page of the resources registered for an account among their few members alone (a direct room), newest registered first, by address.", example = crate::examples::personal)]
    Personal {
        account: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::Kept(Vec<(Child, Option<AccountNumber>)>))]
    #[reads(state::KEPT_FOLDERS, state::FOLDERS, state::ENTRIES)]
    #[tool_query(description = "For each folder or entry asked, in the order asked, the account whose kept folder (Personal Workspace) it sits within, or null: what that account alone reads and changes. Answered for anyone.", example = crate::examples::kept)]
    Kept { children: Vec<Child> },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Level(PageResponse<Placed>),
    Where(Vec<(String, Option<Parent>)>),
    Folder(Option<Folder>),
    Holds(Vec<(String, bool)>),
    Arrivals(Arrivals),
    Trails(Vec<(String, Option<Vec<Step>>)>),
    Ungrouped(PageResponse<String>),
    Personal(PageResponse<String>),
    Kept(Vec<(Child, Option<AccountNumber>)>),
}

pub fn tell_the_workspace(ctx: &::program::ExecCtx, op: &Op) {
    let Ok(workspace) = ctx.env().role(ROLE).cloned() else {
        return;
    };
    ctx.emit(workspace, op, ::program::Reply::None);
}

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let (title, fields) = match op {
        Op::CreateFolder { name, .. } => (
            "Make a workspace folder".to_owned(),
            vec![field("name", Value::text(name.clone()))],
        ),
        Op::RenameFolder { folder, name } => (
            format!("Rename workspace folder {folder}"),
            vec![field("name", Value::text(name.clone()))],
        ),
        Op::DescribeFolder {
            folder,
            description,
        } => (
            format!("Describe workspace folder {folder}"),
            vec![field("description", Value::text(description.clone()))],
        ),
        Op::MoveFolder { folder, .. } => (format!("Move workspace folder {folder}"), vec![]),
        Op::DeleteFolder { folder } => (format!("Delete workspace folder {folder}"), vec![]),
        Op::File { filings } => (
            "File in the workspace".to_owned(),
            vec![field("resources", Value::count(filings.len() as u64))],
        ),
        Op::Unfile { addresses } => (
            "Take out of the workspace".to_owned(),
            vec![field("resources", Value::count(addresses.len() as u64))],
        ),
        Op::FileByPath { address, folders } => (
            "File in the workspace by path".to_owned(),
            vec![
                field("resource", Value::text(address.clone())),
                field("folders", Value::text(folders.join("/"))),
            ],
        ),
        Op::MigrateOrder => (
            "Move the workspace's order into one list per level".to_owned(),
            vec![],
        ),
        Op::Register { resources } => (
            "Register resources in the workspace".to_owned(),
            vec![field("resources", Value::count(resources.len() as u64))],
        ),
        Op::End { addresses } => (
            "End resources in the workspace".to_owned(),
            vec![field("resources", Value::count(addresses.len() as u64))],
        ),
        Op::RegistersAll => (
            "Say every resource of this program is registered in the workspace".to_owned(),
            vec![],
        ),
        Op::Sweep { program, .. } => (
            format!("Clean up the workspace entries of {program}"),
            vec![],
        ),
        Op::Moved { moves } => (
            "Move resources in the workspace".to_owned(),
            vec![field("resources", Value::count(moves.len() as u64))],
        ),
        Op::CreateKept { name, .. } => (
            "Make a Personal Workspace".to_owned(),
            vec![field("name", Value::text(name.clone()))],
        ),
        Op::Keep { .. } => (
            "Let its resources go into Personal Workspaces".to_owned(),
            vec![],
        ),
        Op::RegisterMade { address, by, .. } => (
            "File a resource in the workspace as it is made".to_owned(),
            vec![
                field("resource", Value::text(address.clone())),
                field("made by", Value::text(format!("account {by}"))),
            ],
        ),
    };
    describe::Description { title, fields }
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
            "MigrateOrder",
            "Register",
            "End",
            "RegistersAll",
            "Sweep",
            "Moved",
            "CreateKept",
            "Keep",
            "RegisterMade"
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
            "Arrivals",
            "Trails",
            "Ungrouped",
            "Personal",
            "Kept"
        ]
    );
    assert_eq!(
        describe::variants::<Reply>(),
        [
            "Level",
            "Where",
            "Folder",
            "Holds",
            "Arrivals",
            "Trails",
            "Ungrouped",
            "Personal",
            "Kept"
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
}
