//! Search: each word of a task's number, title and NOW, and each of its number and title alone, kept
//! as the write that changes them lands, and the tasks holding every word of a text, newest first
//! among those of one word.
use std::collections::BTreeSet;

use ::program::{Error, ExecCtx, QueryCtx, Range, invalid, wrong_state};
use store::found::{FoundBy, FoundLink};
use store::{Indexed, KeyCodec, Listing, Set, Starting, starting};
use words::{Budget, Wanted};

use crate::rules::{listed, newest_first};
use crate::state::{TASKS, TITLE_WORDS, WORDS};
use crate::{PageRequest, PageResponse, Status, TaskId, TaskRow};

const WORD_ROWS_A_PAGE: usize = 100;
const HELD_BY_EVERY_TASK: [&str; 2] = ["task", "t"];

/// Where a search goes on: from which of the words it walks, and from which task of their lists.
type At = (String, TaskId);

pub(crate) const TITLED: Indexed = Indexed::new("titles-whole");

/// The words tasks are found by: the rows they are kept in, and the text of a task they are cut from.
struct Words {
    rows: Set<(String, TaskId)>,
    read_as: fn(&TaskRow) -> String,
}

const SAID: Words = Words {
    rows: WORDS,
    read_as: |task| format!("task T-{} {}\n{}", task.id, task.title, task.now),
};

const CALLED: Words = Words {
    rows: TITLE_WORDS,
    read_as: |task| format!("{} {}", task.id, task.title),
};

fn words_of(text: &str) -> BTreeSet<String> {
    let folded = words::fold(text);
    let cut = words::pieces(&folded).into_iter();
    cut.map(|(word, _)| word.to_owned()).collect()
}

pub(crate) fn keep(ctx: &ExecCtx, before: Option<&TaskRow>, task: &TaskRow) {
    SAID.keep(ctx, before, task);
    CALLED.keep(ctx, before, task);
}

impl Words {
    fn keep(&self, ctx: &ExecCtx, before: Option<&TaskRow>, task: &TaskRow) -> usize {
        let text = (self.read_as)(task);
        let was = before.map(self.read_as);
        if was.as_ref() == Some(&text) {
            return 0;
        }
        let was = was.map(|was| words_of(&was)).unwrap_or_default();
        let is = words_of(&text);
        let at = newest_first(task.id);
        for gone in was.difference(&is) {
            self.rows.remove(ctx, &(gone.clone(), at));
        }
        for came in is.difference(&was) {
            self.rows.insert(ctx, &(came.clone(), at));
        }
        is.len()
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
        wanted: Wanted,
        listing: &Listing,
    ) -> Result<PageResponse<TaskRow>, Error> {
        let from = match listing.after() {
            None => At::default(),
            Some(mut bytes) => At::decode_key(&mut bytes).ok_or_else(|| {
                invalid("a search page cursor does not decode: search again without a cursor")
            })?,
        };
        let search = Search {
            within: self,
            walks: Walks::of(&wanted),
            wanted,
            most: usize::try_from(listing.limit()).unwrap_or(usize::MAX),
        };
        let mut found = Vec::new();
        let next = search.read(ctx, from, &mut found)?;
        Ok(listing.page(found, next.map(|at| at.key_bytes())))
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
    SAID.found(ctx, wanted, &listing)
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
    let found = crate::kept::shown_of(ctx, CALLED.found(ctx, wanted, &listing)?)?;
    let program = &ctx.env().program;
    Ok(found.filter_map(|task| {
        Some(FoundLink {
            address: ducklink::path(program, &[&task.id.to_string()])?,
            name: format!("{} · {}", task.id, task.title),
            beside: stands(task.status).to_owned(),
            by: FoundBy::Name,
        })
    }))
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

/// The lists a search walks: the one of its longest word, or those of every word that begins as its last one does.
enum Walks {
    Word(String),
    Starting(String),
}

impl Walks {
    fn of(wanted: &Wanted) -> Walks {
        let lists = wanted.lists();
        let tells_some_apart = |word: &String| !HELD_BY_EVERY_TASK.contains(&word.as_str());
        let whole = lists.whole.into_iter();
        let longest = match lists.start {
            Some(_) => whole.filter(tells_some_apart).max_by_key(String::len),
            None => whole.max_by_key(|word| (tells_some_apart(word), word.len())),
        };
        match (longest, lists.start) {
            (Some(word), Some(start)) if word.len() > start.len() => Walks::Word(word),
            (Some(word), None) => Walks::Word(word),
            (_, start) => Walks::Starting(start.unwrap_or_default()),
        }
    }

    fn lists(
        &self,
        ctx: &QueryCtx,
        rows: &Set<(String, TaskId)>,
        word: &str,
    ) -> Result<Starting, Error> {
        match self {
            Walks::Word(word) => Ok(Starting {
                words: vec![word.clone()],
                next: None,
            }),
            Walks::Starting(start) => {
                let within = rows.prefix().as_bytes();
                starting(|range| Ok(ctx.scan(range)), within, start, word)
            }
        }
    }
}

struct Search<'w> {
    within: &'w Words,
    wanted: Wanted,
    walks: Walks,
    most: usize,
}

enum Held {
    Here,
    No,
    Unread,
}

impl Search<'_> {
    fn read(
        &self,
        ctx: &QueryCtx,
        (mut word, mut from): At,
        found: &mut Vec<TaskRow>,
    ) -> Result<Option<At>, Error> {
        let budget = &mut Budget::of_a_page();
        loop {
            let some = self.walks.lists(ctx, &self.within.rows, &word)?;
            if let Some(at) = self.walk(ctx, &some.words, &word, from, found, budget)? {
                return Ok(Some((word, at)));
            }
            let Some(next) = some.next else {
                return Ok(None);
            };
            (word, from) = (next, 0);
        }
    }

