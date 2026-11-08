use super::*;

fn draft(member: Option<u64>, accounts: Vec<ModelAccount>) -> AccountsDraft {
    AccountsDraft {
        held: Loadable::Ready(Held {
            accounts,
            member,
            members_add: true,
        }),
        ..AccountsDraft::default()
    }
}

fn sent(then: Then) -> Step {
    match then {
        Then::Send(step) => *step,
        Then::Stay | Then::Open(_) | Then::Reread => panic!("nothing was sent"),
    }
}

fn account(name: &str, service: &str) -> ModelAccount {
    ModelAccount {
        name: name.into(),
        service: service.into(),
        kind: "grant".into(),
        owner: Some(31),
        needs_login: true,
    }
}

#[test]
fn a_members_sign_in_for_its_own_agents_asks_for_its_own_service() {
    let mut draft = draft(Some(31), Vec::new());
    let step = sent(draft.press(Press::Add, Some(31)));
    let begun = ModelAccountsAsk::BeginLogin {
        plan: ModelPlan::Claude,
        name: "claude-31-1".into(),
        service: "anthropic.31".into(),
    };
    assert_eq!(step.ask, begun);
}

#[test]
fn the_operator_signs_in_for_every_agent_on_the_providers_service() {
    let mut draft = draft(None, Vec::new());
    draft.press(Press::Who(Who::Everyone), Some(15));
    draft.press(Press::Kind(1), Some(15));
    let step = sent(draft.press(Press::Add, Some(15)));
    let begun = ModelAccountsAsk::BeginLogin {
        plan: ModelPlan::ChatGpt,
        name: "chatgpt-15-1".into(),
        service: "openai".into(),
    };
    assert_eq!(step.ask, begun);
}

#[test]
fn a_members_account_for_every_agent_joins_the_operators_service() {
    let mut draft = draft(Some(31), vec![account("claude-31-1", "anthropic.31")]);
    draft.press(Press::Who(Who::Everyone), Some(31));
    let step = sent(draft.press(Press::Add, Some(31)));
    let start = step.begun.expect("a sign-in begins");
    assert_eq!(
        (start.name.as_str(), start.service.as_str()),
        ("claude-31-2", "anthropic")
    );
}

#[test]
fn a_key_is_asked_for_before_it_is_added() {
    let mut draft = draft(None, Vec::new());
    draft.press(Press::Kind(2), Some(15));
    assert!(matches!(draft.press(Press::Add, Some(15)), Then::Stay));
    assert!(draft.problem.is_some());
}

#[test]
fn an_account_signs_in_again_under_its_own_name_and_service() {
    let mut draft = draft(None, Vec::new());
    let again = account("chatgpt-31-1", "openai.31");
    let step = sent(draft.press(Press::Again(again), Some(15)));
    let begun = ModelAccountsAsk::BeginLogin {
        plan: ModelPlan::ChatGpt,
        name: "chatgpt-31-1".into(),
        service: "openai.31".into(),
    };
    assert_eq!(step.ask, begun);
}

#[test]
fn a_begun_sign_in_opens_its_page_on_a_press_and_rereads_once_finished() {
    let mut draft = draft(Some(31), Vec::new());
    let url = "https://claude.ai/oauth/authorize";
    let login = Login {
        login: "l".into(),
        url: url.into(),
        name: "claude-31-1".into(),
    };
    draft.press(Press::Done(Ok(Some(login))), Some(31));
    let opened = draft.press(Press::Open, Some(31));
    assert!(matches!(opened, Then::Open(page) if page == url));
    draft.pasted = TextField::new("code#state".to_owned());
    let step = sent(draft.press(Press::Finish, Some(31)));
    let finished = ModelAccountsAsk::FinishLogin {
        login: "l".into(),
        pasted: "code#state".into(),
    };
    assert_eq!(step.ask, finished);
    assert!(matches!(
        draft.press(Press::Done(Ok(None)), Some(31)),
        Then::Reread
    ));
    assert!(draft.login.is_none());
}
