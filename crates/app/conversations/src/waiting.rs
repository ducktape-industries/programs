//! The words of new messages, which wait for the search index. A message writes its words in one row
//! here and nothing in the packs, whatever it says. `bring` takes the oldest of the waiting messages
//! into the packs together, a part a run, so that a word many of them say is written once. A search
//! reads the packs and, beside them, what waits.
use std::cmp::Reverse;
use std::collections::{BTreeSet, BinaryHeap};

use ::program::{Entry, Error, ExecCtx, QueryCtx, Range};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use words::{Budget, Lists};

use crate::index::Place;
use crate::state::{BROUGHT, ROOM_WORDS, RootKey, WAITING, WORDS};

/// How many messages a batch brings in: half as many cost each message half as many packs more.
const AT_ONCE: u64 = 1024;
/// So many that a run a block keeps up with a hundred times the messages duckpond took in
/// December 2026: twelve a second, some eighteen packs each.
const PACKS_A_RUN: u64 = 256;
const ROWS_A_RUN: u64 = 256;
const MESSAGES_A_LOOK: u64 = 64;
/// The bytes of words a message may leave waiting: every search and every run reads all that waits.
/// One that says more goes into the packs at once and pays for that itself.
pub(crate) const LONGEST: usize = 4096;

/// What one message says, each word once, in order and ended by a line break.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Words(String);

/// How far the messages have come into the packs, which lie by place, the newest first.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Brought {
    /// No message from here on waits, but for those of the batch under way.
    pub from: Place,
    pub batch: Option<Batch>,
}

/// The messages from `Brought::from` up to `until`, or all from there on, whose words are coming in.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Batch {
    pub until: Option<Place>,
    /// Where the next run goes on, none once every word is in and the rows here are left to remove.
    pub next: Option<Next>,
}

/// A word of a message at a place: first all of them for the index over every room, which names no
/// room, and then again room by room.
pub type Next = (Option<RootKey>, String, Place);
type Word<'w> = (Option<&'w str>, &'w str, &'w Place);

impl Words {
    fn of(words: &BTreeSet<String>) -> Words {
        Words(words.iter().flat_map(|word| [word, "\n"]).collect())
    }

    fn each(&self) -> impl Iterator<Item = &str> {
        self.0.split_terminator('\n')
    }
}

impl Brought {
    /// Where what a search reads here ends, none where it reads every row. The words of a batch are
    /// read here until the last of them is in the packs.
    fn waits_until(self) -> Option<Place> {
        match self.batch {
            Some(Batch {
                until,
                next: Some(_),
            }) => until,
            _ => Some(self.from),
        }
    }
}

/// Keeps what the message at `at` says now, `is`, in place of what it said, `was`: in its row where it
/// waits, else in the packs. A batch under way may be past any word, so a change to one of its
/// messages goes to the packs as well as to its row, which the next run reads. A message that comes
/// to say too much for a row leaves its row for the packs, with every word.
pub(crate) fn rewrite(
    ctx: &ExecCtx,
    at: &Place,
    was: &BTreeSet<String>,
    is: &BTreeSet<String>,
) -> Result<(), Error> {
    if was == is {
        return Ok(());
    }
    let waits = BROUGHT.get(ctx)?.is_none_or(|brought| *at < brought.from);
    let says_its_first = waits & was.is_empty();
    let has_a_row = WAITING.has(ctx, at);
    let row = Words::of(is);
    let is_short = row.0.len() <= LONGEST;
    if is_short & (has_a_row | says_its_first) {
        WAITING.put(ctx, at, &row);
        if waits {
            return Ok(());
        }
    }
    let leaves_its_row = has_a_row & !is_short;
    if leaves_its_row {
        WAITING.remove(ctx, at);
    }
    for gone in was.difference(is) {
        WORDS.remove(ctx, &everywhere(gone, at));
        ROOM_WORDS.remove(ctx, &in_its_room(gone, at));
    }
    let came = |word: &&String| leaves_its_row || !was.contains(*word);
    let came: Vec<&String> = is.iter().filter(came).collect();
    let all: Vec<_> = came.iter().map(|word| everywhere(word, at)).collect();
    let here: Vec<_> = came.iter().map(|word| in_its_room(word, at)).collect();
    WORDS.insert_all(ctx, &all);
    ROOM_WORDS.insert_all(ctx, &here);
    Ok(())
}

fn everywhere(word: &str, (time, seq, room): &Place) -> (String, u64, u64, RootKey) {
    (word.to_owned(), *time, *seq, room.clone())
}

fn in_its_room(word: &str, (time, seq, room): &Place) -> (RootKey, String, u64, u64) {
    (room.clone(), word.to_owned(), *time, *seq)
}

/// Whether the message numbered `seq` in its room asks for a run: its first and each 64th after.
/// Of all messages at least one in 64 does so, in rooms of any size, with no count that two rooms share.
pub(crate) fn asks_for_a_run(seq: u64) -> bool {
    seq % MESSAGES_A_LOOK == 1
}

/// One run's part of bringing the waiting words in, and whether there was any.
pub(crate) fn bring(ctx: &ExecCtx) -> Result<bool, Error> {
    let brought = match BROUGHT.get(ctx)? {
        Some(Brought {
            from,
            batch: Some(batch),
        }) => {
            let batch = further(ctx, &from, batch)?;
            Some(Brought { from, batch })
        }
        Some(Brought { from, batch: None }) => a_batch(ctx, Some(from))?,
        None => a_batch(ctx, None)?,
    };
    let Some(brought) = brought else {
        return Ok(false);
    };
    BROUGHT.put(ctx, &brought);
    Ok(true)
}

