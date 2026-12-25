//! A draft outlives the pane and the app that held it, wherever it was written, and two panes that
//! show one place lose neither's words and offer none that was sent.
use super::seals::{hears, left_and_reopened, reread, restarted};
use super::*;
use crate::composer::Target;
use crate::delivery::Stage;
use conversations::frame::{Given, POST, PostAsk, Posted};
use view::methods::{
    FrameAsk, Framing, FramingGiven, Held, OpHeld, StoreChanges, StoreSecretGet, StoreSet,
};

const SAID: &str = "a question";

fn draft() -> String {
    let target = Target::Post {
        channel: place(),
        thread: None,
    };
    target.key()
}

pub(super) fn typed(cx: &mut TestAppContext, words: &str) {
    cx.simulate_input(&format!("{}/editor", draft()), words);
    cx.run_until_parked();
}

pub(super) fn sent(cx: &mut TestAppContext) {
    cx.simulate_click(&format!("{}/send", draft()));
    cx.run_until_parked();
}

pub(super) fn said(cx: &TestAppContext) -> String {
    let words = cx.field_text(&format!("{}/editor", draft()));
    words.expect("a composer")
}

pub(super) fn record(view: &Entity<Conversation>) -> String {
    let record = view.read(|chat| chat.drafts.get(&draft()).unwrap().record.clone());
    record.expect("a draft with words has a record")
}

pub(super) fn another_pane(
    first: &TestAppContext,
    talk: Talk,
    run: u64,
) -> (TestAppContext, Entity<Conversation>, Talk) {
    open_on(talk, |cx| {
        cx.host().share_store(&first.host());
        cx.host().mints(run);
    })
}

pub(super) fn hears_the_change(cx: &mut TestAppContext, label: &str) {
    cx.host().stream::<StoreChanges>().send(label.to_owned());
    cx.run_until_parked();
}

#[test]
fn a_draft_of_an_open_place_outlives_the_app_that_held_it() {
    let (mut cx, _view, talk) = opened();
    typed(&mut cx, SAID);
    let (next, _view, _talk) = another_pane(&cx, talk, 1);
    assert_eq!(said(&next), SAID);
}

#[test]
fn a_cleared_draft_leaves_nothing_in_the_store() {
    let (mut cx, view, talk) = opened();
    typed(&mut cx, SAID);
    let label = record(&view);
    assert!(cx.host().kept::<Vec<u8>>(&label).is_some());
    typed(&mut cx, "");
    assert!(cx.host().kept::<Vec<u8>>(&label).is_none());
    let (next, _view, _talk) = another_pane(&cx, talk, 1);
    assert_eq!(said(&next), "");
}

#[test]
fn two_panes_that_write_in_one_place_lose_neither_draft() {
    let (mut one, _view, talk) = opened();
    let (mut other, _view, talk) = another_pane(&one, talk, 2);
    typed(&mut one, "from the one");
    typed(&mut other, "from the other");
    let (mut next, _view, _talk) = another_pane(&one, talk, 1);
    let first = said(&next);
    typed(&mut next, "");
    left_and_reopened(&mut next);
    let mut both = [first, said(&next)];
    both.sort();
    assert_eq!(both, ["from the one", "from the other"]);
}

#[test]
fn a_draft_sent_from_another_pane_is_offered_by_none() {
    let (mut one, view, talk) = opened();
    typed(&mut one, SAID);
    let label = record(&view);
    let left = one.snapshot().expect("a snapshot");
    let (mut other, _view, _talk) = another_pane(&one, talk, 2);
    assert_eq!(said(&other), SAID);
    sent(&mut other);
    hears_the_change(&mut one, &label);
    assert_eq!(said(&one), "");
    one.restore::<Conversation>(&left).expect("a restored view");
    one.host().stream::<HostSession>().send(session());
    one.host().stream::<HostVisible>().send(true);
    one.run_until_parked();
    assert_eq!(said(&one), "");
}

#[test]
fn words_typed_since_stand_over_what_another_pane_did_to_the_draft() {
    let (mut one, view, talk) = opened();
    typed(&mut one, SAID);
    let label = record(&view);
    let (mut other, _view, _talk) = another_pane(&one, talk, 2);
    typed(&mut other, "");
    one.host().never::<StoreSet>();
    typed(&mut one, "a longer question");
    hears_the_change(&mut one, &label);
    assert_eq!(said(&one), "a longer question");
}

#[test]
fn words_the_store_refused_stand_over_the_older_ones_it_kept() {
    let (mut cx, _view, _talk) = opened();
    typed(&mut cx, SAID);
    cx.host()
        .refuse::<StoreSet>("host_fault", "the disk is full");
    typed(&mut cx, "a longer question");
    restarted(&mut cx);
    assert_eq!(said(&cx), "a longer question");
}

