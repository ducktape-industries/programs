use super::*;
use crate::MsgRow;
use crate::asking::{Ask, Choice, answer, blocks, check, read};

fn cache() -> Ask {
    let choice = |label: &str, detail: &str| Choice {
        label: label.into(),
        detail: detail.into(),
    };
    Ask {
        to: vec![2, 3],
        question: "Which cache size should the node use?".into(),
        options: vec![
            choice("64 MB", "fits the small pods"),
            choice("128 MB", "today's measured peak"),
            choice("256 MB", ""),
        ],
        default: Some(1),
    }
}

#[test]
fn an_ask_reads_back_from_its_blocks() {
    let ask = cache();
    assert_eq!(check(&ask), Ok(()));
    assert_eq!(read(&blocks(&ask)), Some(ask));
}

#[test]
fn an_ask_typed_by_hand_reads_as_one() {
    let typed = "<@2> **Which cache?** #ask\n1. 64 MB \u{2014} small pods\n2. **128 MB**\n*Going with 128 MB.*";
    let ask = read(&parse_message(typed)).expect("an ask");
    assert_eq!(ask.to, [2]);
    assert_eq!(ask.question, "Which cache?");
    assert_eq!(ask.default, Some(1));
    let labels: Vec<(&str, &str)> = ask
        .options
        .iter()
        .map(|choice| (choice.label.as_str(), choice.detail.as_str()))
        .collect();
    assert_eq!(labels, [("64 MB", "small pods"), ("128 MB", "")]);
}

#[test]
fn a_message_that_is_no_ask_reads_as_none() {
    for text in [
        "<@2> **Which cache?**\n1. a\n2. **b**",
        "**Which cache?** #ask\n1. a\n2. **b**",
        "<@2> **Which cache?** #ask\n1. **a**\n2. **b**",
        "<@2> **Which cache?** #ask\n1. **a**",
        "<@2> **Which cache?** #ask\n1. a\n3. **b**",
        "<@2> **Which cache?** #ask\n1. a\n2. **a**",
        "<@2> **Which cache?** `#ask`\n1. a\n2. **b**",
        "<@2> **Which cache?**#ask\n1. a\n2. **b**",
        "<@2> **Which?** #ask\n1. a\n2. **b**\n3. c\n4. d\n5. e",
    ] {
        assert_eq!(read(&parse_message(text)), None, "{text}");
    }
}

#[test]
fn check_refuses_an_ask_it_could_not_read_back() {
    let with = |change: fn(&mut Ask)| {
        let mut ask = cache();
        change(&mut ask);
        check(&ask)
    };
    let refused = [
        with(|ask| ask.to.clear()),
        with(|ask| ask.question = " ".into()),
        with(|ask| ask.question = "one\ntwo".into()),
        with(|ask| ask.options.truncate(1)),
        with(|ask| {
            let more = ask.options[0].clone();
            ask.options.push(Choice {
                label: "512 MB".into(),
                ..more.clone()
            });
            ask.options.push(Choice {
                label: "1 GB".into(),
                ..more
            });
        }),
        with(|ask| ask.options[2].label = "64 mb".into()),
        with(|ask| ask.options[0].label = "a \u{2014} b".into()),
        with(|ask| ask.options[0].detail = "one\ntwo".into()),
        with(|ask| ask.default = Some(3)),
        with(|ask| {
            ask.options.clear();
            ask.default = Some(0);
        }),
    ];
    for (at, refusal) in refused.iter().enumerate() {
        assert!(refusal.is_err(), "case {at} passed");
    }
}

#[test]
fn a_reply_names_an_option_by_its_label_or_number() {
    let ask = cache();
    assert_eq!(answer(&ask, "128 MB"), Some(1));
    assert_eq!(answer(&ask, "  128 mb "), Some(1));
    assert_eq!(answer(&ask, "3"), Some(2));
    assert_eq!(answer(&ask, "4"), None);
    assert_eq!(answer(&ask, "0"), None);
    assert_eq!(answer(&ask, "neither, use 96 MB"), None);
}

