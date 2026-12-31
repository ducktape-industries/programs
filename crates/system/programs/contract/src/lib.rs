//! The programs program's interface: what the programs role is asked (`programs_role`), at the role's
//! tags, and beside it what its own screen, founding and older callers send and read.
pub mod examples;
mod guards;

use abi::ProgramId;
pub use abi::kernel::programs::{Genesis, Stored};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use guards::counts;
use program::{AccountNumber, Error, QueryCtx, unexpected_reply};
#[cfg(not(target_arch = "wasm32"))]
pub use programs_role::mock;
pub use programs_role::{
    Asked, Before, Brought, Built, CODE_KIND, Came, CarriedSections, Change, ChangeEnded,
    CodeSection, Course, Does, Doing, ENDED_KIND, Entry, Filled, Holder, LET_UPDATE_KIND, NOTICE,
    Open, PageRequest, PageResponse, PageRows, Pending, Provenance, SCHEDULED_KIND, Scheduled,
    Section, SectionLayout, Sectioned, Source, Step, UnderName, View, Which, Why, address_of,
    asked_of_accounts, asked_of_accounts_or_the_vote, asked_of_the_holder, before,
    by_the_vote_or_the_holder_of, by_the_vote_or_the_names_holder, every_role, held_code,
    holder_lists, holder_of, holds, is_office, land_as_one, may_set, may_update, name_at, name_in,
    needing_each_other, no_program, one_of, own_address, role_bound, sets_in_need, the_votes_alone,
};

/// What runs now, as the rows stand.
pub mod tables {
    use store::Map;

    /// The code each program runs now, with its params.
    pub const PROGRAMS: Map<abi::ProgramId, super::Entry> = Map::new("p/");
    /// The program that fills each role now.
    pub const ROLES: Map<String, abi::ProgramId> = Map::new("r/");
}

pub const PROGRAM: &str = "programs";

// The founding file's params for this program: the namespaces its founder holds from genesis, or
// the vote where the founding names no founder.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Founding {
    pub namespaces: Vec<String>,
}

// A change that landed under the name program: height is the block it was scheduled for, and time
// is the time of the block that took it in.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Landed {
    pub height: u64,
    pub time: u64,
    pub program: ProgramId,
    pub change: Change,
    pub before: Option<abi::BlobId>,
    pub by: Option<AccountNumber>,
    pub asked: Option<Asked>,
    pub source: Option<Provenance>,
}

// A change that ended without landing: height is the block it was scheduled for, ended the block it
// ended in and stays the code its name kept.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Unlanded {
    pub height: u64,
    pub ended: Asked,
    pub program: ProgramId,
    pub change: Change,
    pub stays: Option<abi::BlobId>,
    pub by: Option<AccountNumber>,
    pub asked: Option<Asked>,
    pub source: Option<Provenance>,
    pub why: Why,
}

/// What stands under a name at a height: every id it runs or ran by, the one it runs by first, the
/// program and the view there, and the changes to it still to land.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Standing {
    pub names: Vec<ProgramId>,
    pub program: Option<Entry>,
    pub view: Option<View>,
    pub waits: Vec<Pending>,
}

pub use op::Op;

