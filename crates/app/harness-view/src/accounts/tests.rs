use super::*;

fn adds(owner: u64, members: bool) -> model::Adds {
    model::Adds { owner, members }
}

fn draft(target: Option<Target>, accounts: Vec<model::Account>) -> AccountsDraft {
    AccountsDraft {
        held: Loadable::Ready(Held { accounts, target }),
        ..AccountsDraft::default()
    }
}

fn operators(node: u8) -> Option<Target> {
    Some(Target {
        node: vec![node; 32],
        adds: adds(15, true),
    })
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
        owner: Some(31),
        state: model::State::Lapsed("the token URL answered 400".into()),
    }
}

fn to(provider: &str, name: &str) -> ModelTo {
    ModelTo {
        provider: provider.into(),
        name: name.into(),
    }
}

#[test]
fn a_members_sign_in_for_its_own_agents_goes_to_its_own_provider() {
    let mut draft = draft(operators(1), Vec::new());
    let step = sent(draft.press(Press::Add, Some(31)));
    let begun = Step::Begin {
        plan: ModelPlan::Claude,
        to: to("anthropic.31", "claude-31-1"),
    };
    assert_eq!(step, begun);
}

#[test]
fn the_operator_with_no_node_yet_signs_in_for_every_agent() {
    let mut draft = draft(None, Vec::new());
    draft.press(Press::Who(Who::Everyone), Some(15));
    draft.press(Press::Kind(1), Some(15));
    let step = sent(draft.press(Press::Add, Some(15)));
    let begun = Step::Begin {
        plan: ModelPlan::ChatGpt,
        to: to("openai", "chatgpt-15-1"),
    };
    assert_eq!(step, begun);
}

#[test]
fn a_key_is_sealed_and_asked_for_before_it_is() {
    let mut draft = draft(operators(2), Vec::new());
    draft.press(Press::Kind(2), Some(15));
    assert!(matches!(draft.press(Press::Add, Some(15)), Then::Stay));
    assert!(draft.problem.is_some());
    draft.key = TextField::new("sk-ant".to_owned());
    let step = sent(draft.press(Press::Add, Some(15)));
    let into = to("anthropic.15", "anthropic-key-15-1");
    let sealing = Step::Seal {
        ask: ModelSealAsk::Key {
            key: "sk-ant".into(),
            to: into.clone(),
        },
        to: into,
        kind: model::Kind::Key,
    };
    assert_eq!(step, sealing);
}

#[test]
fn an_account_signs_in_again_under_its_own_name_and_provider() {
    let mut draft = draft(None, Vec::new());
    let again = account("chatgpt-31-1", "openai.31");
    let step = sent(draft.press(Press::Again(again), Some(15)));
    let begun = Step::Begin {
        plan: ModelPlan::ChatGpt,
        to: to("openai.31", "chatgpt-31-1"),
    };
    assert_eq!(step, begun);
}

#[test]
fn a_begun_sign_in_opens_its_page_seals_once_finished_and_rereads_once_added() {
    let mut draft = draft(operators(1), Vec::new());
    let url = "https://claude.ai/oauth/authorize";
    let into = to("anthropic.31", "claude-31-1");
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
    };
    assert_eq!(step, finished);
    assert!(matches!(
        draft.press(Press::Done(Ok(None)), Some(31)),
        Then::Reread
    ));
    assert!(draft.login.is_none());
}

#[test]
fn the_node_added_to_is_the_persons_own_else_the_first_that_lets_members_add() {
    let nodes = [
        (vec![1; 32], adds(15, false)),
        (vec![2; 32], adds(17, true)),
        (vec![3; 32], adds(31, false)),
    ];
    let node = |me| target(&nodes, Some(me)).map(|target| target.node);
    assert_eq!(node(31), Some(vec![3; 32]), "its own");
    assert_eq!(
        node(99),
        Some(vec![2; 32]),
        "the first that lets members add"
    );
    assert_eq!(
        target(&nodes[..1], Some(99)),
        None,
        "none: the host's own node"
    );
    let mut draft = draft(target(&nodes, Some(15)), Vec::new());
    let members = sent(draft.press(Press::MembersAdd(true), Some(15)));
    let op = model::Op::Members {
        node: vec![1; 32],
        add: true,
    };
    assert_eq!(members, Step::Op(op));
}

