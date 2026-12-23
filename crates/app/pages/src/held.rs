//! What pages still holds of the comment notes it kept before conversations, and its hand-over: a
//! page at a time in one order (every note as a message under its block, whom each page told,
//! then the thread rows the notes leave), each from where the last handed one ended.
use std::collections::BTreeSet;

use ::program::{AccountNumber, Error, ExecCtx, Origin, Principal, QueryCtx, unauthorized};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use conversations_contract::{Block as Said, Held, Mark, Moved, MsgRow, Span};
use store::Item;

use crate::discussed::{block_address, follow, retell};
use crate::state::{ANSWERED, FOLLOWERS, NOTES, ON_BLOCK, RESOLVED, THREADS};
use crate::{BlockId, Marked, Note, PageId, Style};

pub(crate) const HANDED_THROUGH: Item<HandedThrough> = Item::new("handed-through");

const NOTES_STAGE: u8 = 0;
const FOLLOWERS_STAGE: u8 = 1;
const THREADS_STAGE: u8 = 2;
const RESOLVED_STAGE: u8 = 3;
const ON_BLOCK_STAGE: u8 = 4;
const ANSWERED_STAGE: u8 = 5;

#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Clone, Debug, PartialEq, Eq)]
pub(crate) struct HandedThrough {
    stage: u8,
    key: Vec<u8>,
}

struct Step {
    at: HandedThrough,
    moved: Option<Moved>,
    note_of: Option<PageId>,
    follows: Option<(PageId, AccountNumber)>,
}

enum Resume {
    Done,
    Fresh,
    After(Vec<u8>),
}

struct Page {
    steps: Vec<Step>,
    limit: usize,
    handed_through: Option<HandedThrough>,
}

impl Page {
    fn left(&self) -> usize {
        self.limit - self.steps.len()
    }

    fn full(&self) -> bool {
        self.steps.len() >= self.limit
    }

    fn resume(&self, stage: u8) -> Resume {
        if self.full() {
            return Resume::Done;
        }
        let Some(handed) = &self.handed_through else {
            return Resume::Fresh;
        };
        match stage.cmp(&handed.stage) {
            std::cmp::Ordering::Less => Resume::Done,
            std::cmp::Ordering::Equal => Resume::After(handed.key.clone()),
            std::cmp::Ordering::Greater => Resume::Fresh,
        }
    }

    fn range(&self, stage: u8, prefix: impl Into<Vec<u8>>) -> Option<::program::Range> {
        let range = ::program::Range::prefix(prefix.into()).limit(self.left() as u64);
        match self.resume(stage) {
            Resume::Done => None,
            Resume::Fresh => Some(range),
            Resume::After(key) => Some(range.after(key)),
        }
    }

    fn push(&mut self, stage: u8, key: Vec<u8>, moved: Option<Moved>) {
        self.steps.push(Step {
            at: HandedThrough { stage, key },
            moved,
            note_of: None,
            follows: None,
        });
    }
}

fn from_conversations(origin: &Origin) -> bool {
    matches!(origin, Origin::Program(program) if program.as_str() == conversations_contract::PROGRAM)
}

pub(crate) fn message_id(page: PageId, thread: u64, n: u64) -> String {
    format!("pages-{page}-{thread}-{n}")
}

fn note_of(message_id: &str) -> Option<(PageId, u64, u64)> {
    let mut parts = message_id.strip_prefix("pages-")?.splitn(3, '-');
    let page = parts.next()?.parse().ok()?;
    let thread = parts.next()?.parse().ok()?;
    let n = parts.next()?.parse().ok()?;
    Some((page, thread, n))
}

pub(crate) fn holds(ctx: &QueryCtx, message_id: &str) -> Result<bool, Error> {
    let Some(note) = note_of(message_id) else {
        return Ok(false);
    };
    Ok(NOTES.has(ctx, &note))
}

