//! A call made from a direct room, or from a huddle in one or in an encrypted room, is written at its
//! session's own place: what it says of that before and while it goes on, and what it leaves the
//! person to find.
use view::methods::{ReadPlace, Unseen};

use super::*;

const SAID: &str = "What the agent is asked in a call, and what it answers, isn't encrypted. Anyone who reads this network can read it.";

fn header(cx: &TestAppContext) -> conversations::Address {
    let posted = cx.host().requests::<Submit<conversations::Conversations>>();
    match posted.into_iter().next() {
        Some(conversations::Op::PostText { at, .. }) => at,
        other => panic!("the call's header is its first post: {other:?}"),
    }
}

fn into_a_huddle(route: &str) -> TestAppContext {
    let (mut cx, _, _) = rigged_in_a_huddle();
    cx.host().stream::<HostRoute>().send(route.into());
    cx.run_until_parked();
    cx
}

fn called_into(mut cx: TestAppContext) -> TestAppContext {
    cx.simulate_click("room-dm-17-18");
    cx.run_until_parked();
    cx.simulate_click("talk");
    cx.run_until_parked();
    let call = cx.host().stream::<VoiceJoinRoom>();
    call.send(VoiceItem::Offer {
        sdp: "v=0 offer".into(),
    });
    cx.run_until_parked();
    call.send(VoiceItem::Connected);
    cx.run_until_parked();
    cx
}

#[test]
fn a_call_from_a_direct_room_is_written_at_its_own_place_and_says_who_can_read_it_throughout() {
    let mut cx = rigged();
    assert!(cx.has_text(SAID), "before Talk: {:?}", cx.texts());
    live(&mut cx);
    assert!(cx.has_text(SAID), "while it goes on: {:?}", cx.texts());
    assert_eq!(header(&cx), conversations::Address::of(the_calls_place()));
    cx.host().stream::<HostRoute>().send("dm-18-21".into());
    cx.run_until_parked();
    assert!(cx.has_text(SAID), "whatever is picked: {:?}", cx.texts());
}

#[test]
fn a_room_with_a_person_says_nothing_of_who_reads_a_call() {
    let mut cx = rigged();
    cx.host().stream::<HostRoute>().send("dm-18-21".into());
    cx.run_until_parked();
    assert!(!cx.has_text(SAID), "{:?}", cx.texts());
}

#[test]
fn a_huddle_in_a_direct_room_asks_at_the_calls_own_place_and_one_in_a_channel_in_the_channel() {
    let cx = called_into(into_a_huddle("huddle/call-1/dm-17-18/40"));
    assert_eq!(header(&cx), conversations::Address::of(the_calls_place()));
    assert!(cx.has_text(SAID), "{:?}", cx.texts());
    let cx = called_into(into_a_huddle("huddle/call-1/team/40"));
    let in_the_huddles_thread = conversations::Address::in_thread(chat::room("team"), Some(40));
    assert_eq!(header(&cx), in_the_huddles_thread);
    assert!(!cx.has_text(SAID), "{:?}", cx.texts());
}

fn in_an_encrypted_team(query: conversations::Query) -> conversations::Reply {
    match query {
        conversations::Query::Group { resource } if resource == chat::room("team") => {
            conversations::Reply::Group(Some(conversations::Group {
                group_id: vec![1],
                epoch: 0,
                leaves: Vec::new(),
                behind: false,
                seated: Vec::new(),
            }))
        }
        query => chat_reply(query),
    }
}

fn owned_by_the_agent(query: chat::Query) -> chat::Reply {
    let seats = matches!(query, chat::Query::Seated { .. });
    match huddle_room(query) {
        chat::Reply::Channel(Some(mut info)) => {
            info.channel.owner = Principal::Account(AGENT);
            chat::Reply::Channel(Some(info))
        }
        _ if seats => chat::Reply::Seated(Vec::new()),
        reply => reply,
    }
}

