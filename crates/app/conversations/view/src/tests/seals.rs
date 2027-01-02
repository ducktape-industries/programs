//! What a person writes leaves the device only once the place is known to be open to all, and what
//! is written where it is not lies in no snapshot.
use super::*;
use crate::delivery::Stage;
use agents_trait::LiveFeed;
use conversations::frame::{Given, POST, Posted, encode};
use conversations_sealed::frame::{HEARD_KEY, NEXT_POST, NextPost};
use view::methods::{
    ChainHeads, Changes, FileRelease, FrameAsk, FrameLayout, Framing, FramingGiven, Head, OpPut,
    Picked, StoreGet, StoreList, StoreSet,
};

const SAID: &str = "the offer is 40";

pub(super) const TO_ADA: NextPost = NextPost::ToAnAgent { agent: 8 };

/// What the embedder of an open place answers of what is sealed there.
pub(super) struct Embedder {
    pub(super) next: NextPost,
    /// What becomes of a post handed to it. It keeps one it says nothing of.
    pub(super) posted: Option<Posted>,
    /// The key of the answer being written, where it has that.
    pub(super) key: Option<[u8; 32]>,
}

impl Embedder {
    pub(super) fn says(next: NextPost) -> Embedder {
        Embedder {
            next,
            posted: None,
            key: None,
        }
    }

    pub(super) fn answers(self, cx: &TestAppContext) {
        let Embedder { next, posted, key } = self;
        let posted = posted.map(|posted| encode(&posted));
        cx.host()
            .handle_or_hold::<FrameAsk>(move |asking| match asking.kind.as_str() {
                NEXT_POST => Some(Ok(encode(&next))),
                HEARD_KEY => Some(Ok(encode(&key))),
                POST => posted.clone().map(Ok),
                _ => Some(Err(view::host::Error::new("unsupported", "not asked here"))),
            });
    }
}

/// What an embedder that takes the place's posts hands it, begun for the `start`th time. `seal` counts what
/// it moved since of how one leaves.
pub(super) fn takes_posts(start: u64, seal: u64) -> Framing {
    let given = Given {
        posts: true,
        start,
        seal,
        ..Given::default()
    };
    Framing {
        given: encode(&given),
        hears: true,
        ..Framing::default()
    }
}

/// Ada answers what is encrypted for her here, and says an answer at `feed`.
pub(super) fn ada_answers_sealed(cx: &TestAppContext, feed: Option<LiveFeed>) {
    let talk = sealed_talk_trait::SealedTalk {
        agent: 8,
        provider: "Anthropic".into(),
        computers: vec![vec![7; 32]],
        notes: None,
        stopped: None,
        feed,
    };
    cx.host()
        .handle::<Ask<sealed_talk_trait::Asked>>(move |asked| {
            let sealed_talk_trait::Query::SealedTalk { agent, .. } = asked;
            assert_eq!(agent, 8);
            let talk = Some(abi::open::Open::of(&talk));
            Ok(sealed_talk_trait::Reply::SealedTalk(talk))
        });
}

fn editor() -> String {
    format!("draft-{}/editor", place())
}

fn send() -> String {
    format!("draft-{}/send", place())
}

fn posts(talk: &Talk) -> usize {
    let posted = talk.posted.borrow();
    let is_post = |op: &&conversations::Op| matches!(op, conversations::Op::Post { .. });
    posted.iter().filter(is_post).count()
}

pub(super) fn reread(cx: &mut TestAppContext) {
    cx.host()
        .stream::<Changes<conversations::Conversations>>()
        .send(None);
    cx.run_until_parked();
}

fn block(cx: &mut TestAppContext, height: u64) {
    cx.host().stream::<ChainHeads>().send(Head {
        height,
        ..Head::default()
    });
    cx.run_until_parked();
}

fn stage(view: &Entity<Conversation>) -> Option<Stage> {
    view.read(|chat| {
        let draft = chat.drafts.get(&a_draft().key())?;
        Some(draft.waiting.first()?.stage.clone())
    })
}

fn a_draft() -> crate::composer::Target {
    crate::composer::Target::Post {
        channel: place(),
        thread: None,
    }
}

fn a_file() -> Picked {
    Picked {
        file: 3,
        name: "will.pdf".into(),
        size: 4,
    }
}

