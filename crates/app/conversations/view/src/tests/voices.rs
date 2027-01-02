//! A voice from the press that starts it to the post that carries it, and the card it plays on, on a
//! pointer and on touch, against a host that says what its microphone and its speaker do.
use super::attachments::{begins, png};
use super::full_width::{drawn, page_wide};
use super::kept_drafts::{hears_the_change, record};
use super::seals::{elsewhere, lands};
use super::threads::room_of;
use super::*;
use crate::voice::Stage;
use conversations::{Op, Said};
use files_trait::{BlobId, Change as Changed};
use std::collections::BTreeMap;
use view::methods::{
    BlobGet, ClipboardWrite, HostMethods, HostShow, Hosted, OpPut, Picked, Place, Putting,
};
use view::testing::laid::laid;
use view::wire::{MicCommand, Node};
use view::{MediaState, MediaStatus, Playback, Taken};

const CHUNK: [u8; 32] = [9; 32];
const SNAPSHOT: [u8; 32] = [5; 32];
const SOUND: &str = "chat-voice-heard";

#[derive(Clone, Default)]
pub(super) struct Kept(Rc<RefCell<Vec<(String, files_trait::Held)>>>);

impl Kept {
    pub(super) fn holds(&self, path: &str, chunk: [u8; 32]) {
        self.put(path, &BTreeMap::new(), 3, vec![BlobId::Sha256(chunk)]);
    }

    pub(super) fn holds_sealed(&self, path: &str, chunk: [u8; 32]) {
        self.holds(path, chunk);
        self.0
            .borrow_mut()
            .last_mut()
            .expect("what was put")
            .1
            .sealed = true;
    }

    fn put(&self, path: &str, meta: &BTreeMap<String, String>, size: u64, chunks: Vec<BlobId>) {
        let piece = |blob| files_trait::Piece { blob, len: 3 };
        let held = files_trait::Held {
            size,
            meta: meta.clone(),
            sealed: false,
            pieces: chunks.into_iter().map(piece).collect(),
        };
        self.0.borrow_mut().push((path.to_owned(), held));
    }

    pub(super) fn answer(&self, query: files_trait::Query) -> files_trait::Reply {
        let kept = self.0.borrow();
        match query {
            files_trait::Query::Stat { path, .. } => {
                let at = kept.iter().position(|(held, _)| *held == path);
                let entry = at.map(|at| files_trait::EntryInfo {
                    path,
                    node: files_trait::Node::File {
                        file: BlobId::Sha256([at as u8 + 1; 32]),
                        size: 3,
                        exec: false,
                    },
                    meta: Default::default(),
                });
                files_trait::Reply::Stood(files_trait::Stood {
                    snapshot: Some(files_trait::Snapshot::named(BlobId::Sha256(SNAPSHOT))),
                    entry,
                })
            }
            files_trait::Query::Held { file, .. } => {
                let BlobId::Sha256([at, ..]) = file else {
                    panic!("files names its files by sha256")
                };
                files_trait::Reply::Held(kept.get(at as usize - 1).map(|(_, held)| held.clone()))
            }
            files_trait::Query::Stands { .. } => files_trait::Reply::Stood(files_trait::Stood {
                snapshot: None,
                entry: None,
            }),
            files_trait::Query::Begins { .. } => begins(png(96, 96)),
            query => panic!("unexpected files query: {query:?}"),
        }
    }

    pub(super) fn serve(&self, cx: &mut TestAppContext) {
        super::attachments::no_folder(cx);
        let answers = self.clone();
        cx.host()
            .handle::<Ask<files_trait::Asked>>(move |query| Ok(answers.answer(query)));
        let takes = self.clone();
        cx.host().handle::<Submit<files_trait::Asked>>(move |op| {
            let files_trait::Op::Commit(files_trait::Commit { changes, .. }) = op;
            for change in changes {
                match change {
                    Changed::Put {
                        path,
                        meta,
                        size,
                        blobs: chunks,
                        ..
                    } => takes.put(&path, &meta, size, chunks),
                    Changed::Remove { .. } | Changed::Keep { .. } => {}
                }
            }
            Ok(view::testing::applied(Vec::new()))
        });
        cx.host().handle::<BlobGet>(|_| Ok(Some(vec![1, 2, 3])));
        let _ = cx.host().stream::<OpPut>();
    }
}

fn draft() -> String {
    format!("draft-{}", place())
}

