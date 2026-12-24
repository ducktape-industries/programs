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
fn the_first_room_list_does_not_acknowledge_anything_or_choose_an_entry_for_another_window() {
    let (mut cx, view) = opened();
    let requests = cx.host().requests::<WatchReadParts>();
    let parts = requests.last().unwrap();
    let general = parts
        .iter()
        .position(|key| {
            key.conversation == "@ducktape-industries/chat/room/general" && key.thread.is_none()
        })
        .unwrap();
    let starts = cx.host().requests::<StartReadDisplay>();
    let listed = starts
        .iter()
        .flatten()
        .filter(|start| start.conversation == "@ducktape-industries/chat/room/general")
        .collect::<Vec<_>>();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].display_after, 3);
    assert!(cx.host().requests::<WatchReadPlaces>().is_empty());
    assert!(view.read(|chat| chat.reads.entering));
    let feed = cx.host().stream::<WatchReadParts>();
    let mut snapshot = vec![PartRead::default(); parts.len()];
    snapshot[general].display_after = Some(1);
    feed.send(snapshot.clone());
    cx.run_until_parked();
    assert_eq!(super::frame::given(&cx).entry, Some(1));
    snapshot[general].read_to = Some(3);
    feed.send(snapshot);
    cx.run_until_parked();
    assert_eq!(super::frame::given(&cx).entry, Some(1));
    home(&mut cx, &view);
    cx.simulate_click("chat-sidebar-channel-general");
    cx.run_until_parked();
    assert_eq!(super::frame::given(&cx).entry, Some(3));
    assert_eq!(cx.host().requests::<StartReadDisplay>(), starts);
    assert!(cx.host().requests::<TellShown>().is_empty());
    let gets = cx.host().requests::<StoreGet>();
    let sets = cx.host().requests::<StoreSet>();
    assert!(gets.iter().all(|key| !key.starts_with("read-seen/")));
    assert!(sets.iter().all(|(key, _)| !key.starts_with("read-seen/")));
}

fn refusing_heads(cx: &TestAppContext, general: &'static str) {
    answer_both(&cx.host(), move |query| match query {
        Asked::Talk(conversations::Query::Heads { .. }) => {
            Err(view::host::Error::new("refused", "not now"))
        }
        Asked::Chat(Query::Rooms { .. }) => {
            let mut rooms = rooms_of(chat_reply(query));
            rooms[0].channel.name = general.into();
            Ok(Answer::Rooms(page(rooms)))
        }
        query => Ok(chat_reply(query)),
    });
}

#[test]
fn heads_a_node_refused_are_asked_for_again_as_the_list_lands_and_by_nothing_else() {
    let (mut cx, view) = opened_with(|cx| refusing_heads(cx, "General"));
    let asked = |cx: &TestAppContext| {
        let asked = cx.host().requests::<Ask<::conversations::Conversations>>();
        let heads =
            |query: &&conversations::Query| matches!(query, conversations::Query::Heads { .. });
        asked.iter().filter(heads).count()
    };
    let before = asked(&cx);
    cx.update(&view, |_, _, cx| cx.notify());
    cx.run_until_parked();
    assert_eq!(asked(&cx), before);
    refusing_heads(&cx, "Everyone");
    cx.host().stand::<::chat::Chat>().moved();
    cx.run_until_parked();
    assert_eq!(asked(&cx), before + 1);
}

#[test]
fn late_device_positions_land_before_the_first_origin_without_moving_that_origin() {
    let (mut cx, _view) = opened_with(|cx| cx.host().never::<StoreGet>());
    answer_both(&cx.host(), |query| {
        Ok(match query {
            Asked::Chat(Query::Rooms { .. }) => {
                Answer::Rooms(page(vec![channel("general", "General", 7)]))
            }
            query => chat_reply(query),
        })
    });
    cx.host().stand::<::chat::Chat>().moved();
    cx.run_until_parked();
    assert!(cx.host().requests::<StartReadDisplay>().is_empty());
    cx.host().handle::<StoreGet>(|key| {
        let old = std::collections::BTreeMap::from([("general".to_owned(), 1u64)]);
        Ok((key == "reads/0102").then(|| view::methods::encode(&old)))
    });
    cx.host().answer_held::<StoreGet>();
    cx.run_until_parked();
    let shown = cx.host().requests::<TellShown>();
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].since, 1);
    let starts = cx.host().requests::<StartReadDisplay>();
    assert_eq!(starts.len(), 1);
    assert_eq!(starts[0].len(), 1);
    assert_eq!(starts[0][0].display_after, 3);
}

#[test]
fn a_disconnected_session_cannot_carry_reads_into_the_next_one() {
    let (mut cx, _view) = opened_with(|cx| cx.host().never::<StoreGet>());
    cx.host().stream::<HostSession>().send(Session::default());
    cx.run_until_parked();
    cx.host().handle::<StoreGet>(|key| {
        let old = std::collections::BTreeMap::from([("general".to_owned(), 1u64)]);
        Ok((key == "reads/0102").then(|| view::methods::encode(&old)))
    });
    cx.host().answer_held::<StoreGet>();
    cx.run_until_parked();
    assert!(cx.host().requests::<TellShown>().is_empty());
    assert!(cx.host().requests::<StartReadDisplay>().is_empty());
    assert!(
        cx.host()
            .requests::<StoreSet>()
            .iter()
            .all(|(key, _)| key != "reads/0102")
    );
}
