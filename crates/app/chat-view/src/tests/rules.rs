//! A room's rules: the composer says the room has some and opens its details, which show the text
//! or a named file's content (read again once a files block moves it), and set and clear them.
use super::*;
use abi::BlobId;
use std::cell::RefCell;
use std::rc::Rc;
use view::methods::BlobGet;

const FILE: &str = "/shared/rules.md";

fn general_with(rules: Option<&str>) -> Vec<ChannelInfo> {
    let mut general = channel("general", "General", 3);
    if let Some(rules) = rules {
        general.meta.insert("rules".into(), rules.into());
    }
    vec![general, channel("dm-7-8", "dm", 1)]
}

fn answer(cx: &TestAppContext, rooms: Vec<ChannelInfo>) {
    answer_both(&cx.host(), move |query| {
        Ok(match query {
            Asked::Chat(Query::Rooms { .. }) => Answer::Rooms(page(rooms.clone())),
            query => chat_reply(query),
        })
    });
}

fn serve_file(cx: &TestAppContext, held: Rc<RefCell<(u8, String)>>) {
    let blobs = held.clone();
    cx.host().handle::<Ask<files::Files>>(move |query| {
        let snapshot = BlobId::Sha256([9; 32]);
        let (object, text) = held.borrow().clone();
        Ok(match query {
            files::Query::Stat { path, .. } => files::Reply::Stat {
                snapshot: Some(snapshot),
                entry: (path == FILE).then(|| files::EntryInfo {
                    path: path.clone(),
                    node: files::Node::File {
                        file: BlobId::Sha256([object; 32]),
                        size: text.len() as u64,
                        exec: false,
                    },
                    meta: Default::default(),
                }),
            },
            files::Query::ProgramPersonalOf { .. } => files::Reply::PersonalFolder(None),
            query => panic!("unexpected files query: {query:?}"),
        })
    });
    cx.host().handle::<BlobGet>(move |id| {
        let (object, text) = blobs.borrow().clone();
        let named = |at: u8| view::pictures::blob_get_id(&BlobId::Sha256([at; 32]));
        Ok(match () {
            () if id == named(object) => Some(abi::encode(&files::FileObj {
                size: text.len() as u64,
                chunks: vec![BlobId::Sha256([object.wrapping_add(128); 32])],
                meta: Default::default(),
            })),
            () if id == named(object.wrapping_add(128)) => Some(text.into_bytes()),
            () => None,
        })
    });
}

fn desk(cx: &mut TestAppContext) -> Entity<Chat> {
    let view = cx.open::<Chat>();
    seat(cx);
    cx.simulate_click("chat-sidebar-channel-general");
    cx.run_until_parked();
    view
}

fn last_submitted(cx: &TestAppContext) -> Option<Op> {
    cx.host().requests::<Submit<::chat::Chat>>().pop()
}

#[test]
fn the_composer_says_a_room_has_rules_and_a_press_opens_them_in_its_details() {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    answer(&cx, general_with(Some("Write in French.")));
    let _view = desk(&mut cx);
    assert!(cx.has_text("Agent instructions"), "{:?}", cx.texts());
    assert!(
        !cx.has_text("Write in French."),
        "no excerpt over the composer"
    );
    for _ in 0..2 {
        cx.simulate_click("chat-room-rules");
        cx.run_until_parked();
        assert!(cx.has_text("Write in French."), "{:?}", cx.texts());
    }
}

#[test]
fn details_set_the_rules_and_clear_them() {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    answer(&cx, general_with(None));
    let _view = desk(&mut cx);
    assert!(cx.find("chat-room-rules").is_none(), "no rules, no line");
    cx.simulate_click("chat-room-details");
    assert!(cx.find("chat-details-clear-rules").is_none());
    assert!(cx.find("chat-rules").is_none());

    answer(&cx, general_with(Some("Be brief.")));
    cx.simulate_input("chat-details-rules", " Be brief. ");
    cx.simulate_click("chat-details-set-rules");
    cx.run_until_parked();
    meta_written(&mut cx, "general");
    assert!(matches!(
        last_submitted(&cx),
        Some(Op::SetChannelMeta { channel_id, key, value })
            if channel_id == "general" && key == "rules" && value == "Be brief."
    ));
    assert!(cx.has_text("Be brief."), "{:?}", cx.texts());
    assert!(cx.find("chat-details-clear-rules").is_some());
    assert!(cx.find("chat-room-rules").is_some());

    answer(&cx, general_with(None));
    cx.simulate_click("chat-details-clear-rules");
    cx.run_until_parked();
    meta_written(&mut cx, "general");
    assert!(matches!(
        last_submitted(&cx),
        Some(Op::RemoveChannelMeta { channel_id, key })
            if channel_id == "general" && key == "rules"
    ));
    assert!(cx.find("chat-details-clear-rules").is_none());
    assert!(cx.find("chat-room-rules").is_none());
}

#[test]
fn a_path_shows_its_files_content_and_reads_it_again_once_it_moves() {
    let held = Rc::new(RefCell::new((1, "Be brief.".to_owned())));
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    answer(&cx, general_with(Some(FILE)));
    serve_file(&cx, held.clone());
    let _view = desk(&mut cx);
    assert!(!cx.has_text("Be brief."), "the file is read in the details");
    cx.simulate_click("chat-room-details");
    cx.run_until_parked();
    assert!(cx.has_text("Be brief."), "{:?}", cx.texts());
    assert!(cx.has_text("From /shared/rules.md"));
    *held.borrow_mut() = (2, "Be briefer.".to_owned());
    let files = cx.host().stream::<Changes<files::Files>>();
    files.send(block(10, vec![files::tables::HEAD.key()]));
    cx.run_until_parked();
    assert!(cx.has_text("Be briefer."), "{:?}", cx.texts());
}

#[test]
fn a_files_content_is_read_as_its_object_and_chunks_by_blob_id() {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    answer(&cx, general_with(Some(FILE)));
    let text = "Be brief, and kind.";
    serve_file(&cx, Rc::new(RefCell::new((1, text.to_owned()))));
    let _view = desk(&mut cx);
    cx.simulate_click("chat-room-details");
    cx.run_until_parked();
    assert!(cx.has_text(text), "{:?}", cx.texts());
    let mut asked = cx.host().requests::<BlobGet>();
    asked.sort();
    let named = |at: u8| view::pictures::blob_get_id(&BlobId::Sha256([at; 32]));
    assert_eq!(
        asked,
        [named(1), named(129)],
        "its object, then its one chunk"
    );
}

#[test]
fn phone_instructions_show_file_content_but_edit_the_canonical_path() {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    answer(&cx, general_with(Some(FILE)));
    serve_file(&cx, Rc::new(RefCell::new((1, "Be brief.".to_owned()))));
    let view = cx.open::<Chat>();
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    seat(&mut cx);
    cx.simulate_click("chat-rooms-channel-general");
    cx.run_until_parked();
    cx.simulate_click("Channel details");
    cx.run_until_parked();
    assert!(cx.has_text("Be brief."));
    view.read(|chat| assert_eq!(chat.details.as_ref().unwrap().rules_draft.text(), FILE));
    cx.simulate_input("chat-details-rules", "Use evidence");
    cx.simulate_click("chat-details-set-rules");
    cx.run_until_parked();
    assert!(
        matches!(last_submitted(&cx), Some(Op::SetChannelMeta { key, value, .. }) if (key.as_str(), value.as_str()) == ("rules", "Use evidence"))
    );
}
