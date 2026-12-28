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
        "How a network changes its own code. Use it to see which programs run and from which commit (roster, sources), what changed last (landed), what is about to change (scheduled) and why a change never came (unlanded), and to deploy a new program or upgrade one: build its wasm (compute), put it as a blob, then schedule it here with ScheduleOverIn, under the id it was written as (Written answers it for a code you were handed), a name you hold or a free one; a name someone else holds, or a system program, needs their signature or the validators' vote, asked through approvals. The roster of programs and views a network runs, and the changes scheduled to it: by the validators' vote, or by the account that holds a name, at least 60 blocks ahead."
    )]
    #[borsh(use_discriminant = true)]
    #[repr(u8)]
    pub enum Op {
        #[tool_op(ends = at_once, description = "Take back the change scheduled for program at height, before it lands: an account's change by the name's holder, the vote's by the vote. One taken back already is done, and this writes nothing; one that landed is refused saying so. It takes no program off that runs: ScheduleOverIn with a Remove does.", example = crate::examples::cancel)]
        Cancel { height: u64, program: ProgramId } = 1,
        #[tool_op(ends = at_once, description = "Use it to share one app with others or to hand it on: who may change, share or remove the program under that name from now on, in place of its holder until now. An account, several accounts any of which acts as its holder (yours among them, to keep it too), an ownership group, the account a key acts as, or the validators' vote. Its holder or the vote.", example = crate::examples::own)]
        Own { program: ProgramId, holder: Holder },
        #[tool_op(ends = later, description = "Schedule a change for one height you name, for changes that belong at a block, such as several at the same one, which still land or fail each by itself (the updates program's Whole has them scheduled all or none): to put a program up or upgrade it as soon as it may land, send ScheduleOverIn, since nothing happens before the height, however far off it is, and one asked through approvals goes by while the request waits. Refused unless expected names what is under its name both just before its height and once every change already waiting for that name has landed: a code, or null for nothing. The very same change waiting there already, whoever scheduled it, is no refusal: it lands once, at the height it was first given, and this writes nothing (Cancel it first to move it) and ends as that one does. New code lands over that alone: if the change that was to bring it does not land, this one ends in Unlanded too. The change: Set or Remove a program (a Set's code a held blob of kind program, under the id Written answers for it, since the programs that call it ask for that id alone; a Rename after it lands keeps them working), SetView or RemoveView a view with no program behind it, Rename a program or view to a new owner/name id with its state, account, roles, hook and holder; SetHook, RemoveHook and a Publish that declares roles are the validators' vote's: its program then fills exactly the roles listed, taken from whoever filled them, and gives up each one left out. Code lands at its height or, on a network that has new code prepared first, once enough validators signed that they prepared it (Preparations), and until then the old code runs. An account's change lands at least 60 blocks after the block that carries it, only for a name it holds or a free one, which it then holds (a new id is owner/name, never under the kernel's owner kernel/, and no two ids write the same with / as -); of a program that fills a role an account only Sets the code, and only the vote removes, renames or publishes it. A deploy's rollback code is its expected, so two deploys of one program never both land.", example = crate::examples::schedule_over)]
        ScheduleOver {
            scheduled: Scheduled,
            expected: Option<abi::BlobId>,
        },
        #[tool_op(ends = later, description = "Use it to deploy a new program or upgrade one, under a name you hold. A code you were handed goes under the id it was written as: ask Written for it first. expected is the code its name runs now, as Program answers it, for a Rename and a Remove too; leave it out only where nothing runs under that name yet. Changes that are no use without each other go in one request of the approvals program (ask_from, target ops), which schedules all of them or none. Schedule a change as ScheduleOver does, at the block that lies blocks after the one carrying this op, so its height can't go stale while the op waits to land: an account's change needs blocks of at least 60 and is refused naming that floor below it, the vote's at least 1. Its end comes when the change lands, or with why it did not.", example = crate::examples::schedule_over_in)]
        ScheduleOverIn {
            blocks: u64,
            change: Change,
            expected: Option<abi::BlobId>,
        },
        #[tool_op(ends = at_once, description = "Take in every change that has landed by now, so Landed lists it. On a network whose kernel tells programs what it did with each change there is nothing left to take in; on an older one programs books one with the scheduler at the height of each change it schedules. Any account.", example = crate::examples::fold)]
        Fold,
        #[tool_op(ends = at_once, description = "Use it to give a person, a team or an agent the right to make new program names under a namespace. Hand a namespace on: who alone makes a new name under namespace/ (an account, several accounts, an ownership group, the account a key acts as, or the validators' vote), and holds each name it makes there. Its holder or the vote; a namespace nobody holds, the vote alone. It moves no program that runs and shuts out whoever made names there: to share or hand on one app, send Own.", example = crate::examples::own_namespace)]
        OwnNamespace { namespace: String, holder: Holder },
        #[deprecated(
            note = "schedule with ScheduleOverIn and subscribe at the subscriptions role to the name (address_of), where programs announces how each change to it ends, whoever scheduled it"
        )]
        #[tool_op(ends = later, description = "Schedule a change as ScheduleOverIn does and hear how it ends: from a program, whose own op told begins. Once the change lands, is refused by the kernel, is cancelled or is overruled by the vote, programs sends that program told followed by ChangeEnded { height, program, unlanded }, in a run of its own in the block after; a refusal of it is dropped, and Landed and Unlanded keep the answer.", returns = u64)]
        ScheduleTold {
            blocks: u64,
            change: Change,
            expected: Option<abi::BlobId>,
            told: Vec<u8>,
        },
        #[tool_op(ends = at_once, description = "Let account put new code under every name that runs, whoever holds it, now and for each name added later: a Set of a running program or a SetView of a listed view that changes its code alone, at least 60 blocks ahead. It adds, removes, renames and hands on nothing, the name's holder still cancels its change, and a program that sends as other accounts stays the vote's alone. For a program that installs a followed network's updates by itself (release): while account may, only the vote changes the program that acts as it, whoever holds that name, save by such an update. may true sent by account itself asks for it, and by the validators' vote lets it, refused while account does not ask, so a vote that passes late lets nobody in, and while a change an account made to that program waits; may false takes it back: the vote, or account itself, which also ends its asking.", example = crate::examples::let_update)]
        LetUpdate { account: AccountNumber, may: bool },
        #[tool_op(ends = later, description = "Schedule a change as ScheduleOver does whose code cannot do its work without the new code of other programs. It lands in a block after the changes that wait for the programs named in after have landed, whatever heights those wait for; once one of those ends without landing, this one ends in Unlanded too. A change of such a program that is scheduled later, for a later height than this one, counts only if it names this one's program too. A program named in after that has no change waiting is taken to run what this one needs. Changes that need each other, by naming each other or through others, land as one: all in one block, at the latest of their heights, or none of them, and Unlanded then says for each which was refused and why. On a network whose rules do not know that yet they are put in together and each lands or is refused by itself. Send it for each of the changes judged together, all at one height, as the Software page and release do, with an empty after for one judged to need none; sent again for a change that waits, the last after stands. Of a change scheduled by another op nobody said what it needs, so its turn is read from its code, after the changes due with it that bring a program or a role the code requires, and it still lands where one of those does not. On a kernel older than the one that tells programs what landed, every change that is due lands at once and after orders nothing. Needs lists what waits for what.", example = crate::examples::schedule_after)]
        ScheduleAfter {
            scheduled: Scheduled,
            expected: Option<abi::BlobId>,
            after: Vec<ProgramId>,
        },
        #[tool_op(ends = at_once, description = "Schedule several changes that were judged together, all for the block that lies blocks after the one carrying this op, each as ScheduleAfter does: over the code expected, and behind the changes of the programs named in after, or as one with those that need it too. The one op of a vote for several updates, whose height can't go stale while votes come in: only the validators' vote sends it, as a Role op for programs, and an account sends ScheduleAfter for each change, which refuses what it cannot take. A change whose program no longer runs expected, or that would be refused on its own, is left out, and so is each that names a change left out in after; the rest are scheduled. Returns the names left out, and Unlanded says why for each; nothing of theirs was scheduled, so no change of theirs is announced as ended. Refused where a name is changed twice, where a change lands after itself, and where changes that would each be taken alone cannot stand together. Subscribe to a name (address_of) to hear how its change ends.", returns = Vec<ProgramId>, example = crate::examples::schedule_together)]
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
    #[tool_query(description = "The programs that run at block height, each with its code and params: 0 is genesis, not now.", example = crate::examples::at)]
    At(u64),
    // The changes still to land, in height order: those above the query's own height, and any at or
    // below it that the kernel said it takes in at a later block.
    #[ask(Reply::Scheduled(PageResponse<Pending>))]
    #[tool_query(description = "The changes still to land, in height order, each with the account that scheduled it (null for the vote), a page at a time. One no longer here went live and is in Landed, or did not and is in Unlanded with why.", example = crate::examples::scheduled)]
    Scheduled { page: PageRequest },
    #[ask(Reply::Program { height: u64, entry: Option<Entry> })]
    #[tool_query(description = "One program that runs now, with its code and params, or null: code that is due and still waits for the validators to prepare it is not it yet (Preparations); an id a rename moved away from answers the program under the id it runs as now; and the query's height.", example = crate::examples::program)]
    Program(ProgramId),
    #[ask(Reply::Roles(abi::Roles))]
    #[tool_query(description = "Which program fills each role now.", example = crate::examples::roles)]
    Roles = 4,
    #[ask(Reply::Hooks(Vec<ProgramId>))]
    #[tool_query(description = "The hooks at block height.", example = crate::examples::hooks)]
    Hooks(u64),
    /// What runs and what is listed now: the programs and the view-only
    /// entries at the query's own height, by name, and that height. A change
    /// that waits for nothing lands at its height whether or not an op has run here since.
    #[ask(Reply::Roster { height: u64, programs: Vec<Entry>, views: Vec<View> })]
    #[tool_query(description = "Every program that runs and every view-only entry now, by name, with the query's height, and nothing of what changed or will: Landed says what changed last and by whom, Scheduled every change still to land.", example = crate::examples::roster)]
    Roster,
    // What each program that runs now was built from, as its code says, and the query's own
    // height.
    #[ask(Reply::Sources { height: u64, programs: Vec<Built> })]
    #[tool_query(description = "What each program that runs now was built from, as its code's ducktape.source section says: a repository and commit, Unstamped, or why it did not read.", example = crate::examples::sources)]
    Sources,
    // Who holds a name at the query's own height: its record, else the vote for a name that runs,
    // is listed or has a change waiting, else none (free: an account's first set claims it).
    #[ask(Reply::Owner { height: u64, holder: Option<Holder> })]
    #[tool_query(description = "Who holds a name, and so deploys under it: an account, several accounts, an ownership group, the account a key acts as or the validators' vote. The op Own changes it, naming everyone who is to hold it; a policy in ownership does not. Null while it is free, and then the first account to set it holds it, or under a held namespace (Namespace) only that namespace's holder sets it and holds it. A name kept from the reader by a read list also answers null, as a free one does.", example = crate::examples::owner)]
    Owner(ProgramId),
    // The programs that run at block `at_height`, as the kernel's `At` answers: 0 is genesis, not
    // now. `Roster` answers at the query's own height.
    // The view-only entries listed at block `at_height`, by name.
    #[ask(Reply::Views(Vec<View>))]
    #[tool_query(description = "The view-only entries listed at block at_height, by name.", example = crate::examples::views_at)]
    ViewsAt { at_height: u64 } = 10,
    // The hooks at block `at_height`, as the kernel's `Hooks` answers.
    #[ask(Reply::Renames(Vec<(ProgramId, ProgramId)>))]
    #[tool_query(description = "The renames that hold at block height: each (from, to) landed by then whose new id the roster lists there and whose old id it does not. The kernel renames by it. A program that reads one id asks Program, which answers the row its program runs under now.", example = crate::examples::renames)]
    Renames(u64) = 12,
    #[ask(Reply::Sections(PageResponse<Sectioned>))]
    #[tool_query(description = "A bounded, resumable page of running programs and where each custom section lies in their code: its name, and the offset and length of its payload in the code blob's body, so a reader asks for the sections it needs (a view, a notifier) and none of the rest. Module with its sections, NoModule for code that is no module or does not parse, or Unread with why.", example = crate::examples::sections)]
    Sections { page: PageRequest },
    #[ask(Reply::Landed(PageResponse<Landed>))]
    #[tool_query(description = "The changes that have landed, newest first, a page at a time: each one's height, the time of the block that took it in, what it did to which name, the code it put and the code it replaced, who scheduled it (null for the vote) and in which block, and what its code says it was built from. Only what the kernel put into effect is here: one it refused, or that was cancelled, is in Unlanded.", example = crate::examples::landed)]
    Landed { page: PageRequest },
    #[ask(Reply::Namespace { height: u64, holder: Option<Holder> })]
    #[tool_query(description = "Who holds a namespace (the owner part of an owner/name id), and so alone makes new names under it: null while nobody does, and then any account makes one; with the query's height.", example = crate::examples::namespace)]
    Namespace(String),
    #[ask(Reply::Lands(Option<u64>))]
    #[tool_query(description = "The first height at or after height where a scheduled change lands, or null while none waits there. A change behind another of its program can come to its turn past its own height, and until the kernel has asked for it this answers height itself. The kernel takes up by itself what it told is waiting. The kernel reads the roster again at that height, or sooner once a block writes what its last read read.", example = crate::examples::lands)]
    Lands(u64) = 16,
    #[ask(Reply::Unlanded(PageResponse<Unlanded>))]
    #[tool_query(description = "The changes that ended without landing, newest first, a page at a time: each one's height, the block it ended in, what it would have done to which name, the code that name kept, who scheduled it (null for the vote) and why it did not land: Refused with the kernel's reason (its code does not load, does not answer for its role, its init refused, ...), Cancelled and by whom (null for the vote), or Overruled by the vote. Did my deploy work: it is in Landed or here.", example = crate::examples::unlanded)]
    Unlanded { page: PageRequest },
    #[ask(Reply::MayUpdate(Option<bool>))]
    #[tool_query(description = "Whether the vote lets account put new code under every name that runs, whoever holds it (LetUpdate): false while account asks and the vote has not let it, null while account does not ask.", example = crate::examples::may_update)]
    MayUpdate { account: AccountNumber } = 18,
    // The kernel counts the validators it seated for the epoch, which an op since may have changed.
    #[ask(Reply::Preparations { needed: u64, page: PageResponse<Preparation> })]
    #[tool_query(description = "Which new code the validators have yet to prepare, in the order it was asked for, a page at a time: each waiting change that brings code, with its program, the height it is due at, who scheduled it (null for the vote) and the node keys of the validators seated now that signed they finished preparing that code; needed, how many of them must. A change whose height has come lands in the block after the last signature it needs, and until then the old code runs. A code nobody signs is not ready, or no node can prepare it within the memory valset's PreparationMemory answers.", example = crate::examples::preparations)]
    Preparations { page: PageRequest } = 19,
    #[ask(Reply::Standing(Vec<Standing>))]
    #[tool_query(description = "Use it to learn what runs under a few names, now or at a height to come, without reading the whole roster. For each of names, in order: every id it runs or ran by (the one it runs by first), the program and the view under it at block at_height as At and ViewsAt answer them, null for none, and the changes to it still to land, as Scheduled answers them.", example = crate::examples::standing)]
    Standing {
        names: Vec<ProgramId>,
        at_height: u64,
    } = 20,
    #[ask(Reply::Running(PageRows<Running>))]
    #[tool_query(description = "The programs that run now, by id, a page at a time: each one's code, without its params, which Program answers one by one.", example = crate::examples::programs)]
    Programs { page: PageRequest } = 21,
    #[ask(Reply::ListedViews(PageRows<View>))]
    #[tool_query(description = "The view-only entries listed now, by name, a page at a time.", example = crate::examples::views)]
    Views { page: PageRequest } = 22,
    #[ask(Reply::Carried(PageRows<Carried>))]
    #[tool_query(description = "The programs that run now, by id, a page at a time, each with one custom section of its code, read without the rest of the code: ducktape.tools says what a program is for and each op and query it takes.", example = crate::examples::carried)]
    Carried { section: String, page: PageRequest } = 23,
    #[ask(Reply::CarriedBy(Option<Vec<Section>>))]
    #[tool_query(description = "The custom sections named in sections, in their order, out of the code program runs now, read without the rest of it; null for no such program. A rename is followed.", example = crate::examples::carried_by)]
    CarriedBy {
        program: ProgramId,
        sections: Vec<String>,
    } = 24,
    #[ask(Reply::Written(Open<Written>))]
    #[tool_query(description = "Ask it before you put up a code you were handed: what the code, a blob of kind program held here, says of itself, whether it runs or not. id is the program id it was written as: the programs that call it ask for that id alone, so put it up under that one (the app finds it under any, for its screen and for every other); null for a code that does not say, as one packed before December 2026. programs and roles are the ids that must run and the roles that must be filled here for it to work. Refused for a code not held here.", example = crate::examples::written)]
    Written { code: abi::BlobId } = 25,
    #[ask(Reply::LinkPreviews(::store::labels::Labels))]
    #[tool_query(description = "Labels of programs links, sorted and deduplicated, a page at a time: a link [program, followed by each part of a program's or a view's name] reads as that name without its owner, rank of ducktape-industries/rank, after a rename as the name it runs under now, and still once it was removed; null for a name nobody holds, one a read list keeps from the reader, or a path that names none. An omitted limit returns one reference; resume the same paths with next.", example = crate::examples::link_previews)]
    LinkPreviews(::store::labels::LinkPreviews) = 26,
    #[ask(Reply::LinkEnds(::store::ends::Endings))]
    #[tool_query(description = "What ends a wait at each of the link paths given, for whoever is about to wait there, a page at a time: program/<name> always Comes, as the next change scheduled to that name lands, is refused or is cancelled. Null for a path where nothing ends a wait. An omitted limit answers one path.", example = crate::examples::link_ends)]
    LinkEnds(::store::ends::LinkEnds) = 27,
    #[ask(Reply::Needs(PageResponse<Needs>))]
    #[tool_query(description = "The waiting changes whose scheduler said what each needs (ScheduleAfter), by height, a page at a time, each with the programs whose new code it needs, none where it was judged to need none. It lands after their changes, or as one with those that need it too.", example = crate::examples::needs)]
    Needs { page: PageRequest } = 28,
    #[ask(Reply::Before(Vec<Option<Before>>))]
    #[tool_query(description = "For each of names, in order: the code that program or view ran before its last change of code, which the network keeps so a Set of it takes that change back; null where nothing is kept. undone: it is the code such a Set took back, so nothing offers it again.", example = crate::examples::before)]
    Before { names: Vec<ProgramId> } = 29,
    #[ask(Reply::LandAsOne(bool))]
    #[tool_query(description = "Whether changes that need each other's new code (ScheduleAfter) land as one now, all in one block or none of them. False while the rules of the network do not know that: each then lands or is refused by itself.", example = crate::examples::land_as_one)]
    LandAsOne = 30,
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
pub enum Section {
    Read(Vec<u8>),
    Absent,
    Unread(String),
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
            let mut fields = Vec::new();
            for step in changes {
                let when = field("in", Value::Text(format!("{blocks} blocks")));
                fields.extend(change_fields(&step.change, when).1);
                fields.push(field("expected", expected_value(step.expected)));
                let after = step.after.iter().cloned().map(Value::Program);
                fields.extend(after.map(|program| field("after", program)));
            }
            let title = format!("Schedule {} changes together", changes.len());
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
        Holder::Vote => Value::text("the validators' vote"),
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
