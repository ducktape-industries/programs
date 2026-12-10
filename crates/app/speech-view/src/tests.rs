// speech-view on the view rig: the rooms to call across pages, a call from Talk to the agent's
// spoken reply, completions that land for a call already gone, and the ring notifier's bounds.
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chat::{PageResponse, Principal};
use conversations::{Block, MsgRow, Span};
use speech::{Listed, Ring, RingAnswer, Session as Row, Standing};
use view::methods::{
    AudioDevices, ChainHeads, Head, LiveSendObject, NotifyPost, NotifySeen, Session, Submitted,
    VoiceItem,
};
use view::prelude::Query as Asked;
use view::testing::{TestAppContext, TestNotifier};

use super::*;
use crate::notifier::VoiceNotices;

mod screens;

const ME: u64 = 18;
const AGENT: u64 = 17;
const ROOM: &str = "dm-17-18";
const NODE: [u8; 32] = [7; 32];
const SEALED_OFFER: &[u8] = b"age-encryption.org/v1\noffer";
const SEALED_ANSWER: &[u8] = b"age-encryption.org/v1\nanswer";

fn applied() -> Submitted {
    Submitted::Applied {
        frame: [0; 32],
        until: 9,
        output: Vec::new(),
    }
}

fn row(seq: u64, author: u64, paragraphs: &[&str]) -> MsgRow {
    MsgRow {
        root_key: chat::room(ROOM).key(),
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

fn open_row(query: speech::Query) -> speech::Reply {
    open_row_billed(query, 0)
}

fn open_row_billed(query: speech::Query, this_call_billed: u64) -> speech::Reply {
    if let speech::Query::Spending = query {
        return speech::Reply::Spending(speech::Spending {
            owner: ME,
            budget_cents: Some(1000),
            billed_seconds: 600 + this_call_billed,
        });
    }
    if let speech::Query::Serving { .. } = query {
        return speech::Reply::Serving(PageResponse {
            height: 1,
            items: vec![speech::Served {
                node: NODE.to_vec(),
                endpoint: speech::Endpoint {
                    url: "https://api.example.org/v1/live/sessions".into(),
                    sealed: b"age-encryption.org/v1\nkey".to_vec(),
                },
            }],
            next: None,
        });
    }
    if let speech::Query::Setup = query {
        return speech::Reply::Setup(ASK_CHIEF_SETUP.trim_end().into());
    }
    let speech::Query::Session { .. } = query else {
        panic!("the view reads its serving node, session, spending and setup alone: {query:?}");
    };
    speech::Reply::Session(Some(Row {
        by: ME,
        room: ROOM.into(),
        with: AGENT,
        answers: None,
        opened: 1,
        standing: Standing::Answered {
            live: "sess_1".into(),
            sealed: SEALED_ANSWER.to_vec(),
        },
    }))
}

fn chat_reply(query: conversations::Query) -> conversations::Reply {
    match query {
        conversations::Query::MessageById { .. } => {
            conversations::Reply::Message(Some(row(5, ME, &["call"])))
        }
        conversations::Query::Thread { .. } => conversations::Reply::Thread {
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
        _ => conversations::Reply::PostedIn(PageResponse {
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

fn delegated(call_id: &str, question: &str) -> String {
    let arguments = serde_json::json!({ "question": question }).to_string();
    let item = serde_json::json!({ "type": "function_call", "call_id": call_id, "name": talk::ASK_CHIEF, "arguments": arguments });
    serde_json::json!({ "type": "response.event", "delegation_id": "r1", "event": { "type": "response.output_item.done", "item": item } }).to_string()
}

fn spoken(cx: &TestAppContext) -> Vec<serde_json::Value> {
    sent(cx)
        .into_iter()
        .filter(|event| event["type"] == "session.instructions.append")
        .collect()
}

fn answering(draft: &str) -> harness::Reply {
    let activity = harness::Activity {
        agent: AGENT,
        conversation: 1,
        place: harness::Place::Thread {
            channel: ROOM.into(),
            root: 5,
        },
        state: harness::ActivityState::Answering,
        text: draft.into(),
        tools: harness::PageResponse {
            height: 9,
            items: Vec::new(),
            next: None,
        },
    };
    harness::Reply::PostedWork(harness::PageResponse {
        height: 9,
        items: vec![harness::PostedWork {
            activity,
            message: None,
            posting: Some("toolu_post".into()),
        }],
        next: None,
    })
}

fn named(query: identity::Query) -> identity::Reply {
    let identity::Query::Profile { number } = query else {
        panic!("the view reads names one profile at a time");
    };
    let name = match number {
        AGENT => "chief",
        21 => "tech",
        _ => return identity::Reply::Profile(None),
    };
    identity::Reply::Profile(Some(identity::Profile {
        number,
        name: name.into(),
        kind: kind_of(number),
    }))
}

fn kind_of(number: u64) -> identity::Kind {
    match number {
        AGENT => identity::Kind::Program {
            category: identity::Category::Agent,
            manager: ME,
            script: None,
            standing: identity::Standing::Active,
        },
        _ => identity::Kind::User,
    }
}

fn output(id: &str, kind: AudioKind) -> AudioDevice {
    AudioDevice {
        id: id.into(),
        name: id.into(),
        default: kind == AudioKind::Speaker,
        kind,
    }
}

fn speakers(outputs: Vec<AudioDevice>) -> AudioDevices {
    AudioDevices {
        inputs: Vec::new(),
        outputs,
    }
}

fn a_phone_on(playing: Option<AudioKind>) -> AudioDevices {
    let listed = |id: &str, kind: AudioKind| AudioDevice {
        default: playing == Some(kind),
        ..output(id, kind)
    };
    speakers(vec![
        listed("speaker", AudioKind::Speaker),
        listed("earpiece", AudioKind::Earpiece),
    ])
}

fn a_phone_playing_where_it_was_routed(cx: &mut TestAppContext) {
    let playing = Rc::new(RefCell::new(AudioKind::Speaker));
    let routed = playing.clone();
    cx.host().handle::<VoiceOutputRoute>(move |ask| {
        *routed.borrow_mut() = match ask.output.as_deref() {
            Some("earpiece") => AudioKind::Earpiece,
            _ => AudioKind::Speaker,
        };
        Ok(())
    });
    cx.host()
        .handle::<MicrophoneDevices>(move |_| Ok(a_phone_on(Some(*playing.borrow()))));
}

fn routed(cx: &TestAppContext) -> Vec<Option<String>> {
    cx.host()
        .requests::<VoiceOutputRoute>()
        .into_iter()
        .map(|ask| ask.output)
        .collect()
}

fn rigged() -> TestAppContext {
    rigged_view().0
}

fn rigged_view() -> (TestAppContext, Entity<Voice>) {
    let mut cx = TestAppContext::new();
    let this_call_billed = Rc::new(Cell::new(0));
    let billing = this_call_billed.clone();
    cx.host().handle::<HostRandom>(|_| Ok(vec![0xab, 0xcd]));
    cx.host().handle::<Submit<SpeechProgram>>(move |op| {
        if let speech::Op::Bill { seconds, .. } = op {
            billing.set(seconds.to_owned());
        }
        Ok(applied())
    });
    cx.host()
        .handle::<Submit<conversations::Conversations>>(|_| Ok(applied()));
    cx.host().handle::<VoiceSealOffer>(|_| {
        Ok(VoiceSealed {
            offer: SEALED_OFFER.to_vec(),
            to: vec![9; 32],
        })
    });
    cx.host().handle::<VoiceAcceptAnswer>(|_| Ok(()));
    cx.host().handle::<VoiceSendEvent>(|_| Ok(()));
    cx.host().handle::<VoiceFarewellEvent>(|_| Ok(()));
    cx.host().handle::<OpAllow>(|_| Ok(()));
    cx.host().handle::<MicrophoneDevices>(|_| {
        Ok(speakers(vec![output("built-in", AudioKind::Speaker)]))
    });
    cx.host().handle::<VoiceOutputRoute>(|_| Ok(()));
    cx.host().handle::<Asked<SpeechProgram>>(move |query| {
        Ok(open_row_billed(query, this_call_billed.get()))
    });
    cx.host()
        .handle::<Asked<conversations::Conversations>>(|query| Ok(chat_reply(query)));
    cx.host()
        .handle::<Asked<identity::Identity>>(|query| Ok(named(query)));
    cx.host()
        .handle::<Asked<harness::Harness>>(|_| Ok(working(None)));
    let voice = cx.open::<Voice>();
    cx.host().stream::<HostSession>().send(session());
    cx.run_until_parked();
    cx.host().stream::<HostRoute>().send(ROOM.into());
    cx.run_until_parked();
    (cx, voice)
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

fn working(tool: Option<&str>) -> harness::Reply {
    let items = tool
        .map(|tool| harness::PostedWork {
            activity: harness::Activity {
                agent: AGENT,
                conversation: 1,
                place: harness::Place::Thread {
                    channel: ROOM.into(),
                    root: 5,
                },
                state: harness::ActivityState::Tools,
                text: String::new(),
                tools: harness::PageResponse {
                    height: 9,
                    items: vec![harness::ActivityTool {
                        id: "t1".into(),
                        name: tool.into(),
                        state: harness::CallState::Writing,
                    }],
                    next: None,
                },
            },
            message: None,
            posting: None,
        })
        .into_iter()
        .collect();
    harness::Reply::PostedWork(harness::PageResponse {
        height: 9,
        items,
        next: None,
    })
}

fn sent(cx: &TestAppContext) -> Vec<serde_json::Value> {
    cx.host()
        .requests::<VoiceSendEvent>()
        .into_iter()
        .map(|send| serde_json::from_str(&send.event).unwrap())
        .collect()
}

fn posts(cx: &TestAppContext) -> Vec<(String, Option<u64>)> {
    cx.host()
        .requests::<Submit<conversations::Conversations>>()
        .into_iter()
        .filter_map(|op| match op {
            conversations::Op::PostText { at, text, .. } => Some((text, at.thread())),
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
    assert_eq!(other_of(ROOM, ME), Some(AGENT));
    assert_eq!(other_of(ROOM, 21), None);
    assert_eq!(other_of("general", ME), None);
}

#[test]
fn with_no_route_the_view_offers_the_agents_the_person_writes_to_on_every_page() {
    let mut cx = TestAppContext::new();
    cx.host()
        .handle::<Asked<conversations::Conversations>>(|query| {
            let conversations::Query::PostedIn { page, .. } = query else {
                panic!("the rooms are read with PostedIn: {query:?}");
            };
            let read = match page.after {
                None => PageResponse {
                    height: 5,
                    items: (0..ROOMS_PAGE)
                        .map(|n| chat::room(&format!("room-{n}")))
                        .collect(),
                    next: Some(vec![1]),
                },
                Some(_) => PageResponse {
                    height: 5,
                    items: vec![
                        chat::room(ROOM),
                        chat::room("general"),
                        chat::room("dm-18-21"),
                    ],
                    next: None,
                },
            };
            Ok(conversations::Reply::PostedIn(read))
        });
    cx.host()
        .handle::<Asked<SpeechProgram>>(|query| Ok(open_row(query)));
    cx.host()
        .handle::<Asked<identity::Identity>>(|query| Ok(named(query)));
    cx.open::<Voice>();
    cx.host().stream::<HostSession>().send(session());
    cx.run_until_parked();
    assert_eq!(
        cx.host()
            .requests::<Asked<conversations::Conversations>>()
            .len(),
        2
    );
    assert!(cx.has_text("chief"), "{:?}", cx.texts());
    assert!(!cx.has_text("tech"), "{:?}", cx.texts());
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
        .requests::<Submit<SpeechProgram>>()
        .try_into()
        .expect("one open");
    let [sealing] = cx
        .host()
        .requests::<VoiceSealOffer>()
        .try_into()
        .expect("one offer sealed");
    assert_eq!(
        (sealing.node.as_slice(), sealing.program.as_str()),
        (NODE.as_slice(), speech::PROGRAM)
    );
    let speech::Op::Open {
        session,
        room,
        with,
        node,
        offer,
        to,
        ..
    } = open
    else {
        panic!("an open");
    };
    assert_eq!(
        (session.as_str(), room.as_str(), with),
        ("18.abcd", ROOM, AGENT)
    );
    assert_eq!(
        (node, offer, to),
        (NODE.to_vec(), SEALED_OFFER.to_vec(), vec![9; 32])
    );
    let [accepted] = cx
        .host()
        .requests::<VoiceAcceptAnswer>()
        .try_into()
        .expect("one answer accepted");
    assert_eq!(accepted.sealed, SEALED_ANSWER);
    let call = cx.host().stream::<VoiceConnect>();
    call.send(VoiceItem::Event(said(100, "Did the release ship?")));
    call.send(VoiceItem::Event(delegated("c1", "Did the release ship?")));
    cx.run_until_parked();
    let texts = posts(&cx);
    assert_eq!(texts[0], (talk::root_post("18.abcd"), None));
    assert!(texts[0].0.contains("Answer each ask in this thread"));
    assert_eq!(
        texts[1],
        (
            "**Voice ask** (call `18.abcd`): Did the release ship?".to_owned(),
            Some(5)
        )
    );
    cx.host()
        .stream::<Changes<conversations::Conversations>>()
        .send(None);
    cx.run_until_parked();
    let [said] = spoken(&cx).try_into().expect("one spoken reply");
    assert_eq!(said["delegation_id"], serde_json::Value::Null);
    let content = said["content"].as_str().unwrap();
    assert!(content.ends_with(": It shipped this morning."), "{content}");
    cx.host()
        .stream::<Changes<conversations::Conversations>>()
        .send(None);
    cx.run_until_parked();
    assert_eq!(spoken(&cx).len(), 1);
}

#[test]
fn a_session_opened_after_its_call_was_hung_up_is_closed_not_answered() {
    let mut cx = rigged();
    cx.host().never::<Submit<SpeechProgram>>();
    cx.simulate_click("talk");
    cx.run_until_parked();
    cx.host().stream::<VoiceConnect>().send(VoiceItem::Offer {
        sdp: "v=0 offer".into(),
    });
    cx.run_until_parked();
    cx.simulate_click("hang-up");
    cx.run_until_parked();
    cx.host().handle::<Submit<SpeechProgram>>(|_| Ok(applied()));
    cx.host().answer_held::<Submit<SpeechProgram>>();
    cx.run_until_parked();
    assert!(cx.has_text("Call ended"), "{:?}", cx.texts());
    assert!(cx.has_text("You hung up"), "{:?}", cx.texts());
    assert!(cx.host().requests::<VoiceAcceptAnswer>().is_empty());
    let ops = cx.host().requests::<Submit<SpeechProgram>>();
    let closed = matches!(ops.last(), Some(speech::Op::Close { session }) if session == "18.abcd");
    assert!(closed, "{ops:?}");
}

#[test]
fn a_reply_read_for_a_call_that_ended_is_not_spoken_into_the_next() {
    let mut cx = rigged();
    live(&mut cx);
    cx.host().never::<Asked<conversations::Conversations>>();
    cx.host()
        .stream::<Changes<conversations::Conversations>>()
        .send(None);
    cx.run_until_parked();
    cx.simulate_click("hang-up");
    cx.run_until_parked();
    cx.host().stream::<VoiceConnect>().send(VoiceItem::Closed {
        reason: "hung up".into(),
    });
    cx.run_until_parked();
    cx.simulate_click("talk");
    cx.run_until_parked();
    cx.host()
        .stream::<VoiceConnect>()
        .send(VoiceItem::Event(delegated("c-new", "Anything new?")));
    cx.run_until_parked();
    cx.host()
        .handle::<Asked<conversations::Conversations>>(|query| Ok(chat_reply(query)));
    cx.host()
        .answer_held::<Asked<conversations::Conversations>>();
    cx.run_until_parked();
    assert!(spoken(&cx).is_empty());
}

fn listed(n: u64, answer: Option<RingAnswer>) -> Listed {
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
    cx.host().handle::<Asked<SpeechProgram>>(move |query| {
        let speech::Query::Ringing { page, .. } = query else {
            panic!("the notifier reads rings alone: {query:?}");
        };
        let first = ended.get() as u64;
        let all: Vec<u64> = (first..17).collect();
        let from = page.after.map_or(0, |after| u64::from(after[0]) as usize);
        let limit = page.limit.unwrap_or(u64::MAX) as usize;
        let slice: Vec<u64> = all.iter().skip(from).take(limit).copied().collect();
        let after = from + slice.len();
        let next = (after < all.len()).then(|| vec![after as u8]);
        Ok(speech::Reply::Rings(speech::PageResponse {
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
    cx.host().stream::<Changes<SpeechProgram>>().send(None);
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<NotifyPost>().len(), 17);
    assert!(cx.host().requests::<NotifySeen>().is_empty());
    declined.set(true);
    cx.host().stream::<Changes<SpeechProgram>>().send(None);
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
    cx.host().never::<Asked<SpeechProgram>>();
    let sessions = cx.host().stream::<HostSession>();
    cx.start();
    sessions.send(session());
    cx.run_until_parked();
    let at = height.clone();
    cx.host().handle::<Asked<SpeechProgram>>(move |query| {
        let speech::Query::Ringing { .. } = query else {
            panic!("the notifier reads rings alone: {query:?}");
        };
        let rings = (0..at.get()).map(|n| listed(n, None)).collect();
        Ok(speech::Reply::Rings(speech::PageResponse {
            height: at.get(),
            items: rings,
            next: None,
        }))
    });
    height.set(2);
    cx.host().stream::<Changes<SpeechProgram>>().send(None);
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<NotifyPost>().len(), 2);
    height.set(1);
    cx.host().answer_held::<Asked<SpeechProgram>>();
    cx.run_until_parked();
    assert!(cx.host().requests::<NotifySeen>().is_empty());
    assert_eq!(cx.host().requests::<NotifyPost>().len(), 2);
}

#[test]
fn the_agents_live_work_shows_as_a_working_row_under_the_ask() {
    let mut cx = rigged();
    cx.host()
        .handle::<Asked<harness::Harness>>(|_| Ok(working(Some("forge_log"))));
    live(&mut cx);
    let call = cx.host().stream::<VoiceConnect>();
    call.send(VoiceItem::Event(said(100, "Did the release ship?")));
    call.send(VoiceItem::Event(delegated("c1", "Did the release ship?")));
    cx.run_until_parked();
    for line in [
        "Asked",
        "Did the release ship?",
        "Working",
        "forge_log",
        "You",
    ] {
        assert!(cx.has_text(line), "{line}: {:?}", cx.texts());
    }
}

#[test]
fn the_voice_speaks_each_finished_sentence_of_the_agents_forming_answer_once() {
    let mut cx = rigged();
    let draft = Rc::new(RefCell::new(String::new()));
    let drafting = draft.clone();
    cx.host()
        .handle::<Asked<harness::Harness>>(move |_| Ok(answering(&drafting.borrow())));
    let standing = cx.host().stand::<harness::Harness>();
    live(&mut cx);
    let call = cx.host().stream::<VoiceConnect>();
    call.send(VoiceItem::Event(delegated("c1", "Did the release ship?")));
    cx.run_until_parked();
    for written in ["It ship", "It shipped. Change 8", "It shipped. Change 82"] {
        *draft.borrow_mut() = written.to_owned();
        standing.moved();
        cx.run_until_parked();
    }
    let said: Vec<String> = spoken(&cx)
        .into_iter()
        .map(|event| event["content"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].ends_with(": It shipped."), "{said:?}");
    assert!(
        cx.has_text("writing: It shipped. Change 82"),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn hanging_up_asks_the_service_to_close_then_bills_its_final_seconds_and_closes() {
    let mut cx = rigged();
    live(&mut cx);
    let call = cx.host().stream::<VoiceConnect>();
    call.send(VoiceItem::Event(
        r#"{"type":"session.usage.updated","usage":{"seconds":12.4}}"#.into(),
    ));
    cx.run_until_parked();
    let live = format!("Live · 0:12 · {}", crate::dollars(crate::cents(12_400)));
    assert!(cx.has_text(&live), "{:?}", cx.texts());
    cx.simulate_click("hang-up");
    cx.run_until_parked();
    assert_eq!(sent(&cx).last().unwrap()["type"], "session.close");
    assert!(cx.has_text("Hanging up"), "{:?}", cx.texts());
    call.send(VoiceItem::Event(
        r#"{"type":"session.closed","reason":"close_requested","usage":{"seconds":61.25}}"#.into(),
    ));
    cx.run_until_parked();
    let ops = cx.host().requests::<Submit<SpeechProgram>>();
    let billed = ops
        .iter()
        .any(|op| matches!(op, speech::Op::Bill { session, seconds: 62 } if session == "18.abcd"));
    let closed = matches!(ops.last(), Some(speech::Op::Close { session }) if session == "18.abcd");
    assert!(billed, "{ops:?}");
    assert!(closed, "{ops:?}");
    let ended = posts(&cx).into_iter().any(|(text, thread)| {
        text.starts_with("**Voice call `18.abcd` ended:** You hung up.") && thread == Some(5)
    });
    assert!(ended, "{:?}", posts(&cx));
    assert!(cx.has_text("Call ended"), "{:?}", cx.texts());
}

#[test]
fn the_cost_line_shows_this_call_what_voice_spent_and_what_is_left_of_the_top_up() {
    let mut cx = rigged();
    live(&mut cx);
    cx.host().stream::<VoiceConnect>().send(VoiceItem::Event(
        r#"{"type":"session.usage.updated","usage":{"seconds":61.25}}"#.into(),
    ));
    cx.run_until_parked();
    cx.host().stream::<Changes<SpeechProgram>>().send(None);
    cx.run_until_parked();
    for line in [
        "This call (voice audio)",
        "Live · 1:01 · $0.05",
        "$0.05",
        "$0.55 of $10.00",
        "≈ $9.45",
        "Counts calls made in voice only, at $0.05 a minute of audio.",
    ] {
        assert!(cx.has_text(line), "{line}: {:?}", cx.texts());
    }
    assert!(
        cx.has_text("Budget"),
        "the owner sets the budget: {:?}",
        cx.texts()
    );
}

#[test]
fn a_reply_language_picked_during_the_call_is_told_to_the_model_as_silent_context() {
    let mut cx = rigged();
    live(&mut cx);
    cx.simulate_click("voice-language-Korean");
    cx.run_until_parked();
    let told = sent(&cx);
    let told = told.last().unwrap();
    assert_eq!(told["type"], "session.thinking.append");
    assert_eq!(told["content"], "From now on, speak Korean.");
    assert!(told["delegation_id"].is_null());
}

#[test]
fn debug_shows_each_event_that_crossed_and_the_session_ids() {
    let mut cx = rigged();
    live(&mut cx);
    cx.host().stream::<VoiceConnect>().send(VoiceItem::Event(
        r#"{"type":"session.usage.updated","usage":{"seconds":1}}"#.into(),
    ));
    cx.run_until_parked();
    assert!(!cx.has_text("received session.usage.updated"));
    cx.simulate_click("voice-debug");
    cx.run_until_parked();
    for line in ["received session.usage.updated", "18.abcd", "sess_1"] {
        assert!(cx.has_text(line), "{line}: {:?}", cx.texts());
    }
}

#[test]
fn a_phone_call_shows_where_the_host_plays_it_and_moves_at_a_press() {
    let mut cx = rigged();
    a_phone_playing_where_it_was_routed(&mut cx);
    live(&mut cx);
    for line in ["Plays on", "Speaker", "Earpiece"] {
        assert!(cx.has_text(line), "{line}: {:?}", cx.texts());
    }
    cx.simulate_click("voice-output-speaker");
    cx.run_until_parked();
    assert!(
        routed(&cx).is_empty(),
        "the call plays on the speaker already"
    );
    cx.simulate_click("voice-output-earpiece");
    cx.run_until_parked();
    cx.simulate_click("voice-output-speaker");
    cx.run_until_parked();
    assert_eq!(
        routed(&cx),
        [Some("earpiece".to_owned()), Some("speaker".to_owned())]
    );
}

#[test]
fn a_call_on_a_headset_picks_neither_and_speaker_moves_it_to_the_loudspeaker() {
    let mut cx = rigged();
    cx.host()
        .handle::<MicrophoneDevices>(|_| Ok(a_phone_on(None)));
    live(&mut cx);
    cx.simulate_click("voice-output-speaker");
    cx.run_until_parked();
    assert_eq!(routed(&cx), [Some("speaker".to_owned())]);
}

#[test]
fn a_call_whose_host_lists_no_earpiece_offers_no_choice_of_speaker() {
    let mut cx = rigged();
    live(&mut cx);
    assert!(!cx.has_text("Earpiece"), "{:?}", cx.texts());
}

#[test]
fn a_speaker_the_host_refuses_to_switch_to_is_a_problem_on_the_call() {
    let mut cx = rigged();
    cx.host()
        .handle::<MicrophoneDevices>(|_| Ok(a_phone_on(Some(AudioKind::Speaker))));
    cx.host()
        .refuse::<VoiceOutputRoute>(view::methods::refusal::HOST_FAULT, "the earpiece is gone");
    live(&mut cx);
    cx.simulate_click("voice-output-earpiece");
    cx.run_until_parked();
    let told = cx
        .texts()
        .iter()
        .any(|text| text.contains("the earpiece is gone"));
    assert!(told, "{:?}", cx.texts());
}

#[test]
fn the_shipped_setup_delegates_through_ask_chief_speaks_english_yields_to_the_person_and_names_its_voice()
 {
    let setup: serde_json::Value = serde_json::from_str(ASK_CHIEF_SETUP).unwrap();
    assert_eq!(setup["delegation"]["type"], "responses");
    let tools = setup["delegation"]["responses"]["tools"]
        .as_array()
        .unwrap();
    let named: Vec<&str> = tools
        .iter()
        .filter_map(|tool| tool["name"].as_str())
        .collect();
    assert_eq!(named, [talk::ASK_CHIEF, talk::HANG_UP]);
    assert_eq!(
        setup["audio"]["output"]["voice"]["id"],
        "voice_6af85b8e68a081919a4e655868263c80"
    );
    let told = setup["instructions"].as_str().unwrap();
    for said in [
        "Only speech addressed to you counts",
        "Speak English.",
        "switch to it",
        "Interruption policy",
        "while you speak your answer",
        "You are chief",
        "word for word",
    ] {
        assert!(told.contains(said), "{said}: {told}");
    }
    assert!(
        !told.contains("asking chief"),
        "the voice never narrates a handoff: {told}"
    );
    let backend = setup["delegation"]["responses"]["instructions"]
        .as_str()
        .unwrap();
    assert!(
        backend.contains("never for speech that wasn't addressed to you"),
        "{backend}"
    );
}

#[test]
fn the_owners_call_writes_the_shipped_setup_before_it_opens_when_speech_holds_another() {
    let mut cx = rigged();
    cx.host()
        .handle::<Asked<SpeechProgram>>(|query| match query {
            speech::Query::Setup => Ok(speech::Reply::Setup(r#"{"model":"gpt-live-1"}"#.into())),
            query => Ok(open_row(query)),
        });
    live(&mut cx);
    let ops = cx.host().requests::<Submit<SpeechProgram>>();
    let set = ops.iter().position(
        |op| matches!(op, speech::Op::SetSetup { setup } if setup == ASK_CHIEF_SETUP.trim_end()),
    );
    let open = ops
        .iter()
        .position(|op| matches!(op, speech::Op::Open { .. }));
    assert!(
        matches!((set, open), (Some(set), Some(open)) if set < open),
        "{ops:?}"
    );
}

#[test]
fn a_live_call_ends_when_the_agent_closes_its_session() {
    let mut cx = rigged();
    live(&mut cx);
    cx.host()
        .handle::<Asked<SpeechProgram>>(|query| match query {
            speech::Query::Session { .. } => Ok(speech::Reply::Session(Some(Row {
                by: ME,
                room: ROOM.into(),
                with: AGENT,
                answers: None,
                opened: 1,
                standing: Standing::Closed { at: 2 },
            }))),
            query => Ok(open_row(query)),
        });
    cx.host().stream::<Changes<SpeechProgram>>().send(None);
    cx.run_until_parked();
    assert!(cx.has_text("Call ended"), "{:?}", cx.texts());
    assert!(cx.has_text("the call was closed"), "{:?}", cx.texts());
}

#[test]
fn a_speech_feed_that_ends_mid_call_is_followed_again_once_a_block_and_a_close_still_ends_the_call()
{
    let mut cx = rigged();
    live(&mut cx);
    let changes = cx.host().stream::<Changes<SpeechProgram>>();
    let heads = cx.host().stream::<ChainHeads>();
    changes.end_refused("refused", "the node refused the watch");
    cx.run_until_parked();
    assert!(!cx.has_text("Call ended"), "{:?}", cx.texts());
    assert!(shows(&cx, "the node refused the watch"), "{:?}", cx.texts());
    assert_eq!(changes.subscriptions(), 0);
    for _ in 0..3 {
        heads.send(Head::default());
        cx.run_until_parked();
        assert_eq!(changes.subscriptions(), 1);
        changes.end_refused("refused", "the node refused the watch");
        cx.run_until_parked();
        assert_eq!(changes.subscriptions(), 0);
    }
    let told = cx
        .texts()
        .iter()
        .filter(|text| text.contains("the node refused the watch"))
        .count();
    assert_eq!(told, 1, "{:?}", cx.texts());
    heads.send(Head::default());
    cx.run_until_parked();
    assert_eq!(changes.subscriptions(), 1);
    cx.host()
        .handle::<Asked<SpeechProgram>>(|query| match query {
            speech::Query::Session { .. } => Ok(speech::Reply::Session(Some(Row {
                by: ME,
                room: ROOM.into(),
                with: AGENT,
                answers: None,
                opened: 1,
                standing: Standing::Closed { at: 2 },
            }))),
            query => Ok(open_row(query)),
        });
    changes.send(None);
    cx.run_until_parked();
    assert!(cx.has_text("Call ended"), "{:?}", cx.texts());
}

#[test]
fn the_voice_calling_hang_up_ends_the_call_as_the_hang_up_button_does() {
    let mut cx = rigged();
    live(&mut cx);
    let item = serde_json::json!({ "type": "function_call", "call_id": "c9", "name": talk::HANG_UP, "arguments": "{}" });
    let called = serde_json::json!({ "type": "response.event", "delegation_id": "r1", "event": { "type": "response.output_item.done", "item": item } });
    cx.host()
        .stream::<VoiceConnect>()
        .send(VoiceItem::Event(called.to_string()));
    cx.run_until_parked();
    let told = sent(&cx);
    assert_eq!(told.last().unwrap()["type"], "session.close");
    assert!(cx.has_text("Hanging up"), "{:?}", cx.texts());
}

#[test]
fn a_top_up_is_read_in_dollars_and_nothing_clears_it() {
    assert_eq!(budget_cents("10"), Ok(Some(1000)));
    assert_eq!(budget_cents(" $12.50 "), Ok(Some(1250)));
    assert_eq!(budget_cents(""), Ok(None));
    assert!(budget_cents("ten").is_err());
    assert!(budget_cents("-3").is_err());
}

#[test]
fn a_call_that_ends_before_its_thread_exists_posts_its_asks_and_its_end_once_it_does() {
    let mut cx = rigged();
    cx.host().never::<Submit<conversations::Conversations>>();
    live(&mut cx);
    let call = cx.host().stream::<VoiceConnect>();
    call.send(VoiceItem::Event(said(100, "Check the release.")));
    call.send(VoiceItem::Event(delegated("c1", "Check the release.")));
    call.send(VoiceItem::Event(said(1500, "Thanks, bye.")));
    call.send(VoiceItem::Closed {
        reason: "the other side hung up".into(),
    });
    cx.run_until_parked();
    assert!(cx.has_text("Call ended"), "{:?}", cx.texts());
    cx.host()
        .handle::<Submit<conversations::Conversations>>(|_| Ok(applied()));
    cx.host()
        .answer_held::<Submit<conversations::Conversations>>();
    cx.run_until_parked();
    let texts = posts(&cx);
    let ask = texts.iter().any(|(text, thread)| {
        text.contains("**Voice ask** (call `18.abcd`): Check the release.") && *thread == Some(5)
    });
    let end = texts.iter().any(|(text, thread)| {
        text.starts_with("**Voice call `18.abcd` ended:** the other side hung up.")
            && *thread == Some(5)
    });
    assert!(ask, "{texts:?}");
    assert!(end, "{texts:?}");
    let quoted = texts.iter().any(|(text, _)| text.contains("Thanks, bye."));
    assert!(!quoted, "no post quotes the call: {texts:?}");
}

#[test]
fn a_call_ended_before_its_thread_landed_still_posts_there_after_the_next_call_starts() {
    let mut cx = rigged();
    cx.host().never::<Submit<conversations::Conversations>>();
    live(&mut cx);
    let call = cx.host().stream::<VoiceConnect>();
    call.send(VoiceItem::Event(said(100, "Check the release.")));
    call.send(VoiceItem::Event(delegated("c1", "Check the release.")));
    call.send(VoiceItem::Closed {
        reason: "the other side hung up".into(),
    });
    cx.run_until_parked();
    cx.simulate_click("talk");
    cx.run_until_parked();
    cx.host()
        .handle::<Submit<conversations::Conversations>>(|_| Ok(applied()));
    cx.host()
        .answer_held::<Submit<conversations::Conversations>>();
    cx.run_until_parked();
    let texts = posts(&cx);
    let ask = texts.iter().any(|(text, thread)| {
        text.contains("**Voice ask** (call `18.abcd`): Check the release.") && *thread == Some(5)
    });
    let end = texts.iter().any(|(text, thread)| {
        text.starts_with("**Voice call `18.abcd` ended:** the other side hung up.")
            && *thread == Some(5)
    });
    assert!(ask, "{texts:?}");
    assert!(end, "{texts:?}");
}

#[test]
fn a_call_hung_up_before_it_connects_owes_its_thread_nothing() {
    let (mut cx, voice) = rigged_view();
    cx.simulate_click("talk");
    cx.run_until_parked();
    cx.host().stream::<VoiceConnect>().send(VoiceItem::Offer {
        sdp: "v=0 offer".into(),
    });
    cx.run_until_parked();
    cx.simulate_click("hang-up");
    cx.run_until_parked();
    assert!(cx.has_text("You hung up"), "{:?}", cx.texts());
    cx.simulate_click("talk");
    cx.run_until_parked();
    let left = cx.update(&voice, |voice, _, _| voice.left.len());
    assert_eq!(left, 0);
}

#[test]
fn a_thread_root_that_never_lands_retires_what_its_call_still_owed() {
    let (mut cx, voice) = rigged_view();
    cx.host().never::<Submit<conversations::Conversations>>();
    live(&mut cx);
    let call = cx.host().stream::<VoiceConnect>();
    call.send(VoiceItem::Event(delegated("c1", "Check the release.")));
    call.send(VoiceItem::Closed {
        reason: "the other side hung up".into(),
    });
    cx.run_until_parked();
    cx.simulate_click("talk");
    cx.run_until_parked();
    let owed = cx.update(&voice, |voice, _, _| voice.left.len());
    assert_eq!(owed, 1);
    cx.host()
        .handle::<Asked<conversations::Conversations>>(|query| match query {
            conversations::Query::MessageById { .. } => Ok(conversations::Reply::Message(None)),
            query => Ok(chat_reply(query)),
        });
    cx.host()
        .handle::<Submit<conversations::Conversations>>(|_| Ok(applied()));
    cx.host()
        .answer_held::<Submit<conversations::Conversations>>();
    cx.run_until_parked();
    let left = cx.update(&voice, |voice, _, _| voice.left.len());
    assert_eq!(left, 0);
    let threaded: Vec<_> = posts(&cx)
        .into_iter()
        .filter(|(_, thread)| thread.is_some())
        .collect();
    assert!(threaded.is_empty(), "{threaded:?}");
}

#[test]
fn a_room_with_a_person_offers_no_talk() {
    let mut cx = rigged();
    assert!(cx.has_text("Talk"), "{:?}", cx.texts());
    cx.host().stream::<HostRoute>().send("dm-18-21".into());
    cx.run_until_parked();
    assert!(!cx.has_text("Talk"), "{:?}", cx.texts());
    let note = "tech isn't an agent: Voice calls agents only.";
    assert!(cx.has_text(note), "{:?}", cx.texts());
}

#[test]
fn every_timeline_row_takes_the_timeline_width_so_an_end_reason_wraps() {
    let mut cx = rigged();
    live(&mut cx);
    let reason = "the service answered 429: You have no credits remaining. Add credits to go on.";
    cx.host().stream::<VoiceConnect>().send(VoiceItem::Closed {
        reason: reason.into(),
    });
    cx.run_until_parked();
    assert!(cx.has_text("Call ended"), "{:?}", cx.texts());
    let full = {
        let mut probe = div().w_full();
        probe.style().size.width
    };
    let rows: Vec<String> = (0..8)
        .map(|at| format!("voice-step-{at}"))
        .filter(|id| cx.find(id).is_some())
        .collect();
    assert!(!rows.is_empty(), "{:?}", cx.texts());
    for id in rows {
        assert_eq!(cx.style(&id).size.width, full, "{id}");
    }
}

#[test]
fn a_refused_profile_read_says_so_and_reads_again() {
    let mut cx = TestAppContext::new();
    cx.host()
        .handle::<Asked<conversations::Conversations>>(|_| {
            Ok(conversations::Reply::PostedIn(PageResponse {
                height: 5,
                items: vec![chat::room(ROOM), chat::room("dm-18-21")],
                next: None,
            }))
        });
    cx.host()
        .handle::<Asked<SpeechProgram>>(|query| Ok(open_row(query)));
    cx.host()
        .refuse::<Asked<identity::Identity>>("unavailable", "the node is catching up");
    cx.open::<Voice>();
    cx.host().stream::<HostSession>().send(session());
    cx.run_until_parked();
    let empty = "No agents to call yet: write to an agent first, then call them here.";
    assert!(!cx.has_text(empty), "{:?}", cx.texts());
    assert!(cx.has_text("Try again"), "{:?}", cx.texts());
    cx.host()
        .handle::<Asked<identity::Identity>>(|query| Ok(named(query)));
    cx.simulate_click("voice-read-again");
    cx.run_until_parked();
    assert!(cx.has_text("chief"), "{:?}", cx.texts());
    assert!(!cx.has_text("tech"), "{:?}", cx.texts());
    assert!(!cx.has_text("Try again"), "{:?}", cx.texts());
}

fn shows(cx: &TestAppContext, words: &str) -> bool {
    cx.texts().iter().any(|text| text.contains(words))
}

#[test]
fn talk_asks_once_for_the_calls_chat_posts_and_a_no_ends_it_before_any_call_opens() {
    let mut cx = rigged();
    cx.host()
        .refuse::<OpAllow>("consent_refused", "the person did not confirm");
    cx.simulate_click("talk");
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<OpAllow>(),
        vec![chat::PROGRAM.to_owned()]
    );
    assert!(cx.host().requests::<VoiceConnect>().is_empty());
    assert!(shows(&cx, "the person did not confirm"), "{:?}", cx.texts());
}

#[test]
fn a_call_whose_thread_chat_refuses_says_so_on_the_call_screen() {
    let mut cx = rigged();
    cx.host().refuse::<Submit<conversations::Conversations>>(
        "needs_gesture",
        "this op asks the person and needs a press or key",
    );
    live(&mut cx);
    assert!(shows(&cx, "no ask reaches the agent"), "{:?}", cx.texts());
}

#[test]
fn a_live_call_hands_its_farewell_and_bills_each_usage_update() {
    let mut cx = rigged();
    live(&mut cx);
    let [farewell] = cx
        .host()
        .requests::<VoiceFarewellEvent>()
        .try_into()
        .expect("one farewell");
    let farewell: serde_json::Value = serde_json::from_str(&farewell.event).unwrap();
    assert_eq!(farewell["type"], "session.close");
    let usage = r#"{"type":"session.usage.updated","usage":{"seconds":61.2}}"#;
    let call = cx.host().stream::<VoiceConnect>();
    call.send(VoiceItem::Event(usage.into()));
    cx.run_until_parked();
    let bills: Vec<u64> = cx
        .host()
        .requests::<Submit<SpeechProgram>>()
        .into_iter()
        .filter_map(|op| match op {
            speech::Op::Bill { seconds, .. } => Some(seconds),
            _ => None,
        })
        .collect();
    assert_eq!(bills, vec![62]);
}

#[test]
fn a_connecting_call_whose_speech_feed_ends_says_why_and_the_next_talk_hears_again() {
    let mut cx = rigged();
    cx.host()
        .handle::<Asked<SpeechProgram>>(|query| match query {
            speech::Query::Session { .. } => Ok(speech::Reply::Session(Some(Row {
                by: ME,
                room: ROOM.into(),
                with: AGENT,
                answers: None,
                opened: 1,
                standing: Standing::Connecting,
            }))),
            query => Ok(open_row(query)),
        });
    cx.simulate_click("talk");
    cx.run_until_parked();
    cx.host().stream::<VoiceConnect>().send(VoiceItem::Offer {
        sdp: "v=0 offer".into(),
    });
    cx.run_until_parked();
    let changes = cx.host().stream::<Changes<SpeechProgram>>();
    changes.end_refused(
        "anchor",
        "the frame's anchor is not one of the 256 blocks before block 9",
    );
    cx.run_until_parked();
    assert!(cx.has_text("Call ended"), "{:?}", cx.texts());
    assert!(
        shows(&cx, "the app stopped hearing the speech program"),
        "{:?}",
        cx.texts()
    );
    assert!(cx.host().requests::<VoiceAcceptAnswer>().is_empty());
    cx.simulate_click("talk");
    cx.run_until_parked();
    assert_eq!(changes.subscriptions(), 1);
}

#[test]
fn a_refusal_the_speech_feed_outlives_leaves_the_connecting_call_and_its_one_feed() {
    let mut cx = rigged();
    cx.host()
        .handle::<Asked<SpeechProgram>>(|query| match query {
            speech::Query::Session { .. } => Ok(speech::Reply::Session(Some(Row {
                by: ME,
                room: ROOM.into(),
                with: AGENT,
                answers: None,
                opened: 1,
                standing: Standing::Connecting,
            }))),
            query => Ok(open_row(query)),
        });
    cx.simulate_click("talk");
    cx.run_until_parked();
    cx.host().stream::<VoiceConnect>().send(VoiceItem::Offer {
        sdp: "v=0 offer".into(),
    });
    cx.run_until_parked();
    let changes = cx.host().stream::<Changes<SpeechProgram>>();
    changes.refuse("unexpected_reply", "one change did not decode");
    cx.run_until_parked();
    assert!(!cx.has_text("Call ended"), "{:?}", cx.texts());
    assert!(!shows(&cx, "the app stopped hearing"), "{:?}", cx.texts());
    assert_eq!(changes.subscriptions(), 1);
}

#[test]
fn a_live_call_whose_chat_feed_closes_without_a_word_says_the_agents_replies_wont_arrive() {
    let mut cx = rigged();
    live(&mut cx);
    cx.host()
        .stream::<Changes<conversations::Conversations>>()
        .close();
    cx.run_until_parked();
    assert!(
        shows(&cx, "the app stopped hearing chat"),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn a_live_call_whose_chat_feed_ends_says_the_agents_replies_wont_arrive() {
    let mut cx = rigged();
    live(&mut cx);
    cx.host()
        .stream::<Changes<conversations::Conversations>>()
        .end_refused("anchor", "the frame's anchor aged out");
    cx.run_until_parked();
    assert!(
        shows(&cx, "the app stopped hearing chat"),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn a_live_call_that_loses_its_network_says_reconnecting_and_comes_back_live() {
    let mut cx = rigged();
    live(&mut cx);
    let call = cx.host().stream::<VoiceConnect>();
    call.send(VoiceItem::Reconnecting);
    cx.run_until_parked();
    assert!(cx.has_text("Reconnecting…"), "{:?}", cx.texts());
    let posted = cx
        .host()
        .requests::<Submit<conversations::Conversations>>()
        .len();
    call.send(VoiceItem::Connected);
    cx.run_until_parked();
    assert!(!cx.has_text("Reconnecting…"), "{:?}", cx.texts());
    assert_eq!(
        cx.host()
            .requests::<Submit<conversations::Conversations>>()
            .len(),
        posted
    );
}

#[test]
fn an_ask_chief_call_posts_the_voices_ask_and_answers_its_call() {
    let mut cx = rigged();
    live(&mut cx);
    let call = cx.host().stream::<VoiceConnect>();
    call.send(VoiceItem::Event(said(
        100,
        "Did it ship? I need it for the demo.",
    )));
    let arguments = serde_json::json!({
        "question": "Has the release shipped?",
        "intent": "They want to demo it today.",
        "opinion": "Check the nightly tag.",
    });
    let item = serde_json::json!({
        "type": "function_call",
        "call_id": "c1",
        "name": "ask_chief",
        "arguments": arguments.to_string(),
    });
    let envelope = serde_json::json!({
        "type": "response.event",
        "delegation_id": "r1",
        "event": { "type": "response.output_item.done", "item": item },
    });
    call.send(VoiceItem::Event(envelope.to_string()));
    cx.run_until_parked();
    let texts = posts(&cx);
    let (ask, _) = texts.last().expect("the ask is posted");
    assert!(
        ask.starts_with("**Voice ask** (call `18.abcd`): Has the release shipped?"),
        "{ask}"
    );
    assert!(ask.contains("They want to demo it today."), "{ask}");
    assert!(ask.contains("Check the nightly tag."), "{ask}");
    assert!(!ask.contains("for the demo"), "{ask}");
    let kinds: Vec<serde_json::Value> = sent(&cx)
        .iter()
        .map(|event| event["type"].clone())
        .collect();
    let answered = [
        serde_json::json!("response.item.create"),
        serde_json::json!("response.create"),
    ];
    assert!(kinds.ends_with(&answered), "{kinds:?}");
}

fn huddle_room(query: chat::Query) -> chat::Reply {
    match query {
        chat::Query::Channel { channel_id } => chat::Reply::Channel(Some(chat::ChannelInfo {
            channel: chat::ChannelRow {
                id: channel_id.clone(),
                name: channel_id,
                created_at: 1,
                post_policy: chat::PostPolicy::MembersOnly,
                owner: Principal::Account(15),
                archived: false,
            },
            meta: Default::default(),
        })),
        chat::Query::Seated { channel_ids, .. } => chat::Reply::Seated(channel_ids),
        other => panic!("the huddle's room is read with Channel and Seated: {other:?}"),
    }
}

const RENAMED_HUDDLE: &str = "ducktape-industries/huddle";

fn huddle_talk(query: conversations::Query) -> conversations::Reply {
    match query {
        conversations::Query::PostedIn { .. } => conversations::Reply::PostedIn(PageResponse {
            height: 1,
            items: vec![chat::room(ROOM), chat::room("team")],
            next: None,
        }),
        other => chat_reply(other),
    }
}

#[test]
fn a_huddle_call_joins_the_lent_room_tells_who_speaks_and_asks_in_the_huddles_thread() {
    assert_eq!(
        huddle_route("huddle/call-1/team/40"),
        Some(Huddle {
            call: "call-1".into(),
            channel: "team".into(),
            thread: Some(40),
        })
    );
    assert_eq!(huddle_route("huddle/call-1"), None);
    assert_eq!(huddle_route(ROOM), None);
    let (mut cx, voice) = rigged_view();
    cx.host()
        .handle::<Asked<chat::Chat>>(|query| Ok(huddle_room(query)));
    cx.host()
        .handle::<Asked<conversations::Conversations>>(|query| Ok(huddle_talk(query)));
    cx.host()
        .handle::<Asked<programs::Programs>>(|query| match query {
            programs::Query::Program(name) if name == HUDDLE => Ok(programs::Reply::Program {
                height: 1,
                entry: Some(programs::Entry {
                    code: abi::BlobId::Sha256([41; 32]),
                    program: RENAMED_HUDDLE.to_owned(),
                    params: Vec::new(),
                }),
            }),
            _ => panic!("unexpected programs question"),
        });
    cx.host()
        .stream::<HostRoute>()
        .send("huddle/call-1/team/40".into());
    cx.run_until_parked();
    assert!(!cx.update(&voice, |voice, _, _| voice.picked()));
    cx.simulate_click("room-dm-17-18");
    cx.run_until_parked();
    let picked = cx.update(&voice, |voice, _, _| {
        (voice.with, voice.room.clone(), voice.barred.clone())
    });
    assert_eq!(picked, (Some(AGENT), Some("team".to_owned()), None));
    cx.simulate_click("talk");
    cx.run_until_parked();
    let call = cx.host().stream::<VoiceJoinRoom>();
    let joined = cx.host().requests::<VoiceJoinRoom>();
    let joined = joined.last().map(|join| join.program.as_str());
    assert_eq!(
        joined,
        Some(RENAMED_HUDDLE),
        "joined by the id huddle runs as"
    );
    call.send(VoiceItem::Room {
        here: vec![ME, 15],
        speaking: Vec::new(),
        at_ms: 0,
    });
    call.send(VoiceItem::Offer {
        sdp: "v=0 offer".into(),
    });
    cx.run_until_parked();
    call.send(VoiceItem::Connected);
    cx.run_until_parked();
    let (header, thread) = posts(&cx)
        .first()
        .cloned()
        .expect("the call header is posted");
    assert!(header.starts_with("🎙️ Voice call"), "{header}");
    assert_eq!(thread, Some(40));
    let told = sent(&cx);
    let cue = told
        .iter()
        .find(|event| event["type"] == "session.thinking.append")
        .expect("the model hears it is in a huddle");
    assert!(
        cue["content"].as_str().unwrap().contains("Account 15 (15)"),
        "{cue}"
    );
    call.send(VoiceItem::Room {
        here: vec![ME, 15],
        speaking: vec![15],
        at_ms: 1000,
    });
    cx.run_until_parked();
    let speaking = sent(&cx)
        .into_iter()
        .filter(|event| event["type"] == "session.thinking.append")
        .map(|event| event["content"].clone())
        .collect::<Vec<_>>();
    assert_eq!(
        speaking.last(),
        Some(&serde_json::json!("Speaking now: Account 15 (15)."))
    );
    call.send(VoiceItem::Event(said(1100, "저요")));
    call.send(VoiceItem::Room {
        here: vec![ME, 15],
        speaking: Vec::new(),
        at_ms: 2000,
    });
    call.send(VoiceItem::Event(delegated("c1", "Is the release out?")));
    cx.run_until_parked();
    let (ask, thread) = posts(&cx).last().cloned().expect("the ask is posted");
    assert_eq!(thread, Some(40));
    assert!(ask.contains("**Asked by:** Account 15 (15)"), "{ask}");
    assert!(ask.contains("**In the huddle:** "), "{ask}");
    assert!(
        cx.has_text("Account 15"),
        "the room's speaker names the line: {:?}",
        cx.texts()
    );
    let words = cx.host().requests::<LiveSendObject>();
    let shared: Vec<Fragment> = words
        .iter()
        .filter(|sent| !sent.body.is_empty())
        .map(|sent| borsh::from_slice(&sent.body).unwrap())
        .collect();
    assert_eq!(
        shared.last().map(|fragment| fragment.who.clone()),
        Some(vec![15]),
        "the transcript goes to the room on words/{ME}"
    );
    assert!(
        words
            .iter()
            .all(|sent| sent.track.name == format!("words/{ME}"))
    );
}

#[test]
fn a_post_that_lands_between_two_reads_is_no_problem_and_one_that_failed_is() {
    for (failed, problem) in [(false, false), (true, true)] {
        let (mut cx, voice) = rigged_view();
        let draft = Rc::new(RefCell::new(None));
        let drafting = draft.clone();
        let posted = harness::CallRow {
            thread: 1,
            id: "toolu_post".into(),
            tool: "chat_post".into(),
            input: String::new(),
            made: 9,
            state: harness::CallState::Done { height: 9, failed },
        };
        cx.host()
            .handle::<Asked<harness::Harness>>(move |query| match query {
                harness::Query::Call { .. } => Ok(harness::Reply::Call(Some(posted.clone()))),
                _ => Ok(match *drafting.borrow() {
                    Some(text) => answering(text),
                    None => working(None),
                }),
            });
        let standing = cx.host().stand::<harness::Harness>();
        live(&mut cx);
        let call = cx.host().stream::<VoiceConnect>();
        call.send(VoiceItem::Event(delegated("c1", "Did the release ship?")));
        cx.run_until_parked();
        *draft.borrow_mut() = Some("It shipped. Chan");
        standing.moved();
        cx.run_until_parked();
        assert_eq!(spoken(&cx).len(), 1, "the draft's sentence is spoken");
        *draft.borrow_mut() = None;
        standing.moved();
        cx.run_until_parked();
        let problems = cx.update(&voice, |voice, _, _| {
            voice
                .talk
                .rows
                .iter()
                .filter(|row| matches!(row.step, crate::talk::Step::Problem { .. }))
                .count()
        });
        assert_eq!(problems, usize::from(problem), "failed: {failed}");
    }
}

#[test]
fn a_huddle_in_a_room_that_hasnt_seated_the_agent_offers_no_talk() {
    let (mut cx, voice) = rigged_view();
    cx.host().handle::<Asked<chat::Chat>>(|query| {
        Ok(match query {
            chat::Query::Seated { .. } => chat::Reply::Seated(Vec::new()),
            other => huddle_room(other),
        })
    });
    cx.host()
        .handle::<Asked<conversations::Conversations>>(|query| Ok(huddle_talk(query)));
    cx.host()
        .stream::<HostRoute>()
        .send("huddle/call-1/team".into());
    cx.run_until_parked();
    cx.simulate_click("room-dm-17-18");
    cx.run_until_parked();
    let barred = cx.update(&voice, |voice, _, _| voice.barred.clone());
    let barred = barred.expect("the agent can't post there");
    assert!(barred.starts_with("chief can't answer here"), "{barred}");
    assert!(shows(&cx, "chief can't answer here"));
}
