//! A file in a sealed conversation, sent and shown as one in an open conversation is: its bytes go up
//! sealed under a key of its own, the message alone says what opens them, and nothing of it is in files.
use std::collections::BTreeMap;

use abi::open::Later;
use conversations::frame::{
    FilesHere, Given, NextPost, POST, PostAsk, Posted, SEALED_OPEN, SealedOpen, SealedOpened,
    SealsHere,
};
use conversations::message::Attachment;
use conversations::{Block, KeptFile, Op, SealedFile};
use view::methods::{
    BlobBody, BlobGet, BlobUnseal, FilePick, FileRead, FileShrink, FrameAsk, Framing, FramingGiven,
    HostMethods, HostRandom, Hosted, Method, NewBlob, OpPut, Picked, PutBlobs, Putting, Unseal,
};

use super::again::{attaches_from_the_menu, clicks, item, note, opens_the_menu, sends};
use super::attachments::{on_a_phone, png};
use super::staged_pictures::{chips, under};
use super::voices::{Kept, labelled};
use super::*;
use crate::attach::Incoming;
use crate::composer::Target;
use crate::composer::attachments::Sealing;
use crate::delivery::Stage;
use crate::voice::Voice;

const DRAWN: [u8; 32] = [7; 32];
const CHUNK: [u8; 32] = [9; 32];
/// Of the file each picks, as `Kept` answers of what it holds.
const SIZE: u64 = 3;
const PICTURE: &str = "chat-message-m4-block-0";

type Handed = Rc<RefCell<Vec<PostAsk>>>;

struct Composing {
    cx: TestAppContext,
    view: Entity<Conversation>,
    talk: Talk,
    handed: Handed,
    touch: bool,
}

fn posted_before() -> SealedFile {
    SealedFile {
        key: [5; 32],
        chunks: vec![[11; 32]],
        meta: Default::default(),
    }
}

fn tape() -> Attachment {
    posted_before().attached("tape.png".into(), 3, "image/png".into())
}

fn embeds(cx: &TestAppContext, handed: &Handed) {
    let handed = handed.clone();
    cx.host()
        .handle::<FrameAsk>(move |asking| match asking.kind.as_str() {
            SEALED_OPEN => {
                let open: SealedOpen = borsh::from_slice(&asking.body).expect("an open decodes");
                let says = || Some(vec![Block::Attachment(tape())]);
                let opened = SealedOpened {
                    rows: open.seqs.iter().map(|seq| (*seq, says())).collect(),
                    files: Later(vec![posted_before()]),
                };
                Ok(borsh::to_vec(&opened).expect("rows encode"))
            }
            POST => {
                let post = borsh::from_slice(&asking.body).expect("a post decodes");
                handed.borrow_mut().push(post);
                Ok(borsh::to_vec(&Posted::Taken).expect("an answer encodes"))
            }
            _ => Err(view::host::Error::new("unsupported", "not asked here")),
        });
}

fn seals(cx: &TestAppContext) {
    let host = cx.host();
    host.handle::<HostRandom>(|length| Ok(vec![DRAWN[0]; length as usize]));
    host.handle::<BlobUnseal>(|_| Ok(()));
    host.handle::<BlobGet>(|_| Ok(Some(png(96, 96))));
    host.handle::<FileRead>(|_| Ok(png(4, 4)));
    host.handle::<FileShrink>(|_| Ok(vec![[40, 90, 160, 255], [20, 30, 60, 255]]));
    host.handle::<FilePick>(|_| {
        Ok(vec![Picked {
            file: 3,
            name: "will.pdf".into(),
            size: SIZE,
        }])
    });
    let _ = host.stream::<OpPut>();
}

fn told_of_the_next(cx: &mut TestAppContext, files: FilesHere, next: NextPost) {
    cx.host()
        .stream::<FramingGiven>()
        .send(embedded(files, Some(next)));
    cx.run_until_parked();
}

fn embedded(files: FilesHere, next: Option<NextPost>) -> Framing {
    let place = at().resource;
    let given = Given {
        seal: 1,
        files,
        posts: next.is_some(),
        seals: next.map(|next| SealsHere { place, next }),
        ..Given::default()
    };
    Framing {
        given: borsh::to_vec(&given).expect("a given encodes"),
        hears: true,
        ..Framing::default()
    }
}

