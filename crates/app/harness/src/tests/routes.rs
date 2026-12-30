use super::*;
use crate::{Serving, ServingOf};

/// A program that calls the provider of these tests, where another is to.
const ANOTHER: &str = "acme/calls-anthropic";

fn provided(chain: &MockChain, provider: &str) {
    commit(
        chain,
        ADA,
        CONFIG,
        &one_conversation(&scout(), pin_of(provider)),
    );
}

fn configured(chain: &MockChain, agent: AccountNumber) -> Configured {
    let asked = Query::Agent { agent };
    let Reply::Agent(Some(setup)) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("the agent has a setup")
    };
    setup.configured
}

fn card_serving(chain: &MockChain, agent: AccountNumber) -> Option<u64> {
    let asked = Query::Cards {
        page: PageRequest::every(),
    };
    let Reply::Cards(cards) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("harness lists its agents")
    };
    let card = cards
        .items
        .into_iter()
        .find(|card| card.setup.agent == agent);
    card.and_then(|card| card.serving)
}

pub(super) fn serving(chain: &MockChain, agent: AccountNumber) -> Option<Serving> {
    served(chain, ServingOf::Agent(agent))
}

pub(super) fn served(chain: &MockChain, of: ServingOf) -> Option<Serving> {
    let Reply::Serving(serving) = chain.query(PROGRAM, &Query::Serving { of }).unwrap() else {
        panic!("Serving answers whether a turn would be answered")
    };
    serving.map(|serving| serving.read().expect("it reads"))
}

#[test]
fn an_agent_naming_its_provider_is_answered_from_that_providers_pool() {
    let world = world();
    let chain = &world.chain;
    provided(chain, "anthropic");
    let unasked = configured(chain, world.agent);
    let provided_so = matches!(
        &unasked,
        Configured::Provided { provider, window: Window::Unasked, .. } if provider == "anthropic"
    );
    assert!(provided_so, "{unasked:?}");
    let thread = world.opened("m1", "hello", Some(WINDOW));
    let (request, _) = open_request(chain);
    assert_eq!(provider_body(chain, &request)["model"], MODEL);
    let learnt = configured(chain, world.agent);
    let windowed = matches!(
        learnt,
        Configured::Provided {
            window: Window::Tokens(WINDOW),
            ..
        }
    );
    assert!(windowed, "{learnt:?}");
    chain.at(3, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Hi." }]),
        "end_turn",
    );
    let turned = frames(chain, thread)
        .iter()
        .any(|body| matches!(body, Body::Turn { .. }));
    assert!(turned, "the pool's account answered");
}

#[test]
fn an_agent_naming_a_provider_no_node_serves_asks_no_model() {
    let world = world();
    let chain = &world.chain;
    provided(chain, "openai");
    assert_eq!(card_serving(chain, world.agent), Some(0));
    let unserved = serving(chain, world.agent).expect("harness runs it");
    assert_eq!(unserved.ready, 0);
    assert!(unserved.held.is_some(), "nobody takes its turn by itself");
    assert_eq!(unserved.accounts_of.as_deref(), Some("OpenAI"));
    assert!(unserved.lacks_an_account);
    world.mention("m1", "hello");
    chain.at(2, 0);
    assert!(called(chain).is_empty(), "no model is asked");
}

#[test]
fn a_provider_named_by_a_program_that_is_not_to_call_it_lacks_no_account() {
    let mut world = world();
    (world.chain).seat::<model_adapter_anthropic::ModelAdapterAnthropic>(ANOTHER);
    ALSO_RUNS.set(&[ANOTHER]);
    let chain = &world.chain;
    provided(chain, ANOTHER);
    let unserved = serving(chain, world.agent).expect("harness runs it");
    let why = unserved.held.expect("its settings name another than is on");
    assert!(why.contains(&format!("and not by {ANOTHER}")), "{why}");
    assert!(unserved.accounts_of.is_some(), "accounts would answer it");
    assert!(!unserved.lacks_an_account, "each account it has is ready");
}

#[test]
fn a_card_counts_the_ready_accounts_of_its_providers_pool() {
    let world = world();
    let chain = &world.chain;
    assert_eq!(card_serving(chain, world.agent), Some(1));
    holds_account(chain, PROVIDER, "second", false);
    assert_eq!(card_serving(chain, world.agent), Some(2));
    let served = serving(chain, world.agent).expect("harness runs it");
    assert_eq!((served.ready, served.held), (2, None));
    assert!(!served.lacks_an_account);
    let whose = served.accounts_of.expect("accounts answer it");
    assert!(whose.eq_ignore_ascii_case(PROVIDER), "{whose}");
    assert_eq!(serving(chain, world.ada), None, "a person is no agent");
}
