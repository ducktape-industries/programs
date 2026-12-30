//! The programs program's interface: which code runs at a height, its views, hooks and roles.
mod as_one;
pub mod examples;
#[cfg(not(target_arch = "wasm32"))]
pub mod mock;
#[cfg(test)]
mod tests;

use ::program::{Principal, unauthorized};
pub use abi::kernel::programs::{Entry, Genesis, Stored};
pub use abi::open::Open;
use abi::{ProgramId, Roles};
pub use as_one::{all_needed, needing_each_other};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use core::fmt;
use identity_contract::AsksAccount as _;
use program::crosspond::is_protocol_role;
pub use program::roster::Section;
pub use program::source::Source;
use program::{AccountNumber, Error, QueryCtx, invalid, not_found, unexpected_reply};
pub use store::{PageRequest, PageResponse, PageRows};

/// Rows another program follows as they are written.
pub mod tables {
    use store::Map;

    /// The code each program runs now, with its params.
    pub const PROGRAMS: Map<abi::ProgramId, super::Entry> = Map::new("p/");
    /// The program that fills each role now.
    pub const ROLES: Map<String, abi::ProgramId> = Map::new("r/");
}

pub const PROGRAM: &str = "programs";

pub const CODE_KIND: &str = "program";

pub fn held_code(ctx: &QueryCtx, code: abi::BlobId) -> Result<(), Error> {
    let named = abi::hex(code.digest());
    let Some(header) = ctx.blob_stat(code) else {
        return Err(not_found(format!(
            "code {named} is not held, so no node could load it: put it as a {CODE_KIND:?} blob and wait for a quorum of validators to hold it"
        )));
    };
    if header.kind != CODE_KIND {
        return Err(invalid(format!(
            "code {named} is held as a {:?} blob, not {CODE_KIND:?}: put it as a {CODE_KIND:?} blob",
            header.kind
        )));
    }
    Ok(())
}

pub const NOTICE: u64 = 60;

// The founding file's params for this program: the namespaces its founder holds from genesis, or
// the vote where the founding names no founder.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Founding {
    pub namespaces: Vec<String>,
}

// A view: the blob the app draws under `name`. A founding's stored blobs are its views.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct View {
    pub name: String,
    pub view: abi::BlobId,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Pending {
    pub height: u64,
    pub change: Change,
    pub by: Option<AccountNumber>,
}

// The block a change was scheduled in, and that block's time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Asked {
    pub height: u64,
    pub time: u64,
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

// Why a scheduled change ended without landing: the kernel refused it or it could no longer hold
// once another had not landed, someone took it back, or the vote changed its name instead.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Why {
    Refused(abi::Refusal),
    Cancelled { by: Option<AccountNumber> },
    Overruled,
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

// How a change ended. The program that scheduled it with ScheduleTold is sent told followed by this,
// encoded, as an op of its own, and it is the event of every ENDED_KIND programs announces. unlanded
// is null once it landed.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ChangeEnded {
    pub height: u64,
    pub program: ProgramId,
    pub unlanded: Option<Why>,
}

pub const SCHEDULED_KIND: &str = "scheduled";

pub const ENDED_KIND: &str = "ended";

// Announced at the program's own address as the vote lets an account update what runs: its event is
// that account's number.
pub const LET_UPDATE_KIND: &str = "let_update";

const NAMED: &str = "program";

// Where the program that fills the programs role announces what becomes of a name: each part of the
// name is a segment of its own, below that program's own address.
pub fn address_of(programs: &str, name: &str) -> Option<String> {
    let tail: Vec<&str> = std::iter::once(NAMED).chain(name.split('/')).collect();
    ducklink::path(programs, &tail)
}

pub fn name_at(address: &str) -> Option<String> {
    let (_, tail) = ducklink::parts(address)?;
    name_in(&tail)
}

pub fn name_in(path: &[String]) -> Option<String> {
    match path {
        [named, name @ ..] if named == NAMED && !name.is_empty() => Some(name.join("/")),
        _ => None,
    }
}

