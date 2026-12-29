//! Opening numbers a quickchat with an agent, lists it for both its peers and has its opener follow
//! it; asking also titles it with its first message's first line and posts that message as the
//! opener, tagging its agent for an opener that is no person; one asked aside is on its agent's list
//! alone; naming it is its two peers', the opener's final.
use ::program::{Error, ExecCtx, QueryCtx, invalid, not_found, unauthorized, wrong_state};

use crate::discussed::{resource, shown};
use identity_contract::{Being, ReadingAccount as _};
use messaging_trait::{Block, Mark, News, Post, Said, Span};
use resource_trait::Address;
use store::labels::{self, Labels, LinkPreviews};

use crate::state::{MINE, NEXT, QUICKCHATS};
use crate::{
    AccountNumber, PageRequest, PageResponse, Principal, QuickchatId, QuickchatRow, Stamp, Title,
    Titler,
};

pub(crate) fn newest_first(quickchat: QuickchatId) -> QuickchatId {
    QuickchatId::MAX - quickchat
}

fn stored(ctx: &QueryCtx, id: QuickchatId) -> Result<QuickchatRow, Error> {
    QUICKCHATS.get(ctx, &id)?.ok_or_else(|| {
        not_found(format!(
            "there is no quickchat {id}: Mine lists the ones an account is in"
        ))
    })
}

pub(crate) fn open(ctx: &ExecCtx, agent: AccountNumber) -> Result<QuickchatId, Error> {
    let id = opened(ctx, agent, None)?;
    list_for(ctx, ctx.sender_account()?, id);
    Ok(id)
}

fn opened(ctx: &ExecCtx, agent: AccountNumber, title: Option<Title>) -> Result<QuickchatId, Error> {
    let opener = ctx.sender_account()?;
    if !matches!(being(ctx, agent)?, Some(Being::Agent { .. })) {
        return Err(not_found(format!("account {agent} is no agent")));
    }
    let id = NEXT.get(ctx)?.unwrap_or(1);
    NEXT.put(ctx, &(id + 1));
    let env = ctx.env();
    let row = QuickchatRow {
        id,
        opener,
        agent,
        opened: Stamp {
            height: env.height,
            time: env.time,
        },
        title,
    };
    QUICKCHATS.put(ctx, &id, &row);
    list_for(ctx, agent, id);
    let itself = resource(env.program.as_str(), id);
    messaging_trait::changed(ctx, itself, News::Joined(opener));
    ctx.set_return_data(abi::encode(&id));
    Ok(id)
}

fn list_for(ctx: &ExecCtx, account: AccountNumber, id: QuickchatId) {
    MINE.insert(ctx, &(account, newest_first(id)));
}

pub(crate) fn ask(
    ctx: &ExecCtx,
    agent: AccountNumber,
    message_id: String,
    blocks: Vec<Block>,
) -> Result<QuickchatId, Error> {
    let id = ask_aside(ctx, agent, message_id, blocks)?;
    list_for(ctx, ctx.sender_account()?, id);
    Ok(id)
}

pub(crate) fn ask_aside(
    ctx: &ExecCtx,
    agent: AccountNumber,
    message_id: String,
    blocks: Vec<Block>,
) -> Result<QuickchatId, Error> {
    identity_contract::in_person(ctx)?;
    // where nobody keeps conversations the question would be lost
    ctx.env().role(messaging_trait::NAME)?;
    let opener = ctx.sender_account()?;
    let id = opened(ctx, agent, Title::of_a_question(&blocks))?;
    let wakes_it = messaging_trait::mentioned(&blocks).any(|account| account == agent)
        || being(ctx, opener)? == Some(Being::Person);
    let blocks = match wakes_it {
        true => blocks,
        false => tagging(agent, blocks),
    };
    let first = Post {
        at: Address::of(resource(ctx.env().program.as_str(), id)),
        message_id,
        said: Said::Blocks(blocks),
        author: Some(Principal::Account(opener)),
    };
    messaging_trait::post(ctx, first);
    Ok(id)
}

