//! What each op checks and writes: who edits a page, each block edit carried over what landed
//! since it was read, and the log and feed entry every edit leaves.
use std::collections::{BTreeMap, BTreeSet};

use ::program::{
    AccountNumber, Error, ExecCtx, QueryCtx, Range, already_exists, corrupt, invalid, not_found,
    stale, unauthorized,
};
use identity_role::AsksAccount as _;
use resource_trait::{Leaves, Removal};
use store::{PageRequest, PageResponse, PageRows};

use crate::history::{self, Touched};
use crate::markdown::{self, Names, Node};
use crate::reword::{self, Put};
use crate::search::Indexed;
use crate::state::{
    ALONE, AUTHORS, BLOCKS, FEED, HIGHEST_BLOCK, KEEPERS, LOG, Logged, NEWEST_FIRST_NOTED, ORDER,
    PAGES, PLACED, PLACED_NEWEST_FIRST, REMOVED, REMOVED_NEWEST_FIRST, Removed,
};
use crate::text::{self, Misfit};
use crate::written::Written;
use crate::{
    BlockEdit, BlockId, Change, Event, KEPT_FOR_THE_FRAME_ANCHOR_WINDOW, Kind, Listed, Marked,
    Page, PageBlock, PageId, Place, RemovedPage, Rewording, Since, Splice, Style, TITLE, Titled,
    notes, order,
};

pub(crate) fn misfit(misfit: Misfit) -> Error {
    invalid(misfit.to_string())
}

pub(crate) fn is_open_to(sender: AccountNumber, place: &Place) -> bool {
    match place {
        Place::Shared => true,
        Place::Home(owner) => *owner == sender,
    }
}

fn may_edit(ctx: &ExecCtx, sender: AccountNumber, place: &Place) -> Result<(), Error> {
    match place {
        Place::Home(owner) if *owner != sender => Err(unauthorized(format!(
            "only account {owner} edits its own pages. {}",
            ctx.ask_account_to_sign(*owner, "this op")?
        ))),
        Place::Shared | Place::Home(_) => Ok(()),
    }
}

fn placeable(kind: &Kind) -> Result<(), Error> {
    match kind {
        Kind::Title => Err(invalid("a page has one title, its block 0")),
        Kind::Embed { link, .. } => ducklink::Link::parse(link)
            .map(|_| ())
            .map_err(|refused| invalid(format!("an embed holds a duck:// link: {refused}"))),
        _ => Ok(()),
    }
}

fn expired(landed_at: u64, height: u64) -> bool {
    landed_at + KEPT_FOR_THE_FRAME_ANCHOR_WINDOW < height
}

pub(crate) fn removed(ctx: &QueryCtx, page: &Page) -> Result<bool, Error> {
    Ok(REMOVED.has(ctx, &page.id) || removal_above(ctx, page)?.is_some())
}

pub(crate) fn let_parent_go(ctx: &ExecCtx, row: &Page) -> Result<(), Error> {
    if row.parent.is_none() {
        return Ok(());
    }
    let hidden_by = removal_above(ctx, row)?;
    if let Some(removal) = hidden_by.filter(|_| !REMOVED.has(ctx, &row.id)) {
        note_removed(ctx, row, &removal, None);
    }
    let alone = Page {
        parent: None,
        ..row.clone()
    };
    PAGES.put(ctx, &row.id, &alone);
    Ok(())
}

fn removal_above(ctx: &QueryCtx, page: &Page) -> Result<Option<Removed>, Error> {
    let mut above = page.parent;
    while let Some(parent) = above {
        let removal = REMOVED.get(ctx, &parent)?;
        let its_removal_took_the_pages_under_it = removal.is_some() && !ALONE.has(ctx, &parent);
        if its_removal_took_the_pages_under_it {
            return Ok(removal);
        }
        let row = PAGES.get(ctx, &parent)?.ok_or_else(|| {
            corrupt(
                PAGES.prefix(),
                &parent.to_be_bytes(),
                "a parent page with no row",
            )
        })?;
        above = row.parent;
    }
    Ok(None)
}

pub(crate) fn live(ctx: &QueryCtx, page: PageId) -> Result<Option<Page>, Error> {
    let Some(row) = PAGES.get(ctx, &page)? else {
        return Ok(None);
    };
    standing(ctx, row)
}

pub(crate) fn standing(ctx: &QueryCtx, row: Page) -> Result<Option<Page>, Error> {
    let stands = !removed(ctx, &row)?;
    Ok(stands.then_some(Page {
        parent: None,
        ..row
    }))
}

fn taken(ctx: &QueryCtx, page: PageId) -> Result<Error, Error> {
    let newest = Range::prefix(PAGES.prefix()).reverse().limit(1);
    let highest = PAGES.scan(ctx, newest)?.pop().map(|(id, _)| id);
    let free = highest.and_then(|id| id.checked_add(1));
    let instead = match free {
        Some(free) => format!("{free} and every number above it is free"),
        None => "choose another number".to_owned(),
    };
    Ok(already_exists(format!("page {page} is taken: {instead}")))
}

