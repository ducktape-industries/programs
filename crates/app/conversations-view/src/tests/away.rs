//! A room opened while no node is reached: the game stands where its rows would, over why, and leaves
//! when they are read.
use super::*;
use std::cell::Cell;
use view::host::Error;
use view::methods::{ChainHeads, Head, refusal};

const TITLE: &str = "Can't connect to testnet right now";

struct Away {
    cx: TestAppContext,
    refused: Rc<Cell<Option<&'static str>>>,
}

fn opened_while(code: &'static str, touch: bool) -> Away {
    let refused = Rc::new(Cell::new(Some(code)));
    let (talk, says) = (Talk::new(), refused.clone());
    let answering = talk.clone();
    let (mut cx, _, _) = open_on(talk, move |cx| {
        cx.host()
            .handle::<Ask<::conversations::Conversations>>(move |query| match says.get() {
                Some(code) => Err(Error::new(code, "connection refused")),
                None => Ok(answering.answer(query)),
            });
    });
    cx.simulate_touch(touch);
    cx.run_until_parked();
    Away { cx, refused }
}

impl Away {
    fn plays(&self) -> bool {
        self.cx.find("hurdles").is_some()
    }

    fn head(&mut self, height: u64) {
        self.cx.host().stream::<ChainHeads>().send(Head {
            height,
            ..Head::default()
        });
        self.cx.run_until_parked();
    }
}

#[test]
fn a_room_no_node_was_reached_for_shows_the_game_until_its_rows_are_read() {
    for touch in [false, true] {
        for code in [refusal::RPC_CLIENT, refusal::NOT_CONNECTED] {
            let mut away = opened_while(code, touch);
            assert!(away.plays(), "{:?}", away.cx.texts());
            assert!(away.cx.has_text(TITLE), "{:?}", away.cx.texts());
            assert!(!away.cx.has_text("connection refused"));
            assert_eq!(
                away.cx.style("chat-away-game").margin.right,
                Some((-view::design::bar_room(touch)).into()),
                "it runs under the scroller's bar to the pane's side"
            );
            away.refused.set(None);
            away.head(2);
            assert!(!away.plays());
            assert!(!away.cx.has_text(TITLE));
            assert!(away.cx.has_text("a third"), "{:?}", away.cx.texts());
        }
    }
}

#[test]
fn a_round_goes_on_while_the_room_is_asked_again_and_refused_again() {
    let mut away = opened_while(refusal::RPC_CLIENT, false);
    away.cx.simulate_focus("hurdles");
    away.cx.simulate_key_down("hurdles", "space");
    away.cx.run_until_parked();
    assert!(away.cx.has_text("00000"), "{:?}", away.cx.texts());
    away.head(2);
    assert!(away.cx.has_text("00000"), "{:?}", away.cx.texts());
}

#[test]
fn a_refusal_a_node_gave_is_said_in_its_own_words() {
    let away = opened_while("not_found", false);
    assert!(!away.plays());
    assert!(
        away.cx.has_text("connection refused"),
        "{:?}",
        away.cx.texts()
    );
}

#[test]
fn a_room_that_holds_its_messages_keeps_them_while_no_node_is_reached() {
    let (mut cx, _, _) = opened_with(|_| {});
    cx.host()
        .refuse::<Ask<::conversations::Conversations>>(refusal::RPC_CLIENT, "connection refused");
    moved(&mut cx);
    assert!(cx.has_text("a third"), "{:?}", cx.texts());
    assert!(cx.find("hurdles").is_none());
}
