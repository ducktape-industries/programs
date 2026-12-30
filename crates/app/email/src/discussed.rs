//! A mailbox's conversation, through which its readers' devices had the keys it had of its own: who reads
//! it, by the queries conversations asks, and whom email tells it follows it.
use ::program::{AccountNumber, Error, ExecCtx, Principal, QueryCtx};
use borsh::BorshSerialize;
use conversations_contract::{
    Access, Address, Hooks, Label, Op as Conversations, Posting, Readers, Switch, Tags,
};

use crate::state::{MAILBOXES, MailboxRow};
use crate::{MAILBOX, MailboxId, Query, Reply, resource};

const CONVERSATIONS: &str = conversations_contract::PROGRAM;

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
    let may_post = Query::MayPost {
        kind: kind.clone(),
        id: id.clone(),
        sender: Principal::Account(0),
    };
    let label = Query::Label { kind, id };
    Hooks {
        discussable: tags(&discussable, &Reply::Discussable(None)),
        may_post: Some(tags(&may_post, &Reply::MayPost(false))),
        told: None,
        link: None,
        hand: None,
        label: Some(tags(&label, &Reply::Label(None))),
    }
}

fn members_tags() -> Tags {
    let members = Query::Members {
        kind: String::new(),
        id: String::new(),
        accounts: Vec::new(),
    };
    tags(&members, &Reply::Members(Vec::new()))
}

fn send(ctx: &ExecCtx, op: &Conversations) {
    ctx.emit(CONVERSATIONS, op, ::program::Reply::None);
}

pub(crate) fn register(ctx: &ExecCtx) {
    send(ctx, &Conversations::Register { hooks: hooks() });
    let members = members_tags();
    send(ctx, &Conversations::RegisterMembers { members });
    let threads_off = Conversations::Switch {
        switch: Switch::Threads,
        on: false,
    };
    send(ctx, &threads_off);
}

pub(crate) fn follow(ctx: &ExecCtx, mailbox: MailboxId, account: AccountNumber, following: bool) {
    let follow = Conversations::Follow {
        resource: resource(&ctx.env().program, mailbox),
        account,
        following,
    };
    send(ctx, &follow);
}

pub(crate) fn mailbox_of(
    ctx: &QueryCtx,
    kind: &str,
    id: &str,
) -> Result<Option<(MailboxId, MailboxRow)>, Error> {
    let numbered = id.parse::<MailboxId>().ok();
    let Some(mailbox) = numbered.filter(|_| kind == MAILBOX) else {
        return Ok(None);
    };
    Ok(MAILBOXES.get(ctx, &mailbox)?.map(|row| (mailbox, row)))
}

pub(crate) fn discussable(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Access>, Error> {
    let Some((mailbox, _)) = mailbox_of(ctx, kind, id)? else {
        return Ok(None);
    };
    let env = ctx.env();
    let place = Address::of(resource(&env.program, mailbox)).root_key();
    Ok(Some(Access {
        readers: Readers::Anyone,
        group: Some(conversations_contract::group_id(&env.chain_id, &place)),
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
    let Some((_, row)) = mailbox_of(ctx, kind, id)? else {
        return Ok(false);
    };
    Ok((sender.account()).is_some_and(|account| row.readers.contains(&account)))
}

pub(crate) fn members(
    ctx: &QueryCtx,
    kind: &str,
    id: &str,
    accounts: Vec<AccountNumber>,
) -> Result<Vec<AccountNumber>, Error> {
    let readers = mailbox_of(ctx, kind, id)?.map_or_else(Vec::new, |(_, row)| row.readers);
    let reads = |account: &AccountNumber| readers.contains(account);
    Ok(accounts.into_iter().filter(reads).collect())
}

pub(crate) fn label(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Label>, Error> {
    let shown = mailbox_of(ctx, kind, id)?.map(|(mailbox, row)| Label {
        title: row.address,
        path: vec![mailbox.to_string()],
    });
    Ok(shown)
}
