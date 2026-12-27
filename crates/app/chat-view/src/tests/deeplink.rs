//! Exact message landing and its visible focus through the host route.
use super::*;

fn boot(touch: bool) -> (TestAppContext, Entity<Chat>) {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    threaded(&cx, 300, |seq| (11..=200).contains(&seq).then_some(10));
    let view = cx.open::<Chat>();
    cx.simulate_touch(touch);
    if touch {
        cx.simulate_resize(390., 844.);
    } else {
        cx.simulate_resize(1280., 800.);
    }
    seat(&mut cx);
    (cx, view)
}

fn route(cx: &mut TestAppContext, seq: u64) {
    cx.host()
        .stream::<view::methods::HostRoute>()
        .send(format!("general/{seq}"));
    cx.run_until_parked();
}

fn background(cx: &TestAppContext, touch: bool, seq: u64) -> Option<view::Hsla> {
    let id = match touch {
        true => format!("chat-message-m{seq}-row"),
        false => format!("chat-message-m{seq}-card"),
    };
    let Some(wire::Node::Container(node)) = cx.find(&id) else {
        return None;
    };
    cx.styles()[node.style]
        .background
        .as_ref()
        .and_then(|fill| fill.color())
        .and_then(|color| color.as_solid())
}

#[test]
fn a_card_of_a_room_shows_its_newest_within_the_card_and_one_of_a_message_all_of_that() {
    use view::methods::{Framing, FramingGiven};
    let card_h = 281.;
    for touch in [false, true] {
        for (path, one_message) in [("general", false), ("general/150", true)] {
            let (mut cx, _view) = boot(touch);
            let given = view::Given {
                inline: true,
                ..view::Given::default()
            };
            cx.host().stream::<FramingGiven>().send(Framing {
                given: given.to_bytes(),
                ..Framing::default()
            });
            cx.simulate_resize(342., card_h);
            (cx.host().stream::<view::methods::HostRoute>()).send(path.to_owned());
            cx.run_until_parked();
            let wire::Node::Embed {
                flows, fits, link, ..
            } = cx.node("chat-room-frame")
            else {
                panic!("the room is no embed");
            };
            assert_eq!((*flows, *fits), (one_message, !one_message), "{link}");
            let tallest = view::testing::drawn_px(cx.style("chat-room-frame").max_size.height);
            assert_eq!(tallest, Some(card_h), "{link}");
            assert!(super::frame::given(&cx).inline);
            assert!(cx.find("chat-room-page").is_none(), "the card names it");
        }
    }
}

#[test]
fn export_deeplink_screens() {
    let Some(out) = ::view::testing::screens("CHAT_SCREEN_EXPORT", "chat/fixtures") else {
        return;
    };
    let mut listed = Vec::new();
    for touch in [false, true] {
        for theme in [view::Theme::light(), view::Theme::dark()] {
            let (mut cx, _) = boot(touch);
            cx.set_global(theme);
            answer_both(&cx.host(), |query| {
                Ok(match query {
                    Asked::Talk(conversations::Query::MessagesAroundAt { seq: 150, .. }) => {
                        Answer::Talk(conversations::Reply::Messages(vec![MsgRow {
                            thread: Some(10),
                            ..row(150, 7, "This is the linked message.")
                        }]))
                    }
                    Asked::Talk(conversations::Query::MessagesAroundAt { seq: 10, .. }) => {
                        Answer::Talk(conversations::Reply::Messages(vec![row(
                            10,
                            7,
                            "The thread root.",
                        )]))
                    }
                    Asked::Talk(conversations::Query::RepliesBetween { .. }) => {
                        Answer::Talk(conversations::Reply::Thread {
                            root: Some(row(10, 7, "The thread root.")),
                            replies: page(vec![MsgRow {
                                thread: Some(10),
                                ..row(150, 7, "This is the linked message.")
                            }]),
                        })
                    }
                    query => chat_reply(query),
                })
            });
            route(&mut cx, 150);
            assert_eq!(background(&cx, touch, 150), Some(theme.accent_soft));
            let shell = if touch { "phone" } else { "desktop" };
            let mode = if theme == view::Theme::light() {
                "light"
            } else {
                "dark"
            };
            let name = format!("deeplink-{shell}-{mode}");
            std::fs::write(
                out.join(format!("{name}.json")),
                serde_json::to_vec(&cx.whole_frame()).unwrap(),
            )
            .unwrap();
            let (width, height) = cx.viewport();
            listed.push(serde_json::json!({"name": name, "width": width as u32, "height": height as u32, "theme": mode}));
        }
    }
    std::fs::write(
        out.join("deeplink-manifest.json"),
        serde_json::to_vec(&listed).unwrap(),
    )
    .unwrap();
}