#[test]
fn a_name_is_read_back_from_its_address_alone() {
    for name in ["notes", "ducktape-industries/rank"] {
        for programs in ["programs", "acme/roster"] {
            let address = address_of(programs, name).unwrap();
            assert_eq!(ducklink::program_of(&address).as_deref(), Some(programs));
            assert_eq!(name_at(&address).as_deref(), Some(name));
        }
    }
    assert_eq!(address_of("programs", "acme//notes"), None);
    for elsewhere in ["programs", "programs/program", "programs/other/notes"] {
        assert_eq!(name_at(elsewhere), None);
    }
}

// Who holds a name, the program's or the view's under it: who, beside the vote, changes it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Holder {
    Vote,
    Account(AccountNumber),
    // several accounts, any of which acts as the holder
    Accounts(Vec<AccountNumber>),
    // an ownership group, any account of which acts as the holder
    Group(ownership_contract::GroupId),
    /// The account this key is first on, for good, which may be made later than the name is given.
    Key(Vec<u8>),
}

impl fmt::Display for Holder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Vote => f.write_str("the validators' vote"),
            Self::Account(account) => f.write_str(&one_of(&[*account])),
            Self::Accounts(accounts) => f.write_str(&one_of(accounts)),
            Self::Group(group) => write!(f, "an account ownership group {group} lists"),
            Self::Key(_) => f.write_str("the first account its holder's key makes or joins"),
        }
    }
}

const ROLES_THAT_SEND_AS_OTHER_ACCOUNTS: [&str; 1] = [abi::role::CROSSPOND];

pub fn the_votes_alone(roles: &Roles, program: &str) -> bool {
    let fills = |role: &&str| roles.get(role).is_some_and(|filled| filled == program);
    ROLES_THAT_SEND_AS_OTHER_ACCOUNTS.iter().any(fills)
}

const NAMED_BY_CORE: [&str; 14] = [
    abi::role::PROGRAMS,
    abi::role::VALIDATORS,
    abi::role::IDENTITY,
    abi::role::BLOBS,
    abi::role::AWAITS,
    abi::role::EGRESS,
    abi::role::SCHEDULER,
    abi::role::HALO,
    abi::role::ACCESS,
    abi::role::OWNERSHIP,
    abi::role::CROSSPOND,
    abi::role::SESSIONS,
    abi::role::APPROVALS,
    abi::role::FORGE,
];

/// The roles the apps in use find a program by in `Query::Roles`, beside core's: the frame they draw, the
/// network's logo and the languages they colour.
const NAMED_BY_APPS: [&str; 3] = ["sidebar", "profile", "languages"];

/// Whether a role is an office or only a seat (`docs/roles.md`, "Offices and seats"). `is_spoken`: the
/// code of the program that fills it answers there, by the trait or the protocol of the role's name. It
/// is asked only where the role's name doesn't settle it.
pub fn is_office(role: &str, is_spoken: impl FnOnce() -> bool) -> bool {
    let is_named = NAMED_BY_CORE.contains(&role) || NAMED_BY_APPS.contains(&role);
    is_named || is_protocol_role(role) || !is_spoken()
}

pub fn role_bound(roles: &Roles, program: &str) -> bool {
    roles.iter().any(|(_, filled)| filled == program)
}

pub fn no_program(asked: &str, runs: &[Entry]) -> String {
    let last = |id: &str| id.rsplit('/').next().map(str::to_owned);
    let ids = runs.iter().map(|entry| entry.program.as_str());
    let alike: Vec<&str> = ids.filter(|id| last(id) == last(asked)).collect();
    let said = format!("no program named {asked} runs on this network");
    match alike.as_slice() {
        [] => said,
        [one] => format!("{said}, but {one} does"),
        several => format!("{said}, but {} do", several.join(" and ")),
    }
}

pub fn one_of(accounts: &[AccountNumber]) -> String {
    match accounts {
        [account] => format!("account {account}"),
        accounts => {
            let listed: Vec<String> = accounts.iter().map(u64::to_string).collect();
            format!("one of the accounts {}", listed.join(", "))
        }
    }
}

