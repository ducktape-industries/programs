//! Acting as a person who let one do so. A person entrusts ops, each by its name in the program that
//! has it, to an account or to whoever owns the network. That account then has identity send such an
//! op as the person (`ActFor`), and a program that does an op of its own for the person asks first
//! (`UseEntrusted`). Either is written down, as is what somebody asked who needn't ask (`agreed`), so the
//! program an op reaches (`SentBy`) and a screen that shows it later (`HadSent`) learn here who had it
//! sent. No op of identity's own is ever entrusted, so
//! what an account is, its keys and these rights stay the person's.
use ::program::schema::Types as _;
use ::program::{
    Call, Ctx, Error, ExecCtx, QueryCtx, invalid, not_found, schema, unauthorized, wrong_state,
};
use abi::ProgramId;
use abi::open::Open;
use awaits_contract::{AwaitedCall, BringTo, Ends as _};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use borsh_json::{Interface, spelled, variant};
use ownership_contract::network_owners;
use store::{Item, Map, Set};

use crate::agreed::{AGREED, agreed};
use crate::refusals::{called, sent_by};
use crate::rules::{NAMES, account, acting, last_manager_of, may_act};
use crate::{
    AccountNumber, Being, DoneFor, Entrusted, Holder, NamedOp, PageRequest, PageResponse, SentAt,
};

/// What a person entrusts: whose it is, to whom (nobody named for whoever owns the network), and the
/// op, its program by the id its rows are kept under.
type Right = (AccountNumber, Option<AccountNumber>, ProgramId, String);

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Kept {
    since: u64,
    /// Who decides what the agent entrusted does, whom the person read as they signed. Under another one
    /// the right doesn't count.
    managed_by: Option<AccountNumber>,
}

pub(crate) const ENTRUSTED: Map<Right, Kept> = Map::new("entrusted/");
pub(crate) const ENTRUSTED_TO: Set<(Option<AccountNumber>, AccountNumber, ProgramId, String)> =
    Set::new("entrusted-to/");
/// An act by the person it was done as and a number that goes down, so the newest comes first.
type Act = (AccountNumber, u64);

pub(crate) const DONE: Map<Act, DoneFor> = Map::new("done-for/");
pub(crate) const DONE_AT: Set<(AccountNumber, ProgramId, u64, u64)> = Set::new("done-for-at/");
/// The act a call the kernel numbers carries.
pub(crate) const CARRIED: Map<u64, Act> = Map::new("done-for-by-call/");
pub(crate) const ACTS: Item<u64> = Item::new("acts-done-for");

fn key_of(to: Holder) -> Option<AccountNumber> {
    match to {
        Holder::Account(number) => Some(number),
        Holder::Owners => None,
    }
}

fn holder_of(key: Option<AccountNumber>) -> Holder {
    key.map_or(Holder::Owners, Holder::Account)
}

pub(crate) fn entrust(
    ctx: &ExecCtx,
    to: Holder,
    managed_by: Option<AccountNumber>,
    ops: Vec<NamedOp>,
) -> Result<(), Error> {
    let me = a_person_signs(ctx)?;
    let manages_it = whoever_manages(ctx, me, to)?;
    if managed_by != manages_it {
        let who = match manages_it {
            Some(itself) if to == Holder::Account(itself) => {
                let itself = called(ctx, itself)?;
                format!("{itself} manages itself, so managed_by is its own number")
            }
            Some(manager) => format!("{} manages it", called(ctx, manager)?),
            None => "nobody manages it, so managed_by is null".to_owned(),
        };
        return Err(invalid(format!(
            "managed_by names who manages the one entrusted, for the person who signs to read: {who}"
        )));
    }
    if ops.is_empty() {
        return Err(invalid(
            "ops names nothing to entrust: give each program and the name of its op",
        ));
    }
    let since = ctx.env().time;
    for NamedOp { program, op } in ops {
        has(ctx, &program, &op)?;
        let program = NAMES.stored(ctx, &program)?;
        let kept = Kept { since, managed_by };
        ENTRUSTED_TO.insert(ctx, &(key_of(to), me, program.clone(), op.clone()));
        ENTRUSTED.put(ctx, &(me, key_of(to), program, op), &kept);
    }
    Ok(())
}

/// The person who signs this with their own key; refused for anyone else.
pub(crate) fn a_person_signs(ctx: &ExecCtx) -> Result<AccountNumber, Error> {
    let me = acting(ctx)?;
    ctx.env().signer()?;
    match is_a_person(ctx, me)? {
        true => Ok(me),
        false => Err(unauthorized(
            "only a person sends this, for themselves and by their own key: ask them to, from their app",
        )),
    }
}

