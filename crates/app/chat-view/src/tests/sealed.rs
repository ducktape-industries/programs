//! Sealed DMs (J-389, J-842): a DM between two people seals itself, its bodies open on this device and never in chat, a post
//! there goes sealed and rekeys once when a device has gone, and a DM with an agent says who
//! can read it.
use super::*;
use crate::sealing::{self, Device, Opened};
use std::cell::Cell;
use std::collections::BTreeMap;
use std::rc::Rc;

const ROOM: &str = "dm-7-10";
const KEY: [u8; 32] = [9; 32];

fn mine() -> Device {
    Device::of([3; 32])
}

fn theirs() -> Device {
    Device::of([4; 32])
}

fn live(account: u64, device: &Device) -> chat::DeviceKey {
    chat::DeviceKey {
        account,
        key: device.public,
        height: 1,
        signer: Vec::new(),
        scheme: ::program::Scheme::Ed25519,
        sig: Vec::new(),
        framed_under: "chat".into(),
    }
}

fn wraps(epoch: u64, key: &[u8; 32], devices: &[Device]) -> Vec<chat::WrapRow> {
    let publics: Vec<[u8; 32]> = devices.iter().map(|device| device.public).collect();
    let seeds = vec![5; 32 * publics.len()];
    sealing::wrap_all(ROOM, epoch, key, &publics, &seeds)
        .unwrap()
        .into_iter()
        .map(|wrap| chat::WrapRow {
            device: wrap.device,
            epoch,
            wrapped: wrap.wrapped,
            unopenable: false,
        })
        .collect()
}

fn body(seq: u64, author: u64, blocks: &[chat::Block]) -> chat::SealedRow {
    let nonce = [6; 24];
    let message_id = format!("m{seq}");
    let ct = sealing::seal_post(&KEY, &nonce, ROOM, &message_id, 0, author, blocks).unwrap();
    chat::SealedRow {
        seq,
        message_id,
        author: Principal::Account(author),
        epoch: 0,
        nonce,
        ct,
    }
}

const NEXT: [u8; 32] = [8; 32];

#[derive(Clone)]
struct Room {
    sealed: Rc<Cell<bool>>,
    epoch: Rc<Cell<u64>>,
    wrapped: Rc<Cell<bool>>,
    keys: Vec<chat::DeviceKey>,
    blocks: Vec<chat::Block>,
}

fn room(sealed: bool, keys: Vec<chat::DeviceKey>) -> Room {
    Room {
        sealed: Rc::new(Cell::new(sealed)),
        epoch: Rc::new(Cell::new(0)),
        wrapped: Rc::new(Cell::new(true)),
        keys,
        blocks: vec![chat::Block::paragraph("hello under seal")],
    }
}

fn held(room: &Room) -> Vec<chat::WrapRow> {
    let devices = match room.wrapped.get() {
        true => vec![mine(), theirs()],
        false => vec![theirs()],
    };
    let mut rows = wraps(0, &KEY, &devices);
    if room.epoch.get() > 0 {
        rows.extend(wraps(1, &NEXT, &devices));
    }
    rows
}

fn answer(cx: &TestAppContext, room: Room) {
    let rooms = vec![
        channel("general", "General", 3),
        channel(ROOM, "dm", 1),
        channel("dm-7-8", "dm", 0),
    ];
    let shown = MsgRow {
        channel_id: ROOM.into(),
        ..row(1, 10, chat::SEALED)
    };
    cx.host().handle::<Ask<::chat::Chat>>(move |query| {
        Ok(match query {
            Query::Channels { .. } => Reply::Channels(page(rooms.clone())),
            Query::Channel { channel_id } => Reply::Channel(
                rooms
                    .iter()
                    .find(|info| info.channel.id == channel_id)
                    .cloned(),
            ),
            Query::Busy { .. } => Reply::Busy(None),
            Query::Foreigners { .. } => Reply::Foreigners(page(Vec::new())),
            Query::Sealing { channel_ids } => Reply::Sealing(
                channel_ids
                    .into_iter()
                    .filter(|id| room.sealed.get() && id == ROOM)
                    .map(|id| (id, room.epoch.get()))
                    .collect(),
            ),
            Query::DeviceKeys { .. } => Reply::DeviceKeys(room.keys.clone()),
            Query::Wraps { .. } => Reply::Wraps(held(&room)),
            Query::Sealed { seqs, .. } => Reply::Sealed(
                seqs.into_iter()
                    .filter(|seq| *seq == 1)
                    .map(|seq| body(seq, 10, &room.blocks))
                    .collect(),
            ),
            Query::Roots { channel_id, .. } if channel_id == ROOM => {
                Reply::Roots(page(vec![shown.clone()]))
            }
            Query::MessagesAround { channel_id, .. } if channel_id == ROOM => {
                Reply::Messages(vec![shown.clone()])
            }
            query => chat_reply(query),
        })
    });
}

