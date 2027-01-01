//! The task opened: its flow with the rows the task answers in it and none that says its NOW, its details
//! beside the flow or in its place with how it went and the record folded, and the route that lands on a
//! message of it.
use conversation::frame::{LANDED, Landed, Piece, THREAD_OPEN, ThreadOpened};
use view::wire::ListCommand;

use super::*;

const PHONE: (f32, f32) = (390., 844.);
const WINDOW: (f32, f32) = (1600., 900.);

fn shown(route: &str, (width, height): (f32, f32)) -> TestAppContext {
    let mut cx = routed((width, height) == PHONE, route);
    cx.simulate_resize(width, height);
    cx.run_until_parked();
    cx
}

fn in_a_window(route: &str) -> TestAppContext {
    shown(route, WINDOW)
}

fn on_a_phone(route: &str) -> TestAppContext {
    shown(route, PHONE)
}

fn keys(rows: &Rows) -> Vec<&str> {
    rows.items.iter().map(|row| row.key.as_str()).collect()
}

#[test]
fn an_opened_task_is_one_flow_under_whose_turn_it_is_and_no_number_or_record() {
    for size in [PHONE, WINDOW] {
        let cx = shown("1111", size);
        reads_in_order(&cx, &["Op cards", "tech", "Under way"]);
        assert_eq!(
            talk_given(&cx).at_the_end.unwrap().conversations,
            [41, 42, 43]
        );
        lacks(&cx, &["1111", "Number", "Asked by", "Agent record"]);
        let given = talk_given(&cx);
        assert!(given.latest && given.said_alone && !given.compose && !given.fold);
        assert!(given.rows.is_some(), "the task answers rows in it");
    }
}

#[test]
fn the_title_pressed_in_the_list_stands_while_the_task_is_read() {
    for (width, height) in [PHONE, WINDOW] {
        let mut cx = opened_with(false, (width, height) == PHONE);
        cx.simulate_resize(width, height);
        cx.run_until_parked();
        cx.host()
            .handle_or_hold::<Asked<::task::Task>>(|query| match query {
                Query::Task { .. } => None,
                query => Some(answer(query, false)),
            });
        press(&mut cx, "task-1111");
        assert!(shows_task(&cx), "{:?}", cx.texts());
        has(&cx, &["Op cards"]);
        assert!(cx.find("task-now").is_none(), "{:?}", cx.texts());
        cx.host()
            .handle::<Asked<::task::Task>>(|query| answer(query, false));
        cx.host().answer_held::<Asked<::task::Task>>();
        cx.run_until_parked();
        assert!(cx.find("task-now").is_some(), "{:?}", cx.texts());
    }
}

/// A card cuts off what it frames, so what opens over the conversation opens in its own place.
#[test]
fn unfolded_in_a_links_card_the_flow_is_told_that_it_stands_in_one() {
    use view::methods::{Framing, FramingGiven};
    let mut cx = in_a_window("1111");
    assert!(!talk_given(&cx).in_a_card);
    for inline in [true, false] {
        let given = view::Given {
            inline,
            ..Default::default()
        };
        cx.host().stream::<FramingGiven>().send(Framing {
            given: given.to_bytes(),
            ..Default::default()
        });
        cx.run_until_parked();
        assert_eq!(talk_given(&cx).in_a_card, inline);
    }
}

#[test]
fn the_flow_holds_no_review_and_no_now_and_begins_with_the_words_it_was_asked_in() {
    let mut cx = in_a_window("1111");
    let newest = rows_asked(&mut cx, 1, None);
    assert_eq!(newest.reached, Some(3), "it read the review");
    assert!(newest.items.is_empty(), "{:?}", newest.items);
    let oldest = rows_asked(&mut cx, 2, newest.next);
    assert_eq!(keys(&oldest), ["asked"]);
    let asked = &oldest.items[0];
    assert_eq!(asked.pieces, [Piece::Said(ASKED_FOR.into())]);
    let asking = messaging_trait::Block::paragraph(ASKED_FOR);
    assert_eq!(asked.blocks, [asking], "the message's own");
    assert_eq!(asked.actors, [15]);
    assert_eq!(oldest.time, Some(asked.time), "whole down to the asking");
    assert_eq!(oldest.next, None);
}

#[test]
fn the_brief_is_drawn_and_pressed_as_the_markdown_it_is_written_in() {
    for size in [PHONE, WINDOW] {
        let mut cx = shown("1188", size);
        cx.host()
            .handle::<Asked<::task::Task>>(|query| match query {
                Query::Brief { task: 1111 } => Ok(Reply::Brief(Some(BriefRow {
                    text: format!("**Every op** reads as [a card]({PAGE_LINK}), see {CHANGE}"),
                    at: at(15, 90 * DAY),
                }))),
                query => answer(query, false),
            });
        route(&mut cx, "1111");
        details(&mut cx);
        lacks(&cx, &["**Every op**", PAGE_LINK, CHANGE]);
        for (at, link) in [PAGE_LINK, CHANGE].into_iter().enumerate() {
            cx.simulate_rich_click("task-brief-words-0", at);
            cx.run_until_parked();
            assert_eq!(
                cx.host().visited(LinkPlace::Here).pop().as_deref(),
                Some(link)
            );
        }
    }
}

const WENT: [&str; 7] = [
    "The cards are up. Reading them on a phone.",
    "Drawing the cards.",
    "[The drawing](duck://example-0a1b2c3d/@ducktape-industries/pages/1796200001) is up.",
    "Reading how an op says what it does.",
    "Looking for who drew the first ones.",
    "Not started yet.",
    "Asked for.",
];