/// Who decides what the one named does, where it is an agent; refused for one that can hold no right.
pub(crate) fn whoever_manages(
    ctx: &QueryCtx,
    me: AccountNumber,
    to: Holder,
) -> Result<Option<AccountNumber>, Error> {
    let number = match to {
        Holder::Account(number) if number == me => {
            return Err(invalid(
                "this is your own account, which acts as you already",
            ));
        }
        Holder::Account(number) => number,
        Holder::Owners if network_owners(ctx)?.is_some() => return Ok(None),
        Holder::Owners => {
            return Err(wrong_state(
                "this network names nobody who owns it: entrust the ops to an account instead",
            ));
        }
    };
    let answers_for_itself = is_a_person(ctx, number)?;
    let manager = manager_of(ctx, number)?;
    if !answers_for_itself && manager.is_none() {
        return Err(invalid(format!(
            "{} is neither a person nor an agent of this network, and only one of those can be entrusted with an op",
            called(ctx, number)?
        )));
    }
    Ok(manager)
}

fn is_a_person(ctx: &QueryCtx, number: AccountNumber) -> Result<bool, Error> {
    let being = account(ctx, number)?.kind().being();
    Ok(matches!(being, Some(Being::Person)))
}

/// Who decides what an agent does: the last one up, manager by manager, which is the agent itself where
/// it manages itself. Nobody for a person.
pub(crate) fn manager_of(
    ctx: &QueryCtx,
    number: AccountNumber,
) -> Result<Option<AccountNumber>, Error> {
    match account(ctx, number)?.kind().being() {
        Some(Being::Agent { .. }) => last_manager_of(ctx, number).map(Some),
        _ => Ok(None),
    }
}

fn has(ctx: &QueryCtx, program: &str, op: &str) -> Result<(), Error> {
    not_identitys(ctx, program)?;
    let names = names_of(&interface(ctx, program)?);
    if names.iter().any(|name| name == op) {
        return Ok(());
    }
    Err(invalid(format!(
        "{program} has no op {op}. Its ops are {}",
        names.join(", ")
    )))
}

fn not_identitys(ctx: &QueryCtx, program: &str) -> Result<(), Error> {
    if !ctx.same_program(program, &ctx.env().program)? {
        return Ok(());
    }
    Err(unauthorized(format!(
        "no op of {program} is done for a person by anyone else: their keys, their agents and what they entrust stay theirs"
    )))
}

fn interface(ctx: &QueryCtx, program: &str) -> Result<Interface, Error> {
    if ctx.code_of(program)?.is_none() {
        return Err(not_found(format!(
            "no program named {program} runs on this network"
        )));
    }
    let written = ctx.schema_of(program)?;
    written
        .and_then(|written| Interface::read(&written).ok())
        .ok_or_else(|| {
            wrong_state(format!(
                "the code {program} runs names none of its ops, so none can be told from another"
            ))
        })
}

/// A program's own ops by name. What it takes by a trait is none: one name would stand for all of it.
fn names_of(interface: &Interface) -> Vec<String> {
    let ops = interface.schema.get_definition(&interface.op);
    let Some(borsh::schema::Definition::Enum { variants, .. }) = ops else {
        return Vec::new();
    };
    let its_own = variants
        .iter()
        .filter(|variant| !schema::is_by_trait(variant));
    its_own.map(|(_, name, _)| spelled(name)).collect()
}

pub(crate) fn take_back(ctx: &ExecCtx, to: Holder, ops: Vec<NamedOp>) -> Result<(), Error> {
    let person = acting(ctx)?;
    if let (Holder::Account(account), []) = (to, ops.as_slice()) {
        crate::agreed::ask_again_about(ctx, person, account)?;
    }
    end(ctx, person, to, ops)
}

pub(crate) fn give_back(
    ctx: &ExecCtx,
    person: AccountNumber,
    ops: Vec<NamedOp>,
) -> Result<(), Error> {
    end(ctx, person, Holder::Account(acting(ctx)?), ops)
}

