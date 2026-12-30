//! Authors in the room, read from identity alone: whom an agent would not
//! answer, said before the reader writes; and the card an author's face or
//! name opens, which sends them a message.
use super::*;
use identity::{Known, Ownership};

fn agent(number: u64, name: &str, calls: Option<&str>) -> chat::Profile {
    chat::Profile {
        kind: chat::Kind::Program {
            script: calls.map(|calls| identity::Script {
                calls: calls.into(),
                config: String::new(),
            }),
            manager: 10,
            category: chat::Category::Agent,
            standing: chat::Standing::Active,
        },
        ..person(number, name)
    }
}

fn agents() -> (TestAppContext, Entity<Chat>) {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    answer_both(&cx.host(), |query| {
        Ok(match query {
            Asked::Chat(Query::Rooms { .. }) => Answer::Rooms(page(vec![
                channel("general", "General", 4),
                channel("dm-7-11", "dm", 0),
                channel("dm-7-12", "dm", 0),
                channel("dm-7-13", "dm", 0),
            ])),
            query => chat_reply(query),
        })
    });
    cx.host().handle::<Ask<Identity>>(|query| {
        let answering = |number, name, answers: Ownership| Known {
            answers: Some(answers),
            ..Known::from(agent(number, name, Some("harness")))
        };
        let bo = Ownership::Listed(vec![identity::Party::Account(14)]);
        let accounts = [
            Known::from(person(7, "eddy")),
            Known::from(person(10, "ada")),
            answering(11, "scout", Ownership::Owner),
            answering(12, "atlas", bo),
            Known::from(agent(13, "sage", None)),
            Known::from(person(14, "bo")),
        ];
        identity_saying(query, |asked| identity_role::mock::found(&accounts, asked))
    });
    let view = cx.open::<Chat>();
    cx.run_until_parked();
    seat(&mut cx);
    cx.simulate_click("chat-sidebar-channel-general");
    cx.run_until_parked();
    (cx, view)
}

#[test]
fn a_dm_header_says_when_the_agent_will_not_reply() {
    let (mut cx, view) = agents();
    assert!(cx.find("chat-room-unanswered").is_none(), "a channel");
    for (peer, line) in [
        (
            11,
            Some("scout answers its manager only. Messages here get no reply."),
        ),
        (
            12,
            Some("atlas answers listed people only. Messages here get no reply."),
        ),
        (13, None),
    ] {
        home(&mut cx, &view);
        cx.simulate_click(&format!("chat-sidebar-dm-{peer}"));
        cx.run_until_parked();
        match line {
            Some(line) => assert!(cx.has_text(line), "{:?}", cx.texts()),
            None => assert!(cx.find("chat-room-unanswered").is_none()),
        }
        assert!(cx.find("chat-room-frame").is_some());
    }
}
