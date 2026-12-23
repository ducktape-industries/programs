//! The words of a message's notice, as the notifications role hands them to the one it concerns:
//! its conversation's name, who said it and its first line, else the reason it was told for.
use ::program::{Error, QueryCtx, unexpected_reply};
use identity_contract::{self as role, CallsAccount as _};
use notifications_contract::{Change, Filed, Reason, Words, for_the_seat};

use crate::attributed::{CHANNEL, DIRECT, HERE, MESSAGE, THREAD, WATCH};
use crate::{Address, MsgRow};

pub(crate) struct Said {
    pub(crate) by: Option<String>,
    pub(crate) text: String,
}

pub(crate) fn words(ctx: &QueryCtx, change: &Change) -> Result<Option<Words>, Error> {
    for_the_seat(ctx)?;
    let object = &change.source.object;
    if object.kind() != MESSAGE {
        return Ok(None);
    }
    let Some(row) = crate::queries::by_id(ctx, &object.id().to_owned())? else {
        return Ok(None);
    };
    let access = crate::opened::access(ctx, &row.root_key)?;
    let reads = access.is_none_or(|kept| !kept.moving && kept.readers.admit(change.recipient));
    if row.deleted || !reads {
        return Ok(None);
    }
    let Some(mut at) = Address::of_root_key(&row.root_key) else {
        return Ok(None);
    };
    let Some(named) = crate::opened::label(ctx, &at.resource)? else {
        return Ok(None);
    };
    crate::names::Names::current(ctx).address(&mut at)?;
    let link = crate::link::path(&at, Some(row.seq));
    let segments: Vec<&str> = link.iter().map(String::as_str).collect();
    Ok(Some(Words {
        title: named.title.clone(),
        body: body(&change.reason, said(ctx, &row)?.as_ref()),
        link: ducklink::path(&ctx.env().program, &segments),
        filed: Some(Filed {
            conversation: Some(crate::link::path(&at, None).join("/")),
            program: at.resource.program,
            item: named.path.join("/"),
            title: named.title,
        }),
        leave: None,
        waits: false,
    }))
}

fn said(ctx: &QueryCtx, row: &MsgRow) -> Result<Option<Said>, Error> {
    let Some(number) = row.author.account() else {
        return Ok(None);
    };
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = role::Query::Profile { number };
    let profile = match ctx.query::<role::Query, role::Reply>(&identity, &asked)? {
        role::Reply::Profile(profile) => profile,
        other => return Err(unexpected_reply(&identity, "Profile", &other)),
    };
    let Some(profile) = profile else {
        return Ok(None);
    };
    let by = match profile.kind {
        role::Kind::System(_) => None,
        _ => Some(profile.name),
    };
    let text = match row.notice() {
        Some(notice) => notice.detail.clone(),
        None => text(ctx, row)?,
    };
    Ok(Some(Said { by, text }))
}

fn text(ctx: &QueryCtx, row: &MsgRow) -> Result<String, Error> {
    let mut text = row.text.clone();
    for number in crate::mentions::marked_accounts(&row.blocks) {
        let name = ctx.called(number)?;
        text = text.replace(&format!("<@{number}>"), &format!("@{name}"));
    }
    Ok(text)
}

pub(crate) fn body(reason: &Reason, said: Option<&Said>) -> String {
    let told = told_for(reason);
    let Some(said) = said else {
        return told;
    };
    let line = said.text.lines().next().unwrap_or_default();
    match &said.by {
        _ if told.is_empty() => told,
        None if line.is_empty() => told,
        None => line.to_owned(),
        Some(by) if line.is_empty() => format!("{by}: {told}"),
        Some(by) => format!("{by}: {line}"),
    }
}

fn told_for(reason: &Reason) -> String {
    let Reason::Defined(word) = reason else {
        return reason.said();
    };
    match word.as_str() {
        DIRECT => "Sent you a message",
        THREAD => "Replied in a thread you are in",
        WATCH => "New in a conversation you watch",
        CHANNEL => "Called everyone in the room",
        HERE => "Called everyone here",
        other => other,
    }
    .to_owned()
}
