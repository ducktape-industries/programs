//! A file a message has, attached to a new one from its menu and from the attach button, by a pointer
//! and by a finger, in every composer: its bytes are put no second time, and once the message is sent
//! it goes as a file of the message it is in now.
use super::attachments::{let_go, on_a_phone, png};
use super::menus::holds;
use super::seals::lands;
use super::staged_pictures::{chips, under};
use super::voices::Kept;
use super::*;
use crate::attach::picking::DEVICE;
use crate::composer::Target;
use conversations::message::Attachment;
use conversations::{AttachedIn, Posting};
use files_trait::{BlobId, Change};
use std::collections::BTreeMap;
use view::host::Error;
use view::methods::{BlobGet, FilePick, FileShrink, OpPut, Picked, Putting};
use view::testing::laid::laid;
use view::wire::Node;
use view::wire::gpui::Position;
use view::{MouseButton, MouseDownEvent, Toggled};

const FIRST: [u8; 32] = [11; 32];
const SECOND: [u8; 32] = [12; 32];
const PICTURE: &str = "chat-message-m4-block-0";
const ROW: &str = "chat-message-m4-row";
const MORE: &str = "chat-attach-more";

type Bytes = [u8; 32];

fn picture(seq: u64, name: &str) -> Attachment {
    Attachment {
        path: format!("/chat/general/m{seq}/{name}"),
        snapshot: [5; 32],
        name: name.into(),
        size: 3,
        content_type: "image/png".into(),
    }
}

fn message_of(seq: u64, files: &[(Attachment, Bytes)]) -> MsgRow {
    let blocks = files.iter().map(|(file, _)| file.clone());
    MsgRow {
        blocks: blocks.map(conversations::Block::Attachment).collect(),
        ..row(seq, 8, "")
    }
}

fn lists(talk: &Talk, seq: u64, (file, bytes): &(Attachment, Bytes)) {
    talk.attached.borrow_mut().push(AttachedIn {
        seq,
        file: file.clone(),
        chunks: vec![BlobId::Sha256(*bytes)],
    });
}

fn carrying(files: &[(Attachment, Bytes)]) -> (Talk, Kept) {
    let (talk, kept) = (Talk::new(), Kept::default());
    talk.rows.borrow_mut().push(message_of(4, files));
    for file in files {
        kept.holds(&file.0.path, file.1);
        lists(&talk, 4, file);
    }
    (talk, kept)
}

fn reads(cx: &mut TestAppContext, kept: &Kept) {
    kept.serve(cx);
    cx.host().handle::<BlobGet>(|_| Ok(Some(png(96, 96))));
    cx.host()
        .handle::<FileShrink>(|_| Ok(vec![[40, 90, 160, 255], [20, 30, 60, 255]]));
    cx.host().handle::<FilePick>(|_| Ok(Vec::new()));
}

fn opened_on(
    (talk, kept): (Talk, Kept),
    touch: bool,
) -> (TestAppContext, Entity<Conversation>, Talk) {
    let (mut cx, view, talk) = open_on(talk, move |cx| reads(cx, &kept));
    if touch {
        on_a_phone(&mut cx);
    }
    (cx, view, talk)
}

fn opens_the_thread_under(cx: &mut TestAppContext, view: &Entity<Conversation>, root: u64) {
    lands(cx, &Address::of(a_page()));
    toggles_the_thread(cx, view, root);
}

fn toggles_the_thread(cx: &mut TestAppContext, view: &Entity<Conversation>, root: u64) {
    cx.update(view, |chat, _, cx| {
        chat.toggle_thread(InThread::under(root), cx)
    });
    cx.run_until_parked();
}

pub(super) fn opens_the_menu(cx: &mut TestAppContext, on: &str, touch: bool) {
    let press = MouseDownEvent {
        button: MouseButton::Right,
        ..Default::default()
    };
    match touch {
        true => {
            cx.simulate_aux_click(on);
            cx.run_until_parked();
            lifted::laid(cx);
            cx.simulate_click("chat-actions-more");
        }
        false => cx.simulate_mouse_down(on, press),
    }
    cx.run_until_parked();
}

