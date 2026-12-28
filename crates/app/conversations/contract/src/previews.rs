use std::collections::{BTreeMap, BTreeSet};

use crate::message::Status;
use crate::view::Names;
use crate::{
    AccountNumber, Block, Mark, MsgRow, Notice, PageRequest, Principal, Query, Reply, Resource,
    Span,
};
use ::program::preview::{Preview, PreviewBody, first_lines};
use ::program::{Error, QueryCtx, unexpected_reply};
use identity_contract::CallsAccount as _;

/// The message `seq` of a resource's conversation, for a program whose own links name one: read as `reader`, or as
/// whoever the program itself is asked for. None where it is gone or not theirs to read.
pub fn message_at(
    ctx: &QueryCtx,
    reader: Option<Principal>,
    resource: Resource,
    seq: u64,
) -> Result<Option<MsgRow>, Error> {
    let quotes = Query::Quotes {
        sources: vec![(resource, seq)],
        page: PageRequest::first(1),
    };
    let asked = match reader {
        Some(reader) => Query::As {
            reader,
            query: abi::encode(&quotes),
        },
        None => quotes,
    };
    match ctx.query::<Query, Reply>(crate::PROGRAM, &asked)? {
        Reply::Quoted(page) => Ok(page.items.into_iter().find_map(|(_, row)| row)),
        other => Err(unexpected_reply(crate::PROGRAM, "Quoted", &other)),
    }
}

/// What a link of a resource's own program to the message `seq` of its conversation is called, where that program
/// calls the resource `place`: as `message_label` words it from any program's link.
pub fn linked_message_label(
    ctx: &QueryCtx,
    place: &str,
    resource: Resource,
    seq: u64,
) -> Result<Option<String>, Error> {
    let row = message_at(ctx, None, resource, seq)?;
    row.map(|row| message_label(ctx, place, &row)).transpose()
}

pub fn message_label(ctx: &QueryCtx, place: &str, row: &MsgRow) -> Result<String, Error> {
    let said = match row.notice() {
        Some(notice) => told(place, notice),
        None => Some(line_of(&naming_mentions(ctx, opening(row))?)),
    };
    let author = named_author(row, &author_names(ctx, &row.author)?);
    Ok(match said_by(author, said.as_deref().map(first_of)) {
        Some(said) => format!("{place} · {said}"),
        None => place.to_owned(),
    })
}

/// Who a link to a message says wrote it: nobody for a notice its program sent, whose words are that program's own.
/// Anyone who may post may send one too, and theirs stands under their name.
pub fn named_author(row: &MsgRow, names: &Names) -> Option<String> {
    let is_a_programs_own = row.notice().is_some() && names.program(&row.author).is_some();
    (!is_a_programs_own).then(|| names.spoken(&row.author))
}

/// What a link to a message says beside its place's name: who wrote it, as far as someone is named, and what.
pub fn said_by(author: Option<String>, said: Option<&str>) -> Option<String> {
    match (author, said) {
        (Some(author), Some(said)) => Some(format!("{author}: {said}")),
        (author, said) => author.or_else(|| said.map(str::to_owned)),
    }
}

pub fn message_preview(
    ctx: &QueryCtx,
    place: &str,
    row: &MsgRow,
    lines: u64,
) -> Result<Preview, Error> {
    let title = match named_author(row, &author_names(ctx, &row.author)?) {
        Some(author) => format!("{place} · {author}"),
        None => place.to_owned(),
    };
    let blocks: Vec<String> = naming_mentions(ctx, &row.blocks)?
        .iter()
        .filter_map(|block| match block {
            Block::Notice(notice) => told(place, notice),
            block => Some(crate::plain_text(std::slice::from_ref(block))),
        })
        .collect();
    let words = first_lines(&blocks.join("\n"), lines).join("\n");
    Ok(Preview {
        title,
        caption: format!("Message {}", row.seq),
        body: PreviewBody::Words(words),
    })
}

/// What a notice says beside its place's name.
fn told(place: &str, notice: &Notice) -> Option<String> {
    let mut after = String::new();
    if notice.status != Status::Note {
        after = format!(" {}", notice.status.word());
    }
    if !notice.detail.is_empty() {
        after = format!("{after} — {}", notice.detail);
    }
    crate::notice_beside(Some(place), notice, &after)
}

pub fn first_line(row: &MsgRow) -> String {
    line_of(opening(row))
}

fn opening(row: &MsgRow) -> &[Block] {
    row.blocks
        .first()
        .map(std::slice::from_ref)
        .unwrap_or_default()
}

fn line_of(blocks: &[Block]) -> String {
    first_of(&crate::plain_text(blocks)).to_owned()
}

fn first_of(text: &str) -> &str {
    text.lines().next().unwrap_or_default()
}

pub fn naming_mentions(ctx: &QueryCtx, blocks: &[Block]) -> Result<Vec<Block>, Error> {
    let mentioned: BTreeSet<AccountNumber> = crate::attributed::mentioned(blocks).collect();
    let names = (mentioned.into_iter())
        .map(|number| Ok((number, name_of(ctx, number)?)))
        .collect::<Result<BTreeMap<_, _>, Error>>()?;
    Ok(with_names(blocks, &names))
}

pub fn with_names(blocks: &[Block], names: &BTreeMap<AccountNumber, String>) -> Vec<Block> {
    let mut named = |spans: Vec<Span>| -> Vec<Span> {
        (spans.into_iter())
            .map(|span| naming(span, names))
            .collect()
    };
    (blocks.iter())
        .map(|block| block.clone().respanned(&mut named))
        .collect()
}

fn naming(span: Span, names: &BTreeMap<AccountNumber, String>) -> Span {
    let mentioned = span.marks.iter().find_map(|mark| match mark {
        Mark::Mention(Principal::Account(number)) => names.get(number),
        _ => None,
    });
    match mentioned {
        Some(name) => Span {
            text: format!("@{name}"),
            marks: span.marks,
        },
        None => span,
    }
}

pub fn name_of(ctx: &QueryCtx, number: AccountNumber) -> Result<String, Error> {
    match crate::foreign_handle(ctx, number)? {
        Some(handle) => Ok(handle),
        None => ctx.called(number),
    }
}

pub fn author_name(ctx: &QueryCtx, author: &Principal) -> Result<String, Error> {
    Ok(author_names(ctx, author)?.author(author))
}

fn author_names(ctx: &QueryCtx, author: &Principal) -> Result<Names, Error> {
    let mut profiles = Vec::new();
    if let Some(number) = author.account() {
        let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
        if let identity_contract::Reply::Profile(Some(profile)) = ctx
            .query::<identity_contract::Query, identity_contract::Reply>(
                &identity,
                &identity_contract::Query::Profile { number },
            )?
        {
            profiles.push(profile);
        }
    }
    Ok(Names::from_roster(profiles))
}