#[test]
fn a_sealed_write_still_out_does_not_give_an_open_places_words_away_for_older_ones() {
    let talk = Talk::new();
    talk.seal_unread.set(true);
    let (mut cx, view, talk) = open_on(talk, |_| {});
    typed(&mut cx, SAID);
    assert!(record(&view).starts_with("sealed-drafts/"));
    talk.seal_unread.set(false);
    reread(&mut cx);
    view.read(|chat| assert!(chat.unsealed(&place())));
    cx.host().never::<StoreSet>();
    typed(&mut cx, "a longer question");
    restarted(&mut cx);
    assert_eq!(said(&cx), "a longer question");
}

#[test]
fn a_post_taken_up_after_the_host_said_what_it_holds_still_ends() {
    let (mut one, _view, talk) = opened();
    let (mut next, view, _talk) = another_pane(&one, talk, 1);
    next.host().stream::<OpHeld>().send(Held::Now {
        holding: Vec::new(),
        ended: Vec::new(),
    });
    next.run_until_parked();
    one.host().never::<Submit<conversations::Conversations>>();
    typed(&mut one, SAID);
    sent(&mut one);
    left_and_reopened(&mut next);
    let stage = view.read(|chat| chat.drafts.get(&draft()).unwrap().waiting[0].stage.clone());
    assert_eq!(stage, Stage::Lost);
}

#[test]
fn a_post_taken_up_whose_message_the_place_has_is_shown_once() {
    let (mut one, view, talk) = opened();
    one.host().never::<Submit<conversations::Conversations>>();
    typed(&mut one, SAID);
    sent(&mut one);
    let mut landed = row(4, 7, SAID);
    landed.message_id = waiting_id(&view);
    landed.root_key = at().root_key();
    talk.rows.borrow_mut().push(landed);
    let (next, view, _talk) = another_pane(&one, talk, 1);
    let waits = view.read(|chat| {
        let mut drafts = chat.drafts.values();
        drafts.any(|draft| !draft.waiting.is_empty())
    });
    assert!(!waits);
    assert!(next.has_text(SAID));
}

fn posts_go_to_the_embedder(cx: &mut TestAppContext) {
    let given = Given {
        posts: true,
        ..Given::default()
    };
    cx.host().stream::<FramingGiven>().send(Framing {
        given: borsh::to_vec(&given).expect("a given encodes"),
        hears: true,
        ..Framing::default()
    });
    cx.run_until_parked();
}

fn handed(cx: &TestAppContext) -> Vec<PostAsk> {
    let asks = cx.host().requests::<FrameAsk>();
    (asks.into_iter())
        .filter(|ask| ask.kind == POST)
        .map(|ask| borsh::from_slice(&ask.body).expect("a post decodes"))
        .collect()
}

fn held_by_the_embedder() -> (TestAppContext, Talk, PostAsk) {
    let (mut cx, _view, talk) = opened_with(|cx| cx.host().never::<FrameAsk>());
    posts_go_to_the_embedder(&mut cx);
    typed(&mut cx, SAID);
    sent(&mut cx);
    let mut handed = handed(&cx);
    assert_eq!(handed.len(), 1);
    (cx, talk, handed.remove(0))
}

fn takes_posts(cx: &mut TestAppContext) {
    cx.host()
        .handle::<FrameAsk>(|asking| match asking.kind.as_str() {
            POST => Ok(borsh::to_vec(&Posted::Taken).expect("an answer encodes")),
            _ => Err(view::host::Error::new("unsupported", "not asked here")),
        });
    posts_go_to_the_embedder(cx);
}

#[test]
fn a_post_its_embedder_held_as_the_app_closed_is_handed_to_it_again_under_its_id() {
    let (first, talk, held) = held_by_the_embedder();
    let (mut next, view, _talk) = another_pane(&first, talk, 1);
    takes_posts(&mut next);
    assert_eq!(handed(&next), [held]);
    let stage = view.read(|chat| chat.drafts.get(&draft()).unwrap().waiting[0].stage.clone());
    assert_eq!(stage, Stage::Registered);
}

#[test]
fn a_post_its_embedder_held_as_the_pane_was_taken_down_is_handed_to_it_again() {
    let (mut cx, _talk, held) = held_by_the_embedder();
    let left = cx.snapshot().expect("a snapshot");
    let view = cx
        .restore::<Conversation>(&left)
        .expect("the pane as it was");
    cx.host().stream::<HostSession>().send(session());
    cx.host().stream::<HostVisible>().send(true);
    takes_posts(&mut cx);
    assert_eq!(handed(&cx), [held.clone(), held]);
    let stage = view.read(|chat| chat.drafts.get(&draft()).unwrap().waiting[0].stage.clone());
    assert_eq!(stage, Stage::Registered);
}

