// voice-view on the view rig: the rooms to call across pages, a call from Talk to the agent's
// spoken reply, completions that land for a call already gone, and the ring notifier's bounds.
use std::cell::Cell;
use std::rc::Rc;

use chat::{Block, MsgRow, PageResponse, Principal, Span};
use view::methods::{NotifyPost, NotifySeen, Session, Submitted, VoiceItem};
use view::prelude::Query as Asked;
use view::testing::{TestAppContext, TestNotifier};
use voice::{Answer, Listed, Ring, Session as Row, Standing};

use super::*;
use crate::notifier::VoiceNotices;

const ME: u64 = 18;
const AGENT: u64 = 17;
const ROOM: &str = "dm-17-18";

fn applied() -> Submitted {
    Submitted::Applied {
        frame: [0; 32],
        until: 9,
        output: Vec::new(),
    }
}

fn row(seq: u64, author: u64, paragraphs: &[&str]) -> MsgRow {
    MsgRow {
        channel_id: ROOM.into(),
        seq,
        message_id: format!("m{seq}"),
        text: paragraphs.join(" "),
        blocks: paragraphs
            .iter()
            .map(|said| Block::Paragraph(vec![Span::plain(*said)]))
            .collect(),
        ..MsgRow::by(Principal::Account(author))
    }
}

fn session() -> Session {
    Session {
        connected: true,
        chain_id: "duckpond-725bcad1".into(),
        account: Some(ME),
        ..Session::default()
    }
}

fn open_row(query: voice::Query) -> voice::Reply {
    let voice::Query::Session { .. } = query else {
        panic!("the view reads its session alone: {query:?}");
    };
    voice::Reply::Session(Some(Row {
        by: ME,
        room: ROOM.into(),
        with: AGENT,
        answers: None,
        opened: 1,
        standing: Standing::Open {
            live: "sess_1".into(),
            answer: "v=0 answer".into(),
        },
    }))
}

fn chat_reply(query: chat::Query) -> chat::Reply {
    match query {
        chat::Query::MessageById { .. } => chat::Reply::Message(Some(row(5, ME, &["call"]))),
        chat::Query::Thread { .. } => chat::Reply::Thread {
            root: Some(row(5, ME, &["call"])),
            replies: PageResponse {
                height: 9,
                items: vec![
                    row(6, ME, &["ask"]),
                    row(
                        7,
                        AGENT,
                        &["It shipped this morning.", "Change 821, block 761900."],
                    ),
                ],
                next: None,
            },
        },
        _ => chat::Reply::PostedIn(PageResponse {
            height: 1,
            items: Vec::new(),
            next: None,
        }),
    }
}

fn said(start_ms: u64, delta: &str) -> String {
    format!(
        r#"{{"type":"session.input_transcript.delta","start_ms":{start_ms},"end_ms":{},"delta":"{delta}"}}"#,
        start_ms + 100
    )
}

fn delegated(id: &str, offset_ms: u64) -> String {
    format!(
        r#"{{"type":"session.delegation.created","offset_ms":{offset_ms},"delegation":{{"id":"{id}","type":"delegation","target":"client"}}}}"#
    )
}

fn rigged() -> TestAppContext {
    let mut cx = TestAppContext::new();
    cx.host().handle::<HostRandom>(|_| Ok(vec![0xab, 0xcd]));
    cx.host().handle::<Submit<VoiceProgram>>(|_| Ok(applied()));
    cx.host().handle::<Submit<chat::Chat>>(|_| Ok(applied()));
    cx.host().handle::<VoiceAnswerOffer>(|_| Ok(()));
    cx.host().handle::<VoiceSendEvent>(|_| Ok(()));
    cx.host()
        .handle::<Asked<VoiceProgram>>(|query| Ok(open_row(query)));
    cx.host()
        .handle::<Asked<chat::Chat>>(|query| Ok(chat_reply(query)));
    cx.open::<Voice>();
    cx.host().stream::<HostSession>().send(session());
    cx.run_until_parked();
    cx.host().stream::<HostRoute>().send(ROOM.into());
    cx.run_until_parked();
    cx
}

fn live(cx: &mut TestAppContext) {
    cx.simulate_click("talk");
    cx.run_until_parked();
    let call = cx.host().stream::<VoiceConnect>();
    call.send(VoiceItem::Offer {
        sdp: "v=0 offer".into(),
    });
    cx.run_until_parked();
    call.send(VoiceItem::Connected);
    cx.run_until_parked();
}

fn posts(cx: &TestAppContext) -> Vec<(String, Option<u64>)> {
    cx.host()
        .requests::<Submit<chat::Chat>>()
        .into_iter()
        .filter_map(|op| match op {
            chat::Op::Post { text, thread, .. } => Some((text, thread)),
            _ => None,
        })
        .collect()
}

