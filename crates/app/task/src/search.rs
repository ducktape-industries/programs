//! Search: each word of a task's number, title and NOW, and each of its number and title alone, kept
//! as the write that changes them lands, and the tasks holding every word of a text, newest first
//! among those of one word.
use ::program::{Error, ExecCtx, QueryCtx, invalid, wrong_state};
use store::found::{FoundBy, FoundLink};
use store::{Indexed, Listing};
use words::{Budget, Index, Wanted};

use crate::rules::{listed, newest_first};
use crate::state::{TASKS, TITLE_WORDS, WORDS};
use crate::{PageRequest, PageResponse, Status, TaskId, TaskRow};

const WORD_ROWS_A_PAGE: usize = 100;
const HELD_BY_EVERY_TASK: [&str; 2] = ["task", "t"];

pub(crate) const TITLED: Indexed = Indexed::new("titles-whole");

/// The words tasks are found by, newest first (`rules::newest_first`), and the text of a task they are
/// cut from.
struct Words {
    index: Index<TaskId>,
    read_as: fn(&TaskRow) -> String,
}

const SAID: Words = Words {
    index: Index::new(WORDS, &HELD_BY_EVERY_TASK),
    read_as: |task| format!("task T-{} {}\n{}", task.id, task.title, task.now),
};

const CALLED: Words = Words {
    index: Index::new(TITLE_WORDS, &HELD_BY_EVERY_TASK),
    read_as: |task| format!("{} {}", task.id, task.title),
};

pub(crate) fn keep(ctx: &ExecCtx, before: Option<&TaskRow>, task: &TaskRow) {
    SAID.keep(ctx, before, task);
    CALLED.keep(ctx, before, task);
}

impl Words {
    fn keep(&self, ctx: &ExecCtx, before: Option<&TaskRow>, task: &TaskRow) -> usize {
        let was = before.map(self.read_as);
        let at = newest_first(task.id);
        self.index
            .keep(ctx, &at, was.as_deref(), &(self.read_as)(task))
    }

    fn keep_a_page(
        &self,
        ctx: &ExecCtx,
        mut after: Option<Vec<u8>>,
    ) -> Result<Option<Vec<u8>>, Error> {
        let mut kept = 0;
        loop {
            let walked = TASKS.range(ctx, &PageRequest::resume(after, 1))?;
            for (_, task) in &walked.items {
                kept += self.keep(ctx, None, task);
            }
            let is_full = kept >= WORD_ROWS_A_PAGE;
            if walked.next.is_none() | is_full {
                return Ok(walked.next);
            }
            after = walked.next;
        }
    }

    fn found(
        &self,
        ctx: &QueryCtx,
        wanted: &Wanted,
        listing: &Listing,
        budget: &mut Budget,
    ) -> Result<PageResponse<TaskRow>, Error> {
        self.index.found(ctx, wanted, listing, budget, |at| {
            let task = listed(ctx, newest_first(*at))?;
            let text = (self.read_as)(&task);
            Ok((task, text))
        })
    }
}

pub(crate) fn keep_a_page(ctx: &ExecCtx, after: Option<Vec<u8>>) -> Result<Option<Vec<u8>>, Error> {
    SAID.keep_a_page(ctx, after)
}

pub(crate) fn keep_a_page_of_titles(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
) -> Result<Option<Vec<u8>>, Error> {
    let next = CALLED.keep_a_page(ctx, after)?;
    if next.is_none() {
        TITLED.begun(ctx);
    }
    Ok(next)
}

pub(crate) fn search(
    ctx: &QueryCtx,
    text: &str,
    page: &PageRequest,
) -> Result<PageResponse<TaskRow>, Error> {
    let terms = words::search_terms(text);
    if terms.is_empty() {
        return Err(invalid("nothing to search for"));
    }
    let wanted = words::wanted(&terms).map_err(invalid)?;
    let listing = page.listing(ctx, PageRequest::scope_of(&("search", &terms)))?;
    SAID.found(ctx, &wanted, &listing, &mut Budget::of_a_page())
}

pub(crate) fn links(
    ctx: &QueryCtx,
    typed: &str,
    page: &PageRequest,
) -> Result<PageResponse<FoundLink>, Error> {
    let is_whole = TITLED.whole(ctx)?;
    if !is_whole {
        return Err(wrong_state(
            "the titles of the tasks opened before this version are still being read: ask again \
             once they are",
        ));
    }
    let terms = words::search_terms(number_in(typed).unwrap_or(typed));
    let wanted = words::wanted(&terms).map_err(invalid)?;
    let listing = page.listing(ctx, PageRequest::scope_of(&("links-found", &terms)))?;
    let budget = &mut Budget::of_a_page();
    let parts = [(0, (FoundBy::Name, CALLED)), (1, (FoundBy::Words, SAID))];
    let found = listing.each(parts, |part: &u8, (by, words), page| {
        let listing = page.listing(ctx, PageRequest::scope_of(&(part, &terms)))?;
        let tasks = words.found(ctx, &wanted, &listing, budget)?;
        let shown = crate::kept::shown_of(ctx, tasks)?;
        Ok(shown.map(|task| (by, task)))
    })?;
    let program = &ctx.env().program;
    let link = |(by, task): (FoundBy, TaskRow)| {
        let address = ducklink::path(program, &[&task.id.to_string()])?;
        let called = format!("{} · {}", task.id, task.title);
        if by == FoundBy::Name {
            return Some(FoundLink {
                address,
                name: called,
                beside: stands(task.status).to_owned(),
                by,
            });
        }
        let told_by_its_name = wanted.held_by(&words::fold(&called), budget);
        (!told_by_its_name).then(|| FoundLink {
            address,
            name: words::from_the_word_found(&task.now, &terms),
            beside: format!("{called} · {}", stands(task.status)),
            by,
        })
    };
    Ok(found.filter_map(link))
}

fn number_in(typed: &str) -> Option<&str> {
    let rest = ["#", "T-", "task "].iter().find_map(|named| {
        let (head, rest) = typed.split_at_checked(named.len())?;
        head.eq_ignore_ascii_case(named).then_some(rest)
    })?;
    let is_a_number = !rest.is_empty() & rest.bytes().all(|byte| byte.is_ascii_digit());
    is_a_number.then_some(rest)
}

fn stands(status: Status) -> &'static str {
    match status {
        Status::Todo => "Todo",
        Status::Active => "Active",
        Status::Waiting => "Waiting",
        Status::Done => "Done",
        Status::Cancelled => "Cancelled",
    }
}