fn editor() -> String {
    format!("{}/editor", draft())
}

fn send(touch: bool) -> String {
    match touch {
        true => "send".to_owned(),
        false => format!("{}/send", draft()),
    }
}

fn mic(touch: bool) -> String {
    match touch {
        true => "send".to_owned(),
        false => format!("{}/voice", draft()),
    }
}

fn opened_speaking(touch: bool) -> (TestAppContext, Entity<Conversation>, Talk, Kept) {
    let kept = Kept::default();
    let serves = kept.clone();
    let (mut cx, view, talk) = opened_with(move |cx| serves.serve(cx));
    cx.simulate_touch(touch);
    cx.run_until_parked();
    (cx, view, talk, kept)
}

fn asked_of_the_microphone(cx: &TestAppContext, said: u64) -> Vec<MicCommand> {
    match cx.find(&format!("chat-voice-{said}")) {
        Some(Node::Microphone { commands, .. }) => commands.clone(),
        other => panic!("no microphone: {other:?}"),
    }
}

fn hears(cx: &mut TestAppContext, said: u64, state: MediaState) {
    cx.simulate_media_state(format!("chat-voice-{said}"), state);
    cx.run_until_parked();
}

fn records(cx: &mut TestAppContext, said: u64, slices: usize) {
    let recording = MediaState {
        status: MediaStatus::Live,
        playback: Playback::Recording,
        ..Default::default()
    };
    hears(cx, said, recording);
    for slice in 0..slices {
        let at_ms = 100 * (slice as u64 + 1);
        cx.simulate_level(
            &format!("chat-voice-{said}"),
            (slice % 5) as f32 / 4.,
            at_ms,
        );
    }
    cx.run_until_parked();
}

fn hands_over(cx: &mut TestAppContext, said: u64, ms: u64) {
    let file = Picked {
        file: 40 + said,
        name: "take.ogg".into(),
        size: 3,
    };
    let taken = MediaState {
        status: MediaStatus::Live,
        taken: Some(Taken { file, ms }),
        ..Default::default()
    };
    hears(cx, said, taken);
}

fn uploads(cx: &mut TestAppContext) {
    cx.host().stream::<OpPut>().send(Putting::Held(vec![CHUNK]));
    cx.run_until_parked();
}

fn posted(talk: &Talk) -> Vec<(String, Vec<conversations::message::Attachment>)> {
    let posted = talk.posted.borrow();
    let blocks = posted.iter().filter_map(|op| match op {
        conversations::Op::Post { blocks, .. } => Some(blocks),
        _ => None,
    });
    let files = |blocks: &Vec<conversations::Block>| {
        let attached = blocks.iter().filter_map(|block| match block {
            conversations::Block::Attachment(file) => Some(file.clone()),
            _ => None,
        });
        attached.collect()
    };
    blocks
        .map(|blocks| (words_of(blocks), files(blocks)))
        .collect()
}

pub(super) fn words_of(blocks: &[conversations::Block]) -> String {
    let spans = blocks.iter().filter_map(|block| match block {
        conversations::Block::Paragraph(spans) => Some(spans),
        _ => None,
    });
    spans.flatten().map(|span| span.text.as_str()).collect()
}

fn chip() -> String {
    format!("{}/file/1/voice", draft())
}

#[test]
fn a_press_records_a_second_keeps_and_a_send_posts_the_voice_with_its_shape() {
    for touch in [false, true] {
        let (mut cx, _view, talk, kept) = opened_speaking(touch);
        assert!(cx.find("chat-voice-1").is_none(), "nothing listens unasked");
        cx.simulate_click(&mic(touch));
        assert_eq!(asked_of_the_microphone(&cx, 1), [MicCommand::Take]);
        records(&mut cx, 1, 24);
        assert!(cx.has_text("0:02"), "{:?}", cx.texts());
        cx.simulate_click(&format!("{}/keep", draft()));
        assert_eq!(asked_of_the_microphone(&cx, 1), [MicCommand::Keep]);
        hands_over(&mut cx, 1, 2400);
        assert!(
            cx.find("chat-voice-1").is_none(),
            "the microphone is let go"
        );
        assert!(cx.find(&chip()).is_some());
        assert!(posted(&talk).is_empty(), "a kept voice waits to be sent");
        uploads(&mut cx);
        assert!(kept.0.borrow().is_empty(), "nobody finds it in Files yet");
        cx.simulate_click(&send(touch));
        cx.run_until_parked();
        uploads(&mut cx);
        let posted = posted(&talk);
        let [(said, files)] = posted.as_slice() else {
            panic!("one post: {posted:?}")
        };
        let [file] = files.as_slice() else {
            panic!("one file: {files:?}")
        };
        assert_eq!(said, "");
        assert_eq!(file.name, crate::voice::NAME);
        assert_eq!(file.content_type, "audio/ogg");
        let kept = kept.0.borrow();
        let (_, held) = kept.first().expect("the file was committed");
        let voice = crate::voice::Voice::in_meta(&held.meta).expect("its shape");
        assert_eq!((voice.ms, voice.levels.len()), (2400, 24));
        assert_eq!(voice.levels[..3], [0, 64, 128]);
    }
}

