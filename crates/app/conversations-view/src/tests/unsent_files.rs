//! A file added to a message is its writer's alone until the message is sent, in a room and in a
//! thread, on a pointer and on touch: what goes up before is a locked copy, files has nothing of it,
//! and neither has what was taken out or given up on.
use conversations::Op;
use conversations::message::Attachment;
use files_trait::{BlobId, Change};
use seal::segments::{SEGMENT, sealed_size};
use view::host::Error;
use view::methods::refusal::{RPC_CLIENT, SESSION_LOCKED};
use view::methods::{
    BlobBody, BlobGet, BlobUnseal, ChainHeads, Framing, FramingGiven, Head, OpPut, Picked,
    PutBlobs, Putting, Unseal,
};

use super::again::{changes, clicks, posted, put, sends};
use super::attachments::on_a_phone;
use super::seals::lands;
use super::staged_pictures::{chips, stages, under};
use super::voices::Kept;
use super::*;
use crate::attach::picking::DEVICE;
use crate::composer::Target;

const LOCKED: [u8; 32] = [8; 32];
const OPEN: [u8; 32] = [9; 32];
/// What the fake host draws where a view asks for a key.
const KEY: [u8; 32] = [7; 32];
/// Of the file each stages, and what [`Kept`] answers of its copy.
const BYTES: [u8; 3] = [1, 2, 3];
const COMPOSERS: [(Option<u64>, bool); 3] = [(None, false), (None, true), (Some(2), false)];

struct Composing {
    cx: TestAppContext,
    view: Entity<Conversation>,
    talk: Talk,
    target: Target,
    touch: bool,
}

fn composing(
    (thread, touch): (Option<u64>, bool),
    prepare: impl FnOnce(&mut TestAppContext),
) -> Composing {
    let (mut cx, view, talk) = open_on(Talk::new(), |cx| {
        Kept::default().serve(cx);
        prepare(cx);
    });
    if touch {
        on_a_phone(&mut cx);
    }
    if let Some(root) = thread {
        lands(&mut cx, &Address::of(a_page()));
        cx.update(&view, |chat, _, cx| {
            chat.toggle_thread(InThread::under(root), cx)
        });
        cx.run_until_parked();
    }
    let target = under(&view, thread);
    Composing {
        cx,
        view,
        talk,
        target,
        touch,
    }
}

fn on_a_desk() -> Composing {
    composing((None, false), |_| {})
}

impl Composing {
    fn stages_a_file(&mut self) -> String {
        stages(&mut self.cx, &self.view, &self.target, &["will.pdf"]).remove(0)
    }

    fn hears_of_its_puts(&mut self, said: Putting) {
        self.cx.host().stream::<OpPut>().send(said);
        self.cx.run_until_parked();
    }

    fn goes_up_as(&mut self, chunk: [u8; 32]) {
        self.hears_of_its_puts(Putting::Held(vec![chunk]));
    }

    fn sends(&mut self) {
        sends(&mut self.cx, &self.target, self.touch);
    }

    fn puts(&self) -> Vec<PutBlobs> {
        self.cx.host().requests::<OpPut>()
    }

    fn ops(&self) -> Vec<Op> {
        self.talk.posted.borrow().clone()
    }

    /// New code takes the view over, which holds no file of the device.
    fn starts_anew(&mut self) {
        let state = self.cx.snapshot().expect("the view hands its state over");
        let taken = self.cx.restore::<Conversation>(&state);
        self.view = taken.expect("new code takes the state");
        self.cx.host().stream::<HostSession>().send(session());
        self.cx.host().stream::<HostVisible>().send(true);
        let framing = self.cx.host().stream::<FramingGiven>();
        framing.send(Framing::default());
        self.cx.run_until_parked();
    }

    /// The one file of the post that went, which files has where it says.
    fn is_sent(&self) -> Attachment {
        let (message, mut files) = posted(&self.talk);
        assert_eq!(files.len(), 1, "{files:?}");
        let file = files.remove(0);
        assert!(file.path.contains(&message), "{} is its own", file.path);
        assert_eq!(put(&self.cx)[&file.path], [BlobId::Sha256(OPEN)]);
        file
    }
}

fn is_locked(put: &PutBlobs) -> bool {
    let mut blobs = put.blobs.iter();
    blobs.all(|blob| matches!(blob.body, BlobBody::Sealed { key: KEY, .. }))
}

fn is_open(put: &PutBlobs) -> bool {
    let mut blobs = put.blobs.iter();
    blobs.all(|blob| matches!(blob.body, BlobBody::Picked { .. }))
}

fn bytes_in(put: &PutBlobs) -> Vec<&[u8]> {
    let bodies = put.blobs.iter().map(|blob| match &blob.body {
        BlobBody::Bytes(bytes) => bytes.as_slice(),
        body => panic!("the device has the file no more: {body:?}"),
    });
    bodies.collect()
}

