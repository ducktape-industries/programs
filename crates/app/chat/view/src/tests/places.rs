//! Another resource's conversation opened at one of its parts through the host route: chat's pane
//! names it by its resource's title and goes back from it.
use super::*;

const IN_CHAT: &str = "at/@ducktape-industries/pages/page/7/block:5/0";

fn opened_by(route: &str, touch: bool) -> (TestAppContext, Entity<Chat>) {
    let size = match touch {
        true => (390., 844.),
        false => (1280., 800.),
    };
    opened_with(route, touch, size, |cx| general_alone(cx, 3))
}

fn opened_with(
    route: &str,
    touch: bool,
    (width, height): (f32, f32),
    host: impl FnOnce(&TestAppContext),
) -> (TestAppContext, Entity<Chat>) {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    host(&cx);
    let view = cx.open::<Chat>();
    cx.simulate_touch(touch);
    cx.simulate_resize(width, height);
    seat(&mut cx);
    cx.host()
        .stream::<view::methods::HostRoute>()
        .send(route.to_owned());
    cx.run_until_parked();
    (cx, view)
}

fn labels_asked(cx: &TestAppContext) -> Vec<(String, String)> {
    let asked = cx.host().requests::<Ask<resource_trait::Asked>>();
    let named = asked.into_iter().filter_map(|query| match query {
        resource_trait::Query::Describe {
            what: resource_trait::What::Object { kind, id, .. },
        } => Some((kind, id)),
        _ => None,
    });
    named.collect()
}

#[test]
fn a_part_opened_by_its_chat_link_fills_chat_s_pane_under_its_resource_s_title_and_back() {
    for touch in [false, true] {
        let (cx, view) = opened_by(IN_CHAT, touch);
        let page = ("page".to_owned(), "7".to_owned());
        assert_eq!(labels_asked(&cx), [page], "its title is asked once");
        assert!(cx.has_text("Page 7"), "{:?}", cx.texts());
        match touch {
            true => assert!(cx.find("chat-room-page-back").is_some()),
            false => assert!(
                cx.find("chat-room-back").is_none(),
                "under a pointer Back is the window's, drawn by the host"
            ),
        }
        assert!(
            !view.read(|chat| chat.fits_content()),
            "it fills chat's pane"
        );
        match touch {
            true => assert!(cx.find("chat-room-page").is_some()),
            false => assert!(cx.find("chat-room-header").is_some()),
        }
    }
}

#[test]
fn a_resource_titled_anew_shows_its_new_title_in_chat_s_pane() {
    let (mut cx, _view) = opened_by(IN_CHAT, false);
    assert!(cx.has_text("Page 7"), "{:?}", cx.texts());
    cx.host().handle::<Ask<resource_trait::Asked>>(|asked| {
        Ok(called(asked, |_| "Renamed page".to_owned()))
    });
    cx.host().landed();
    cx.run_until_parked();
    assert!(cx.has_text("Renamed page"), "{:?}", cx.texts());
}
