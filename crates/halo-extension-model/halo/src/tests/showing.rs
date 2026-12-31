//! A key as its node takes it: shown to its provider before the accounts are held, failed where the
//! provider refuses it, kept where it is taken or its provider gives no answer, left alone where
//! another was put in its place meanwhile, and shown to nobody where a run over it broke or the run is
//! another account's.
use abi::role::halo::http::{Head, Opened};
use abi::role::halo::{
    Event, HOLD, HTTP_NEXT, HTTP_OPEN, LAND, PLACEMENT, QUERY, QUERY_HERE, SECRETS, SecretAsk,
    Seeding,
};
use model::{ACCOUNTS, Generation, Kept, NUMBER, ON_NODE, SEALED, State, WAITING};
use program::MockHost;

use super::renewal::Chain;
use super::signing_in::NODE;
use super::*;
use crate::adapters_here;

const KEY: &str = "sk-made-up";
const OWNER: u64 = 1;
const ADDED: u64 = 4;
/// Another account of the same provider that waits beside it.
const SPARE: u64 = 9;

#[derive(Clone, Copy)]
enum Handed {
    Added,
    Replaced(u64),
    Removed,
    Seeded,
    Broke(&'static str),
}

struct Taken {
    steps: Vec<&'static str>,
    asked: Vec<Head>,
    said: Vec<(Option<u64>, State)>,
    kept: Vec<Account>,
}

fn taken((provided, way): Key, provider: Option<(u16, &str)>, handed: Handed) -> Taken {
    let way = adapters_here::way(provided, way);
    let base = way.base.as_deref().unwrap();
    let chain = Chain::of(&[], State::Ready);
    let held = chain.0.clone();
    let ctx = held.exec(MockHost::env(contract::PROGRAM));
    let row = (
        NODE.to_vec(),
        base,
        contract::Kind::Key,
        OWNER,
        State::Waiting,
    );
    let kept: Kept = abi::decode(&abi::encode(&row)).unwrap();
    let added = |number| Generation { number, added: 1 };
    let step = |name: &str| (NODE.to_vec(), (provided.to_owned(), name.to_owned()));
    for (name, number) in [("team", ADDED), ("spare", SPARE)] {
        let step = step(name);
        ACCOUNTS.put(&ctx, &step.1, &kept);
        NUMBER.put(&ctx, &step.1, &added(number));
        SEALED.put(&ctx, &step.1, &name.as_bytes().to_vec());
        WAITING.insert(&ctx, &step);
        ON_NODE.insert(&ctx, &step);
    }
    let host = MockHost::placed();
    chain.read_by(&host);
    let (id, since, height) = (taking::FOLLOWED, 1, 2);
    let writes = vec![(WAITING.key(&step("team")), Some(Vec::new()))];
    let event = match handed {
        Handed::Added | Handed::Replaced(_) => Event::Changed {
            id,
            since,
            height,
            writes,
        },
        Handed::Removed => Event::Changed {
            id,
            since,
            height,
            writes: vec![(ON_NODE.key(&step("gone")), None)],
        },
        Handed::Seeded => Event::Seeded {
            id,
            since,
            height,
            entries: ["spare", "team"]
                .map(|name| (WAITING.key(&step(name)), Vec::new()))
                .to_vec(),
            after: Seeding::Load,
        },
        Handed::Broke(why) => Event::Unanswered {
            id,
            since,
            height,
            why: why.to_owned(),
            writes,
        },
    };
    let mut body = provider.map(|(_, body)| body.as_bytes().to_vec());
    let mut taken = Taken {
        steps: Vec::new(),
        asked: Vec::new(),
        said: Vec::new(),
        kept: Vec::new(),
    };
    let (ran, _) = host.run_placed::<crate::ModelHalo>(&event, |call| match call.target.as_str() {
        QUERY | QUERY_HERE => adapters_here::answered(call).unwrap(),
        PLACEMENT => Ok(signing_in::placement()),
        SECRETS => match abi::decode(&call.payload).unwrap() {
            SecretAsk::Open { sealed } => {
                let name = String::from_utf8(sealed).unwrap();
                let given = crate::sign_in::Key {
                    name,
                    key: KEY,
                    blanks: &[],
                };
                let account = crate::sign_in::keyed(provided, &way, given).unwrap();
                Ok(abi::encode(&owned(OWNER, account)))
            }
            SecretAsk::Get { .. } => Ok(abi::encode(&None::<Vec<u8>>)),
            SecretAsk::Put { value, .. } => {
                taken.kept = serde_json::from_slice(&value).unwrap();
                Ok(Vec::new())
            }
            other => panic!("{other:?}"),
        },
        HTTP_OPEN => {
            taken.steps.push("shown");
            let (head, _): (Head, Vec<u8>) = abi::decode(&call.payload).unwrap();
            taken.asked.push(head);
            let Some((status, _)) = provider else {
                return Err(program::wrong_state("no connection opened"));
            };
            Ok(abi::encode(&Opened {
                status,
                headers: Vec::new(),
                stream: 1,
            }))
        }
        HTTP_NEXT => Ok(abi::encode(&body.take())),
        HOLD => {
            taken.steps.push("held");
            if let Handed::Replaced(number) = handed {
                NUMBER.put(&ctx, &step("team").1, &added(number));
            }
            Ok(Vec::new())
        }
        LAND => {
            let (_, op): (String, Vec<u8>) = abi::decode(&call.payload).unwrap();
            let Op::Checked(said) = abi::decode(&op).unwrap() else {
                panic!("an account is said of");
            };
            let said = said.into_iter().map(|(id, state)| (id.number, state));
            taken.said.extend(said);
            Ok(Vec::new())
        }
        other => panic!("{other}"),
    });
    ran.unwrap();
    taken
}

/// A provider, and the way a key of it is added.
type Key = (&'static str, &'static str);

const ANTHROPIC: Key = ("anthropic", "anthropic-key");
const OPENAI: Key = ("openai", "openai-key");
const GOOGLE: Key = ("google", "gemini-key");

#[test]
fn a_key_its_provider_refuses_fails_before_it_is_kept_and_no_word_of_it_is_said() {
    let invalid = r#"{"error":{"code":400,"message":"API key not valid.","status":"INVALID_ARGUMENT",
        "details":[{"@type":"type.googleapis.com/google.rpc.ErrorInfo","reason":"API_KEY_INVALID"}]}}"#;
    for (provider, status, said) in [
        (
            ANTHROPIC,
            401,
            r#"{"error":{"type":"authentication_error","message":"invalid x-api-key"}}"#,
        ),
        (
            OPENAI,
            401,
            r#"{"error":{"code":"invalid_api_key","message":"Incorrect API key provided: sk-made-up."}}"#,
        ),
        (GOOGLE, 400, invalid),
    ] {
        let taken = taken(provider, Some((status, said)), Handed::Added);
        let provider = provider.0;
        assert_eq!(taken.steps, ["shown", "held"], "{provider}");
        let [head] = taken.asked.as_slice() else {
            panic!("{provider} is asked once: {:?}", taken.asked);
        };
        assert_eq!(head.method, Method::Get);
        assert!(head.target.contains("/models"), "{}", head.target);
        let shown = head.headers.iter().any(|(_, value)| value.contains(KEY));
        assert!(shown, "{provider} is shown the key");
        let [(Some(ADDED), State::Failed(why))] = taken.said.as_slice() else {
            panic!("{provider}: {:?}", taken.said);
        };
        assert!(
            why.contains(provider) && why.contains("refuses this key") && !why.contains(KEY),
            "{why}"
        );
        assert_eq!(taken.kept, []);
    }
}

