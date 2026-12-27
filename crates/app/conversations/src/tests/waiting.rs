//! The words that wait for the index. A message writes them in one row, which no other room's message
//! writes, and whatever is said, changed, taken back and brought in, the index finds what the messages
//! say now.
use std::collections::{BTreeMap, BTreeSet};

use ::program::{ExecCtx, MockHost, QueryCtx};

use super::search::{BO_KEY, Indexed, chain, everywhere, in_rooms, send};
use super::*;
use crate::index::{Place, place};
use crate::state::{BROUGHT, ROOM_WORDS, WAITING, WORDS};
use crate::waiting::{LONGEST, bring, rewrite};

const A_BATCH: u64 = 1024;
const ROOMS: [&str; 3] = ["a", "a room", "b"];

struct Rng(u64);

impl Rng {
    fn below(&mut self, end: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % end
    }

    /// What one message says; one in forty says more than may wait.
    fn words(&mut self) -> BTreeSet<String> {
        let (many, end) = match self.below(40) {
            0 => (200, "s".repeat(30)),
            _ => (1 + self.below(80), String::new()),
        };
        let mut word = || {
            let start = ["a", "ab", "b", "나"][self.below(4) as usize];
            format!("{start}{}{end}", self.below(400))
        };
        (0..many).map(|_| word()).collect()
    }
}

struct Said {
    ctx: ExecCtx,
    rng: Rng,
    messages: BTreeMap<Place, BTreeSet<String>>,
    words: Indexed,
}

impl Said {
    fn says(&mut self, at: Place, now: BTreeSet<String>) {
        let was = self.messages.insert(at.clone(), now.clone());
        let was = was.unwrap_or_default();
        rewrite(&self.ctx, &at, &was, &now).unwrap();
        for gone in was.difference(&now) {
            self.words.remove(&(gone.clone(), at.clone()));
        }
        let came = now.difference(&was);
        self.words
            .extend(came.map(|word| (word.clone(), at.clone())));
    }

    fn says_a_new_one(&mut self, time: u64) {
        let room = ROOMS[self.rng.below(3) as usize];
        let now = self.rng.words();
        self.says(place(time, self.messages.len() as u64, room), now);
    }

    fn changes_one(&mut self) {
        let one = self.rng.below(self.messages.len() as u64) as usize;
        let at = self.messages.keys().nth(one).unwrap().clone();
        let now = match self.rng.below(3) {
            0 => BTreeSet::new(),
            _ => self.rng.words(),
        };
        self.says(at, now);
    }

    fn is_found_by(&self, finds: fn(&QueryCtx) -> Indexed) {
        let found = finds(&self.ctx);
        if found != self.words {
            let missing = self.words.difference(&found).next();
            let gone = found.difference(&self.words).next();
            panic!("said and not found: {missing:?}, found and not said: {gone:?}");
        }
        for (at, words) in WAITING.all(&self.ctx).unwrap() {
            let takes = borsh::to_vec(&words).unwrap().len();
            assert!(takes <= LONGEST + 4, "{takes} bytes wait at {at:?}");
        }
    }
}

/// Two batches, the second beside the packs of the first, read whole after each run and what is said
/// and changed since: a word a run loses is missing there still.
fn every_word_is_found_as_batches_come_in(finds: fn(&QueryCtx) -> Indexed) {
    let host = MockHost::default();
    let mut said = Said {
        ctx: host.exec(MockHost::env(crate::PROGRAM)),
        rng: Rng(7),
        messages: BTreeMap::new(),
        words: Indexed::new(),
    };
    let mut clock = 1_000_000;
    for _ in 0..2 {
        for _ in 0..A_BATCH + 100 {
            clock += said.rng.below(2);
            said.says_a_new_one(clock);
        }
        said.is_found_by(finds);
        let mut runs = 0;
        while bring(&said.ctx).unwrap() {
            runs += 1;
            said.says_a_new_one(clock);
            said.says_a_new_one(clock - 500_000 - runs);
            (0..4).for_each(|_| said.changes_one());
            said.is_found_by(finds);
        }
        assert!(runs > 8, "{runs} runs brought a batch in");
        let from = BROUGHT.get(&said.ctx).unwrap().unwrap().from;
        let waiting = WAITING.all(&said.ctx).unwrap();
        assert!(waiting.len() < A_BATCH as usize, "{}", waiting.len());
        assert!(waiting.iter().all(|(at, _)| *at < from));
    }
}

