//! An ask on the sign-in lane as this node answers it: a key made into its account, a plan's code traded
//! with the verifier that came with it, the account sealed back to this node, and why where there is none.
use abi::role::halo::http::Opened;
use abi::role::halo::{
    Arrived, Event, HTTP_NEXT, HTTP_OPEN, LANE, LaneAsk, PLACEMENT, Placement, SECRETS, SecretAsk,
};
use contract::Kind;
use contract::sign_in::{self, Answer, Begun, DRAWN, Given, Request};
use program::MockHost;

use super::*;

// A node's name is an ed25519 key, and only a key can be sealed to: [7; 32] is none.
pub(super) const NODE: [u8; 32] = [9; 32];
const STREAM: u64 = 7;
const TOKENS: &str = r#"{"access_token":"access","refresh_token":"refresh","expires_in":60}"#;

pub(super) fn placement() -> Vec<u8> {
    abi::encode(&Placement {
        id: 1,
        node: NODE.to_vec(),
        program: contract::PROGRAM.to_owned(),
        code: abi::BlobId::Sha256([0; 32]),
        grants: Vec::new(),
        folder: None,
        by: 15,
        since: 1,
    })
}

struct Went {
    answer: Answer,
    sent: Vec<String>,
    sealed: Vec<Vec<u8>>,
}

fn asked(given: &Given, provider: (u16, &str)) -> Went {
    let event = Event::Lane {
        lane: sign_in::lane(contract::PROGRAM),
        arrived: Arrived::Opened {
            stream: STREAM,
            from: Vec::new(),
            meta: Vec::new(),
        },
    };
    let request = Request {
        sealed: b"asked".to_vec(),
    };
    let mut unread = Some(abi::encode(&request));
    let mut body = Some(provider.1.as_bytes().to_vec());
    let (mut answer, mut sent, mut sealed) = (None, Vec::new(), Vec::new());
    let host = MockHost::placed();
    let (ran, _) = host.run_placed::<crate::ModelHalo>(&event, |call| match call.target.as_str() {
        PLACEMENT => Ok(placement()),
        LANE => match abi::decode(&call.payload).unwrap() {
            LaneAsk::Read { stream: STREAM } => Ok(unread.take().unwrap_or_default()),
            LaneAsk::Write { bytes, .. } => {
                answer = Some(abi::decode(&bytes).unwrap());
                Ok(Vec::new())
            }
            LaneAsk::Finish { .. } => Ok(Vec::new()),
            other => panic!("{other:?}"),
        },
        SECRETS => match abi::decode(&call.payload).unwrap() {
            SecretAsk::Open { .. } => Ok(abi::encode(&abi::encode(given))),
            SecretAsk::Seal { plain, .. } => {
                sealed.push(plain);
                Ok(abi::encode(&b"sealed".to_vec()))
            }
            other => panic!("{other:?}"),
        },
        HTTP_OPEN => {
            sent.push(String::from_utf8_lossy(&call.payload).into_owned());
            Ok(abi::encode(&Opened {
                status: provider.0,
                headers: Vec::new(),
                stream: 1,
            }))
        }
        HTTP_NEXT => Ok(abi::encode(&body.take())),
        other => panic!("{other}"),
    });
    ran.unwrap();
    Went {
        answer: answer.expect("an ask is answered"),
        sent,
        sealed,
    }
}

fn account_in(went: &Went, provider: &str, name: &str) -> Account {
    let (program, json): (String, Vec<u8>) = abi::decode(&went.sealed[0]).unwrap();
    assert_eq!(program, contract::PROGRAM);
    taking::checked(&sealed(provider, name), &json).unwrap()
}

fn coded(begun: &Begun, returned: &str) -> Given {
    begun
        .given(1, "anthropic", "claude", "claude-15-1", returned)
        .unwrap()
}

#[test]
fn a_key_becomes_the_account_its_node_takes_from_whoever_gave_it_alone() {
    let given = Given::Key {
        owner: 1,
        provider: "openai".to_owned(),
        way: "openai-key".to_owned(),
        name: "openai-key-15-1".to_owned(),
        key: "sk-made-up".to_owned(),
    };
    let went = asked(&given, (200, ""));
    let made = Answer::Made {
        base: "https://api.openai.com/v1".to_owned(),
        kind: Kind::Key,
        sealed: b"sealed".to_vec(),
    };
    assert_eq!(went.answer, made);
    let account = account_in(&went, "openai", "openai-key-15-1");
    assert!(matches!(account.auth, Auth::Key { value, .. } if value.ends_with("sk-made-up")));
    let (_, json): (String, Vec<u8>) = abi::decode(&went.sealed[0]).unwrap();
    let copied = contract::Sealed {
        owner: 2,
        ..sealed("openai", "openai-key-15-1")
    };
    let refused = taking::checked(&copied, &json).unwrap_err();
    assert!(refused.contains("not account 2's"), "{refused}");
}

#[test]
fn a_plans_code_is_traded_with_the_verifier_that_came_with_it() {
    let begun = Begun::new(&[3; DRAWN]).unwrap();
    let returned = format!("c0de#{}", begun.state);
    let went = asked(&coded(&begun, &returned), (200, TOKENS));
    let [sent] = went.sent.as_slice() else {
        panic!("a code is traded once: {:?}", went.sent);
    };
    assert!(
        sent.contains("c0de") && sent.contains(&begun.verifier),
        "{sent}"
    );
    assert!(matches!(
        went.answer,
        Answer::Made {
            kind: Kind::Grant,
            ..
        }
    ));
    let account = account_in(&went, "anthropic", "claude-15-1");
    assert!(matches!(account.auth, Auth::Grant(grant) if grant.refresh == "refresh"));
}

#[test]
fn a_code_that_makes_no_account_is_said_with_why() {
    let begun = Begun::new(&[3; DRAWN]).unwrap();
    let returned = format!("c0de#{}", begun.state);
    let expired = r#"{"error_description":"The code has expired"}"#;
    let old = asked(&coded(&begun, &returned), (400, expired));
    assert!(
        matches!(&old.answer, Answer::Failed(why) if why.contains("The code has expired")),
        "{:?}",
        old.answer
    );
    let anothers = asked(&coded(&begun, "c0de#another"), (200, TOKENS));
    assert!(matches!(anothers.answer, Answer::Failed(_)));
    assert!(
        anothers.sent.is_empty(),
        "another sign-in's code goes nowhere"
    );
    assert!(old.sealed.is_empty() && anothers.sealed.is_empty());
}
