//! The list: what is under way and who is at it, what waits and what is not started, what was finished
//! in the last day, the older ones folded at its end, its search, and a row opening its task.
use view::methods::{BlobGet, StoreList};
use view::{StyleRefinement, Styled};

use super::*;

fn turns_active(cx: &mut TestAppContext) {
    cx.host()
        .handle::<Asked<::task::Task>>(|query| match query {
            Query::NewestInStatus { status, .. } => {
                let mut rows = listed();
                rows[0].status = Status::Active;
                Ok(in_status(rows, status))
            }
            query => answer(query, false),
        });
    cx.host().stand::<::task::Task>().moved();
    cx.run_until_parked();
}

pub(super) fn comes_in(cx: &TestAppContext, row: &str) -> bool {
    let motion = cx.interactivity(row).motion.as_ref();
    let motion = motion.unwrap_or_else(|| panic!("{row} moves where it stands"));
    assert!(motion.moves.is_some(), "{row} slides to a new place");
    assert!(motion.repeat.is_none(), "{row} comes to rest");
    motion.enter.is_some()
}

fn holds_picture(node: &Node) -> bool {
    matches!(node, Node::Image { fallback: true, .. }) || node.children().iter().any(holds_picture)
}

#[test]
fn the_list_says_how_many_stand_at_each_status_and_folds_the_older_ones_at_its_end() {
    let cx = opened_with(false, false);
    has(
        &cx,
        &[
            "1 under way",
            "1 not started",
            "1 finished",
            "in the last 24 hours",
            "All finished",
            "1,180",
            "Cancelled",
            "41",
            "reading the schema",
            "1h",
        ],
    );
    assert_eq!(
        listed_rows(&cx),
        ["Op cards", "halo light proof", "Design boards"]
    );
    assert_eq!(status_reads(&cx, Status::Done), 0);
    assert_eq!(status_reads(&cx, Status::Cancelled), 0);
}

#[test]
fn a_fold_keeps_its_counts_and_search_goes_inside_without_opening_it() {
    for (touch, width, now) in [
        (false, 1600., "1 being worked on now"),
        (false, 390., "1 now"),
        (true, 320., "1 being worked on now"),
    ] {
        let mut cx = opened_with(false, touch);
        cx.simulate_resize(width, 844.);
        cx.run_until_parked();
        press(&mut cx, "section-active");
        has(&cx, &["1 under way", now]);
        assert_eq!(listed_rows(&cx), ["halo light proof", "Design boards"]);
        press(&mut cx, "tasks-find");
        cx.simulate_input("tasks-find-field", "1111");
        cx.run_until_parked();
        assert_eq!(listed_rows(&cx), ["Op cards"]);
        press(&mut cx, "tasks-find");
        assert_eq!(listed_rows(&cx), ["halo light proof", "Design boards"]);
        agents_are_at(&cx, Agents::default);
        cx.host().stand::<agents_trait::Asked>().moved();
        cx.run_until_parked();
        has(&cx, &["1 under way"]);
        lacks(&cx, &[now, "Op cards"]);
    }
}

#[test]
fn folding_the_selected_row_away_leaves_its_task_open_and_the_selection_in_place() {
    let mut cx = picked_in_a_window(false);
    press(&mut cx, "section-active");
    assert!(shows_task(&cx));
    assert!(cx.find("task-1111").is_none());
    press(&mut cx, "section-active");
    assert_eq!(cx.interactivity("task-1111").aria.selected, Some(true));
}

#[test]
fn a_reader_gets_their_own_folds_back_when_they_open_tasks_again() {
    let again = |before: &TestAppContext| {
        let mut cx = hosted(false);
        cx.host().share_store(&before.host());
        cx.open::<Tasks>();
        in_session(&mut cx, false);
        seat_as(&mut cx, 15);
        cx
    };
    let mut cx = opened_with(false, false);
    seat_as(&mut cx, 15);
    press(&mut cx, "section-active");
    press(&mut cx, "section-todo");
    let mut cx = again(&cx);
    assert_eq!(listed_rows(&cx), ["Design boards"]);
    press(&mut cx, "section-active");
    let mut cx = again(&cx);
    assert_eq!(listed_rows(&cx), ["Op cards", "Design boards"]);
    let other = hosted(false);
    cx.host().share_store(&other.host());
    seat_as(&mut cx, 18);
    assert_eq!(listed_rows(&cx).len(), 3);
}

