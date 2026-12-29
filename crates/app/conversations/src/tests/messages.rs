//! Messages: posting, threads, editing, deleting, and the reads over them.
use super::*;

#[test]
fn posts_land_as_roots_newest_first_and_page_older() {
    let mut chat = Talk::with_room(Posting::Anyone);
    for n in 1..=5 {
        chat.post(&BO, &format!("m{n}"), &format!("note {n}"), None);
    }
    let roots = |after| {
        let Reply::Roots(page) = chat.ask(Query::Roots {
            at: Address::of(room("general")),
            viewer: vec![],
            page: PageRequest {
                after,
                limit: Some(2),
            },
        }) else {
            panic!("roots answer roots");
        };
        page
    };
    let newest = roots(None);
    assert_eq!(seqs(&newest.items), [5, 4]);
    assert_eq!(seqs(&roots(newest.next).items), [3, 2]);
    assert_eq!(chat.message(5).author, BO);
}

#[test]
fn a_range_of_a_timeline_is_read_by_message_numbers_newest_first() {
    let mut chat = Talk::with_room(Posting::Anyone);
    for n in 1..=4 {
        chat.post(&BO, &format!("m{n}"), &format!("note {n}"), None);
    }
    chat.post(&BO, "m5", "a reply", Some(2));
    chat.post(&BO, "m6", "note 6", None);
    let between = |from, before, limit| {
        let Reply::Roots(page) = chat.ask(Query::RootsBetween {
            at: Address::of(room("general")),
            viewer: vec![],
            from,
            before,
            limit,
        }) else {
            panic!("a range of roots answers roots");
        };
        (seqs(&page.items), page.next.is_some())
    };
    assert_eq!(between(0, None, 9), (vec![6, 4, 3, 2, 1], false));
    assert_eq!(between(3, None, 9), (vec![6, 4, 3], false));
    assert_eq!(between(3, None, 2), (vec![6, 4], true));
    assert_eq!(between(0, Some(3), 9), (vec![2, 1], false));
    assert_eq!(between(2, Some(4), 9), (vec![3, 2], false));
    assert_eq!(between(7, None, 9), (vec![], false));
    assert_eq!(between(0, Some(1), 9), (vec![], false));
}

#[test]
fn a_message_id_is_unique_and_a_colon_id_is_its_programs_alone() {
    let mut chat = Talk::with_room(Posting::Anyone);
    chat.post(&BO, "m1", "hi", None);
    let again = chat.refused(&CY, post("general", "m1", "hi", None));
    assert_eq!(again, code::ALREADY_EXISTS);
    let squat = chat.refused(&BO, post("general", "forge:0001", "hi", None));
    assert_eq!(squat, code::UNAUTHORIZED);
    chat.ok(&FORGE, post("general", "forge:0001", "opened", None));
    let Reply::Message(Some(row)) = chat.ask(Query::MessageById {
        message_id: "forge:0001".into(),
    }) else {
        panic!("the id finds its message");
    };
    assert_eq!(row.seq, 2);
    let nowhere = chat.refused(&BO, post("nowhere", "m9", "hi", None));
    assert_eq!(nowhere, code::NOT_FOUND);
}

#[test]
fn an_id_chat_refuses_is_refused_saying_what_is_wrong_with_it() {
    let mut chat = Talk::with_room(Posting::Anyone);
    let mut words = |op: Op| {
        let ctx = chat.next(&BO);
        chat.store
            .refused(|| crate::Conversations::execute(&ctx, op))
            .message
    };
    let slashed = words(post("general", "board/92/7/4", "hi", None));
    assert_eq!(slashed, "message_id holds a '/'");
    let empty = words(post("general", "", "hi", None));
    assert_eq!(empty, "message_id is empty");
}