fn end(ctx: &ExecCtx, person: AccountNumber, to: Holder, ops: Vec<NamedOp>) -> Result<(), Error> {
    let mut gone = Vec::new();
    for NamedOp { program, op } in &ops {
        gone.push((NAMES.stored(ctx, program)?, op.clone()));
    }
    let held = ENTRUSTED.prefix_of(&(person, key_of(to)));
    for (right, _) in ENTRUSTED.scan(ctx, held)? {
        let (_, _, program, op) = &right;
        let named = (program.clone(), op.clone());
        if ops.is_empty() || gone.contains(&named) {
            ENTRUSTED_TO.remove(ctx, &(key_of(to), person, named.0, named.1));
            ENTRUSTED.remove(ctx, &right);
        }
    }
    Ok(())
}

/// The op these bytes are, by the name the program they go to has for it.
pub(crate) fn named_op(ctx: &QueryCtx, program: &str, op: &[u8]) -> Result<NamedOp, Error> {
    let interface = interface(ctx, program)?;
    let name = variant(&interface.schema, &interface.op, op)
        .map(|name| spelled(&name))
        .ok_or_else(|| invalid(format!("op is no op of {program}")))?;
    Ok(NamedOp {
        program: program.to_owned(),
        op: name,
    })
}

/// Sends an op as a person, written down under who had it sent. The program it goes to sees the person,
/// by no key of theirs, so what wants one it refuses by itself.
pub(crate) fn send_as(
    ctx: &Ctx,
    person: AccountNumber,
    by: AccountNumber,
    named: NamedOp,
    op: Vec<u8>,
) -> Result<Call, Error> {
    let program = named.program.clone();
    let act = write_down(ctx, person, by, named)?;
    let mut sent = ctx.carry_raw_as(person, program, op);
    CARRIED.put(ctx, &sent.ticket()?, &act);
    Ok(sent)
}

/// Sends one op as the person who entrusted the sender with it.
pub(crate) async fn act_for(
    ctx: &Ctx,
    person: AccountNumber,
    program: ProgramId,
    op: Vec<u8>,
) -> Result<(), Error> {
    let by = acting(ctx)?;
    not_identitys(ctx, &program)?;
    let named = named_op(ctx, &program, &op)?;
    if !may(ctx, by, &named, person)? {
        let NamedOp { program, op } = &named;
        return Err(sent_by(
            ctx,
            person,
            format!(
                "{} has not entrusted {} with {op} of {program}",
                called(ctx, person)?,
                called(ctx, by)?
            ),
        ));
    }
    let mut sent = send_as(ctx, person, by, named, op)?;
    let ticket = sent.ticket()?;
    let call = AwaitedCall { program, ticket };
    ctx.hold(call, BringTo::Work(abi::encode(&ticket)))?;
    let answer = sent.await?;
    ctx.ending_with(ticket, &ticket)?;
    ctx.set_return_data(abi::encode(&answer));
    Ok(())
}

/// Whether `by` may do an op of the sending program as `person`, who entrusted them with it or agreed
/// ahead to whatever they ask; written down where it may.
pub(crate) fn use_entrusted(
    ctx: &ExecCtx,
    person: AccountNumber,
    by: AccountNumber,
    op: String,
) -> Result<(), Error> {
    let program = ctx.env().sending_program()?;
    let named = NamedOp { program, op };
    let may = may(ctx, by, &named, person)? || agreed(ctx, person, by)?;
    if may {
        write_down(ctx, person, by, named)?;
    }
    ctx.set_return_data(abi::encode(&may));
    Ok(())
}

fn write_down(
    ctx: &ExecCtx,
    person: AccountNumber,
    by: AccountNumber,
    op: NamedOp,
) -> Result<Act, Error> {
    let acts = ACTS.get(ctx)?.unwrap_or_default();
    ACTS.put(ctx, &(acts + 1));
    let number = u64::MAX - acts;
    let height = ctx.env().height;
    let program = NAMES.stored(ctx, &op.program)?;
    DONE_AT.insert(ctx, &(person, program, height, number));
    let row = DoneFor {
        account: person,
        by,
        op,
        time: ctx.env().time,
        height,
    };
    DONE.put(ctx, &(person, number), &row);
    Ok((person, number))
}

pub(crate) fn may_act_for(
    ctx: &QueryCtx,
    by: AccountNumber,
    op: &NamedOp,
    persons: Vec<AccountNumber>,
) -> Result<Vec<AccountNumber>, Error> {
    let mut may_for = Vec::new();
    for person in persons {
        if may(ctx, by, op, person)? {
            may_for.push(person);
        }
    }
    Ok(may_for)
}

