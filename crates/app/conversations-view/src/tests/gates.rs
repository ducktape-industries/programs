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
