//! Search: each word of a page's title and blocks, kept as the edit that writes it lands. A place
//! answers its pages holding every word of a text, those titled so first; links_found asks the same
//! of the reader's own pages and the shared ones together.
use std::cmp::Reverse;
use std::collections::{BTreeSet, BinaryHeap};

use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, Range, corrupt, invalid};
use identity_contract::ReadingAccount as _;
use json_render_spec::is_fence;
use store::found::{FoundBy, FoundLink};
use store::{KeyCodec, PageRequest, PageResponse, starting};
use words::{Budget, Wanted};

use crate::rules::{live, newest_first};
use crate::state::{BLOCKS, PAGES, TITLE_WORDS, WORDS};
use crate::{BlockId, Hit, Kind, Page, PageId, Place, TITLE, UNTITLED};

const TITLES: u8 = 0;
const BODIES: u8 = 1;

/// Where a search goes on: in titles or in bodies, from which of the words that begin as its text
/// does, and past what of their lists.
type At = (u8, String, Vec<u8>);

type Heads = Vec<Vec<u8>>;

/// Where one page's words are kept: its place, and the height it was made at, newest first.
pub(crate) struct Indexed {
    place: Option<AccountNumber>,
    newest_first: u64,
    page: PageId,
}

impl Indexed {
    pub(crate) fn of(page: &Page) -> Indexed {
        Indexed {
            place: page.place.key(),
            newest_first: newest_first(page),
            page: page.id,
        }
    }

    pub(crate) fn rewrite(&self, ctx: &ExecCtx, block: BlockId, before: &str, after: &str) {
        let was = words_of(before);
        let is = words_of(after);
        for gone in was.difference(&is) {
            self.mark(ctx, block, gone, false);
        }
        for came in is.difference(&was) {
            self.mark(ctx, block, came, true);
        }
    }

    fn mark(&self, ctx: &ExecCtx, block: BlockId, word: &str, kept: bool) {
        let title = (self.place, word.to_owned(), self.newest_first, self.page);
        let body = (
            self.place,
            word.to_owned(),
            (self.newest_first, self.page, block),
        );
        match (block == TITLE, kept) {
            (true, true) => TITLE_WORDS.insert(ctx, &title),
            (true, false) => TITLE_WORDS.remove(ctx, &title),
            (false, true) => WORDS.insert(ctx, &body),
            (false, false) => WORDS.remove(ctx, &body),
        }
    }
}

fn words_of(text: &str) -> BTreeSet<String> {
    let folded = words::fold(text);
    let cut = words::pieces(&folded).into_iter();
    cut.map(|(word, _)| word.to_owned()).collect()
}

pub(crate) fn index_words_until(
    ctx: &ExecCtx,
    mut after: Option<Vec<u8>>,
    rows: usize,
) -> Result<Option<Vec<u8>>, Error> {
    let mut written = 0;
    loop {
        let one = PageRequest {
            after,
            limit: Some(1),
        };
        let walked = BLOCKS.range(ctx, &one)?;
        for ((page, block), row) in &walked.items {
            written += index_block(ctx, *page, *block, &row.text)?.max(1);
        }
        if walked.next.is_none() || written >= rows {
            return Ok(walked.next);
        }
        after = walked.next;
    }
}

fn index_block(ctx: &ExecCtx, page: PageId, block: BlockId, text: &str) -> Result<usize, Error> {
    let unread = || {
        corrupt(
            PAGES.prefix(),
            &page.to_be_bytes(),
            "a block's page has no row",
        )
    };
    let made = PAGES.get(ctx, &page)?.ok_or_else(unread)?;
    let indexed = Indexed::of(&made);
    let words = words_of(text);
    for word in &words {
        indexed.mark(ctx, block, word, true);
    }
    Ok(words.len())
}

pub(crate) fn search(
    ctx: &QueryCtx,
    place: &Place,
    text: &str,
    list: &PageRequest,
) -> Result<PageResponse<Hit>, Error> {
    let terms = words::search_terms(text);
    if terms.is_empty() {
        return Err(invalid(
            "text holds no word to search for: name one or two that the title or the page would hold",
        ));
    }
    let asked = Asked::of(place, terms)?;
    let listing = list.listing(ctx, PageRequest::scope_of(&(&asked.place, &asked.terms)))?;
    let at = match listing.after() {
        None => (TITLES, String::new(), Vec::new()),
        Some(mut bytes) => At::decode_key(&mut bytes).ok_or_else(|| {
            invalid("a search page cursor does not decode: search again without a cursor")
        })?,
    };
    let most = usize::try_from(listing.limit()).unwrap_or(usize::MAX);
    let mut hits = Vec::new();
    let next = asked.read(ctx, at, most, &mut hits)?;
    Ok(listing.page(hits, next.map(|at| at.key_bytes())))
}

