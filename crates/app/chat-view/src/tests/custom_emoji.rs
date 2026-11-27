//! Custom emoji in the room: a known `:name:` draws as its picture in a message and a reaction,
//! the picker's Custom tab lists them, and Add emoji puts the shrunk picture and adds it.
use std::io::Cursor;

use super::*;
use view::methods::{BlobBody, FilePick, FileRead, FileRelease, OpPut, Picked, Putting, ReadFile};

const PICTURE: [u8; 32] = [1; 32];
const HELD: [u8; 32] = [4; 32];

fn party() -> crate::custom::Custom {
    crate::custom::Custom::new(vec![conversations::Emoji {
        name: "partyduck".into(),
        image: chat::BlobId::Sha256(PICTURE),
        added_by: Principal::Account(7),
        added_at: 0,
    }])
}

fn picture_id() -> String {
    format!("sha256:{}", abi::hex(&PICTURE[..]))
}

fn says(node: &wire::Node, text: &str) -> bool {
    let own = matches!(node, wire::Node::Text(said) if said.content == text);
    own || node.children().iter().any(|child| says(child, text))
}

fn pictures(node: &wire::Node, into: &mut usize) {
    if let wire::Node::Image { data, .. } = node {
        let named = match data {
            Some(wire::ImageData::Blobs(ids)) => ids == &[picture_id()],
            Some(_) => false,
            None => true,
        };
        *into += usize::from(named && says(node, ":partyduck:"));
        return;
    }
    for child in node.children() {
        pictures(child, into);
    }
}

fn drawn(cx: &TestAppContext, key: &str) -> usize {
    let mut found = 0;
    pictures(cx.find(key).expect(key), &mut found);
    found
}

fn picker_on_custom(cx: &mut TestAppContext, view: &Entity<Chat>) {
    cx.update(view, |chat, _, cx| {
        chat.custom = party();
        chat.menu = Some(Menu {
            pane: Pane::Timeline,
            seq: 1,
            rev: 0,
            mode: Mode::Reactions,
            at: (333., 222.),
        });
        cx.notify();
    });
    cx.run_until_parked();
}

