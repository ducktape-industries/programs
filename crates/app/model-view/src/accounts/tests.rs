use super::*;

const DRAWN: [u8; model::sign_in::DRAWN] = [7; model::sign_in::DRAWN];

struct Drafting {
    form: Adding,
    served: Served,
    problem: Option<String>,
}

impl std::ops::Deref for Drafting {
    type Target = Adding;
    fn deref(&self) -> &Adding {
        &self.form
    }
}

impl std::ops::DerefMut for Drafting {
    fn deref_mut(&mut self) -> &mut Adding {
        &mut self.form
    }
}

impl Drafting {
    fn press(&mut self, press: Press, me: Option<u64>) -> Then {
        let pressed = self.form.press(press, &self.served, me);
        self.problem = pressed.as_ref().err().cloned();
        pressed.unwrap_or(Then::Stay)
    }

    fn again(&mut self, account: model::Account) {
        self.form = Adding::again(account, &self.served).expect("a plan to sign in with");
    }
}

fn draft(nodes: &[u8], accounts: Vec<model::Account>) -> Drafting {
    let nodes: Vec<Vec<u8>> = nodes.iter().map(|node| vec![*node; 32]).collect();
    let held = Held {
        accounts: accounts.into_iter().map(held).collect(),
        orders: false,
    };
    let placed = ModelNodes {
        shells: nodes.clone(),
        nodes,
        owners: BTreeMap::new(),
        runs_as: Some(model::PROGRAM.to_owned()),
        catches: true,
        ways: offered_ways(),
        handed: handed_ways(),
    };
    Drafting {
        form: Adding {
            label: TextField::new("Work Claude".to_owned()),
            ..Adding::default()
        },
        served: Served {
            held: Loadable::Ready(held).into(),
            model_nodes: Loadable::Ready(placed).into(),
            here: Reread::default(),
        },
        problem: None,
    }
}

fn held(account: model::Account) -> Told {
    let status = model::AccountStatus {
        account,
        registration: Some(1),
        label: None,
        as_of: 0,
        restricted_until: None,
        refusal_until: None,
        observations: model::Observations::default(),
        last_check: None,
        checking: false,
        answered: 0,
        limited: 0,
    };
    Told::of(status, None, None)
}

fn sent(then: Then) -> Step {
    match then {
        Then::Ask(step) => *step,
        Then::Stay | Then::Open(_) | Then::Catch(_) => panic!("nothing was asked"),
    }
}

use crate::tests::{handed_ways, offered_ways, providers};

fn place(provider: &str) -> usize {
    let at =
        (providers().iter().chain(&handed_ways())).position(|listed| listed.provider == provider);
    at.expect("a provider model offers")
}

fn chosen(provider: &str, way: &str) -> Chosen {
    Chosen {
        provider: provider.into(),
        way: way.into(),
    }
}

fn account(name: &str, provider: &str) -> model::Account {
    model::Account {
        provider: provider.into(),
        name: name.into(),
        node: vec![1; 32],
        base: format!("https://{provider}.example"),
        kind: model::Kind::Grant,
        owner: 31,
        state: model::State::Lapsed("the token URL answered 400".into()),
    }
}

fn to(provider: &str, name: &str, node: u8) -> To {
    To {
        provider: provider.into(),
        name: name.into(),
        node: vec![node; 32],
        program: model::PROGRAM.to_owned(),
    }
}

fn login(chosen: Chosen, to: To) -> Login {
    let back = match chosen.way.as_str() {
        "chatgpt" => "http://localhost:1455/auth/callback",
        _ => "",
    };
    let opening = Opening {
        url: format!("https://sign-in.example/{}", chosen.way),
        back: back.into(),
    };
    let begun = Begun::new(&DRAWN).expect("enough drawn bytes");
    Login {
        chosen,
        to,
        signing: Signing::Here(begun),
        opening,
    }
}

fn drawn(login: &Login) -> &Begun {
    match &login.signing {
        Signing::Here(begun) => begun,
        Signing::OnNode { seat } => panic!("{seat} drew nothing here"),
    }
}

#[test]
fn a_sign_in_goes_to_its_providers_pool_on_the_first_node_listed() {
    let mut draft = draft(&[1, 2], Vec::new());
    let step = sent(draft.press(Press::Add, Some(31)));
    let begun = Step::Begin {
        chosen: chosen("anthropic", "claude"),
        to: to("anthropic", "claude-31-1", 1),
        on_node: false,
    };
    assert_eq!(step, begun);
}

