use super::*;
use view::methods::{ChainHeads, ChainTx, Head, Located, Outcome, Receipt, Tx, TxRef};

#[test]
fn an_approved_vote_waits_for_its_own_change_before_answering() {
    let (mut cx, chat, _) = opened();
    let heads = cx.host().stream::<ChainHeads>();
    let frame = [3; 32];
    let mut first = true;
    cx.host().handle::<ChainTx>(move |ask| {
        assert_eq!(ask.tx, TxRef::Hash(frame));
        assert_eq!(ask.most, 0);
        if std::mem::take(&mut first) {
            return Ok(None);
        }
        let reply = Receipt {
            program: "voter".into(),
            outcome: Outcome::Applied { output: vec![] },
            nested: vec![],
            events: vec![],
        };
        let refused = Receipt {
            program: "chat".into(),
            outcome: Outcome::Rejected(Error::new("denied", "cannot change the room rules")),
            ..reply.clone()
        };
        let vote = Receipt {
            program: "voter".into(),
            outcome: Outcome::Applied {
                output: abi::encode(&valset::Voted::Enacted),
            },
            nested: vec![refused, reply],
            events: vec![],
        };
        Ok(Some(Located {
            tx: Tx {
                hash: frame,
                target: "voter".into(),
                receipt: Some(vote),
                ..Tx::default()
            },
            ..Located::default()
        }))
    });
    let answer = Rc::new(RefCell::new(None));
    let result = answer.clone();
    cx.update(&chat, |_, _, cx| {
        let host = cx.host();
        cx.land(
            async move {
                let sent = Submitted::Applied {
                    frame,
                    until: 5,
                    output: abi::encode(&valset::Voted::Enacted),
                };
                Ok(crate::proposals::approval_reply(&host, Some("voter"), sent).await)
            },
            move |_, said, _| *result.borrow_mut() = Some(said.unwrap()),
        )
        .detach();
    });
    cx.run_until_parked();
    assert!(answer.borrow().is_none());
    heads.send(Head {
        height: 5,
        ..Head::default()
    });
    cx.run_until_parked();
    let said = answer.take().unwrap();
    assert!(crate::words::is_outcome(&said));
    assert!(said.contains("Vote passed, change refused"));
    assert!(said.contains("cannot change the room rules"));
    assert!(said.contains(&abi::hex(&frame)));
    assert!(!said.contains("applied"));
}

#[test]
fn the_vote_carries_the_exact_room_rules_operation() {
    use borsh_json::Interface;
    use program::schema::interface;
    use serde_json::json;
    let room = Interface::read(&abi::encode(&interface::<chat::Chat>())).unwrap();
    let ballots = Interface::read(&abi::encode(&interface::<valset::Valset>())).unwrap();
    let value = "규칙\n".repeat(100);
    let op = json!({"set_channel_meta": {"channel_id": "pond@1", "key": "rules", "value": value}});
    let payload = room.encode_op(&op).unwrap();
    let bytes = crate::proposals::role_vote(&ballots, "chat", &payload).unwrap();
    let expected = chat::Op::SetChannelMeta {
        channel_id: "pond@1".into(),
        key: "rules".into(),
        value,
    };
    let motion = valset::Motion::Role {
        role: "chat".into(),
        op: abi::encode(&expected),
    };
    assert_eq!(bytes, abi::encode(&valset::Op::Vote(motion)));
    assert!(vote_view::is_role_vote(valset::PROGRAM, &bytes));
    assert!(!vote_view::is_role_vote("chat", &bytes));
}
