//! What model tells the notifications role: who added an account, while that account is out of use until
//! that person acts, and the words of that notice, which opens the account on the AI accounts tab or, without it, directly.
use super::*;
use harness_contract::account_tab;
use notifications_trait::{Noted, Report, Strength};
use notifier_trait::{Actor, Change, Object, Reason, Words};

pub(super) const TOLD: Set<Key> = Set::new("told/");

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
    let report = Report {
        object: Object::new(OUT_OF_USE, abi::hex(&abi::encode(key)))?,
        actor: Actor::Program(ctx.env().program.clone()),
        relations,
    };
    if let Some((notifications, told)) = notifications_trait::reporting(ctx, vec![report]) {
        run_apart(ctx, notifications, told);
    }
    Ok(())
}

fn account_told_of(object: &Object) -> Option<Key> {
    let id = (object.kind() == OUT_OF_USE).then(|| abi::unhex(object.id()))??;
    abi::decode(&id).ok()
}

pub(super) fn words(ctx: &QueryCtx, change: &Change) -> Result<Option<Words>, Error> {
    let Some(key) = account_told_of(&change.source.object).filter(|key| TOLD.has(ctx, key)) else {
        return Ok(None);
    };
    let Some(kept) = ACCOUNTS.get(ctx, &key)? else {
        return Ok(None);
    };
    let provider = adapters::name_of(ctx, &key.0)?;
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
    let mut words = Words::of(&ctx.env().program, &item, called, title, body);
    words.link = link(ctx, &[&item[0], &item[1]]);
    words.waits = true;
    Ok(Some(words))
}

/// The same destination for a sign-in notice and the phone's account panel.
pub(super) fn link(ctx: &QueryCtx, path: &[&str]) -> Option<String> {
    let env = ctx.env();
    let holds = |role: &str| env.roles.get(role).map(String::as_str);
    let route = harness_contract::in_ai_accounts(
        holds(agents_trait::NAME),
        holds(harness_provider_trait::NAME),
        &env.program,
        path,
    );
    let tab = route.filter(|_| {
        ctx.ask_role(account_tab::manifest())
            .is_ok_and(account_tab::offered)
    });
    match tab {
        Some(route) => ducklink::path(harness_contract::PROGRAM, &route),
        None => ducklink::path(&env.program, path),
    }
}
