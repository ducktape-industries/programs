//! Direct messages on the desktop and the phone: the rooms the reader holds,
//! newest message first, and New message, the picker of whom to write to.
use super::room::claims;
use super::*;

fn dm(peer: u64, head_seq: u64, created_at: u64) -> ChannelInfo {
    let mut info = channel(&chat::dm_channel_id(7, peer), "dm", head_seq);
    info.channel.created_at = created_at;
    info
}

pub(super) fn dm_id(peer: u64) -> String {
    chat::dm_channel_id(7, peer)
}

fn answer(cx: &TestAppContext, rooms: Vec<ChannelInfo>, newest: Vec<(u64, u64)>) {
    answer_both(&cx.host(), move |query| {
        Ok(match query {
            Asked::Chat(Query::Rooms { .. }) => Answer::Rooms(page(rooms.clone())),
            Asked::Talk(messaging_trait::Query::Heads { of, .. }) => spoken(of, |room| {
                let with = |(peer, _): &&(u64, u64)| dm_id(*peer) == room.id;
                newest.iter().find(with).map(|(_, time)| (1, *time))
            }),
            query => chat_reply(query),
        })
    });
}

pub(super) fn desk(
    rooms: Vec<ChannelInfo>,
    newest: Vec<(u64, u64)>,
) -> (TestAppContext, Entity<Chat>) {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    answer(&cx, rooms, newest);
    let view = cx.open::<Chat>();
    seat(&mut cx);
    cx.run_until_parked();
    (cx, view)
}

fn listed(view: &Entity<Chat>) -> Vec<String> {
    view.read(|chat| chat.room_list().ids())
}

pub(super) fn three_dms() -> Vec<ChannelInfo> {
    vec![
        channel("general", "General", 3),
        dm(8, 2, 100),
        dm(10, 0, 500),
        dm(11, 4, 50),
    ]
}

fn search(cx: &mut TestAppContext, view: &Entity<Chat>, text: &str) {
    cx.update(view, |chat, _, cx| {
        chat.dm_pick
            .as_mut()
            .expect("the picker is open")
            .query
            .reset(text);
        cx.notify();
    });
    cx.run_until_parked();
}

#[test]
fn direct_messages_hold_only_the_rooms_the_reader_has() {
    let (mut cx, view) = opened();
    home(&mut cx, &view);
    assert!(cx.find("chat-sidebar-dm-8").is_some(), "the agent's room");
    for (peer, who) in [(9, "forge's account"), (10, "ada"), (7, "the reader")] {
        assert!(
            cx.find(&format!("chat-sidebar-dm-{peer}")).is_none(),
            "{who} has no row"
        );
    }
    let review = "forge:web:3".to_owned();
    assert_eq!(listed(&view), ["general".to_owned(), review, dm_id(8)]);
}

#[test]
fn a_direct_room_whose_peer_has_no_name_yet_is_called_by_their_number() {
    for (narrow, row) in [(false, "chat-sidebar-dm-10"), (true, "chat-rooms-dm-10")] {
        let (mut cx, _) = match narrow {
            true => hand(held(), Vec::new()),
            false => desk(held(), Vec::new()),
        };
        cx.host().never::<Ask<Identity>>();
        answer(&cx, three_dms(), Vec::new());
        cx.host().stand::<::chat::Chat>().moved();
        cx.run_until_parked();
        let called = |cx: &TestAppContext| cx.interactivity(row).aria.label.clone();
        assert_eq!(called(&cx).as_deref(), Some("account 10"));
        assert!(!cx.has_text("account 10"), "{:?}", cx.texts());
        knowing(&cx, roster());
        cx.host().answer_held::<Ask<Identity>>();
        cx.run_until_parked();
        assert_eq!(called(&cx).as_deref(), Some("ada"));
    }
}

#[test]
fn direct_messages_go_newest_first() {
    let (mut cx, view) = desk(three_dms(), vec![(8, 300), (11, 900)]);
    assert_eq!(
        listed(&view),
        ["general".to_owned(), dm_id(11), dm_id(10), dm_id(8)]
    );
    cx.simulate_focus("chat-sidebar-rooms-list");
    cx.simulate_key_down("chat-sidebar-rooms-list", "down");
    assert!(claims(&cx, "chat-sidebar-dm-11"));
    cx.simulate_key_down("chat-sidebar-rooms-list", "down");
    assert!(claims(&cx, "chat-sidebar-dm-10"));
}