fn on(
    touch: bool,
    talk: Talk,
    files: FilesHere,
    prepare: impl FnOnce(&mut TestAppContext),
) -> Composing {
    let handed = Handed::default();
    let (mut cx, view, talk) = open_on(talk, |cx| {
        embeds(cx, &handed);
        seals(cx);
        prepare(cx);
        let framing = cx.host().stream::<FramingGiven>();
        framing.hold(embedded(files, None));
    });
    if touch {
        on_a_phone(&mut cx);
    }
    cx.run_until_parked();
    Composing {
        cx,
        view,
        talk,
        handed,
        touch,
    }
}

fn sealed_talk() -> Talk {
    let talk = Talk::new();
    talk.sealing.borrow_mut().push(at().resource);
    *talk.rows.borrow_mut() = vec![row(4, 8, conversations::SEALED)];
    talk
}

fn sealed_room(touch: bool) -> Composing {
    on(touch, sealed_talk(), FilesHere::Sent, |_| {})
}

impl Composing {
    fn target(&self) -> Target {
        under(&self.view, None)
    }

    fn picks_a_file(&mut self) {
        let attach = format!("{}/attach", self.target().key());
        clicks(&mut self.cx, &attach);
    }

    fn file_is_up(&mut self) {
        let put = self.cx.host().stream::<OpPut>();
        put.send(Putting::Held(vec![CHUNK]));
        self.cx.run_until_parked();
    }

    fn sends(&mut self) {
        let target = self.target();
        sends(&mut self.cx, &target, self.touch);
    }

    fn kept(&self) -> Vec<Op> {
        let posted = self.talk.posted.borrow();
        let of_a_file = |op: &&Op| matches!(op, Op::KeepFile { .. } | Op::DropFile { .. });
        posted.iter().filter(of_a_file).cloned().collect()
    }

    fn is_posted_open(&self) -> bool {
        let posted = self.talk.posted.borrow();
        posted.iter().any(|op| matches!(op, Op::Post { .. }))
    }
}

fn put() -> SealedFile {
    SealedFile {
        key: DRAWN,
        chunks: vec![CHUNK],
        meta: Default::default(),
    }
}

fn is_put_sealed() -> Vec<PutBlobs> {
    let body = BlobBody::Sealed {
        file: 3,
        index: 0,
        key: DRAWN,
    };
    let kind = files_contract::CHUNK.to_owned();
    vec![PutBlobs {
        blobs: vec![NewBlob { kind, body }],
    }]
}

#[test]
fn a_file_goes_up_sealed_and_its_message_alone_says_what_opens_it() {
    for touch in [false, true] {
        let mut room = sealed_room(touch);
        room.picks_a_file();
        assert_eq!(room.cx.host().requests::<OpPut>(), is_put_sealed());
        room.file_is_up();
        room.sends();
        let handed = room.handed.borrow();
        let [post] = handed.as_slice() else {
            panic!("one post is handed on: {handed:?}");
        };
        let typed = view::file_preview::content_type("will.pdf");
        let attached = put().attached("will.pdf".into(), SIZE, typed.into());
        assert_eq!(post.blocks, [Block::Attachment(attached)]);
        let kept = KeptFile {
            file: put(),
            kept_as: Some(post.message_id.clone()),
        };
        assert_eq!(post.files.0, [kept]);
        let keeps = Op::KeepFile {
            kept_as: post.message_id.clone(),
            chunks: vec![CHUNK],
        };
        assert_eq!(room.kept(), [keeps], "held for its message while it waits");
        assert!(!room.is_posted_open());
    }
}

#[test]
fn a_voice_is_offered_and_how_it_sounds_is_said_by_its_message_alone() {
    let mut room = sealed_room(false);
    let offers = |label: Option<&str>| label == Some(words::SAY_A_VOICE.said());
    assert!(labelled(room.cx.root(), &offers));
    let voice = Voice {
        levels: vec![3, 9],
        ms: 1200,
    };
    let taken = Picked {
        file: 3,
        name: crate::voice::NAME.into(),
        size: SIZE,
    };
    let (target, says) = (room.target(), voice.meta());
    room.cx.update(&room.view, |chat, _, cx| {
        chat.take_in(&target, vec![Incoming::Held(taken, Some(voice))], cx)
    });
    room.cx.run_until_parked();
    room.file_is_up();
    room.sends();
    let handed = room.handed.borrow();
    assert_eq!(handed[0].files.0[0].file.meta, BTreeMap::from(says));
}

