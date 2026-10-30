//! Follow up's Unread: the timelines and threads holding a message meant for the reader, asked by
//! the device's read positions, opened from the sidebar or the phone's rooms; each place opens on
//! its first unread or is read.
use super::*;

fn heads(room: &str) -> u64 {
    match room {
        "dm-7-8" => 2,
        "general" => 5,
        _ => 0,
    }
}

fn row_in(room: &str, seq: u64, author: u64, text: &str) -> MsgRow {
    MsgRow {
        channel_id: room.into(),
        thread: (room == "general").then_some(1),
        ..row(seq, author, text)
    }
}

fn places_of(room: &str, position: &chat::ReadPosition) -> Vec<chat::UnreadPlace> {
    let dm_unread = position.cursor(None) < 2;
    let thread_unread = position.cursor(Some(1)) < 5;
    match room {
        "dm-7-8" if dm_unread => vec![chat::UnreadPlace {
            channel_id: room.into(),
            thread: None,
            root: None,
            unread: 1,
            meant: 1,
            first: 2,
            newest: 2,
            rows: vec![row_in(room, 2, 8, "Can you look at the unreads mock?")],
        }],
        "general" if thread_unread => vec![chat::UnreadPlace {
            channel_id: room.into(),
            thread: Some(1),
            root: Some(row(1, 7, "hello")),
            unread: 3,
            meant: 0,
            first: 3,
            newest: 1,
            rows: vec![
                row_in(room, 4, 10, "I can take the phone pass after lunch."),
                row_in(room, 5, 8, "Thanks, I'll check it against the sizes."),
            ],
        }],
        _ => Vec::new(),
    }
}

fn answering(cx: &TestAppContext) {
    cx.host().handle::<Ask<::chat::Chat>>(rooms_alone(|query| {
        Ok(match query {
            Query::ReadCounts { rooms, .. } => Reply::ReadCounts(
                (rooms.into_iter())
                    .map(|(room, position)| {
                        let places = places_of(&room, &position);
                        chat::ReadCount {
                            to: heads(&room),
                            unread: places.iter().map(|place| place.unread).sum(),
                            meant: places.iter().map(|place| place.meant).sum(),
                            channel_id: room,
                        }
                    })
                    .collect(),
            ),
            Query::ForMe { rooms, rows, .. } => Reply::ForMe(page(
                (rooms.iter())
                    .flat_map(|(room, position)| places_of(room, position))
                    .filter(|place| place.meant > 0)
                    .map(|mut place| {
                        let skipped = place.rows.len().saturating_sub(rows as usize);
                        place.rows.drain(..skipped);
                        place
                    })
                    .collect(),
            )),
            query => chat_reply(query),
        })
    }));
}

fn unread() -> (TestAppContext, Entity<Chat>) {
    let (mut cx, view) = opened();
    answering(&cx);
    cx.update(&view, |chat, _, cx| {
        cx.notify();
        chat.channels_landed(
            vec![
                channel("general", "General", heads("general")),
                channel("dm-7-8", "dm", heads("dm-7-8")),
            ],
            cx,
        );
    });
    cx.run_until_parked();
    (cx, view)
}

fn asked(cx: &TestAppContext) -> Vec<(Vec<String>, u32)> {
    let asks = cx.host().requests::<Ask<::chat::Chat>>().into_iter();
    let unreads = asks.filter_map(|query| match query {
        Query::ForMe { rooms, rows, .. } => {
            Some((rooms.into_iter().map(|(room, _)| room).collect(), rows))
        }
        _ => None,
    });
    unreads.collect()
}

pub(super) fn export(cx: &mut TestAppContext, name: &str) {
    let Some(out) = ::view::testing::screens("CHAT_SCREEN_EXPORT", "chat/fixtures") else {
        return;
    };
    for (theme, look) in [
        (view::Theme::dark(), "dark"),
        (view::Theme::light(), "light"),
    ] {
        cx.set_global(theme);
        cx.run_until_parked();
        std::fs::write(
            out.join(format!("{name}-{look}.json")),
            serde_json::to_vec(&cx.whole_frame()).unwrap(),
        )
        .unwrap();
    }
}

#[test]
fn the_sidebars_unreads_lists_each_unread_place_and_reads_what_is_marked() {
    let (mut cx, view) = unread();
    assert!(cx.find("chat-sidebar-unreads").is_some());
    assert!(cx.has_text("Follow up"));
    assert!(asked(&cx).is_empty(), "the list is asked once it opens");
    cx.simulate_click("chat-sidebar-unreads");
    cx.run_until_parked();
    view.read(|chat| assert!(chat.room.is_none()));
    let asks = asked(&cx);
    assert_eq!(asks.len(), 1);
    assert!(asks[0].0.contains(&"dm-7-8".to_string()));
    assert_eq!(asks[0].1, 3);
    assert!(cx.find("chat-unreads-dm-7-8").is_some());
    assert!(cx.has_text("Can you look at the unreads mock?"));
    export(&mut cx, "unreads-desktop");
    cx.simulate_click("chat-unreads-dm-7-8-read");
    cx.run_until_parked();
    view.read(|chat| assert_eq!(chat.reads.places.positions["dm-7-8"].cursor(None), 2));
    assert!(cx.find("chat-unreads-dm-7-8").is_none());
    view.read(|chat| assert!(chat.unreads.shown));
    cx.simulate_click("chat-unreads-mark-all");
    cx.run_until_parked();
    assert!(cx.has_text("All caught up"));
    assert!(
        cx.find("chat-sidebar-unreads").is_none(),
        "with nothing unread the row goes"
    );
}