fn drops(op: &Op) -> bool {
    matches!(op, Op::DropFile { chunks, .. } if *chunks == [LOCKED])
}

#[test]
fn a_file_is_in_files_only_once_its_message_is_sent() {
    for composer in COMPOSERS {
        let mut here = composing(composer, |_| {});
        here.stages_a_file();
        assert!(here.puts().iter().all(is_locked));
        here.goes_up_as(LOCKED);
        let ops = here.ops();
        let [Op::KeepFile { kept_as, chunks }] = ops.as_slice() else {
            panic!("its copy is kept for its writer: {ops:?}");
        };
        assert_eq!(*chunks, [LOCKED]);
        assert!(changes(&here.cx).is_empty(), "nobody finds it in Files");

        here.sends();
        assert!(matches!(here.puts().as_slice(), [_, put] if is_open(put)));
        here.goes_up_as(OPEN);
        here.is_sent();
        assert_eq!(posted(&here.talk).0, *kept_as);
        assert!(here.ops().iter().any(drops), "nobody needs its copy");
    }
}

#[test]
fn a_file_taken_out_of_a_message_leaves_nothing() {
    for composer in COMPOSERS {
        let mut here = composing(composer, |_| {});
        let file = here.stages_a_file();
        here.goes_up_as(LOCKED);
        clicks(&mut here.cx, &format!("{file}/remove"));
        assert!(chips(&here.view, &here.target).is_empty());
        assert!(here.ops().iter().any(drops));
        assert!(changes(&here.cx).is_empty());
    }
}

#[test]
fn a_file_goes_from_its_locked_copy_where_this_device_holds_it_no_more() {
    let mut here = on_a_desk();
    here.stages_a_file();
    here.goes_up_as(LOCKED);
    here.starts_anew();
    here.sends();
    let opens = Unseal {
        key: KEY,
        blobs: vec![LOCKED],
    };
    let opened = here.cx.host().requests::<BlobUnseal>();
    assert_eq!(opened.last(), Some(&opens));
    assert_eq!(bytes_in(&here.puts()[1]), [BYTES]);
    here.goes_up_as(OPEN);
    here.is_sent();
    assert!(here.ops().iter().any(drops));
}

/// A segment of the copy is shorter than a chunk of files, which are all whole but the last.
#[test]
fn a_locked_copy_is_cut_anew_into_whole_chunks_of_files() {
    const LAST: [u8; 32] = [18; 32];
    let mut here = composing((None, false), |cx| {
        let last = view::pictures::blob_get_id(&BlobId::Sha256(LAST));
        cx.host().handle::<BlobGet>(move |blob| {
            let segment = match blob == last {
                true => vec![2; 20],
                false => vec![1; SEGMENT as usize],
            };
            Ok(Some(segment))
        });
    });
    let film = Picked {
        file: 3,
        name: "film.bin".into(),
        size: SEGMENT + 20,
    };
    let target = here.target.clone();
    here.cx.update(&here.view, |chat, _, cx| {
        chat.attach(&target, vec![film], cx)
    });
    here.cx.run_until_parked();
    here.hears_of_its_puts(Putting::Held(vec![LOCKED, LAST]));
    here.starts_anew();
    here.sends();
    let puts = here.puts();
    let lengths: Vec<usize> = bytes_in(&puts[1]).into_iter().map(<[u8]>::len).collect();
    assert_eq!(lengths, [files_trait::BLOB_SIZE as usize, 4]);
}

#[test]
fn an_app_that_locks_no_file_puts_it_only_as_its_message_leaves() {
    for composer in COMPOSERS {
        let mut here = composing(composer, |cx| cx.host().is_older_than::<BlobUnseal>());
        here.stages_a_file();
        assert!(here.puts().is_empty());
        assert!(here.cx.has_text("will.pdf"), "{:?}", here.cx.texts());
        assert!(!here.cx.has_text(&words::UPLOADING));
        here.sends();
        assert!(matches!(here.puts().as_slice(), [put] if is_open(put)));
        here.goes_up_as(OPEN);
        here.is_sent();
    }
}

#[test]
fn an_app_that_opens_no_copy_says_so_of_a_file_added_on_another_device() {
    let mut here = on_a_desk();
    here.stages_a_file();
    here.goes_up_as(LOCKED);
    here.cx.host().is_older_than::<BlobUnseal>();
    here.starts_anew();
    here.sends();
    let why = words::not_up("will.pdf", words::APP_OPENS_NO_COPY.said());
    assert!(here.cx.has_text(&why), "{:?}", here.cx.texts());
    assert!(here.puts().iter().all(is_locked));
    assert!(changes(&here.cx).is_empty());
}