fn device_host(cx: &mut TestAppContext, room: Room) {
    configure(cx);
    answer(cx, room);
    cx.host()
        .handle::<StoreSecretGet>(|_| Ok(Some(view::methods::encode(&[3u8; 32]))));
    cx.host().handle::<KeySign>(|_| Ok(vec![1; 64]));
    cx.host().handle::<HostId>(|kind| Ok(format!("{kind}-1")));
}

fn dm(room: Room, id: &str) -> (TestAppContext, Entity<Chat>) {
    let mut cx = TestAppContext::new();
    device_host(&mut cx, room);
    let view = cx.open::<Chat>();
    seat(&mut cx);
    let id = id.to_owned();
    cx.update(&view, |chat, _, cx| chat.choose(id, cx));
    cx.run_until_parked();
    (cx, view)
}

fn both() -> Vec<chat::DeviceKey> {
    vec![live(7, &mine()), live(10, &theirs())]
}

fn sealed() -> (TestAppContext, Entity<Chat>) {
    dm(room(true, both()), ROOM)
}

fn refused(said: &str) -> view::methods::Submitted {
    view::methods::Submitted::Refused {
        frame: [0; 32],
        until: 0,
        refusal: view::host::Error::new("wrong_state", said),
    }
}

fn submitted(cx: &TestAppContext) -> Vec<Op> {
    cx.host().requests::<Submit<::chat::Chat>>()
}

fn opened_as(key: [u8; 32], epoch: u64, op: &Op) -> String {
    let Op::PostSealed {
        message_id,
        epoch: at,
        nonce,
        ct,
        ..
    } = op
    else {
        panic!("not a sealed post: {op:?}");
    };
    assert_eq!(*at, epoch);
    let row = chat::SealedRow {
        seq: 2,
        message_id: message_id.clone(),
        author: Principal::Account(7),
        epoch,
        nonce: *nonce,
        ct: ct.clone(),
    };
    match sealing::open_row(&BTreeMap::from([(epoch, key)]), ROOM, &row) {
        Opened::Blocks(blocks) => format!("{blocks:?}"),
        _ => panic!("the post does not open under the room's key"),
    }
}

#[test]
fn a_sealed_rooms_bodies_open_on_this_device_and_its_lock_says_who_holds_the_key() {
    let (cx, _view) = sealed();
    assert!(cx.has_text("hello under seal"), "{:?}", cx.texts());
    assert!(!cx.has_text(chat::SEALED));
    assert!(cx.has_text(words::SEALED_LOCK));
    let posted = submitted(&cx);
    assert!(
        !posted
            .iter()
            .any(|op| matches!(op, Op::Wrap { .. } | Op::PublishDeviceKey { .. })),
        "every live device holds the key and mine is published: {posted:?}"
    );
}

#[test]
fn a_post_in_a_sealed_room_goes_sealed_and_shows_only_once_chain_holds_it() {
    let (mut cx, _view) = sealed();
    let editor = format!("draft-{ROOM}/editor");
    cx.simulate_input(&editor, "a sealed hello");
    cx.simulate_field_key(&editor, "enter");
    cx.run_until_parked();
    let posted = submitted(&cx);
    assert!(!posted.iter().any(|op| matches!(op, Op::PostMessage { .. })));
    let post = posted.last().expect("a post went");
    assert!(opened_as(KEY, 0, post).contains("a sealed hello"));
    assert!(!cx.has_text("a sealed hello"), "no plaintext echo");
}