pub(crate) fn links(
    ctx: &QueryCtx,
    typed: &str,
    list: &PageRequest,
) -> Result<PageResponse<FoundLink>, Error> {
    let own = ctx.reading()?.account().map(Place::Home);
    let places: Vec<Place> = own.into_iter().chain([Place::Shared]).collect();
    let parts = [TITLES, BODIES].into_iter().flat_map(|part| {
        let places = places.iter().enumerate();
        places.map(move |(at, place)| ((part, at as u8), place))
    });
    let terms = words::search_terms(typed);
    let budget = &mut Budget::of_a_page();
    let listing = list.listing(
        ctx,
        PageRequest::scope_of(&("links-found", &places, &terms)),
    )?;
    let hits = listing.each(parts, |(part, _), place, list| {
        let asked = Asked::of(place, terms.clone())?;
        let listing = list.listing(ctx, PageRequest::scope_of(&(part, &asked.place, &terms)))?;
        let (word, from) = match listing.after() {
            None => (String::new(), Vec::new()),
            Some(mut bytes) => <(String, Vec<u8>)>::decode_key(&mut bytes)
                .ok_or_else(|| invalid("a cursor of links found does not decode"))?,
        };
        let most = usize::try_from(listing.limit()).unwrap_or(usize::MAX);
        let mut hits = Vec::new();
        let next = match *part {
            TITLES => asked.titles(ctx, word, from, most, &mut hits, budget)?,
            _ => asked.bodies(ctx, word, from, most, &mut hits, budget)?,
        };
        Ok(listing.page(hits, next.map(|(_, word, from)| (word, from).key_bytes())))
    })?;
    let program = &ctx.env().program;
    let shown = crate::kept::hits_shown(ctx, hits)?;
    Ok(shown.filter_map(|hit| link_of(program, &terms, hit)))
}

fn link_of(program: &str, terms: &[String], hit: Hit) -> Option<FoundLink> {
    let page = hit.page.id.to_string();
    let Some(block) = hit.block else {
        return Some(FoundLink {
            address: ducklink::path(program, &[&page])?,
            name: hit.title,
            beside: String::new(),
            by: FoundBy::Name,
        });
    };
    let title = match hit.title.is_empty() {
        true => UNTITLED.to_owned(),
        false => hit.title,
    };
    let is_a_screen = matches!(&block.kind, Kind::Code { lang } if is_fence(lang));
    let (name, beside) = match is_a_screen {
        true => (title, String::new()),
        false => (words::from_the_word_found(&block.text, terms), title),
    };
    Some(FoundLink {
        address: ducklink::path(program, &[&page, &block.id.to_string()])?,
        name,
        beside,
        by: FoundBy::Words,
    })
}

struct Asked {
    place: Option<AccountNumber>,
    terms: Vec<String>,
    wanted: Wanted,
}

enum Held {
    No,
    Here,
    ByAnEarlierWord,
    Unread,
}

enum Read {
    NextBlock,
    NextPage,
    Found(Box<Hit>),
    Unread,
}

impl Asked {
    fn of(place: &Place, terms: Vec<String>) -> Result<Asked, Error> {
        Ok(Asked {
            place: place.key(),
            wanted: words::wanted(&terms).map_err(invalid)?,
            terms,
        })
    }

    fn read(
        &self,
        ctx: &QueryCtx,
        (part, word, from): At,
        most: usize,
        hits: &mut Vec<Hit>,
    ) -> Result<Option<At>, Error> {
        let budget = &mut Budget::of_a_page();
        if part == BODIES {
            return self.bodies(ctx, word, from, most, hits, budget);
        }
        match self.titles(ctx, word, from, most, hits, budget)? {
            Some(on) => Ok(Some(on)),
            None => self.bodies(ctx, String::new(), Vec::new(), most, hits, budget),
        }
    }

    fn titles(
        &self,
        ctx: &QueryCtx,
        word: String,
        from: Vec<u8>,
        most: usize,
        hits: &mut Vec<Hit>,
        budget: &mut Budget,
    ) -> Result<Option<At>, Error> {
        let within = TITLE_WORDS.key(&self.place);
        let head = |word: &str| TITLE_WORDS.key(&(self.place, word.to_owned()));
        let (lists, next) = self.lists(ctx, &within, &head, &word)?;
        let mut join = Join::of(ctx, lists, from, budget);
        loop {
            let at = match join.next(ctx, budget) {
                Step::At(at) => at,
                Step::Spent => return Ok(Some((TITLES, word, join.from))),
                Step::Done => return Ok(next.map(|word| (TITLES, word, Vec::new()))),
            };
            let unread = || corrupt(TITLE_WORDS.prefix(), &at, "a title word does not decode");
            let (_, page) = <(u64, PageId)>::decode_key(&mut at.as_slice()).ok_or_else(unread)?;
            match self.title(ctx, page, &word, budget)? {
                Read::NextBlock | Read::NextPage => {}
                Read::Unread => return Ok(Some((TITLES, word, at))),
                Read::Found(_) if hits.len() >= most => return Ok(Some((TITLES, word, at))),
                Read::Found(hit) => hits.push(*hit),
            }
            join.from = just_past(at);
        }
    }