#[test]
fn the_first_unlock_reads_its_folds_and_a_slow_read_leaves_a_later_press_alone() {
    let mut cx = opened_with(false, false);
    press(&mut cx, "section-todo");
    cx.host().never::<StoreList>();
    cx.host().stream::<HostSession>().send(Session {
        chain_id: "example#0a1b2c3d".into(),
        signer: "ab".into(),
        ..Session::default()
    });
    cx.run_until_parked();
    assert_eq!(listed_rows(&cx).len(), 3);
    press(&mut cx, "section-active");
    press(&mut cx, "section-active");
    cx.host()
        .handle::<StoreList>(|prefix| Ok(vec![format!("{prefix}active"), format!("{prefix}todo")]));
    cx.host().answer_held::<StoreList>();
    cx.run_until_parked();
    assert_eq!(listed_rows(&cx), ["Op cards", "Design boards"]);
}

#[test]
fn a_now_is_read_in_the_list_and_the_record_without_the_signs_it_is_written_with() {
    const WRITTEN: &str = "**The export button** stands in `Details`";
    let mut cx = opened_with(false, false);
    cx.host()
        .handle::<Asked<::task::Task>>(|query| match query {
            Query::NewestInStatus { status, .. } => {
                let written = |row: TaskRow| TaskRow {
                    now: WRITTEN.into(),
                    ..row
                };
                let rows = listed().into_iter().map(written);
                Ok(in_status(rows.collect(), status))
            }
            Query::NewestSteps { .. } => {
                let now = step(1, What::Now(WRITTEN.into()), 21, 90 * DAY);
                Ok(Reply::Steps(page(vec![now])))
            }
            query => answer(query, false),
        });
    cx.host().stand::<::task::Task>().moved();
    cx.run_until_parked();
    let read = ["The export button stands in Details"];
    has(&cx, &read);
    cx.simulate_resize(390., 844.);
    route(&mut cx, "1111");
    details(&mut cx);
    lacks(&cx, &read);
    press(&mut cx, "task-record");
    has(&cx, &read);
}

#[test]
fn a_rule_stands_between_two_sections_and_none_under_the_pages_head() {
    let cx = opened_with(false, false);
    let rule = |section: &str| cx.style(section).border_widths.top;
    let none = StyleRefinement::default().border_t_0().border_widths.top;
    let drawn = StyleRefinement::default().border_t_1().border_widths.top;
    assert_eq!(rule("section-active"), none);
    assert_eq!(rule("section-todo"), drawn);
}

#[test]
fn older_sections_expand_with_their_rows_and_not_with_a_page_of_empty_space() {
    for section in ["done", "cancelled"] {
        let mut cx = opened_with(false, false);
        let head = format!("section-{section}");
        let state = format!("line-state-{section}");
        cx.host()
            .handle_or_hold::<Asked<::task::Task>>(|query| match query {
                Query::NewestInStatus { .. } => None,
                query => Some(answer(query, false)),
            });
        press(&mut cx, &head);
        assert!(cx.find(&state).is_none());
        assert!(cx.find("section-cancelled").is_some());
        assert!(cx.interactivity(&head).aria.busy);
        assert_eq!(cx.interactivity(&head).aria.expanded, Some(false));
        press(&mut cx, &head);
        assert!(!cx.interactivity(&head).aria.busy);
        press(&mut cx, &head);
        assert!(cx.interactivity(&head).aria.busy);
        cx.host()
            .handle::<Asked<::task::Task>>(|query| answer(query, false));
        cx.host().answer_held::<Asked<::task::Task>>();
        cx.run_until_parked();
        assert!(!cx.interactivity(&head).aria.busy);
        assert_eq!(cx.interactivity(&head).aria.expanded, Some(true));
        assert_eq!(cx.find(&state).is_some(), section == "cancelled");
        assert_eq!(cx.find("older-1105").is_some(), section == "done");
    }
}

#[test]
fn a_line_at_the_lists_end_opens_onto_every_older_task_and_stays_open() {
    let mut cx = opened_with(false, false);
    press(&mut cx, "section-done");
    assert_eq!(status_reads(&cx, Status::Done), 1);
    assert!(cx.find("older-1105").is_some());
    let snapshot = cx.snapshot().unwrap();
    let mut restored = hosted(false);
    restored.restore::<Tasks>(&snapshot).unwrap();
    in_session(&mut restored, false);
    assert!(restored.find("older-1105").is_some());
    press(&mut restored, "section-done");
    assert!(restored.find("older-1105").is_none());
}

