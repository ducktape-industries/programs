//! A place whose embedder wants what was said to people alone: the notices programs post there are not drawn, what
//! agents say to one another folds to a line, older pages are read until there are words, and a reader who read the
//! words has read the notices too.
use super::cards::activity;
use super::*;
use conversations::Block;
use conversations::frame::{Given, Piece, Row, Rows, encode};
use conversations::message::{Mark, Span, parse_message};
use view::methods::{Framing, FramingGiven, LinkPlace, TellShown};

pub(super) fn notice(seq: u64) -> MsgRow {
    let link = cards::comment_link("9");
    MsgRow {
        blocks: vec![Block::Notice(activity(&link))],
        ..row(seq, 9, "")
    }
}

pub(super) fn holding(rows: Vec<MsgRow>) -> Talk {
    let talk = Talk::new();
    *talk.rows.borrow_mut() = rows;
    talk
}

pub(super) fn framed(cx: &mut TestAppContext, said_alone: bool) {
    let given = encode(&Given {
        said_alone,
        ..Given::default()
    });
    cx.host().stream::<FramingGiven>().send(Framing {
        given,
        ..Framing::default()
    });
    cx.run_until_parked();
}

fn draws(view: &Entity<Conversation>) -> Vec<u64> {
    view.read(|chat| {
        let messages = chat.messages(Pane::Timeline);
        messages.iter().map(|message| message.seq).collect()
    })
}

fn appeared(cx: &mut TestAppContext, seq: u64) {
    cx.simulate_bounds(&format!("chat-shown-m{seq}"), (0., 0.), (100., 20.));
    cx.run_until_parked();
}

fn read_to(cx: &TestAppContext) -> Vec<u64> {
    let told = cx.host().requests::<TellShown>();
    told.iter().map(|told| told.read_to).collect()
}

#[test]
fn notices_are_left_out_only_where_the_embedder_wants_the_words_alone() {
    let rows = vec![row(1, 7, "hello"), notice(2), row(3, 8, "looks right")];
    let (mut cx, view, _) = open_on(holding(rows), |_| {});
    framed(&mut cx, false);
    assert_eq!(draws(&view), [1, 2, 3]);
    framed(&mut cx, true);
    assert_eq!(draws(&view), [1, 3]);
    assert!(cx.has_text("looks right"), "{:?}", cx.texts());
    framed(&mut cx, false);
    assert_eq!(draws(&view), [1, 2, 3]);
}

#[test]
fn a_notice_someone_replied_to_stands_over_what_was_written_under_it() {
    let rows = vec![row(1, 7, "hello"), notice(2), notice(3)];
    let (mut cx, view, talk) = open_on(holding(rows), |_| {});
    framed(&mut cx, true);
    assert_eq!(draws(&view), [1]);
    talk.replies.borrow_mut().push(MsgRow {
        thread: Some(2),
        ..row(4, 8, "why?")
    });
    moved(&mut cx);
    assert_eq!(draws(&view), [1, 2]);
}

#[test]
fn who_read_the_words_has_read_the_notices_right_below_them() {
    let rows = vec![row(1, 7, "hello"), notice(2), row(3, 8, "looks right")];
    let (mut cx, _view, talk) = open_on(holding(rows), |_| {});
    framed(&mut cx, true);
    assert!(read_to(&cx).is_empty(), "{:?}", read_to(&cx));
    appeared(&mut cx, 1);
    assert_eq!(read_to(&cx), [2], "a word not seen yet stays unread");
    appeared(&mut cx, 3);
    assert_eq!(read_to(&cx), [2, 3]);
    talk.rows.borrow_mut().push(notice(4));
    moved(&mut cx);
    assert_eq!(read_to(&cx), [2, 3, 4], "one that lands later is read too");
    talk.rows.borrow_mut().push(row(5, 8, "one more"));
    moved(&mut cx);
    assert_eq!(read_to(&cx), [2, 3, 4], "words wait to be seen");
}

