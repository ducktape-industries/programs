//! Search: each word of a task's number, title and NOW, kept as the write that changes them lands,
//! and the tasks holding every word of a text, newest first among those of one word.
use std::collections::BTreeSet;

use ::program::{Error, ExecCtx, QueryCtx, Range, invalid};
use store::{KeyCodec, Starting, starting};
use words::{Budget, Wanted};

use crate::rules::{listed, newest_first};
use crate::state::{TASKS, WORDS};
use crate::{PageRequest, PageResponse, TaskId, TaskRow};

const WORD_ROWS_A_PAGE: usize = 100;
const HELD_BY_EVERY_TASK: [&str; 2] = ["task", "t"];

/// Where a search goes on: from which of the words it walks, and from which task of their lists.
type At = (String, TaskId);

fn read_as(task: &TaskRow) -> String {
    format!("task T-{} {}\n{}", task.id, task.title, task.now)
}

fn words_of(text: &str) -> BTreeSet<String> {
    let folded = words::fold(text);
    let cut = words::pieces(&folded).into_iter();
    cut.map(|(word, _)| word.to_owned()).collect()
}

pub(crate) fn keep(ctx: &ExecCtx, before: Option<&TaskRow>, task: &TaskRow) -> usize {
    let text = read_as(task);
    let was = before.map(read_as);
    if was.as_ref() == Some(&text) {
        return 0;
    }
    let was = was.map(|was| words_of(&was)).unwrap_or_default();
    let is = words_of(&text);
    let at = newest_first(task.id);
    for gone in was.difference(&is) {
        WORDS.remove(ctx, &(gone.clone(), at));
    }
    for came in is.difference(&was) {
        WORDS.insert(ctx, &(came.clone(), at));
    }
    is.len()
}

pub(crate) fn keep_a_page(
    ctx: &ExecCtx,
    mut after: Option<Vec<u8>>,
) -> Result<Option<Vec<u8>>, Error> {
    let mut kept = 0;
    loop {
        let walked = TASKS.range(ctx, &PageRequest::resume(after, 1))?;
        for (_, task) in &walked.items {
            kept += keep(ctx, None, task);
        }
        let is_full = kept >= WORD_ROWS_A_PAGE;
        if walked.next.is_none() | is_full {
            return Ok(walked.next);
        }
        after = walked.next;
    }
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
    let from = match listing.after() {
        None => At::default(),
        Some(mut bytes) => At::decode_key(&mut bytes).ok_or_else(|| {
            invalid("a search page cursor does not decode: search again without a cursor")
        })?,
    };
    let search = Search {
        walks: Walks::of(&wanted),
        wanted,
        most: usize::try_from(listing.limit()).unwrap_or(usize::MAX),
    };
    let mut found = Vec::new();
    let next = search.read(ctx, from, &mut found)?;
    Ok(listing.page(found, next.map(|at| at.key_bytes())))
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

    fn lists(&self, ctx: &QueryCtx, word: &str) -> Result<Starting, Error> {
        match self {
            Walks::Word(word) => Ok(Starting {
                words: vec![word.clone()],
                next: None,
            }),
            Walks::Starting(start) => {
                let within = WORDS.prefix().as_bytes();
                starting(|range| Ok(ctx.scan(range)), within, start, word)
            }
        }
    }
}

struct Search {
    wanted: Wanted,
    walks: Walks,
    most: usize,
}

enum Held {
    Here,
    No,
    Unread,
}

impl Search {
    fn read(
        &self,
        ctx: &QueryCtx,
        (mut word, mut from): At,
        found: &mut Vec<TaskRow>,
    ) -> Result<Option<At>, Error> {
        let budget = &mut Budget::of_a_page();
        loop {
            let some = self.walks.lists(ctx, &word)?;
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
            fronts.extend(front(ctx, word, from, budget)?);
        }
        let mut read = None;
        while let Some((at, word)) = fronts.pop_first() {
            fronts.extend(front(ctx, &word, at + 1, budget)?);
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
        let text = read_as(task);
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
}

fn front(
    ctx: &QueryCtx,
    word: &str,
    from: TaskId,
    budget: &mut Budget,
) -> Result<Option<(TaskId, String)>, Error> {
    budget.steps(1);
    let word = word.to_owned();
    let end = abi::prefix_end(&WORDS.key(&word));
    let range = Range::new(WORDS.key(&(word.clone(), from)), end).limit(1);
    let found = WORDS.scan(ctx, range)?.into_iter().next();
    Ok(found.map(|(_, at)| (at, word)))
}