#[test]
fn the_node_chosen_is_the_one_sealed_for() {
    let mut draft = draft(&[1, 2], Vec::new());
    draft.press(Press::Provider(place("openai")), Some(15));
    draft.press(Press::Node(1), Some(15));
    let step = sent(draft.press(Press::Add, Some(15)));
    let begun = Step::Begin {
        chosen: chosen("openai", "chatgpt"),
        to: to("openai", "chatgpt-15-1", 2),
        on_node: false,
    };
    assert_eq!(step, begun);
}

#[test]
fn an_account_handed_work_is_begun_on_a_node_that_lets_model_run_a_command() {
    let mut adding = draft(&[1, 2], Vec::new());
    adding.press(Press::Provider(place("antigravity")), Some(15));
    if let Loadable::Ready(placed) = &mut *adding.served.model_nodes {
        placed.shells = vec![vec![2; 32]];
    }
    assert_eq!(adding.nodes(&adding.served), [vec![2; 32]]);
    let begun = Step::Begin {
        chosen: chosen("antigravity", "google-ai-plan"),
        to: to("antigravity", "google-ai-plan-15-1", 2),
        on_node: true,
    };
    assert_eq!(sent(adding.press(Press::Add, Some(15))), begun);
    if let Loadable::Ready(placed) = &mut *adding.served.model_nodes {
        placed.shells = Vec::new();
    }
    assert_eq!(adding.press(Press::Add, Some(15)), Then::Stay);
    let why = adding.problem.clone().expect("a reason");
    assert!(why.contains("run a command"), "{why}");
}

#[test]
fn a_sign_in_a_node_opened_is_finished_by_its_seat_and_the_code() {
    let mut draft = draft(&[1], Vec::new());
    let into = to("antigravity", "google-ai-plan-15-1", 1);
    let begun = login(chosen("antigravity", "google-ai-plan"), into);
    let signing = Signing::OnNode {
        seat: "ab".repeat(32),
    };
    draft.login = Some(Login { signing, ..begun });
    draft.pasted = TextField::new("4/c0de".to_owned());
    let step = sent(draft.press(Press::Finish, Some(15)));
    let finish = Given::Finish {
        provider: "antigravity".into(),
        way: "google-ai-plan".into(),
        name: "google-ai-plan-15-1".into(),
        seat: "ab".repeat(32),
        code: "4/c0de".into(),
    };
    assert!(matches!(step, Step::Make { given, .. } if given == finish));
}

#[test]
fn with_no_node_running_model_nothing_is_begun_and_it_says_why() {
    let mut draft = draft(&[], Vec::new());
    assert!(matches!(draft.press(Press::Add, Some(15)), Then::Stay));
    assert!(draft.problem.is_some());
}

#[test]
fn the_apps_own_node_is_listed_first() {
    let nodes = vec![vec![1; 32], vec![2; 32], vec![3; 32]];
    let here = [3; 32];
    let first = ordered(nodes.clone(), Some(&here));
    assert_eq!(first, vec![vec![3; 32], vec![1; 32], vec![2; 32]]);
    assert_eq!(
        ordered(nodes.clone(), Some(&[9; 32])),
        nodes,
        "not a model node"
    );
    assert_eq!(ordered(nodes.clone(), None), nodes);
}

#[test]
fn a_key_is_asked_for_and_then_made_into_an_account_on_the_chosen_node() {
    let mut draft = draft(&[2], Vec::new());
    draft.press(Press::Way(1), Some(15));
    assert!(matches!(draft.press(Press::Add, Some(15)), Then::Stay));
    assert!(draft.problem.is_some());
    draft.key = TextField::new("sk-ant".to_owned());
    let step = sent(draft.press(Press::Add, Some(15)));
    let made = Step::Make {
        given: Given::Key {
            provider: "anthropic".into(),
            way: "anthropic-key".into(),
            name: "anthropic-key-15-1".into(),
            key: "sk-ant".into(),
        },
        to: to("anthropic", "anthropic-key-15-1", 2),
        label: Some("Work Claude".into()),
    };
    assert_eq!(step, made);
}

#[test]
fn an_account_is_not_added_without_the_name_its_registrant_gives_it() {
    let mut draft = draft(&[1], Vec::new());
    draft.label = TextField::new("  ".to_owned());
    assert!(matches!(draft.press(Press::Add, Some(31)), Then::Stay));
    assert_eq!(draft.problem.as_deref(), Some("Give the account a name."));
}

#[test]
fn a_sign_in_again_keeps_the_name_the_account_has() {
    let mut draft = draft(&[1], Vec::new());
    draft.label = TextField::default();
    draft.again(account("claude-31-1", "anthropic"));
    let into = to("anthropic", "claude-31-1", 1);
    sent(draft.press(Press::Add, Some(31)));
    let begun = login(chosen("anthropic", "claude"), into);
    draft.login = Some(begun);
    draft.pasted = TextField::new("code".to_owned());
    let step = sent(draft.press(Press::Finish, Some(31)));
    assert!(matches!(step, Step::Make { label: None, .. }));
}

