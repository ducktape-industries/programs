//! The opened task's head and its title, which opens the task separately where the task does
//! not fill the screen already, and it holds the way to the details. Under the title it says the task's NOW,
//! which nothing else of the opened task says.
use view::prelude::Role;
use view::testing::laid::laid_within;

use super::*;

const TITLE: &str = "Op cards";
const PHONE: (f32, f32) = (390., 844.);
const PANE: (f32, f32) = (700., 900.);

fn alone((width, height): (f32, f32), touch: bool) -> TestAppContext {
    let mut cx = routed(touch, "1111");
    cx.simulate_resize(width, height);
    cx.run_until_parked();
    assert!(cx.find("tasks-list").is_none(), "the task stands alone");
    cx
}

fn times_said(cx: &TestAppContext, words: &str) -> usize {
    fn visible(cx: &TestAppContext, node: &Node, words: &str) -> usize {
        let display = node.style().and_then(|style| cx.styles()[style].display);
        if display == Some(view::wire::gpui::Display::None) {
            return 0;
        }
        match node {
            Node::Text(text) => usize::from(text.content == words),
            Node::RichText { text, .. } => usize::from(text == words),
            _ => node.children().iter().map(|n| visible(cx, n, words)).sum(),
        }
    }
    visible(cx, cx.root(), words)
}

#[test]
fn an_opened_task_says_its_title_once_whatever_stands_beside_it() {
    for (size, touch) in [(PHONE, true), (PANE, false)] {
        let mut cx = alone(size, touch);
        assert_eq!(times_said(&cx, TITLE), 1, "{:?}", cx.texts());
        details(&mut cx);
        path_to(&cx, "task-head", true);
        assert_eq!(times_said(&cx, TITLE), usize::from(touch));
        if !touch {
            let tab = cx.host().requests::<HostTitle>().pop().unwrap();
            assert!(tab.ends_with(TITLE), "{tab}");
        }
    }
    for touch in [false, true] {
        let mut cx = picked_in_a_window(touch);
        seat_as(&mut cx, 15);
        let its_row_and_its_head = 2;
        assert_eq!(times_said(&cx, TITLE), its_row_and_its_head);
        details(&mut cx);
        assert!(cx.find("task-details-shut").is_some());
        assert_eq!(times_said(&cx, TITLE), its_row_and_its_head);
    }
}

#[test]
fn on_a_phone_the_details_name_the_task_in_full_even_as_someone_renames_it() {
    let mut cx = alone(PHONE, true);
    let seat = talk_seat(&cx, false);
    details(&mut cx);
    path_to(&cx, "task-details-name", false);
    assert!(holds(cx.node("task-details-lines"), "task-details-name"));
    let role = cx.interactivity("task-details-name").role;
    assert_eq!(role, Some(Role::Heading));
    reads_in_order(&cx, &["Details", TITLE, "Asked by"]);
    let title = "Write down how the onboarding mail works for people joining on a new phone";
    cx.host()
        .handle::<Asked<::task::Task>>(move |query| match query {
            Query::Task { task: 1111 } => {
                let task = row(1111, title, Status::Active, SAID_NOW, 90 * DAY);
                Ok(Reply::Task(Some(task)))
            }
            query => answer(query, false),
        });
    parts::a_block_moved_it(&mut cx);
    reads_in_order(&cx, &["Details", title, "Asked by"]);
    assert_eq!(times_said(&cx, TITLE), 0);
    assert_eq!(times_said(&cx, title), 1);
    let name = cx.node("task-details-name");
    assert!(view::testing::cut(name, cx.styles()).is_empty());
    press(&mut cx, "task-details-back");
    assert_eq!(talk_seat(&cx, false), seat);
    assert!(cx.find("task-details-name").is_none());
    assert_eq!(times_said(&cx, title), 1);
}

