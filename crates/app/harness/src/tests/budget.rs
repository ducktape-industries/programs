//! The facts each model answer leaves for its account: its provider and the login its gate names,
//! with the one before, kept only for the accounts a gate's pool names. What an account has used is
//! model's to read.
use super::*;

fn answered(chain: &MockChain, account: &str) {
    answered_with(chain, account, &[]);
}

fn answered_with(chain: &MockChain, account: &str, more: &[(&str, &str)]) {
    let (request, _) = open_request(chain);
    let body = json!({
        "id": "msg_1",
        "type": "message",
        "role": "assistant",
        "model": "claude-test",
        "content": [{ "type": "text", "text": "hello back" }],
        "stop_reason": "end_turn",
        "usage": { "input_tokens": 10, "output_tokens": 5 },
    });
    let mut headers = vec![
        ("x-harness-account", account),
        ("x-harness-status", "allowed"),
    ];
    headers.extend_from_slice(more);
    let response = http::Response {
        status: 200,
        headers: headers
            .iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect(),
        body: body.to_string().into_bytes(),
    };
    answer(chain, &request, Answer::Output(abi::encode(&response)));
}

fn facts(chain: &MockChain) -> crate::BudgetFactsReport {
    let Reply::BudgetFacts(report) = chain.query(PROGRAM, &Query::BudgetFacts).unwrap() else {
        panic!("the budget's facts answer as one")
    };
    report
}

fn fact_of(report: &crate::BudgetFactsReport, account: &str) -> crate::BudgetFact {
    let found = report.facts.iter().find(|fact| fact.account == account);
    found.expect("the account has its facts").clone()
}

fn kept(chain: &MockChain) -> Vec<String> {
    let each = facts(chain).facts.into_iter();
    each.map(|fact| fact.account).collect()
}

#[test]
fn each_account_keeps_its_provider_and_the_login_its_gate_names_with_the_one_before() {
    let world = world();
    let chain = &world.chain;
    world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 60_000);
    let first = [("x-harness-identity", "login-1")];
    answered_with(chain, "a", &first);
    let heard = facts(chain);
    let a = fact_of(&heard, "a");
    assert_eq!(
        (
            a.service.as_str(),
            a.provider.as_deref(),
            a.identity.as_deref()
        ),
        (SERVICE, Some(PROVIDER), Some("login-1"))
    );
    assert_eq!((a.previous, a.changed), (None, None));
    chain.at(4, 100_000);
    world.mention("m2", "again");
    chain.at(5, 120_000);
    answered_with(chain, "a", &first);
    let same = fact_of(&facts(chain), "a");
    assert_eq!((same.previous, same.changed), (None, None), "no swap");
    chain.at(6, 150_000);
    world.mention("m3", "and again");
    chain.at(7, 180_000);
    answered_with(chain, "a", &[("x-harness-identity", "login-2")]);
    let swapped = fact_of(&facts(chain), "a");
    assert_eq!(
        (
            swapped.identity.as_deref(),
            swapped.previous.as_deref(),
            swapped.changed
        ),
        (Some("login-2"), Some("login-1"), Some(180_000))
    );
    chain.at(8, 200_000);
    world.mention("m4", "once more");
    chain.at(9, 210_000);
    answered(chain, "a");
    let unnamed = fact_of(&facts(chain), "a");
    assert_eq!(
        unnamed, swapped,
        "an answer naming no login keeps what was heard"
    );
    assert_eq!(
        written(&crate::state::BUDGET_FACTS.key(&(SERVICE.to_owned(), "a".to_owned()))),
        Some(Written::Budget)
    );
}

#[test]
fn a_gate_naming_its_pool_leaves_only_its_members_each_read_or_not_yet() {
    let world = world();
    let chain = &world.chain;
    world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 60_000);
    answered(chain, "a");
    chain.at(4, 100_000);
    world.mention("m2", "again");
    chain.at(5, 120_000);
    answered(chain, "b");
    chain.at(6, 150_000);
    world.mention("m3", "and again");
    chain.at(7, 180_000);
    answered_with(chain, "b", &[("x-harness-pool", " b, c ")]);
    let heard = facts(chain);
    let c = fact_of(&heard, "c");
    assert_eq!(
        (c.service.as_str(), c.provider.as_deref(), c.identity),
        (SERVICE, Some(PROVIDER), None)
    );
    assert_eq!(kept(chain), ["b", "c"], "a is no member");
    chain.at(8, 200_000);
    world.mention("m4", "once more");
    chain.at(9, 210_000);
    answered(chain, "d");
    assert_eq!(
        kept(chain),
        ["b", "c", "d"],
        "an answer naming no pool drops nothing"
    );
}

#[test]
fn retire_budgets_lets_the_old_window_rows_go_a_page_at_a_time_until_none_is_left() {
    let world = world();
    let chain = &world.chain;
    let budgets = crate::retired::BUDGETS;
    let keys: Vec<Vec<u8>> = ["a", "b", "c"]
        .iter()
        .map(|account| budgets.key(&(SERVICE.to_owned(), account.to_string())))
        .collect();
    let row = abi::encode(&crate::retired::Budget::default());
    let host = chain.host(PROGRAM);
    for key in &keys {
        host.borrow_mut().state.insert(key.clone(), row.clone());
    }
    let retire = || chain.submit(signed(ADA), PROGRAM, &Op::RetireBudgets { limit: 2 });
    retire().unwrap();
    let left = keys
        .iter()
        .filter(|key| host.borrow().state.contains_key(*key));
    assert_eq!(left.count(), 1, "a page of two goes");
    retire().unwrap();
    let none = retire().unwrap_err();
    assert_eq!(none.code, code::NOT_FOUND);
}