fn went(cx: &TestAppContext, is_away: bool) {
    cx.host()
        .handle::<Asked<::task::Task>>(move |query| match query {
            Query::Task { task: 1111 } => {
                let task = row(1111, "Op cards", Status::Active, WENT[0], 90 * DAY);
                Ok(Reply::Task(Some(task)))
            }
            Query::LinkSaid(_) if is_away => Err(Error::new("unavailable", "The node is away.")),
            Query::LinkSaid(asked) if asked.path == ["1111"] => {
                let from = asked.page.after.map_or(0, |after| usize::from(after[0]));
                let to = WENT
                    .len()
                    .min(from + asked.page.limit.unwrap_or(1) as usize);
                let lines = (from..to).map(|at| said_at(9 - at as u64, WENT[at], 91 * DAY));
                Ok(Reply::LinkSaid(PageResponse {
                    height: 140,
                    items: lines.collect(),
                    next: (to < WENT.len()).then(|| vec![to as u8]),
                }))
            }
            query => answer(query, false),
        });
}

#[test]
fn what_the_task_said_before_is_read_in_its_details_the_newest_first_and_never_in_the_flow() {
    for size in [PHONE, WINDOW] {
        let mut cx = shown("1188", size);
        went(&cx, false);
        route(&mut cx, "1111");
        lacks(&cx, &WENT[1..]);
        details(&mut cx);
        path_to(&cx, "task-now", size == PHONE);
        reads_in_order(&cx, &["How it went", WENT[1], WENT[3], WENT[4]]);
        assert!(cx.find("task-went-8-0").is_some());
        assert!(cx.find("task-went-9-0").is_none(), "it says that now");
        lacks(&cx, &[WENT[5]]);
        cx.simulate_rich_click("task-went-7-0", 0);
        cx.run_until_parked();
        assert_eq!(cx.host().visited(LinkPlace::Here), [PAGE_LINK]);
        press(&mut cx, "more-went");
        reads_in_order(&cx, &[WENT[4], WENT[5], WENT[6], "Agent record"]);
        assert!(cx.find("more-went").is_none());
    }
}

#[test]
fn how_a_task_went_says_why_it_was_not_read_and_nothing_where_it_said_one_thing() {
    let mut cx = in_a_window("1188");
    went(&cx, true);
    route(&mut cx, "1111");
    has(&cx, &[WENT[0]]);
    details(&mut cx);
    has(&cx, &["How it went", "The node is away."]);
    let mut cx = in_a_window("1111");
    details(&mut cx);
    lacks(&cx, &["How it went"]);
}

#[test]
fn neither_ownership_nor_a_wait_addresses_the_messages_in_the_flow() {
    let mut cx = in_a_window("1111");
    cx.host()
        .handle::<Asked<::task::Task>>(|query| match query {
            Query::NewestSteps { .. } => {
                let question = "duck://example-0a1b2c3d/@ducktape-industries/task/1111/41";
                let awaits = What::Awaits {
                    link: question.into(),
                    awaited: Some(18),
                };
                Ok(Reply::Steps(page(vec![step(3, awaits, 21, 92 * DAY)])))
            }
            query => answer(query, false),
        });
    let rows = rows_asked(&mut cx, 1, None);
    assert!(rows.said_to.is_empty());
    assert_eq!(rows.told_by, None);
}

#[test]
fn a_task_asked_for_nowhere_that_can_be_read_begins_with_who_opened_it() {
    let mut cx = in_a_window("1188");
    let rows = rows_asked(&mut cx, 1, None);
    assert_eq!(keys(&rows), ["asked"]);
    let opened = &rows.items[0];
    assert_eq!(opened.actors, [17]);
    assert_eq!(opened.pieces, [Piece::Text("opened this task".into())]);
}

#[test]
fn the_flow_asks_for_its_rows_again_as_the_task_takes_a_step_and_not_for_another_block() {
    let mut cx = in_a_window("1111");
    let rows = |cx: &TestAppContext| talk_given(cx).rows.expect("the task answers rows");
    let first = rows(&cx);
    parts::a_block_moved_it(&mut cx);
    assert_eq!(rows(&cx), first);
    cx.host()
        .handle::<Asked<::task::Task>>(|query| match query {
            Query::Task { task: 1111 } => {
                let mut task = row(1111, "Op cards", Status::Active, "", 90 * DAY);
                task.steps += 1;
                Ok(Reply::Task(Some(task)))
            }
            query => answer(query, false),
        });
    parts::a_block_moved_it(&mut cx);
    assert_eq!(rows(&cx), first + 1);
}

#[test]
fn the_flow_asks_for_its_rows_again_for_another_reader_of_the_same_task() {
    let mut cx = in_a_window("1111");
    seat_as(&mut cx, 7);
    let before = talk_given(&cx).rows.expect("the task answers rows");
    seat_as(&mut cx, 99);
    assert_eq!(talk_given(&cx).rows, Some(before + 1));
}

#[test]
fn rows_a_node_could_not_read_are_answered_as_unread_and_asked_again_once_it_can() {
    use std::cell::Cell;
    use std::rc::Rc;
    let mut cx = in_a_window("1111");
    let away = Rc::new(Cell::new(true));
    let is_away = away.clone();
    cx.host()
        .handle::<Asked<::task::Task>>(move |query| match query {
            Query::NewestSteps { .. } if is_away.get() => {
                Err(Error::new("unavailable", "The node is away."))
            }
            query => answer(query, false),
        });
    let asked = RowsAsk {
        since: None,
        after: None,
        limit: 20,
    };
    ask_for_rows(&mut cx, 1, &asked);
    assert!(answered(&cx, 1).is_empty());
    let before = talk_given(&cx).rows;
    away.set(false);
    parts::a_block_moved_it(&mut cx);
    assert_eq!(talk_given(&cx).rows, before.map(|rows| rows + 1));
}