#[test]
fn a_posted_ask_is_tagged_and_reads_back_from_its_row() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    chat.ok(
        &ADA,
        Op::PostMessage {
            channel_id: "general".into(),
            message_id: "ask-1".into(),
            blocks: blocks(&cache()),
            thread: None,
        },
    );
    let row = chat.message(1);
    assert_eq!(row.tags, ["ask"]);
    assert_eq!(read(&row.blocks), Some(cache()));
}

#[test]
fn repliers_answers_each_threads_first_reply_by_each_account() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    chat.post(&ADA, "root", "<@2> **Which?** #ask\n1. a\n2. **b**", None);
    chat.post(&BO, "r1", "b", Some(1));
    chat.post(&CY, "r2", "neither", Some(1));
    chat.post(&BO, "r3", "a after all", Some(1));
    chat.post(&ADA, "other", "no thread here", None);
    let firsts = |reply: Reply| -> Vec<(u64, Vec<(u64, String)>)> {
        let Reply::Repliers(threads) = reply else {
            panic!("Repliers answers Repliers");
        };
        threads
            .into_iter()
            .map(|(root, rows)| {
                let rows = rows.into_iter().map(|row: MsgRow| (row.seq, row.text));
                (root, rows.collect())
            })
            .collect()
    };
    let asked = Query::Repliers {
        channel_id: "general".into(),
        roots: vec![5, 1, 99],
    };
    assert_eq!(
        firsts(chat.ask(asked)),
        [
            (5, vec![]),
            (1, vec![(2, "b".to_owned()), (3, "neither".to_owned())]),
            (99, vec![]),
        ]
    );
}

#[test]
fn a_notice_by_someone_asked_hides_none_of_their_answer() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    chat.post(&ADA, "root", "<@3> **Which?** #ask\n1. a\n2. **b**", None);
    let notice = crate::Notice {
        kind: "pod".into(),
        group: "p".into(),
        subject: "pod p".into(),
        link: None,
        status: crate::message::Status::Note,
        detail: String::new(),
        concerns: vec![3],
    };
    chat.ok(
        &BO,
        Op::NotifyWith {
            channel_id: "general".into(),
            message_id: "built".into(),
            thread: Some(1),
            notice,
            by: Some(CY),
            text: None,
        },
    );
    chat.post(&CY, "answer", "a", Some(1));
    let asked = Query::Repliers {
        channel_id: "general".into(),
        roots: vec![1],
    };
    let Reply::Repliers(threads) = chat.ask(asked) else {
        panic!("Repliers answers Repliers");
    };
    let answered: Vec<(u64, Vec<(u64, String)>)> = threads
        .into_iter()
        .map(|(root, rows)| {
            (
                root,
                rows.into_iter().map(|row| (row.seq, row.text)).collect(),
            )
        })
        .collect();
    assert_eq!(answered, [(1, vec![(3, "a".to_owned())])]);
}

#[test]
fn a_notice_whose_text_is_an_ask_waits_on_its_addressee_until_answered_or_deleted() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    let notice = crate::Notice {
        kind: "board".into(),
        group: "J-779".into(),
        subject: "J-779 waits on you".into(),
        link: None,
        status: crate::message::Status::Note,
        detail: String::new(),
        concerns: vec![2],
    };
    let waits = |message_id: &str| Op::NotifyWith {
        channel_id: "general".into(),
        message_id: message_id.into(),
        thread: None,
        notice: notice.clone(),
        by: None,
        text: Some("<@2> J-779 waits on you: update the Mac #ask".into()),
    };
    chat.ok(&ADA, waits("waits"));
    assert_eq!(waiting(&chat, 2), [(1, 1, 1)]);
    chat.post(&BO, "done", "updated", Some(1));
    assert_eq!(waiting(&chat, 2), NONE);
    chat.ok(&ADA, waits("again"));
    assert_eq!(waiting(&chat, 2), [(3, 3, 1)]);
    let delete = Op::DeleteMessage {
        channel_id: "general".into(),
        seq: 3,
    };
    chat.ok(&ADA, delete);
    assert_eq!(waiting(&chat, 2), NONE);
}