pub(super) fn item(touch: bool) -> &'static str {
    match touch {
        true => "chat-actions-attach-again",
        false => "chat-menu-attach-again",
    }
}

pub(super) fn attaches_from_the_menu(cx: &mut TestAppContext, on: &str, touch: bool) {
    opens_the_menu(cx, on, touch);
    clicks(cx, item(touch));
}

pub(super) fn clicks(cx: &mut TestAppContext, on: &str) {
    cx.simulate_click(on);
    cx.run_until_parked();
}

fn opens_the_picker(cx: &mut TestAppContext, target: &Target) {
    clicks(cx, &format!("{}/attach", target.key()));
}

fn answer_files(cx: &mut TestAppContext, talk: Talk) {
    cx.host()
        .handle::<Ask<::conversations::Conversations>>(move |query| Ok(talk.answer(query)));
    cx.host()
        .answer_held::<Ask<::conversations::Conversations>>();
    cx.run_until_parked();
}

fn tile(file: &Attachment) -> String {
    let snapshot = abi::hex(&file.snapshot);
    format!("chat-attach-kept/{snapshot}/{}", file.path)
}

fn is_taken(cx: &TestAppContext, file: &Attachment) -> bool {
    cx.interactivity(&tile(file)).aria.toggled == Some(Toggled::True)
}

pub(super) fn sends(cx: &mut TestAppContext, target: &Target, touch: bool) {
    match touch {
        true => clicks(cx, "send"),
        false => clicks(cx, &format!("{}/send", target.key())),
    }
}

fn names(view: &Entity<Conversation>, target: &Target) -> Vec<String> {
    view.read(|chat| {
        let draft = chat.drafts.get(&target.key());
        let files = draft.iter().flat_map(|draft| draft.attachments.iter());
        let unsent = files.filter(|file| !file.sent);
        unsent.map(|file| file.name.clone()).collect()
    })
}

pub(super) fn note(view: &Entity<Conversation>, target: &Target) -> String {
    view.read(|chat| {
        let draft = chat.drafts.get(&target.key()).expect("the draft");
        draft.note.clone()
    })
}

pub(super) fn changes(cx: &TestAppContext) -> Vec<Change> {
    let ops = cx.host().requests::<Submit<files_trait::Asked>>();
    let changes = ops.into_iter().flat_map(|op| {
        let files_trait::Op::Commit(commit) = op;
        commit.changes
    });
    changes.collect()
}

pub(super) fn put(cx: &TestAppContext) -> BTreeMap<String, Vec<BlobId>> {
    let puts = changes(cx).into_iter().filter_map(|change| match change {
        Change::Put {
            path,
            blobs: chunks,
            ..
        } => Some((path, chunks)),
        _ => None,
    });
    puts.collect()
}

pub(super) fn posted(talk: &Talk) -> (String, Vec<Attachment>) {
    let posted = talk.posted.borrow();
    let post = posted.iter().rev().find_map(|op| match op {
        conversations::Op::Post {
            message_id, blocks, ..
        } => Some((message_id, blocks)),
        _ => None,
    });
    let (message_id, blocks) = post.expect("a post");
    let files = blocks.iter().filter_map(|block| match block {
        conversations::Block::Attachment(file) => Some(file.clone()),
        _ => None,
    });
    (message_id.clone(), files.collect())
}

#[test]
fn a_picture_attached_again_from_its_menu_goes_as_the_new_messages_own_file_of_the_same_bytes() {
    for touch in [false, true] {
        let tape = picture(4, "tape.png");
        let (mut cx, view, talk) = opened_on(carrying(&[(tape.clone(), FIRST)]), touch);
        attaches_from_the_menu(&mut cx, PICTURE, touch);
        let target = under(&view, None);
        let staged = chips(&view, &target);
        assert_eq!(staged.len(), 1);
        assert!(cx.find(&format!("{}/picture", staged[0])).is_some());
        assert!(cx.find(item(touch)).is_none(), "the menu is over");
        sends(&mut cx, &target, touch);
        let (message, files) = posted(&talk);
        let [file] = files.as_slice() else {
            panic!("one file is posted: {files:?}");
        };
        assert_eq!(file.name, tape.name);
        assert!(file.path.contains(&message), "{} is its own", file.path);
        let own = (file.path.clone(), vec![BlobId::Sha256(FIRST)]);
        assert_eq!(put(&cx), BTreeMap::from([own]));
        assert!(cx.host().requests::<OpPut>().is_empty(), "no byte goes up");
    }
}

