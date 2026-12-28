//! Which login of its provider an account is, asked by the account that added it: the ask is told to the
//! node that holds the account, once, and its answer stands sealed to the key named in the ask. A newer
//! ask, another registration under the name or the account's end lets it go.
use super::*;
use awaits_contract::WorkEnd;
use contract::login::{Login, Named};

pub const LOGINS: Map<Key, Login> = Map::new("login/");
pub const TO_NAME: Set<(Vec<u8>, Key)> = Set::new("to-name/");

fn piece(key: &Key, to: [u8; 32]) -> (&'static str, Key, [u8; 32]) {
    ("login", key.clone(), to)
}

pub(super) fn ask(ctx: &ExecCtx, account: Registered, to: [u8; 32]) -> Result<(), Error> {
    let kept = status::owned(ctx, &account)?;
    if halo_queue::placed_on(ctx, &kept.node)?.is_none() {
        return Err(wrong_state(format!(
            "node {}, which holds {} account {}, runs model no more",
            abi::hex(&kept.node),
            account.provider,
            account.name
        )));
    }
    let key = account.key();
    let_go(ctx, &key, &kept.node, "asked again")?;
    LOGINS.put(ctx, &key, &Login { to, named: None });
    TO_NAME.insert(ctx, &(kept.node, key.clone()));
    CHECKED_FOR.ending(ctx, &[piece(&key, to)], None)
}

pub(super) fn let_go(ctx: &ExecCtx, key: &Key, node: &[u8], how: &str) -> Result<(), Error> {
    let Some(asked) = LOGINS.get(ctx, key)? else {
        return Ok(());
    };
    LOGINS.remove(ctx, key);
    TO_NAME.remove(ctx, &(node.to_vec(), key.clone()));
    let (provider, name) = key;
    let said = format!("{provider} account {name} was {how} before its node named its login");
    CHECKED_FOR.over(ctx, &piece(key, asked.to), WorkEnd::withdrawn(said))?;
    Ok(())
}

pub(super) fn report(
    ctx: &ExecCtx,
    account: Registered,
    to: [u8; 32],
    named: Named,
) -> Result<(), Error> {
    let key = account.key();
    let Some(kept) = said_by_its_node(ctx, &account)? else {
        return Ok(());
    };
    let is_asked = LOGINS.get(ctx, &key)?.is_some_and(|asked| asked.to == to);
    let step = (kept.node, key.clone());
    let is_awaited = is_asked && TO_NAME.has(ctx, &step);
    if !is_awaited {
        return Ok(());
    }
    TO_NAME.remove(ctx, &step);
    answered(ctx, &key, to, named)
}

fn answered(ctx: &ExecCtx, key: &Key, to: [u8; 32], named: Named) -> Result<(), Error> {
    let (provider, name) = key;
    let outcome = match &named {
        Named::Sealed(sealed) => WorkEnd::done(format!(
            "the login of {provider} account {name} is sealed to {}",
            abi::hex(&to)
        ))
        .with(sealed.clone()),
        Named::Unnamed(why) => WorkEnd::failed(format!(
            "the login of {provider} account {name} is not known: {why}"
        )),
    };
    CHECKED_FOR.over(ctx, &piece(key, to), outcome)?;
    let named = Some(named);
    LOGINS.put(ctx, key, &Login { to, named });
    Ok(())
}

pub(super) fn left_by(ctx: &ExecCtx, node: &Vec<u8>) -> Result<bool, Error> {
    let steps = TO_NAME.scan(ctx, TO_NAME.prefix_of(node))?;
    let any = !steps.is_empty();
    for step in steps {
        TO_NAME.remove(ctx, &step);
        let Some(asked) = LOGINS.get(ctx, &step.1)? else {
            continue;
        };
        let why = "its node runs model no more".to_owned();
        answered(ctx, &step.1, asked.to, Named::Unnamed(why))?;
    }
    Ok(any)
}