#[test]
fn a_copy_still_on_its_way_as_the_message_leaves_stops_and_one_that_is_up_is_let_go_of() {
    let whole = file_reads::picked::framed(sealed_size(BYTES.len() as u64));
    for (sent, is_up) in [(0, false), (whole, true)] {
        let mut here = on_a_desk();
        here.stages_a_file();
        here.hears_of_its_puts(Putting::Sent(sent));
        here.sends();
        here.goes_up_as(OPEN);
        here.is_sent();
        let ops = here.ops();
        let of_its_copy = |op: &&Op| matches!(op, Op::KeepFile { .. } | Op::DropFile { .. });
        let of_its_copy: Vec<&Op> = ops.iter().filter(of_its_copy).collect();
        match is_up {
            true => assert!(
                matches!(of_its_copy[..], [Op::KeepFile { .. }, Op::DropFile { .. }]),
                "{ops:?}"
            ),
            false => assert!(of_its_copy.is_empty(), "{ops:?}"),
        }
    }
}

#[test]
fn a_message_sent_where_no_node_is_takes_its_file_along_once_one_is() {
    let mut here = on_a_desk();
    here.stages_a_file();
    here.goes_up_as(LOCKED);
    here.sends();
    let node = here.cx.host().stream::<OpPut>();
    node.refuse(RPC_CLIENT, "no node answered");
    here.cx.run_until_parked();
    assert_eq!(here.puts().len(), 2);
    assert!(!here.cx.has_text(&words::NOT_SENT), "it waits");
    here.cx.host().stream::<ChainHeads>().send(Head {
        height: 2,
        ..Head::default()
    });
    here.cx.run_until_parked();
    assert_eq!(here.puts().len(), 3);
    here.goes_up_as(OPEN);
    here.is_sent();
}

/// The network goes as one file is on its way and files takes the other no more.
#[test]
fn a_message_with_a_file_that_failed_and_one_no_node_took_ends_with_its_buttons() {
    let mut here = on_a_desk();
    let picked = [("will.pdf", 3), ("empty.txt", 0)].into_iter().zip(3..);
    let picked = picked.map(|((name, size), file)| Picked {
        file,
        name: name.into(),
        size,
    });
    let (target, picked): (Target, Vec<Picked>) = (here.target.clone(), picked.collect());
    here.cx
        .update(&here.view, |chat, _, cx| chat.attach(&target, picked, cx));
    here.cx.run_until_parked();
    here.goes_up_as(LOCKED);
    let host = here.cx.host();
    host.refuse::<Submit<files_trait::Asked>>("capacity", "files is full");
    here.sends();
    let node = here.cx.host().stream::<OpPut>();
    node.refuse(RPC_CLIENT, "no node answered");
    here.cx.run_until_parked();
    assert_eq!(here.puts().len(), 2);
    Kept::default().serve(&mut here.cx);
    here.cx.host().stream::<ChainHeads>().send(Head {
        height: 2,
        ..Head::default()
    });
    here.cx.run_until_parked();
    assert_eq!(here.puts().len(), 3, "the one no node took goes again");
    here.goes_up_as(OPEN);
    assert!(here.cx.has_text(&words::NOT_SENT), "{:?}", here.cx.texts());

    let post = here.view.read(|chat| {
        let draft = chat.drafts.get(&here.target.key()).expect("the draft");
        draft.waiting[0].message_id.clone().expect("its name")
    });
    clicks(&mut here.cx, &format!("delivery-{post}-retry"));
    let (message, files) = posted(&here.talk);
    assert_eq!((message, files.len()), (post, 2));
}

#[test]
fn a_message_given_up_on_leaves_nothing_in_files_unless_the_network_has_it_after_all() {
    for is_there in [false, true] {
        let mut here = on_a_desk();
        let ops = here.talk.posted.clone();
        here.cx
            .host()
            .handle::<Submit<conversations::Conversations>>(move |op| {
                let is_post = matches!(op, Op::Post { .. });
                ops.borrow_mut().push(op);
                match is_post {
                    true => Err(Error::new(SESSION_LOCKED, "Unlock the key")),
                    false => Ok(view::testing::applied(Vec::new())),
                }
            });
        here.stages_a_file();
        here.goes_up_as(LOCKED);
        here.sends();
        here.goes_up_as(OPEN);
        let file = here.is_sent();
        let (message_id, _) = posted(&here.talk);
        let discard = format!("delivery-{message_id}-discard");
        if is_there {
            here.talk.rows.borrow_mut().push(MsgRow {
                message_id,
                ..row(4, 7, "")
            });
        }
        clicks(&mut here.cx, &discard);
        let taken_out = Change::Remove { path: file.path };
        assert_eq!(changes(&here.cx).contains(&taken_out), !is_there);
    }
}