#[test]
fn the_details_stand_beside_the_flow_where_there_is_room_and_else_in_its_place() {
    let mut cx = in_a_window("1111");
    let seat = talk_seat(&cx, false);
    details(&mut cx);
    has(&cx, &["Agent record"]);
    assert_eq!(talk_seat(&cx, false), seat);
    press(&mut cx, "task-details-shut");
    lacks(&cx, &["Agent record"]);
    assert_eq!(talk_seat(&cx, false), seat);
    let leaves: [fn(&mut TestAppContext); 2] = [
        |cx| press(cx, "task-details-back"),
        |cx| {
            cx.simulate_back();
            cx.run_until_parked();
        },
    ];
    for size in [PHONE, (500., 844.)] {
        let mut cx = shown("1111", size);
        let seat = talk_seat(&cx, false);
        for leave in leaves {
            details(&mut cx);
            has(&cx, &["Agent record"]);
            assert_eq!(talk_seat(&cx, true), seat);
            leave(&mut cx);
            lacks(&cx, &["Agent record"]);
            assert_eq!(talk_seat(&cx, false), seat);
        }
    }
}

#[test]
fn another_task_opens_at_its_flow_with_the_details_kept_where_they_stand_beside_it() {
    for (size, stand_beside) in [(PHONE, false), (WINDOW, true)] {
        let mut cx = shown("1111", size);
        details(&mut cx);
        route(&mut cx, "1188");
        assert!(embeds_the_talk(&cx));
        assert_eq!(cx.has_text("Agent record"), stand_beside);
    }
}

#[test]
fn the_details_say_who_how_and_which_number_and_hold_the_record_a_page_at_a_time() {
    let mut cx = in_a_window("1111");
    details(&mut cx);
    reads_in_order(
        &cx,
        &[
            "Asked by",
            "Who does it",
            "Status",
            "Opened",
            "Number",
            "1111",
        ],
    );
    let said = cx.texts();
    let status = said.iter().position(|text| text == "Status").unwrap();
    assert_eq!(said[status + 1], "Under way", "{said:?}");
    has(&cx, &["Brief", "Ops read as cards"]);
    let steps =
        |cx: &TestAppContext| reads_of(cx, |query| matches!(query, Query::NewestSteps { .. }));
    assert_eq!(steps(&cx), 0, "the record is read once it is asked for");
    press(&mut cx, "task-record");
    has(
        &cx,
        &[
            "tech noted",
            "Cards read their schema",
            "1 of 2 checks failed",
            "tests.toml#crates",
            "reviewer approved the code change",
        ],
    );
    lacks(&cx, &["chief opened the task"]);
    press(&mut cx, "more-record");
    has(&cx, &["chief opened the task", "tech said where it stands"]);
}

fn asked_of_the_details(cx: &TestAppContext) -> Vec<ListCommand> {
    let Node::List { commands, .. } = cx.node("task-details-lines") else {
        panic!("the details are a list");
    };
    commands.clone()
}

#[test]
fn a_record_opened_at_the_screens_end_brings_its_first_lines_into_sight() {
    let mut cx = on_a_phone("1111");
    details(&mut cx);
    cx.host()
        .handle_or_hold::<Asked<::task::Task>>(|query| match query {
            Query::NewestSteps { .. } => None,
            query => Some(answer(query, false)),
        });
    press(&mut cx, "task-record");
    cx.host()
        .handle::<Asked<::task::Task>>(|query| answer(query, false));
    cx.host().answer_held::<Asked<::task::Task>>();
    let mut asked = Vec::new();
    loop {
        let report = cx.tick(Vec::new());
        asked.extend(asked_of_the_details(&cx));
        if !report.busy && report.requests == 0 {
            break;
        }
    }
    has(&cx, &["tech noted"]);
    assert!(
        asked.contains(&ListCommand::ScrollToRevealItem(3)),
        "{asked:?}"
    );
}

#[test]
fn a_long_record_builds_the_lines_on_screen_alone() {
    const STEPS: u32 = 400;
    let mut cx = in_a_window("1111");
    cx.host()
        .handle::<Asked<::task::Task>>(|query| match query {
            Query::NewestSteps { task: 1111, .. } => {
                let notes = (0..STEPS).rev().map(|seq| {
                    let note = What::Note(format!("note {seq}"));
                    step(seq, note, 21, 90 * DAY + u64::from(seq) * HOUR)
                });
                Ok(Reply::Steps(page(notes.collect())))
            }
            query => answer(query, false),
        });
    details(&mut cx);
    press(&mut cx, "task-record");
    let drawn = |cx: &TestAppContext| cx.node("task-details-lines").children().len();
    has(&cx, &["note 399"]);
    assert!(drawn(&cx) < STEPS as usize / 4, "{}", drawn(&cx));
    cx.simulate_range("task-details-lines", 380..401);
    has(&cx, &["note 0"]);
    lacks(&cx, &["note 399"]);
}

#[test]
fn a_link_unfolds_what_it_links_in_place_and_opens_it_in_a_pane() {
    let mut cx = in_a_window("1111");
    details(&mut cx);
    assert!(cx.find("link-1").is_none(), "a link starts folded");
    press(&mut cx, "link-1-unfold");
    let Node::Embed {
        link, body: false, ..
    } = cx.node("link-1")
    else {
        panic!("the unfolded card holds no frame");
    };
    assert_eq!(link, PAGE_LINK, "the frame shows the linked page");
    press(&mut cx, "link-1-unfold");
    assert!(cx.find("link-1").is_none(), "pressed again, it folds");
    press(&mut cx, "link-1-open");
    assert_eq!(cx.host().visited(LinkPlace::Beside), [PAGE_LINK]);
}