#[test]
fn a_sign_in_draws_its_verifier_state_nonce_and_proof_and_asks_model_for_the_page() {
    let drawn: Vec<u8> = (0..model::sign_in::DRAWN)
        .map(|at| (at / 32) as u8)
        .collect();
    let begun = Begun::new(&drawn).expect("enough drawn bytes");
    let parts = [&begun.verifier, &begun.state, &begun.nonce];
    assert!(parts.iter().all(|part| !part.is_empty()));
    assert_ne!(begun.verifier, begun.state);
    assert_ne!(begun.state, begun.nonce);
    assert_eq!(begun.proof, [3; 32]);
    assert_ne!(begun.challenge(), begun.verifier);
    assert!(Begun::new(&[7; 64]).is_err());
}

#[test]
fn a_begun_sign_in_opens_its_page_and_makes_the_account_once_finished() {
    let mut draft = draft(&[1], Vec::new());
    let into = to("anthropic", "claude-31-1", 1);
    let begun = login(chosen("anthropic", "claude"), into.clone());
    let url = begun.opening.url.clone();
    draft.login = Some(begun.clone());
    let opened = draft.press(Press::Open, Some(31));
    assert!(matches!(opened, Then::Open(page) if page == url));
    draft.pasted = TextField::new("  ".to_owned());
    assert!(matches!(draft.press(Press::Finish, Some(31)), Then::Stay));
    assert!(draft.problem.is_some(), "nothing pasted is nothing sent");
    draft.pasted = TextField::new(format!("code#{}", drawn(&begun).state));
    let step = sent(draft.press(Press::Finish, Some(31)));
    let finished = Step::Make {
        given: Given::Code {
            provider: "anthropic".into(),
            way: "claude".into(),
            name: "claude-31-1".into(),
            returned: format!("code#{}", drawn(&begun).state),
            state: drawn(&begun).state.clone(),
            verifier: drawn(&begun).verifier.clone(),
            nonce: drawn(&begun).nonce.clone(),
            proof: drawn(&begun).proof,
        },
        to: into,
        label: Some("Work Claude".into()),
    };
    assert_eq!(step, finished);
}

#[test]
fn a_sign_in_that_comes_back_to_this_computer_is_caught_by_a_host_that_catches() {
    let mut draft = draft(&[1], Vec::new());
    draft.press(Press::Provider(place("openai")), Some(31));
    let begun = login(chosen("openai", "chatgpt"), to("openai", "chatgpt-31-1", 1));
    draft.login = Some(begun.clone());
    let caught = CatchAsk {
        url: begun.opening.url.clone(),
        back: begun.opening.back.clone(),
    };
    assert_eq!(draft.press(Press::Open, Some(31)), Then::Catch(caught));
    let returned = format!(
        "{}?code=c0de&state={}",
        begun.opening.back,
        drawn(&begun).state
    );
    let step = sent(draft.press(Press::Returned(Ok(returned.clone())), Some(31)));
    assert!(matches!(
        step,
        Step::Make { given: Given::Code { returned: ref sent, .. }, .. } if *sent == returned
    ));
    let mut older = self::draft(&[1], Vec::new());
    if let Loadable::Ready(placed) = &mut *older.served.model_nodes {
        placed.catches = false;
    }
    older.login = Some(begun.clone());
    let opened = older.press(Press::Open, Some(31));
    assert_eq!(
        opened,
        Then::Open(begun.opening.url),
        "an older host takes the paste"
    );
}

#[test]
fn a_return_the_host_could_not_catch_says_why_and_keeps_the_sign_in() {
    let mut draft = draft(&[1], Vec::new());
    let begun = login(chosen("openai", "chatgpt"), to("openai", "chatgpt-31-1", 1));
    draft.login = Some(begun);
    let then = draft.press(Press::Returned(Err("the port is taken".into())), Some(31));
    assert_eq!(then, Then::Stay);
    assert_eq!(draft.problem.as_deref(), Some("the port is taken"));
    assert!(draft.login.is_some());
}

#[test]
fn a_way_or_node_chosen_after_continue_ends_the_begun_sign_in() {
    let mut draft = draft(&[1, 2], Vec::new());
    sent(draft.press(Press::Add, Some(31)));
    let begun = login(
        chosen("anthropic", "claude"),
        to("anthropic", "claude-31-1", 1),
    );
    draft.login = Some(begun.clone());
    draft.press(Press::Way(0), Some(31));
    assert!(draft.login.is_some(), "the same way keeps it");
    draft.press(Press::Provider(place("openai")), Some(31));
    assert!(draft.login.is_none());
    assert!(matches!(draft.press(Press::Open, Some(31)), Then::Stay));
    draft.login = Some(begun);
    draft.press(Press::Node(1), Some(31));
    assert!(draft.login.is_none(), "another node ends it");
    let step = sent(draft.press(Press::Add, Some(31)));
    let begun = Step::Begin {
        chosen: chosen("openai", "chatgpt"),
        to: to("openai", "chatgpt-31-1", 2),
        on_node: false,
    };
    assert_eq!(step, begun);
}