pub(crate) fn create_page(
    ctx: &ExecCtx,
    page: PageId,
    place: Place,
    parent: Option<PageId>,
    title: String,
) -> Result<(), Error> {
    let sender = ctx.sender_account()?;
    may_edit(ctx, sender, &place)?;
    if PAGES.has(ctx, &page) {
        return Err(taken(ctx, page)?);
    }
    if let Some(parent) = parent {
        let above = live(ctx, parent)?.ok_or_else(|| no_page(parent))?;
        let same_place = above.place == place;
        if !same_place {
            return Err(invalid(format!(
                "page {parent} is in another place, and a page is made in the place of the one above it: name that place, or give parent null and file the page under it with hierarchy's file"
            )));
        }
    }
    let height = ctx.env().height;
    let row = Page {
        id: page,
        place: place.clone(),
        parent: None,
        by: sender,
        made: height,
        seq: 0,
    };
    PAGES.put(ctx, &page, &row);
    let title = PageBlock {
        id: TITLE,
        parent: None,
        pos: Vec::new(),
        kind: Kind::Title,
        text: title,
        marks: Vec::new(),
        checked: false,
        rev: 0,
        by: sender,
    };
    BLOCKS.put(ctx, &(page, TITLE), &title);
    Indexed::of(&row).rewrite(ctx, TITLE, "", &title.text);
    PLACED.insert(ctx, &(place.key(), page));
    note_newest_first(ctx, &row);
    Ok(())
}

pub(crate) fn newest_first(page: &Page) -> u64 {
    u64::MAX - page.made
}

fn note_newest_first(ctx: &ExecCtx, page: &Page) {
    PLACED_NEWEST_FIRST.insert(ctx, &(page.place.key(), newest_first(page), page.id));
}

pub(crate) fn note_newest_first_page(ctx: &ExecCtx, limit: u64) -> Result<bool, Error> {
    NEWEST_FIRST_NOTED.page(ctx, &PAGES, limit, |_, page| {
        note_newest_first(ctx, &page);
        Ok(())
    })
}

pub(crate) fn editor(ctx: &ExecCtx, page: PageId) -> Result<(AccountNumber, Page), Error> {
    let sender = ctx.sender_account()?;
    let row = live(ctx, page)?.ok_or_else(|| no_page(page))?;
    may_edit(ctx, sender, &row.place)?;
    Ok((sender, row))
}

/// Whether a page stood as an op would leave it before the op came, or the op made it so.
#[derive(PartialEq)]
pub(crate) enum Found {
    MadeSo,
    SoAlready,
}

pub(crate) fn no_page(page: PageId) -> Error {
    not_found(format!(
        "there is no page {page}: search finds one by its title or its words, and removed lists what an account may bring back"
    ))
}

fn who_removes(row: &Page) -> AccountNumber {
    match &row.place {
        Place::Shared => row.by,
        Place::Home(owner) => *owner,
    }
}

fn newest_removed_first(row: &Page, removal: &Removed) -> (AccountNumber, u64, PageId) {
    (who_removes(row), u64::MAX - removal.height, row.id)
}

fn note_removed(ctx: &ExecCtx, row: &Page, removal: &Removed, time: Option<u64>) {
    REMOVED.put(ctx, &row.id, removal);
    REMOVED_NEWEST_FIRST.put(ctx, &newest_removed_first(row, removal), &time);
}

pub(crate) fn note_removed_page(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let walked = REMOVED.batch(ctx, after.as_deref(), limit)?;
    for (page, removal) in walked.rows {
        let Some(row) = PAGES.get(ctx, &page)? else {
            continue;
        };
        let is_noted = REMOVED_NEWEST_FIRST.has(ctx, &newest_removed_first(&row, &removal));
        if !is_noted {
            note_removed(ctx, &row, &removal, None);
        }
    }
    Ok(walked.next)
}

pub(crate) fn remove_page(ctx: &ExecCtx, page: PageId) -> Result<Found, Error> {
    let sender = ctx.sender_account()?;
    let row = PAGES.get(ctx, &page)?.ok_or_else(|| no_page(page))?;
    let gone = removed(ctx, &row)?;
    let keeper = who_removes(&row);
    match (gone, keeper == sender) {
        (true, true) => return Ok(Found::SoAlready),
        (true, false) => return Err(no_page(page)),
        (false, false) => {
            return Err(unauthorized(format!(
                "only account {keeper} removes page {page}. {}",
                ctx.ask_account_to_sign(keeper, "this op")?
            )));
        }
        (false, true) => {}
    }
    let (height, time) = (ctx.env().height, ctx.env().time);
    note_removed(ctx, &row, &Removed { by: sender, height }, Some(time));
    ALONE.insert(ctx, &page);
    Ok(Found::MadeSo)
}

pub(crate) fn removal(
    ctx: &QueryCtx,
    tail: &[String],
    by: AccountNumber,
) -> Result<Option<Removal>, Error> {
    let [page] = tail else {
        return Ok(None);
    };
    let Ok(page) = page.parse::<PageId>() else {
        return Ok(None);
    };
    let Some(row) = PAGES.get(ctx, &page)? else {
        return Ok(None);
    };
    if !crate::kept::tells_its_readers(ctx, page)? || removed(ctx, &row)? {
        return Ok(None);
    }
    let is_theirs = who_removes(&row) == by;
    Ok(is_theirs.then(|| Removal {
        op: abi::encode(&crate::Op::RemovePage { page }),
        leaves: Leaves::AWayBack,
    }))
}

