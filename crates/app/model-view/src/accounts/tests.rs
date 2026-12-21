use super::*;

fn draft(nodes: &[u8], accounts: Vec<model::Account>) -> AccountsDraft {
    let nodes = nodes.iter().map(|node| vec![*node; 32]).collect();
    AccountsDraft {
        label: TextField::new("Work Claude".to_owned()),
        held: Loadable::Ready(Held {
            accounts: accounts.into_iter().map(held).collect(),
            limits: BTreeMap::new(),
            orders: false,
        })
        .into(),
        model_nodes: Loadable::Ready(ModelNodes {
            nodes,
            owners: BTreeMap::new(),
            here: None,
            runs_as: Some(model::PROGRAM.to_owned()),
        }),
        ..AccountsDraft::default()
    }
}

fn held(account: model::Account) -> model::AccountStatus {
    model::AccountStatus {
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
    }
}

fn sent(then: Then) -> Step {
    match then {
        Then::Send(step) => *step,
        Then::Stay | Then::Open(_) | Then::Reread => panic!("nothing was sent"),
    }
}

fn account(name: &str, provider: &str) -> model::Account {
    model::Account {
        provider: provider.into(),
        name: name.into(),
        node: vec![1; 32],
        base: "https://api.anthropic.com".into(),
        kind: model::Kind::Grant,
        owner: 31,
        state: model::State::Lapsed("the token URL answered 400".into()),
    }
}

fn to(provider: &str, name: &str, node: u8) -> ModelTo {
    ModelTo {
        provider: provider.into(),
        name: name.into(),
        node: vec![node; 32],
        program: model::PROGRAM.to_owned(),
    }
}

#[test]
fn a_sign_in_goes_to_its_providers_pool_on_the_first_node_listed() {
    let mut draft = draft(&[1, 2], Vec::new());
    let step = sent(draft.press(Press::Add, Some(31)));
    let begun = Step::Begin {
        plan: ModelPlan::Claude,
        to: to("anthropic", "claude-31-1", 1),
    };
    assert_eq!(step, begun);
}

#[test]
fn the_node_chosen_is_the_one_sealed_for() {
    let mut draft = draft(&[1, 2], Vec::new());
    draft.press(Press::Kind(1), Some(15));
    draft.press(Press::Node(1), Some(15));
    let step = sent(draft.press(Press::Add, Some(15)));
    let begun = Step::Begin {
        plan: ModelPlan::ChatGpt,
        to: to("openai", "chatgpt-15-1", 2),
    };
    assert_eq!(step, begun);
}

