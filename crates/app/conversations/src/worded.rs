//! A message's notice, as the notifications role hands it to the one it concerns: in words (its
//! conversation's name, who said it and what it says on one line, else the reason it was told for), and what it
//! is made of (whose face, the text alone, its first picture and what a typed answer is posted as).
//! A report's notice is in words alone: its number and who made it.
use ::program::{Error, QueryCtx, unexpected_reply};
use abi::open::{Later, Open};
use identity_contract as role;
use notifications_contract::{
    Change, Drawn, Filed, Picture, Reason, Said, Sealed, Words, for_the_seat,
};

use crate::address::{MESSAGE as MESSAGE_PART, Part};
use crate::attributed::{CHANNEL, DIRECT, HERE, LISTEN, MESSAGE, REPORT, THREAD, WATCH};
use crate::state::{MESSAGE_IDS, MLS_BODIES};
use crate::{Address, Block, MsgRow, Op, Principal, SealedPost};

pub(crate) struct Told {
    pub(crate) by: Option<String>,
    pub(crate) text: String,
}

pub(crate) fn words(ctx: &QueryCtx, change: &Change) -> Result<Option<Words>, Error> {
    Ok(made(ctx, change)?.map(|(words, ..)| words))
}

pub(crate) fn drawn(ctx: &QueryCtx, change: &Change) -> Result<Option<Open<Drawn>>, Error> {
    let made = made(ctx, change)?.map(|(words, said, thread)| Drawn {
        words: Open::from(words),
        said: said.map(Open::from),
        thread: Later(thread),
    });
    Ok(made.map(Open::from))
}

type Made = (Words, Option<Said>, Option<u64>);

