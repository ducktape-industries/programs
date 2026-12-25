//! Each part of the view moves alone: a block draws the ages it moves and nothing else, an answer
//! lands on the task it was asked about, and what is refused says so where it was asked and is read
//! again once it can be.
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use view::methods::{BlobSection, Submit, Submitted};

use super::*;

const SECOND: u64 = 1_000;
const AWAY: &str = "The node is away.";

pub(super) fn route(cx: &mut TestAppContext, to: &str) {
    cx.host().stream::<HostRoute>().send(to.into());
    cx.run_until_parked();
}

pub(super) fn press(cx: &mut TestAppContext, id: &str) {
    cx.simulate_click(id);
    cx.run_until_parked();
}

pub(super) fn a_block_moved_it(cx: &mut TestAppContext) {
    cx.host().stand::<::task::Task>().moved();
    cx.run_until_parked();
}

fn sends_nothing(cx: &TestAppContext) -> bool {
    let frame = cx.last_frame();
    frame.root.is_none() && frame.patches.is_empty()
}

/// Task 1111 was written to ten seconds before the newest head, so its age moves every second.
fn just_written(cx: &TestAppContext) {
    cx.host()
        .handle::<Asked<::task::Task>>(|query| match query {
            Query::NewestInStatus { status, .. } => {
                let mut rows = listed();
                for row in rows.iter_mut().filter(|row| row.id == 1111) {
                    row.updated = at(21, NOW - 10 * SECOND);
                }
                Ok(in_status(rows, status))
            }
            query => answer(query, false),
        });
}

fn written_just_before(touch: bool) -> TestAppContext {
    let mut cx = hosted(false);
    just_written(&cx);
    cx.open::<Tasks>();
    in_session(&mut cx, touch);
    cx
}

#[test]
fn a_task_open_and_at_rest_sends_nothing_for_blocks_that_move_no_shown_word() {
    let mut cx = routed(false, "1111");
    cx.simulate_resize(1600., 900.);
    cx.run_until_parked();
    has(&cx, &["1h", "committing code · tool 3"]);
    let renders = cx.renders();
    for second in 1..=10 {
        head_at(&mut cx, NOW + second * SECOND);
        assert!(sends_nothing(&cx), "{second}: {:?}", cx.last_frame());
    }
    assert_eq!(cx.renders(), renders);
}

#[test]
fn a_pane_the_host_does_not_draw_sends_nothing_and_shows_the_present_as_it_comes_back() {
    let mut cx = written_just_before(false);
    cx.simulate_resize(1600., 900.);
    route(&mut cx, "1111");
    has(&cx, &["10s"]);
    cx.simulate_drawn(false);
    let renders = cx.renders();
    for second in 1..=10 {
        head_at(&mut cx, NOW + second * SECOND);
        assert!(sends_nothing(&cx), "{second}: {:?}", cx.last_frame());
    }
    assert_eq!(cx.renders(), renders);
    cx.simulate_drawn(true);
    assert_eq!(
        cx.renders(),
        renders + 1,
        "drawn once, in the tick it returns in"
    );
    has(&cx, &["20s"]);
}

#[test]
fn a_changed_age_draws_its_own_row_and_moves_no_bar() {
    let mut cx = written_just_before(false);
    let bars =
        |cx: &TestAppContext| ["bar-1111", "bar-1112"].map(|bar| format!("{:?}", cx.style(bar)));
    let before = bars(&cx);
    head_at(&mut cx, NOW + SECOND);
    has(&cx, &["11s"]);
    assert_eq!(parts_drawn(&mut cx), ["task-1111"]);
    assert_eq!(bars(&cx), before, "a second is far less than a pixel");
}

#[test]
fn a_list_behind_its_task_on_a_phone_draws_nothing_and_comes_back_at_the_present() {
    let mut cx = written_just_before(true);
    cx.simulate_resize(390., 844.);
    route(&mut cx, "1188");
    let renders = cx.renders();
    head_at(&mut cx, NOW + 5 * SECOND);
    assert_eq!(cx.renders(), renders, "no age of the list is on screen");
    route(&mut cx, "");
    has(&cx, &["15s"]);
}

fn asks_for_rows(cx: &mut TestAppContext, ask: u64) {
    let body = conversations::frame::encode(&RowsAsk {
        since: None,
        after: None,
        limit: 20,
    });
    cx.simulate_frame_ask("task-talk-frame", Some(ask), ROWS, body);
    cx.run_until_parked();
}

fn reads_as_rows(cx: &TestAppContext, ask: u64) -> bool {
    conversations::frame::decode::<Rows>(&answered(cx, ask)).is_some()
}

#[test]
fn steps_that_could_not_be_read_are_told_as_unread_and_asked_for_again_once_they_can() {
    let mut cx = routed(false, "1111");
    let away = Rc::new(Cell::new(true));
    let is_away = away.clone();
    cx.host()
        .handle::<Asked<::task::Task>>(move |query| match query {
            Query::NewestSteps { .. } if is_away.get() => Err(Error::new("unavailable", AWAY)),
            query => answer(query, false),
        });
    let given = given_rows(&cx);
    asks_for_rows(&mut cx, 1);
    assert!(
        !reads_as_rows(&cx, 1),
        "no steps read is not the same as no older step"
    );
    assert_eq!(given_rows(&cx), given);
    away.set(false);
    a_block_moved_it(&mut cx);
    assert_ne!(given_rows(&cx), given, "the conversation asks again");
    assert!(!rows_asked(&mut cx, 2, None).items.is_empty());
}