#[test]
fn a_place_of_notices_alone_holds_no_words_and_leaves_nothing_unread() {
    let (mut cx, view, _) = open_on(holding(vec![notice(1), notice(2)]), |_| {});
    framed(&mut cx, true);
    assert!(draws(&view).is_empty());
    assert!(cx.find("chat-shown-m2").is_none());
    assert_eq!(read_to(&cx), [2]);
}

#[test]
fn older_pages_are_read_until_there_are_words() {
    let many = 200;
    let mut rows = vec![row(1, 7, "hello")];
    rows.extend((2..many).map(notice));
    let (mut cx, view, _) = open_on(holding(rows), |_| {});
    let held = |view: &Entity<Conversation>| {
        view.read(|chat| {
            let room = chat.room.as_ref().expect("a room");
            room.messages.ready().map_or(0, |rows| rows.len() as u64)
        })
    };
    assert!(held(&view) < many - 1, "one page does not hold them all");
    framed(&mut cx, true);
    assert_eq!(held(&view), many - 1);
    assert_eq!(draws(&view), [1]);
    assert!(cx.has_text("hello"), "{:?}", cx.texts());
}

const TECH: u64 = 21;
const REVIEWER: u64 = 56;
const LEAD: u64 = 22;
const MINUTE: u64 = 60_000;
const DAY: u64 = 24 * 60;
const NOON_OF_A_DAY: u64 = 20_000 * 86_400_000 + 43_200_000;

pub(super) fn agent(number: u64, name: &str) -> identity::Account {
    identity::Account {
        control: identity::Control::Program {
            manager: 7,
            category: identity::Category::Agent,
            life: identity::Life::Active { keys: Vec::new() },
            script: None,
        },
        ..person(number, name)
    }
}

fn with_agents(cx: &mut TestAppContext) {
    let tech = agent(TECH, "tech");
    let reviewer = agent(REVIEWER, "reviewer");
    let lead = agent(LEAD, "lead");
    roster(cx, vec![person(7, "eddy"), tech, reviewer, lead]);
}

pub(super) fn said_to(seq: u64, author: u64, named: u64, text: &str) -> MsgRow {
    let mention = Span {
        text: format!("@{named}"),
        marks: vec![Mark::Mention(Principal::Account(named))],
    };
    let words = vec![mention, Span::plain(format!(" {text}"))];
    MsgRow {
        blocks: vec![Block::Paragraph(words)],
        ..row(seq, author, text)
    }
}

fn after_minutes(row: MsgRow, minutes: u64) -> MsgRow {
    MsgRow {
        time: NOON_OF_A_DAY + minutes * MINUTE,
        ..row
    }
}

fn an_agents_work() -> Vec<MsgRow> {
    vec![
        row(1, 7, "please look"),
        row(2, TECH, "it was the clock"),
        said_to(3, TECH, REVIEWER, "read this"),
        row(4, REVIEWER, "approved"),
        said_to(5, TECH, 7, "it is live"),
        said_to(6, TECH, REVIEWER, "thank you"),
    ]
}

pub(super) fn stands(view: &Entity<Conversation>) -> Vec<u64> {
    view.read(|chat| {
        let messages = chat.burst_projection(Pane::Timeline).messages;
        messages.iter().map(|message| message.seq).collect()
    })
}

fn says_its_author(view: &Entity<Conversation>, seq: u64) -> bool {
    view.read(|chat| {
        let messages = chat.burst_projection(Pane::Timeline).messages;
        let mut messages = messages.iter();
        messages.any(|message| message.seq == seq && message.show_author)
    })
}