#[test]
fn a_google_ai_ultra_plan_signs_in_to_googles_pool_and_signs_in_again_as_one() {
    let mut adding = draft(&[1], Vec::new());
    let google = Kind::providers().iter().position(|at| *at == "google");
    adding.press(Press::Provider(google.unwrap()), Some(15));
    assert_eq!(adding.kind, Kind::GoogleKey);
    let ways: Vec<_> = Kind::of("google").collect();
    assert_eq!(
        ways.iter().map(|(_, way)| *way).collect::<Vec<_>>(),
        [Kind::GoogleKey, Kind::GoogleAiUltra]
    );
    adding.press(Press::Kind(ways[1].0), Some(15));
    let step = sent(adding.press(Press::Add, Some(15)));
    let begun = Step::Begin {
        plan: ModelPlan::GoogleAiUltra,
        to: to("google", "google-ai-ultra-15-1", 1),
    };
    assert_eq!(step, begun);
    let mut lapsed = draft(&[1], Vec::new());
    lapsed.press(
        Press::Again(account("google-ai-ultra-15-1", "google")),
        Some(15),
    );
    assert_eq!(lapsed.kind, Kind::GoogleAiUltra);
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
fn a_key_is_sealed_and_asked_for_before_it_is() {
    let mut draft = draft(&[2], Vec::new());
    draft.press(Press::Kind(2), Some(15));
    assert!(matches!(draft.press(Press::Add, Some(15)), Then::Stay));
    assert!(draft.problem.is_some());
    draft.key = TextField::new("sk-ant".to_owned());
    let step = sent(draft.press(Press::Add, Some(15)));
    let into = to("anthropic", "anthropic-key-15-1", 2);
    let sealing = Step::Seal {
        ask: ModelSealAsk::Key {
            key: "sk-ant".into(),
            to: into.clone(),
        },
        to: into,
        kind: model::Kind::Key,
        label: Some("Work Claude".into()),
    };
    assert_eq!(step, sealing);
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
    draft.press(Press::Again(account("claude-31-1", "anthropic")), Some(31));
    let into = to("anthropic", "claude-31-1", 1);
    let login = Login {
        login: "l".into(),
        url: "https://claude.ai/oauth/authorize".into(),
        to: into.clone(),
    };
    sent(draft.press(Press::Add, Some(31)));
    draft.press(Press::Done(Ok(Some(login))), Some(31));
    draft.pasted = TextField::new("code".to_owned());
    let step = sent(draft.press(Press::Finish, Some(31)));
    assert!(matches!(step, Step::Seal { label: None, .. }));
}

#[test]
fn a_rename_sends_models_label_for_that_registration() {
    let mut draft = draft(&[1], vec![account("claude-31-1", "anthropic")]);
    let account = model::Registered {
        provider: "anthropic".into(),
        name: "claude-31-1".into(),
        number: Some(1),
    };
    let press = Press::Rename(account.clone(), "Eddy Max".into());
    let label = model::Op::Label {
        account,
        label: "Eddy Max".into(),
    };
    assert_eq!(sent(draft.press(press, Some(31))), Step::Op(label));
}

#[test]
fn a_begun_sign_in_opens_its_page_seals_once_finished_and_rereads_once_added() {
    let mut draft = draft(&[1], Vec::new());
    let url = "https://claude.ai/oauth/authorize";
    let into = to("anthropic", "claude-31-1", 1);
    let login = Login {
        login: "l".into(),
        url: url.into(),
        to: into.clone(),
    };
    draft.press(Press::Done(Ok(Some(login))), Some(31));
    let opened = draft.press(Press::Open, Some(31));
    assert!(matches!(opened, Then::Open(page) if page == url));
    draft.pasted = TextField::new("code#state".to_owned());
    let step = sent(draft.press(Press::Finish, Some(31)));
    let finished = Step::Seal {
        ask: ModelSealAsk::Finish {
            login: "l".into(),
            pasted: "code#state".into(),
            to: into.clone(),
        },
        to: into,
        kind: model::Kind::Grant,
        label: Some("Work Claude".into()),
    };
    assert_eq!(step, finished);
    assert!(matches!(
        draft.press(Press::Done(Ok(None)), Some(31)),
        Then::Reread
    ));
    assert!(draft.login.is_none());
}

#[test]
fn a_kind_or_node_chosen_after_continue_ends_the_begun_sign_in() {
    let mut draft = draft(&[1, 2], Vec::new());
    sent(draft.press(Press::Add, Some(31)));
    let login = Login {
        login: "l".into(),
        url: "https://claude.ai/oauth/authorize".into(),
        to: to("anthropic", "claude-31-1", 1),
    };
    draft.press(Press::Done(Ok(Some(login.clone()))), Some(31));
    draft.press(Press::Kind(0), Some(31));
    assert!(draft.login.is_some(), "the same kind keeps it");
    draft.press(Press::Kind(1), Some(31));
    assert!(draft.login.is_none());
    assert!(matches!(draft.press(Press::Open, Some(31)), Then::Stay));
    draft.press(Press::Done(Ok(Some(login))), Some(31));
    draft.press(Press::Node(1), Some(31));
    assert!(draft.login.is_none(), "another node ends it");
    let step = sent(draft.press(Press::Add, Some(31)));
    let begun = Step::Begin {
        plan: ModelPlan::ChatGpt,
        to: to("openai", "chatgpt-31-1", 2),
    };
    assert_eq!(step, begun);
}

#[test]
fn signing_in_again_opens_the_form_on_that_account_and_its_node() {
    let mut draft = draft(&[1, 2], Vec::new());
    let then = draft.press(Press::Again(account("claude-15-1", "anthropic")), Some(15));
    assert!(matches!(then, Then::Stay));
    assert!(draft.shown);
    assert_eq!(draft.again, Some(to("anthropic", "claude-15-1", 1)));
    assert_eq!(draft.chosen(), Some(vec![1; 32]));
    let step = sent(draft.press(Press::Add, Some(15)));
    let begun = Step::Begin {
        plan: ModelPlan::Claude,
        to: to("anthropic", "claude-15-1", 1),
    };
    assert_eq!(step, begun);
}

#[test]
fn an_account_signed_in_again_moves_to_the_node_chosen() {
    let mut draft = draft(&[1, 2], Vec::new());
    let again = account("chatgpt-31-1", "openai.31");
    draft.press(Press::Again(again), Some(15));
    draft.press(Press::Node(1), Some(15));
    let step = sent(draft.press(Press::Add, Some(15)));
    let begun = Step::Begin {
        plan: ModelPlan::ChatGpt,
        to: to("openai.31", "chatgpt-31-1", 2),
    };
    assert_eq!(step, begun);
}

#[test]
fn continue_before_the_nodes_are_read_says_so_and_sends_nothing() {
    let mut draft = draft(&[1], Vec::new());
    draft.model_nodes = Loadable::Idle;
    let then = draft.press(Press::Add, Some(15));
    assert!(matches!(then, Then::Stay));
    let reading = Some("Still reading which nodes run model.");
    assert_eq!(draft.problem.as_deref(), reading);
}

#[test]
fn an_account_whose_node_runs_model_no_more_is_signed_in_on_one_that_does() {
    let mut draft = draft(&[2], Vec::new());
    draft.press(Press::Again(account("claude-15-1", "anthropic")), Some(15));
    assert_eq!(draft.chosen(), Some(vec![2; 32]));
}

#[test]
fn continue_after_a_failed_sign_in_again_begins_it_again_for_that_account() {
    let mut draft = draft(&[1], Vec::new());
    draft.press(Press::Again(account("claude-15-1", "anthropic")), Some(15));
    sent(draft.press(Press::Add, Some(15)));
    draft.press(Press::Done(Err("the node is away".into())), Some(15));
    let step = sent(draft.press(Press::Add, Some(15)));
    let begun = Step::Begin {
        plan: ModelPlan::Claude,
        to: to("anthropic", "claude-15-1", 1),
    };
    assert_eq!(step, begun);
}

#[test]
fn with_no_session_sign_in_again_begins_nothing_and_says_why() {
    let mut draft = draft(&[1], Vec::new());
    let then = draft.press(Press::Again(account("claude-15-1", "anthropic")), None);
    assert!(matches!(then, Then::Stay));
    assert!(!draft.shown);
    assert!(draft.problem.is_some());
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
    assert_eq!(
        moves(&held, true),
        [
            [None, Some(1)],
            [Some(0), Some(2)],
            [Some(1), None],
            [None, None]
        ]
    );
    assert_eq!(moves(&held, false), [[None, None]; 4]);
}

#[test]
fn a_move_sends_models_order_and_rereads_once_done() {
    let mut draft = draft(&[1], vec![account("claude-31-1", "anthropic")]);
    let press = Press::Move("anthropic".into(), "claude-31-1".into(), 0);
    let order = model::Op::Order {
        provider: "anthropic".into(),
        name: "claude-31-1".into(),
        at: 0,
    };
    assert_eq!(sent(draft.press(press, Some(31))), Step::Op(order));
    assert!(matches!(
        draft.press(Press::Done(Ok(None)), Some(31)),
        Then::Reread
    ));
}

#[test]
fn a_provider_picked_keeps_its_own_way_and_else_takes_its_first() {
    let mut draft = draft(&[1], Vec::new());
    let place = |provider: &str| Kind::providers().iter().position(|at| *at == provider);
    let [anthropic, openai, google] = ["anthropic", "openai", "google"].map(place);
    draft.press(Press::Kind(2), Some(15));
    draft.press(Press::Provider(anthropic.unwrap()), Some(15));
    assert_eq!(draft.kind, Kind::AnthropicKey);
    draft.press(Press::Provider(google.unwrap()), Some(15));
    assert_eq!(draft.kind, Kind::GoogleKey);
    draft.press(Press::Provider(openai.unwrap()), Some(15));
    assert_eq!(draft.kind, Kind::ChatGpt);
}

#[test]
fn every_kind_is_one_way_of_one_provider_listed_once() {
    let providers = Kind::providers();
    for kind in Kind::ALL {
        assert_eq!(
            providers
                .iter()
                .filter(|at| **at == kind.provider())
                .count(),
            1
        );
        assert!(Kind::of(kind.provider()).any(|(_, way)| way == kind));
    }
}