/// The field under it takes the keyboard for any press it is handed.
#[test]
fn a_finger_on_a_voice_kept_in_the_field_never_reaches_the_field() {
    for touch in [false, true] {
        let (mut cx, ..) = opened_speaking(touch);
        cx.simulate_click(&mic(touch));
        records(&mut cx, 1, 24);
        cx.simulate_click(&format!("{}/keep", draft()));
        hands_over(&mut cx, 1, 2400);
        assert_eq!(cx.interactivity(&chip()).block_mouse_except_scroll, touch);
    }
}

#[test]
fn the_button_itself_waits_for_the_microphone_and_a_press_on_it_takes_the_wait_back() {
    for touch in [false, true] {
        let (mut cx, view, _, _) = opened_speaking(touch);
        let offers = |cx: &TestAppContext| cx.interactivity(&mic(touch)).aria.label.clone();
        let over_the_field = |cx: &TestAppContext| {
            let strip = format!("{}/saying", draft());
            cx.style(&strip).size.height
        };
        let stood = over_the_field(&cx);
        cx.simulate_click(&mic(touch));
        assert_eq!(
            offers(&cx).as_deref(),
            Some(words::AWAITING_MICROPHONE.said())
        );
        assert!(cx.find("opening").is_some(), "touch: {touch}");
        let stands = over_the_field(&cx);
        assert_eq!(stands, stood, "the messages stay under the question");
        cx.simulate_click(&mic(touch));
        assert_eq!(offers(&cx).as_deref(), Some(words::SAY_A_VOICE.said()));
        assert!(cx.find("chat-voice-1").is_none(), "touch: {touch}");
        view.read(|chat| assert!(!chat.microphone_is_held()));
    }
}

#[test]
fn on_a_phone_what_keeps_a_recording_is_within_what_a_field_says_it_reaches() {
    const USUAL: (f32, f32) = (402., 780.);
    const LARGE_LETTERS: (f32, f32) = (200., 433.);
    let looks = [(false, USUAL), (true, USUAL), (true, LARGE_LETTERS)];
    for (full_width, (wide, tall)) in looks {
        for (route, thread) in [(page_wide(), ""), (a_whole_page_thread(2), "/2")] {
            let kept = Kept::default();
            let (mut cx, view) = drawn(full_width, route, Talk::new(), |cx| kept.serve(cx));
            cx.simulate_resize(wide, tall);
            cx.run_until_parked();
            cx.simulate_click(&mic(true));
            records(&mut cx, 1, 24);
            let key = format!("draft-{}{thread}", room_of(&view));
            let stands = laid(cx.node(&format!("{key}/drop")), cx.styles(), wide);
            let [field, keep] = ["drop", "keep"].map(|part| {
                let place = stands.place(&format!("{key}/{part}"));
                place.expect("it is drawn")
            });
            let reaches = field.bottom - keep.top;
            let is_narrow = view.read(|chat| chat.layout.narrow());
            assert_eq!(is_narrow, (wide, tall) == LARGE_LETTERS);
            assert!(
                reaches <= conversations::frame::pressed_up_to(is_narrow),
                "{wide} wide, full width: {full_width}, thread: {thread:?}: {reaches}"
            );
        }
    }
}

#[test]
fn a_recording_is_as_long_as_the_app_says_however_seldom_it_tells() {
    let (mut cx, view, _, _) = opened_speaking(false);
    cx.simulate_click(&mic(false));
    records(&mut cx, 1, 10);
    cx.simulate_level("chat-voice-1", 1., 4_000);
    cx.run_until_parked();
    assert!(cx.has_text("0:04"), "{:?}", cx.texts());
    cx.simulate_click(&format!("{}/keep", draft()));
    hands_over(&mut cx, 1, 4_000);
    view.read(|chat| {
        let voice = &chat.drafts.get(&draft()).unwrap().attachments[0].voice;
        let levels = &voice.as_ref().expect("a voice").levels;
        assert_eq!(levels[3..], vec![255; levels.len() - 3], "{levels:?}");
    });
}