#[test]
fn a_reply_joins_its_root() {
    let mut chat = Talk::with_room(Posting::Anyone);
    chat.post(&ADA, "m1", "question", None);
    chat.post(&BO, "m2", "answer", Some(1));
    chat.post(&CY, "m3", "another", Some(1));
    let root = chat.message(1);
    assert_eq!((root.reply_count, root.last_reply_seq), (2, Some(3)));
    let Reply::Thread { root, replies } = chat.ask(Query::Thread {
        resource: room("general"),
        root_seq: 1,
        viewer: vec![],
        page: PageRequest::every(),
    }) else {
        panic!("a thread answers a thread");
    };
    assert_eq!((root.unwrap().seq, seqs(&replies.items)), (1, vec![2, 3]));
    let orphan = chat.refused(&CY, post("general", "m4", "nowhere", Some(99)));
    assert_eq!(orphan, code::NOT_FOUND);
}

#[test]
fn a_threads_replies_are_read_newest_first_a_page_at_a_time_and_from_the_oldest_held() {
    let mut chat = Talk::with_room(Posting::Anyone);
    chat.post(&ADA, "m1", "question", None);
    for n in 2..=30 {
        chat.post(&BO, &format!("m{n}"), "answer", Some(1));
    }
    chat.post(&CY, "m31", "elsewhere", None);
    chat.post(&CY, "m32", "late", Some(1));
    let read = |chat: &Talk, from: u64, before: Option<u64>| {
        let asked = Query::RepliesBetween {
            resource: room("general"),
            root_seq: 1,
            viewer: vec![],
            from,
            before,
            page: PageRequest::first(2),
        };
        let Reply::Thread { root, replies } = chat.ask(asked) else {
            panic!("a thread answers a thread");
        };
        assert_eq!(root.expect("the root").seq, 1);
        (seqs(&replies.items), replies.next.is_some())
    };
    chat.store.borrow_mut().work = ::program::Work::default();
    assert_eq!(read(&chat, 0, None), (vec![32, 30], true));
    assert!(
        chat.store.borrow().work.scanned <= 3,
        "the page, not the thread"
    );
    assert_eq!(read(&chat, 0, Some(30)), (vec![29, 28], true));
    assert_eq!(read(&chat, 30, None), (vec![32, 30], false));
    assert_eq!(read(&chat, 0, Some(3)), (vec![2], false));
}

#[test]
fn a_thread_reads_on_from_a_reply_a_page_at_a_time_however_long_it_is() {
    let work_of = |replies: u64| {
        let mut chat = Talk::with_room(Posting::Anyone);
        chat.post(&ADA, "m1", "question", None);
        for n in 2..=replies {
            chat.post(&BO, &format!("m{n}"), "answer", Some(1));
        }
        chat.post(&CY, "elsewhere", "elsewhere", None);
        chat.post(&CY, "late", "late", Some(1));
        let late = replies + 2;
        let read = |from: u64, after: Option<Vec<u8>>| {
            let asked = Query::RepliesFrom {
                resource: room("general"),
                root_seq: 1,
                viewer: vec![],
                from,
                page: PageRequest {
                    after,
                    limit: Some(3),
                },
            };
            let Reply::Thread {
                root,
                replies: crate::PageResponse { items, next, .. },
            } = chat.ask(asked)
            else {
                panic!("a thread answers a thread");
            };
            assert_eq!(root.expect("the root").seq, 1);
            (seqs(&items), next)
        };
        chat.store.borrow_mut().work = ::program::Work::default();
        let (page, next) = read(5, None);
        let work = chat.store.borrow().work;
        assert_eq!(page, [5, 6, 7]);
        let (page, next) = read(5, next);
        assert_eq!(page, [8, 9, 10], "a cursor goes on where its page ended");
        assert!(next.is_some());
        assert_eq!(read(late - 2, None), (vec![late - 2, late], None));
        assert_eq!(read(late + 1, None), (vec![], None));
        (work.gets, work.scanned)
    };
    assert_eq!(work_of(20), work_of(80));
}

