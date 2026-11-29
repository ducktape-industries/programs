//! attribution founded beside chat on ducktape's host: a mention, picked or typed as a name,
//! a direct message and a reply in a thread are recorded in the frame that posts them, and a
//! post stands where nothing is recorded.
use super::*;

use attribution::{Kind, Object, Query, Reason, Reply, Source};

const ADA: u64 = 11;
const BO: u64 = 12;

fn apps() -> Vec<Founding> {
    [
        (conversations::PROGRAM, "conversations"),
        (chat::PROGRAM, "chat"),
        (attribution::PROGRAM, "attribution"),
    ]
    .into_iter()
    .map(|(id, name)| founding(id, &program(name)))
    .collect()
}

fn message(id: &str) -> Source {
    Source {
        program: conversations::PROGRAM.into(),
        object: Object {
            kind: conversations::attributed::MESSAGE.into(),
            id: id.into(),
        },
    }
}

fn post(channel: &str, id: &str, text: &str) -> conversations::Op {
    reply(channel, id, text, None)
}

fn reply(channel: &str, id: &str, text: &str, thread: Option<u64>) -> conversations::Op {
    conversations::Op::Post {
        at: conversations::Address::in_thread(chat::room(&channel), thread),
        message_id: id.into(),
        blocks: conversations::parse_message(text),
        in_timeline: false,
    }
}

#[test]
fn chat_reports_mentions_direct_messages_and_thread_replies_to_attribution_as_they_are_posted() {
    deterministic::Runner::default().start(|context| async move {
        let dir = tempfile::tempdir().unwrap();
        let mut net = Net::found_with(context, dir.path(), apps(), Vec::new(), MEMBER_CAP).await;
        let mut accounts = Vec::new();
        for (seed, name) in [(ADA, "Ada"), (BO, "Bo")] {
            let create = identity::Op::Create {
                name: name.into(),
                scheme: Scheme::Ed25519,
            };
            let output = net.apply(&public(seed), identity::PROGRAM, &create).await;
            accounts.push(abi::decode::<u64>(&output).unwrap());
        }
        let [ada, bo] = accounts[..] else { panic!() };
        let create = chat::Op::CreateChannel {
            channel_id: "general".into(),
            name: "general".into(),
            post_policy: chat::PostPolicy::Open,
        };
        net.apply(&public(ADA), chat::PROGRAM, &chat::Op::Discuss)
            .await;
        net.apply(&public(ADA), chat::PROGRAM, &create).await;
        net.apply(
            &public(ADA),
            conversations::PROGRAM,
            &post("general", "m1", &format!("ping <@{bo}>")),
        )
        .await;
        net.apply(
            &public(ADA),
            conversations::PROGRAM,
            &post("general", "m2", "nobody"),
        )
        .await;
        net.apply(
            &public(ADA),
            conversations::PROGRAM,
            &post("general", "m3", "thanks @bo."),
        )
        .await;
        net.apply(
            &public(BO),
            conversations::PROGRAM,
            &reply("general", "t1", "an answer", Some(2)),
        )
        .await;
        let dm = chat::Op::CreateDmChannel {
            counterpart: bo,
            name: "us".into(),
        };
        net.apply(&public(ADA), chat::PROGRAM, &dm).await;
        net.apply(
            &public(BO),
            conversations::PROGRAM,
            &post(&chat::dm_channel_id(ada, bo), "d1", "hi"),
        )
        .await;

        let held = |source| {
            let net = &net;
            async move {
                let Reply::Relations(relations) = net
                    .ask(attribution::PROGRAM, &Query::Relations { source })
                    .await
                else {
                    panic!()
                };
                relations.map(|row| {
                    row.relations
                        .into_iter()
                        .map(|relation| (relation.recipient, relation.reason))
                        .collect::<Vec<_>>()
                })
            }
        };
        assert_eq!(held(message("m1")).await, Some(vec![(bo, Reason::Mention)]));
        assert_eq!(held(message("m2")).await, None);
        assert_eq!(held(message("m3")).await, Some(vec![(bo, Reason::Mention)]));
        let in_thread = Reason::Defined(conversations::attributed::THREAD.into());
        assert_eq!(held(message("t1")).await, Some(vec![(ada, in_thread)]));
        let direct = Reason::Defined(conversations::attributed::DIRECT.into());
        assert_eq!(held(message("d1")).await, Some(vec![(ada, direct)]));
        let asked = Query::ChangesTo {
            recipient: bo,
            page: PageRequest::every(),
        };
        let Reply::Changes(page) = net.ask(attribution::PROGRAM, &asked).await else {
            panic!()
        };
        let kinds: Vec<Kind> = page.items.into_iter().map(|change| change.kind).collect();
        assert_eq!(kinds, [Kind::Added, Kind::Added]);
    });
}
