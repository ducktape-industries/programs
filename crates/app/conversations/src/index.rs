//! The word index search reads: each word of a message's text and each of its `#tags`, over every
//! conversation and one by one, so a search reads the messages holding its words and no others. The words of
//! a new message wait in one row (`waiting`) until many messages' come into the packs together.
pub(crate) use conversations_contract::{Place, SearchAt};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap, VecDeque};

use ::program::{Error, ExecCtx, QueryCtx, Range, corrupt};
use borsh::BorshSerialize;

use store::{KeyCodec, LISTED, starting};
use words::{Budget, Lists, fold, pieces, starts_before};

use crate::reader::Reader;
use crate::sealed::is_sealed;
use crate::state::{ROOM_WORDS, Stored, WORDS, newest_first, stored};
use crate::waiting;

use crate::{Block, MsgRow, Op, plain_text, tags};

const STEPS_OF_A_ROOM: u64 = 5;

/// The conversations a search reads: every one, one alone, or those whose key starts as given.
/// A page's cursor names it, one of the first two as the optional key it was before.
#[derive(BorshSerialize)]
pub(crate) enum Within {
    Everywhere,
    One(String),
    Under(String),
}

impl Within {
    pub(crate) fn of(root_key: Option<String>) -> Within {
        root_key.map_or(Within::Everywhere, Within::One)
    }

    fn one(&self) -> Option<&str> {
        match self {
            Within::One(root_key) => Some(root_key),
            Within::Everywhere | Within::Under(_) => None,
        }
    }

    fn holds(&self, root_key: &str) -> bool {
        match self {
            Within::Everywhere => true,
            Within::One(only) => only == root_key,
            Within::Under(start) => root_key.starts_with(start),
        }
    }
}

pub(crate) fn place(time: u64, seq: u64, root_key: &str) -> Place {
    (newest_first(time), newest_first(seq), root_key.to_owned())
}

pub(crate) fn words_of(blocks: &[Block]) -> BTreeSet<String> {
    let flat = fold(&plain_text(blocks));
    let labels = tags(blocks).into_iter().map(|label| format!("#{label}"));
    let words = pieces(&flat).into_iter().map(|(word, _)| word.to_owned());
    words.chain(labels).collect()
}

pub(crate) fn rewrite(
    ctx: &ExecCtx,
    before: Option<Vec<Block>>,
    row: &MsgRow,
) -> Result<(), Error> {
    let now = crate::voices::worded(ctx, &row.root_key, row.seq, &row.blocks)?;
    if before.as_deref() == Some(&*now) {
        return Ok(());
    }
    let is_new = before.is_none();
    let was = before.map(|blocks| words_of(&blocks)).unwrap_or_default();
    let at = place(row.time, row.seq, &row.root_key);
    let asks_for_a_run = waiting::rewrite(ctx, &at, &was, &words_of(&now))?;
    if asks_for_a_run | (is_new & waiting::asks_for_a_run(row.seq)) {
        moves::book_apart(ctx, &Op::CarryOn)?;
    }
    Ok(())
}

pub(crate) fn reworded(ctx: &ExecCtx, row: &MsgRow) -> Result<(), Error> {
    let now = crate::voices::worded(ctx, &row.root_key, row.seq, &row.blocks)?;
    let at = place(row.time, row.seq, &row.root_key);
    let asks_for_a_run = waiting::rewrite(ctx, &at, &words_of(&row.blocks), &words_of(&now))?;
    if asks_for_a_run {
        moves::book_apart(ctx, &Op::CarryOn)?;
    }
    Ok(())
}

struct Scope {
    room: Option<(String, Vec<u8>)>,
    waiting: BTreeSet<Vec<u8>>,
}

