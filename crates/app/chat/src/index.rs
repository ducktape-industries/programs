//! The word index search reads: each word of a message's text and each of its `#tags`, kept as
//! the message is written, chat-wide and room by room, so a search reads the messages holding its
//! words and no others.
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

use ::program::{Error, ExecCtx, QueryCtx, Range, corrupt, invalid};
use store::KeyCodec;

use crate::reader::Reader;
use crate::sealed::is_sealed;
use crate::state::{INDEX_BUILT, MESSAGES, ROOM_WORDS, Stored, WORDS, newest_first, stored};
use crate::text::fold;
use crate::unspaced::{JOINING, UNSPACED};
use crate::{Block, MsgRow, Op, plain_text, tags};

pub(crate) type Place = (u64, u64, String);

pub(crate) type Entry = (String, u64, u64, String);

pub(crate) fn place(time: u64, seq: u64, channel_id: &str) -> Place {
    (newest_first(time), newest_first(seq), channel_id.to_owned())
}

#[derive(Clone, Copy, PartialEq)]
enum Class {
    Between,
    Unspaced,
    Spaced,
    Alone,
}

fn listed(table: &[(char, char)], c: char) -> bool {
    let at = table.partition_point(|(_, last)| *last < c);
    table.get(at).is_some_and(|(first, _)| *first <= c)
}

fn class(c: char) -> Class {
    let separates = c.is_whitespace() || c.is_ascii_punctuation() || c.is_control();
    if separates {
        return Class::Between;
    }
    if !c.is_alphanumeric() {
        return Class::Alone;
    }
    match listed(&UNSPACED, c) {
        true => Class::Unspaced,
        false => Class::Spaced,
    }
}

fn classed(folded: &str) -> Vec<(usize, usize, Class)> {
    let mut previous = Class::Between;
    let classes = folded.char_indices().map(|(at, c)| {
        let starts_or_continues_an_unspaced_run =
            matches!(previous, Class::Unspaced | Class::Between);
        let joins_an_unspaced_run = starts_or_continues_an_unspaced_run && listed(&JOINING, c);
        let class = match joins_an_unspaced_run {
            true => Class::Unspaced,
            false => class(c),
        };
        previous = class;
        (at, at + c.len_utf8(), class)
    });
    classes.collect()
}

pub(crate) fn pieces(folded: &str) -> Vec<(&str, bool)> {
    let classes = classed(folded);
    let class_at = |at: usize| classes.get(at).map(|(_, _, class)| *class);
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(&(start, end, class)) = classes.get(at) {
        match class {
            Class::Between => {}
            Class::Alone => found.push((&folded[start..end], true)),
            Class::Spaced => {
                let mut last = at;
                while class_at(last + 1) == Some(Class::Spaced) {
                    last += 1;
                }
                found.push((&folded[start..classes[last].1], true));
                at = last;
            }
            Class::Unspaced => match class_at(at + 1) == Some(Class::Unspaced) {
                true => found.push((&folded[start..classes[at + 1].1], true)),
                false => found.push((&folded[start..end], false)),
            },
        }
        at += 1;
    }
    found
}

pub(crate) fn entries(at: &Place, blocks: &[Block]) -> BTreeSet<Entry> {
    let flat = fold(&plain_text(blocks));
    let labels = tags(blocks).into_iter().map(|label| format!("#{label}"));
    let (time, seq, channel_id) = at;
    let words = pieces(&flat).into_iter().map(|(word, _)| word.to_owned());
    words
        .chain(labels)
        .map(|word| (word, *time, *seq, channel_id.clone()))
        .collect()
}

fn mark(ctx: &ExecCtx, entry: &Entry, kept: bool) {
    let (word, time, seq, channel_id) = entry.clone();
    let in_room = (channel_id, word, time, seq);
    match kept {
        true => {
            WORDS.insert(ctx, entry);
            ROOM_WORDS.insert(ctx, &in_room);
        }
        false => {
            WORDS.remove(ctx, entry);
            ROOM_WORDS.remove(ctx, &in_room);
        }
    }
}

