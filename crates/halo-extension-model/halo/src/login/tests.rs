use abi::Scheme;
use contract::login::{self, Request};
use program::Error;

use super::{registrant, signer};

const NODE: &[u8] = b"node";
const KEY: &[u8] = b"person key";
const UNSIGNED: &str = "this ask is not signed by a key that acts as an account";

fn request() -> Request {
    Request {
        account: model::registered(&("anthropic".to_owned(), "claude-18-1".to_owned()), Some(7)),
        to: [5; 32],
        key: KEY.to_vec(),
        signature: b"signature".to_vec(),
    }
}

fn person(number: u64, key: &[u8]) -> identity_contract::Account {
    identity_contract::Account {
        number,
        card: identity_contract::Card {
            name: "person".to_owned(),
            avatar: None,
            bio: None,
            updated_at: 0,
        },
        control: identity_contract::Control::User {
            keys: vec![identity_contract::Key {
                scheme: Scheme::Ed25519,
                key: key.to_vec(),
                label: None,
                added_at: 0,
            }],
        },
    }
}

fn signed_as(
    program: &'static str,
) -> impl FnOnce(Scheme, Vec<u8>, Vec<u8>) -> Result<bool, Error> {
    move |_, statement, signature| {
        let asked = request();
        let message = login::signed(NODE, &asked.account, &asked.to);
        let ours = program::view_sign::statement(program, login::PURPOSE, &message);
        Ok(statement == ours && signature == asked.signature)
    }
}

#[test]
fn an_ask_signed_by_a_key_of_an_account_is_that_accounts() {
    let acting = Some((18, person(18, KEY)));
    let asker = signer("model", NODE, &request(), acting, signed_as("model"));
    assert_eq!(asker.unwrap(), 18);
}

#[test]
fn an_ask_is_refused_unless_a_key_of_an_account_signed_this_models_statement() {
    let refused = |acting, program: &'static str| {
        signer("model", NODE, &request(), acting, signed_as(program))
            .unwrap_err()
            .message
    };
    assert_eq!(refused(None, "model"), UNSIGNED);
    assert_eq!(
        refused(Some((18, person(18, b"another key"))), "model"),
        UNSIGNED
    );
    assert_eq!(
        refused(Some((18, person(18, KEY))), "another-view"),
        UNSIGNED
    );
}

#[test]
fn only_the_account_that_added_a_registration_is_told_its_login() {
    let account = request().account;
    assert!(registrant(18, Some(18), &account).is_ok());
    let another = registrant(16, Some(18), &account).unwrap_err();
    assert_eq!(
        another.message,
        "account 16 did not add anthropic claude-18-1"
    );
    let gone = registrant(18, None, &account).unwrap_err();
    assert_eq!(
        gone.message,
        "anthropic claude-18-1 is no registration of this pool"
    );
}