impl Scope {
    fn of(
        ctx: &QueryCtx,
        root_key: Option<&str>,
        lists: &Lists,
        budget: &mut Budget,
    ) -> Result<Scope, Error> {
        let room = root_key.map(|id| (id.to_owned(), id.to_owned().key_bytes()));
        let waiting = waiting::asked_for(ctx, root_key, lists, budget)?;
        Ok(Scope { room, waiting })
    }

    fn rows(&self, ctx: &QueryCtx, range: Range) -> Result<Vec<::program::Entry>, Error> {
        let packed = match &self.room {
            None => WORDS.entries(ctx, range.clone()),
            Some(_) => ROOM_WORDS.entries(ctx, range.clone()),
        };
        Ok(waiting::beside(&self.waiting, &range, packed?))
    }

    fn table(&self) -> Vec<u8> {
        match &self.room {
            None => WORDS.prefix().as_bytes().to_vec(),
            Some((id, _)) => ROOM_WORDS.key(id),
        }
    }

    fn head(&self, word: &str) -> Vec<u8> {
        match &self.room {
            None => WORDS.key(&word.to_owned()),
            Some((id, _)) => ROOM_WORDS.key(&(id.clone(), word.to_owned())),
        }
    }

    fn inward(&self, from: &[u8]) -> Vec<u8> {
        let Some((_, room)) = &self.room else {
            return from.to_vec();
        };
        let Some((when, rest)) = from.split_at_checked(16) else {
            return from.to_vec();
        };
        [when, rest.strip_prefix(room.as_slice()).unwrap_or(rest)].concat()
    }

    fn outward(&self, found: &[u8]) -> Vec<u8> {
        match &self.room {
            None => found.to_vec(),
            Some((_, room)) => [found, room.as_slice()].concat(),
        }
    }
}

/// Some of the messages a search finds, and where it goes on.
pub(crate) struct Hits {
    pub(crate) rows: Vec<Stored>,
    pub(crate) next: Option<SearchAt>,
}

pub(crate) fn joined(
    ctx: &QueryCtx,
    reader: &Reader,
    lists: Lists,
    within: &Within,
    at: SearchAt,
    most: usize,
    keep: impl Fn(&Stored, &str, &mut Budget) -> bool,
) -> Result<Hits, Error> {
    let SearchAt { mut place, word } = at;
    let mut from = just_past(place.key_bytes());
    let mut budget = Budget::of_a_page();
    let scope = Scope::of(ctx, within.one(), &lists, &mut budget)?;
    let (words, next) = lists.joined(|start| {
        let found = starting(|range| scope.rows(ctx, range), &scope.table(), start, &word)?;
        Ok::<_, Error>((found.words, found.next))
    })?;
    let next = next.map(|word| SearchAt {
        place: Place::default(),
        word,
    });
    let is_told = |flat: &str, budget: &mut Budget| {
        let start = lists.start.as_deref().filter(|_| !word.is_empty());
        start.is_some_and(|start| starts_before(flat, start, &word, budget))
    };
    let mut streams: Vec<Stream> = (words.into_iter())
        .map(|words| Stream::of(ctx, &scope, words, &from, &mut budget))
        .collect::<Result<_, Error>>()?;
    let mut readable: BTreeMap<String, bool> = BTreeMap::new();
    let mut may_read = |channel: &String, budget: &mut Budget| match readable.get(channel) {
        Some(known) => Ok::<_, Error>(*known),
        None => {
            budget.steps(STEPS_OF_A_ROOM);
            let open = !is_sealed(ctx, channel) && reader.may_read(ctx, channel)?;
            readable.insert(channel.clone(), open);
            Ok(open)
        }
    };
    let mut rows = Vec::new();
    loop {
        for stream in &mut streams {
            stream.seek(ctx, &scope, &from, &mut budget)?;
        }
        let fronts: Option<Vec<&[u8]>> = streams.iter().map(Stream::front).collect();
        let ends = fronts.and_then(|fronts| Some((*fronts.iter().min()?, *fronts.iter().max()?)));
        let Some((nearest, furthest)) = ends else {
            return Ok(Hits { rows, next });
        };
        let unread = || corrupt(WORDS.prefix(), nearest, "a place does not decode");
        let here = Place::decode_key(&mut &*nearest).ok_or_else(unread)?;
        let holds_all = nearest == furthest;
        from = match holds_all {
            true => just_past(nearest.to_vec()),
            false => furthest.to_vec(),
        };
        let (_, seq, channel) = &here;
        let is_asked = holds_all && within.holds(channel);
        let row = match is_asked && may_read(channel, &mut budget)? {
            true => stored(ctx, &(channel.clone(), newest_first(*seq)))?,
            false => None,
        };
        let row = row
            .map(|kept| {
                let seq = newest_first(*seq);
                let blocks = crate::voices::worded(ctx, channel, seq, &kept.blocks)?;
                Ok::<_, Error>((plain_text(&blocks), kept))
            })
            .transpose()?;
        let is_afforded = row.as_ref().is_none_or(|(text, _)| budget.affords(text));
        if !is_afforded {
            let next = Some(SearchAt { place, word });
            return Ok(Hits { rows, next });
        }
        let hit = row.filter(|(text, row)| {
            budget.read(text);
            let flat = fold(text);
            keep(row, &flat, &mut budget) && !is_told(&flat, &mut budget)
        });
        if let Some((_, row)) = hit {
            if rows.len() >= most {
                let next = Some(SearchAt { place, word });
                return Ok(Hits { rows, next });
            }
            rows.push(row);
        }
        place = here;
        budget.moved();
        if budget.is_spent() {
            let next = Some(SearchAt { place, word });
            return Ok(Hits { rows, next });
        }
    }
}