#[test]
fn a_named_emoji_draws_as_its_picture_in_text_and_in_a_reaction() {
    let (mut cx, view) = opened();
    let set = |cx: &mut TestAppContext, text: &'static str, reacted: bool| {
        cx.update(&view, move |chat, _, cx| {
            chat.custom = party();
            let room = chat.room.as_mut().expect("a room is open");
            let rows = room.messages.ready_mut().expect("its rows are read");
            let first = rows.iter_mut().find(|row| row.seq == 1).expect("row 1");
            first.blocks = conversations::parse_message(text);
            first.reactions = match reacted {
                true => vec![conversations::Reaction {
                    emoji: ":partyduck:".into(),
                    count: 1,
                    reacted_by_me: false,
                }],
                false => Vec::new(),
            };
            cx.notify();
        });
        cx.run_until_parked();
        drawn(cx, "chat-root")
    };
    let reaction = set(&mut cx, "plain", true);
    let text = set(&mut cx, "party :partyduck: at 12:30 :nope:", false);
    let both = set(&mut cx, "party :partyduck: at 12:30 :nope:", true);
    assert_eq!((reaction, text, both), (1, 1, 2), "reaction, text, both");
    cx.update(&view, |chat, _, cx| {
        chat.custom = Default::default();
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(drawn(&cx, "chat-root"), 0, "a kept row draws again");
    cx.update(&view, |chat, _, cx| {
        chat.custom = party();
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(drawn(&cx, "chat-root"), 2, "the text's and the reaction's");
    assert!(cx.has_text(":nope:"), "a name with no picture stays text");
    assert!(cx.has_text("12:30 "));
}

#[test]
fn the_custom_tab_lists_the_networks_emoji_and_a_pick_reacts_with_its_name() {
    let (mut cx, view) = opened();
    picker_on_custom(&mut cx, &view);
    assert_eq!(drawn(&cx, "chat-reaction-custom-:partyduck:"), 1);
    assert!(cx.find("chat-emoji-add").is_some());
    cx.host()
        .handle::<Submit<::conversations::Conversations>>(|_| {
            Ok(view::testing::applied(Vec::new()))
        });
    cx.simulate_click("chat-reaction-custom-:partyduck:");
    cx.run_until_parked();
    let reacted = cx
        .host()
        .requests::<Submit<::conversations::Conversations>>();
    assert!(
        reacted.iter().any(|op| matches!(
            op,
            conversations::Op::React { emoji, seq: 1, on: true, .. } if emoji == ":partyduck:"
        )),
        "{reacted:?}"
    );
}

#[test]
fn add_emoji_puts_the_shrunk_picture_and_adds_it_under_its_name() {
    let (mut cx, view) = opened();
    picker_on_custom(&mut cx, &view);
    let mut bytes = Vec::new();
    image::DynamicImage::new_rgba8(400, 200)
        .write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png)
        .unwrap();
    let size = bytes.len() as u64;
    cx.host().handle::<FilePick>(move |pick| {
        assert!(!pick.multiple, "one picture");
        Ok(vec![Picked {
            name: "Party Duck.png".into(),
            size,
            file: 3,
        }])
    });
    cx.host().handle::<FileRead>(move |ask| {
        let whole = ReadFile {
            file: 3,
            offset: 0,
            len: size,
        };
        assert_eq!(ask, whole);
        Ok(bytes.clone())
    });
    cx.host().handle::<FileRelease>(|_| Ok(()));
    cx.simulate_click("chat-emoji-add");
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<FileRelease>(), [vec![3]]);
    assert!(cx.find("chat-emoji-card").is_some(), "the dialog opens");
    view.read(|chat| {
        assert!(chat.menu.is_none(), "the picker closed");
        let adding = chat.adding.as_ref().expect("adding");
        assert_eq!(adding.name.text(), "party_duck");
    });
    cx.host().ends::<OpPut>(|put| {
        let [blob] = &put.blobs[..] else {
            panic!("one blob: {put:?}")
        };
        assert_eq!(blob.kind, "emoji");
        let BlobBody::Bytes(png) = &blob.body else {
            panic!("the picture's bytes")
        };
        let saved = image::load_from_memory_with_format(png, image::ImageFormat::Png).unwrap();
        assert_eq!((saved.width(), saved.height()), (128, 64));
        Ok(Putting::Held(vec![HELD]))
    });
    cx.host()
        .handle::<Submit<::conversations::Conversations>>(|op| {
            let added = conversations::Op::AddEmoji {
                name: "party_duck".into(),
                image: chat::BlobId::Sha256(HELD),
            };
            assert_eq!(op, added);
            Ok(view::testing::applied(Vec::new()))
        });
    cx.simulate_click("chat-emoji-save");
    cx.run_until_parked();
    assert_eq!(
        cx.host()
            .requests::<Submit<::conversations::Conversations>>()
            .len(),
        1
    );
    view.read(|chat| assert!(chat.adding.is_none(), "added, the dialog closes"));
}

#[test]
fn a_search_nothing_matches_offers_its_name_as_a_custom_emoji() {
    let (mut cx, view) = opened();
    picker_on_custom(&mut cx, &view);
    let focus = ui::menu::focus_key(Pane::Timeline, Mode::Reactions);
    cx.simulate_input(&focus, "yeet");
    assert!(cx.has_text("No emoji matches “yeet”"));
    let mut bytes = Vec::new();
    image::DynamicImage::new_rgba8(8, 8)
        .write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png)
        .unwrap();
    let size = bytes.len() as u64;
    cx.host().handle::<FilePick>(move |_| {
        Ok(vec![Picked {
            name: "whatever.png".into(),
            size,
            file: 5,
        }])
    });
    cx.host().handle::<FileRead>(move |_| Ok(bytes.clone()));
    cx.host().handle::<FileRelease>(|_| Ok(()));
    cx.simulate_click("chat-emoji-add-named");
    cx.run_until_parked();
    view.read(|chat| {
        let adding = chat.adding.as_ref().expect("the dialog opens");
        assert_eq!(adding.name.text(), "yeet", "named after the search");
    });
}

#[test]
fn a_search_that_spells_no_name_offers_no_add() {
    let (mut cx, view) = opened();
    picker_on_custom(&mut cx, &view);
    let focus = ui::menu::focus_key(Pane::Timeline, Mode::Reactions);
    cx.simulate_input(&focus, "zz zz!");
    assert!(cx.has_text("No emoji matches “zz zz!”"));
    assert!(cx.find("chat-emoji-add-named").is_none());
}

#[test]
fn chats_refusal_shows_under_the_name_and_keeps_the_dialog() {
    let (mut cx, view) = opened();
    cx.update(&view, |chat, _, cx| {
        let png = crate::custom::squared(&{
            let mut bytes = Vec::new();
            image::DynamicImage::new_rgba8(8, 8)
                .write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png)
                .unwrap();
            bytes
        })
        .unwrap();
        chat.adding = Some(crate::custom::Adding {
            name: view::TextField::new("Party"),
            preview: std::sync::Arc::new(view::Image::from_bytes(
                view::ImageFormat::Png,
                png.clone(),
            )),
            picture: png,
            busy: false,
            problem: None,
        });
        cx.notify();
    });
    cx.run_until_parked();
    cx.host().ends::<OpPut>(|_| Ok(Putting::Held(vec![HELD])));
    cx.host().refuse::<Submit<::conversations::Conversations>>(
        "invalid_input",
        "an emoji's name holds only a-z, 0-9, _ and -",
    );
    cx.simulate_click("chat-emoji-save");
    cx.run_until_parked();
    assert!(cx.find("chat-emoji-card").is_some());
    let said = view.read(|chat| {
        let adding = chat.adding.as_ref().expect("the dialog stays");
        assert!(!adding.busy);
        adding.problem.clone().expect("chat's refusal")
    });
    assert!(said.contains("a-z, 0-9, _ and -"), "{said}");
    assert!(cx.has_text(&said));
}

