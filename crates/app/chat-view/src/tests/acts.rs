//! What the sidebar asks chat to do to a room (`host.act_asks`): a rename in the room's details, a
//! delete as the room's archive, each answered once on `host.acted`.
use super::*;
use view::methods::{ActAnswer, ActAsk, Acted, AnswerActed, WatchActAsks};
use view::testing::StreamSender;

fn acting(
    refuses: bool,
) -> (
    TestAppContext,
    Rc<RefCell<Vec<Op>>>,
    StreamSender<WatchActAsks>,
) {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    answer_both(
        &cx.host(),
        rooms_alone(|query| {
            Ok(match query {
                Asked::Chat(Query::Channels { .. }) => {
                    Answer::Rooms(page(vec![channel("general", "General", 3)]))
                }
                query => chat_reply(query),
            })
        }),
    );
    let sent = Rc::new(RefCell::new(Vec::new()));
    let kept = sent.clone();
    cx.host().handle::<Submit<::chat::Chat>>(move |op| {
        kept.borrow_mut().push(op);
        match refuses {
            true => Err(Error::new("refused", "Only its owner may.")),
            false => Ok(view::testing::applied(Vec::new())),
        }
    });
    let asks = cx.host().stream::<WatchActAsks>();
    cx.open::<Chat>();
    seat(&mut cx);
    cx.run_until_parked();
    (cx, sent, asks)
}

fn ask(ask: u64, action: &str) -> ActAsk {
    ActAsk {
        ask,
        item: "general".into(),
        action: action.into(),
    }
}

fn answers(cx: &TestAppContext) -> Vec<ActAnswer> {
    cx.host().requests::<AnswerActed>()
}

#[test]
fn a_rename_opens_the_rooms_name_and_is_answered_once_the_name_lands() {
    let (mut cx, sent, asks) = acting(false);
    asks.send(ask(4, "rename"));
    cx.run_until_parked();
    assert!(
        cx.find("chat-details-name-input").is_some(),
        "the room's details open on its name"
    );
    assert!(
        answers(&cx).is_empty(),
        "nothing is answered before a name is sent"
    );
    cx.simulate_input("chat-details-name-input", "Lobby");
    cx.simulate_click("chat-details-rename-button");
    cx.run_until_parked();
    assert!(matches!(
        sent.borrow().as_slice(),
        [Op::RenameChannel { channel_id, name }] if (channel_id == "general") & (name == "Lobby")
    ));
    assert_eq!(
        answers(&cx),
        [ActAnswer {
            ask: 4,
            outcome: Acted::Done
        }]
    );
}

#[test]
fn a_rename_let_go_by_closing_the_details_is_cancelled() {
    let (mut cx, sent, asks) = acting(false);
    asks.send(ask(5, "rename"));
    cx.run_until_parked();
    cx.simulate_click("chat-room-details");
    cx.run_until_parked();
    assert!(sent.borrow().is_empty());
    assert_eq!(
        answers(&cx),
        [ActAnswer {
            ask: 5,
            outcome: Acted::Cancelled
        }]
    );
}

#[test]
fn a_delete_archives_the_room_and_a_refusal_answers_with_its_reason() {
    let (mut cx, sent, asks) = acting(false);
    asks.send(ask(6, "delete"));
    cx.run_until_parked();
    assert!(matches!(
        sent.borrow().as_slice(),
        [Op::SetChannelArchived { channel_id, archived: true }] if channel_id == "general"
    ));
    assert_eq!(
        answers(&cx),
        [ActAnswer {
            ask: 6,
            outcome: Acted::Done
        }]
    );

    let (mut cx, _, asks) = acting(true);
    asks.send(ask(7, "delete"));
    cx.run_until_parked();
    let answered = answers(&cx);
    assert!(
        matches!(answered.as_slice(), [ActAnswer { ask: 7, outcome: Acted::Refused(why) }] if !why.is_empty()),
        "{answered:?}"
    );
}

#[test]
fn a_direct_room_is_neither_renamed_nor_archived() {
    let (mut cx, sent, asks) = acting(false);
    for (at, action) in [(8, "rename"), (9, "delete")] {
        asks.send(ActAsk {
            ask: at,
            item: "dm-15-17".into(),
            action: action.into(),
        });
    }
    cx.run_until_parked();
    assert!(sent.borrow().is_empty());
    assert!(cx.find("chat-details-name-input").is_none());
    let answered = answers(&cx);
    assert!(
        matches!(
            answered.as_slice(),
            [
                ActAnswer {
                    ask: 8,
                    outcome: Acted::Refused(_)
                },
                ActAnswer {
                    ask: 9,
                    outcome: Acted::Refused(_)
                },
            ]
        ),
        "{answered:?}"
    );
}
