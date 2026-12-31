//! What a room's header says of its seal: that this device has not joined it, why this device could
//! not enter its account, that an agent's room says it is not encrypted, and nothing over a person's room read
//! or unsealed; what chat says once its settings started again; and who reads a room.
use chat_sealed::{Beside, Direct, RoomSeal};
use conversations_sealed::{Client as _, Dues, Lost, Standing};

use super::dms::{desk, dm_id, hand, three_dms};
use super::*;
use crate::sealing::{Entering, Read};
use crate::words;

fn stands(cx: &mut TestAppContext, view: &Entity<Chat>, device: Entering, joined: bool) {
    let standing = Standing {
        joined,
        ..Standing::default()
    };
    stands_so(cx, view, device, (standing, Some(Dues::default())));
}

fn stands_so(
    cx: &mut TestAppContext,
    view: &Entity<Chat>,
    device: Entering,
    (standing, dues): (Standing, Option<Dues>),
) {
    cx.update(view, |chat, _, cx| {
        chat.seals.device = device;
        let seal = RoomSeal {
            slot: chat.seals.slot.clone(),
            channel: "general".into(),
            me: 7,
            group: Some(conversations::Group {
                group_id: vec![1],
                epoch: 0,
                leaves: Vec::new(),
                behind: false,
                seated: Vec::new(),
            }),
            there: false,
            standing,
            beside: dues.map(|dues| Beside { dues, afar: None }),
        };
        let seal = std::rc::Rc::new(std::cell::RefCell::new(seal));
        chat.seals.rooms.insert("general".into(), seal);
        cx.notify();
    });
    cx.run_until_parked();
}

#[test]
fn a_room_this_device_has_not_joined_says_a_message_joins_it_on_a_desktop_and_a_phone() {
    for (mut cx, view) in [opened(), super::phone::in_general()] {
        for device in [Entering::Within, Entering::Waiting] {
            stands(&mut cx, &view, device, false);
            assert!(cx.has_text(&words::SEAL_WAITS), "{:?}", cx.texts());
        }
    }
}

#[test]
fn a_room_another_app_on_this_devices_key_reads_says_so_on_a_desktop_and_a_phone() {
    let within = Standing {
        within: true,
        ..Standing::default()
    };
    let own_seat = Dues {
        owed: false,
        may_commit: true,
        lost: Some(Lost::OwnSeat),
    };
    let standings = [
        (Entering::Taken, (Standing::default(), None)),
        (Entering::Within, (within, Some(own_seat))),
    ];
    for (mut cx, view) in [opened(), super::phone::in_general()] {
        for (device, stands) in standings.clone() {
            stands_so(&mut cx, &view, device, stands);
            assert!(cx.has_text(&words::SEAL_TAKEN), "{:?}", cx.texts());
            assert!(!cx.has_text(&words::SEAL_WAITS), "{:?}", cx.texts());
        }
    }
}

#[test]
fn a_sealed_room_this_device_reads_has_no_line_of_its_seal_on_a_desktop_and_a_phone() {
    for (mut cx, view) in [opened(), super::phone::in_general()] {
        stands(&mut cx, &view, Entering::Within, false);
        assert!(cx.find("chat-room-seal").is_some(), "{:?}", cx.texts());
        stands(&mut cx, &view, Entering::Within, true);
        assert!(cx.find("chat-room-seal").is_none(), "{:?}", cx.texts());
    }
}

#[test]
fn a_device_refused_its_account_says_why_over_the_room_with_nothing_pressed() {
    let (mut cx, view) = opened_with(|cx| {
        cx.host()
            .refuse::<view::methods::KeyMls>("wrong_state", "the key store is locked");
    });
    let device = view.read(|chat| chat.seals.device.clone());
    let Entering::Refused(why) = &device else {
        panic!("the key store refused, yet this device is {device:?}");
    };
    assert!(why.to_lowercase().contains("key store is locked"), "{why}");
    let said = words::not_in_the_account(why);
    stands(&mut cx, &view, device, false);
    assert!(cx.has_text(&said), "{:?}", cx.texts());
}

fn in_the_direct_room_of(peer: u64, device: Entering) -> [(TestAppContext, Entity<Chat>); 2] {
    let on_a_desktop = (desk(three_dms(), Vec::new()), "chat-sidebar");
    let on_a_phone = (hand(three_dms(), Vec::new()), "chat-rooms");
    [on_a_desktop, on_a_phone].map(|((mut cx, view), list)| {
        cx.host().never::<view::methods::KeyMls>();
        cx.update(&view, |chat, _, _| chat.seals.device = device.clone());
        cx.simulate_click(&format!("{list}-dm-{peer}"));
        cx.run_until_parked();
        view.read(|chat| assert_eq!(chat.room_id(), dm_id(peer)));
        (cx, view)
    })
}