#[test]
fn a_post_refused_rekey_first_rekeys_the_holders_and_goes_again_under_the_new_key() {
    let (mut cx, _view) = sealed();
    let once = Rc::new(Cell::new(false));
    cx.host()
        .handle::<Submit<::chat::Chat>>(move |op| match op {
            Op::PostSealed { .. } if !once.replace(true) => Ok(refused(
                "rekey first: device 01 holds epoch 0 and is no longer live",
            )),
            _ => Ok(view::testing::applied(Vec::new())),
        });
    let editor = format!("draft-{ROOM}/editor");
    cx.simulate_input(&editor, "after a device left");
    cx.simulate_field_key(&editor, "enter");
    cx.run_until_parked();
    let posted = submitted(&cx);
    let tail = &posted[posted.len() - 3..];
    let Op::Rekey {
        epoch: 1, wraps, ..
    } = &tail[1]
    else {
        panic!("{tail:?}");
    };
    let covered: Vec<[u8; 32]> = wraps.iter().map(|wrap| wrap.device).collect();
    assert_eq!(covered, vec![mine().public, theirs().public]);
    assert!(opened_as([7; 32], 1, &tail[2]).contains("after a device left"));
}

#[test]
fn the_app_publishes_this_devices_key_at_the_first_click_that_opens_a_room_not_a_mouse_down() {
    let mut cx = TestAppContext::new();
    device_host(&mut cx, room(false, vec![live(10, &theirs())]));
    let _view = cx.open::<Chat>();
    seat(&mut cx);
    cx.run_until_parked();
    assert!(cx.host().requests::<KeySign>().is_empty());
    cx.simulate_mouse_down("chat-sidebar-channel-general", MouseDownEvent::default());
    cx.run_until_parked();
    assert!(cx.host().requests::<KeySign>().is_empty());
    cx.simulate_click("chat-sidebar-channel-general");
    cx.run_until_parked();
    cx.simulate_click("chat-sidebar-channel-general");
    cx.run_until_parked();
    let published: Vec<[u8; 32]> = submitted(&cx)
        .into_iter()
        .filter_map(|op| match op {
            Op::PublishDeviceKey { key, .. } => Some(key),
            _ => None,
        })
        .collect();
    assert_eq!(published, vec![mine().public]);
    let signed = cx.host().requests::<KeySign>();
    assert_eq!(signed.len(), 1);
    assert_eq!(signed[0].purpose, chat::DEVICE_PURPOSE);
    assert_eq!(
        signed[0].message,
        chat::device_message(b"testnet", 7, &mine().public)
    );
}

#[test]
fn the_device_statement_names_the_network_frames_carry_not_the_sessions_salted_chain_id() {
    assert_eq!(sealing::network_of_chain("duckpond#725bcad1"), "duckpond");
    assert_eq!(sealing::network_of_chain("my-net#0a1b2c3d"), "my-net");
    assert_eq!(sealing::network_of_chain("local"), "local");
    assert_eq!(sealing::network_of_chain("my-net"), "my-net");
}

#[test]
fn a_dm_stays_unsealed_until_this_device_and_the_other_persons_are_both_live() {
    let (cx, _view) = dm(room(false, vec![live(10, &theirs())]), ROOM);
    let posted = submitted(&cx);
    assert!(
        !posted.iter().any(|op| matches!(op, Op::Seal { .. })),
        "{posted:?}"
    );
    assert!(cx.has_text(words::SEAL_PENDING), "{:?}", cx.texts());
}

