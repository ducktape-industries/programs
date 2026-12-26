//! One function per message [`Op`](crate::Op), each named by the program's match. Each checks
//! first (`rules`, and whether the resource's program lets the sender post), then writes, so a
//! refused op leaves the store as it found it.
use identity_contract::{AsksAccount as _, RequireAccount as _};

use ::program::{Error, ExecCtx, invalid, unauthorized, wrong_state};

use abi::open::Open;

use crate::attributed::report;
use crate::listen::note;
use crate::mentions::resolve_typed;
use crate::rules;
use crate::state::{
    ANSWERED, HEADS, MESSAGE_IDS, REACTIONS, REPLIES, ROOTS, message, newest_first, put_message,
    rooted, toggle,
};
use crate::{Block, Carried, MsgRow, Notice, Principal, Reaction, Resource, Writing, Written};

pub(crate) fn post(
    ctx: &ExecCtx,
    sender: &Principal,
    root_key: String,
    message_id: String,
    blocks: Vec<Block>,
    thread: Option<u64>,
) -> Result<(), Error> {
    post_placed(ctx, sender, root_key, message_id, blocks, thread, false)
}

pub(crate) fn post_placed(
    ctx: &ExecCtx,
    sender: &Principal,
    root_key: String,
    message_id: String,
    blocks: Vec<Block>,
    thread: Option<u64>,
    in_timeline: bool,
) -> Result<(), Error> {
    rules::no_notice(&blocks)?;
    let blocks = crate::citations::normalize(&blocks, &[]);
    write_placed(
        ctx,
        sender,
        root_key,
        message_id,
        blocks,
        thread,
        in_timeline,
    )
}

pub(crate) fn noticed(
    ctx: &ExecCtx,
    notice: Notice,
    text: Option<String>,
) -> Result<Vec<Block>, Error> {
    rules::notice(ctx, &notice)?;
    let said = text.filter(|text| !text.trim().is_empty());
    let body = said.map(|text| crate::parse_message(&text));
    let blocks = std::iter::once(Block::Notice(notice)).chain(body.into_iter().flatten());
    Ok(blocks.collect())
}

pub(crate) fn notify_with(
    ctx: &ExecCtx,
    sender: &Principal,
    root_key: String,
    message_id: String,
    thread: Option<u64>,
    blocks: Vec<Block>,
    by: Option<Principal>,
) -> Result<(), Error> {
    match &by {
        Some(Principal::Account(account)) if crate::is_foreign(*account) => {
            return Err(invalid(
                "by names who acted: an account of this network, never a user of another",
            ));
        }
        Some(Principal::Account(account)) => ctx.require_account(*account)?,
        Some(Principal::Root) => {
            return Err(invalid("by names who acted: an account, never root"));
        }
        None => {}
    }
    write_placed(
        ctx,
        sender,
        root_key.clone(),
        message_id.clone(),
        blocks,
        thread,
        false,
    )?;
    let Some(by) = by else {
        return Ok(());
    };
    let Some((_, seq)) = MESSAGE_IDS.get(ctx, &message_id)? else {
        return Err(wrong_state(format!("notice {message_id} was not written")));
    };
    let row = message(ctx, &root_key, seq)?;
    let discussion = crate::discussion::of(ctx, &row)?;
    crate::discussion::take_part(ctx, &discussion, by, seq)
}

pub(crate) fn write_placed(
    ctx: &ExecCtx,
    sender: &Principal,
    root_key: String,
    message_id: String,
    blocks: Vec<Block>,
    thread: Option<u64>,
    in_timeline: bool,
) -> Result<(), Error> {
    rules::id("message_id", &message_id)?;
    rules::namespace(&message_id, ctx)?;
    crate::opened::may_post(ctx, &root_key, sender)?;
    store_placed(
        ctx,
        sender,
        root_key,
        message_id,
        blocks,
        thread,
        in_timeline,
    )
}

