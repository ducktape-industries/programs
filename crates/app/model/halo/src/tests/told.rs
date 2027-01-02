//! The words an app told of a request, as they are put into it and taken out of its answer, and the files
//! its messages attach, as whoever answers it is shown them.
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use abi::role::halo::{BLOBS_READ, BlobsRead};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use contract::talk::{Own, Text};
use encryption_role::{Resource, Sealed};
use model_wire::{
    Block, Class, Event, Failure, Lane, Message, Request, Stop, Summarized, SummaryEvent, Usage,
    UserBlock,
};
use program::{Awaiting, Ctx, Error, MockHost, Program, QueryCtx};
use sealed_words::{File, Holds, Part, files_text, filled, held, open};

use turn_words::UNSAID;

use super::*;
use crate::files;
use crate::holding::Known;
use crate::words::{Words, unsaid};

const SAID: &str = "I see the doctor at 3";
const MESSAGE: &str = "18/m-1";

fn own() -> Own {
    Own {
        person: 18,
        agent: 21,
        of: Resource::new("chat", "room", "dm"),
        item: "21/7/1".into(),
        talk: "7".into(),
        readable: Vec::new(),
    }
}

fn said(item: &str, words: &str) -> Text {
    Text::new(item, [3; 32], words.as_bytes())
}

fn encrypted() -> Sealed {
    Sealed {
        version: 1,
        bytes: vec![0; 50],
    }
}

fn stands(holds: Holds, text: &Text) -> String {
    let blank = Part::blank(holds, text, false).unwrap();
    let sealed = Some(encrypted());
    Part { sealed, ..blank }.token()
}

fn token(text: &Text) -> String {
    stands(Holds::Words, text)
}

fn text(text: impl Into<String>) -> UserBlock {
    UserBlock::Text { text: text.into() }
}

fn request(blocks: Vec<UserBlock>) -> Request {
    Request {
        system: vec!["Keep notes.".into()],
        messages: vec![Message::User { blocks }],
        ..Request::default()
    }
}

fn told(texts: Vec<Text>) -> Words {
    told_for(own(), texts)
}

fn told_for(own: Own, texts: Vec<Text>) -> Words {
    let known = Known {
        held: Rc::new(held(&texts)),
        gone: Rc::new(BTreeSet::new()),
    };
    Words::of(own, known, [4; 32])
}

fn reply(said: Vec<Block>) -> model_wire::Reply {
    model_wire::Reply {
        model: "a-model".into(),
        lane: Lane::default(),
        said,
        stop: Stop::EndTurn,
        usage: Usage::default(),
        prompt: None,
        context: None,
        stop_details: Some(format!("it said {SAID}")),
    }
}

fn answered(words: &mut Words, blocks: Vec<Block>) -> Vec<Block> {
    match words.event(Event::Reply(reply(blocks))) {
        Some(Event::Reply(told)) => {
            assert_eq!(told.stop_details.as_deref(), Some(UNSAID));
            told.said
        }
        other => panic!("a turn's end goes on: {other:?}"),
    }
}

/// `text`, which may be JSON since a part has no letter that JSON escapes, with its blank parts encrypted.
fn made(text: &str) -> String {
    filled(text, &mut || Some(encrypted())).unwrap()
}

#[test]
fn a_request_opens_with_what_was_told_and_each_text_of_its_answer_stands_blank() {
    let first = said(MESSAGE, SAID);
    let mut asked = request(vec![text(format!("heard: {}", token(&first)))]);
    let mut words = told(vec![first]);
    words.put_into(&mut asked);
    let blocks = vec![text(format!("heard: {SAID}"))];
    assert_eq!(asked.messages, [Message::User { blocks }]);
    assert_eq!(asked.system, ["Keep notes."]);

    let piece = Event::Delta {
        index: 0,
        text: "At 4".into(),
    };
    assert_eq!(words.event(piece), None, "its length would tell of it");
    let says = vec![Block::Text {
        text: "At **4**, then.".into(),
        citations: Vec::new(),
    }];
    let told = answered(&mut words, says);
    let [Block::Text { text, .. }] = told.as_slice() else {
        panic!("{told:?}")
    };
    let texts = words.blank();
    let names: Vec<&str> = texts.iter().map(|text| text.item.as_str()).collect();
    assert_eq!(names, ["21/7/1/0", "21/7/1/0/notice"]);
    assert_eq!(open(&made(text), &held(texts)), "At **4**, then.");

    let failed = Failure::new(Class::Wire, format!("refused: {SAID}"));
    let Some(Event::Failed(told)) = words.event(Event::Failed(failed)) else {
        panic!("a failed turn's end goes on")
    };
    assert_eq!((told.class, told.message.as_str()), (Class::Wire, UNSAID));
}

