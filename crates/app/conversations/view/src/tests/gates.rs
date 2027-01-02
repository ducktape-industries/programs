//! Who may write where the conversation's program says: a closed one and a sealed one draw why in
//! place of the composer, and a room only chat could seal takes posts.
use super::*;
use conversations::{Posting, Readers};

pub(super) fn with_access(access: Access) -> TestAppContext {
    let talk = Talk::new();
    *talk.access.borrow_mut() = Some(access);
    let (cx, _view, _) = open_on(talk, |_| {});
    cx
}

#[test]
fn an_open_conversation_offers_its_composer() {
    let (cx, _view, _) = opened();
    assert!(cx.find("chat-room-write-refusal").is_none());
    assert!(cx.find("chat-room-compose").is_some());
}

#[test]
fn a_closed_conversation_says_it_takes_no_new_messages() {
    let cx = with_access(Access {
        posting: Posting::Closed,
        ..Access::OPEN
    });
    assert!(cx.find("chat-room-write-refusal").is_some());
    assert!(cx.has_text(&words::gate(&crate::session::Gate::Closed)));
}

#[test]
fn a_conversation_conversations_seals_is_not_written_here() {
    let talk = Talk::new();
    talk.sealing.borrow_mut().push(at().resource);
    let (cx, _view, _) = open_on(talk, |_| {});
    assert!(cx.has_text(&words::gate(&crate::session::Gate::Sealed)));
}

#[test]
fn a_room_chat_could_seal_but_has_not_takes_posts() {
    let cx = with_access(Access {
        group: Some(vec![7, 8]),
        readers: Readers::Peers(vec![7, 8]),
        ..Access::OPEN
    });
    assert!(cx.find("chat-room-write-refusal").is_none());
    assert!(cx.find("chat-room-compose").is_some());
}

#[test]
fn a_reader_without_an_account_is_gated_by_the_key_the_host_hands() {
    use crate::session::Gate;
    use view::methods::{HostShow, KeyState, Place};
    use view::nobody::Nobody;
    let (mut cx, view, _) = opened();
    let key = cx.host().stream::<view::methods::WatchKey>();
    cx.host().stream::<HostSession>().send(Session {
        account: None,
        ..session()
    });
    cx.run_until_parked();
    view.read(|chat| assert_eq!(chat.write_gate(), Some(Gate::Opening)));
    assert!(
        cx.find("chat-room-write-refusal").is_none(),
        "a notice while the key opens"
    );
    let cases = [
        (KeyState::Locked, Nobody::Locked),
        (KeyState::Password, Nobody::Locked),
        (
            KeyState::Failed("no keychain".into()),
            Nobody::KeyFailed("no keychain".into()),
        ),
        (KeyState::Absent, Nobody::ReadsOnly),
        (KeyState::Open("0102".into()), Nobody::NoAccount),
    ];
    for (state, nobody) in cases {
        let reads_only = nobody == Nobody::ReadsOnly;
        let gate = Gate::Nobody(nobody);
        key.send(state.clone());
        cx.run_until_parked();
        view.read(|chat| assert_eq!(chat.write_gate(), Some(gate), "{state:?}"));
        let is_told_why = cx.find("chat-room-write-refusal").is_some();
        assert_eq!(is_told_why, !reads_only, "{state:?}");
        assert!(cx.find("chat-room-compose").is_none(), "{state:?}");
    }
    cx.host().handle::<HostShow>(|_| Ok(()));
    cx.simulate_click("chat-room-unlock");
    assert_eq!(cx.host().requests::<HostShow>(), [Place::Account]);
}

#[test]
fn where_no_key_opens_a_reaction_is_read_and_none_is_offered() {
    use view::methods::{KeyState, WatchKey};
    let talk = Talk::new();
    talk.rows.borrow_mut()[2].reactions = vec![conversations::Reaction {
        emoji: "👍".to_owned(),
        count: 1,
        reacted_by_me: false,
    }];
    let (mut cx, _view, _) = open_on(talk, |_| {});
    let of_it = |part: &str| format!("chat-message-m3-{part}");
    let offered = ["reaction-add", "thumbs-up", "react"];
    for part in offered {
        assert!(cx.find(&of_it(part)).is_some(), "{part}");
    }
    cx.host().stream::<HostSession>().send(Session {
        account: None,
        ..session()
    });
    cx.run_until_parked();
    assert!(cx.find(&of_it("thumbs-up")).is_some(), "the key is opening");
    cx.host().stream::<WatchKey>().send(KeyState::Absent);
    cx.run_until_parked();
    for part in offered {
        assert!(cx.find(&of_it(part)).is_none(), "{part}");
    }
    assert!(cx.find(&of_it("reaction-👍")).is_some());
    assert!(cx.find(&of_it("more")).is_some());
}

