//! What everybody asks of whichever program fills the role `programs`: which code runs under which name,
//! what became of each change to it, and the ops that change it; with what a program checks a name by.
mod address;
mod as_one;
mod asking;
mod change;
pub mod examples;
mod holder;
#[cfg(not(target_arch = "wasm32"))]
pub mod mock;
mod offices;
mod older;
mod reading;
mod runs;
#[cfg(test)]
mod tests;

pub use ::program::source::Source;
use ::program::{AccountNumber, Feature, Interface, ProgramId};
pub use abi::kernel::programs::Entry;
pub use abi::open::Open;
pub use address::{address_of, name_at, name_in, own_address};
pub use as_one::{needing_each_other, sets_in_need};
pub use asking::{
    before, by_the_vote_or_the_holder_of, by_the_vote_or_the_names_holder, held_code, holder_lists,
    holder_of, land_as_one, may_set, may_update, named, named_under,
};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use change::{
    Asked, Came, Change, ChangeEnded, Course, Does, Doing, Pending, Scheduled, Step, Which, Why,
};
pub use holder::{
    Holder, asked_of_accounts, asked_of_accounts_or_the_vote, asked_of_the_holder, holds, one_of,
};
pub use offices::{Filled, every_role, is_office, no_program, role_bound, the_votes_alone};
pub use reading::unread;
pub use runs::{
    Before, Brought, Built, CarriedSections, CodeSection, Provenance, Section, SectionLayout,
    Sectioned, UnderName, View,
};
pub use store::{PageRequest, PageResponse, PageRows};

/// The kind of blob a program's code is held as.
pub const CODE_KIND: &str = "program";

/// The fewest blocks between an account's change and its landing.
pub const NOTICE: u64 = 60;

/// Announced at a name's address as a change to it is scheduled.
pub const SCHEDULED_KIND: &str = "scheduled";

/// Announced at a name's address as a change to it lands or ends without, with a [`ChangeEnded`].
pub const ENDED_KIND: &str = "ended";

/// Announced at the program's own address as the vote lets an account update what runs, with that
/// account's number.
pub const LET_UPDATE_KIND: &str = "let_update";

