// speech-view on the view rig: the rooms to call across pages, a call from Talk to the agent's
// spoken reply, and completions that land for a call already gone.
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use abi::open::Open;
use chat::{PageResponse, Principal};
use conversations::{Block, MsgRow, Span};
use huddle_contract::words::Fragment;
use speech::{Ring, RingAnswer, Session as Row, Standing};
use view::WeakEntity;
use view::methods::{
    AudioDevice, AudioDevices, AudioKind, ChainHeads, ChainTx, ClipboardWrite, FrameAsking,
    FrameTell, Framing, FramingGiven, Head, HostLog, HostRandom, LivePublishTrack, LiveSendObject,
    Located, MicrophoneDevices, NamedChanges, OpAllow, OpFarewell, Outcome, Publishing, Receipt,
    Session, Submitted, TellShown, Tx, VoiceAcceptAnswer, VoiceConnect, VoiceFarewellEvent,
    VoiceItem, VoiceJoinRoom, VoiceOutputRoute, VoiceSealOffer, VoiceSealed, VoiceSendEvent,
};
use view::prelude::Query as Asked;
use view::testing::TestAppContext;

use super::*;
use crate::call::{CHANNEL, Stage};

mod apart;
mod heard;
mod screens;
mod spoken;

const ME: u64 = 18;
const AGENT: u64 = 17;
const ROOM: &str = "dm-17-18";
const NODE: [u8; 32] = [7; 32];
const SEALED_OFFER: &[u8] = b"age-encryption.org/v1\noffer";
const SEALED_ANSWER: &[u8] = b"age-encryption.org/v1\nanswer";

fn the_calls_place() -> conversations::Resource {
    speech::told::place("18.abcd")
}

fn in_the_calls_thread() -> harness::Place {
    harness::Place::Resource {
        resource: the_calls_place(),
        root: Some(5),
    }
}

fn applied() -> Submitted {
    Submitted::Applied {
        frame: [0; 32],
        until: 9,
        output: Vec::new(),
    }
}

fn row(seq: u64, author: u64, paragraphs: &[&str]) -> MsgRow {
    MsgRow {
        root_key: the_calls_place().key(),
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
        chain_id: "example#0a1b2c3d".into(),
        account: Some(ME),
        ..Session::default()
    }
}

fn open_row(query: speech::Query) -> speech::Reply {
    open_row_billed(query, 0)
}