#[test]
fn opening_a_dm_between_two_people_seals_it_once_with_one_key_for_every_live_device() {
    let (cx, _view) = dm(room(false, both()), ROOM);
    let mut seals = submitted(&cx).into_iter().filter_map(|op| match op {
        Op::Seal { channel_id, wraps } => Some((channel_id, wraps)),
        _ => None,
    });
    let (channel_id, wraps) = seals.next().expect("the room is sealed");
    assert!(seals.next().is_none(), "sealed once");
    assert_eq!(channel_id, ROOM);
    let rows: Vec<chat::WrapRow> = wraps
        .into_iter()
        .map(|wrap| chat::WrapRow {
            device: wrap.device,
            epoch: 0,
            wrapped: wrap.wrapped,
            unopenable: false,
        })
        .collect();
    let key = sealing::keys_of(&mine(), ROOM, &rows).0;
    assert_eq!(key, sealing::keys_of(&theirs(), ROOM, &rows).0);
    assert_eq!(key.get(&0), Some(&[7; 32]));
}

#[test]
fn a_dm_with_a_program_account_says_it_is_not_encrypted_and_posts_plain() {
    let (mut cx, _view) = dm(room(false, Vec::new()), "dm-7-8");
    assert!(
        cx.texts()
            .iter()
            .any(|text| text.starts_with("Not encrypted.") && text.contains("reviewer")),
        "{:?}",
        cx.texts()
    );
    cx.simulate_input("draft-dm-7-8/editor", "plain words");
    cx.simulate_field_key("draft-dm-7-8/editor", "enter");
    cx.run_until_parked();
    let posted = submitted(&cx);
    assert!(
        !posted.iter().any(|op| matches!(op, Op::Seal { .. })),
        "{posted:?}"
    );
    assert!(
        posted.iter().any(|op| matches!(op, Op::PostMessage { .. })),
        "{posted:?}"
    );
}

fn post(cx: &mut TestAppContext, text: &str) {
    let editor = format!("draft-{ROOM}/editor");
    cx.simulate_input(&editor, text);
    cx.simulate_field_key(&editor, "enter");
    cx.run_until_parked();
}

#[test]
fn a_sealed_rooms_messages_offer_no_edit_and_take_no_files() {
    let (cx, view) = sealed();
    view.read(|chat| assert!(!chat.editable(Pane::Timeline, 1)));
    let posted = submitted(&cx);
    assert!(!posted.iter().any(|op| matches!(op, Op::EditMessage { .. })));
    assert!(cx.host().requests::<Submit<files::Files>>().is_empty());
}

#[test]
fn a_post_to_a_dm_sealed_since_it_opened_goes_sealed_under_its_key() {
    let shape = room(false, vec![live(10, &theirs())]);
    let (mut cx, view) = dm(shape.clone(), ROOM);
    shape.sealed.set(true);
    post(&mut cx, "secret words");
    let posted = submitted(&cx);
    assert!(
        !posted.iter().any(|op| matches!(op, Op::PostMessage { .. })),
        "{posted:?}"
    );
    let post = posted
        .iter()
        .rfind(|op| matches!(op, Op::PostSealed { .. }))
        .expect("a sealed post went");
    assert!(opened_as(KEY, 0, post).contains("secret words"));
    view.read(|chat| assert!(chat.sealed(ROOM)));
}

#[test]
fn a_post_to_a_person_with_no_live_device_key_is_held_and_goes_sealed_once_the_room_seals() {
    let shape = room(false, vec![live(7, &mine())]);
    let (mut cx, view) = dm(shape.clone(), ROOM);
    post(&mut cx, "secret words");
    let posted = submitted(&cx);
    assert!(
        !posted.iter().any(|op| matches!(
            op,
            Op::PostMessage { .. } | Op::PostSealed { .. } | Op::Seal { .. }
        )),
        "{posted:?}"
    );
    assert!(
        cx.texts()
            .iter()
            .any(|text| text.contains(words::PEER_CANT_SEAL)),
        "{:?}",
        cx.texts()
    );
    shape.sealed.set(true);
    cx.update(&view, |chat, _, cx| chat.read_seal(ROOM.into(), cx));
    cx.run_until_parked();
    let posted = submitted(&cx);
    let post = posted
        .iter()
        .rfind(|op| matches!(op, Op::PostSealed { .. }))
        .expect("the held post went once the room sealed");
    assert!(opened_as(KEY, 0, post).contains("secret words"));
}