#[test]
fn send_stays_where_it_is_on_a_phone_while_there_is_something_that_cannot_go_yet() {
    let (mut cx, _view, _, _) = opened_speaking(true);
    let offers = |cx: &TestAppContext| cx.interactivity("send").aria.label.clone();
    assert_eq!(offers(&cx).as_deref(), Some(words::SAY_A_VOICE.said()));
    cx.simulate_click(&mic(true));
    records(&mut cx, 1, 8);
    cx.simulate_click(&format!("{}/keep", draft()));
    hands_over(&mut cx, 1, 800);
    cx.host()
        .stream::<OpPut>()
        .refuse("unavailable", "the node went away");
    cx.run_until_parked();
    assert_eq!(offers(&cx).as_deref(), Some(words::SEND.said()));
    let files = format!("{}/files", draft());
    assert_eq!(
        cx.interactivity(&files).aria.label.as_deref(),
        Some("1 file")
    );
    assert!(!cx.has_text("1 file"));
}

#[test]
fn a_send_while_recording_waits_for_the_voice_and_goes_out_with_it() {
    for touch in [false, true] {
        let (mut cx, _view, talk, _) = opened_speaking(touch);
        cx.simulate_click(&mic(touch));
        records(&mut cx, 1, 12);
        cx.simulate_input(&editor(), "listen to this");
        press_for_one_frame(&mut cx, &send(touch));
        assert_eq!(asked_of_the_microphone(&cx, 1), [MicCommand::Keep]);
        // the field's clear lands, and the words still wait for the voice
        cx.run_until_parked();
        assert!(posted(&talk).is_empty(), "the words wait");
        hands_over(&mut cx, 1, 1200);
        uploads(&mut cx);
        let posted = posted(&talk);
        let [(said, files)] = posted.as_slice() else {
            panic!("one post: {posted:?}")
        };
        assert_eq!((said.as_str(), files.len()), ("listen to this", 1));
        assert_eq!(cx.field_text(&editor()).as_deref(), Some(""));
    }
}

#[test]
fn a_take_that_ends_with_nothing_gives_the_waiting_words_back() {
    let (mut cx, _view, talk, _) = opened_speaking(false);
    cx.simulate_click(&mic(false));
    records(&mut cx, 1, 3);
    cx.simulate_input(&editor(), "listen to this");
    cx.simulate_click(&send(false));
    cx.run_until_parked();
    let gone = MediaState {
        status: MediaStatus::Gone,
        ..Default::default()
    };
    hears(&mut cx, 1, gone);
    assert!(
        posted(&talk).is_empty(),
        "words never go out without the voice they were sent with"
    );
    assert!(cx.has_text(&words::MICROPHONE_GONE), "{:?}", cx.texts());
    assert!(cx.has_text(&words::UNSENT), "{:?}", cx.texts());
    cx.simulate_click(&format!("{}/restore", draft()));
    assert_eq!(cx.field_text(&editor()).as_deref(), Some("listen to this"));
}

#[test]
fn a_microphone_that_is_off_says_so_opens_its_settings_and_can_be_dismissed() {
    for touch in [false, true] {
        let (mut cx, _view, _, _) = opened_speaking(touch);
        cx.simulate_click(&mic(touch));
        let denied = MediaState {
            status: MediaStatus::Denied,
            opens_settings: true,
            ..Default::default()
        };
        hears(&mut cx, 1, denied);
        assert!(cx.has_text(&words::MICROPHONE_OFF), "{:?}", cx.texts());
        let strip = format!("{}/saying", draft());
        let cut = view::testing::cut(cx.node(&strip), cx.styles());
        assert!(cut.is_empty(), "touch {touch}: {cut:?}");
        for as_tall_as_its_words in [strip.as_str(), "said"] {
            let height = cx.style(as_tall_as_its_words).size.height;
            assert!(height.is_none(), "touch {touch}: {as_tall_as_its_words}");
        }
        assert!(cx.find("chat-voice-1").is_none());
        cx.simulate_click(&format!("{}/microphone-settings", draft()));
        let shown = cx.host().requests::<HostShow>();
        assert!(matches!(shown[..], [Place::MicrophoneSettings]));
        cx.simulate_click(&format!("{}/unsay", draft()));
        assert!(!cx.has_text(&words::MICROPHONE_OFF));
        cx.simulate_click(&mic(touch));
        assert_eq!(asked_of_the_microphone(&cx, 2), [MicCommand::Take]);
    }
}

