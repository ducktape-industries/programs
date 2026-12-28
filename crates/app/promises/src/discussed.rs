//! What promises answers conversations about a promise's conversation: everyone reads it and posts
//! there, and whoever proposed it hears what is said.
use ::program::{Error, ExecCtx, QueryCtx};
use borsh::BorshSerialize;
use conversations_contract::{
    Access, Hearing, Hooks, Label, Level, Op as Conversations, Posting, Readers, Switch, Tags,
};

use crate::state::PROMISES;
use crate::{PROMISE, Promise, Query, Reply};

fn tag(value: &impl BorshSerialize) -> u8 {
    abi::encode(value)[0]
}

fn tags(query: &Query, reply: &Reply) -> Tags {
    Tags {
        query: tag(query),
        reply: tag(reply),
    }
}

fn hooks() -> Hooks {
    let (kind, id) = (String::new(), String::new());
    let discussable = Query::Discussable {
        kind: kind.clone(),
        id: id.clone(),
    };
    Hooks {
        discussable: tags(&discussable, &Reply::Discussable(None)),
        may_post: None,
        told: None,
        link: None,
        hand: None,
        label: Some(tags(&Query::Label { kind, id }, &Reply::Label(None))),
    }
}

pub(crate) fn register(ctx: &ExecCtx) {
    let hearing = Query::Hearing {
        kind: String::new(),
        id: String::new(),
    };
    let ops = [
        Conversations::Register { hooks: hooks() },
        Conversations::RegisterHearing {
            hearing: tags(&hearing, &Reply::Hearing(None)),
        },
        Conversations::Switch {
            switch: Switch::Threads,
            on: false,
        },
    ];
    for op in ops {
        ctx.emit(conversations_contract::PROGRAM, &op, ::program::Reply::None);
    }
}

fn discussed(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Promise>, Error> {
    let id = id.parse().ok().filter(|_| kind == PROMISE);
    match id {
        Some(id) => PROMISES.get(ctx, &id),
        None => Ok(None),
    }
}

pub(crate) fn discussable(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Access>, Error> {
    let promise = discussed(ctx, kind, id)?;
    Ok(promise.map(|_| Access {
        readers: Readers::Anyone,
        group: None,
        posting: Posting::Anyone,
        hears_posts: false,
        moving: false,
    }))
}

pub(crate) fn label(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Label>, Error> {
    let promise = discussed(ctx, kind, id)?;
    Ok(promise.map(|promise| Label {
        title: promise.terms.words,
        path: vec![promise.id.to_string()],
    }))
}

pub(crate) fn hearing(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Hearing>, Error> {
    let promise = discussed(ctx, kind, id)?;
    Ok(promise.map(|promise| Hearing {
        owner: Some(promise.proposed.by),
        level: Level::All,
    }))
}