#[test]
fn a_post_before_this_devices_key_is_live_waits_and_goes_sealed_once_the_room_seals() {
    let shape = room(false, vec![live(10, &theirs())]);
    let (mut cx, view) = dm(shape.clone(), ROOM);
    post(&mut cx, "secret words");
    let posted = submitted(&cx);
    assert!(
        !posted.iter().any(|op| matches!(
            op,
            Op::PostMessage { .. } | Op::PostSealed { .. } | Op::Seal { .. }
        )),
        "{posted:?}"
    );
    assert!(
        cx.texts()
            .iter()
            .any(|text| text.contains(words::DEVICE_NOT_LIVE)),
        "{:?}",
        cx.texts()
    );
    shape.sealed.set(true);
    cx.update(&view, |chat, _, cx| chat.read_seal(ROOM.into(), cx));
    cx.run_until_parked();
    let post = submitted(&cx)
        .into_iter()
        .rfind(|op| matches!(op, Op::PostSealed { .. }))
        .expect("the held post went once the room sealed");
    assert!(opened_as(KEY, 0, &post).contains("secret words"));
}

#[test]
fn a_post_to_a_person_on_an_app_that_cant_sign_says_to_update_and_is_not_held() {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    answer(&cx, room(false, vec![live(10, &theirs())]));
    cx.host().handle::<StoreSecretGet>(|_| {
        Err(view::host::Error::new(
            view::methods::refusal::UNKNOWN_REQUEST,
            "no secret store",
        ))
    });
    cx.host().handle::<HostId>(|kind| Ok(format!("{kind}-1")));
    let view = cx.open::<Chat>();
    seat(&mut cx);
    cx.update(&view, |chat, _, cx| chat.choose(ROOM.into(), cx));
    cx.run_until_parked();
    post(&mut cx, "secret words");
    let posted = submitted(&cx);
    assert!(
        !posted.iter().any(|op| matches!(
            op,
            Op::PostMessage { .. } | Op::PostSealed { .. } | Op::Seal { .. }
        )),
        "{posted:?}"
    );
    assert!(
        cx.texts()
            .iter()
            .any(|text| text.contains(words::CANT_SEAL_YET)),
        "{:?}",
        cx.texts()
    );
    let target = crate::composer::Target::Post {
        channel: ROOM.into(),
        thread: None,
    };
    view.read(|chat| {
        let draft = chat.drafts.get(&target.key());
        assert!(draft.is_none_or(|draft| draft.waits_for_seal.is_none()));
    });
}

#[test]
fn a_restored_draft_waiting_for_the_seal_goes_sealed_once_the_room_seals() {
    let shape = room(false, vec![live(7, &mine())]);
    let (mut cx, view) = dm(shape.clone(), ROOM);
    let target = crate::composer::Target::Post {
        channel: ROOM.into(),
        thread: None,
    };
    cx.update(&view, |chat, _, cx| {
        cx.notify();
        let draft = chat.drafts.entry(target.key()).or_default();
        draft.failed_send = Some(crate::composer::Send {
            body: "restored words".into(),
            quote: None,
            to_channel: false,
        });
        draft.waits_for_seal = Some(target.clone());
    });
    shape.sealed.set(true);
    cx.update(&view, |chat, _, cx| chat.read_seal(ROOM.into(), cx));
    cx.run_until_parked();
    let posted = submitted(&cx);
    let post = posted
        .iter()
        .rfind(|op| matches!(op, Op::PostSealed { .. }))
        .expect("the restored draft went once the room sealed");
    assert!(opened_as(KEY, 0, post).contains("restored words"));
    view.read(|chat| assert!(chat.drafts[&target.key()].waits_for_seal.is_none()));
}

#[test]
fn a_seal_another_device_won_says_nothing_and_opens_the_sealed_room() {
    let shape = room(false, both());
    let mut cx = TestAppContext::new();
    device_host(&mut cx, shape.clone());
    let sealed = shape.sealed.clone();
    cx.host()
        .handle::<Submit<::chat::Chat>>(move |op| match op {
            Op::Seal { .. } => {
                sealed.set(true);
                Ok(refused("dm-7-10 is sealed already"))
            }
            _ => Ok(view::testing::applied(Vec::new())),
        });
    let view = cx.open::<Chat>();
    seat(&mut cx);
    cx.update(&view, |chat, _, cx| chat.choose(ROOM.into(), cx));
    cx.run_until_parked();
    view.read(|chat| {
        assert!(!chat.notice.contains("sealed already"), "{}", chat.notice);
        assert!(chat.sealed(ROOM));
    });
}