pub(crate) fn store(
    ctx: &ExecCtx,
    author: &Principal,
    root_key: String,
    message_id: String,
    blocks: Vec<Block>,
    thread: Option<u64>,
) -> Result<(), Error> {
    rules::id("message_id", &message_id)?;
    crate::opened::opened(ctx, &root_key)?;
    store_placed(ctx, author, root_key, message_id, blocks, thread, false)
}

fn store_placed(
    ctx: &ExecCtx,
    sender: &Principal,
    root_key: String,
    message_id: String,
    blocks: Vec<Block>,
    thread: Option<u64>,
    in_timeline: bool,
) -> Result<(), Error> {
    let thread = rooted(ctx, &root_key, thread)?;
    let blocks = resolve_typed(ctx, &root_key, blocks)?;
    let row = place(
        ctx,
        sender,
        root_key,
        message_id,
        blocks,
        thread,
        in_timeline,
    )?;
    note(ctx, &row)?;
    report(ctx, sender, None, &row)?;
    crate::leases::release(ctx, sender, &row.root_key, thread)?;
    tell(ctx, &row.author, &row, posted(ctx, &row)?)
}

fn tell(ctx: &ExecCtx, author: &Principal, row: &MsgRow, writing: Writing) -> Result<(), Error> {
    let Some(resource) = Resource::of_key(&row.root_key) else {
        return Ok(());
    };
    if let Writing::Posted {
        notice, mentions, ..
    } = &writing
    {
        let posted = crate::Posted {
            resource: resource.clone(),
            seq: row.seq,
            message_id: row.message_id.clone(),
            author: author.clone(),
            thread: row.thread,
            mentions: mentions.clone(),
            notice: *notice,
        };
        crate::opened::announce_post(ctx, &row.root_key, posted)?;
    }
    let written = Written {
        kind: resource.kind,
        id: resource.id,
        seq: row.seq,
        message_id: row.message_id.clone(),
        author: author.clone(),
        writing: writing.into(),
    };
    crate::opened::tell_program(ctx, &row.root_key, written)
}

fn posted(ctx: &ExecCtx, row: &MsgRow) -> Result<Writing, Error> {
    let thread = match row.thread {
        Some(root) => Some(message(ctx, &row.root_key, root)?.message_id),
        None => None,
    };
    Ok(Writing::Posted {
        thread,
        blocks: Open::of(&row.blocks),
        notice: row.notice().is_some(),
        mentions: crate::attributed::mentioned(&row.blocks).collect(),
    })
}

fn named(ctx: &ExecCtx, root_key: &str, message_id: &str) -> Result<u64, Error> {
    match MESSAGE_IDS.get(ctx, &message_id.to_owned())? {
        Some((at, seq)) if at == root_key => Ok(seq),
        Some(_) | None => Err(::program::not_found(format!(
            "{root_key} holds no message {message_id}"
        ))),
    }
}

fn authored(ctx: &ExecCtx, root_key: &str, seq: u64, author: &Principal) -> Result<(), Error> {
    match message(ctx, root_key, seq)?.author == *author {
        true => Ok(()),
        false => Err(::program::unauthorized(format!(
            "message {seq} in {root_key} is another's: a relayed edit or delete is its author's own"
        ))),
    }
}