#[test]
fn a_discarded_recording_leaves_nothing() {
    let (mut cx, view, _, _) = opened_speaking(false);
    cx.simulate_click(&mic(false));
    records(&mut cx, 1, 8);
    cx.simulate_click(&format!("{}/unsay", draft()));
    assert!(cx.find("chat-voice-1").is_none());
    view.read(|chat| assert!(chat.drafts.get(&draft()).unwrap().attachments.is_empty()));
}

#[test]
fn a_voice_taken_out_of_its_draft_while_it_plays_falls_silent() {
    let (mut cx, _view, _, _) = opened_speaking(false);
    cx.simulate_click(&mic(false));
    records(&mut cx, 1, 8);
    cx.simulate_click(&format!("{}/keep", draft()));
    hands_over(&mut cx, 1, 800);
    uploads(&mut cx);
    cx.simulate_click(&format!("{}/listen", chip()));
    assert_eq!(listens(&cx), Some(false));
    cx.simulate_click(&format!("{}/file/1/remove", draft()));
    assert!(cx.find(&chip()).is_none());
    assert_eq!(listens(&cx), None);
}

#[test]
fn leaving_before_the_microphone_opened_lets_it_go() {
    let (mut cx, view, _, _) = opened_speaking(false);
    cx.simulate_click(&mic(false));
    assert!(cx.find("chat-voice-1").is_some());
    lands(&mut cx, &elsewhere());
    assert!(cx.find("chat-voice-1").is_none());
    view.read(|chat| assert!(!chat.microphone_is_held()));
}

#[test]
fn leaving_a_conversation_keeps_what_was_said_in_its_draft() {
    let (mut cx, view, talk, _) = opened_speaking(false);
    cx.simulate_click(&mic(false));
    records(&mut cx, 1, 8);
    lands(&mut cx, &elsewhere());
    let Some(Node::Microphone { revision, .. }) = cx.find("chat-voice-1") else {
        panic!("the microphone went before it handed the take over")
    };
    assert_eq!(*revision, 2, "told once more since it was told to take");
    view.read(|chat| {
        let saying = &chat.drafts.get(&draft()).unwrap().saying;
        let stage = saying.as_ref().map(|saying| &saying.stage);
        assert!(matches!(stage, Some(Stage::Ending(_))), "{stage:?}");
    });
    hands_over(&mut cx, 1, 800);
    assert!(cx.find("chat-voice-1").is_none());
    lands(&mut cx, &at());
    assert!(cx.find(&chip()).is_some());
    assert!(posted(&talk).is_empty());
}

fn another_pane(first: &TestAppContext, talk: Talk, kept: &Kept) -> TestAppContext {
    let (cx, _view, _talk) = open_on(talk, |cx| {
        cx.host().share_store(&first.host());
        kept.serve(cx);
        cx.host().mints(1);
    });
    cx
}

#[test]
fn another_pane_in_the_same_place_takes_no_recording_away() {
    let (mut cx, view, talk, kept) = opened_speaking(false);
    cx.simulate_input(&editor(), "hi");
    cx.run_until_parked();
    let label = record(&view);
    cx.simulate_click(&mic(false));
    records(&mut cx, 1, 8);
    let mut other = another_pane(&cx, talk, &kept);
    let mut says_there = |cx: &mut TestAppContext, words: &str| {
        other.simulate_input(&editor(), words);
        other.run_until_parked();
        hears_the_change(cx, &label);
    };
    says_there(&mut cx, "hi there");
    cx.simulate_click(&format!("{}/keep", draft()));
    hands_over(&mut cx, 1, 800);
    cx.host()
        .stream::<OpPut>()
        .refuse("unavailable", "the node went away");
    cx.run_until_parked();
    says_there(&mut cx, "hi there again");
    assert!(cx.find(&format!("{}/file/1/again", draft())).is_some());
}