#[test]
fn a_post_at_an_epoch_another_device_moved_catches_up_and_goes_under_the_current_key() {
    let shape = room(true, both());
    let (mut cx, _view) = dm(shape.clone(), ROOM);
    let epoch = shape.epoch.clone();
    let once = Rc::new(Cell::new(false));
    cx.host()
        .handle::<Submit<::chat::Chat>>(move |op| match op {
            Op::PostSealed { epoch: 0, .. } if !once.replace(true) => {
                epoch.set(1);
                Ok(refused(
                    "dm-7-10 is at epoch 1, not 0: seal at the current epoch",
                ))
            }
            _ => Ok(view::testing::applied(Vec::new())),
        });
    post(&mut cx, "after another device rekeyed");
    let last = submitted(&cx).pop().expect("posted");
    assert!(opened_as(NEXT, 1, &last).contains("after another device rekeyed"));
}

#[test]
fn a_wrap_written_while_the_room_is_open_is_read_and_opens_its_rows() {
    let shape = room(true, both());
    shape.wrapped.set(false);
    let (mut cx, view) = dm(shape.clone(), ROOM);
    assert!(cx.has_text(words::SEAL_WAITING), "{:?}", cx.texts());
    assert!(!cx.has_text("hello under seal"));
    let changes = cx.host().stream::<Changes<::chat::Chat>>();
    shape.wrapped.set(true);
    let written = chat::tables::WRAPS.key(&(ROOM.to_owned(), mine().public, 0u64));
    changes.send(block(9, vec![written]));
    cx.run_until_parked();
    assert!(cx.has_text("hello under seal"), "{:?}", cx.texts());
    assert!(cx.has_text(words::SEALED_LOCK));
    view.read(|chat| assert!(chat.sealed(ROOM)));
}

#[test]
fn a_link_in_a_sealed_body_is_never_asked_of_its_destination() {
    let link = "duck://testnet-0a1b2c3d/files/x";
    let span = chat::Span {
        text: link.into(),
        marks: vec![chat::Mark::Link(link.into())],
    };
    let mut shape = room(true, both());
    shape.blocks = vec![chat::Block::Paragraph(vec![span])];
    let (cx, _view) = dm(shape, ROOM);
    assert!(cx.has_text(link), "{:?}", cx.texts());
    let followed = cx.host().requests::<view::methods::NamedChanges>();
    assert!(
        !followed.iter().any(|program| program == "files"),
        "{followed:?}"
    );
}

#[test]
fn a_sealed_post_the_program_refuses_keeps_its_draft_and_says_why() {
    let (mut cx, _view) = sealed();
    cx.host()
        .handle::<Submit<::chat::Chat>>(|_| Ok(refused("chat refuses this post")));
    post(&mut cx, "kept for another try");
    assert!(
        cx.texts()
            .iter()
            .any(|text| text.contains("chat refuses this post")),
        "{:?}",
        cx.texts()
    );
    assert!(
        !submitted(&cx)
            .iter()
            .any(|op| matches!(op, Op::Rekey { .. }))
    );
}

#[test]
fn a_file_already_in_the_draft_is_never_sent_into_a_sealed_room() {
    let (mut cx, view) = sealed();
    let file = chat::message::Attachment {
        path: format!("/chat/{ROOM}/message-1/notes.txt"),
        snapshot: [1; 32],
        name: "notes.txt".into(),
        size: 3,
        content_type: "text/plain".into(),
    };
    let send = crate::composer::Send {
        body: "with a file".into(),
        quote: None,
        to_channel: false,
    };
    let target = crate::composer::Target::Post {
        channel: ROOM.into(),
        thread: None,
    };
    cx.update(&view, |chat, _, cx| {
        let key = target.key();
        chat.send(key, send, vec![file], None, target, cx)
    });
    cx.run_until_parked();
    let posted = submitted(&cx);
    assert!(
        !posted
            .iter()
            .any(|op| matches!(op, Op::PostSealed { .. } | Op::PostMessage { .. })),
        "{posted:?}"
    );
    assert!(cx.has_text(words::SEALED_NO_FILES), "{:?}", cx.texts());
}