#[test]
fn a_gallery_gives_the_picture_pressed_or_all_it_has_and_one_goes_twice_in_a_message() {
    for touch in [false, true] {
        let files = [
            (picture(4, "tape.png"), FIRST),
            (picture(4, "reel.png"), SECOND),
        ];
        let (mut cx, view, talk) = opened_on(carrying(&files), touch);
        let target = under(&view, None);
        attaches_from_the_menu(&mut cx, "chat-message-m4-gallery/1", touch);
        assert_eq!(names(&view, &target), ["reel.png"]);
        opens_the_menu(&mut cx, ROW, touch);
        assert!(cx.has_text(&words::attach_files_again(2)));
        clicks(&mut cx, item(touch));
        let all = ["reel.png", "tape.png", "reel (2).png"];
        assert_eq!(names(&view, &target), all);
        sends(&mut cx, &target, touch);
        let (_, sent) = posted(&talk);
        let named: Vec<&str> = sent.iter().map(|file| file.name.as_str()).collect();
        assert_eq!(named, all);
        let put = put(&cx);
        let bytes = sent.iter().map(|file| put[&file.path].clone());
        let same = [SECOND, FIRST, SECOND].map(|chunk| vec![BlobId::Sha256(chunk)]);
        assert_eq!(bytes.collect::<Vec<_>>(), same);
        assert!(cx.host().requests::<OpPut>().is_empty());
    }
}

#[test]
fn a_picture_in_a_thread_goes_on_the_reply_written_there() {
    for touch in [false, true] {
        let tape = (picture(9, "tape.png"), FIRST);
        let (talk, kept) = (Talk::new(), Kept::default());
        kept.holds(&tape.0.path, tape.1);
        talk.replies.borrow_mut().push(MsgRow {
            thread: Some(2),
            ..message_of(9, &[tape])
        });
        let (mut cx, view, _) = opened_on((talk, kept), touch);
        opens_the_thread_under(&mut cx, &view, 2);
        attaches_from_the_menu(&mut cx, "chat-message-m9-block-0", touch);
        assert_eq!(names(&view, &under(&view, Some(2))), ["tape.png"]);
        assert!(names(&view, &under(&view, None)).is_empty());
        assert!(changes(&cx).is_empty(), "it is in Files once it is sent");
    }
}

#[test]
fn the_attach_button_offers_the_files_already_here_and_a_press_puts_one_on_and_the_next_takes_it_off()
 {
    for touch in [false, true] {
        for thread in [None, Some(2)] {
            let files = [
                (picture(4, "tape.png"), FIRST),
                (picture(4, "reel.png"), SECOND),
            ];
            let [(tape, _), (reel, _)] = files.clone();
            let (mut cx, view, _) = opened_on(carrying(&files), touch);
            if let Some(root) = thread {
                opens_the_thread_under(&mut cx, &view, root);
            }
            let target = under(&view, thread);
            opens_the_picker(&mut cx, &target);
            assert!(cx.host().requests::<FilePick>().is_empty());
            assert!(!is_taken(&cx, &tape) & !is_taken(&cx, &reel));
            clicks(&mut cx, &tile(&tape));
            assert_eq!(names(&view, &target), ["tape.png"]);
            assert!(is_taken(&cx, &tape) & !is_taken(&cx, &reel));
            clicks(&mut cx, &tile(&tape));
            assert!(names(&view, &target).is_empty());
            assert!(!is_taken(&cx, &tape));
            assert!(changes(&cx).is_empty(), "Files told nobody of it");
            clicks(&mut cx, DEVICE);
            assert!(cx.find(DEVICE).is_none());
            assert_eq!(cx.host().requests::<FilePick>().len(), 1);
            assert!(cx.host().requests::<OpPut>().is_empty());
        }
    }
}