#[test]
fn a_route_names_the_room_and_the_ring_it_answers() {
    assert_eq!(route_parts(""), (None, None));
    assert_eq!(route_parts("dm-17-18"), (Some(ROOM.into()), None));
    assert_eq!(
        route_parts("dm-17-18/back-1"),
        (Some(ROOM.into()), Some("back-1".into()))
    );
    assert_eq!(agent_of(ROOM, ME), Some(AGENT));
    assert_eq!(agent_of(ROOM, 21), None);
    assert_eq!(agent_of("general", ME), None);
}

#[test]
fn with_no_route_the_view_offers_the_direct_rooms_the_person_writes_in_on_every_page() {
    let mut cx = TestAppContext::new();
    cx.host().handle::<Asked<chat::Chat>>(|query| {
        let chat::Query::PostedIn { page, .. } = query else {
            panic!("the rooms are read with PostedIn: {query:?}");
        };
        let read = match page.after {
            None => PageResponse {
                height: 5,
                items: (0..ROOMS_PAGE).map(|n| format!("room-{n}")).collect(),
                next: Some(vec![1]),
            },
            Some(_) => PageResponse {
                height: 5,
                items: vec![ROOM.into(), "general".into(), "dm-18-21".into()],
                next: None,
            },
        };
        Ok(chat::Reply::PostedIn(read))
    });
    cx.open::<Voice>();
    cx.host().stream::<HostSession>().send(session());
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<Asked<chat::Chat>>().len(), 2);
    assert!(cx.has_text("Talk with account 17"), "{:?}", cx.texts());
    assert!(cx.has_text("Talk with account 21"), "{:?}", cx.texts());
    assert!(!cx.has_text("general"), "{:?}", cx.texts());
}

#[test]
fn a_call_relays_its_offer_posts_the_ask_to_the_agent_and_speaks_its_first_paragraph() {
    let mut cx = rigged();
    live(&mut cx);
    let [opened] = cx
        .host()
        .requests::<VoiceConnect>()
        .try_into()
        .expect("one call");
    assert_eq!(opened.channel, CHANNEL);
    let [open] = cx
        .host()
        .requests::<Submit<VoiceProgram>>()
        .try_into()
        .expect("one open");
    let voice::Op::Open {
        session,
        room,
        with,
        offer,
        ..
    } = open
    else {
        panic!("an open");
    };
    assert_eq!(
        (session.as_str(), room.as_str(), with, offer.as_str()),
        ("18.abcd", ROOM, AGENT, "v=0 offer")
    );
    let [answered] = cx
        .host()
        .requests::<VoiceAnswerOffer>()
        .try_into()
        .expect("one answer");
    assert_eq!(answered.sdp, "v=0 answer");
    let call = cx.host().stream::<VoiceConnect>();
    call.send(VoiceItem::Event(said(100, "Did the release ship?")));
    call.send(VoiceItem::Event(delegated("d1", 1000)));
    cx.run_until_parked();
    let texts = posts(&cx);
    assert_eq!(texts[0], ("🎙️ Voice call `18.abcd`".to_owned(), None));
    assert!(
        texts[1]
            .0
            .starts_with("**Voice ask** (call `18.abcd`): Did the release ship?")
    );
    assert_eq!(texts[1].1, Some(5));
    cx.host().stream::<Changes<chat::Chat>>().send(None);
    cx.run_until_parked();
    let [spoken] = cx
        .host()
        .requests::<VoiceSendEvent>()
        .try_into()
        .expect("one spoken reply");
    let spoken: serde_json::Value = serde_json::from_str(&spoken.event).unwrap();
    assert_eq!(spoken["type"], "session.commentary.append");
    assert_eq!(spoken["delegation_id"], "d1");
    assert_eq!(spoken["content"], "It shipped this morning.");
    cx.host().stream::<Changes<chat::Chat>>().send(None);
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<VoiceSendEvent>().len(), 1);
}

#[test]
fn a_session_opened_after_its_call_was_hung_up_is_closed_not_answered() {
    let mut cx = rigged();
    cx.host().never::<Submit<VoiceProgram>>();
    cx.simulate_click("talk");
    cx.run_until_parked();
    cx.host().stream::<VoiceConnect>().send(VoiceItem::Offer {
        sdp: "v=0 offer".into(),
    });
    cx.run_until_parked();
    cx.simulate_click("hang-up");
    cx.run_until_parked();
    cx.host().handle::<Submit<VoiceProgram>>(|_| Ok(applied()));
    cx.host().answer_held::<Submit<VoiceProgram>>();
    cx.run_until_parked();
    assert!(cx.has_text("Call ended: you hung up."), "{:?}", cx.texts());
    assert!(cx.host().requests::<VoiceAnswerOffer>().is_empty());
    let ops = cx.host().requests::<Submit<VoiceProgram>>();
    let closed = matches!(ops.last(), Some(voice::Op::Close { session }) if session == "18.abcd");
    assert!(closed, "{ops:?}");
}

