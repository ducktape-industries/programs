//! A conversation in a link's card, on a phone and in a window: what it is about, how its agent stands and
//! what was last said there, and nothing of the screen it has in the app.
use super::conversation::{
    INVOICES, answered_once, asked_a_person, at, calls, clock, failed, in_general, returns, says,
    tells, tells_none, told, under_way,
};
use super::*;
use view::methods::{Framing, FramingGiven};

const PHONE: (f32, f32) = (342., 281.);
const WINDOW: (f32, f32) = (760., 300.);
const CARD: &str = "agents-card";
const IN_GENERAL: &str = "12/chat/general";

/// What stands around a conversation on its own screen, or is pressed there.
const THE_SCREENS_OWN: [&str; 11] = [
    "agents",
    "agents-list-pane",
    "conversation-tabs",
    "conversation-back",
    "conversation-usage",
    "conversation-write",
    "conversation-write-to",
    "conversation-hours",
    "conversation-before-head",
    "conversation-answer",
    "conversation-again",
];

fn link_to(id: u64) -> String {
    harness::conversation_path(SCOUT, id).join("/")
}

fn unframed(net: Net, (width, height): (f32, f32)) -> TestAppContext {
    let (mut cx, _) = seated_in(TestAppContext::new(), net, EDDY, |cx| {
        let _ = cx.host().stream::<FramingGiven>();
        cx.simulate_resize(width, height);
        cx.open_dressed::<Agents>(work::by_work);
        cx.simulate_touch((width, height) == PHONE);
    });
    cx.host().stream::<ChainHeads>().send(Head {
        height: 9010,
        time: NOW,
        ..Head::default()
    });
    cx.run_until_parked();
    cx
}

/// The card of a link, told what it is and what frames it, before anything is answered.
fn is_told(cx: &TestAppContext, route: &str) {
    cx.host().stream::<HostRoute>().send(route.into());
    let given = view::Given {
        inline: true,
        titled: true,
        ..view::Given::default()
    };
    cx.host().stream::<FramingGiven>().send(Framing {
        given: given.to_bytes(),
        ..Framing::default()
    });
}

fn unfolded(net: Net, size: (f32, f32), route: &str) -> TestAppContext {
    let mut cx = unframed(net, size);
    is_told(&cx, route);
    cx.run_until_parked();
    cx
}

fn shows_nothing_of_the_screen(cx: &TestAppContext) {
    for part in THE_SCREENS_OWN {
        assert!(cx.find(part).is_none(), "{part}: {:?}", cx.texts());
    }
    assert!(cx.back_handler().is_none(), "nothing leads back in a card");
    let card = cx.style(CARD);
    assert!(card.size.height.is_none(), "it is as tall as what it holds");
}

fn a_question_in_a_room() -> Net {
    let mut net = Net::default();
    let frames = vec![
        at(8, 12, in_general(1, "Why is **payments** slow?")),
        at(8, 20, calls(2, "forge_log")),
        at(8, 21, returns(3, 2, "", false)),
        at(8, 24, says(4, "The timeout was cut to 0.8 s.")),
    ];
    conversation::holds(&mut net, 7, frames);
    let row = net.threads.iter_mut().find(|row| row.id == 7);
    row.expect("the conversation in general").asking = Asking::Idle;
    net
}

#[test]
fn work_under_way_says_what_it_is_about_what_is_done_now_and_what_was_last_said() {
    for size in [PHONE, WINDOW] {
        let cx = unfolded(under_way(), size, &link_to(INVOICES));
        tells(
            &cx,
            CARD,
            &[
                "Send invoices",
                "42",
                "Active",
                "Working now",
                "reading a file",
                "The dates come from the ledger.",
            ],
        );
        tells_none(&cx, CARD, &["Before that", "Made", "**", "duck://"]);
        shows_nothing_of_the_screen(&cx);
    }
}

#[test]
fn a_link_to_where_an_agent_was_asked_shows_what_was_asked_and_its_answer() {
    for size in [PHONE, WINDOW] {
        let cx = unfolded(a_question_in_a_room(), size, IN_GENERAL);
        tells(
            &cx,
            CARD,
            &[
                "Eddy",
                &format!("in #general, {}", clock(8, 12)),
                "Why is payments slow?",
                &format!("Answered {}", clock(8, 24)),
                "The timeout was cut to 0.8 s.",
            ],
        );
        shows_nothing_of_the_screen(&cx);
    }
}