#[test]
fn a_linked_task_opens_in_a_pane_and_unfolds_nothing() {
    let named = ["@ducktape-industries/task", "task"];
    let links = named.map(|program| format!("duck://{CHAIN}/{program}/1112"));
    let linked = links.clone();
    let mut cx = hosted(false);
    cx.host()
        .handle::<Asked<::task::Task>>(move |query| match query {
            Query::KindedLinks { task: 1111, .. } => {
                let linked = linked.iter().map(|link| (link.clone(), None));
                Ok(Reply::KindedLinks(page(linked.collect())))
            }
            query => answer(query, false),
        });
    cx.open::<Tasks>();
    in_session(&mut cx, false);
    cx.simulate_resize(1600., 900.);
    route(&mut cx, "1111");
    details(&mut cx);
    press(&mut cx, "task-links-others");
    for (index, link) in links.iter().enumerate() {
        let part = |part: &str| format!("link-{index}-{part}");
        assert!(cx.find(&part("unfold")).is_none(), "{link}");
        press(&mut cx, &part("open"));
    }
    assert_eq!(cx.host().visited(LinkPlace::Beside), links);
}

#[test]
fn code_changes_stand_in_one_line_that_opens_onto_each() {
    let mut cx = in_a_window("1111");
    details(&mut cx);
    has(&cx, &["2 code changes, none merged yet"]);
    assert!(cx.find("link-2-unfold").is_none());
    press(&mut cx, "task-links-changes");
    for card in ["link-2-unfold", "link-3-unfold"] {
        assert!(cx.find(card).is_some(), "{card}");
    }
    press(&mut cx, "task-links-changes");
    assert!(cx.find("link-2-unfold").is_none());
}

#[test]
fn the_record_of_the_agents_stays_folded_until_it_is_opened_and_a_session_opens_its_own() {
    for size in [PHONE, WINDOW] {
        let mut cx = task_with_standings(size);
        details(&mut cx);
        has(&cx, &["Agent record", "3 sessions, 1 working now"]);
        assert!(cx.find("session-41").is_none());
        press(&mut cx, "task-sessions");
        has(
            &cx,
            &[
                "Committing code",
                "Session 41",
                "Design boards",
                "Waiting on Forge · programs/change/1902",
                "Waiting on eddy",
            ],
        );
        assert!(!cx.texts().iter().any(|word| word.contains("tool 3")));
        press(&mut cx, "session-41");
        let opened =
            working_view::work_link(CHAIN, agents_trait::NAME, 21, 41).expect("a session's link");
        assert_eq!(cx.host().visited(LinkPlace::Beside), [opened]);
    }
}

fn handed_to_the_reviewer(cx: &mut TestAppContext) {
    cx.host()
        .handle::<Asked<::task::Task>>(|query| match query {
            Query::Task { task: 1111 } => {
                let mut handed = row(1111, "Op cards", Status::Active, "reviewing it", 90 * DAY);
                handed.owner = Some(56);
                Ok(Reply::Task(Some(handed)))
            }
            query => answer(query, false),
        });
    cx.host().stand::<::task::Task>().moved();
    cx.run_until_parked();
}

#[test]
fn a_task_handed_over_before_the_reader_flies_from_one_face_to_the_other_once() {
    for touch in [false, true] {
        let mut cx = routed(touch, "1111");
        cx.simulate_resize(1600., 900.);
        cx.run_until_parked();
        details(&mut cx);
        assert!(cx.find("flies").is_none(), "it is hers from the start");
        handed_to_the_reviewer(&mut cx);
        has(&cx, &["reviewer", "People"]);
        let flight = cx.interactivity("flies").motion.clone();
        let flight = flight.expect("the task flies across");
        assert!(flight.enter.is_some() && flight.repeat.is_none());
        for face in ["person-21", "person-56", "person-15"] {
            let _ = cx.style(face);
        }
        press(&mut cx, "task-details-shut");
        details(&mut cx);
        assert!(cx.find("flies").is_none(), "shown again, it stands still");
    }
}

#[test]
fn a_thread_the_conversation_asks_to_open_opens_below() {
    let mut cx = in_a_window("1111");
    cx.simulate_frame_ask("task-talk-frame", Some(3), THREAD_OPEN, Vec::new());
    cx.run_until_parked();
    let answers = cx.host().requests::<FrameAnswer>();
    let [answer] = answers.as_slice() else {
        panic!("{} answers", answers.len());
    };
    let opened = conversation::frame::decode::<ThreadOpened>(&answer.body);
    assert_eq!(opened, Some(ThreadOpened::Below));
}

fn held(cx: &TestAppContext, line: &str) -> (f32, f32, f32) {
    let hold = cx.hold(line).expect("the pane the line holds");
    (hold.size, hold.min, hold.max)
}