#[test]
fn a_reply_to_a_reply_lands_under_its_root_and_counts_there_once() {
    let mut chat = Talk::with_room(Posting::Anyone);
    chat.post(&ADA, "m1", "question", None);
    chat.post(&BO, "m2", "answer", Some(1));
    let before = chat.message(1).reply_count;
    chat.post(&CY, "m3", "to the answer", Some(2));
    assert_eq!(chat.message(3).thread, Some(1), "it threads under the root");
    let root = chat.message(1);
    assert_eq!(
        (root.reply_count, root.last_reply_seq),
        (before + 1, Some(3))
    );
    let named = chat.message(2);
    assert_eq!(
        (named.reply_count, named.last_reply_seq),
        (0, None),
        "the reply it named opens no thread"
    );
    let Reply::Thread { replies, .. } = chat.ask(Query::Thread {
        resource: room("general"),
        root_seq: 1,
        viewer: vec![],
        page: PageRequest::every(),
    }) else {
        panic!("a thread answers a thread");
    };
    assert_eq!(seqs(&replies.items), [2, 3]);
}

#[test]
fn an_edit_moves_search_with_it_and_a_deleted_message_takes_none() {
    let mut chat = Talk::with_room(Posting::Anyone);
    chat.post(&BO, "m1", "hello #launch", None);
    chat.ok(&BO, edit(1, "goodbye"));
    let row = chat.message(1);
    assert_eq!(
        (row.rev, row.edited, row.text.as_str()),
        (1, true, "goodbye")
    );
    assert_eq!(
        (chat.search("hello"), chat.search("goodbye")),
        (vec![], vec![1])
    );
    assert!(tagged(&chat, "launch").is_empty());
    chat.ok(&BO, delete(1));
    assert_eq!(chat.refused(&BO, edit(1, "undead")), code::WRONG_STATE);
}

#[test]
fn a_row_keeps_its_posts_block_time_through_an_edit() {
    let mut chat = Talk::with_room(Posting::Anyone);
    chat.post(&BO, "m1", "hello", None);
    let posted = chat.message(1);
    assert!(posted.time > 0);
    assert_eq!(posted.time, posted.height * 1000, "the env's block time");
    chat.ok(&BO, edit(1, "goodbye"));
    let edited = chat.message(1);
    assert_eq!((edited.height, edited.time), (posted.height, posted.time));
    assert!(edited.edited_at.is_some_and(|at| at > posted.time));
}

#[test]
fn a_root_counts_its_live_replies_and_its_tombstone_stands_on_them() {
    let mut chat = Talk::with_room(Posting::Anyone);
    chat.post(&ADA, "m1", "question", None);
    chat.post(&BO, "m2", "one", Some(1));
    chat.post(&CY, "m3", "two", Some(1));
    chat.ok(&ADA, delete(1));
    chat.ok(&BO, delete(2));
    let root = chat.message(1);
    assert_eq!(root.reply_count, 1, "one live reply");
    assert!(root.stands(), "the tombstone holds the live reply");
    assert!(!chat.message(2).stands(), "a deleted reply holds nothing");
    chat.ok(&CY, delete(3));
    assert_eq!(chat.message(1).reply_count, 0);
    assert!(!chat.message(1).stands(), "its whole thread is deleted");
    chat.ok(&CY, delete(3));
    assert_eq!(
        chat.message(1).reply_count,
        0,
        "a second delete counts nothing"
    );
    assert!(chat.message(3).deleted && chat.message(3).thread == Some(1));
}

#[test]
fn a_delete_leaves_a_tombstone_that_holds_its_thread() {
    let mut chat = Talk::with_room(Posting::Anyone);
    chat.post(&BO, "m1", "hello #launch", None);
    chat.post(&BO, "m2", "hello again", Some(1));
    chat.ok(&ROOM_PROGRAM, delete(1));
    let tombstone = chat.message(1);
    assert!(tombstone.deleted && tombstone.blocks.is_empty() && tombstone.text.is_empty());
    assert_eq!(tombstone.reply_count, 1, "the thread under it stands");
    assert_eq!(chat.search("hello"), [2]);
    assert!(tagged(&chat, "launch").is_empty());
    let once = chat.store.borrow().state.clone();
    chat.ok(&BO, delete(1));
    assert_eq!(
        chat.store.borrow().state,
        once,
        "deleting twice changes nothing"
    );
    chat.ok(&BO, delete(2));
}