pub(crate) fn relay(
    ctx: &ExecCtx,
    author: &Principal,
    root_key: String,
    write: Carried,
) -> Result<(), Error> {
    let thread_of =
        |thread: Option<String>| thread.map(|root| named(ctx, &root_key, &root)).transpose();
    match write {
        Carried::Post {
            thread,
            message_id,
            blocks,
        } => {
            rules::no_notice(&blocks)?;
            let thread = thread_of(thread)?;
            crate::opened::may_post(ctx, &root_key, author)?;
            store(ctx, author, root_key, message_id, blocks, thread)
        }
        Carried::Notify {
            thread,
            message_id,
            notice,
            text,
        } => {
            let thread = thread_of(thread)?;
            let blocks = noticed(ctx, notice, text)?;
            rules::id("message_id", &message_id)?;
            crate::opened::opened(ctx, &root_key)?;
            let thread = rooted(ctx, &root_key, thread)?;
            place(ctx, author, root_key, message_id, blocks, thread, false)?;
            Ok(())
        }
        Carried::Edit {
            message_id,
            blocks,
            base_rev,
        } => {
            let seq = named(ctx, &root_key, &message_id)?;
            authored(ctx, &root_key, seq, author)?;
            edit(ctx, author, &root_key, seq, blocks, base_rev)
        }
        Carried::Delete { message_id } => {
            let seq = named(ctx, &root_key, &message_id)?;
            authored(ctx, &root_key, seq, author)?;
            delete(ctx, author, &root_key, seq)
        }
        Carried::React {
            message_id,
            emoji,
            on,
        } => {
            let seq = named(ctx, &root_key, &message_id)?;
            react(ctx, author, &root_key, seq, &emoji, on)
        }
        Carried::Sealed {
            thread,
            message_id,
            message,
        } => {
            let thread = thread_of(thread)?;
            crate::across::post(ctx, author, root_key, message_id, &message, thread)
        }
    }
}

pub(crate) fn place(
    ctx: &ExecCtx,
    author: &Principal,
    root_key: String,
    message_id: String,
    blocks: Vec<Block>,
    thread: Option<u64>,
    in_timeline: bool,
) -> Result<MsgRow, Error> {
    crate::opened::may_thread(ctx, &root_key, thread)?;
    let row = placed(
        ctx,
        author,
        root_key,
        message_id,
        blocks,
        thread,
        in_timeline,
    )?;
    crate::parent::tell(ctx, &row)?;
    Ok(row)
}

pub(crate) fn placed(
    ctx: &ExecCtx,
    author: &Principal,
    root_key: String,
    message_id: String,
    blocks: Vec<Block>,
    thread: Option<u64>,
    in_timeline: bool,
) -> Result<MsgRow, Error> {
    crate::opened::unclaimed(ctx, &message_id)?;
    let seq = HEADS
        .get(ctx, &crate::state::seq_key(&root_key))?
        .unwrap_or(0)
        + 1;
    let row = MsgRow {
        root_key: root_key.clone(),
        seq,
        message_id: message_id.clone(),
        height: ctx.env().height,
        time: ctx.env().time,
        blocks,
        thread,
        ..MsgRow::by(author.clone())
    };
    if let Some(root) = thread {
        answer(ctx, &root_key, root, seq)?;
    }
    if thread.is_none() || in_timeline {
        ROOTS.insert(ctx, &(root_key.clone(), newest_first(seq)));
    }
    crate::state::note_part(ctx, &root_key, seq, thread.is_none() || in_timeline)?;
    crate::spoken::noted(ctx, &row, in_timeline)?;
    crate::started::noted(ctx, &row);
    put_message(ctx, &row)?;
    if let Some(client) = ctx.client() {
        crate::state::CLIENTS.put(ctx, &(crate::state::seq_key(&root_key), seq), &client);
    }
    MESSAGE_IDS.put(ctx, &message_id, &(root_key.clone(), seq));
    HEADS.put(ctx, &crate::state::seq_key(&root_key), &seq);
    crate::voices::ask(ctx, &row, &[])?;
    Ok(row)
}

fn answer(ctx: &ExecCtx, root_key: &str, root: u64, seq: u64) -> Result<(), Error> {
    let mut row = message(ctx, root_key, root)?;
    forget_answer(ctx, &row);
    let root_key = crate::state::seq_key(root_key);
    let answered = (root_key.clone(), row.author.clone(), newest_first(seq));
    ANSWERED.put(ctx, &answered, &root);
    REPLIES.insert(ctx, &(root_key.clone(), root, seq));
    row.reply_count += 1;
    row.last_reply_seq = Some(seq);
    put_message(ctx, &row)?;
    Ok(())
}

fn forget_answer(ctx: &ExecCtx, root: &MsgRow) {
    if let Some(last) = root.last_reply_seq {
        let key = (
            crate::state::seq_key(&root.root_key),
            root.author.clone(),
            newest_first(last),
        );
        ANSWERED.remove(ctx, &key);
    }
}

