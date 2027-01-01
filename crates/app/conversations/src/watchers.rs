//! What conversations announces at the subscriptions role, at a place's own path and to its peers where
//! they alone read it: each post, never its words, each place its holds leave clear, neither where a
//! group seals it, and who may post there; what ends a wait there. A watch kept from before is told
//! until its program drops it or hears everything here by that role.
use store::Map;
use store::ends::WaitEnd;

use ::program::{Error, ExecCtx, ProgramId, QueryCtx, Reply};
use subscriptions_trait::Announced;

use crate::state::{PLACE_WATCHERS, POST_WATCHERS};
use crate::{Address, Posting};

type Watchers = Map<ProgramId, Vec<u8>>;

pub(crate) fn drop_kept(ctx: &ExecCtx) -> Result<(), Error> {
    let program = crate::names::stored(ctx, &ctx.env().sending_program()?)?;
    PLACE_WATCHERS.remove(ctx, &program);
    POST_WATCHERS.remove(ctx, &program);
    Ok(())
}

pub(crate) fn tell(ctx: &ExecCtx, watchers: &Watchers, event: &[u8]) -> Result<(), Error> {
    for (program, deliver) in watchers.all(ctx)? {
        let runs_as = crate::names::current(ctx, &program)?;
        if hears_by_the_role(ctx, &runs_as)? {
            watchers.remove(ctx, &program);
            continue;
        }
        ctx.emit_raw(runs_as, [&deliver, event].concat(), Reply::Wanted);
    }
    Ok(())
}

fn hears_by_the_role(ctx: &QueryCtx, program: &ProgramId) -> Result<bool, Error> {
    let Some(everywhere) = ducklink::path(&ctx.env().program, &[]) else {
        return Ok(false);
    };
    subscriptions_trait::is_heard(ctx, everywhere, Some(program.clone()))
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
    let peers = crate::opened::peers(ctx, crate::address::resource_key(&said.root_key))?;
    let Some(mut at) = Address::of_root_key(&said.root_key) else {
        return Ok(());
    };
    let path = |at: &Address| {
        let tail = crate::link::path(at, said.thread);
        let tail: Vec<&str> = tail.iter().map(String::as_str).collect();
        ducklink::path(&ctx.env().program, &tail)
    };
    let current = crate::names::current(ctx, &at.resource.program)?;
    let renamed_post = said.kind == crate::POSTED_KIND && current != at.resource.program;
    let related = if renamed_post {
        path(&at).into_iter().collect()
    } else {
        Vec::new()
    };
    at.resource.program = current;
    let Some(address) = path(&at) else {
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
        related,
        event: said.event,
    };
    subscriptions_trait::announce(ctx, announced, peers);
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