#[test]
fn a_kind_chosen_after_continue_ends_the_begun_sign_in_and_begins_its_own() {
    let mut draft = draft(operators(1), Vec::new());
    sent(draft.press(Press::Add, Some(31)));
    let login = Login {
        login: "l".into(),
        url: "https://claude.ai/oauth/authorize".into(),
        to: to("anthropic.31", "claude-31-1"),
    };
    draft.press(Press::Done(Ok(Some(login))), Some(31));
    draft.press(Press::Kind(0), Some(31));
    assert!(draft.login.is_some(), "the same kind keeps it");
    draft.press(Press::Kind(1), Some(31));
    assert!(draft.login.is_none());
    assert!(matches!(draft.press(Press::Open, Some(31)), Then::Stay));
    let step = sent(draft.press(Press::Add, Some(31)));
    let begun = Step::Begin {
        plan: ModelPlan::ChatGpt,
        to: to("openai.31", "chatgpt-31-1"),
    };
    assert_eq!(step, begun);
}

#[test]
fn a_member_shares_with_every_agent_only_a_provider_the_node_serves_every_agent() {
    let mut draft = draft(operators(1), vec![account("robin", "anthropic.15")]);
    draft.press(Press::Who(Who::Everyone), Some(31));
    assert!(!draft.shares(Some(31)));
    let step = sent(draft.press(Press::Add, Some(31)));
    let own = Step::Begin {
        plan: ModelPlan::Claude,
        to: to("anthropic.31", "claude-31-1"),
    };
    assert_eq!(step, own);
    let mut served = account("shared", "anthropic");
    served.owner = None;
    let mut draft = self::draft(operators(1), vec![served]);
    draft.press(Press::Who(Who::Everyone), Some(31));
    let step = sent(draft.press(Press::Add, Some(31)));
    let shared = Step::Begin {
        plan: ModelPlan::Claude,
        to: to("anthropic", "claude-31-1"),
    };
    assert_eq!(step, shared);
    draft.press(Press::Kind(1), Some(31));
    assert!(!draft.shares(Some(31)), "no openai account is served");
}

#[test]
fn signing_in_again_opens_the_form_on_that_account_and_shows_its_next_step() {
    let mut draft = draft(operators(1), Vec::new());
    let into = to("anthropic", "claude-15-1");
    let step = sent(draft.press(Press::Again(account("claude-15-1", "anthropic")), Some(15)));
    let begun = Step::Begin {
        plan: ModelPlan::Claude,
        to: into.clone(),
    };
    assert_eq!(step, begun);
    assert!(draft.shown);
    assert_eq!(draft.again, Some(into.clone()));
    let login = Login {
        login: "l".into(),
        url: "https://claude.ai/oauth/authorize".into(),
        to: into,
    };
    draft.press(Press::Done(Ok(Some(login.clone()))), Some(15));
    assert!(draft.shown);
    assert_eq!(draft.login, Some(login));
}

#[test]
fn continue_after_a_failed_sign_in_again_begins_it_again_for_that_account() {
    let mut draft = draft(operators(1), Vec::new());
    draft.press(Press::Again(account("claude-15-1", "anthropic")), Some(15));
    draft.press(Press::Done(Err("the node is away".into())), Some(15));
    let step = sent(draft.press(Press::Add, Some(15)));
    let begun = Step::Begin {
        plan: ModelPlan::Claude,
        to: to("anthropic", "claude-15-1"),
    };
    assert_eq!(step, begun);
}

#[test]
fn with_no_session_sign_in_again_begins_nothing_and_says_why() {
    let mut draft = draft(operators(1), Vec::new());
    let then = draft.press(Press::Again(account("claude-15-1", "anthropic")), None);
    assert!(matches!(then, Then::Stay));
    assert!(!draft.shown);
    assert!(draft.problem.is_some());
}