#[allow(deprecated)]
pub mod op {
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
        "How a network changes its own apps: what runs here, what changed it last and who did, and how a new or changed app goes in, comes back out or changes hands. Reach for it when somebody asks what runs or since when an app behaves as it does, or wants one made, changed, taken off, shared or put back as it was. It schedules code that is built already: a computer builds it (workspace, compute) and blobs holds it. It does not judge whether new code does what was asked or reads the rows the old one kept, so try it first. Whoever holds a name changes what runs under it, and for what the network was founded with that is the validators' vote, asked with valset's Propose. New versions of apps that come from another network are release's, and people add and update apps on the Software page (updates). Read programs for what runs and changes for what landed, waits or never came; its guide has ## Build an app of your own, ## Change an app that runs here and ## Take a change back."
    )]
    #[borsh(use_discriminant = true)]
    #[repr(u8)]
    pub enum Op {
        #[tool_op(ends = at_once, role = programs_role::Op)]
        Cancel { height: u64, program: ProgramId } = 1,
        #[tool_op(ends = at_once, role = programs_role::Op)]
        Own { program: ProgramId, holder: Holder },
        #[tool_op(ends = later, role = programs_role::Op)]
        ScheduleOver {
            scheduled: Scheduled,
            expected: Option<abi::BlobId>,
        },
        #[tool_op(ends = later, description = "schedule of one change that needs no other: blocks, change, expected, who may and how it ends are as there.", example = crate::examples::schedule_over_in)]
        ScheduleOverIn {
            blocks: u64,
            change: Change,
            expected: Option<abi::BlobId>,
        },
        #[tool_op(ends = at_once, description = "Upkeep that programs books for itself with the scheduler: after an update of programs, each run keeps what one more program's code says of its interface, until all are kept, and on a network older than the rules that tell it what landed, it records the changes that have. Any account may send it and nobody has to.", example = crate::examples::fold)]
        Fold,
        #[tool_op(ends = at_once, description = "Give an account, several, an ownership group, the account a key acts as or the validators' vote the sole right to make new names under namespace/, each of which is then theirs. namespace is the name your own apps go under, as yourteam in yourteam/tally: while nobody holds it, anybody may put an app up as yours. It is not ducktape-industries, under which come the apps of whoever makes Ducktape. Sent by its holder or the vote; where nobody holds the namespace, by the vote alone. It shuts out whoever made names there and moves no name that exists: own shares or hands on one app.", example = crate::examples::own_namespace)]
        OwnNamespace { namespace: String, holder: Holder },
        #[deprecated(
            note = "schedule with ScheduleOverIn and subscribe at the subscriptions role to the name (address_of), where programs announces how each change to it ends, whoever scheduled it"
        )]
        #[tool_op(ends = later, description = "Only from a program, about a change it wants to hear the end of: schedule_over_in, whose end programs then sends to that program as told followed by ChangeEnded { height, program, unlanded }, in a run of its own in the block after. Answers the height. Refused where the same change waits already.", returns = u64)]
        ScheduleTold {
            blocks: u64,
            change: Change,
            expected: Option<abi::BlobId>,
            told: Vec<u8>,
        },
        #[tool_op(ends = at_once, role = programs_role::Op)]
        LetUpdate { account: AccountNumber, may: bool },
        #[tool_op(ends = later, description = "schedule_over of one change with after, the programs whose new code it cannot do its work without, as schedule takes them. Sent again for a change that waits, the last after stands.", example = crate::examples::schedule_after)]
        ScheduleAfter {
            scheduled: Scheduled,
            expected: Option<abi::BlobId>,
            after: Vec<ProgramId>,
        },
        #[tool_op(ends = at_once, returns = Vec<ProgramId>, description = "schedule for the validators' vote alone, applied even where every change is left out, and with no word of how they end: changes answers that.", example = crate::examples::schedule_together)]
        ScheduleTogether { blocks: u64, changes: Vec<Step> },
        #[tool_op(ends = later, returns = Vec<ProgramId>, role = programs_role::Op)]
        Schedule { blocks: u64, changes: Vec<Step> },
    }
}

impl Op {
    /// The changes the op schedules; none for an op that schedules nothing.
    #[allow(deprecated)]
    pub fn changes(&self) -> Vec<&Change> {
        match self {
            Op::ScheduleOver { scheduled, .. } | Op::ScheduleAfter { scheduled, .. } => {
                vec![&scheduled.change]
            }
            Op::ScheduleOverIn { change, .. } | Op::ScheduleTold { change, .. } => vec![change],
            Op::ScheduleTogether { changes, .. } | Op::Schedule { changes, .. } => {
                changes.iter().map(|step| &step.change).collect()
            }
            Op::Cancel { .. }
            | Op::Own { .. }
            | Op::Fold
            | Op::OwnNamespace { .. }
            | Op::LetUpdate { .. } => Vec::new(),
        }
    }