#[test]
fn the_list_beside_a_task_takes_the_width_it_is_dragged_to_within_its_bounds() {
    let side = view::design::width::SIDE as f32;
    let detail = view::design::width::DETAIL as f32;
    let mut cx = hosted(false);
    let tasks = cx.open::<Tasks>();
    in_session(&mut cx, false);
    cx.simulate_resize(1600., 900.);
    press(&mut cx, "task-1111");
    assert_eq!(held(&cx, "tasks-list-resize"), (560., side, 1600. - detail));
    cx.simulate_drag("tasks-list-resize", 40., 0.);
    tasks.read(|tasks| assert_eq!(tasks.list_w, 600.));
    assert_eq!(held(&cx, "tasks-list-resize"), (600., side, 1600. - detail));
    cx.simulate_drag("tasks-list-resize", 5000., 0.);
    tasks.read(|tasks| assert_eq!(tasks.list_w, 1600. - detail));
    cx.simulate_drag("tasks-list-resize", -5000., 0.);
    tasks.read(|tasks| {
        assert_eq!(
            tasks.list_w, side,
            "a drag past the edge stops at the least width"
        );
    });
}

#[test]
fn the_details_take_the_width_they_are_dragged_to_within_their_bounds() {
    let side = view::design::width::SIDE as f32;
    let detail = view::design::width::DETAIL as f32;
    let mut cx = in_a_window("1111");
    details(&mut cx);
    let most = 1600. - detail + 1.;
    assert_eq!(held(&cx, "task-details-resize"), (side, side, most));
    cx.simulate_drag("task-details-resize", -40., 0.);
    assert_eq!(held(&cx, "task-details-resize"), (side + 40., side, most));
    cx.simulate_drag("task-details-resize", 5000., 0.);
    assert_eq!(
        held(&cx, "task-details-resize"),
        (side, side, most),
        "a drag past the edge stops at the least width"
    );
}

#[test]
fn the_panes_keep_their_places_over_a_run_of_widths_with_nothing_drawn_again() {
    let detail = view::design::width::DETAIL as f32;
    let mut cx = picked_in_a_window(false);
    details(&mut cx);
    let seat = talk_seat(&cx, false);
    let renders = cx.renders();
    for width in 1400..1600 {
        cx.simulate_resize(width as f32, 900.);
    }
    assert_eq!(cx.renders(), renders);
    let (list, _, most) = held(&cx, "tasks-list-resize");
    assert_eq!((list, most), (1599. * 0.35, 1599. - detail));
    assert!(embeds_the_talk(&cx) && cx.find("task-details-resize").is_some());
    cx.simulate_resize(1000., 900.);
    assert!(cx.renders() > renders, "both no longer fit beside the list");
    has(&cx, &["Agent record"]);
    assert_eq!(talk_seat(&cx, true), seat);
    cx.simulate_resize(1600., 900.);
    assert_eq!(talk_seat(&cx, false), seat);
}

#[test]
fn a_snapshot_from_before_the_conversation_moved_restores_the_task_it_had_open() {
    #[derive(Default, Serialize, Deserialize)]
    struct Titled {
        title: String,
    }
    #[derive(Default, Serialize, Deserialize)]
    struct Before {
        opened: Option<u32>,
        task: Reread<Option<Titled>>,
        talk: bool,
    }
    impl View for Before {
        const NAME: &'static str = "Tasks";
        fn new(_: &mut Window, _: &mut Context<Self>) -> Self {
            Before {
                opened: Some(1111),
                talk: true,
                ..Before::default()
            }
        }
    }
    impl Render for Before {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
        }
    }
    let mut before = TestAppContext::new();
    before.open::<Before>();
    before.run_until_parked();
    let snapshot = before.snapshot().unwrap();
    let mut cx = hosted(false);
    let tasks = cx.restore::<Tasks>(&snapshot).unwrap();
    in_session(&mut cx, false);
    tasks.read(|tasks| assert_eq!(tasks.opened, Some(1111)));
    cx.simulate_resize(1600., 900.);
    assert!(shows_task(&cx), "the task it had open is drawn");
    assert!(cx.find("tasks-list").is_some());
}

#[test]
fn a_link_stands_alone_on_a_wide_screen_and_the_list_leads_back_to_browsing() {
    for touch in [false, true] {
        let mut cx = routed(touch, "1111");
        cx.simulate_resize(1000., 900.);
        assert!(cx.find("tasks-list").is_none());
        assert!(cx.find("tasks-list-resize").is_none());
        details(&mut cx);
        assert!(
            cx.find("task-details-resize").is_some(),
            "all the width is the task's"
        );
        assert!(embeds_the_talk(&cx));
        press(&mut cx, "task-details-shut");
        press(&mut cx, "task-page-list");
        assert_eq!(unseen::holds_the_keys(&cx), Some("tasks-list"));
        assert!(!shows_task(&cx));
        press(&mut cx, "task-1111");
        assert!(cx.find("tasks-list-resize").is_some());
        assert!(cx.find("task-page-list").is_none());
        let seat = talk_seat(&cx, false);
        let heads = |cx: &TestAppContext| reads_of(cx, |q| matches!(q, Query::Task { .. }));
        let read = heads(&cx);
        route(&mut cx, "1111");
        assert!(cx.find("tasks-list").is_none());
        assert_eq!(talk_seat(&cx, false), seat);
        assert_eq!(heads(&cx), read);
    }
}