#[test]
fn a_post_whose_seal_was_not_read_stays_on_the_device_until_it_is() {
    let talk = Talk::new();
    talk.seal_unread.set(true);
    let (mut cx, view, talk) = open_on(talk, |_| {});
    cx.simulate_input(&editor(), "the offer is 40");
    cx.simulate_click(&send());
    cx.run_until_parked();
    assert_eq!(posts(&talk), 0, "nothing leaves before the seal is known");
    let attempt = view.read(|chat| {
        let post = &chat.drafts.get(&a_draft().key()).unwrap().waiting[0];
        let failed = Stage::Failed(words::SEAL_UNREAD.to_owned());
        assert_eq!(post.stage, failed);
        post.attempt()
    });
    talk.seal_unread.set(false);
    cx.update(&view, |chat, _, cx| {
        chat.control_send(&attempt, crate::delivery::Control::Retry, cx)
    });
    cx.run_until_parked();
    assert_eq!(posts(&talk), 1, "the person's second try sends it once");
}

#[test]
fn a_post_no_node_was_there_to_read_the_seal_for_goes_out_by_itself_once_one_is() {
    for is_left in [false, true] {
        let talk = Talk::new();
        talk.seal_unheard.set(true);
        let (mut cx, view, talk) = open_on(talk, |_| {});
        cx.simulate_input(&editor(), SAID);
        cx.simulate_click(&send());
        cx.run_until_parked();
        if is_left {
            lands(&mut cx, &another_page());
        }
        block(&mut cx, 2);
        assert_eq!(posts(&talk), 0, "nothing leaves before the seal is known");
        assert_eq!(stage(&view), Some(Stage::Minting));
        talk.seal_unheard.set(false);
        block(&mut cx, 3);
        assert_eq!(posts(&talk), 1, "is_left {is_left}");
        block(&mut cx, 4);
        assert_eq!(posts(&talk), 1, "it goes once");
    }
}

#[test]
fn a_post_goes_out_by_itself_from_a_room_left_before_its_seal_was_answered() {
    let talk = Talk::new();
    let is_out = Rc::new(std::cell::Cell::new(true));
    let (held, answering) = (is_out.clone(), talk.clone());
    let (mut cx, view, talk) = open_on(talk, |cx| {
        cx.host()
            .handle_or_hold::<Ask<::conversations::Conversations>>(move |query| {
                let asks_the_seal = matches!(query, conversations::Query::Sealing { .. });
                let answers = !(held.get() && asks_the_seal);
                answers.then(|| Ok(answering.answer(query)))
            });
    });
    cx.simulate_input(&editor(), SAID);
    cx.simulate_click(&send());
    cx.run_until_parked();
    lands(&mut cx, &another_page());
    assert_eq!(stage(&view), Some(Stage::Minting));
    is_out.set(false);
    block(&mut cx, 2);
    assert_eq!(
        posts(&talk),
        1,
        "the read that ended with the room is no longer out"
    );
    block(&mut cx, 3);
    assert_eq!(posts(&talk), 1, "it goes once");
}

#[test]
fn a_post_that_waited_for_its_seal_goes_nowhere_open_where_the_place_is_sealed() {
    let talk = Talk::new();
    talk.seal_unheard.set(true);
    let (mut cx, _view, talk) = open_on(talk, |_| {});
    cx.simulate_input(&editor(), SAID);
    cx.simulate_click(&send());
    cx.run_until_parked();
    talk.sealing.borrow_mut().push(at().resource);
    talk.seal_unheard.set(false);
    block(&mut cx, 2);
    assert_eq!(posts(&talk), 0);
}

#[test]
fn a_post_to_a_place_that_turns_out_sealed_is_not_sent_open() {
    let talk = Talk::new();
    talk.seal_unread.set(true);
    let (mut cx, _view, talk) = open_on(talk, |_| {});
    talk.sealing.borrow_mut().push(at().resource);
    talk.seal_unread.set(false);
    cx.simulate_input(&editor(), "the offer is 40");
    cx.simulate_click(&send());
    cx.run_until_parked();
    assert_eq!(posts(&talk), 0);
}

#[test]
fn a_refused_read_does_not_take_back_a_seal_in_hand() {
    let talk = Talk::new();
    talk.sealing.borrow_mut().push(at().resource);
    let (mut cx, view, talk) = open_on(talk, |_| {});
    view.read(|chat| assert!(chat.sealed(&place())));
    talk.seal_unread.set(true);
    reread(&mut cx);
    view.read(|chat| assert!(chat.sealed(&place())));
}