    /// What each of those changes does, by whether the op expects its name to run code.
    #[allow(deprecated)]
    pub fn doings(&self) -> Vec<Doing<'_>> {
        let runs = |expected: &Option<abi::BlobId>| expected.is_some();
        match self {
            Op::ScheduleTogether { changes, .. } | Op::Schedule { changes, .. } => {
                let each = changes.iter();
                each.map(|step| step.change.doing(runs(&step.expected)))
                    .collect()
            }
            Op::ScheduleOver { expected, .. }
            | Op::ScheduleAfter { expected, .. }
            | Op::ScheduleOverIn { expected, .. }
            | Op::ScheduleTold { expected, .. } => {
                let changes = self.changes().into_iter();
                changes.map(|change| change.doing(runs(expected))).collect()
            }
            Op::Cancel { .. }
            | Op::Own { .. }
            | Op::Fold
            | Op::OwnNamespace { .. }
            | Op::LetUpdate { .. } => Vec::new(),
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
    #[ask(Reply::Programs(Vec<Entry>))]
    #[tool_query(description = "The programs that run at block height, each with its code and params, among them those a scheduled change brings by then. 0 is genesis: for now ask programs, or program for one.", example = crate::examples::at)]
    At(u64),
    // The changes still to land, in height order: those above the query's own height, and any at or
    // below it that the kernel said it takes in at a later block.
    #[ask(Reply::Scheduled(PageResponse<Pending>))]
    #[tool_query(role = programs_role::Query)]
    Scheduled { page: PageRequest },
    #[ask(Reply::Program { height: u64, entry: Option<Entry> })]
    #[tool_query(role = programs_role::Query)]
    Program(ProgramId),
    #[ask(Reply::Roles(abi::Roles))]
    #[tool_query(role = programs_role::Query)]
    Roles = 4,
    #[ask(Reply::Hooks(Vec<ProgramId>))]
    #[tool_query(description = "The programs the network tells of every op once it ran, at block height.", example = crate::examples::hooks)]
    Hooks(u64),
    /// What runs and what is listed now: the programs and the view-only
    /// entries at the query's own height, by name, and that height. A change
    /// that waits for nothing lands at its height whether or not an op has run here since.
    #[ask(Reply::Roster { height: u64, programs: Vec<Entry>, views: Vec<View> })]
    #[tool_query(role = programs_role::Query)]
    Roster,
    // What each program that runs now was built from, as its code says, and the query's own
    // height.
    #[ask(Reply::Sources { height: u64, programs: Vec<Built> })]
    #[tool_query(role = programs_role::Query)]
    Sources,
    // Who holds a name at the query's own height: its record, else the vote for a name that runs,
    // is listed or has a change waiting, else none (free: an account's first set claims it).
    #[ask(Reply::Owner { height: u64, holder: Option<Holder> })]
    #[tool_query(description = "Who holds a name, and so changes what runs under it: an account, several accounts, an ownership group, the account a key acts as, or the validators' vote. own changes it. Null where nobody does, and then the first account that sets it holds it, unless its owner/ is held (namespace). A name a read list keeps from you answers null too.", example = crate::examples::owner)]
    Owner(ProgramId),
    // The programs that run at block `at_height`, as the kernel's `At` answers: 0 is genesis, not
    // now. `Roster` answers at the query's own height.
    // The view-only entries listed at block `at_height`, by name.
    #[ask(Reply::Views(Vec<View>))]
    #[tool_query(description = "The screens listed with no program behind them at block at_height, by name.", example = crate::examples::views_at)]
    ViewsAt { at_height: u64 } = 10,
    // The hooks at block `at_height`, as the kernel's `Hooks` answers.
    #[ask(Reply::Renames(Vec<(ProgramId, ProgramId)>))]
    #[tool_query(role = programs_role::Query)]
    Renames(u64) = 12,
    #[ask(Reply::Sections(PageResponse<Sectioned>))]
    #[tool_query(role = programs_role::Query)]
    Sections { page: PageRequest },
    #[ask(Reply::Landed(PageResponse<Landed>))]
    #[tool_query(description = "The changes that went live, newest first, a page at a time: what changed under which name, the code it brought and the code it replaced, who scheduled it (null for the vote), when it was scheduled and when it landed, and what its code was built from. Ask it when somebody says an app behaves differently since some day. One that did not go live is in unlanded.", example = crate::examples::landed)]
    Landed { page: PageRequest },
    #[ask(Reply::Namespace { height: u64, holder: Option<Holder> })]
    #[tool_query(description = "Who alone makes new names under this owner/: null while nobody holds it, and then any account may; with the query's height.", example = crate::examples::namespace)]
    Namespace(String),
    #[ask(Reply::Lands(Option<u64>))]
    #[tool_query(description = "The first height at or after height that needs the kernel to say what landed, or null. A change still awaiting its first result is due even if its block has passed. See scheduled, landed or unlanded for how a change of yours stands.", example = crate::examples::lands)]
    Lands(u64) = 16,
    #[ask(Reply::Unlanded(PageResponse<Unlanded>))]
    #[tool_query(description = "The changes that ended without going live, newest first, a page at a time: what each would have done to which name, the code that name kept, who scheduled it (null for the vote), and why: refused, with the kernel's reason (the code does not load, its init refused, it does not answer for its role), cancelled, and by whom, or overruled by the vote. A refused change changed nothing.", example = crate::examples::unlanded)]
    Unlanded { page: PageRequest },
    #[ask(Reply::MayUpdate(Option<bool>))]
    #[tool_query(role = programs_role::Query)]
    MayUpdate { account: AccountNumber } = 18,
    // The kernel counts the validators it seated for the epoch, which an op since may have changed.
    #[ask(Reply::Preparations { needed: u64, page: PageResponse<Preparation> })]
    #[tool_query(description = "The waiting changes whose new code the validators' computers have yet to prepare, a page at a time, each with its program, height, who scheduled it (null for the vote) and which validators' node keys are done; needed is how many must be. The change lands in the block after the last of those, and the old code runs until then. Look here when a change is past its height and still in scheduled: a code nobody finishes is too large to prepare in the memory valset's preparation_memory answers, or those computers are off.", example = crate::examples::preparations)]
    Preparations { page: PageRequest } = 19,
    #[ask(Reply::Standing(Vec<Standing>))]
    #[tool_query(description = "How a few names stand at one height, now or to come, without the whole roster: for each of names, in order, the ids it runs or ran by with the one it runs by first, the program and the screen under it at block at_height, null for none, and its changes still to land.", example = crate::examples::standing)]
    Standing {
        names: Vec<ProgramId>,
        at_height: u64,
    } = 20,
    #[ask(Reply::Running(PageRows<Running>))]
    #[tool_query(description = "The programs that run now, by name, a page at a time, each with its code. Params are program's to answer, one by one.", example = crate::examples::programs)]
    Programs { page: PageRequest } = 21,
    #[ask(Reply::ListedViews(PageRows<View>))]
    #[tool_query(description = "The screens listed now with no program behind them, by name, a page at a time.", example = crate::examples::views)]
    Views { page: PageRequest } = 22,
    #[ask(Reply::Carried(PageRows<Carried>))]
    #[tool_query(description = "One custom section out of the code of each program that runs, a page at a time: ducktape.tools holds what a program says it is for and each of its ops and queries, which network_schema answers readable.", example = crate::examples::carried)]
    Carried { section: String, page: PageRequest } = 23,
    #[ask(Reply::CarriedBy(Option<Vec<Section>>))]
    #[tool_query(description = "The custom sections named in sections, in their order, out of the code this program runs, or null where no such program does. A rename is followed.", example = crate::examples::carried_by)]
    CarriedBy {
        program: ProgramId,
        sections: Vec<String>,
    } = 24,
    #[ask(Reply::Written(Open<Written>))]
    #[tool_query(description = "What a code held here says of itself, whether it runs or not: ask it before you put up a code you were handed. id is the name it was written as, and the one to put it up under, since the programs that call it ask for that name alone; null for a code that does not say. programs and roles are what has to run and to be filled here for it to work. Refused for a code blobs does not hold here.", example = crate::examples::written)]
    Written { code: abi::BlobId } = 25,
    #[ask(Reply::LinkPreviews(::store::labels::Labels))]
    #[tool_query(description = "The label each of these program links reads as, sorted, a page at a time: the name without its owner, the name it has now after a rename, and still the name once it was removed. Null for a name nobody holds and for any other path.", example = crate::examples::link_previews)]
    LinkPreviews(::store::labels::LinkPreviews) = 26,
    #[ask(Reply::LinkEnds(::store::ends::Endings))]
    #[tool_query(description = "Whether a wait at each of these link paths ends, a page at a time: program/<name> always does, as the next change scheduled to that name lands, is refused or is cancelled. Null for any other path.", example = crate::examples::link_ends)]
    LinkEnds(::store::ends::LinkEnds) = 27,
    #[ask(Reply::Needs(PageResponse<Needs>))]
    #[tool_query(description = "Which waiting changes need the new code of which programs, as whoever scheduled them said (after of schedule), by height, a page at a time.", example = crate::examples::needs)]
    Needs { page: PageRequest } = 28,
    #[ask(Reply::Before(Vec<Option<Before>>))]
    #[tool_query(description = "What takes the last update of each of names back: the code it ran before its last change of code, which this network keeps held, with when that landed; null where nothing is kept, as for a new program and after a change of params, roles or name. undone says that the code named here is one such a set took back already.", example = crate::examples::before)]
    Before { names: Vec<ProgramId> } = 29,
    #[ask(Reply::LandAsOne(bool))]
    #[tool_query(description = "Whether changes that need each other's new code (after of schedule) land in one block or not at all here. False where the network's rules do not know that yet: each then lands or is refused by itself.", example = crate::examples::land_as_one)]
    LandAsOne = 30,
    #[ask(Reply::Filled(Vec<Filled>))]
    #[tool_query(role = programs_role::Query)]
    Filled = 31,
    #[ask(Reply::Names(Vec<Open<UnderName>>))]
    #[tool_query(role = programs_role::Query)]
    Names {
        names: Vec<ProgramId>,
        at_height: Option<u64>,
    } = 32,
    #[ask(Reply::Changes { as_one: bool, page: PageRows<Open<Course>> })]
    #[tool_query(role = programs_role::Query)]
    Changes { of: Which, page: PageRequest } = 33,
    #[ask(Reply::Carries(PageRows<CarriedSections>))]
    #[tool_query(role = programs_role::Query)]
    Carries {
        programs: Vec<ProgramId>,
        sections: Vec<String>,
        page: PageRequest,
    } = 34,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Programs(Vec<Entry>),
    Scheduled(PageResponse<Pending>),
    Program {
        height: u64,
        entry: Option<Entry>,
    },
    Views(Vec<View>),
    Roles(abi::Roles),
    Hooks(Vec<ProgramId>),
    Roster {
        height: u64,
        programs: Vec<Entry>,
        views: Vec<View>,
    },
    Sources {
        height: u64,
        programs: Vec<Built>,
    },
    Owner {
        height: u64,
        holder: Option<Holder>,
    },
    Renames(Vec<(ProgramId, ProgramId)>),
    Sections(PageResponse<Sectioned>),
    Landed(PageResponse<Landed>),
    Namespace {
        height: u64,
        holder: Option<Holder>,
    },
    Lands(Option<u64>),
    Unlanded(PageResponse<Unlanded>),
    MayUpdate(Option<bool>),
    Preparations {
        needed: u64,
        page: PageResponse<Preparation>,
    },
    Standing(Vec<Standing>),
    Running(PageRows<Running>),
    ListedViews(PageRows<View>),
    Carried(PageRows<Carried>),
    CarriedBy(Option<Vec<Section>>),
    Written(Open<Written>),
    LinkPreviews(::store::labels::Labels),
    LinkEnds(::store::ends::Endings),
    Needs(PageResponse<Needs>),
    Before(Vec<Option<Before>>),
    LandAsOne(bool),
    Filled(Vec<Filled>),
    Names(Vec<Open<UnderName>>),
    Changes {
        as_one: bool,
        page: PageRows<Open<Course>>,
    },
    Carries(PageRows<CarriedSections>),
}

// What a code says of itself in its `ducktape.requires` section.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Written {
    pub id: Option<ProgramId>,
    pub programs: Vec<ProgramId>,
    pub roles: Vec<String>,
}

