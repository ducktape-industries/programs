//! Chat on a phone: the Expo app's screens (`ui/phone/`), in their states and
//! through their actions, and the sweep that holds every frame to the touch
//! ladder at 360, 390 and 430 (SPEC §8.1d, §10).
use super::*;
use view::testing;

mod header;

/// Boots on a phone and seats a reader: the rooms page, no room open.
pub(super) fn phone() -> (TestAppContext, Entity<Chat>) {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    cx.host().handle::<HostId>(|kind| Ok(format!("{kind}-1")));
    let view = cx.open::<Chat>();
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    seat(&mut cx);
    (cx, view)
}

fn in_general() -> (TestAppContext, Entity<Chat>) {
    let (mut cx, view) = phone();
    cx.simulate_click("chat-rooms-channel-general");
    cx.run_until_parked();
    (cx, view)
}

fn long_press(cx: &mut TestAppContext, key: &str) {
    let handler = cx
        .interactivity(key)
        .on_aux_click
        .unwrap_or_else(|| panic!("{key} has no aux click route"));
    cx.tick(vec![wire::Event::AuxClick {
        handler,
        event: wire::click::Click::Touch {
            position: Default::default(),
            tap_count: 1,
            long_press: true,
        },
    }]);
}

fn tap(cx: &mut TestAppContext, key: &str) {
    let handler = cx.interactivity(key).on_click.expect("a click route");
    cx.tick(vec![wire::Event::Click {
        handler,
        event: wire::click::Click::Touch {
            position: Default::default(),
            tap_count: 1,
            long_press: false,
        },
    }]);
}

fn channels_answer(cx: &TestAppContext, reply: fn() -> Result<Vec<ChannelInfo>, String>) {
    answer_both(
        &cx.host(),
        rooms_alone(move |query| match query {
            Asked::Chat(Query::Channels { .. }) => reply()
                .map(|rooms| Answer::Rooms(page(rooms)))
                .map_err(|why| view::host::Error::new("refused", &why)),
            query => Ok(chat_reply(query)),
        }),
    );
}

fn chat_sent(cx: &TestAppContext) -> Vec<Op> {
    cx.host().requests::<Submit<::chat::Chat>>()
}

fn submitted(cx: &TestAppContext) -> Vec<conversations::Op> {
    cx.host()
        .requests::<Submit<::conversations::Conversations>>()
}