#[test]
fn a_sealed_place_come_back_to_is_sealed_before_it_is_read_again_and_an_open_one_is_not_known() {
    for (is_sealed, talk) in [(true, sealed_here()), (false, Talk::new())] {
        let (mut cx, view, talk) = open_on(talk, |_| {});
        view.read(|chat| assert_eq!(chat.unsealed(&place()), !is_sealed));
        lands(&mut cx, &another_page());
        talk.seal_unread.set(true);
        lands(&mut cx, &at());
        view.read(|chat| {
            assert_eq!(chat.sealed(&place()), is_sealed);
            assert!(!chat.unsealed(&place()));
        });
    }
}

#[test]
fn a_file_picked_before_the_seal_is_known_is_not_put() {
    let talk = Talk::new();
    talk.seal_unread.set(true);
    let (mut cx, view, _talk) = open_on(talk, |_| {});
    cx.update(&view, |chat, _, cx| {
        chat.attach(&a_draft(), vec![a_file()], cx)
    });
    cx.run_until_parked();
    assert!(cx.host().requests::<OpPut>().is_empty());
    assert_eq!(cx.host().requests::<FileRelease>(), [vec![3]]);
    view.read(|chat| {
        let draft = &chat.drafts.get(&a_draft().key()).unwrap();
        assert_eq!(draft.note, words::SEAL_UNREAD.said());
        assert!(draft.attachments.is_empty());
    });
}

pub(super) fn hears(cx: &mut TestAppContext) {
    cx.host().stream::<FramingGiven>().send(Framing {
        layout: FrameLayout::Fit,
        given: borsh::to_vec(&conversations::frame::Given::default()).unwrap(),
        hears: true,
    });
    cx.run_until_parked();
}

pub(super) fn lands(cx: &mut TestAppContext, at: &Address) {
    let route = conversations::link::path(at, None).join("/");
    cx.host().stream::<HostRoute>().send(route);
    cx.run_until_parked();
}

pub(super) fn left_and_reopened(cx: &mut TestAppContext) {
    lands(cx, &elsewhere());
    lands(cx, &at());
}

pub(super) fn restarted(cx: &mut TestAppContext) {
    let bytes = cx.snapshot().expect("a snapshot");
    let text = String::from_utf8_lossy(&bytes);
    assert!(!text.contains(SAID), "the snapshot is written as it is");
    cx.restore::<Conversation>(&bytes).expect("a restored view");
    cx.host().stream::<HostSession>().send(session());
    cx.host().stream::<HostVisible>().send(true);
    hears(cx);
}

/// A place whose seal is its own, where [`elsewhere`] has the seal of the page both stand on.
fn another_page() -> Address {
    Address::of_root_key("ducktape-industries/pages page 8\0block:5").expect("a block's address")
}

pub(super) fn elsewhere() -> Address {
    Address::of_root_key("ducktape-industries/pages page 7\0block:6").expect("a block's address")
}

fn sealed_here() -> Talk {
    let talk = Talk::new();
    talk.sealing.borrow_mut().push(at().resource);
    talk
}

fn on_a_store_that_refuses(cx: &mut TestAppContext, refuses: &Rc<std::cell::Cell<bool>>) {
    let kept: Rc<RefCell<std::collections::BTreeMap<String, Vec<u8>>>> = Rc::default();
    let refused = |refuses: &Rc<std::cell::Cell<bool>>, key: &str| {
        let is_a_draft = key.starts_with("sealed-drafts/");
        match refuses.get() & is_a_draft {
            true => Err(view::host::Error::new("host_fault", "the disk is full")),
            false => Ok(()),
        }
    };
    let (listed, refuses_lists) = (kept.clone(), refuses.clone());
    cx.host().handle::<StoreList>(move |prefix| {
        refused(&refuses_lists, &prefix)?;
        let listed = listed.borrow();
        let under = listed.keys().filter(|key| key.starts_with(&prefix));
        Ok(under.cloned().collect())
    });
    let (read, refuses_reads) = (kept.clone(), refuses.clone());
    cx.host().handle::<StoreGet>(move |key| {
        refused(&refuses_reads, &key)?;
        Ok(read.borrow().get(&key).cloned())
    });
    let refuses_writes = refuses.clone();
    cx.host().handle::<StoreSet>(move |(key, value)| {
        refused(&refuses_writes, &key)?;
        match value {
            Some(value) => kept.borrow_mut().insert(key, value),
            None => kept.borrow_mut().remove(&key),
        };
        Ok(())
    });
}

