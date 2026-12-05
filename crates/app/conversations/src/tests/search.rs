//! What a search reads: the messages holding its words, never the ones that don't, so its cost
//! stays the same while unrelated messages are added; and how the index is filled for a chat that
//! kept messages before it.
use super::room;
use std::collections::BTreeSet;

use ::program::{MockChain, Origin, Program, code};

use super::{BO, CY, Talk, open, post};
use crate::index::Entry;
use crate::state::ROOM_WORDS;
use crate::{Op, PageRequest, Posting, Query, Reply};

fn text(text: &str, channel: Option<&str>) -> Query {
    Query::TextSearch {
        text: text.into(),
        viewer: vec![],
        resource: channel.map(room),
        page: PageRequest::default(),
    }
}

fn tag(tag: &str, channel: Option<&str>) -> Query {
    Query::TagSearch {
        tag: tag.into(),
        viewer: vec![],
        resource: channel.map(room),
        page: PageRequest::default(),
    }
}

fn questions() -> Vec<(&'static str, Query)> {
    vec![
        ("ferry", text("ferry", None)),
        ("fer, a prefix", text("fer", None)),
        ("ferry noon", text("ferry noon", None)),
        ("ferry in random", text("ferry", Some("random"))),
        ("#boats", tag("boats", None)),
        ("#boats in general", tag("boats", Some("general"))),
    ]
}

type Places = Vec<(String, u64)>;

fn hits(reply: Reply) -> Places {
    let (Reply::TextHits(page) | Reply::TagHits(page)) = reply else {
        panic!("a search answers a page of hits");
    };
    page.items
        .iter()
        .map(|row| (row.root_key.clone(), row.seq))
        .collect()
}

fn cost(chat: &Talk, question: Query) -> (Places, u64) {
    chat.store.borrow_mut().work = ::program::Work::default();
    let reply = chat.ask(question);
    let work = chat.store.borrow().work;
    (hits(reply), work.gets + work.scanned)
}

fn places(at: &[(&str, u64)]) -> Places {
    at.iter()
        .map(|(channel, seq)| (super::key(channel), *seq))
        .collect()
}

#[test]
fn a_search_reads_only_the_messages_holding_its_words() {
    let mut chat = Talk::with_room(Posting::Anyone);
    chat.open_room("random", Posting::Anyone);
    chat.post(&BO, "f1", "The ferry left at noon #boats", None);
    chat.ok(&BO, post("random", "f2", "Ferry again", None));
    chat.post(&BO, "f3", "no ferry today, #boats", Some(1));
    let before: Vec<(Places, u64)> = questions()
        .into_iter()
        .map(|(_, question)| cost(&chat, question))
        .collect();
    let every = places(&[("general", 2), ("random", 1), ("general", 1)]);
    let boats = places(&[("general", 2), ("general", 1)]);
    let found: Vec<&Places> = before.iter().map(|(found, _)| found).collect();
    let wanted = [
        &every,
        &every,
        &places(&[("general", 1)]),
        &places(&[("random", 1)]),
        &boats,
        &boats,
    ];
    assert_eq!(found, wanted);
    for n in 0..200 {
        let room = if n % 2 == 0 { "general" } else { "random" };
        let note = format!("a note numbered {n} #notes");
        chat.ok(&CY, post(room, &format!("u{n}"), &note, None));
    }
    let after: Vec<(Places, u64)> = questions()
        .into_iter()
        .map(|(_, question)| cost(&chat, question))
        .collect();
    for ((name, _), (was, is)) in questions().into_iter().zip(before.iter().zip(&after)) {
        assert_eq!(was.0, is.0, "{name}: the same hits");
        assert_eq!(
            was.1, is.1,
            "{name}: the reads a search makes stay the same while 200 unrelated messages are added"
        );
    }
}

#[test]
fn a_term_is_whole_words_and_the_last_may_be_the_start_of_one() {
    let mut chat = Talk::with_room(Posting::Anyone);
    chat.post(&BO, "m1", "TextSearch walks every message", None);
    chat.post(&BO, "m2", "the search index, j-371", None);
    chat.post(&BO, "m3", "searching j371 🦆", None);
    let none = Vec::<u64>::new();
    assert_eq!(chat.search("search"), [3, 2]);
    assert_eq!(chat.search("earch"), none, "never inside a word");
    assert_eq!(chat.search("search walks"), none, "search is whole there");
    assert_eq!(chat.search("index search"), [2]);
    assert_eq!(chat.search("j-371"), [2], "as typed, and j whole");
    assert_eq!(chat.search("371"), [2]);
    assert_eq!(chat.search("j3"), [3]);
    assert_eq!(
        chat.search("🦆"),
        [3],
        "a mark that is no letter is a word of its own"
    );
    for wordless in ["->", "..."] {
        let refusal = crate::Conversations::query(&chat.reads(), text(wordless, None)).unwrap_err();
        assert_eq!(refusal.code, code::INVALID_INPUT, "{wordless}");
    }
}

