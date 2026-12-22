//! What quickchat answers conversations about a quickchat's conversation (its two peers read it
//! and post in it, its agent hears it whole, its title) and the ops it sends there and to harness:
//! Register, RegisterHearing, Switch, Follow, Relay and OpenThread.
use ::program::{AccountNumber, Error, ExecCtx, Principal, QueryCtx};
pub(crate) use quickchat_contract::{QUICKCHAT, resource};

use borsh::BorshSerialize;
use conversations_contract::{
    Access, Address, Block, Carried, Hearing, Hooks, Label, Level, Posting, Readers, Switch, Tags,
};

use crate::state::QUICKCHATS;
use crate::{Query, QuickchatId, QuickchatRow, Reply};
use identity_contract::ReadingAccount as _;

const CONVERSATIONS: &str = conversations_contract::PROGRAM;
const HARNESS: &str = harness_contract::PROGRAM;

fn tag(value: &impl BorshSerialize) -> u8 {
    abi::encode(value)[0]
}

fn tags(query: &Query, reply: &Reply) -> Tags {
    Tags {
        query: tag(query),
        reply: tag(reply),
    }
}

pub(crate) fn hooks() -> Hooks {
    let (kind, id) = (String::new(), String::new());
    Hooks {
        discussable: tags(
            &Query::Discussable {
                kind: kind.clone(),
                id: id.clone(),
            },
            &Reply::Discussable(None),
        ),
        may_post: Some(tags(
            &Query::MayPost {
                kind: kind.clone(),
                id: id.clone(),
                sender: Principal::Account(0),
            },
            &Reply::MayPost(false),
        )),
        told: None,
        link: None,
        hand: None,
        label: Some(tags(&Query::Label { kind, id }, &Reply::Label(None))),
    }
}

pub(crate) fn hearing_tags() -> Tags {
    tags(
        &Query::Hearing {
            kind: String::new(),
            id: String::new(),
        },
        &Reply::Hearing(None),
    )
}

fn send(ctx: &ExecCtx, target: &str, op: &impl BorshSerialize) {
    ctx.emit(target, op, ::program::Reply::None);
}

pub(crate) fn register(ctx: &ExecCtx) {
    send(
        ctx,
        CONVERSATIONS,
        &conversations_contract::Op::Register { hooks: hooks() },
    );
    send(
        ctx,
        CONVERSATIONS,
        &conversations_contract::Op::RegisterHearing {
            hearing: hearing_tags(),
        },
    );
    let threads_off = conversations_contract::Op::Switch {
        switch: Switch::Threads,
        on: false,
    };
    send(ctx, CONVERSATIONS, &threads_off);
}

pub(crate) fn follow(ctx: &ExecCtx, quickchat: QuickchatId, account: AccountNumber) {
    let op = conversations_contract::Op::Follow {
        resource: resource(ctx.env().program.as_str(), quickchat),
        account,
        following: true,
    };
    send(ctx, CONVERSATIONS, &op);
}

pub(crate) fn bind(ctx: &ExecCtx, quickchat: QuickchatId, agent: AccountNumber) {
    let at = Address::of(resource(ctx.env().program.as_str(), quickchat));
    let op = harness_contract::Op::OpenThread {
        agent,
        place: harness_contract::Place::of(at, None),
    };
    send(ctx, HARNESS, &op);
}

pub(crate) fn post_as(
    ctx: &ExecCtx,
    quickchat: QuickchatId,
    opener: AccountNumber,
    message_id: String,
    blocks: Vec<Block>,
) {
    let op = conversations_contract::Op::Relay {
        resource: resource(ctx.env().program.as_str(), quickchat),
        author: Principal::Account(opener),
        write: Carried::Post {
            blocks,
            message_id,
            thread: None,
        },
    };
    send(ctx, CONVERSATIONS, &op);
}

fn quickchat_of(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<QuickchatRow>, Error> {
    let names_a_quickchat = kind == QUICKCHAT;
    if !names_a_quickchat {
        return Ok(None);
    }
    let Ok(quickchat) = id.parse::<QuickchatId>() else {
        return Ok(None);
    };
    let Some(row) = QUICKCHATS.get(ctx, &quickchat)? else {
        return Ok(None);
    };
    match ctx.sent_by_program(CONVERSATIONS)? {
        true => Ok(Some(row)),
        false => shown(ctx, row),
    }
}

pub(crate) fn shown(ctx: &QueryCtx, row: QuickchatRow) -> Result<Option<QuickchatRow>, Error> {
    let reading = ctx.reading()?;
    let is_a_peer = peers(&row).into_iter().any(|peer| reading.sees(Some(peer)));
    Ok(is_a_peer.then_some(row))
}

pub(crate) fn peers(row: &QuickchatRow) -> Vec<AccountNumber> {
    let mut peers = vec![row.opener, row.agent];
    peers.sort();
    peers.dedup();
    peers
}

pub(crate) fn discussable(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Access>, Error> {
    let Some(row) = quickchat_of(ctx, kind, id)? else {
        return Ok(None);
    };
    Ok(Some(Access {
        readers: Readers::Peers(peers(&row)),
        group: None,
        posting: Posting::Asked,
        hears_posts: false,
        moving: false,
    }))
}

pub(crate) fn may_post(
    ctx: &QueryCtx,
    kind: &str,
    id: &str,
    sender: &Principal,
) -> Result<bool, Error> {
    let Some(row) = quickchat_of(ctx, kind, id)? else {
        return Ok(false);
    };
    let Principal::Account(account) = sender else {
        return Ok(false);
    };
    Ok(peers(&row).contains(account))
}

pub(crate) fn label(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Label>, Error> {
    let Some(row) = quickchat_of(ctx, kind, id)? else {
        return Ok(None);
    };
    Ok(Some(Label {
        title: row.shown_title().to_owned(),
        path: vec![row.id.to_string()],
    }))
}

pub(crate) fn hearing(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Hearing>, Error> {
    let Some(row) = quickchat_of(ctx, kind, id)? else {
        return Ok(None);
    };
    Ok(Some(Hearing {
        owner: Some(row.agent),
        level: Level::All,
    }))
}
