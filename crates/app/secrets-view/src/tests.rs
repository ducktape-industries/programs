//! The view's pure parts: the generator draws from its alphabet, and a value goes to the vault
//! as base64 and comes back as it went.
use crate::Secret;
use crate::actions::{base64_decoded, base64_encoded, generated, listed_with};

#[test]
fn a_search_finds_a_secret_by_its_label_or_name_in_any_case_or_by_its_owner() {
    let secret = Secret {
        owner: 17,
        name: "grafana".into(),
        label: "Grafana admin".into(),
        key: false,
        read: None,
        sign: None,
        inject: None,
        may: Vec::new(),
    };
    for query in ["", "  ", "admin", "GRAF", "rafana ", "17"] {
        assert!(secret.found(query), "{query:?}");
    }
    for query in ["github", "1", "admins"] {
        assert!(!secret.found(query), "{query:?}");
    }
}

#[test]
fn a_value_goes_as_base64_and_comes_back_whole() {
    for value in ["", "a", "ab", "abc", "hunter2", "p@ss w0rd ✓"] {
        let encoded = base64_encoded(value.as_bytes());
        assert_eq!(encoded.len() % 4, 0);
        assert_eq!(base64_decoded(&encoded).unwrap(), value.as_bytes());
    }
    assert_eq!(base64_encoded(b"hunter2"), "aHVudGVyMg==");
    assert_eq!(base64_decoded("not base64!"), None);
}

#[test]
fn a_generated_value_is_one_character_a_random_byte_from_its_alphabet() {
    let made = generated(&[0, 1, 255, 64, 200]);
    assert_eq!(made.chars().count(), 5);
    assert!(made.chars().all(|character| character.is_ascii_graphic()));
    assert_ne!(generated(&[0; 8]), generated(&[1; 8]));
}

#[test]
fn sharing_adds_the_account_to_a_listed_policy_and_never_narrows_an_open_one() {
    let bob = ownership::Party::Account(32);
    let carol = ownership::Party::Account(33);
    let policy = |write| ownership::Policy {
        id: 4,
        owner: ownership::Party::Account(31),
        name: "secret deploy read".into(),
        write,
        retired: false,
        switched_to: None,
    };
    assert_eq!(
        listed_with(None, 32),
        ownership::Writers::Listed(vec![bob.clone()])
    );
    assert_eq!(
        listed_with(
            Some(policy(ownership::Writers::Listed(vec![carol.clone()]))),
            32
        ),
        ownership::Writers::Listed(vec![carol, bob.clone()])
    );
    assert_eq!(
        listed_with(
            Some(policy(ownership::Writers::Listed(vec![bob.clone()]))),
            32
        ),
        ownership::Writers::Listed(vec![bob])
    );
    assert_eq!(
        listed_with(Some(policy(ownership::Writers::Anyone)), 32),
        ownership::Writers::Anyone
    );
}

mod screens {
    use view::prelude::*;
    use view::testing::{Screen, TestAppContext, export_screens};

    use crate::{Opened, Secret, Secrets, Used, Version};

    fn secret(owner: u64, name: &str, label: &str, key: bool, may: &[&str]) -> Secret {
        Secret {
            owner,
            name: name.into(),
            label: label.into(),
            key,
            read: None,
            sign: None,
            inject: None,
            may: may.iter().map(|may| (*may).to_owned()).collect(),
        }
    }

    fn opened() -> Opened {
        Opened {
            owner: 18,
            name: "github-token".into(),
            revealed: None,
            versions: vec![
                Version {
                    version: 2,
                    created: "Oct 30, 14:02".into(),
                },
                Version {
                    version: 1,
                    created: "Oct 12, 09:41".into(),
                },
            ],
            used: vec![
                Used {
                    time: 1_793_400_000,
                    account: 21,
                    route: "egress forge-mirror".into(),
                    outcome: "injected".into(),
                },
                Used {
                    time: 1_793_300_000,
                    account: 104,
                    route: "compute run".into(),
                    outcome: "read".into(),
                },
            ],
            failed: None,
        }
    }

    fn open(state: &str) -> TestAppContext {
        let mut cx = TestAppContext::new();
        let view = cx.open::<Secrets>();
        let state = state.to_owned();
        cx.update(&view, move |view, _, cx| {
            view.me = Some(18);
            let (mine, shared) = match state.as_str() {
                "empty" => (Vec::new(), Vec::new()),
                _ => (
                    vec![
                        secret(18, "github-token", "GitHub token", false, &[]),
                        secret(18, "deploy-key", "Deploy key", true, &[]),
                        secret(18, "openai", "OpenAI API key", false, &[]),
                    ],
                    vec![secret(
                        17,
                        "grafana",
                        "Grafana admin",
                        false,
                        &["read", "inject"],
                    )],
                ),
            };
            *view.mine = Loadable::Ready(mine);
            *view.shared = Loadable::Ready(shared);
            if state == "secret" {
                view.opened = Some(opened());
            }
            if state == "search" {
                view.query.reset("key");
            }
            cx.notify();
        });
        cx
    }

    const fn screen(name: &'static str, state: &'static str, touch: bool) -> Screen {
        let (width, height) = if touch { (390, 844) } else { (1100, 680) };
        Screen {
            name,
            state,
            width,
            height,
            touch,
        }
    }

    const SCREENS: [Screen; 6] = [
        screen("desktop-list", "list", false),
        screen("desktop-search", "search", false),
        screen("desktop-secret", "secret", false),
        screen("desktop-empty", "empty", false),
        screen("phone-list", "list", true),
        screen("phone-secret", "secret", true),
    ];

    #[test]
    fn export_secrets_screens() {
        export_screens(
            "SECRETS_SCREEN_EXPORT",
            "secrets-screens",
            &SCREENS,
            open,
            |frame| serde_json::to_vec(frame).unwrap(),
        );
    }
}