#[test]
fn steps_still_being_read_as_another_task_opens_never_land_in_its_conversation() {
    let mut cx = routed(false, "1111");
    cx.host().never::<Asked<::task::Task>>();
    asks_for_rows(&mut cx, 1);
    assert!(cx.host().requests::<FrameAnswer>().is_empty());
    route(&mut cx, "1188");
    assert!(
        !reads_as_rows(&cx, 1),
        "the ask is let go, not left waiting"
    );
    cx.host()
        .handle::<Asked<::task::Task>>(|query| answer(query, false));
    cx.host().answer_held::<Asked<::task::Task>>();
    cx.run_until_parked();
    let answers = cx.host().requests::<FrameAnswer>();
    assert_eq!(answers.len(), 1, "the late page has nowhere to land");
    assert_eq!(rows_asked(&mut cx, 2, None), Rows::default());
}

#[test]
fn a_task_kept_from_the_reader_leaves_the_screen_and_its_window_and_a_node_away_takes_nothing() {
    let mut cx = hosted(false);
    let refused: Rc<Cell<Option<&str>>> = Rc::default();
    let refuses = refused.clone();
    cx.host()
        .handle::<Asked<::task::Task>>(move |query| match (query, refuses.get()) {
            (Query::Task { task: 1111 }, Some(code)) => Err(Error::new(code, AWAY)),
            (Query::NewestInStatus { status, .. }, Some("unauthorized")) => {
                let mut rows = listed();
                rows.retain(|row| row.id != 1111);
                Ok(in_status(rows, status))
            }
            (query, _) => answer(query, false),
        });
    cx.open::<Tasks>();
    in_session(&mut cx, false);
    cx.simulate_resize(1600., 900.);
    route(&mut cx, "1111");
    let title = |cx: &TestAppContext| cx.host().requests::<HostTitle>().pop();
    let named = title(&cx);
    refused.set(Some("unavailable"));
    a_block_moved_it(&mut cx);
    assert!(shows_task(&cx), "it stays as it was last read");
    assert_eq!(title(&cx), named);
    refused.set(Some("unauthorized"));
    a_block_moved_it(&mut cx);
    assert!(!shows_task(&cx));
    lacks(&cx, &["T-1111 · Op cards"]);
    assert_eq!(title(&cx).as_deref(), Some("T-1111"));
    refused.set(None);
    a_block_moved_it(&mut cx);
    assert!(shows_task(&cx));
    assert_eq!(title(&cx), named);
}

fn seated(cx: &mut TestAppContext, account: u64) {
    cx.host().stream::<HostSession>().send(Session {
        chain_id: "example#0a1b2c3d".into(),
        account: Some(account),
        ..Session::default()
    });
    cx.run_until_parked();
}

#[test]
fn a_reader_first_named_keeps_what_was_read_and_typed_before_they_were() {
    let mut cx = routed(false, "1111");
    cx.simulate_resize(1600., 900.);
    press(&mut cx, "task-rename-start");
    cx.simulate_input("task-rename", "Typed early");
    let heads = |cx: &TestAppContext| {
        let asked = cx.host().requests::<Asked<::task::Task>>();
        let heads = asked
            .iter()
            .filter(|query| matches!(query, Query::Task { .. }));
        heads.count()
    };
    let read = heads(&cx);
    seated(&mut cx, 15);
    assert_eq!(cx.field_text("task-rename").as_deref(), Some("Typed early"));
    assert_eq!(heads(&cx), read, "nobody else is here");
}

#[test]
fn another_reader_is_shown_nothing_read_for_the_one_before() {
    let mut cx = hosted(false);
    let titled = Rc::new(Cell::new("Op cards"));
    let reads = titled.clone();
    cx.host().handle::<Asked<::task::Task>>(move |query| {
        let row = || row(1111, reads.get(), Status::Active, "", 90 * DAY);
        match query {
            Query::Task { task: 1111 } => Ok(Reply::Task(Some(row()))),
            Query::NewestInStatus { status, .. } => Ok(in_status(vec![row()], status)),
            query => answer(query, false),
        }
    });
    cx.open::<Tasks>();
    in_session(&mut cx, false);
    cx.simulate_resize(1600., 900.);
    route(&mut cx, "1111");
    seated(&mut cx, 15);
    press(&mut cx, "task-rename-start");
    cx.simulate_input("task-rename", "Typed by orthory");
    titled.set("Op cards, as eddy reads it");
    seated(&mut cx, 18);
    assert_eq!(
        cx.field_text("task-rename"),
        None,
        "their words go with them"
    );
    assert!(shows_task(&cx), "the task open stays open");
    let titles = listed_rows(&cx);
    assert!(titles.len() >= 2, "{titles:?}");
    for title in titles {
        assert_eq!(title, "T-1111 · Op cards, as eddy reads it");
    }
}