/// A waiting change, and the programs whose new code it was said to need.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Needs {
    pub program: ProgramId,
    pub height: u64,
    pub after: Vec<ProgramId>,
}

// A change that waits to bring code, and the validators that prepared it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Preparation {
    pub program: ProgramId,
    pub height: u64,
    pub code: abi::BlobId,
    pub by: Option<AccountNumber>,
    pub signed: Vec<Vec<u8>>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Carried {
    pub program: ProgramId,
    pub section: Section,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Running {
    pub program: ProgramId,
    pub code: abi::BlobId,
}

/// The programs program as its callers speak to it.
pub struct Contract;

impl program::Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ROLE: Option<&'static str> = Some(::program::abi::role::PROGRAMS);
    const RETURNS: &'static [::program::schema::Return] =
        <Op as ::program::tools::Described>::RETURNS;
}

pub fn standing(
    ctx: &QueryCtx,
    names: Vec<ProgramId>,
    at_height: u64,
) -> Result<Vec<Standing>, Error> {
    let programs = ctx.env().role(abi::role::PROGRAMS)?.clone();
    let asked = names.len();
    let query = Query::Standing { names, at_height };
    match ctx.query::<Query, Reply>(programs.clone(), &query)? {
        Reply::Standing(standing) if standing.len() == asked => Ok(standing),
        other => Err(unexpected_reply(&programs, "Standing", &other)),
    }
}