#[test]
fn a_new_message_moves_its_room_to_the_top() {
    let (mut cx, view) = desk(three_dms(), vec![(8, 300), (11, 900)]);
    let drawn = cx.renders();
    cx.host().stand::<messaging_trait::Asked>().moved();
    cx.run_until_parked();
    assert_eq!(cx.renders(), drawn, "nothing was said in a direct room");
    answer(&cx, three_dms(), vec![(8, 1_000), (11, 900)]);
    cx.host().stand::<messaging_trait::Asked>().moved();
    cx.run_until_parked();
    assert_eq!(
        listed(&view),
        ["general".to_owned(), dm_id(8), dm_id(11), dm_id(10)]
    );
}

#[test]
fn direct_messages_offers_new_message_with_no_room_under_it() {
    let (cx, view) = desk(vec![channel("general", "General", 3)], Vec::new());
    assert!(cx.find("chat-sidebar-dm-header").is_some());
    assert!(cx.find("chat-sidebar-new-dm").is_some());
    assert_eq!(listed(&view), ["general"]);
}

#[test]
fn new_message_keeps_room_for_the_first_page_and_show_more() {
    for (button, first) in [("chat-rooms-board-new-dm", 7), ("chat-sidebar-new-dm", 8)] {
        let (mut cx, _view) = if button == "chat-rooms-board-new-dm" {
            let (mut cx, view) = super::rooms_board::in_general_at_full_width();
            cx.simulate_click("chat-room-name");
            cx.run_until_parked();
            (cx, view)
        } else {
            let (mut cx, view) = opened();
            home(&mut cx, &view);
            (cx, view)
        };
        cx.host().never::<Ask<Identity>>();
        cx.simulate_click(button);
        cx.run_until_parked();
        let height = |cx: &TestAppContext| cx.style("chat-dm-pick-room").size.height;
        let opening = height(&cx);
        assert!(cx.find("chat-dm-pick-reading").is_some());
        let slot = design::size::CONTROL.0 + design::space::XXS.0;
        let page = view::Rems(20. * slot + design::FURTHER.0);
        assert_eq!(opening, Some(page.into()));
        if first == 8 {
            cx.simulate_input("chat-dm-pick-search", "Per");
            cx.run_until_parked();
            assert_eq!(height(&cx), opening);
        }
        let people: Vec<_> = (first..first + 22)
            .map(|n| account(person(n, &format!("Person {n:02}"))))
            .collect();
        cx.host().handle::<Ask<Identity>>(move |query| {
            let identity::Query::Find { page, .. } = &query else {
                return known(&people, query);
            };
            let limit = page.limit() as usize;
            let mut reply = known(&people, query)?;
            if let identity::Reply::Listed(found) = &mut reply {
                let accounts = &mut found.accounts;
                accounts.next = (accounts.items.len() > limit).then(|| vec![1]);
                accounts.items.truncate(limit);
            }
            Ok(reply)
        });
        cx.host().answer_held::<Ask<Identity>>();
        cx.run_until_parked();
        assert!(cx.find("chat-dm-pick-reading").is_none());
        assert!(cx.find("chat-dm-pick-7").is_none());
        assert!(cx.find("chat-dm-pick-26").is_some());
        assert_eq!(cx.find("chat-dm-pick-27").is_some(), first == 8);
        assert!(cx.find("chat-people-more").is_some());
        assert_eq!(
            height(&cx),
            opening,
            "{button}: the first names move nothing"
        );
        cx.simulate_click("chat-people-more");
        cx.run_until_parked();
        assert!(cx.find("chat-dm-pick-28").is_some());
        assert!(cx.find("chat-people-more").is_none());
        let taller = height(&cx);
        assert!(view::testing::drawn_px(taller) > view::testing::drawn_px(opening));
        cx.simulate_input("chat-dm-pick-search", "Person 10");
        cx.run_until_parked();
        assert!(cx.find("chat-dm-pick-28").is_none());
        assert_eq!(height(&cx), taller);
    }
}