#[test]
fn a_key_is_ready_where_its_provider_takes_it_or_gives_no_answer() {
    let listed = r#"{"data":[]}"#;
    let narrow = r#"{"error":{"message":"Missing scopes: api.model.read"}}"#;
    for provider in [
        Some((200, listed)),
        Some((403, narrow)),
        Some((500, "")),
        None,
    ] {
        let taken = taken(OPENAI, provider, Handed::Added);
        assert_eq!(taken.said, [(Some(ADDED), State::Ready)], "{provider:?}");
        let [kept] = taken.kept.as_slice() else {
            panic!("{provider:?}: {:?}", taken.kept);
        };
        assert_eq!(
            (kept.name.as_str(), kept.registration),
            ("team", Some(ADDED))
        );
    }
}

#[test]
fn a_key_replaced_while_its_provider_was_asked_is_left_to_the_run_of_the_one_in_its_place() {
    let taken = taken(ANTHROPIC, Some((200, "{}")), Handed::Replaced(ADDED + 1));
    assert_eq!(taken.steps, ["shown", "held"]);
    assert!(taken.said.is_empty(), "{:?}", taken.said);
    assert_eq!(taken.kept, []);
}

#[test]
fn a_key_a_run_broke_over_fails_with_why_and_is_not_shown_while_the_accounts_are_held() {
    let taken = taken(ANTHROPIC, Some((200, "{}")), Handed::Broke("out of memory"));
    assert_eq!(taken.steps, ["held"]);
    let broke = State::Failed("out of memory".to_owned());
    assert_eq!(taken.said, [(Some(ADDED), broke)]);
    assert_eq!(taken.kept, []);
}

#[test]
fn a_run_shows_the_keys_its_event_names_and_waits_for_no_other_that_waits_here() {
    let ready = |number| (Some(number), State::Ready);
    let added = taken(ANTHROPIC, Some((200, "{}")), Handed::Added);
    assert_eq!(added.steps, ["shown", "held"]);
    assert_eq!(added.said, [ready(ADDED)]);
    let removed = taken(ANTHROPIC, Some((200, "{}")), Handed::Removed);
    assert_eq!(removed.steps, ["held"]);
    assert_eq!(removed.said, []);
    let seeded = taken(ANTHROPIC, Some((200, "{}")), Handed::Seeded);
    assert_eq!(seeded.steps, ["shown", "shown", "held"]);
    assert_eq!(seeded.said, [ready(SPARE), ready(ADDED)]);
}
