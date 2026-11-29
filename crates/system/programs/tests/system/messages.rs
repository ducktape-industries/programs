//! Conversations writes a message's point keys and search postings in a chat room; an edit
//! changes only the row, message policy key and postings whose words or tags changed.

use std::collections::BTreeSet;

use super::*;

use conversations::tables::{
    HEADS, MESSAGE_IDS, MESSAGES, POSTED, POSTED_IN, ROOM_WORDS, ROOTS, WORDS,
};

const ADA: u64 = 11;

async fn writes(net: &mut Net, op: &conversations::Op) -> (BTreeSet<Vec<u8>>, Applied) {
    let submission = net.submission(&public(ADA), conversations::PROGRAM, abi::encode(op));
    let applied = net.block(vec![submission]).await;
    let outcome = &applied.submissions[0].outcome;
    assert!(matches!(outcome, Outcome::Applied { .. }), "{outcome:?}");
    let keys = applied.writes.programs[conversations::PROGRAM]
        .keys()
        .cloned()
        .collect();
    (keys, applied)
}

#[test]
fn a_message_writes_its_point_keys_and_postings_and_an_edit_their_delta() {
    deterministic::Runner::default().start(|context| async move {
        let dir = tempfile::tempdir().unwrap();
        let apps = vec![
            founding(conversations::PROGRAM, &program("conversations")),
            founding(chat::PROGRAM, &program("chat")),
        ];
        let mut net = Net::found_with(context, dir.path(), apps, Vec::new(), MEMBER_CAP).await;
        let create = identity::Op::Create {
            name: "Ada".into(),
            scheme: Scheme::Ed25519,
        };
        net.apply(&public(ADA), identity::PROGRAM, &create).await;
        net.apply(&public(ADA), chat::PROGRAM, &chat::Op::Discuss)
            .await;
        let general = chat::Op::CreateChannel {
            channel_id: "general".into(),
            name: "general".into(),
            post_policy: chat::PostPolicy::Open,
        };
        net.apply(&public(ADA), chat::PROGRAM, &general).await;

        let body = "one two three #ship #launch";
        let post = conversations::Op::Post {
            at: conversations::Address::of(chat::room("general")),
            message_id: "m1".into(),
            blocks: conversations::parse_message(body),
            in_timeline: false,
        };
        let (keys, applied) = writes(&mut net, &post).await;
        let room = || chat::room("general").key();
        let row = MESSAGES.key(&(room(), 1u64));
        let asked = identity_contract::Query::OfKey { key: public(ADA) };
        let identity_contract::Reply::Number(Some(ada)) = net.ask(identity::PROGRAM, &asked).await
        else {
            panic!("Ada's key holds an account");
        };
        let author = conversations::Principal::Account(ada);
        let points = BTreeSet::from([
            row.clone(),
            MESSAGE_IDS.key(&"m1".to_owned()),
            HEADS.key(&room()),
            ROOTS.key(&(room(), u64::MAX - 1)),
            POSTED.key(&(room(), author)),
            POSTED_IN.key(&(ada, room())),
        ]);
        let time = u64::MAX - net.time();
        let postings = |words: &[&str]| {
            words
                .iter()
                .flat_map(|word| {
                    let word = word.to_string();
                    [
                        WORDS.key(&(word.clone(), time, u64::MAX - 1, room())),
                        ROOM_WORDS.key(&(room(), word, time, u64::MAX - 1)),
                    ]
                })
                .collect::<BTreeSet<_>>()
        };
        let indexed = postings(&["one", "two", "three", "ship", "launch", "#ship", "#launch"]);
        let mut expected = points;
        expected.extend(indexed);
        assert_eq!(
            keys, expected,
            "a root post writes its point keys and postings"
        );
        let written = &applied.writes.programs[conversations::PROGRAM];
        assert!(written.values().all(Option::is_some));
        let stored = written[&row].clone().unwrap();
        let held = stored
            .windows(body.len())
            .filter(|at| *at == body.as_bytes())
            .count();
        assert_eq!(held, 1, "the row keeps its body once");

        let edit = conversations::Op::Edit {
            resource: chat::room("general"),
            seq: 1,
            blocks: conversations::parse_message("one four #ship #other"),
            base_rev: None,
        };
        let (keys, applied) = writes(&mut net, &edit).await;
        let message = MESSAGE_IDS.key(&"m1".to_owned());
        let removed = postings(&["two", "three", "launch", "#launch"]);
        let added = postings(&["four", "other", "#other"]);
        let mut expected = BTreeSet::from([row, message]);
        expected.extend(removed.iter().cloned());
        expected.extend(added.iter().cloned());
        assert_eq!(
            keys, expected,
            "an edit writes its row, policy key and posting delta"
        );
        let written = &applied.writes.programs[conversations::PROGRAM];
        for key in removed {
            assert!(written[&key].is_none(), "old postings are removed");
        }
        for key in added {
            assert!(written[&key].is_some(), "new postings are inserted");
        }
    });
}
