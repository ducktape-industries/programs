//! Who may write a path, set as one act: its guard here, the list as a policy of its owner's at
//! ownership, and the same list at the program in the access role where one is, which gates files too.
//! ownership judges the frame that carries the op as files, which it cannot see past, so files says
//! first whether whoever sends it is the path's owner.
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, Reply, invalid, unauthorized};
use abi::role::OWNERSHIP;
use files_contract::tool::{Parties, SetListArgs, ToolOp, Who, WriteList};
use identity_contract::{AsksAccount as _, CallsAccount as _, name_and_number};
use ownership_contract::absent::takes_out_nobody;
use ownership_contract::{Party, Policy, PolicyId, Writers};
use serde_json::{Value, json};
use store::PageRequest;
use tool_answers::LISTED;

use crate::paths::{change_path, join};
use crate::{Op, Ownership, PROGRAM, guard_key, guards};

pub(super) const READ_BY: &str = "everyone on this network, whoever may write it";

const EVERYONE_READS: &str = "nothing was written: every file here is read by everyone on this network, and so is what you would put in a page, a task or a message instead, so nothing you write here is kept from anybody. Say so to whoever asked, and do not write the words down anywhere. What only some may read, a person puts in a folder they seal themselves, on their own device: in Files, Seal folder on an empty one";

pub(super) fn set(ctx: &ExecCtx, by: AccountNumber, args: SetListArgs) -> Result<Value, Error> {
    let SetListArgs {
        path,
        write,
        add,
        remove,
    } = args;
    let path = join(&change_path(&path)?);
    match (write, add, remove) {
        (Some(list), None, None) => {
            let write = writers(list)?;
            let answer = beside_lists_beneath(ctx, &path, "set")?;
            replace(ctx, by, &path, write)?;
            Ok(answer)
        }
        (None, None, None) => {
            let answer = beside_lists_beneath(ctx, &path, "cleared")?;
            clear(ctx, by, &path)?;
            Ok(answer)
        }
        (None, add, remove) => {
            let (add, remove) = (add.unwrap_or_default(), remove.unwrap_or_default());
            change(ctx, by, &path, parties(add), parties(remove))
        }
        (Some(_), ..) => Err(invalid(
            "`write` says the whole list, `add` and `remove` change the one that stands: one or the other",
        )),
    }
}

fn writers(list: WriteList) -> Result<Writers, Error> {
    let WriteList {
        who,
        accounts,
        programs,
        groups,
    } = list;
    match who {
        Who::OwnerWritesEveryoneReads => Ok(Writers::Owner),
        Who::ListedWriteEveryoneReads => Ok(Writers::Listed(parties(Parties {
            accounts,
            programs,
            groups,
        }))),
        Who::EveryoneWrites => Ok(Writers::Anyone),
        Who::Private => Err(invalid(EVERYONE_READS)),
    }
}

fn parties(said: Parties) -> Vec<Party> {
    let accounts = said.accounts.unwrap_or_default().into_iter();
    let programs = said.programs.unwrap_or_default().into_iter();
    let groups = said.groups.unwrap_or_default().into_iter();
    accounts
        .map(Party::Account)
        .chain(programs.map(Party::Program))
        .chain(groups.map(Party::Group))
        .collect()
}

/// The policy that says who writes `path` where it keeps a guard of its own.
fn kept(ctx: &QueryCtx, path: &str) -> Result<Option<Policy>, Error> {
    if guards::guarded(ctx, path)?.as_deref() != Some(path) {
        return Ok(None);
    }
    let role = ctx.env().role(OWNERSHIP)?.clone();
    let governs = ownership_contract::Query::Effective {
        program: PROGRAM.into(),
        key: guard_key(path),
    };
    match ctx.query(&role, &governs)? {
        ownership_contract::Reply::Policy(policy) => Ok(policy),
        other => Err(::program::unexpected_reply(&role, "Effective", &other)),
    }
}

/// Whose word alone sets who writes `path`; none where nothing is there yet.
fn owner_of(ctx: &QueryCtx, path: &str) -> Result<Option<Party>, Error> {
    if let Some(policy) = kept(ctx, path)? {
        return Ok(Some(policy.owner));
    }
    Ok(guards::owner(ctx, path)?.map(|owner| match owner {
        ::program::Party::Account(number) => Party::Account(number),
        ::program::Party::Program(program) => Party::Program(program),
    }))
}

fn owns(ctx: &QueryCtx, by: AccountNumber, owner: &Party) -> Result<bool, Error> {
    match owner {
        Party::Account(number) => Ok(*number == by),
        Party::Group(group) => {
            let role = ctx.env().role(OWNERSHIP)?.clone();
            let asked = ownership_contract::Query::InGroup {
                group: *group,
                account: by,
            };
            match ctx.query(&role, &asked)? {
                ownership_contract::Reply::InGroup(is_in) => Ok(is_in),
                other => Err(::program::unexpected_reply(&role, "InGroup", &other)),
            }
        }
        Party::Program(_) | Party::Vote => Ok(false),
    }
}