pub(crate) fn bring_back(ctx: &ExecCtx, page: PageId) -> Result<Found, Error> {
    let sender = ctx.sender_account()?;
    let row = PAGES.get(ctx, &page)?.ok_or_else(|| no_page(page))?;
    let stands = !removed(ctx, &row)?;
    if stands {
        return Ok(Found::SoAlready);
    }
    let keeper = who_removes(&row);
    if keeper != sender {
        return Err(unauthorized(format!(
            "only account {keeper} brings back page {page}, as it alone removes it. {}",
            ctx.ask_account_to_sign(keeper, "this op")?
        )));
    }
    let_parent_go(ctx, &row)?;
    if let Some(removal) = REMOVED.get(ctx, &page)? {
        REMOVED.remove(ctx, &page);
        REMOVED_NEWEST_FIRST.remove(ctx, &newest_removed_first(&row, &removal));
    }
    ALONE.remove(ctx, &page);
    Ok(Found::MadeSo)
}

pub(crate) fn removed_by(ctx: &QueryCtx, page: PageId) -> Result<Option<AccountNumber>, Error> {
    let Some(row) = PAGES.get(ctx, &page)? else {
        return Ok(None);
    };
    Ok(removed(ctx, &row)?.then(|| who_removes(&row)))
}

pub(crate) fn removed_pages(
    ctx: &QueryCtx,
    account: AccountNumber,
    list: &PageRequest,
) -> Result<PageRows<RemovedPage>, Error> {
    let of_the_account = REMOVED_NEWEST_FIRST.key(&account);
    let listing = list.listing(ctx, of_the_account.clone())?;
    let mut ahead = listing.scan_ahead(&of_the_account);
    let mut told = Vec::new();
    loop {
        let rows = REMOVED_NEWEST_FIRST.scan(ctx, ahead.clone())?;
        let last = rows.last().map(|(at, _)| REMOVED_NEWEST_FIRST.key(at));
        let is_the_end = rows.len() as u64 <= listing.limit();
        told.extend(KEEPERS.only_shown_rows(ctx, rows, |((_, _, page), _)| *page)?);
        let is_a_full_page = told.len() as u64 > listing.limit();
        match last {
            Some(last) if !is_the_end & !is_a_full_page => ahead = ahead.after(last),
            _ => break,
        }
    }
    let rows = told.into_iter();
    let page = listing.reply(rows.map(|(at, time)| (REMOVED_NEWEST_FIRST.key(&at), (at, time))));
    let listed = page.try_map(|((_, newest_first, page), time)| {
        Ok(RemovedPage {
            page,
            title: title_of(ctx, page)?,
            height: u64::MAX - newest_first,
            time,
        })
    })?;
    Ok(listed.into())
}

pub(crate) fn edit(
    ctx: &ExecCtx,
    page: PageId,
    tag: u64,
    edits: Vec<BlockEdit>,
) -> Result<(), Error> {
    let revs = apply_edits(ctx, page, tag, edits)?;
    ctx.set_return_data(abi::encode(&revs));
    Ok(())
}

pub(crate) fn write_markdown(
    ctx: &ExecCtx,
    page: PageId,
    (parent, after): (Option<BlockId>, Option<BlockId>),
    tag: u64,
    text: &str,
) -> Result<(), Error> {
    editor(ctx, page)?;
    let names = names_of(ctx, &markdown::mentioned(text))?;
    let mut next = next_block(ctx, page)?;
    let mut edits = Vec::new();
    let mut made = Vec::new();
    let mut previous = after;
    for node in markdown::read(text, &names) {
        let placed = inserted(node, (parent, previous), &mut next, &mut edits, &mut made)?;
        previous = Some(placed);
    }
    if !edits.is_empty() {
        apply_edits(ctx, page, tag, edits)?;
    }
    ctx.set_return_data(abi::encode(&made));
    Ok(())
}

pub(crate) fn reword(
    ctx: &ExecCtx,
    page: PageId,
    tag: u64,
    asked: Vec<Rewording>,
) -> Result<(), Error> {
    let (sender, row) = editor(ctx, page)?;
    let written = Written::read(ctx, &row, &[])?;
    let read = land(ctx, (sender, row), tag, written, |editing| {
        let mut changes = Vec::new();
        let mut read = Vec::new();
        for change in asked {
            changes.extend(editing.reword(&change)?);
            read.push(editing.reads(change.block)?);
        }
        Ok((changes, read))
    })?;
    ctx.set_return_data(abi::encode(&read));
    Ok(())
}

fn is_plain(kind: &Kind) -> bool {
    matches!(kind, Kind::Code { .. } | Kind::Raw)
}

pub(crate) fn read_as(
    ctx: &ExecCtx,
    kind: &Kind,
    words: &str,
) -> Result<(String, Vec<Marked>), Error> {
    if is_plain(kind) {
        return Ok((words.to_owned(), Vec::new()));
    }
    let names = names_of(ctx, &markdown::mentioned(words))?;
    Ok(markdown::read_inline(words, &names))
}

fn names_of(ctx: &ExecCtx, accounts: &BTreeSet<AccountNumber>) -> Result<Names, Error> {
    let mut names = Names::new();
    for account in accounts {
        if let Some(found) = identity_role::known(ctx, *account)? {
            names.insert(*account, found.called());
        }
    }
    Ok(names)
}

fn next_block(ctx: &QueryCtx, page: PageId) -> Result<BlockId, Error> {
    let highest_kept = HIGHEST_BLOCK.get(ctx, &page)?.unwrap_or(TITLE);
    let newest = BLOCKS.prefix_of(&page).reverse().limit(1);
    let highest_standing = (BLOCKS.scan(ctx, newest)?.first())
        .map(|((_, block), _)| *block)
        .unwrap_or(TITLE);
    highest_kept
        .max(highest_standing)
        .checked_add(1)
        .ok_or_else(|| invalid(format!("page {page} has no block id left")))
}

