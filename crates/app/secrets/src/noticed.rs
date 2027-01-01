//! What secrets tells the notifications role, and the words of each notice: a reader, that a secret
//! may be opened, until it may not; an owner, that a value is worth rotating, until a new one is put,
//! and that a reader waits for a copy, until one comes.
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx};
use borsh::BorshSerialize;
use identity_role::CallsAccount as _;
use notifications_trait::{Noted, Relation, Report, Strength};
use notifier_trait::{Actor, Change, Object, Reason, Words};

use crate::state::{Name, Reader, SECRETS};
use crate::{COPY, IN_VAULT, KEY_LEFT, LET_IN, READER, VALUE, WAITS, WAS_IN_VAULT, secret_tail};

const ASK: &str = "ask";

/// Why a value is worth rotating.
enum Why {
    /// As an earlier version told, whether its vault still had the value then or not.
    WasInVault,
    KeyLeft(AccountNumber),
}

fn says_a_key_left(told: &Relation) -> bool {
    matches!(&told.reason, Reason::Defined(reason) if reason == KEY_LEFT)
}

fn about(kind: &str, what: &impl BorshSerialize) -> Result<Object, Error> {
    Object::new(kind, abi::hex(&abi::encode(what)))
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

/// The same said again tells nobody anew (the `notifications` trait's `Report`).
fn tell(ctx: &ExecCtx, object: Object, actor: Actor, relations: Vec<Noted>) {
    let report = Report {
        object,
        actor,
        relations,
    };
    notifications_trait::report(ctx, vec![report]);
}

fn over(ctx: &ExecCtx, object: Object) {
    tell(ctx, object, itself(ctx), Vec::new());
}

pub(crate) fn let_in(ctx: &ExecCtx, name: &Name, account: AccountNumber) -> Result<(), Error> {
    let object = about(READER, &(name, account))?;
    let relations = alert(account, LET_IN, Vec::new());
    tell(ctx, object, Actor::Account(name.0), relations);
    Ok(())
}

pub(crate) fn let_out(ctx: &ExecCtx, name: &Name, account: AccountNumber) -> Result<(), Error> {
    over(ctx, about(READER, &(name, account))?);
    Ok(())
}

/// Tells an owner that a value is worth rotating, since a key that could open it left `account`: once,
/// in place of what an earlier version told of a vault.
pub(crate) fn to_change(ctx: &ExecCtx, name: &Name, account: AccountNumber) -> Result<(), Error> {
    let object = about(VALUE, name)?;
    let told = notifications_trait::concerned(ctx, object.clone())?;
    if !told.iter().any(says_a_key_left) {
        let relations = alert(name.0, KEY_LEFT, abi::encode(&account));
        tell(ctx, object, itself(ctx), relations);
    }
    Ok(())
}

/// Its value was put anew or removed, so nothing of the one before is left to change.
pub(crate) fn value_settled(ctx: &ExecCtx, name: &Name) -> Result<(), Error> {
    over(ctx, about(VALUE, name)?);
    Ok(())
}

/// Tells an owner that a reader can be sealed a copy and has none, once.
pub(crate) fn waits(ctx: &ExecCtx, name: &Name, account: AccountNumber) -> Result<(), Error> {
    let object = about(COPY, &(name, account))?;
    let relations = alert(name.0, WAITS, Vec::new());
    tell(ctx, object, Actor::Account(account), relations);
    Ok(())
}

pub(crate) fn copy_came(ctx: &ExecCtx, reader: &Reader) -> Result<(), Error> {
    over(ctx, about(COPY, reader)?);
    Ok(())
}

/// Withdraws the notice an owner still has of an ask from before asks were put as choices.
pub(crate) fn ask_went(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    over(ctx, Object::new(ASK, id.to_string())?);
    Ok(())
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
                IN_VAULT | WAS_IN_VAULT => Why::WasInVault,
                KEY_LEFT => Why::KeyLeft(abi::decode(&change.detail).ok()?),
                _ => return None,
            };
            Some((abi::decode(&id).ok()?, Says::ToChange(why)))
        }
        _ => None,
    }
}

fn why_rotate(ctx: &QueryCtx, name: &Name, why: Why) -> Result<String, Error> {
    Ok(match why {
        Why::WasInVault => "It was once stored unencrypted.".to_owned(),
        Why::KeyLeft(account) if account == name.0 => {
            "A device or recovery words that could open it were removed from your account."
                .to_owned()
        }
        Why::KeyLeft(account) => {
            let who = ctx.called(account)?;
            format!("A device or recovery words of {who}'s that could open it were removed.")
        }
    })
}

pub(crate) fn words(ctx: &QueryCtx, change: &Change) -> Result<Option<Words>, Error> {
    let Some((name, says)) = said(change) else {
        return Ok(None);
    };
    let Some(secret) = SECRETS.get(ctx, &name)? else {
        return Ok(None);
    };
    let called = &name.1;
    let (title, body) = match says {
        Says::MayOpen => (
            format!("{} shared {called} with you", ctx.called(name.0)?),
            secret.label,
        ),
        Says::ToChange(why) => (
            format!("Consider rotating {called}"),
            why_rotate(ctx, &name, why)?,
        ),
        Says::Waits(account) => (
            format!("{} is waiting for {called}", ctx.called(account)?),
            "Open Secrets once to share it with them.".to_owned(),
        ),
    };
    let item = secret_tail(name.0, called);
    let program = &ctx.env().program;
    Ok(Some(Words::of(program, &item, name.1, title, body)))
}
