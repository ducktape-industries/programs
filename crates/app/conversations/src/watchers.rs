//! What conversations announces at the subscriptions role, at a place's own path and to its peers where
//! they alone read it: each post, never its words, each place its holds leave clear, neither where a
//! group seals it, and who may post there; what ends a wait there. An old watch is told until dropped.
use store::Map;
use store::ends::WaitEnd;

use ::program::{Error, ExecCtx, ProgramId, QueryCtx, Reply, invalid};
use subscriptions_contract::{Announced, Op};

use crate::state::{PLACE_WATCHERS, POST_WATCHERS};
use crate::{Address, Posting};

type Watchers = Map<ProgramId, Vec<u8>>;

pub(crate) fn watch(ctx: &ExecCtx, watchers: &Watchers, deliver: Vec<u8>) -> Result<(), Error> {
    let program = crate::names::stored(ctx, &ctx.env().sending_program()?)?;
    if !deliver.is_empty() {
        return Err(invalid(
            "conversations takes no new watch: subscribe at the subscriptions role to a place's duck:// path; an empty deliver drops a watch kept from before",
        ));
    }
    watchers.remove(ctx, &program);
    Ok(())
}

pub(crate) fn drop_kept(ctx: &ExecCtx) -> Result<(), Error> {
    let program = crate::names::stored(ctx, &ctx.env().sending_program()?)?;
    PLACE_WATCHERS.remove(ctx, &program);
    POST_WATCHERS.remove(ctx, &program);
    Ok(())
}

pub(crate) fn tell(ctx: &ExecCtx, watchers: &Watchers, event: &[u8]) -> Result<(), Error> {
    for (program, deliver) in watchers.all(ctx)? {
        let program = crate::names::current(ctx, &program)?;
        ctx.emit_raw(program, [&deliver, event].concat(), Reply::Wanted);
    }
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
    let peers = crate::opened::peers(ctx, crate::address::resource_key(&said.root_key))?;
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
    let announce = match peers {
        Some(readers) => Op::AnnounceTo { announced, readers },
        None => Op::Announce(announced),
    };
    ctx.emit(subscriptions, &announce, Reply::Wanted);
    Ok(())
}

pub(crate) fn end(ctx: &QueryCtx, path: &[String]) -> Result<Option<WaitEnd>, Error> {
    let path: Vec<&str> = path.iter().map(String::as_str).collect();
    let Some((mut at, message)) = crate::link::of(&path) else {
        return Ok(None);
    };
    crate::names::Names::stored(ctx).address(&mut at)?;
    let place = at.resource.key();
    if crate::sealed::is_sealed(ctx, &place) {
        return Ok(None);
    }
    let hears_posts = match message {
        Some(seq) => hangs_a_thread(ctx, &at, seq)?,
        None => true,
    };
    if !hears_posts {
        return Ok(None);
    }
    let access = crate::opened::access(ctx, &place)?;
    Ok(access.map(|access| match access.posting {
        Posting::Anyone | Posting::Asked => WaitEnd::AnAct,
        Posting::Closed => WaitEnd::Came {
            text: "it takes no posts now".to_owned(),
        },
    }))
}

fn hangs_a_thread(ctx: &QueryCtx, at: &Address, seq: u64) -> Result<bool, Error> {
    let Some(said) = crate::state::stored(ctx, &(at.resource.key(), seq))? else {
        return Ok(false);
    };
    let talk = crate::discussion::of(ctx, &said.row())?.place();
    Ok(talk.is_some_and(|talk| talk.thread() == Some(seq) && talk.timeline() == at.timeline()))
}