#[test]
fn a_task_someone_is_at_says_so_where_there_is_room_and_is_counted() {
    for (width, counted) in [(1600., "1 being worked on now"), (390., "1 now")] {
        let mut cx = opened_with(false, false);
        cx.simulate_resize(width, 900.);
        cx.run_until_parked();
        has(&cx, &[counted]);
        let says = cx.has_text("committing code");
        assert_eq!(says, width > 1000., "{:?}", cx.texts());
    }
}

#[test]
fn a_hand_on_an_hour_tells_what_was_finished_in_it_and_asks_nothing() {
    let mut cx = opened_with(false, true);
    let asked = reads_of(&cx, |_| true);
    let over = |cx: &mut TestAppContext, hour: usize| {
        cx.simulate_click(&format!("finished-hour-{hour}"));
        cx.run_until_parked();
    };
    over(&mut cx, 20);
    has(&cx, &["Design boards"]);
    over(&mut cx, 5);
    lacks(&cx, &["Design boards"]);
    over(&mut cx, 5);
    has(&cx, &["Design boards"]);
    assert_eq!(reads_of(&cx, |_| true), asked);
}

#[test]
fn a_task_is_found_by_its_number_and_the_list_comes_back_as_the_search_closes() {
    let mut cx = opened_with(false, false);
    press(&mut cx, "tasks-find");
    let Some(Node::Field { placeholder, .. }) = cx.find("tasks-find-field") else {
        panic!("a field to type in");
    };
    assert_eq!(placeholder, "Number, title or words");
    has(&cx, &["Op cards"]);
    cx.simulate_input("tasks-find-field", "1105");
    cx.run_until_parked();
    assert_eq!(listed_rows(&cx), ["Design boards"]);
    cx.simulate_input("tasks-find-field", "no such words");
    cx.run_until_parked();
    has(&cx, &["No task holds these words."]);
    press(&mut cx, "tasks-find");
    assert_eq!(listed_rows(&cx).len(), 3);
}

#[test]
fn a_page_that_holds_no_task_is_not_the_end_of_a_search_nor_of_a_section() {
    let mut cx = opened_with(false, false);
    cx.host()
        .handle::<Asked<::task::Task>>(|query| match &query {
            Query::Search { page, .. } | Query::NewestInStatus { page, .. }
                if page.after.is_none() =>
            {
                Ok(Reply::Tasks(PageResponse {
                    height: 1,
                    items: Vec::new(),
                    next: Some(vec![1]),
                }))
            }
            _ => answer(query, false),
        });
    parts::a_block_moved_it(&mut cx);
    assert_eq!(listed_rows(&cx).len(), 3);
    press(&mut cx, "tasks-find");
    cx.simulate_input("tasks-find-field", "1105");
    cx.run_until_parked();
    assert_eq!(listed_rows(&cx), ["Design boards"]);
}

fn holds_searches(cx: &TestAppContext) {
    cx.host()
        .handle_or_hold::<Asked<::task::Task>>(|query| match query {
            Query::Search { .. } => None,
            query => Some(answer(query, false)),
        });
}

#[test]
fn that_no_task_holds_the_words_stays_said_while_the_next_are_looked_for() {
    let mut cx = opened_with(false, false);
    press(&mut cx, "tasks-find");
    cx.simulate_input("tasks-find-field", "no such");
    cx.run_until_parked();
    holds_searches(&cx);
    for typed in ["no such w", "no such words"] {
        cx.simulate_input("tasks-find-field", typed);
        cx.run_until_parked();
        has(&cx, &["No task holds these words."]);
    }
}

#[test]
fn what_was_found_stands_while_the_next_words_are_looked_for() {
    let mut cx = opened_with(false, false);
    press(&mut cx, "tasks-find");
    cx.simulate_input("tasks-find-field", "1105");
    cx.run_until_parked();
    holds_searches(&cx);
    cx.simulate_input("tasks-find-field", "no such words");
    cx.run_until_parked();
    assert_eq!(listed_rows(&cx), ["Design boards"]);
    cx.host()
        .handle::<Asked<::task::Task>>(|query| answer(query, false));
    cx.host().answer_held::<Asked<::task::Task>>();
    cx.run_until_parked();
    has(&cx, &["No task holds these words."]);
}