fn duck() -> Vec<u8> {
    let picture = image::RgbaImage::from_fn(128, 128, |x, y| {
        let (dx, dy) = (x as f32 - 60., y as f32 - 64.);
        let body = dx * dx + dy * dy < 52. * 52.;
        let beak = (100..124).contains(&x) && (56..72).contains(&y);
        let eye = (dx - 14.).powi(2) + (dy + 16.).powi(2) < 49.;
        match (eye, beak, body) {
            (true, _, _) => image::Rgba([30, 30, 30, 255]),
            (_, true, _) => image::Rgba([245, 130, 30, 255]),
            (_, _, true) => image::Rgba([255, 205, 50, 255]),
            _ => image::Rgba([0, 0, 0, 0]),
        }
    });
    let mut png = Vec::new();
    picture
        .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    png
}

fn pictured(node: &mut wire::Node, png: &[u8]) {
    let emoji = says(node, ":partyduck:");
    match node {
        wire::Node::Image { data, .. } if emoji || data.is_none() => {
            *data = Some(wire::ImageData::Encoded(png.to_vec()));
        }
        _ => {}
    }
    for child in node.children_mut() {
        pictured(child, png);
    }
}

fn in_state(state: &str) -> TestAppContext {
    let (mut cx, view) = opened();
    let png = crate::custom::squared(&duck()).unwrap();
    cx.update(&view, |chat, _, cx| {
        chat.custom = party();
        let room = chat.room.as_mut().expect("a room is open");
        let rows = room.messages.ready_mut().expect("its rows are read");
        let first = rows.iter_mut().find(|row| row.seq == 1).expect("row 1");
        first.blocks = conversations::parse_message("shipped it :partyduck: thanks all");
        first.reactions = vec![
            conversations::Reaction {
                emoji: ":partyduck:".into(),
                count: 3,
                reacted_by_me: true,
            },
            conversations::Reaction {
                emoji: "👍".into(),
                count: 1,
                reacted_by_me: false,
            },
        ];
        match state {
            "picker" | "search" | "tones" | "none" => {
                chat.menu = Some(Menu {
                    pane: Pane::Timeline,
                    seq: 1,
                    rev: 0,
                    mode: Mode::Reactions,
                    at: (420., 200.),
                });
                match state {
                    "search" => chat.picker.query = view::TextField::new("duck"),
                    "none" => chat.picker.query = view::TextField::new("yeet"),
                    "tones" => {
                        chat.skin_tone = 3;
                        chat.picker.toning = true;
                        chat.picker.query = view::TextField::new("hand");
                    }
                    _ => {}
                }
            }
            "adding" => {
                chat.adding = Some(crate::custom::Adding {
                    name: view::TextField::new("partyduck"),
                    preview: std::sync::Arc::new(view::Image::from_bytes(
                        view::ImageFormat::Png,
                        png.clone(),
                    )),
                    picture: png,
                    busy: false,
                    problem: None,
                });
            }
            _ => {}
        }
        cx.notify();
    });
    cx.run_until_parked();
    cx
}

#[test]
fn export_custom_emoji_screens() {
    let screens = [
        ("emoji-message", "message"),
        ("emoji-picker", "picker"),
        ("emoji-picker-search", "search"),
        ("emoji-picker-tones", "tones"),
        ("emoji-picker-none", "none"),
        ("emoji-add", "adding"),
    ];
    let shown: Vec<::view::testing::Screen> = screens
        .into_iter()
        .flat_map(|(name, state)| {
            [("desktop", 1100, 760, false), ("phone", 390, 844, true)].map(
                |(device, width, height, touch)| ::view::testing::Screen {
                    name: Box::leak(format!("{name}-{device}").into_boxed_str()),
                    state,
                    width,
                    height,
                    touch,
                },
            )
        })
        .collect();
    let png = duck();
    ::view::testing::export_screens(
        "CHAT_SCREEN_EXPORT",
        "chat/custom-emoji",
        &shown,
        in_state,
        |frame| {
            let mut frame = frame.clone();
            if let Some(root) = &mut frame.root {
                pictured(root, &png);
            }
            serde_json::to_vec(&frame).unwrap()
        },
    );
}