#[test]
fn words_typed_in_a_sealed_place_are_in_no_snapshot_and_come_back() {
    let (mut cx, _view, _talk) = open_on(sealed_here(), |_| {});
    hears(&mut cx);
    cx.simulate_input(&editor(), SAID);
    cx.run_until_parked();
    restarted(&mut cx);
    assert_eq!(cx.field_text(&editor()).as_deref(), Some(SAID));
}

#[test]
fn an_older_builds_draft_of_a_place_not_on_screen_comes_back_when_it_opens() {
    let (mut cx, view, _talk) = opened();
    cx.simulate_input(&editor(), SAID);
    cx.run_until_parked();
    let key = crate::composer::Target::Post {
        channel: elsewhere().place_key(),
        thread: None,
    }
    .key();
    cx.update(&view, |chat, _, cx| {
        let draft = chat.drafts.get(&a_draft().key()).expect("a draft");
        let mut fields = serde_json::to_value(&*draft).unwrap();
        drop(draft);
        for newer in ["open_to_all", "place", "record", "is_recorded"] {
            fields.as_object_mut().unwrap().remove(newer);
        }
        let older = serde_json::from_value(fields).unwrap();
        chat.drafts.clear();
        chat.drafts.entry(&key, cx).becomes(older);
        cx.notify();
    });
    cx.run_until_parked();
    restarted(&mut cx);
    lands(&mut cx, &elsewhere());
    let words = cx.field_text(&format!("{key}/editor"));
    assert_eq!(words.as_deref(), Some(SAID));
}

#[test]
fn words_the_store_refused_to_write_are_written_when_their_place_next_opens() {
    let refuses = Rc::new(std::cell::Cell::new(true));
    let store = refuses.clone();
    let (mut cx, _view, _talk) = open_on(sealed_here(), |cx| on_a_store_that_refuses(cx, &store));
    refuses.set(false);
    left_and_reopened(&mut cx);
    hears(&mut cx);
    refuses.set(true);
    cx.simulate_input(&editor(), SAID);
    cx.run_until_parked();
    refuses.set(false);
    left_and_reopened(&mut cx);
    restarted(&mut cx);
    assert_eq!(cx.field_text(&editor()).as_deref(), Some(SAID));
}

#[test]
fn words_the_store_refused_to_read_are_read_when_their_place_next_opens() {
    let refuses = Rc::new(std::cell::Cell::new(false));
    let store = refuses.clone();
    let (mut cx, _view, _talk) = open_on(sealed_here(), |cx| on_a_store_that_refuses(cx, &store));
    hears(&mut cx);
    cx.simulate_input(&editor(), SAID);
    cx.run_until_parked();
    refuses.set(true);
    restarted(&mut cx);
    assert_ne!(cx.field_text(&editor()).as_deref(), Some(SAID));
    refuses.set(false);
    left_and_reopened(&mut cx);
    assert_eq!(cx.field_text(&editor()).as_deref(), Some(SAID));
}

#[test]
fn words_typed_in_an_open_place_ride_the_snapshot() {
    let (mut cx, _view, _talk) = opened();
    cx.simulate_input(&editor(), "a question");
    cx.run_until_parked();
    let bytes = cx.snapshot().expect("a snapshot");
    assert!(String::from_utf8_lossy(&bytes).contains("a question"));
}

#[test]
fn a_draft_key_is_under_its_own_place_alone() {
    let under = crate::composer::Target::is_under;
    let here = place();
    let post = |thread| crate::composer::Target::Post {
        channel: here.clone(),
        thread,
    };
    let edit = crate::composer::Target::Edit {
        channel: here.clone(),
        seq: 4,
    };
    assert!(under(&post(None).key(), &here));
    assert!(under(&post(Some(9)).key(), &here));
    assert!(under(&edit.key(), &here));
    let channel = crate::composer::Target::channel_in;
    for key in [post(None).key(), post(Some(9)).key(), edit.key()] {
        assert_eq!(channel(&key), here);
    }
    let longer = format!("{here}1");
    assert!(!under(&format!("draft-{longer}"), &here));
}