#[test]
fn an_open_ask_and_one_with_no_default_read_back() {
    let open = Ask {
        to: vec![2],
        question: "Re-insert the Mac signing key".into(),
        options: vec![],
        default: None,
    };
    assert_eq!(check(&open), Ok(()));
    assert_eq!(read(&blocks(&open)), Some(open));
    let blocked = Ask {
        default: None,
        ..cache()
    };
    assert_eq!(check(&blocked), Ok(()));
    assert_eq!(read(&blocks(&blocked)), Some(blocked));
    let typed = read(&parse_message("<@2> **Which cache?** #ask\n1. a\n2. b"));
    assert_eq!(
        typed.map(|ask| (ask.options.len(), ask.default)),
        Some((2, None))
    );
}

#[test]
fn a_place_carries_the_message_before_each_open_ask() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    chat.post(&ADA, "root", "What should the node run on?", None);
    chat.post(&ADA, "context", "It runs out of memory at 64 MB.", Some(1));
    chat.post(
        &ADA,
        "ask",
        "<@2> **Which cache?** #ask\n1. **64 MB**\n2. 128 MB",
        Some(1),
    );
    let asked = Query::Asks {
        account: 2,
        rows: 2,
        page: PageRequest::every(),
    };
    let Reply::Asks(page) = chat.ask(asked) else {
        panic!("Asks answers Asks");
    };
    let rows: Vec<u64> = page.items[0].rows.iter().map(|row| row.seq).collect();
    assert_eq!(
        rows,
        [2],
        "the reply the ask answers, though it came before the ask"
    );
}

#[test]
fn each_open_ask_brings_its_predecessor_once_and_never_an_ask_as_a_row() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    chat.post(&ADA, "root", "What should the node run on?", None);
    chat.post(&ADA, "context", "It runs out of memory at 64 MB.", Some(1));
    chat.post(
        &ADA,
        "cache",
        "<@2> **Which cache?** #ask\n1. a\n2. b",
        Some(1),
    );
    chat.post(&ADA, "more", "It also swaps.", Some(1));
    chat.post(
        &ADA,
        "swap",
        "<@2> **Which swap?** #ask\n1. a\n2. b",
        Some(1),
    );
    chat.post(
        &ADA,
        "disk",
        "<@2> **Which disk?** #ask\n1. a\n2. b",
        Some(1),
    );
    let rows_for = |rows: u32| {
        let asked = Query::Asks {
            account: 2,
            rows,
            page: PageRequest::every(),
        };
        let Reply::Asks(page) = chat.ask(asked) else {
            panic!("Asks answers Asks");
        };
        assert_eq!(page.items[0].asks.len(), 3);
        (page.items[0].rows.iter())
            .map(|row| row.seq)
            .collect::<Vec<u64>>()
    };
    assert_eq!(rows_for(3), [2, 4, 5, 6]);
    assert_eq!(rows_for(1), [2, 4, 6]);
}

const NONE: [(u64, u64, u64); 0] = [];

fn waiting(chat: &Chat, account: u64) -> Vec<(u64, u64, u64)> {
    let asked = Query::Asks {
        account,
        rows: 2,
        page: PageRequest::every(),
    };
    let Reply::Asks(page) = chat.ask(asked) else {
        panic!("Asks answers Asks");
    };
    (page.items.into_iter())
        .map(|place| {
            let first = place.asks.first().map_or(0, |ask| ask.seq);
            (place.thread, first, place.asks.len() as u64)
        })
        .collect()
}

fn edit(seq: u64, text: &str) -> Op {
    Op::EditMessage {
        channel_id: "general".into(),
        seq,
        blocks: parse_message(text),
        base_rev: None,
    }
}

#[test]
fn an_ask_waits_on_each_addressee_until_they_reply_in_its_thread() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    chat.post(
        &ADA,
        "ask",
        "<@2> <@3> **Ship it?** #ask\n1. **yes**\n2. no",
        None,
    );
    chat.post(&ADA, "fyi", "<@2> just so you know", None);
    assert_eq!(waiting(&chat, 2), [(1, 1, 1)]);
    assert_eq!(waiting(&chat, 3), [(1, 1, 1)]);
    assert_eq!(waiting(&chat, 1), NONE);
    chat.post(&ADA, "nudge", "still need this", Some(1));
    chat.post(&BO, "answer", "yes", Some(1));
    assert_eq!(waiting(&chat, 2), NONE);
    assert_eq!(waiting(&chat, 3), [(1, 1, 1)]);
}