#[test]
fn a_conversation_that_waits_for_the_reader_shows_what_it_asked_them() {
    for size in [PHONE, WINDOW] {
        let net = asked_a_person(|program, _| (program == task::PROGRAM).then_some(EDDY));
        let cx = unfolded(net, size, &link_to(INVOICES));
        tells(
            &cx,
            CARD,
            &[
                "Waits for your answer",
                "Scout",
                "to Eddy in #general",
                "Which day do they go out?",
            ],
        );
        shows_nothing_of_the_screen(&cx);
    }
}

#[test]
fn a_conversation_that_stopped_says_why_and_what_was_last_said_there() {
    for size in [PHONE, WINDOW] {
        let net = failed("invalid_request_error: prompt is too long");
        let cx = unfolded(net, size, &link_to(INVOICES));
        tells(
            &cx,
            CARD,
            &[
                "Stopped on an error",
                "invalid_request_error: prompt is too long",
                "Ada",
                "Send the invoices on time",
            ],
        );
        shows_nothing_of_the_screen(&cx);
    }
}

#[test]
fn a_conversation_opens_its_card_once_in_whatever_order_its_answers_land() {
    for size in [PHONE, WINDOW] {
        for is_last_first in [false, true] {
            let room = (a_question_in_a_room(), IN_GENERAL.to_owned(), "The timeout");
            let task = (told(answered_once()), link_to(INVOICES), "go out on");
            for (net, route, said) in [room, task] {
                let mut cx = unframed(net, size);
                is_told(&cx, &route);
                cx.opens_in_one_move(is_last_first);
                let is_said = cx.texts().iter().any(|text| text.contains(said));
                assert!(is_said, "{said}: {:?}", cx.texts());
            }
        }
    }
}

#[test]
fn a_link_that_leads_to_no_conversation_says_so() {
    for size in [PHONE, WINDOW] {
        let cx = unfolded(Net::default(), size, "12/chat/nowhere");
        let nowhere = "Scout has no conversation in a chat room yet.";
        assert_eq!(cx.texts(), [nowhere]);
        shows_nothing_of_the_screen(&cx);
        let cx = unfolded(Net::default(), size, &link_to(999));
        tells(&cx, CARD, &["No such conversation"]);
        shows_nothing_of_the_screen(&cx);
    }
}

#[test]
fn a_link_to_anything_else_opens_its_screen() {
    for size in [PHONE, WINDOW] {
        let cx = unfolded(Net::default(), size, "12");
        assert!(cx.find(CARD).is_none());
        assert!(cx.has_text("Scout"), "{:?}", cx.texts());
    }
}

#[test]
fn an_act_refused_on_an_agents_screen_in_a_card_is_said_on_that_screen() {
    for size in [PHONE, WINDOW] {
        let mut cx = unfolded(Net::default(), size, "12");
        cx.host()
            .refuse::<Submit<Identity>>(program::code::UNAUTHORIZED, "account 7 may not");
        match size == PHONE {
            true => presses(&mut cx, &["agent-actions", "agent-sheet-suspend"]),
            false => from_menu(&mut cx, "suspend"),
        }
        assert!(cx.find("agents-notice").is_some(), "{:?}", cx.texts());
        assert!(cx.find(CARD).is_none(), "it is no answer to the link");
        assert!(cx.has_text("Scout"), "{:?}", cx.texts());
    }
}

#[test]
fn a_conversation_opened_from_another_screen_in_a_card_keeps_its_page_and_way_back() {
    for size in [PHONE, WINDOW] {
        let mut cx = unfolded(a_question_in_a_room(), size, "12");
        presses(&mut cx, &["agent-conversations", "thread-7"]);
        assert!(cx.find(CARD).is_none(), "{:?}", cx.texts());
        assert!(cx.find("conversation-tabs").is_some(), "{:?}", cx.texts());
    }
}

#[test]
fn nothing_is_drawn_until_the_host_says_what_frames_it() {
    for size in [PHONE, WINDOW] {
        let mut cx = unframed(under_way(), size);
        let route = link_to(INVOICES);
        cx.host().stream::<HostRoute>().send(route);
        cx.run_until_parked();
        let root = &cx.styles()[cx.root().style().expect("the root is styled")];
        assert!(root.size.height.is_none(), "it would take the whole card");
        assert!(cx.root().children().is_empty(), "{:?}", cx.texts());
    }
}