#[test]
fn a_refused_delete_names_the_author_to_ask_or_says_nobody_signs_for_it() {
    let mut chat = Talk::with_room(Posting::Anyone);
    chat.post(&ADA, "m1", "a person's", None);
    chat.post(&FORGE, "forge:m2", "a program's", None);
    let asks = [
        (1, "Ask user1 (account 1) to send this op"),
        (
            2,
            "Nobody signs for account 900 here: it is the program forge's own",
        ),
    ];
    for (seq, next) in asks {
        let ctx = chat.next(&BO);
        let refused = chat
            .store
            .refused(|| crate::Conversations::execute(&ctx, delete(seq)));
        assert_eq!(refused.code, code::UNAUTHORIZED);
        assert!(refused.message.ends_with(next), "{refused}");
    }
}

#[test]
fn search_needs_every_word_and_tags_page_newest_first() {
    let mut chat = Talk::with_room(Posting::Anyone);
    chat.post(&BO, "m1", "Hello #World", None);
    chat.post(&BO, "m2", "hello there #world", None);
    chat.post(&BO, "m3", "there", None);
    assert_eq!(chat.search("HELLO"), [2, 1]);
    assert_eq!(chat.search("hello there"), [2]);
    let empty = crate::Conversations::query(
        &chat.reads(),
        text_search(" \t ", None, PageRequest::every()),
    );
    assert_eq!(empty.unwrap_err().code, code::INVALID_INPUT);
    assert_eq!(tagged(&chat, "#WORLD"), [2, 1]);
}

#[test]
fn search_needs_whole_words_but_the_start_of_the_last_one_and_every_term() {
    let mut chat = Talk::with_room(Posting::Anyone);
    chat.post(&BO, "m1", "검색인덱스는 지웠다", None);
    chat.post(&BO, "m2", "책 한 권", None);
    chat.post(&BO, "m3", "the **CAFE\u{301}** opens", None);
    chat.post(&BO, "m4", "검색 책", None);
    assert_eq!(chat.search("검색"), [4, 1]);
    assert_eq!(chat.search("책"), [4, 2]);
    assert_eq!(chat.search("검색 책"), [4]);
    assert_eq!(chat.search("인덱스 책"), Vec::<u64>::new());
    assert_eq!(
        chat.search("인덱스"),
        [1],
        "Hangul is kept a pair of syllables at a time"
    );
    assert_eq!(chat.search("café OPENS"), [3], "NFC and case folded");
    assert_eq!(chat.search("the cafe"), Vec::<u64>::new());
}

#[test]
fn search_is_newest_first_in_a_channel_and_across_them_and_keeps_its_limit() {
    let mut chat = Talk::with_room(Posting::Anyone);
    chat.open_room("random", Posting::Anyone);
    chat.post(&BO, "g1", "ship it", None);
    chat.ok(&BO, post("random", "r1", "ship it", None));
    chat.post(&BO, "g2", "nothing", None);
    chat.ok(&BO, post("random", "r2", "ship that", None));
    chat.post(&BO, "g3", "ship again", None);
    let everywhere = [("general", 3), ("random", 2), ("random", 1), ("general", 1)];
    assert_eq!(
        hits(&chat, "ship", None, None),
        (places(&everywhere), false)
    );
    let random = hits(&chat, "ship", Some("random"), None);
    assert_eq!(random, (places(&everywhere[1..3]), false));
    let first_two = hits(&chat, "ship", None, Some(2));
    assert_eq!(first_two, (places(&everywhere[..2]), true));
    assert_eq!(
        hits(&chat, "ship", None, Some(4)),
        (places(&everywhere), false)
    );
    let one = hits(&chat, "ship", Some("general"), Some(1));
    assert_eq!(one, (places(&[("general", 3)]), true));
}

#[test]
fn search_walks_a_long_channel_to_its_first_message() {
    let mut chat = Talk::with_room(Posting::Anyone);
    chat.post(&BO, "m1", "needle", None);
    for n in 2..=300 {
        chat.post(&BO, &format!("m{n}"), "hay", None);
    }
    chat.post(&BO, "m301", "needle", None);
    assert_eq!(chat.search("needle"), [301, 1]);
    let newest_hay = places(&[("general", 300), ("general", 299), ("general", 298)]);
    assert_eq!(hits(&chat, "hay", None, Some(3)), (newest_hay, true));
    assert_eq!(chat.search("hay").len(), 299);
}

