//! What pages answers of its pages to whoever talks about them (who reads and posts on each, its
//! title and its blocks' names, where its objects sit), what it tells whoever keeps the
//! conversations (who reads a page now, who follows it, each run of edits), and the hand-over of
//! the comments it kept before conversations did, which pages and conversations alone know.
use ::program::{AccountNumber, Error, ExecCtx, Principal, QueryCtx};
pub use pages_contract::discussed::*;

use borsh::BorshSerialize;
use conversations_contract::{Hand, Held, Hooks, Tags};
use messaging_trait::{News, Notice, Post, Said, Status};
use resource_trait::{
    Access, Address, Described, Hearing, Label, Level, Part, Posting, Readers, Resource, What,
};

use notifier_trait::{Change, Words};

use crate::state::{BLOCKS, PAGES};

use crate::{Op, PageId, Place, Query, Reply, rules};

const EDIT: &str = "edit";
const EDITED: &str = "Edited";
const CONVERSATIONS: &str = conversations_contract::PROGRAM;

fn tag(value: &impl BorshSerialize) -> u8 {
    abi::encode(value)[0]
}

fn tags(query: &Query, reply: &Reply) -> Tags {
    Tags {
        query: tag(query),
        reply: tag(reply),
    }
}

fn hooks(handing: bool) -> Hooks {
    let (kind, id) = (String::new(), String::new());
    Hooks {
        discussable: tags(
            &Query::Discussable {
                kind: kind.clone(),
                id: id.clone(),
            },
            &Reply::Discussable(None),
        ),
        may_post: Some(tags(
            &Query::MayPost {
                kind: kind.clone(),
                id: id.clone(),
                sender: Principal::Account(0),
            },
            &Reply::MayPost(false),
        )),
        told: None,
        link: Some(tags(&Query::Link { tail: vec![] }, &Reply::Link(None))),
        hand: handing.then(|| Hand {
            held: tags(
                &Query::Held { limit: 0 },
                &Reply::Held(Held {
                    rows: vec![],
                    through: vec![],
                }),
            ),
            handed: tag(&Op::Handed { through: vec![] }),
            holds: tags(
                &Query::Holds {
                    message_id: String::new(),
                },
                &Reply::Holds(false),
            ),
        }),
        label: Some(tags(&Query::Label { kind, id }, &Reply::Label(None))),
    }
}

pub(crate) fn link_place(tail: &[String]) -> Option<Address> {
    let (page, block) = match tail {
        [page] => (page, None),
        [page, block] => (page, Some(block)),
        [page, block, comments] if comments == COMMENTS => (page, Some(block)),
        _ => return None,
    };
    let page: PageId = page.parse().ok()?;
    match block {
        Some(block) => Some(block_address(page, block.parse().ok()?)),
        None => Some(Address::of(resource(page))),
    }
}

fn send(ctx: &ExecCtx, op: &conversations_contract::Op) {
    ctx.emit(CONVERSATIONS, op, ::program::Reply::None);
}

/// Asks conversations for the older comments pages still holds, page by page, for as long as it does.
fn register(ctx: &ExecCtx) -> Result<(), Error> {
    let hooks = hooks(crate::held::holds_history(ctx)?);
    send(ctx, &conversations_contract::Op::Register { hooks });
    Ok(())
}

pub(crate) fn tell_edited(ctx: &ExecCtx, page: PageId, by: AccountNumber, run: u64) {
    let program = ctx.env().program.to_string();
    let (page_id, run) = (page.to_string(), run.to_string());
    let notice = Notice {
        kind: EDIT.to_owned(),
        group: format!("{page_id}.{run}"),
        subject: EDITED.to_owned(),
        link: ducklink::path(&program, &[&page_id, RUN, &run]),
        status: Status::Note,
        detail: String::new(),
        concerns: Vec::new(),
    };
    let post = Post {
        at: Address::of(resource(page)),
        message_id: messaging_trait::message_id(&program, &format!("{EDIT}.{page_id}.{run}")),
        said: Said::Notice {
            notice,
            text: None,
            by: None,
        },
        author: Some(Principal::Account(by)),
    };
    messaging_trait::post(ctx, post);
}