pub(crate) fn moving(ctx: &QueryCtx, page: PageId) -> Result<bool, Error> {
    Ok(!NOTES.scan(ctx, NOTES.prefix_of(&page).limit(1))?.is_empty())
}

pub(crate) fn holds_history(ctx: &QueryCtx) -> Result<bool, Error> {
    Ok(!page(ctx, 1)?.steps.is_empty())
}

pub(crate) fn tell_ownership(ctx: &ExecCtx, op: &ownership_contract::Op) -> Result<(), Error> {
    let role = ctx.env().role(abi::role::OWNERSHIP)?.clone();
    ctx.emit(role, op, ::program::Reply::None);
    Ok(())
}

pub(crate) fn held(ctx: &QueryCtx, limit: u32) -> Result<Held, Error> {
    if !from_conversations(&ctx.env().origin) {
        return Err(unauthorized(
            "pages hands its comment notes only to conversations",
        ));
    }
    let page = page(ctx, limit)?;
    let through = through(&page);
    let rows = page
        .steps
        .into_iter()
        .filter_map(|step| step.moved)
        .collect();
    Ok(Held { rows, through })
}

pub(crate) fn handed(ctx: &ExecCtx, through: Vec<u8>) -> Result<(), Error> {
    if !from_conversations(&ctx.env().origin) {
        return Err(unauthorized(
            "only conversations tells pages what it took over",
        ));
    }
    if through.is_empty() {
        return all_handed(ctx);
    }
    let (limit, _): (u32, HandedThrough) = abi::decode(&through)
        .map_err(|_| ::program::invalid("through names the page conversations took"))?;
    let page = page(ctx, limit)?;
    if self::through(&page) != through {
        return Err(::program::wrong_state(
            "pages holds another page than the one conversations took",
        ));
    }
    let handed_through = page.steps.last().map(|step| step.at.clone());
    let mut noted = BTreeSet::new();
    for step in page.steps {
        ctx.delete(step.at.key);
        noted.extend(step.note_of);
        if let Some((page, account)) = step.follows {
            follow(ctx, page, account);
        }
    }
    for page in noted {
        if !moving(ctx, page)? {
            retell(ctx, page);
        }
    }
    if let Some(mark) = handed_through {
        HANDED_THROUGH.put(ctx, &mark);
    }
    Ok(())
}

pub(crate) fn all_handed(ctx: &ExecCtx) -> Result<(), Error> {
    if holds_history(ctx)? {
        return Err(::program::wrong_state(
            "pages still holds comment notes conversations has not taken",
        ));
    }
    ctx.delete(HANDED_THROUGH.key());
    let withdraw = ownership_contract::Op::Withdraw {
        to: conversations_contract::PROGRAM.into(),
    };
    tell_ownership(ctx, &withdraw)
}

fn through(page: &Page) -> Vec<u8> {
    match page.steps.last() {
        Some(last) => abi::encode(&(page.limit as u32, last.at.clone())),
        None => Vec::new(),
    }
}

fn page(ctx: &QueryCtx, limit: u32) -> Result<Page, Error> {
    let mut page = Page {
        steps: Vec::new(),
        limit: limit as usize,
        handed_through: HANDED_THROUGH.get(ctx)?,
    };
    notes(ctx, &mut page)?;
    followers(ctx, &mut page)?;
    raw(ctx, &mut page, THREADS_STAGE, THREADS.prefix());
    raw(ctx, &mut page, RESOLVED_STAGE, RESOLVED.prefix());
    raw(ctx, &mut page, ON_BLOCK_STAGE, ON_BLOCK.prefix());
    raw(ctx, &mut page, ANSWERED_STAGE, ANSWERED.prefix());
    Ok(page)
}

fn raw(ctx: &QueryCtx, page: &mut Page, stage: u8, prefix: impl Into<Vec<u8>>) {
    let Some(range) = page.range(stage, prefix) else {
        return;
    };
    for entry in ctx.scan(range) {
        page.push(stage, entry.key, None);
    }
}