/// What a letter typed finds is said some pictures later: until then the last answer stays, be it
/// people or nobody.
#[test]
fn new_message_shows_what_it_last_found_until_the_text_typed_is_answered() {
    let (mut cx, view) = opened();
    home(&mut cx, &view);
    cx.simulate_click("chat-sidebar-new-dm");
    let typed = |cx: &mut TestAppContext, text: &str, shown: [&str; 2]| {
        for (is_answered, shown) in [false, true].into_iter().zip(shown) {
            match is_answered {
                false => {
                    cx.host().never::<Ask<Identity>>();
                    search(cx, &view, text);
                }
                true => {
                    knowing(cx, roster());
                    cx.host().answer_held::<Ask<Identity>>();
                    cx.run_until_parked();
                }
            }
            for one in ["chat-dm-pick-8", "chat-dm-pick-10", "chat-dm-pick-none"] {
                assert_eq!(cx.find(one).is_some(), one == shown, "{text}: {one}");
            }
            assert!(cx.find("chat-dm-pick-reading").is_none(), "{text}");
        }
    };
    knowing(&cx, roster());
    let height = |cx: &TestAppContext| cx.style("chat-dm-pick-room").size.height;
    let opened_as_tall = height(&cx);
    assert!(view::testing::drawn_px(opened_as_tall).is_some_and(|tall| tall > 0.));
    search(&mut cx, &view, "ad");
    typed(&mut cx, "review", ["chat-dm-pick-10", "chat-dm-pick-8"]);
    typed(&mut cx, "zz", ["chat-dm-pick-8", "chat-dm-pick-none"]);
    typed(&mut cx, "ada", ["chat-dm-pick-none", "chat-dm-pick-10"]);
    assert_eq!(height(&cx), opened_as_tall, "fewer found move nothing");
}

#[test]
fn new_message_stays_as_tall_once_show_more_is_gone_from_under_its_people() {
    let (mut cx, view) = opened();
    home(&mut cx, &view);
    let height = |cx: &TestAppContext| {
        let tall = cx.style("chat-dm-pick-room").size.height;
        view::testing::drawn_px(tall).expect("a height")
    };
    cx.simulate_click("chat-sidebar-new-dm");
    let rows_alone = height(&cx);
    cx.simulate_click("chat-dm-pick-cancel");
    cx.host().handle::<Ask<Identity>>(|query| {
        let mut reply = known(&roster(), query)?;
        if let identity::Reply::Listed(found) = &mut reply {
            found.accounts.next = Some(b"two".to_vec());
        }
        Ok(reply)
    });
    cx.simulate_click("chat-sidebar-new-dm");
    assert!(cx.find("chat-people-more").is_some());
    let tall = height(&cx);
    assert!(tall > rows_alone, "Show more has its room");
    knowing(&cx, roster());
    search(&mut cx, &view, "ad");
    assert!(cx.find("chat-people-more").is_none());
    assert_eq!(height(&cx), tall);
}

#[test]
fn new_message_lists_other_people_and_agents() {
    let (mut cx, view) = opened();
    home(&mut cx, &view);
    cx.simulate_click("chat-sidebar-new-dm");
    assert!(cx.find("chat-dm-pick-card").is_some(), "the picker is open");
    check_choices(&mut cx);
    cx.simulate_click("chat-dm-pick-cancel");
    view.read(|chat| assert!(chat.dm_pick.is_none(), "Cancel closes it"));
}

fn check_choices(cx: &mut TestAppContext) {
    assert!(cx.find("chat-dm-pick-8").is_some(), "the agent");
    assert!(cx.find("chat-dm-pick-8-agent").is_some(), "wears Agent");
    assert!(cx.find("chat-dm-pick-10").is_some(), "ada");
    assert!(cx.find("chat-dm-pick-9").is_none(), "forge's own account");
    assert!(cx.find("chat-dm-pick-7").is_none(), "the reader");
    let type_in = |cx: &mut TestAppContext, text: &str, found: &str| {
        cx.simulate_input("chat-dm-pick-search", text);
        cx.run_until_parked();
        assert!(cx.find(found).is_some(), "{text}: {:?}", cx.texts());
    };
    type_in(cx, "AD", "chat-dm-pick-10");
    assert!(cx.find("chat-dm-pick-8").is_none());
    type_in(cx, "8", "chat-dm-pick-8");
    assert!(cx.find("chat-dm-pick-10").is_none());
    for text in ["forge", "9", "zz"] {
        type_in(cx, text, "chat-dm-pick-none");
    }
}