#[test]
fn what_the_task_says_now_stands_once_under_its_title_and_is_no_message() {
    for (size, touch) in [(PHONE, true), (PANE, false)] {
        let mut cx = alone(size, touch);
        reads_in_order(&cx, &[TITLE, SAID_NOW, "tech"]);
        assert!(holds(cx.node("task-head"), "task-now"));
        assert_eq!(times_said(&cx, SAID_NOW), 1, "{:?}", cx.texts());
        let newest = rows_asked(&mut cx, 1, None);
        let oldest = rows_asked(&mut cx, 2, newest.next);
        assert_eq!(oldest.reached, Some(0), "down to the first step");
        for row in newest.items.iter().chain(&oldest.items) {
            let says_it = format!("{row:?}").contains(SAID_NOW);
            assert!(!says_it, "{row:?}");
        }
    }
}

fn spoken_by(cx: &TestAppContext, accounts: &'static [u64]) {
    cx.host()
        .handle::<Asked<messaging_trait::Asked>>(move |query| match query {
            messaging_trait::Query::Speakers { .. } => Ok(speakers(accounts)),
            query => talk(query),
        });
}

fn wait_for_speakers(cx: &TestAppContext) {
    cx.host()
        .handle_or_hold::<Asked<messaging_trait::Asked>>(|query| match query {
            messaging_trait::Query::Speakers { .. } => None,
            query => Some(talk(query)),
        });
}

