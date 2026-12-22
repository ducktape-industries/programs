//! What each op checks and writes and each query answers: opening numbers a quickchat, lists it
//! for both its peers and binds its agent, asking also titles it with its first message's first
//! line and posts that message as the opener; naming it is its two peers', the opener's final.
use ::program::{Error, ExecCtx, QueryCtx, invalid, not_found, unauthorized, wrong_state};

use crate::discussed::{bind, follow, post_as, shown};
use identity_contract::ReadingAccount as _;

use crate::state::{MINE, NEXT, QUICKCHATS};
use crate::{
    AccountNumber, PageRequest, PageResponse, QuickchatId, QuickchatRow, Stamp, Title, Titler,
};

pub(crate) fn newest_first(quickchat: QuickchatId) -> QuickchatId {
    QuickchatId::MAX - quickchat
}

fn stored(ctx: &QueryCtx, id: QuickchatId) -> Result<QuickchatRow, Error> {
    QUICKCHATS
        .get(ctx, &id)?
        .ok_or_else(|| not_found(format!("there is no quickchat {id}")))
}

pub(crate) fn open(ctx: &ExecCtx, agent: AccountNumber) -> Result<QuickchatId, Error> {
    open_titled(ctx, agent, None)
}

fn open_titled(
    ctx: &ExecCtx,
    agent: AccountNumber,
    title: Option<Title>,
) -> Result<QuickchatId, Error> {
    let opener = ctx.sender_account()?;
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
    MINE.insert(ctx, &(opener, newest_first(id)));
    MINE.insert(ctx, &(agent, newest_first(id)));
    follow(ctx, id, opener);
    bind(ctx, id, agent);
    ctx.set_return_data(abi::encode(&id));
    Ok(id)
}

pub(crate) fn ask(
    ctx: &ExecCtx,
    agent: AccountNumber,
    message_id: String,
    blocks: Vec<conversations_contract::Block>,
) -> Result<QuickchatId, Error> {
    let id = open_titled(ctx, agent, titled_by_its_question(&blocks))?;
    post_as(ctx, id, ctx.sender_account()?, message_id, blocks);
    Ok(id)
}

fn titled_by_its_question(blocks: &[conversations_contract::Block]) -> Option<Title> {
    let said = conversations_contract::plain_text(blocks);
    let first_line = said.lines().map(str::trim).find(|line| !line.is_empty())?;
    Some(Title {
        text: first_line.to_owned(),
        by: Titler::Question,
    })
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
        return Err(invalid("a quickchat's title is not blank"));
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