#[test]
fn a_computer_is_not_a_choice_but_its_room_link_still_explains_who_can_read_it() {
    let name = "machine-22b30b9c";
    for touch in [false, true] {
        let mut cx = TestAppContext::new();
        configure(&mut cx);
        let machine = chat::Profile {
            kind: chat::Kind::Program {
                script: None,
                manager: 7,
                category: chat::Category::Computer,
                standing: chat::Standing::Active,
            },
            ..person(8, name)
        };
        knowing(&cx, [person(7, "eddy"), machine].map(account));
        answer(&cx, held(), Vec::new());
        let view = cx.open::<Chat>();
        cx.simulate_touch(touch);
        if touch {
            cx.simulate_resize(390., 844.);
        }
        seat(&mut cx);
        let list = if touch { "chat-rooms" } else { "chat-sidebar" };
        cx.simulate_click(&format!("{list}-new-dm"));
        for text in [name, "8"] {
            cx.simulate_input("chat-dm-pick-search", text);
            cx.simulate_submit("chat-dm-pick-search");
            cx.run_until_parked();
            assert!(cx.find("chat-dm-pick-none").is_some(), "{:?}", cx.texts());
        }
        if touch {
            cx.simulate_back();
        } else {
            cx.simulate_click("chat-dm-pick-cancel");
        }
        cx.host()
            .stream::<view::methods::HostRoute>()
            .send(dm_id(8));
        cx.run_until_parked();
        view.read(|chat| assert_eq!(chat.room_id(), dm_id(8)));
        assert!(cx.has_text(&words::NOT_ENCRYPTED), "{:?}", cx.texts());
        assert!(!cx.has_text(&words::not_sealed(name)));
    }
}

#[test]
fn choosing_someone_opens_their_room() {
    let (mut cx, view) = opened();
    home(&mut cx, &view);
    cx.simulate_click("chat-sidebar-new-dm");
    cx.simulate_click("chat-dm-pick-10");
    cx.run_until_parked();
    view.read(|chat| {
        assert!(chat.dm_pick.is_none(), "the picker closed");
        assert_eq!(chat.room.as_ref().unwrap().id, dm_id(10));
        assert!(matches!(
            chat.dm_to_open(&dm_id(10)),
            Some(Op::CreateDmChannel {
                counterpart: 10,
                ..
            })
        ));
    });
    assert!(cx.find("chat-dm-pick-card").is_none());
    assert!(cx.find("chat-room-frame").is_some(), "{:?}", cx.texts());
    home(&mut cx, &view);
    assert!(cx.find("chat-sidebar-dm-10").is_none(), "no message yet");
    cx.simulate_click("chat-sidebar-new-dm");
    cx.simulate_input("chat-dm-pick-search", "review");
    cx.simulate_submit("chat-dm-pick-search");
    cx.run_until_parked();
    view.read(|chat| assert_eq!(chat.room.as_ref().unwrap().id, dm_id(8)));
}

fn finds_more_than_it_lists(cx: &TestAppContext) {
    cx.host().handle::<Ask<Identity>>(|query| {
        let mut found = known(&roster(), query)?;
        if let identity::Reply::Listed(listed) = &mut found {
            listed.accounts.next = Some(vec![1]);
        }
        Ok(found)
    });
}

#[test]
fn enter_before_a_refusal_opens_nobody_then_or_once_people_are_found() {
    let (mut cx, view) = opened();
    home(&mut cx, &view);
    finds_more_than_it_lists(&cx);
    cx.simulate_click("chat-sidebar-new-dm");
    cx.host().never::<Ask<Identity>>();
    cx.simulate_input("chat-dm-pick-search", "review");
    cx.simulate_submit("chat-dm-pick-search");
    cx.host()
        .refuse::<Ask<Identity>>("unavailable", "no node answered");
    cx.host().answer_held::<Ask<Identity>>();
    cx.run_until_parked();
    knowing(&cx, roster());
    cx.simulate_click("chat-people-more-retry");
    cx.run_until_parked();
    assert!(cx.find("chat-dm-pick-8").is_some(), "{:?}", cx.texts());
    view.read(|chat| assert!(chat.dm_pick.is_some(), "and not opened"));
}