fn being(ctx: &QueryCtx, account: AccountNumber) -> Result<Option<Being>, Error> {
    use identity_contract::{Query, Reply};
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    match ctx.query::<Query, Reply>(&identity, &Query::Being { number: account })? {
        Reply::Being(being) => Ok(being),
        other => Err(::program::unexpected_reply(&identity, "Being", &other)),
    }
}

fn tagging(agent: AccountNumber, mut blocks: Vec<Block>) -> Vec<Block> {
    let tag = Span {
        text: format!("<@{agent}>"),
        marks: vec![Mark::Mention(Principal::Account(agent))],
    };
    match blocks.first_mut() {
        Some(Block::Paragraph(said)) => {
            said.splice(0..0, [tag, Span::plain(" ")]);
        }
        _ => blocks.insert(0, Block::Paragraph(vec![tag])),
    }
    blocks
}

fn titler(row: &QuickchatRow, sender: AccountNumber) -> Result<Titler, Error> {
    if sender == row.opener {
        return Ok(Titler::Opener);
    }
    if sender == row.agent {
        return Ok(Titler::Agent);
    }
    Err(unauthorized(format!(
        "only quickchat {}'s opener and its agent name it",
        row.id
    )))
}

pub(crate) fn retitle(ctx: &ExecCtx, id: QuickchatId, title: String) -> Result<(), Error> {
    let mut row = stored(ctx, id)?;
    let by = titler(&row, ctx.sender_account()?)?;
    let text = title.trim().to_owned();
    if text.is_empty() {
        return Err(invalid(
            "a quickchat's title is a few words of what it is about, not blank",
        ));
    }
    let unchanged = (row.title.as_ref()).is_some_and(|named| named.text == text);
    if unchanged {
        return Ok(());
    }
    let the_opener_named_it = matches!(
        row.title,
        Some(Title {
            by: Titler::Opener,
            ..
        })
    );
    let refused_to_the_agent = (by == Titler::Agent) & the_opener_named_it;
    if refused_to_the_agent {
        return Err(wrong_state(format!(
            "the person who opened quickchat {id} named it: only they rename it now"
        )));
    }
    row.title = Some(Title { text, by });
    QUICKCHATS.put(ctx, &id, &row);
    Ok(())
}

pub(crate) fn quickchat(ctx: &QueryCtx, id: QuickchatId) -> Result<Option<QuickchatRow>, Error> {
    match QUICKCHATS.get(ctx, &id)? {
        Some(row) => shown(ctx, row),
        None => Ok(None),
    }
}

pub(crate) fn mine(
    ctx: &QueryCtx,
    account: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<QuickchatRow>, Error> {
    if !ctx.reading()?.sees(Some(account)) {
        return Ok(PageResponse {
            height: ctx.env().height,
            items: Vec::new(),
            next: None,
        });
    }
    MINE.range_of(ctx, &account, page)?
        .try_map(|(_, inverted)| stored(ctx, newest_first(inverted)))
}

pub(crate) fn listed(
    ctx: &QueryCtx,
    account: AccountNumber,
    quickchats: &[QuickchatId],
) -> Result<Vec<QuickchatRow>, Error> {
    if !ctx.reading()?.sees(Some(account)) {
        return Ok(Vec::new());
    }
    (quickchats.iter())
        .filter(|id| MINE.has(ctx, &(account, newest_first(**id))))
        .map(|id| stored(ctx, *id))
        .collect()
}

pub(crate) fn link_previews(ctx: &QueryCtx, ask: LinkPreviews) -> Result<Labels, Error> {
    labels::answer(ctx, ask, |path| {
        let [id] = path else {
            return Ok(None);
        };
        let Ok(id) = id.parse::<QuickchatId>() else {
            return Ok(None);
        };
        let row = quickchat(ctx, id)?;
        Ok(row.map(|row| row.shown_title().to_owned()))
    })
}

pub(crate) fn titles(
    ctx: &QueryCtx,
    quickchats: &[QuickchatId],
) -> Result<Vec<(QuickchatId, Option<String>)>, Error> {
    let mut titled = Vec::new();
    for id in quickchats {
        if let Some(row) = quickchat(ctx, *id)? {
            titled.push((*id, row.title.map(|title| title.text)));
        }
    }
    Ok(titled)
}