#[test]
fn a_task_a_link_opens_reads_nothing_of_the_list_before_the_list_is_shown() {
    let of_the_list = |cx: &TestAppContext| {
        reads_of(cx, |query| {
            matches!(
                query,
                Query::AwaitedBy { .. }
                    | Query::Counts
                    | Query::FinishedBetween { .. }
                    | Query::NewestInStatus { .. }
            )
        })
    };
    for touch in [false, true] {
        let mut cx = hosted(false);
        let before = cx.host().stream::<view::methods::HostBefore>();
        let framing = cx.host().stream::<view::methods::FramingGiven>();
        cx.open::<Tasks>();
        // a pane a link opens has its route as it starts, before it is told what frames it
        cx.host().stream::<HostRoute>().send("1111".into());
        framing.send(view::methods::Framing::default());
        in_session(&mut cx, touch);
        before.send(true);
        cx.run_until_parked();
        assert!(shows_task(&cx));
        assert_eq!(of_the_list(&cx), 0);
        press(&mut cx, "task-page-list");
        assert!(cx.find("tasks-list").is_some());
        assert_eq!(unseen::holds_the_keys(&cx), Some("tasks-list"));
        let read = of_the_list(&cx);
        assert!(read > 0);
        route(&mut cx, "1111");
        assert!(cx.find("tasks-list").is_none());
        press(&mut cx, "task-page-list");
        assert_eq!(of_the_list(&cx), read, "what it read stands");
    }
}

#[test]
fn a_link_to_a_message_and_the_row_before_it_each_return_as_they_stood() {
    let mut cx = picked_in_a_window(false);
    route(&mut cx, "task:1111/620");
    assert!(talk_link(&cx).ends_with("/620"));
    assert!(cx.find("tasks-list").is_none());
    press(&mut cx, "task-page-back");
    assert_eq!(last_step(&cx), Some(view::methods::Navigation::Back));
    let returns = cx.host().stream::<view::methods::HostReturn>();
    returns.send(b"1111 1".to_vec());
    cx.run_until_parked();
    assert!(cx.find("tasks-list-resize").is_some());
    assert_eq!(talk_given(&cx).visit, 1);
    returns.send(b"1111 2".to_vec());
    cx.run_until_parked();
    assert!(cx.find("tasks-list").is_none());
    assert_eq!(talk_given(&cx).visit, 2);
    assert!(!talk_link(&cx).ends_with("/620"));
}

#[test]
fn a_link_stays_alone_as_history_arrives_and_after_a_restore() {
    let mut cx = hosted(false);
    let before = cx.host().stream::<view::methods::HostBefore>();
    cx.open::<Tasks>();
    in_session(&mut cx, false);
    cx.simulate_resize(1600., 900.);
    route(&mut cx, "1111");
    assert!(cx.find("tasks-list").is_none());
    for earlier in [false, true] {
        before.send(earlier);
        cx.run_until_parked();
        assert!(cx.find("tasks-list").is_none());
        assert_eq!(cx.find("task-page-list").is_some(), earlier);
    }
    let snapshot = cx.snapshot().unwrap();
    let mut cx = hosted(false);
    cx.restore::<Tasks>(&snapshot).unwrap();
    in_session(&mut cx, false);
    cx.simulate_resize(1600., 900.);
    assert!(shows_task(&cx));
    assert!(cx.find("tasks-list").is_none());
    press(&mut cx, "task-page-back");
    let back = view::methods::Navigation::Back;
    assert_eq!(last_step(&cx), Some(back), "Back is still the window's");
    assert!(cx.find("tasks-list").is_none());
    press(&mut cx, "task-page-list");
    assert!(cx.find("tasks-list").is_some());
}

#[test]
fn a_task_a_route_opened_is_named_to_the_host_and_left_by_the_window_s_back() {
    let mut cx = routed(false, "1111");
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    let named = view::methods::Navigation::Visit(b"1111 1".to_vec());
    assert_eq!(last_step(&cx), Some(named));
    assert_eq!(cx.back_handler(), None, "Back from it is the host's");
    cx.simulate_click("task-page-back");
    cx.run_until_parked();
    assert_eq!(last_step(&cx), Some(view::methods::Navigation::Back));
    assert!(shows_task(&cx), "the host takes Back");
    let returns = cx.host().stream::<view::methods::HostReturn>();
    returns.send(Vec::new());
    cx.run_until_parked();
    has(&cx, &["halo light proof"]);
    assert!(!shows_task(&cx), "the host's return leaves the task");
    let root = view::methods::Navigation::Replace(Vec::new());
    assert_eq!(last_step(&cx), Some(root));
}

#[test]
fn on_a_phone_a_task_a_link_opened_shows_the_way_to_the_list() {
    let mut cx = routed(false, "1111");
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    cx.simulate_click("task-page-list");
    cx.run_until_parked();
    assert!(!shows_task(&cx));
    let list = view::methods::Navigation::Replace(Vec::new());
    assert_eq!(last_step(&cx), Some(list), "in the task's place");
    cx.simulate_click("task-1111");
    cx.run_until_parked();
    assert!(shows_task(&cx));
    assert!(cx.find("task-page-list").is_none(), "Back leads there");
}

fn stands_in_its_title(cx: &TestAppContext, key: &str) -> bool {
    holds(cx.node("task-page-title"), key)
}

fn on_its_way_to_a_phone(cx: &mut TestAppContext) {
    cx.host()
        .handle_or_hold::<Asked<::task::Task>>(|query| match query {
            Query::Task { .. } => None,
            query => Some(answer(query, false)),
        });
    cx.open::<Tasks>();
    in_session(cx, true);
    cx.simulate_resize(PHONE.0, PHONE.1);
    route(cx, "1111");
    assert!(!shows_task(cx));
}

fn it_is_read(cx: &mut TestAppContext) {
    cx.host()
        .handle::<Asked<::task::Task>>(|query| answer(query, false));
    cx.host().answer_held::<Asked<::task::Task>>();
    cx.run_until_parked();
}