#[test]
fn the_files_here_are_offered_a_page_at_a_time_and_the_same_bytes_once() {
    for touch in [false, true] {
        let (talk, kept) = (Talk::new(), Kept::default());
        let seqs = (1..=21u8).rev();
        let files: Vec<(Attachment, Bytes)> = seqs
            .map(|seq| (picture(seq.into(), "tape.png"), [seq.min(20); 32]))
            .collect();
        for (file, bytes) in &files {
            kept.holds(&file.path, *bytes);
            lists(&talk, 4, &(file.clone(), *bytes));
        }
        let (mut cx, view, talk) = opened_on((talk, kept), touch);
        opens_the_picker(&mut cx, &under(&view, None));
        let offered = |cx: &TestAppContext| {
            let shown = |(file, _): &(Attachment, Bytes)| cx.find(&tile(file)).is_some();
            files.iter().map(shown).collect::<Vec<bool>>()
        };
        let mut first = vec![true; 21];
        first[1] = false;
        first[20] = false;
        assert_eq!(
            offered(&cx),
            first,
            "the older of two of the same bytes is not"
        );
        cx.host().never::<Ask<::conversations::Conversations>>();
        clicks(&mut cx, MORE);
        assert!(cx.interactivity(MORE).aria.busy, "the next page is coming");
        answer_files(&mut cx, talk);
        first[20] = true;
        assert_eq!(offered(&cx), first);
        assert!(cx.find(MORE).is_none());
    }
}

#[test]
fn two_versions_of_one_path_are_offered_each_as_itself() {
    for touch in [false, true] {
        let tape = picture(4, "tape.png");
        let changed = Attachment {
            snapshot: [8; 32],
            ..tape.clone()
        };
        let (talk, kept) = carrying(&[(tape.clone(), FIRST), (changed.clone(), SECOND)]);
        let (answers, of) = (talk.clone(), tape.path.clone());
        let (mut cx, view, _) = open_on(talk, move |cx| {
            reads(cx, &kept);
            cx.host()
                .handle::<Ask<::conversations::Conversations>>(move |query| {
                    Ok(match query {
                        conversations::Query::Attached { path, snapshot } if path == of => {
                            let at = 1 + u8::from(snapshot == [8; 32]);
                            conversations::Reply::Attached(Some(BlobId::Sha256([at; 32])))
                        }
                        query => answers.answer(query),
                    })
                });
        });
        if touch {
            on_a_phone(&mut cx);
        }
        opens_the_picker(&mut cx, &under(&view, None));
        assert!(!is_taken(&cx, &tape) & !is_taken(&cx, &changed));
        clicks(&mut cx, &tile(&changed));
        assert!(!is_taken(&cx, &tape) & is_taken(&cx, &changed));
        match touch {
            true => cx.simulate_back(),
            false => cx.simulate_dismiss("chat-attach-overlay"),
        }
        cx.run_until_parked();
        sends(&mut cx, &under(&view, None), touch);
        let bytes: Vec<_> = put(&cx).into_values().collect();
        assert_eq!(bytes, [vec![BlobId::Sha256(SECOND)]]);
    }
}

#[test]
fn a_picture_attached_again_before_it_is_read_is_read_as_the_file_it_lands_as() {
    for touch in [false, true] {
        let (talk, kept) = carrying(&[(picture(4, "tape.png"), FIRST)]);
        let answers = kept.clone();
        let (mut cx, view, talk) = open_on(talk, move |cx| {
            reads(cx, &kept);
            cx.host()
                .handle::<Ask<files_trait::Asked>>(move |query| match query {
                    files_trait::Query::Begins { .. } => Err(let_go()),
                    query => Ok(answers.answer(query)),
                });
            cx.host().never::<BlobGet>();
        });
        if touch {
            on_a_phone(&mut cx);
        }
        cx.host().handle::<BlobGet>(|_| Ok(Some(png(96, 96))));
        attaches_from_the_menu(&mut cx, ROW, touch);
        sends(&mut cx, &under(&view, None), touch);
        let (_, files) = posted(&talk);
        view.read(|chat| assert!(chat.files().picture(&files[0]).is_some()));
    }
}

