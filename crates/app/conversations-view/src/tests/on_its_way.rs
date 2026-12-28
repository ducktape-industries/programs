//! A post on its way from here stands as the row it lands as: its pictures drawn from the device that
//! sends them, any other file as its own card, and its author's name over it after a quiet.
use super::attachments::on_a_phone;
use super::staged_pictures::{reads_the_device, stages, under};
use super::writing::post_at;
use super::*;
use view::methods::{BlobGet, ChainHeads, Head, OpPut, Putting};
use view::wire::Node;

const CHUNK: [u8; 32] = [9; 32];
const MINUTE: u64 = 60_000;
const NOW: u64 = 1_800_000_000_000;

/// What each picture at `place` is drawn from, the lowest first.
fn pictures(cx: &TestAppContext, place: &str) -> Vec<u64> {
    fn walk(node: &Node, found: &mut Vec<u64>) {
        if let Node::Image { hash, .. } = node {
            found.push(*hash);
        }
        for child in node.children() {
            walk(child, found);
        }
    }
    let mut found = Vec::new();
    if let Some(node) = cx.find(place) {
        walk(node, &mut found);
    }
    found
}

fn turns_in(node: &Node) -> bool {
    node.key() == Some("spinner") || node.children().iter().any(turns_in)
}

fn opened_on(touch: bool) -> (TestAppContext, Entity<Conversation>, Talk) {
    let (mut cx, view, talk) = open_on(Talk::new(), reads_the_device);
    if touch {
        on_a_phone(&mut cx);
    }
    (cx, view, talk)
}

fn sends(cx: &mut TestAppContext, touch: bool) {
    let send = match touch {
        true => "send".to_owned(),
        false => format!("draft-{}/send", place()),
    };
    cx.simulate_click(&send);
    cx.run_until_parked();
}

fn goes_up(cx: &mut TestAppContext) {
    cx.host().stream::<OpPut>().send(Putting::Held(vec![CHUNK]));
    cx.run_until_parked();
}

fn posted(talk: &Talk) -> Option<Vec<conversations::Block>> {
    talk.posted.borrow().iter().rev().find_map(|op| match op {
        conversations::Op::Post { blocks, .. } => Some(blocks.clone()),
        _ => None,
    })
}

#[test]
fn a_picture_stands_drawn_from_the_press_to_send_until_the_row_that_lands() {
    for touch in [false, true] {
        for names in [&["one.png"][..], &["one.png", "two.png"][..]] {
            let (mut cx, view, talk) = opened_on(touch);
            let staged = stages(&mut cx, &view, &under(&view, None), names);
            let from_here = pictures(&cx, &format!("{}/photo", staged[0]));
            assert_eq!(from_here.len(), 1, "the composer shows the device's photo");
            sends(&mut cx, touch);
            let id = waiting_id(&view);
            let places: Vec<_> = (0..names.len())
                .map(|at| match names.len() {
                    1 => format!("chat-message-{id}-block-0"),
                    _ => format!("chat-message-{id}-gallery/{at}"),
                })
                .collect();
            for place in &places {
                assert_eq!(pictures(&cx, place), from_here, "it is still going up");
                assert!(cx.interactivity(place).on_click.is_none());
            }
            assert!(!cx.has_text(&names.join(", ")), "{:?}", cx.texts());

            let read = cx.host().requests::<BlobGet>().len();
            goes_up(&mut cx);
            let blocks = posted(&talk).expect("the post goes once its files are up");
            let layers: Vec<_> = places.iter().map(|place| pictures(&cx, place)).collect();
            for (place, layers) in places.iter().zip(&layers) {
                let [_kept, photo] = layers[..] else {
                    panic!("the photo stands for its file: {layers:?}");
                };
                assert_eq!([photo], from_here[..]);
                assert!(cx.interactivity(place).on_click.is_some());
            }

            let lands = |cx: &mut TestAppContext, posted: MsgRow| {
                talk.rows.borrow_mut().push(posted);
                moved(cx);
            };
            lands(
                &mut cx,
                MsgRow {
                    message_id: id,
                    blocks,
                    ..row(4, 7, "")
                },
            );
            for (place, layers) in places.iter().zip(&layers) {
                assert_eq!(pictures(&cx, place), *layers, "drawn as it was already");
            }
            assert_eq!(cx.host().requests::<BlobGet>().len(), read);

            post_at(&mut cx, &view, &place(), None, "and one more thing");
            let next = MsgRow {
                message_id: waiting_id(&view),
                ..row(5, 7, "and one more thing")
            };
            lands(&mut cx, next);
            for (place, layers) in places.iter().zip(&layers) {
                assert_eq!(pictures(&cx, place), *layers, "words take no photo's place");
            }

            stages(&mut cx, &view, &under(&view, None), &["three.png"]);
            sends(&mut cx, touch);
            let message_id = waiting_id(&view);
            goes_up(&mut cx);
            let next = MsgRow {
                message_id,
                blocks: posted(&talk).expect("the next picture goes too"),
                ..row(6, 7, "")
            };
            lands(&mut cx, next);
            for (place, layers) in places.iter().zip(&layers) {
                assert_eq!(pictures(&cx, place), layers[..1], "the photo is let go");
            }
        }
    }
}

#[test]
fn a_file_that_is_no_picture_stands_as_its_card_from_the_press_to_send() {
    for touch in [false, true] {
        let (mut cx, view, _) = opened_on(touch);
        stages(&mut cx, &view, &under(&view, None), &["notes.pdf"]);
        sends(&mut cx, touch);
        let card = format!("chat-message-{}-block-0", waiting_id(&view));
        for is_up in [false, true] {
            assert!(cx.find(&card).is_some(), "up: {is_up}");
            assert!(cx.has_text("notes.pdf"), "{:?}", cx.texts());
            assert!(!turns_in(cx.node(&card)), "nothing is read: up {is_up}");
            if !is_up {
                goes_up(&mut cx);
            }
        }
    }
}

#[test]
fn an_authors_name_stands_over_a_post_after_a_quiet_from_the_press_to_send() {
    for touch in [false, true] {
        for (quiet, is_named) in [(MINUTE, false), (6 * MINUTE, true)] {
            let talk = Talk::new();
            talk.rows.replace(vec![MsgRow {
                time: NOW,
                ..row(1, 7, "hello")
            }]);
            let (mut cx, view, talk) = open_on(talk, |_| {});
            if touch {
                on_a_phone(&mut cx);
            }
            cx.host().stream::<ChainHeads>().send(Head {
                time: NOW + quiet,
                ..Head::default()
            });
            cx.run_until_parked();
            post_at(&mut cx, &view, &place(), None, "are you there?");
            let id = waiting_id(&view);
            let named = |cx: &TestAppContext| {
                let author = format!("chat-message-{id}-author");
                cx.find(&author).is_some()
            };
            assert_eq!(named(&cx), is_named, "touch {touch}, on its way");
            talk.rows.borrow_mut().push(MsgRow {
                message_id: id.clone(),
                time: NOW + quiet + 1_000,
                ..row(2, 7, "are you there?")
            });
            moved(&mut cx);
            assert_eq!(named(&cx), is_named, "touch {touch}, landed");
        }
    }
}