#[test]
fn a_row_wears_the_picture_of_who_does_it_and_it_is_read_once() {
    let mut cx = hosted(false);
    pictured(&cx, Some(abi::BlobId::Sha256([21; 32])));
    cx.host()
        .handle::<BlobGet>(|_| Ok(Some(b"\x89PNG\r\n\x1a\nface".to_vec())));
    cx.open::<Tasks>();
    in_session(&mut cx, false);
    for row in ["task-1111", "task-1112"] {
        assert!(holds_picture(cx.node(row)), "{row}: {:?}", cx.texts());
    }
    assert_eq!(cx.host().requests::<BlobGet>().len(), 1);
}

#[test]
fn a_row_keeps_its_owners_face_while_the_picture_of_what_they_are_at_is_decoded() {
    fn stands(node: &Node) -> Vec<(u64, Option<u64>)> {
        match node {
            Node::Image {
                hash,
                loading,
                state_children,
                ..
            } => {
                let first = |node: &Node| stands(node)[0].0;
                vec![(*hash, loading.then(|| first(&state_children[0])))]
            }
            _ => node.children().iter().flat_map(stands).collect(),
        }
    }
    let shown_at = |touch, looks: &[identity_role::Look]| {
        let mut cx = hosted(false);
        let picture = |byte| abi::BlobId::Sha256([byte; 32]);
        let looks = (2..).zip(looks).map(|(byte, look)| identity_role::Shown {
            look: *look,
            picture: picture(byte),
        });
        wearing(&cx, Some(picture(1)), &looks.collect::<Vec<_>>());
        cx.host().handle::<BlobGet>(|id| {
            let named = [b"\x89PNG\r\n\x1a\n".as_slice(), id.as_bytes()];
            Ok(Some(named.concat()))
        });
        cx.open::<Tasks>();
        in_session(&mut cx, touch);
        stands(cx.node("task-1111"))
    };
    for touch in [false, true] {
        let [(avatar, None)] = shown_at(touch, &[])[..] else {
            panic!("the owner's picture, touch {touch}");
        };
        let at_work = shown_at(touch, &[identity_role::Look::Working]);
        let [(working, stands)] = at_work[..] else {
            panic!("one picture, touch {touch}: {at_work:?}");
        };
        assert_ne!(working, avatar, "touch {touch}");
        assert_eq!(stands, Some(avatar), "touch {touch}");
    }
}

#[test]
fn a_task_created_while_the_list_is_open_is_listed_once() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    let mut cx = TestAppContext::new();
    named(&cx);
    sessions_of_1111(&cx);
    talked_in(&cx);
    let created = Arc::new(AtomicBool::new(false));
    let seen = created.clone();
    cx.host()
        .handle::<Asked<::task::Task>>(move |query| match query {
            Query::NewestInStatus {
                status: Status::Todo,
                ..
            } if seen.load(Ordering::SeqCst) => {
                let mut rows = vec![row(1113, "new task", Status::Todo, "", 99 * DAY)];
                rows.extend(listed());
                Ok(in_status(rows, Status::Todo))
            }
            query => answer(query, false),
        });
    answer_the_host(&cx);
    cx.open::<Tasks>();
    cx.run_until_parked();
    created.store(true, Ordering::SeqCst);
    cx.host().stand::<::task::Task>().moved();
    cx.run_until_parked();
    assert_eq!(
        listed_rows(&cx),
        ["Op cards", "new task", "halo light proof"]
    );
}

#[test]
fn a_task_whose_status_moves_comes_into_its_new_section_and_the_rest_slide() {
    for touch in [false, true] {
        let mut cx = opened_with(false, touch);
        for line in ["task-1111", "task-1112", "section-todo"] {
            assert!(!comes_in(&cx, line), "{line} is read with the list");
        }
        turns_active(&mut cx);
        assert!(comes_in(&cx, "task-1112"));
        for line in ["task-1111", "section-todo"] {
            assert!(!comes_in(&cx, line), "{line} stands or slides");
        }
    }
}

