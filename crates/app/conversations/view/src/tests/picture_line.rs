//! A message's pictures stand in one line, each in its own shape at one height, and a sideways drag
//! begun on one is the line's wherever the message is drawn. A picture turned to is brought into it.
use super::attachments::{
    begins, files_host, files_reply, kept_in, on_a_phone, picture_at, png, stat,
};
use super::*;
use files_trait::BlobId;
use view::methods::HostWidget;
use view::testing::drawn_px;
use view::wire::gpui::Overflow;
use view::wire::{Interactivity, Node, Pans, WidgetCommand};

const TALL: (u32, u32) = (1179, 2556);
const LINE: &str = "chat-message-m4-gallery";
const IN_THREAD: &str = "chat-message-m1-gallery-in-thread";

fn path(at: usize) -> String {
    format!("/chat/general/m4/{at}.png")
}

fn shaped(shapes: &'static [(u32, u32)]) -> impl Fn(&mut TestAppContext) {
    move |cx| {
        files_host(cx);
        cx.host().handle::<Ask<files_trait::Asked>>(move |query| {
            let which = |asked: &str| (0..u8::MAX).find(|at| path((*at).into()) == asked);
            let which = move |asked: &str| which(asked).expect("a picture of the line");
            Ok(match query {
                files_trait::Query::Stat { path: asked, .. } => {
                    let object = [which(&asked); 32];
                    stat(asked, object)
                }
                files_trait::Query::Begins { path: asked, .. } => {
                    let (width, height) = shapes[usize::from(which(&asked))];
                    begins(png(width, height))
                }
                files_trait::Query::Held { file, .. } => {
                    let BlobId::Sha256(object) = file else {
                        panic!("unexpected object: {file:?}");
                    };
                    files_trait::Reply::Held(Some(kept_in(object)))
                }
                query => files_reply(query),
            })
        });
    }
}

fn pictures(count: usize) -> Vec<conversations::Block> {
    (0..count)
        .map(|at| conversations::Block::Attachment(picture_at(path(at))))
        .collect()
}

fn opened_on(shapes: &'static [(u32, u32)]) -> (TestAppContext, Entity<Conversation>) {
    let talk = Talk::new();
    talk.rows.borrow_mut().push(MsgRow {
        blocks: pictures(shapes.len()),
        ..row(4, 8, "")
    });
    let (cx, view, _) = open_on(talk, shaped(shapes));
    (cx, view)
}

fn scrolls_sideways(cx: &TestAppContext, node: &Node) -> bool {
    let style = node.style().map(|style| &cx.styles()[style]);
    style.is_some_and(|style| style.overflow.x == Some(Overflow::Scroll))
}

fn takes_a_drag_to_the_left(cx: &TestAppContext, node: &Node) -> bool {
    let pans = |on: &Interactivity| on.pans == Some(Pans::Left);
    scrolls_sideways(cx, node) || node.interactivity().is_some_and(pans)
}

fn ways_to<'a>(
    node: &'a Node,
    key: &str,
    above: &mut Vec<&'a Node>,
    ways: &mut Vec<Vec<&'a Node>>,
) {
    above.push(node);
    if node.key() == Some(key) {
        ways.push(above.clone());
    }
    for child in node.children() {
        ways_to(child, key, above, ways);
    }
    above.pop();
}

fn innermost_moved_from(cx: &TestAppContext, key: &str) -> Vec<Option<String>> {
    let mut ways = Vec::new();
    ways_to(cx.root(), key, &mut Vec::new(), &mut ways);
    (ways.iter())
        .map(|way| {
            let mut inside_out = way.iter().rev();
            let takes = inside_out.find(|node| takes_a_drag_to_the_left(cx, node))?;
            takes.key().map(str::to_owned)
        })
        .collect()
}

pub(super) fn lines_moved(cx: &TestAppContext) -> Vec<(String, f32)> {
    let sent = cx.host().requests::<HostWidget>();
    (sent.iter())
        .filter_map(|command| match command {
            WidgetCommand::ScrollTo { target, x, .. } => {
                let view::wire::ElementIdWire::Name(line) = target.last()? else {
                    return None;
                };
                Some((line.to_string(), (x * 100.).round() / 100.))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn a_drag_begun_on_a_picture_moves_its_line_in_a_room_and_in_a_thread() {
    let (mut cx, _) = opened_on(&[TALL; 3]);
    on_a_phone(&mut cx);
    for at in 0..3 {
        let on = format!("{LINE}/{at}");
        assert_eq!(
            innermost_moved_from(&cx, &on),
            [Some(LINE.to_owned())],
            "{on}"
        );
    }

    let talk = Talk::new();
    talk.rows.borrow_mut()[0].blocks = pictures(3);
    let (cx, _, _) = super::back::thread_frame(talk, shaped(&[TALL; 3]));
    let moved = innermost_moved_from(&cx, "chat-message-m1-gallery/2");
    assert_eq!(moved, [Some(IN_THREAD.to_owned())]);
}

#[test]
fn pictures_of_one_line_are_as_high_and_each_as_wide_as_its_shape_within_its_bounds() {
    let (cx, _) = opened_on(&[TALL, (1600, 1200), (3000, 1000), (100, 900)]);
    let sizes: Vec<_> = (0..4)
        .map(|at| {
            let size = &cx.style(&format!("{LINE}/{at}")).size;
            (drawn_px(size.width), drawn_px(size.height))
        })
        .collect();
    let as_wide = [83.03, 240., 240., 60.].map(|wide| (Some(wide), Some(180.)));
    assert_eq!(sizes, as_wide);
}

#[test]
fn a_picture_turned_to_in_the_open_gallery_is_brought_into_its_line() {
    let (mut cx, _) = opened_on(&[TALL; 3]);
    cx.simulate_click(&format!("{LINE}/0"));
    cx.run_until_parked();
    assert!(
        lines_moved(&cx).is_empty(),
        "a picture opened leaves its line"
    );
    cx.simulate_click("gallery/next");
    cx.run_until_parked();
    assert_eq!(lines_moved(&cx), [(LINE.to_owned(), 87.03)]);
    cx.simulate_click("gallery/next");
    cx.run_until_parked();
    assert_eq!(lines_moved(&cx)[1..], [(LINE.to_owned(), 174.06)]);
}

#[test]
fn the_arrow_keys_reach_every_picture_of_a_line_that_is_one_tab_stop() {
    let (mut cx, _) = opened_on(&[TALL; 3]);
    let tile = |at: usize| format!("{LINE}/{at}");
    let stops = |at| cx.interactivity(&tile(at)).tab_stop;
    assert_eq!(
        [stops(0), stops(1), stops(2)],
        [Some(true), Some(false), Some(false)]
    );
    cx.simulate_focus(&tile(0));
    let presses = [
        ("left", 0),
        ("right", 1),
        ("right", 2),
        ("right", 2),
        ("left", 1),
    ];
    let mut at = 0;
    for (key, to) in presses {
        cx.simulate_key_down(&tile(at), key);
        cx.run_until_parked();
        assert_eq!(
            cx.focused().and_then(Node::key),
            Some(tile(to).as_str()),
            "{key}"
        );
        at = to;
    }
    let brought = [87.03, 174.06, 87.03].map(|to| (LINE.to_owned(), to));
    assert_eq!(lines_moved(&cx), brought);
}