#[test]
fn on_a_phone_the_title_row_of_a_task_stands_from_the_first_and_loses_nothing_as_it_is_read() {
    let mut cx = hosted(false);
    let before = cx.host().stream::<view::methods::HostBefore>();
    on_its_way_to_a_phone(&mut cx);
    assert!(stands_in_its_title(&cx, "task-details-open"));
    let list = "task-page-list";
    assert!(!stands_in_its_title(&cx, list), "Back may lead there");
    it_is_read(&mut cx);
    assert!(shows_task(&cx));
    assert!(stands_in_its_title(&cx, "task-details-open"));
    for is_before in [true, false] {
        before.send(is_before);
        cx.run_until_parked();
        assert_eq!(stands_in_its_title(&cx, list), is_before);
    }
}

#[test]
fn details_asked_for_before_the_task_is_read_come_with_it() {
    let mut cx = hosted(false);
    on_its_way_to_a_phone(&mut cx);
    details(&mut cx);
    assert!(stands_in_its_title(&cx, "task-details-open"));
    it_is_read(&mut cx);
    has(&cx, &["Agent record"]);
    press(&mut cx, "task-details-back");
    assert!(shows_task(&cx));
}

#[test]
fn a_task_picked_from_the_list_pops_to_the_list_and_replaces_its_visit() {
    let mut cx = opened_with(false, false);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    cx.simulate_click("task-1111");
    cx.run_until_parked();
    let named = view::methods::Navigation::Visit(b"1111 1".to_vec());
    assert_eq!(last_step(&cx), Some(named));
    cx.simulate_back();
    cx.run_until_parked();
    let root = view::methods::Navigation::Replace(Vec::new());
    assert_eq!(last_step(&cx), Some(root));
}

#[test]
fn a_route_with_no_task_says_so() {
    let cx = routed(false, "999");
    has(&cx, &["No task 999."]);
    assert!(!embeds_the_talk(&cx));
}

#[test]
fn the_conversation_stays_drawn_from_one_task_to_the_next_and_back() {
    for size in [PHONE, WINDOW] {
        let mut cx = shown("1188", size);
        let first = talk_link(&cx);
        cx.host()
            .handle_or_hold::<Asked<::task::Task>>(|query| match query {
                Query::Task { .. } => None,
                query => Some(answer(query, false)),
            });
        let routes = cx.host().stream::<HostRoute>();
        routes.send("1111".into());
        cx.run_until_parked();
        assert!(!shows_task(&cx), "its head is still read");
        let next = talk_link(&cx);
        assert_ne!(next, first);
        cx.host()
            .handle::<Asked<::task::Task>>(|query| answer(query, false));
        cx.host().answer_held::<Asked<::task::Task>>();
        cx.run_until_parked();
        assert!(shows_task(&cx));
        assert_eq!(talk_link(&cx), next);
    }
}

#[test]
fn a_route_to_a_message_names_it_to_the_conversation_until_the_frame_takes_it() {
    let mut cx = routed(false, "1188");
    cx.simulate_resize(1600., 900.);
    cx.run_until_parked();
    let plain = talk_link(&cx);
    cx.host().stream::<HostRoute>().send("task:1188/620".into());
    cx.run_until_parked();
    let landing = talk_link(&cx);
    assert!(landing.ends_with("/620"), "{landing} names the message");
    cx.host().stream::<HostRoute>().send("1188".into());
    cx.run_until_parked();
    assert_eq!(talk_link(&cx), landing, "the task's own route keeps it");
    let at = messaging_trait::Address::in_thread(::task::resource(LONG_TASK), None);
    let landed = conversation::frame::encode(&Landed { at, seq: 620 });
    cx.simulate_frame_ask("task-talk-frame", None, LANDED, landed);
    cx.run_until_parked();
    assert_eq!(
        talk_link(&cx),
        plain,
        "taken, the link names the conversation alone"
    );
    cx.host().stream::<HostRoute>().send("task:1188/620".into());
    cx.run_until_parked();
    cx.host().stream::<HostRoute>().send("1111".into());
    cx.run_until_parked();
    assert!(
        !talk_link(&cx).ends_with("/620"),
        "another task opens where it stands"
    );
}

#[test]
fn a_route_to_a_message_lands_the_flow_on_it_and_one_to_a_notice_opens_it_at_its_newest() {
    let mut cx = on_a_phone("task:1111/620");
    assert!(talk_link(&cx).ends_with("/620"));
    route(&mut cx, "1188");
    route(&mut cx, "task:1111/621");
    assert!(
        !talk_link(&cx).ends_with("/621"),
        "the flow shows no notice to land on"
    );
    route(&mut cx, "task:1111/622");
    assert!(talk_link(&cx).ends_with("/622"), "one with words under it");
    details(&mut cx);
    assert!(talk_seat(&cx, true).1.ends_with("/622"));
    route(&mut cx, "task:1111/620");
    lacks(&cx, &["Agent record"]);
    assert!(
        talk_link(&cx).ends_with("/620"),
        "the details leave the flow its place"
    );
}

fn steps(cx: &TestAppContext) -> Vec<view::methods::Navigation> {
    cx.host().requests::<view::methods::HostNavigate>()
}

#[test]
fn a_link_from_a_task_is_one_visit_be_it_to_another_task_or_to_a_message_of_its_own() {
    use view::methods::Navigation::Visit;
    let mut cx = routed(false, "1188");
    cx.simulate_resize(1600., 900.);
    let follow = |cx: &mut TestAppContext, route: &str| {
        cx.host().stream::<HostRoute>().send(route.into());
        cx.run_until_parked();
    };
    follow(&mut cx, "task:1188/620");
    follow(&mut cx, "task:1188/620");
    follow(&mut cx, "1188");
    let two = [b"1188 1", b"1188 2"].map(|place| Visit(place.to_vec()));
    let mut named = steps(&cx);
    named.dedup();
    assert_eq!(named, two, "only the link into the task moved the reader");
    assert_eq!(talk_given(&cx).visit, 2);
    follow(&mut cx, "1111");
    assert_eq!(steps(&cx).last(), Some(&Visit(b"1111 3".to_vec())));
}