fn may(
    ctx: &QueryCtx,
    by: AccountNumber,
    op: &NamedOp,
    person: AccountNumber,
) -> Result<bool, Error> {
    let program = NAMES.stored(ctx, &op.program)?;
    for holder in [Holder::Account(by), Holder::Owners] {
        let right = (person, key_of(holder), program.clone(), op.op.clone());
        let Some(kept) = ENTRUSTED.get(ctx, &right)? else {
            continue;
        };
        let holds = match holder {
            Holder::Account(_) => true,
            Holder::Owners => crate::operators::operates(ctx, by)?,
        };
        if holds && stands(ctx, person, holder, &kept)? && may_act(ctx, by)? {
            return Ok(true);
        }
    }
    Ok(false)
}

fn stands(ctx: &QueryCtx, person: AccountNumber, to: Holder, kept: &Kept) -> Result<bool, Error> {
    if !may_act(ctx, person)? {
        return Ok(false);
    }
    match to {
        Holder::Account(number) => {
            Ok(may_act(ctx, number)? && manager_of(ctx, number)? == kept.managed_by)
        }
        Holder::Owners => Ok(network_owners(ctx)?.is_some()),
    }
}

/// Whether the kernel lets `program` send as a person: identity alone, for one who entrusted something
/// or agreed to something ahead. Which op it is and who has it sent, `act_for` and `do_agreed` judge.
pub(crate) fn sends_as(
    ctx: &QueryCtx,
    program: &ProgramId,
    person: AccountNumber,
) -> Result<bool, Error> {
    if *program != ctx.env().program {
        return Ok(false);
    }
    let any = ENTRUSTED.prefix_of(&person).limit(1);
    Ok(AGREED.has(ctx, &person) || !ENTRUSTED.scan(ctx, any)?.is_empty())
}

pub(crate) fn entrusted(
    ctx: &QueryCtx,
    person: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<Open<Entrusted>>, Error> {
    ENTRUSTED
        .range_of(ctx, &person, page)?
        .try_map(|(right, kept)| told(ctx, right, &kept))
}

pub(crate) fn entrusted_to(
    ctx: &QueryCtx,
    to: Holder,
    page: &PageRequest,
) -> Result<PageResponse<Open<Entrusted>>, Error> {
    let held = ENTRUSTED_TO.range_of(ctx, &key_of(to), page)?;
    held.try_map(|(to, person, program, op)| {
        let right = (person, to, program, op);
        let kept = ENTRUSTED
            .get(ctx, &right)?
            .ok_or_else(|| wrong_state("a right is listed under its holder alone"))?;
        told(ctx, right, &kept)
    })
}

fn told(ctx: &QueryCtx, right: Right, kept: &Kept) -> Result<Open<Entrusted>, Error> {
    let (account, to, program, op) = right;
    let to = holder_of(to);
    Ok(Open::of(&Entrusted {
        account,
        to,
        op: NamedOp {
            program: NAMES.now(ctx, &program)?,
            op,
        },
        since: kept.since,
        stands: stands(ctx, account, to, kept)?,
    }))
}

pub(crate) fn done_for(
    ctx: &QueryCtx,
    person: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<Open<DoneFor>>, Error> {
    DONE.range_of(ctx, &person, page)?
        .try_map(|(_, done)| told_done(ctx, done))
}

pub(crate) fn had_it_sent(ctx: &QueryCtx, ticket: u64) -> Result<Option<AccountNumber>, Error> {
    let Some(act) = CARRIED.get(ctx, &ticket)? else {
        return Ok(None);
    };
    Ok(DONE.get(ctx, &act)?.map(|done| done.by))
}

pub(crate) fn had_sent(ctx: &QueryCtx, ops: Vec<SentAt>) -> Result<Vec<Open<DoneFor>>, Error> {
    let mut found = Vec::new();
    for SentAt {
        account,
        program,
        height,
    } in ops
    {
        let program = NAMES.stored(ctx, &program)?;
        let there = DONE_AT.prefix_of(&(account, program, height));
        for (_, _, _, number) in DONE_AT.scan(ctx, there)? {
            let done = DONE.get(ctx, &(account, number))?;
            let done = done.ok_or_else(|| wrong_state("an act is listed by its height alone"))?;
            found.push(told_done(ctx, done)?);
        }
    }
    Ok(found)
}

fn told_done(ctx: &QueryCtx, mut done: DoneFor) -> Result<Open<DoneFor>, Error> {
    done.op.program = NAMES.now(ctx, &done.op.program)?;
    Ok(Open::of(&done))
}
