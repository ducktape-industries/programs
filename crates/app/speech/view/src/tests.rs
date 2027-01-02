// speech-view on the view rig: the rooms to call across pages, a call from Talk to the agent's
// spoken reply, and completions that land for a call already gone.
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use agents_trait::mock::{Agents, Mark};
use agents_trait::{ActivityState, LiveFeed, Now, PostFate, PostHeld, Turn};
use messaging_trait::{Block, Message, Said, Span};
use resource_trait::Access;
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
use voice_agents_trait::words::Fragment;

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

fn the_calls_place() -> Resource {
    speech::told::place("18.abcd")
}

fn in_the_calls_thread() -> messaging_trait::Address {
    messaging_trait::Address::in_thread(the_calls_place(), Some(5))
}

fn applied() -> Submitted {
    Submitted::Applied {
        frame: [0; 32],
        until: 9,
        output: Vec::new(),
    }
}

fn row(seq: u64, author: u64, paragraphs: &[&str]) -> Message {
    Message {
        at: in_the_calls_thread(),
        seq,
        message_id: format!("m{seq}"),
        blocks: paragraphs
            .iter()
            .map(|said| Block::Paragraph(vec![Span::plain(*said)]))
            .collect(),
        ..Message::by(Principal::Account(author))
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
        return speech::Reply::Serving(messaging_trait::PageResponse {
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

/// The post that opens a call, which tests send as the first of its reader's random ids.
const HEADER: &str = "voice-18.abcd";

fn chat_reply(query: messaging_trait::Query) -> messaging_trait::Reply {
    match query {
        messaging_trait::Query::Message { message_id, .. } => {
            let header = (message_id == HEADER).then(|| row(5, ME, &["call"]));
            messaging_trait::Reply::Message(header)
        }
        messaging_trait::Query::Messages { .. } => replies(vec![
            row(
                7,
                AGENT,
                &["It shipped this morning.", "Change 821, block 761900."],
            ),
            row(6, ME, &["ask"]),
        ]),
        messaging_trait::Query::Heads { of, .. } => heads(of, false),
        other => panic!("unexpected question of what was said: {other:?}"),
    }
}

/// How places stand where nobody spoke.
fn heads(of: messaging_trait::Places, sealed: bool) -> messaging_trait::Reply {
    let messaging_trait::Places::These(places) = of else {
        panic!("a talk asks of rooms it names: {of:?}");
    };
    let stands = |at| {
        let head = messaging_trait::Head {
            sealed: Some(sealed),
            ..messaging_trait::Head::at(at)
        };
        head.into()
    };
    messaging_trait::Reply::Heads(messaging_trait::PageResponse {
        height: 1,
        items: places.into_iter().map(stands).collect(),
        next: None,
    })
}

fn replies(items: Vec<Message>) -> messaging_trait::Reply {
    messaging_trait::Reply::Messages(messaging_trait::PageResponse {
        height: 1,
        items,
        next: None,
    })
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

/// What the agent is at in the call's thread.
#[derive(Clone, Default)]
struct Work {
    state: Option<ActivityState>,
    tool: Option<&'static str>,
    writes: Option<String>,
}

/// The message the post it writes becomes.
const POST: &str = "harness-1-toolu_post";

fn answering(draft: &str) -> Work {
    Work {
        state: Some(ActivityState::Answering),
        writes: Some(draft.into()),
        ..Work::default()
    }
}

fn working(tool: Option<&'static str>) -> Work {
    Work {
        state: tool.map(|_| ActivityState::Tools),
        tool,
        ..Work::default()
    }
}

/// What the agent does in the conversation the call is in, where its reply is heard, and what `became`
/// of each post `asked` of.
fn now(
    work: Work,
    asked: &agents_trait::Query,
    feed: Option<LiveFeed>,
    became: impl Fn(&PostHeld) -> PostFate,
) -> Now {
    let followed = match asked {
        agents_trait::Query::Now { of } => &of[..],
        _ => &[],
    };
    let posts = followed.iter().flat_map(|one| one.shows.iter().flatten());
    let state = work.state.unwrap_or(ActivityState::Preparing);
    Now {
        turn: work.tool.map(|tool| Turn {
            tools: 1,
            latest: tool.into(),
            kind: None,
            icon: None,
            is_on_its_way: false,
            computer: None,
        }),
        draft: work.writes.map(|text| agents_trait::Draft {
            at: in_the_calls_thread(),
            message: POST.into(),
            from: 0,
            text,
            may_give_way: false,
        }),
        fates: posts.map(became).collect(),
        feed,
        ..Now::of(1, state)
    }
}

fn named(query: identity_role::Query) -> identity_role::Reply {
    let face = |(number, name): (u64, &str)| {
        identity_role::Known::from(identity_role::Profile {
            number,
            name: name.into(),
            kind: kind_of(number),
        })
    };
    let faces = [(AGENT, "chief"), (21, "tech")].map(face);
    identity_role::mock::found(&faces, &query)
        .unwrap_or_else(|| panic!("the view reads the accounts it shows: {query:?}"))
}

fn agents_say(query: agents_trait::Query, agents: &[u64], work: Work) -> agents_trait::Reply {
    agents_tell(query, agents, work, None, |_| PostFate::Forms)
}

fn agents_tell(
    query: agents_trait::Query,
    agents: &[u64],
    work: Work,
    feed: Option<LiveFeed>,
    became: impl Fn(&PostHeld) -> PostFate,
) -> agents_trait::Reply {
    use agents_trait::{Query, Reply};
    let mark = work.state.map(|state| Mark {
        conversation: 1,
        agent: AGENT,
        at: in_the_calls_thread(),
        state,
    });
    let at = Agents {
        marks: mark.into_iter().collect(),
        works: vec![agents_trait::Work {
            is_at_work: work.state.is_some(),
            ..agents_trait::Work::of(AGENT, 1)
        }],
        now: vec![now(work, &query, feed, became)],
        ..Agents::default()
    };
    if let Some(answer) = at.answer(&query) {
        return answer;
    }
    match query {
        Query::Askable {
            of: Whom::These(asked),
            ..
        } => {
            let asked = asked.into_iter().filter(|agent| agents.contains(agent));
            let answers = asked.map(|agent| agents_trait::AskableAgent {
                agent,
                name: match agent {
                    AGENT => "chief".into(),
                    other => format!("agent {other}"),
                },
            });
            Reply::Askable(rows(answers.collect()))
        }
        other => panic!("the call asks who works on it and what they write: {other:?}"),
    }
}

fn rows<T>(items: Vec<T>) -> messaging_trait::PageRows<T> {
    messaging_trait::PageRows { items, next: None }
}

fn direct_rooms(query: rooms_trait::Query, open: &[&[&str]]) -> rooms_trait::Reply {
    let rooms_trait::Query::Directs { account: ME, page } = query else {
        panic!("the reader's own direct rooms are asked for: {query:?}");
    };
    let at = page.after.map_or(0, |after| usize::from(after[0]));
    rooms_trait::Reply::Directs(messaging_trait::PageRows {
        items: open[at].iter().map(|id| (*id).to_owned()).collect(),
        next: (at + 1 < open.len()).then(|| vec![at as u8 + 1]),
    })
}

fn kind_of(number: u64) -> identity_role::Kind {
    match number {
        AGENT => identity_role::Kind::Program {
            category: identity_role::Category::Agent,
            manager: ME,
            script: None,
            standing: identity_role::Standing::Active,
        },
        _ => identity_role::Kind::User,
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
        .handle::<Submit<messaging_trait::Asked>>(|_| Ok(applied()));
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
        .handle::<Asked<messaging_trait::Asked>>(|query| Ok(chat_reply(query)));
    cx.host()
        .handle::<Asked<identity_role::Contract>>(|query| Ok(named(query)));
    cx.host().handle::<Asked<agents_trait::Asked>>(|query| {
        Ok(agents_say(query, &[AGENT], working(None)))
    });
    cx.host()
        .handle::<Asked<rooms_trait::Asked>>(|query| Ok(direct_rooms(query, &[&[ROOM]])));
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

fn sent(cx: &TestAppContext) -> Vec<serde_json::Value> {
    cx.host()
        .requests::<VoiceSendEvent>()
        .into_iter()
        .map(|send| serde_json::from_str(&send.event).unwrap())
        .collect()
}

fn posts(cx: &TestAppContext) -> Vec<(String, Option<u64>)> {
    cx.host()
        .requests::<Submit<messaging_trait::Asked>>()
        .into_iter()
        .map(|op| {
            let post = posted(op);
            (words_of(&post), post.at.thread())
        })
        .collect()
}

fn posted(op: messaging_trait::Op) -> messaging_trait::Post {
    match op {
        messaging_trait::Op::Post(post) => post,
        other => panic!("a call only posts: {other:?}"),
    }
}

/// What a post of a call says, which tags the agent, as each of them does to hand it the turn.
fn words_of(post: &messaging_trait::Post) -> String {
    let Said::Blocks(blocks) = &post.said else {
        panic!("a call posts no notice: {post:?}");
    };
    assert!(messaging_trait::mentioned(blocks).eq([AGENT]), "{post:?}");
    let said = messaging_trait::plain_text(blocks);
    let (_, said) = said.split_once(' ').expect("the tag, then the words");
    said.to_owned()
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
}

#[test]
fn with_no_route_the_view_offers_the_agents_the_person_has_a_direct_room_with_a_page_at_a_time() {
    let mut cx = TestAppContext::new();
    cx.host().handle::<Asked<agents_trait::Asked>>(|query| {
        Ok(agents_say(query, &[AGENT, 21, 39, 56, 66], working(None)))
    });
    cx.host().handle::<Asked<rooms_trait::Asked>>(|query| {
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
    let asked = cx.host().requests::<Asked<agents_trait::Asked>>();
    let asked: Vec<Vec<u64>> = (asked.into_iter())
        .filter_map(|query| match query {
            agents_trait::Query::Askable {
                of: Whom::These(agents),
                ..
            } => Some(agents),
            _ => None,
        })
        .collect();
    assert_eq!(asked, [vec![30, 31], vec![AGENT]], "the reader's own rooms");
    cx.host()
        .refuse::<Asked<rooms_trait::Asked>>("unavailable", "the node is catching up");
    cx.simulate_click("voice-more-agents");
    cx.run_until_parked();
    assert!(cx.find("voice-more-agents-refused").is_some());
    assert!(cx.find("voice-read-again").is_none(), "said once");
    cx.host().handle::<Asked<rooms_trait::Asked>>(|query| {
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
        .handle::<Asked<messaging_trait::Asked>>(move |query| {
            Ok(match chat_reply(query) {
                messaging_trait::Reply::Messages(mut replies) if !so_far.get() => {
                    replies.items.retain(|reply| reply.seq < 7);
                    messaging_trait::Reply::Messages(replies)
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
    let root = messaging_trait::parse_message(&talk::root_post("18.abcd", ME, AGENT));
    let root = messaging_trait::plain_text(&root);
    assert_eq!(texts[0], (root, None));
    assert!(texts[0].0.contains("Answer each ask in this thread"));
    assert_eq!(
        texts[1],
        (
            "Voice ask (call 18.abcd): Did the release ship?".to_owned(),
            Some(5)
        )
    );
    assert!(spoken(&cx).is_empty());
    replied.set(true);
    cx.host().stand::<messaging_trait::Asked>().moved();
    cx.run_until_parked();
    let [said] = spoken(&cx).try_into().expect("one spoken reply");
    assert_eq!(said["delegation_id"], serde_json::Value::Null);
    let content = said["content"].as_str().unwrap();
    assert!(content.ends_with(": It shipped this morning."), "{content}");
    cx.host().stand::<messaging_trait::Asked>().moved();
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
        .handle::<Asked<messaging_trait::Asked>>(|query| match query {
            messaging_trait::Query::Messages { .. } => Err(Error::new("later", "not yet")),
            query => Ok(chat_reply(query)),
        });
    live(&mut cx);
    cx.host().never::<Submit<messaging_trait::Asked>>();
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
        .handle::<Asked<messaging_trait::Asked>>(|query| Ok(chat_reply(query)));
    cx.host().stand::<messaging_trait::Asked>().moved();
    cx.run_until_parked();
    assert!(spoken(&cx).is_empty());
}

#[test]
fn the_agents_live_work_shows_as_a_working_row_under_the_ask() {
    let mut cx = rigged();
    cx.host().handle::<Asked<agents_trait::Asked>>(|query| {
        Ok(agents_say(query, &[AGENT], working(Some("forge_log"))))
    });
    live(&mut cx);
    let call = cx.host().stream::<VoiceConnect>();
    call.send(VoiceItem::Event(said(100, "Did the release ship?")));
    call.send(VoiceItem::Event(delegated("c1", "Did the release ship?")));
    cx.run_until_parked();
    for line in ["Asked", "Did the release ship?", "Working", "You"] {
        assert!(cx.has_text(line), "{line}: {:?}", cx.texts());
    }
    assert!(shows(&cx, "forge_log"), "{:?}", cx.texts());
}

#[test]
fn the_voice_speaks_each_finished_sentence_of_the_agents_forming_answer_once() {
    let mut cx = rigged();
    let draft = Rc::new(RefCell::new(String::new()));
    let drafting = draft.clone();
    cx.host()
        .handle::<Asked<agents_trait::Asked>>(move |query| {
            Ok(agents_say(query, &[AGENT], answering(&drafting.borrow())))
        });
    let standing = cx.host().stand::<agents_trait::Asked>();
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
        text.starts_with("Voice call 18.abcd ended: You hung up.") && thread == Some(5)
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

fn open_languages(cx: &mut TestAppContext) {
    cx.simulate_click("voice-language");
    cx.run_until_parked();
    cx.simulate_bounds("voice-language-anchor", (88., 520.), (168., 32.));
    cx.run_until_parked();
    assert!(cx.find("voice-language-search").is_some());
}

#[test]
fn choices_kept_by_the_old_screen_still_mean_the_same_on_both_sides() {
    #[derive(Serialize, Deserialize, Debug, PartialEq)]
    enum Before {
        Auto,
        Korean,
        English,
    }
    for (old, label) in [
        (Before::Auto, "Auto"),
        (Before::Korean, "한국어"),
        (Before::English, "English"),
    ] {
        let bytes = view::wire::try_encode(&old).unwrap();
        let choice: Language = view::wire::decode(&bytes).unwrap();
        assert_eq!(choice.label(), label);
        let now = view::wire::try_encode(&choice).unwrap();
        assert_eq!(view::wire::decode::<Before>(&now).unwrap(), old);
    }
    for choice in Language::offered() {
        let bytes = view::wire::try_encode(&choice).unwrap();
        assert_eq!(view::wire::decode::<Language>(&bytes).unwrap(), choice);
    }
}

#[test]
fn every_pack_can_be_chosen_before_talk_on_phone_and_desktop() {
    for touch in [false, true] {
        for (tag, name) in sentences::this_language.in_each() {
            let mut cx = rigged();
            cx.simulate_touch(touch);
            cx.run_until_parked();
            open_languages(&mut cx);
            cx.simulate_input("voice-language-search", name);
            cx.run_until_parked();
            assert!(cx.find(&format!("voice-language-{tag}")).is_some());
            cx.simulate_click(&format!("voice-language-{tag}"));
            cx.run_until_parked();
            assert!(cx.find("voice-language-search").is_none());
            assert!(cx.has_text(name));
            live(&mut cx);
            let (_, model) = sentences::model_language
                .in_each()
                .find(|(id, _)| *id == tag)
                .unwrap();
            let prompt = format!("From now on, speak {model}.");
            let messages = sent(&cx);
            assert_eq!(
                messages.iter().filter(|m| m["content"] == prompt).count(),
                1
            );
            open_languages(&mut cx);
            cx.simulate_field_key("voice-language-search", "escape");
            cx.run_until_parked();
            assert!(cx.find("voice-language-search").is_none());
            assert!(cx.has_text(name));
            assert_eq!(sent(&cx), messages);
        }
    }
}

#[test]
fn a_reply_language_picked_during_the_call_is_told_to_the_model_as_silent_context() {
    let mut cx = rigged();
    live(&mut cx);
    open_languages(&mut cx);
    cx.simulate_click("voice-language-ko");
    cx.run_until_parked();
    let told = sent(&cx);
    let told = told.last().unwrap();
    assert_eq!(told["type"], "session.thinking.append");
    assert_eq!(told["content"], "From now on, speak Korean.");
    assert!(told["delegation_id"].is_null());
    let count = sent(&cx).len();
    open_languages(&mut cx);
    cx.simulate_click("voice-language-ko");
    cx.run_until_parked();
    assert!(cx.find("voice-language-search").is_none());
    assert_eq!(sent(&cx).len(), count);
    open_languages(&mut cx);
    cx.simulate_submit("voice-language-search");
    cx.run_until_parked();
    assert_eq!(
        sent(&cx).last().unwrap()["content"],
        "From now on, answer in the language the person speaks."
    );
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
    cx.host().never::<Submit<messaging_trait::Asked>>();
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
        .handle::<Submit<messaging_trait::Asked>>(|_| Ok(applied()));
    cx.host().answer_held::<Submit<messaging_trait::Asked>>();
    cx.run_until_parked();
    let texts = posts(&cx);
    let ask = texts.iter().any(|(text, thread)| {
        text.contains("Voice ask (call 18.abcd): Check the release.") && *thread == Some(5)
    });
    let end = texts.iter().any(|(text, thread)| {
        text.starts_with("Voice call 18.abcd ended: the other side hung up.") && *thread == Some(5)
    });
    assert!(ask, "{texts:?}");
    assert!(end, "{texts:?}");
    let quoted = texts.iter().any(|(text, _)| text.contains("Thanks, bye."));
    assert!(!quoted, "no post quotes the call: {texts:?}");
}

#[test]
fn a_call_ended_before_its_thread_landed_still_posts_there_after_the_next_call_starts() {
    let mut cx = rigged();
    cx.host().never::<Submit<messaging_trait::Asked>>();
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
        .handle::<Submit<messaging_trait::Asked>>(|_| Ok(applied()));
    cx.host().answer_held::<Submit<messaging_trait::Asked>>();
    cx.run_until_parked();
    let texts = posts(&cx);
    let ask = texts.iter().any(|(text, thread)| {
        text.contains("Voice ask (call 18.abcd): Check the release.") && *thread == Some(5)
    });
    let end = texts.iter().any(|(text, thread)| {
        text.starts_with("Voice call 18.abcd ended: the other side hung up.") && *thread == Some(5)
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
    cx.host().never::<Submit<messaging_trait::Asked>>();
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
        .handle::<Asked<messaging_trait::Asked>>(|query| match query {
            messaging_trait::Query::Message { .. } => Ok(messaging_trait::Reply::Message(None)),
            query => Ok(chat_reply(query)),
        });
    cx.host()
        .handle::<Submit<messaging_trait::Asked>>(|_| Ok(applied()));
    cx.host().answer_held::<Submit<messaging_trait::Asked>>();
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
    cx.host().never::<Submit<messaging_trait::Asked>>();
    live(&mut cx);
    cx.host().stream::<VoiceConnect>().send(VoiceItem::Closed {
        reason: "the other side hung up".into(),
    });
    cx.run_until_parked();
    offered(&mut cx);
    let said = "the last call's asks may not have reached the agent";
    assert!(!shows(&cx, said), "{:?}", cx.texts());
    cx.host().refuse::<Submit<messaging_trait::Asked>>(
        "needs_gesture",
        "this op asks the person and needs a press or key",
    );
    cx.host().answer_held::<Submit<messaging_trait::Asked>>();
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
        .refuse::<Asked<agents_trait::Asked>>("unavailable", "the node is catching up");
    cx.host()
        .handle::<Asked<rooms_trait::Asked>>(|query| Ok(direct_rooms(query, &[&[ROOM]])));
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
    cx.host().handle::<Asked<agents_trait::Asked>>(|query| {
        Ok(agents_say(query, &[AGENT], working(None)))
    });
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
        .refuse::<Asked<identity_role::Contract>>("unavailable", "the node is catching up");
    cx.host().stream::<HostRoute>().send("dm-18-21".into());
    cx.run_until_parked();
    assert!(cx.has_text("Try again"), "{:?}", cx.texts());
    cx.host()
        .handle::<Asked<identity_role::Contract>>(|query| Ok(named(query)));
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
        vec![messaging_trait::NAME.to_owned()]
    );
    assert!(cx.host().requests::<VoiceConnect>().is_empty());
    assert!(shows(&cx, "the person did not confirm"), "{:?}", cx.texts());
}

#[test]
fn a_call_whose_thread_chat_refuses_says_so_on_the_call_screen() {
    let mut cx = rigged();
    cx.host().refuse::<Submit<messaging_trait::Asked>>(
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
        .handle::<Asked<messaging_trait::Asked>>(|query| match query {
            messaging_trait::Query::Messages { .. } => {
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
        .handle::<Asked<messaging_trait::Asked>>(|query| Ok(chat_reply(query)));
    cx.host().stand::<messaging_trait::Asked>().moved();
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
    let posted = cx.host().requests::<Submit<messaging_trait::Asked>>().len();
    call.send(VoiceItem::Connected);
    cx.run_until_parked();
    assert!(!cx.has_text("Reconnecting"), "{:?}", cx.texts());
    assert_eq!(
        cx.host().requests::<Submit<messaging_trait::Asked>>().len(),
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
        ask.starts_with("Voice ask (call 18.abcd): Has the release shipped?"),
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

fn huddle_room(query: resource_trait::Query) -> resource_trait::Reply {
    seated_in(query, |_| true)
}

/// What a room only its members write in answers, `is_seated` saying who is one.
fn seated_in(
    query: resource_trait::Query,
    is_seated: impl Fn(&Principal) -> bool,
) -> resource_trait::Reply {
    match query {
        resource_trait::Query::Access { .. } => resource_trait::Reply::Access(Some(Access {
            posting: resource_trait::Posting::Asked,
            ..Access::OPEN
        })),
        resource_trait::Query::Admits {
            to: To::Post, who, ..
        } => resource_trait::Reply::Admits(who.into_iter().filter(is_seated).collect()),
        other => panic!("a huddle's room is asked who writes there: {other:?}"),
    }
}

const RENAMED_HUDDLE: &str = "acme/huddle";

#[test]
fn a_huddle_call_joins_the_lent_room_tells_who_speaks_and_asks_in_the_huddles_thread() {
    let (mut cx, voice) = rigged_view();
    cx.host()
        .handle::<Asked<resource_trait::Asked>>(|query| Ok(huddle_room(query)));
    cx.host().fills(calls_trait::NAME, Some(RENAMED_HUDDLE));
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
    assert!(ask.starts_with("Voice ask"), "{ask}");
    assert!(ask.contains("Asked by: Account 15 (15)"), "{ask}");
    assert!(ask.contains("In the huddle: "), "{ask}");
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
        .handle::<Asked<resource_trait::Asked>>(|query| Ok(huddle_room(query)));
    cx.host().fills(calls_trait::NAME, Some(RENAMED_HUDDLE));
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
    cx.host().never::<Asked<programs_role::Contract>>();
    cx.host().never::<Asked<identity_role::Contract>>();
    cx.host().never::<Asked<rooms_trait::Asked>>();
    cx.host().never::<Asked<messaging_trait::Asked>>();
    cx.host().never::<Asked<agents_trait::Asked>>();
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
            kind: voice_agents_trait::VOICE_LEFT.to_owned(),
            body: b"the budget is spent".to_vec(),
        }]
    );
}

#[test]
fn an_agent_picked_in_a_huddle_is_called_and_speaks_as_itself_before_its_name_is_read() {
    const UNREAD: u64 = 22;
    let (mut cx, voice, told) = rigged_in_a_huddle();
    cx.host().handle::<Asked<agents_trait::Asked>>(|query| {
        Ok(agents_say(query, &[UNREAD], working(None)))
    });
    cx.host()
        .handle::<Asked<rooms_trait::Asked>>(|query| Ok(direct_rooms(query, &[&["dm-18-22"]])));
    cx.host()
        .refuse::<Asked<identity_role::Contract>>("unavailable", "the node is catching up");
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
    cx.host()
        .handle::<Asked<resource_trait::Asked>>(move |query| Ok(seated_in(query, |_| seats.get())));
    drawn_in_the_call(&mut cx);
    cx.simulate_click("room-dm-17-18");
    cx.run_until_parked();
    assert!(shows(&cx, "chief can't answer here"), "{:?}", cx.texts());
    assert!(cx.find("room-dm-17-18").is_some(), "{:?}", cx.texts());
    seated.set(true);
    cx.host().stand::<resource_trait::Asked>().moved();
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
            true => PostFate::Failed,
            false => PostFate::Posted,
        };
        cx.host()
            .handle::<Asked<agents_trait::Asked>>(move |query| {
                let work = (*drafting.borrow()).map_or_else(Work::default, answering);
                Ok(agents_tell(query, &[AGENT], work, None, |_| fate))
            });
        let standing = cx.host().stand::<agents_trait::Asked>();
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
    cx.host()
        .handle::<Asked<resource_trait::Asked>>(|query| Ok(seated_in(query, |_| false)));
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
        .handle::<Asked<messaging_trait::Asked>>(move |query| match query {
            messaging_trait::Query::Messages { .. } => Err(later.clone()),
            query => Ok(chat_reply(query)),
        });
    live(&mut cx);
    cx.host().stream::<HostRoute>().send("dm-18-21".into());
    cx.run_until_parked();
    let call = cx.host().stream::<VoiceConnect>();
    call.send(VoiceItem::Event(delegated("c1", "What shipped?")));
    cx.run_until_parked();
    cx.host()
        .handle::<Asked<messaging_trait::Asked>>(|query| Ok(chat_reply(query)));
    cx.host().stand::<messaging_trait::Asked>().moved();
    cx.run_until_parked();
    assert_eq!(spoken(&cx).len(), 1, "the agent called is heard still");
    assert!(cx.has_text("Voice · with chief"), "{:?}", cx.texts());
    call.send(VoiceItem::Closed {
        reason: "the other side hung up".into(),
    });
    cx.run_until_parked();
    let said = cx.host().requests::<Submit<messaging_trait::Asked>>();
    assert_eq!(said.len(), 3, "its header, the ask and its end");
    for op in said {
        let post = posted(op);
        assert_eq!(post.at.resource, the_calls_place());
        assert!(!words_of(&post).is_empty(), "{post:?}");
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
    let rooms = |query| {
        let resource_trait::Query::Admits { id, .. } = &query else {
            return Ok(huddle_room(query));
        };
        let is_open = id == "open";
        Ok(seated_in(query, |_| is_open))
    };
    cx.host().handle::<Asked<resource_trait::Asked>>(rooms);
    let route = cx.host().stream::<HostRoute>();
    route.send("huddle/call-1/team".into());
    cx.run_until_parked();
    cx.host().never::<Asked<resource_trait::Asked>>();
    cx.simulate_click("room-dm-17-18");
    cx.run_until_parked();
    cx.host().handle::<Asked<resource_trait::Asked>>(rooms);
    route.send("huddle/call-2/open".into());
    cx.run_until_parked();
    cx.simulate_click("room-dm-17-18");
    cx.run_until_parked();
    cx.host().answer_held::<Asked<resource_trait::Asked>>();
    cx.run_until_parked();
    let barred = cx.update(&voice, |voice, _, _| voice.barred_words());
    assert_eq!(barred, None);
    assert!(cx.find("talk").is_some(), "{:?}", cx.texts());
}

#[test]
fn the_budget_sheet_fits_the_field_and_then_its_problem() {
    for touch in [false, true] {
        let mut cx = rigged();
        cx.simulate_touch(touch);
        cx.simulate_resize(390., 844.);
        cx.run_until_parked();
        let budget = "voice-budget";
        if !touch {
            let style = cx.style(budget);
            assert!(style.background.is_none() && style.border_color.is_none());
        }
        cx.simulate_click(budget);
        cx.run_until_parked();
        cx.assert_fitted_sheet("voice-budget-sheet");
        cx.simulate_input("voice-budget-amount", "ten");
        cx.simulate_click("voice-budget-save");
        cx.run_until_parked();
        assert!(cx.has_text(&budget_cents("ten").unwrap_err()));
        cx.assert_fitted_sheet("voice-budget-sheet");
    }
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
    let asked = cx.host().stand::<messaging_trait::Asked>();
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