#[test]
fn a_file_picked_in_place_of_one_that_did_not_go_again_is_read_as_its_own_bytes() {
    let (talk, kept) = carrying(&[(picture(4, "tape.png"), FIRST)]);
    let serves = kept.clone();
    let (mut cx, view, talk) = opened_on((talk, kept), false);
    cx.host().never::<Submit<files_trait::Asked>>();
    attaches_from_the_menu(&mut cx, PICTURE, false);
    let target = under(&view, None);
    cx.simulate_input(&format!("{}/editor", target.key()), "the tape");
    sends(&mut cx, &target, false);
    let message = view.read(|chat| {
        let draft = chat.drafts.get(&target.key()).expect("the draft");
        draft.waiting[0].message_id.clone().expect("its id")
    });
    cx.host()
        .refuse::<Submit<files_trait::Asked>>("not_found", "its bytes are gone");
    cx.host().answer_held::<Submit<files_trait::Asked>>();
    cx.run_until_parked();

    reads(&mut cx, &serves);
    cx.host().handle::<FilePick>(|_| {
        Ok(vec![Picked {
            file: 9,
            name: "tape.png".into(),
            size: 3,
        }])
    });
    clicks(&mut cx, &format!("delivery-{message}-attach"));
    assert!(cx.host().requests::<OpPut>().is_empty(), "it waits here");
    clicks(&mut cx, &format!("delivery-{message}-retry"));
    let puts = cx.host().stream::<OpPut>();
    puts.send(Putting::Held(vec![SECOND]));
    cx.run_until_parked();
    let (id, files) = posted(&talk);
    assert_eq!(id, message);
    let [file] = files.as_slice() else {
        panic!("one file is posted: {files:?}");
    };
    talk.rows.borrow_mut().push(MsgRow {
        message_id: id,
        blocks: vec![conversations::Block::Attachment(file.clone())],
        ..row(5, 7, "")
    });
    cx.host().stand::<::conversations::Conversations>().moved();
    cx.run_until_parked();
    let bytes = view.read(|chat| chat.files().chunks(file));
    assert_eq!(bytes, Some(vec![SECOND]));
}

#[test]
fn a_file_of_a_sealed_folder_is_not_attached_again() {
    for touch in [false, true] {
        let (tape, reel) = (picture(4, "tape.png"), picture(4, "reel.png"));
        let (talk, kept) = (Talk::new(), Kept::default());
        kept.holds_sealed(&tape.path, FIRST);
        kept.holds(&reel.path, SECOND);
        let carried = message_of(4, &[(tape, FIRST), (reel, SECOND)]);
        talk.rows.borrow_mut().push(carried);
        let (mut cx, view, _) = opened_on((talk, kept), touch);
        opens_the_menu(&mut cx, "chat-message-m4-gallery/0", touch);
        view.read(|chat| assert!(chat.menu.is_some()));
        assert!(cx.find(item(touch)).is_none(), "the one pressed is sealed");
        cx.update(&view, |chat, _, cx| {
            chat.close_menu();
            cx.notify();
        });
        cx.run_until_parked();
        attaches_from_the_menu(&mut cx, ROW, touch);
        assert_eq!(names(&view, &under(&view, None)), ["reel.png"]);
    }
}

#[test]
fn a_file_that_is_gone_is_not_attached_again() {
    for touch in [false, true] {
        let tape = (picture(4, "tape.png"), FIRST);
        let (talk, _) = carrying(std::slice::from_ref(&tape));
        let (mut cx, view, _) = opened_on((talk, Kept::default()), touch);
        opens_the_menu(&mut cx, ROW, touch);
        assert!(cx.find(item(touch)).is_none());
        cx.update(&view, |chat, _, cx| {
            chat.close_menu();
            cx.notify();
        });
        opens_the_picker(&mut cx, &under(&view, None));
        assert!(cx.find(DEVICE).is_some());
        assert!(cx.interactivity(&tile(&tape.0)).on_click.is_none());
    }
}

#[test]
fn a_file_files_does_not_take_again_says_so_on_its_message_which_is_not_posted() {
    let tape = (picture(4, "tape.png"), FIRST);
    let (mut cx, view, talk) = opened_on(carrying(&[tape]), false);
    cx.host()
        .refuse::<Submit<files_trait::Asked>>("not_found", "its bytes are gone");
    attaches_from_the_menu(&mut cx, PICTURE, false);
    sends(&mut cx, &under(&view, None), false);
    assert!(cx.has_text(&words::NOT_SENT), "{:?}", cx.texts());
    assert!(cx.has_text(&words::attach_again("tape.png")));
    assert!(talk.posted.borrow().is_empty());
}