pub(crate) fn touch_message_for_author_policy(ctx: &ExecCtx, row: &MsgRow) -> Result<(), Error> {
    if let Some(at) = MESSAGE_IDS.get(ctx, &row.message_id)? {
        MESSAGE_IDS.put(ctx, &row.message_id, &at);
    }
    Ok(())
}

pub(crate) fn edit(
    ctx: &ExecCtx,
    sender: &Principal,
    root_key: &str,
    seq: u64,
    blocks: Vec<Block>,
    base_rev: Option<u32>,
) -> Result<(), Error> {
    let (old, blocks) = rewritten(ctx, sender, root_key, seq, blocks)?;
    keep_edit(ctx, sender, old, blocks, base_rev)
}

pub(crate) fn edit_over(
    ctx: &ExecCtx,
    sender: &Principal,
    root_key: &str,
    seq: u64,
    blocks: Vec<Block>,
    over: &[Block],
) -> Result<(), Error> {
    let (old, written) = rewritten(ctx, sender, root_key, seq, blocks)?;
    let is_said_already = old.blocks == written;
    let is_over_what_stands = crate::joined::says_the_same(over, &old.blocks);
    let blocks = match is_said_already | is_over_what_stands {
        true => written,
        false => {
            let joined = crate::joined::of(over, &old.blocks, &written);
            settled(ctx, root_key, &old, joined)?
        }
    };
    if old.blocks == blocks {
        return touch_message_for_author_policy(ctx, &old);
    }
    let base_rev = Some(old.rev);
    keep_edit(ctx, sender, old, blocks, base_rev)
}

fn rewritten(
    ctx: &ExecCtx,
    sender: &Principal,
    root_key: &str,
    seq: u64,
    blocks: Vec<Block>,
) -> Result<(MsgRow, Vec<Block>), Error> {
    crate::opened::may_post(ctx, root_key, sender)?;
    let old = message(ctx, root_key, seq)?;
    rules::standing(&old)?;
    rules::not_a_notice(&old)?;
    rules::no_notice(&blocks)?;
    let blocks = settled(ctx, root_key, &old, blocks)?;
    Ok((old, blocks))
}

fn settled(
    ctx: &ExecCtx,
    root_key: &str,
    old: &MsgRow,
    blocks: Vec<Block>,
) -> Result<Vec<Block>, Error> {
    let sources = crate::citations::sources(&old.blocks);
    let blocks = crate::citations::normalize(&blocks, &sources);
    resolve_typed(ctx, root_key, blocks)
}

fn keep_edit(
    ctx: &ExecCtx,
    sender: &Principal,
    old: MsgRow,
    blocks: Vec<Block>,
    base_rev: Option<u32>,
) -> Result<(), Error> {
    let row = MsgRow {
        blocks,
        rev: old.rev + 1,
        edited: true,
        edited_at: Some(ctx.env().time),
        base_rev,
        ..old.clone()
    };
    crate::attached::unfile(ctx, &old, &row)?;
    put_message(ctx, &row)?;
    crate::voices::ask(ctx, &row, &old.blocks)?;
    touch_message_for_author_policy(ctx, &old)?;
    note(ctx, &row)?;
    report(ctx, sender, Some(&old), &row)?;
    tell(
        ctx,
        sender,
        &row,
        Writing::Edited {
            blocks: Open::of(&row.blocks),
            base_rev,
        },
    )
}

fn ask_its_author(ctx: &ExecCtx, row: &MsgRow) -> Result<String, Error> {
    match row.author.account() {
        Some(author) => ctx.ask_account_to_sign(author, "this op"),
        None => Ok("The network itself wrote this one, and nobody signs for it".to_owned()),
    }
}