#[test]
fn what_agents_say_to_one_another_is_one_line_and_what_is_said_to_a_person_stands_whole() {
    for touch in [false, true] {
        let (mut cx, view, _) = open_on(holding(an_agents_work()), with_agents);
        cx.simulate_touch(touch);
        framed(&mut cx, false);
        assert_eq!(stands(&view), [1, 2, 3, 4, 5, 6], "a room of its own");
        work_of(&mut cx, TECH);
        assert_eq!(stands(&view), [1, 2, 3, 5, 6]);
        assert!(cx.has_text("it was the clock"), "it answers eddy");
        assert!(
            cx.has_text("tech and reviewer · 2 messages"),
            "{:?}",
            cx.texts()
        );
        assert!(
            cx.has_text("tech and reviewer · 1 message"),
            "{:?}",
            cx.texts()
        );
        assert!(!cx.has_text("approved"));
        let how_it_came_out = "reviewer: approved";
        assert!(cx.has_text(how_it_came_out), "{:?}", cx.texts());
        assert!(says_its_author(&view, 5), "it stands under another's line");
        cx.simulate_click("chat-burst-m3-toggle");
        cx.run_until_parked();
        assert_eq!(stands(&view), [1, 2, 3, 4, 5, 6]);
        assert!(cx.has_text("approved"), "{:?}", cx.texts());
        assert!(!cx.has_text(how_it_came_out), "it stands whole under it");
        let is_talk = |id: &str| view.read(|chat| chat.is_among_agents(Pane::Timeline, id));
        assert!(is_talk("m3") && is_talk("m4"));
        assert!(!is_talk("m5"));
        cx.simulate_click("chat-burst-m3-toggle");
        cx.run_until_parked();
        assert!(!cx.has_text("approved"));
    }
}

#[test]
fn what_agents_say_over_days_is_one_line_that_says_the_day_it_ends_on() {
    let talk = vec![
        after_minutes(row(1, 7, "please look"), 0),
        after_minutes(said_to(2, TECH, REVIEWER, "read this"), 1),
        after_minutes(said_to(3, REVIEWER, TECH, "read"), DAY),
        after_minutes(said_to(4, TECH, REVIEWER, "thank you"), 2 * DAY),
        after_minutes(row(5, 7, "is it live?"), 2 * DAY + 1),
    ];
    let opens_a_day = |cx: &TestAppContext| -> Vec<u64> {
        let opens = |seq: &u64| cx.find(&format!("chat-day-m{seq}")).is_some();
        (1..=5).filter(opens).collect()
    };
    for touch in [false, true] {
        let (mut cx, view, _) = open_on(holding(talk.clone()), with_agents);
        cx.simulate_touch(touch);
        framed(&mut cx, true);
        assert_eq!(stands(&view), [1, 2, 5]);
        assert!(
            cx.has_text("tech and reviewer · 3 messages until 6 Oct"),
            "{:?}",
            cx.texts()
        );
        assert_eq!(
            opens_a_day(&cx),
            [1, 5],
            "what stands under it says its day"
        );
        cx.simulate_click("chat-burst-m2-toggle");
        cx.run_until_parked();
        assert_eq!(stands(&view), [1, 2, 3, 4, 5]);
        assert_eq!(opens_a_day(&cx), [1, 3, 4]);
    }
}

#[test]
fn what_a_program_told_on_another_day_is_a_run_of_its_own() {
    let told = [(1, 0), (2, 1), (3, DAY), (4, DAY + 1)];
    let told = told.map(|(seq, minutes)| after_minutes(row(seq, 9, "told"), minutes));
    let (mut cx, view, _) = open_on(holding(told.to_vec()), |cx| {
        let mut forge = person(9, "forge");
        forge.control = identity::Control::System {
            program: "forge".into(),
        };
        roster(cx, vec![person(7, "eddy"), forge]);
    });
    framed(&mut cx, false);
    assert_eq!(stands(&view), [1, 3]);
}

#[test]
fn a_run_longer_than_a_page_stays_as_it_was_pressed_as_new_code_takes_over_and_more_is_said() {
    let said = |seqs: std::ops::RangeInclusive<u64>| {
        seqs.map(|seq| said_to(seq, TECH, REVIEWER, "read this"))
    };
    let first_held = |view: &Entity<Conversation>| draws(view)[0];
    for presses in [1, 2] {
        let (mut cx, view, talk) = open_on(holding(said(1..=200).collect()), with_agents);
        framed(&mut cx, true);
        let first = first_held(&view);
        for _ in 0..presses {
            cx.simulate_click(&format!("chat-burst-m{first}-toggle"));
            cx.run_until_parked();
        }
        let is_unfolded = |view: &Entity<Conversation>| stands(view).len() > 1;
        assert_eq!(is_unfolded(&view), presses == 1);
        talk.rows.borrow_mut().extend(said(201..=210));
        let state = cx.snapshot().expect("the view hands its state over");
        let view = (cx.restore::<Conversation>(&state)).expect("new code takes the state");
        framed(&mut cx, true);
        assert_eq!(first_held(&view), first, "what is held stands");
        assert_eq!(is_unfolded(&view), presses == 1, "{presses} presses");
    }
}