#[test]
fn a_conversation_with_no_files_says_so_and_one_not_read_is_read_again_by_a_press() {
    for touch in [false, true] {
        let (mut cx, view, talk) = opened_on((Talk::new(), Kept::default()), touch);
        cx.host().never::<Ask<::conversations::Conversations>>();
        opens_the_picker(&mut cx, &under(&view, None));
        assert!(cx.is_reading(&words::OPENING));
        assert!(!cx.has_text(&words::NO_FILES_HERE));
        assert!(cx.find(DEVICE).is_some());
        assert_eq!(cx.find("chat-attach-card").is_none(), touch);
        answer_files(&mut cx, talk);
        assert!(cx.has_text(&words::NO_FILES_HERE), "{:?}", cx.texts());
        assert!(cx.find(DEVICE).is_some());

        let tape = (picture(4, "tape.png"), FIRST);
        let (mut cx, view, talk) = opened_on(carrying(std::slice::from_ref(&tape)), touch);
        cx.host()
            .refuse::<Ask<::conversations::Conversations>>("unavailable", "no node answered");
        opens_the_picker(&mut cx, &under(&view, None));
        assert!(cx.has_text(&words::TRY_AGAIN), "{:?}", cx.texts());
        assert!(!cx.has_text(&words::NO_FILES_HERE));
        cx.host()
            .handle::<Ask<::conversations::Conversations>>(move |query| Ok(talk.answer(query)));
        clicks(&mut cx, "chat-attach-more-retry");
        assert!(cx.find(&tile(&tape.0)).is_some());
    }
}

fn above_the_button(cx: &TestAppContext, title: &str) -> (f32, f32) {
    let card = cx.find("chat-attach-card").expect("the card is open");
    let card = laid(card, cx.styles(), 400.);
    let place = |key: &str| card.place(key).expect(key);
    let bottom = place("chat-attach-card").bottom;
    let device = place(DEVICE);
    assert!(place("chat-attach-kept").bottom <= device.top);
    assert_eq!(bottom - device.bottom, 9.);
    let lines = card.said();
    let heading = lines.iter().find(|line| line.says == title).unwrap();
    (bottom - heading.drawn.top, bottom - device.top)
}

#[test]
fn the_attachment_card_grows_above_the_device_only_when_files_arrive() {
    for (language, title, empty) in [
        ("en-GB", "Already in this conversation", "No files here yet"),
        ("ko-KR", "이 대화에 있는 파일", "아직 파일이 없습니다"),
    ] {
        let tape = (picture(4, "tape.png"), FIRST);
        let nothing = (Talk::new(), Kept::default());
        for (at, room) in [nothing, carrying(&[tape])].into_iter().enumerate() {
            let (mut cx, view, talk) = opened_on(room, false);
            super::korean::read_in(&mut cx, language);
            cx.host().never::<Ask<::conversations::Conversations>>();
            opens_the_picker(&mut cx, &under(&view, None));
            assert!(cx.interactivity("chat-attach-said").aria.busy);
            assert!(!cx.has_text(empty));
            let (title_before, device_before) = above_the_button(&cx, title);
            answer_files(&mut cx, talk);
            let (title_after, device_after) = above_the_button(&cx, title);
            assert_eq!(device_before, device_after);
            assert_eq!(cx.has_text(empty), at == 0);
            if at == 0 {
                assert_eq!(title_before, title_after);
            } else {
                assert!(title_after > title_before);
            }
        }
    }
}

#[test]
fn a_file_is_not_attached_again_before_the_seal_is_known() {
    let (talk, kept) = carrying(&[(picture(4, "tape.png"), FIRST)]);
    talk.seal_unread.set(true);
    let (mut cx, view, _) = opened_on((talk, kept), false);
    attaches_from_the_menu(&mut cx, PICTURE, false);
    let target = under(&view, None);
    assert_eq!(note(&view, &target), words::SEAL_UNREAD.said());
    assert!(names(&view, &target).is_empty());
    assert!(changes(&cx).is_empty());
}

