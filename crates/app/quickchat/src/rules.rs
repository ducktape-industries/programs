//! Opening numbers a quickchat with an agent, lists it for both its peers and has its opener follow
//! it; asking also titles it with its first message's first line and posts that message as the
//! opener, tagging its agent for an opener that is no person; one asked aside is on its agent's list
//! alone; what is said without a new one goes to the one its opener has going with the agent, until
//! the opener renews it; naming it is its two peers', the opener's final, and encrypted where what was
//! said is. One opened for a message is the same however often it is asked for by that message's id.
use ::program::{Error, ExecCtx, QueryCtx, invalid, not_found, unauthorized, wrong_state};

use crate::discussed::{quickchat_of, resource, shown};
use identity_role::{Nature, ReadingAccount as _, known};
use messaging_trait::{Block, Mark, News, Post, Said, Span};
use resource_trait::Address;
use store::labels::{self, Labels, LinkPreviews};
use written_trait::{Did, Written};

use crate::state::{GOING, MINE, NAMES, NEXT, OPENED_FOR, QUICKCHATS};
use crate::{
    AccountNumber, Op, PageRequest, PageResponse, Principal, QuickchatId, QuickchatRow, Stamp,
    Title, Titler, called, keyed,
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
    if !matches!(nature(ctx, agent)?, Some(Nature::Agent { .. })) {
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
    keyed::keyed(ctx, &row)?;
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
    may_be_said(ctx)?;
    let id = opened(ctx, agent, Title::of_a_question(&blocks))?;
    say_in(ctx, (id, agent), message_id, blocks)?;
    Ok(id)
}

pub(crate) fn open_for(
    ctx: &ExecCtx,
    agent: AccountNumber,
    message_id: String,
    is_aside: bool,
) -> Result<QuickchatId, Error> {
    let opener = ctx.sender_account()?;
    let opened_for = (opener, message_id);
    if let Some((id, aside)) = OPENED_FOR.get(ctx, &opened_for)? {
        if aside != is_aside || stored(ctx, id)?.agent != agent {
            return Err(invalid(
                "this message id already opened a different quickchat",
            ));
        }
        ctx.set_return_data(abi::encode(&id));
        return Ok(id);
    }
    let id = opened(ctx, agent, None)?;
    OPENED_FOR.put(ctx, &opened_for, &(id, is_aside));
    if !is_aside {
        list_for(ctx, opener, id);
    }
    Ok(id)
}

pub(crate) fn make_key(ctx: &ExecCtx, id: QuickchatId) -> Result<(), Error> {
    let row = stored(ctx, id)?;
    if ctx.sender_account()? != row.opener {
        return Err(unauthorized(format!(
            "only quickchat {id}'s opener has a key made for it: their devices make it"
        )));
    }
    keyed::keyed(ctx, &row)
}

/// Whether an op says something as its sender, which `may_be_said` judges.
pub(crate) fn says(op: &Op) -> bool {
    match op {
        Op::Ask { .. } | Op::AskAside { .. } | Op::Say { .. } => true,
        #[allow(deprecated)]
        Op::Open { .. }
        | Op::Retitle { .. }
        | Op::GoOn { .. }
        | Op::Renew { .. }
        | Op::CarryOn
        | Op::OpenFor { .. }
        | Op::MakeKey { .. }
        | Op::Name { .. }
        | Op::Register => false,
    }
}

/// Refused where nobody keeps conversations, since the words would be lost, and to whoever acts for
/// another.
fn may_be_said(ctx: &ExecCtx) -> Result<(), Error> {
    identity_role::in_person(ctx)?;
    ctx.env().role(messaging_trait::NAME)?;
    Ok(())
}

fn say_in(
    ctx: &ExecCtx,
    (id, agent): (QuickchatId, AccountNumber),
    message_id: String,
    blocks: Vec<Block>,
) -> Result<(), Error> {
    let opener = ctx.sender_account()?;
    let wakes_it = messaging_trait::mentioned(&blocks).any(|account| account == agent)
        || nature(ctx, opener)? == Some(Nature::Person);
    let blocks = match wakes_it {
        true => blocks,
        false => tagging(agent, blocks),
    };
    let said = Post {
        at: Address::of(resource(ctx.env().program.as_str(), id)),
        message_id,
        said: Said::Blocks(blocks),
        author: Some(Principal::Account(opener)),
    };
    messaging_trait::post(ctx, said);
    Ok(())
}

pub(crate) fn say(
    ctx: &ExecCtx,
    agent: AccountNumber,
    message_id: String,
    blocks: Vec<Block>,
) -> Result<QuickchatId, Error> {
    may_be_said(ctx)?;
    let title = Title::of_a_question(&blocks);
    let mut row = go_on(ctx, agent, title.clone())?;
    name_from_question(ctx, &mut row, title);
    say_in(ctx, (row.id, agent), message_id, blocks)?;
    Ok(row.id)
}

fn name_from_question(ctx: &ExecCtx, row: &mut QuickchatRow, title: Option<Title>) {
    let takes_a_title = row.title.is_none() && title.is_some();
    if takes_a_title {
        row.title = title;
        QUICKCHATS.put(ctx, &row.id, row);
    }
}

pub(crate) fn written(ctx: &ExecCtx, written: Written) -> Result<(), Error> {
    let at = &written.resource;
    let Some(mut row) = quickchat_of(ctx, &at.kind, &at.id)? else {
        return Ok(());
    };
    if row.title.is_some() || written.author != Principal::Account(row.opener) {
        return Ok(());
    }
    let Some(Did::Posted {
        blocks,
        notice: false,
        ..
    }) = written.did.read()
    else {
        return Ok(());
    };
    if keyed::is_encrypted(ctx, &row)? {
        return Ok(());
    }
    let Some(blocks) = blocks.read() else {
        return Ok(());
    };
    let Some(title) = Title::of_a_question(&blocks) else {
        return Ok(());
    };
    let just_the_wake_tag = title.text == agent_tag(row.agent)
        && messaging_trait::mentioned(&blocks).any(|account| account == row.agent)
        && nature(ctx, row.opener)? != Some(Nature::Person);
    if !just_the_wake_tag {
        name_from_question(ctx, &mut row, Some(title));
    }
    Ok(())
}

/// The quickchat the sender has going with `agent`, opened under this title where none is.
pub(crate) fn go_on(
    ctx: &ExecCtx,
    agent: AccountNumber,
    title: Option<Title>,
) -> Result<QuickchatRow, Error> {
    let opener = ctx.sender_account()?;
    if let Some(id) = GOING.get(ctx, &(opener, agent))?.flatten() {
        ctx.set_return_data(abi::encode(&id));
        let row = stored(ctx, id)?;
        keyed::keyed(ctx, &row)?;
        return Ok(row);
    }
    let id = opened(ctx, agent, title)?;
    list_for(ctx, opener, id);
    GOING.put(ctx, &(opener, agent), &Some(id));
    stored(ctx, id)
}

pub(crate) fn renew(ctx: &ExecCtx, id: QuickchatId) -> Result<(), Error> {
    let row = stored(ctx, id)?;
    if ctx.sender_account()? != row.opener {
        return Err(unauthorized(format!(
            "only quickchat {id}'s opener renews it: it is the one they have going with its agent"
        )));
    }
    let pair = (row.opener, row.agent);
    if GOING.get(ctx, &pair)?.flatten() == Some(id) {
        GOING.put(ctx, &pair, &None);
    }
    Ok(())
}

/// A page of what each account opened, the newest first, on its own list: the first met with an agent
/// is the one going, where that pair has none noted yet.
pub(crate) fn note_going_page(
    ctx: &ExecCtx,
    after: Option<&[u8]>,
    limit: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let listed = MINE.batch(ctx, after, limit)?;
    for ((account, inverted), ()) in &listed.rows {
        let row = stored(ctx, newest_first(*inverted))?;
        let pair = (row.opener, row.agent);
        let is_the_newest = (row.opener == *account) && GOING.get(ctx, &pair)?.is_none();
        if is_the_newest {
            GOING.put(ctx, &pair, &Some(row.id));
        }
    }
    Ok(listed.next)
}

pub(crate) fn going(
    ctx: &QueryCtx,
    account: AccountNumber,
    agent: AccountNumber,
) -> Result<Option<QuickchatRow>, Error> {
    if !ctx.reading()?.sees(Some(account)) {
        return Ok(None);
    }
    let going = GOING.get(ctx, &(account, agent))?.flatten();
    going.map(|id| stored(ctx, id)).transpose()
}

pub(crate) fn nature(ctx: &QueryCtx, account: AccountNumber) -> Result<Option<Nature>, Error> {
    Ok(known(ctx, account)?.and_then(|known| known.nature()))
}

fn agent_tag(agent: AccountNumber) -> String {
    format!("<@{agent}>")
}

fn tagging(agent: AccountNumber, mut blocks: Vec<Block>) -> Vec<Block> {
    let tag = Span {
        text: agent_tag(agent),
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

/// The name the opener gave stands.
fn may_name(id: QuickchatId, by: Titler, named: Option<&Title>) -> Result<(), Error> {
    let the_opener_named_it = named.is_some_and(|title| title.by == Titler::Opener);
    match (by == Titler::Agent) & the_opener_named_it {
        true => Err(wrong_state(format!(
            "the person who opened quickchat {id} named it: only they rename it now"
        ))),
        false => Ok(()),
    }
}

pub(crate) fn name(ctx: &ExecCtx, id: QuickchatId, words: String) -> Result<(), Error> {
    let row = stored(ctx, id)?;
    let sender = ctx.sender_account()?;
    let by = titler(&row, sender)?;
    if !keyed::is_encrypted(ctx, &row)? {
        return Err(wrong_state(format!(
            "nothing encrypted was said in quickchat {id} yet: Retitle names it"
        )));
    }
    let encrypted = NAMES.get(ctx, &id)?;
    may_name(id, by, encrypted.as_ref().or(row.title.as_ref()))?;
    keyed::may_stand(ctx, &row, sender, &words)?;
    NAMES.put(ctx, &id, &Title { text: words, by });
    Ok(())
}

pub(crate) fn names(
    ctx: &QueryCtx,
    quickchats: &[QuickchatId],
    page: &PageRequest,
) -> Result<crate::EncryptedNames, Error> {
    let scope = PageRequest::scope_of(&("names", quickchats));
    let rows = page.listing(ctx, scope)?.slice(quickchats)?;
    let names = rows.try_map(|id| {
        if quickchat(ctx, id)?.is_none() {
            return Ok(None);
        }
        let name = NAMES.get(ctx, &id)?.map(|title| title.text);
        Ok(Some((id, name)))
    })?;
    Ok(names.filter_map(|name| name).into())
}

pub(crate) fn retitle(ctx: &ExecCtx, id: QuickchatId, title: String) -> Result<(), Error> {
    let mut row = stored(ctx, id)?;
    let by = titler(&row, ctx.sender_account()?)?;
    if keyed::is_encrypted(ctx, &row)? {
        return Err(wrong_state(format!(
            "what is said in quickchat {id} is encrypted, so its name is too: a device of its person's names it with Name, and its agent with the tool name_conversation"
        )));
    }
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
    may_name(id, by, row.title.as_ref())?;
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
        row.map(|row| called::one(ctx, &row)).transpose()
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