#[test]
fn tags_page_newest_first_in_a_channel_and_across_them() {
    let mut chat = Talk::with_room(Posting::Anyone);
    chat.open_room("random", Posting::Anyone);
    chat.post(&BO, "g1", "#ship it", None);
    chat.ok(&BO, post("random", "r1", "#Ship it", None));
    chat.post(&BO, "g2", "#other", None);
    chat.ok(&BO, post("random", "r2", "go #ship", None));
    chat.post(&BO, "g3", "#ship again", None);
    chat.post(&BO, "g4", "no tag: `#ship`", None);
    let everywhere = [("general", 3), ("random", 2), ("random", 1), ("general", 1)];
    let pages = [places(&everywhere[..3]), places(&everywhere[3..])];
    assert_eq!(tag_pages(&chat, "#SHIP", None, 3), pages);
    assert_eq!(
        tag_pages(&chat, "ship", None, 1).concat(),
        places(&everywhere)
    );
    let general = places(&[("general", 3), ("general", 1)]);
    assert_eq!(
        tag_pages(&chat, "ship", Some("general"), 1).concat(),
        general
    );
    chat.ok(&BO, edit(3, "untagged"));
    chat.ok(&BO, delete(1));
    let left = places(&[("random", 2), ("random", 1)]);
    assert_eq!(tag_pages(&chat, "ship", None, 2).concat(), left);
    assert!(
        tag_pages(&chat, "ship", Some("general"), 2)
            .concat()
            .is_empty()
    );
}

#[test]
fn a_tag_page_cursor_stays_in_its_listing() {
    let mut chat = Talk::with_room(Posting::Anyone);
    chat.post(&BO, "m1", "#a #b", None);
    chat.post(&BO, "m2", "#a #b", None);
    let Reply::TagHits(first) = chat.ask(tag_search("a", None, PageRequest::first(1))) else {
        panic!("a tag search answers tag hits");
    };
    let elsewhere = tag_search("b", None, PageRequest::resume(first.next, 1));
    let refusal = crate::Conversations::query(&chat.reads(), elsewhere).unwrap_err();
    assert_eq!(refusal.code, code::STALE);
}

#[test]
fn text_search_pages_newest_first_and_its_cursor_stays_in_its_search() {
    let mut chat = Talk::with_room(Posting::Anyone);
    chat.open_room("random", Posting::Anyone);
    chat.post(&BO, "g1", "ship it", None);
    chat.ok(&BO, post("random", "r1", "Ship it", None));
    chat.post(&BO, "g2", "nothing", None);
    chat.ok(&BO, post("random", "r2", "ship that", None));
    chat.post(&BO, "g3", "ship again", None);
    let everywhere = [("general", 3), ("random", 2), ("random", 1), ("general", 1)];
    let pages = [places(&everywhere[..3]), places(&everywhere[3..])];
    assert_eq!(text_pages(&chat, "SHIP", None, 3), pages);
    assert_eq!(
        text_pages(&chat, "ship", None, 1).concat(),
        places(&everywhere)
    );
    assert_eq!(
        text_pages(&chat, "ship", Some("random"), 1).concat(),
        places(&everywhere[1..3])
    );
    let both = places(&[("random", 1), ("general", 1)]);
    assert_eq!(text_pages(&chat, "ship  it", None, 1).concat(), both);
    let Reply::TextHits(first) = chat.ask(text_search("ship", None, PageRequest::first(1))) else {
        panic!("a text search answers a page of hits");
    };
    let elsewhere = text_search("it", None, PageRequest::resume(first.next, 1));
    let refusal = crate::Conversations::query(&chat.reads(), elsewhere).unwrap_err();
    assert_eq!(refusal.code, code::STALE);
    let blank = text_search(" \t ", None, PageRequest::every());
    let refusal = crate::Conversations::query(&chat.reads(), blank).unwrap_err();
    assert_eq!(refusal.code, code::INVALID_INPUT);
}

