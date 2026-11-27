//! Revoked accounts, an agent's and a user's: no picker offers one and no member list seats
//! one, and a direct room with one stays, its name marked "(revoked)".
use super::*;

const GONE: u64 = 11;
const LEFT: u64 = 12;

fn opened_with_gone() -> (TestAppContext, Entity<Chat>) {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    let gone = account(chat::Profile {
        kind: chat::Kind::Program {
            script: None,
            manager: 7,
            category: chat::Category::Agent,
            standing: chat::Standing::Revoked,
        },
        ..person(GONE, "gone")
    });
    knowing(
        &cx,
        roster()
            .into_iter()
            .chain([gone, revoked_user(LEFT, "j733-we")]),
    );
    let direct = chat::dm_channel_id(7, GONE);
    let left = chat::dm_channel_id(7, LEFT);
    answer_both(
        &cx.host(),
        rooms_alone(move |query| {
            Ok(match query {
                Asked::Chat(Query::Channels { .. }) => Answer::Rooms(page(vec![
                    channel("general", "General", 3),
                    channel(&direct, "dm", 1),
                    channel(&left, "dm", 1),
                ])),
                Asked::Chat(Query::Members { .. }) => Answer::Chat(Reply::Members(page(
                    [7, 8, GONE, LEFT]
                        .map(|number| chat::MemberRow {
                            principal: chat::Principal::Account(number),
                            height: 0,
                            time: 0,
                        })
                        .to_vec(),
                ))),
                query => chat_reply(query),
            })
        }),
    );
    let view = cx.open::<Chat>();
    seat(&mut cx);
    cx.run_until_parked();
    (cx, view)
}

#[test]
fn a_revoked_accounts_direct_room_stays_and_says_so() {
    let (cx, _) = opened_with_gone();
    for (peer, named) in [(GONE, "gone (revoked)"), (LEFT, "j733-we (revoked)")] {
        assert!(
            cx.find(&format!("chat-sidebar-dm-{peer}")).is_some(),
            "its past messages stay reachable"
        );
        assert!(cx.has_text(named), "{:?}", cx.texts());
    }
}

#[test]
fn new_message_offers_no_revoked_account() {
    let (mut cx, _) = opened_with_gone();
    cx.simulate_click("chat-sidebar-new-dm");
    assert!(cx.find("chat-dm-pick-8").is_some(), "the active agent");
    assert!(cx.find("chat-dm-pick-10").is_some(), "the user who acts");
    for peer in [GONE, LEFT] {
        assert!(
            cx.find(&format!("chat-dm-pick-{peer}")).is_none(),
            "the revoked {peer}"
        );
    }
}

#[test]
fn a_rooms_members_and_mentions_leave_a_revoked_account_out() {
    let (mut cx, view) = opened_with_gone();
    cx.update(&view, |room, _, cx| room.choose("general".into(), cx));
    cx.run_until_parked();
    view.read(|room| {
        let seated: Vec<_> = room
            .roster()
            .into_iter()
            .map(|(principal, _)| principal)
            .collect();
        assert_eq!(seated, [7, 8].map(chat::Principal::Account));
        let offered: Vec<_> = room
            .mention_choices()
            .into_iter()
            .map(|choice| choice.label)
            .collect();
        assert!(!offered.contains(&"gone".to_owned()), "{offered:?}");
        assert!(!offered.contains(&"j733-we".to_owned()), "{offered:?}");
        assert!(offered.contains(&"ada".to_owned()), "{offered:?}");
    });
}
