use crate::{MsgRow, Principal};
use ::program::preview::{Preview, PreviewBody, first_lines};
use ::program::{Error, QueryCtx};

pub fn message_label(ctx: &QueryCtx, place: &str, row: &MsgRow) -> Result<String, Error> {
    let author = author_name(ctx, &row.author)?;
    Ok(format!("{place} · {author}: {}", first_line(row)))
}

pub fn message_preview(
    ctx: &QueryCtx,
    place: &str,
    row: &MsgRow,
    lines: u64,
) -> Result<Preview, Error> {
    let author = author_name(ctx, &row.author)?;
    let blocks: Vec<String> = row
        .blocks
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
    let body = crate::plain_text(
        row.blocks
            .first()
            .map(std::slice::from_ref)
            .unwrap_or_default(),
    );
    body.lines().next().unwrap_or_default().to_owned()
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