#[test]
fn a_persons_direct_room_has_no_line_of_its_seal_while_it_is_read_nor_once_it_reads_unsealed() {
    for device in [Entering::Unread, Entering::Within] {
        for (mut cx, view) in in_the_direct_room_of(10, device.clone()) {
            assert!(cx.find("chat-room-seal").is_none(), "{:?}", cx.texts());
            cx.update(&view, |chat, _, cx| {
                let unsealed = Read::Open {
                    sealable: false,
                    peer_live: false,
                    direct: Some(Direct {
                        sealed_only: true,
                        afar: None,
                    }),
                };
                chat.seal_read(dm_id(10), Ok(unsealed), cx);
            });
            cx.run_until_parked();
            assert!(cx.find("chat-room-seal").is_none(), "{:?}", cx.texts());
        }
    }
}

#[test]
fn a_persons_direct_room_says_why_this_device_is_refused_its_account() {
    let why = "the key store is locked".to_owned();
    let said = words::not_in_the_account(&why);
    for (cx, _view) in in_the_direct_room_of(10, Entering::Refused(why)) {
        assert!(cx.has_text(&said), "{:?}", cx.texts());
    }
}

#[test]
fn an_agents_direct_room_says_it_is_not_encrypted_before_its_seal_is_read() {
    let said = words::not_sealed("reviewer");
    for (cx, _view) in in_the_direct_room_of(8, Entering::Within) {
        assert!(cx.has_text(&said), "{:?}", cx.texts());
    }
}

#[test]
fn chat_settings_that_started_again_say_so_until_read_or_put_away_on_a_desktop_and_a_phone() {
    const NOTE: &str = "files-settings/started-again";
    let is_read = [false, true];
    let each = is_read
        .into_iter()
        .flat_map(|is_read| [opened(), super::phone::in_general()].map(|opened| (is_read, opened)));
    for (is_read, (mut cx, view)) in each {
        cx.host().keep(NOTE, &true);
        cx.update(&view, |chat, _, cx| chat.load_kept(cx));
        cx.run_until_parked();
        let said = words::SETTINGS_STARTED_AGAIN.said();
        assert!(cx.has_text(said), "{:?}", cx.texts());
        assert!(cx.lies_over_content("chat-settings-started-again"));
        match is_read {
            true => cx.simulate_seconds(15),
            false => cx.simulate_click("chat-settings-started-again-dismiss"),
        }
        cx.run_until_parked();
        assert!(!cx.has_text(said), "{:?}", cx.texts());
        assert_eq!(cx.host().kept::<bool>(NOTE), None);
    }
}

#[test]
fn a_session_that_was_not_read_says_so_until_one_is_on_a_desktop_and_a_phone() {
    let panes = [opened(), super::phone::phone(), super::phone::in_general()];
    for (mut cx, _view) in panes {
        let sessions = cx.host().stream::<HostSession>();
        sessions.refuse("unavailable", "the key is locked");
        cx.run_until_parked();
        cx.simulate_seconds(15);
        let says_so = |cx: &TestAppContext| cx.find("chat-session-unread").is_some();
        assert!(says_so(&cx), "none is read yet: {:?}", cx.texts());
        sessions.send(session());
        cx.run_until_parked();
        assert!(!says_so(&cx), "{:?}", cx.texts());
    }
}

const MY_KEY: [u8; 32] = [7; 32];
const AN_AGENT: u64 = 1_000;

/// The reader has general open, a members-only room where these alone sit.
fn seated_in_general(
    accounts: Vec<u64>,
    more: impl FnOnce(&TestAppContext),
) -> (TestAppContext, Entity<Chat>) {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    knowing(&cx, Vec::new());
    more(&cx);
    let seat = |principal| chat::MemberRow {
        principal,
        height: 1,
        time: 1,
    };
    let seats: Vec<chat::MemberRow> = (accounts.into_iter())
        .map(Principal::Account)
        .map(seat)
        .collect();
    answer_both(&cx.host(), move |query| {
        Ok(match query {
            Asked::Chat(Query::Rooms { .. }) => {
                let mut room = channel("general", "General", 0);
                room.channel.post_policy = PostPolicy::MembersOnly;
                room.channel.owner = Principal::Account(9);
                Answer::Rooms(page(vec![room]))
            }
            Asked::Chat(Query::Members { .. }) => Answer::Chat(Reply::Members(page(seats.clone()))),
            query => chat_reply(query),
        })
    });
    let view = cx.open::<Chat>();
    super::seat(&mut cx);
    cx.simulate_click("chat-sidebar-channel-general");
    cx.run_until_parked();
    (cx, view)
}

