//! Chat writes its message point keys and search postings; edits change only
//! the row, message policy key and postings whose words or tags changed.

use std::collections::BTreeSet;

use super::*;

use chat::tables::{
    HEADS, INDEX_BUILT, MESSAGE_IDS, MESSAGES, POSTED, POSTED_IN, ROOM_WORDS, ROOTS, WORDS,
};

const ADA: u64 = 11;

async fn chat_writes(net: &mut Net, op: &chat::Op) -> (BTreeSet<Vec<u8>>, Applied) {
    let submission = net.submission(&public(ADA), chat::PROGRAM, abi::encode(op));
    let applied = net.block(vec![submission]).await;
    let outcome = &applied.submissions[0].outcome;
    assert!(matches!(outcome, Outcome::Applied { .. }), "{outcome:?}");
    let keys = applied.writes.programs[chat::PROGRAM]
        .keys()
        .cloned()
        .collect();
    (keys, applied)
}

#[test]
fn a_message_writes_its_point_keys_and_postings_and_an_edit_their_delta() {
    deterministic::Runner::default().start(|context| async move {
        let dir = tempfile::tempdir().unwrap();
        let apps = vec![founding(chat::PROGRAM, &program("chat"))];
        let mut net = Net::found_with(context, dir.path(), apps, Vec::new(), MEMBER_CAP).await;
        let create = identity::Op::Create {
            name: "Ada".into(),
            scheme: Scheme::Ed25519,
        };
        net.apply(&public(ADA), identity::PROGRAM, &create).await;
        let general = chat::Op::CreateChannel {
            channel_id: "general".into(),
            name: "general".into(),
            post_policy: chat::PostPolicy::Open,
        };
        net.apply(&public(ADA), chat::PROGRAM, &general).await;

        let body = "one two three #ship #launch";
        let post = chat::Op::PostMessage {
            channel_id: "general".into(),
            message_id: "m1".into(),
            blocks: chat::parse_message(body),
            thread: None,
        };
        let (keys, applied) = chat_writes(&mut net, &post).await;
        let channel = || "general".to_owned();
        let row = MESSAGES.key(&(channel(), 1u64));
        let asked = abi::role::identity::Query::Account(public(ADA));
        let abi::role::identity::Reply::Account(Some(ada)) =
            net.ask(identity::PROGRAM, &asked).await
        else {
            panic!("Ada's key holds an account");
        };
        let author = chat::Principal::Account(ada);
        let points = BTreeSet::from([
            row.clone(),
            MESSAGE_IDS.key(&"m1".to_owned()),
            HEADS.key(&channel()),
            ROOTS.key(&(channel(), u64::MAX - 1)),
            POSTED.key(&(channel(), author)),
            POSTED_IN.key(&(ada, channel())),
        ]);
        let time = u64::MAX - net.time();
        let postings = |words: &[&str]| {
            words
                .iter()
                .flat_map(|word| {
                    let word = word.to_string();
                    [
                        WORDS.key(&(word.clone(), time, u64::MAX - 1, channel())),
                        ROOM_WORDS.key(&(channel(), word, time, u64::MAX - 1)),
                    ]
                })
                .collect::<BTreeSet<_>>()
        };
        let indexed = postings(&["one", "two", "three", "ship", "launch", "#ship", "#launch"]);
        let mut expected = points;
        expected.insert(INDEX_BUILT.key());
        expected.extend(indexed);
        assert_eq!(
            keys, expected,
            "a root post writes its point keys and postings"
        );
        assert!(
            applied.writes.programs[chat::PROGRAM]
                .values()
                .all(Option::is_some)
        );
        let stored = applied.writes.programs[chat::PROGRAM][&row]
            .clone()
            .unwrap();
        let held = stored
            .windows(body.len())
            .filter(|at| *at == body.as_bytes())
            .count();
        assert_eq!(held, 1, "the row keeps its body once");

        let edit = chat::Op::EditMessage {
            channel_id: "general".into(),
            seq: 1,
            blocks: chat::parse_message("one four #ship #other"),
            base_rev: None,
        };
        let (keys, applied) = chat_writes(&mut net, &edit).await;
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
        let writes = &applied.writes.programs[chat::PROGRAM];
        for key in removed {
            assert!(writes[&key].is_none(), "old postings are removed");
        }
        for key in added {
            assert!(writes[&key].is_some(), "new postings are inserted");
        }
    });
}
