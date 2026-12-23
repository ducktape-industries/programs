use super::*;
use view::methods::{
    Call, ChainHeads, ChainTx, Change, Located, NamedChanges, NamedQuery, Outcome, Receipt, Tx,
    TxRef,
};

#[test]
fn an_approved_vote_is_told_at_the_change_that_carries_it_and_no_block_before_it_asks() {
    let (mut cx, chat, _) = opened();
    let heads = cx.host().stream::<ChainHeads>();
    let votes = cx.host().stream::<NamedChanges>();
    let frame = [3; 32];
    let mut first = true;
    cx.host().handle::<ChainTx>(move |ask| {
        assert_eq!(ask.tx, TxRef::Hash(frame));
        assert_eq!(ask.most, 0);
        if std::mem::take(&mut first) {
            return Ok(None);
        }
        let vote = Receipt {
            program: "voter".into(),
            outcome: Outcome::Applied {
                output: abi::encode(&valset::Voted::Enacted),
            },
            nested: vec![],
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
    let motion = valset::Motion::Role {
        role: "chat".into(),
        op: vec![7],
    };
    let cast = abi::encode(&valset::Op::Vote(motion.clone()));
    cx.host().handle::<NamedQuery>(move |call: Call| {
        if call.target != "voter" {
            return Err(Error::new("unsupported", "only the vote is asked about"));
        }
        let motion = motion.clone();
        assert_eq!(call.body, abi::encode(&valset::Query::Decision { motion }));
        let outcome = valset::Outcome::Refused {
            code: "denied".into(),
            why: "cannot change the room rules".into(),
        };
        let decision = valset::Decision { height: 5, outcome };
        Ok(abi::encode(&valset::Reply::Decision(Some(decision))))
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
                Ok(
                    crate::proposals::approval_reply(&host, Some(("voter".into(), cast)), sent)
                        .await,
                )
            },
            move |_, answered, _| *result.borrow_mut() = answered.ok(),
        )
        .detach();
    });
    cx.run_until_parked();
    assert!(answer.borrow().is_none());
    for height in 1..=5 {
        heads.send(tip(height));
    }
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<ChainTx>().len(), 1);
    votes.send(Some(Change {
        height: 5,
        keys: Vec::new(),
    }));
    cx.run_until_parked();
    let approved = answer.take().expect("the vote is answered");
    assert!(!approved.went_through);
    let said = approved.said;
    assert!(crate::words::is_outcome(&said));
    assert!(said.contains("Vote passed, change refused"));
    assert!(said.contains("cannot change the room rules"));
    assert!(said.contains(&abi::hex(&frame)));
    assert!(!said.contains("applied"));
}

fn tip(height: u64) -> view::methods::Head {
    view::methods::Head {
        height,
        ..Default::default()
    }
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
