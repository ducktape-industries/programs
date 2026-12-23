//! What conversations announces at the subscriptions role, at a place's own duck:// path: each post
//! (a reply's under its thread's root), never its words, each place its holds leave clear, neither
//! where a group seals it, and that a resource changed who may post there. An old watch is only dropped.
use store::Map;

use ::program::{Error, ExecCtx, ProgramId, Reply, invalid};
use subscriptions_contract::Announced;

use crate::Address;

type Watchers = Map<ProgramId, Vec<u8>>;

pub(crate) fn watch(ctx: &ExecCtx, watchers: &Watchers, deliver: Vec<u8>) -> Result<(), Error> {
    let program = crate::names::stored(ctx, &ctx.env().sending_program()?)?;
    if !deliver.is_empty() {
        return Err(invalid(
            "conversations tells no watcher: subscribe at the subscriptions role to a place's duck:// path; an empty deliver only drops a watch kept from before",
        ));
    }
    watchers.remove(ctx, &program);
    Ok(())
}

pub(crate) struct Said {
    pub root_key: String,
    pub thread: Option<u64>,
    pub kind: &'static str,
    pub by: Option<u64>,
    pub text: String,
    pub event: Vec<u8>,
}

pub(crate) fn announce(ctx: &ExecCtx, said: Said) -> Result<(), Error> {
    let place = crate::address::resource_key(&said.root_key);
    match crate::sealed::is_sealed(ctx, place) {
        true => Ok(()),
        false => announce_sealed_or_not(ctx, said),
    }
}

pub(crate) fn announce_sealed_or_not(ctx: &ExecCtx, said: Said) -> Result<(), Error> {
    let Some(subscriptions) = subscriptions_contract::seated(ctx.env()) else {
        return Ok(());
    };
    let mut root_key = said.root_key;
    crate::names::Names::current(ctx).key(&mut root_key)?;
    let Some(at) = Address::of_root_key(&root_key) else {
        return Ok(());
    };
    let tail = crate::link::path(&at, said.thread);
    let tail: Vec<&str> = tail.iter().map(String::as_str).collect();
    let Some(address) = ducklink::path(&ctx.env().program, &tail) else {
        return Ok(());
    };
    let announced = Announced {
        addresses: vec![address],
        kind: said.kind.to_owned(),
        by: said.by,
        text: said.text,
        settles: false,
        asks: false,
        closed: false,
        related: Vec::new(),
        event: said.event,
    };
    let announce = subscriptions_contract::Op::Announce(announced);
    ctx.emit(subscriptions, &announce, Reply::Wanted);
    Ok(())
}
