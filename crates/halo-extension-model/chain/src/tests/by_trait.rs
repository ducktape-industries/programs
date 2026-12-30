//! model asked by its traits alone: a question as the `harness-provider` trait puts one, whether a provider
//! answers now, and an op of its own sent on under a name.
use ::program::within::Sealed;
use harness_provider_trait::{self as provider, Answering, Capability, Request};
use model_adapter_trait::Adapter as _;

use super::*;

const NAME: &[u8] = b"call 7";

fn raw(chain: &MockChain, op: &Sealed) {
    let raw = Fake::Raw(op.clone().bytes());
    let someone = Origin::Signed(OWNER_KEY.to_vec());
    chain.submit(someone, HARNESS, &raw).unwrap();
}

pub(super) fn asked_by_trait(chain: &MockChain, query: &provider::Query) -> provider::Reply {
    let asked = Sealed::of::<provider::Op>(query);
    chain.query(PROGRAM, &asked).unwrap()
}

pub(super) fn answering(chain: &MockChain, provider: &str, needs: Option<Capability>) -> Answering {
    let provider = provider.to_owned();
    says(
        chain,
        provider::Query::Answering {
            provider,
            needs,
            asker: None,
            talk: None,
        },
    )
}

/// What an agent is told of anthropic before it asks.
pub(super) fn answering_to(chain: &MockChain, agent: AccountNumber) -> Answering {
    says(
        chain,
        provider::Query::Answering {
            provider: "anthropic".into(),
            needs: None,
            asker: Some(agent),
            talk: None,
        },
    )
}

fn says(chain: &MockChain, asked: provider::Query) -> Answering {
    let provider::Reply::Answering(answering) = asked_by_trait(chain, &asked) else {
        panic!("Answering says whether the provider answers")
    };
    answering
}

pub(super) fn choice(
    chain: &MockChain,
    needs: Option<Capability>,
    asker: Option<AccountNumber>,
) -> Option<String> {
    let asked = provider::Query::Choice { needs, asker };
    let provider::Reply::Choice(provider) = asked_by_trait(chain, &asked) else {
        panic!("Choice names a provider")
    };
    provider
}

fn question() -> Head {
    Head {
        method: Method::Post,
        target: "/turn".into(),
        headers: Vec::new(),
    }
}

fn asks(chain: &MockChain, provider: &str) {
    let asked = provider::Op::Request(Request {
        provider: provider.into(),
        talk: None,
        needs: None,
        head: question(),
        body: Vec::new(),
        delivery: Delivery::Whole,
    });
    raw(chain, &Sealed::of::<provider::Op>(&asked));
}

pub(super) fn word_of(chain: &MockChain, provider: &str) -> Option<String> {
    let asked = provider::Query::Of {
        provider: provider.to_owned(),
        asker: None,
    };
    let provider::Reply::Provider(known) = asked_by_trait(chain, &asked) else {
        panic!("Of says what an asker has to know")
    };
    known.map(|known| known.read().unwrap().word)
}

#[test]
fn a_question_by_the_trait_goes_to_an_account_that_can() {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    asks(&chain, "anthropic");
    assert_eq!(pending(&chain, NODE), [(1, "a".to_owned())]);
}

#[test]
fn a_provider_named_by_the_program_that_adapts_it_is_the_one_of_its_word() {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    let adapter = model_adapter_anthropic::PROGRAM;
    assert_eq!(answering(&chain, adapter, None), Answering::Now(1));
    assert_eq!(word_of(&chain, adapter).as_deref(), Some("anthropic"));
    assert_eq!(word_of(&chain, "anthropic").as_deref(), Some("anthropic"));
    asks(&chain, adapter);
    assert_eq!(pending(&chain, NODE), [(1, "a".to_owned())]);
    assert_eq!(answering(&chain, PROGRAM, None), Answering::Never);
}

#[test]
fn a_harness_that_asks_by_the_old_name_of_the_trait_is_answered_the_same() {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    let asked = model_trait::Query::Answering {
        provider: "anthropic".into(),
        needs: None,
    };
    let asked = Sealed::of::<model_trait::Op>(&asked);
    let answered: model_trait::Reply = chain.query(PROGRAM, &asked).unwrap();
    assert_eq!(
        answered,
        model_trait::Reply::Answering(model_trait::Answering::Now(1))
    );
    let asked = model_trait::Op::Request(model_trait::Request {
        provider: "anthropic".into(),
        needs: None,
        head: question(),
        body: Vec::new(),
        delivery: Delivery::Whole,
    });
    raw(&chain, &Sealed::of::<model_trait::Op>(&asked));
    assert_eq!(pending(&chain, NODE), [(1, "a".to_owned())]);
}

