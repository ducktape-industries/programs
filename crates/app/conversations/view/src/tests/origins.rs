//! The words after an agent's name say the place it wrote from as a person knows it, and never the
//! address its conversation is kept under, on a wide window and on a phone; and a press on them opens
//! that place.
use super::*;
use agents_trait::{Stood, Work, Wrote};
use view::methods::LinkPlace;
use view::testing::drawn_px;
use view::wire::gpui::{Display, FlexWrap};

const ROOM: &str = "ducktape-industries/chat room channel-18df5a416a71b5fa-1792250406982472";
const ROOMS_THREAD: &str =
    "ducktape-industries/chat room channel-18df5a416a71b5fa-1792250406982472\0message:12";
const TASK: &str = "ducktape-industries/task task 1952";
const BLOCK: &str = "ducktape-industries/pages page 1796724416\0block:5";
const TITLE: &str = "The build passes again";

fn written_from(place: &str) -> Work {
    let at = Address::of_root_key(place).expect("a place");
    Work {
        held_for: Some(Stood {
            is_a_room: at.resource.kind == ::chat::ROOM,
            at,
        }),
        wrote: vec![Wrote {
            message: "m2".into(),
            made: None,
        }],
        ..Work::of(8, 12)
    }
}

fn opened_under(place: &'static str, room: Option<&'static str>, phone: bool) -> TestAppContext {
    let talk = Talk::new();
    let answering = talk.clone();
    let (mut cx, _view, _) = open_on(talk, move |cx| {
        debug::with_agent(cx);
        agents_are_at(cx, move || Agents {
            works: vec![written_from(place)],
            ..Agents::default()
        });
        cx.host()
            .handle::<Ask<::conversations::Conversations>>(move |query| match query {
                conversations::Query::Label { resource } => {
                    let title = match resource.kind == ::chat::ROOM {
                        true => room,
                        false => Some(TITLE),
                    };
                    let named = title.map(|title| conversations::Label {
                        title: title.into(),
                        path: vec![resource.id],
                    });
                    Ok(conversations::Reply::Label(named))
                }
                query => Ok(answering.answer(query)),
            });
    });
    if phone {
        cx.simulate_touch(true);
        cx.simulate_resize(390., 640.);
        cx.run_until_parked();
    }
    assert!(cx.find("chat-message-m2-conversation").is_some());
    cx
}

#[test]
fn a_narrow_thread_shortens_the_task_title_before_cutting_into_agent_or_the_time() {
    let mut cx = opened_under(TASK, None, false);
    let row = "chat-message-m2-row";
    let wide = view::testing::laid::laid(cx.node(row), cx.styles(), 900.);
    frame::framed(&mut cx, None, false);
    let thread = crate::place::in_thread(&place(), Some(2));
    cx.simulate_resize(330., 860.);
    cx.host()
        .stream::<HostRoute>()
        .send(conversations::link::path(&thread, None).join("/"));
    cx.run_until_parked();
    assert!(cx.find("chat-message-rows").is_none());
    assert!(cx.has_text("· task 1952 The build passes again"));
    let narrow = view::testing::laid::laid(cx.node(row), cx.styles(), 330.);
    let widths = |part: &str| {
        let id = format!("chat-message-m2-{part}");
        [&wide, &narrow].map(|layout| layout.place(&id).expect(part).width())
    };
    for part in ["author", "time"] {
        let [whole, shown] = widths(part);
        assert_eq!(shown, whole, "{part}");
    }
    let [title, shortened] = widths("conversation-cell");
    assert!(shortened < title);
    let [managed, agent] = widths("badge");
    assert!(managed > agent);
    assert_eq!(agent, 56.);
    assert!(narrow.place("chat-message-m2-time").unwrap().right <= 330.);
}

#[test]
fn on_a_phone_an_agents_line_is_one_and_its_badge_then_its_place_give_way_to_its_name() {
    let mut cx = opened_under(TASK, None, true);
    let part = |cx: &TestAppContext, part: &str| {
        let style = cx.style(&format!("chat-message-m2-{part}"));
        style.clone()
    };
    assert_eq!(part(&cx, "header").flex_wrap, None);
    let cut = ["author", "conversation", "badge"].map(|name| part(&cx, name));
    let yields = cut.each_ref().map(|part| part.flex_shrink);
    assert!(yields[0] < yields[1] && yields[1] < yields[2], "{yields:?}");
    for part in &cut {
        assert!(part.text.text_overflow.is_some(), "it ends in an ellipsis");
        assert_ne!(
            part.display,
            Some(Display::Flex),
            "words are cut in a block"
        );
    }
    assert!(drawn_px(cut[2].min_size.width) > Some(0.), "Agent is read");
    assert_eq!(part(&cx, "time").min_size.width, None, "as wide as it is");

    cx.simulate_resize(125., 270.);
    cx.run_until_parked();
    let told = part(&cx, "under-the-name");
    assert_eq!(told.flex_wrap, Some(FlexWrap::Wrap), "nothing is cut");
}

#[test]
fn an_agents_name_is_followed_by_its_place_as_a_person_knows_it() {
    let payments = Some("payments");
    for (place, room, words) in [
        (TASK, None, "· task 1952 The build passes again"),
        (BLOCK, None, "· page The build passes again"),
        (ROOM, payments, "· payments"),
        (ROOMS_THREAD, payments, "· payments thread"),
        (ROOM, None, "· a room"),
    ] {
        for phone in [false, true] {
            let texts = opened_under(place, room, phone).texts();
            assert!(texts.iter().any(|text| text == words), "{words}: {texts:?}");
            for address in ["ducktape-industries/", "channel-18df", "1796724416"] {
                let kept_out = texts.iter().all(|text| !text.contains(address));
                assert!(kept_out, "{address}: {texts:?}");
            }
        }
    }
}

#[test]
fn a_press_on_an_agents_place_opens_it_by_hand_and_by_the_keys() {
    let link = |program, path: &[&str]| {
        ducklink::mint(&session().chain_id, program, path).expect("a link")
    };
    let task = link("ducktape-industries/task", &["1952"]);
    let thread = link(
        ::chat::PROGRAM,
        &["channel-18df5a416a71b5fa-1792250406982472", "12"],
    );
    for (place, opens) in [(TASK, &task), (ROOMS_THREAD, &thread)] {
        for phone in [false, true] {
            let mut cx = opened_under(place, Some("payments"), phone);
            cx.simulate_click("chat-message-m2-conversation");
            cx.run_until_parked();
            let opened = cx.host().visited(LinkPlace::Here);
            assert_eq!(
                opened,
                std::slice::from_ref(opens),
                "{place} phone: {phone}"
            );
        }
    }
    let mut cx = opened_under(TASK, None, false);
    let key = |cx: &mut TestAppContext, key: &str| {
        cx.simulate_key_down("chat-message-list", key);
        cx.run_until_parked();
    };
    cx.simulate_focus("chat-message-list");
    key(&mut cx, "up");
    key(&mut cx, "right");
    key(&mut cx, "right");
    key(&mut cx, "enter");
    assert_eq!(cx.host().visited(LinkPlace::Here), [task]);
}