fn inserted(
    node: Node,
    (parent, after): (Option<BlockId>, Option<BlockId>),
    next: &mut BlockId,
    edits: &mut Vec<BlockEdit>,
    made: &mut Vec<BlockId>,
) -> Result<BlockId, Error> {
    let block = *next;
    *next = block
        .checked_add(1)
        .ok_or_else(|| invalid("the page has no block id left"))?;
    made.push(block);
    edits.push(BlockEdit::Insert {
        block,
        parent,
        after,
        kind: node.kind,
        text: node.text,
        marks: node.marks,
    });
    if node.checked {
        edits.push(BlockEdit::SetChecked {
            block,
            checked: true,
        });
    }
    let mut previous = None;
    for child in node.children {
        previous = Some(inserted(child, (Some(block), previous), next, edits, made)?);
    }
    Ok(block)
}

fn raise_highest(ctx: &ExecCtx, page: PageId, block: BlockId) -> Result<(), Error> {
    let kept = HIGHEST_BLOCK.get(ctx, &page)?;
    let raises = kept.is_none_or(|kept| block > kept);
    if raises {
        HIGHEST_BLOCK.put(ctx, &page, &block);
    }
    Ok(())
}

fn apply_edits(
    ctx: &ExecCtx,
    page: PageId,
    tag: u64,
    edits: Vec<BlockEdit>,
) -> Result<Vec<u64>, Error> {
    let (sender, row) = editor(ctx, page)?;
    let written = Written::read(ctx, &row, &edits)?;
    land(ctx, (sender, row), tag, written, |editing| {
        let mut changes = Vec::new();
        let mut revs = Vec::new();
        for edit in edits {
            let (made, rev) = editing.apply(edit)?;
            changes.extend(made);
            revs.push(rev);
        }
        Ok((changes, revs))
    })
}

fn land<T>(
    ctx: &ExecCtx,
    (sender, mut row): (AccountNumber, Page),
    tag: u64,
    written: Written,
    apply: impl FnOnce(&mut Editing<'_>) -> Result<(Vec<Change>, T), Error>,
) -> Result<T, Error> {
    let page = row.id;
    let mut editing = Editing {
        ctx,
        page,
        sender,
        height: ctx.env().height,
        words: Indexed::of(&row),
        written,
        touched: Touched::default(),
    };
    let (changes, answer) = apply(&mut editing)?;
    row.seq += 1;
    let touched = &editing.touched;
    history::plan(ctx, page, sender, row.seq, touched)?.write(ctx, page);
    for (block, stood) in touched.each() {
        let stands = BLOCKS.get(ctx, &(page, block))?;
        let (before, after) = (mentions_in(stood), mentions_in(stands.as_ref()));
        notes::tell_block_mentions(ctx, sender, (page, block), &before, &after)?;
    }
    let event = Event {
        seq: row.seq,
        height: editing.height,
        by: sender,
        tag,
        changes,
    };
    FEED.put(ctx, &(page, row.seq), &event);
    PAGES.put(ctx, &page, &row);
    editing.prune_feed()?;
    Ok(answer)
}

fn mentions_in(row: Option<&PageBlock>) -> BTreeSet<AccountNumber> {
    row.map(|row| notes::mentioned(&row.marks))
        .unwrap_or_default()
}

struct Editing<'a> {
    ctx: &'a ExecCtx,
    page: PageId,
    sender: AccountNumber,
    height: u64,
    words: Indexed,
    written: Written,
    touched: Touched,
}

/// Where a new block goes: under its parent, after its sibling.
type Spot = (Option<BlockId>, Option<BlockId>);