    fn bodies(
        &self,
        ctx: &QueryCtx,
        word: String,
        from: Vec<u8>,
        most: usize,
        hits: &mut Vec<Hit>,
        budget: &mut Budget,
    ) -> Result<Option<At>, Error> {
        let within = WORDS.key(&self.place);
        let head = |word: &str| WORDS.key(&(self.place, word.to_owned()));
        let (lists, next) = self.lists(ctx, &within, &head, &word)?;
        let next = next.map(|word| (BODIES, word, Vec::new()));
        let mut join = Join::of(ctx, lists, from, budget);
        loop {
            let at = match join.next(ctx, budget) {
                Step::At(at) => at,
                Step::Spent => return Ok(Some((BODIES, word, join.from))),
                Step::Done => return Ok(next),
            };
            let unread = || corrupt(WORDS.prefix(), &at, "a word does not decode");
            let (newest_first, page, block) =
                <(u64, PageId, BlockId)>::decode_key(&mut at.as_slice()).ok_or_else(unread)?;
            let past = past_page(newest_first, page);
            let moved_on = match self.body(ctx, page, block, &word, budget)? {
                Read::NextBlock => Some(just_past(at)),
                Read::NextPage => past,
                Read::Unread => return Ok(Some((BODIES, word, at))),
                Read::Found(_) if hits.len() >= most => return Ok(Some((BODIES, word, at))),
                Read::Found(hit) => {
                    hits.push(*hit);
                    past
                }
            };
            let Some(from) = moved_on else {
                return Ok(next);
            };
            join.from = from;
        }
    }

    fn title(
        &self,
        ctx: &QueryCtx,
        page: PageId,
        word: &str,
        budget: &mut Budget,
    ) -> Result<Read, Error> {
        let Some(row) = live(ctx, page)? else {
            return Ok(Read::NextPage);
        };
        let title = title_of(ctx, page)?;
        Ok(match self.held(&title, word, budget) {
            Held::No | Held::ByAnEarlierWord => Read::NextPage,
            Held::Unread => Read::Unread,
            Held::Here => Read::Found(Box::new(Hit {
                page: row,
                title,
                in_title: true,
                block: None,
            })),
        })
    }

    fn body(
        &self,
        ctx: &QueryCtx,
        page: PageId,
        block: BlockId,
        word: &str,
        budget: &mut Budget,
    ) -> Result<Read, Error> {
        let Some(row) = BLOCKS.get(ctx, &(page, block))? else {
            return Ok(Read::NextBlock);
        };
        match self.held(&row.text, word, budget) {
            Held::No => return Ok(Read::NextBlock),
            Held::ByAnEarlierWord => return Ok(Read::NextPage),
            Held::Unread => return Ok(Read::Unread),
            Held::Here => {}
        }
        let Some(standing) = live(ctx, page)? else {
            return Ok(Read::NextPage);
        };
        let title = title_of(ctx, page)?;
        match self.held(&title, word, budget) {
            Held::Here | Held::ByAnEarlierWord => return Ok(Read::NextPage),
            Held::Unread => return Ok(Read::Unread),
            Held::No => {}
        }
        match self.found_by_an_earlier_word(ctx, page, word, budget)? {
            Some(true) => return Ok(Read::NextPage),
            None => return Ok(Read::Unread),
            Some(false) => {}
        }
        Ok(Read::Found(Box::new(Hit {
            page: standing,
            title,
            in_title: false,
            block: Some(row),
        })))
    }

    fn found_by_an_earlier_word(
        &self,
        ctx: &QueryCtx,
        page: PageId,
        word: &str,
        budget: &mut Budget,
    ) -> Result<Option<bool>, Error> {
        if word.is_empty() {
            return Ok(Some(false));
        }
        let mut list = PageRequest::default();
        loop {
            budget.steps(1);
            let some = BLOCKS.range_of(ctx, &page, &list)?;
            for (_, block) in &some.items {
                match self.held(&block.text, word, budget) {
                    Held::ByAnEarlierWord => return Ok(Some(true)),
                    Held::Unread => return Ok(None),
                    Held::No | Held::Here => {}
                }
            }
            list.after = some.next;
            if list.after.is_none() {
                return Ok(Some(false));
            }
        }
    }