pub fn asked_of_accounts(ctx: &QueryCtx, accounts: &[AccountNumber]) -> String {
    let mut signers = Vec::new();
    let mut nobody = Vec::new();
    for account in accounts {
        match ctx.why_nobody_signs(*account) {
            Ok(Some(why)) => nobody.push(why),
            _ => signers.push(*account),
        }
    }
    match signers.is_empty() {
        true => nobody.join(". "),
        false => ctx.env().ask_to_sign(&one_of(&signers), "this op"),
    }
}

/// For what the validators' vote does too. The accounts' own ask comes last wherever one of them
/// signs, since the last is the one its reader sends on.
pub fn asked_of_accounts_or_the_vote(
    ctx: &QueryCtx,
    accounts: &[AccountNumber],
    by_vote: &str,
) -> String {
    let asked = asked_of_accounts(ctx, accounts);
    let nobody_signs =
        |account: &AccountNumber| matches!(ctx.why_nobody_signs(*account), Ok(Some(_)));
    match accounts.iter().all(nobody_signs) {
        true => format!("{asked}. {by_vote}"),
        false => format!("{by_vote}. {asked}"),
    }
}

pub fn asked_of_the_holder(ctx: &QueryCtx, holder: &Holder) -> String {
    match holder {
        Holder::Account(account) => asked_of_accounts(ctx, &[*account]),
        Holder::Accounts(accounts) => asked_of_accounts(ctx, accounts),
        Holder::Group(_) => ctx.env().ask_to_sign(&holder.to_string(), "this op"),
        Holder::Key(_) => format!("{holder} is not there yet, so nobody signs for it"),
        Holder::Vote => ctx.env().ask_the_voters("this op as their vote"),
    }
}