impl Editing<'_> {
    fn apply(&mut self, edit: BlockEdit) -> Result<(Vec<Change>, u64), Error> {
        let (change, rev) = match edit {
            BlockEdit::Insert {
                block,
                parent,
                after,
                kind,
                text,
                marks,
            } => self.insert(block, (parent, after), kind, text, marks),
            BlockEdit::EditText { block, rev, edits } => self.edit_text(block, rev, edits),
            BlockEdit::Mark {
                block,
                rev,
                start,
                end,
                style,
                on,
            } => self.mark(block, rev, (start, end), style, on),
            BlockEdit::Move {
                block,
                parent,
                after,
            } => self.move_block(block, parent, after),
            BlockEdit::Remove { block } => self.remove(block),
            BlockEdit::SetKind { block, kind } => self.set_kind(block, kind),
            BlockEdit::SetChecked { block, checked } => self.set_checked(block, checked),
            BlockEdit::Split {
                block,
                rev,
                at,
                new,
                parent,
                after,
                kind,
            } => return self.split((block, rev, at), new, (parent, after), kind),
            BlockEdit::Join { block, into } => return self.join(block, into),
            BlockEdit::RemoveAsRead { block, seq } => return self.remove_as_read(block, seq),
        }?;
        Ok((vec![change], rev))
    }

    fn block(&self, block: BlockId) -> Result<PageBlock, Error> {
        BLOCKS.get(self.ctx, &(self.page, block))?.ok_or_else(|| {
            not_found(format!(
                "page {} has no block {block}: blocks answers the ones it has",
                self.page
            ))
        })
    }

    fn touch(&mut self, block: BlockId) -> Result<(), Error> {
        self.touched.touch(self.ctx, self.page, block)
    }

    fn with_everything_under(&self, block: BlockId) -> Result<Vec<BlockId>, Error> {
        let mut found = vec![block];
        let mut at = 0;
        while let Some(id) = found.get(at).copied() {
            let children = ORDER.prefix_of(&(self.page, Some(id)));
            let children = ORDER.scan(self.ctx, children)?.into_iter();
            found.extend(children.map(|(_, child)| child));
            at += 1;
        }
        Ok(found)
    }

    fn not_the_title(&self, block: BlockId) -> Result<(), Error> {
        match block == TITLE {
            true => Err(invalid(
                "block 0 is the page's title: it is only ever edited, never placed or removed",
            )),
            false => Ok(()),
        }
    }

    fn holds_children(&self, parent: Option<BlockId>) -> Result<Option<PageBlock>, Error> {
        let Some(parent) = parent else {
            return Ok(None);
        };
        self.not_the_title(parent)?;
        self.block(parent).map(Some)
    }

    fn place_after(
        &self,
        parent: Option<BlockId>,
        after: Option<BlockId>,
        moving: Option<BlockId>,
    ) -> Result<Vec<u8>, Error> {
        let siblings = ORDER.prefix_of(&(self.page, parent));
        let low = match after {
            None => None,
            Some(after) => {
                let anchor = self.block(after)?;
                let is_a_sibling = anchor.parent == parent;
                if !is_a_sibling {
                    return Err(invalid(format!(
                        "block {after} does not stand right under the parent you name, so nothing goes after it there: name a block that does (blocks gives each one's parent), or null for the first place"
                    )));
                }
                Some(anchor.pos)
            }
        };
        let from = match &low {
            None => siblings,
            Some(pos) => siblings.after(ORDER.key(&(self.page, parent, pos.clone()))),
        };
        let high = ORDER
            .scan(self.ctx, from.limit(2))?
            .into_iter()
            .find(|(_, id)| Some(*id) != moving)
            .map(|((_, _, pos), _)| pos);
        Ok(order::between(low.as_deref(), high.as_deref()))
    }

    fn insert(
        &mut self,
        block: BlockId,
        (parent, after): Spot,
        kind: Kind,
        text: String,
        marks: Vec<Marked>,
    ) -> Result<(Change, u64), Error> {
        self.not_the_title(block)?;
        placeable(&kind)?;
        if BLOCKS.has(self.ctx, &(self.page, block)) {
            return Err(already_exists(format!(
                "page {} already has a block {block}: {} is free",
                self.page,
                next_block(self.ctx, self.page)?
            )));
        }
        self.holds_children(parent)?;
        text::marks_fit(&text, &marks).map_err(misfit)?;
        let pos = self.place_after(parent, after, None)?;
        let row = PageBlock {
            id: block,
            parent,
            pos: pos.clone(),
            kind,
            text,
            marks,
            checked: false,
            rev: 0,
            by: self.sender,
        };
        self.touch(block)?;
        ORDER.put(self.ctx, &(self.page, parent, pos), &block);
        BLOCKS.put(self.ctx, &(self.page, block), &row);
        self.words.rewrite(self.ctx, block, "", &row.text);
        raise_highest(self.ctx, self.page, block)?;
        Ok((Change::Inserted(row), 0))
    }

    fn landed_since(&self, row: &PageBlock, rev: u64) -> Result<Vec<Vec<Splice>>, Error> {
        if rev > row.rev {
            return Err(invalid(format!(
                "block {} is at revision {}, not yet {rev}",
                row.id, row.rev
            )));
        }
        if rev == row.rev {
            return Ok(Vec::new());
        }
        if !LOG.has(self.ctx, &(self.page, row.id, rev + 1)) {
            return Err(stale(format!(
                "block {} no longer keeps the edits made since revision {rev}: read it again",
                row.id
            )));
        }
        let since = LOG
            .prefix_of(&(self.page, row.id))
            .after(LOG.key(&(self.page, row.id, rev)));
        Ok(LOG
            .scan(self.ctx, since)?
            .into_iter()
            .map(|(_, logged)| logged.edits)
            .collect())
    }

    fn logged(&mut self, row: &mut PageBlock, edits: Vec<Splice>) -> Result<u64, Error> {
        self.touch(row.id)?;
        row.rev += 1;
        let logged = Logged {
            height: self.height,
            edits,
        };
        LOG.put(self.ctx, &(self.page, row.id, row.rev), &logged);
        BLOCKS.put(self.ctx, &(self.page, row.id), row);
        let oldest = LOG.prefix_of(&(self.page, row.id)).limit(2);
        for ((_, _, rev), logged) in LOG.scan(self.ctx, oldest)? {
            if !expired(logged.height, self.height) {
                break;
            }
            LOG.remove(self.ctx, &(self.page, row.id, rev));
        }
        Ok(row.rev)
    }

    fn edit_text(
        &mut self,
        block: BlockId,
        rev: u64,
        edits: Vec<Splice>,
    ) -> Result<(Change, u64), Error> {
        let mut row = self.block(block)?;
        let landed = self.landed_since(&row, rev)?;
        let carried = text::carry(&edits, landed.iter().map(Vec::as_slice));
        let before = row.text.clone();
        let edits = text::apply_keeping_tokens_whole(&mut row.text, &mut row.marks, &carried)
            .map_err(misfit)?;
        let rev = self.logged(&mut row, edits.clone())?;
        self.words.rewrite(self.ctx, block, &before, &row.text);
        Ok((Change::Text { block, rev, edits }, rev))
    }

    fn mark(
        &mut self,
        block: BlockId,
        rev: u64,
        (start, end): (u32, u32),
        style: Style,
        on: bool,
    ) -> Result<(Change, u64), Error> {
        let mut row = self.block(block)?;
        let landed = self.landed_since(&row, rev)?;
        let (start, end) = landed.iter().fold((start, end), |(start, end), edits| {
            text::carry_range(start, end, edits)
        });
        if start < end {
            let marked = Marked {
                start,
                end,
                style: style.clone(),
            };
            text::marks_fit(&row.text, &[marked]).map_err(misfit)?;
            text::set_style(&mut row.marks, start, end, &style, on);
        }
        let rev = self.logged(&mut row, Vec::new())?;
        let change = Change::Marked {
            block,
            rev,
            start,
            end,
            style,
            on,
        };
        Ok((change, rev))
    }

    fn reword(&mut self, asked: &Rewording) -> Result<Vec<Change>, Error> {
        let row = self.block(asked.block)?;
        let said = read_as(self.ctx, &row.kind, &asked.with)?;
        let put = Put::over(&row, &asked.find, said)?;
        let mut changes = Vec::new();
        if put.changes_words() {
            let (change, _) = self.edit_text(row.id, row.rev, vec![put.splice])?;
            changes.push(change);
        }
        for mark in put.marks {
            let stands = self.block(row.id)?;
            let mut rev = stands.rev;
            for (style, on) in reword::settings(&stands.marks, &mark) {
                let over = (mark.start, mark.end);
                let (change, made) = self.mark(row.id, rev, over, style, on)?;
                changes.push(change);
                rev = made;
            }
        }
        Ok(changes)
    }

    fn reads(&self, block: BlockId) -> Result<String, Error> {
        let row = self.block(block)?;
        if is_plain(&row.kind) {
            return Ok(row.text);
        }
        let words = markdown::write_inline(&row.text, &row.marks);
        Ok(match (&row.kind, row.checked) {
            (Kind::Todo { .. }, true) => format!("- [x] {words}"),
            (Kind::Todo { .. }, false) => format!("- [ ] {words}"),
            _ => words,
        })
    }

    fn not_inside(&self, block: BlockId, parent: Option<PageBlock>) -> Result<(), Error> {
        let mut above = parent;
        while let Some(row) = above {
            if row.id == block {
                return Err(invalid(format!("block {block} cannot move under itself")));
            }
            above = match row.parent {
                Some(parent) => Some(self.block(parent)?),
                None => None,
            };
        }
        Ok(())
    }

    fn move_block(
        &mut self,
        block: BlockId,
        parent: Option<BlockId>,
        after: Option<BlockId>,
    ) -> Result<(Change, u64), Error> {
        self.not_the_title(block)?;
        let mut row = self.block(block)?;
        if after == Some(block) {
            let change = Change::Moved {
                block,
                rev: row.rev,
                parent: row.parent,
                pos: row.pos,
            };
            return Ok((change, row.rev));
        }
        let above = self.holds_children(parent)?;
        self.not_inside(block, above)?;
        let pos = self.place_after(parent, after, Some(block))?;
        ORDER.remove(self.ctx, &(self.page, row.parent, row.pos.clone()));
        ORDER.put(self.ctx, &(self.page, parent, pos.clone()), &block);
        row.parent = parent;
        row.pos = pos.clone();
        let rev = self.logged(&mut row, Vec::new())?;
        let change = Change::Moved {
            block,
            rev,
            parent,
            pos,
        };
        Ok((change, rev))
    }

    fn remove(&mut self, block: BlockId) -> Result<(Change, u64), Error> {
        self.not_the_title(block)?;
        let row = self.block(block)?;
        self.touch(block)?;
        ORDER.remove(self.ctx, &(self.page, row.parent, row.pos.clone()));
        let mut gone = vec![row.id];
        while let Some(id) = gone.pop() {
            let children = ORDER.prefix_of(&(self.page, Some(id)));
            for ((_, _, pos), child) in ORDER.scan(self.ctx, children)? {
                ORDER.remove(self.ctx, &(self.page, Some(id), pos));
                self.touch(child)?;
                gone.push(child);
            }
            let standing = self.block(id)?;
            self.words.rewrite(self.ctx, id, &standing.text, "");
            BLOCKS.remove(self.ctx, &(self.page, id));
            raise_highest(self.ctx, self.page, id)?;
            for ((_, _, rev), _) in LOG.scan(self.ctx, LOG.prefix_of(&(self.page, id)))? {
                LOG.remove(self.ctx, &(self.page, id, rev));
            }
            let authors = AUTHORS.prefix_of(&(self.page, id));
            for ((_, _, by), _) in AUTHORS.scan(self.ctx, authors)? {
                AUTHORS.remove(self.ctx, &(self.page, id, by));
            }
        }
        Ok((Change::Removed { block }, row.rev))
    }

    fn set_kind(&mut self, block: BlockId, kind: Kind) -> Result<(Change, u64), Error> {
        self.not_the_title(block)?;
        placeable(&kind)?;
        let mut row = self.block(block)?;
        if row.kind == kind {
            let rev = row.rev;
            return Ok((Change::Kind { block, rev, kind }, rev));
        }
        row.kind = kind.clone();
        let rev = self.logged(&mut row, Vec::new())?;
        Ok((Change::Kind { block, rev, kind }, rev))
    }

    fn set_checked(&mut self, block: BlockId, checked: bool) -> Result<(Change, u64), Error> {
        let mut row = self.block(block)?;
        let is_a_todo = matches!(row.kind, Kind::Todo { .. });
        if !is_a_todo {
            return Err(invalid(format!("block {block} is not a to-do")));
        }
        let rev = match row.checked == checked {
            true => row.rev,
            false => {
                row.checked = checked;
                self.logged(&mut row, Vec::new())?
            }
        };
        let change = Change::Checked {
            block,
            rev,
            checked,
        };
        Ok((change, rev))
    }

    fn split(
        &mut self,
        (block, rev, at): (BlockId, u64, u32),
        new: BlockId,
        spot: Spot,
        kind: Kind,
    ) -> Result<(Vec<Change>, u64), Error> {
        let row = self.block(block)?;
        let landed = self.landed_since(&row, rev)?;
        let at = (landed.iter()).fold(at, |at, edits| text::carry_range(at, at, edits).0);
        text::fits(&row.text, at).map_err(misfit)?;
        let at = text::past_the_token(&row.marks, at);
        let (mut text, mut marks) = (row.text, row.marks);
        let (words, marks) = text::cut(&mut text, &mut marks, at);
        let cut = Splice {
            at,
            delete: words.len() as u32,
            insert: String::new(),
        };
        let (cut, rev) = self.edit_text(block, row.rev, vec![cut])?;
        let (made, _) = self.insert(new, spot, kind, words, marks)?;
        Ok((vec![cut, made], rev))
    }

    fn join(&mut self, block: BlockId, into: BlockId) -> Result<(Vec<Change>, u64), Error> {
        self.not_the_title(block)?;
        let end = self.block(into)?;
        let Some(row) = BLOCKS.get(self.ctx, &(self.page, block))? else {
            return Ok((Vec::new(), end.rev));
        };
        self.not_inside(block, Some(end.clone()))?;
        let from = end.text.len() as u32;
        let to = from + row.text.len() as u32;
        let words = Splice {
            at: from,
            delete: 0,
            insert: row.text,
        };
        let (written, mut rev) = self.edit_text(into, end.rev, vec![words])?;
        let mut changes = vec![written];
        let ran_on = self.block(into)?.marks.into_iter();
        let ran_on = ran_on.filter(|mark| (mark.start < from) & (mark.end > from));
        let cut_back = ran_on.map(|mark| ((from, to), mark.style, false));
        let carried = (row.marks.into_iter())
            .map(|mark| ((from + mark.start, from + mark.end), mark.style, true));
        for (bytes, style, on) in cut_back.chain(carried) {
            let (marked, after) = self.mark(into, rev, bytes, style, on)?;
            changes.push(marked);
            rev = after;
        }
        let children = |parent| {
            let children = ORDER.prefix_of(&(self.page, Some(parent)));
            ORDER.scan(self.ctx, children)
        };
        let under = Some(into).filter(|into| *into != TITLE);
        let mut last = children(into)?.pop().map(|(_, child)| child);
        for (_, child) in children(block)? {
            let (moved, _) = self.move_block(child, under, last)?;
            changes.push(moved);
            last = Some(child);
        }
        let (gone, _) = self.remove(block)?;
        changes.push(gone);
        Ok((changes, rev))
    }

    fn remove_as_read(&mut self, block: BlockId, seq: u64) -> Result<(Vec<Change>, u64), Error> {
        self.not_the_title(block)?;
        let Some(row) = BLOCKS.get(self.ctx, &(self.page, block))? else {
            return Ok((Vec::new(), 0));
        };
        let going = self.with_everything_under(block)?;
        if self.written.after(seq, &going) {
            return Ok((Vec::new(), row.rev));
        }
        let (gone, rev) = self.remove(block)?;
        Ok((vec![gone], rev))
    }

    fn prune_feed(&self) -> Result<(), Error> {
        let oldest = FEED.prefix_of(&self.page).limit(2);
        for ((_, seq), event) in FEED.scan(self.ctx, oldest)? {
            if !expired(event.height, self.height) {
                break;
            }
            FEED.remove(self.ctx, &(self.page, seq));
        }
        Ok(())
    }
}