fn only_its_owner(
    ctx: &QueryCtx,
    by: AccountNumber,
    path: &str,
    owner: &Party,
) -> Result<(), Error> {
    if owns(ctx, by, owner)? {
        return Ok(());
    }
    let next = match owner {
        Party::Account(number) => ctx.ask_account_to_sign(*number, "this op")?,
        other => format!("Only {other} sets it"),
    };
    Err(unauthorized(format!(
        "{path} is {owner}'s, and its owner alone sets who may write it. Its list stands as it was. {next}"
    )))
}

/// The list a write sets beside what it writes, refused before anything is written where it is not
/// the writer's to set: what they may write is one thing and the list another, which its owner signs.
pub(super) fn beside_a_write(
    ctx: &QueryCtx,
    by: AccountNumber,
    path: &str,
    list: WriteList,
) -> Result<Writers, Error> {
    let write = writers(list.clone())?;
    let path = join(&change_path(path)?);
    let Some(owner) = owner_of(ctx, &path)? else {
        return Ok(write);
    };
    if owns(ctx, by, &owner)? {
        return Ok(write);
    }
    let next = match &owner {
        Party::Account(number) => match ctx.why_nobody_signs(*number)? {
            Some(nobody) => nobody,
            None => {
                let alone = Op::Tool(ToolOp::SetList(SetListArgs {
                    path: path.clone(),
                    write: Some(list),
                    add: None,
                    remove: None,
                }));
                let signer = name_and_number(&ctx.called(*number)?, *number);
                (ctx.env()).ask_to_sign_instead(&signer, &[abi::encode(&alone)])
            }
        },
        other => format!("Only {other} sets it"),
    };
    Err(unauthorized(format!(
        "{path} is {owner}'s, and its owner alone sets who may write it, so nothing was written. Write it without `write`, and have the list set apart. {next}"
    )))
}

pub(super) fn replace(
    ctx: &ExecCtx,
    by: AccountNumber,
    path: &str,
    write: Writers,
) -> Result<(), Error> {
    let path = join(&change_path(path)?);
    let owner = match kept(ctx, &path)? {
        Some(policy) => {
            only_its_owner(ctx, by, &path, &policy.owner)?;
            policy.owner
        }
        None => {
            guards::guard(ctx, path.clone())?;
            Party::Account(by)
        }
    };
    keep(ctx, path, &owner, write)
}

fn clear(ctx: &ExecCtx, by: AccountNumber, path: &str) -> Result<(), Error> {
    let owner = owner_of(ctx, path)?.ok_or_else(|| guards::nothing_owns(path))?;
    only_its_owner(ctx, by, path, &owner)?;
    crate::sealed::unguarded(ctx, path)?;
    guards::unguard(ctx, path.to_owned())?;
    at_the_access_role(ctx, path.to_owned(), None);
    Ok(())
}

fn change(
    ctx: &ExecCtx,
    by: AccountNumber,
    path: &str,
    come: Vec<Party>,
    gone: Vec<Party>,
) -> Result<Value, Error> {
    let Some(Policy { owner, write, .. }) = kept(ctx, path)? else {
        return Err(invalid(format!(
            "{path} has no write list of its own to change: give `write` to set one"
        )));
    };
    let mut answer = beside_lists_beneath(ctx, path, "changed")?;
    let missing = write.missing(&gone);
    if !missing.is_empty() {
        let list = format!("the write list of {path}");
        let why = takes_out_nobody(ctx, &list, &write, &missing)?;
        if !owns(ctx, by, &owner)? {
            return Err(invalid(format!("{why}. Nobody was asked to sign it")));
        }
        answer["not_listed"] = json!(why);
    }
    only_its_owner(ctx, by, path, &owner)?;
    let write = write.amended_for_item(&come, &gone);
    keep(ctx, path.to_owned(), &owner, write)?;
    Ok(answer)
}

// Both programs hear it once this run ends, since only then the guard it may have made is on record;
// a refusal of either refuses the whole act.
fn keep(ctx: &ExecCtx, path: String, owner: &Party, write: Writers) -> Result<(), Error> {
    let everywhere = ::program::access_checker(&ctx.env().roles).is_some();
    if everywhere {
        at_the_access_role(ctx, path.clone(), Some(in_access(owner, &write)?));
    }
    let set = ownership_contract::Op::SetItem {
        program: PROGRAM.into(),
        key: guard_key(&path),
        name: path,
        like: policy_with(ctx, owner, &write)?,
        write,
    };
    let role = ctx.env().role(OWNERSHIP)?.clone();
    ctx.emit(role, &set, Reply::None);
    Ok(())
}