pub(crate) fn delete(
    ctx: &ExecCtx,
    sender: &Principal,
    root_key: &str,
    seq: u64,
) -> Result<(), Error> {
    let old = message(ctx, root_key, seq)?;
    if old.deleted {
        return Ok(());
    }
    match old.author == *sender {
        true => touch_message_for_author_policy(ctx, &old)?,
        false => {
            let resource = Resource::of_key(root_key)
                .ok_or_else(|| invalid(format!("{root_key} names no resource")))?;
            if !crate::gate::moderates(ctx, &resource)? {
                let next = ask_its_author(ctx, &old)?;
                return Err(unauthorized(format!(
                    "a message is deleted by its author, by an account that operates the network (identity's Operators), or by whoever moderates the place, through an op of {} (chat's is DeleteMessage, a room's owner's). {next}",
                    resource.program
                )));
            }
        }
    }
    let reacted = REACTIONS.scan(
        ctx,
        REACTIONS.prefix_of(&(crate::state::seq_key(root_key), seq)),
    )?;
    let mut withdrawn = Vec::new();
    for key in reacted {
        let (_, _, emoji, reactor) = &key;
        withdrawn.extend(crate::attributed::reaction(
            ctx, reactor, &old, emoji, false,
        )?);
        REACTIONS.remove(ctx, &key);
    }
    crate::attributed::reacted(ctx, withdrawn);
    let tombstone = MsgRow {
        blocks: Vec::new(),
        reactions: Vec::new(),
        deleted: true,
        ..old.clone()
    };
    let kept = (crate::state::seq_key(root_key), seq);
    crate::state::SEALED_BODIES.remove(ctx, &kept);
    crate::state::MLS_BODIES.remove(ctx, &kept);
    crate::started::forgotten(ctx, &old);
    crate::attached::unfile(ctx, &old, &tombstone)?;
    put_message(ctx, &tombstone)?;
    if let Some(root) = old.thread {
        let mut root = message(ctx, root_key, root)?;
        root.reply_count = root.reply_count.saturating_sub(1);
        put_message(ctx, &root)?;
    }
    report(ctx, sender, Some(&old), &tombstone)?;
    tell(ctx, sender, &tombstone, Writing::Deleted)
}

pub(crate) fn react(
    ctx: &ExecCtx,
    sender: &Principal,
    root_key: &str,
    seq: u64,
    emoji: &str,
    on: bool,
) -> Result<(), Error> {
    rules::emoji(emoji)?;
    crate::opened::may_post(ctx, root_key, sender)?;
    let mut row = message(ctx, root_key, seq)?;
    let key = (
        crate::state::seq_key(root_key),
        seq,
        emoji.to_owned(),
        sender.clone(),
    );
    let was_on = REACTIONS.has(ctx, &key);
    let is_off_already = !on & !was_on;
    if is_off_already {
        return Ok(());
    }
    rules::standing(&row)?;
    if was_on == on {
        return Ok(());
    }
    match on {
        true => count_in(&mut row.reactions, emoji),
        false => count_out(&mut row.reactions, emoji),
    }
    toggle(ctx, &REACTIONS, &key, on);
    put_message(ctx, &row)?;
    let told = crate::attributed::reaction(ctx, sender, &row, emoji, on)?;
    crate::attributed::reacted(ctx, told.into_iter().collect());
    tell(
        ctx,
        sender,
        &row,
        Writing::Reacted {
            emoji: emoji.to_owned(),
            on,
        },
    )
}

fn count_in(reactions: &mut Vec<Reaction>, emoji: &str) {
    if let Some(reaction) = reactions.iter_mut().find(|r| r.emoji == emoji) {
        reaction.count += 1;
        return;
    }
    reactions.push(Reaction {
        emoji: emoji.to_owned(),
        count: 1,
        reacted_by_me: false,
    });
    reactions.sort_by(|a, b| a.emoji.cmp(&b.emoji));
}

fn count_out(reactions: &mut Vec<Reaction>, emoji: &str) {
    if let Some(at) = reactions.iter().position(|r| r.emoji == emoji) {
        reactions[at].count -= 1;
        if reactions[at].count == 0 {
            reactions.remove(at);
        }
    }
}