fn general_is(cx: &mut TestAppContext, view: &Entity<Chat>, change: impl FnOnce(&mut ChannelInfo)) {
    cx.update(view, |chat, _, cx| {
        let rooms = chat.channels.ready_mut().expect("the rooms are read");
        let general = rooms
            .iter_mut()
            .find(|info| info.channel.id == "general")
            .expect("general is listed");
        change(general);
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
}

fn rows_are(cx: &mut TestAppContext, view: &Entity<Chat>, rows: Vec<MsgRow>) {
    cx.update(view, |chat, _, cx| {
        let room = chat.room.as_mut().expect("a room is open");
        room.messages = super::ready(rows);
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
}

#[test]
fn the_rooms_page_lists_channels_and_direct_messages_with_their_counts() {
    let (cx, _) = phone();
    assert!(cx.find("chat-rooms-page").is_some());
    assert!(cx.has_text("Chat"));
    assert!(cx.has_text("testnet · eddy"), "{:?}", cx.texts());
    assert!(cx.has_text("Channels") && cx.has_text("General"));
    assert!(
        cx.has_text("Direct messages"),
        "the room with reviewer is open"
    );
    assert!(
        cx.find("chat-rooms-dm-8-agent").is_some(),
        "an agent wears Agent"
    );
    assert!(
        !cx.has_text("People") && cx.find("chat-rooms-person-10").is_none(),
        "no People section"
    );
    assert!(
        cx.has_text("Review web#3"),
        "a program's room is listed as any room is"
    );
    assert_eq!(
        cx.back_handler(),
        None,
        "the first page has nowhere to go back to"
    );
}

#[test]
fn an_unread_room_wears_its_dot_and_a_read_one_none() {
    let (mut cx, view) = phone();
    assert!(cx.find("chat-rooms-channel-general-unread").is_none());
    cx.update(&view, |chat, _, cx| {
        chat.reads.cursors.insert("general".into(), 1);
        chat.reads
            .places
            .positions
            .insert("general".into(), conversations::ReadPosition::at(1));
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.find("chat-rooms-channel-general-unread").is_some());
}

#[test]
fn a_members_only_channel_wears_its_chip() {
    let (mut cx, view) = phone();
    general_is(&mut cx, &view, |general| {
        general.channel.post_policy = PostPolicy::MembersOnly;
    });
    assert!(cx.find("chat-rooms-channel-general-members-only").is_some());
}

#[test]
fn an_archived_channel_leaves_the_rooms_page_and_comes_back_unarchived() {
    let (mut cx, view) = phone();
    general_is(&mut cx, &view, |general| general.channel.archived = true);
    assert!(cx.find("chat-rooms-channel-general").is_none());
    assert!(
        !cx.has_text("No rooms yet"),
        "an archived channel is still the network's"
    );
    general_is(&mut cx, &view, |general| general.channel.archived = false);
    assert!(cx.find("chat-rooms-channel-general").is_some());
}

#[test]
fn the_rooms_page_leads_with_the_readers_avatar() {
    let (cx, view) = phone();
    view.read(|chat| assert_eq!(chat.reader_name(), "eddy"));
    assert!(cx.find("chat-rooms-page-account").is_some());
}

#[test]
fn the_rooms_page_says_it_is_loading_until_the_channels_land() {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    cx.host().never::<Ask<::chat::Chat>>();
    cx.host().never::<Ask<::conversations::Conversations>>();
    cx.open::<Chat>();
    cx.simulate_touch(true);
    seat(&mut cx);
    let region = cx.interactivity("chat-rooms-loading");
    assert!(region.aria.busy && region.aria.label.as_deref() == Some("Loading rooms…"));
    assert!(
        !cx.has_text("Loading rooms…"),
        "its placeholders draw no words"
    );
}

#[test]
fn a_network_with_no_channels_says_so_and_offers_new_channel() {
    let (mut cx, _) = {
        let mut cx = TestAppContext::new();
        configure(&mut cx);
        channels_answer(&cx, || Ok(Vec::new()));
        let view = cx.open::<Chat>();
        cx.simulate_touch(true);
        seat(&mut cx);
        (cx, view)
    };
    assert!(cx.has_text("No rooms yet"));
    assert!(cx.has_text(
        "Nobody has created a channel on testnet. Open one, or start a direct message below."
    ));
    cx.simulate_click("chat-rooms-empty-new-channel");
    assert!(cx.find("chat-new-page").is_some());
}

#[test]
fn a_refused_channel_list_says_why_and_retry_asks_again() {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    channels_answer(&cx, || Err("the index is behind".into()));
    cx.open::<Chat>();
    cx.simulate_touch(true);
    seat(&mut cx);
    assert!(cx.has_text("the index is behind"));
    let asked = cx.host().requests::<Ask<::chat::Chat>>().len();
    cx.simulate_click("chat-rooms-retry");
    cx.run_until_parked();
    assert!(cx.host().requests::<Ask<::chat::Chat>>().len() > asked);
}

#[test]
fn without_a_node_the_rooms_page_says_so() {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    cx.open::<Chat>();
    cx.simulate_touch(true);
    cx.host().stream::<HostSession>().send(Session::default());
    cx.run_until_parked();
    assert!(cx.has_text("Not connected to a node."));
    assert!(cx.find("chat-rooms-search").is_some());
    assert_eq!(cx.back_handler(), None);
}

#[test]
fn a_row_opens_its_room_and_back_returns_to_the_rooms() {
    let (mut cx, view) = in_general();
    assert!(cx.find("chat-room-page").is_some());
    cx.simulate_back();
    assert!(cx.find("chat-rooms-page").is_some());
    view.read(|chat| assert!(chat.room.is_none()));
}

#[test]
fn search_asks_on_the_search_key_and_a_hit_opens_its_room_over_the_page() {
    let (mut cx, _) = phone();
    answer_both(
        &cx.host(),
        rooms_alone(|query| {
            Ok(match query {
                Asked::Talk(conversations::Query::MessagesAroundAt {
                    at:
                        conversations::Address {
                            resource: conversations::Resource { id: channel_id, .. },
                            ..
                        },
                    seq,
                    ..
                }) => {
                    assert_eq!((channel_id.as_str(), seq), ("general", 1));
                    Answer::Talk(conversations::Reply::Messages(vec![
                        row(1, 7, "hello"),
                        row(2, 8, "**hi** there"),
                    ]))
                }
                query => chat_reply(query),
            })
        }),
    );
    cx.simulate_click("Search");
    assert!(cx.find("chat-search-page").is_some());
    assert!(cx.has_text("All rooms"));
    cx.simulate_input("search", "hello");
    cx.simulate_submit("search");
    cx.run_until_parked();
    assert!(cx.has_text("Messages") && cx.has_text("2 · newest first"));
    assert!(cx.find("chat-search-hit-general-1").is_some());
    cx.simulate_click("chat-search-hit-general-1");
    cx.run_until_parked();
    assert!(cx.find("chat-room-page").is_some());
    cx.simulate_back();
    assert!(
        cx.find("chat-search-page").is_some(),
        "Back returns to the hits"
    );
    assert!(cx.has_text("2 · newest first"));
}

#[test]
fn a_landed_room_offers_latest_until_it_reaches_the_newest_and_latest_reads_the_tail() {
    let (mut cx, view) = phone();
    answer_both(
        &cx.host(),
        rooms_alone(|query| {
            Ok(match query {
                Asked::Talk(conversations::Query::MessagesAroundAt { .. }) => {
                    Answer::Talk(conversations::Reply::Messages(vec![
                        row(1, 7, "hello"),
                        row(2, 8, "**hi** there"),
                    ]))
                }
                query => chat_reply(query),
            })
        }),
    );
    let land = |cx: &mut TestAppContext| {
        cx.simulate_click("chat-search-hit-general-1");
        cx.run_until_parked();
        assert!(cx.find("chat-jump-latest-button").is_some(), "landed");
    };
    cx.simulate_click("Search");
    cx.simulate_input("search", "hello");
    cx.simulate_submit("search");
    cx.run_until_parked();
    land(&mut cx);
    cx.simulate_range("chat-timeline", 0..3);
    assert!(cx.find("chat-jump-latest-button").is_none());
    view.read(|chat| assert!(!chat.room.as_ref().unwrap().landed));
    cx.simulate_back();
    land(&mut cx);
    cx.simulate_click("chat-jump-latest-button");
    cx.run_until_parked();
    assert!(cx.find("chat-jump-latest-button").is_none());
    view.read(|chat| {
        let room = chat.room.as_ref().expect("the room stays open");
        assert!(!room.landed && room.messages.ready().is_some());
    });
}

#[test]
fn a_room_scrolled_up_offers_latest() {
    let (mut cx, view) = in_general();
    assert!(
        cx.find("chat-jump-latest-button").is_none(),
        "at the newest"
    );
    cx.update(&view, |chat, _, cx| {
        chat.room.as_mut().expect("a room is open").at_tail = false;
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.find("chat-jump-latest-button").is_some());
}

#[test]
fn a_refused_older_page_is_said_at_the_lists_end() {
    let (mut cx, view) = in_general();
    answer_both(
        &cx.host(),
        rooms_alone(|query| match query {
            Asked::Talk(conversations::Query::Roots { .. }) => {
                Err(view::host::Error::new("refused", "the node is busy"))
            }
            query => Ok(chat_reply(query)),
        }),
    );
    cx.update(&view, |chat, _, cx| {
        chat.room.as_mut().expect("a room is open").has_older = true;
        chat.load_older(cx);
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.has_text("Couldn’t read this room: the node is busy"));
    assert!(cx.find("chat-room-notice").is_none(), "not as a notice");
}

#[test]
fn a_search_field_is_one_box_with_its_magnifier_in_it() {
    let (mut cx, _view) = phone();
    cx.simulate_click("chat-rooms-search");
    cx.run_until_parked();
    let hairline = view::StyleRefinement::default().border_1();
    assert_eq!(
        cx.style("search").border_widths.left,
        hairline.border_widths.left
    );
    let around = parent(cx.root(), "search").expect("the field's box");
    let around = around.style().map(|style| &cx.styles()[style]);
    assert!(around.is_none_or(|style| style.border_widths.left.is_none()));
}

#[test]
fn clear_empties_the_field_and_the_hits() {
    let (mut cx, view) = phone();
    cx.simulate_click("Search");
    cx.simulate_input("search", "hello");
    cx.simulate_submit("search");
    cx.run_until_parked();
    cx.simulate_click("Clear");
    assert!(!cx.has_text("Messages"));
    view.read(|chat| assert!(chat.search.query.is_empty() && chat.search.draft.is_blank()));
    assert!(cx.find("chat-search-page").is_some(), "the page stays");
}

#[test]
fn a_refused_search_says_why_and_retry_asks_again() {
    let (mut cx, _) = phone();
    answer_both(
        &cx.host(),
        rooms_alone(|query| match query {
            Asked::Talk(conversations::Query::TextSearch { .. }) => {
                Err(view::host::Error::new("refused", "too many words"))
            }
            query => Ok(chat_reply(query)),
        }),
    );
    cx.simulate_click("Search");
    cx.simulate_input("search", "hello");
    cx.simulate_submit("search");
    cx.run_until_parked();
    assert!(cx.has_text("too many words"));
    cx.simulate_click("chat-search-retry");
    cx.run_until_parked();
    assert!(cx.has_text("too many words"));
}

#[test]
fn create_is_faint_until_the_channel_has_a_name() {
    let (mut cx, _) = phone();
    cx.simulate_click("New channel");
    assert!(cx.find("chat-new-page").is_some());
    assert_eq!(cx.interactivity("create").aria.disabled, Some(true));
    cx.simulate_input("chat-new-name", "random");
    assert_eq!(cx.interactivity("create").aria.disabled, Some(false));
}

#[test]
fn create_with_no_account_says_why_and_neither_a_tap_nor_return_sends() {
    let (mut cx, view) = phone();
    cx.simulate_click("New channel");
    cx.simulate_input("chat-new-name", "random");
    assert!(!cx.has_text("Create an account to create a channel"));
    cx.update(&view, |chat, _, cx| {
        chat.session.account = None;
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(
        cx.has_text("Create an account to create a channel"),
        "{:?}",
        cx.texts()
    );
    let create = cx.interactivity("create");
    assert_eq!(create.aria.disabled, Some(true));
    assert!(create.on_click.is_none());
    let Some(wire::Node::Field { on_submit, .. }) = cx.find("chat-new-name") else {
        panic!("the name is a field");
    };
    assert!(on_submit.is_none());
}

#[test]
fn a_new_channel_who_may_post_and_create_opens_it_in_the_forms_place() {
    let (mut cx, view) = phone();
    cx.simulate_click("New channel");
    cx.simulate_input("chat-new-name", "random");
    cx.simulate_click("Members only");
    cx.simulate_click("create");
    cx.run_until_parked();
    let Some(Op::CreateChannel {
        name, post_policy, ..
    }) = chat_sent(&cx).pop()
    else {
        panic!("a create went out: {:?}", submitted(&cx));
    };
    assert_eq!(
        (name.as_str(), post_policy),
        ("random", PostPolicy::MembersOnly)
    );
    view.read(|chat| {
        assert!(chat.create.is_none());
        assert_eq!(
            chat.room.as_ref().map(|room| room.id.as_str()),
            Some("channel-1")
        );
    });
}

#[test]
fn a_refused_create_says_why_under_the_name() {
    let (mut cx, _) = phone();
    cx.host()
        .refuse::<Submit<::chat::Chat>>("refused", "the name is taken");
    cx.simulate_click("New channel");
    cx.simulate_input("chat-new-name", "general");
    cx.simulate_submit("chat-new-name");
    cx.run_until_parked();
    assert!(cx.has_text("That didn’t go through: the name is taken"));
    assert!(cx.find("chat-new-page").is_some());
    let wire::Node::Field { options, .. } = cx.node("chat-new-name") else {
        panic!("the name is a field");
    };
    assert!(options.invalid.is_some());
    assert_eq!(
        options.description.as_deref(),
        Some("That didn’t go through: the name is taken")
    );
}

#[test]
fn a_channel_names_itself_its_members_and_who_may_post() {
    let (mut cx, view) = in_general();
    assert!(cx.has_text("#General"));
    assert!(cx.has_text("Open"), "{:?}", cx.texts());
    assert!(
        cx.has_text("Message #General"),
        "the composer's placeholder"
    );
    general_is(&mut cx, &view, |general| general.channel.archived = true);
    assert!(cx.has_text("Archived"));
}

#[test]
fn a_direct_rooms_info_opens_its_notifications_and_the_persons_profile_is_one_step_in() {
    let (mut cx, _) = phone();
    cx.simulate_click("chat-rooms-dm-8");
    cx.run_until_parked();
    assert!(cx.find("chat-room-avatar").is_some());
    assert!(cx.has_text("reviewer"));
    assert_eq!(
        cx.interactivity("chat-room-details").aria.label.as_deref(),
        Some("Conversation details")
    );
    cx.simulate_click("chat-room-details");
    cx.run_until_parked();
    assert!(cx.find("chat-details-page").is_some(), "{:?}", cx.texts());
    assert!(cx.find("chat-details-notices-head").is_some());
    for id in [
        "chat-details-rename",
        "chat-details-archive",
        "chat-details-add",
        "chat-details-members-head",
    ] {
        assert!(cx.find(id).is_none(), "{id} offered in a direct room");
    }
    let opened = |cx: &TestAppContext| cx.host().requests::<view::methods::LinkOpen>();
    assert!(opened(&cx).is_empty());
    cx.simulate_click("chat-details-profile");
    cx.run_until_parked();
    assert_eq!(opened(&cx).len(), 1, "the profile is one step in");
}

#[test]
fn a_room_says_it_is_loading_then_shows_its_history_from_its_intro() {
    let (mut cx, view) = phone();
    cx.host().never::<Ask<::chat::Chat>>();
    cx.host().never::<Ask<::conversations::Conversations>>();
    cx.simulate_click("chat-rooms-channel-general");
    cx.run_until_parked();
    let region = cx.interactivity("chat-messages-loading");
    assert!(region.aria.busy && region.aria.label.as_deref() == Some("Loading messages…"));
    rows_are(&mut cx, &view, vec![row(1, 7, "hello")]);
    assert!(cx.has_text(
        "This is the very beginning of #General. Say hello, or pin what the room is for."
    ));
    assert!(cx.has_text("hello"));
}

#[test]
fn a_refused_room_says_why_and_retry_reads_it_again() {
    let (mut cx, view) = in_general();
    cx.update(&view, |chat, _, cx| {
        chat.room.as_mut().unwrap().messages =
            Loadable::Failed(view::host::Error::new("refused", "the room is gone"));
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.has_text("the room is gone"));
    cx.simulate_click("chat-messages-retry");
    cx.run_until_parked();
    assert!(cx.has_text("hello"));
}

#[test]
fn a_room_whose_read_had_no_answer_is_read_again_on_the_next_block() {
    let (mut cx, view) = in_general();
    cx.update(&view, |chat, _, cx| {
        chat.room.as_mut().unwrap().messages =
            Loadable::Failed(view::host::Error::new("node_failed", "no answer came back"));
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.has_text("no answer came back"));
    cx.host()
        .stream::<Changes<::conversations::Conversations>>()
        .send(block(9, posted("random")));
    cx.run_until_parked();
    assert!(cx.has_text("hello"), "{:?}", cx.texts());
    assert!(!cx.has_text("no answer came back"));
}

#[test]
fn a_day_opens_under_its_separator_and_the_chains_today_says_today() {
    let (mut cx, view) = in_general();
    let day = 86_400_000;
    let at = |seq, time| MsgRow {
        time,
        ..row(seq, 7, "said")
    };
    rows_are(&mut cx, &view, vec![at(1, 20 * day), at(2, 21 * day)]);
    assert!(cx.find("chat-day-m1").is_some() && cx.find("chat-day-m2").is_some());
    for (key, place) in [("chat-message-m1-row", 1), ("chat-message-m2-row", 2)] {
        let aria = &cx.interactivity(key).aria;
        assert_eq!(
            (aria.position_in_set, aria.size_of_set),
            (Some(place), Some(2))
        );
    }
    assert!(!cx.has_text("Today"));
    cx.update(&view, |chat, _, cx| {
        chat.today = Some(crate::message::day_of(21 * day));
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.has_text("Today") && cx.has_text("Yesterday"));
}

#[test]
fn the_first_unread_message_opens_under_new() {
    let (mut cx, view) = in_general();
    cx.update(&view, |chat, _, cx| {
        chat.reads.boundary = 1;
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.find("chat-unread-marker").is_some());
    assert!(cx.has_text("New"));
    assert!(
        cx.find("chat-message-m2-marked").is_some(),
        "over m2, the first past 1"
    );
}

#[test]
fn a_locked_key_strip_offers_the_unlock() {
    let (mut cx, _view) = phone();
    let key = cx.host().stream::<view::methods::WatchKey>();
    key.send(view::methods::KeyState::Locked);
    cx.host().stream::<HostSession>().send(Session {
        signer: String::new(),
        account: None,
        ..session()
    });
    cx.run_until_parked();
    cx.simulate_click("chat-rooms-channel-general");
    cx.run_until_parked();
    assert!(cx.find("draft-general/editor").is_none());
    cx.simulate_click("chat-room-unlock");
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<view::methods::HostShow>(),
        [view::methods::Place::Account]
    );
}

#[test]
fn each_write_gate_takes_the_composers_place_with_its_strip() {
    let (mut cx, view) = in_general();
    assert!(cx.find("draft-general/editor").is_some());
    general_is(&mut cx, &view, |general| general.channel.archived = true);
    assert!(
        cx.has_text("This channel is archived. It keeps its history and takes no new messages.")
    );
    assert!(cx.find("draft-general/editor").is_none());
    cx.simulate_click("chat-room-unarchive");
    assert!(matches!(
        chat_sent(&cx).pop(),
        Some(Op::SetChannelArchived {
            archived: false,
            ..
        })
    ));
    general_is(&mut cx, &view, |general| {
        general.channel.archived = false;
        general.channel.owner = Principal::Account(9);
        general.channel.post_policy = PostPolicy::MembersOnly;
    });
    assert!(cx.has_text("This channel is members-only and your key is not on its roster. Ask a member to add your key from Channel details."));
    let key = cx.host().stream::<view::methods::WatchKey>();
    key.send(view::methods::KeyState::Open("0102".into()));
    cx.host().stream::<HostSession>().send(Session {
        account: None,
        ..session()
    });
    cx.run_until_parked();
    assert!(cx.has_text("To send messages, create or join an account in Account. You can read this channel without an account."));
}

#[test]
fn only_the_owner_is_offered_unarchive() {
    let (mut cx, view) = in_general();
    general_is(&mut cx, &view, |general| {
        general.channel.archived = true;
        general.channel.owner = Principal::Account(9);
    });
    assert!(cx.find("chat-room-unarchive").is_none());
}

#[test]
fn the_composer_sends_and_its_send_fills_once_there_is_text() {
    let (mut cx, _) = in_general();
    assert_eq!(cx.interactivity("send").aria.disabled, Some(true));
    cx.simulate_input("draft-general/editor", "on its way");
    assert_ne!(cx.interactivity("send").aria.disabled, Some(true));
    cx.simulate_click("send");
    cx.run_until_parked();
    assert!(matches!(
        submitted(&cx).pop(),
        Some(conversations::Op::Post { .. })
    ));
}

#[test]
fn a_long_link_in_the_rooms_field_leaves_send_on_screen() {
    let (mut cx, _) = in_general();
    cx.simulate_input(
        "draft-general/editor",
        "duck://testnet-00000000/chat/channel-0123456789abcdef-0123456789012345/2761",
    );
    let within = cx.style("draft-general/box");
    assert_eq!(
        (within.flex_grow, within.min_size.width),
        (Some(1.), Some(px(0.).into())),
        "the field's box takes the row's rest and may wrap under its longest word, so send keeps its place"
    );
    assert!(cx.find("send").is_some());
}

#[test]
fn a_post_on_its_way_shows_faded_until_it_lands() {
    let (mut cx, view) = in_general();
    cx.host().never::<Submit<::chat::Chat>>();
    cx.simulate_input("draft-general/editor", "on its way");
    cx.simulate_click("send");
    cx.run_until_parked();
    assert!(cx.has_text("on its way"));
    view.read(|chat| assert!(chat.messages(Pane::Timeline).iter().any(|m| m.pending)));
}

#[test]
fn at_offers_the_people_with_their_accounts() {
    let (mut cx, _) = in_general();
    placed(&mut cx);
    cx.simulate_input("draft-general/editor", "@ad");
    assert!(
        cx.has_text("ada") && cx.has_text("account 10"),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn a_keyboard_press_on_a_message_opens_its_actions() {
    let (mut cx, view) = in_general();
    let handler = cx
        .interactivity("chat-message-m1-row")
        .on_click
        .expect("the row answers a press");
    cx.tick(vec![wire::Event::Click {
        handler,
        event: wire::click::Click::Keyboard {
            button: wire::click::KeyboardButton::Enter,
            bounds: Default::default(),
        },
    }]);
    view.read(|chat| {
        assert!(
            chat.menu
                .as_ref()
                .is_some_and(|menu| menu.mode == Mode::More)
        )
    });
    assert!(cx.find("chat-actions-sheet").is_some());
}

#[test]
fn a_tap_on_a_message_lights_it_and_a_long_press_clicks_it_open() {
    use crate::state::{Pane, Pointed};
    let (mut cx, view) = in_general();
    let state = |view: &Entity<Chat>| view.read(|chat| chat.pointed((Pane::Timeline, 1)));
    tap(&mut cx, "chat-message-m1-row");
    view.read(|chat| assert!(chat.menu.is_none()));
    assert_eq!(state(&view), Pointed::Tapped);
    tap(&mut cx, "chat-message-m1-row");
    assert_eq!(state(&view), Pointed::Rest, "a second tap lets it go");
    long_press(&mut cx, "chat-message-m1-row");
    assert_eq!(state(&view), Pointed::Clicked);
    assert!(matches!(
        cx.node("chat-actions-sheet"),
        wire::Node::Sheet { label: Some(label), .. } if label == "Message actions"
    ));
    assert!(
        cx.style("chat-message-m1-row").background.is_some(),
        "lit behind the scrim"
    );
    cx.simulate_back();
    assert!(cx.find("chat-actions-sheet").is_none());
    assert!(
        cx.find("chat-room-page").is_some(),
        "Back closed the sheet, not the page"
    );
}

#[test]
fn a_message_row_looks_pressed_while_a_finger_is_on_it() {
    let (cx, _view) = in_general();
    assert!(
        cx.interactivity("chat-message-m1-row").active.is_some(),
        "the row has a pressed look, which the host draws from touch-down until the press ends"
    );
}

#[test]
fn a_long_press_on_a_reaction_names_who_chose_it_and_not_the_rows_actions() {
    let (mut cx, view) = in_general();
    let mut liked = row(1, 7, "hello");
    liked.reactions = vec![conversations::Reaction {
        emoji: "👍".into(),
        count: 2,
        reacted_by_me: true,
    }];
    rows_are(&mut cx, &view, vec![liked]);
    cx.update(&view, |chat, _, cx| {
        chat.room.as_mut().expect("open").read_marks(cx);
    });
    cx.run_until_parked();
    long_press(&mut cx, "chat-message-m1-reaction-👍");
    assert!(matches!(
        cx.node("chat-reactors-sheet"),
        wire::Node::Sheet { label: Some(label), .. } if label == "Who reacted"
    ));
    assert!(cx.find("chat-actions-sheet").is_none(), "the chip's own");
    assert!(cx.find("chat-reactors-0").is_some(), "{:?}", cx.texts());
    assert!(cx.find("chat-reactors-1").is_some(), "{:?}", cx.texts());
    assert!(cx.has_text("ada"), "{:?}", cx.texts());
    view.read(|chat| {
        let menu = chat.menu.as_ref().expect("open");
        assert_eq!((menu.seq, menu.mode), (1, Mode::Reactors));
    });
    cx.simulate_back();
    assert!(cx.find("chat-reactors-sheet").is_none());
    assert!(cx.find("chat-room-page").is_some(), "Back closed the sheet");
}

#[test]
fn an_archived_room_keeps_who_reacted_and_takes_no_reaction() {
    let (mut cx, view) = in_general();
    let mut liked = row(1, 7, "hello");
    liked.reactions = vec![conversations::Reaction {
        emoji: "👍".into(),
        count: 2,
        reacted_by_me: true,
    }];
    rows_are(&mut cx, &view, vec![liked]);
    general_is(&mut cx, &view, |general| general.channel.archived = true);
    assert!(
        cx.find("chat-message-m1-reaction-add").is_none(),
        "no picker where chat takes no reaction"
    );
    let chip = cx.interactivity("chat-message-m1-reaction-👍");
    assert!(chip.on_click.is_none(), "a tap takes no reaction");
    assert_eq!(chip.aria.disabled, Some(true));
    assert!(chip.on_aux_click.is_some(), "a long press still names who");
}

#[test]
fn a_screen_reader_opens_the_same_actions_from_the_row() {
    let (mut cx, _) = in_general();
    cx.simulate_a11y_action(
        "chat-message-m1-row",
        wire::Action::CustomAction,
        Some(wire::ActionData::CustomAction(1)),
    );
    assert!(cx.find("chat-actions-sheet").is_some());
}

#[test]
fn a_reaction_chip_takes_the_readers_own_back_and_plus_opens_the_picker() {
    let (mut cx, view) = in_general();
    let mut liked = row(1, 7, "hello");
    liked.reactions = vec![conversations::Reaction {
        emoji: "👍".into(),
        count: 2,
        reacted_by_me: true,
    }];
    rows_are(&mut cx, &view, vec![liked]);
    cx.simulate_click("chat-message-m1-reaction-add");
    assert!(cx.find("chat-picker-sheet").is_some());
    cx.update(&view, |chat, _, cx| {
        chat.close_menu(cx);
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.simulate_click("chat-message-m1-reaction-👍");
    cx.run_until_parked();
    assert!(matches!(
        submitted(&cx).pop(),
        Some(conversations::Op::React { emoji, on: false, .. }) if emoji == "👍"
    ));
}

#[test]
fn the_paperclip_opens_the_picker_and_leaves_the_keyboard_down() {
    let (mut cx, _) = in_general();
    cx.host()
        .handle::<view::methods::FilePick>(|_| Ok(Vec::new()));
    tap(&mut cx, "draft-general/attach");
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<view::methods::FilePick>().len(),
        1,
        "the picker opened"
    );
    assert_ne!(
        cx.focused().and_then(|node| node.key()),
        Some("draft-general/editor"),
        "no keyboard under the picker's sheet"
    );
}

#[test]
fn a_root_with_replies_has_its_thread_button_and_it_opens_the_thread() {
    let (mut cx, view) = in_general();
    let mut root = row(1, 7, "hello");
    root.reply_count = 2;
    rows_are(&mut cx, &view, vec![root]);
    assert!(cx.has_text("2 replies"));
    cx.simulate_click("chat-message-m1-replies");
    cx.run_until_parked();
    assert!(cx.find("chat-thread-page").is_some());
    assert_ne!(
        cx.focused().and_then(|node| node.key()),
        Some("draft-general/1/editor")
    );
}

#[test]
fn a_deleted_message_says_so_while_its_thread_stands_and_an_edited_one_says_edited() {
    let (mut cx, view) = in_general();
    let gone = MsgRow {
        deleted: true,
        ..row(1, 7, "hello")
    };
    let held = MsgRow {
        deleted: true,
        reply_count: 1,
        ..row(2, 8, "asked")
    };
    let edited = MsgRow {
        rev: 1,
        ..row(3, 9, "fixed")
    };
    rows_are(&mut cx, &view, vec![gone, held, edited]);
    let said = cx.texts();
    let tombstones = said.iter().filter(|text| *text == "Message deleted");
    assert_eq!(
        tombstones.count(),
        1,
        "only the one holding a reply: {said:?}"
    );
    assert!(cx.has_text("1 reply") && cx.has_text("edited"), "{said:?}");
}

#[test]
fn rich_text_draws_its_quote_code_list_and_divider() {
    let (mut cx, view) = in_general();
    let text = "> a quote\n```rust\nfn main() {}\n```\n- one\n---\n**bold** `code`";
    rows_are(&mut cx, &view, vec![parsed_row(1, 7, text)]);
    assert!(
        cx.has_text("rust"),
        "the language as written, the eyebrow's capitals the host's: {:?}",
        cx.texts()
    );
    assert!(
        cx.find("chat-message-m1-block-1-code").is_some(),
        "code scrolls sideways"
    );
    assert!(cx.find("chat-message-m1-block-2-item").is_some());
    assert!(cx.find("chat-message-m1-block-3").is_some(), "the divider");
}

#[test]
fn a_room_link_is_the_apps_to_open_and_lands_in_this_view() {
    let (mut cx, view) = in_general();
    let text = "see [#old](duck://testnet-0a1b2c3d/chat/forge%3Aweb%3A3)";
    rows_are(&mut cx, &view, vec![parsed_row(1, 7, text)]);
    let key = "chat-message-m1-block-0";
    let Some(wire::Node::RichText { text, .. }) = cx.find(key) else {
        panic!("the paragraph is one rich text node: {:?}", cx.texts())
    };
    assert_eq!(text, "see #Review web#3");
    cx.simulate_rich_click(key, 0);
    super::peek::open_the_preview(&mut cx);
    let link = "duck://testnet-0a1b2c3d/chat/forge%3Aweb%3A3";
    let opened = cx.host().requests::<view::methods::LinkOpen>();
    assert_eq!(opened.last().map(String::as_str), Some(link));
    cx.host()
        .stream::<view::methods::HostRoute>()
        .send(ducklink::Link::parse(link).unwrap().tail.join("/"));
    cx.run_until_parked();
    view.read(|chat| assert_eq!(chat.room.as_ref().unwrap().id, "forge:web:3"));
}

#[test]
fn the_actions_open_each_link_of_the_message_in_a_new_pane() {
    let (mut cx, view) = in_general();
    let text =
        "see [#old](duck://testnet-0a1b2c3d/chat/forge%3Aweb%3A3) and [one](https://one.example)";
    rows_are(&mut cx, &view, vec![parsed_row(1, 7, text)]);
    long_press(&mut cx, "chat-message-m1-row");
    assert!(cx.has_text("Open separately"), "{:?}", cx.texts());
    assert!(cx.has_text("#Review web#3"), "{:?}", cx.texts());
    cx.simulate_click("chat-actions-open-pane-1");
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<view::methods::LinkPane>(),
        vec!["https://one.example".to_string()]
    );
    assert!(cx.host().requests::<view::methods::LinkOpen>().is_empty());
    assert!(cx.find("chat-actions-sheet").is_none());
}

#[test]
fn the_actions_open_a_notices_link_and_a_citations_source_in_a_new_pane() {
    let (mut cx, view) = in_general();
    let mut message = row(1, 7, "Answer [^a].");
    let citation = conversations::Citation {
        reference: "a".into(),
        source: Some(conversations::CitationSource {
            title: "Source".into(),
            url: "https://source.example".into(),
        }),
    };
    let cited = conversations::citations::normalize(
        &conversations::parse_message(&message.text),
        &[citation],
    );
    message.blocks = vec![conversations::Block::Notice(conversations::Notice {
        kind: "change".into(),
        group: "forge".into(),
        subject: "programs #1".into(),
        link: Some("duck://testnet-0a1b2c3d/forge/programs/1".into()),
        status: conversations::message::Status::Note,
        detail: String::new(),
        concerns: Vec::new(),
    })];
    message.blocks.extend(cited);
    rows_are(&mut cx, &view, vec![message]);
    long_press(&mut cx, "chat-message-m1-row");
    cx.simulate_click("chat-actions-open-pane-0");
    cx.run_until_parked();
    long_press(&mut cx, "chat-message-m1-row");
    cx.simulate_click("chat-actions-open-pane-1");
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<view::methods::LinkPane>(),
        vec![
            "duck://testnet-0a1b2c3d/forge/programs/1".to_string(),
            "https://source.example".to_string()
        ]
    );
}

#[test]
fn the_actions_offer_only_what_the_reader_may_do() {
    let (mut cx, view) = in_general();
    long_press(&mut cx, "chat-message-m1-row");
    for label in [
        "Reply in thread",
        "Copy text",
        "Copy link",
        "Edit message",
        "Delete message",
    ] {
        assert!(cx.has_text(label), "{label} on the reader's own");
    }
    cx.simulate_back();
    long_press(&mut cx, "chat-message-m2-row");
    assert!(
        !cx.has_text("Edit message"),
        "another's message is not the reader's to edit"
    );
    assert!(cx.has_text("Delete message"), "the owner deletes anyone's");
    cx.simulate_back();
    general_is(&mut cx, &view, |general| {
        general.channel.owner = Principal::Account(9)
    });
    long_press(&mut cx, "chat-message-m2-row");
    assert!(!cx.has_text("Delete message"));
}

#[test]
fn the_sheet_names_who_wrote_it_when_and_where() {
    let (mut cx, _) = in_general();
    long_press(&mut cx, "chat-message-m1-row");
    assert!(cx.has_text("eddy · block 1"), "{:?}", cx.texts());
}

#[test]
fn a_quick_reaction_reacts_and_closes_the_sheet() {
    let (mut cx, view) = in_general();
    long_press(&mut cx, "chat-message-m1-row");
    cx.simulate_click("chat-actions-react-👍");
    cx.run_until_parked();
    assert!(matches!(
        submitted(&cx).pop(),
        Some(conversations::Op::React { emoji, on: true, .. }) if emoji == "👍"
    ));
    view.read(|chat| assert!(chat.menu.is_none()));
}

#[test]
fn copy_text_puts_the_words_on_the_clipboard() {
    let (mut cx, _) = in_general();
    let copied = std::rc::Rc::new(std::cell::RefCell::new(String::new()));
    let seen = copied.clone();
    cx.host()
        .handle::<view::methods::ClipboardWrite>(move |text| {
            *seen.borrow_mut() = text;
            Ok(())
        });
    long_press(&mut cx, "chat-message-m1-row");
    cx.simulate_click("Copy text");
    cx.run_until_parked();
    assert_eq!(*copied.borrow(), "hello");
    assert!(cx.find("chat-actions-sheet").is_none());
}

#[test]
fn copy_quote_copies_the_quote_and_says_so_until_dismissed() {
    let (mut cx, _) = in_general();
    let copied = std::rc::Rc::new(std::cell::RefCell::new(String::new()));
    let seen = copied.clone();
    cx.host()
        .handle::<view::methods::ClipboardWrite>(move |text| {
            *seen.borrow_mut() = text;
            Ok(())
        });
    long_press(&mut cx, "chat-message-m1-row");
    cx.simulate_click("Copy quote");
    cx.run_until_parked();
    assert!(
        copied.borrow().starts_with("> [Quoted message](duck://"),
        "{}",
        copied.borrow()
    );
    assert!(cx.find("chat-actions-sheet").is_none());
    assert!(cx.has_text("Copied message quote"), "{:?}", cx.texts());
    cx.simulate_click("chat-room-confirmation-dismiss");
    cx.run_until_parked();
    assert!(!cx.has_text("Copied message quote"));
}

#[test]
fn a_code_blocks_copy_button_puts_its_text_on_the_clipboard() {
    let (mut cx, view) = in_general();
    cx.update(&view, |chat, _, cx| {
        let room = chat.room.as_mut().unwrap();
        let line = conversations::MsgRow {
            root_key: ::chat::room(&room.id).key(),
            seq: 1,
            message_id: "snippet".into(),
            height: 2,
            blocks: vec![conversations::Block::Code {
                lang: None,
                text: "cargo test".into(),
            }],
            ..conversations::MsgRow::by(chat::Principal::Account(7))
        };
        room.messages = super::ready(vec![line]);
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    cx.simulate_click("chat-message-snippet-block-0-copy");
    cx.run_until_parked();
    let copied = cx.host().requests::<view::methods::ClipboardWrite>();
    assert_eq!(copied.last().map(String::as_str), Some("cargo test"));
}

#[test]
fn edit_puts_the_message_in_the_composer_under_its_bar() {
    let (mut cx, view) = in_general();
    long_press(&mut cx, "chat-message-m1-row");
    cx.simulate_click("Edit message");
    cx.run_until_parked();
    assert!(cx.has_text("Editing message"));
    assert_eq!(
        cx.interactivity("send").aria.label.as_deref(),
        Some("Save edit")
    );
    assert!(cx.find("edit-general-1/editor").is_some());
    cx.simulate_click("Stop editing");
    view.read(|chat| assert!(chat.menu.is_none()));
    assert!(cx.find("draft-general/editor").is_some());
}

#[test]
fn a_notice_of_the_readers_own_offers_no_edit() {
    let (mut cx, view) = in_general();
    with_menu_on(&mut cx, &view, notice_row(3, 7));
    assert!(cx.find("chat-actions-delete").is_some(), "{:?}", cx.texts());
    assert!(
        cx.find("chat-actions-edit").is_none(),
        "chat never edits a notice"
    );
}

#[test]
fn an_archived_room_offers_the_author_delete_and_neither_a_reaction_nor_an_edit() {
    let (mut cx, view) = in_general();
    general_is(&mut cx, &view, |general| general.channel.archived = true);
    long_press(&mut cx, "chat-message-m1-row");
    assert!(
        cx.find("chat-actions-delete").is_some(),
        "chat lets the author delete in an archived room: {:?}",
        cx.texts()
    );
    for id in [
        "chat-actions-quick",
        "chat-actions-all-reactions",
        "chat-actions-edit",
    ] {
        assert!(cx.find(id).is_none(), "{id} offered where chat refuses it");
    }
}

#[test]
fn delete_asks_first_cancel_keeps_the_message_and_delete_sends() {
    let (mut cx, _) = in_general();
    long_press(&mut cx, "chat-message-m1-row");
    cx.simulate_click("Delete message");
    assert!(cx.has_text("Delete this message?"));
    assert!(
        cx.has_text("It leaves the room for everyone. What stays is its place in the timeline.")
    );
    cx.simulate_click("Cancel");
    assert!(cx.find("chat-delete-dialog").is_none());
    assert!(submitted(&cx).is_empty());
    long_press(&mut cx, "chat-message-m1-row");
    cx.simulate_click("Delete message");
    cx.simulate_click("chat-menu-confirm-delete");
    cx.run_until_parked();
    assert!(matches!(
        submitted(&cx).pop(),
        Some(conversations::Op::Delete { seq: 1, .. })
    ));
}

#[test]
fn reply_in_thread_opens_the_thread() {
    let (mut cx, _) = in_general();
    long_press(&mut cx, "chat-message-m2-row");
    cx.simulate_click("Reply in thread");
    cx.run_until_parked();
    assert!(cx.find("chat-thread-page").is_some());
    assert!(cx.has_text("Reply in thread"), "the thread's composer");
    assert_eq!(
        cx.focused().and_then(|node| node.key()),
        Some("draft-general/2/editor"),
        "the reply field takes the keys"
    );
}

fn route(cx: &mut TestAppContext, route: &str) {
    cx.host()
        .stream::<view::methods::HostRoute>()
        .send(route.into());
    cx.run_until_parked();
}

fn threaded_phone(
    head: u64,
    thread: impl Fn(u64) -> Option<u64> + 'static,
) -> (TestAppContext, Entity<Chat>) {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    cx.host().handle::<HostId>(|kind| Ok(format!("{kind}-1")));
    threaded(&cx, head, thread);
    let view = cx.open::<Chat>();
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    seat(&mut cx);
    (cx, view)
}

#[test]
fn a_link_to_a_reply_opens_its_thread_page_on_it_over_the_room() {
    let (mut cx, view) = threaded_phone(300, |seq| (101..=200).contains(&seq).then_some(100));
    route(&mut cx, "general/150");
    assert!(cx.find("chat-thread-page").is_some());
    assert_eq!(scrolled_to(&view, Pane::Thread(100)), Some(50));
    cx.simulate_back();
    assert!(cx.find("chat-room-page").is_some());
    assert_eq!(
        scrolled_to(&view, Pane::Timeline),
        Some(33),
        "a screenful above the root"
    );
}

#[test]
fn a_link_to_a_reply_off_its_roots_window_opens_the_thread_page_on_it() {
    let (mut cx, view) = threaded_phone(1_000, |seq| (11..=900).contains(&seq).then_some(10));
    route(&mut cx, "general/850");
    assert!(cx.find("chat-thread-page").is_some());
    assert_eq!(scrolled_to(&view, Pane::Thread(10)), Some(840));
    cx.simulate_back();
    assert!(cx.find("chat-room-page").is_some());
    assert_eq!(scrolled_to(&view, Pane::Timeline), Some(10));
}

#[test]
fn a_link_to_a_root_opens_the_room_page_on_it_over_an_open_thread() {
    let (mut cx, view) = threaded_phone(300, |seq| (101..=200).contains(&seq).then_some(100));
    route(&mut cx, "general/150");
    assert!(cx.find("chat-thread-page").is_some());
    route(&mut cx, "general/250");
    assert!(cx.find("chat-thread-page").is_none());
    assert!(cx.find("chat-room-page").is_some());
    assert_eq!(
        scrolled_to(&view, Pane::Timeline),
        Some(33),
        "a screenful above it"
    );
}

#[test]
fn the_picker_browses_by_tab_and_a_pick_reacts_and_closes() {
    let (mut cx, view) = in_general();
    long_press(&mut cx, "chat-message-m1-row");
    cx.simulate_click("All reactions");
    assert!(cx.has_text("Recent") && cx.has_text("Smileys"));
    cx.simulate_click("chat-reaction-tab-Nature");
    assert!(
        cx.has_text("Nature") && cx.has_text("🐱"),
        "{:?}",
        cx.texts()
    );
    cx.simulate_click("chat-reaction-tab-Recent");
    cx.simulate_click("chat-reaction-recent-🎉");
    cx.run_until_parked();
    assert!(matches!(
        submitted(&cx).pop(),
        Some(conversations::Op::React { emoji, on: true, .. }) if emoji == "🎉"
    ));
    view.read(|chat| assert!(chat.menu.is_none()));
}

#[test]
fn the_picker_counts_what_a_search_found_or_says_none_did() {
    let (mut cx, _) = in_general();
    long_press(&mut cx, "chat-message-m1-row");
    cx.simulate_click("All reactions");
    cx.simulate_input("chat-reaction-search", "heart");
    assert!(
        cx.texts()
            .iter()
            .any(|text| text.ends_with("matches for “heart”"))
    );
    cx.simulate_input("chat-reaction-search", "zzzz");
    assert!(cx.has_text("No emoji matches “zzzz”"));
}

#[test]
fn the_picker_draws_one_cell_fewer_a_row_than_fit_as_the_expo_app_does() {
    let (mut cx, view) = in_general();
    cx.simulate_resize(402., 874.);
    view.read(|chat| assert_eq!(chat.layout.viewport.0, 402.));
    long_press(&mut cx, "chat-message-m1-row");
    cx.simulate_click("All reactions");
    let row = cx.node("chat-reaction-recent-row-0");
    assert_eq!(row.children().len(), 7);
    assert!(
        cx.find("chat-reaction-recent-row-1").is_some(),
        "the eighth wraps"
    );
}

#[test]
fn a_thread_shows_its_root_its_count_and_no_replies_yet() {
    let (mut cx, view) = in_general();
    thread(&mut cx, &view, 1);
    assert!(cx.find("chat-thread-page").is_some());
    assert!(cx.has_text("Thread") && cx.has_text("#General"));
    assert!(cx.has_text("0 replies"), "{:?}", cx.texts());
    assert!(cx.has_text("No replies yet"));
    assert!(cx.find("draft-general/1/editor").is_some());
    cx.simulate_back();
    assert!(cx.find("chat-room-page").is_some());
}

#[test]
fn a_thread_runs_without_the_rooms_day_separators() {
    let (mut cx, view) = in_general();
    let day = 86_400_000;
    let root = MsgRow {
        time: 20 * day,
        ..row(1, 7, "hello")
    };
    rows_are(&mut cx, &view, vec![root]);
    assert!(cx.find("chat-day-m1").is_some(), "the room's has one");
    thread(&mut cx, &view, 1);
    assert!(cx.find("chat-thread-page").is_some());
    assert!(cx.find("chat-day-m1").is_none());
}

#[test]
fn a_thread_says_it_is_loading_and_a_refused_one_retries() {
    let (mut cx, view) = in_general();
    cx.host().never::<Ask<::chat::Chat>>();
    cx.host().never::<Ask<::conversations::Conversations>>();
    thread(&mut cx, &view, 1);
    let region = cx.interactivity("chat-replies-loading");
    assert!(region.aria.busy && region.aria.label.as_deref() == Some("Loading the thread…"));
    answer_both(
        &cx.host(),
        rooms_alone(|query| match query {
            Asked::Talk(conversations::Query::Thread { .. }) => {
                Err(view::host::Error::new("refused", "the thread is gone"))
            }
            query => Ok(chat_reply(query)),
        }),
    );
    thread(&mut cx, &view, 1);
    assert!(cx.has_text("the thread is gone"));
    answer_both(&cx.host(), rooms_alone(|query| Ok(chat_reply(query))));
    cx.simulate_click("chat-messages-retry");
    cx.run_until_parked();
    assert!(cx.has_text("No replies yet"));
}

#[test]
fn details_name_the_channel_its_facts_members_and_the_owners_actions() {
    let (mut cx, _) = in_general();
    cx.simulate_click("Channel details");
    assert!(cx.find("chat-details-page").is_some());
    assert!(
        cx.has_text("Open · created 1 Jan 1970 · owner eddy"),
        "{:?}",
        cx.texts()
    );
    assert!(cx.has_text("No members added. An open channel needs none."));
    for label in [
        "Add a member…",
        "Channel actions",
        "Rename channel",
        "Archive channel",
    ] {
        assert!(cx.has_text(label), "{label}");
    }
}

#[test]
fn a_reader_who_does_not_own_the_channel_has_no_owners_actions() {
    let (mut cx, view) = in_general();
    general_is(&mut cx, &view, |general| {
        general.channel.owner = Principal::Account(9)
    });
    cx.simulate_click("Channel details");
    assert!(!cx.has_text("Channel actions") && !cx.has_text("Add a member…"));
}

#[test]
fn the_owners_sheets_add_and_rename_and_back_closes_a_sheet_first() {
    let (mut cx, _) = in_general();
    cx.simulate_click("Channel details");
    cx.simulate_click("Add a member…");
    assert!(matches!(
        cx.node("chat-details-sheet"),
        wire::Node::Sheet { .. }
    ));
    assert!(cx.has_text("account 10"), "the people not seated");
    cx.simulate_back();
    assert!(cx.find("chat-details-sheet").is_none());
    assert!(cx.find("chat-details-page").is_some());
    cx.simulate_click("Add a member…");
    cx.simulate_click("chat-details-person-10");
    cx.run_until_parked();
    assert!(matches!(
        chat_sent(&cx).pop(),
        Some(Op::SetMembership { member: true, .. })
    ));
    cx.simulate_click("Rename channel");
    cx.simulate_input("chat-details-rename/name", "lobby");
    cx.simulate_click("chat-details-rename/submit");
    cx.run_until_parked();
    assert!(matches!(
        chat_sent(&cx).pop(),
        Some(Op::RenameChannel { name, .. }) if name == "lobby"
    ));
}

#[test]
fn the_add_and_rename_fields_send_on_the_keyboards_return() {
    let (mut cx, _) = in_general();
    cx.simulate_click("Channel details");
    cx.simulate_click("Add a member…");
    cx.simulate_input("chat-details-add/account", "10");
    cx.simulate_submit("chat-details-add/account");
    cx.run_until_parked();
    assert!(cx.find("chat-details-sheet").is_none());
    assert!(matches!(
        chat_sent(&cx).pop(),
        Some(Op::SetMembership { member: true, .. })
    ));
    cx.simulate_click("Rename channel");
    cx.simulate_input("chat-details-rename/name", "lobby");
    cx.simulate_submit("chat-details-rename/name");
    cx.run_until_parked();
    assert!(cx.find("chat-details-sheet").is_none());
    assert!(matches!(
        chat_sent(&cx).pop(),
        Some(Op::RenameChannel { name, .. }) if name == "lobby"
    ));
}

#[test]
fn a_number_that_is_no_account_leaves_the_add_sheet_open() {
    let (mut cx, _) = in_general();
    cx.simulate_click("Channel details");
    cx.simulate_click("Add a member…");
    cx.simulate_input("chat-details-add/account", "ada");
    cx.simulate_click("chat-details-add/submit");
    cx.run_until_parked();
    assert!(
        cx.find("chat-details-add/account").is_some(),
        "the sheet stays"
    );
    assert!(submitted(&cx).is_empty() && cx.find("chat-room-notice").is_none());
}

#[test]
fn a_rename_to_the_name_it_has_sends_nothing() {
    let (mut cx, _) = in_general();
    cx.simulate_click("Channel details");
    cx.simulate_click("Rename channel");
    cx.simulate_input("chat-details-rename/name", "General");
    cx.simulate_click("chat-details-rename/submit");
    cx.run_until_parked();
    assert!(submitted(&cx).is_empty());
}

#[test]
fn details_say_they_are_loading_until_the_channel_and_members_land() {
    let (mut cx, view) = in_general();
    cx.simulate_click("Channel details");
    cx.update(&view, |chat, _, cx| {
        chat.room.as_mut().expect("a room is open").members = Loadable::Idle;
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.has_text("Loading members…"));
    cx.update(&view, |chat, _, cx| {
        chat.channels = Loadable::Idle;
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.has_text("Loading the channel…"));
}

#[test]
fn the_owner_removes_a_member_from_their_sheet() {
    let (mut cx, view) = in_general();
    cx.update(&view, |chat, _, cx| {
        chat.room.as_mut().unwrap().members = Loadable::Ready(vec![::chat::MemberRow {
            principal: Principal::Account(10),
            height: 1,
            time: 0,
        }]);
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    cx.simulate_click("Channel details");
    cx.simulate_click("chat-details-member-<@10>");
    assert!(cx.has_text("Remove from this channel"));
    cx.simulate_click("chat-details-remove");
    cx.run_until_parked();
    assert!(matches!(
        chat_sent(&cx).pop(),
        Some(Op::SetMembership { member: false, .. })
    ));
}

#[test]
fn the_owner_removes_themselves_from_their_own_row() {
    let (mut cx, view) = in_general();
    cx.update(&view, |chat, _, cx| {
        chat.room.as_mut().unwrap().members = Loadable::Ready(vec![::chat::MemberRow {
            principal: Principal::Account(7),
            height: 1,
            time: 0,
        }]);
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    cx.simulate_click("Channel details");
    cx.simulate_click("chat-details-member-<@7>");
    assert!(cx.has_text("Remove from this channel"), "{:?}", cx.texts());
    cx.simulate_click("chat-details-remove");
    cx.run_until_parked();
    assert!(matches!(
        chat_sent(&cx).pop(),
        Some(Op::SetMembership {
            principal: Principal::Account(7),
            member: false,
            ..
        })
    ));
}

#[test]
fn every_screen_and_sheet_fits_a_phone() {
    let (mut cx, view) = phone();
    testing::sweep(&mut cx, |cx| {
        assert!(cx.find("chat-rooms-page").is_some());
        cx.simulate_click("Search");
        cx.simulate_input("search", "hello");
        cx.simulate_submit("search");
        cx.run_until_parked();
        cx.simulate_back();
        cx.simulate_click("New channel");
        cx.simulate_back();
        cx.simulate_click("chat-rooms-new-dm");
        cx.simulate_input("chat-dm-pick-search", "ad");
        cx.simulate_back();
        cx.simulate_click("chat-rooms-channel-general");
        cx.run_until_parked();
        cx.simulate_input("draft-general/editor", "@ad");
        cx.simulate_input("draft-general/editor", "");
        long_press(cx, "chat-message-m1-row");
        cx.simulate_click("All reactions");
        cx.simulate_back();
        long_press(cx, "chat-message-m1-row");
        cx.simulate_click("Edit message");
        cx.simulate_click("Stop editing");
        long_press(cx, "chat-message-m1-row");
        cx.simulate_click("Delete message");
        cx.simulate_click("Cancel");
        long_press(cx, "chat-message-m2-row");
        cx.simulate_click("Reply in thread");
        cx.run_until_parked();
        cx.simulate_back();
        cx.simulate_click("Channel details");
        cx.simulate_click("Add a member…");
        cx.simulate_back();
        cx.simulate_click("Rename channel");
        cx.simulate_back();
        cx.simulate_back();
        cx.simulate_back();
        cx.simulate_click("chat-rooms-dm-8");
        cx.run_until_parked();
        cx.simulate_back();
        view.read(|chat| assert!(chat.room.is_none()));
    });
}

#[test]
fn a_finger_draws_the_phone_tree_and_a_pointer_the_desktop() {
    let (mut cx, _) = phone();
    assert!(cx.find("chat-rooms-page").is_some() && cx.find("chat-sidebar").is_none());
    cx.simulate_touch(false);
    assert!(cx.find("chat-sidebar").is_some() && cx.find("chat-rooms-page").is_none());
}

fn parent<'a>(node: &'a wire::Node, key: &str) -> Option<&'a wire::Node> {
    node.children()
        .iter()
        .find_map(|child| match child.key() == Some(key) {
            true => Some(node),
            false => parent(child, key),
        })
}

fn placed(cx: &mut TestAppContext) {
    cx.simulate_bounds("chat-pane", (0., 0.), (390., 844.));
}

#[test]
fn at_lists_every_match_in_the_room_above_the_band() {
    let (mut cx, _) = in_general();
    knowing(
        &cx,
        (0..40).map(|n| account(person(100 + n, &format!("ann{n:02}")))),
    );
    let written = (100..140u64).map(|n| identity::tables::ACCOUNTS.key(&n));
    let identity = cx.host().stream::<Changes<Identity>>();
    identity.send(block(9, written.collect()));
    cx.run_until_parked();
    placed(&mut cx);
    cx.simulate_input("draft-general/editor", "@ann");
    let Some(wire::Node::UniformList { count, .. }) = cx.find("draft-general/mentions") else {
        panic!("the matches are a list: {:?}", cx.texts())
    };
    assert_eq!(*count, 40, "every match, not the first six");
    let list = cx.style("draft-general/mentions");
    let most = view::Rems(design::TOUCH.row.0 * mention_view::MENU_ROWS);
    assert_eq!(list.size.height, Some(most.into()), "twelve rows show");
    let frame = cx.style("draft-general/mention-menu");
    assert_eq!(frame.inset.bottom, Some(view::relative(1.).into()));
    let dense = cx.dense().to_vec();
    view::testing::assert_fits(cx.root(), cx.styles(), &dense, 390., &design::TOUCH);
}

#[test]
fn at_offers_people_and_agents_and_no_program() {
    let (mut cx, _) = in_general();
    placed(&mut cx);
    cx.simulate_input("draft-general/editor", "@");
    let Some(wire::Node::UniformList { count, .. }) = cx.find("draft-general/mentions") else {
        panic!("the choices are a list: {:?}", cx.texts())
    };
    assert_eq!(
        *count, 7,
        "@channel, @all, @here and @agents, then eddy, reviewer and ada"
    );
    assert!(cx.find("draft-general/mention/@here").is_some());
    assert!(cx.find("draft-general/mention/<@10>").is_some());
    assert!(cx.find("draft-general/mention/<@9>").is_none());
    cx.simulate_input("draft-general/editor", "@fo");
    assert!(cx.find("draft-general/mentions").is_none());
}

#[test]
fn a_reader_a_channels_policy_lists_has_its_actions_and_its_row_says_whose_it_is() {
    let (mut cx, view) = in_general();
    general_is(&mut cx, &view, |general| {
        general.channel.owner = Principal::Account(9)
    });
    let team = a_policy(
        3,
        9,
        "Team",
        ownership::Writers::Listed(vec![ownership::Party::Account(7)]),
    );
    let general = chat::tables::CHANNELS.key(&"general".to_owned());
    owned(&cx, general, 9, team.clone(), vec![team]);
    cx.simulate_click("Channel details");
    cx.run_until_parked();
    assert!(cx.has_text("forge and eddy"), "{:?}", cx.texts());
    for label in ["Add a member…", "Channel actions", "Rename channel"] {
        assert!(cx.has_text(label), "{label}");
    }
}

#[test]
fn the_channels_owner_on_record_decides_not_the_owner_the_row_names() {
    let (mut cx, _) = in_general();
    let close = a_policy(4, 9, "Close", ownership::Writers::Owner);
    let general = chat::tables::CHANNELS.key(&"general".to_owned());
    owned(&cx, general, 9, close.clone(), vec![close]);
    cx.simulate_click("Channel details");
    cx.run_until_parked();
    assert!(cx.has_text("Only forge"), "{:?}", cx.texts());
    assert!(!cx.has_text("Channel actions") && !cx.has_text("Add a member…"));
}

// On the phone too, a typed table and heading draw as the shared ones.
#[test]
fn a_typed_table_and_heading_draw_as_the_shared_ones_on_the_phone() {
    let (mut cx, view) = in_general();
    let text = "# Footprint\n| share | idle |\n|---|---|\n| total | 104.8 |";
    rows_are(&mut cx, &view, vec![parsed_row(1, 7, text)]);
    assert!(
        cx.find("chat-message-m1-block-0-h").is_some(),
        "{:?}",
        cx.texts()
    );
    assert!(cx.find("chat-message-m1-block-1-table").is_some());
    assert!(cx.has_text("104.8") && !cx.has_text("| total | 104.8 |"));
}

#[test]
fn a_bare_links_text_shows_under_its_message_on_the_phone_that_draws_no_embed() {
    let (mut cx, view) = in_general();
    cx.update(&view, |chat, _, _| chat.host_draws_embeds = false);
    let link = "duck://testnet-0a1b2c3d/egress/fs/notes.txt";
    cx.host().handle::<view::methods::LinkRead>(|_| {
        Ok(view::methods::LinkContent {
            status: 200,
            content_type: Some("text/plain".to_owned()),
            total: Some(15),
            body: b"a shared note\n\n".to_vec(),
            next: None,
        })
    });
    let _changes = cx.host().stream::<view::methods::NamedChanges>();
    rows_are(&mut cx, &view, vec![parsed_row(1, 7, link)]);
    cx.run_until_parked();
    assert!(
        cx.texts().iter().any(|text| text.contains("a shared note")),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn a_page_link_alone_on_its_line_draws_the_page_on_the_phone() {
    let (mut cx, view) = in_general();
    let page = "duck://testnet-0a1b2c3d/files/shared/artifacts/plan.html";
    rows_are(&mut cx, &view, vec![parsed_row(1, 7, page)]);
    assert_eq!(
        unfolded(&mut cx, "chat-message-m1-block-0-embed-0").as_deref(),
        Some(page)
    );
}

#[test]
fn a_page_link_another_network_sends_stays_a_link_on_the_phone_and_ours_draws_the_page() {
    let (mut cx, view) = in_general();
    let page = "duck://testnet-0a1b2c3d/files/shared/artifacts/plan.html";
    let theirs = MsgRow {
        author: Principal::Account(chat::FOREIGN | 7),
        ..parsed_row(2, 7, page)
    };
    rows_are(&mut cx, &view, vec![parsed_row(1, 7, page), theirs]);
    assert_eq!(
        unfolded(&mut cx, "chat-message-m1-block-0-embed-0"),
        Some(page.to_owned())
    );
    assert_eq!(unfolded(&mut cx, "chat-message-m2-block-0-embed-0"), None);
    assert!(cx.find("chat-message-m2-block-0").is_some());
}

// `CHAT_SCREEN_EXPORT=1` writes the same room as the phone draws it.
#[test]
fn export_markdown_phone_screens() {
    let Some(out) = ::view::testing::screens("CHAT_SCREEN_EXPORT", "chat/fixtures") else {
        return;
    };
    let (mut cx, view) = in_general();
    rows_are(&mut cx, &view, vec![parsed_row(1, 7, TYPED_TABLE)]);
    std::fs::write(
        out.join("markdown-phone.json"),
        serde_json::to_vec(&cx.whole_frame()).unwrap(),
    )
    .unwrap();
    let (width, height) = cx.viewport();
    let listed = serde_json::json!([{ "name": "markdown-phone", "width": width as u32, "height": height as u32, "theme": "light" }]);
    std::fs::write(
        out.join("markdown-phone-manifest.json"),
        serde_json::to_vec_pretty(&listed).unwrap(),
    )
    .unwrap();
}

#[test]
fn a_refusal_on_a_phone_reads_whole_on_a_tap_and_its_cross_lets_it_go() {
    let (mut cx, view) = in_general();
    cx.host()
        .refuse::<Submit<::conversations::Conversations>>("unauthorized", "not a member");
    cx.simulate_focus("draft-general/editor");
    cx.simulate_input("draft-general/editor", "turned away");
    cx.simulate_click("send");
    cx.run_until_parked();
    assert!(
        cx.has_text("That didn’t go through: not a member"),
        "{:?}",
        cx.texts()
    );
    view.read(|chat| assert!(!chat.drafts["draft-general"].note_whole));
    cx.simulate_click("draft-general/note");
    cx.run_until_parked();
    view.read(|chat| assert!(chat.drafts["draft-general"].note_whole));
    assert!(
        cx.find("draft-general/note").is_some(),
        "a tap reads it, keeps it"
    );
    cx.simulate_click("draft-general/note-dismiss");
    cx.run_until_parked();
    assert!(cx.find("draft-general/note").is_none(), "{:?}", cx.texts());
    view.read(|chat| assert!(chat.drafts["draft-general"].note.is_empty()));
}

#[test]
fn concurrent_thread_catchup_and_paging_keep_one_row_per_message() {
    for paging_first in [false, true] {
        let (mut cx, view) = in_general();
        answer_both(
            &cx.host(),
            rooms_alone(|query| {
                Ok(match query {
                    Asked::Talk(conversations::Query::Thread { .. }) => {
                        Answer::Talk(conversations::Reply::Thread {
                            root: None,
                            replies: page(
                                (4..=5)
                                    .map(|seq| MsgRow {
                                        thread: Some(1),
                                        ..row(seq, 8, "reply")
                                    })
                                    .collect(),
                            ),
                        })
                    }
                    query => chat_reply(query),
                })
            }),
        );
        cx.update(&view, |chat, _, cx| {
            chat.room.as_mut().unwrap().threads.insert(
                1,
                crate::Thread {
                    root: 1,
                    replies: super::ready(vec![MsgRow {
                        thread: Some(1),
                        ..row(3, 8, "reply")
                    }]),
                    has_more: true,
                    next: Some(conversations::replies_after(&room_key("general"), 1, 3)),
                    ..Default::default()
                },
            );
            chat.settle(crate::settle::Moved::ALL, cx);
            cx.notify();
            if paging_first {
                chat.load_more_replies(1, cx);
                chat.reread_thread(1, true, cx);
            } else {
                chat.reread_thread(1, true, cx);
                chat.load_more_replies(1, cx);
            }
        });
        cx.run_until_parked();
        view.read(|chat| {
            assert_eq!(
                chat.messages(Pane::Thread(1))
                    .iter()
                    .map(|row| row.seq)
                    .collect::<Vec<_>>(),
                vec![1, 3, 4, 5]
            )
        });
    }
}

#[test]
fn a_code_block_naming_no_language_opens_on_its_panel_on_a_phone() {
    let (mut cx, view) = in_general();
    super::rich::a_code_block_opens_on_its_panel_unless_it_names_a_language(&mut cx, &view);
}
