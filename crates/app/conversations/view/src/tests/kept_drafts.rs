//! A draft outlives the pane and the app that held it, wherever it was written, and two panes that
//! show one place lose neither's words and offer none that was sent.
use super::seals::{Embedder, elsewhere, hears, lands, left_and_reopened, reread, restarted};
use super::staged_pictures::{reads_the_device, stages, under};
use super::*;
use crate::composer::Target;
use crate::delivery::Stage;
use conversations::frame::{Given, POST, PostAsk, Posted};
use conversations_sealed::frame::NextPost;
use std::cell::Cell;
use view::methods::refusal::{SESSION_LOCKED, UNHEARD};
use view::methods::{
    ChainHeads, FrameAsk, Framing, FramingGiven, Head, Held, HeldEnd, OpHeld, OpPut, Putting,
    StoreChanges, StoreGet, StoreSecretGet, StoreSet, Submitted,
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

fn phone(cx: &mut TestAppContext, agent: bool) {
    cx.simulate_touch(true);
    cx.simulate_resize(390., 640.);
    if agent {
        cx.host()
            .stream::<FramingGiven>()
            .hold(super::seals::takes_posts(1, 0));
        Embedder::says(super::seals::TO_ADA).answers(cx);
        super::seals::ada_answers_sealed(cx, None);
    }
}

#[test]
fn the_first_record_after_send_resumes_the_post_without_offering_its_words_again() {
    for agent in [false, true] {
        let (mut first, view, talk) = opened_with(|cx| phone(cx, agent));
        typed(&mut first, SAID);
        let label = record(&view);
        assert_eq!(label.starts_with("sealed-drafts/"), agent);
        let before = first.host().requests::<StoreSet>().len();
        first.host().never::<StoreSet>();
        first.simulate_click("send");
        first.run_until_parked();
        let id = waiting_id(&view);
        let writes = first.host().requests::<StoreSet>();
        let (_, bytes) = writes[before..]
            .iter()
            .find(|(key, _)| key == &label)
            .unwrap();
        let bytes = borsh::from_slice::<Vec<u8>>(bytes.as_ref().unwrap()).unwrap();
        first.close();
        first.host().keep(&label, &bytes);
        let (next, _view, talk) = open_on(talk, |cx| {
            cx.host().share_store(&first.host());
            cx.host().mints(1);
            phone(cx, agent);
        });
        assert_eq!(said(&next), "");
        if agent {
            let posts = handed(&next);
            assert_eq!(posts.len(), 1);
            assert_eq!(posts[0].message_id, id);
            assert_eq!(posts[0].blocks, [conversations::Block::paragraph(SAID)]);
            assert!(posted(&talk).is_empty());
        } else {
            assert_eq!(posted(&talk), [id]);
        }
    }
}

#[test]
fn send_waits_for_the_post_to_replace_the_draft_even_while_the_writer_types_more() {
    for agent in [false, true] {
        let (mut cx, view, talk) = opened_with(|cx| phone(cx, agent));
        typed(&mut cx, SAID);
        cx.host().never::<StoreSet>();
        cx.simulate_click("send");
        typed(&mut cx, SAID);
        let id = waiting_id(&view);
        assert!(handed(&cx).is_empty());
        assert!(posted(&talk).is_empty());
        cx.host().handle::<StoreSet>(|_| Ok(()));
        cx.host().answer_held::<StoreSet>();
        cx.run_until_parked();
        assert_eq!(said(&cx), SAID);
        if agent {
            let posts = handed(&cx);
            assert_eq!(posts.len(), 1);
            assert_eq!(posts[0].message_id, id);
        } else {
            assert_eq!(posted(&talk), [id]);
        }
    }
}

#[test]
fn an_open_snapshot_taken_at_send_has_no_second_copy_in_the_box() {
    let (mut cx, _view, _talk) = opened_with(|cx| phone(cx, false));
    typed(&mut cx, SAID);
    press_for_one_frame(&mut cx, "send");
    let snapshot = cx.snapshot().unwrap();
    let view = cx.restore::<Conversation>(&snapshot).unwrap();
    view.read(|chat| {
        let kept = chat.drafts.get(&draft()).unwrap();
        assert_eq!(kept.field.text(), "");
        assert_eq!(kept.waiting[0].send.body, SAID);
    });
}

#[test]
fn a_full_disk_does_not_stop_a_post_even_when_its_seal_comes_later() {
    for later in [false, true] {
        let talk = Talk::new();
        talk.seal_unheard.set(later);
        let (mut cx, _view, talk) = open_on(talk, |_| {});
        typed(&mut cx, SAID);
        cx.host()
            .refuse::<StoreSet>("host_fault", "the disk is full");
        sent(&mut cx);
        if later {
            assert!(posted(&talk).is_empty());
            talk.seal_unheard.set(false);
            cx.host().stream::<ChainHeads>().send(Head {
                height: 2,
                ..Head::default()
            });
            cx.run_until_parked();
        }
        assert_eq!(posted(&talk).len(), 1);
        assert_eq!(said(&cx), "");
    }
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
    one.close();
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
    one.close();
    let (next, view, _talk) = another_pane(&one, talk, 1);
    let waits = view.read(|chat| {
        let mut drafts = chat.drafts.values();
        drafts.any(|draft| !draft.waiting.is_empty())
    });
    assert!(!waits);
    assert!(next.has_text(SAID));
}

fn shows_it_going(cx: &TestAppContext) {
    let shown = cx.texts().iter().filter(|text| *text == SAID).count();
    assert_eq!(shown, 1, "{:?}", cx.texts());
    assert!(!cx.has_text(&crate::words::NOT_SENT), "{:?}", cx.texts());
    assert!(
        !cx.has_text(&crate::words::NOT_CONFIRMED),
        "{:?}",
        cx.texts()
    );
}

/// How far a second pane had come as the first one sent: each did what the one before it did too.
#[derive(Clone, Copy, PartialEq, PartialOrd)]
enum Other {
    OpensLater,
    Open,
    Told,
    Away,
}

#[test]
fn a_post_another_pane_still_sends_is_shown_as_it_goes_and_once_it_went() {
    for other in [Other::OpensLater, Other::Open, Other::Told, Other::Away] {
        let (mut one, view, mut talk) = opened();
        one.host().never::<Submit<conversations::Conversations>>();
        let mut next = None;
        if other >= Other::Open {
            let (cx, there, back) = another_pane(&one, talk, 1);
            (next, talk) = (Some((cx, there)), back);
        }
        typed(&mut one, SAID);
        let label = record(&view);
        if let Some((cx, _)) = next.as_mut().filter(|_| other >= Other::Told) {
            hears_the_change(cx, &label);
            assert_eq!(said(cx), SAID);
        }
        if let Some((cx, _)) = next.as_mut().filter(|_| other == Other::Away) {
            lands(cx, &elsewhere());
        }
        sent(&mut one);
        let (mut next, there) = match next {
            Some((mut cx, there)) => {
                hears_the_change(&mut cx, &label);
                if other == Other::Away {
                    lands(&mut cx, &at());
                }
                (cx, there)
            }
            None => {
                let (cx, there, back) = another_pane(&one, talk, 1);
                talk = back;
                (cx, there)
            }
        };
        shows_it_going(&next);
        assert_eq!(said(&next), "");
        assert!(
            waiting_ids(&there).is_empty(),
            "it is the other pane's to send"
        );

        let mut landed = row(4, 7, SAID);
        landed.message_id = waiting_id(&view);
        landed.root_key = at().root_key();
        talk.rows.borrow_mut().push(landed);
        (one.host()).handle::<Submit<conversations::Conversations>>(|_| {
            Ok(view::testing::applied(Vec::new()))
        });
        (one.host()).answer_held::<Submit<conversations::Conversations>>();
        reread(&mut one);
        assert!(one.host().kept::<Vec<u8>>(&label).is_none());
        hears_the_change(&mut next, &label);
        reread(&mut next);
        shows_it_going(&next);
    }
}

fn posted(talk: &Talk) -> Vec<String> {
    let ops = talk.posted.borrow();
    let id_of = |op: &conversations::Op| match op {
        conversations::Op::Post { message_id, .. } => Some(message_id.clone()),
        _ => None,
    };
    ops.iter().filter_map(id_of).collect()
}

#[test]
fn a_post_written_with_no_node_reached_goes_out_once_after_the_app_was_closed_and_opened() {
    for is_back in [false, true] {
        let talk = Talk::new();
        talk.seal_unheard.set(true);
        let (mut one, view, talk) = open_on(talk, |_| {});
        typed(&mut one, SAID);
        sent(&mut one);
        let id = waiting_id(&view);
        one.close();
        talk.seal_unheard.set(!is_back);
        let (mut next, there, talk) = another_pane(&one, talk, 1);
        if !is_back {
            shows_it_going(&next);
            assert_eq!(waiting_id(&there), id);
            assert!(posted(&talk).is_empty());
            talk.seal_unheard.set(false);
            next.host().stream::<ChainHeads>().send(Head {
                height: 2,
                ..Head::default()
            });
            next.run_until_parked();
        }
        assert_eq!(posted(&talk), [id], "is_back {is_back}");
    }
}

/// What the host said of a post before the pane that is to take it up had read it.
#[derive(Clone, Copy, PartialEq)]
enum Said {
    Nothing,
    HoldsIt,
    HeldItAndItEnded,
}

#[test]
fn a_post_whose_pane_is_gone_goes_on_by_what_the_host_said_before_another_took_it_up() {
    for host in [Said::Nothing, Said::HoldsIt, Said::HeldItAndItEnded] {
        let (mut one, view, talk) = opened();
        one.host().never::<Submit<conversations::Conversations>>();
        typed(&mut one, SAID);
        sent(&mut one);
        let call = view.read(|chat| chat.drafts.get(&draft()).unwrap().waiting[0].call.clone());
        let call = call.expect("it was handed on");
        let (mut next, there, _talk) = another_pane(&one, talk, 1);
        let is_held = host != Said::Nothing;
        next.host().stream::<OpHeld>().send(Held::Now {
            holding: is_held.then(|| call.clone()).into_iter().collect(),
            ended: Vec::new(),
        });
        let landed = Held::Ended(HeldEnd {
            call,
            answer: Ok(Submitted::Applied {
                frame: [7; 32],
                until: 9,
                output: Vec::new(),
            }),
        });
        if host == Said::HeldItAndItEnded {
            next.host().stream::<OpHeld>().send(landed.clone());
        }
        next.run_until_parked();
        assert!(waiting_ids(&there).is_empty());
        let id = waiting_id(&view);
        one.close();
        next.run_until_parked();
        assert_eq!(waiting_id(&there), id);
        let stage =
            || there.read(|chat| chat.drafts.get(&draft()).unwrap().waiting[0].stage.clone());
        let stands = match host {
            Said::Nothing => Stage::Lost,
            Said::HoldsIt => Stage::Held,
            Said::HeldItAndItEnded => Stage::Registered,
        };
        assert_eq!(stage(), stands);
        if host == Said::HoldsIt {
            next.host().stream::<OpHeld>().send(landed);
            next.run_until_parked();
            assert_eq!(stage(), Stage::Registered);
        }
    }
}

#[test]
fn a_reply_another_pane_still_sends_to_the_channel_too_is_shown_in_the_channel() {
    let (mut one, view, talk) = opened();
    one.host().never::<Submit<conversations::Conversations>>();
    one.update(&view, |chat, _, cx| {
        let target = Target::Post {
            channel: place(),
            thread: Some(2),
        };
        chat.drafts.entry(&target.key(), cx);
        let send = crate::composer::Send {
            body: SAID.into(),
            quote: None,
            to_channel: true,
            over: None,
        };
        chat.post_now(target, send, cx);
        cx.notify();
    });
    one.run_until_parked();
    shows_it_going(&one);
    let (next, _view, _talk) = another_pane(&one, talk, 1);
    shows_it_going(&next);
}

#[test]
fn a_draft_whose_file_goes_up_in_another_pane_is_that_panes_until_it_is_up() {
    let (mut one, view, talk) = opened_with(reads_the_device);
    typed(&mut one, SAID);
    let label = record(&view);
    let (mut next, there, _talk) = open_on(talk, |cx| {
        reads_the_device(cx);
        cx.host().share_store(&one.host());
        cx.host().mints(1);
    });
    assert_eq!(said(&next), SAID);
    stages(&mut one, &view, &under(&view, None), &["one.png"]);
    let going_up = one.host().kept::<Vec<u8>>(&label);
    hears_the_change(&mut next, &label);
    assert_eq!(said(&next), "");
    assert_eq!(one.host().kept::<Vec<u8>>(&label), going_up);

    one.host()
        .stream::<OpPut>()
        .send(Putting::Held(vec![[9; 32]]));
    one.run_until_parked();
    hears_the_change(&mut next, &label);
    assert_eq!(said(&next), SAID);
    let is_up = there.read(|chat| {
        let draft = chat.drafts.get(&draft()).expect("the draft");
        draft.attachments[0].landed().is_some()
    });
    assert!(is_up);
}

#[test]
fn a_post_cut_off_beside_a_draft_that_does_not_open_is_offered_again() {
    let (mut one, view, talk) = opened();
    one.host().never::<Submit<conversations::Conversations>>();
    typed(&mut one, SAID);
    sent(&mut one);
    let does_not_open = record(&view).replacen("drafts/", "sealed-drafts/", 1);
    one.host().keep(&does_not_open, &vec![1u8, 2, 3]);
    let (mut next, there, _talk) = another_pane(&one, talk, 1);
    shows_it_going(&next);
    assert!(waiting_ids(&there).is_empty());
    let id = waiting_id(&view);
    one.close();
    next.run_until_parked();
    assert_eq!(waiting_id(&there), id);
}

#[test]
fn a_post_cut_off_whose_record_is_refused_is_offered_once_its_place_opens_again() {
    let (mut one, view, talk) = opened();
    one.host().never::<Submit<conversations::Conversations>>();
    typed(&mut one, SAID);
    sent(&mut one);
    let label = record(&view);
    let (mut next, there, _talk) = another_pane(&one, talk, 1);
    let store = one.host();
    let is_refused = Rc::new(Cell::new(true));
    let refuses = is_refused.clone();
    next.host().handle::<StoreGet>(move |key| {
        if key != label {
            return Ok(None);
        }
        if refuses.get() {
            return Err(view::host::Error::new("off", "the store does not answer"));
        }
        let kept = store.kept::<Vec<u8>>(&key);
        Ok(kept.map(|words| borsh::to_vec(&words).expect("words encode")))
    });
    let id = waiting_id(&view);
    one.close();
    next.run_until_parked();
    assert!(!next.has_text(SAID), "nobody sends it any more");
    is_refused.set(false);
    left_and_reopened(&mut next);
    assert_eq!(waiting_id(&there), id);
}

#[test]
fn a_post_another_pane_could_not_send_is_offered_beside_what_is_written_here_since() {
    for is_closed in [true, false] {
        let (mut one, view, talk) = opened();
        one.host().never::<Submit<conversations::Conversations>>();
        typed(&mut one, SAID);
        sent(&mut one);
        let label = record(&view);
        let (mut next, there, _talk) = another_pane(&one, talk, 1);
        next.host()
            .refuse::<Submit<conversations::Conversations>>(SESSION_LOCKED, "Unlock the key");
        typed(&mut next, "one of its own");
        sent(&mut next);
        typed(&mut next, "and more");
        let own = record(&there);
        let ids = [waiting_id(&view), waiting_id(&there)];
        if is_closed {
            one.close();
        } else {
            one.host()
                .refuse::<Submit<conversations::Conversations>>(SESSION_LOCKED, "Unlock the key");
            one.host()
                .answer_held::<Submit<conversations::Conversations>>();
            one.run_until_parked();
        }
        next.run_until_parked();
        assert_eq!(said(&next), "and more");
        assert_eq!(waiting_ids(&there), ids);
        let rows = there.read(|chat| {
            let draft = chat.drafts.get(&draft()).expect("the draft");
            let rows = draft.waiting.iter().map(|post| post.row.clone());
            rows.collect::<std::collections::BTreeSet<_>>()
        });
        assert_eq!(rows.len(), 2);
        assert_eq!(record(&there), label);
        assert!(next.host().kept::<Vec<u8>>(&own).is_none());
        let kept = next.host().kept::<Vec<u8>>(&label);
        let kept = String::from_utf8(kept.expect("their record")).expect("as they are");
        assert!(ids.iter().all(|id| kept.contains(id)));
        if !is_closed {
            hears_the_change(&mut one, &label);
            assert_eq!(said(&one), "and more");
            assert_eq!(waiting_ids(&view), ids, "offered where it was sent too");
        }
    }
}

fn posts_go_to_the_embedder(cx: &mut TestAppContext) {
    posts_go_to_a_start_of_the_embedder(cx, 1);
}

fn posts_go_to_a_start_of_the_embedder(cx: &mut TestAppContext, start: u64) {
    let given = Given {
        posts: true,
        start,
        ..Given::default()
    };
    cx.host().stream::<FramingGiven>().send(Framing {
        given: borsh::to_vec(&given).expect("a given encodes"),
        hears: true,
        ..Framing::default()
    });
    cx.run_until_parked();
}

fn keeps_posts(cx: &mut TestAppContext) {
    Embedder::says(NextPost::AsItStands).answers(cx);
}

fn takes_each_post(cx: &mut TestAppContext) {
    let says = Embedder::says(NextPost::AsItStands);
    Embedder {
        posted: Some(Posted::Taken),
        ..says
    }
    .answers(cx);
}

fn handed(cx: &TestAppContext) -> Vec<PostAsk> {
    let asks = cx.host().requests::<FrameAsk>();
    (asks.into_iter())
        .filter(|ask| ask.kind == POST)
        .map(|ask| borsh::from_slice(&ask.body).expect("a post decodes"))
        .collect()
}

fn held_by_the_embedder() -> (TestAppContext, Talk, PostAsk) {
    let (mut cx, _view, talk) = opened_with(keeps_posts);
    posts_go_to_the_embedder(&mut cx);
    typed(&mut cx, SAID);
    sent(&mut cx);
    let mut handed = handed(&cx);
    assert_eq!(handed.len(), 1);
    (cx, talk, handed.remove(0))
}

fn takes_posts(cx: &mut TestAppContext) {
    takes_each_post(cx);
    posts_go_to_the_embedder(cx);
}

#[test]
fn a_post_its_embedder_held_as_the_app_closed_is_handed_to_it_again_under_its_id() {
    let (mut first, talk, held) = held_by_the_embedder();
    first.close();
    let (mut next, view, _talk) = another_pane(&first, talk, 1);
    takes_posts(&mut next);
    assert_eq!(handed(&next), [held]);
    let stage = view.read(|chat| chat.drafts.get(&draft()).unwrap().waiting[0].stage.clone());
    assert_eq!(stage, Stage::Registered);
}

#[test]
fn a_post_cut_off_before_it_left_waits_for_the_embedder_to_be_heard_and_goes_by_it() {
    for (is_sealed, is_put_away) in [(false, false), (true, false), (false, true), (true, true)] {
        let talk = Talk::new();
        talk.seal_unheard.set(true);
        let (mut first, view, talk) = open_on(talk, keeps_posts);
        posts_go_to_the_embedder(&mut first);
        typed(&mut first, SAID);
        sent(&mut first);
        assert!(handed(&first).is_empty());
        let id = waiting_id(&view);
        first.close();
        talk.seal_unheard.set(false);
        if is_sealed {
            talk.sealing.borrow_mut().push(at().resource);
        }
        let (mut next, view, talk) = open_on(talk, |cx| {
            cx.host().share_store(&first.host());
            cx.host().mints(1);
            cx.host().stream::<FramingGiven>().unhold();
            takes_each_post(cx);
        });
        let stage = view.read(|chat| chat.drafts.get(&draft()).unwrap().waiting[0].stage.clone());
        assert_eq!(stage, Stage::Minting, "nobody said yet who sends it");
        let given = Given {
            posts: true,
            hidden: is_put_away,
            ..Given::default()
        };
        next.host().stream::<FramingGiven>().send(Framing {
            given: borsh::to_vec(&given).expect("a given encodes"),
            hears: true,
            ..Framing::default()
        });
        next.run_until_parked();
        let handed: Vec<String> = handed(&next)
            .into_iter()
            .map(|ask| ask.message_id)
            .collect();
        assert_eq!(handed, [id], "{is_sealed} {is_put_away}");
        assert!(posted(&talk).is_empty(), "it goes past no embedder");
    }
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

/// The embedder's view ends before it answers a post: a newer version of it takes its place.
fn ends_unanswered(cx: &mut TestAppContext) {
    cx.host()
        .refuse::<FrameAsk>(UNHEARD, "no view that embeds this one hears its asks");
    cx.host().answer_held::<FrameAsk>();
    cx.run_until_parked();
}

fn stage_of_the_post(view: &Entity<Conversation>) -> Stage {
    view.read(|chat| chat.drafts.get(&draft()).unwrap().waiting[0].stage.clone())
}

#[test]
fn a_post_an_embedder_left_unanswered_is_handed_to_the_one_in_its_place_under_its_id() {
    for is_told_of_the_next_first in [false, true] {
        let (mut cx, view, _talk) = opened_with(keeps_posts);
        posts_go_to_a_start_of_the_embedder(&mut cx, 1);
        typed(&mut cx, SAID);
        sent(&mut cx);
        let held = handed(&cx).remove(0);
        if is_told_of_the_next_first {
            posts_go_to_a_start_of_the_embedder(&mut cx, 2);
            assert_eq!(handed(&cx).len(), 1, "the one asked may answer yet");
            let mut is_over = false;
            cx.host()
                .handle::<FrameAsk>(move |_| match std::mem::replace(&mut is_over, true) {
                    false => Err(view::host::Error::new(UNHEARD, "it ended")),
                    true => Ok(borsh::to_vec(&Posted::Taken).expect("an answer encodes")),
                });
            cx.host().answer_held::<FrameAsk>();
            cx.run_until_parked();
        } else {
            ends_unanswered(&mut cx);
            assert_eq!(handed(&cx).len(), 1, "nobody is there to ask yet");
            assert_eq!(stage_of_the_post(&view), Stage::Embedded);
            takes_each_post(&mut cx);
            posts_go_to_a_start_of_the_embedder(&mut cx, 2);
        }
        assert_eq!(handed(&cx), [held.clone(), held]);
        assert_eq!(stage_of_the_post(&view), Stage::Registered);
    }
}

#[test]
fn a_post_left_unanswered_by_an_embedder_that_never_says_it_began_again_is_the_writers_to_send() {
    let (mut cx, view, _talk) = opened_with(keeps_posts);
    posts_go_to_a_start_of_the_embedder(&mut cx, 0);
    typed(&mut cx, SAID);
    sent(&mut cx);
    ends_unanswered(&mut cx);
    let unsent = Stage::Failed(words::HANDED_UNSENT.to_owned());
    assert_eq!(stage_of_the_post(&view), unsent);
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
    let (mut first, talk, held) = held_by_the_embedder();
    let mut landed = row(4, 7, SAID);
    landed.message_id = held.message_id;
    talk.replies.borrow_mut().push(landed);
    first.close();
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