fn made(ctx: &QueryCtx, change: &Change) -> Result<Option<Made>, Error> {
    for_the_seat(ctx)?;
    let object = &change.source.object;
    match object.kind() {
        MESSAGE => {}
        REPORT => return Ok(reported(ctx, object.id())?.map(|words| (words, None, None))),
        _ => return Ok(None),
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
    let told = told(ctx, &row)?;
    let peers = crate::opened::peers(ctx, &row.root_key)?;
    let to_one = peers.is_some_and(|peers| peers.len() <= 2);
    let words = Words {
        title: named.title.clone(),
        body: body(&change.reason, told.as_ref()),
        link: ducklink::path(&ctx.env().program, &segments),
        filed: Some(Filed {
            conversation: Some(crate::link::path(&at, None).join("/")),
            program: at.resource.program.clone(),
            item: named.path.join("/"),
            title: named.title.clone(),
        }),
        leave: None,
        waits: false,
    };
    let named_teller = told.filter(|told| told.by.is_some());
    let said = match named_teller {
        Some(told) => Some(Said {
            by: row.author.account(),
            room: (!to_one).then_some(named.title),
            text: match told.text.is_empty() {
                true => told_for(&change.reason),
                false => told.text,
            },
            picture: picture(ctx, &row.blocks)?,
            answer: answer(ctx, change, &row, at, to_one)?,
            sealed: Later(sealed(ctx, &row)?),
        }),
        None => None,
    };
    Ok(Some((words, said, row.thread)))
}

pub(crate) fn sealed(ctx: &QueryCtx, row: &MsgRow) -> Result<Option<Sealed>, Error> {
    let message = MLS_BODIES.get(ctx, &(row.root_key.clone(), row.seq))?;
    Ok(message.map(|message| Sealed {
        form: SealedPost::FORM.to_owned(),
        message,
    }))
}

pub(crate) fn picture(ctx: &QueryCtx, blocks: &[Block]) -> Result<Option<Picture>, Error> {
    let pictured = crate::every_block(blocks).find_map(|block| match block {
        Block::Attachment(file) => file.content_type.starts_with("image/").then_some(file),
        _ => None,
    });
    let Some(file) = pictured else {
        return Ok(None);
    };
    let Some(object) = crate::attached::held(ctx, file.path.clone(), file.snapshot)? else {
        return Ok(None);
    };
    let asked = files_contract::Query::Spans {
        file: object,
        offset: 0,
        len: u64::MAX,
    };
    let answer =
        ctx.query::<files_contract::Query, files_contract::Reply>(files_contract::PROGRAM, &asked);
    let Ok(files_contract::Reply::Spans(Some(held))) = answer else {
        return Ok(None);
    };
    Ok(Some(Picture {
        content_type: file.content_type.clone(),
        size: held.size,
        chunks: held.spans.into_iter().map(|span| span.blob).collect(),
    }))
}

fn answer(
    ctx: &QueryCtx,
    change: &Change,
    row: &MsgRow,
    mut at: Address,
    to_one: bool,
) -> Result<Option<Vec<u8>>, Error> {
    let message_id = format!("answer-{}", change.seq);
    let recipient = Principal::Account(change.recipient);
    let answered = MESSAGE_IDS.has(ctx, &message_id);
    let sealed = crate::sealed::takes_sealed_alone(ctx, &row.root_key)?;
    let refused = crate::opened::admits(ctx, &row.root_key, &recipient).is_err();
    let takes_none = answered || sealed || refused;
    if takes_none {
        return Ok(None);
    }
    let threads = crate::discussion::uses_threads(ctx, &row.root_key)?;
    let thread = match (to_one, threads) {
        (false, true) => Some(row.thread.unwrap_or(row.seq)),
        _ => row.thread,
    };
    let part = thread.map(|root| Part::new(MESSAGE_PART, &root.to_string()));
    at.anchor.extend(part);
    let untold = Op::PostText {
        at,
        message_id,
        text: String::new(),
    };
    let mut op = abi::encode(&untold);
    op.truncate(op.len() - abi::encode(&String::new()).len());
    Ok(Some(op))
}

fn reported(ctx: &QueryCtx, id: &str) -> Result<Option<Words>, Error> {
    let Some(report) = crate::reports::numbered(ctx, id)? else {
        return Ok(None);
    };
    let Some(label) = crate::reports::label(ctx, id)? else {
        return Ok(None);
    };
    let by = named(ctx, report.by)?.map_or(format!("account {}", report.by), |by| by.name);
    let resource = &report.resource;
    let what = match (
        report.seq,
        resource.program == role::PROGRAM,
        resource.kind.as_str(),
    ) {
        (Some(_), _, _) => "a message",
        (None, true, "account") => "an account",
        (None, _, _) => "something",
    };
    let link: Vec<&str> = label.path.iter().map(String::as_str).collect();
    Ok(Some(Words {
        title: label.title.clone(),
        body: format!("{by} reported {what}"),
        link: ducklink::path(&ctx.env().program, &link),
        filed: Some(Filed {
            conversation: None,
            program: ctx.env().program.clone(),
            item: label.path.join("/"),
            title: label.title,
        }),
        leave: None,
        waits: false,
    }))
}

fn named(ctx: &QueryCtx, number: u64) -> Result<Option<role::Profile>, Error> {
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = role::Query::Profile { number };
    match ctx.query::<role::Query, role::Reply>(&identity, &asked)? {
        role::Reply::Profile(profile) => Ok(profile),
        other => Err(unexpected_reply(&identity, "Profile", &other)),
    }
}

fn told(ctx: &QueryCtx, row: &MsgRow) -> Result<Option<Told>, Error> {
    let Some(number) = row.author.account() else {
        return Ok(None);
    };
    let Some(profile) = named(ctx, number)? else {
        return Ok(None);
    };
    let by = match profile.kind {
        role::Kind::System(_) => None,
        _ => Some(profile.name),
    };
    let text = text(ctx, row)?;
    Ok(Some(Told { by, text }))
}

pub(crate) fn text(ctx: &QueryCtx, row: &MsgRow) -> Result<String, Error> {
    if crate::sealed::holds(ctx, &row.root_key, row.seq) {
        return Ok(String::new());
    }
    match row.notice() {
        Some(notice) => Ok(notice.detail.clone()),
        None => Ok(crate::plain_text(&crate::naming_mentions(
            ctx,
            &crate::voices::worded(ctx, &row.root_key, row.seq, &row.blocks)?,
        )?)),
    }
}

pub(crate) fn body(reason: &Reason, said: Option<&Told>) -> String {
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
        LISTEN => "New in a conversation you listen to",
        WATCH => "New in a conversation you watch",
        CHANNEL => "Called everyone in the room",
        HERE => "Called everyone here",
        other => other,
    }
    .to_owned()
}