#[test]
fn a_task_whose_status_moves_changes_section_and_nothing_is_asked_again() {
    let mut cx = opened_with(false, false);
    let asked = |cx: &TestAppContext| reads_of(cx, |_| true);
    let before = asked(&cx);
    turns_active(&mut cx);
    assert_eq!(asked(&cx), before);
    assert_eq!(
        listed_rows(&cx),
        ["halo light proof", "Op cards", "Design boards"]
    );
}

#[test]
fn pressing_a_row_opens_its_task_beside_the_list() {
    let mut cx = opened_with(false, false);
    cx.simulate_resize(1600., 900.);
    cx.run_until_parked();
    cx.simulate_click("task-1111");
    cx.run_until_parked();
    assert!(shows_task(&cx), "the task opens beside the list");
    has(&cx, &["halo light proof"]);
    let showing = cx.host().requests::<HostShowing>();
    assert_eq!(showing.last().map(String::as_str), Some("1111"));
    assert!(
        cx.opened_by_the_host().is_empty(),
        "a plain press turns this frame and opens nothing beside it"
    );
}

#[test]
fn a_row_pressed_with_the_key_held_is_the_hosts_to_open_and_this_frame_stays_as_it_was() {
    let secondaries = [
        (true, view::Modifiers::command()),
        (false, view::Modifiers::control()),
    ];
    for (command_keys, secondary) in secondaries {
        let mut cx = opened_with(false, false);
        cx.simulate_command_keys(command_keys);
        cx.simulate_resize(1600., 900.);
        cx.run_until_parked();
        cx.simulate_click_with("task-1111", secondary);
        cx.run_until_parked();
        let link = ducklink::mint("example-0a1b2c3d", ::task::PROGRAM, &["1111"]);
        assert_eq!(cx.opened_by_the_host(), Vec::from_iter(link));
        assert!(!shows_task(&cx), "this frame opens no task");
        let showing = cx.host().requests::<HostShowing>();
        assert!(
            !showing.iter().any(|shown| shown == "1111"),
            "this frame stays on what it showed"
        );
    }
}

#[test]
fn every_row_keeps_its_content_height_after_more_load() {
    let mut cx = TestAppContext::new();
    named(&cx);
    sessions_of_1111(&cx);
    talked_in(&cx);
    cx.host()
        .handle::<Asked<::task::Task>>(|query| match query {
            Query::NewestInStatus {
                status: Status::Active,
                page,
            } if page.after.is_none() => Ok(Reply::Tasks(PageResponse {
                height: 140,
                items: vec![
                    row(1111, "Op cards", Status::Active, "", 90 * DAY),
                    row(1110, "Board cleanup", Status::Active, "", 80 * DAY),
                ],
                next: Some(vec![1]),
            })),
            Query::NewestInStatus {
                status: Status::Active,
                ..
            } => Ok(Reply::Tasks(page(vec![row(
                1104,
                "Sessions",
                Status::Active,
                "",
                60 * DAY,
            )]))),
            query => answer(query, false),
        });
    answer_the_host(&cx);
    cx.open::<Tasks>();
    cx.run_until_parked();
    cx.simulate_click("more-active");
    cx.run_until_parked();
    has(&cx, &["Sessions"]);
    assert_eq!(
        listed_rows(&cx),
        ["Op cards", "Board cleanup", "Sessions", "halo light proof"]
    );
    for row in ["task-1111", "task-1110", "task-1104"] {
        let style = cx.style(row);
        assert_eq!(
            style.flex_shrink,
            Some(0.),
            "{row} shrinks below its content"
        );
        assert!(style.size.height.is_none(), "{row} has a fixed height");
    }
}

#[test]
fn a_phone_width_shows_the_list_then_the_task_with_back() {
    let mut cx = opened_with(false, false);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    has(&cx, &["halo light proof", "reading the schema"]);
    cx.simulate_click("task-1111");
    cx.run_until_parked();
    assert!(shows_task(&cx), "the task takes the phone's page");
    lacks(&cx, &["halo light proof"]);
    assert!(embeds_the_talk(&cx));
    assert!(cx.find("tasks-list-resize").is_none());
    cx.simulate_back();
    cx.run_until_parked();
    has(&cx, &["halo light proof"]);
    assert!(!shows_task(&cx), "back on the list");
}

