//! A sidebar room's menu, from a right press, the keys and assistive tech.
use super::*;
use view::methods::ClipboardWrite;

pub(super) fn right_press(cx: &mut TestAppContext, key: &str) {
    let event = view::MouseDownEvent {
        button: view::MouseButton::Right,
        position: view::Point {
            x: view::px(240.),
            y: view::px(180.),
        },
        modifiers: Default::default(),
        click_count: 1,
        first_mouse: false,
    };
    cx.simulate_mouse_down(key, event);
    cx.run_until_parked();
}

fn focused(cx: &TestAppContext) -> Option<&str> {
    cx.focused().and_then(wire::Node::key)
}

#[test]
fn a_rooms_refused_link_says_so_over_the_rooms_until_a_copy_works() {
    let (mut cx, view) = opened();
    home(&mut cx, &view);
    let copy = |cx: &mut TestAppContext| {
        right_press(cx, "chat-sidebar-channel-general");
        cx.simulate_click("chat-room-menu/copy-link");
        cx.run_until_parked();
    };
    let why = "The clipboard is locked.";
    cx.host().refuse::<ClipboardWrite>("host_fault", why);
    copy(&mut cx);
    assert!(cx.lies_over_content("chat-room-notice"));
    assert!(cx.has_text(why), "{:?}", cx.texts());
    assert!(cx.answers().is_empty());
    cx.host().handle::<ClipboardWrite>(|_| Ok(()));
    copy(&mut cx);
    assert!(cx.find("chat-room-notice").is_none(), "{:?}", cx.texts());
    assert_eq!(cx.answers(), [(1, words::LINK_COPIED.said())]);
}

#[test]
fn a_room_is_lit_while_its_menu_is_open() {
    const ROOM: &str = "chat-sidebar-dm-8";
    let (mut cx, view) = opened();
    home(&mut cx, &view);
    cx.host().handle::<ClipboardWrite>(|_| Ok(()));
    let ground = |cx: &TestAppContext| {
        let fill = cx.style(ROOM).background.as_ref()?;
        fill.color()?.as_solid()
    };
    let theme = view::Theme::light();
    assert_eq!(ground(&cx), Some(theme.sidebar));
    right_press(&mut cx, ROOM);
    assert_eq!(ground(&cx), Some(theme.sidebar_raised));
    cx.simulate_click("chat-room-menu/copy-link");
    cx.run_until_parked();
    assert_eq!(ground(&cx), Some(theme.sidebar));
}

#[test]
fn a_right_press_on_a_room_offers_it_its_link_and_its_details() {
    let (mut cx, view) = opened();
    home(&mut cx, &view);
    cx.host().handle::<ClipboardWrite>(|_| Ok(()));
    right_press(&mut cx, "chat-sidebar-channel-general");
    assert_eq!(
        cx.interactivity("chat-room-menu").role,
        Some(view::Role::Menu)
    );
    assert_eq!(focused(&cx), Some("chat-room-menu"));
    for slug in ["open", "copy-link", "details"] {
        let id = format!("chat-room-menu/{slug}");
        assert_eq!(
            cx.interactivity(&id).role,
            Some(view::Role::MenuItem),
            "{id}"
        );
    }
    cx.simulate_click("chat-room-menu/copy-link");
    cx.run_until_parked();
    let chain = view.read(|chat| chat.session.chain_id.clone());
    let link = crate::links::channel_link(&chain, "general", None);
    assert!(link.is_some());
    assert_eq!(cx.host().requests::<ClipboardWrite>().last(), link.as_ref());
    assert_eq!(cx.answers(), [(1, words::LINK_COPIED.said())]);
    view.read(|chat| assert!(chat.room_menu.is_none()));
    assert_eq!(focused(&cx), Some("chat-sidebar-rooms-list"));

    home(&mut cx, &view);
    right_press(&mut cx, "chat-sidebar-channel-general");
    cx.simulate_click("chat-room-menu/details");
    cx.run_until_parked();
    view.read(|chat| {
        assert_eq!(
            chat.room.as_ref().map(|room| room.id.as_str()),
            Some("general")
        );
        assert!(chat.details.is_some(), "the details open beside the room");
    });

    home(&mut cx, &view);
    right_press(&mut cx, "chat-sidebar-channel-general");
    cx.simulate_click("chat-room-menu/open");
    cx.run_until_parked();
    view.read(|chat| {
        assert_eq!(
            chat.room.as_ref().map(|room| room.id.as_str()),
            Some("general")
        );
        assert!(chat.room_menu.is_none());
    });
}

#[test]
fn the_keys_open_the_active_rooms_menu_under_its_row() {
    let (mut cx, view) = opened();
    home(&mut cx, &view);
    cx.simulate_focus("chat-sidebar-rooms-list");
    cx.simulate_key_down("chat-sidebar-rooms-list", "shift-f10");
    let waiting = |view: &Entity<Chat>| {
        view.read(|chat| {
            chat.room_menu
                .as_ref()
                .map(|menu| (menu.room.clone(), menu.at))
        })
    };
    assert_eq!(waiting(&view), Some(("general".to_owned(), None)));
    assert!(
        cx.find("chat-room-menu").is_none(),
        "not before the row says where"
    );
    cx.simulate_bounds("chat-room-menu-anchor", (8., 120.), (220., 32.));
    let under = view::Point {
        x: view::px(8.),
        y: view::px(152.),
    };
    assert_eq!(waiting(&view), Some(("general".to_owned(), Some(under))));
    assert_eq!(focused(&cx), Some("chat-room-menu"));
    cx.simulate_dismiss("chat-room-menu-overlay");
    assert_eq!(waiting(&view), None);
    assert_eq!(focused(&cx), Some("chat-sidebar-rooms-list"));

    cx.simulate_a11y_action(
        "chat-sidebar-channel-general",
        view::accesskit::Action::ShowContextMenu,
        None,
    );
    cx.run_until_parked();
    assert_eq!(waiting(&view), Some(("general".to_owned(), None)));
}