fn closed_place() -> Address {
    let at = conversations::Resource::new("ducktape-industries/pages", "page", "8");
    Address::of(at)
}

fn goes_to(cx: &mut TestAppContext, at: &Address) {
    let route = conversations::link::path(at, None).join("/");
    cx.host().stream::<HostRoute>().send(route);
    cx.run_until_parked();
}

fn is_of_the_closed_one(asked: &conversations::Resource) -> bool {
    *asked == closed_place().resource
}

/// Of two places one is closed, with its first message saved. What is asked about a place waits
/// until `says` lets it be answered.
fn two_places(
    cx: &TestAppContext,
    talk: &Talk,
    says: impl Fn(&conversations::Resource) -> bool + 'static,
) {
    let talk = talk.clone();
    cx.host()
        .handle_or_hold::<Ask<::conversations::Conversations>>(move |query| {
            let (asked, reply) = match &query {
                conversations::Query::Access { resource } => {
                    let posting = match is_of_the_closed_one(resource) {
                        true => Posting::Closed,
                        false => Posting::Anyone,
                    };
                    let access = Access {
                        posting,
                        ..Access::OPEN
                    };
                    (resource, conversations::Reply::Access(Some(access)))
                }
                conversations::Query::SavedIn { resource, .. } => {
                    let saved = is_of_the_closed_one(resource).then_some(1);
                    let saved = page(saved.into_iter().collect());
                    (resource, conversations::Reply::SavedIn(saved))
                }
                _ => return Some(Ok(talk.answer(query))),
            };
            says(asked).then_some(Ok(reply))
        });
}

fn answers_what_it_held(cx: &mut TestAppContext, talk: &Talk) {
    two_places(cx, talk, |_| true);
    let host = cx.host();
    host.answer_held::<Ask<::conversations::Conversations>>();
    cx.run_until_parked();
}

fn stands_closed(cx: &TestAppContext, view: &Entity<Conversation>) {
    view.read(|chat| {
        assert_eq!(chat.write_gate(), Some(crate::session::Gate::Closed));
        assert!(chat.is_saved(1));
    });
    assert!(cx.find("chat-room-write-refusal").is_some());
}

fn stands_open(cx: &TestAppContext, view: &Entity<Conversation>, case: &str) {
    view.read(|chat| {
        assert_eq!(chat.write_gate(), None, "{case}");
        assert!(!chat.is_saved(1), "{case}");
    });
    assert!(cx.find("chat-room-write-refusal").is_none(), "{case}");
    let written = cx.field_text(&format!("draft-{}/editor", place()));
    assert_eq!(written.as_deref(), Some("See you at noon"), "{case}");
}

fn writes_at_an_open_place() -> (TestAppContext, Entity<Conversation>, Talk) {
    let (mut cx, view, talk) = opened();
    cx.simulate_input(&format!("draft-{}/editor", place()), "See you at noon");
    cx.run_until_parked();
    (cx, view, talk)
}

#[test]
fn what_is_answered_about_the_place_left_is_said_of_no_other_place() {
    for the_open_one_is_answered_first in [true, false] {
        let (mut cx, view, talk) = writes_at_an_open_place();
        two_places(&cx, &talk, move |asked| {
            the_open_one_is_answered_first && !is_of_the_closed_one(asked)
        });
        goes_to(&mut cx, &closed_place());
        view.read(|chat| assert_eq!(chat.write_gate(), None, "nobody has said that it is closed"));
        goes_to(&mut cx, &at());
        answers_what_it_held(&mut cx, &talk);
        let case = format!("the open one is answered first: {the_open_one_is_answered_first}");
        stands_open(&cx, &view, &case);
        goes_to(&mut cx, &closed_place());
        stands_closed(&cx, &view);
        goes_to(&mut cx, &at());
        stands_open(&cx, &view, &case);
    }
}

#[test]
fn a_place_that_closes_as_a_person_leaves_it_closes_no_other_place() {
    let (mut cx, view, talk) = writes_at_an_open_place();
    goes_to(&mut cx, &closed_place());
    view.read(|chat| assert_eq!(chat.write_gate(), None, "it is open still"));
    two_places(&cx, &talk, |asked| !is_of_the_closed_one(asked));
    // a block moved the answer, and the node has yet to say what it is now
    let node = cx.host().stand::<::conversations::Conversations>();
    node.could_not_answer();
    cx.run_until_parked();
    goes_to(&mut cx, &at());
    answers_what_it_held(&mut cx, &talk);
    stands_open(&cx, &view, "the other one closed meanwhile");
    goes_to(&mut cx, &closed_place());
    stands_closed(&cx, &view);
}