#[test]
fn a_run_a_link_opened_stands_so_until_its_reader_leaves_the_room() {
    let run = "chat-burst-m3-toggle";
    let folded = [1, 2, 3, 5, 6];
    for presses in [0, 1, 2] {
        let (mut cx, view, _) = open_on(holding(an_agents_work()), with_agents);
        work_of(&mut cx, TECH);
        for _ in 0..presses {
            cx.simulate_click(run);
            cx.run_until_parked();
        }
        let left_it = stands(&view);
        assert_eq!(left_it != folded, presses == 1);
        let goes = |cx: &mut TestAppContext, to: &Address, seq| {
            let route = conversations::link::path(to, seq).join("/");
            cx.host().stream::<HostRoute>().send(route);
            cx.run_until_parked();
        };
        goes(&mut cx, &at(), Some(4));
        assert_eq!(stands(&view), [1, 2, 3, 4, 5, 6], "{presses} presses");
        let state = cx.snapshot().expect("the view hands its state over");
        let view = (cx.restore::<Conversation>(&state)).expect("new code takes the state");
        work_of(&mut cx, TECH);
        assert_eq!(stands(&view), [1, 2, 3, 4, 5, 6], "as new code takes over");
        goes(&mut cx, &Address::of(a_page()), None);
        goes(&mut cx, &at(), None);
        assert_eq!(stands(&view), left_it, "{presses} presses");
    }
}

#[test]
fn an_unfolded_message_of_agents_shows_two_lines_of_its_words_and_the_rest_when_asked() {
    let log = Block::Details {
        summary: vec![Span::plain("The whole log")],
        blocks: vec![Block::paragraph("line one")],
    };
    let mut rows = an_agents_work();
    rows[2].blocks.push(log.clone());
    rows[3].blocks = vec![log];
    for touch in [false, true] {
        let (mut cx, _view, _) = open_on(holding(rows.clone()), with_agents);
        cx.simulate_touch(touch);
        work_of(&mut cx, TECH);
        cx.simulate_click("chat-burst-m3-toggle");
        cx.run_until_parked();
        let logs = |cx: &TestAppContext| {
            let texts = cx.texts().into_iter();
            texts.filter(|text| text == "The whole log").count()
        };
        assert_eq!(logs(&cx), 1, "a message with no words stands whole");
        assert!(cx.find("chat-message-m4-fold-toggle").is_none());
        let is_open = |cx: &TestAppContext| cx.has_text("Show less");
        assert!(!is_open(&cx));
        cx.simulate_click("chat-message-m3-fold-toggle");
        cx.run_until_parked();
        assert!(is_open(&cx));
        assert_eq!(logs(&cx), 2, "{:?}", cx.texts());
        let state = cx.snapshot().expect("the view hands its state over");
        (cx.restore::<Conversation>(&state)).expect("new code takes the state");
        work_of(&mut cx, TECH);
        assert_eq!(logs(&cx), 2, "as new code takes over: {:?}", cx.texts());
        assert!(is_open(&cx), "{:?}", cx.texts());
        cx.simulate_click("chat-message-m3-fold-toggle");
        cx.run_until_parked();
        assert_eq!(logs(&cx), 1);
    }
}

#[test]
fn who_manages_an_agent_is_not_said_where_the_embedder_wants_the_words_alone() {
    for touch in [false, true] {
        let (mut cx, _view, _) = open_on(holding(an_agents_work()), with_agents);
        cx.simulate_touch(touch);
        framed(&mut cx, false);
        assert!(cx.find("chat-message-m2-badge").is_some());
        framed(&mut cx, true);
        assert!(cx.find("chat-message-m2-badge").is_none());
    }
}

