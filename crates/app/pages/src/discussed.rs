//! What pages answers of its pages to whoever talks about them (who reads and posts on each, its
//! title and its blocks' names, where its objects sit) and what it tells whoever keeps the
//! conversations: who reads a page now, who follows it, each run of edits.
use ::program::{AccountNumber, Error, ExecCtx, Principal, QueryCtx};
pub use pages_contract::discussed::*;

use messaging_trait::{News, Notice, Post, Said, Status};
use resource_trait::{
    Access, Address, Described, Hearing, Label, Level, Part, Posting, Readers, Resource, What,
};

use notifier_trait::{Change, Words};

use crate::state::{BLOCKS, PAGES, TRANSLATIONS};

use crate::{PageId, Place, TRANSLATION, rules, translation_path, translations};

const EDIT: &str = "edit";
const EDITED: &str = "Edited";

pub(crate) fn link_place(tail: &[String]) -> Option<Address> {
    if let Some((page, language)) = translations::named(tail) {
        return Some(Address::of(translations::resource(page, &language)));
    }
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

pub(crate) fn retell(ctx: &ExecCtx, page: PageId) -> Result<(), Error> {
    access_changed(ctx, resource(page));
    for ((_, language), _) in TRANSLATIONS.scan(ctx, TRANSLATIONS.prefix_of(&page))? {
        access_changed(ctx, translations::resource(page, &language));
    }
    Ok(())
}

pub(crate) fn access_changed(ctx: &ExecCtx, of: Resource) {
    messaging_trait::changed(ctx, of, News::Access);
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

fn translation_of(kind: &str, id: &str) -> Option<(PageId, String)> {
    let names_a_translation = kind == TRANSLATION;
    translations::named_by_id(id).filter(|_| names_a_translation)
}

fn access_to_a_translation(
    ctx: &QueryCtx,
    (page, language): (PageId, String),
) -> Result<Option<Access>, Error> {
    let page_access = access(ctx, PAGE, &page.to_string())?;
    let row = TRANSLATIONS.get(ctx, &(page, language))?;
    let Some((page_access, row)) = page_access.zip(row) else {
        return Ok(None);
    };
    let is_everyones = page_access.readers == Readers::Anyone;
    let page_stands = page_access.posting != Posting::Closed;
    let posting = match row.is_under_way & is_everyones & page_stands {
        true => Posting::Anyone,
        false => Posting::Closed,
    };
    Ok(Some(Access {
        readers: page_access.readers,
        posting,
        hearing: row.asked.map(|asked| Hearing {
            owner: Some(asked.agent),
            level: Level::All,
        }),
        apart: false,
        threads: false,
        tells_around: false,
        rules: None,
    }))
}

pub(crate) fn access(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Access>, Error> {
    if let Some(translation) = translation_of(kind, id) {
        return access_to_a_translation(ctx, translation);
    }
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
    let page = page_of(kind, id).or(translation_of(kind, id).map(|(page, _)| page));
    let its_conversation_asks = match page {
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
        TRANSLATION => {
            let (page, language) = translations::named_by_id(id)?;
            return Some(translation_path(page, &language));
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
    if let Some((page, language)) = translation_of(kind, id) {
        return Ok(Some(Address::of(translations::resource(page, &language))));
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
        What::Item { .. } => return Ok(None),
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