#[test]
fn a_task_that_could_not_be_read_is_read_again_where_it_says_so() {
    let mut cx = hosted(false);
    let away = Rc::new(Cell::new(true));
    let is_away = away.clone();
    cx.host()
        .handle::<Asked<::task::Task>>(move |query| match query {
            Query::Task { .. } if is_away.get() => Err(Error::new("unavailable", AWAY)),
            query => answer(query, false),
        });
    cx.open::<Tasks>();
    in_session(&mut cx, false);
    route(&mut cx, "1111");
    has(&cx, &[AWAY]);
    away.set(false);
    press(&mut cx, "task-retry");
    assert!(shows_task(&cx));
    lacks(&cx, &[AWAY]);
}

#[test]
fn a_rename_refused_after_another_task_opened_waits_under_its_own_title() {
    const WHY: &str = "only its owner retitles it";
    let says_why =
        |cx: &TestAppContext| (cx.texts().iter()).any(|text| text.to_lowercase().contains(WHY));
    let mut cx = routed(false, "1111");
    cx.host().never::<Submit<::task::Task>>();
    press(&mut cx, "task-rename-start");
    cx.simulate_input("task-rename", "Sent and refused");
    press(&mut cx, "task-rename-save");
    press(&mut cx, "task-rename-start");
    assert!(cx.find("task-rename").is_none(), "one at a time");
    route(&mut cx, "1188");
    press(&mut cx, "task-rename-start");
    cx.simulate_input("task-rename", "Still being typed");
    cx.host().handle::<Submit<::task::Task>>(|_| {
        Ok(Submitted::Refused {
            frame: [0; 32],
            until: 9,
            refusal: Error::new("unauthorized", WHY),
        })
    });
    cx.host().answer_held::<Submit<::task::Task>>();
    cx.run_until_parked();
    let typed = |cx: &TestAppContext| cx.field_text("task-rename");
    assert_eq!(typed(&cx).as_deref(), Some("Still being typed"));
    assert!(!says_why(&cx), "it is not this task's: {:?}", cx.texts());
    route(&mut cx, "1111");
    assert_eq!(typed(&cx).as_deref(), Some("Sent and refused"));
    assert!(says_why(&cx), "{:?}", cx.texts());
    route(&mut cx, "1188");
    assert_eq!(typed(&cx), None, "a draft never sent goes with its task");
}

#[test]
fn a_linked_conversation_is_found_by_any_name_of_harness_on_this_network_alone_and_read_by_page() {
    let link = |chain: &str, conversation| {
        working_view::work_link(chain, 21, conversation).expect("a conversation has a link")
    };
    let here = "example-0a1b2c3d";
    let by_its_former_name = link(here, 52).replace("@ducktape-industries/harness", "harness");
    let links = [
        link(here, 51),
        by_its_former_name,
        link("elsewhere-00000000", 53),
    ];
    let mut cx = hosted(false);
    cx.host()
        .handle::<Asked<::task::Task>>(move |query| match query {
            Query::KindedLinks { task: 1111, .. } => {
                let links = links.iter().map(|link| (link.clone(), None));
                Ok(Reply::KindedLinks(page(links.collect())))
            }
            query => answer(query, false),
        });
    cx.host().handle::<Asked<programs_contract::Contract>>(|_| {
        Ok(programs_contract::Reply::Program {
            height: 1,
            entry: Some(programs_contract::Entry {
                program: harness::PROGRAM.to_owned(),
                code: harness::BlobId::Sha256([1; 32]),
                params: Vec::new(),
            }),
        })
    });
    cx.host().handle::<BlobSection>(|_| Ok(None));
    let asked: Rc<RefCell<Vec<Vec<u64>>>> = Rc::default();
    let asks = asked.clone();
    cx.host()
        .handle::<Asked<harness::Harness>>(move |query| match query {
            harness::Query::BoundHere { .. } => {
                Ok(harness::Reply::BoundHere(page_of(Vec::new(), None)))
            }
            harness::Query::StandingOf {
                conversations,
                page,
            } => {
                asks.borrow_mut().push(conversations);
                let (read, next) = match page.after {
                    None => (51, Some(vec![1])),
                    Some(_) => (52, None),
                };
                let read = session(read, 21, harness::Asking::Idle);
                Ok(harness::Reply::BoundHere(page_of(vec![read], next)))
            }
            other => panic!("unexpected harness query: {other:?}"),
        });
    cx.open::<Tasks>();
    in_session(&mut cx, false);
    cx.simulate_resize(1600., 900.);
    route(&mut cx, "1111");
    has(&cx, &["tech · conversation 51"]);
    press(&mut cx, "more-sessions");
    has(&cx, &["tech · conversation 51", "tech · conversation 52"]);
    assert!(cx.find("more-sessions").is_none());
    assert!((asked.borrow().iter()).all(|asked| *asked == [51, 52]));
}

fn page_of<T>(items: Vec<T>, next: Option<Vec<u8>>) -> harness::PageResponse<T> {
    harness::PageResponse {
        height: 1,
        items,
        next,
    }
}
