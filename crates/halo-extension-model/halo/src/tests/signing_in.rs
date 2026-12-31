//! An ask on the sign-in lane as this node answers it: a key made into its account, a plan's code traded
//! with the verifier that came with it, the account sealed back to this node, and why where there is none.
use abi::role::halo::http::Opened;
use abi::role::halo::{
    Arrived, Capability, Event, HTTP_NEXT, HTTP_OPEN, LANE, LaneAsk, PLACEMENT, Placement, QUERY,
    QUERY_HERE, SECRETS, SecretAsk,
};
use contract::Kind;
use contract::sign_in::{self, Answer, Begun, DRAWN, Given, Request};
use program::MockHost;

use super::*;
use crate::adapters_here;

// A node's name is an ed25519 key, and only a key can be sealed to: [7; 32] is none.
pub(super) const NODE: [u8; 32] = [9; 32];
const STREAM: u64 = 7;
const TOKENS: &str = r#"{"access_token":"access","refresh_token":"refresh","expires_in":60}"#;

pub(super) fn placement() -> Vec<u8> {
    placed_with(vec![Capability::Secrets])
}

pub(super) fn placed_with(grants: Vec<Capability>) -> Vec<u8> {
    abi::encode(&Placement {
        id: 1,
        node: NODE.to_vec(),
        program: contract::PROGRAM.to_owned(),
        code: abi::BlobId::Sha256([0; 32]),
        grants,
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
        QUERY | QUERY_HERE => adapters_here::answered(call).unwrap(),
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

fn account_in(went: &Went, provider: &str, name: &str, base: &str) -> Account {
    let (program, json): (String, Vec<u8>) = abi::decode(&went.sealed[0]).unwrap();
    assert_eq!(program, contract::PROGRAM);
    taking::checked(&sealed(provider, name), base, &json).unwrap()
}

fn coded(begun: &Begun, returned: &str) -> Given {
    begun
        .given(1, "anthropic", "claude", "claude-15-1", returned)
        .unwrap()
}

fn keyed(provider: &str, way: &str) -> Given {
    Given::Key {
        owner: 1,
        provider: provider.to_owned(),
        way: way.to_owned(),
        name: format!("{way}-15-1"),
        key: "sk-made-up".to_owned(),
    }
}

#[test]
fn a_way_its_provider_does_not_offer_or_a_provider_nothing_calls_is_said_with_why() {
    for (provider, way, said) in [
        (
            "anthropic",
            "nowhere",
            "anthropic offers no way called nowhere",
        ),
        ("gone", "gone-key", "no program of this network calls gone"),
        (
            "llamacpp",
            "llamacpp-server",
            "llamacpp-server takes no key",
        ),
    ] {
        let went = asked(&keyed(provider, way), (200, ""));
        assert_eq!(went.answer, Answer::Failed(said.to_owned()));
        assert!(went.sent.is_empty() && went.sealed.is_empty());
    }
}

#[test]
fn a_key_becomes_the_account_its_node_takes_from_whoever_gave_it_alone() {
    const AT: &str = "https://api.openai.com/v1";
    let went = asked(&keyed("openai", "openai-key"), (200, ""));
    let made = Answer::Made {
        base: AT.to_owned(),
        kind: Kind::Key,
        sealed: b"sealed".to_vec(),
    };
    assert_eq!(went.answer, made);
    let account = account_in(&went, "openai", "openai-key-15-1", AT);
    assert!(matches!(account.auth, Auth::Key { value, .. } if value.ends_with("sk-made-up")));
    let (_, json): (String, Vec<u8>) = abi::decode(&went.sealed[0]).unwrap();
    let copied = contract::Sealed {
        owner: 2,
        ..sealed("openai", "openai-key-15-1")
    };
    let refused = taking::checked(&copied, AT, &json).unwrap_err();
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
    let account = account_in(
        &went,
        "anthropic",
        "claude-15-1",
        "https://api.anthropic.com",
    );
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

#[test]
fn a_page_that_hands_over_a_key_makes_an_account_of_that_key() {
    let begun = Begun::new(&[3; DRAWN]).unwrap();
    let returned = "http://localhost:1456/auth/callback?code=c0de";
    let given = begun
        .given(1, "openrouter", "openrouter", "openrouter-15-1", returned)
        .unwrap();
    let went = asked(&given, (200, r#"{"key":"sk-or-made-up","user_id":"u"}"#));
    let [sent] = went.sent.as_slice() else {
        panic!("a code is traded once: {:?}", went.sent);
    };
    let asked_for = ["c0de", begun.verifier.as_str(), "S256"];
    assert!(asked_for.iter().all(|said| sent.contains(said)), "{sent}");
    let base = "https://openrouter.ai/api/v1";
    let made = Answer::Made {
        base: base.to_owned(),
        kind: Kind::Key,
        sealed: b"sealed".to_vec(),
    };
    assert_eq!(went.answer, made);
    let account = account_in(&went, "openrouter", "openrouter-15-1", base);
    assert!(matches!(account.auth, Auth::Key { value, .. } if value == "Bearer sk-or-made-up"));

    let none = asked(&given, (200, r#"{"key":7,"secret":"sk-or-made-up"}"#));
    assert!(
        matches!(&none.answer, Answer::Failed(why) if !why.contains("made-up")),
        "{:?}",
        none.answer
    );
    let refused = asked(&given, (403, r#"{"error":{"message":"Invalid code"}}"#));
    assert!(
        matches!(&refused.answer, Answer::Failed(why) if why.contains("Invalid code")),
        "{:?}",
        refused.answer
    );
}

#[test]
fn a_code_for_a_way_that_takes_a_key_is_traded_nowhere() {
    let begun = Begun::new(&[3; DRAWN]).unwrap();
    let given = begun
        .given(1, "openai", "openai-key", "openai-key-15-1", "c0de")
        .unwrap();
    let went = asked(&given, (200, TOKENS));
    let said = "openai-key is no sign-in".to_owned();
    assert_eq!(went.answer, Answer::Failed(said));
    assert!(went.sent.is_empty());
}

#[test]
fn a_key_is_made_into_an_account_at_the_address_that_came_with_it() {
    let given = |resource: &str| Given::KeyAt {
        owner: 1,
        provider: "azure".to_owned(),
        way: "azure-key".to_owned(),
        name: "azure-key-15-1".to_owned(),
        key: "sk-made-up".to_owned(),
        blanks: vec![("resource".to_owned(), resource.to_owned())],
    };
    let went = asked(&given("contoso-east"), (200, ""));
    let base = "https://contoso-east.openai.azure.com/openai/v1";
    assert!(
        matches!(&went.answer, Answer::Made { base: at, kind: Kind::Key, .. } if at == base),
        "{:?}",
        went.answer
    );
    let elsewhere = asked(&given("evil.example/"), (200, ""));
    assert!(matches!(elsewhere.answer, Answer::Failed(_)));
    assert!(elsewhere.sealed.is_empty());
}