#[test]
fn a_huddle_in_an_encrypted_channel_asks_at_the_calls_own_place_and_says_who_can_read_it() {
    let (mut cx, _, _) = rigged_in_a_huddle();
    cx.host()
        .handle::<Asked<conversations::Conversations>>(|query| Ok(in_an_encrypted_team(query)));
    cx.host()
        .handle::<Asked<chat::Chat>>(|query| Ok(owned_by_the_agent(query)));
    drawn_in_the_call(&mut cx);
    assert!(cx.has_text(SAID), "before a pick: {:?}", cx.texts());
    cx.simulate_click("room-dm-17-18");
    cx.run_until_parked();
    let call = cx.host().stream::<VoiceJoinRoom>();
    call.send(VoiceItem::Offer {
        sdp: "v=0 offer".into(),
    });
    cx.run_until_parked();
    call.send(VoiceItem::Connected);
    cx.run_until_parked();
    assert_eq!(header(&cx), conversations::Address::of(the_calls_place()));
    assert!(cx.has_text(SAID), "while it goes on: {:?}", cx.texts());
}

#[test]
fn an_agent_picked_before_the_huddles_room_is_read_is_called_once_it_is() {
    let (mut cx, _, _) = rigged_in_a_huddle();
    cx.host().never::<Asked<conversations::Conversations>>();
    cx.host()
        .stream::<HostRoute>()
        .send("huddle/call-1/team/40".into());
    cx.run_until_parked();
    cx.simulate_click("room-dm-17-18");
    cx.run_until_parked();
    cx.simulate_click("talk");
    cx.run_until_parked();
    let called = |cx: &TestAppContext| cx.host().requests::<VoiceJoinRoom>().len();
    assert_eq!(called(&cx), 0, "it is not known where the call is written");
    cx.host()
        .handle::<Asked<conversations::Conversations>>(|query| Ok(in_an_encrypted_team(query)));
    cx.host()
        .answer_held::<Asked<conversations::Conversations>>();
    cx.run_until_parked();
    assert_eq!(called(&cx), 1, "no second press");
}

#[test]
fn an_answer_the_call_showed_is_told_read_and_its_thread_opens_at_the_calls_place() {
    let (mut cx, voice) = rigged_view();
    let later = Error::new("later", "not yet");
    cx.host()
        .handle::<Asked<conversations::Conversations>>(move |query| match query {
            conversations::Query::RepliesBetween { .. } => Err(later.clone()),
            query => Ok(chat_reply(query)),
        });
    live(&mut cx);
    let call = cx.host().stream::<VoiceConnect>();
    call.send(VoiceItem::Event(delegated("c1", "What shipped?")));
    cx.run_until_parked();
    assert!(cx.host().requests::<TellShown>().is_empty());
    cx.host()
        .handle::<Asked<conversations::Conversations>>(|query| Ok(chat_reply(query)));
    cx.host().stand::<conversations::Conversations>().moved();
    cx.run_until_parked();
    let place = conversations::Address::of(the_calls_place());
    assert_eq!(
        cx.host().requests::<TellShown>(),
        [ReadPlace {
            conversation: conversations::link::path(&place, None).join("/"),
            read_to: 5,
            threads: vec![(5, 7)],
            since: 0,
            unseen: Unseen::default(),
        }]
    );
    let link = cx.update(&voice, |voice, _, _| voice.thread_link());
    let link = ducklink::Link::parse(&link.expect("the call has a thread")).unwrap();
    assert_eq!(link.program, conversations::PROGRAM);
    let path: Vec<&str> = link.tail.iter().map(String::as_str).collect();
    let thread = conversations::Address::in_thread(the_calls_place(), Some(5));
    assert_eq!(conversations::link::of(&path), Some((thread, None)));
}

#[test]
fn a_reply_the_call_did_not_show_stays_unread() {
    let mut cx = rigged();
    live(&mut cx);
    assert!(spoken(&cx).is_empty(), "nothing asked waited on it");
    assert!(cx.host().requests::<TellShown>().is_empty());
}