#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    ::program::Described,
    ::program::Act,
)]
#[act(Contract)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    /// Takes back a change that still waits.
    #[tool_op(ends = at_once, description = "Take back a change that still waits, before it lands. height is the one changes answers for it, which it keeps after that block has passed. An account's change is taken back by whoever holds the name, the vote's by the vote alone. One taken back already is done and this writes nothing; one that landed is refused saying so. Refused too, naming it, while another waiting change was made over the code this one brings: take that one back first. A program that runs is taken off by schedule with remove.", example = crate::examples::cancel)]
    Cancel { height: u64, program: ProgramId } = 1,
    /// Hands a name to another holder.
    #[tool_op(ends = at_once, description = "Share an app with others or hand it on: holder is who changes, takes off and shares what runs under this name from now on, in place of whoever did. An account, several accounts of which any may (yours among them, to keep it too), an ownership group, the account a key acts as, or the validators' vote. Sent by its holder or the vote. Refused for a name nobody holds, which belongs to the first account that sets it, and for a program that sends as other accounts, which stays the vote's.", example = crate::examples::own)]
    Own { program: ProgramId, holder: Holder } = 2,
    /// A change at a block it names.
    #[tool_op(ends = later, description = "schedule of one change that needs no other, at a height you name, for a change that belongs at that very block and nothing else: nothing happens before it, however far off it is, and a height that has gone by while the op waited for somebody's yes is refused. scheduled.change, expected, who may and how it ends are as there. Several at one height still land or fail each by itself.", example = crate::examples::schedule_over)]
    ScheduleOver {
        scheduled: Scheduled,
        expected: Option<abi::BlobId>,
    } = 3,
    /// Lets an account put new code under every name that runs.
    #[tool_op(ends = at_once, description = "Let an account put new code under every name that runs, whoever holds it, now and later. It is for the program that installs another network's updates by itself, and that program's guide says how it is turned on. It changes code alone, at least 60 blocks ahead, never params, and adds, takes off, renames and hands on nothing; a name's holder still cancels such a change. First the account itself asks, with may true, then the validators' vote lets it with the same op, refused while the account does not ask and while an account's change to the program that acts as it waits. may false, from that account or the vote, ends both. While it may, only the vote changes the program that acts as it.", example = crate::examples::let_update)]
    LetUpdate { account: AccountNumber, may: bool } = 8,
    /// Changes so many blocks from the one that carries it, judged beside each other.
    #[tool_op(ends = later, returns = Vec<ProgramId>, description = "Put a program up, change the code of one that runs, rename it or take it off: one change, or several that are judged beside each other. They land from the block that lies blocks after the one that carries this op, at least 60 for an account and 1 for the vote, and in the meantime the old code runs. In each, change is one of: set, a new program or new code for one that runs, which keeps its rows, account and name and runs no init (params stand whole in it, so give back those program answers); remove, after which its rows are gone for good; rename, to a new owner/name with its rows, account and holder; set_view and remove_view, a screen with no program behind it; publish, a program with the roles it fills, set_hook and remove_hook, all three the vote's. expected is the code under the name now, as program answers it, and null where nothing is. after names the programs without whose new code this change cannot do its work, and is empty for one that needs none. Such a change lands behind those that bring that code, or in one block with them where they need each other and changes answers as_one, and does not land where one of them does not: it ends then too, saying which. A program in after with no change waiting is taken to run what is needed. Whoever holds the name sends it (names). A free name is the first account's that sets it, or, under an owner/ somebody holds (makes_names of names), only that holder's. Of a program that fills a role, its holder sets the code and the vote does the rest. Code is refused unless blobs holds it here with the kind program and this network can run it. A change that cannot be made is left out, with each that needs it, and the rest go on: other code is under its name than expected, or it could land neither alone nor beside the others. Returns the names left out, and changes says why for each. Refused where one of them is not yours to make, where that leaves none, so one change alone is refused with its reason, where a name stands twice, and where changes that would each do alone cannot stand together. The very same change waiting already is this one. The end comes when each of them landed or did not, with why, and changes keeps it.", example = crate::examples::schedule)]
    Schedule { blocks: u64, changes: Vec<Step> } = 11,
}

impl Op {
    /// The changes the op schedules; none for an op that schedules nothing.
    pub fn changes(&self) -> Vec<&Change> {
        match self {
            Op::ScheduleOver { scheduled, .. } => vec![&scheduled.change],
            Op::Schedule { changes, .. } => changes.iter().map(|step| &step.change).collect(),
            Op::Cancel { .. } | Op::Own { .. } | Op::LetUpdate { .. } => Vec::new(),
        }
    }