#[test]
fn the_index_of_every_room_finds_what_the_messages_say_however_far_a_batch_has_come() {
    every_word_is_found_as_batches_come_in(everywhere);
}

#[test]
fn the_index_of_each_room_finds_what_the_messages_say_however_far_a_batch_has_come() {
    every_word_is_found_as_batches_come_in(in_rooms);
}

#[test]
fn a_message_whose_words_came_in_before_any_waited_is_changed_where_they_are() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env(crate::PROGRAM));
    let at = place(5, 1, "a");
    let (time, seq, room) = at.clone();
    WORDS.insert(&ctx, &("gone".to_owned(), time, seq, room.clone()));
    ROOM_WORDS.insert(&ctx, &(room, "gone".to_owned(), time, seq));
    let [was, is] = ["gone", "here"].map(|word| BTreeSet::from([word.to_owned()]));
    rewrite(&ctx, &at, &was, &is).unwrap();
    let found = BTreeSet::from([("here".to_owned(), at)]);
    assert_eq!(everywhere(&ctx), found);
    assert_eq!(in_rooms(&ctx), found);
}

#[test]
fn messages_in_two_rooms_write_no_row_both_write() {
    let mut chat = Talk::with_room(Posting::Anyone);
    chat.open_room("random", Posting::Anyone);
    let mut written = |room: &str, id: &str| {
        chat.store.borrow_mut().touched.clear();
        chat.ok(&BO, post(room, id, "the same words here", None));
        let host = chat.store.borrow();
        host.touched.keys().cloned().collect::<BTreeSet<Vec<u8>>>()
    };
    for room in ["general", "random"] {
        written(room, room);
    }
    let here = written("general", "m1");
    let there = written("random", "m2");
    let both: Vec<_> = here.intersection(&there).collect();
    assert!(both.is_empty(), "{both:?}");
}

#[test]
fn a_search_answers_the_same_pages_while_a_batch_comes_in() {
    let mut chat = Talk::with_room(Posting::Anyone);
    chat.open_room("random", Posting::Anyone);
    for n in 0..A_BATCH + 60 {
        let said = format!("the {} numbered {n}", ["ferry", "boat"][n as usize % 2]);
        let room = ["general", "random"][n as usize % 3 / 2];
        chat.ok(&BO, post(room, &format!("m{n}"), &said, None));
    }
    let pages = |chat: &Talk| {
        let mut found = Vec::new();
        for text in ["ferry", "numbered 1", "10", "bo", "the bo"] {
            for room in [None, Some("general"), Some("random")] {
                let mut page = PageRequest::first(20);
                for _ in 0..2 {
                    let answer = chat.ask(Query::TextSearch {
                        text: text.into(),
                        viewer: vec![],
                        resource: room.map(super::room),
                        page: page.clone(),
                    });
                    let Reply::TextHits(hits) = answer else {
                        panic!("a text search answers a page of hits");
                    };
                    page = PageRequest::resume(hits.next, 20);
                    found.push((text, room, hits.items));
                }
            }
        }
        found
    };
    let first = pages(&chat);
    let mut runs = 0;
    while BROUGHT
        .get(&chat.reads())
        .unwrap()
        .is_none_or(|brought| brought.batch.is_some())
    {
        chat.ok(&BO, Op::CarryOn);
        runs += 1;
        assert!(pages(&chat) == first, "after {runs} runs");
    }
    assert_eq!(WAITING.all(&chat.reads()).unwrap().len(), 60);
}

#[test]
fn messages_have_the_scheduler_bring_their_words_in() {
    let chain = chain();
    for n in 0..A_BATCH + 40 {
        let id = format!("m{n}");
        send(&chain, BO_KEY, &post("general", &id, "words here", None));
        if n % 64 == 0 {
            let height = 2 + n / 64;
            chain.at(height, height * 1000);
        }
    }
    for height in 20..40 {
        chain.at(height, height * 1000);
    }
    let ctx = chain.host(crate::PROGRAM).query(chain.env(crate::PROGRAM));
    assert_eq!(WAITING.all(&ctx).unwrap().len(), 40);
    let is_over = BROUGHT
        .get(&ctx)
        .unwrap()
        .is_some_and(|b| b.batch.is_none());
    assert!(is_over);
    assert_eq!(WORDS.all(&ctx).unwrap().len() as u64, 2 * A_BATCH);
}
