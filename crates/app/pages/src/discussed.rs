//! What pages answers conversations about its pages (who reads and posts on each, its title and
//! its blocks' names) and the ops it sends there: Register, RegisterHearingAt, RegisterPartLabel and
//! its switches, a page's Retell, Follow for whom a page concerns, and a run's edit entry.
use ::program::{AccountNumber, Error, ExecCtx, Principal, QueryCtx};
use borsh::BorshSerialize;
use conversations::{Access, Carried, Hand, Held, Hooks, Notice, Posting, Readers, Switch, Tags};

use crate::state::{BLOCKS, PAGES};
use crate::{Op, PageId, Place, Query, Reply, TITLE, rules};

pub const PAGE: &str = "page";
pub const BLOCK: &str = "block";
pub const RUN: &str = "run";
pub const COMMENTS: &str = "comments";
const EDIT: &str = "edit";
const EDITED: &str = "Edited";
const CONVERSATIONS: &str = conversations::PROGRAM;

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

pub(crate) fn link(tail: &[String]) -> Option<conversations::Linked> {
    let [page] = tail else {
        return None;
    };
    let page: PageId = page.parse().ok()?;
    Some(conversations::Linked {
        kind: PAGE.to_owned(),
        id: page.to_string(),
        seq: None,
    })
}

pub fn resource(page: PageId) -> conversations::Resource {
    conversations::Resource::new(crate::PROGRAM, PAGE, &page.to_string())
}

pub fn block_address(page: PageId, block: crate::BlockId) -> conversations::Address {
    if block == TITLE {
        return conversations::Address::of(resource(page));
    }
    let part = conversations::Part::new(BLOCK, &block.to_string());
    conversations::Address::at(resource(page), vec![part])
}

pub(crate) fn send(ctx: &ExecCtx, op: &conversations::Op) {
    ctx.emit(CONVERSATIONS, op, ::program::Reply::None);
}

pub(crate) fn register(ctx: &ExecCtx) -> Result<(), Error> {
    let handing = crate::held::holds_history(ctx)?;
    let hooks = hooks(handing);
    send(ctx, &conversations::Op::Register { hooks });
    let hearing = tags(
        &Query::Hearing {
            kind: String::new(),
            id: String::new(),
        },
        &Reply::Hearing(None),
    );
    send(
        ctx,
        &conversations::Op::RegisterHearingAt {
            hearing,
            top_level: conversations::TopLevel::AsThread,
        },
    );
    send(
        ctx,
        &conversations::Op::RegisterPartLabel {
            part_label: part_label_tags(),
        },
    );
    let switches = [(Switch::NotifyParent, true), (Switch::Threads, false)];
    for (switch, on) in switches {
        send(ctx, &conversations::Op::Switch { switch, on });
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

pub(crate) fn tell_edited(ctx: &ExecCtx, page: PageId, by: AccountNumber, run: u64) {
    let program = ctx.env().program.to_string();
    let (page_id, run) = (page.to_string(), run.to_string());
    let notice = Notice {
        kind: EDIT.to_owned(),
        group: format!("{page_id}.{run}"),
        subject: EDITED.to_owned(),
        link: ducklink::path(&program, &[&page_id, RUN, &run]),
        status: conversations::message::Status::Note,
        detail: String::new(),
        concerns: Vec::new(),
    };
    let write = Carried::Notify {
        thread: None,
        message_id: conversations::namespace::id(&program, &format!("{EDIT}.{page_id}.{run}")),
        notice,
        text: None,
    };
    let relay = conversations::Op::Relay {
        resource: resource(page),
        author: Principal::Account(by),
        write,
    };
    send(ctx, &relay);
}

pub(crate) fn discuss(ctx: &ExecCtx) -> Result<(), Error> {
    register(ctx)?;
    if crate::held::holds_history(ctx)? {
        let offer = ownership::Op::Offer {
            to: CONVERSATIONS.into(),
        };
        crate::held::tell_ownership(ctx, &offer)?;
    }
    Ok(())
}

pub(crate) fn retell(ctx: &ExecCtx, page: PageId) {
    send(
        ctx,
        &conversations::Op::Retell {
            kind: PAGE.to_owned(),
            id: page.to_string(),
        },
    );
}

pub(crate) fn follow(ctx: &ExecCtx, page: PageId, account: AccountNumber) {
    send(
        ctx,
        &conversations::Op::Follow {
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
    let posting = match (rules::removed(ctx, &row)?, &row.place) {
        (true, _) => Posting::Closed,
        (false, Place::Shared) => Posting::Anyone,
        (false, Place::Home(_)) => Posting::Asked,
    };
    Ok(Some(Access {
        readers: Readers::Anyone,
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
) -> Result<Option<conversations::Hearing>, Error> {
    let Some(page) = page_of(kind, id) else {
        return Ok(None);
    };
    let Some(row) = PAGES.get(ctx, &page)? else {
        return Ok(None);
    };
    Ok(Some(conversations::Hearing {
        owner: Some(row.by),
        level: conversations::Level::All,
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
    Ok(rules::may_edit(*account, &row.place).is_ok())
}

pub(crate) fn label(
    ctx: &QueryCtx,
    kind: &str,
    id: &str,
) -> Result<Option<conversations::Label>, Error> {
    let Some(page) = page_of(kind, id) else {
        return Ok(None);
    };
    if rules::live(ctx, page)?.is_none() {
        return Ok(None);
    }
    let title = BLOCKS
        .get(ctx, &(page, TITLE))?
        .map(|block| block.text)
        .unwrap_or_default();
    Ok(Some(conversations::Label {
        title,
        path: vec![page.to_string()],
    }))
}

pub(crate) fn part_label(
    ctx: &QueryCtx,
    kind: &str,
    id: &str,
    anchor: &[conversations::Part],
) -> Result<Option<conversations::Label>, Error> {
    let Some(page) = page_of(kind, id) else {
        return Ok(None);
    };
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
    Ok(Some(conversations::Label {
        title: first_line,
        path: vec![page.to_string(), block.to_string(), COMMENTS.to_owned()],
    }))
}