#[test]
fn a_seal_the_program_refuses_says_why_and_leaves_the_room_open() {
    let mut cx = TestAppContext::new();
    device_host(&mut cx, room(false, both()));
    cx.host().handle::<Submit<::chat::Chat>>(|op| match op {
        Op::Seal { .. } => Ok(refused("both people need a live device")),
        _ => Ok(view::testing::applied(Vec::new())),
    });
    let view = cx.open::<Chat>();
    seat(&mut cx);
    cx.update(&view, |chat, _, cx| chat.choose(ROOM.into(), cx));
    cx.run_until_parked();
    view.read(|chat| {
        assert!(
            chat.notice.contains("both people need a live device"),
            "{}",
            chat.notice
        );
        assert!(!chat.sealed(ROOM));
    });
}

#[test]
fn a_quote_in_a_sealed_body_is_never_read_from_chat() {
    let link = crate::links::channel_link("testnet#0a1b2c3d", "general", Some(42)).unwrap();
    let mut shape = room(true, both());
    shape.blocks = vec![crate::quoting::block(&link)];
    let (cx, _view) = dm(shape, ROOM);
    let asked = cx.host().requests::<Ask<::chat::Chat>>();
    assert!(
        !asked
            .iter()
            .any(|query| matches!(query, Query::MessagesAround { seq: 42, .. })),
        "{asked:?}"
    );
}

#[test]
fn a_quote_in_a_sealed_rooms_draft_is_never_read_from_chat() {
    let link = crate::links::channel_link("testnet#0a1b2c3d", "general", Some(43)).unwrap();
    let (mut cx, view) = sealed();
    cx.update(&view, |chat, _, cx| {
        chat.drafts
            .entry(format!("draft-{ROOM}"))
            .or_default()
            .quote = Some(link);
        cx.notify();
    });
    cx.run_until_parked();
    let asked = cx.host().requests::<Ask<::chat::Chat>>();
    assert!(
        !asked
            .iter()
            .any(|query| matches!(query, Query::MessagesAround { seq: 43, .. })),
        "{asked:?}"
    );
}

#[test]
fn a_snapshot_never_holds_an_opened_body_and_a_restored_view_opens_it_again() {
    let (cx, _view) = sealed();
    assert!(cx.has_text("hello under seal"));
    let bytes = cx.snapshot().unwrap();
    let plain = b"hello under seal";
    assert!(!bytes.windows(plain.len()).any(|at| at == plain));
    let mut again = TestAppContext::new();
    device_host(&mut again, room(true, both()));
    let view = again.restore::<Chat>(&bytes).unwrap();
    again.run_until_parked();
    assert!(again.has_text("hello under seal"), "{:?}", again.texts());
    view.read(|chat| assert!(!chat.editable(Pane::Timeline, 1)));
}

#[test]
fn a_sealed_placeholder_is_never_edited_before_its_seal_is_known() {
    let (mut cx, view) = dm(room(false, both()), ROOM);
    view.read(|chat| {
        assert!(!chat.sealed(ROOM));
        assert!(!chat.editable(Pane::Timeline, 1));
    });
    let target = crate::composer::Target::Edit {
        channel: ROOM.into(),
        seq: 1,
        base_rev: 0,
    };
    let send = crate::composer::Send {
        body: "plain words".into(),
        quote: None,
        to_channel: false,
    };
    cx.update(&view, |chat, _, cx| {
        chat.send(target.key(), send, Vec::new(), None, target, cx)
    });
    cx.run_until_parked();
    let posted = submitted(&cx);
    assert!(
        !posted.iter().any(|op| matches!(op, Op::EditMessage { .. })),
        "{posted:?}"
    );
}