#[test]
fn under_a_finger_a_task_is_one_page_whatever_in_it_a_link_led_to_and_returned_to_as_it_was_left() {
    use view::methods::Navigation::{Replace, Visit};
    let mut cx = on_a_phone("1188");
    let of_the_link = steps(&cx).len();
    for link in ["task:1188/620", "1188"] {
        cx.host().stream::<HostRoute>().send(link.into());
        cx.run_until_parked();
    }
    let task = b"1188".to_vec();
    let named = steps(&cx);
    let mut of_the_task = named[of_the_link - 1..].iter();
    let is_one_page = of_the_task.all(|step| *step == Visit(task.clone()));
    assert!(is_one_page, "{named:?}");
    assert_eq!(talk_given(&cx).visit, 2);
    cx.host().stream::<HostRoute>().send("1111".into());
    cx.run_until_parked();
    assert_eq!(steps(&cx).last(), Some(&Visit(b"1111".to_vec())));
    let returns = cx.host().stream::<view::methods::HostReturn>();
    returns.send(task.clone());
    cx.run_until_parked();
    assert_eq!(steps(&cx).last(), Some(&Replace(task)));
    assert_eq!(talk_given(&cx).visit, 2, "where the reader stood in it");
}

#[test]
fn a_task_returned_to_tells_its_conversation_which_visit_it_is_and_lands_nowhere_again() {
    let mut cx = routed(false, "1188");
    cx.simulate_resize(1600., 900.);
    cx.run_until_parked();
    let plain = talk_link(&cx);
    cx.host().stream::<HostRoute>().send("task:1188/620".into());
    cx.run_until_parked();
    let returns = cx.host().stream::<view::methods::HostReturn>();
    returns.send(b"1188 1".to_vec());
    cx.run_until_parked();
    assert_eq!(talk_given(&cx).visit, 1);
    assert_eq!(talk_link(&cx), plain);
    returns.send(b"1188".to_vec());
    cx.run_until_parked();
    assert!(
        cx.find("task-talk-frame").is_some(),
        "a place named before visits were numbered"
    );
}

#[test]
fn the_host_asking_a_routes_item_hears_its_task() {
    let mut cx = routed(false, "");
    let asks = cx.host().stream::<view::methods::WatchItemAsks>();
    for (ask, route) in [(1, "1169"), (2, "task:1169/620"), (3, "")] {
        let route = route.to_owned();
        asks.send(view::methods::ItemAsk { ask, route });
    }
    cx.run_until_parked();
    let items: Vec<(u64, String)> = (cx.host().requests::<view::methods::AnswerItem>())
        .into_iter()
        .map(|answer| (answer.ask, answer.item))
        .collect();
    let expected = [(1, "1169"), (2, "1169"), (3, "")].map(|(ask, item)| (ask, item.to_owned()));
    assert_eq!(items, expected);
}

fn task_with_standings((width, height): (f32, f32)) -> TestAppContext {
    let mut cx = hosted(false);
    with_standings(&cx);
    cx.open::<Tasks>();
    in_session(&mut cx, (width, height) == PHONE);
    cx.simulate_resize(width, height);
    route(&mut cx, "1111");
    cx
}

#[test]
fn the_record_tells_the_tasks_wait_and_never_calls_a_finished_or_unbound_session_stopped() {
    for size in [PHONE, WINDOW] {
        let mut cx = task_with_standings(size);
        let here = crate::task_link(CHAIN, 1111).unwrap();
        agents_are_at(&cx, move || Agents {
            linked: [12507, 42, 43].map(|id| (here.clone(), id)).to_vec(),
            works: vec![
                session_for(3524, 12507, 21),
                session_for(1105, 42, 56),
                Work {
                    held_for: None,
                    ..session(43, 17)
                },
            ],
            ..Agents::default()
        });
        cx.host().stand::<agents_trait::Asked>().moved();
        cx.run_until_parked();
        details(&mut cx);
        press(&mut cx, "task-sessions");
        has(
            &cx,
            &[
                "Session 12507",
                "Waiting on reviewer",
                "Session 42",
                "Session 43",
            ],
        );
        lacks(&cx, &["Resting", "Stopped"]);
    }
}

#[test]
fn a_session_with_a_booking_names_it_and_one_without_work_or_a_wait_says_stopped() {
    for size in [PHONE, WINDOW] {
        let mut cx = task_with_standings(size);
        let here = crate::task_link(CHAIN, 1111).unwrap();
        agents_are_at(&cx, move || Agents {
            linked: vec![(here.clone(), 41), (here.clone(), 42)],
            works: vec![
                session(41, 21),
                Work {
                    waits_on: Some(On::Words("2026-12-31 23:15 UTC".into())),
                    booked_for: abi::open::Later(Some(1_798_758_900_000)),
                    ..session(42, 56)
                },
            ],
            ..Agents::default()
        });
        cx.host().stand::<agents_trait::Asked>().moved();
        cx.run_until_parked();
        details(&mut cx);
        press(&mut cx, "task-sessions");
        cx.simulate_offset(540);
        cx.run_until_parked();
        has(&cx, &["Stopped", "Waiting until 1 Jan 2027 8:15 AM"]);
        lacks(&cx, &["Waiting on 2026-12-31 23:15 UTC"]);
    }
}