fn just_past(mut key: Vec<u8>) -> Vec<u8> {
    key.push(0);
    key
}

/// The places some words are at, nearest first, each word's next few read at once.
struct Stream {
    heads: BinaryHeap<Reverse<(Vec<u8>, String)>>,
    ahead: BTreeMap<String, VecDeque<Vec<u8>>>,
}

impl Stream {
    fn of(
        ctx: &QueryCtx,
        scope: &Scope,
        words: Vec<String>,
        from: &[u8],
        budget: &mut Budget,
    ) -> Result<Stream, Error> {
        let mut stream = Stream {
            heads: BinaryHeap::new(),
            ahead: BTreeMap::new(),
        };
        for word in words {
            stream.place(ctx, scope, word, from, budget)?;
        }
        Ok(stream)
    }

    fn front(&self) -> Option<&[u8]> {
        self.heads.peek().map(|Reverse((at, _))| at.as_slice())
    }

    fn seek(
        &mut self,
        ctx: &QueryCtx,
        scope: &Scope,
        to: &[u8],
        budget: &mut Budget,
    ) -> Result<(), Error> {
        while self.front().is_some_and(|at| at < to) {
            let Some(Reverse((_, word))) = self.heads.pop() else {
                break;
            };
            self.place(ctx, scope, word, to, budget)?;
        }
        Ok(())
    }

    fn place(
        &mut self,
        ctx: &QueryCtx,
        scope: &Scope,
        word: String,
        from: &[u8],
        budget: &mut Budget,
    ) -> Result<(), Error> {
        let ahead = self.ahead.entry(word.clone()).or_default();
        budget.steps(1);
        while ahead.front().is_some_and(|at| at.as_slice() < from) {
            ahead.pop_front();
        }
        if ahead.is_empty() {
            let head = scope.head(&word);
            let start = [head.clone(), scope.inward(from)].concat();
            let range = Range::new(start, abi::prefix_end(&head)).limit(LISTED);
            let found = scope.rows(ctx, range)?.into_iter();
            ahead.extend(found.filter_map(|row| Some(scope.outward(row.key.get(head.len()..)?))));
        }
        if let Some(at) = ahead.front() {
            self.heads.push(Reverse((at.clone(), word)));
        }
        Ok(())
    }
}