fn first_question(touch: bool, circle: bool) -> Composing {
    let talk = Talk::new();
    talk.rows.borrow_mut().clear();
    let (mut cx, view, talk) = open_on(talk, |cx| {
        Kept::default().serve(cx);
        super::linked::Works::default().serve(cx);
    });
    if touch {
        on_a_phone(&mut cx);
    }
    lands(&mut cx, &quickchat("9"));
    let given = conversations::frame::Given {
        writes_to: Some("chief".into()),
        floats_on: circle.then_some(super::floating::STANDS),
        story: !circle,
        full_width: !circle & !touch,
        ..Default::default()
    };
    super::full_width::framed(&mut cx, &given);
    let target = under(&view, None);
    Composing {
        cx,
        view,
        talk,
        target,
        touch,
    }
}

fn quickchat(id: &str) -> Address {
    Address::of(conversations::Resource::new(
        "ducktape-industries/quickchat",
        "quickchat",
        id,
    ))
}

/// An open place offers its own files beside the device's, so the picker is one press further.
fn picks_from_the_device(cx: &mut TestAppContext, attach: &str) {
    clicks(cx, attach);
    clicks(cx, DEVICE);
}

fn export() -> Picked {
    Picked {
        file: 3,
        name: "next.csv".into(),
        size: 3,
    }
}

#[test]
fn the_first_question_takes_a_file_alone_or_with_words_and_posts_it_once_where_it_was_written() {
    use view::methods::FilePick;
    for touch in [false, true] {
        for circle in [false, true] {
            for picker in [false, true] {
                let mut here = first_question(touch, circle);
                let key = here.target.key();
                let attach = format!("{key}/attach");
                here.cx.host().handle::<FilePick>(|_| Ok(Vec::new()));
                picks_from_the_device(&mut here.cx, &attach);
                assert_eq!(here.cx.host().requests::<FilePick>().len(), 1);
                assert!(here.puts().is_empty());
                assert!(chips(&here.view, &here.target).is_empty());
                let words = if picker {
                    here.cx.host().handle::<FilePick>(|_| Ok(vec![export()]));
                    picks_from_the_device(&mut here.cx, &attach);
                    here.cx
                        .simulate_input(&format!("{key}/editor"), "Check these receipts");
                    here.cx.run_until_parked();
                    "Check these receipts"
                } else {
                    here.cx
                        .simulate_file_drop(super::dropped::pane(touch), vec![export()]);
                    here.cx.run_until_parked();
                    ""
                };
                assert!(matches!(here.puts().as_slice(), [put] if is_locked(put)));
                here.goes_up_as(LOCKED);
                assert_eq!(chips(&here.view, &here.target).len(), 1);
                assert!(
                    here.ops()
                        .iter()
                        .any(|op| matches!(op, Op::KeepFile { .. }))
                );
                assert!(!here.ops().iter().any(|op| matches!(op, Op::Post { .. })));
                assert!(changes(&here.cx).is_empty());
                here.sends();
                here.goes_up_as(OPEN);
                assert_eq!(here.is_sent().name, "next.csv");
                let posts: Vec<_> = here
                    .ops()
                    .into_iter()
                    .filter_map(|op| match op {
                        Op::Post { at, blocks, .. } => Some((at, super::voices::words_of(&blocks))),
                        _ => None,
                    })
                    .collect();
                assert_eq!(posts, [(quickchat("9"), words.to_owned())]);
            }
        }
    }
}

#[test]
fn four_files_dropped_over_an_empty_circle_stay_with_the_prior_talk_after_renewal() {
    let mut here = first_question(false, true);
    let names = [
        "spring-menu.zip",
        "december-receipts.zip",
        "deliveries.ics",
        "regulars.vcf",
    ];
    let files = names.into_iter().zip(3..).map(|(name, file)| Picked {
        file,
        name: name.into(),
        size: 3,
    });
    here.cx
        .simulate_file_drop(super::dropped::pane(false), files.collect());
    here.cx.run_until_parked();
    assert_eq!(chips(&here.view, &here.target).len(), names.len());
    lands(&mut here.cx, &quickchat("10"));
    let new = under(&here.view, None);
    assert_ne!(here.target, new);
    assert!(chips(&here.view, &new).is_empty());
    lands(&mut here.cx, &quickchat("9"));
    assert_eq!(
        chips(&here.view, &under(&here.view, None)).len(),
        names.len()
    );
    assert!(here.puts().iter().all(is_locked));
    assert!(changes(&here.cx).is_empty());
    assert!(!here.ops().iter().any(|op| matches!(op, Op::Post { .. })));
}
