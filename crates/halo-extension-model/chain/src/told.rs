//! What model tells the notifications role: who added an account, while that account is out of use until
//! that person acts, and the words of that notice, which opens the account on Models.
use super::*;
use notifications_contract::{
    Actor, Change, Noted, Object, Reason, Report, Strength, Words, WordsAsk, for_the_seat,
};

pub(super) const TOLD: Set<Key> = Set::new("told/");
pub(super) const REPORTS: Item<u64> = Item::new("reports");

pub(super) fn out_of_use(ctx: &ExecCtx, key: &Key, owner: u64) -> Result<(), Error> {
    if TOLD.has(ctx, key) {
        return Ok(());
    }
    TOLD.insert(ctx, key);
    let told = Noted {
        recipient: owner,
        reason: Reason::Defined(OUT_OF_USE.into()),
        detail: Vec::new(),
        strength: Some(Strength::Alert),
    };
    report(ctx, key, vec![told])
}

pub(super) fn ended(ctx: &ExecCtx, key: &Key) -> Result<(), Error> {
    if !TOLD.has(ctx, key) {
        return Ok(());
    }
    TOLD.remove(ctx, key);
    report(ctx, key, Vec::new())
}

fn report(ctx: &ExecCtx, key: &Key, relations: Vec<Noted>) -> Result<(), Error> {
    let Some(notifications) = notifications_contract::seated(ctx.env()) else {
        return Ok(());
    };
    let revision = REPORTS.get(ctx)?.unwrap_or_default() + 1;
    REPORTS.put(ctx, &revision);
    let report = Report {
        object: Object::new(OUT_OF_USE, abi::hex(&abi::encode(key)))?,
        revision,
        actor: Actor::Program(ctx.env().program.clone()),
        relations,
        transfers: Vec::new(),
    };
    let ask = WordsAsk::of(|change| Query::Words { change }, &Reply::Words(None))?;
    let op = notifications_contract::Op::ReportWorded { report, ask };
    run_apart(ctx, notifications, abi::encode(&op));
    Ok(())
}

fn account_told_of(object: &Object) -> Option<Key> {
    let id = (object.kind() == OUT_OF_USE).then(|| abi::unhex(object.id()))??;
    abi::decode(&id).ok()
}

pub(super) fn words(ctx: &QueryCtx, change: &Change) -> Result<Option<Words>, Error> {
    for_the_seat(ctx)?;
    let Some(key) = account_told_of(&change.source.object).filter(|key| TOLD.has(ctx, key)) else {
        return Ok(None);
    };
    let Some(kept) = ACCOUNTS.get(ctx, &key)? else {
        return Ok(None);
    };
    let provider = ways::provider_name(&key.0);
    let called = LABELS.get(ctx, &key)?;
    let called = called.unwrap_or_else(|| key.1.clone());
    let unused = "so agents can't use it";
    let (title, body) = match (&kept.state, kept.kind) {
        (State::Failed(_), _) => (
            format!("Your {provider} account isn't running"),
            format!("“{called}” runs on no computer now, {unused}."),
        ),
        (_, Kind::Grant) => (
            format!("Sign in to {provider} again"),
            format!("“{called}” is signed out, {unused}."),
        ),
        (_, Kind::Key) => (
            format!("Give {provider} a new key"),
            format!("{provider} refused the key “{called}”, {unused}."),
        ),
        (_, Kind::None) => (
            format!("Give {provider} a key"),
            format!("“{called}” has no key and {provider} asks for one now, {unused}."),
        ),
    };
    let item = [key.0, key.1];
    let words = Words::of(&ctx.env().program, &item, called, title, body);
    Ok(Some(Words {
        waits: true,
        ..words
    }))
}
