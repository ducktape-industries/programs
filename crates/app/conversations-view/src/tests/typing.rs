//! What one person types shows to whoever reads the same place: both ends name the live room the
//! program grants a resource, and a place under a part keeps its typing to itself.
use super::attachments::{elsewhere, go};
use super::*;
use conversations::{Op, typing_room};
use program::live::Grant;
use view::methods::LiveTracks;
use view::testing::Relay;

struct Reading {
    cx: TestAppContext,
    view: Entity<Conversation>,
    talk: Talk,
}

impl Reading {
    fn of(account: u64, relay: &Relay) -> Reading {
        Reading::in_talk(Talk::new(), account, relay)
    }

    fn in_talk(talk: Talk, account: u64, relay: &Relay) -> Reading {
        let (mut cx, view, talk) = open_on(talk, |cx| {
            roster(cx, vec![person(1, "ada"), person(2, "bo")]);
            relay.link(cx);
        });
        let account = Some(account);
        let signed_in = Session {
            account,
            ..session()
        };
        cx.host().stream::<HostSession>().send(signed_in);
        cx.run_until_parked();
        Reading { cx, view, talk }
    }

    fn asked_for_grants(&self) -> usize {
        let posted = self.talk.posted.borrow();
        let prepares = posted.iter().filter_map(|op| match op {
            Op::PrepareLive { resource } => Some(resource),
            _ => None,
        });
        prepares
            .inspect(|named| assert_eq!(**named, at().resource))
            .count()
    }

    fn sees_typing(&mut self) -> bool {
        self.cx.run_until_parked();
        self.cx.has_text(&crate::words::TYPING)
    }
}

fn as_the_program_grants() -> Grant {
    Grant {
        publish: vec!["typing/{account}/*".into()],
        subscribe: vec!["typing/*".into()],
    }
}

#[test]
fn what_one_person_types_shows_to_another_once_the_program_grants_the_room() {
    let relay = Relay::new();
    let room = typing_room(&at().resource);
    relay.hold(&room);
    let mut ada = Reading::of(1, &relay);
    let mut bo = Reading::of(2, &relay);
    let watched = bo.cx.host().requests::<LiveTracks>();
    assert!(watched.iter().all(|asked| *asked == room), "{watched:?}");
    assert!(bo.asked_for_grants() > 0);
    relay.grant(&room, None, as_the_program_grants());
    let editor = format!("draft-{}/editor", place());
    ada.cx.simulate_input(&editor, "hello");
    ada.cx.run_until_parked();
    assert!(bo.sees_typing(), "{:?}", bo.cx.texts());
    assert!(!ada.sees_typing(), "nobody is told of their own typing");
}

#[test]
fn a_place_another_part_shares_a_room_with_shows_its_own_typing_alone() {
    let relay = Relay::new();
    relay.grant(&typing_room(&at().resource), None, as_the_program_grants());
    let mut ada = Reading::of(1, &relay);
    let mut bo = Reading::of(2, &relay);
    go(&mut bo.cx, &bo.view, &elsewhere());
    let editor = format!("draft-{}/editor", place());
    ada.cx.simulate_input(&editor, "hello");
    ada.cx.run_until_parked();
    assert!(!bo.sees_typing(), "{:?}", bo.cx.texts());
    go(&mut bo.cx, &bo.view, &at());
    assert!(bo.sees_typing(), "{:?}", bo.cx.texts());
}

#[test]
fn a_granted_room_opened_again_asks_the_chain_for_nothing() {
    let relay = Relay::new();
    relay.hold(&typing_room(&at().resource));
    relay.grant(&typing_room(&at().resource), None, as_the_program_grants());
    let mut ada = Reading::of(1, &relay);
    go(&mut ada.cx, &ada.view, &elsewhere());
    go(&mut ada.cx, &ada.view, &at());
    assert_eq!(ada.asked_for_grants(), 0);
}

#[test]
fn a_room_that_is_not_there_yet_is_asked_no_typing_until_it_opens() {
    let relay = Relay::new();
    relay.hold(&typing_room(&at().resource));
    let talk = Talk::new();
    *talk.access.borrow_mut() = None;
    let mut ada = Reading::in_talk(talk, 1, &relay);
    let editor = format!("draft-{}/editor", place());
    ada.cx.simulate_input(&editor, "hello");
    ada.cx.run_until_parked();
    assert_eq!(ada.asked_for_grants(), 0);
    *ada.talk.access.borrow_mut() = Some(Access::OPEN);
    moved(&mut ada.cx);
    ada.cx.run_until_parked();
    assert!(ada.asked_for_grants() > 0);
}
