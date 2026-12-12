//! Another resource's conversation opened at one of its parts through the host route: chat's pane
//! names it by its resource's title and goes back from it.
use super::*;

const IN_CHAT: &str = "at/@ducktape-industries/pages/page/7/block:5/0";

fn opened_by(route: &str, touch: bool) -> (TestAppContext, Entity<Chat>) {
    let size = match touch {
        true => (390., 844.),
        false => (1280., 800.),
    };
    opened_with(route, touch, size, |cx| threaded(cx, 3, |_| None))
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

fn labels_asked(cx: &TestAppContext) -> Vec<conversations::Resource> {
    cx.host()
        .requests::<Ask<::conversations::Conversations>>()
        .into_iter()
        .filter_map(|query| match query {
            conversations::Query::Label { resource } => Some(resource),
            _ => None,
        })
        .collect()
}

fn back_to(cx: &TestAppContext, touch: bool) -> Option<String> {
    let key = match touch {
        true => "chat-room-page-back",
        false => "chat-room-back",
    };
    cx.find(key)?;
    let to = cx.interactivity(key).aria.description.as_ref();
    to.map(|to| to.to_string())
}

#[test]
fn a_part_opened_by_its_chat_link_fills_chat_s_pane_under_its_resource_s_title_and_back() {
    for touch in [false, true] {
        let (cx, view) = opened_by(IN_CHAT, touch);
        let page = conversations::Resource::new("ducktape-industries/pages", "page", "7");
        assert_eq!(
            labels_asked(&cx),
            vec![page],
            "its title is asked once, of its resource"
        );
        assert!(cx.has_text("Page 7"), "{:?}", cx.texts());
        match touch {
            true => assert!(cx.find("chat-room-page-back").is_some()),
            false => assert!(cx.find("chat-room-back").is_some()),
        }
        assert_eq!(
            back_to(&cx, touch),
            None,
            "with no trail Back is the arrow alone, to the list"
        );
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
fn back_from_a_room_names_the_part_it_left_by_its_resource_s_title() {
    for touch in [false, true] {
        let (mut cx, view) = opened_by(IN_CHAT, touch);
        cx.host()
            .stream::<view::methods::HostRoute>()
            .send("general/1".to_owned());
        cx.run_until_parked();
        let shown = view.read(|chat| chat.room.as_ref().map(|room| room.id.clone()));
        assert_eq!(shown.as_deref(), Some("general"));
        assert_eq!(back_to(&cx, touch).as_deref(), Some("Page 7"));
    }
}

struct PagesProgram;
impl program::Program for PagesProgram {
    const NAME: &'static str = "ducktape-industries/pages";
    type Op = ();
    type Query = ();
    type Reply = ();

    fn execute(_: &program::ExecCtx, _: Self::Op) -> Result<(), program::Error> {
        unreachable!()
    }

    fn query(_: &program::QueryCtx, _: Self::Query) -> Result<Self::Reply, program::Error> {
        unreachable!()
    }
}

#[test]
fn a_block_of_the_resource_s_program_shows_its_new_title_in_chat_s_pane() {
    let (mut cx, _view) = opened_by(IN_CHAT, false);
    assert!(cx.has_text("Page 7"), "{:?}", cx.texts());
    let asked = labels_asked(&cx).len();
    cx.host()
        .handle::<Ask<::conversations::Conversations>>(|query| match query {
            conversations::Query::Label { resource } => {
                Ok(conversations::Reply::Label(Some(conversations::Label {
                    title: "Renamed page".into(),
                    path: vec![resource.id],
                })))
            }
            query => panic!("only the title is read again: {query:?}"),
        });
    let change = view::methods::Change {
        height: 9,
        keys: vec![b"page/7".to_vec()],
    };
    (cx.host().stream::<view::methods::Changes<PagesProgram>>()).send(Some(change));
    cx.run_until_parked();
    assert_eq!(
        labels_asked(&cx).len(),
        asked + 1,
        "its title is read again, once"
    );
    assert!(cx.has_text("Renamed page"), "{:?}", cx.texts());
}

#[test]
fn a_block_of_conversations_that_touches_no_hook_reads_no_title_again_in_chat_s_pane() {
    let (mut cx, _view) = opened_by(IN_CHAT, false);
    let asked = labels_asked(&cx).len();
    let change = view::methods::Change {
        height: 9,
        keys: vec![b"unrelated".to_vec()],
    };
    let conversations = cx
        .host()
        .stream::<view::methods::Changes<::conversations::Conversations>>();
    conversations.send(Some(change));
    cx.run_until_parked();
    assert_eq!(labels_asked(&cx).len(), asked);
}