#[test]
fn who_manages_an_agent_gives_way_to_the_time_where_a_pane_is_narrow() {
    let (mut cx, _view, _) = open_on(holding(an_agents_work()), with_agents);
    framed(&mut cx, false);
    let badge = cx.style("chat-message-m2-badge");
    assert_eq!(badge.min_size.width, Some(px(0.).into()));
    assert!(badge.text.text_overflow.is_some(), "it ends in an ellipsis");
}

fn stands_when_said(rows: Vec<MsgRow>) -> Vec<u64> {
    let (mut cx, view, _) = open_on(holding(rows), with_agents);
    work_of(&mut cx, LEAD);
    stands(&view)
}

#[test]
fn an_answer_to_a_person_that_names_nobody_stands_whole_whoever_its_author_asked_meanwhile() {
    let answered_after_a_hand_over = vec![
        row(1, 7, "is it live?"),
        said_to(2, TECH, REVIEWER, "read this"),
        said_to(3, REVIEWER, TECH, "approved"),
        row(4, TECH, "it is live"),
    ];
    assert_eq!(stands_when_said(answered_after_a_hand_over), [1, 2, 4]);
    let another_was_asked_by_name = vec![
        said_to(1, 7, REVIEWER, "is it sound?"),
        said_to(2, TECH, REVIEWER, "read this"),
        row(3, REVIEWER, "it is"),
        row(4, TECH, "merging"),
    ];
    assert_eq!(stands_when_said(another_was_asked_by_name), [1, 2, 3, 4]);
    let nobody_waits = vec![
        said_to(1, TECH, REVIEWER, "read this"),
        row(2, REVIEWER, "approved"),
        row(3, TECH, "what was built"),
    ];
    assert_eq!(stands_when_said(nobody_waits), [1]);
}

#[test]
fn an_answer_stands_whole_while_the_page_that_may_hold_its_question_is_not_read() {
    let many = 200;
    let after_these_words = |first: MsgRow| {
        let mut rows = vec![first];
        rows.extend((2..many).map(|seq| said_to(seq, REVIEWER, TECH, "read")));
        rows.push(row(many, TECH, "it is live"));
        let (mut cx, view, _) = open_on(holding(rows), with_agents);
        work_of(&mut cx, LEAD);
        let has_older = view.read(|chat| chat.room.as_ref().is_some_and(|room| room.has_older));
        assert!(has_older, "one page does not hold them all");
        stands(&view).contains(&many)
    };
    assert!(after_these_words(row(1, 7, "is it live?")));
    assert!(!after_these_words(said_to(1, TECH, REVIEWER, "read this")));
}

#[test]
fn a_message_someone_replied_to_stands_whole_with_its_thread() {
    let talk = holding(an_agents_work());
    talk.replies.borrow_mut().push(MsgRow {
        thread: Some(3),
        ..row(7, 7, "why?")
    });
    for touch in [false, true] {
        let (mut cx, view, _) = open_on(talk.clone(), with_agents);
        cx.simulate_touch(touch);
        let a_place_with_threads = conversations::link::path(&Address::of(a_page()), None);
        let route = a_place_with_threads.join("/");
        cx.host().stream::<HostRoute>().send(route);
        work_of(&mut cx, TECH);
        assert_eq!(stands(&view), [1, 2, 3, 4, 5, 6]);
        assert!(
            cx.has_text("tech and reviewer · 1 message"),
            "{:?}",
            cx.texts()
        );
        assert!(cx.has_text("1 reply"), "{:?}", cx.texts());
    }
}

#[test]
fn who_saw_the_line_has_read_what_agents_said_behind_it() {
    let (mut cx, _view, _) = open_on(holding(an_agents_work()), with_agents);
    work_of(&mut cx, TECH);
    appeared(&mut cx, 3);
    assert_eq!(read_to(&cx), [4]);
    appeared(&mut cx, 6);
    assert_eq!(read_to(&cx), [4, 6]);
}

fn with_rows(cx: &mut TestAppContext, rows: Vec<(&str, u64)>) {
    let said = |(words, minutes): (&str, u64)| Row {
        key: words.to_owned(),
        time: NOON_OF_A_DAY + minutes * MINUTE,
        actors: vec![TECH],
        pieces: vec![Piece::Said(words.to_owned())],
        ..Row::default()
    };
    let rows = Rows {
        items: rows.into_iter().map(said).collect(),
        ..Rows::default()
    };
    supplied(cx, rows);
}

