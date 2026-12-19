use super::*;
use harness::Place;

fn work(conversation: u64, root: Option<u64>, state: ActivityState) -> Mark {
    let place = match root {
        Some(root) => Place::Thread {
            channel: "general".into(),
            root,
        },
        None => Place::Channel {
            channel: "general".into(),
        },
    };
    Mark {
        conversation,
        agent: 21,
        place,
        state,
    }
}

fn turn(tools: u64, latest: &str) -> WorkingTurn {
    WorkingTurn {
        conversation: 4,
        tools,
        latest: latest.into(),
    }
}

#[test]
fn a_mark_stands_beside_the_message_it_answers_when_the_pane_draws_it() {
    let answering = work(1, Some(7), ActivityState::Preparing);
    let drawn = |seq| seq == 7;
    assert_eq!(spot(&answering, None, drawn), Some(Spot::Beside(7)));
}

#[test]
fn a_mark_with_no_message_or_one_not_drawn_stands_at_the_end() {
    let fresh = work(1, None, ActivityState::Answering);
    let far = work(2, Some(3), ActivityState::Preparing);
    let drawn = |seq| seq == 7;
    assert_eq!(spot(&fresh, None, drawn), Some(Spot::End));
    assert_eq!(spot(&far, None, drawn), Some(Spot::End));
}

#[test]
fn a_thread_pane_shows_only_its_own_thread_at_its_end() {
    let in_it = work(1, Some(7), ActivityState::Preparing);
    let elsewhere = work(2, Some(8), ActivityState::Preparing);
    let whole = work(3, None, ActivityState::Preparing);
    let drawn = |_| true;
    assert_eq!(spot(&in_it, Some(7), drawn), Some(Spot::End));
    assert_eq!(spot(&elsewhere, Some(7), drawn), None);
    assert_eq!(spot(&whole, Some(7), drawn), None);
}

#[test]
fn each_state_of_a_turn_reads_as_its_own_words() {
    let read = |state| Doing::of(&state, None).words();
    assert_eq!(read(ActivityState::Preparing), "thinking");
    assert_eq!(read(ActivityState::Answering), "writing");
    assert_eq!(read(ActivityState::Waiting), "waiting");
    assert_eq!(read(ActivityState::Retrying), "retrying");
    assert_eq!(read(ActivityState::Stopped), "stopped");
}

#[test]
fn every_state_but_stopped_is_under_way_and_moves() {
    let under_way = |state| Doing::of(&state, None).under_way();
    assert!(under_way(ActivityState::Preparing));
    assert!(under_way(ActivityState::Tools));
    assert!(under_way(ActivityState::Held));
    assert!(!under_way(ActivityState::Stopped));
}

#[test]
fn a_running_tool_reads_in_words_with_how_many_tools_the_turn_called() {
    let so_far = turn(9, "forge_grep");
    let doing = Doing::of(&ActivityState::Tools, Some(&so_far));
    assert_eq!(
        doing,
        Doing::Tool {
            words: "searching code".into(),
            nth: 9
        }
    );
    assert_eq!(doing.words(), "searching code · tool 9");
}

#[test]
fn a_tool_with_no_words_reads_as_its_name() {
    let so_far = turn(1, "thread_topic");
    let doing = Doing::of(&ActivityState::Tools, Some(&so_far));
    assert_eq!(doing.words(), "thread_topic · tool 1");
    assert_eq!(tool_words("compute_run_trusted"), tool_words("compute_run"));
}

#[test]
fn running_tools_before_harness_answers_the_turn_reads_as_running_a_tool() {
    assert_eq!(
        Doing::of(&ActivityState::Tools, None).words(),
        "running a tool"
    );
}

#[test]
fn a_mark_says_whose_it_is_and_what_it_does() {
    let working = work(4, Some(7), ActivityState::Tools);
    let so_far = turn(1, "files_read");
    let shown = Shown::of(&working, Some(&so_far), "tech".into());
    assert_eq!(shown.said(), "tech · reading a file · tool 1");
    assert_eq!((shown.conversation, shown.agent), (4, 21));
}

#[test]
fn a_work_link_names_the_conversation_by_its_number() {
    let link = work_link("garage#0a1b2c3d", 21, 5280).unwrap();
    let parsed = ducklink::Link::parse(&link).unwrap();
    assert_eq!(harness::conversation_of(&parsed.tail), Some((21, 5280)));
    assert_eq!(work_link("", 21, 5280), None);
}

#[test]
fn a_held_message_reads_as_received_and_waiting_its_turn() {
    assert_eq!(Doing::of(&ActivityState::Held, None), Doing::Held);
    assert_eq!(Doing::Held.words(), "received, waiting its turn");
}

#[test]
fn one_conversation_in_two_places_is_two_marks_and_in_one_place_is_one() {
    let working = work(4, None, ActivityState::Preparing);
    let held = work(4, Some(7), ActivityState::Held);
    let moved_on = work(4, None, ActivityState::Answering);
    let another = work(5, None, ActivityState::Preparing);
    assert_ne!(mark_key(&working), mark_key(&held));
    assert_eq!(mark_key(&working), mark_key(&moved_on));
    assert_ne!(mark_key(&working), mark_key(&another));
    assert_eq!(Shown::of(&held, None, "tech".into()).key, mark_key(&held));
}