fn notes(ctx: &QueryCtx, page: &mut Page) -> Result<(), Error> {
    let Some(range) = page.range(NOTES_STAGE, NOTES.prefix()) else {
        return Ok(());
    };
    for ((page_id, thread, n), note) in NOTES.scan(ctx, range)? {
        let Some(row) = THREADS.get(ctx, &(page_id, !thread))? else {
            return Err(::program::corrupt(
                NOTES.prefix(),
                &NOTES.key(&(page_id, thread, n)),
                "a note whose thread has no row",
            ));
        };
        let seq = seq_of(ctx, page_id, thread)? + n + 1;
        let moved = Moved::Message {
            row: message(page_id, row.block, (thread, n), seq, note),
            in_timeline: false,
            client: None,
        };
        let key = NOTES.key(&(page_id, thread, n));
        page.push(NOTES_STAGE, key, Some(moved));
        if let Some(step) = page.steps.last_mut() {
            step.note_of = Some(page_id);
        }
    }
    Ok(())
}

fn followers(ctx: &QueryCtx, page: &mut Page) -> Result<(), Error> {
    let Some(range) = page.range(FOLLOWERS_STAGE, FOLLOWERS.prefix()) else {
        return Ok(());
    };
    for (page_id, account) in FOLLOWERS.scan(ctx, range)? {
        let key = FOLLOWERS.key(&(page_id, account));
        page.push(FOLLOWERS_STAGE, key, None);
        if let Some(step) = page.steps.last_mut() {
            step.follows = Some((page_id, account));
        }
    }
    Ok(())
}

fn seq_of(ctx: &QueryCtx, page: PageId, thread: u64) -> Result<u64, Error> {
    let mut before = 0;
    for ((_, newest), row) in THREADS.scan(ctx, THREADS.prefix_of(&page))? {
        if !newest < thread {
            before += row.notes;
        }
    }
    Ok(before)
}

fn message(page: PageId, block: BlockId, (thread, n): (u64, u64), seq: u64, note: Note) -> MsgRow {
    MsgRow {
        root_key: block_address(page, block).root_key(),
        seq,
        message_id: message_id(page, thread, n),
        height: note.height,
        time: note.time.unwrap_or_default(),
        blocks: said(&note.text, &note.marks),
        text: note.text,
        ..MsgRow::by(Principal::Account(note.by))
    }
}

fn mark_of(style: &Style) -> Option<Mark> {
    match style {
        Style::Strong => Some(Mark::Bold),
        Style::Emphasis => Some(Mark::Italic),
        Style::Code => Some(Mark::Code),
        Style::Link(url) => Some(Mark::Link(url.clone())),
        Style::Mention(id) => {
            crate::notes::account_of(id).map(|n| Mark::Mention(Principal::Account(n)))
        }
        Style::Strikethrough => None,
    }
}

pub(crate) fn said(text: &str, marks: &[Marked]) -> Vec<Said> {
    let mut cuts: BTreeSet<usize> = BTreeSet::from([0, text.len()]);
    for marked in marks {
        for at in [marked.start as usize, marked.end as usize] {
            let inside = at <= text.len();
            if inside && text.is_char_boundary(at) {
                cuts.insert(at);
            }
        }
    }
    let cuts: Vec<usize> = cuts.into_iter().collect();
    let spans = cuts
        .windows(2)
        .filter(|cut| cut[0] < cut[1])
        .map(|cut| {
            let (from, to) = (cut[0], cut[1]);
            let marks = marks
                .iter()
                .filter(|marked| (marked.start as usize) <= from && to <= (marked.end as usize))
                .filter_map(|marked| mark_of(&marked.style))
                .collect();
            Span {
                text: text[from..to].to_owned(),
                marks,
            }
        })
        .collect();
    vec![Said::Paragraph(spans)]
}
