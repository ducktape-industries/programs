//! What a search reads: the messages holding its words, never the ones that don't, so its cost
//! stays the same while unrelated messages are added; and how the index is filled for a chat that
//! kept messages before it.
use std::collections::BTreeSet;

use ::program::{MockChain, Origin, Program, code};

use super::{ADA, BO, CY, Chat, create, post};
use crate::index::{Entry, entries, place};
use crate::state::{INDEX_BUILT, MESSAGES, ROOM_WORDS, WORDS};
use crate::{Op, PageRequest, PostPolicy, Query, Reply, parse_message};

fn text(text: &str, channel: Option<&str>) -> Query {
    Query::TextSearch {
        text: text.into(),
        viewer: vec![],
        channel_id: channel.map(str::to_owned),
        page: PageRequest::default(),
    }
}

fn tag(tag: &str, channel: Option<&str>) -> Query {
    Query::TagSearch {
        tag: tag.into(),
        viewer: vec![],
        channel_id: channel.map(str::to_owned),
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
        .map(|row| (row.channel_id.clone(), row.seq))
        .collect()
}

fn cost(chat: &Chat, question: Query) -> (Places, u64) {
    chat.store.borrow_mut().work = ::program::Work::default();
    let reply = chat.ask(question);
    let work = chat.store.borrow().work;
    (hits(reply), work.gets + work.scanned)
}

fn places(at: &[(&str, u64)]) -> Places {
    at.iter()
        .map(|(channel, seq)| (channel.to_string(), *seq))
        .collect()
}

#[test]
fn a_search_reads_only_the_messages_holding_its_words() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    chat.ok(&ADA, create("random", PostPolicy::Open));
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
    let mut chat = Chat::with_channel(PostPolicy::Open);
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
        let refusal = crate::Chat::query(&chat.reads(), text(wordless, None)).unwrap_err();
        assert_eq!(refusal.code, code::INVALID_INPUT, "{wordless}");
    }
}

pub(super) const ADA_KEY: &[u8] = b"ada-key";
pub(super) const BO_KEY: &[u8] = b"bo-key";

pub(super) fn chain() -> MockChain {
    let mut chain = MockChain::default();
    chain.seat::<crate::Chat>(crate::PROGRAM);
    chain.seat::<access::Access>("access");
    chain.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
    chain.register(crate::PROGRAM, 900);
    for (key, number) in [(ADA_KEY, 1), (BO_KEY, 2)] {
        chain.hold(key.to_vec(), number);
    }
    for room in ["general", "random"] {
        send(&chain, ADA_KEY, &create(room, PostPolicy::Open));
    }
    chain
}

pub(super) fn send(chain: &MockChain, key: &[u8], op: &Op) -> Vec<u8> {
    let origin = Origin::Signed(key.to_vec());
    chain.submit(origin, crate::PROGRAM, op).unwrap()
}

fn answers(chain: &MockChain) -> Vec<Places> {
    let ask = |question: Query| hits(chain.query(crate::PROGRAM, &question).unwrap());
    questions()
        .into_iter()
        .map(|(_, question)| ask(question))
        .collect()
}

fn built(chain: &MockChain) -> bool {
    let host = chain.host(crate::PROGRAM).borrow();
    host.state.contains_key(&INDEX_BUILT.key())
}

fn forget_the_index(chain: &MockChain) {
    let mut host = chain.host(crate::PROGRAM).borrow_mut();
    host.state
        .retain(|key, _| !(WORDS.owns(key) || ROOM_WORDS.owns(key) || INDEX_BUILT.owns(key)));
}

fn walked(chain: &MockChain) -> Vec<Places> {
    let mark = INDEX_BUILT.key();
    let kept = chain.host(crate::PROGRAM).borrow_mut().state.remove(&mark);
    let answered = answers(chain);
    let mut host = chain.host(crate::PROGRAM).borrow_mut();
    host.state.extend(kept.map(|value| (mark, value)));
    answered
}

pub(super) fn in_rooms(ctx: &::program::QueryCtx) -> BTreeSet<Entry> {
    let rows = ROOM_WORDS.all(ctx).unwrap().into_iter();
    rows.map(|(room, word, time, seq)| (word, time, seq, room))
        .collect()
}

fn index_rows(chain: &MockChain) -> (BTreeSet<Entry>, BTreeSet<Entry>) {
    let ctx = chain.host(crate::PROGRAM).query(chain.env(crate::PROGRAM));
    let kept: BTreeSet<Entry> = WORDS.all(&ctx).unwrap().into_iter().collect();
    assert_eq!(
        in_rooms(&ctx),
        kept,
        "each room keeps the words chat keeps there"
    );
    let messages = MESSAGES.all(&ctx).unwrap();
    let wanted = (messages.into_iter())
        .flat_map(|(_, row)| entries(&place(row.time, row.seq, &row.channel_id), &row.blocks))
        .collect();
    (kept, wanted)
}

#[test]
fn index_text_walks_on_by_itself_and_leaves_each_message_indexed_as_it_stands() {
    let chain = chain();
    let say = |room: &str, id: &str, text: &str| {
        send(&chain, BO_KEY, &post(room, id, text, None));
    };
    say("general", "g1", "The ferry left at noon #boats");
    say("random", "r1", "Ferry again");
    say("general", "g2", "nothing here");
    say("random", "r2", "no ferry today #boats");
    say("general", "g3", "a ferry for later");
    forget_the_index(&chain);
    assert!(!built(&chain));
    let before = answers(&chain);
    assert_eq!(before[0].len(), 4, "a chat with no index walks: {before:?}");
    let edit = Op::EditMessage {
        channel_id: "general".into(),
        seq: 3,
        blocks: parse_message("the ferry was late #boats"),
        base_rev: None,
    };
    send(&chain, BO_KEY, &edit);
    let walk = Op::IndexText {
        after: None,
        limit: 2,
    };
    let next = send(&chain, BO_KEY, &walk);
    let next: Option<Vec<u8>> = abi::decode(&next).unwrap();
    assert!(next.is_some(), "two of five messages is no last page");
    send(&chain, ADA_KEY, &walk);
    assert!(!built(&chain), "a walk partway leaves search walking");
    let delete = Op::DeleteMessage {
        channel_id: "random".into(),
        seq: 2,
    };
    send(&chain, BO_KEY, &delete);
    say("random", "r3", "ferry on time");
    chain.at(10, 0);
    assert!(built(&chain), "the walk reached the last message");
    let (kept, wanted) = index_rows(&chain);
    assert_eq!(kept, wanted, "each message's words as it stands, once");
    let indexed = answers(&chain);
    assert_eq!(indexed, walked(&chain), "the index answers as the walk");
    assert_eq!(indexed[0].len(), 4, "{indexed:?}");
    let again: Option<Vec<u8>> = abi::decode(&send(&chain, ADA_KEY, &walk)).unwrap();
    assert_eq!(again, None, "a built index is walked no more");
}

#[test]
fn a_word_inside_text_written_without_spaces_is_found() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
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
            let mut chat = Chat::with_channel(PostPolicy::Open);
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
        let mut chat = Chat::with_channel(PostPolicy::Open);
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
    let mut chat = Chat::with_channel(PostPolicy::Open);
    chat.ok(&ADA, create("random", PostPolicy::Open));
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