#[test]
fn a_recording_alone_leaves_nothing_in_the_store() {
    let (mut cx, view, _, _) = opened_speaking(false);
    cx.simulate_click(&mic(false));
    records(&mut cx, 1, 8);
    view.read(|chat| assert!(chat.drafts.get(&draft()).unwrap().record.is_none()));
}

#[test]
fn a_voice_whose_upload_broke_goes_again_from_what_was_recorded() {
    let (mut cx, view, _, _) = opened_speaking(false);
    cx.simulate_click(&mic(false));
    records(&mut cx, 1, 8);
    cx.simulate_click(&format!("{}/keep", draft()));
    hands_over(&mut cx, 1, 800);
    cx.host()
        .stream::<OpPut>()
        .refuse("unavailable", "the node went away");
    cx.run_until_parked();
    let puts = cx.host().requests::<OpPut>().len();
    cx.simulate_click(&format!("{}/file/1/again", draft()));
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<OpPut>().len(), puts + 1);
    uploads(&mut cx);
    view.read(|chat| {
        assert!(
            chat.drafts.get(&draft()).unwrap().attachments[0]
                .landed()
                .is_some()
        )
    });
}

#[test]
fn no_microphone_stands_where_the_app_keeps_no_take_or_a_sealed_place_sends_no_file() {
    for touch in [false, true] {
        let earlier = |cx: &mut TestAppContext| {
            cx.host().handle::<HostMethods>(|()| {
                Ok(Hosted {
                    level: view::wire::SOUND_LEVEL - 1,
                    kinds: (view::methods::ALL.iter())
                        .map(|kind| (*kind).to_owned())
                        .collect(),
                })
            });
        };
        let (mut on_an_earlier_app, _view, _) = opened_with(earlier);
        let sealed = Talk::new();
        sealed.sealing.borrow_mut().push(at().resource);
        let (mut in_a_sealed_place, _sealed, _) = open_on(sealed, |_| {});
        for cx in [&mut on_an_earlier_app, &mut in_a_sealed_place] {
            cx.simulate_touch(touch);
            cx.run_until_parked();
            let offers = |label: Option<&str>| label == Some(words::SAY_A_VOICE.said());
            assert!(!labelled(cx.root(), &offers));
        }
    }
}

pub(super) fn labelled(node: &Node, offers: &dyn Fn(Option<&str>) -> bool) -> bool {
    let own = node
        .interactivity()
        .and_then(|own| own.aria.label.as_deref());
    offers(own) || (node.children().iter()).any(|child| labelled(child, offers))
}

fn sound(name: &str, id: u8) -> conversations::message::Attachment {
    conversations::message::Attachment {
        path: format!("/chat/general/m{id}/voice.ogg"),
        snapshot: SNAPSHOT,
        name: name.into(),
        size: 3,
        content_type: "audio/ogg".into(),
    }
}

fn opened_with_voices(touch: bool, level: Option<u32>) -> (TestAppContext, Entity<Conversation>) {
    let (cx, view, _) = open_with_voices(touch, level);
    (cx, view)
}

fn open_with_voices(
    touch: bool,
    level: Option<u32>,
) -> (TestAppContext, Entity<Conversation>, Talk) {
    let kept = Kept::default();
    let talk = Talk::new();
    let voice = crate::voice::Voice {
        levels: vec![10, 200, 90, 30],
        ms: 3000,
    };
    for id in [4, 5] {
        let file = sound(crate::voice::NAME, id);
        let meta = voice.meta().into_iter().collect();
        kept.put(&file.path, &meta, 3, vec![BlobId::Sha256(CHUNK)]);
        talk.rows.borrow_mut().push(MsgRow {
            blocks: vec![conversations::Block::Attachment(file)],
            ..row(u64::from(id), 8, "")
        });
    }
    let (mut cx, view, talk) = open_on(talk, move |cx| {
        kept.serve(cx);
        if let Some(level) = level {
            cx.host().handle::<HostMethods>(move |()| {
                let kinds = view::methods::ALL.iter().map(|kind| (*kind).to_owned());
                Ok(Hosted {
                    level,
                    kinds: kinds.collect(),
                })
            });
        }
    });
    cx.simulate_touch(touch);
    cx.run_until_parked();
    (cx, view, talk)
}

fn plays_at(ms: u64) -> MediaState {
    MediaState {
        status: MediaStatus::Live,
        at_ms: ms,
        ..Default::default()
    }
}

