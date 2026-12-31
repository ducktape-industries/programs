//! The words that wait for the index. A message writes them in one row, which no other room's message
//! writes, and no pack, however much it says. Whatever is said, changed, taken back and brought in, the
//! index finds what the messages say now.
use std::collections::{BTreeMap, BTreeSet};

use ::program::{ExecCtx, MockHost, QueryCtx, Work};

use super::search::{BO_KEY, Indexed, chain, everywhere, in_rooms, send};
use super::*;
use crate::index::{Place, place};
use crate::state::{BROUGHT, CHANGED, ROOM_WORDS, WAITING, WORDS};
use crate::waiting::{Changed, PACKS_A_RUN, bring, rewrite};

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
    fn nothing() -> Said {
        Said {
            ctx: MockHost::default().exec(MockHost::env(crate::PROGRAM)),
            rng: Rng(7),
            messages: BTreeMap::new(),
            words: Indexed::new(),
        }
    }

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
        let missing = self.words.difference(&found).next();
        assert!(missing.is_none(), "said and not found: {missing:?}");
        let mut changing = Indexed::new();
        for (_, changed) in CHANGED.all(&self.ctx).unwrap() {
            changing.extend(
                changed
                    .words()
                    .map(|word| (word.to_owned(), changed.at.clone())),
            );
        }
        let mut not_said = found.difference(&self.words);
        let gone = not_said.find(|word| !changing.contains(*word));
        assert!(gone.is_none(), "found and not said: {gone:?}");
    }
}

/// Two batches, the second beside the packs of the first, read whole after every other run and what is
/// said and changed since: a word a run loses is missing there still.
fn every_word_is_found_as_batches_come_in(finds: fn(&QueryCtx) -> Indexed) {
    let mut said = Said::nothing();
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
            let brought = BROUGHT.get(&said.ctx).unwrap();
            let is_under_way = brought.is_some_and(|it| it.batch.is_some());
            let is_every_other = runs % 2 == 0;
            if is_under_way && is_every_other {
                said.says_a_new_one(clock);
                said.says_a_new_one(clock - 500_000 - runs);
                (0..4).for_each(|_| said.changes_one());
            }
            if (is_under_way && is_every_other) || (runs % 16 == 0) {
                said.is_found_by(finds);
            }
        }
        assert!(runs > 8, "{runs} runs brought a batch in");
        assert!(CHANGED.all(&said.ctx).unwrap().is_empty());
        said.is_found_by(finds);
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
fn a_run_looks_less_than_twice_for_a_pack_and_for_no_word_by_itself() {
    let mut said = Said::nothing();
    moves::founded(&said.ctx, crate::upgrade::MOVES);
    let mut clock = 1_000_000;
    for batch in 0..3 {
        for _ in 0..A_BATCH {
            clock += said.rng.below(2);
            said.says_a_new_one(clock);
        }
        let mut is_any = true;
        while is_any {
            said.ctx.mock_host().borrow_mut().work = Work::default();
            is_any = bring(&said.ctx).unwrap();
            let work = said.ctx.mock_host().borrow().work;
            assert!(work.gets <= 2, "{work:?}");
            let has_packs_from_before = batch > 0;
            let is_little = work.scans < 2 * PACKS_A_RUN;
            assert!(is_little || !has_packs_from_before, "{work:?}");
        }
    }
}

#[test]
fn a_change_of_more_words_than_a_run_brings_in_comes_in_all_the_same() {
    let said = Said::nothing();
    let at = place(5, 1, "a");
    let came: Vec<String> = (100..228).map(|n| format!("word{n}")).collect();
    let row = abi::encode(&(at.clone(), String::new(), came.join("\n") + "\n"));
    let row: Changed = borsh::from_slice(&row).unwrap();
    CHANGED.put(&said.ctx, &0, &row);
    assert!(bring(&said.ctx).unwrap());
    assert!(CHANGED.all(&said.ctx).unwrap().is_empty());
    let found: Indexed = came.into_iter().map(|word| (word, at.clone())).collect();
    assert_eq!(everywhere(&said.ctx), found);
    assert_eq!(in_rooms(&said.ctx), found);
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
    assert!(rewrite(&ctx, &at, &was, &is).unwrap(), "asks for a run");
    let found = BTreeSet::from([("here".to_owned(), at)]);
    assert!(everywhere(&ctx).is_superset(&found));
    assert!(in_rooms(&ctx).is_superset(&found));
    assert!(bring(&ctx).unwrap());
    assert_eq!(everywhere(&ctx), found);
    assert_eq!(in_rooms(&ctx), found);
}

