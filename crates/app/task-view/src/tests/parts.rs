//! Each part of the view moves alone: a block draws the ages it moves and nothing else, an answer
//! lands on the task it was asked about, and what is refused says so where it was asked and is read
//! again once it can be.
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use view::methods::{BlobSection, Submit, Submitted};

use super::*;

const SECOND: u64 = 1_000;
const MINUTE: u64 = 60 * SECOND;
const AWAY: &str = "The node is away.";

pub(super) fn a_block_moved_it(cx: &mut TestAppContext) {
    cx.host().stand::<::task::Task>().moved();
    cx.run_until_parked();
}

fn sends_nothing(cx: &TestAppContext) -> bool {
    let frame = cx.last_frame();
    frame.root.is_none() && frame.patches.is_empty()
}

fn just_written(cx: &TestAppContext) {
    cx.host()
        .handle::<Asked<::task::Task>>(|query| match query {
            Query::NewestInStatus { status, .. } => {
                let mut rows = listed();
                for row in rows.iter_mut().filter(|row| row.id == 1111) {
                    row.updated = at(21, NOW - 2 * MINUTE);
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
    has(&cx, &["1h", "committing code"]);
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
    has(&cx, &["2m"]);
    cx.simulate_drawn(false);
    let renders = cx.renders();
    for minute in 1..=10 {
        head_at(&mut cx, NOW + minute * MINUTE);
        assert!(sends_nothing(&cx), "{minute}: {:?}", cx.last_frame());
    }
    assert_eq!(cx.renders(), renders);
    cx.simulate_drawn(true);
    assert_eq!(
        cx.renders(),
        renders + 1,
        "drawn once, in the tick it returns in"
    );
    has(&cx, &["12m"]);
}

#[test]
fn a_changed_age_draws_its_own_row_alone() {
    let mut cx = written_just_before(false);
    head_at(&mut cx, NOW + MINUTE);
    has(&cx, &["3m"]);
    assert_eq!(parts_drawn(&mut cx), ["ago"]);
}

fn at_1111_with_a_tool_in_hand(cx: &TestAppContext, does: Rc<Cell<&'static str>>) {
    cx.host()
        .handle::<Asked<agents_trait::Asked>>(move |query| match query {
            agents_trait::Query::Works { .. } => {
                Ok(agents_trait::Reply::Works(agents_trait::PageRows {
                    items: vec![Open::of(&at_1111())],
                    next: None,
                }))
            }
            agents_trait::Query::Unanswered { .. } => {
                Ok(agents_trait::Reply::Unanswered(Vec::new()))
            }
            agents_trait::Query::Turns { .. } => {
                let turn = agents_trait::TurnNow {
                    conversation: 41,
                    tools: 3,
                    latest: does.get().into(),
                    kind: None,
                    icon: Default::default(),
                    is_on_its_way: Default::default(),
                    computer: Default::default(),
                };
                Ok(agents_trait::Reply::Turns(vec![turn.into()]))
            }
            other => panic!("unexpected question of agents: {other:?}"),
        });
}

#[test]
fn a_step_of_an_agents_work_draws_the_one_row_it_is_at() {
    let mut cx = hosted(false);
    let does = Rc::new(Cell::new("committing code"));
    at_1111_with_a_tool_in_hand(&cx, does.clone());
    cx.open::<Tasks>();
    in_session(&mut cx, false);
    has(&cx, &["committing code"]);
    cx.drawn_until_parked();
    does.set("reading code");
    cx.host().stand::<agents_trait::Asked>().moved();
    let drawn: Vec<String> = cx.drawn_until_parked().into_iter().collect();
    has(&cx, &["reading code"]);
    assert_eq!(drawn, ["task-1111"], "{:?}", cx.memos_lowered_for());
}

#[test]
fn a_list_behind_its_task_on_a_phone_draws_nothing_and_comes_back_at_the_present() {
    let mut cx = written_just_before(true);
    cx.simulate_resize(390., 844.);
    route(&mut cx, "1188");
    let renders = cx.renders();
    head_at(&mut cx, NOW + 5 * MINUTE);
    assert_eq!(cx.renders(), renders, "no age of the list is on screen");
    route(&mut cx, "");
    has(&cx, &["7m"]);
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
    lacks(&cx, &["Op cards"]);
    assert_eq!(title(&cx).as_deref(), Some("T-1111"));
    refused.set(None);
    a_block_moved_it(&mut cx);
    assert!(shows_task(&cx));
    assert_eq!(title(&cx), named);
}

#[test]
fn a_reader_first_named_keeps_what_was_read_and_typed_before_they_were() {
    let mut cx = routed(false, "1111");
    cx.simulate_resize(1600., 900.);
    press(&mut cx, "tasks-find");
    cx.simulate_input("tasks-find-field", "cards");
    let heads = |cx: &TestAppContext| reads_of(cx, |query| matches!(query, Query::Task { .. }));
    let read = heads(&cx);
    seat_as(&mut cx, 15);
    assert_eq!(cx.field_text("tasks-find-field").as_deref(), Some("cards"));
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
            Query::FinishedBetween { .. } => Ok(Reply::FinishedAt(page(Vec::new()))),
            query => answer(query, false),
        }
    });
    cx.open::<Tasks>();
    in_session(&mut cx, false);
    cx.simulate_resize(1600., 900.);
    route(&mut cx, "1111");
    seat_as(&mut cx, 15);
    details(&mut cx);
    press(&mut cx, "task-rename-open");
    cx.simulate_input("task-rename", "Typed by orthory");
    titled.set("Op cards, as eddy reads it");
    seat_as(&mut cx, 18);
    assert_eq!(
        cx.field_text("task-rename"),
        None,
        "their words go with them"
    );
    assert!(shows_task(&cx), "the task open stays open");
    let titles = listed_rows(&cx);
    assert!(titles.len() >= 2, "{titles:?}");
    for title in titles {
        assert_eq!(title, "Op cards, as eddy reads it");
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
    cx.simulate_resize(1600., 900.);
    seat_as(&mut cx, 15);
    details(&mut cx);
    cx.host().never::<Submit<::task::Task>>();
    press(&mut cx, "task-rename-open");
    cx.simulate_input("task-rename", "Sent and refused");
    press(&mut cx, "task-rename-save");
    let again = cx.interactivity("task-rename-open");
    assert!(again.on_click.is_none(), "one at a time");
    route(&mut cx, "1188");
    press(&mut cx, "task-rename-open");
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

const CREW: &str = "acme/crew";

#[test]
fn a_linked_conversation_is_found_by_any_name_of_whoever_runs_agents_on_this_network_alone_and_read_by_page()
 {
    let link = |chain: &str, conversation| {
        working_view::work_link(chain, CREW, 21, conversation).expect("a conversation has a link")
    };
    let here = "example-0a1b2c3d";
    let by_its_former_name = link(here, 52).replace("@acme/crew", "crew");
    let links = [
        link(here, 51),
        by_its_former_name,
        link("elsewhere-00000000", 53),
    ];
    let mut cx = hosted(false);
    cx.host().fills(agents_trait::NAME, Some(CREW));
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
                program: CREW.to_owned(),
                code: abi::BlobId::Sha256([1; 32]),
                params: Vec::new(),
            }),
        })
    });
    cx.host().handle::<BlobSection>(|_| Ok(None));
    let asked: Rc<RefCell<Vec<Vec<u64>>>> = Rc::default();
    let asks = asked.clone();
    cx.host()
        .handle::<Asked<agents_trait::Asked>>(move |query| match query {
            agents_trait::Query::Works { .. } => {
                Ok(agents_trait::Reply::Works(page_of(Vec::new(), None)))
            }
            agents_trait::Query::Standing {
                of: Which::These(conversations),
                page,
            } => {
                asks.borrow_mut().push(conversations);
                let (read, next) = match page.after {
                    None => (51, Some(vec![1])),
                    Some(_) => (52, None),
                };
                let read = vec![Open::of(&session(read, 21))];
                Ok(agents_trait::Reply::Standing(page_of(read, next)))
            }
            agents_trait::Query::Standing { .. } => {
                Ok(agents_trait::Reply::Standing(page_of(Vec::new(), None)))
            }
            other => panic!("unexpected question of agents: {other:?}"),
        });
    cx.open::<Tasks>();
    in_session(&mut cx, false);
    cx.simulate_resize(1600., 900.);
    route(&mut cx, "1111");
    details(&mut cx);
    has(&cx, &["1+ sessions"]);
    press(&mut cx, "task-sessions");
    press(&mut cx, "more-sessions");
    has(&cx, &["2 sessions"]);
    for session in ["session-51", "session-52"] {
        assert!(cx.find(session).is_some(), "{session}");
    }
    assert!(cx.find("more-sessions").is_none());
    assert!((asked.borrow().iter()).all(|asked| *asked == [51, 52]));
}

fn page_of<T>(items: Vec<T>, next: Option<Vec<u8>>) -> agents_trait::PageRows<T> {
    agents_trait::PageRows { items, next }
}