fn listens(cx: &TestAppContext) -> Option<bool> {
    match cx.find(SOUND) {
        Some(Node::Sound { paused, .. }) => Some(*paused),
        _ => None,
    }
}

fn disc(cx: &TestAppContext, post: &str) -> String {
    let found = keys(cx.root())
        .into_iter()
        .find(|key| key.starts_with(&format!("chat-message-{post}")) && key.ends_with("/listen"));
    found.expect("a voice's disc")
}

fn keys(node: &Node) -> Vec<String> {
    let below = node.children().iter().flat_map(keys);
    node.key()
        .map(str::to_owned)
        .into_iter()
        .chain(below)
        .collect()
}

#[test]
fn a_voice_plays_in_its_message_is_held_and_ends_and_one_plays_at_a_time() {
    for touch in [false, true] {
        let (mut cx, view) = opened_with_voices(touch, None);
        let (first, second) = (disc(&cx, "m4"), disc(&cx, "m5"));
        assert_eq!(listens(&cx), None);
        cx.simulate_click(&first);
        assert_eq!(listens(&cx), Some(false));
        cx.simulate_media_state(SOUND, plays_at(1000));
        assert!(cx.has_text("0:02"), "what is left: {:?}", cx.texts());
        cx.simulate_click(&first);
        assert_eq!(listens(&cx), Some(true));
        cx.simulate_media_state(SOUND, plays_at(1300));
        cx.simulate_click(&second);
        assert_eq!(listens(&cx), Some(false));
        view.read(|chat| {
            let files = chat.files();
            let listening = files.listening.as_ref().expect("the second plays");
            assert!(listening.key.0.contains("/m5/"));
        });
        let ended = MediaState {
            status: MediaStatus::Gone,
            at_ms: 3000,
            ..Default::default()
        };
        cx.simulate_media_state(SOUND, ended);
        assert_eq!(listens(&cx), None);
        assert!(!cx.has_text("0:00"));
    }
}

#[test]
fn a_recording_stops_what_plays_and_nothing_plays_while_it_lasts() {
    let (mut cx, _view) = opened_with_voices(false, None);
    let first = disc(&cx, "m4");
    cx.simulate_click(&first);
    cx.simulate_click(&mic(false));
    assert_eq!(listens(&cx), None);
    let disc = cx.interactivity(&first);
    assert_eq!(disc.aria.disabled, Some(true));
}

#[test]
fn a_voice_that_does_not_play_says_why() {
    let (mut cx, _view) = opened_with_voices(false, None);
    cx.simulate_click(&disc(&cx, "m4"));
    let failed = MediaState {
        status: MediaStatus::Failed,
        ..Default::default()
    };
    cx.simulate_media_state(SOUND, failed);
    assert_eq!(listens(&cx), None);
    assert!(cx.has_text(&words::VOICE_FAILED), "{:?}", cx.texts());
}

#[test]
fn an_app_that_plays_no_placed_sound_shows_a_voice_as_the_file_it_is() {
    let (cx, _view) = opened_with_voices(false, Some(view::wire::SOUND_LEVEL - 1));
    assert!(cx.has_text(crate::voice::NAME), "{:?}", cx.texts());
    assert!(!keys(cx.root()).iter().any(|key| key.ends_with("/listen")));
}

#[test]
fn a_voice_is_told_as_it_starts_and_when_the_microphone_refuses_it() {
    use super::heard::told;
    for touch in [false, true] {
        let (mut cx, view, _, _) = opened_speaking(touch);
        cx.simulate_click(&mic(touch));
        records(&mut cx, 1, 3);
        let recording = words::IS_RECORDING.to_owned();
        assert!(told(&cx).contains(&recording), "{:?}", told(&cx));
        cx.simulate_click(&format!("{}/unsay", draft()));
        cx.run_until_parked();
        assert!(!told(&cx).contains(&recording));
        cx.simulate_click(&mic(touch));
        let denied = MediaState {
            status: MediaStatus::Denied,
            ..Default::default()
        };
        hears(&mut cx, 2, denied);
        let why = view.read(|chat| {
            let saying = &chat.drafts.get(&draft()).expect("the draft").saying;
            match &saying.as_ref().expect("its strip").stage {
                Stage::Refused(refusal) => refusal.why.clone(),
                _ => panic!("the microphone was refused"),
            }
        });
        assert!(told(&cx).contains(&why), "{why}: {:?}", told(&cx));
    }
}

const WORDS: &str = "Can you hear me?";