#[test]
fn unread_lists_only_the_places_meant_for_the_reader() {
    let (mut cx, _view) = unread();
    cx.simulate_click("chat-sidebar-unreads");
    cx.run_until_parked();
    assert!(cx.find("chat-unreads-dm-7-8").is_some());
    assert!(
        cx.find("chat-unreads-general-1").is_none(),
        "a thread with nothing meant for the reader"
    );
    assert!(cx.find("chat-unreads-filter").is_none(), "no All to pick");
    assert!(cx.has_text("1 for you"));
}

#[test]
fn a_phone_opens_a_place_on_its_first_unread_and_back_returns_to_unreads() {
    let (mut cx, view) = unread();
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.update(&view, |chat, _, cx| {
        chat.back();
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.find("chat-rooms-unreads").is_some());
    export(&mut cx, "unreads-phone-rooms");
    cx.simulate_click("chat-rooms-unreads");
    cx.run_until_parked();
    view.read(|chat| assert_eq!(*chat.pages().top(), Page::Unreads));
    assert_eq!(asked(&cx).last().map(|asked| asked.1), Some(2));
    export(&mut cx, "unreads-phone");
    cx.simulate_click("chat-unreads-dm-7-8-open");
    cx.run_until_parked();
    view.read(|chat| {
        assert_eq!(
            chat.room.as_ref().map(|room| room.id.as_str()),
            Some("dm-7-8")
        );
        assert_eq!(*chat.pages().top(), Page::Room);
    });
    cx.update(&view, |chat, _, cx| {
        chat.back();
        cx.notify();
    });
    cx.run_until_parked();
    view.read(|chat| {
        assert_eq!(*chat.pages().top(), Page::Unreads);
        assert_eq!(chat.reads.places.positions["dm-7-8"].cursor(None), 2);
    });
    assert!(
        cx.find("chat-unreads-dm-7-8").is_none(),
        "the place opened at its tail was read"
    );
}

fn paged(cx: &TestAppContext) {
    cx.host().handle::<Ask<::chat::Chat>>(rooms_alone(|query| {
        Ok(match query {
            Query::ReadCounts { rooms, .. } => Reply::ReadCounts(
                (rooms.into_iter())
                    .map(|(room, _)| chat::ReadCount {
                        to: heads(&room),
                        unread: 1,
                        meant: 1,
                        channel_id: room,
                    })
                    .collect(),
            ),
            Query::ForMe { page, .. } => {
                let thread = |unread, first, rows| chat::UnreadPlace {
                    channel_id: "general".into(),
                    thread: Some(1),
                    root: Some(row(1, 7, "hello")),
                    unread,
                    meant: unread,
                    first,
                    newest: first,
                    rows,
                };
                let (items, next) = match page.after {
                    None => {
                        let rows = vec![
                            row_in("general", 4, 10, "I can take the phone pass after lunch."),
                            row_in("general", 5, 8, "Thanks, I'll check it against the sizes."),
                        ];
                        (vec![thread(2, 4, rows)], Some(vec![7]))
                    }
                    Some(_) => {
                        let older = vec![row_in("general", 3, 7, "An older reply.")];
                        let mut dm = places_of("dm-7-8", &chat::ReadPosition::at(0));
                        dm.insert(0, thread(1, 3, older));
                        (dm, None)
                    }
                };
                Reply::ForMe(chat::PageResponse {
                    height: 1,
                    items,
                    next,
                })
            }
            query => chat_reply(query),
        })
    }));
}

#[test]
fn unreads_reads_a_page_of_messages_at_a_time_and_joins_a_place_a_page_cut() {
    let (mut cx, view) = opened();
    paged(&cx);
    cx.update(&view, |chat, _, cx| {
        cx.notify();
        chat.channels_landed(
            vec![
                channel("general", "General", heads("general")),
                channel("dm-7-8", "dm", heads("dm-7-8")),
            ],
            cx,
        );
    });
    cx.run_until_parked();
    cx.simulate_click("chat-sidebar-unreads");
    cx.run_until_parked();
    let limits: Vec<_> = (cx.host().requests::<Ask<::chat::Chat>>().into_iter())
        .filter_map(|query| match query {
            Query::ForMe { page, .. } => Some((page.limit, page.after.is_some())),
            _ => None,
        })
        .collect();
    assert_eq!(limits, [(Some(200), false)]);
    assert!(cx.find("chat-unreads-dm-7-8").is_none());
    cx.simulate_click("chat-unreads-more");
    cx.run_until_parked();
    view.read(|chat| {
        let places = chat.unreads.places.ready().expect("the places");
        let general: Vec<_> = (places.iter())
            .map(|place| {
                (
                    place.channel_id.as_str(),
                    place.thread,
                    place.unread,
                    place.first,
                )
            })
            .collect();
        assert_eq!(
            general,
            [("general", Some(1), 3, 3), ("dm-7-8", None, 1, 2)]
        );
        let seqs: Vec<_> = places[0].rows.iter().map(|row| row.seq).collect();
        assert_eq!(seqs, [3, 4, 5], "the cut place's parts, oldest first");
        assert!(chat.unreads.next.is_none());
    });
    assert!(cx.find("chat-unreads-dm-7-8").is_some());
}