#[test]
fn a_file_taken_off_the_draft_is_let_go_of() {
    for touch in [false, true] {
        let mut room = sealed_room(touch);
        room.picks_a_file();
        room.file_is_up();
        let staged = chips(&room.view, &room.target());
        clicks(&mut room.cx, &format!("{}/remove", staged[0]));
        assert!(chips(&room.view, &room.target()).is_empty());
        let kept = room.kept();
        let [Op::KeepFile { kept_as, chunks }, dropped] = kept.as_slice() else {
            panic!("kept, then dropped: {kept:?}");
        };
        let drops = Op::DropFile {
            kept_as: kept_as.clone(),
            chunks: chunks.clone(),
        };
        assert_eq!(*dropped, drops);
    }
}

#[test]
fn a_file_of_a_draft_joined_from_two_devices_goes_and_is_let_go_of_by_the_name_it_is_kept_under() {
    let from_the_phone = || KeptFile {
        file: put(),
        kept_as: Some("the phone's draft".into()),
    };
    let joined = || {
        let mut room = sealed_room(false);
        room.picks_a_file();
        room.file_is_up();
        let key = room.target().key();
        room.cx.update(&room.view, |chat, _, _| {
            let mut draft = chat.drafts.get_mut(&key).expect("the draft");
            draft.message_id = None;
            draft.attachments[0].sealing = Sealing::Done(from_the_phone());
        });
        room
    };
    let mut room = joined();
    room.sends();
    assert_eq!(room.handed.borrow()[0].files.0, [from_the_phone()]);

    let mut room = joined();
    let staged = chips(&room.view, &room.target());
    clicks(&mut room.cx, &format!("{}/remove", staged[0]));
    let drops = Op::DropFile {
        kept_as: "the phone's draft".into(),
        chunks: put().chunks,
    };
    assert_eq!(room.kept().last(), Some(&drops));
}

#[test]
fn a_message_that_starts_a_conversation_of_sealed_ones_alone_has_its_file_sealed() {
    let talk = Talk::new();
    talk.seals_alone.set(true);
    let mut room = on(false, talk, FilesHere::Sent, |_| {});
    room.picks_a_file();
    assert_eq!(room.cx.host().requests::<OpPut>(), is_put_sealed());
}

#[test]
fn a_file_for_the_post_that_seals_an_open_conversation_to_an_agent_goes_up_sealed() {
    for touch in [false, true] {
        let mut room = on(touch, Talk::new(), FilesHere::Sent, |_| {});
        told_of_the_next(&mut room.cx, FilesHere::Sent, NextPost::Unread);
        let target = room.target();
        let picked = Picked {
            file: 3,
            name: "will.pdf".into(),
            size: 4,
        };
        room.cx.update(&room.view, |chat, _, cx| {
            chat.attach(&target, vec![picked], cx)
        });
        room.cx.run_until_parked();
        let puts = room.cx.host().requests::<OpPut>();
        assert!(puts.is_empty(), "how the post goes is not known yet");

        told_of_the_next(&mut room.cx, FilesHere::Sent, NextPost::ToAnAgent);
        assert_eq!(room.cx.host().requests::<OpPut>(), is_put_sealed());
        room.file_is_up();
        room.sends();
        assert_eq!(room.handed.borrow()[0].files.0[0].file, put());
        assert!(!room.is_posted_open());
    }
}

#[test]
fn a_file_put_before_the_conversation_was_sealed_does_not_go_with_a_sealed_message() {
    let files = Kept::default();
    let mut room = on(false, Talk::new(), FilesHere::Sent, |cx| files.serve(cx));
    room.picks_a_file();
    clicks(&mut room.cx, crate::attach::picking::DEVICE);
    room.file_is_up();
    room.talk.sealing.borrow_mut().push(at().resource);
    moved(&mut room.cx);
    room.sends();
    assert!(room.handed.borrow().is_empty());
    assert!(!room.is_posted_open());
    room.view.read(|chat| {
        let draft = chat.drafts.get(&room.target().key()).expect("the draft");
        let why = Stage::Failed(words::SEAL_CHANGED.to_owned());
        assert_eq!(draft.waiting[0].stage, why);
    });
}