pub(crate) fn offer_history(ctx: &ExecCtx) -> Result<(), Error> {
    if crate::held::holds_history(ctx)? {
        register(ctx)?;
        let offer = ownership_contract::Op::Offer {
            to: CONVERSATIONS.into(),
        };
        crate::held::tell_ownership(ctx, &offer)?;
    }
    Ok(())
}

pub(crate) fn hand_over(ctx: &ExecCtx, after: Option<Vec<u8>>) -> Result<bool, Error> {
    let left = crate::held::holds_history(ctx)?;
    match (left, after) {
        (true, _) => {
            let take = conversations_contract::Op::Move {
                program: ctx.env().program.to_string(),
                limit: 50,
            };
            send(ctx, &take);
        }
        (false, Some(_)) => {
            crate::held::all_handed(ctx)?;
            register(ctx)?;
        }
        (false, None) => {}
    }
    Ok(left)
}

pub(crate) fn retell(ctx: &ExecCtx, page: PageId) {
    messaging_trait::changed(ctx, resource(page), News::Access);
}

pub(crate) fn follow(ctx: &ExecCtx, page: PageId, account: AccountNumber) {
    messaging_trait::changed(ctx, resource(page), News::Joined(account));
}

fn page_of(kind: &str, id: &str) -> Option<PageId> {
    let names_a_page = kind == PAGE;
    if !names_a_page {
        return None;
    }
    id.parse().ok()
}