#[test]
fn words_nobody_told_are_said_not_to_be_decrypted() {
    let of_another = said("39/m-1", SAID);
    let untold = said(MESSAGE, SAID);
    let blocks = [of_another, untold].map(|said| text(token(&said)));
    let mut asked = request(blocks.into());
    told(Vec::new()).put_into(&mut asked);
    let sent = serde_json::to_string(&asked).unwrap();
    assert!(!sent.contains("[[sealed") & !sent.contains(SAID), "{sent}");
    assert_eq!(sent.matches("could not be decrypted").count(), 2);
}

#[test]
fn what_an_open_tool_is_called_with_stays_in_the_clear_and_holds_no_part_an_agent_copied() {
    let first = said(MESSAGE, SAID);
    let copied = token(&first);
    let mut asked = request(vec![text(&copied)]);
    let own = Own {
        readable: vec!["post".to_owned()],
        ..own()
    };
    let mut words = told_for(own, vec![first]);
    words.put_into(&mut asked);
    let called = |name: &str| Block::ToolUse {
        id: "c1".into(),
        name: name.into(),
        input: format!(r#"{{"text":"{copied}"}}"#),
    };
    let told = answered(&mut words, vec![called("post"), called("files_read")]);
    let [
        Block::ToolUse { input: posted, .. },
        Block::ToolUse { input: read, .. },
    ] = told.as_slice()
    else {
        panic!("{told:?}")
    };
    assert!(posted.starts_with(r#"{"text":"[[ sealed:"#), "{posted}");
    assert!(read.starts_with("[[sealed:21/7/1/"), "{read}");
    assert_eq!(words.blank().len(), 1);
}

#[test]
fn what_a_provider_issued_goes_back_to_it_as_it_made_it_or_not_at_all() {
    let searched = Block::ServerToolUse {
        id: "srvtoolu_1".into(),
        name: "web_search".into(),
        input: r#"{"query":"clinic"}"#.into(),
    };
    let says = vec![
        Block::Reasoning {
            text: "Which clinic?".into(),
            sealed: Some("a signature".into()),
        },
        Block::Redacted {
            sealed: "held back".into(),
        },
        searched,
        Block::ServerToolResult {
            sealed: r#"{"tool_use_id":"srvtoolu_1","content":"clinic"}"#.into(),
        },
    ];
    let mut words = told(Vec::new());
    let blank = serde_json::to_string(&answered(&mut words, says.clone())).unwrap();
    let texts = words.blank().to_vec();
    let stand: Vec<Block> = serde_json::from_str(&made(&blank)).unwrap();
    let asked_after = |texts: Vec<Text>| {
        let mut request = Request {
            messages: vec![Message::Assistant {
                lane: Lane::default(),
                blocks: stand.clone(),
            }],
            ..Request::default()
        };
        told(texts).put_into(&mut request);
        match request.messages.pop() {
            Some(Message::Assistant { blocks, .. }) => blocks,
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(asked_after(texts), says);
    let kept = asked_after(Vec::new());
    let [
        Block::Reasoning { sealed: None, .. },
        Block::ServerToolUse { .. },
    ] = kept.as_slice()
    else {
        panic!("only what was not told is told as gone: {kept:?}")
    };
}

#[test]
fn a_summary_stands_blank_with_what_its_provider_issued_beside_it() {
    let mut words = told(Vec::new());
    let summary = SummaryEvent::Summary(Summarized {
        text: "They see a doctor.".into(),
        sealed: Some("a signature".into()),
        lane: Lane::default(),
        tokens: 40,
        model: None,
        usage: None,
    });
    let SummaryEvent::Summary(told) = words.summary(summary) else {
        panic!("a summary goes on")
    };
    let texts = held(words.blank());
    assert_eq!(open(&made(&told.text), &texts), "They see a doctor.");
    let issued = told.sealed.unwrap();
    assert_eq!(open(&made(&issued), &texts), "a signature");
    let failed = SummaryEvent::Failed(Failure::new(Class::Wire, SAID));
    let SummaryEvent::Failed(failed) = words.summary(failed) else {
        panic!("a failed summary goes on")
    };
    assert_eq!(failed.message, UNSAID);
}

#[test]
fn a_refused_account_says_nothing_its_provider_said() {
    let why = || format!("refused: {SAID}");
    let refused = unsaid(Report::Refused { why: why() });
    assert_eq!(refused, Report::Refused { why: UNSAID.into() });
    let of_its_access = Report::RefusedAccess {
        why: why(),
        ends: 5,
    };
    let told = Report::RefusedAccess {
        why: UNSAID.into(),
        ends: 5,
    };
    assert_eq!(unsaid(of_its_access), told);
}

const FILE: [u8; 32] = [6; 32];

fn attached(name: &str, media: &str, bytes: &[u8]) -> (File, Vec<Vec<u8>>) {
    let pieces: Vec<&[u8]> = bytes.chunks(seal::segments::SEGMENT as usize).collect();
    let sealed = pieces.iter().enumerate().map(|(index, piece)| {
        let is_last = index + 1 == pieces.len();
        seal::segments::seal(&FILE, index as u64, is_last, piece).unwrap()
    });
    let sealed: Vec<Vec<u8>> = sealed.collect();
    let file = File {
        name: name.into(),
        media: media.into(),
        size: bytes.len() as u64,
        key: FILE,
        chunks: (0..sealed.len()).map(|index| [index as u8; 32]).collect(),
        meta: BTreeMap::new(),
    };
    (file, sealed)
}

struct Showing;

const SHOWN: &str = "shown";

impl Program for Showing {
    const NAME: &'static str = contract::PROGRAM;
    type Op = (String, Vec<Text>);
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl Awaiting for Showing {
    async fn execute(ctx: Ctx, (asked, texts): (String, Vec<Text>)) -> Result<(), Error> {
        let mut request: Request = serde_json::from_str(&asked).unwrap();
        let attached = told(texts).put_into(&mut request);
        files::shown(&ctx, &mut request, attached).await;
        let shown = serde_json::to_vec(&request).unwrap();
        ctx.call_raw(SHOWN, shown).await.map(drop)
    }
}

/// What the provider is sent of a message that attaches `file`, with another after it.
fn shown((file, sealed): (File, Vec<Vec<u8>>)) -> Vec<UserBlock> {
    let look = said(MESSAGE, "look");
    let files = files_text("18/m-1/files", [3; 32], &[file]);
    let says = format!("{}{}", token(&look), stands(Holds::Files, &files));
    let asked = serde_json::to_string(&request(vec![text(says), text("and then")])).unwrap();
    let mut shown = Vec::new();
    let asked = (asked, vec![look, files]);
    let (ran, _) = MockHost::placed().run_placed::<Showing>(&asked, |call| {
        if call.target == SHOWN {
            shown.clone_from(&call.payload);
            return Ok(Vec::new());
        }
        assert_eq!(call.target, BLOBS_READ);
        let asked: BlobsRead = abi::decode(&call.payload).unwrap();
        let blob = |id: &abi::BlobId| {
            let body = sealed.get(usize::from(id.digest()[0]))?.clone();
            let kind = "chunk".to_owned();
            Some(abi::Blob { kind, body })
        };
        let held: Vec<_> = asked.ids.iter().map(blob).collect();
        Ok(abi::encode(&held))
    });
    ran.unwrap();
    let request: Request = serde_json::from_slice(&shown).unwrap();
    let [Message::User { blocks }] = request.messages.as_slice() else {
        panic!("{:?}", request.messages)
    };
    blocks.clone()
}

/// The words in place of a file, where words are all that is shown of it.
fn said_of(file: (File, Vec<Vec<u8>>)) -> String {
    let blocks = shown(file);
    let [look, UserBlock::Text { text: said }, after] = blocks.as_slice() else {
        panic!("{blocks:?}")
    };
    assert_eq!((look, after), (&text("look"), &text("and then")));
    said.clone()
}

#[test]
fn a_file_is_put_together_and_shown_where_its_message_attached_it_by_what_it_is() {
    let mut bytes = b"%PDF-1.7\n".to_vec();
    bytes.resize(seal::segments::SEGMENT as usize + 10, 7);
    let blocks = shown(attached("lease", "application/octet-stream", &bytes));
    let [
        look,
        UserBlock::Text { text: named },
        UserBlock::Image { media, data },
        after,
    ] = blocks.as_slice()
    else {
        panic!("{blocks:?}")
    };
    assert_eq!((look, after), (&text("look"), &text("and then")));
    assert!(named.starts_with("lease: application/pdf, "), "{named}");
    assert_eq!(media, model_wire::PDF);
    assert_eq!(STANDARD.decode(data).unwrap(), bytes);
}

#[test]
fn a_text_is_shown_from_its_beginning_and_a_long_one_says_it_is_cut() {
    let short = said_of(attached("list.md", "text/markdown", "milk, 빵".as_bytes()));
    assert_eq!(short, "list.md, a text:\nmilk, 빵");
    let long = said_of(attached(
        "log",
        "text/plain",
        "가".repeat(100_000).as_bytes(),
    ));
    let (named, read) = long.split_once('\n').unwrap();
    assert!(named.contains("only the first 128 KB"), "{named}");
    assert!(read.chars().all(|letter| letter == '가'));
}

#[test]
fn what_the_agent_can_not_read_of_a_file_it_is_told() {
    let voice = said_of(attached("voice.m4a", "audio/mp4", b"....ftyp"));
    assert!(voice.contains("can't hear"), "{voice}");
    let archive = said_of(attached("a.zip", "application/zip", b"PK\x03\x04\0\0\xff"));
    assert!(archive.contains("no other kind of file"), "{archive}");
    let (file, _) = attached("gone.txt", "text/plain", b"gone");
    let gone = said_of((file, Vec::new()));
    assert!(gone.contains("does not hold it"), "{gone}");
    let (file, mut sealed) = attached("mended.txt", "text/plain", b"was this");
    sealed[0][0] ^= 1;
    assert!(said_of((file, sealed)).contains("does not open it"));
}
