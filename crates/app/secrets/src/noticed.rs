//! What secrets tells the notifications role, and the words of each notice: a reader, that a secret
//! may be opened, until it may not; an owner, that a value should be changed where it is used, until
//! a new one is put, and that a reader waits for a copy, until one comes.
use ::program::{AccountNumber, Error, ExecCtx, ProgramId, QueryCtx, unexpected_reply};
use borsh::BorshSerialize;
use identity_contract::CallsAccount as _;
use notifications_contract::{
    Actor, Change, Noted, Object, Reason, Relation, Report, Source, Strength, Words, WordsAsk,
    for_the_seat,
};

use crate::state::{Name, Reader, SECRETS};
use crate::{
    COPY, IN_VAULT, KEY_LEFT, LET_IN, Query, READER, Reply, SecretRow, VALUE, WAITS, WAS_IN_VAULT,
    secret_tail,
};

const ASK: &str = "ask";

/// Why an owner should change a value where it is used, the later the more pressing.
pub(crate) enum Why {
    /// A vault still keeps it, till a device of the owner's can take it over.
    InVault,
    WasInVault,
    KeyLeft(AccountNumber),
}

const STAGES: [&str; 3] = [IN_VAULT, WAS_IN_VAULT, KEY_LEFT];

impl Why {
    fn stage(&self) -> usize {
        match self {
            Why::InVault => 0,
            Why::WasInVault => 1,
            Why::KeyLeft(_) => 2,
        }
    }

    fn detail(&self) -> Vec<u8> {
        match self {
            Why::KeyLeft(account) => abi::encode(account),
            Why::InVault | Why::WasInVault => Vec::new(),
        }
    }
}

/// An object of secrets' as the notifications role holds it.
struct Told {
    seat: ProgramId,
    object: Object,
    revision: u64,
    relations: Vec<Relation>,
}

impl Told {
    fn read(ctx: &ExecCtx, object: Object) -> Result<Option<Told>, Error> {
        let Some(seat) = notifications_contract::seated(ctx.env()) else {
            return Ok(None);
        };
        let source = Source {
            program: ctx.env().program.clone(),
            object: object.clone(),
        };
        let asked = notifications_contract::Query::Relations { source };
        let held = match ctx.query(&seat, &asked)? {
            notifications_contract::Reply::Relations(held) => held,
            other => return Err(unexpected_reply(&seat, "Relations", &other)),
        };
        let revision = held.as_ref().map_or(0, |held| held.revision);
        let relations = held.map(|held| held.relations).unwrap_or_default();
        Ok(Some(Told {
            seat,
            object,
            revision,
            relations,
        }))
    }

    fn of(ctx: &ExecCtx, kind: &str, what: &impl BorshSerialize) -> Result<Option<Told>, Error> {
        let id = abi::hex(&abi::encode(what));
        Told::read(ctx, Object::new(kind, id)?)
    }

    fn report(self, ctx: &ExecCtx, actor: Actor, relations: Vec<Noted>) -> Result<(), Error> {
        let report = Report {
            object: self.object,
            revision: self.revision + 1,
            actor,
            relations,
            transfers: Vec::new(),
        };
        let ask = WordsAsk::of(|change| Query::Words { change }, &Reply::Words(None))?;
        let op = notifications_contract::Op::ReportWorded { report, ask };
        ctx.emit(&self.seat, &op, ::program::Reply::None);
        Ok(())
    }

    fn over(self, ctx: &ExecCtx) -> Result<(), Error> {
        match self.relations.is_empty() {
            true => Ok(()),
            false => self.report(ctx, itself(ctx), Vec::new()),
        }
    }

    fn stage(&self) -> Option<usize> {
        let stages = self.relations.iter().filter_map(|told| match &told.reason {
            Reason::Defined(reason) => STAGES.iter().position(|stage| stage == reason),
            _ => None,
        });
        stages.max()
    }
}

fn itself(ctx: &ExecCtx) -> Actor {
    Actor::Program(ctx.env().program.clone())
}

fn alert(recipient: AccountNumber, reason: &str, detail: Vec<u8>) -> Vec<Noted> {
    vec![Noted {
        recipient,
        reason: Reason::Defined(reason.into()),
        detail,
        strength: Some(Strength::Alert),
    }]
}

pub(crate) fn let_in(ctx: &ExecCtx, name: &Name, account: AccountNumber) -> Result<(), Error> {
    let Some(told) = Told::of(ctx, READER, &(name, account))? else {
        return Ok(());
    };
    told.report(
        ctx,
        Actor::Account(name.0),
        alert(account, LET_IN, Vec::new()),
    )
}

pub(crate) fn let_out(ctx: &ExecCtx, name: &Name, account: AccountNumber) -> Result<(), Error> {
    match Told::of(ctx, READER, &(name, account))? {
        Some(told) => told.over(ctx),
        None => Ok(()),
    }
}

