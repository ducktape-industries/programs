use super::*;
use harness::Place;

fn work(conversation: u64, root: Option<u64>, state: ActivityState, text: &str) -> Working {
    let place = match root {
        Some(root) => Place::Thread {
            channel: "general".into(),
            root,
        },
        None => Place::Channel {
            channel: "general".into(),
        },
    };
    Working {
        conversation,
        agent: 21,
        place,
        state,
        text: text.into(),
    }
}

#[test]
fn a_mark_stands_beside_the_message_it_answers_when_the_pane_draws_it() {
    let answering = work(1, Some(7), ActivityState::Preparing, "");
    let drawn = |seq| seq == 7;
    assert_eq!(spot(&answering, None, drawn), Some(Spot::Beside(7)));
}

#[test]
fn a_mark_with_no_message_or_one_not_drawn_stands_at_the_end() {
    let fresh = work(1, None, ActivityState::Answering, "");
    let far = work(2, Some(3), ActivityState::Preparing, "");
    let drawn = |seq| seq == 7;
    assert_eq!(spot(&fresh, None, drawn), Some(Spot::End));
    assert_eq!(spot(&far, None, drawn), Some(Spot::End));
}

#[test]
fn a_thread_pane_shows_only_its_own_thread_at_its_end() {
    let in_it = work(1, Some(7), ActivityState::Preparing, "");
    let elsewhere = work(2, Some(8), ActivityState::Preparing, "");
    let whole = work(3, None, ActivityState::Preparing, "");
    let drawn = |_| true;
    assert_eq!(spot(&in_it, Some(7), drawn), Some(Spot::End));
    assert_eq!(spot(&elsewhere, Some(7), drawn), None);
    assert_eq!(spot(&whole, Some(7), drawn), None);
}

#[test]
fn only_a_post_being_written_reads_as_writing() {
    let doing = |state| Doing::of(&state);
    assert_eq!(doing(ActivityState::Answering), Doing::Writing);
    assert_eq!(doing(ActivityState::Preparing), Doing::Thinking);
    assert_eq!(doing(ActivityState::Tools), Doing::Thinking);
    assert_eq!(Doing::Writing.words(), "writing…");
    assert_eq!(Doing::Thinking.words(), "thinking…");
}

#[test]
fn the_draft_opens_only_for_the_pressed_mark_with_words() {
    let writing = work(4, Some(7), ActivityState::Answering, "half a post");
    let thinking = work(5, Some(7), ActivityState::Preparing, "");
    let open = Shown::of(&writing, "tech".into(), Some(4));
    assert_eq!(open.draft.as_deref(), Some("half a post"));
    assert_eq!(open.said(), "tech · writing…");
    assert!(Shown::of(&writing, "tech".into(), Some(5)).draft.is_none());
    assert!(Shown::of(&thinking, "tech".into(), Some(5)).draft.is_none());
}