#[test]
fn a_text_search_resumes_after_any_hit_it_answered() {
    let mut chat = Talk::with_room(Posting::Anyone);
    chat.open_room("random", Posting::Anyone);
    chat.post(&BO, "g1", "ship it", None);
    chat.ok(&BO, post("random", "r1", "Ship it", None));
    chat.post(&BO, "g2", "nothing", None);
    chat.ok(&BO, post("random", "r2", "ship that", None));
    chat.post(&BO, "g3", "ship again", None);
    let at = |rows: &[crate::MsgRow]| -> Vec<(String, u64)> {
        rows.iter()
            .map(|row| (row.root_key.clone(), row.seq))
            .collect()
    };
    for channel in [None, Some("random")] {
        let whole = text_search("SHIP", channel, PageRequest::default());
        let Reply::TextHits(all) = chat.ask(whole) else {
            panic!("a text search answers a page of hits");
        };
        for (kept, hit) in all.items.iter().enumerate() {
            let root_key = channel.map(key);
            let asked = PageRequest::default();
            let after = crate::text_search_after("SHIP", root_key.as_deref(), &asked, hit).unwrap();
            let kept_before_words = abi::encode(&store::Cursor {
                pin: 0,
                scope: PageRequest::scope_of(&(vec!["ship".to_owned()], &root_key)),
                after: store::KeyCodec::key_bytes(&crate::index::place(
                    hit.time,
                    hit.seq,
                    &hit.root_key,
                )),
            });
            assert_eq!(
                after, kept_before_words,
                "one kept by an older reader goes on too"
            );
            let resumed = text_search("SHIP", channel, PageRequest::resume(Some(after), 10));
            let Reply::TextHits(rest) = chat.ask(resumed) else {
                panic!("a text search answers a page of hits");
            };
            let expected = at(&all.items[kept + 1..]);
            assert_eq!(at(&rest.items), expected, "{channel:?} after hit {kept}");
        }
    }
}

#[test]
fn a_search_among_one_kind_finds_what_every_conversation_of_it_holds_and_no_other() {
    let mut chat = Talk::with_room(Posting::Anyone);
    chat.open_room("random", Posting::Anyone);
    chat.post(&BO, "g1", "ship it", None);
    chat.ok(&BO, post("random", "r1", "Ship it", None));
    chat.post(&BO, "g2", "nothing", None);
    chat.post(&BO, "g3", "ship again", None);
    let among = |program: &str, kind: &str| {
        pages(&chat, 1, |page| Query::TextSearchAmong {
            text: "ship".into(),
            program: program.into(),
            kind: kind.into(),
            page,
        })
        .concat()
    };
    let every = places(&[(GENERAL, 3), ("random", 1), (GENERAL, 1)]);
    assert_eq!(among(ROOMS, KIND), every);
    let kind_cut_short = &KIND[..KIND.len() - 1];
    for (program, kind) in [
        (ROOMS, kind_cut_short),
        (ROOMS, "elsewhere"),
        ("elsewhere", KIND),
    ] {
        assert!(among(program, kind).is_empty(), "{program} {kind}");
    }
    let random = text_search("ship", Some("random"), PageRequest::default());
    let Reply::TextHits(found) = chat.ask(random) else {
        panic!("a text search answers a page of hits");
    };
    let elsewhere = PageRequest::default();
    let after = crate::text_search_after("ship", None, &elsewhere, &found.items[0]).unwrap();
    let of_another_search = Query::TextSearchAmong {
        text: "ship".into(),
        program: ROOMS.into(),
        kind: KIND.into(),
        page: PageRequest::resume(Some(after), 10),
    };
    let refused = crate::Conversations::query(&chat.reads(), of_another_search).unwrap_err();
    assert_eq!(refused.code, code::STALE, "{refused:?}");
}

fn places(at: &[(&str, u64)]) -> Vec<(String, u64)> {
    at.iter()
        .map(|(channel, seq)| (key(channel), *seq))
        .collect()
}