    /// What each of those changes does, by whether the op expects its name to run code.
    pub fn doings(&self) -> Vec<Doing<'_>> {
        let runs = |expected: &Option<abi::BlobId>| expected.is_some();
        match self {
            Op::ScheduleOver {
                scheduled,
                expected,
            } => vec![scheduled.change.doing(runs(expected))],
            Op::Schedule { changes, .. } => {
                let each = changes.iter();
                each.map(|step| step.change.doing(runs(&step.expected)))
                    .collect()
            }
            Op::Cancel { .. } | Op::Own { .. } | Op::LetUpdate { .. } => Vec::new(),
        }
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
    /// What waits to land. An app goes on without: it then reads the roster again with every block.
    #[ask(Reply::Scheduled(PageResponse<Pending>))]
    #[tool_query(description = "The changes still to land, in height order, a page at a time, each with who scheduled it (null for the vote). The page gives the same height as the current roster. A change above that height is still ahead: read the roster again when its block arrives. A change can stay here past its height while the validators prepare its code. changes says more of each, and of those no longer here.", example = crate::examples::scheduled)]
    Scheduled { page: PageRequest } = 1,
    /// What runs under one name now.
    #[ask(Reply::Program { height: u64, entry: Option<Entry> })]
    #[tool_query(description = "One program that runs now, with its code and params, or null, and the height of the block this answer describes. That can be one block before the query's height while a change is due. Read it before you change the program: the code is what your change expects there and what takes it back, and a set gives the params back whole. An id a rename moved away from answers the program under the name it has now. Code that waits for its block or for the validators is not here yet.", example = crate::examples::program)]
    Program(ProgramId) = 2,
    /// The offices alone. Asked only of a program that does not know [`Query::Filled`].
    #[ask(Reply::Roles(abi::Roles))]
    #[tool_query(description = "Which program fills each office now: a role whose program people trust with more than its own rows. filled answers every role, the offices and those that programs only ask each other at.", example = crate::examples::roles)]
    Roles = 4,
    /// Everything that runs or is listed now.
    #[ask(Reply::Roster { height: u64, programs: Vec<Entry>, views: Vec<View> })]
    #[tool_query(description = "Every running program with its params, and every screen listed without a program. The height is the block this roster describes. That can be one block before the query's height while a change is due. It is long: for a few names ask names.", example = crate::examples::roster)]
    Roster = 6,
    /// The commit each program's code came from.
    #[ask(Reply::Sources { height: u64, programs: Vec<Built> })]
    #[tool_query(description = "What each program that runs was built from, as its code says: a repository's name and a commit, unstamped where it says nothing, or why it did not read. The name is of a repository on the network that built it, which need not be this one.", example = crate::examples::sources)]
    Sources = 7,
    /// The renames that hold at a block.
    #[ask(Reply::Renames(Vec<(ProgramId, ProgramId)>))]
    #[tool_query(description = "The renames that hold at block height, each as the name before and the name now. program follows them by itself.", example = crate::examples::renames)]
    Renames(u64) = 12,
    /// Where each section lies in each program's code.
    #[ask(Reply::Sections(PageResponse<Sectioned>))]
    #[tool_query(description = "Where each custom section lies in the code of each running program, a page at a time: its name, and the offset and length of its payload in the code blob's body. For a client that reads sections out of the blob; carries answers their bytes. A code that is no module, or did not read, says so.", example = crate::examples::sections)]
    Sections { page: PageRequest } = 13,
    /// Whether an account may update every name.
    #[ask(Reply::MayUpdate(Option<bool>))]
    #[tool_query(description = "Whether the vote lets account put new code under every name that runs (let_update): false while the account asks and was not let, null while it does not ask.", example = crate::examples::may_update)]
    MayUpdate { account: AccountNumber } = 18,
    /// Every role and the program that fills it.
    #[ask(Reply::Filled(Vec<Filled>))]
    #[tool_query(description = "Every role with the program that fills it now: a role is a job the kernel or other programs ask for by its name instead of by a program's. Ask it to learn whom a role's op goes to and which roles are still empty. office says whether people trust that program with more than its own rows: a person confirms what another program's page sends there as them, and an office's own page is trusted to send to the others. A role that programs only ask each other at is a seat, and means no such trust.", example = crate::examples::filled)]
    Filled = 31,
    /// All there is of a few names.
    #[ask(Reply::Names(Vec<Open<UnderName>>))]
    #[tool_query(description = "All there is of a few names at once, a row for each, in their order. names: every id it runs or ran by, the one of now first. program and view: what runs there, with its code and params, or the screen there with no program behind it; hears_all: whether the network tells it of every op. Those are as at block at_height, null for now; the rest is of now. waits: its changes still to land. holder: who changes it, null where nobody does, and then the first account that sets it holds it, unless its owner/ is held. makes_names: who alone makes new names under its owner/, null where anybody may. before: the code that takes its last update back, which this network keeps held, null where nothing is kept, as for a new program and after a change of params, roles or name; undone says that such a set took that code back already. brought: when the code it runs landed and who put it up, by null for the vote; null itself where this network kept no such change, as for what it was founded with. A name a read list keeps from you comes with nothing.", example = crate::examples::names)]
    Names {
        names: Vec<ProgramId>,
        at_height: Option<u64>,
    } = 32,
    /// The changes that wait, that landed or that did not.
    #[ask(Reply::Changes { as_one: bool, page: PageRows<Open<Course>> })]
    #[tool_query(description = "The changes to what runs here, a page at a time, each with who made it (null for the vote), when it was scheduled and, once it is over, what its code was built from. of is one of: waiting, those still to land, in height order, each with the programs in after whose new code it needs, and one stays here past its height while the validators' computers prepare its code; landed, those that went live, newest first, each with when and the code it replaced, for when somebody says an app behaves differently since some day; unlanded, those that ended without going live, newest first, each with the code its name kept and why: refused, with the kernel's reason (the code does not load, its init refused, it does not answer for its role), cancelled, and by whom, or overruled by the vote. A refused change changed nothing. as_one says whether changes that need each other's new code (after of schedule) land in one block or not at all here; where not, each lands or is refused by itself.", example = crate::examples::changes)]
    Changes { of: Which, page: PageRequest } = 33,
    /// What the code of some programs, or of all, holds in its sections.
    #[ask(Reply::Carries(PageRows<CarriedSections>))]
    #[tool_query(description = "The custom sections named in sections, in their order, out of the code of each of programs, or of every program that runs where programs is empty, a page at a time: ducktape.tools holds what a program says it is for and each of its ops and queries, which network_schema answers readable. A rename is followed: a row says the name of now, and a name no program runs under has none.", example = crate::examples::carries)]
    Carries {
        programs: Vec<ProgramId>,
        sections: Vec<String>,
        page: PageRequest,
    } = 34,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Scheduled(PageResponse<Pending>) = 1,
    Program {
        height: u64,
        entry: Option<Entry>,
    } = 2,
    Roles(abi::Roles) = 4,
    Roster {
        height: u64,
        programs: Vec<Entry>,
        views: Vec<View>,
    } = 6,
    Sources {
        height: u64,
        programs: Vec<Built>,
    } = 7,
    Renames(Vec<(ProgramId, ProgramId)>) = 9,
    Sections(PageResponse<Sectioned>) = 10,
    MayUpdate(Option<bool>) = 15,
    Filled(Vec<Filled>) = 28,
    Names(Vec<Open<UnderName>>) = 29,
    Changes {
        as_one: bool,
        page: PageRows<Open<Course>>,
    } = 30,
    Carries(PageRows<CarriedSections>) = 31,
}