pub(super) fn work_of(cx: &mut TestAppContext, account: u64) {
    let rows = Rows {
        told_by: Some(account),
        ..Rows::default()
    };
    supplied(cx, rows);
}

pub(super) fn supplied(cx: &mut TestAppContext, rows: Rows) {
    super::frame::rows_answered(cx, rows);
    let given = encode(&Given {
        said_alone: true,
        rows: Some(1),
        ..Given::default()
    });
    cx.host().stream::<FramingGiven>().send(Framing {
        given,
        ..Framing::default()
    });
    cx.run_until_parked();
}

#[test]
fn a_question_that_names_nobody_stands_whole_once_the_embedder_says_it_was_put_to_a_person() {
    let work = vec![
        row(1, TECH, "it was the clock"),
        row(2, TECH, "may it go live?"),
        row(3, TECH, "read this"),
        row(4, TECH, "what was built"),
    ];
    for (whose, stand_unasked, stand) in [
        (LEAD, vec![1], vec![1, 2, 3]),
        (TECH, vec![1, 2, 3, 4], vec![1, 2, 3, 4]),
    ] {
        let (mut cx, view, _) = open_on(holding(work.clone()), with_agents);
        work_of(&mut cx, whose);
        assert_eq!(
            stands(&view),
            stand_unasked,
            "whom each was put to is not said"
        );
        framed(&mut cx, true);
        let rows = Rows {
            said_to: vec![(2, 7), (3, REVIEWER)],
            told_by: Some(whose),
            ..Rows::default()
        };
        supplied(&mut cx, rows);
        assert_eq!(stands(&view), stand, "a line on each side");
        assert!(cx.has_text("may it go live?"), "{:?}", cx.texts());
        assert!(!cx.has_text("read this"), "it was put to an agent");
    }
}

#[test]
fn what_the_agent_whose_work_it_is_says_to_nobody_by_name_stands_and_what_others_tell_it_folds() {
    let work = || {
        vec![
            row(1, TECH, "it was the clock"),
            said_to(2, TECH, REVIEWER, "read this"),
            row(3, REVIEWER, "approved"),
            row(4, TECH, "what was built"),
        ]
    };
    for touch in [false, true] {
        let (mut cx, view, _) = open_on(holding(work()), with_agents);
        cx.simulate_touch(touch);
        work_of(&mut cx, TECH);
        assert_eq!(stands(&view), [1, 2, 4]);
        assert!(cx.has_text("what was built"), "{:?}", cx.texts());
        assert!(cx.has_text("reviewer: approved"), "{:?}", cx.texts());
        let label = cx.interactivity("chat-burst-m2-toggle").aria.label.clone();
        let label = label.map_or_else(String::new, |label| label.to_string());
        let heard = "tech and reviewer · 2 messages, reviewer: approved";
        assert_eq!(label, heard);
        cx.simulate_click("chat-burst-m2-toggle");
        cx.run_until_parked();
        assert_eq!(stands(&view), [1, 2, 3, 4]);
    }
    let a_persons = Some(7);
    for whose in [None, a_persons] {
        let (mut cx, view, _) = open_on(holding(work()), with_agents);
        let rows = Rows {
            told_by: whose,
            ..Rows::default()
        };
        supplied(&mut cx, rows);
        assert_eq!(stands(&view), [1, 2, 3, 4], "no agent there tells it");
        assert!(cx.has_text("approved"), "{:?}", cx.texts());
    }
}

