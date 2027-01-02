//! Entering a room, observing another pane's read and displaying past activity are separate events.
use super::*;
use view::methods::{
    HostMethods, Hosted, Method, PartRead, StartReadDisplay, StoreGet, StoreSet, TellShown,
    WatchReadParts, WatchReadPlaces,
};

pub(super) fn earlier_host(cx: &mut TestAppContext) {
    cx.host().handle::<HostMethods>(|()| {
        Ok(Hosted {
            level: view::wire::WIRE_LEVEL,
            kinds: view::methods::ALL
                .iter()
                .copied()
                .filter(|kind| *kind != WatchReadParts::KIND && *kind != StartReadDisplay::KIND)
                .map(str::to_owned)
                .collect(),
        })
    });
}

#[test]
fn the_open_room_alone_is_followed_and_its_divider_stays_where_it_was_entered() {
    let (mut cx, view) = opened();
    let general = "@ducktape-industries/chat/room/general";
    let followed = cx.host().requests::<WatchReadParts>();
    let followed: Vec<_> = followed.iter().flatten().collect();
    assert_eq!(followed.len(), 1, "of all the rooms listed: {followed:?}");
    assert_eq!(followed[0].conversation, general);
    assert_eq!(followed[0].thread, None);
    assert!(cx.host().requests::<WatchReadPlaces>().is_empty());
    assert!(view.read(|chat| chat.reads.entering));
    let read = |cx: &mut TestAppContext, read_to| {
        let read = PartRead {
            read_to,
            display_after: Some(1),
            ..PartRead::default()
        };
        cx.host().stream::<WatchReadParts>().send(vec![read]);
        cx.run_until_parked();
    };
    read(&mut cx, None);
    assert_eq!(super::frame::given(&cx).entry, Some(1));
    read(&mut cx, Some(3));
    assert_eq!(super::frame::given(&cx).entry, Some(1));
    home(&mut cx, &view);
    cx.simulate_click("chat-sidebar-channel-general");
    cx.run_until_parked();
    read(&mut cx, Some(3));
    assert_eq!(super::frame::given(&cx).entry, Some(3));
    assert!(cx.host().requests::<StartReadDisplay>().is_empty());
    assert!(cx.host().requests::<TellShown>().is_empty());
    let gets = cx.host().requests::<StoreGet>();
    let sets = cx.host().requests::<StoreSet>();
    let mut kept = gets.iter().chain(sets.iter().map(|(key, _)| key));
    assert!(kept.all(|key| !["reads/0102", "read-places/0102"].contains(&key.as_str())));
}
