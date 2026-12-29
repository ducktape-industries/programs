//! What a message is called where a link names it, and its words with each account in them named.
use std::collections::{BTreeMap, BTreeSet};

use ::program::preview::{Preview, PreviewBody, first_lines};
use ::program::{Error, QueryCtx};
use design::names::Names;
use identity_contract::{CallsAccount as _, face_of};

use crate::{AccountNumber, Block, Mark, Notice, Principal, Resource, Span, Status, at};

/// What a link of a resource's own program to the message `seq` of its conversation is called, where that program
/// calls the resource `place`: as `message_label` words it from any program's link.
pub fn linked_message_label(
    ctx: &QueryCtx,
    place: &str,
    resource: Resource,
    seq: u64,
) -> Result<Option<String>, Error> {
    let said = at(ctx, resource, seq, None)?.filter(|message| !message.deleted);
    said.map(|message| message_label(ctx, place, &message.author, &message.blocks))
        .transpose()
}

pub fn message_label(
    ctx: &QueryCtx,
    place: &str,
    author: &Principal,
    blocks: &[Block],
) -> Result<String, Error> {
    let said = match notice_of(blocks) {
        Some(notice) => told(place, notice),
        None => Some(first_line(&naming_mentions(ctx, opening(blocks))?)),
    };
    let author = named_author(author, blocks, &author_names(ctx, author)?);
    Ok(match said_by(author, said.as_deref().map(first_of)) {
        Some(said) => format!("{place} · {said}"),
        None => place.to_owned(),
    })
}

/// Who a link to a message says wrote it: nobody for a notice its program sent, whose words are that program's own.
/// Anyone who may post may send one too, and theirs stands under their name.
pub fn named_author(author: &Principal, blocks: &[Block], names: &Names) -> Option<String> {
    let is_a_programs_own = notice_of(blocks).is_some() && names.program(author).is_some();
    (!is_a_programs_own).then(|| names.spoken(author))
}

/// What a link to a message says beside its place's name: who wrote it, as far as someone is named, and what.
pub fn said_by(author: Option<String>, said: Option<&str>) -> Option<String> {
    match (author, said) {
        (Some(author), Some(said)) => Some(format!("{author}: {said}")),
        (author, said) => author.or_else(|| said.map(str::to_owned)),
    }
}

/// The notice a message is, where it is one.
pub fn notice_of(blocks: &[Block]) -> Option<&Notice> {
    match blocks.first() {
        Some(Block::Notice(notice)) => Some(notice),
        _ => None,
    }
}

pub fn message_preview(
    ctx: &QueryCtx,
    place: &str,
    (seq, author, blocks): (u64, &Principal, &[Block]),
    lines: u64,
) -> Result<Preview, Error> {
    let title = match named_author(author, blocks, &author_names(ctx, author)?) {
        Some(author) => format!("{place} · {author}"),
        None => place.to_owned(),
    };
    let blocks: Vec<String> = naming_mentions(ctx, blocks)?
        .iter()
        .filter_map(|block| match block {
            Block::Notice(notice) => told(place, notice),
            block => Some(crate::plain_text(std::slice::from_ref(block))),
        })
        .collect();
    let words = first_lines(&blocks.join("\n"), lines).join("\n");
    Ok(Preview {
        title,
        caption: format!("Message {seq}"),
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

pub fn first_line(blocks: &[Block]) -> String {
    first_of(&crate::plain_text(opening(blocks))).to_owned()
}

fn first_of(text: &str) -> &str {
    text.lines().next().unwrap_or_default()
}

fn opening(blocks: &[Block]) -> &[Block] {
    blocks.get(..1).unwrap_or_default()
}

pub fn naming_mentions(ctx: &QueryCtx, blocks: &[Block]) -> Result<Vec<Block>, Error> {
    let mentioned: BTreeSet<AccountNumber> = crate::mentioned(blocks).collect();
    let names = (mentioned.into_iter())
        .map(|number| Ok((number, ctx.called(number)?)))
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

pub fn author_name(ctx: &QueryCtx, author: &Principal) -> Result<String, Error> {
    Ok(author_names(ctx, author)?.author(author))
}

fn author_names(ctx: &QueryCtx, author: &Principal) -> Result<Names, Error> {
    let face = author.account().map(|number| face_of(ctx, number));
    Ok(Names::of(face.transpose()?.flatten()))
}