fn open_row_billed(query: speech::Query, this_call_billed: u64) -> speech::Reply {
    if let speech::Query::Manages { account } = query {
        return speech::Reply::Manages(account == ME);
    }
    if let speech::Query::Spent = query {
        return speech::Reply::Spent(speech::Spent {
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
    let speech::Query::Session { .. } = query else {
        panic!("the view reads its serving node, session and spending alone: {query:?}");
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
        conversations::Query::RepliesBetween { from, .. } => {
            let replies = [
                row(6, ME, &["ask"]),
                row(
                    7,
                    AGENT,
                    &["It shipped this morning.", "Change 821, block 761900."],
                ),
            ];
            let later = (replies.into_iter().rev()).filter(|reply| reply.seq >= from);
            conversations::Reply::Thread {
                root: None,
                replies: conversations::PageResponse {
                    height: 1,
                    items: later.collect(),
                    next: None,
                },
            }
        }
        conversations::Query::Group { .. } => conversations::Reply::Group(None),
        other => panic!("unexpected conversations query: {other:?}"),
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
    let item = serde_json::json!({ "type": "function_call", "call_id": call_id, "name": "ask_agent", "arguments": arguments });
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
        place: in_the_calls_thread(),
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

fn became(
    posts: &[harness::PostHeard],
    fate: impl Fn(&harness::PostHeard) -> harness::PostFate,
) -> harness::Reply {
    let fates = posts.iter().map(|post| Open::of(&fate(post)));
    harness::Reply::PostFates(fates.collect())
}

fn named(query: identity::Query) -> identity::Reply {
    let face = |(number, name): (u64, &str)| {
        identity::Face::from(identity::Profile {
            number,
            name: name.into(),
            kind: kind_of(number),
        })
    };
    let faces = [(AGENT, "chief"), (21, "tech")].map(face);
    identity::mock::found(&faces, &query)
        .unwrap_or_else(|| panic!("the view reads the accounts it shows: {query:?}"))
}

fn harnessed(query: harness::Query, agents: &[u64], work: harness::Reply) -> harness::Reply {
    let asked = match query {
        harness::Query::AskableOf { agents, .. } => agents,
        harness::Query::PostFates { posts } => {
            return became(&posts, |_| harness::PostFate::Forms);
        }
        harness::Query::LiveFeeds { .. } => return harness::Reply::LiveFeeds(Vec::new()),
        _ => return work,
    };
    let answers = |agent: u64| harness::AskableAgent {
        agent,
        name: match agent {
            AGENT => "chief".into(),
            other => format!("agent {other}"),
        },
    };
    let asked = asked.into_iter().filter(|agent| agents.contains(agent));
    harness::Reply::Askable(harness::PageResponse {
        height: 9,
        items: asked.map(answers).collect(),
        next: None,
    })
}

fn direct_rooms(query: chat::Query, open: &[&[&str]]) -> chat::Reply {
    let chat::Query::Directs { page, .. } = query else {
        panic!("the reader's own direct rooms are asked for: {query:?}");
    };
    let at = page.after.map_or(0, |after| usize::from(after[0]));
    let room = |id: &&str| chat::RoomName {
        id: (*id).to_owned(),
        name: String::new(),
    };
    chat::Reply::RoomNames(chat::PageRows {
        items: open[at].iter().map(room).collect(),
        next: (at + 1 < open.len()).then(|| vec![at as u8 + 1]),
    })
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
    cx.host().handle::<TellShown>(|_| Ok(()));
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
        .handle::<Asked<harness::Harness>>(|query| Ok(harnessed(query, &[AGENT], working(None))));
    cx.host()
        .handle::<Asked<chat::Chat>>(|query| Ok(direct_rooms(query, &[&[ROOM]])));
    let voice = cx.open::<Voice>();
    cx.host().stream::<HostSession>().send(session());
    cx.run_until_parked();
    cx.host().stream::<HostRoute>().send(ROOM.into());
    cx.run_until_parked();
    (cx, voice)
}

fn offered(cx: &mut TestAppContext) {
    cx.simulate_click("talk");
    cx.run_until_parked();
    cx.host().stream::<VoiceConnect>().send(VoiceItem::Offer {
        sdp: "v=0 offer".into(),
    });
    cx.run_until_parked();
}

fn live(cx: &mut TestAppContext) {
    offered(cx);
    cx.host()
        .stream::<VoiceConnect>()
        .send(VoiceItem::Connected);
    cx.run_until_parked();
}

fn the_call(cx: &mut TestAppContext, voice: &Entity<Voice>) -> WeakEntity<Call> {
    cx.update(voice, |voice, _, _| {
        voice.talking.as_ref().expect("a call was made").downgrade()
    })
}

fn working(tool: Option<&str>) -> harness::Reply {
    let items = tool
        .map(|tool| harness::PostedWork {
            activity: harness::Activity {
                agent: AGENT,
                conversation: 1,
                place: in_the_calls_thread(),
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
    assert_eq!(route_parts("general"), (None, None));
    assert_eq!(other_of(ROOM, ME), Some(AGENT));
    assert_eq!(other_of(ROOM, 21), None);
    assert_eq!(other_of("general", ME), None);
}

#[test]
fn with_no_route_the_view_offers_the_agents_the_person_has_a_direct_room_with_a_page_at_a_time() {
    let mut cx = TestAppContext::new();
    cx.host().handle::<Asked<harness::Harness>>(|query| {
        Ok(harnessed(query, &[AGENT, 21, 39, 56, 66], working(None)))
    });
    cx.host().handle::<Asked<chat::Chat>>(|query| {
        let people: &[&str] = &["dm-18-30", "dm-18-31"];
        Ok(direct_rooms(query, &[people, &[ROOM], &["dm-18-66"]]))
    });
    cx.host()
        .handle::<Asked<SpeechProgram>>(|query| Ok(open_row(query)));
    cx.open::<Voice>();
    cx.host().stream::<HostSession>().send(session());
    cx.run_until_parked();
    assert!(cx.has_text("chief"), "{:?}", cx.texts());
    for not_open in ["agent 21", "agent 39", "agent 56"] {
        assert!(!cx.has_text(not_open), "{:?}", cx.texts());
    }
    assert!(!cx.has_text("agent 66"), "it is on the page after");
    let asked = cx.host().requests::<Asked<harness::Harness>>();
    let asked: Vec<Vec<u64>> = (asked.into_iter())
        .filter_map(|query| match query {
            harness::Query::AskableOf { agents, .. } => Some(agents),
            _ => None,
        })
        .collect();
    assert_eq!(asked, [vec![30, 31], vec![AGENT]], "the reader's own rooms");
    cx.host()
        .refuse::<Asked<chat::Chat>>("unavailable", "the node is catching up");
    cx.simulate_click("voice-more-agents");
    cx.run_until_parked();
    assert!(cx.find("voice-more-agents-refused").is_some());
    assert!(cx.find("voice-read-again").is_none(), "said once");
    cx.host().handle::<Asked<chat::Chat>>(|query| {
        let people: &[&str] = &["dm-18-30", "dm-18-31"];
        Ok(direct_rooms(query, &[people, &[ROOM], &["dm-18-66"]]))
    });
    cx.simulate_click("voice-more-agents-retry");
    cx.run_until_parked();
    assert!(cx.has_text("agent 66"), "{:?}", cx.texts());
    assert!(cx.find("voice-more-agents").is_none());
}

#[test]
fn a_call_relays_its_offer_posts_the_ask_to_the_agent_and_speaks_its_first_paragraph() {
    let mut cx = rigged();
    let replied = Rc::new(Cell::new(false));
    let so_far = replied.clone();
    cx.host()
        .handle::<Asked<conversations::Conversations>>(move |query| {
            Ok(match chat_reply(query) {
                conversations::Reply::Thread { root, mut replies } if !so_far.get() => {
                    replies.items.retain(|reply| reply.seq < 7);
                    conversations::Reply::Thread { root, replies }
                }
                reply => reply,
            })
        });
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
    let root = talk::addressed(AGENT, &talk::root_post("18.abcd", ME, AGENT));
    assert_eq!(texts[0], (root, None));
    assert!(texts[0].0.contains("Answer each ask in this thread"));
    assert_eq!(
        texts[1],
        (
            "<@17> **Voice ask** (call `18.abcd`): Did the release ship?".to_owned(),
            Some(5)
        )
    );
    assert!(spoken(&cx).is_empty());
    replied.set(true);
    cx.host().stand::<conversations::Conversations>().moved();
    cx.run_until_parked();
    let [said] = spoken(&cx).try_into().expect("one spoken reply");
    assert_eq!(said["delegation_id"], serde_json::Value::Null);
    let content = said["content"].as_str().unwrap();
    assert!(content.ends_with(": It shipped this morning."), "{content}");
    cx.host().stand::<conversations::Conversations>().moved();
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

/// What the host holds to send for the view once its instance ends.
fn farewell(cx: &TestAppContext) -> Option<speech::Op> {
    let left = cx.host().requests::<OpFarewell>().pop()??;
    assert_eq!(left.target, speech::PROGRAM);
    Some(view::methods::decode(&left.body).expect("the farewell is one of speech's ops"))
}

#[test]
fn the_host_holds_the_close_from_before_the_session_opens_until_it_is_closed() {
    let mut cx = rigged();
    assert!(farewell(&cx).is_none(), "no call");
    live(&mut cx);
    let held = farewell(&cx);
    let closes = matches!(&held, Some(speech::Op::Close { session }) if session == "18.abcd");
    assert!(closes, "{held:?}");
    cx.simulate_click("hang-up");
    cx.run_until_parked();
    cx.host().stream::<VoiceConnect>().send(VoiceItem::Event(
        r#"{"type":"session.closed","reason":"close_requested","usage":{"seconds":1.5}}"#.into(),
    ));
    cx.run_until_parked();
    assert!(cx.has_text("Call ended"), "{:?}", cx.texts());
    assert!(
        farewell(&cx).is_none(),
        "the call closed its session itself"
    );
}

fn at(height: u64) -> Head {
    Head {
        height,
        ..Head::default()
    }
}

/// A call whose `Open` the host answers in doubt, a block up to 9 able to hold it still.
fn opening_in_doubt() -> TestAppContext {
    let mut cx = rigged();
    let _ = cx.host().stream::<ChainHeads>();
    let _ = cx.host().stream::<NamedChanges>();
    cx.host().handle::<ChainTx>(|_| Ok(None));
    cx.host().handle::<Submit<SpeechProgram>>(|_| {
        Ok(Submitted::InDoubt {
            frame: [0; 32],
            until: 9,
        })
    });
    offered(&mut cx);
    cx
}

#[test]
fn an_open_in_doubt_ends_or_goes_on_as_the_block_that_carried_it_says() {
    let applied = Outcome::Applied { output: Vec::new() };
    let refused = Outcome::Rejected(Error::new("wrong_state", "the budget is spent"));
    for (outcome, refusal) in [(applied, None), (refused, Some("the budget is spent"))] {
        let mut cx = opening_in_doubt();
        assert!(cx.host().requests::<VoiceAcceptAnswer>().is_empty());
        cx.host().handle::<ChainTx>(move |_| {
            let receipt = Receipt {
                program: speech::PROGRAM.into(),
                outcome: outcome.clone(),
                events: Vec::new(),
                nested: Vec::new(),
            };
            let tx = Tx {
                receipt: Some(receipt),
                ..Tx::default()
            };
            Ok(Some(Located {
                tx,
                ..Located::default()
            }))
        });
        cx.host().stream::<ChainHeads>().send(at(10));
        cx.run_until_parked();
        let accepted = cx.host().requests::<VoiceAcceptAnswer>().len();
        assert_eq!(accepted, usize::from(refusal.is_none()));
        assert_eq!(cx.has_text("Call ended"), refusal.is_some());
        if let Some(refusal) = refusal {
            assert!(shows(&cx, refusal), "{:?}", cx.texts());
        }
    }
}

#[test]
fn an_open_that_never_landed_ends_the_call_once_no_block_can_hold_it() {
    let mut cx = opening_in_doubt();
    let heads = cx.host().stream::<ChainHeads>();
    heads.send(at(9));
    cx.run_until_parked();
    assert!(!cx.has_text("Call ended"), "{:?}", cx.texts());
    heads.send(at(10));
    cx.run_until_parked();
    assert!(cx.has_text("Call ended"), "{:?}", cx.texts());
    assert!(
        shows(&cx, say!(call_never_reached_network)),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn a_view_updated_during_a_call_ends_it_bills_it_and_closes_its_session() {
    let mut cx = rigged();
    live(&mut cx);
    let usage = r#"{"type":"session.usage.updated","usage":{"seconds":12.4}}"#;
    let call = cx.host().stream::<VoiceConnect>();
    call.send(VoiceItem::Event(usage.into()));
    cx.run_until_parked();
    let bytes = cx.snapshot().unwrap();
    cx.restore::<Voice>(&bytes).unwrap();
    cx.run_until_parked();
    assert!(cx.has_text("Call ended"), "{:?}", cx.texts());
    let ops = cx.host().requests::<Submit<SpeechProgram>>();
    let [.., bill, close] = &ops[..] else {
        panic!("{ops:?}");
    };
    assert!(matches!(bill, speech::Op::Bill { seconds: 13, .. }));
    assert!(matches!(close, speech::Op::Close { session } if session == "18.abcd"));
}

#[test]
fn a_reply_that_lands_after_its_call_ended_is_not_spoken_into_the_next() {
    let mut cx = rigged();
    cx.host()
        .handle::<Asked<conversations::Conversations>>(|query| match query {
            conversations::Query::RepliesBetween { .. } => Err(Error::new("later", "not yet")),
            query => Ok(chat_reply(query)),
        });
    live(&mut cx);
    cx.host().never::<Submit<conversations::Conversations>>();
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
    cx.host().stand::<conversations::Conversations>().moved();
    cx.run_until_parked();
    assert!(spoken(&cx).is_empty());
}

#[test]
fn the_agents_live_work_shows_as_a_working_row_under_the_ask() {
    let mut cx = rigged();
    cx.host().handle::<Asked<harness::Harness>>(|query| {
        Ok(harnessed(query, &[AGENT], working(Some("forge_log"))))
    });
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
    cx.host().handle::<Asked<harness::Harness>>(move |query| {
        Ok(harnessed(query, &[AGENT], answering(&drafting.borrow())))
    });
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
        text.starts_with("<@17> **Voice call `18.abcd` ended:** You hung up.") && thread == Some(5)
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
    cx.host().stand::<SpeechProgram>().moved();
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
    cx.host().handle::<ClipboardWrite>(|_| Ok(()));
    cx.simulate_click("voice-debug-live");
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<ClipboardWrite>(), ["sess_1"]);
    assert_eq!(cx.answers(), [(1, "Copied")]);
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
fn a_call_whose_speaker_went_says_so_where_it_says_live_until_it_is_back() {
    let mut cx = rigged();
    live(&mut cx);
    let call = cx.host().stream::<VoiceConnect>();
    let says_live = |cx: &TestAppContext| cx.texts().iter().any(|text| text.starts_with("Live ·"));
    assert!(says_live(&cx), "{:?}", cx.texts());
    call.send(VoiceItem::Speaker {
        problem: "On the system's speaker.".into(),
    });
    cx.run_until_parked();
    assert!(cx.has_text("On the system's speaker."), "{:?}", cx.texts());
    assert!(!says_live(&cx), "{:?}", cx.texts());
    call.send(VoiceItem::Speaker {
        problem: String::new(),
    });
    cx.run_until_parked();
    assert!(says_live(&cx), "{:?}", cx.texts());
}

#[test]
fn a_call_by_the_owner_leaves_the_setup_speech_holds_as_it_is() {
    let mut cx = rigged();
    live(&mut cx);
    let ops = cx.host().requests::<Submit<SpeechProgram>>();
    assert!(
        ops.iter().any(|op| matches!(op, speech::Op::Open { .. })),
        "{ops:?}"
    );
    assert!(
        !ops.iter()
            .any(|op| matches!(op, speech::Op::SetSetup { .. })),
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
    cx.host().stand::<SpeechProgram>().moved();
    cx.run_until_parked();
    assert!(cx.has_text("Call ended"), "{:?}", cx.texts());
    assert!(cx.has_text("the call was closed"), "{:?}", cx.texts());
}

#[test]
fn a_session_read_refused_mid_call_says_why_once_and_a_close_still_ends_the_call() {
    let mut cx = rigged();
    live(&mut cx);
    let speech = cx.host().stand::<SpeechProgram>();
    cx.host()
        .handle::<Asked<SpeechProgram>>(|query| match query {
            speech::Query::Session { .. } => Err(Error::new("busy", "the node is catching up")),
            query => Ok(open_row(query)),
        });
    for _ in 0..3 {
        speech.moved();
        cx.run_until_parked();
    }
    assert!(!cx.has_text("Call ended"), "{:?}", cx.texts());
    let told = cx
        .texts()
        .iter()
        .filter(|text| text.contains("the node is catching up"))
        .count();
    assert_eq!(told, 1, "{:?}", cx.texts());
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
    speech.moved();
    cx.run_until_parked();
    assert!(cx.has_text("Call ended"), "{:?}", cx.texts());
}

#[test]
fn the_voice_calling_hang_up_ends_the_call_as_the_hang_up_button_does() {
    let mut cx = rigged();
    live(&mut cx);
    let item = serde_json::json!({ "type": "function_call", "call_id": "c9", "name": speech::HANG_UP, "arguments": "{}" });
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
        text.starts_with("<@17> **Voice call `18.abcd` ended:** the other side hung up.")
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
        text.starts_with("<@17> **Voice call `18.abcd` ended:** the other side hung up.")
            && *thread == Some(5)
    });
    assert!(ask, "{texts:?}");
    assert!(end, "{texts:?}");
}

#[test]
fn a_call_hung_up_before_it_connects_owes_its_thread_nothing_and_is_let_go() {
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
    let first = the_call(&mut cx, &voice);
    cx.simulate_click("talk");
    cx.run_until_parked();
    assert!(first.upgrade().is_none());
    assert!(posts(&cx).is_empty());
}

#[test]
fn a_call_is_kept_until_its_thread_has_landed_or_never_will() {
    let (mut cx, voice) = rigged_view();
    cx.host().never::<Submit<conversations::Conversations>>();
    live(&mut cx);
    let call = cx.host().stream::<VoiceConnect>();
    call.send(VoiceItem::Event(delegated("c1", "Check the release.")));
    call.send(VoiceItem::Closed {
        reason: "the other side hung up".into(),
    });
    cx.run_until_parked();
    let first = the_call(&mut cx, &voice);
    cx.simulate_click("talk");
    cx.run_until_parked();
    assert!(first.upgrade().is_some());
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
    assert!(first.upgrade().is_none());
    let threaded: Vec<_> = posts(&cx)
        .into_iter()
        .filter(|(_, thread)| thread.is_some())
        .collect();
    assert!(threaded.is_empty(), "{threaded:?}");
}

#[test]
fn a_call_whose_thread_is_refused_once_the_next_began_says_so_on_the_next() {
    let mut cx = rigged();
    cx.host().never::<Submit<conversations::Conversations>>();
    live(&mut cx);
    cx.host().stream::<VoiceConnect>().send(VoiceItem::Closed {
        reason: "the other side hung up".into(),
    });
    cx.run_until_parked();
    offered(&mut cx);
    let said = "the last call's asks may not have reached the agent";
    assert!(!shows(&cx, said), "{:?}", cx.texts());
    cx.host().refuse::<Submit<conversations::Conversations>>(
        "needs_gesture",
        "this op asks the person and needs a press or key",
    );
    cx.host()
        .answer_held::<Submit<conversations::Conversations>>();
    cx.run_until_parked();
    assert!(shows(&cx, said), "{:?}", cx.texts());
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
fn a_link_that_names_no_direct_room_says_so_over_the_one_open_until_another_opens() {
    for touch in [false, true] {
        let mut cx = rigged();
        cx.simulate_touch(touch);
        cx.run_until_parked();
        cx.simulate_link_to_nothing("general");
        assert!(cx.find("talk").is_some(), "{:?}", cx.texts());
        cx.host().stream::<HostRoute>().send("dm-18-21".into());
        cx.run_until_parked();
        assert!(cx.find(design::OPENS_NOTHING).is_none(), "touch {touch}");
    }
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
fn a_refused_list_of_agents_says_so_and_reads_again() {
    let mut cx = TestAppContext::new();
    cx.host()
        .refuse::<Asked<harness::Harness>>("unavailable", "the node is catching up");
    cx.host()
        .handle::<Asked<chat::Chat>>(|query| Ok(direct_rooms(query, &[&[ROOM]])));
    cx.host()
        .handle::<Asked<SpeechProgram>>(|query| Ok(open_row(query)));
    cx.open::<Voice>();
    cx.host().stream::<HostSession>().send(session());
    cx.run_until_parked();
    let empty = "No agents to call yet: write to an agent first, then call them here.";
    assert!(!cx.has_text(empty), "{:?}", cx.texts());
    assert!(cx.has_text("Try again"), "{:?}", cx.texts());
    assert!(!shows(&cx, "unavailable"), "{:?}", cx.texts());
    assert!(logged(&cx, "unavailable: the node is catching up"));
    cx.host()
        .handle::<Asked<harness::Harness>>(|query| Ok(harnessed(query, &[AGENT], working(None))));
    cx.simulate_click("voice-read-again");
    cx.run_until_parked();
    assert!(cx.has_text("chief"), "{:?}", cx.texts());
    assert!(!cx.has_text("Try again"), "{:?}", cx.texts());
}

#[test]
fn with_no_reader_here_the_screen_says_why_there_is_nobody_to_call() {
    for room in [None, Some(ROOM.to_owned())] {
        let (mut cx, voice) = rigged_view();
        cx.update(&voice, |view, _, cx| {
            view.room = room;
            cx.notify();
        });
        cx.host().stream::<HostSession>().send(Session {
            account: None,
            ..session()
        });
        for (key, says, way) in [
            (KeyState::Open("0102".into()), "Create account", true),
            (KeyState::Locked, "Unlock", true),
            (KeyState::Absent, "You can only read here.", false),
        ] {
            cx.host().stream::<WatchKey>().send(key);
            cx.run_until_parked();
            assert!(cx.find("voice-nobody").is_some(), "{:?}", cx.texts());
            assert!(!cx.has_text("Ready"), "{:?}", cx.texts());
            assert!(cx.find("talk").is_none());
            assert!(cx.has_text(says), "{:?}", cx.texts());
            assert_eq!(cx.find("voice-nobody-account").is_some(), way, "{says}");
        }
    }
}

#[test]
fn a_refused_read_of_whom_a_room_is_with_says_so_and_reads_again() {
    let mut cx = rigged();
    cx.host()
        .refuse::<Asked<identity::Identity>>("unavailable", "the node is catching up");
    cx.host().stream::<HostRoute>().send("dm-18-21".into());
    cx.run_until_parked();
    assert!(cx.has_text("Try again"), "{:?}", cx.texts());
    cx.host()
        .handle::<Asked<identity::Identity>>(|query| Ok(named(query)));
    cx.simulate_click("voice-read-again");
    cx.run_until_parked();
    let note = "tech isn't an agent: Voice calls agents only.";
    assert!(cx.has_text(note), "{:?}", cx.texts());
    assert!(!cx.has_text("Try again"), "{:?}", cx.texts());
}

fn shows(cx: &TestAppContext, words: &str) -> bool {
    cx.texts().iter().any(|text| text.contains(words))
}

fn logged(cx: &TestAppContext, words: &str) -> bool {
    let log = cx.host().requests::<HostLog>();
    log.iter().any(|line| line.contains(words))
}

#[test]
fn a_refused_bill_close_and_budget_are_read_as_a_sentence_and_logged_with_their_code() {
    let mut cx = rigged();
    live(&mut cx);
    cx.host()
        .refuse::<Submit<SpeechProgram>>("not_yours", "speech takes this from its owner");
    let call = cx.host().stream::<VoiceConnect>();
    let usage = r#"{"type":"session.usage.updated","usage":{"seconds":61.2}}"#;
    call.send(VoiceItem::Event(usage.into()));
    cx.run_until_parked();
    assert!(shows(&cx, "speech takes this from its owner"));
    assert!(logged(&cx, "the bill: not_yours: speech takes this"));
    call.send(VoiceItem::Closed {
        reason: "the other side hung up".into(),
    });
    cx.run_until_parked();
    assert!(logged(&cx, "billed and closed: not_yours: speech takes"));
    cx.simulate_click("voice-budget");
    cx.run_until_parked();
    cx.simulate_input("voice-budget-amount", "12.50");
    cx.simulate_click("voice-budget-save");
    cx.run_until_parked();
    assert!(shows(&cx, "Speech takes this from its owner"));
    assert!(logged(&cx, "the budget: not_yours: speech takes this"));
    assert!(!shows(&cx, "not_yours"), "{:?}", cx.texts());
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
        vec![conversations::PROGRAM.to_owned()]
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
    assert!(!shows(&cx, "needs_gesture"), "{:?}", cx.texts());
    assert!(logged(&cx, "needs_gesture: this op asks the person"));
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
fn a_connecting_call_whose_session_is_refused_says_why_and_connects_once_it_answers() {
    let mut cx = rigged();
    cx.host()
        .handle::<Asked<SpeechProgram>>(|query| match query {
            speech::Query::Session { .. } => Err(Error::new("busy", "the node is catching up")),
            query => Ok(open_row(query)),
        });
    cx.simulate_click("talk");
    cx.run_until_parked();
    cx.host().stream::<VoiceConnect>().send(VoiceItem::Offer {
        sdp: "v=0 offer".into(),
    });
    cx.run_until_parked();
    assert!(!cx.has_text("Call ended"), "{:?}", cx.texts());
    assert!(
        shows(
            &cx,
            "The app lost touch with this call: the node is catching up"
        ),
        "{:?}",
        cx.texts()
    );
    assert!(cx.host().requests::<VoiceAcceptAnswer>().is_empty());
    cx.host()
        .handle::<Asked<SpeechProgram>>(|query| Ok(open_row(query)));
    cx.host().stand::<SpeechProgram>().moved();
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<VoiceAcceptAnswer>().len(), 1);
}

#[test]
fn a_live_call_whose_thread_is_refused_says_so_and_speaks_the_reply_once_it_is_read() {
    let mut cx = rigged();
    cx.host()
        .handle::<Asked<conversations::Conversations>>(|query| match query {
            conversations::Query::RepliesBetween { .. } => {
                Err(Error::new("busy", "the node is catching up"))
            }
            query => Ok(chat_reply(query)),
        });
    live(&mut cx);
    cx.host()
        .stream::<VoiceConnect>()
        .send(VoiceItem::Event(delegated("c1", "What shipped?")));
    cx.run_until_parked();
    assert!(
        shows(
            &cx,
            "the agent's replies weren't read: the node is catching up"
        ),
        "{:?}",
        cx.texts()
    );
    assert!(spoken(&cx).is_empty());
    cx.host()
        .handle::<Asked<conversations::Conversations>>(|query| Ok(chat_reply(query)));
    cx.host().stand::<conversations::Conversations>().moved();
    cx.run_until_parked();
    assert_eq!(spoken(&cx).len(), 1);
}

#[test]
fn a_live_call_that_loses_its_network_says_reconnecting_and_comes_back_live() {
    let mut cx = rigged();
    live(&mut cx);
    let call = cx.host().stream::<VoiceConnect>();
    call.send(VoiceItem::Reconnecting);
    cx.run_until_parked();
    assert!(cx.has_text("Reconnecting"), "{:?}", cx.texts());
    let posted = cx
        .host()
        .requests::<Submit<conversations::Conversations>>()
        .len();
    call.send(VoiceItem::Connected);
    cx.run_until_parked();
    assert!(!cx.has_text("Reconnecting"), "{:?}", cx.texts());
    assert_eq!(
        cx.host()
            .requests::<Submit<conversations::Conversations>>()
            .len(),
        posted
    );
}

#[test]
fn an_ask_posts_the_voices_ask_and_answers_its_call() {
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
        "name": "ask_agent",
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
        ask.starts_with("<@17> **Voice ask** (call `18.abcd`): Has the release shipped?"),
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
        other => direct_rooms(other, &[&[ROOM]]),
    }
}

const RENAMED_HUDDLE: &str = "acme/huddle";

#[test]
fn a_huddle_call_joins_the_lent_room_tells_who_speaks_and_asks_in_the_huddles_thread() {
    let (mut cx, voice) = rigged_view();
    cx.host()
        .handle::<Asked<chat::Chat>>(|query| Ok(huddle_room(query)));
    cx.host()
        .handle::<Asked<programs::Programs>>(|query| match query {
            programs::Query::Program(name) if name == huddle_contract::PROGRAM => {
                Ok(programs::Reply::Program {
                    height: 1,
                    entry: Some(programs::Entry {
                        code: abi::BlobId::Sha256([41; 32]),
                        program: RENAMED_HUDDLE.to_owned(),
                        params: Vec::new(),
                    }),
                })
            }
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
        (voice.with, voice.room.clone(), voice.barred_words())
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
    assert!(header.starts_with("<@17> 🎙️ Voice call"), "{header}");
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
    assert!(ask.starts_with("<@17> **Voice ask**"), "{ask}");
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

fn rigged_in_a_huddle() -> (TestAppContext, Entity<Voice>, Rc<RefCell<Vec<FrameAsking>>>) {
    let (cx, voice) = rigged_view();
    cx.host()
        .handle::<Asked<chat::Chat>>(|query| Ok(huddle_room(query)));
    cx.host().handle::<Asked<programs::Programs>>(|_| {
        Ok(programs::Reply::Program {
            height: 1,
            entry: Some(programs::Entry {
                code: abi::BlobId::Sha256([41; 32]),
                program: RENAMED_HUDDLE.to_owned(),
                params: Vec::new(),
            }),
        })
    });
    let told = Rc::new(RefCell::new(Vec::new()));
    let telling = told.clone();
    cx.host().handle::<FrameTell>(move |asking| {
        telling.borrow_mut().push(asking);
        Ok(())
    });
    (cx, voice, told)
}

fn drawn_in_the_call(cx: &mut TestAppContext) {
    cx.host().stream::<FramingGiven>().send(Framing {
        given: Vec::new(),
        hears: true,
        layout: FrameLayout::Fit,
    });
    cx.host()
        .stream::<HostRoute>()
        .send("huddle/call-1/team/40".into());
    cx.run_until_parked();
}

#[test]
fn drawn_in_a_huddle_the_agents_are_said_to_be_read_before_it_is_known_who_reads() {
    let mut cx = TestAppContext::new();
    cx.host().never::<Asked<SpeechProgram>>();
    cx.host().never::<Asked<programs::Programs>>();
    cx.host().never::<Asked<identity::Identity>>();
    cx.host().never::<Asked<chat::Chat>>();
    cx.host().never::<Asked<conversations::Conversations>>();
    cx.host().never::<Asked<harness::Harness>>();
    cx.open::<Voice>();
    drawn_in_the_call(&mut cx);
    assert!(
        cx.is_reading("Reading the agents you can call"),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn drawn_in_a_huddle_one_press_on_an_agent_calls_it_into_the_call() {
    let (mut cx, voice, told) = rigged_in_a_huddle();
    drawn_in_the_call(&mut cx);
    assert!(
        cx.has_text("Who should join this call?"),
        "{:?}",
        cx.texts()
    );
    cx.simulate_click("room-dm-17-18");
    cx.run_until_parked();
    let joined = cx.host().requests::<VoiceJoinRoom>();
    assert_eq!(joined.len(), 1, "no second press");
    let call = cx.host().stream::<VoiceJoinRoom>();
    call.send(VoiceItem::Offer {
        sdp: "v=0 offer".into(),
    });
    cx.run_until_parked();
    call.send(VoiceItem::Connected);
    cx.run_until_parked();
    let gone_into = the_call(&mut cx, &voice).upgrade().expect("it goes on");
    assert_eq!(gone_into.read(|call| call.stage.clone()), Stage::Live);
    assert!(shows(&cx, "chief"), "{:?}", cx.texts());
    assert!(shows(&cx, "Live"), "{:?}", cx.texts());
    assert!(told.borrow().is_empty());
    call.send(VoiceItem::Closed {
        reason: "the budget is spent".into(),
    });
    cx.run_until_parked();
    assert_eq!(
        told.borrow().as_slice(),
        [FrameAsking {
            kind: huddle_contract::VOICE_LEFT.to_owned(),
            body: b"the budget is spent".to_vec(),
        }]
    );
}

#[test]
fn an_agent_picked_in_a_huddle_is_called_and_speaks_as_itself_before_its_name_is_read() {
    const UNREAD: u64 = 22;
    let (mut cx, voice, told) = rigged_in_a_huddle();
    cx.host()
        .handle::<Asked<harness::Harness>>(|query| Ok(harnessed(query, &[UNREAD], working(None))));
    cx.host().handle::<Asked<chat::Chat>>(|query| {
        Ok(match query {
            chat::Query::Directs { .. } => direct_rooms(query, &[&["dm-18-22"]]),
            other => huddle_room(other),
        })
    });
    cx.host()
        .refuse::<Asked<identity::Identity>>("unavailable", "the node is catching up");
    drawn_in_the_call(&mut cx);
    cx.simulate_click("room-dm-18-22");
    cx.run_until_parked();
    let call = cx.host().stream::<VoiceJoinRoom>();
    call.send(VoiceItem::Offer {
        sdp: "v=0 offer".into(),
    });
    cx.run_until_parked();
    call.send(VoiceItem::Connected);
    call.send(VoiceItem::Event(
        r#"{"type":"session.output_transcript.delta","start_ms":100,"end_ms":200,"delta":"On it."}"#
            .into(),
    ));
    cx.run_until_parked();
    assert!(told.borrow().is_empty(), "the call opens");
    let spoken_in = the_call(&mut cx, &voice).upgrade().expect("it goes on");
    let moments = spoken_in.read(|call| call.talk.timeline());
    let speakers: Vec<Vec<u64>> = (moments.into_iter())
        .filter_map(|moment| match moment {
            talk::Moment::Said(line) => Some(line.who),
            talk::Moment::Step(..) => None,
        })
        .collect();
    assert_eq!(speakers, [[UNREAD]]);
}

#[test]
fn drawn_in_a_huddle_an_agent_the_room_keeps_out_is_not_called_and_all_stay_there_to_pick() {
    let (mut cx, _, _) = rigged_in_a_huddle();
    let seated = Rc::new(Cell::new(false));
    let seats = seated.clone();
    cx.host().handle::<Asked<chat::Chat>>(move |query| {
        Ok(match query {
            chat::Query::Seated { .. } if !seats.get() => chat::Reply::Seated(Vec::new()),
            other => huddle_room(other),
        })
    });
    drawn_in_the_call(&mut cx);
    cx.simulate_click("room-dm-17-18");
    cx.run_until_parked();
    assert!(shows(&cx, "chief can't answer here"), "{:?}", cx.texts());
    assert!(cx.find("room-dm-17-18").is_some(), "{:?}", cx.texts());
    seated.set(true);
    cx.host().stand::<chat::Chat>().moved();
    cx.run_until_parked();
    let called = |cx: &TestAppContext| cx.host().requests::<VoiceJoinRoom>().len();
    assert_eq!(called(&cx), 0, "a seat given since calls no one by itself");
    cx.simulate_click("room-dm-17-18");
    cx.run_until_parked();
    assert_eq!(called(&cx), 1);
}

#[test]
fn a_view_updated_during_a_call_in_a_huddle_tells_the_huddle_and_calls_no_one_again() {
    let (mut cx, _, told) = rigged_in_a_huddle();
    drawn_in_the_call(&mut cx);
    cx.simulate_click("room-dm-17-18");
    cx.run_until_parked();
    let call = cx.host().stream::<VoiceJoinRoom>();
    call.send(VoiceItem::Offer {
        sdp: "v=0 offer".into(),
    });
    cx.run_until_parked();
    call.send(VoiceItem::Connected);
    cx.run_until_parked();
    let bytes = cx.snapshot().unwrap();
    cx.restore::<Voice>(&bytes).unwrap();
    cx.run_until_parked();
    let told = told.borrow();
    let why = told.first().map(|told| String::from_utf8_lossy(&told.body));
    assert_eq!(why.as_deref(), Some(say!(this_screen_was_closed_or)));
    assert_eq!(cx.host().requests::<VoiceJoinRoom>().len(), 1);
}

#[test]
fn drawn_in_a_huddle_it_stands_in_the_room_it_is_given_and_its_agents_scroll_there() {
    let (mut cx, _, _) = rigged_in_a_huddle();
    drawn_in_the_call(&mut cx);
    cx.simulate_resize(240., 106.);
    cx.run_until_parked();
    let drawn = view::testing::drawn_px;
    assert_eq!(drawn(cx.style("voice").max_size.height), Some(106.));
    let picking = cx.style("voice-picking");
    assert_eq!(drawn(picking.min_size.height), Some(0.));
    assert!(picking.overflow.y.is_some(), "it scrolls");
}

#[test]
fn drawn_in_a_huddle_a_call_that_never_opens_tells_the_huddle_why() {
    let (mut cx, _, told) = rigged_in_a_huddle();
    cx.host()
        .refuse::<OpAllow>("consent_refused", "you said no");
    drawn_in_the_call(&mut cx);
    cx.simulate_click("room-dm-17-18");
    cx.run_until_parked();
    let told = told.borrow();
    let why = told.first().map(|told| String::from_utf8_lossy(&told.body));
    assert_eq!(why.as_deref(), Some("you said no"));
    assert!(logged(&cx, "consent_refused: you said no"));
}

#[test]
fn a_transcript_the_room_reads_again_after_its_way_was_lost_is_sent_whole() {
    let (mut cx, _, _) = rigged_in_a_huddle();
    drawn_in_the_call(&mut cx);
    cx.simulate_click("room-dm-17-18");
    cx.run_until_parked();
    let call = cx.host().stream::<VoiceJoinRoom>();
    call.send(VoiceItem::Offer {
        sdp: "v=0 offer".into(),
    });
    call.send(VoiceItem::Connected);
    cx.run_until_parked();
    let words = cx.host().stream::<LivePublishTrack>();
    words.send(Publishing::Subscribers(1));
    cx.run_until_parked();
    call.send(VoiceItem::Event(said(1100, "저요")));
    cx.run_until_parked();
    let sent = |cx: &TestAppContext| {
        let sent = cx.host().requests::<LiveSendObject>();
        sent.iter().filter(|sent| !sent.body.is_empty()).count()
    };
    assert_eq!(sent(&cx), 1);
    words.send(Publishing::Waiting);
    words.send(Publishing::Subscribers(1));
    cx.run_until_parked();
    assert_eq!(
        sent(&cx),
        2,
        "the one listener starts over with what was said"
    );
}

#[test]
fn a_post_that_lands_between_two_reads_is_no_problem_and_one_that_failed_is() {
    for (failed, problem) in [(false, false), (true, true)] {
        let (mut cx, voice) = rigged_view();
        let draft = Rc::new(RefCell::new(None));
        let drafting = draft.clone();
        let fate = match failed {
            true => harness::PostFate::Failed,
            false => harness::PostFate::Posted,
        };
        cx.host()
            .handle::<Asked<harness::Harness>>(move |query| match query {
                harness::Query::PostFates { posts } => Ok(became(&posts, |_| fate)),
                harness::Query::LiveFeeds { .. } => Ok(harness::Reply::LiveFeeds(Vec::new())),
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
        let call = the_call(&mut cx, &voice).upgrade().expect("it goes on");
        let problem_row =
            |row: &&crate::talk::Row| matches!(row.step, crate::talk::Step::Problem { .. });
        let problems = call.read(|call| call.talk.rows.iter().filter(problem_row).count());
        assert_eq!(problems, usize::from(problem), "failed: {failed}");
    }
}

fn kept_out_of_the_room() -> (TestAppContext, Entity<Voice>) {
    let (mut cx, voice) = rigged_view();
    cx.host().handle::<Asked<chat::Chat>>(|query| {
        Ok(match query {
            chat::Query::Seated { .. } => chat::Reply::Seated(Vec::new()),
            other => huddle_room(other),
        })
    });
    cx.host()
        .stream::<HostRoute>()
        .send("huddle/call-1/team".into());
    cx.run_until_parked();
    cx.simulate_click("room-dm-17-18");
    cx.run_until_parked();
    (cx, voice)
}

#[test]
fn a_huddle_in_a_room_that_hasnt_seated_the_agent_offers_no_talk() {
    let (mut cx, voice) = kept_out_of_the_room();
    let barred = cx.update(&voice, |voice, _, _| voice.barred_words());
    let barred = barred.expect("the agent can't post there");
    assert!(barred.starts_with("chief can't answer here"), "{barred}");
    assert!(shows(&cx, "chief can't answer here"));
}

#[test]
fn a_route_opened_mid_call_takes_none_of_the_calls_posts_replies_or_its_end() {
    let mut cx = rigged();
    let later = Error::new("later", "not yet");
    cx.host()
        .handle::<Asked<conversations::Conversations>>(move |query| match query {
            conversations::Query::RepliesBetween { .. } => Err(later.clone()),
            query => Ok(chat_reply(query)),
        });
    live(&mut cx);
    cx.host().stream::<HostRoute>().send("dm-18-21".into());
    cx.run_until_parked();
    let call = cx.host().stream::<VoiceConnect>();
    call.send(VoiceItem::Event(delegated("c1", "What shipped?")));
    cx.run_until_parked();
    cx.host()
        .handle::<Asked<conversations::Conversations>>(|query| Ok(chat_reply(query)));
    cx.host().stand::<conversations::Conversations>().moved();
    cx.run_until_parked();
    assert_eq!(spoken(&cx).len(), 1, "the agent called is heard still");
    assert!(cx.has_text("Voice · with chief"), "{:?}", cx.texts());
    call.send(VoiceItem::Closed {
        reason: "the other side hung up".into(),
    });
    cx.run_until_parked();
    let posted = cx.host().requests::<Submit<conversations::Conversations>>();
    assert_eq!(posted.len(), 3, "its header, the ask and its end");
    for op in posted {
        let conversations::Op::PostText { at, text, .. } = op else {
            panic!("a call posts text alone: {op:?}");
        };
        assert_eq!(at.resource, the_calls_place());
        assert!(text.starts_with("<@17> "), "{text}");
    }
    assert!(cx.has_text("Voice · with tech"), "{:?}", cx.texts());
    assert!(!cx.has_text("Call ended"), "{:?}", cx.texts());
}

fn answers_sent(cx: &TestAppContext) -> Vec<Option<String>> {
    let ops = cx.host().requests::<Submit<SpeechProgram>>();
    let answers = ops.into_iter().filter_map(|op| match op {
        speech::Op::Open { answers, .. } => Some(answers),
        _ => None,
    });
    answers.collect()
}

#[test]
fn a_call_answers_the_ring_of_its_route_only_while_it_rings() {
    let mut cx = rigged();
    let answer = Rc::new(RefCell::new(None));
    let answered = answer.clone();
    cx.host()
        .handle::<Asked<SpeechProgram>>(move |query| match query {
            speech::Query::Ring { id } if id == "back-1" => Ok(speech::Reply::Ring(Some(Ring {
                by: AGENT,
                to: ME,
                room: ROOM.into(),
                reason: "The release is out.".into(),
                at: 1,
                answer: answered.borrow().clone(),
            }))),
            query => Ok(open_row(query)),
        });
    cx.host()
        .stream::<HostRoute>()
        .send("dm-17-18/back-1".into());
    cx.run_until_parked();
    live(&mut cx);
    *answer.borrow_mut() = Some(RingAnswer::Session("18.abcd".into()));
    cx.host().stream::<VoiceConnect>().send(VoiceItem::Closed {
        reason: "hung up".into(),
    });
    cx.run_until_parked();
    offered(&mut cx);
    assert_eq!(answers_sent(&cx), [Some("back-1".to_owned()), None]);
}

#[test]
fn who_may_answer_in_one_huddle_is_not_said_of_the_next() {
    let (mut cx, voice) = rigged_view();
    let rooms = |query| match query {
        chat::Query::Channel { channel_id } if channel_id == "open" => {
            let chat::Reply::Channel(Some(mut info)) =
                huddle_room(chat::Query::Channel { channel_id })
            else {
                panic!("the room is there");
            };
            info.channel.post_policy = chat::PostPolicy::Open;
            Ok(chat::Reply::Channel(Some(info)))
        }
        chat::Query::Seated { .. } => Ok(chat::Reply::Seated(Vec::new())),
        query => Ok(huddle_room(query)),
    };
    cx.host().handle::<Asked<chat::Chat>>(rooms);
    let route = cx.host().stream::<HostRoute>();
    route.send("huddle/call-1/team".into());
    cx.run_until_parked();
    cx.host().never::<Asked<chat::Chat>>();
    cx.simulate_click("room-dm-17-18");
    cx.run_until_parked();
    cx.host().handle::<Asked<chat::Chat>>(rooms);
    route.send("huddle/call-2/open".into());
    cx.run_until_parked();
    cx.simulate_click("room-dm-17-18");
    cx.run_until_parked();
    cx.host().answer_held::<Asked<chat::Chat>>();
    cx.run_until_parked();
    let barred = cx.update(&voice, |voice, _, _| voice.barred_words());
    assert_eq!(barred, None);
    assert!(cx.find("talk").is_some(), "{:?}", cx.texts());
}

#[test]
fn a_budget_nobody_typed_in_is_not_put_back_over_another_owners() {
    let mut cx = rigged();
    let budgets = |cx: &TestAppContext| {
        let sent = cx.host().requests::<Submit<SpeechProgram>>();
        let budgets = sent.iter().filter_map(|op| match op {
            speech::Op::SetBudget { cents } => Some(*cents),
            _ => None,
        });
        budgets.collect::<Vec<_>>()
    };
    cx.simulate_click("voice-budget");
    cx.run_until_parked();
    cx.simulate_click("voice-budget-save");
    cx.run_until_parked();
    assert!(cx.find("voice-budget-save").is_none(), "{:?}", cx.texts());
    assert_eq!(budgets(&cx), []);
    cx.simulate_click("voice-budget");
    cx.run_until_parked();
    cx.simulate_input("voice-budget-amount", "12.50");
    cx.simulate_click("voice-budget-save");
    cx.run_until_parked();
    assert_eq!(budgets(&cx), [Some(1250)]);
}

#[test]
fn a_top_up_saved_late_leaves_the_sheet_opened_since() {
    let mut cx = rigged();
    cx.simulate_click("voice-budget");
    cx.run_until_parked();
    cx.host().never::<Submit<SpeechProgram>>();
    cx.simulate_input("voice-budget-amount", "12.50");
    cx.simulate_click("voice-budget-save");
    cx.run_until_parked();
    cx.simulate_click("voice-budget-cancel");
    cx.run_until_parked();
    cx.simulate_click("voice-budget");
    cx.run_until_parked();
    cx.host().handle::<Submit<SpeechProgram>>(|_| Ok(applied()));
    cx.host().answer_held::<Submit<SpeechProgram>>();
    cx.run_until_parked();
    assert!(cx.find("voice-budget-save").is_some(), "{:?}", cx.texts());
    cx.simulate_click("voice-budget-save");
    cx.run_until_parked();
    assert!(cx.find("voice-budget-save").is_none(), "{:?}", cx.texts());
}

#[test]
fn conversations_are_heard_only_while_a_call_stands() {
    let mut cx = rigged();
    let asked = cx.host().stand::<conversations::Conversations>();
    assert_eq!(asked.standing(), 0, "no call has a thread to hear");
    live(&mut cx);
    assert!(asked.standing() > 0);
    cx.simulate_click("hang-up");
    cx.run_until_parked();
    cx.host().stream::<VoiceConnect>().send(VoiceItem::Closed {
        reason: "hung up".into(),
    });
    cx.run_until_parked();
    assert_eq!(asked.standing(), 0);
}