#[test]
fn a_conversation_the_reader_may_not_write_offers_nothing_to_attach_again() {
    for touch in [false, true] {
        let (talk, kept) = carrying(&[(picture(4, "tape.png"), FIRST)]);
        *talk.access.borrow_mut() = Some(Access {
            posting: Posting::Closed,
            ..Access::OPEN
        });
        let (mut cx, view, _) = opened_on((talk, kept), touch);
        opens_the_menu(&mut cx, PICTURE, touch);
        view.read(|chat| assert!(chat.menu.is_some()));
        assert!(cx.find(item(touch)).is_none());
    }
}

#[test]
fn what_the_attach_button_opened_closes_with_a_press_outside_back_or_the_composer_it_is_over() {
    let files = || carrying(&[(picture(4, "tape.png"), FIRST)]);
    let (mut cx, view, _) = opened_on(files(), false);
    opens_the_picker(&mut cx, &under(&view, None));
    cx.simulate_dismiss("chat-attach-overlay");
    cx.run_until_parked();
    assert!(cx.find(DEVICE).is_none());

    let (mut cx, view, _) = opened_on(files(), true);
    opens_the_picker(&mut cx, &under(&view, None));
    cx.simulate_back();
    cx.run_until_parked();
    assert!(cx.find(DEVICE).is_none());
    view.read(|chat| assert!(chat.room.is_some(), "back closes it alone"));

    let (mut cx, view, _) = opened_on(files(), false);
    opens_the_thread_under(&mut cx, &view, 2);
    opens_the_picker(&mut cx, &under(&view, Some(2)));
    assert!(cx.find(DEVICE).is_some());
    toggles_the_thread(&mut cx, &view, 2);
    assert!(cx.find(DEVICE).is_none());
    view.read(|chat| assert!(chat.picking.is_none()));
}

#[test]
fn the_files_already_here_are_one_stop_the_arrows_walk_and_enter_puts_on() {
    let files = [
        (picture(4, "tape.png"), FIRST),
        (picture(4, "reel.png"), SECOND),
    ];
    let (mut cx, view, _) = opened_on(carrying(&files), false);
    let target = under(&view, None);
    opens_the_picker(&mut cx, &target);
    cx.simulate_focus("chat-attach-files");
    let presses = |cx: &mut TestAppContext, key: &str| {
        cx.simulate_key_down("chat-attach-files", key);
        cx.run_until_parked();
    };
    presses(&mut cx, "enter");
    let first = names(&view, &target);
    assert_eq!(first.len(), 1);
    presses(&mut cx, "right");
    presses(&mut cx, "enter");
    assert_eq!(names(&view, &target).len(), 2);
    assert!(files.iter().all(|(file, _)| is_taken(&cx, file)));
    presses(&mut cx, "home");
    presses(&mut cx, "enter");
    let left = names(&view, &target);
    assert_eq!(left.len(), 1);
    assert_ne!(left, first, "the first one is off again");
}

#[test]
fn a_file_that_is_gone_says_so_where_it_is_offered_and_is_not_put_on() {
    for touch in [false, true] {
        let tape = picture(4, "tape.png");
        let (talk, _) = carrying(&[(tape.clone(), FIRST)]);
        let (mut cx, view, _) = opened_on((talk, Kept::default()), touch);
        let target = under(&view, None);
        opens_the_picker(&mut cx, &target);
        let offered = &cx.interactivity(&tile(&tape)).aria;
        let heard = words::with_state(&tape.name, Some(words::FILE_MISSING.said()));
        assert_eq!(offered.label.as_deref(), Some(&*heard));
        assert_eq!(offered.disabled, Some(true));
        assert!(cx.interactivity(&tile(&tape)).on_click.is_none());
        cx.simulate_focus("chat-attach-files");
        cx.simulate_key_down("chat-attach-files", "enter");
        cx.run_until_parked();
        assert!(names(&view, &target).is_empty());
    }
}

fn is_lifted(cx: &TestAppContext, node: &Node, key: &str) -> bool {
    let position = node.style().and_then(|style| cx.styles()[style].position);
    let mut within = node.children().iter().filter(|part| holds(part, key));
    let is_itself = position == Some(Position::Absolute);
    is_itself || within.any(|part| is_lifted(cx, part, key))
}

