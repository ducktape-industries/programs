//! Chat on a phone: the Expo app's screens (`ui/phone/`), in their states and
//! through their actions.
use super::*;

/// Boots on a phone and seats a reader: the rooms page, no room open.
pub(super) fn phone() -> (TestAppContext, Entity<Chat>) {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    let view = cx.open::<Chat>();
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    seat(&mut cx);
    (cx, view)
}

pub(super) fn in_general() -> (TestAppContext, Entity<Chat>) {
    let (mut cx, view) = phone();
    cx.simulate_click("chat-rooms-channel-general");
    cx.run_until_parked();
    (cx, view)
}

fn channels_answer(cx: &TestAppContext, reply: fn() -> Result<Vec<ChannelInfo>, String>) {
    answer_both(&cx.host(), move |query| match query {
        Asked::Chat(Query::Rooms { .. }) => reply()
            .map(|rooms| Answer::Rooms(page(rooms)))
            .map_err(|why| view::host::Error::new("refused", &why)),
        query => Ok(chat_reply(query)),
    });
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
        chat.rooms_moved(cx);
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
    use view::methods::{NoticeCount, NoticeCounts, WatchNoticeCounts};
    let (mut cx, _view) = phone();
    assert!(cx.find("chat-rooms-channel-general-unread").is_none());
    cx.host().stream::<WatchNoticeCounts>().send(NoticeCounts {
        counts: vec![NoticeCount {
            conversation: "@ducktape-industries/chat/room/general".into(),
            unread: 1,
        }],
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
    assert!(cx.find("chat-rooms-loading").is_some());
    assert!(cx.is_reading("Reading the rooms"), "{:?}", cx.reading());
    assert!(
        !cx.has_text("Reading the rooms"),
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
    answer_both(&cx.host(), |query| {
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
    });
    cx.simulate_click("Search");
    assert!(cx.find("chat-search-page").is_some());
    assert!(cx.has_text("All rooms"));
    let grows = |cx: &TestAppContext| cx.interactivity("ground").motion.is_some();
    assert!(grows(&cx), "the field comes out of its magnifier");
    cx.simulate_input("search", "hello");
    cx.simulate_submit("search");
    cx.run_until_parked();
    assert!(cx.has_text("Messages") && cx.has_text("2 · newest first"));
    assert!(cx.find("chat-search-hit-general-1").is_some());
    let aria = &cx.interactivity("chat-search-hit-general-1").aria;
    let name = aria.label.as_deref().unwrap_or_default();
    assert!(name.contains(" in "), "{name}");
    assert!(!name.contains("hello"), "{name}");
    assert_eq!(aria.description.as_deref(), Some("hello"));
    cx.simulate_click("chat-search-hit-general-1");
    cx.run_until_parked();
    assert!(cx.find("chat-room-page").is_some());
    cx.simulate_back();
    assert!(
        cx.find("chat-search-page").is_some(),
        "Back returns to the hits"
    );
    assert!(cx.has_text("2 · newest first"));
    assert!(!grows(&cx), "and stands as it was left");
}

#[test]
fn a_room_a_search_found_by_name_opens_over_the_page_and_back_returns_to_it() {
    let (mut cx, _) = phone();
    answer_both(&cx.host(), |query| {
        Ok(match query {
            Asked::Talk(conversations::Query::TextSearch { .. }) => {
                Answer::Talk(conversations::Reply::TextHits(page(Vec::new())))
            }
            query => chat_reply(query),
        })
    });
    cx.simulate_click("Search");
    cx.simulate_input("search", "general");
    cx.simulate_submit("search");
    cx.run_until_parked();
    cx.simulate_click("chat-search-room-general");
    cx.run_until_parked();
    assert!(cx.find("chat-room-page").is_some());
    cx.simulate_back();
    assert!(cx.find("chat-search-page").is_some());
    assert!(cx.find("chat-search-room-general").is_some());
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
    answer_both(&cx.host(), |query| match query {
        Asked::Talk(conversations::Query::TextSearch { .. }) => {
            Err(view::host::Error::new("refused", "too many words"))
        }
        query => Ok(chat_reply(query)),
    });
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
fn more_people_to_invite_stand_in_line_with_the_field_over_them() {
    let (mut cx, _) = phone();
    cx.host().handle::<Ask<Identity>>(|query| {
        let mut reply = known(&roster(), query)?;
        if let identity::Reply::Found(found) = &mut reply {
            found.next = Some(b"two".to_vec());
        }
        Ok(reply)
    });
    cx.simulate_click("New channel");
    cx.simulate_input("chat-create-invite", "ada");
    cx.run_until_parked();
    let edge = cx.style("chat-people-more-row").padding.left;
    assert_eq!(edge, Some(px(0.).into()), "the form keeps its sides");
}

#[test]
fn a_programs_own_account_is_no_one_to_invite_to_a_channel() {
    let (mut cx, _) = phone();
    cx.simulate_click("New channel");
    let mut offers = |typed: &str| {
        cx.simulate_input("chat-create-invite", typed);
        cx.run_until_parked();
        [8, 9, 10].map(|peer| cx.find(&format!("chat-create-invite-{peer}")).is_some())
    };
    assert_eq!(offers("ada"), [false, false, true]);
    assert_eq!(offers("reviewer"), [true, false, false], "an agent");
    assert_eq!(offers("forge"), [false; 3], "forge's own account");
}

#[test]
fn whom_a_letter_more_finds_moves_nothing_under_the_people_to_invite() {
    const FOUND: &str = "chat-create-invite-offers";
    let (mut cx, _) = phone();
    cx.simulate_click("New channel");
    assert!(cx.find(FOUND).is_none(), "nothing is asked");
    let tall = |cx: &TestAppContext| cx.style(FOUND).size.height;
    for typed in ["a", "ada", "nobody by this name"] {
        cx.simulate_input("chat-create-invite", typed);
        cx.run_until_parked();
        assert_eq!(tall(&cx), Some(px(160.).into()), "{typed}");
    }
}

#[test]
fn create_with_no_account_says_why_and_neither_a_tap_nor_return_sends() {
    let (mut cx, view) = phone();
    cx.simulate_click("New channel");
    cx.simulate_input("chat-new-name", "random");
    assert!(!cx.has_text("Create an account to create a channel"));
    let key = cx.host().stream::<view::methods::WatchKey>();
    key.send(view::methods::KeyState::Open("0102".into()));
    form_with(&mut cx, &view, None);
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
            Some(super::MINTED)
        );
    });
}

#[test]
fn a_channel_made_once_its_form_was_left_takes_nobody_to_it_nor_the_next_forms_words() {
    let (mut cx, view) = phone();
    cx.host().never::<Submit<::chat::Chat>>();
    cx.simulate_click("New channel");
    cx.simulate_input("chat-new-name", "random");
    cx.simulate_click("create");
    cx.run_until_parked();
    cx.simulate_back();
    cx.run_until_parked();
    cx.simulate_click("New channel");
    cx.simulate_input("chat-new-name", "design");
    cx.host()
        .handle::<Submit<::chat::Chat>>(|_| Ok(view::testing::applied(Vec::new())));
    cx.host().answer_held::<Submit<::chat::Chat>>();
    cx.run_until_parked();
    view.read(|chat| {
        assert!(chat.room.is_none(), "nobody is moved to it");
        let written = chat.create.as_ref().map(|create| create.name.text());
        assert_eq!(written.as_deref(), Some("design"));
    });
}

fn form_with(cx: &mut TestAppContext, view: &Entity<Chat>, account: Option<u64>) -> Option<String> {
    cx.host().stream::<HostSession>().send(Session {
        account,
        ..session()
    });
    cx.run_until_parked();
    view.read(|chat| chat.create.as_ref().map(|create| create.name.text()))
}

#[test]
fn a_channels_form_stays_while_no_account_is_told_and_goes_with_another_account() {
    let (mut cx, view) = phone();
    cx.simulate_click("New channel");
    cx.simulate_input("chat-new-name", "random");
    for account in [None, Some(7)] {
        let written = form_with(&mut cx, &view, account);
        assert_eq!(written.as_deref(), Some("random"), "{account:?}");
    }
    let (mut back, again) = restored(&cx);
    assert_eq!(form_with(&mut back, &again, Some(10)), None);
    assert_eq!(form_with(&mut cx, &view, Some(10)), None);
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
    let opened = |cx: &TestAppContext| cx.host().visited(view::methods::LinkPlace::Here);
    assert!(opened(&cx).is_empty());
    cx.simulate_click("chat-details-profile");
    cx.run_until_parked();
    assert_eq!(opened(&cx).len(), 1, "the profile is one step in");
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
    assert!(!cx.has_text("Channel actions") && !cx.has_text("Rename channel"));
    assert!(cx.has_text("Add a member…"), "an open channel takes anyone");
    cx.host().stream::<HostSession>().send(Session {
        account: None,
        ..session()
    });
    cx.run_until_parked();
    assert!(!cx.has_text("Add a member…"), "with an account");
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
    cx.host().never::<Submit<::chat::Chat>>();
    cx.simulate_click("chat-details-person-10");
    cx.run_until_parked();
    let adding = |cx: &TestAppContext| cx.interactivity("chat-details-add").aria.busy;
    assert!(adding(&cx), "who was picked is on their way in");
    cx.host()
        .handle::<Submit<::chat::Chat>>(|_| Ok(view::testing::applied(Vec::new())));
    cx.host().answer_held::<Submit<::chat::Chat>>();
    cx.run_until_parked();
    assert!(!adding(&cx));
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
    cx.run_until_parked();
    let add = cx.interactivity("chat-details-add/submit");
    assert_eq!(add.aria.disabled, Some(true));
    cx.simulate_submit("chat-details-add/account");
    cx.run_until_parked();
    assert!(
        cx.find("chat-details-add/account").is_some(),
        "the sheet stays"
    );
    assert!(submitted(&cx).is_empty() && cx.find("chat-room-notice").is_none());
}

#[test]
fn the_add_sheet_says_when_nobody_it_finds_can_be_added() {
    let (mut cx, _) = in_general();
    answer_both(&cx.host(), |query| {
        Ok(match query {
            Asked::Chat(Query::InRoom { accounts, .. }) => Answer::Chat(Reply::InRoom(accounts)),
            query => chat_reply(query),
        })
    });
    cx.simulate_click("Channel details");
    cx.simulate_click("Add a member…");
    for (typed, said) in [
        ("ada", words::ALL_SIT_HERE.said()),
        ("zed", words::NO_ONE_MATCHES.said()),
    ] {
        cx.simulate_input("chat-details-add/account", typed);
        cx.run_until_parked();
        assert!(cx.has_text(said), "{typed}: {:?}", cx.texts());
        assert!(cx.find("chat-details-person-10").is_none());
    }
    cx.host().handle::<Ask<Identity>>(|query| {
        let mut reply = known(&roster(), query)?;
        if let identity::Reply::Found(found) = &mut reply {
            found.next = Some(b"two".to_vec());
        }
        Ok(reply)
    });
    cx.simulate_input("chat-details-add/account", "ada");
    cx.run_until_parked();
    assert!(cx.find("chat-people-more").is_some(), "{:?}", cx.texts());
    let edge = cx.style("chat-people-more-row").padding.left;
    assert_eq!(edge, Some(design::space::BLOCK.into()), "rows to the edge");
    assert!(!cx.has_text(&words::ALL_SIT_HERE), "not everyone was read");
    cx.host().never::<Ask<Identity>>();
    cx.simulate_click("chat-people-more");
    cx.run_until_parked();
    assert!(cx.interactivity("chat-people-more").aria.busy);
    cx.host()
        .refuse::<Ask<Identity>>("unavailable", "no node answered");
    cx.host().answer_held::<Ask<Identity>>();
    cx.run_until_parked();
    assert!(cx.find("chat-people-more-refused").is_some());
    cx.host()
        .handle::<Ask<Identity>>(|query| known(&roster(), query));
    cx.simulate_click("chat-people-more-retry");
    cx.run_until_parked();
    assert!(cx.has_text(&words::ALL_SIT_HERE), "{:?}", cx.texts());
}

#[test]
fn a_rename_to_the_name_it_has_sends_nothing() {
    let (mut cx, _) = in_general();
    cx.simulate_click("Channel details");
    cx.simulate_click("Rename channel");
    cx.simulate_input("chat-details-rename/name", "General");
    cx.run_until_parked();
    let rename = cx.interactivity("chat-details-rename/submit");
    assert_eq!(rename.aria.disabled, Some(true));
    cx.simulate_submit("chat-details-rename/name");
    cx.run_until_parked();
    assert!(submitted(&cx).is_empty());
}

#[test]
fn the_line_under_a_rooms_name_is_said_whole_once_who_joined_is_counted() {
    let (mut cx, _) = phone();
    cx.host().never::<Ask<::chat::Chat>>();
    cx.simulate_click("chat-rooms-channel-general");
    cx.run_until_parked();
    assert!(cx.find("chat-room-page").is_some());
    assert!(!cx.has_text("Open"), "{:?}", cx.texts());
    assert!(cx.has_text("\u{a0}"), "its line is held");
    answer_both(&cx.host(), |query| {
        Ok(match query {
            Asked::Chat(Query::MemberCounts { channel_ids }) => {
                Answer::Chat(Reply::MemberCounts(vec![25; channel_ids.len()]))
            }
            query => chat_reply(query),
        })
    });
    cx.host().answer_held::<Ask<::chat::Chat>>();
    cx.run_until_parked();
    assert!(cx.has_text("25 members · Open"), "{:?}", cx.texts());
}

#[test]
fn details_say_they_are_loading_until_the_channel_and_members_land() {
    let (mut cx, view) = in_general();
    cx.host().never::<Ask<::chat::Chat>>();
    cx.simulate_click("Channel details");
    cx.run_until_parked();
    assert!(cx.is_reading("Reading the members"));
    cx.update(&view, |chat, _, cx| {
        chat.channels = Default::default();
        chat.named = Default::default();
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.is_reading("Reading the channel"));
}

#[test]
fn the_owner_removes_a_member_from_their_sheet() {
    let (mut cx, _) = in_general();
    seating(&cx, &[10]);
    cx.simulate_click("Channel details");
    cx.run_until_parked();
    cx.simulate_click("chat-details-member-<@10>");
    assert!(cx.has_text("Remove from this channel"));
    cx.host().never::<Submit<::chat::Chat>>();
    cx.simulate_click("chat-details-remove");
    cx.run_until_parked();
    assert!(matches!(
        chat_sent(&cx).pop(),
        Some(Op::SetMembership { member: false, .. })
    ));
    assert!(cx.interactivity("chat-details-member-<@10>").aria.busy);
}

#[test]
fn a_members_row_opens_their_profile_past_what_else_the_reader_may_do_to_them() {
    for owner in [7, 9] {
        let (mut cx, view) = in_general();
        seating(&cx, &[10]);
        let close = a_policy(4, owner, "Close", ownership::Writers::Owner);
        let general = chat::owned_key("general");
        owned(&cx, general, owner, close.clone(), vec![close]);
        cx.simulate_click("Channel details");
        cx.run_until_parked();
        cx.simulate_click("chat-details-member-<@10>");
        cx.run_until_parked();
        assert_eq!(cx.find("chat-details-remove").is_some(), owner == 7);
        if owner == 7 {
            cx.simulate_click("chat-details-open-profile");
            cx.run_until_parked();
        }
        assert!(cx.find("chat-details-sheet").is_none());
        let chain = view.read(|chat| chat.session.chain_id.clone());
        let profile = ducklink::mint(&chain, identity_contract::PROGRAM, &["10"]).unwrap();
        let opened = cx.host().visited(view::methods::LinkPlace::Here);
        assert_eq!(opened, [profile]);
    }
}

#[test]
fn the_owner_removes_themselves_from_their_own_row() {
    let (mut cx, _) = in_general();
    seating(&cx, &[7]);
    cx.simulate_click("Channel details");
    cx.run_until_parked();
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
    let general = chat::owned_key("general");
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
    let general = chat::owned_key("general");
    owned(&cx, general, 9, close.clone(), vec![close]);
    cx.simulate_click("Channel details");
    cx.run_until_parked();
    assert!(cx.has_text("Only forge"), "{:?}", cx.texts());
    assert!(!cx.has_text("Channel actions") && !cx.has_text("Rename channel"));
    assert!(cx.has_text("Add a member…"), "an open channel takes anyone");
}

// On the phone too, a typed table and heading draw as the shared ones.

// `CHAT_SCREEN_EXPORT=1` writes the same room as the phone draws it.

fn scrolls(cx: &TestAppContext, key: &str) -> bool {
    format!("{:?}", cx.style(key).overflow.y) == "Some(Scroll)"
}

#[test]
fn what_was_refused_lies_over_the_messages_and_leaves_most_of_a_narrow_pane_in_sight() {
    let (mut cx, view) = in_general();
    cx.update(&view, |chat, _, cx| {
        chat.notice = "Nothing was sent".to_owned();
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.lies_over_content("chat-room-notice"));
    cx.simulate_resize(125., 271.);
    cx.run_until_parked();
    assert!(cx.lies_over_content("chat-room-notice"));
    assert!(scrolls(&cx, "chat-room-notice-over"));
}

#[test]
fn rooms_that_do_not_read_can_be_asked_again_in_a_narrow_pane() {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    channels_answer(&cx, || Err("no".to_owned()));
    let _view = cx.open::<Chat>();
    cx.simulate_touch(true);
    cx.simulate_resize(125., 271.);
    cx.run_until_parked();
    seat(&mut cx);
    cx.run_until_parked();
    assert!(scrolls(&cx, "chat-rooms-unread"));
    assert!(cx.find("chat-rooms-retry").is_some());
}