#[test]
fn a_post_held_as_the_reader_changed_is_handed_on_again_once_they_are_back() {
    let (mut cx, _talk, held) = held_by_the_embedder();
    let other = Session {
        signer: "other".into(),
        ..session()
    };
    cx.host().stream::<HostSession>().send(other);
    cx.run_until_parked();
    assert_eq!(handed(&cx), std::slice::from_ref(&held));
    cx.host().stream::<HostSession>().send(session());
    cx.run_until_parked();
    assert_eq!(handed(&cx), [held.clone(), held]);
}

#[test]
fn a_post_that_went_before_the_app_closed_is_not_handed_to_the_embedder_again() {
    let (first, talk, held) = held_by_the_embedder();
    let mut landed = row(4, 7, SAID);
    landed.message_id = held.message_id;
    talk.replies.borrow_mut().push(landed);
    let (mut next, view, _talk) = another_pane(&first, talk, 1);
    takes_posts(&mut next);
    assert!(handed(&next).is_empty());
    let waits = view.read(|chat| {
        let mut drafts = chat.drafts.values();
        drafts.any(|draft| !draft.waiting.is_empty())
    });
    assert!(!waits);
}

#[test]
fn a_record_that_lies_as_it_is_leaves_once_its_place_turns_out_sealed() {
    let (mut cx, view, talk) = opened();
    typed(&mut cx, SAID);
    let open = record(&view);
    talk.sealing.borrow_mut().push(at().resource);
    reread(&mut cx);
    assert!(cx.host().kept::<Vec<u8>>(&open).is_none());
    let sealed = cx.host().kept::<Vec<u8>>(&record(&view));
    let sealed = sealed.expect("the record that took its place");
    assert!(!String::from_utf8_lossy(&sealed).contains(SAID));
}

#[test]
fn a_record_kept_for_a_whole_place_is_taken_up_whole() {
    let (mut cx, view, talk) = opened();
    typed(&mut cx, SAID);
    let label = record(&view);
    let (of_the_place, _) = label.rsplit_once('/').expect("a place and an id");
    let kept = cx.host().kept::<Vec<u8>>(&label).expect("a record");
    let mut drafts: serde_json::Value = serde_json::from_slice(&kept).unwrap();
    let in_a_thread = format!("{}/2", draft());
    drafts[&in_a_thread] = drafts[&draft()].clone();
    let (next, view, _talk) = open_on(talk, |cx| {
        let whole = serde_json::to_vec(&drafts).unwrap();
        cx.host().keep(of_the_place, &whole);
    });
    assert_eq!(said(&next), SAID);
    view.read(|chat| assert_eq!(chat.drafts.get(&in_a_thread).unwrap().field.text(), SAID));
}

fn seated(cx: &mut TestAppContext, account: u64, store: &TestAppContext) {
    cx.host().share_store(&store.host());
    cx.host().stream::<HostSession>().send(Session {
        account: Some(account),
        ..session()
    });
    cx.run_until_parked();
}

#[test]
fn another_account_is_offered_none_of_these_words_and_they_are_there_when_theirs_is_back() {
    let (ours, theirs) = (TestAppContext::new(), TestAppContext::new());
    let (mut cx, view, _talk) = open_on(Talk::new(), |cx| cx.host().share_store(&ours.host()));
    typed(&mut cx, SAID);
    let label = record(&view);
    seated(&mut cx, 8, &theirs);
    assert_eq!(said(&cx), "");
    typed(&mut cx, "from the other account");
    assert_ne!(record(&view), label);
    seated(&mut cx, 7, &ours);
    assert_eq!(said(&cx), SAID);
    assert!(theirs.host().kept::<Vec<u8>>(&label).is_none());
}

#[test]
fn a_sealed_write_still_out_when_another_account_is_seated_is_not_made_in_its_store() {
    let (ours, theirs) = (TestAppContext::new(), TestAppContext::new());
    let talk = Talk::new();
    talk.sealing.borrow_mut().push(at().resource);
    let (mut cx, view, _talk) = open_on(talk, |cx| cx.host().share_store(&ours.host()));
    hears(&mut cx);
    cx.host().never::<StoreSecretGet>();
    typed(&mut cx, SAID);
    let label = record(&view);
    seated(&mut cx, 8, &theirs);
    cx.host().handle::<StoreSecretGet>(|_| Ok(None));
    cx.host().answer_held::<StoreSecretGet>();
    cx.run_until_parked();
    assert!(theirs.host().kept::<Vec<u8>>(&label).is_none());
}
