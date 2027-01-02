use super::*;
use crate::proposals::Mine;
use sha2::{Digest, Sha256};
use std::cell::Cell;
use validators_role::{Contract as Validators, WhichVotes};
use view::methods::{
    ChainHeads, ChainTx, Change, Located, NamedChanges, Outcome, Receipt, Tx, TxRef,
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
                output: abi::encode(&validators_role::Voted::Enacted),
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
    let motion = validators_role::Motion::Role {
        role: "chat".into(),
        op: vec![7],
    };
    let cast = abi::encode(&validators_role::Op::Vote(motion.clone()));
    let vote = Sha256::digest(abi::encode(&motion)).to_vec();
    cx.host().fills(abi::role::VALIDATORS, Some("voter"));
    cx.host().handle::<Ask<Validators>>(move |query| {
        let validators_role::Query::Votes { of, .. } = query else {
            panic!("only the vote is asked about: {query:?}");
        };
        assert_eq!(of, WhichVotes::These(vec![vote.clone()]));
        let outcome = validators_role::Outcome::Refused {
            code: "denied".into(),
            why: "cannot change the room rules".into(),
        };
        let decision = validators_role::Decision { height: 5, outcome };
        let stands = validators_role::VoteStands {
            id: vote.clone(),
            motion: None,
            voters: Vec::new(),
            from: None,
            asked: None,
            passed: Some(validators_role::PassedVote {
                asked_by: None,
                at: None,
                decision,
                answered: 5,
                left_out: Vec::new(),
            }),
        };
        Ok(validators_role::Reply::Votes {
            needed: 1,
            page: validators_role::PageResponse {
                height: 5,
                items: vec![Open::of(&stands)],
                next: None,
            },
        })
    });
    let sent = Submitted::Applied {
        frame,
        until: 5,
        output: abi::encode(&validators_role::Voted::Enacted),
    };
    let answer = approved(&mut cx, &chat, "voter", Some(cast), Ok(sent));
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
    let approved = answer.take().expect("the vote is answered").unwrap();
    assert!(!approved.went_through);
    let said = approved.said;
    assert!(crate::words::is_outcome(&said));
    assert!(said.contains("Approved, change refused"));
    assert!(said.contains("cannot change the room rules"));
    assert!(said.contains(&abi::hex(&frame)));
    assert!(!said.contains("applied"));
}

type Reply = Rc<RefCell<Option<Result<crate::proposals::Approved, Mine>>>>;

fn approved(
    cx: &mut TestAppContext,
    chat: &Entity<Conversation>,
    target: &'static str,
    vote: Option<Vec<u8>>,
    answer: Result<Submitted, Error>,
) -> Reply {
    let told = Reply::default();
    let hears = told.clone();
    cx.update(chat, |_, _, cx| {
        let host = cx.host();
        cx.spawn(async move |_, _| {
            let reply = crate::proposals::approval_reply(&host, target, vote, answer).await;
            *hears.borrow_mut() = Some(reply);
        })
        .detach();
    });
    cx.run_until_parked();
    told
}

#[test]
fn an_approved_op_in_doubt_is_told_as_the_last_block_leaves_it() {
    for (carried, outcome) in [(true, "applied"), (false, "didn’t take it in time")] {
        let (mut cx, chat, _) = opened();
        let heads = cx.host().stream::<ChainHeads>();
        let _changes = cx.host().stream::<NamedChanges>();
        let is_carried = Rc::new(Cell::new(false));
        let found = is_carried.clone();
        cx.host().handle::<ChainTx>(move |_| {
            let receipt = Receipt {
                program: "chat".into(),
                outcome: Outcome::Applied { output: vec![] },
                nested: vec![],
                events: vec![],
            };
            Ok(found.get().then(|| Located {
                tx: Tx {
                    receipt: Some(receipt),
                    ..Tx::default()
                },
                ..Located::default()
            }))
        });
        let in_doubt = Submitted::InDoubt {
            frame: [3; 32],
            until: 5,
        };
        let answer = approved(&mut cx, &chat, "chat", None, Ok(in_doubt));
        assert!(answer.borrow().is_none(), "a block may still carry it");
        is_carried.set(carried);
        heads.send(tip(6));
        cx.run_until_parked();
        match answer.take().expect("no block can carry it now") {
            Ok(approved) => {
                assert!(carried & approved.went_through);
                assert!(approved.said.contains(outcome), "{}", approved.said);
            }
            Err(mine) => {
                assert!(!carried, "one that ran is not offered again");
                assert!(
                    matches!(&mine, Mine::Unsent(why) if why.contains(outcome)),
                    "{mine:?}"
                );
            }
        }
    }
}

#[test]
fn an_approved_op_whose_answer_was_lost_is_not_offered_again() {
    let (mut cx, chat, _) = opened();
    let lost = Error::new(view::methods::refusal::REQUEST_CLOSED, "the node went away");
    let answer = approved(&mut cx, &chat, "chat", None, Err(lost));
    let approved = answer.take().expect("told at once");
    let approved = approved.expect("it may have run");
    assert!(!approved.went_through);
    assert!(crate::words::is_outcome(&approved.said));
}

#[test]
fn a_no_on_the_apps_own_question_leaves_the_proposal_as_it_stood() {
    let (mut cx, chat, _) = opened();
    for vote in [None, Some(vec![7])] {
        let declined = Error::new(
            view::methods::refusal::CONSENT_REFUSED,
            "the person did not confirm",
        );
        let answer = approved(&mut cx, &chat, "chat", vote, Err(declined));
        assert_eq!(answer.take(), Some(Err(Mine::Unpressed)));
    }
}

#[test]
fn what_an_approval_posts_is_one_text_whatever_language_who_approved_reads() {
    let posted_by = |language: &str| {
        let (mut cx, chat, _) = opened();
        cx.simulate_locale(&[language]);
        cx.run_until_parked();
        let refused = Submitted::Refused {
            frame: [3; 32],
            until: 5,
            refusal: Error::new(program::code::UNKNOWN_PROGRAM, "ducktape-industries/notes"),
        };
        let answer = approved(&mut cx, &chat, "chat", None, Ok(refused));
        let approved = answer.take().expect("told at once");
        approved.expect("it ran").said
    };
    let english = posted_by("en-GB");
    assert!(english.contains("runs no program"), "{english}");
    assert_eq!(posted_by("ko-KR"), english);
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
    let motion = validators_role::Motion::Role {
        role: "chat".into(),
        op: abi::encode(&expected),
    };
    assert_eq!(bytes, abi::encode(&validators_role::Op::Vote(motion)));
    assert!(vote_view::is_for_a_role(abi::decode(&bytes).unwrap()));
}
