use super::*;

struct Drafting {
    form: Adding,
    served: Served,
    problem: Option<Problem>,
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

    fn stands(&mut self, stage: Stage) {
        let sign_in = SignIn {
            number: 1,
            opener: 31,
            helper: None,
            node: vec![1; 32],
            provider: "openai".into(),
            way: "chatgpt".into(),
            name: "chatgpt-31-1".into(),
            stage,
        };
        self.form.sign_in = Some(1);
        self.served.sign_ins = Loadable::Ready(vec![sign_in]).into();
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
            sign_ins: Reread::default(),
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

fn new(way: &str) -> Joining {
    Joining::New {
        way: way.into(),
        label: "Work Claude".into(),
    }
}

fn again(name: &str) -> Joining {
    Joining::Again { name: name.into() }
}

fn opens(provider: &str, account: Joining, node: u8) -> Then {
    Then::Write(Op::OpenSignIn {
        provider: provider.into(),
        account,
        node: Some(vec![node; 32]),
        helper: None,
    })
}

fn page(back: &str) -> Opening {
    Opening {
        url: "https://sign-in.example/chatgpt".into(),
        back: back.into(),
    }
}

fn open(back: &str) -> Stage {
    Stage::Open {
        page: page(back),
        refused: None,
    }
}

const BACK: &str = "http://localhost:1455/auth/callback";

#[test]
fn a_sign_in_goes_to_its_providers_pool_on_the_first_node_listed() {
    let mut draft = draft(&[1, 2], Vec::new());
    let opened = draft.press(Press::Add, Some(31));
    assert_eq!(opened, opens("anthropic", new("claude"), 1));
}

#[test]
fn the_node_chosen_is_the_one_that_opens_the_page() {
    let mut draft = draft(&[1, 2], Vec::new());
    draft.press(Press::Provider(place("openai")), Some(15));
    draft.press(Press::Node(1), Some(15));
    let opened = draft.press(Press::Add, Some(15));
    assert_eq!(opened, opens("openai", new("chatgpt"), 2));
}

#[test]
fn an_account_handed_work_is_begun_on_a_node_that_lets_model_run_a_command() {
    let mut adding = draft(&[1, 2], Vec::new());
    adding.press(Press::Provider(place("antigravity")), Some(15));
    if let Loadable::Ready(placed) = &mut *adding.served.model_nodes {
        placed.shells = vec![vec![2; 32]];
    }
    assert_eq!(adding.nodes(&adding.served), [vec![2; 32]]);
    let opened = adding.press(Press::Add, Some(15));
    assert_eq!(opened, opens("antigravity", new("google-ai-plan"), 2));
    if let Loadable::Ready(placed) = &mut *adding.served.model_nodes {
        placed.shells = Vec::new();
    }
    assert_eq!(adding.press(Press::Add, Some(15)), Then::Stay);
    let why = adding.problem.clone().expect("a reason");
    assert!(why.words().contains("run a command"), "{why:?}");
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
fn a_key_is_asked_for_and_then_sealed_to_the_chosen_node() {
    let mut draft = draft(&[2], Vec::new());
    draft.press(Press::Way(1), Some(15));
    assert_eq!(draft.press(Press::Add, Some(15)), Then::Stay);
    assert_eq!(draft.problem, Some(Problem::Empty(Needed::Key)));
    draft.key = TextField::new("sk-ant".to_owned());
    let typed = Key {
        provider: "anthropic".into(),
        account: new("anthropic-key"),
        node: vec![2; 32],
        program: model::PROGRAM.to_owned(),
        owner: 15,
        key: "sk-ant".into(),
    };
    let sealed = draft.press(Press::Add, Some(15));
    assert_eq!(sealed, Then::Seal(Box::new(typed)));
}

#[test]
fn an_account_is_not_added_without_the_name_its_registrant_gives_it() {
    let mut draft = draft(&[1], Vec::new());
    draft.label = TextField::new("  ".to_owned());
    assert!(matches!(draft.press(Press::Add, Some(31)), Then::Stay));
    assert_eq!(draft.problem, Some(Problem::Empty(Needed::Name)));
}

#[test]
fn a_sign_in_again_is_of_the_account_by_its_name_and_asks_for_no_other() {
    let mut draft = draft(&[1, 2], Vec::new());
    draft.label = TextField::default();
    draft.again(account("claude-31-1", "anthropic"));
    let opened = opens("anthropic", again("claude-31-1"), 1);
    assert_eq!(draft.press(Press::Add, Some(31)), opened);
}

#[test]
fn a_page_its_node_opened_is_opened_here_and_the_code_pasted_goes_to_its_sign_in() {
    let mut draft = draft(&[1], Vec::new());
    draft.stands(Stage::Opening);
    assert_eq!(draft.press(Press::Open, Some(31)), Then::Stay);
    assert_eq!(draft.press(Press::Add, Some(31)), Then::Stay, "one at once");
    draft.stands(open(""));
    let opened = draft.press(Press::Open, Some(31));
    assert_eq!(opened, Then::Open(page("").url));
    draft.pasted = TextField::new("  ".to_owned());
    assert_eq!(draft.press(Press::Finish, Some(31)), Then::Stay);
    assert_eq!(draft.problem, Some(Problem::Empty(Needed::Code)));
    draft.pasted = TextField::new(" code#state ".to_owned());
    let finished = Then::Write(Op::FinishSignIn {
        number: 1,
        returned: "code#state".into(),
    });
    assert_eq!(draft.press(Press::Finish, Some(31)), finished);
    draft.stands(Stage::Finishing {
        page: page(""),
        returned: "code#state".into(),
    });
    assert_eq!(draft.press(Press::Finish, Some(31)), Then::Stay);
}

#[test]
fn a_sign_in_that_comes_back_to_this_computer_is_caught_by_a_host_that_catches() {
    let mut draft = draft(&[1], Vec::new());
    draft.stands(open(BACK));
    let caught = CatchAsk {
        url: page(BACK).url,
        back: BACK.into(),
    };
    assert_eq!(draft.press(Press::Open, Some(31)), Then::Catch(caught));
    let returned = format!("{BACK}?code=c0de&state=drawn");
    let finished = Then::Write(Op::FinishSignIn {
        number: 1,
        returned: returned.clone(),
    });
    let came = Press::Returned(Ok(returned));
    assert_eq!(draft.press(came, Some(31)), finished);
    if let Loadable::Ready(placed) = &mut *draft.served.model_nodes {
        placed.catches = false;
    }
    assert_eq!(
        draft.press(Press::Open, Some(31)),
        Then::Open(page(BACK).url),
        "a host that catches none takes the paste"
    );
}

#[test]
fn a_return_the_host_could_not_catch_says_why_and_keeps_the_sign_in() {
    let mut draft = draft(&[1], Vec::new());
    draft.stands(open(BACK));
    let then = draft.press(Press::Returned(Err("the port is taken".into())), Some(31));
    assert_eq!(then, Then::Stay);
    assert_eq!(draft.problem, Some("the port is taken".into()));
    assert!(draft.sign_in.is_some());
}

#[test]
fn a_way_or_node_chosen_after_continue_leaves_the_sign_in_it_opened() {
    let mut draft = draft(&[1, 2], Vec::new());
    draft.stands(open(""));
    draft.press(Press::Way(0), Some(31));
    assert!(draft.sign_in.is_some(), "the same way keeps it");
    draft.press(Press::Provider(place("openai")), Some(31));
    assert!(draft.sign_in.is_none());
    assert_eq!(draft.press(Press::Open, Some(31)), Then::Stay);
    draft.stands(open(""));
    draft.press(Press::Node(1), Some(31));
    assert!(draft.sign_in.is_none(), "another node opens another page");
    let opened = opens("openai", new("chatgpt"), 2);
    assert_eq!(draft.press(Press::Add, Some(31)), opened);
}

#[test]
fn a_sign_in_is_over_once_model_says_so_or_let_it_go_for_newer_ones() {
    let mut draft = draft(&[1], Vec::new());
    draft.stands(open(""));
    assert_eq!(draft.served.ended(1), None);
    assert_eq!(draft.served.ended(2), None, "one not read yet");
    draft.stands(Stage::Failed("the code was refused".into()));
    let why = "The code was refused".to_owned();
    assert_eq!(draft.served.ended(1), Some(Err(why)));
    let let_go = draft.served.ended(0);
    assert_eq!(let_go, Some(Err(say!(newer_sign_ins_took_this).to_owned())));
}

#[test]
fn an_account_signed_in_again_moves_to_the_node_chosen() {
    let mut draft = draft(&[1, 2], Vec::new());
    draft.again(account("chatgpt-31-1", "openai"));
    draft.press(Press::Node(1), Some(15));
    let opened = opens("openai", again("chatgpt-31-1"), 2);
    assert_eq!(draft.press(Press::Add, Some(15)), opened);
}

#[test]
fn continue_before_the_nodes_are_read_says_so_and_sends_nothing() {
    let mut draft = draft(&[1], Vec::new());
    draft.served.model_nodes = Reread::default();
    let then = draft.press(Press::Add, Some(15));
    assert!(matches!(then, Then::Stay));
    let reading = "Still reading which nodes run model.";
    assert_eq!(draft.problem, Some(reading.into()));
}

#[test]
fn an_account_whose_node_runs_model_no_more_is_signed_in_on_one_that_does() {
    let mut draft = draft(&[2], Vec::new());
    draft.again(account("claude-15-1", "anthropic"));
    assert_eq!(draft.chosen_node(&draft.served), Some(vec![2; 32]));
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