#[test]
fn what_was_refused_of_a_draft_stands_over_its_field_and_takes_its_own_room() {
    for touch in [false, true] {
        for thread in [None, Some(2)] {
            let files = [(picture(4, "tape.png"), FIRST)];
            let (mut cx, view, _) = opened_on(carrying(&files), touch);
            cx.host()
                .handle::<FilePick>(|_| Err(Error::new("refused", "The files did not open")));
            if let Some(root) = thread {
                opens_the_thread_under(&mut cx, &view, root);
            }
            let target = under(&view, thread);
            let part = |name: &str| format!("{}/{name}", target.key());
            opens_the_picker(&mut cx, &target);
            clicks(&mut cx, DEVICE);
            assert!(!note(&view, &target).is_empty());
            let composer = cx.node(&part("composer"));
            let [refused, field] = composer.children() else {
                panic!("a refusal and the field: {:?}", composer.children().len());
            };
            assert!(holds(refused, &part("note")));
            assert!(holds(field, &part("editor")));
            assert!(!is_lifted(&cx, composer, &part("note")));
            let is_in_the_room = !touch && thread.is_none();
            if is_in_the_room {
                assert!(holds(cx.node("chat-room-composer"), &part("note")));
            }
            let dismiss = match touch {
                true => part("note-dismiss"),
                false => part("note"),
            };
            clicks(&mut cx, &dismiss);
            assert!(cx.find(&part("note")).is_none());
        }
    }
}

#[test]
fn what_was_refused_of_a_draft_goes_by_itself_unless_it_was_opened_to_be_read_whole() {
    for touch in [false, true] {
        let files = [(picture(4, "tape.png"), FIRST)];
        let (mut cx, view, _) = opened_on(carrying(&files), touch);
        cx.host()
            .handle::<FilePick>(|_| Err(Error::new("refused", "The files did not open")));
        let target = under(&view, None);
        opens_the_picker(&mut cx, &target);
        clicks(&mut cx, DEVICE);
        assert!(!note(&view, &target).is_empty());
        if !touch {
            cx.simulate_focus("chat-message-list");
        }
        let keys = |cx: &TestAppContext| cx.focused().and_then(Node::key).map(str::to_owned);
        let held = keys(&cx);
        cx.simulate_seconds(15);
        assert!(note(&view, &target).is_empty());
        assert_eq!(keys(&cx), held, "the keys stay where they are");
        if touch {
            opens_the_picker(&mut cx, &target);
            clicks(&mut cx, DEVICE);
            clicks(&mut cx, &format!("{}/note", target.key()));
            cx.simulate_seconds(15);
            assert!(!note(&view, &target).is_empty(), "it is being read");
        }
    }
}

#[test]
fn why_a_file_is_not_offered_is_read_whole() {
    let (talk, _) = carrying(&[(picture(4, "tape.png"), FIRST)]);
    let (mut cx, view, _) = opened_on((talk, Kept::default()), true);
    let target = under(&view, None);
    opens_the_picker(&mut cx, &target);
    for (wide, tall) in [(390., 640.), (125., 271.)] {
        cx.simulate_resize(wide, tall);
        cx.run_until_parked();
        assert!(cx.has_text(&words::FILE_MISSING), "{:?}", cx.texts());
        let cut = cx
            .cut()
            .iter()
            .any(|said| said == words::FILE_MISSING.said());
        assert!(!cut, "{wide}: {:?}", cx.cut());
    }
}

#[test]
fn the_files_already_here_stand_in_as_many_lines_as_the_window_is_narrow() {
    let files = [
        (picture(4, "tape.png"), FIRST),
        (picture(4, "reel.png"), SECOND),
    ];
    let (mut cx, view, _) = opened_on(carrying(&files), true);
    opens_the_picker(&mut cx, &under(&view, None));
    let lines = |cx: &TestAppContext| cx.node("chat-attach-files").children().len();
    assert_eq!(lines(&cx), 1);
    cx.simulate_resize(125., 271.);
    cx.run_until_parked();
    assert_eq!(lines(&cx), 2);
}