pub fn standing_under(ctx: &QueryCtx, name: &str, at_height: u64) -> Result<Standing, Error> {
    let mut standing = standing(ctx, vec![name.to_owned()], at_height)?;
    Ok(standing.remove(0))
}

/// Whether the programs role tells a seat from an office ([`is_office`]). A build from before it did
/// answers every role as one, and an app then asks a person about each op sent there.
pub fn tells_seats(ctx: &QueryCtx) -> Result<bool, Error> {
    let programs = ctx.env().role(abi::role::PROGRAMS)?.clone();
    let filled = ctx.query::<Query, Reply>(programs, &Query::Filled);
    Ok(matches!(filled, Ok(Reply::Filled(_))))
}

/// An op as a person reads it: a title and its fields. The source of the
/// `ducktape.describe` module this program ships (`make wasm-programs`).
fn scheduled_fields(scheduled: &Scheduled) -> (String, Vec<describe::Field>) {
    let height = describe::Value::Text(scheduled.height.to_string());
    change_fields(&scheduled.change, describe::field("height", height))
}

fn change_fields(change: &Change, when: describe::Field) -> (String, Vec<describe::Field>) {
    use describe::{Value, field};
    let mut fields = vec![
        field("change", Value::text(change.verb())),
        field("program", Value::Program(change.program().into())),
        when,
    ];
    fields.extend(
        change
            .code()
            .map(|code| field("code", Value::Hash(code.digest().to_vec()))),
    );
    match change {
        Change::Set(entry) => fields.push(field("params", Value::bytes(&entry.params))),
        Change::Publish { entry, roles } => {
            fields.push(field("params", Value::bytes(&entry.params)));
            fields.push(field(
                "roles",
                Value::List(roles.iter().map(Value::text).collect()),
            ));
        }
        Change::Rename { to, .. } => fields.push(field("to", Value::Program(to.clone()))),
        Change::Remove(_)
        | Change::SetView(_)
        | Change::RemoveView(_)
        | Change::SetHook(_)
        | Change::RemoveHook(_) => {}
    }
    (format!("Schedule · {}", change.program()), fields)
}