/// Tells an owner that a value should be changed, once: a notice that stands is replaced only by a
/// more pressing one.
pub(crate) fn to_change(ctx: &ExecCtx, name: &Name, why: Why) -> Result<(), Error> {
    let told = Told::of(ctx, VALUE, name)?;
    let is_new = |told: &Told| told.stage().is_none_or(|stands| stands < why.stage());
    let Some(told) = told.filter(is_new) else {
        return Ok(());
    };
    let relations = alert(name.0, STAGES[why.stage()], why.detail());
    told.report(ctx, itself(ctx), relations)
}

/// Its value was put anew or removed, so nothing of the one before is left to change.
pub(crate) fn value_settled(ctx: &ExecCtx, name: &Name) -> Result<(), Error> {
    match Told::of(ctx, VALUE, name)? {
        Some(told) => told.over(ctx),
        None => Ok(()),
    }
}

/// Tells an owner that a reader can be sealed a copy and has none, once.
pub(crate) fn waits(ctx: &ExecCtx, name: &Name, account: AccountNumber) -> Result<(), Error> {
    let told = Told::of(ctx, COPY, &(name, account))?;
    let Some(told) = told.filter(|told| told.relations.is_empty()) else {
        return Ok(());
    };
    let relations = alert(name.0, WAITS, Vec::new());
    told.report(ctx, Actor::Account(account), relations)
}

pub(crate) fn copy_came(ctx: &ExecCtx, reader: &Reader) -> Result<(), Error> {
    match Told::of(ctx, COPY, reader)? {
        Some(told) => told.over(ctx),
        None => Ok(()),
    }
}

/// Withdraws the notice an owner still has of an ask from before asks were put as choices.
pub(crate) fn ask_went(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    match Told::read(ctx, Object::new(ASK, id.to_string())?)? {
        Some(told) => told.over(ctx),
        None => Ok(()),
    }
}

/// What a notice of secrets' says.
enum Says {
    MayOpen,
    ToChange(Why),
    Waits(AccountNumber),
}

fn said(change: &Change) -> Option<(Name, Says)> {
    let object = &change.source.object;
    let id = abi::unhex(object.id())?;
    let Reason::Defined(reason) = &change.reason else {
        return None;
    };
    match (object.kind(), reason.as_str()) {
        (READER, LET_IN) => {
            let (name, _): (Name, AccountNumber) = abi::decode(&id).ok()?;
            Some((name, Says::MayOpen))
        }
        (COPY, WAITS) => {
            let (name, account): (Name, AccountNumber) = abi::decode(&id).ok()?;
            Some((name, Says::Waits(account)))
        }
        (VALUE, reason) => {
            let why = match reason {
                IN_VAULT => Why::InVault,
                WAS_IN_VAULT => Why::WasInVault,
                KEY_LEFT => Why::KeyLeft(abi::decode(&change.detail).ok()?),
                _ => return None,
            };
            Some((abi::decode(&id).ok()?, Says::ToChange(why)))
        }
        _ => None,
    }
}

fn why_change(ctx: &QueryCtx, name: &Name, secret: &SecretRow, why: Why) -> Result<String, Error> {
    let vault = "a computer of this network kept its value in a file, so whoever controlled that computer may have it";
    let change = "Make a new one where it is used and put that in Secrets";
    Ok(match why {
        Why::InVault => {
            let groups = match secret.access.read {
                Some(_) => {
                    " The group that could ask for it reads it no more: share it with each person you mean."
                }
                None => "",
            };
            format!(
                "Until now {vault}. Open Secrets once, and your devices take the value over. {change}: only the devices of the people you choose open it.{groups}"
            )
        }
        Why::WasInVault => format!(
            "Before, {vault}. {change}: only the devices of the people you choose open that one."
        ),
        Why::KeyLeft(account) if account == name.0 => {
            format!("A device or key that could open it has left your account. {change}.")
        }
        Why::KeyLeft(account) => {
            let who = ctx.called(account)?;
            format!(
                "A device or key of {who}'s that could open it has left their account. {change}."
            )
        }
    })
}

pub(crate) fn words(ctx: &QueryCtx, change: &Change) -> Result<Option<Words>, Error> {
    for_the_seat(ctx)?;
    let Some((name, says)) = said(change) else {
        return Ok(None);
    };
    let Some(secret) = SECRETS.get(ctx, &name)? else {
        return Ok(None);
    };
    let called = &name.1;
    let (title, body) = match says {
        Says::MayOpen => (
            format!("{} lets you open {called}", ctx.called(name.0)?),
            secret.label,
        ),
        Says::ToChange(Why::InVault) => (
            format!("Open Secrets once, then change {called}"),
            why_change(ctx, &name, &secret, Why::InVault)?,
        ),
        Says::ToChange(why) => (
            format!("Change {called} where it is used"),
            why_change(ctx, &name, &secret, why)?,
        ),
        Says::Waits(account) => (
            format!("{} waits for {called}", ctx.called(account)?),
            "Open Secrets once, and a device of yours seals them a copy.".to_owned(),
        ),
    };
    let item = secret_tail(name.0, called);
    let program = &ctx.env().program;
    Ok(Some(Words::of(program, &item, name.1, title, body)))
}