#[test]
fn a_provider_answers_now_later_or_not_and_says_which() {
    let chain = chain();
    let anthropic = || answering(&chain, "anthropic", None);
    assert_eq!(anthropic(), Answering::Never);
    add_as(&chain, OWNER_KEY, NODE, "a", BASE).unwrap();
    assert_eq!(anthropic(), Answering::Later, "its node looks at it first");
    let why = "could not open account".to_owned();
    took(&chain, NODE, "anthropic", "a", State::Failed(why.clone())).unwrap();
    assert_eq!(anthropic(), Answering::Held(why));
    say(&chain, OWNER_KEY, NODE, "a");
    say(&chain, OWNER_KEY, OTHER, "b");
    assert_eq!(anthropic(), Answering::Now(2));
    let draws = answering(&chain, "anthropic", Some(Capability::Image));
    assert!(matches!(draws, Answering::Refused(_)), "{draws:?}");
}

#[test]
fn accounts_that_are_all_limited_answer_later() {
    let chain = chain();
    both_limited_and_the_soonest_asked(&chain);
    assert_eq!(answering(&chain, "anthropic", None), Answering::Later);
}

#[test]
fn whoever_names_no_provider_is_given_one_that_answers_now_and_can() {
    let chain = chain();
    let choice = |needs| choice(&chain, needs, None);
    assert_eq!(choice(None), None);
    add_as(&chain, OWNER_KEY, NODE, "a", BASE).unwrap();
    assert_eq!(choice(None).as_deref(), Some("anthropic"));
    assert_eq!(choice(Some(Capability::Image)), None);
    add_as(&chain, OWNER_KEY, NODE, "b", "https://api.openai.com/v1").unwrap();
    took(&chain, NODE, "openai", "b", State::Ready).unwrap();
    assert_eq!(choice(None).as_deref(), Some("openai"));
    let draws = choice(Some(Capability::Image));
    assert_eq!(draws.as_deref(), Some("openai"));
}

