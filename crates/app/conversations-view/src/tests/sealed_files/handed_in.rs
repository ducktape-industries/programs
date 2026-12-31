//! A text the embedder has for what is written here, such as a mail its reader pressed to show an agent: it is
//! asked for as long as there may be one, and stands among the files once for each press, only where they go
//! sealed.
use conversations::{Address, Resource, frame};
use seal::segments;
use view::methods::StoreList;

use super::*;
use crate::attach::handed_in::{HandedText, NextText};

const NAME: &str = "Saturday's delivery.txt";
const TEXT: &str = "Which entrance should the driver use?";

/// The embedder answers the ask it holds with the text `id` of the mail `of`, and holds the next.
fn is_handed_one_of(room: &mut Composing, id: &str, of: &str) {
    let text = HandedText {
        id: id.into(),
        of: format!("duck://harborlight/@acme/mail/{of}"),
        name: NAME.into(),
        text: TEXT.into(),
    };
    let mut answer = Some(frame::encode(&text));
    let host = room.cx.host();
    host.handle_or_hold::<FrameAsk>(move |asking| {
        assert_eq!(asking.kind, NEXT_TEXT);
        answer.take().map(Ok)
    });
    host.answer_held::<FrameAsk>();
    room.cx.run_until_parked();
    embeds(&room.cx, &room.handed, &room.next);
}

fn is_handed(room: &mut Composing, id: &str) {
    is_handed_one_of(room, id, id);
}

/// The text each ask came after, of those for what is written here.
fn asked_after(room: &Composing) -> Vec<Option<String>> {
    let asks = room.cx.host().requests::<FrameAsk>().into_iter();
    let for_texts = asks.filter(|asking| asking.kind == NEXT_TEXT);
    let after = for_texts.map(|asking| {
        let next: NextText = frame::decode(&asking.body).expect("where it is for");
        assert_eq!(next.at, at());
        next.after
    });
    after.collect()
}

fn after(id: &str) -> Option<String> {
    Some(id.to_owned())
}

/// The texts that went up, opened with the key drawn for them.
fn went_up(room: &Composing) -> Vec<String> {
    let puts = room.cx.host().requests::<OpPut>().into_iter();
    let bodies = puts.flat_map(|put| put.blobs).map(|blob| blob.body);
    bodies
        .map(|body| match body {
            BlobBody::Bytes(sealed) => {
                let text =
                    segments::open(&DRAWN, 0, true, &sealed).expect("sealed for its message");
                String::from_utf8(text).expect("the text handed in")
            }
            other => panic!("a text goes up by its bytes: {other:?}"),
        })
        .collect()
}

#[test]
fn a_text_handed_in_goes_up_sealed_among_the_files_once_it_is_known_that_the_post_is() {
    for touch in [false, true] {
        let mut room = on(touch, Talk::new(), FilesHere::Sent, |_| {});
        assert!(asked_after(&room).is_empty(), "nobody sends what is here");
        room.is_told_of_the_next(NextPost::Unread);
        is_handed(&mut room, "mail-1");
        assert!(went_up(&room).is_empty());
        assert_eq!(asked_after(&room), [None]);

        room.is_told_of_the_next(TO_ADA);
        assert_eq!(went_up(&room), [TEXT]);
        assert_eq!(asked_after(&room), [None, after("mail-1")]);
        room.file_is_up();
        room.sends();
        let handed = room.handed.borrow();
        let typed = view::file_preview::content_type(NAME);
        let attached = put().attached(NAME.into(), TEXT.len() as u64, typed.into());
        assert_eq!(handed[0].blocks, [Block::Attachment(attached)]);
        assert_eq!(handed[0].files.0[0].file, put());
        assert!(!room.is_posted_open());
    }
}

#[test]
fn texts_come_one_after_another_and_a_view_that_starts_over_goes_on_after_the_last() {
    let mut room = on(false, Talk::new(), FilesHere::Sent, |_| {});
    room.is_told_of_the_next(TO_ADA);
    for id in ["mail-1", "mail-2"] {
        is_handed(&mut room, id);
    }
    assert_eq!(went_up(&room), [TEXT, TEXT]);
    assert_eq!(chips(&room.view, &room.target()).len(), 2);

    let state = room.cx.snapshot().expect("its state");
    let mut next = on(false, Talk::new(), FilesHere::Sent, |_| {});
    next.view = (next.cx.restore::<Conversation>(&state)).expect("new code takes it");
    next.is_told_of_the_next(TO_ADA);
    is_handed(&mut next, "mail-3");
    assert_eq!(went_up(&next), [TEXT]);
    assert_eq!(asked_after(&next), [after("mail-2"), after("mail-3")]);
}

#[test]
fn a_text_of_what_the_draft_has_one_of_takes_its_place() {
    let mut room = on(false, Talk::new(), FilesHere::Sent, |_| {});
    room.is_told_of_the_next(TO_ADA);
    for (id, of) in [("press-1", "1"), ("press-2", "2"), ("press-3", "1")] {
        is_handed_one_of(&mut room, id, of);
    }
    let draft = room.target().key();
    let ids = room.view.read(|chat| {
        let draft = chat.drafts.get(&draft).expect("the draft");
        let of = draft.attachments.iter().map(|file| file.handed.clone());
        of.map(|of| {
            of.expect("handed in")
                .rsplit('/')
                .next()
                .unwrap()
                .to_owned()
        })
        .collect::<Vec<_>>()
    });
    assert_eq!(ids, ["2", "1"]);
}