fn a_batch(ctx: &ExecCtx, until: Option<Place>) -> Result<Option<Brought>, Error> {
    let oldest = between(None, until.as_ref()).reverse().limit(AT_ONCE);
    let messages = WAITING.entries(ctx, oldest)?;
    let is_whole = messages.len() as u64 == AT_ONCE;
    let Some(newest) = messages.last().filter(|_| is_whole) else {
        return Ok(None);
    };
    let from = WAITING.key_of(&newest.key)?;
    let batch = Some(Batch {
        until,
        next: Some((None, String::new(), Place::default())),
    });
    Ok(Some(Brought { from, batch }))
}

fn further(
    ctx: &ExecCtx,
    from: &Place,
    Batch { until, next }: Batch,
) -> Result<Option<Batch>, Error> {
    let of_the_batch = between(Some(from), until.as_ref());
    let Some(next) = next else {
        let brought = WAITING.entries(ctx, of_the_batch.limit(ROWS_A_RUN))?;
        let is_more = brought.len() as u64 == ROWS_A_RUN;
        for message in brought {
            ctx.delete(message.key);
        }
        return Ok(is_more.then_some(Batch { until, next: None }));
    };
    let messages = WAITING.scan(ctx, of_the_batch)?;
    let words = from_on(&next, &messages);
    let next = match next.0 {
        None => {
            let words = words.map(|(_, word, at)| everywhere(word, at));
            let left = WORDS.insert_some(ctx, words, PACKS_A_RUN)?;
            let left = left.map(|(word, time, seq, room)| (None, word, (time, seq, room)));
            let rooms = (Some(RootKey::new()), String::new(), Place::default());
            Some(left.unwrap_or(rooms))
        }
        Some(_) => {
            let words = words.map(|(_, word, at)| in_its_room(word, at));
            let left = ROOM_WORDS.insert_some(ctx, words, PACKS_A_RUN)?;
            left.map(|(room, word, time, seq)| (Some(room.clone()), word, (time, seq, room)))
        }
    };
    Ok(Some(Batch { until, next }))
}

fn between(from: Option<&Place>, until: Option<&Place>) -> Range {
    let every = WAITING.prefix_of(&());
    Range::new(
        from.map_or(every.start, |place| WAITING.key(place)),
        until.map(|place| WAITING.key(place)).or(every.end),
    )
}

/// The words of `messages` from `next` on, in the order of the packs they go to.
fn from_on<'m>(next: &'m Next, messages: &'m [(Place, Words)]) -> impl Iterator<Item = Word<'m>> {
    let (room, word, place) = next;
    let first = (room.as_deref(), word.as_str(), place);
    let by_room = room.is_some();
    let mut left: Vec<_> = (messages.iter())
        .map(|(at, words)| {
            let room = by_room.then_some(at.2.as_str());
            let words = words.each().map(move |word| (room, word, at));
            words.skip_while(move |word| *word < first)
        })
        .collect();
    let mut firsts: BinaryHeap<_> = (left.iter_mut().enumerate())
        .filter_map(|(message, words)| Some(Reverse((words.next()?, message))))
        .collect();
    std::iter::from_fn(move || {
        let Reverse((word, message)) = firsts.pop()?;
        let next = left[message].next();
        firsts.extend(next.map(|next| Reverse((next, message))));
        Some(word)
    })
}

/// The waiting words a search of `room`, or of every room, asks for, each by its key in the packs.
pub(crate) fn asked_for(
    ctx: &QueryCtx,
    room: Option<&str>,
    lists: &Lists,
    budget: &mut Budget,
) -> Result<BTreeSet<Vec<u8>>, Error> {
    let until = BROUGHT.get(ctx)?.and_then(Brought::waits_until);
    let mut found = BTreeSet::new();
    for (at, words) in WAITING.scan(ctx, between(None, until.as_ref()))? {
        budget.waited(&words.0);
        let is_there = room.is_none_or(|room| *room == at.2);
        if !is_there {
            continue;
        }
        let found_before = found.len();
        let wanted = words.each().filter(|word| lists.want(word));
        found.extend(wanted.map(|word| match room {
            None => WORDS.key(&everywhere(word, &at)),
            Some(_) => ROOM_WORDS.key(&in_its_room(word, &at)),
        }));
        budget.steps((found.len() - found_before) as u64);
    }
    Ok(found)
}

/// `found`, what the packs hold of `range`, with what waits there, in order and up to its limit.
pub(crate) fn beside(
    waiting: &BTreeSet<Vec<u8>>,
    range: &Range,
    mut found: Vec<Entry>,
) -> Vec<Entry> {
    let limit = range.limit.map_or(usize::MAX, |limit| limit as usize);
    let waits = waiting.range(range.start.clone()..);
    let waits = waits.take_while(|key| range.admits(key)).take(limit);
    found.extend(waits.map(|key| Entry {
        key: key.clone(),
        value: Vec::new(),
    }));
    found.sort_by(|a, b| a.key.cmp(&b.key));
    found.dedup_by(|a, b| a.key == b.key);
    found.truncate(limit);
    found
}