#[test]
fn a_message_is_put_to_the_agent_it_opens_by_naming_and_not_to_one_named_after_its_words() {
    let ends_by_naming = |seq, author, words: &str, named: u64| MsgRow {
        blocks: parse_message(&format!("{words} <@{named}>")),
        ..row(seq, author, words)
    };
    let result = vec![
        said_to(1, TECH, REVIEWER, "read this"),
        ends_by_naming(2, TECH, "It is live. Thank you,", REVIEWER),
        said_to(3, REVIEWER, TECH, "gladly"),
    ];
    let of_its_own = |rows: Vec<MsgRow>| {
        let (mut cx, view, _) = open_on(holding(rows), with_agents);
        work_of(&mut cx, TECH);
        stands(&view)
    };
    assert_eq!(of_its_own(result), [1, 2, 3], "a line on each side");
    let both_named = vec![
        said_to(1, TECH, REVIEWER, "read this"),
        MsgRow {
            blocks: parse_message(&format!("<@{REVIEWER}> it is live, as <@7> asked")),
            ..row(2, TECH, "it is live")
        },
    ];
    assert_eq!(of_its_own(both_named), [1, 2], "a person is named in it");
    let by_another = vec![
        row(1, TECH, "it was the clock"),
        ends_by_naming(2, REVIEWER, "Approved,", TECH),
        row(3, REVIEWER, "and merged"),
        row(4, TECH, "it is live"),
    ];
    assert_eq!(of_its_own(by_another), [1, 2, 4], "what one tells it folds");
}

#[test]
fn words_the_embedder_supplies_stand_between_messages_and_part_what_stood_together() {
    let rows = vec![
        after_minutes(row(1, 7, "one"), 0),
        after_minutes(row(2, 7, "two"), 2),
        after_minutes(said_to(3, TECH, REVIEWER, "read this"), 3),
        after_minutes(said_to(4, REVIEWER, TECH, "approved"), 5),
    ];
    let (mut cx, view, _) = open_on(holding(rows), with_agents);
    framed(&mut cx, true);
    assert!(!says_its_author(&view, 2), "it goes on from the first");
    assert_eq!(stands(&view), [1, 2, 3]);
    with_rows(&mut cx, vec![("merging", 4), ("building", 1)]);
    assert!(cx.has_text("building"), "{:?}", cx.texts());
    assert!(says_its_author(&view, 2), "it is not tech's");
    assert_eq!(stands(&view), [1, 2, 3, 4], "a line on each side");
    let newest: Vec<bool> = view.read(|chat| {
        let rows = chat.hosted.rows.iter();
        rows.map(|row| chat.hosted.is_newest_said(row)).collect()
    });
    assert_eq!(newest, [true, false]);
}

fn supplied_as(key: &str, minutes: u64, written: &str) -> Row {
    let blocks = parse_message(written);
    Row {
        key: key.to_owned(),
        time: NOON_OF_A_DAY + minutes * MINUTE,
        actors: vec![TECH],
        pieces: vec![Piece::Said(conversations::plain_text(&blocks))],
        blocks,
        ..Row::default()
    }
}

fn pressed(cx: &mut TestAppContext, words: &str, at: usize) -> Option<String> {
    cx.simulate_rich_click(words, at);
    cx.run_until_parked();
    cx.host().visited(LinkPlace::Here).pop()
}

#[test]
fn words_the_embedder_supplies_are_drawn_and_pressed_as_a_messages_in_the_newest_and_older_ones() {
    const QUESTION: &str = "duck://testnet-0a1b2c3d/@ducktape-industries/task/7/147";
    const BARE: &str = "duck://testnet-0a1b2c3d/@ducktape-industries/pages/12";
    for touch in [false, true] {
        let (mut cx, view, _) = open_on(holding(vec![row(1, 7, "one")]), with_agents);
        cx.simulate_touch(touch);
        cx.update(&view, |chat, _, _| chat.host_draws_embeds = true);
        let items = vec![
            supplied_as(
                "now-9",
                9,
                &format!("**Asked** <@7> [this]({QUESTION}), `x`"),
            ),
            supplied_as("now-5", 5, &format!("- [this]({QUESTION})\n- {BARE}")),
        ];
        let rows = Rows {
            items,
            ..Rows::default()
        };
        supplied(&mut cx, rows);
        assert!(cx.has_text("Asked @eddy this, x"), "{:?}", cx.texts());
        let raw = |text: &String| text.contains("](") || text.contains("duck://");
        assert!(!cx.texts().iter().any(raw), "{:?}", cx.texts());
        let newest = "hosted-now-9-block-0";
        assert_eq!(pressed(&mut cx, newest, 1).as_deref(), Some(QUESTION));
        let person = pressed(&mut cx, newest, 0).expect("a mention opens its account");
        assert!(person.ends_with("identity/7"), "{person}");
        let older = "hosted-now-5-block-0";
        assert_eq!(pressed(&mut cx, older, 0).as_deref(), Some(QUESTION));
        let bare = "hosted-now-5-block-1";
        assert_eq!(pressed(&mut cx, bare, 0).as_deref(), Some(BARE));
        let labelled = view.read(|chat| chat.links_shown().labelled);
        assert_eq!(labelled, [BARE], "a link with words of its own keeps them");
        assert!(cx.find("hosted-now-9-block-0-embed-0").is_none());
        assert!(cx.find("hosted-now-5-block-0-embed-0").is_none());
    }
}