#[test]
fn signing_in_again_opens_the_form_on_that_account_and_its_node() {
    let mut draft = draft(&[1, 2], Vec::new());
    draft.again(account("claude-15-1", "anthropic"));
    assert_eq!(draft.again, Some(to("anthropic", "claude-15-1", 1)));
    assert_eq!(draft.chosen_node(&draft.served), Some(vec![1; 32]));
    let step = sent(draft.press(Press::Add, Some(15)));
    let begun = Step::Begin {
        chosen: chosen("anthropic", "claude"),
        to: to("anthropic", "claude-15-1", 1),
        on_node: false,
    };
    assert_eq!(step, begun);
}

#[test]
fn an_account_signed_in_again_moves_to_the_node_chosen() {
    let mut draft = draft(&[1, 2], Vec::new());
    let again = account("chatgpt-31-1", "openai");
    draft.again(again);
    draft.press(Press::Node(1), Some(15));
    let step = sent(draft.press(Press::Add, Some(15)));
    let begun = Step::Begin {
        chosen: chosen("openai", "chatgpt"),
        to: to("openai", "chatgpt-31-1", 2),
        on_node: false,
    };
    assert_eq!(step, begun);
}

#[test]
fn continue_before_the_nodes_are_read_says_so_and_sends_nothing() {
    let mut draft = draft(&[1], Vec::new());
    draft.served.model_nodes = Reread::default();
    let then = draft.press(Press::Add, Some(15));
    assert!(matches!(then, Then::Stay));
    let reading = Some("Still reading which nodes run model.");
    assert_eq!(draft.problem.as_deref(), reading);
}

#[test]
fn an_account_whose_node_runs_model_no_more_is_signed_in_on_one_that_does() {
    let mut draft = draft(&[2], Vec::new());
    draft.again(account("claude-15-1", "anthropic"));
    assert_eq!(draft.chosen_node(&draft.served), Some(vec![2; 32]));
}

#[test]
fn continue_pressed_again_on_a_sign_in_again_is_for_that_account_still() {
    let mut draft = draft(&[1], Vec::new());
    draft.again(account("claude-15-1", "anthropic"));
    sent(draft.press(Press::Add, Some(15)));
    let step = sent(draft.press(Press::Add, Some(15)));
    let begun = Step::Begin {
        chosen: chosen("anthropic", "claude"),
        to: to("anthropic", "claude-15-1", 1),
        on_node: false,
    };
    assert_eq!(step, begun);
}

#[test]
fn accounts_stand_in_the_order_model_asks_them() {
    let held = vec![
        account("claude-15-1", "anthropic"),
        account("claude-15-2", "anthropic"),
        account("claude-18-1", "anthropic"),
    ];
    let order = ["claude-18-1".to_owned(), "claude-15-1".to_owned()];
    let held = held.into_iter().map(self::held).collect();
    let names: Vec<String> = (in_order(held, &order).into_iter())
        .map(|held| held.account.name)
        .collect();
    assert_eq!(names, ["claude-18-1", "claude-15-1", "claude-15-2"]);
}

#[test]
fn an_owner_moves_each_account_only_among_its_providers() {
    let held = [
        account("claude-31-1", "anthropic"),
        account("claude-18-1", "anthropic"),
        account("claude-31-2", "anthropic"),
        account("chatgpt-31-1", "openai"),
    ]
    .map(held);
    let beside_each = held
        .iter()
        .map(|account| beside(&held, &crate::registered(account)));
    assert_eq!(
        beside_each.collect::<Vec<_>>(),
        [
            [None, Some("claude-18-1")],
            [Some("claude-31-1"), Some("claude-31-2")],
            [Some("claude-18-1"), None],
            [None, None]
        ]
    );
}

#[test]
fn a_provider_picked_keeps_its_own_way_and_else_takes_its_first() {
    let mut draft = draft(&[1], Vec::new());
    draft.press(Press::Way(1), Some(15));
    draft.press(Press::Provider(place("anthropic")), Some(15));
    assert_eq!(draft.chosen, chosen("anthropic", "anthropic-key"));
    draft.press(Press::Provider(place("google")), Some(15));
    assert_eq!(draft.chosen, chosen("google", "gemini-key"));
    draft.press(Press::Provider(place("openai")), Some(15));
    assert_eq!(draft.chosen, chosen("openai", "chatgpt"));
}
