//! What pages answers conversations about its pages (who reads and posts on each, its title and
//! its blocks' names, where its objects sit) and the ops it sends there: Register, RegisterHearing,
//! RegisterPartLabel, RegisterPlaceOf, RegisterLinkPlace, its switches, a page's Retell, Follow,
//! and run edit entries.
use ::program::{AccountNumber, Error, ExecCtx, Principal, QueryCtx};
pub use pages_contract::discussed::*;

use borsh::BorshSerialize;
use conversations_contract::{
    Access, Carried, Hand, Held, Hooks, Notice, Posting, Readers, Switch, Tags,
};

use notifications_contract::{Change, Words, for_the_seat};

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

pub(crate) fn hooks(handing: bool) -> Hooks {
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

pub(crate) fn link(tail: &[String]) -> Option<conversations_contract::Linked> {
    let [page] = tail else {
        return None;
    };
    let page: PageId = page.parse().ok()?;
    Some(conversations_contract::Linked {
        kind: PAGE.to_owned(),
        id: page.to_string(),
        seq: None,
    })
}

pub(crate) fn link_place(tail: &[String]) -> Option<conversations_contract::Address> {
    let (page, block) = match tail {
        [page] => (page, None),
        [page, block] => (page, Some(block)),
        [page, block, comments] if comments == COMMENTS => (page, Some(block)),
        _ => return None,
    };
    let page: PageId = page.parse().ok()?;
    match block {
        Some(block) => Some(block_address(page, block.parse().ok()?)),
        None => Some(conversations_contract::Address::of(resource(page))),
    }
}

pub(crate) fn send(ctx: &ExecCtx, op: &conversations_contract::Op) {
    ctx.emit(CONVERSATIONS, op, ::program::Reply::None);
}

pub(crate) fn register(ctx: &ExecCtx) -> Result<(), Error> {
    let handing = crate::held::holds_history(ctx)?;
    let hooks = hooks(handing);
    send(ctx, &conversations_contract::Op::Register { hooks });
    let hearing = tags(
        &Query::Hearing {
            kind: String::new(),
            id: String::new(),
        },
        &Reply::Hearing(None),
    );
    send(
        ctx,
        &conversations_contract::Op::RegisterHearing { hearing },
    );
    send(
        ctx,
        &conversations_contract::Op::RegisterPartLabel {
            part_label: part_label_tags(),
        },
    );
    send(
        ctx,
        &conversations_contract::Op::RegisterPlaceOf {
            place_of: place_of_tags(),
        },
    );
    send(
        ctx,
        &conversations_contract::Op::RegisterLinkPlace {
            link_place: link_place_tags(),
        },
    );
    let switches = [(Switch::NotifyParent, true), (Switch::Threads, false)];
    for (switch, on) in switches {
        send(ctx, &conversations_contract::Op::Switch { switch, on });
    }
    Ok(())
}

pub(crate) fn part_label_tags() -> Tags {
    tags(
        &Query::PartLabel {
            kind: String::new(),
            id: String::new(),
            anchor: Vec::new(),
        },
        &Reply::Label(None),
    )
}

pub(crate) fn place_of_tags() -> Tags {
    tags(
        &Query::PlaceOf {
            kind: String::new(),
            id: String::new(),
        },
        &Reply::Place(None),
    )
}

pub(crate) fn link_place_tags() -> Tags {
    tags(&Query::LinkPlace { tail: Vec::new() }, &Reply::Place(None))
}

pub(crate) fn tell_edited(ctx: &ExecCtx, page: PageId, by: AccountNumber, run: u64) {
    let program = ctx.env().program.to_string();
    let (page_id, run) = (page.to_string(), run.to_string());
    let notice = Notice {
        kind: EDIT.to_owned(),
        group: format!("{page_id}.{run}"),
        subject: EDITED.to_owned(),
        link: ducklink::path(&program, &[&page_id, RUN, &run]),
        status: conversations_contract::message::Status::Note,
        detail: String::new(),
        concerns: Vec::new(),
    };
    let write = Carried::Notify {
        thread: None,
        message_id: conversations_contract::namespace::id(
            &program,
            &format!("{EDIT}.{page_id}.{run}"),
        ),
        notice,
        text: None,
    };
    let relay = conversations_contract::Op::Relay {
        resource: resource(page),
        author: Principal::Account(by),
        write,
    };
    send(ctx, &relay);
}

pub(crate) fn discuss(ctx: &ExecCtx) -> Result<(), Error> {
    register(ctx)?;
    if crate::held::holds_history(ctx)? {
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
    send(
        ctx,
        &conversations_contract::Op::Retell {
            kind: PAGE.to_owned(),
            id: page.to_string(),
        },
    );
}

pub(crate) fn follow(ctx: &ExecCtx, page: PageId, account: AccountNumber) {
    send(
        ctx,
        &conversations_contract::Op::Follow {
            resource: resource(page),
            account,
            following: true,
        },
    );
}

fn page_of(kind: &str, id: &str) -> Option<PageId> {
    let names_a_page = kind == PAGE;
    if !names_a_page {
        return None;
    }
    id.parse().ok()
}

pub(crate) fn discussable(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Access>, Error> {
    let Some(page) = page_of(kind, id) else {
        return Ok(None);
    };
    let Some(row) = PAGES.get(ctx, &page)? else {
        return Ok(None);
    };
    if !crate::kept::asked_by_its_conversation(ctx, page)? {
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
        group: None,
        posting,
        hears_posts: false,
        moving: crate::held::moving(ctx, page)?,
    }))
}

pub(crate) fn hearing(
    ctx: &QueryCtx,
    kind: &str,
    id: &str,
) -> Result<Option<conversations_contract::Hearing>, Error> {
    let Some(page) = page_of(kind, id) else {
        return Ok(None);
    };
    if !crate::kept::asked_by_its_conversation(ctx, page)? {
        return Ok(None);
    }
    let Some(row) = PAGES.get(ctx, &page)? else {
        return Ok(None);
    };
    Ok(Some(conversations_contract::Hearing {
        owner: Some(row.by),
        level: conversations_contract::Level::All,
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
    if !crate::kept::asked_by_its_conversation(ctx, page)? {
        return Ok(false);
    }
    if let Some(readers) = crate::kept::readers(ctx, page)? {
        return Ok(readers.contains(account));
    }
    Ok(rules::may_edit(*account, &row.place).is_ok())
}

pub(crate) fn label(
    ctx: &QueryCtx,
    kind: &str,
    id: &str,
) -> Result<Option<conversations_contract::Label>, Error> {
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
    Ok(title.map(|title| conversations_contract::Label { title, path }))
}

/// Filed under the page, and opened at the block or version that mentions its reader.
pub(crate) fn words(ctx: &QueryCtx, change: &Change) -> Result<Option<Words>, Error> {
    for_the_seat(ctx)?;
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

pub(crate) fn place_of(
    ctx: &QueryCtx,
    kind: &str,
    id: &str,
) -> Result<Option<conversations_contract::Address>, Error> {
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
        return Ok(Some(conversations_contract::Address::of(resource(page))));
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
    anchor: &[conversations_contract::Part],
) -> Result<Option<conversations_contract::Label>, Error> {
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
    Ok(Some(conversations_contract::Label {
        title: first_line,
        path: vec![page.to_string(), block.to_string(), COMMENTS.to_owned()],
    }))
}