pub(crate) fn page(ctx: &QueryCtx, page: PageId) -> Result<Option<Page>, Error> {
    live(ctx, page)
}

pub(crate) fn link_label(ctx: &QueryCtx, path: &[String]) -> Result<Option<String>, Error> {
    let named = match path {
        [page] => page.parse::<PageId>().ok(),
        [page, block] => block
            .parse::<BlockId>()
            .ok()
            .and(page.parse::<PageId>().ok()),
        [page, version, n] if version == "v" => {
            n.parse::<u64>().ok().and(page.parse::<PageId>().ok())
        }
        [page, run, n] if run == crate::discussed::RUN => {
            n.parse::<u64>().ok().and(page.parse::<PageId>().ok())
        }
        [page, block, comments] if comments == crate::discussed::COMMENTS => block
            .parse::<BlockId>()
            .ok()
            .and(page.parse::<PageId>().ok()),
        _ => None,
    };
    let translation = crate::translations::named(path);
    let Some(id) = named.or(translation.as_ref().map(|(page, _)| *page)) else {
        return Ok(None);
    };
    if live(ctx, id)?.is_none() {
        return Ok(None);
    }
    let Some(title) = BLOCKS.get(ctx, &(id, TITLE))? else {
        return Ok(None);
    };
    let title = crate::called(&title.text);
    Ok(Some(match translation {
        Some((_, language)) => format!("{title} ({language})"),
        None => title.to_owned(),
    }))
}