#[test]
fn asking_the_asker_back_leaves_the_ask_open_and_handing_it_on_closes_it() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    chat.post(
        &ADA,
        "ask",
        "<@2> **Ship it?** #ask\n1. **yes**\n2. no",
        None,
    );
    chat.post(&BO, "back", "<@1> **Which build?** #ask", Some(1));
    assert_eq!(waiting(&chat, 2), [(1, 1, 1)]);
    assert_eq!(waiting(&chat, 1), [(1, 2, 1)]);
    chat.post(&ADA, "said", "the one from today", Some(1));
    assert_eq!(waiting(&chat, 1), NONE);
    chat.post(&BO, "handed", "<@3> **Ship it?** #ask", Some(1));
    assert_eq!(waiting(&chat, 2), NONE);
    assert_eq!(waiting(&chat, 3), [(1, 4, 1)]);
}

#[test]
fn deleting_an_ask_or_editing_someone_out_of_it_takes_it_off_their_list() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    chat.post(&ADA, "one", "<@2> **Ship it?** #ask", None);
    chat.post(&ADA, "two", "<@3> **And the docs?** #ask", None);
    chat.ok(&ADA, edit(1, "<@3> **Ship it?** #ask"));
    assert_eq!(waiting(&chat, 2), NONE);
    assert_eq!(waiting(&chat, 3), [(1, 1, 1), (2, 2, 1)]);
    chat.ok(&ADA, delete(2));
    assert_eq!(waiting(&chat, 3), [(1, 1, 1)]);
    chat.ok(&ADA, edit(1, "<@2> <@3> **Ship it?** #ask"));
    assert_eq!(waiting(&chat, 2), [(1, 1, 1)]);
    assert_eq!(waiting(&chat, 3), [(1, 1, 1)]);
    chat.ok(&ADA, edit(1, "ship it, <@3>?"));
    assert_eq!(waiting(&chat, 2), NONE);
    assert_eq!(waiting(&chat, 3), NONE);
}

#[test]
fn a_place_holds_its_thread_from_the_oldest_open_ask_and_pages_oldest_first() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    chat.post(&ADA, "root", "a thread", None);
    chat.post(&BO, "early", "before any ask", Some(1));
    chat.post(&ADA, "ask", "<@3> **Ship it?** #ask", Some(1));
    chat.post(&BO, "r1", "one", Some(1));
    chat.post(&BO, "r2", "two", Some(1));
    chat.post(&ADA, "later", "<@3> **And the docs?** #ask", None);
    let asked = |after: Option<Vec<u8>>| Query::Asks {
        account: 3,
        rows: 2,
        page: PageRequest {
            after,
            limit: Some(1),
        },
    };
    let Reply::Asks(first) = chat.ask(asked(None)) else {
        panic!("Asks answers Asks");
    };
    let [place] = first.items.as_slice() else {
        panic!("one place a page");
    };
    let asks: Vec<u64> = place.asks.iter().map(|row| row.seq).collect();
    assert_eq!((place.thread, asks), (1, vec![3]));
    assert_eq!(place.since, chat.message(3).time);
    assert_eq!(place.root.as_ref().map(|row| row.seq), Some(1));
    let rows: Vec<u64> = place.rows.iter().map(|row| row.seq).collect();
    assert_eq!(rows, [2, 4, 5], "the reply before the ask, then the newest");
    let Reply::Asks(second) = chat.ask(asked(first.next.clone())) else {
        panic!("Asks answers Asks");
    };
    let places: Vec<(u64, usize, usize)> = (second.items.iter())
        .map(|place| (place.thread, place.asks.len(), place.rows.len()))
        .collect();
    assert_eq!(places, [(6, 1, 0)]);
    assert_eq!(second.next, None);
}