#[test]
fn enter_before_people_are_found_opens_only_whom_it_was_pressed_for() {
    let (mut cx, view) = opened();
    home(&mut cx, &view);
    finds_more_than_it_lists(&cx);
    cx.simulate_click("chat-sidebar-new-dm");
    cx.host().never::<Ask<Identity>>();
    cx.simulate_input("chat-dm-pick-search", "review");
    cx.simulate_submit("chat-dm-pick-search");
    cx.simulate_input("chat-dm-pick-search", "ad");
    knowing(&cx, roster());
    cx.host().answer_held::<Ask<Identity>>();
    cx.run_until_parked();
    assert!(cx.find("chat-dm-pick-10").is_some(), "ada is found");
    view.read(|chat| assert!(chat.dm_pick.is_some(), "and not opened"));
    cx.simulate_input("chat-dm-pick-search", "review");
    cx.simulate_submit("chat-dm-pick-search");
    cx.run_until_parked();
    view.read(|chat| assert_eq!(chat.room.as_ref().unwrap().id, dm_id(8)));
}

pub(super) fn hand(
    rooms: Vec<ChannelInfo>,
    newest: Vec<(u64, u64)>,
) -> (TestAppContext, Entity<Chat>) {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    answer(&cx, rooms, newest);
    let view = cx.open::<Chat>();
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    seat(&mut cx);
    (cx, view)
}

fn held() -> Vec<ChannelInfo> {
    vec![channel("general", "General", 3), dm(8, 1, 0)]
}

fn drawn_dms(cx: &TestAppContext) -> Vec<String> {
    let drawn = keys_in(cx, "chat-rooms").into_iter();
    let peer = |key: &String| {
        let peer = key.strip_prefix("chat-rooms-dm-")?;
        peer.parse::<u64>().ok()
    };
    drawn.filter(|key| peer(key).is_some()).collect()
}

fn rows(peers: [u64; 3]) -> [String; 3] {
    peers.map(|peer| format!("chat-rooms-dm-{peer}"))
}

#[test]
fn a_phone_lists_the_direct_rooms_the_reader_holds_and_no_people() {
    let (cx, _) = hand(held(), Vec::new());
    assert_eq!(drawn_dms(&cx), ["chat-rooms-dm-8"]);
    assert!(cx.find("chat-rooms-dm-8-agent").is_some(), "wears Agent");
    assert!(!cx.has_text("People"), "{:?}", cx.texts());
    assert!(cx.find("chat-rooms-people-head").is_none());
    assert!(cx.find("chat-rooms-person-10").is_none(), "ada has no row");
}

#[test]
fn a_phone_lists_direct_messages_newest_first_and_a_new_message_moves_its_room_up() {
    let (mut cx, view) = hand(three_dms(), vec![(8, 300), (11, 900)]);
    assert_eq!(drawn_dms(&cx), rows([11, 10, 8]));
    answer(&cx, three_dms(), vec![(8, 1_000), (11, 900)]);
    cx.host().stand::<messaging_trait::Asked>().moved();
    cx.run_until_parked();
    assert_eq!(drawn_dms(&cx), rows([8, 11, 10]));
    assert_eq!(
        listed(&view),
        ["general".to_owned(), dm_id(8), dm_id(11), dm_id(10)]
    );
}

#[test]
fn a_phone_offers_new_message_with_no_direct_room_under_it() {
    let (cx, view) = hand(vec![channel("general", "General", 3)], Vec::new());
    assert!(cx.find("chat-rooms-dms-head").is_some());
    assert!(cx.find("chat-rooms-new-dm").is_some());
    assert!(drawn_dms(&cx).is_empty());
    assert_eq!(listed(&view), ["general"]);
}

