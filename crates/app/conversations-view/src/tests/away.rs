//! A room while no node is reached: the game stands where its rows would, over why, and leaves when they
//! are read, and what is written meanwhile says when it goes out.
use super::full_width::{at_a_desk, drawn, page_wide};
use super::linked::NOW;
use super::writing::post_at;
use super::*;
use conversations::frame::Given;
use std::cell::Cell;
use view::host::Error;
use view::methods::{ChainHeads, FrameAsk, Head, HostNetworkAway, NetworkAway, refusal};

const TITLE: &str = "Can't connect to testnet right now";
const GOES_OUT: &str = "Goes out once testnet opens again. testnet's computer doesn't answer";

struct Away {
    cx: TestAppContext,
    view: Entity<Conversation>,
    refused: Rc<Cell<Option<&'static str>>>,
}

fn opened_while(code: &'static str, touch: bool) -> Away {
    let refused = Rc::new(Cell::new(Some(code)));
    let (talk, says) = (Talk::new(), refused.clone());
    let answering = talk.clone();
    let (mut cx, view, _) = open_on(talk, move |cx| {
        cx.host()
            .handle::<Ask<::conversations::Conversations>>(move |query| match says.get() {
                Some(code) => Err(Error::new(code, "connection refused")),
                None => Ok(answering.answer(query)),
            });
    });
    cx.simulate_touch(touch);
    cx.run_until_parked();
    Away { cx, view, refused }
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

fn network(cx: &mut TestAppContext, is_away: bool) {
    let says = is_away.then(|| NetworkAway {
        title: "testnet's computer doesn't answer".into(),
        note: "It is asleep, off or not on the internet.".into(),
    });
    cx.host().stream::<HostNetworkAway>().send(says);
    cx.run_until_parked();
}

fn times_said(cx: &TestAppContext) -> usize {
    (cx.texts().iter()).filter(|text| *text == GOES_OUT).count()
}

fn writes(cx: &mut TestAppContext, view: &Entity<Conversation>, words: &str) {
    let place = Address::of(a_page()).place_key();
    post_at(cx, view, &place, None, words);
}

#[test]
fn a_post_written_while_the_network_is_away_says_when_it_goes_out_until_the_network_is_back() {
    let on_each = [false, true].map(|touch| [(touch, false), (touch, true)]);
    for (touch, full_width) in on_each.into_iter().flatten() {
        let prepare = |cx: &mut TestAppContext| {
            cx.host().never::<Submit<::conversations::Conversations>>();
        };
        let (mut cx, view) = match touch {
            true => drawn(full_width, page_wide(), Talk::new(), prepare),
            false => at_a_desk(full_width, Talk::new(), prepare),
        };
        network(&mut cx, true);
        writes(&mut cx, &view, "see you at nine");
        writes(&mut cx, &view, "bring the keys");
        let [first, _] = waiting_ids(&view).try_into().expect("two posts wait");
        let is_sending = |cx: &TestAppContext| {
            let dots = format!("delivery-{first}-sending");
            cx.find(&dots).is_some()
        };
        let once_under_a_name = if full_width { 2 } else { 1 };
        assert_eq!(times_said(&cx), once_under_a_name, "{:?}", cx.texts());
        assert!(!is_sending(&cx), "nothing goes anywhere yet");
        network(&mut cx, false);
        assert_eq!(times_said(&cx), 0, "touch {touch}, full width {full_width}");
        assert!(is_sending(&cx));
        network(&mut cx, true);
        assert_eq!(times_said(&cx), once_under_a_name);
        assert!(!is_sending(&cx));
    }
}

#[test]
fn a_post_that_waits_says_what_the_app_finds_out_of_the_silence_meanwhile() {
    for touch in [false, true] {
        let mut away = opened_while(refusal::RPC_CLIENT, touch);
        network(&mut away.cx, true);
        away.cx
            .host()
            .never::<Submit<::conversations::Conversations>>();
        let view = away.view.clone();
        post_at(&mut away.cx, &view, &place(), None, "see you at nine");
        assert_eq!(times_said(&away.cx), 1, "{:?}", away.cx.texts());
        let since = "No reply since 9:41 AM from the computer “press”";
        away.cx
            .host()
            .stream::<HostNetworkAway>()
            .send(Some(NetworkAway {
                title: since.into(),
                note: "Once it is back, testnet opens by itself.".into(),
            }));
        away.cx.run_until_parked();
        let says = format!("Goes out once testnet opens again. {since}");
        assert!(away.cx.has_text(&says), "{:?}", away.cx.texts());
        assert_eq!(times_said(&away.cx), 0, "touch {touch}");
    }
}

#[test]
fn a_post_that_waits_for_its_places_seal_says_when_it_goes_out() {
    let talk = Talk::new();
    talk.seal_unheard.set(true);
    let (mut cx, view, _) = open_on(talk, |_| {});
    network(&mut cx, true);
    post_at(&mut cx, &view, &place(), None, "see you at nine");
    assert_eq!(times_said(&cx), 1, "{:?}", cx.texts());
    let dots = format!("delivery-{}-sending", waiting_id(&view));
    assert!(cx.find(&dots).is_none(), "nothing goes anywhere yet");
}

#[test]
fn a_post_written_in_a_room_never_read_stands_in_the_games_place() {
    for touch in [false, true] {
        let mut away = opened_while(refusal::RPC_CLIENT, touch);
        network(&mut away.cx, true);
        away.cx
            .host()
            .never::<Submit<::conversations::Conversations>>();
        assert!(away.plays(), "touch {touch}");
        let view = away.view.clone();
        let intro = "This is the very beginning of #qa.";
        away.cx.update(&view, |chat, _, cx| {
            chat.intro = Some(intro.into());
            cx.notify();
        });
        post_at(&mut away.cx, &view, &place(), None, "see you at nine");
        for height in [2, 3] {
            assert!(!away.plays(), "touch {touch}: {:?}", away.cx.texts());
            assert!(!away.cx.has_text(intro), "nothing was read above it");
            assert!(away.cx.has_text("see you at nine"), "touch {touch}");
            assert_eq!(times_said(&away.cx), 1, "touch {touch}");
            away.head(height);
        }
        away.refused.set(None);
        away.head(4);
        assert!(away.cx.has_text("a third"), "{:?}", away.cx.texts());
        assert!(away.cx.has_text("see you at nine"), "touch {touch}");
        assert!(away.cx.has_text(intro), "touch {touch}");
    }
}

#[test]
fn a_post_that_waits_heads_its_run_so_its_words_stand_beside_a_name() {
    let talk = Talk::new();
    talk.rows.replace(vec![MsgRow {
        time: NOW,
        ..row(1, 7, "hello")
    }]);
    let (mut cx, view, _) = open_on(talk, |cx| {
        cx.host().never::<Submit<::conversations::Conversations>>();
    });
    cx.host().stream::<ChainHeads>().send(Head {
        time: NOW + 60_000,
        ..Head::default()
    });
    cx.run_until_parked();
    post_at(&mut cx, &view, &place(), None, "are you there?");
    let author = format!("chat-message-{}-author", waiting_id(&view));
    assert!(cx.find(&author).is_none(), "it goes on from the one above");
    network(&mut cx, true);
    assert!(cx.find(&author).is_some());
    assert_eq!(times_said(&cx), 1, "{:?}", cx.texts());
}

#[test]
fn a_sealed_post_wears_no_lock_while_it_waits_for_the_network() {
    for touch in [false, true] {
        let (mut cx, view, _) = sealed::on_a(touch, sealed::sealed_talk(), sealed::opens);
        cx.host().never::<FrameAsk>();
        network(&mut cx, true);
        let send = match touch {
            true => "send".to_owned(),
            false => format!("draft-{}/send", place()),
        };
        let id = sealed::own_sent_by(&mut cx, &view, &send);
        let lock = format!("chat-message-{id}-lock");
        assert!(cx.find(&lock).is_none());
        assert_eq!(times_said(&cx), 1, "touch {touch}: {:?}", cx.texts());
        network(&mut cx, false);
        assert!(cx.find(&lock).is_some());
        assert_eq!(times_said(&cx), 0);
    }
}

#[test]
fn a_post_that_waits_is_heard_with_when_it_goes_out() {
    let (mut cx, view, _) = opened_with(|cx| {
        cx.host().never::<Submit<::conversations::Conversations>>();
    });
    network(&mut cx, true);
    post_at(&mut cx, &view, &place(), None, "see you at nine");
    let heard = view.read(|chat| {
        let messages = chat.messages(Pane::Timeline);
        let post = messages.last().expect("the post is drawn");
        crate::heard::line(chat, Pane::Timeline, post, Vec::new()).to_string()
    });
    assert!(heard.contains(GOES_OUT), "{heard}");
}

#[test]
fn names_that_could_not_be_read_are_said_over_messages_and_not_beside_a_read_that_failed_too() {
    for (touch, fails) in [(false, false), (false, true), (true, false), (true, true)] {
        for alone in [None, Some(2)] {
            let (mut cx, view, _) = opened_with(|cx| {
                let (host, why) = (cx.host(), "connection refused");
                host.refuse::<Ask<Identity>>("not_found", why);
                if fails {
                    host.refuse::<Ask<::conversations::Conversations>>("not_found", why);
                }
            });
            cx.simulate_touch(touch);
            if let Some(root) = alone {
                cx.host().stream::<FramingGiven>().send(Framing {
                    given: conversations::frame::encode(&Given::default()),
                    hears: false,
                    ..Framing::default()
                });
                cx.host()
                    .stream::<HostRoute>()
                    .send(a_whole_page_thread(root));
                cx.run_until_parked();
            }
            view.read(|chat| {
                assert_eq!(chat.alone(), alone);
                assert_eq!(chat.names().name(&Principal::Account(7)), None);
            });
            cx.run_until_parked();
            view.read(|chat| assert!(chat.accounts.refused().is_some()));
            let is_said = cx.find("chat-names-unread").is_some();
            let shown = format!("touch {touch}, {alone:?}: {:?}", cx.texts());
            assert_eq!(is_said, !fails, "{shown}");
        }
    }
}