pub(crate) fn rewrite(
    ctx: &ExecCtx,
    before: Option<Vec<Block>>,
    row: &MsgRow,
) -> Result<(), Error> {
    if before.as_deref() == Some(row.blocks.as_slice()) {
        return Ok(());
    }
    if before.is_none() {
        start(ctx)?;
    }
    let at = place(row.time, row.seq, &row.channel_id);
    let was = before
        .map(|blocks| entries(&at, &blocks))
        .unwrap_or_default();
    let is = entries(&at, &row.blocks);
    for gone in was.difference(&is) {
        mark(ctx, gone, false);
    }
    for came in is.difference(&was) {
        mark(ctx, came, true);
    }
    Ok(())
}

fn start(ctx: &ExecCtx) -> Result<(), Error> {
    if built(ctx)? {
        return Ok(());
    }
    let none_kept = ctx
        .scan(Range::prefix(MESSAGES.prefix()).limit(1))
        .is_empty();
    if none_kept {
        INDEX_BUILT.put(ctx, &());
    }
    Ok(())
}

pub(crate) fn built(ctx: &QueryCtx) -> Result<bool, Error> {
    Ok(INDEX_BUILT.get(ctx)?.is_some())
}

pub(crate) fn index_text(ctx: &ExecCtx, after: Option<Vec<u8>>, limit: u64) -> Result<(), Error> {
    if limit == 0 {
        return Err(invalid(
            "limit is how many messages a run indexes: at least 1",
        ));
    }
    if built(ctx)? {
        ctx.set_return_data(abi::encode(&None::<Vec<u8>>));
        return Ok(());
    }
    let page = MESSAGES.batch(ctx, after.as_deref(), limit)?;
    for (_, row) in &page.rows {
        let at = place(row.time, row.seq, &row.channel_id);
        for entry in entries(&at, &row.blocks) {
            mark(ctx, &entry, true);
        }
    }
    ctx.set_return_data(abi::encode(&page.next));
    let Some(next) = page.next else {
        INDEX_BUILT.put(ctx, &());
        return Ok(());
    };
    let again = Op::IndexText {
        after: Some(next),
        limit,
    };
    ownership::again_next_block(ctx, &again)
}

pub(crate) struct Wanted {
    whole: BTreeSet<String>,
    starts: BTreeSet<String>,
}

pub(crate) fn wanted(terms: &[String]) -> Result<Wanted, Error> {
    let mut asked: Vec<(String, bool)> = Vec::new();
    for term in terms {
        let before = asked.len();
        let found = pieces(term).into_iter();
        asked.extend(found.map(|(piece, whole)| (piece.to_owned(), whole)));
        if asked.len() == before {
            let why = format!("{term} has no word to search for");
            return Err(invalid(why));
        }
    }
    let last = asked.pop().map(|(piece, _)| piece);
    let (whole, started): (Vec<_>, Vec<_>) = asked.into_iter().partition(|(_, whole)| *whole);
    let whole: BTreeSet<String> = whole.into_iter().map(|(piece, _)| piece).collect();
    let covered = |start: &String| whole.iter().any(|word| word.starts_with(start.as_str()));
    let starts = (started.into_iter().map(|(piece, _)| piece))
        .chain(last)
        .filter(|start| !covered(start))
        .collect();
    Ok(Wanted { whole, starts })
}

impl Wanted {
    pub(crate) fn held_by(&self, folded: &str) -> bool {
        let held: BTreeSet<&str> = pieces(folded).into_iter().map(|(word, _)| word).collect();
        let whole = self.whole.iter().all(|word| held.contains(word.as_str()));
        let starts = self.starts.iter().all(|start| {
            let next = held.range::<&str, _>(start.as_str()..).next();
            next.is_some_and(|word| word.starts_with(start.as_str()))
        });
        whole && starts
    }

    pub(crate) fn lists(&self) -> Lists {
        match self.whole.is_empty() {
            true => Lists::Starting(self.starts.iter().cloned().collect()),
            false => Lists::Words(self.whole.iter().cloned().collect()),
        }
    }
}

pub(crate) enum Lists {
    Words(Vec<String>),
    Starting(Vec<String>),
}

struct Scope {
    room: Option<(String, Vec<u8>)>,
}