fn expected_value(expected: Option<abi::BlobId>) -> describe::Value {
    match expected {
        Some(code) => describe::Value::Hash(code.digest().to_vec()),
        None => describe::Value::text("nothing"),
    }
}

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let height = |height: &u64| field("height", Value::Text(height.to_string()));
    let (title, fields) = match op {
        Op::ScheduleOver {
            scheduled,
            expected,
        } => {
            let (title, mut fields) = scheduled_fields(scheduled);
            fields.push(field("expected", expected_value(*expected)));
            (title, fields)
        }
        Op::ScheduleOverIn {
            blocks,
            change,
            expected,
        } => {
            let when = field("in", Value::Text(format!("{blocks} blocks")));
            let (title, mut fields) = change_fields(change, when);
            fields.push(field("expected", expected_value(*expected)));
            (title, fields)
        }
        Op::ScheduleAfter {
            scheduled,
            expected,
            after,
        } => {
            let (title, mut fields) = scheduled_fields(scheduled);
            fields.push(field("expected", expected_value(*expected)));
            let after = after.iter().cloned().map(Value::Program);
            fields.extend(after.map(|program| field("after", program)));
            (title, fields)
        }
        Op::ScheduleTogether { blocks, changes } | Op::Schedule { blocks, changes } => {
            let (mut titles, mut fields) = (Vec::new(), Vec::new());
            for step in changes {
                let when = field("in", Value::Text(format!("{blocks} blocks")));
                let (title, said) = change_fields(&step.change, when);
                titles.push(title);
                fields.extend(said);
                fields.push(field("expected", expected_value(step.expected)));
                let after = step.after.iter().cloned().map(Value::Program);
                fields.extend(after.map(|program| field("after", program)));
            }
            let title = match titles.as_slice() {
                [alone] => alone.clone(),
                titles => format!("Schedule {} changes together", titles.len()),
            };
            (title, fields)
        }
        #[allow(deprecated)]
        Op::ScheduleTold {
            blocks,
            change,
            expected,
            told: _,
        } => {
            let when = field("in", Value::Text(format!("{blocks} blocks")));
            let (title, mut fields) = change_fields(change, when);
            fields.push(field("expected", expected_value(*expected)));
            (title, fields)
        }
        Op::Cancel {
            height: at,
            program,
        } => (
            format!("Cancel · {program}"),
            vec![
                field("program", Value::Program(program.clone())),
                height(at),
            ],
        ),
        Op::Fold => ("Take in the changes that landed".to_owned(), Vec::new()),
        Op::Own { program, holder } => (
            format!("Own · {program}"),
            vec![
                field("program", Value::Program(program.clone())),
                field("holder", holder_value(holder)),
            ],
        ),
        Op::OwnNamespace { namespace, holder } => (
            format!("Own namespace · {namespace}/"),
            vec![
                field("namespace", Value::text(format!("{namespace}/"))),
                field("holder", holder_value(holder)),
            ],
        ),
        Op::LetUpdate { account, may } => (
            match may {
                true => "Let an account put new code under every name that runs",
                false => "Take back an account's right to put new code under every name that runs",
            }
            .to_owned(),
            vec![field("account", Value::Account(*account))],
        ),
    };
    describe::Description { title, fields }
}

fn holder_value(holder: &Holder) -> describe::Value {
    use describe::Value;
    match holder {
        Holder::Vote => Value::text("whoever approves changes here"),
        Holder::Account(account) => Value::Account(*account),
        Holder::Accounts(accounts) => {
            Value::List(accounts.iter().copied().map(Value::Account).collect())
        }
        Holder::Group(group) => Value::text(format!("group #{group}")),
        Holder::Key(key) => {
            let hex: String = key.iter().map(|byte| format!("{byte:02x}")).collect();
            Value::text(format!("the account of key {hex}"))
        }
    }
}

#[test]
fn op_variants_only_append() {
    assert_eq!(
        describe::variants::<Op>(),
        [
            "-",
            "Cancel",
            "Own",
            "ScheduleOver",
            "ScheduleOverIn",
            "Fold",
            "OwnNamespace",
            "ScheduleTold",
            "LetUpdate",
            "ScheduleAfter",
            "ScheduleTogether",
            "Schedule"
        ]
    );
}