/// A draft that begins before what is kept of its place was read would stand in the way of that.
#[test]
fn a_text_joins_what_was_begun_there_before_and_is_asked_for_once_that_was_read() {
    const BEGUN: &str = "Can they come earlier?";
    let mut before = on(false, Talk::new(), FilesHere::Sent, |_| {});
    before.is_told_of_the_next(TO_ADA);
    let field = format!("{}/editor", before.target().key());
    before.cx.simulate_input(&field, BEGUN);
    before.cx.run_until_parked();
    let kept = before.view.read(|chat| {
        let draft = chat.drafts.get(&before.target().key());
        draft.expect("the draft").record.clone()
    });
    let kept = kept.expect("a draft with words has a record");

    let mut room = on(false, Talk::new(), FilesHere::Sent, |cx| {
        cx.host().share_store(&before.cx.host());
        cx.host().mints(1);
        cx.host().never::<StoreList>();
    });
    room.is_told_of_the_next(TO_ADA);
    assert!(
        asked_after(&room).is_empty(),
        "the kept drafts are not read"
    );
    let host = room.cx.host();
    host.handle::<StoreList>(move |under| {
        let is_under = kept.starts_with(&under);
        Ok(is_under.then(|| kept.clone()).into_iter().collect())
    });
    host.answer_held::<StoreList>();
    room.cx.run_until_parked();
    is_handed(&mut room, "mail-1");
    assert_eq!(room.cx.field_text(&field).as_deref(), Some(BEGUN));
    assert_eq!(chips(&room.view, &room.target()).len(), 1);
}

#[test]
fn an_open_conversation_takes_no_text_and_says_why() {
    let mut room = on(false, Talk::new(), FilesHere::Sent, |_| {});
    room.is_told_of_the_next(NextPost::AsItStands);
    is_handed(&mut room, "mail-1");
    let said = words::NOT_SEALED_NOT_ATTACHED.said();
    assert_eq!(note(&room.view, &room.target()), said);
    assert!(chips(&room.view, &room.target()).is_empty());
    assert!(room.cx.host().requests::<OpPut>().is_empty());
    assert_eq!(asked_after(&room), [None, after("mail-1")]);
}

/// How the post that was sent stands, and its name.
fn stands(room: &Composing) -> (Stage, Option<String>) {
    room.view.read(|chat| {
        let draft = chat.drafts.get(&room.target().key()).expect("the draft");
        let post = &draft.waiting[0];
        (post.stage.clone(), post.message_id.clone())
    })
}

/// Its locked copy is not opened for it either, as another file's is once its writer sends it again.
#[test]
fn a_text_handed_in_never_goes_open_with_a_post_that_does() {
    let mut room = on(false, Talk::new(), FilesHere::Sent, |_| {});
    room.is_told_of_the_next(TO_ADA);
    is_handed(&mut room, "mail-1");
    room.file_is_up();
    room.is_told_of_the_next(NextPost::AsItStands);
    room.sends();
    let why = words::not_up(NAME, &words::NOT_SEALED_NOT_ATTACHED);
    let (stage, id) = stands(&room);
    assert_eq!(stage, Stage::Failed(why.clone()));
    let id = id.expect("its name");
    clicks(&mut room.cx, &format!("delivery-{id}-retry"));
    assert_eq!(stands(&room).0, Stage::Failed(why));
    assert_eq!(went_up(&room), [TEXT]);
    assert!(room.handed.borrow().is_empty());
    assert!(!room.is_posted_open());
}

#[test]
fn an_embedder_that_has_none_is_asked_once() {
    let mut room = on(false, Talk::new(), FilesHere::Sent, |cx| {
        cx.host().handle::<FrameAsk>(|_| Ok(Vec::new()));
    });
    for _ in 0..2 {
        room.is_told_of_the_next(NextPost::AsItStands);
    }
    assert_eq!(asked_after(&room), [None]);
    assert!(chips(&room.view, &room.target()).is_empty());
}

#[test]
fn the_ask_and_its_answer_are_the_bytes_the_readme_of_conversations_shows() {
    let written = |bytes: Vec<u8>| -> String {
        let bytes = bytes.iter();
        bytes.map(|byte| format!("{byte:02x}")).collect()
    };
    let next = NextText {
        at: Address::of(Resource::new("acme/rooms", "room", "dm-2-5")),
        after: Some("a1".into()),
    };
    let handed = HandedText {
        id: "a2".into(),
        of: "duck://harborlight-fafd4f3a/@acme/mail/1/8".into(),
        name: "Invoice.txt".into(),
        text: "Is it paid?".into(),
    };
    let readme = include_str!("../../../../conversations/README.md");
    for shown in [frame::encode(&next), frame::encode(&handed)] {
        let shown = written(shown);
        assert!(readme.contains(&format!("`{shown}`")), "{shown}");
    }
}