/// A page's blocks by what they stand in, each among its siblings in the order they stand, and the title.
pub(crate) struct Beneath {
    pub title: Option<PageBlock>,
    pub each: BTreeMap<Option<BlockId>, Vec<PageBlock>>,
}

pub(crate) fn beneath(ctx: &QueryCtx, page: PageId) -> Result<Beneath, Error> {
    let mut title = None;
    let mut each: BTreeMap<_, Vec<PageBlock>> = BTreeMap::new();
    for (_, block) in BLOCKS.scan(ctx, BLOCKS.prefix_of(&page))? {
        match block.id {
            TITLE => title = Some(block),
            _ => each.entry(block.parent).or_default().push(block),
        }
    }
    for siblings in each.values_mut() {
        siblings.sort_by(|a, b| a.pos.cmp(&b.pos));
    }
    Ok(Beneath { title, each })
}

pub(crate) fn in_order(ctx: &QueryCtx, page: PageId) -> Result<Vec<PageBlock>, Error> {
    let Beneath { title, mut each } = beneath(ctx, page)?;
    let mut read: Vec<PageBlock> = title.into_iter().collect();
    let mut ahead = each.remove(&None).unwrap_or_default();
    ahead.reverse();
    while let Some(block) = ahead.pop() {
        let inside = each.remove(&Some(block.id)).unwrap_or_default();
        ahead.extend(inside.into_iter().rev());
        read.push(block);
    }
    Ok(read)
}