fn hits(
    chat: &Talk,
    text: &str,
    channel: Option<&str>,
    limit: Option<u64>,
) -> (Vec<(String, u64)>, bool) {
    let page = PageRequest { after: None, limit };
    let Reply::TextHits(found) = chat.ask(text_search(text, channel, page)) else {
        panic!("a text search answers a page of hits");
    };
    let at = found
        .items
        .iter()
        .map(|row| (row.root_key.clone(), row.seq));
    (at.collect(), found.next.is_some())
}

fn tag_search(tag: &str, channel: Option<&str>, page: PageRequest) -> Query {
    Query::TagSearch {
        tag: tag.into(),
        viewer: vec![],
        resource: channel.map(room),
        page,
    }
}

fn tag_pages(chat: &Talk, tag: &str, channel: Option<&str>, limit: u64) -> Vec<Vec<(String, u64)>> {
    pages(chat, limit, |page| tag_search(tag, channel, page))
}

fn text_search(text: &str, channel: Option<&str>, page: PageRequest) -> Query {
    Query::TextSearch {
        text: text.into(),
        viewer: vec![],
        resource: channel.map(room),
        page,
    }
}

fn text_pages(
    chat: &Talk,
    text: &str,
    channel: Option<&str>,
    limit: u64,
) -> Vec<Vec<(String, u64)>> {
    pages(chat, limit, |page| text_search(text, channel, page))
}

fn pages(chat: &Talk, limit: u64, ask: impl Fn(PageRequest) -> Query) -> Vec<Vec<(String, u64)>> {
    let (mut pages, mut after) = (Vec::new(), None);
    loop {
        let asked = ask(PageRequest::resume(after, limit));
        let (Reply::TagHits(page) | Reply::TextHits(page)) = chat.ask(asked) else {
            panic!("a search answers a page of hits");
        };
        pages.push(
            page.items
                .iter()
                .map(|row| (row.root_key.clone(), row.seq))
                .collect(),
        );
        assert!(pages.len() <= 64, "the pages of a search end");
        match page.next {
            Some(next) => after = Some(next),
            None => return pages,
        }
    }
}

fn seqs(rows: &[crate::MsgRow]) -> Vec<u64> {
    rows.iter().map(|row| row.seq).collect()
}

pub(super) fn tagged(chat: &Talk, tag: &str) -> Vec<u64> {
    let ask = |root_key: Option<&str>| {
        let Reply::TagHits(page) = chat.ask(Query::TagSearch {
            tag: tag.into(),
            viewer: vec![],
            resource: root_key.map(room),
            page: PageRequest::every(),
        }) else {
            panic!("a tag search answers tag hits");
        };
        seqs(&page.items)
    };
    let everywhere = ask(None);
    assert_eq!(ask(Some("general")), everywhere);
    everywhere
}

#[test]
fn flat_text_joins_a_paragraphs_marked_runs_as_typed() {
    assert_eq!(
        crate::plain_text(&crate::parse_message(
            "the **flaky** retry in `sync`; see it"
        )),
        "the flaky retry in sync; see it"
    );
}

#[test]
fn a_post_of_text_is_the_post_of_its_parsed_blocks() {
    let mut chat = Talk::with_room(Posting::Anyone);
    let text = "hello <@2>, the **draft** is up\n> quoted";
    let as_text = |id: &str, thread| Op::PostText {
        at: at("general", thread),
        message_id: id.into(),
        text: text.into(),
    };
    chat.ok(&ADA, as_text("t1", None));
    chat.post(&ADA, "b1", text, None);
    chat.ok(&BO, as_text("t2", Some(1)));
    let (by_text, by_blocks) = (chat.message(1), chat.message(2));
    assert_eq!(by_text.blocks, parse_message(text));
    assert_eq!(
        (&by_text.blocks, &by_text.text),
        (&by_blocks.blocks, &by_blocks.text)
    );
    assert_eq!(chat.message(1).reply_count, 1);
    let again = chat.refused(&CY, as_text("t1", None));
    assert_eq!(again, code::ALREADY_EXISTS);
}

