//! Which login an account is, asked on chain: its provider's own answer goes back sealed to the key the
//! ask names, and why there is none where the node holds no login a provider names.
use abi::role::halo::http::Opened;
use abi::role::halo::{Event, HTTP_NEXT, HTTP_OPEN, LAND, PLACEMENT, SECRETS, SecretAsk};
use contract::login::{Login, Named};
use model::{Generation, LOGINS, NUMBER, State, TO_NAME};
use program::MockHost;

use super::renewal::Chain;
use super::signing_in::NODE;
use super::*;
use crate::login as naming;

const TO: [u8; 32] = [3; 32];

fn named(held: Account) -> (Named, Vec<Vec<u8>>) {
    let key = held.key().unwrap();
    let chain = Chain::of(std::slice::from_ref(&held), State::Ready);
    let ctx = chain.0.exec(MockHost::env(contract::PROGRAM));
    let number = held.registration.unwrap();
    NUMBER.put(&ctx, &key, &Generation { number, added: 1 });
    let asked = Login {
        to: TO,
        named: None,
    };
    LOGINS.put(&ctx, &key, &asked);
    let step = (NODE.to_vec(), key.clone());
    TO_NAME.insert(&ctx, &step);
    drop(ctx);
    let host = MockHost::placed();
    chain.read_by(&host);
    let event = Event::Changed {
        id: naming::FOLLOWED,
        since: 1,
        height: 2,
        writes: vec![(TO_NAME.key(&step), Some(Vec::new()))],
    };
    let accounts = serde_json::to_vec(&[held]).unwrap();
    let mut body = Some(br#"{"account":{"email":"ada@example.org"}}"#.to_vec());
    let mut sealed = Vec::new();
    let mut said = None;
    let (ran, _) = host.run_placed::<crate::ModelHalo>(&event, |call| match call.target.as_str() {
        PLACEMENT => Ok(signing_in::placement()),
        SECRETS => match abi::decode(&call.payload).unwrap() {
            SecretAsk::Get { name } if name == accounts::ACCOUNTS => {
                Ok(abi::encode(&Some(accounts.clone())))
            }
            SecretAsk::Get { .. } => Ok(abi::encode(&None::<Vec<u8>>)),
            SecretAsk::Seal { to, plain } => {
                assert_eq!(to, TO);
                sealed.push(plain);
                Ok(abi::encode(&b"sealed".to_vec()))
            }
            other => panic!("{other:?}"),
        },
        HTTP_OPEN => Ok(abi::encode(&Opened {
            status: 200,
            headers: Vec::new(),
            stream: 1,
        })),
        HTTP_NEXT => Ok(abi::encode(&body.take())),
        LAND => {
            let (_, op): (String, Vec<u8>) = abi::decode(&call.payload).unwrap();
            let Op::ReportLogin { account, to, named } = abi::decode(&op).unwrap() else {
                panic!("an ask is answered");
            };
            assert_eq!((account.key(), account.number), (key.clone(), Some(number)));
            assert_eq!(to, TO);
            said = Some(named);
            Ok(Vec::new())
        }
        other => panic!("{other}"),
    });
    ran.unwrap();
    (said.expect("the ask is answered"), sealed)
}

#[test]
fn a_login_is_named_by_its_provider_and_sealed_to_the_key_asked_with() {
    let login = Account {
        registration: Some(4),
        ..login("https://api.anthropic.com")
    };
    let (said, sealed) = named(login);
    assert_eq!(said, Named::Sealed(b"sealed".to_vec()));
    assert_eq!(sealed, [b"ada@example.org".to_vec()]);
}

#[test]
fn a_key_names_no_login_and_the_ask_is_told_so() {
    let key = Account {
        registration: Some(4),
        ..account("anthropic", "team")
    };
    let (said, sealed) = named(key);
    assert!(matches!(said, Named::Unnamed(_)), "{said:?}");
    assert!(sealed.is_empty());
}