#[test]
fn a_phones_new_message_page_lists_other_people_and_agents() {
    let (mut cx, _view) = hand(held(), Vec::new());
    cx.simulate_click("chat-rooms-new-dm");
    assert!(cx.find("chat-dm-pick-page").is_some(), "a page of its own");
    assert!(cx.find("chat-dm-pick-card").is_none(), "not the dialog");
    assert_eq!(
        cx.focused().and_then(|node| node.key()),
        Some("chat-dm-pick-search"),
        "the search takes the keys"
    );
    check_choices(&mut cx);
}

#[test]
fn a_phones_pick_opens_the_room_in_the_pages_place_and_back_returns_to_the_rooms() {
    let (mut cx, view) = hand(held(), Vec::new());
    cx.simulate_click("chat-rooms-new-dm");
    cx.simulate_back();
    assert!(cx.find("chat-rooms-page").is_some(), "Back leaves the page");
    view.read(|chat| assert!(chat.dm_pick.is_none()));
    cx.simulate_click("chat-rooms-new-dm");
    cx.simulate_click("chat-dm-pick-10");
    cx.run_until_parked();
    assert!(cx.find("chat-room-page").is_some());
    view.read(|chat| {
        assert!(chat.dm_pick.is_none(), "the picker closed");
        assert_eq!(chat.room.as_ref().unwrap().id, dm_id(10));
        assert!(matches!(
            chat.dm_to_open(&dm_id(10)),
            Some(Op::CreateDmChannel {
                counterpart: 10,
                ..
            })
        ));
    });
    cx.simulate_back();
    assert!(cx.find("chat-rooms-page").is_some(), "Back returns");
    assert!(cx.find("chat-rooms-dm-10").is_none(), "no message yet");
    cx.simulate_click("chat-rooms-new-dm");
    cx.simulate_input("chat-dm-pick-search", "review");
    cx.simulate_submit("chat-dm-pick-search");
    cx.run_until_parked();
    view.read(|chat| assert_eq!(chat.room.as_ref().unwrap().id, dm_id(8)));
}

const READING: &str = "Reading the channel";
const NOTHING_SAID: &str = "No messages here yet.";
const NOTHING_THERE: &str = "There's nothing at this link.";

fn the_first_message_makes_it(cx: &mut TestAppContext) {
    let mut rooms = held();
    rooms.push(dm(10, 1, 0));
    answer(cx, rooms, Vec::new());
    cx.host().stand::<::chat::Chat>().moved();
    cx.run_until_parked();
}

#[test]
fn a_direct_room_is_headed_by_its_person_and_never_by_its_id() {
    let (mut cx, view) = desk(held(), Vec::new());
    cx.host().never::<Ask<Identity>>();
    cx.update(&view, |chat, _, cx| chat.open_at(dm_id(10), 0, cx));
    cx.run_until_parked();
    let shows_the_id = |cx: &TestAppContext| cx.texts().iter().any(|text| text.contains("dm-"));
    assert!(cx.find("chat-room-title").is_some());
    assert!(!cx.has_text("ada"), "{:?}", cx.texts());
    assert!(!shows_the_id(&cx), "{:?}", cx.texts());
    let writes_to = |cx: &TestAppContext| super::frame::given(cx).writes_to;
    assert_eq!(writes_to(&cx).as_deref(), Some(""));
    knowing(&cx, roster());
    cx.host().answer_held::<Ask<Identity>>();
    cx.run_until_parked();
    assert!(cx.has_text("ada"), "{:?}", cx.texts());
    assert!(!shows_the_id(&cx), "{:?}", cx.texts());
    assert_eq!(writes_to(&cx).as_deref(), Some("ada"));
}

