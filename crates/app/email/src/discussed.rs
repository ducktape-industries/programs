//! A mailbox's conversation, through which its key reaches its readers' devices: what conversations
//! asks of it (kept to its readers, sealed to its own group), and whom email tells it follows it.
use ::program::{AccountNumber, Error, ExecCtx, Principal, ProgramId, QueryCtx};
use ::program::{invalid, stale, unexpected_reply, wrong_state};
use borsh::BorshSerialize;
use conversations_contract::{
    Access, Address, Group, Hooks, Label, Op as Conversations, Posting, Query as Asked, Readers,
    Reply as Told, Switch, Tags,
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

/// The group and epoch the key's message was sealed to, and the accounts whose devices open it.
pub(crate) struct Carried {
    pub(crate) generation: u64,
    pub(crate) epoch: u64,
    pub(crate) holders: Vec<AccountNumber>,
}

fn asked(ctx: &QueryCtx, query: &Asked) -> Result<Told, Error> {
    ctx.query(ProgramId::from(CONVERSATIONS), query)
}

fn group(ctx: &QueryCtx, mailbox: MailboxId) -> Result<Group, Error> {
    let resource = resource(&ctx.env().program, mailbox);
    let group = match asked(ctx, &Asked::Group { resource })? {
        Told::Group(group) => group,
        other => return Err(unexpected_reply(CONVERSATIONS, "Group", &other)),
    };
    let group = group.ok_or_else(|| {
        wrong_state(format!(
            "mailbox {mailbox}'s conversation is not sealed yet: seal it, then post the key there"
        ))
    })?;
    match group.behind {
        true => Err(wrong_state(format!(
            "mailbox {mailbox}'s group owes a commit: commit, then post the key there again"
        ))),
        false => Ok(group),
    }
}

pub(crate) fn carried(
    ctx: &QueryCtx,
    mailbox: MailboxId,
    by: AccountNumber,
    post: u64,
) -> Result<Carried, Error> {
    let group = group(ctx, mailbox)?;
    let ask = Asked::MlsSealed {
        resource: resource(&ctx.env().program, mailbox),
        after: post.saturating_sub(1),
        limit: 1,
    };
    let rows = match asked(ctx, &ask)? {
        Told::MlsSealed(rows) => rows,
        other => return Err(unexpected_reply(CONVERSATIONS, "MlsSealed", &other)),
    };
    let its_own = |row: &&conversations_contract::MlsRow| {
        row.seq == post && row.author == Principal::Account(by)
    };
    let row = rows.iter().find(its_own).ok_or_else(|| {
        invalid(format!(
            "message {post} of mailbox {mailbox}'s conversation is no sealed one of account {by}"
        ))
    })?;
    let sealed_to = mls_check::application(&row.message)
        .map_err(|refused| invalid(format!("message {post} is no MLS message: {refused:?}")))?;
    let is_current = sealed_to.group_id == group.group_id && sealed_to.epoch == group.epoch;
    if !is_current {
        return Err(stale(format!(
            "message {post} was sealed before the group's newest commit: post the key there again"
        )));
    }
    let mut holders: Vec<_> = (group.leaves.iter().flatten())
        .map(|leaf| leaf.account)
        .collect();
    holders.sort();
    holders.dedup();
    Ok(Carried {
        generation: conversations_contract::generation_of(&group.group_id),
        epoch: group.epoch,
        holders,
    })
}

fn mailbox_of(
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