#[test]
fn a_link_in_a_supplied_messages_words_opens_alone_and_its_name_opens_where_it_was_said() {
    const SAID_AT: &str = "duck://testnet-0a1b2c3d/chat/lab/4";
    const NAMED: &str = "https://example.com/post";
    for touch in [false, true] {
        let (mut cx, _view, _) = open_on(holding(vec![row(1, 7, "one")]), with_agents);
        cx.simulate_touch(touch);
        let asked = Row {
            link: Some(SAID_AT.to_owned()),
            ..supplied_as("asked", 0, &format!("Read [the post]({NAMED})"))
        };
        let rows = Rows {
            items: vec![asked],
            ..Rows::default()
        };
        supplied(&mut cx, rows);
        let words = "hosted-asked-block-0";
        assert_eq!(pressed(&mut cx, words, 0).as_deref(), Some(NAMED));
        let opener = cx.node("hosted-asked-open");
        assert!(opener.children().is_empty(), "no words stand in it");
        let label = cx.interactivity("hosted-asked-open").aria.label.clone();
        let label = label.map_or_else(String::new, |label| label.to_string());
        assert!(label.starts_with("tech. Read the post"), "{label}");
        cx.simulate_click("hosted-asked-open");
        cx.run_until_parked();
        assert_eq!(
            cx.host().visited(LinkPlace::Here),
            [NAMED.to_owned(), SAID_AT.to_owned()]
        );
    }
}

#[test]
fn a_message_that_supplied_words_quote_is_read_and_drawn_in_its_own_words() {
    let quoted = conversations::link::path(&Address::of(a_page()), Some(2));
    let quoted: Vec<&str> = quoted.iter().map(String::as_str).collect();
    let quoted = ducklink::mint(&session().chain_id, conversations::PROGRAM, &quoted);
    let quoted = Span {
        text: "Quoted message".to_owned(),
        marks: vec![Mark::Link(quoted.expect("a message's link"))],
    };
    for touch in [false, true] {
        let (mut cx, _view, _) = open_on(holding(vec![row(1, 7, "one")]), with_agents);
        cx.simulate_touch(touch);
        let mut asked = supplied_as("asked", 0, "Please fix this");
        asked.blocks.insert(0, Block::Quote(vec![quoted.clone()]));
        let rows = Rows {
            items: vec![asked],
            ..Rows::default()
        };
        supplied(&mut cx, rows);
        let says = |words: &str| cx.texts().iter().any(|text| text.contains(words));
        assert!(says("looks right"), "{:?}", cx.texts());
        assert!(!says("Quoted message"), "{:?}", cx.texts());
    }
}

#[test]
fn a_day_is_said_once_over_whichever_row_opens_it() {
    let rows = vec![
        after_minutes(row(1, 7, "one"), 0),
        after_minutes(row(2, 7, "two"), DAY + 2),
    ];
    for touch in [false, true] {
        let (mut cx, _view, _) = open_on(holding(rows.clone()), with_agents);
        cx.simulate_touch(touch);
        framed(&mut cx, true);
        assert!(cx.find("chat-day-m2").is_some());
        with_rows(&mut cx, vec![("building", DAY + 1)]);
        assert!(cx.find("chat-day-hosted-building").is_some());
        assert!(cx.find("chat-day-m2").is_none());
    }
}