impl Scope {
    fn of(channel_id: Option<&str>) -> Scope {
        let room = channel_id.map(|id| (id.to_owned(), id.to_owned().key_bytes()));
        Scope { room }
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

pub(crate) fn joined(
    ctx: &QueryCtx,
    reader: &Reader,
    lists: Lists,
    channel_id: Option<&str>,
    after: Option<&Place>,
    want: usize,
    keep: impl Fn(&Stored) -> bool,
) -> Result<Vec<Stored>, Error> {
    let scope = Scope::of(channel_id);
    let mut from = match after {
        Some(after) => [after.key_bytes(), vec![0]].concat(),
        None => Vec::new(),
    };
    let mut streams: Vec<Stream> = match lists {
        Lists::Words(words) => (words.into_iter())
            .map(|word| Stream::of(ctx, &scope, vec![word], &from))
            .collect(),
        Lists::Starting(starts) => {
            let mut streams = Vec::new();
            for start in starts {
                let words = starting(ctx, &scope, &start)?;
                streams.push(Stream::of(ctx, &scope, words, &from));
            }
            streams
        }
    };
    let mut readable: BTreeMap<String, bool> = BTreeMap::new();
    let mut found = Vec::new();
    while found.len() < want {
        for stream in &mut streams {
            stream.seek(ctx, &scope, &from);
        }
        let fronts: Option<Vec<&[u8]>> = streams.iter().map(Stream::front).collect();
        let furthest = fronts.as_ref().and_then(|fronts| fronts.iter().max());
        let Some(furthest) = furthest.map(|at| at.to_vec()) else {
            return Ok(found);
        };
        let agreed = fronts.iter().flatten().all(|at| *at == furthest.as_slice());
        from = furthest;
        if !agreed {
            continue;
        }
        let unread = || corrupt(WORDS.prefix(), &from, "a place does not decode");
        let (_, seq, channel) = Place::decode_key(&mut from.as_slice()).ok_or_else(unread)?;
        from.push(0);
        if channel_id.is_some_and(|id| id != channel) {
            continue;
        }
        let may_read = match readable.get(&channel) {
            Some(known) => *known,
            None => {
                let open = !is_sealed(ctx, &channel) && reader.may_read(ctx, &channel)?;
                readable.insert(channel.clone(), open);
                open
            }
        };
        if !may_read {
            continue;
        }
        let row = stored(ctx, &(channel, newest_first(seq)))?;
        found.extend(row.filter(|row| keep(row)));
    }
    Ok(found)
}

struct Stream {
    heads: BinaryHeap<Reverse<(Vec<u8>, String)>>,
}

impl Stream {
    fn of(ctx: &QueryCtx, scope: &Scope, words: Vec<String>, from: &[u8]) -> Stream {
        let mut heads = BinaryHeap::new();
        for word in words {
            if let Some(at) = first(ctx, scope, &word, from) {
                heads.push(Reverse((at, word)));
            }
        }
        Stream { heads }
    }

    fn front(&self) -> Option<&[u8]> {
        self.heads.peek().map(|Reverse((at, _))| at.as_slice())
    }

    fn seek(&mut self, ctx: &QueryCtx, scope: &Scope, to: &[u8]) {
        while self.front().is_some_and(|at| at < to) {
            let Some(Reverse((_, word))) = self.heads.pop() else {
                return;
            };
            if let Some(at) = first(ctx, scope, &word, to) {
                self.heads.push(Reverse((at, word)));
            }
        }
    }
}

fn first(ctx: &QueryCtx, scope: &Scope, word: &str, from: &[u8]) -> Option<Vec<u8>> {
    let head = scope.head(word);
    let start = [head.clone(), scope.inward(from)].concat();
    let range = Range::new(start, abi::prefix_end(&head)).limit(1);
    let found = ctx.scan(range).into_iter().next()?;
    found.key.get(head.len()..).map(|at| scope.outward(at))
}

fn starting(ctx: &QueryCtx, scope: &Scope, start: &str) -> Result<Vec<String>, Error> {
    let table = scope.table();
    let mut from = [table.as_slice(), start.as_bytes()].concat();
    let end = abi::prefix_end(&from);
    let mut found = Vec::new();
    loop {
        let range = Range::new(from.clone(), end.clone()).limit(1);
        let Some(entry) = ctx.scan(range).into_iter().next() else {
            return Ok(found);
        };
        let mut rest = entry.key.get(table.len()..).unwrap_or_default();
        let unread = || corrupt(WORDS.prefix(), &entry.key, "a word does not decode");
        let word = String::decode_key(&mut rest).ok_or_else(unread)?;
        let past = abi::prefix_end(&scope.head(&word));
        found.push(word);
        let Some(past) = past else {
            return Ok(found);
        };
        from = past;
    }
}