fn becomes(cx: &mut TestAppContext, talk: &Talk, seq: u64, said: Option<Said>) {
    let voice = conversations::Voice {
        seq,
        file: sound(crate::voice::NAME, seq as u8),
        sound: vec![BlobId::Sha256(CHUNK)],
        said: said.as_ref().map(Open::of),
    };
    let mut voices = talk.voices.borrow_mut();
    voices.retain(|voice| voice.seq != seq);
    voices.push(voice);
    drop(voices);
    moved(cx);
}

fn under(cx: &TestAppContext, post: &str, part: &str) -> String {
    let disc = disc(cx, post);
    let voice = disc.strip_suffix("/listen").expect("a voice's disc");
    format!("{voice}/{part}")
}

#[test]
fn what_became_of_a_voices_words_stands_under_it() {
    for touch in [false, true] {
        let (mut cx, _view, talk) = open_with_voices(touch, None);
        let without = cx.texts();
        becomes(&mut cx, &talk, 5, Some(Said::Off));
        assert_eq!(cx.texts(), without, "nothing here writes any");

        becomes(&mut cx, &talk, 4, Some(Said::Writing));
        assert!(cx.has_text(&words::WRITING_DOWN), "{:?}", cx.texts());
        let writing = under(&cx, "m4", "writing");
        assert!(cx.interactivity(&writing).motion.is_none(), "it stood so");

        becomes(&mut cx, &talk, 4, Some(Said::Words(WORDS.into())));
        assert!(cx.has_text(WORDS), "{:?}", cx.texts());
        assert!(!cx.has_text(&words::WRITING_DOWN));
        let row = match touch {
            true => "chat-message-m4-row",
            false => "chat-message-m4",
        };
        let heard = cx.interactivity(row).aria.label.as_ref();
        let heard = heard.expect("a message has a name");
        let words = format!("{}: {WORDS}", words::VOICE.said());
        assert!(heard.contains(&words), "{heard}");
        let said = under(&cx, "m4", "words");
        assert!(cx.interactivity(&said).motion.is_some(), "they come in");
        assert!(cx.find(&under(&cx, "m5", "words")).is_none());

        becomes(&mut cx, &talk, 4, Some(Said::Nothing));
        assert!(cx.has_text(&words::NO_WORDS), "{:?}", cx.texts());

        let why = Said::Unwritten("the computer that hears went away".into());
        becomes(&mut cx, &talk, 4, Some(why));
        assert!(cx.has_text(&words::NOT_WRITTEN_DOWN), "{:?}", cx.texts());
        assert!(cx.has_text(&design::TRY_AGAIN));
    }
}

#[test]
fn a_press_has_a_voice_written_down_that_nobody_asked_for_or_that_failed() {
    for touch in [false, true] {
        let (mut cx, _view, talk) = open_with_voices(touch, None);
        for said in [None, Some(Said::Unwritten("no computer".into()))] {
            becomes(&mut cx, &talk, 5, said);
            talk.posted.borrow_mut().clear();
            cx.simulate_click(&under(&cx, "m5", "write-down"));
            cx.run_until_parked();
            let asked = Op::WriteDown {
                resource: at().resource,
                seq: 5,
            };
            assert!(talk.posted.borrow().contains(&asked));
        }
    }
}

#[test]
fn a_voice_is_copied_and_found_by_its_words() {
    let (mut cx, view, talk) = open_with_voices(false, None);
    becomes(&mut cx, &talk, 4, Some(Said::Words(WORDS.into())));
    for row in talk.rows.borrow_mut().iter_mut() {
        if row.seq == 4 {
            row.text = WORDS.into();
        }
    }
    moved(&mut cx);
    let shift = view::Modifiers {
        shift: true,
        ..Default::default()
    };
    cx.simulate_clicks("chat-message-m3", 1);
    cx.simulate_click_with("chat-message-m4", shift);
    cx.run_until_parked();
    cx.simulate_click("chat-selection-copy");
    let copied = cx.host().requests::<ClipboardWrite>();
    let copied = copied.last().expect("the range is copied");
    assert!(copied.ends_with(WORDS), "{copied}");

    cx.simulate_focus(&editor());
    cx.simulate_key_down(&editor(), "ctrl-f");
    cx.run_until_parked();
    cx.simulate_input(crate::find::FIELD, "hear me");
    cx.run_until_parked();
    view.read(|chat| assert_eq!(chat.find_current(), Some(4)));
}