    fn held(&self, text: &str, word: &str, budget: &mut Budget) -> Held {
        if !budget.affords(text) {
            return Held::Unread;
        }
        budget.read(text);
        let folded = words::fold(text);
        let as_typed = self.terms.iter().all(|term| folded.contains(term.as_str()));
        let holds = as_typed && self.wanted.held_by(&folded, budget);
        if !holds {
            return Held::No;
        }
        let start = self.wanted.lists().start.filter(|_| !word.is_empty());
        let is_told = |start: String| words::starts_before(&folded, &start, word, budget);
        match start.is_some_and(is_told) {
            true => Held::ByAnEarlierWord,
            false => Held::Here,
        }
    }

    fn lists(
        &self,
        ctx: &QueryCtx,
        within: &[u8],
        head: &dyn Fn(&str) -> Vec<u8>,
        word: &str,
    ) -> Result<(Vec<Heads>, Option<String>), Error> {
        let (words, next) = self.wanted.lists().joined(|start| {
            let found = starting(|range| Ok(ctx.scan(range)), within, start, word)?;
            Ok::<_, Error>((found.words, found.next))
        })?;
        let heads = |words: Vec<String>| words.iter().map(|word| head(word)).collect();
        Ok((words.into_iter().map(heads).collect(), next))
    }
}

fn title_of(ctx: &QueryCtx, page: PageId) -> Result<String, Error> {
    let title = BLOCKS.get(ctx, &(page, TITLE))?;
    Ok(title.map(|title| title.text).unwrap_or_default())
}

fn just_past(at: Vec<u8>) -> Vec<u8> {
    [at, vec![0]].concat()
}

fn past_page(newest_first: u64, page: PageId) -> Option<Vec<u8>> {
    abi::prefix_end(&(newest_first, page).key_bytes())
}

enum Step {
    At(Vec<u8>),
    Spent,
    Done,
}

struct Join {
    streams: Vec<Stream>,
    from: Vec<u8>,
}

impl Join {
    fn of(ctx: &QueryCtx, lists: Vec<Heads>, from: Vec<u8>, budget: &mut Budget) -> Join {
        let streams = (lists.into_iter())
            .map(|heads| Stream::of(ctx, heads, &from, budget))
            .collect();
        Join { streams, from }
    }

    fn next(&mut self, ctx: &QueryCtx, budget: &mut Budget) -> Step {
        loop {
            for stream in &mut self.streams {
                stream.seek(ctx, &self.from, budget);
            }
            let fronts: Option<Vec<&[u8]>> = self.streams.iter().map(Stream::front).collect();
            let furthest = fronts.as_ref().and_then(|fronts| fronts.iter().max());
            let Some(furthest) = furthest.map(|at| at.to_vec()) else {
                return Step::Done;
            };
            let agreed = fronts.iter().flatten().all(|at| *at == furthest.as_slice());
            if furthest > self.from {
                budget.moved();
            }
            self.from = furthest;
            if budget.is_spent() {
                return Step::Spent;
            }
            if agreed {
                return Step::At(self.from.clone());
            }
        }
    }
}

struct Stream {
    heads: BinaryHeap<Reverse<(Vec<u8>, Vec<u8>)>>,
}

impl Stream {
    fn of(ctx: &QueryCtx, heads: Heads, from: &[u8], budget: &mut Budget) -> Stream {
        let mut found = BinaryHeap::new();
        for head in heads {
            if let Some(at) = first(ctx, &head, from, budget) {
                found.push(Reverse((at, head)));
            }
        }
        Stream { heads: found }
    }

    fn front(&self) -> Option<&[u8]> {
        self.heads.peek().map(|Reverse((at, _))| at.as_slice())
    }

    fn seek(&mut self, ctx: &QueryCtx, to: &[u8], budget: &mut Budget) {
        while self.front().is_some_and(|at| at < to) {
            let Some(Reverse((_, head))) = self.heads.pop() else {
                return;
            };
            if let Some(at) = first(ctx, &head, to, budget) {
                self.heads.push(Reverse((at, head)));
            }
        }
    }
}

fn first(ctx: &QueryCtx, head: &[u8], from: &[u8], budget: &mut Budget) -> Option<Vec<u8>> {
    budget.steps(1);
    let range = Range::new([head, from].concat(), abi::prefix_end(head)).limit(1);
    let found = ctx.scan(range).into_iter().next()?;
    found.key.get(head.len()..).map(<[u8]>::to_vec)
}