#[test]
fn a_sealed_messages_picture_is_opened_by_what_its_message_says_and_goes_again_with_no_byte_put() {
    for touch in [false, true] {
        let mut room = sealed_room(touch);
        let opens = Unseal {
            key: posted_before().key,
            blobs: posted_before().chunks,
        };
        assert_eq!(room.cx.host().requests::<BlobUnseal>(), [opens]);
        (room.view).read(|chat| assert!(chat.files().picture(&tape()).is_some()));
        attaches_from_the_menu(&mut room.cx, PICTURE, touch);
        room.sends();
        assert!(room.cx.host().requests::<OpPut>().is_empty());
        let handed = room.handed.borrow();
        assert_eq!(handed[0].files.0[0].file, posted_before());
        assert_eq!(handed[0].blocks, [Block::Attachment(tape())]);
    }
}

#[test]
fn a_picture_whose_blobs_the_host_does_not_open_is_asked_for_again_with_a_press() {
    let refuses = |cx: &mut TestAppContext| {
        cx.host()
            .refuse::<BlobUnseal>("unavailable", "the host is closing");
    };
    let mut room = on(false, sealed_talk(), FilesHere::Sent, refuses);
    assert!(room.cx.has_text(&words::FILE_FAILED));
    seals(&room.cx);
    clicks(&mut room.cx, &format!("{PICTURE}/again"));
    (room.view).read(|chat| assert!(chat.files().picture(&tape()).is_some()));
}

#[test]
fn the_state_new_code_takes_over_has_no_sealed_messages_picture() {
    let mut room = sealed_room(false);
    let state = room.cx.snapshot().expect("the view hands its state over");
    let view = (room.cx.restore::<Conversation>(&state)).expect("new code takes the state");
    view.read(|chat| assert!(chat.files().picture(&tape()).is_none()));
}

type Hosting = fn(&mut TestAppContext);

#[test]
fn the_attach_button_says_why_where_no_file_goes_sealed() {
    let seals_none = |cx: &mut TestAppContext| {
        let kinds = view::methods::ALL.iter().copied();
        let kinds = kinds.filter(|kind| *kind != BlobUnseal::KIND);
        let hosted = Hosted {
            level: 122,
            kinds: kinds.map(str::to_owned).collect(),
        };
        (cx.host()).handle::<HostMethods>(move |()| Ok(hosted.clone()));
    };
    let any = |_: &mut TestAppContext| {};
    let why = "Files can't be sent to someone on another network yet";
    let refused = FilesHere::Refused(why.to_owned());
    let cases: [(FilesHere, Hosting, &str); 3] = [
        (FilesHere::Untold, any, words::SEALED_NO_FILES.said()),
        (refused, any, why),
        (
            FilesHere::Sent,
            seals_none,
            words::APP_SEALS_NO_FILES.said(),
        ),
    ];
    for (files, hosted, said) in cases {
        let mut room = on(false, sealed_talk(), files, hosted);
        room.picks_a_file();
        assert_eq!(note(&room.view, &room.target()), said);
        assert!(room.cx.host().requests::<FilePick>().is_empty());
    }
}

#[test]
fn a_file_of_before_the_conversation_was_sealed_is_not_offered_to_a_sealed_message() {
    for touch in [false, true] {
        let files = Kept::default();
        let open = Attachment {
            path: "/chat/general/m4/tape.png".into(),
            snapshot: [5; 32],
            ..tape()
        };
        files.holds(&open.path, CHUNK);
        let talk = sealed_talk();
        *talk.rows.borrow_mut() = vec![MsgRow {
            blocks: vec![Block::Attachment(open)],
            ..row(4, 8, "")
        }];
        let mut room = on(touch, talk, FilesHere::Sent, |cx| {
            files.serve(cx);
            seals(cx);
        });
        opens_the_menu(&mut room.cx, PICTURE, touch);
        assert!(room.cx.find(item(touch)).is_none());
    }
}