fn who_may(ctx: &QueryCtx, name: &str, holder: Option<&Holder>, what: &str) -> String {
    let env = ctx.env();
    let program = &env.program;
    let by_vote = env.ask_the_vote();
    match holder {
        None => format!(
            "only an account that holds the name {name} or the validators' vote {what}, and {program} sees nobody who holds it: Programs and Views of programs list the names that run, and a new name is held by the account that sets it first. {by_vote}"
        ),
        Some(Holder::Vote) => {
            format!("only the validators' vote, which holds the name {name}, {what}. {by_vote}")
        }
        Some(key @ Holder::Key(_)) => format!(
            "only the validators' vote {what} for now: the name {name} is for {key}, and there is none yet. {by_vote}"
        ),
        Some(held) => {
            let asks = match held {
                Holder::Account(account) => {
                    asked_of_accounts_or_the_vote(ctx, &[*account], &by_vote)
                }
                Holder::Accounts(accounts) => {
                    asked_of_accounts_or_the_vote(ctx, accounts, &by_vote)
                }
                held => format!("{by_vote}. {}", asked_of_the_holder(ctx, held)),
            };
            format!(
                "only {held}, which holds the name {name}, or the validators' vote {what}. {asks}"
            )
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Change {
    Set(Entry),
    Remove(ProgramId),
    /// A view with no program behind it, listed under its name.
    SetView(View),
    RemoveView(ProgramId),
    SetHook(ProgramId),
    RemoveHook(ProgramId),
    Publish {
        entry: Entry,
        roles: Vec<String>,
    },
    Rename {
        from: ProgramId,
        to: ProgramId,
    },
}

/// What a change does to a program, told apart as a person tells it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Does<'a> {
    Updates,
    Adds,
    Removes,
    RenamesTo(&'a str),
    /// The program then hears of every frame.
    Hooks,
    Unhooks,
}

/// A change by what it does, for whoever tells a person of it: each of these is to be said.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Doing<'a> {
    pub program: &'a str,
    pub does: Does<'a>,
    /// All the roles the program fills from then on, where the change settles that.
    pub fills: Option<&'a [String]>,
    pub code: Option<abi::BlobId>,
}

impl Change {
    /// What the change does to a name that runs code already, or runs none.
    pub fn doing(&self, runs: bool) -> Doing<'_> {
        let brings_code = match runs {
            true => Does::Updates,
            false => Does::Adds,
        };
        let does = match self {
            Change::Set(_) | Change::Publish { .. } | Change::SetView(_) => brings_code,
            Change::Remove(_) | Change::RemoveView(_) => Does::Removes,
            Change::Rename { to, .. } => Does::RenamesTo(to),
            Change::SetHook(_) => Does::Hooks,
            Change::RemoveHook(_) => Does::Unhooks,
        };
        let fills = match self {
            Change::Publish { roles, .. } => Some(roles.as_slice()),
            _ => None,
        };
        Doing {
            program: self.program(),
            does,
            fills: fills.filter(|roles| runs || !roles.is_empty()),
            code: self.code(),
        }
    }

    /// What the change does, in words: `Set`, `Remove`, `Set view`, `Remove view`.
    pub fn verb(&self) -> &'static str {
        match self {
            Change::Set(_) => "Set",
            Change::Remove(_) => "Remove",
            Change::SetView(_) => "Set view",
            Change::RemoveView(_) => "Remove view",
            Change::SetHook(_) => "Set hook",
            Change::RemoveHook(_) => "Remove hook",
            Change::Publish { .. } => "Publish",
            Change::Rename { .. } => "Rename",
        }
    }

    /// The code a set lands; a removal has none.
    pub fn code(&self) -> Option<abi::BlobId> {
        match self {
            Change::Set(entry) | Change::Publish { entry, .. } => Some(entry.code),
            Change::SetView(view) => Some(view.view),
            Change::Remove(_)
            | Change::RemoveView(_)
            | Change::SetHook(_)
            | Change::RemoveHook(_)
            | Change::Rename { .. } => None,
        }
    }

    pub fn program(&self) -> &str {
        match self {
            Change::Set(entry) | Change::Publish { entry, .. } => &entry.program,
            Change::SetView(view) => &view.name,
            Change::Remove(program)
            | Change::RemoveView(program)
            | Change::SetHook(program)
            | Change::RemoveHook(program) => program,
            Change::Rename { from, .. } => from,
        }
    }

    pub fn lands(&self) -> Option<&str> {
        match self {
            Change::Set(entry) | Change::Publish { entry, .. } => Some(&entry.program),
            Change::SetView(view) => Some(&view.name),
            Change::Rename { to, .. } => Some(to),
            Change::Remove(_)
            | Change::RemoveView(_)
            | Change::SetHook(_)
            | Change::RemoveHook(_) => None,
        }
    }

    pub fn names(&self) -> Vec<ProgramId> {
        let named = self.program();
        let lands = self.lands().filter(|lands| *lands != named);
        [Some(named), lands]
            .into_iter()
            .flatten()
            .map(str::to_owned)
            .collect()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Scheduled {
    pub height: u64,
    pub change: Change,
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
        "How a network changes its own apps: what runs here, what changed it last and who did, and how a new or changed app goes in, comes back out or changes hands. Reach for it when somebody asks what runs or since when an app behaves as it does, or wants one made, changed, taken off, shared or put back as it was. It schedules code that is built already: a computer builds it (workspace, compute) and blobs holds it. It does not judge whether new code does what was asked or reads the rows the old one kept, so try it first. Whoever holds a name changes what runs under it, and for what the network was founded with that is the validators' vote, asked with valset Ask. New versions of apps that come from another network are release's, and people add and update apps on the Software page (updates). Read programs for what runs and landed for what changed; its guide has ## Build an app of your own, ## Change an app that runs here and ## Take a change back."
    )]
    #[borsh(use_discriminant = true)]
    #[repr(u8)]
    pub enum Op {
        #[tool_op(ends = at_once, description = "Take back a change that still waits, before it lands. height is the one scheduled answers for it, which it keeps after that block has passed. An account's change is taken back by whoever holds the name, the vote's by the vote alone. One taken back already is done and this writes nothing; one that landed is refused saying so. Refused too, naming it, while another waiting change was made over the code this one brings: take that one back first. A program that runs is taken off by schedule_over_in with remove.", example = crate::examples::cancel)]
        Cancel { height: u64, program: ProgramId } = 1,
        #[tool_op(ends = at_once, description = "Share an app with others or hand it on: holder is who changes, takes off and shares what runs under this name from now on, in place of whoever did. An account, several accounts of which any may (yours among them, to keep it too), an ownership group, the account a key acts as, or the validators' vote. Sent by its holder or the vote. Refused for a name nobody holds, which belongs to the first account that sets it, and for a program that sends as other accounts, which stays the vote's.", example = crate::examples::own)]
        Own { program: ProgramId, holder: Holder },
        #[tool_op(ends = later, description = "schedule_over_in at a height you name, for a change that belongs at that very block and nothing else: nothing happens before it, however far off it is, and a height that has gone by while the op waited for somebody's yes is refused. scheduled.change, expected, who may and how it ends are as there. Several at one height still land or fail each by itself.", example = crate::examples::schedule_over)]
        ScheduleOver {
            scheduled: Scheduled,
            expected: Option<abi::BlobId>,
        },
        #[tool_op(ends = later, description = "Put a program up, change the code of one that runs, rename it or take it off. The change lands blocks after the block that carries this op, at least 60 for an account and 1 for the vote. change is one of: set, a new program or new code for one that runs, which keeps its rows, account and name and runs no init (params stand whole in it, so give back those program answers); remove, after which its rows are gone for good; rename, to a new owner/name with its rows, account and holder; set_view and remove_view, a screen with no program behind it; publish, a program with the roles it fills, set_hook and remove_hook, all three the vote's. expected is the code under the name now, as program answers it, and null where nothing is. If another is there, or waits to be, this is refused wrong_state: somebody else is changing it, so read landed and scheduled before you send it again. Whoever holds the name sends it (owner). A free name is the first account's that sets it, or, under an owner/ somebody holds (namespace), only that holder's. Of a program that fills a role, its holder sets the code and the vote does the rest. Code is refused unless blobs holds it here with the kind program and this network can run it. The very same change waiting already is this one: nothing is written and it ends as that one does. The end comes when the change landed or did not, with why, and landed and unlanded keep it; until then the old code runs.", example = crate::examples::schedule_over_in)]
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
        #[tool_op(ends = at_once, description = "Let an account put new code under every name that runs, whoever holds it, now and later. It is for the program that installs another network's updates by itself, and release's guide has the whole of it under ## Turning updates on. It changes code alone, at least 60 blocks ahead, never params, and adds, takes off, renames and hands on nothing; a name's holder still cancels such a change. First the account itself asks, with may true, then the validators' vote lets it with the same op, refused while the account does not ask and while an account's change to the program that acts as it waits. may false, from that account or the vote, ends both. While it may, only the vote changes the program that acts as it.", example = crate::examples::let_update)]
        LetUpdate { account: AccountNumber, may: bool },
        #[tool_op(ends = later, description = "schedule_over for new code that cannot do its work without the new code of other programs. Send one for each change of the set, all at one height, with the programs it needs in after, empty for one that needs none. It lands in a block after the changes waiting for those programs, whatever heights they wait for, and ends in unlanded where one of them does. Changes that need each other land in one block or not at all, where land_as_one answers true; else each lands or is refused by itself. A program in after with no change waiting is taken to run what is needed. Sent again for a change that waits, the last after stands, and needs answers what waits for what.", example = crate::examples::schedule_after)]
        ScheduleAfter {
            scheduled: Scheduled,
            expected: Option<abi::BlobId>,
            after: Vec<ProgramId>,
        },
        #[tool_op(ends = at_once, description = "Only the validators' vote, asked with valset Ask: several changes judged together, in one vote, all for the block that lies blocks after the one the vote passes in. From that block on they land, one new code a block, so the network goes on meanwhile, and what needs each other in one. Each names its change, the code expected under its name and in after the programs it needs, as schedule_after takes them, which is what an account sends for each. A change that somebody made meanwhile is done already. One whose program runs something else than expected, or that could land neither alone nor beside the others, is left out with each that needs it, and the rest go on. Returns the names left out; unlanded says why for each. Refused whole where a name stands twice, and where changes that would each do alone cannot stand together.", returns = Vec<ProgramId>, example = crate::examples::schedule_together)]
        ScheduleTogether { blocks: u64, changes: Vec<Step> },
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
            Op::ScheduleTogether { changes, .. } => {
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
            Op::ScheduleTogether { changes, .. } => {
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

/// One of the changes `Op::ScheduleTogether` schedules: `expected` is the code the name runs, and
/// `after` the programs whose new code it cannot do its work without.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Step {
    pub change: Change,
    pub expected: Option<abi::BlobId>,
    pub after: Vec<ProgramId>,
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
    #[tool_query(description = "The changes still to land, in height order, a page at a time, each with who scheduled it (null for the vote). One stays here past its height while the validators prepare its code (preparations). One no longer here went live and is in landed, or did not and is in unlanded with why.", example = crate::examples::scheduled)]
    Scheduled { page: PageRequest },
    #[ask(Reply::Program { height: u64, entry: Option<Entry> })]
    #[tool_query(description = "One program that runs now, with its code and params, or null, and the query's height. Read it before you change the program: the code is what your change expects there and what takes it back, and a set gives the params back whole. An id a rename moved away from answers the program under the name it has now. Code that waits for its block or for the validators is not here yet.", example = crate::examples::program)]
    Program(ProgramId),
    #[ask(Reply::Roles(abi::Roles))]
    #[tool_query(description = "Which program fills each office now: a role whose program people trust with more than its own rows. A person confirms what another program's page sends there as them, and an office's own page is trusted to send to the others. A role that programs only ask each other at is a seat, which means no such trust, and filled answers the two together.", example = crate::examples::roles)]
    Roles = 4,
    #[ask(Reply::Hooks(Vec<ProgramId>))]
    #[tool_query(description = "The programs the network tells of every op once it ran, at block height.", example = crate::examples::hooks)]
    Hooks(u64),
    /// What runs and what is listed now: the programs and the view-only
    /// entries at the query's own height, by name, and that height. A change
    /// that waits for nothing lands at its height whether or not an op has run here since.
    #[ask(Reply::Roster { height: u64, programs: Vec<Entry>, views: Vec<View> })]
    #[tool_query(description = "Every program that runs, with its params, and every screen listed with none behind it, in one answer with the query's height. It is long: programs and views answer the same a page at a time, without params.", example = crate::examples::roster)]
    Roster,
    // What each program that runs now was built from, as its code says, and the query's own
    // height.
    #[ask(Reply::Sources { height: u64, programs: Vec<Built> })]
    #[tool_query(description = "What each program that runs was built from, as its code says: a repository's name and a commit, unstamped where it says nothing, or why it did not read. The name is of a repository on the network that built it, which need not be this one: ## Build an app of your own in this guide says where the founding apps' source is read by anyone.", example = crate::examples::sources)]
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
    #[tool_query(description = "The renames that hold at block height, each as the name before and the name now. program follows them by itself.", example = crate::examples::renames)]
    Renames(u64) = 12,
    #[ask(Reply::Sections(PageResponse<Sectioned>))]
    #[tool_query(description = "Where each custom section lies in the code of each running program, a page at a time: its name, and the offset and length of its payload in the code blob's body. For a client that reads sections out of the blob; carried_by answers their bytes. A code that is no module, or did not read, says so.", example = crate::examples::sections)]
    Sections { page: PageRequest },
    #[ask(Reply::Landed(PageResponse<Landed>))]
    #[tool_query(description = "The changes that went live, newest first, a page at a time: what changed under which name, the code it brought and the code it replaced, who scheduled it (null for the vote), when it was scheduled and when it landed, and what its code was built from. Ask it when somebody says an app behaves differently since some day. One that did not go live is in unlanded.", example = crate::examples::landed)]
    Landed { page: PageRequest },
    #[ask(Reply::Namespace { height: u64, holder: Option<Holder> })]
    #[tool_query(description = "Who alone makes new names under this owner/: null while nobody holds it, and then any account may; with the query's height.", example = crate::examples::namespace)]
    Namespace(String),
    #[ask(Reply::Lands(Option<u64>))]
    #[tool_query(description = "The first height at or after height where a scheduled change is due, or null. For the kernel, which reads the roster again there: how a change of yours stands is in scheduled, landed or unlanded.", example = crate::examples::lands)]
    Lands(u64) = 16,
    #[ask(Reply::Unlanded(PageResponse<Unlanded>))]
    #[tool_query(description = "The changes that ended without going live, newest first, a page at a time: what each would have done to which name, the code that name kept, who scheduled it (null for the vote), and why: refused, with the kernel's reason (the code does not load, its init refused, it does not answer for its role), cancelled, and by whom, or overruled by the vote. A refused change changed nothing.", example = crate::examples::unlanded)]
    Unlanded { page: PageRequest },
    #[ask(Reply::MayUpdate(Option<bool>))]
    #[tool_query(description = "Whether the vote lets account put new code under every name that runs (let_update): false while the account asks and was not let, null while it does not ask.", example = crate::examples::may_update)]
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
    #[tool_query(description = "Which waiting changes need the new code of which programs, as whoever scheduled them said (schedule_after), by height, a page at a time.", example = crate::examples::needs)]
    Needs { page: PageRequest } = 28,
    #[ask(Reply::Before(Vec<Option<Before>>))]
    #[tool_query(description = "What takes the last update of each of names back: the code it ran before its last change of code, which this network keeps held, with when that landed; null where nothing is kept, as for a new program and after a change of params, roles or name. undone says that the code named here is one such a set took back already.", example = crate::examples::before)]
    Before { names: Vec<ProgramId> } = 29,
    #[ask(Reply::LandAsOne(bool))]
    #[tool_query(description = "Whether changes that need each other's new code (schedule_after) land in one block or not at all here. False where the network's rules do not know that yet: each then lands or is refused by itself.", example = crate::examples::land_as_one)]
    LandAsOne = 30,
    #[ask(Reply::Filled(Vec<Filled>))]
    #[tool_query(description = "Every role with the program that fills it now, offices and seats alike: a role is a job the kernel or other programs ask for by its name instead of by a program's. Ask it to learn whom a role's op goes to and which roles are still empty; roles answers the offices alone.", example = crate::examples::filled)]
    Filled = 31,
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
}

/// A role and the program that fills it, and whether the role is an office ([`is_office`]).
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Filled {
    pub role: String,
    pub program: ProgramId,
    pub office: bool,
}

pub fn every_role(filled: Vec<Filled>) -> Roles {
    (filled.into_iter())
        .map(|filled| (filled.role, filled.program))
        .collect()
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

/// The code a name ran before its last change of code landed, at that height and time.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Before {
    pub program: ProgramId,
    pub code: abi::BlobId,
    pub height: u64,
    pub time: u64,
    pub undone: bool,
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

// A program that runs, its code, and what that code says it was built from.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Built {
    pub program: ProgramId,
    pub code: abi::BlobId,
    pub source: Provenance,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Provenance {
    // the repository and commit the code's `ducktape.source` section names
    Commit(Source),
    // code with no such section: packed before packers stamped one, or from a checkout with
    // changes git sees
    Unstamped,
    // why the code was not read: its blob is not held here, or its section does not decode
    Unread(String),
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Sectioned {
    pub program: ProgramId,
    pub code: abi::BlobId,
    pub layout: SectionLayout,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum SectionLayout {
    Module(Vec<CodeSection>),
    NoModule,
    Unread(String),
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct CodeSection {
    pub name: String,
    pub offset: u64,
    pub len: u64,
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

pub fn holds(ctx: &QueryCtx, holder: &Holder, account: AccountNumber) -> Result<bool, Error> {
    match holder {
        Holder::Vote => Ok(false),
        Holder::Account(held) => Ok(*held == account),
        Holder::Accounts(held) => Ok(held.contains(&account)),
        Holder::Group(group) => {
            let role = ctx.env().role(abi::role::OWNERSHIP)?.clone();
            let asked = ownership_contract::Query::InGroup {
                group: *group,
                account,
            };
            match ctx.query::<ownership_contract::Query, ownership_contract::Reply>(
                role.clone(),
                &asked,
            )? {
                ownership_contract::Reply::InGroup(listed) => Ok(listed),
                other => Err(unexpected_reply(&role, "InGroup", &other)),
            }
        }
        Holder::Key(_) => Ok(false),
    }
}

pub fn by_the_vote_or_the_names_holder(ctx: &QueryCtx, what: &str) -> Result<(), Error> {
    let name = ctx.env().program.clone();
    by_the_vote_or_the_holder_of(ctx, &name, what)
}

pub fn by_the_vote_or_the_holder_of(ctx: &QueryCtx, name: &str, what: &str) -> Result<(), Error> {
    let env = ctx.env();
    if env.authority().is_ok() {
        return Ok(());
    }
    let account = env.sender.as_ref().and_then(Principal::account);
    let holder = holder_of(ctx, name)?;
    let held = match (&holder, account) {
        (Some(holder), Some(account)) => holds(ctx, holder, account)?,
        _ => false,
    };
    if held {
        return Ok(());
    }
    let refused = who_may(ctx, name, holder.as_ref(), what);
    Err(unauthorized(refused))
}

pub fn holder_of(ctx: &QueryCtx, name: &str) -> Result<Option<Holder>, Error> {
    let programs = ctx.env().role(abi::role::PROGRAMS)?.clone();
    let asked = Query::Owner(name.to_owned());
    match ctx.query::<Query, Reply>(programs.clone(), &asked)? {
        Reply::Owner { holder, .. } => Ok(holder),
        other => Err(unexpected_reply(&programs, "Owner", &other)),
    }
}

pub fn holder_lists(ctx: &QueryCtx, name: &str, account: AccountNumber) -> Result<bool, Error> {
    match holder_of(ctx, name)? {
        Some(holder) => holds(ctx, &holder, account),
        None => Ok(false),
    }
}

pub fn may_set(ctx: &QueryCtx, name: &str, account: AccountNumber) -> Result<bool, Error> {
    if the_votes_alone(&ctx.env().roles, name) {
        return Ok(false);
    }
    Ok(holder_lists(ctx, name, account)? || may_update(ctx, account)?)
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

pub fn before(ctx: &QueryCtx, names: Vec<ProgramId>) -> Result<Vec<Option<Before>>, Error> {
    let programs = ctx.env().role(abi::role::PROGRAMS)?.clone();
    match ctx.query::<Query, Reply>(programs.clone(), &Query::Before { names })? {
        Reply::Before(before) => Ok(before),
        other => Err(unexpected_reply(&programs, "Before", &other)),
    }
}

pub fn land_as_one(ctx: &QueryCtx) -> Result<bool, Error> {
    let programs = ctx.env().role(abi::role::PROGRAMS)?.clone();
    match ctx.query::<Query, Reply>(programs.clone(), &Query::LandAsOne)? {
        Reply::LandAsOne(as_one) => Ok(as_one),
        other => Err(unexpected_reply(&programs, "LandAsOne", &other)),
    }
}

/// Whether the programs role tells a seat from an office ([`is_office`]). A build from before it did
/// answers every role as one, and an app then asks a person about each op sent there.
pub fn tells_seats(ctx: &QueryCtx) -> Result<bool, Error> {
    let programs = ctx.env().role(abi::role::PROGRAMS)?.clone();
    let filled = ctx.query::<Query, Reply>(programs, &Query::Filled);
    Ok(matches!(filled, Ok(Reply::Filled(_))))
}

pub fn may_update(ctx: &QueryCtx, account: AccountNumber) -> Result<bool, Error> {
    let programs = ctx.env().role(abi::role::PROGRAMS)?.clone();
    match ctx.query::<Query, Reply>(programs.clone(), &Query::MayUpdate { account })? {
        Reply::MayUpdate(may) => Ok(may == Some(true)),
        other => Err(unexpected_reply(&programs, "MayUpdate", &other)),
    }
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
        Op::ScheduleTogether { blocks, changes } => {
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
            "ScheduleTogether"
        ]
    );
}

#[test]
fn change_variants_only_append() {
    assert_eq!(
        describe::variants::<Change>(),
        [
            "Set",
            "Remove",
            "SetView",
            "RemoveView",
            "SetHook",
            "RemoveHook",
            "Publish",
            "Rename"
        ]
    );
}