#[test]
fn what_an_asker_has_to_know_of_a_provider_is_what_its_adapter_says() {
    let chain = chain();
    let knows = |provider: &str| {
        let provider = provider.to_owned();
        let asked = provider::Query::Provider { provider };
        let provider::Reply::Provider(known) = asked_by_trait(&chain, &asked) else {
            panic!("Provider says what an asker has to know")
        };
        known.map(|known| known.read().unwrap())
    };
    let said = model_adapter_anthropic::ModelAdapterAnthropic::about();
    let known = knows("anthropic").expect("its adapter is here");
    assert_eq!(known.remembers, said.remembers);
    assert_eq!(known.name.0, Some(said.name));
    assert_eq!(known.naming.0, said.naming);
    let adapter = model_adapter_anthropic::PROGRAM;
    assert_eq!(known.adapter.0.as_deref(), Some(adapter));
    assert_eq!(knows(adapter), Some(known));
    assert!(knows("nobody").is_none());

    let draws = |provider: &str, offered: &[&str]| {
        let offered = offered.iter().map(|model| model.as_bytes().to_vec());
        let asked = provider::Query::Draws {
            provider: provider.to_owned(),
            offered: offered.collect(),
            asked: None,
        };
        let provider::Reply::Draws(model) = asked_by_trait(&chain, &asked) else {
            panic!("Draws names a model or says why there is none")
        };
        model
    };
    let offered = [r#"{"id":"gpt-listed","name":"GPT Listed","priority":1}"#];
    assert_eq!(draws("openai", &offered), Ok("gpt-listed".into()));
    assert!(draws("anthropic", &offered).is_err());
    assert!(draws("nobody", &offered).is_err());
}

#[test]
fn an_op_of_its_own_sent_on_under_a_name_is_stopped_by_it() {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    let names = |op: Vec<u8>| {
        let asked = Sealed::of::<pending_trait::Op>(&pending_trait::Query::Names { op });
        let pending_trait::Reply::Names(names) = chain.query(PROGRAM, &asked).unwrap();
        names
    };
    let op = abi::encode(&Op::RequestFor {
        provider: "openai".into(),
        capability: Capability::Image,
        head: question(),
        body: Vec::new(),
        delivery: Delivery::Whole,
    });
    assert!(names(op));
    assert!(!names(abi::encode(&Op::AskUsage)), "it ends in its block");
    let op = abi::encode(&Op::Request {
        provider: "anthropic".into(),
        prefer: None,
        head: question(),
        body: Vec::new(),
        delivery: Delivery::Whole,
        wait: None,
    });
    let name = NAME.to_vec();
    let sent = pending_trait::Op::Named { name, op };
    raw(&chain, &Sealed::of::<pending_trait::Op>(&sent));
    assert_eq!(pending(&chain, NODE), [(1, "a".to_owned())]);
    let name = NAME.to_vec();
    raw(&chain, &pending_trait::withdrawal(Delivery::Named { name }));
    assert!(pending(&chain, NODE).is_empty());
}

#[test]
fn a_standstill_names_each_account_out_of_use_and_where_it_is_mended() {
    let chain = chain();
    add_as(&chain, OWNER_KEY, NODE, "a", BASE).unwrap();
    let why = "could not open account".to_owned();
    took(&chain, NODE, "anthropic", "a", State::Failed(why)).unwrap();
    let asked = provider::Query::Standstill {
        provider: "anthropic".to_owned(),
    };
    let provider::Reply::Standstill(said) = asked_by_trait(&chain, &asked) else {
        panic!("Standstill says why nobody answers")
    };
    let still = said.and_then(|said| said.read()).expect("nobody answers");
    assert_eq!(still.adds_at, ["anthropic"]);
    let [out] = still.out.as_slice() else {
        panic!("one account is out: {still:?}")
    };
    assert!(out.is_only_down);
    assert_eq!(out.mended_at, ["anthropic", "a"]);
}

#[test]
fn how_many_accounts_answer_and_whose_they_are_is_told_by_the_trait() {
    use provider::{Query as Question, Reply as Answer};
    let chain = chain();
    let ready = |provider: &str| {
        let provider = provider.to_owned();
        let Answer::Ready(ready) = asked_by_trait(&chain, &Question::Ready { provider }) else {
            panic!("Ready counts accounts")
        };
        ready
    };
    both_limited_and_the_soonest_asked(&chain);
    assert_eq!(ready("anthropic"), 1, "the one that is back soonest");
    assert_eq!(ready(model_adapter_anthropic::PROGRAM), 1, "its adapter");
    assert_eq!(ready("openai"), 0);

    let page = PageRequest::first(10);
    let Answer::Accounts(accounts) = asked_by_trait(&chain, &Question::Accounts { page }) else {
        panic!("Accounts answers accounts")
    };
    let accounts = accounts.items.iter().map(|account| account.read().unwrap());
    let accounts: Vec<(String, u64)> = accounts
        .map(|account| (account.provider, account.owner))
        .collect();
    let owner = held(&chain)[0].owner;
    let one = ("anthropic".to_owned(), owner);
    assert_eq!(accounts, [one.clone(), one]);
}

#[test]
fn which_computer_an_open_request_is_at_is_told_by_the_trait_to_whoever_names_its_asker() {
    use provider::{Query as Question, Reply as Answer};
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    ask_delivered(&chain, HARNESS, None, streamed());
    assert_eq!(pending(&chain, NODE), [(1, "a".to_owned())]);
    let waits_on = |asker: &str| {
        let question = Question::OpenRequests {
            asker: asker.into(),
            delivery: streamed(),
            page: PageRequest::first(10),
        };
        let Answer::OpenRequests(open) = asked_by_trait(&chain, &question) else {
            panic!("OpenRequests answers requests")
        };
        let open = open.items.iter().map(|request| request.read().unwrap());
        open.map(|request| (request.number, request.node))
            .collect::<Vec<_>>()
    };
    assert_eq!(waits_on(HARNESS), [(1, Some(NODE.to_vec()))]);
    assert!(waits_on("acme/other").is_empty());
}

#[test]
fn which_requests_wait_is_asked_again_as_one_begins_or_ends_to_wait_and_not_as_another_is_answered()
{
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    let named = |name: &str| Delivery::Events {
        deliver: name.as_bytes().to_vec(),
    };
    let every = [named("taken"), named("waits"), named("never asked")];
    let waiting = |asker: &str| {
        let deliveries = every.to_vec();
        let asked = provider::Query::Waiting { deliveries };
        let asked = Sealed::of::<provider::Op>(&asked);
        let asker = Origin::Program(asker.into());
        chain.stand(|| match chain.query_as(asker, PROGRAM, &asked) {
            Ok(provider::Reply::Waiting(waiting)) => waiting,
            other => panic!("Waiting answers those that wait: {other:?}"),
        })
    };
    let nothing = Vec::<String>::new();
    let (waits, standing) = waiting(HARNESS);
    assert!(waits.is_empty());
    request(&chain, HARNESS, None, named("taken"), None);
    assert_eq!(chain.moved(&standing), nothing, "an account has it at once");

    unmatched(&chain, "a");
    request(&chain, HARNESS, None, named("waits"), None);
    assert_ne!(chain.moved(&standing), nothing);
    let (waits, standing) = waiting(HARNESS);
    assert_eq!(waits, [named("waits")]);
    assert!(waiting("another").0.is_empty(), "it asked none of them");

    let answered = Report::End {
        events: 0,
        end: End::Complete(answered_with(200)),
        evidence: evidence(Use::Completed),
    };
    chain.at(4, 0);
    node_says(&chain, NODE, &on_attempt(&chain, 1, answered)).unwrap();
    assert_eq!(answers(&chain, HARNESS).len(), 1);
    assert_eq!(chain.moved(&standing), nothing, "the other waits as before");

    took(&chain, NODE, "anthropic", "a", State::Ready).unwrap();
    assert_eq!(pending(&chain, NODE), [(2, "a".to_owned())]);
    assert_ne!(chain.moved(&standing), nothing);
    assert!(waiting(HARNESS).0.is_empty());
}
