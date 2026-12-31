//! What a search reads: the messages holding its words, never the ones that don't, so its cost
//! stays the same while unrelated messages are added; and how the index is filled for a chat that
//! kept messages before it.
use super::room;
use std::collections::BTreeSet;

use ::program::{MockChain, Origin, Program, QueryCtx, code};
use words::{Budget, Lists};

use super::{BO, CY, Talk, open, post};
use crate::index::Place;
use crate::state::{CHANGED, ROOM_WORDS, RootKey, WAITING, WORDS};
use crate::waiting::{asked_for, beside};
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

/// What a search finds, and what it reads but for the row of each message whose words wait.
fn cost(chat: &Talk, question: Query) -> (Places, u64) {
    let waiting = WAITING.all(&chat.reads()).unwrap().len() as u64;
    chat.store.borrow_mut().work = ::program::Work::default();
    let reply = chat.ask(question);
    let work = chat.store.borrow().work;
    (hits(reply), work.gets + work.scanned - waiting)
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
        assert!(
            is.1 <= 2 * was.1,
            "{name}: 200 unrelated messages add no more reads than the packs beside a word's own: \
             {} before, {} after",
            was.1,
            is.1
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

#[test]
fn a_half_typed_word_reads_a_few_words_that_begin_so_and_goes_on_to_the_rest() {
    for room in [None, Some("general")] {
        let mut chat = Talk::with_room(Posting::Anyone);
        for n in 0..50 {
            chat.post(&BO, &format!("m{n}"), &format!("sa{n:02}"), None);
        }
        chat.post(&BO, "both", "sa00 and sa49", None);
        let (first, cost_before) = cost(&chat, text("sa", room));
        let seqs: Vec<u64> = first.iter().map(|(_, seq)| *seq).collect();
        let newest_of_the_first_words: Vec<u64> = [51].into_iter().chain((2..=20).rev()).collect();
        assert_eq!(seqs, newest_of_the_first_words);
        let mut walked = Vec::new();
        let mut after = None;
        loop {
            let asked = Query::TextSearch {
                text: "sa".into(),
                viewer: vec![],
                resource: room.map(super::room),
                page: PageRequest::resume(after, 20),
            };
            let Reply::TextHits(page) = chat.ask(asked) else {
                panic!("a search answers a page of hits");
            };
            walked.extend(page.items.iter().map(|row| row.seq));
            after = page.next;
            if after.is_none() {
                break;
            }
        }
        walked.sort_unstable();
        assert_eq!(walked, (1..=51).collect::<Vec<u64>>(), "each message once");
        for n in 0..40 {
            chat.post(&BO, &format!("later{n}"), &format!("saz{n:02}"), None);
        }
        let (_, grown) = cost(&chat, text("sa", room));
        assert_eq!(grown, cost_before, "however many more words begin so");
    }
}

#[test]
fn a_common_word_costs_what_the_start_beside_it_holds() {
    for room in [None, Some("general")] {
        let mut chat = Talk::with_room(Posting::Anyone);
        chat.post(&BO, "f1", "no ferry today", None);
        chat.post(&BO, "f2", "no fern here", None);
        let asked = || {
            let texts = ["no fer", "no fer today", "no regret"];
            texts.map(|words| cost(&chat, text(words, room)))
        };
        let before = asked();
        let seqs = |found: &Places| found.iter().map(|(_, seq)| *seq).collect::<Vec<u64>>();
        assert_eq!(
            before.each_ref().map(|(found, _)| seqs(found)),
            [vec![2, 1], vec![], vec![]]
        );
        for n in 0..200 {
            chat.post(&CY, &format!("n{n}"), &format!("no, numbered {n}"), None);
        }
        let after =
            ["no fer", "no fer today", "no regret"].map(|words| cost(&chat, text(words, room)));
        for (was, is) in before.iter().zip(&after) {
            assert_eq!(was.0, is.0, "the same hits");
            assert!(is.1 <= 2 * was.1, "{} before, {} after", was.1, is.1);
        }
    }
}

fn long(words: &str) -> String {
    format!("{words} {}", "-".repeat(30_000))
}

// As many of one text as a page of a search has fuel to read.
fn that_fill_a_page(text: &str) -> usize {
    let mut budget = words::Budget::of_a_page();
    std::iter::from_fn(|| (!budget.is_spent()).then(|| budget.read(text))).count()
}

#[test]
fn a_page_of_a_search_ends_by_what_it_read_and_goes_on_where_it_stood() {
    let mut chat = Talk::with_room(Posting::Anyone);
    chat.open_room("random", Posting::Anyone);
    let mut held = Vec::new();
    for n in 0..25 {
        let words = format!("no sa{n:02}");
        chat.post(&BO, &format!("g{n}"), &words, None);
        chat.ok(&BO, post("random", &format!("r{n}"), &words, None));
        held.extend([("general", n + 1), ("random", n + 1)]);
    }
    let long = long("no");
    for n in 0..that_fill_a_page(&long) {
        chat.post(&CY, &format!("long{n}"), &long, None);
    }
    held.reverse();
    let mut pages = Vec::new();
    let mut after = None;
    loop {
        let asked = Query::TextSearch {
            text: "no sa".into(),
            viewer: vec![],
            resource: None,
            page: PageRequest::resume(after, 20),
        };
        let Reply::TextHits(page) = chat.ask(asked) else {
            panic!("a search answers a page of hits");
        };
        after = page.next.clone();
        pages.push(hits(Reply::TextHits(page)));
        if after.is_none() {
            break;
        }
    }
    assert!(
        pages[0].is_empty(),
        "more words begin so than are joined, and none is read yet"
    );
    assert_eq!(
        pages.concat(),
        places(&held),
        "each message once, newest first"
    );
}

#[test]
fn a_half_typed_word_goes_on_from_any_hit_of_any_page() {
    for room in [None, Some("general")] {
        let mut chat = Talk::with_room(Posting::Anyone);
        for n in 0..50 {
            chat.post(&BO, &format!("m{n}"), &format!("sa{n:02}"), None);
        }
        let found = |page: &PageRequest| {
            let asked = Query::TextSearch {
                text: "sa".into(),
                viewer: vec![],
                resource: room.map(super::room),
                page: page.clone(),
            };
            let Reply::TextHits(page) = chat.ask(asked) else {
                panic!("a search answers a page of hits");
            };
            page
        };
        let mut asked = PageRequest::first(20);
        let mut hits = 0;
        loop {
            let page = found(&asked);
            hits += page.items.len();
            for (at, hit) in page.items.iter().enumerate() {
                let root_key = room.map(super::key);
                let after = crate::text_search_after("sa", root_key.as_deref(), &asked, hit);
                let rest = found(&PageRequest::resume(Some(after.unwrap()), 20));
                assert_eq!(rest.items, page.items[at + 1..], "{room:?} past hit {at}");
            }
            if page.next.is_none() {
                break;
            }
            asked = PageRequest::resume(page.next, 20);
        }
        assert_eq!(hits, 50);
    }
}

pub(super) const ADA_KEY: &[u8] = b"ada-key";
pub(super) const BO_KEY: &[u8] = b"bo-key";

pub(super) fn chain() -> MockChain {
    let mut chain = MockChain::default();
    identity_role::mock::answer_identity(&chain);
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

pub(super) type Indexed = BTreeSet<(String, Place)>;

fn all_that_wait(ctx: &QueryCtx, room: Option<&str>) -> BTreeSet<Vec<u8>> {
    let every_word = Lists {
        whole: Vec::new(),
        start: Some(String::new()),
    };
    asked_for(ctx, room, &every_word, &mut Budget::of_a_page()).unwrap()
}

/// Every word the index over all rooms finds, and where, whether it waits or is in a pack.
pub(super) fn everywhere(ctx: &QueryCtx) -> Indexed {
    let every = WORDS.prefix_of(&());
    let packed = WORDS.entries(ctx, every.clone()).unwrap();
    let rows = beside(&all_that_wait(ctx, None), &every, packed).into_iter();
    rows.map(|row| WORDS.key_of(&row.key).unwrap())
        .map(|(word, time, seq, room)| (word, (time, seq, room)))
        .collect()
}

/// The same, as the index of each room finds it.
pub(super) fn in_rooms(ctx: &QueryCtx) -> Indexed {
    let waiting = WAITING.all(ctx).unwrap().into_iter();
    let changed = CHANGED.all(ctx).unwrap().into_iter();
    let packed = ROOM_WORDS.all(ctx).unwrap().into_iter();
    let rooms: BTreeSet<RootKey> = (waiting.map(|((_, _, room), _)| room))
        .chain(changed.map(|(_, changed)| changed.at.2))
        .chain(packed.map(|(room, ..)| room))
        .collect();
    let mut found = Indexed::new();
    for room in rooms {
        let every = ROOM_WORDS.prefix_of(&room);
        let packed = ROOM_WORDS.entries(ctx, every.clone()).unwrap();
        let rows = beside(&all_that_wait(ctx, Some(&room)), &every, packed).into_iter();
        found.extend(
            rows.map(|row| ROOM_WORDS.key_of(&row.key).unwrap())
                .map(|(room, word, time, seq)| (word, (time, seq, room))),
        );
    }
    found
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