/// This device's MLS key stands in its account, and account 1000 alone is an agent.
fn with_my_device_live(cx: &TestAppContext) {
    use mls_view::mls_keys::{self, Call};
    cx.host()
        .handle::<view::methods::KeyMls>(|ask| match mls_keys::read(&ask.call)? {
            Call::SignatureKey {} => Ok(borsh::to_vec(&MY_KEY).unwrap()),
            Call::Pending { .. } => Ok(borsh::to_vec(&None::<Vec<u8>>).unwrap()),
            Call::Epoch { .. } => Ok(borsh::to_vec(&None::<u64>).unwrap()),
            _ => Err(view::host::Error::new(
                "wrong_state",
                "names its key and keeps no group",
            )),
        });
    let agent = identity::Kind::Program {
        category: identity::Category::Agent,
        manager: 7,
        script: None,
        standing: identity::Standing::Active,
    };
    let profile = move |number| identity::Profile {
        number,
        name: format!("account {number}"),
        kind: match number {
            AN_AGENT => agent.clone(),
            _ => identity::Kind::User,
        },
    };
    cx.host().handle::<Ask<Identity>>(move |query| {
        Ok(match query {
            identity::Query::DeviceEntries {
                account: 7,
                program,
                ..
            } => identity::Reply::Devices(page(vec![identity::Device {
                account: 7,
                key: vec![1],
                kind: identity::DeviceKind::Person,
                entries: vec![identity::DeviceEntry {
                    program,
                    mls_signature_key: MY_KEY,
                    agreement_key: [0; 32],
                    signature: Vec::new(),
                    added_at: 1,
                }],
            }])),
            identity::Query::Get { number } => {
                identity::Reply::Account(Some(account(profile(number))))
            }
            identity::Query::Who { are } => {
                let known = |named| {
                    let identity::Reference::Account(number) = named else {
                        return None;
                    };
                    Some(Open::of(&identity::Known::from(profile(number))))
                };
                identity::Reply::Known(are.into_iter().map(known).collect())
            }
            identity::Query::DeviceGroup { .. } => {
                return Err(view::host::Error::new("wrong_state", "keeps no group"));
            }
            query => return known(&[], query),
        })
    });
}

#[test]
fn a_members_only_room_opens_without_reading_who_sits_in_it() {
    for seated in [2, 300] {
        let (cx, _) = seated_in_general((7..7 + seated).collect(), with_my_device_live);
        let members = cx.host().requests::<Ask<::chat::Chat>>().into_iter();
        let members = members.filter(|query| matches!(query, Query::Members { .. }));
        assert_eq!(members.count(), 0, "{seated} seated");
        let devices = cx.host().requests::<Ask<Identity>>().into_iter();
        let of_others = devices.filter(|query| {
            matches!(query, identity::Query::DeviceEntries { account, .. } if *account != 7)
        });
        assert_eq!(of_others.count(), 0, "{seated} seated");
    }
}

#[test]
fn a_rooms_details_offer_to_seal_it_where_people_alone_sit_in_it() {
    let offered = |accounts: Vec<u64>| {
        let (mut cx, _) = seated_in_general(accounts, with_my_device_live);
        cx.simulate_click("chat-room-details");
        cx.run_until_parked();
        cx.find("chat-details-seal").is_some()
    };
    assert!(offered(vec![7, 8]));
    assert!(
        !offered(vec![7, 8, AN_AGENT]),
        "an agent reads no sealed room"
    );
    assert!(!offered(vec![8, 9]), "the reader sits in it no more");
}

fn seals_begun(cx: &TestAppContext) -> usize {
    use mls_view::mls_keys::{self, Call};
    let asked = cx.host().requests::<view::methods::KeyMls>().into_iter();
    let calls = asked.filter_map(|ask| mls_keys::read(&ask.call).ok());
    calls
        .filter(|call| matches!(call, Call::Found { .. }))
        .count()
}

#[test]
fn a_room_is_sealed_by_a_slide_under_all_that_sealing_does_and_not_by_one_press() {
    for touch in [false, true] {
        let (mut cx, _) = seated_in_general(vec![7, 8], with_my_device_live);
        if touch {
            cx.simulate_touch(true);
            cx.simulate_resize(390., 844.);
            cx.run_until_parked();
        }
        cx.simulate_click(match touch {
            true => "Channel details",
            false => "chat-room-details",
        });
        cx.run_until_parked();
        let asks = |cx: &mut TestAppContext| {
            cx.simulate_click("chat-details-seal");
            cx.run_until_parked();
            assert_eq!(seals_begun(cx), 0, "one press seals it, touch: {touch}");
            let said = cx.has_text(&words::SEAL_CHANNEL_CAPTION);
            assert!(said, "touch {touch}: {:?}", cx.texts());
        };
        asks(&mut cx);
        cx.simulate_click("chat-details-seal-cancel");
        cx.run_until_parked();
        assert_eq!(seals_begun(&cx), 0, "Cancel seals it, touch: {touch}");
        asks(&mut cx);
        cx.simulate_slide_to("chat-details-seal-confirm");
        cx.run_until_parked();
        assert_eq!(seals_begun(&cx), 1, "touch: {touch}");
    }
}

#[test]
fn a_members_only_room_is_read_by_those_seated_in_it_and_not_by_an_owner_who_left() {
    let (mut cx, view) = seated_in_general(vec![7, 8], |_| {});
    let read = Rc::new(RefCell::new(None));
    let kept = read.clone();
    cx.update(&view, |_, _, cx| {
        cx.spawn(async move |_, cx| {
            let readers = crate::member::Rooms::readers(&cx.host(), "general").await;
            *kept.borrow_mut() = Some(readers.unwrap().accounts);
        })
        .detach();
    });
    cx.run_until_parked();
    assert_eq!(*read.borrow(), Some(Some(vec![7, 8])));
}
