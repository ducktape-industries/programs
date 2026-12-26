//! What secrets tells the notifications role: an account that it was let read a secret, until it is
//! let out again, with the words of that notice; and of each ask the owner notice it kept before its
//! owner answered it as a choice, withdrawn once, and the words an ask is told in.
use ::program::{AccountNumber, Error, ExecCtx, ProgramId, QueryCtx, invalid, unexpected_reply};
use identity_contract::CallsAccount as _;
use notifications_contract::{
    Actor, Change, Noted, Object, Reason, Report, Source, Strength, Words, WordsAsk, for_the_seat,
};

use crate::state::{Name, SECRETS};
use crate::{AskRow, LET_IN, Query, READER, Reply};

const ASK: &str = "ask";

fn actor(ctx: &ExecCtx) -> Result<Actor, Error> {
    match ctx.sender_account() {
        Ok(account) => Ok(Actor::Account(account)),
        Err(_) => Ok(Actor::Key(ctx.env().signer()?)),
    }
}

pub(crate) fn clear(ctx: &ExecCtx, id: u64, revision: u64) -> Result<(), Error> {
    let Some(seat) = notifications_contract::seated(ctx.env()) else {
        return Ok(());
    };
    let report = Report {
        object: Object::new(ASK, id.to_string())?,
        revision,
        actor: actor(ctx)?,
        relations: Vec::new(),
        transfers: Vec::new(),
    };
    let op = notifications_contract::Op::Report(report);
    ctx.emit(&seat, &op, ::program::Reply::None);
    Ok(())
}

fn next_revision(ctx: &ExecCtx, seat: &ProgramId, object: &Object) -> Result<u64, Error> {
    let source = Source {
        program: ctx.env().program.clone(),
        object: object.clone(),
    };
    let asked = notifications_contract::Query::Relations { source };
    let held = match ctx.query(seat, &asked)? {
        notifications_contract::Reply::Relations(held) => held,
        other => return Err(unexpected_reply(seat, "Relations", &other)),
    };
    Ok(held.map_or(0, |held| held.revision) + 1)
}

fn tell_reader(
    ctx: &ExecCtx,
    name: &Name,
    account: AccountNumber,
    relations: Vec<Noted>,
) -> Result<(), Error> {
    let Some(seat) = notifications_contract::seated(ctx.env()) else {
        return Ok(());
    };
    let object = Object::new(READER, abi::hex(&abi::encode(&(name, account))))?;
    let report = Report {
        revision: next_revision(ctx, &seat, &object)?,
        object,
        actor: Actor::Account(name.0),
        relations,
        transfers: Vec::new(),
    };
    let ask = WordsAsk::of(|change| Query::Words { change }, &Reply::Words(None))?;
    let op = notifications_contract::Op::ReportWorded { report, ask };
    ctx.emit(&seat, &op, ::program::Reply::None);
    Ok(())
}

pub(crate) fn let_in(ctx: &ExecCtx, name: &Name, account: AccountNumber) -> Result<(), Error> {
    let told = Noted {
        recipient: account,
        reason: Reason::Defined(LET_IN.into()),
        detail: Vec::new(),
        strength: Some(Strength::Alert),
    };
    tell_reader(ctx, name, account, vec![told])
}

pub(crate) fn let_out(ctx: &ExecCtx, name: &Name, account: AccountNumber) -> Result<(), Error> {
    tell_reader(ctx, name, account, Vec::new())
}

fn secret_told(object: &Object) -> Option<Name> {
    let id = (object.kind() == READER).then(|| abi::unhex(object.id()))??;
    let told: (Name, AccountNumber) = abi::decode(&id).ok()?;
    Some(told.0)
}

pub(crate) fn words(ctx: &QueryCtx, change: &Change) -> Result<Option<Words>, Error> {
    for_the_seat(ctx)?;
    let Some(name) = secret_told(&change.source.object) else {
        return Ok(None);
    };
    let Some(secret) = SECRETS.get(ctx, &name)? else {
        return Ok(None);
    };
    let (owner, name) = name;
    let title = format!("{} lets you open {name}", ctx.called(owner)?);
    let item = crate::secret_tail(owner, &name);
    let program = &ctx.env().program;
    Ok(Some(Words::of(program, &item, name, title, secret.label)))
}

pub(crate) fn name_of(ctx: &QueryCtx, number: AccountNumber) -> Result<String, Error> {
    let asked = identity_contract::Query::Get { number };
    match ctx.query(identity_contract::PROGRAM, &asked)? {
        identity_contract::Reply::Account(Some(account)) => Ok(account.card.name),
        identity_contract::Reply::Account(None) => Ok(format!("account {number}")),
        _ => Err(invalid("identity answered Get with another reply")),
    }
}

pub(crate) fn title(asker: &str, row: &AskRow) -> String {
    format!("{asker} asks for {} on a device", row.name)
}