#[test]
fn a_direct_rooms_details_before_its_first_message_name_its_two_people_on_a_desktop() {
    let (mut cx, view) = desk(held(), Vec::new());
    cx.simulate_click("chat-sidebar-new-dm");
    cx.simulate_click("chat-dm-pick-10");
    cx.run_until_parked();
    cx.simulate_click("chat-room-details");
    cx.run_until_parked();
    assert_eq!(
        cx.interactivity("chat-room-details").aria.label.as_deref(),
        Some("Conversation details")
    );
    assert!(cx.has_text(NOTHING_SAID), "{:?}", cx.texts());
    assert!(cx.has_text("People") & cx.has_text("eddy") & cx.has_text("ada"));
    let pair = view.read(|chat| chat.dm_pair());
    assert_eq!(pair, Some([7, 10].map(Principal::Account)));
    assert!(cx.find("chat-details-close").is_some());
    assert!(cx.find("chat-details-notices").is_none());
    the_first_message_makes_it(&mut cx);
    view.read(|chat| assert!(!chat.is_unheld(&dm_id(10))));
    assert!(!cx.has_text(NOTHING_SAID), "{:?}", cx.texts());
    assert!(cx.find("chat-details-notices").is_some());
}

#[test]
fn a_direct_rooms_details_before_its_first_message_name_its_person_on_a_phone() {
    let (mut cx, _) = hand(held(), Vec::new());
    cx.simulate_click("chat-rooms-new-dm");
    cx.simulate_click("chat-dm-pick-10");
    cx.run_until_parked();
    cx.simulate_click("chat-room-details");
    cx.run_until_parked();
    assert!(cx.has_text(NOTHING_SAID), "{:?}", cx.texts());
    assert!(!cx.is_reading(READING));
    assert!(cx.find("chat-details-profile").is_some());
    assert!(cx.find("chat-details-notices-head").is_none());
    the_first_message_makes_it(&mut cx);
    assert!(!cx.has_text(NOTHING_SAID), "{:?}", cx.texts());
    assert!(cx.find("chat-details-notices-head").is_some());
}

fn a_link_to_nothing_leads_to_browse(cx: &mut TestAppContext, view: &Entity<Chat>) {
    cx.update(view, |chat, _, cx| chat.open_at("nowhere".into(), 0, cx));
    cx.run_until_parked();
    assert!(cx.has_text(NOTHING_THERE), "{:?}", cx.texts());
    assert!(cx.find("chat-room-frame").is_none(), "nothing to write to");
    assert!(cx.find("chat-room-details").is_none(), "nothing to tell of");
    view.read(|chat| assert!(!chat.may_post()));
    cx.simulate_click("chat-room-nothing-browse");
    cx.run_until_parked();
    assert!(cx.find("chat-browse-general").is_some(), "{:?}", cx.texts());
    view.read(|chat| assert!(chat.room.is_none()));
}

#[test]
fn a_link_to_nothing_leads_to_browse_on_a_desktop() {
    let (mut cx, view) = desk(held(), Vec::new());
    a_link_to_nothing_leads_to_browse(&mut cx, &view);
}

#[test]
fn a_link_to_nothing_leads_to_browse_on_a_phone() {
    let (mut cx, view) = hand(held(), Vec::new());
    a_link_to_nothing_leads_to_browse(&mut cx, &view);
}

#[test]
fn a_room_gone_while_its_details_stand_says_so_in_them() {
    let (mut cx, view) = hand(held(), Vec::new());
    cx.update(&view, |chat, _, cx| chat.open_at("general".into(), 0, cx));
    cx.run_until_parked();
    cx.simulate_click("chat-room-details");
    answer(&cx, vec![dm(8, 1, 0)], Vec::new());
    cx.host().stand::<::chat::Chat>().moved();
    cx.run_until_parked();
    assert!(cx.has_text(NOTHING_THERE), "{:?}", cx.texts());
    assert!(!cx.is_reading(READING));
    assert!(cx.find("chat-details-profile").is_none());
}

#[test]
fn a_direct_room_whose_person_is_still_being_read_is_never_called_a_link_to_nothing() {
    let (mut cx, view) = hand(held(), Vec::new());
    cx.host().never::<Ask<Identity>>();
    let afar = chat::foreign_dm_channel_id(7, 40, 1);
    cx.update(&view, |chat, _, cx| chat.open_at(afar, 0, cx));
    cx.run_until_parked();
    cx.simulate_click("chat-room-details");
    cx.run_until_parked();
    view.read(|chat| assert!(chat.dm_pair().is_none()));
    assert!(cx.has_text(NOTHING_SAID), "{:?}", cx.texts());
    assert!(!cx.has_text(NOTHING_THERE));
}