    fn walk(
        &self,
        ctx: &QueryCtx,
        words: &[String],
        first: &str,
        from: TaskId,
        found: &mut Vec<TaskRow>,
        budget: &mut Budget,
    ) -> Result<Option<TaskId>, Error> {
        let mut fronts = BTreeSet::new();
        for word in words {
            fronts.extend(self.front(ctx, word, from, budget)?);
        }
        let mut read = None;
        while let Some((at, word)) = fronts.pop_first() {
            fronts.extend(self.front(ctx, &word, at + 1, budget)?);
            if read == Some(at) {
                continue;
            }
            if budget.is_spent() {
                return Ok(Some(at));
            }
            let task = listed(ctx, newest_first(at))?;
            match self.held(&task, first, budget) {
                Held::Unread => return Ok(Some(at)),
                Held::Here if found.len() >= self.most => return Ok(Some(at)),
                Held::Here => found.push(task),
                Held::No => {}
            }
            read = Some(at);
            budget.moved();
        }
        Ok(None)
    }

    fn held(&self, task: &TaskRow, first: &str, budget: &mut Budget) -> Held {
        let text = (self.within.read_as)(task);
        if !budget.affords(&text) {
            return Held::Unread;
        }
        budget.read(&text);
        let folded = words::fold(&text);
        let holds = self.wanted.held_by(&folded, budget);
        let was_told = match &self.walks {
            Walks::Starting(start) if !first.is_empty() => {
                words::starts_before(&folded, start, first, budget)
            }
            _ => false,
        };
        match holds & !was_told {
            true => Held::Here,
            false => Held::No,
        }
    }

    fn front(
        &self,
        ctx: &QueryCtx,
        word: &str,
        from: TaskId,
        budget: &mut Budget,
    ) -> Result<Option<(TaskId, String)>, Error> {
        budget.steps(1);
        let rows = &self.within.rows;
        let word = word.to_owned();
        let end = abi::prefix_end(&rows.key(&word));
        let range = Range::new(rows.key(&(word.clone(), from)), end).limit(1);
        let found = rows.scan(ctx, range)?.into_iter().next();
        Ok(found.map(|(_, at)| (at, word)))
    }
}