pub(crate) fn blocks(
    ctx: &QueryCtx,
    page: PageId,
    list: &PageRequest,
) -> Result<PageResponse<PageBlock>, Error> {
    Ok(BLOCKS.range_of(ctx, &page, list)?.map(|(_, block)| block))
}

pub(crate) fn since(
    ctx: &QueryCtx,
    page: PageId,
    after: u64,
    limit: Option<u64>,
) -> Result<Since, Error> {
    let row = PAGES.get(ctx, &page)?.ok_or_else(|| no_page(page))?;
    if after >= row.seq {
        return Ok(Since::Events {
            events: Vec::new(),
            more: false,
        });
    }
    if !FEED.has(ctx, &(page, after + 1)) {
        return Ok(Since::Behind { seq: row.seq });
    }
    let limit = PageRequest { after: None, limit }.limit();
    let range = FEED
        .prefix_of(&page)
        .after(FEED.key(&(page, after)))
        .limit(limit.saturating_add(1));
    let mut events: Vec<Event> = FEED
        .scan(ctx, range)?
        .into_iter()
        .map(|(_, event)| event)
        .collect();
    let more = events.len() as u64 > limit;
    events.truncate(limit as usize);
    Ok(Since::Events { events, more })
}

pub(crate) fn listed_page(ctx: &QueryCtx, id: PageId) -> Result<Option<Listed>, Error> {
    let page = PAGES.get(ctx, &id)?.ok_or_else(|| {
        corrupt(
            PAGES.prefix(),
            &id.to_be_bytes(),
            "a listed page with no row",
        )
    })?;
    let Some(page) = standing(ctx, page)? else {
        return Ok(None);
    };
    let title = title_of(ctx, id)?;
    Ok(Some(Listed { page, title }))
}

pub(crate) fn title_of(ctx: &QueryCtx, page: PageId) -> Result<String, Error> {
    let title = BLOCKS.get(ctx, &(page, TITLE))?;
    Ok(title.map(|title| title.text).unwrap_or_default())
}

pub(crate) fn pages(
    ctx: &QueryCtx,
    place: &Place,
    list: &PageRequest,
) -> Result<PageResponse<Listed>, Error> {
    let placed = PLACED.range_of(ctx, &place.key(), list)?;
    listed_pages(ctx, placed.map(|(_, id)| id))
}

fn listed_pages(
    ctx: &QueryCtx,
    placed: PageResponse<PageId>,
) -> Result<PageResponse<Listed>, Error> {
    let listed = placed.try_map(|id| listed_page(ctx, id))?;
    Ok(PageResponse {
        height: listed.height,
        items: listed.items.into_iter().flatten().collect(),
        next: listed.next,
    })
}

pub(crate) fn titles(
    ctx: &QueryCtx,
    place: &Place,
    list: &PageRequest,
) -> Result<PageRows<Titled>, Error> {
    let listed = match NEWEST_FIRST_NOTED.whole(ctx)? {
        true => {
            let placed = PLACED_NEWEST_FIRST.range_of(ctx, &place.key(), list)?;
            listed_pages(ctx, placed.map(|(_, _, id)| id))?
        }
        false => pages(ctx, place, list)?,
    };
    let titled = listed.map(|listed| Titled {
        page: listed.page.id,
        title: listed.title,
    });
    Ok(titled.into())
}

pub(crate) fn pages_of(
    ctx: &QueryCtx,
    place: &Place,
    pages: &[PageId],
    list: &PageRequest,
) -> Result<PageResponse<Listed>, Error> {
    let scope = PageRequest::scope_of(&(place.clone(), pages.to_vec()));
    let asked = list.listing(ctx, scope)?.slice(pages)?;
    let mut items = Vec::new();
    for page in asked.items {
        let standing = live(ctx, page)?.is_some_and(|row| row.place == *place);
        if standing {
            items.extend(listed_page(ctx, page)?);
        }
    }
    Ok(PageResponse {
        height: asked.height,
        items,
        next: asked.next,
    })
}