#[test]
fn the_first_title_has_its_last_width_and_now_comes_in_its_own_place() {
    let title = |cx: &TestAppContext| {
        let laid = laid_within(cx.node("task-page"), cx.styles(), PHONE);
        laid.place("task-title").unwrap()
    };
    let cases: [(&'static [u64], bool); 2] = [(&[], true), (&[15], false)];
    for (writers, open) in cases {
        let mut cx = opened_with(false, true);
        cx.simulate_resize(PHONE.0, PHONE.1);
        cx.run_until_parked();
        wait_for_speakers(&cx);
        cx.host()
            .handle_or_hold::<Asked<::task::Task>>(|query| match query {
                Query::Task { .. } => None,
                query => Some(answer(query, false)),
            });
        press(&mut cx, "task-1111");
        let first = title(&cx);
        cx.host()
            .handle::<Asked<::task::Task>>(|query| answer(query, false));
        cx.host().answer_held::<Asked<::task::Task>>();
        cx.run_until_parked();
        assert_eq!(title(&cx), first);
        assert!(cx.find("task-now").is_none());
        spoken_by(&cx, writers);
        cx.host().answer_held::<Asked<messaging_trait::Asked>>();
        cx.run_until_parked();
        assert_eq!(title(&cx), first);
        assert_eq!(cx.interactivity("task-summary").aria.expanded, Some(open));
        let part = if open {
            "task-summary-body"
        } else {
            "task-head"
        };
        assert!(holds(cx.node(part), "task-now"));
    }
}

#[test]
fn the_arrow_still_opens_now_before_the_speakers_come_or_if_the_read_fails() {
    for pressed in [false, true] {
        let mut cx = opened_with(false, false);
        wait_for_speakers(&cx);
        press(&mut cx, "task-1111");
        assert!(cx.find("task-now").is_none());
        if pressed {
            press(&mut cx, "task-summary");
            assert!(holds(cx.node("task-summary-body"), "task-now"));
        }
        cx.host()
            .handle::<Asked<messaging_trait::Asked>>(|query| match query {
                messaging_trait::Query::Speakers { .. } => Err(Error::new("unavailable", "Away")),
                query => talk(query),
            });
        cx.host().answer_held::<Asked<messaging_trait::Asked>>();
        cx.run_until_parked();
        assert_eq!(
            cx.interactivity("task-summary").aria.expanded,
            Some(pressed)
        );
        assert!(cx.find("task-now").is_some());
    }
}

#[test]
fn notices_and_the_owners_words_leave_now_open_until_the_reader_folds_it() {
    for touch in [false, true] {
        let mut cx = hosted(false);
        cx.host().handle::<Asked<identity_role::Contract>>(|query| {
            let mut faces: Vec<_> = PEOPLE
                .map(|(number, name)| {
                    identity_role::Known::from(identity_role::Profile {
                        number,
                        name: name.into(),
                        kind: identity_role::Kind::User,
                    })
                })
                .into();
            faces.push(identity_role::Known::from(identity_role::Profile {
                number: 80,
                name: "tasks".into(),
                kind: identity_role::Kind::System(::task::PROGRAM.into()),
            }));
            Ok(identity_role::mock::found(&faces, &query)
                .unwrap_or(identity_role::Reply::Account(None)))
        });
        cx.open::<Tasks>();
        in_session(&mut cx, touch);
        let open = |cx: &TestAppContext| cx.interactivity("task-summary").aria.expanded;
        for writers in [&[][..], &[80], &[21], &[21, 80]] {
            spoken_by(&cx, writers);
            route(&mut cx, "1111");
            assert_eq!(open(&cx), Some(true), "{writers:?}");
            assert!(holds(cx.node("task-summary-body"), "task-now"));
            spoken_by(&cx, &[15, 21, 80]);
            cx.host().stand::<messaging_trait::Asked>().moved();
            cx.run_until_parked();
            assert_eq!(open(&cx), Some(true));
            press(&mut cx, "task-summary");
            spoken_by(&cx, &[]);
            cx.host().stand::<messaging_trait::Asked>().moved();
            cx.run_until_parked();
            assert_eq!(open(&cx), Some(false));
            route(&mut cx, "1188");
            assert_eq!(open(&cx), Some(false));
        }
        spoken_by(&cx, &[15, 21, 80]);
        route(&mut cx, "1111");
        assert_eq!(open(&cx), Some(false));
    }
}

#[test]
fn a_task_that_says_nothing_now_has_its_turns_right_under_its_title() {
    let mut cx = alone(PHONE, true);
    route(&mut cx, "1188");
    assert!(shows_task(&cx));
    assert!(cx.find("task-now").is_none());
}

#[test]
fn what_the_task_says_now_is_pressed_as_the_markdown_it_is_written_in() {
    for (size, touch) in [(PHONE, true), (PANE, false)] {
        let mut cx = alone(size, touch);
        route(&mut cx, "1188");
        cx.host()
            .handle::<Asked<::task::Task>>(|query| match query {
                Query::Task { task: 1111 } => {
                    let now = format!("**Merged** in {CHANGE}");
                    let task = row(1111, TITLE, Status::Active, &now, 90 * DAY);
                    Ok(Reply::Task(Some(task)))
                }
                query => answer(query, false),
            });
        route(&mut cx, "1111");
        press(&mut cx, "task-summary");
        lacks(&cx, &["**Merged**", CHANGE]);
        cx.simulate_rich_click("task-now-words-0", 0);
        cx.run_until_parked();
        assert_eq!(cx.host().visited(LinkPlace::Here), [CHANGE]);
    }
}

#[test]
fn the_title_opens_the_task_separately_and_the_way_to_its_details_stands_over_it() {
    let mut cx = alone(PANE, false);
    assert!(holds(cx.node("task-head"), "task-details-open"));
    assert_eq!(cx.interactivity("task-title").role, Some(Role::Heading));
    assert_eq!(cx.interactivity("task-page-open").role, Some(Role::Button));
    press(&mut cx, "task-page-open");
    let opened = "duck://example-0a1b2c3d/@ducktape-industries/task/1111";
    assert_eq!(cx.host().visited(LinkPlace::Beside), [opened]);
}

#[test]
fn on_a_phone_which_the_task_fills_already_the_title_takes_no_press() {
    let cx = alone(PHONE, true);
    assert!(holds(cx.node("task-page-title"), "task-details-open"));
    assert_eq!(cx.interactivity("task-title").role, Some(Role::Heading));
    assert!(cx.find("task-page-open").is_none());
}

#[test]
fn a_long_head_opens_in_place_and_stays_open_through_a_new_now_and_details() {
    let title = "One short link opens a network, for members, new phones and newcomers";
    let now = "The server that finds networks gets its new file today at 10:40. Until then I try \
               its two new jobs, remembering networks and letting a new phone in, with the \
               settings they will really run with. After that the short links work.";
    let open = |cx: &TestAppContext| cx.interactivity("task-summary").aria.expanded;
    for (size, touch) in [(PHONE, true), ((390., 340.), true), ((500., 280.), false)] {
        let mut cx = alone(size, touch);
        route(&mut cx, "1188");
        cx.host()
            .handle::<Asked<::task::Task>>(move |query| match query {
                Query::Task { task: 1111 } => {
                    let task = row(1111, title, Status::Active, now, 90 * DAY);
                    Ok(Reply::Task(Some(task)))
                }
                query => answer(query, false),
            });
        route(&mut cx, "1111");
        let seat = talk_seat(&cx, false);
        assert_eq!(open(&cx), Some(false));
        assert_eq!(cx.cut().iter().any(|text| text == title), !touch);
        for words in [now, "tech", "Under way"] {
            assert!(cx.cut().iter().any(|text| text == words), "{words}");
        }
        press(&mut cx, "task-summary");
        assert_eq!(open(&cx), Some(true));
        assert_eq!(talk_seat(&cx, false), seat);
        has(&cx, &[title, now]);
        assert!(!cx.cut().iter().any(|text| text == title || text == now));
        cx.host()
            .handle::<Asked<::task::Task>>(|query| answer(query, false));
        parts::a_block_moved_it(&mut cx);
        has(&cx, &[SAID_NOW]);
        lacks(&cx, &[now]);
        details(&mut cx);
        assert_eq!(talk_seat(&cx, true), seat);
        press(&mut cx, "task-details-back");
        assert_eq!(open(&cx), Some(true));
        press(&mut cx, "task-summary");
        assert_eq!(open(&cx), Some(false));
        assert_eq!(talk_seat(&cx, false), seat);
        press(&mut cx, "task-summary");
        route(&mut cx, "1188");
        assert_eq!(open(&cx), Some(false));
        assert!(cx.find("task-now").is_none());
    }
}

#[test]
fn unfolding_a_page_of_text_scrolls_that_text_and_leaves_the_field_in_the_window() {
    let mut cx = alone(PHONE, true);
    route(&mut cx, "1188");
    cx.host()
        .handle::<Asked<::task::Task>>(|query| match query {
            Query::Task { task: 1111 } => {
                let now = "A new phone can join with one short link.\n\n".repeat(80);
                let task = row(1111, TITLE, Status::Active, &now, 90 * DAY);
                Ok(Reply::Task(Some(task)))
            }
            query => answer(query, false),
        });
    route(&mut cx, "1111");
    press(&mut cx, "task-summary");
    for size in [PHONE, (390., 340.), (390., 160.)] {
        cx.simulate_resize(size.0, size.1);
        cx.run_until_parked();
        let laid = laid_within(cx.node("task-page"), cx.styles(), size);
        let place = |id| laid.place(id).unwrap();
        let body = place("task-summary-body");
        let talk = place("task-talk-frame");
        assert!(place("task-summary").bottom <= body.top);
        assert!(place("task-now").height() > body.height(), "{body:?}");
        assert!(body.height() > 0.);
        assert!(body.bottom <= talk.top);
        assert!(talk.height() >= size.1 * 0.5, "{talk:?}");
        if size.1 >= 340. {
            assert!(talk.bottom <= size.1, "{talk:?}");
        }
    }
}

#[test]
fn the_touch_title_and_details_follow_the_list_in_and_out_of_the_window() {
    let mut cx = opened_with(false, true);
    cx.simulate_resize(PHONE.0, PHONE.1);
    press(&mut cx, "task-1111");
    for open in [false, true] {
        let header = "task-head";
        assert_eq!(cx.interactivity("task-summary").aria.expanded, Some(open));
        cx.simulate_resize(1600., 900.);
        cx.run_until_parked();
        assert!(cx.find("tasks-list").is_some());
        assert!(holds(cx.node(header), "task-details-open"));
        assert!(holds(cx.node(header), "task-page-open"));
        cx.simulate_resize(PHONE.0, PHONE.1);
        cx.run_until_parked();
        assert!(holds(cx.node("task-page-title"), "task-details-open"));
        assert!(!holds(cx.node(header), "task-details-open"));
        assert!(cx.find("task-page-open").is_none());
        press(&mut cx, "task-summary");
    }
}