#[test]
fn a_refusal_is_shown_and_retried() {
    let mut cx = TestAppContext::new();
    named(&cx);
    sessions_of_1111(&cx);
    talked_in(&cx);
    answer_the_host(&cx);
    cx.host()
        .refuse::<Asked<::task::Task>>("unavailable", "The node is away.");
    cx.open::<Tasks>();
    cx.run_until_parked();
    has(&cx, &["The node is away."]);
    cx.host()
        .handle::<Asked<::task::Task>>(|query| answer(query, false));
    cx.simulate_click("tasks-retry");
    cx.run_until_parked();
    has(&cx, &["Op cards"]);
}

#[test]
fn every_section_still_reading_says_so_in_a_line_of_its_own() {
    let mut cx = TestAppContext::new();
    named(&cx);
    sessions_of_1111(&cx);
    talked_in(&cx);
    answer_the_host(&cx);
    cx.host().never::<Asked<::task::Task>>();
    cx.open::<Tasks>();
    cx.run_until_parked();
    for word in ["active", "waiting", "todo"] {
        let line = format!("tasks-reading-{word}");
        assert!(cx.find(&line).is_some(), "{line}");
    }
}

#[test]
fn no_task_says_how_one_appears() {
    let cx = opened_with(true, false);
    has(&cx, &["No tasks"]);
}

#[test]
fn a_head_that_moves_nothing_the_list_shows_draws_nothing() {
    let mut cx = opened_with(false, false);
    let renders = cx.renders();
    for second in 1..=30 {
        head_at(&mut cx, NOW + second * 1000);
    }
    assert_eq!(
        cx.renders(),
        renders,
        "thirty heads a second apart moved no age"
    );
    head_at(&mut cx, NOW + DAY);
    assert!(
        cx.renders() > renders,
        "a day on, every age reads otherwise"
    );
}

pub(super) fn summary(mut cx: TestAppContext, touch: bool, width: f32) -> TestAppContext {
    use view::methods::{FrameLayout, Framing, FramingGiven};
    let framing = cx.host().stream::<FramingGiven>();
    cx.open::<Tasks>();
    framing.send(Framing {
        layout: FrameLayout::Fit,
        ..Framing::default()
    });
    super::waits::seat(&mut cx, Some(super::waits::EDDY), touch);
    cx.simulate_resize(width, 844.);
    cx.run_until_parked();
    cx
}

#[test]
fn only_the_active_task_with_a_hand_has_the_moving_rim_in_tasks_and_now() {
    fn turns(node: &Node) -> bool {
        let motion = node.interactivity().and_then(|own| own.motion.as_ref());
        let round = node.key() == Some("round") && motion.is_some_and(|m| m.repeat.is_some());
        round || node.children().iter().any(turns)
    }
    for touch in [false, true] {
        let width = if touch { 390. } else { 1600. };
        let now = summary(hosted(false), touch, width);
        assert!(turns(now.node("task-1111")));
        let mut cx = hosted(false);
        cx.open::<Tasks>();
        in_session(&mut cx, touch);
        turns_active(&mut cx);
        assert!(turns(cx.node("task-1111")));
        assert!(!turns(cx.node("task-1112")));
        agents_are_at(&cx, Agents::default);
        cx.host().stand::<agents_trait::Asked>().moved();
        cx.run_until_parked();
        assert!(!turns(cx.node("task-1111")));
    }
}

#[test]
fn a_fitted_root_reads_only_the_work_at_hand_and_a_press_opens_it_beside() {
    for (touch, width) in [(false, 1600.), (false, 390.), (true, 390.)] {
        let mut cx = summary(hosted(false), touch, width);
        assert_eq!(listed_rows(&cx), ["Op cards"]);
        assert_eq!(
            reads_of(&cx, |query| matches!(
                query,
                Query::NewestInStatus { .. }
                    | Query::FinishedBetween { .. }
                    | Query::AwaitedBy { .. }
            )),
            0
        );
        assert!(cx.find("section-todo").is_none());
        assert!(cx.find("section-done").is_none());
        press(&mut cx, "task-1111");
        assert_eq!(
            cx.host().visited(LinkPlace::Beside),
            [crate::task_link(CHAIN, 1111).unwrap()]
        );
        assert!(cx.find("task-1111").is_some());
    }
}