fn at_the_access_role(ctx: &ExecCtx, key: String, list: Option<Ownership>) {
    let Some(checker) = ::program::access_checker(&ctx.env().roles).cloned() else {
        return;
    };
    let set = access_contract::Op::Set {
        program: PROGRAM.into(),
        key,
        list,
    };
    ctx.emit(checker, &set, Reply::None);
}

// The list as the access role takes it. A program that sets one names the owner in it, since the
// role adds an owner only to a list an owner sends.
fn in_access(owner: &Party, write: &Writers) -> Result<Ownership, Error> {
    let listed = match write {
        Writers::Anyone => return Ok(Ownership::Anyone),
        Writers::Owner => [].as_slice(),
        Writers::Listed(listed) => listed.as_slice(),
    };
    let named = |party: &Party| match party {
        Party::Account(number) => Ok(::program::Party::Account(*number)),
        Party::Program(program) => Ok(::program::Party::Program(program.clone())),
        Party::Group(_) | Party::Vote => Err(invalid(format!(
            "the program filling this network's access role gates files too and takes no {party}: name its members as accounts instead (ownership Group answers them)"
        ))),
    };
    let parties = std::iter::once(owner).chain(listed).map(named);
    Ok(Ownership::Listed(parties.collect::<Result<_, _>>()?))
}

// a policy of the owner's that says this already, so that paths with one list share one policy
fn policy_with(ctx: &QueryCtx, owner: &Party, write: &Writers) -> Result<Option<PolicyId>, Error> {
    let role = ctx.env().role(OWNERSHIP)?.clone();
    let mut page = PageRequest::every();
    loop {
        let asked = ownership_contract::Query::Policies {
            owner: owner.clone(),
            page,
        };
        let policies = match ctx.query(&role, &asked)? {
            ownership_contract::Reply::Policies(policies) => policies,
            other => return Err(::program::unexpected_reply(&role, "Policies", &other)),
        };
        let same = |policy: &&Policy| {
            policy.write.lets_the_same(write) && !policy.retired && policy.switched_to.is_none()
        };
        if let Some(policy) = policies.items.iter().find(same) {
            return Ok(Some(policy.id));
        }
        let Some(after) = policies.next else {
            return Ok(None);
        };
        page = PageRequest {
            after: Some(after),
            ..PageRequest::every()
        };
    }
}

/// The folder `path` lies in, where whoever wrote it may close it and nobody has: a list on what it
/// holds leaves it open to everyone.
pub(super) fn folder_left_open(
    ctx: &QueryCtx,
    by: AccountNumber,
    path: &str,
) -> Result<Option<String>, Error> {
    let Some((folder, _)) = path.rsplit_once('/').filter(|(above, _)| !above.is_empty()) else {
        return Ok(None);
    };
    if guards::guarded(ctx, folder)?.is_some() {
        return Ok(None);
    }
    let is_theirs = guards::owner(ctx, folder)? == Some(::program::Party::Account(by));
    Ok(is_theirs.then(|| folder.to_owned()))
}

fn beside_lists_beneath(ctx: &QueryCtx, path: &str, done: &str) -> Result<Value, Error> {
    let beneath = guards::beneath(ctx, path, &PageRequest::first(LISTED))?;
    let mut answer = json!({ "write": done, "read_by": READ_BY });
    if !beneath.items.is_empty() {
        answer["unchanged"] = json!({
            "paths": beneath.items,
            "more": beneath.next.is_some(),
            "why": "each keeps a write list of its own, so who may write it is as before: change that one too, or take it away for this one to decide there",
        });
    }
    Ok(answer)
}

/// Who may write, as a request shows it to the person asked to sign it.
pub(super) fn fields_of(
    write: Option<&WriteList>,
    add: Option<&Parties>,
    remove: Option<&Parties>,
) -> Vec<describe::Field> {
    use describe::{Value, field};
    let named = |said: &Parties| {
        let named = parties(said.clone()).into_iter().map(|party| match party {
            Party::Account(number) => Value::Account(number),
            Party::Program(program) => Value::Program(program),
            other => Value::text(other.to_string()),
        });
        Value::List(named.collect())
    };
    let whole = write.map(|list| {
        let who = match list.who {
            Who::OwnerWritesEveryoneReads | Who::Private => Value::text("its owner alone"),
            Who::ListedWriteEveryoneReads => named(&Parties {
                accounts: list.accounts.clone(),
                programs: list.programs.clone(),
                groups: list.groups.clone(),
            }),
            Who::EveryoneWrites => Value::text("anyone"),
        };
        field("may write beside its owner", who)
    });
    let come = add.map(|come| field("lets in", named(come)));
    let gone = remove.map(|gone| field("takes off", named(gone)));
    [whole, come, gone].into_iter().flatten().collect()
}