#[test]
fn only_the_asks_in_the_threads_answered_close_and_a_later_closed_ask_is_no_card() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    chat.post(&ADA, "root", "a thread", None);
    chat.post(&ADA, "a", "<@2> **Ship it?** #ask", Some(1));
    chat.post(&CY, "c", "<@2> **And the docs?** #ask", Some(1));
    chat.post(&BO, "back", "<@1> **Which build?** #ask", Some(1));
    assert_eq!(waiting(&chat, 2), [(1, 2, 1)]);
    let Reply::Asks(page) = chat.ask(Query::Asks {
        account: 2,
        rows: 9,
        page: PageRequest::every(),
    }) else {
        panic!("Asks answers Asks");
    };
    let rows: Vec<u64> = page.items[0].rows.iter().map(|row| row.seq).collect();
    assert_eq!(rows, [3, 4]);
}

#[test]
fn an_ask_waits_only_where_its_addressee_may_answer() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    chat.ok(&ADA, create("team", PostPolicy::MembersOnly));
    chat.ok(&ADA, post("team", "locked", "<@2> **Ship it?** #ask", None));
    assert_eq!(waiting(&chat, 2), NONE);
    chat.post(&ADA, "ask", "<@2> **And the docs?** #ask", None);
    assert_eq!(waiting(&chat, 2), [(1, 1, 1)]);
    let archive = |archived: bool| Op::SetChannelArchived {
        channel_id: "general".into(),
        archived,
    };
    chat.ok(&ADA, archive(true));
    assert_eq!(waiting(&chat, 2), NONE);
    chat.ok(&ADA, archive(false));
    assert_eq!(waiting(&chat, 2), [(1, 1, 1)]);
}

fn dismiss(seq: u64) -> Op {
    Op::DismissAsk {
        channel_id: "general".into(),
        seq,
    }
}

#[test]
fn a_dismissed_ask_leaves_only_its_dismissers_list_and_answers_nothing() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    chat.post(
        &ADA,
        "ask",
        "<@2> <@3> **Ship it?** #ask\n1. **yes**\n2. no",
        None,
    );
    chat.post(&ADA, "docs", "<@2> **And the docs?** #ask", Some(1));
    chat.ok(&BO, dismiss(1));
    assert_eq!(waiting(&chat, 2), [(1, 2, 1)]);
    assert_eq!(waiting(&chat, 3), [(1, 1, 1)]);
    chat.ok(&BO, dismiss(1));
    assert_eq!(waiting(&chat, 2), [(1, 2, 1)]);
    chat.ok(&BO, dismiss(2));
    assert_eq!(waiting(&chat, 2), NONE);
    assert_eq!(waiting(&chat, 3), [(1, 1, 1)]);
    let answered = Query::Answered {
        account: 2,
        page: PageRequest::every(),
    };
    let Reply::Answered(page) = chat.ask(answered) else {
        panic!("Answered answers Answered");
    };
    assert!(page.items.is_empty(), "{:?}", page.items);
    assert_eq!(chat.refused(&BO, dismiss(9)), "not_found");
}

fn close(seq: u64) -> Op {
    Op::CloseAsk {
        channel_id: "general".into(),
        seq,
    }
}

#[test]
fn a_closed_ask_leaves_every_list_it_was_on_and_answers_nothing() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    chat.post(
        &ADA,
        "ask",
        "<@2> <@3> **Ship it?** #ask\n1. **yes**\n2. no",
        None,
    );
    chat.post(&ADA, "docs", "<@2> **And the docs?** #ask", Some(1));
    assert_eq!(waiting(&chat, 2), [(1, 1, 2)]);
    assert_eq!(waiting(&chat, 3), [(1, 1, 1)]);
    chat.ok(&ADA, close(1));
    assert_eq!(waiting(&chat, 2), [(1, 2, 1)]);
    assert_eq!(waiting(&chat, 3), NONE);
    chat.ok(&ADA, close(1));
    assert_eq!(waiting(&chat, 2), [(1, 2, 1)]);
    chat.post(&CY, "late", "yes", Some(1));
    let answered = Query::Answered {
        account: 3,
        page: PageRequest::every(),
    };
    let Reply::Answered(page) = chat.ask(answered) else {
        panic!("Answered answers Answered");
    };
    assert!(page.items.is_empty(), "{:?}", page.items);
    chat.ok(&ADA, close(2));
    assert_eq!(waiting(&chat, 2), NONE);
    assert_eq!(chat.refused(&ADA, close(9)), "not_found");
}