fn packs_written(chat: &Talk) -> usize {
    let host = chat.store.borrow();
    let is_a_pack = |key: &&Vec<u8>| key.starts_with(b"words/") || key.starts_with(b"room-words/");
    host.touched.keys().filter(is_a_pack).count()
}

#[track_caller]
fn writes_no_pack(chat: &mut Talk, op: Op) {
    chat.store.borrow_mut().touched.clear();
    chat.ok(&BO, op);
    assert_eq!(packs_written(chat), 0);
}

fn all_comes_in(chat: &mut Talk) {
    let mut is_any = true;
    while is_any {
        chat.store.borrow_mut().touched.clear();
        is_any = bring(&chat.next(&BO)).unwrap();
        let packs = packs_written(chat);
        assert!(packs as u64 <= 2 * PACKS_A_RUN, "a run wrote {packs} packs");
    }
}

#[test]
fn no_message_edit_or_delete_writes_a_pack_however_much_it_says() {
    let long = |word: &str| -> String { (0..2000).map(|n| format!("{word}{n} ")).collect() };
    let none = Vec::<u64>::new();
    let mut chat = Talk::with_room(Posting::Anyone);
    writes_no_pack(&mut chat, post("general", "long", &long("ferry"), None));
    assert_eq!(chat.search("ferry1999"), [1]);
    for n in 1..A_BATCH {
        chat.post(&BO, &format!("m{n}"), "short", None);
    }
    all_comes_in(&mut chat);
    assert_eq!(WAITING.all(&chat.reads()).unwrap().len(), 0);
    writes_no_pack(&mut chat, edit(1, &long("boat")));
    assert_eq!(chat.search("boat1999"), [1]);
    assert_eq!(chat.search("ferry1999"), none);
    all_comes_in(&mut chat);
    assert_eq!(chat.search("boat1999"), [1]);
    writes_no_pack(&mut chat, delete(1));
    assert_eq!(chat.search("boat1999"), none);
    all_comes_in(&mut chat);
    let left = WORDS.all(&chat.reads()).unwrap();
    assert_eq!(left.len() as u64, A_BATCH - 1);
}

#[test]
fn a_batch_ends_at_the_message_that_brings_it_to_a_mebibyte() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env(crate::PROGRAM));
    let much: BTreeSet<String> = (0..700).map(|n| format!("{n:0>100}")).collect();
    for seq in 1..=20 {
        let asks_for_a_run = rewrite(&ctx, &place(5, seq, "a"), &BTreeSet::new(), &much).unwrap();
        assert!(asks_for_a_run);
    }
    assert!(bring(&ctx).unwrap());
    let is_less = much.iter().skip(1).cloned().collect();
    let asks_for_a_run = rewrite(&ctx, &place(5, 1, "a"), &much, &is_less).unwrap();
    assert!(!asks_for_a_run, "the batch's runs go on to it");
    while bring(&ctx).unwrap() {}
    assert!(CHANGED.all(&ctx).unwrap().is_empty());
    let waiting = WAITING.all(&ctx).unwrap().into_iter();
    let left: Vec<Place> = waiting.map(|(at, _)| at).collect();
    let newest_first = [20, 19, 18, 17, 16].map(|seq| place(5, seq, "a"));
    assert_eq!(left, newest_first);
    assert_eq!(WORDS.all(&ctx).unwrap().len(), 15 * much.len() - 1);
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
    assert!(everywhere(&ctx).iter().all(|(word, _)| word != "there"));
    let is_over = BROUGHT
        .get(&ctx)
        .unwrap()
        .is_some_and(|b| b.batch.is_none());
    assert!(is_over);
    assert_eq!(WORDS.all(&ctx).unwrap().len() as u64, 2 * A_BATCH);
    send(&chain, BO_KEY, &edit(1, "words there"));
    for height in 40..43 {
        chain.at(height, height * 1000);
    }
    let ctx = chain.host(crate::PROGRAM).query(chain.env(crate::PROGRAM));
    assert!(CHANGED.all(&ctx).unwrap().is_empty());
    let words = WORDS.all(&ctx).unwrap().into_iter();
    let there: Vec<_> = words.filter(|(word, ..)| word == "there").collect();
    assert_eq!(there.len(), 1);
    assert_eq!(WORDS.all(&ctx).unwrap().len() as u64, 2 * A_BATCH);
}
