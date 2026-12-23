//! Search: each word of a page's title and blocks, kept as the edit that writes it lands, and the
//! pages of a place holding every word of a text, the pages whose title holds them first.
use std::cmp::Reverse;
use std::collections::{BTreeSet, BinaryHeap};

use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, Range, corrupt, invalid};
use store::{KeyCodec, PageRequest, PageResponse};
use words::{Lists, Wanted};

use crate::rules::live;
use crate::state::{BLOCKS, PAGES, TITLE_WORDS, WORDS};
use crate::{BlockId, Hit, Page, PageId, Place, TITLE};

const TITLES: u8 = 0;
const BODIES: u8 = 1;

type At = (u8, u64, PageId);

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
            newest_first: u64::MAX - page.made,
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

pub(crate) fn index_words_page(ctx: &ExecCtx, list: PageRequest) -> Result<Option<Vec<u8>>, Error> {
    let walked = BLOCKS.range(ctx, &list)?;
    for ((page, block), row) in &walked.items {
        index_block(ctx, *page, *block, &row.text)?;
    }
    Ok(walked.next)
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

pub(crate) fn index_words(ctx: &ExecCtx, list: PageRequest) -> Result<(), Error> {
    let answered = index_words_page(ctx, list)?;
    ctx.set_return_data(abi::encode(&answered));
    Ok(())
}

pub(crate) fn search(
    ctx: &QueryCtx,
    place: &Place,
    text: &str,
    list: &PageRequest,
) -> Result<PageResponse<Hit>, Error> {
    let terms = words::search_terms(text);
    let wanted = match terms.is_empty() {
        true => return Err(invalid("nothing to search for")),
        false => words::wanted(&terms).map_err(invalid)?,
    };
    let asked = Asked {
        place: place.key(),
        terms,
        wanted,
    };
    let listing = list.listing(ctx, PageRequest::scope_of(&(&asked.place, &asked.terms)))?;
    let after = match listing.after() {
        None => None,
        Some(mut bytes) => Some(At::decode_key(&mut bytes).ok_or_else(|| {
            invalid("a search page cursor does not decode: search again without a cursor")
        })?),
    };
    let want = usize::try_from(listing.limit())
        .unwrap_or(usize::MAX)
        .saturating_add(1);
    let mut hits = Vec::new();
    asked.titles(ctx, after, want, &mut hits)?;
    asked.bodies(ctx, after, want, &mut hits)?;
    Ok(listing.reply(hits))
}

struct Asked {
    place: Option<AccountNumber>,
    terms: Vec<String>,
    wanted: Wanted,
}

enum Body {
    NextBlock,
    NextPage,
    Found(Box<Hit>),
}

impl Asked {
    fn titles(
        &self,
        ctx: &QueryCtx,
        after: Option<At>,
        want: usize,
        hits: &mut Vec<(Vec<u8>, Hit)>,
    ) -> Result<(), Error> {
        let from = match after {
            None => Vec::new(),
            Some((TITLES, newest_first, page)) => just_past((newest_first, page).key_bytes()),
            Some(_) => return Ok(()),
        };
        let within = TITLE_WORDS.key(&self.place);
        let head = |word: &str| TITLE_WORDS.key(&(self.place, word.to_owned()));
        let mut join = Join::of(ctx, self.lists(ctx, &within, &head)?, from);
        while hits.len() < want {
            let Some(at) = join.next(ctx) else {
                return Ok(());
            };
            let unread = || corrupt(TITLE_WORDS.prefix(), &at, "a title word does not decode");
            let (newest_first, page) =
                <(u64, PageId)>::decode_key(&mut at.as_slice()).ok_or_else(unread)?;
            if let Some(hit) = self.title_hit(ctx, page)? {
                hits.push(((TITLES, newest_first, page).key_bytes(), hit));
            }
            join.from = just_past(at);
        }
        Ok(())
    }

    fn bodies(
        &self,
        ctx: &QueryCtx,
        after: Option<At>,
        want: usize,
        hits: &mut Vec<(Vec<u8>, Hit)>,
    ) -> Result<(), Error> {
        let from = match after {
            Some((BODIES, newest_first, page)) => past_page(newest_first, page),
            _ => Some(Vec::new()),
        };
        let full = hits.len() >= want;
        let Some(from) = from.filter(|_| !full) else {
            return Ok(());
        };
        let within = WORDS.key(&self.place);
        let head = |word: &str| WORDS.key(&(self.place, word.to_owned()));
        let mut join = Join::of(ctx, self.lists(ctx, &within, &head)?, from);
        while hits.len() < want {
            let Some(at) = join.next(ctx) else {
                return Ok(());
            };
            let unread = || corrupt(WORDS.prefix(), &at, "a word does not decode");
            let (newest_first, page, block) =
                <(u64, PageId, BlockId)>::decode_key(&mut at.as_slice()).ok_or_else(unread)?;
            let past = past_page(newest_first, page);
            let moved_on = match self.body(ctx, page, block)? {
                Body::NextBlock => Some(just_past(at)),
                Body::NextPage => past,
                Body::Found(hit) => {
                    hits.push(((BODIES, newest_first, page).key_bytes(), *hit));
                    past
                }
            };
            let Some(from) = moved_on else {
                return Ok(());
            };
            join.from = from;
        }
        Ok(())
    }

    fn title_hit(&self, ctx: &QueryCtx, page: PageId) -> Result<Option<Hit>, Error> {
        let Some(row) = live(ctx, page)? else {
            return Ok(None);
        };
        let title = title_of(ctx, page)?;
        let held = self.holds(&title);
        Ok(held.then_some(Hit {
            page: row,
            title,
            in_title: true,
            block: None,
        }))
    }

    fn body(&self, ctx: &QueryCtx, page: PageId, block: BlockId) -> Result<Body, Error> {
        let Some(row) = BLOCKS.get(ctx, &(page, block))? else {
            return Ok(Body::NextBlock);
        };
        if !self.holds(&row.text) {
            return Ok(Body::NextBlock);
        }
        let Some(standing) = live(ctx, page)? else {
            return Ok(Body::NextPage);
        };
        let title = title_of(ctx, page)?;
        if self.holds(&title) {
            return Ok(Body::NextPage);
        }
        Ok(Body::Found(Box::new(Hit {
            page: standing,
            title,
            in_title: false,
            block: Some(row),
        })))
    }

    fn holds(&self, text: &str) -> bool {
        let folded = words::fold(text);
        let as_typed = self.terms.iter().all(|term| folded.contains(term.as_str()));
        as_typed && self.wanted.held_by(&folded)
    }

    fn lists(
        &self,
        ctx: &QueryCtx,
        within: &[u8],
        head: &dyn Fn(&str) -> Vec<u8>,
    ) -> Result<Vec<Vec<Vec<u8>>>, Error> {
        match self.wanted.lists() {
            Lists::Words(words) => Ok(words.iter().map(|word| vec![head(word)]).collect()),
            Lists::Starting(starts) => (starts.iter())
                .map(|start| starting(ctx, within, start, head))
                .collect(),
        }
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

fn starting(
    ctx: &QueryCtx,
    within: &[u8],
    start: &str,
    head: &dyn Fn(&str) -> Vec<u8>,
) -> Result<Vec<Vec<u8>>, Error> {
    let mut from = [within, start.as_bytes()].concat();
    let end = abi::prefix_end(&from);
    let mut found = Vec::new();
    loop {
        let range = Range::new(from.clone(), end.clone()).limit(1);
        let Some(entry) = ctx.scan(range).into_iter().next() else {
            return Ok(found);
        };
        let mut rest = entry.key.get(within.len()..).unwrap_or_default();
        let unread = || corrupt(WORDS.prefix(), &entry.key, "a word does not decode");
        let word = String::decode_key(&mut rest).ok_or_else(unread)?;
        let word_head = head(&word);
        let past = abi::prefix_end(&word_head);
        found.push(word_head);
        let Some(past) = past else {
            return Ok(found);
        };
        from = past;
    }
}

struct Join {
    streams: Vec<Stream>,
    from: Vec<u8>,
}

impl Join {
    fn of(ctx: &QueryCtx, lists: Vec<Vec<Vec<u8>>>, from: Vec<u8>) -> Join {
        let streams = (lists.into_iter())
            .map(|heads| Stream::of(ctx, heads, &from))
            .collect();
        Join { streams, from }
    }

    fn next(&mut self, ctx: &QueryCtx) -> Option<Vec<u8>> {
        loop {
            for stream in &mut self.streams {
                stream.seek(ctx, &self.from);
            }
            let fronts: Vec<&[u8]> = self
                .streams
                .iter()
                .map(Stream::front)
                .collect::<Option<_>>()?;
            let furthest = fronts.iter().max()?.to_vec();
            let agreed = fronts.iter().all(|at| *at == furthest.as_slice());
            self.from = furthest;
            if agreed {
                return Some(self.from.clone());
            }
        }
    }
}

struct Stream {
    heads: BinaryHeap<Reverse<(Vec<u8>, Vec<u8>)>>,
}

impl Stream {
    fn of(ctx: &QueryCtx, heads: Vec<Vec<u8>>, from: &[u8]) -> Stream {
        let mut found = BinaryHeap::new();
        for head in heads {
            if let Some(at) = first(ctx, &head, from) {
                found.push(Reverse((at, head)));
            }
        }
        Stream { heads: found }
    }

    fn front(&self) -> Option<&[u8]> {
        self.heads.peek().map(|Reverse((at, _))| at.as_slice())
    }

    fn seek(&mut self, ctx: &QueryCtx, to: &[u8]) {
        while self.front().is_some_and(|at| at < to) {
            let Some(Reverse((_, head))) = self.heads.pop() else {
                return;
            };
            if let Some(at) = first(ctx, &head, to) {
                self.heads.push(Reverse((at, head)));
            }
        }
    }
}

fn first(ctx: &QueryCtx, head: &[u8], from: &[u8]) -> Option<Vec<u8>> {
    let range = Range::new([head, from].concat(), abi::prefix_end(head)).limit(1);
    let found = ctx.scan(range).into_iter().next()?;
    found.key.get(head.len()..).map(<[u8]>::to_vec)
}
