use std::collections::{BTreeMap, BTreeSet};

use crate::{AccountNumber, Block, Mark, MsgRow, Principal, Span};
use ::program::preview::{Preview, PreviewBody, first_lines};
use ::program::{Error, QueryCtx};
use identity_contract::CallsAccount as _;

pub fn message_label(ctx: &QueryCtx, place: &str, row: &MsgRow) -> Result<String, Error> {
    let author = author_name(ctx, &row.author)?;
    let first = line_of(&naming_mentions(ctx, opening(row))?);
    Ok(format!("{place} · {author}: {first}"))
}

pub fn message_preview(
    ctx: &QueryCtx,
    place: &str,
    row: &MsgRow,
    lines: u64,
) -> Result<Preview, Error> {
    let author = author_name(ctx, &row.author)?;
    let blocks: Vec<String> = naming_mentions(ctx, &row.blocks)?
        .iter()
        .map(|block| crate::plain_text(std::slice::from_ref(block)))
        .collect();
    let words = first_lines(&blocks.join("\n"), lines).join("\n");
    Ok(Preview {
        title: format!("{place} · {author}"),
        caption: format!("Message {}", row.seq),
        body: PreviewBody::Words(words),
    })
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
    let body = crate::plain_text(blocks);
    body.lines().next().unwrap_or_default().to_owned()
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
    Ok(crate::view::Names::from_roster(profiles)
        .author(author)
        .to_string())
}