pub(super) const ADA_KEY: &[u8] = b"ada-key";
pub(super) const BO_KEY: &[u8] = b"bo-key";

pub(super) fn chain() -> MockChain {
    let mut chain = MockChain::default();
    identity_contract::mock::answer_identity(&chain);
    chain.seat::<crate::Conversations>(crate::PROGRAM);
    chain.seat::<access::Access>("access");
    chain.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
    chain.register(crate::PROGRAM, 900);
    for (key, number) in [(ADA_KEY, 1), (BO_KEY, 2)] {
        chain.hold(key.to_vec(), number);
    }
    super::rooms::seat(&mut chain);
    for room in ["general", "random"] {
        super::rooms::open_on(
            &chain,
            room,
            open(Posting::Anyone),
            crate::Principal::Account(1),
        );
    }
    chain
}

pub(super) fn send(chain: &MockChain, key: &[u8], op: &Op) -> Vec<u8> {
    let origin = Origin::Signed(key.to_vec());
    chain.submit(origin, crate::PROGRAM, op).unwrap()
}

pub(super) fn in_rooms(ctx: &::program::QueryCtx) -> BTreeSet<Entry> {
    let rows = ROOM_WORDS.all(ctx).unwrap().into_iter();
    rows.map(|(room, word, time, seq)| (word, time, seq, room))
        .collect()
}

#[test]
fn a_word_inside_text_written_without_spaces_is_found() {
    let mut chat = Talk::with_room(Posting::Anyone);
    chat.post(&BO, "zh", "我们明天去北京", None);
    chat.post(&BO, "ja", "明日東京で会いましょう", None);
    chat.post(&BO, "th", "สวัสดีครับ", None);
    chat.post(&BO, "ko", "검색인덱스는 지웠다", None);
    let none = Vec::<u64>::new();
    assert_eq!(chat.search("北京"), [1]);
    assert_eq!(chat.search("明天"), [1]);
    assert_eq!(chat.search("明"), [2, 1]);
    assert_eq!(chat.search("東京 会い"), [2]);
    assert_eq!(chat.search("京で 北京"), none, "each term in one message");
    assert_eq!(chat.search("ดี"), [3]);
    assert_eq!(chat.search("인덱스 지웠다"), [4]);
}

#[test]
fn a_word_that_starts_with_a_mark_is_found_whatever_comes_before_it() {
    for mark in ['\u{0345}', '\u{05b0}', '\u{093e}', '\u{a9b5}'] {
        for before in ["", "x ", "ꦏ"] {
            let mut chat = Talk::with_room(Posting::Anyone);
            let term = format!("{mark}abc");
            chat.post(&BO, "mark", &format!("{before}{term}"), None);
            let seen = format!("{before:?} then {mark:?}");
            assert_eq!(chat.search(&term), [1], "{seen}");
            let in_room = hits(chat.ask(text(&term, Some("general"))));
            assert_eq!(in_room, places(&[("general", 1)]), "{seen} in one room");
        }
    }
}

#[test]
fn a_word_inside_other_unspaced_scripts_is_found() {
    for (script, sentence, word) in [
        ("Yi", "ꀀꀁꀂꀃ", "ꀁꀂ"),
        ("Tai Tham", "ᨠᨡᨣᨤ", "ᨡᨣ"),
        ("Javanese", "ꦏꦐꦑꦒ", "ꦐꦑ"),
        ("New Tai Lue", "ᦀᦁᦂᦃ", "ᦁᦂ"),
        ("Javanese vowel signs", "ꦏꦴꦵꦠ", "ꦵꦠ"),
        ("Balinese", "ᬓᬔᬕᬖ", "ᬔᬕ"),
        (
            "Javanese pangkon and a joiner",
            "ꦏ\u{a9c0}\u{200d}ꦠꦡ",
            "\u{200d}ꦠ",
        ),
        ("a vowel sign after a dotted circle", "◌ꦵꦠꦡ", "ꦵꦠ"),
    ] {
        let mut chat = Talk::with_room(Posting::Anyone);
        chat.post(&BO, script, sentence, None);
        assert_eq!(chat.search(word), [1], "{script}: {word} in {sentence}");
        assert_eq!(
            hits(chat.ask(text(word, Some("general")))),
            places(&[("general", 1)]),
            "{script}: the same word in a room search"
        );
    }
}

#[test]
fn a_search_in_one_room_reads_only_that_rooms_messages() {
    let mut chat = Talk::with_room(Posting::Anyone);
    chat.open_room("random", Posting::Anyone);
    chat.ok(&BO, post("random", "r1", "the ferry", None));
    let in_random = || text("ferry", Some("random"));
    let before = cost(&chat, in_random());
    for n in 0..300 {
        chat.post(&CY, &format!("g{n}"), "another ferry", None);
    }
    let after = cost(&chat, in_random());
    assert_eq!(after.0, places(&[("random", 1)]));
    assert_eq!(
        before, after,
        "a search in random reads the same however many ferry messages general gains"
    );
}