pub(crate) fn access(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Access>, Error> {
    let Some(page) = page_of(kind, id) else {
        return Ok(None);
    };
    let Some(row) = PAGES.get(ctx, &page)? else {
        return Ok(None);
    };
    if !crate::kept::tells_its_readers(ctx, page)? {
        return Ok(None);
    }
    let kept_to = crate::kept::readers(ctx, page)?;
    let posting = match (rules::removed(ctx, &row)?, &row.place, &kept_to) {
        (true, _, _) => Posting::Closed,
        (false, _, Some(_)) => Posting::Asked,
        (false, Place::Shared, None) => Posting::Anyone,
        (false, Place::Home(_), None) => Posting::Asked,
    };
    Ok(Some(Access {
        readers: kept_to.map_or(Readers::Anyone, Readers::Peers),
        posting,
        hearing: Some(Hearing {
            owner: Some(row.by),
            level: Level::All,
        }),
        apart: false,
        threads: false,
        tells_around: true,
        rules: None,
    }))
}

pub(crate) fn discussable(
    ctx: &QueryCtx,
    kind: &str,
    id: &str,
) -> Result<Option<conversations_contract::Access>, Error> {
    let (Some(page), Some(access)) = (page_of(kind, id), access(ctx, kind, id)?) else {
        return Ok(None);
    };
    Ok(Some(conversations_contract::Access {
        moving: crate::held::moving(ctx, page)?,
        ..access.into()
    }))
}

pub(crate) fn may_post(
    ctx: &QueryCtx,
    kind: &str,
    id: &str,
    sender: &Principal,
) -> Result<bool, Error> {
    let (Some(page), Principal::Account(account)) = (page_of(kind, id), sender) else {
        return Ok(false);
    };
    let Some(row) = rules::live(ctx, page)? else {
        return Ok(false);
    };
    if !crate::kept::tells_its_readers(ctx, page)? {
        return Ok(false);
    }
    if let Some(readers) = crate::kept::readers(ctx, page)? {
        return Ok(readers.contains(account));
    }
    Ok(rules::is_open_to(*account, &row.place))
}

pub(crate) fn label(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Label>, Error> {
    let Some(path) = link_path(kind, id) else {
        return Ok(None);
    };
    let its_conversation_asks = match page_of(kind, id) {
        Some(page) => crate::kept::asked_by_its_conversation(ctx, page)?,
        None => false,
    };
    let title = match its_conversation_asks {
        true => rules::link_label(ctx, &path)?,
        false => crate::kept::link_label(ctx, &path)?,
    };
    Ok(title.map(|title| Label { title, path }))
}

/// Filed under the page, and opened at the block or version that mentions its reader.
pub(crate) fn words(ctx: &QueryCtx, change: &Change) -> Result<Option<Words>, Error> {
    let object = &change.source.object;
    let Some(path) = link_path(object.kind(), object.id()) else {
        return Ok(None);
    };
    let page = &path[..1];
    let Some(title) = crate::kept::link_label(ctx, page)? else {
        return Ok(None);
    };
    let program = &ctx.env().program;
    let words = |path: &[String]| {
        let (called, told) = (title.clone(), change.reason.said());
        Words::of(program, path, called, title.clone(), told)
    };
    Ok(Some(Words {
        link: words(&path).link,
        ..words(page)
    }))
}

fn link_path(kind: &str, id: &str) -> Option<Vec<String>> {
    let parts = match kind {
        PAGE => vec![id],
        BLOCK => {
            let (page, block) = id.split_once('.')?;
            vec![page, block]
        }
        crate::notes::VERSION => {
            let (page, n) = id.split_once(".v")?;
            vec![page, "v", n]
        }
        _ => return None,
    };
    Some(parts.into_iter().map(str::to_owned).collect())
}

pub(crate) fn place_of(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Address>, Error> {
    let Some(path) = link_path(kind, id) else {
        return Ok(None);
    };
    let Ok(page) = path[0].parse::<PageId>() else {
        return Ok(None);
    };
    if rules::live(ctx, page)?.is_none() {
        return Ok(None);
    }
    if !crate::kept::asked_by_its_conversation(ctx, page)? {
        return Ok(None);
    }
    if kind != BLOCK {
        return Ok(Some(Address::of(resource(page))));
    }
    let Ok(block) = path[1].parse::<crate::BlockId>() else {
        return Ok(None);
    };
    let held = BLOCKS.has(ctx, &(page, block));
    Ok(held.then(|| block_address(page, block)))
}

pub(crate) fn part_label(
    ctx: &QueryCtx,
    kind: &str,
    id: &str,
    anchor: &[Part],
) -> Result<Option<Label>, Error> {
    let Some(page) = page_of(kind, id) else {
        return Ok(None);
    };
    if !crate::kept::asked_by_its_conversation(ctx, page)? {
        return Ok(None);
    }
    let [part] = anchor else {
        return Ok(None);
    };
    let names_a_block = part.kind == BLOCK;
    if !names_a_block {
        return Ok(None);
    }
    let Ok(block) = part.id.parse::<crate::BlockId>() else {
        return Ok(None);
    };
    if rules::live(ctx, page)?.is_none() {
        return Ok(None);
    }
    let Some(row) = BLOCKS.get(ctx, &(page, block))? else {
        return Ok(None);
    };
    let first_line = row.text.lines().next().unwrap_or_default().to_owned();
    Ok(Some(Label {
        title: first_line,
        path: vec![page.to_string(), block.to_string(), COMMENTS.to_owned()],
    }))
}

pub(crate) fn describe(ctx: &QueryCtx, what: What) -> Result<Option<Described>, Error> {
    let env = ctx.env();
    let program = env.program.as_str();
    let (at, label) = match what {
        What::Object { kind, id, part } if part.is_empty() => {
            let at = place_of(ctx, &kind, &id)?;
            let itself = Address::of(Resource::new(program, &kind, &id));
            (at.unwrap_or(itself), label(ctx, &kind, &id)?)
        }
        What::Object { kind, id, part } => {
            let label = part_label(ctx, &kind, &id, &part)?;
            (Address::at(Resource::new(program, &kind, &id), part), label)
        }
        What::Link { tail } => {
            let Some(at) = link_place(&tail) else {
                return Ok(None);
            };
            return Ok(Some(Described {
                at,
                seq: None,
                label: None,
            }));
        }
    };
    Ok(label.map(|label| Described {
        at,
        seq: None,
        label: Some(label),
    }))
}