#[test]
fn a_reply_read_for_a_call_that_ended_is_not_spoken_into_the_next() {
    let mut cx = rigged();
    live(&mut cx);
    cx.host().never::<Asked<chat::Chat>>();
    cx.host().stream::<Changes<chat::Chat>>().send(None);
    cx.run_until_parked();
    cx.simulate_click("hang-up");
    cx.run_until_parked();
    cx.simulate_click("talk");
    cx.run_until_parked();
    cx.host()
        .stream::<VoiceConnect>()
        .send(VoiceItem::Event(delegated("d-new", 10)));
    cx.run_until_parked();
    cx.host()
        .handle::<Asked<chat::Chat>>(|query| Ok(chat_reply(query)));
    cx.host().answer_held::<Asked<chat::Chat>>();
    cx.run_until_parked();
    assert!(cx.host().requests::<VoiceSendEvent>().is_empty());
}

fn listed(n: u64, answer: Option<Answer>) -> Listed {
    Listed {
        id: format!("r{n:02}"),
        ring: Ring {
            by: AGENT,
            to: ME,
            room: ROOM.into(),
            reason: "done".into(),
            at: n,
            answer,
        },
    }
}

#[test]
fn a_notifier_that_starts_with_more_rings_than_a_page_posts_every_one_and_withdraws_only_ended_ones()
 {
    let declined = Rc::new(Cell::new(false));
    let mut cx = TestNotifier::<VoiceNotices>::new();
    let ended = declined.clone();
    cx.host().handle::<Asked<VoiceProgram>>(move |query| {
        let voice::Query::Ringing { page, .. } = query else {
            panic!("the notifier reads rings alone: {query:?}");
        };
        let first = ended.get() as u64;
        let all: Vec<u64> = (first..17).collect();
        let from = page.after.map_or(0, |after| u64::from(after[0]) as usize);
        let limit = page.limit.unwrap_or(u64::MAX) as usize;
        let slice: Vec<u64> = all.iter().skip(from).take(limit).copied().collect();
        let after = from + slice.len();
        let next = (after < all.len()).then(|| vec![after as u8]);
        Ok(voice::Reply::Rings(voice::PageResponse {
            height: 1,
            items: slice.into_iter().map(|n| listed(n, None)).collect(),
            next,
        }))
    });
    let sessions = cx.host().stream::<HostSession>();
    cx.start();
    sessions.send(session());
    cx.run_until_parked();
    let posted: Vec<String> = cx
        .host()
        .requests::<NotifyPost>()
        .into_iter()
        .map(|notice| notice.tag)
        .collect();
    assert_eq!(posted.len(), 17);
    assert!(posted.contains(&"ring/r00".to_owned()));
    cx.host().stream::<Changes<VoiceProgram>>().send(None);
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<NotifyPost>().len(), 17);
    assert!(cx.host().requests::<NotifySeen>().is_empty());
    declined.set(true);
    cx.host().stream::<Changes<VoiceProgram>>().send(None);
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<NotifySeen>(),
        vec!["ring/r00".to_owned()]
    );
}

#[test]
fn a_read_of_the_rings_that_lands_after_a_newer_one_changes_nothing() {
    let height = Rc::new(Cell::new(1u64));
    let mut cx = TestNotifier::<VoiceNotices>::new();
    cx.host().never::<Asked<VoiceProgram>>();
    let sessions = cx.host().stream::<HostSession>();
    cx.start();
    sessions.send(session());
    cx.run_until_parked();
    let at = height.clone();
    cx.host().handle::<Asked<VoiceProgram>>(move |query| {
        let voice::Query::Ringing { .. } = query else {
            panic!("the notifier reads rings alone: {query:?}");
        };
        let rings = (0..at.get()).map(|n| listed(n, None)).collect();
        Ok(voice::Reply::Rings(voice::PageResponse {
            height: at.get(),
            items: rings,
            next: None,
        }))
    });
    height.set(2);
    cx.host().stream::<Changes<VoiceProgram>>().send(None);
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<NotifyPost>().len(), 2);
    height.set(1);
    cx.host().answer_held::<Asked<VoiceProgram>>();
    cx.run_until_parked();
    assert!(cx.host().requests::<NotifySeen>().is_empty());
    assert_eq!(cx.host().requests::<NotifyPost>().len(), 2);
}