/// The programs role as its askers speak to it.
pub struct Contract;

impl Interface for Contract {
    const NAME: &'static str = env!("CARGO_PKG_NAME");
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ROLE: Option<&'static str> = Some(abi::role::PROGRAMS);
    const BY_ROLE: bool = true;
    const RETURNS: &'static [::program::schema::Return] =
        <Op as ::program::tools::Described>::RETURNS;
    const ROUTES: &'static [u8] = Query::ANSWERS.routes;
    const OPTIONAL: &'static [Feature] = &[
        Feature {
            name: "changes",
            without: "what runs on this network stays as it was founded: nothing is added, updated or taken off",
            asked: &[
                "op Schedule",
                "op ScheduleOver",
                "op Cancel",
                "query Changes",
                "query Sources",
            ],
        },
        Feature {
            name: "handing-on",
            without: "a name stays with whoever made it on this network",
            asked: &["op Own"],
        },
        Feature {
            name: "updates-by-themselves",
            without: "no update goes in by itself on this network: each waits for whoever holds the name",
            asked: &["op LetUpdate", "query MayUpdate"],
        },
        Feature {
            name: "sections",
            without: "this network does not read out what a program's code says of itself",
            asked: &["query Carries"],
        },
        Feature {
            name: "older-questions",
            without: "changes and filled answer this on this network",
            asked: &["query Scheduled", "query Roles"],
        },
    ];
}