#[test]
fn folding_under_way_in_tasks_leaves_now_open_and_its_first_key_on_a_task() {
    let cx = hosted(false);
    cx.host()
        .handle::<StoreList>(|prefix| Ok(vec![format!("{prefix}active")]));
    let mut cx = summary(cx, false, 1600.);
    assert!(cx.find("section-active-head").is_some());
    assert!(cx.find("section-active").is_none());
    assert_eq!(listed_rows(&cx), ["Op cards"]);
    cx.simulate_focus("tasks-list");
    super::unseen::keys(&mut cx, "tasks-list", &["home", "enter"]);
    assert_eq!(
        cx.host().visited(LinkPlace::Beside),
        [crate::task_link(CHAIN, 1111).unwrap()]
    );
}

#[test]
fn a_failed_refresh_does_not_keep_saying_that_yesterdays_hands_are_at_work() {
    let mut cx = summary(hosted(false), false, 1600.);
    has(&cx, &["Op cards"]);
    cx.host()
        .handle::<Asked<::task::Task>>(|query| match query {
            Query::Numbered { .. } => Err(Error::new("unavailable", "The node is away.")),
            query => answer(query, false),
        });
    cx.host().stand::<::task::Task>().moved();
    cx.run_until_parked();
    lacks(&cx, &["Op cards"]);
    has(&cx, &["The node is away."]);
    cx.host()
        .handle::<Asked<::task::Task>>(|query| answer(query, false));
    press(&mut cx, "tasks-live-retry");
    has(&cx, &["Op cards"]);
}

#[test]
fn the_live_rows_move_by_update_except_under_the_reader_and_count_each_task_once() {
    let cx = hosted(false);
    agents_are_at(&cx, || Agents {
        works: vec![
            at_1111(),
            works_at(42, 21, ::task::resource(1112)),
            works_at(43, 56, ::task::resource(1112)),
            works_at(44, 56, ::task::resource(1105)),
        ],
        ..Agents::default()
    });
    let newest = |cx: &TestAppContext, first: u32| {
        cx.host()
            .handle::<Asked<::task::Task>>(move |query| match query {
                Query::Numbered { tasks, .. } => {
                    let mut rows = listed();
                    rows[0].status = Status::Active;
                    for row in &mut rows {
                        if row.id == first {
                            row.updated = at(21, NOW);
                        }
                    }
                    rows.retain(|row| tasks.contains(&row.id));
                    Ok(Reply::Tasks(page(rows)))
                }
                Query::Counts => Ok(Reply::Counts(vec![(Status::Active, 35)])),
                query => answer(query, false),
            });
    };
    newest(&cx, 1111);
    let mut cx = summary(cx, false, 1600.);
    has(&cx, &["35 under way", "2 being worked on now"]);
    assert_eq!(listed_rows(&cx), ["Op cards", "halo light proof"]);
    cx.simulate_focus("tasks-list");
    cx.simulate_hover("tasks-list", true);
    cx.run_until_parked();
    newest(&cx, 1112);
    cx.host().stand::<::task::Task>().moved();
    cx.run_until_parked();
    assert_eq!(listed_rows(&cx), ["Op cards", "halo light proof"]);
    cx.simulate_hover("tasks-list", false);
    cx.run_until_parked();
    assert_eq!(listed_rows(&cx), ["halo light proof", "Op cards"]);
}

#[test]
fn a_row_says_stopped_in_place_of_now_only_where_nothing_will_wake_its_owner() {
    for touch in [false, true] {
        let mut cx = hosted(false);
        super::turns::people(&cx);
        with_standings(&cx);
        let at = std::rc::Rc::new(std::cell::Cell::new(false));
        let booked = at.clone();
        agents_are_at(&cx, move || {
            let waits_on = booked
                .get()
                .then(|| On::Words("2026-12-31 23:15 UTC".into()));
            Agents {
                linked: vec![(crate::task_link(CHAIN, 1111).unwrap(), 11675)],
                works: vec![Work {
                    waits_on,
                    ..session(11675, 21)
                }],
                ..Agents::default()
            }
        });
        cx.open::<Tasks>();
        in_session(&mut cx, touch);
        has(&cx, &["Op cards", "Stopped"]);
        lacks(&cx, &[SAID_NOW]);
        at.set(true);
        cx.host().stand::<agents_trait::Asked>().moved();
        cx.run_until_parked();
        has(&cx, &["Op cards", SAID_NOW]);
        lacks(&cx, &["Stopped", "Waiting on 2026-12-31 23:15 UTC"]);
    }
}