#[test]
fn a_post_keeps_the_client_its_frame_names_and_one_naming_none_keeps_none() {
    let mut chat = Talk::with_room(Posting::Anyone);
    chat.store.borrow_mut().client = Some("ducktape-app/1 (linux; cef)".into());
    chat.post(&BO, "m1", "from the app", None);
    chat.store.borrow_mut().client = None;
    chat.post(&BO, "m2", "from software that names none", None);
    let Reply::Clients(clients) = chat.ask(Query::Clients {
        resource: room("general"),
        seqs: vec![2, 1, 3],
    }) else {
        panic!("clients answer clients");
    };
    let app = Some("ducktape-app/1 (linux; cef)".to_owned());
    assert_eq!(clients, vec![(2, None), (1, app), (3, None)]);
}

#[test]
fn a_message_writes_its_point_keys_and_one_row_of_words_and_an_edit_those_of_its_own() {
    use crate::state::{
        HEADS, MESSAGE_IDS, MESSAGES, POSTED_IN, ROOTS, SPOKEN, SPOKEN_BY_TIP, TAKING_PART, WAITING,
    };
    let mut chat = Talk::with_room(Posting::Anyone);
    let body = "one two three #ship #launch";
    let room = key(GENERAL);
    let posted = written(&mut chat, post(GENERAL, "m1", body, None));
    let row = MESSAGES.key(&(room.clone(), 1u64));
    let message = MESSAGE_IDS.key(&"m1".to_owned());
    let time = u64::MAX - chat.height * 1000;
    let at = (time, u64::MAX - 1, room.clone());
    let postings = |chat: &Talk| {
        let everywhere = super::search::everywhere(&chat.reads());
        assert_eq!(super::search::in_rooms(&chat.reads()), everywhere);
        let words = everywhere.into_iter().map(|(word, found)| {
            assert_eq!(found, at);
            word
        });
        words.collect::<Vec<String>>()
    };
    let waiting = WAITING.key(&at);
    let the_run_a_rooms_first_asks_for = b"moves_booked".to_vec();
    let expected = std::collections::BTreeSet::from([
        row.clone(),
        message.clone(),
        HEADS.key(&room),
        ROOTS.key(&(room.clone(), u64::MAX - 1)),
        POSTED_IN.key(&(2u64, room.clone())),
        SPOKEN.key(&(room.clone(), None::<u64>, Some(2u64))),
        SPOKEN_BY_TIP.key(&(room.clone(), None::<u64>, u64::MAX - 1, Some(2u64))),
        crate::started::STARTED.key(&(room.clone(), u64::MAX - 1)),
        TAKING_PART.key(&(room.clone(), Some(1u64), crate::Principal::Account(2))),
        crate::writers::WROTE.key(&(room.clone(), crate::Principal::Account(2), 1u64)),
        waiting.clone(),
        the_run_a_rooms_first_asks_for,
    ]);
    assert_eq!(
        posted, expected,
        "a root post writes its point keys and the row its words wait in, each once"
    );
    assert_eq!(
        postings(&chat),
        ["#launch", "#ship", "launch", "one", "ship", "three", "two"]
    );
    let stored = chat.store.borrow().state[&row].clone();
    let bodies = stored
        .windows(body.len())
        .filter(|at| *at == body.as_bytes())
        .count();
    assert_eq!(bodies, 1, "the row keeps its body once");

    let edited = written(&mut chat, edit(1, "one four #ship #other"));
    let sent_after_the_run_asked_for = crate::refused::ASKED.key(&1u64);
    let expected =
        std::collections::BTreeSet::from([row, message, sent_after_the_run_asked_for, waiting]);
    assert_eq!(
        edited, expected,
        "an edit writes its row, its message-id key, the row its words wait in and what it asked"
    );
    assert_eq!(
        postings(&chat),
        ["#other", "#ship", "four", "one", "other", "ship"]
    );
}

fn written(chat: &mut Talk, op: Op) -> std::collections::BTreeSet<Vec<u8>> {
    chat.store.borrow_mut().touched.clear();
    chat.ok(&BO, op);
    chat.store.borrow().touched.keys().cloned().collect()
}
