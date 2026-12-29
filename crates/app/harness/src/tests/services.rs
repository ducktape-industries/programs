//! The account a call names first, the one that answered it, a 429 dropping it for the ready
//! account used longest ago, and account history.
use super::accounts::{answer_headers, limited_headers, offered, pinned_to, replied};
use super::*;
use crate::as_sent::to_anthropic;
use model_wire::{Block, Class, Usage};

fn requests_at(chain: &MockChain, service: &str, target: &str) -> Vec<Called> {
    let at = |call: &Called| call.ask.provider == service && call.ask.head.target == target;
    called(chain).into_iter().filter(at).collect()
}

fn open(chain: &MockChain, service: &str, target: &str) -> (Called, Option<String>) {
    let rows = requests_at(chain, service, target);
    let count = rows.len();
    let Ok([row]) = <[Called; 1]>::try_from(rows) else {
        panic!("{count} requests open on {service} at {target}");
    };
    let pinned = pinned_to(chain, &row);
    (row, pinned)
}

fn none_open(chain: &MockChain, service: &str, target: &str) -> bool {
    requests_at(chain, service, target).is_empty()
}

fn learned(chain: &MockChain, service: &str) {
    let (request, pinned) = open(chain, service, &model_wire::model_path(MODEL));
    assert_eq!(pinned, None, "a model read names no account");
    let model = model_wire::Model {
        provider: PROVIDER.into(),
        window: Some(WINDOW),
        pictures: None,
    };
    let body = serde_json::to_value(&model).unwrap();
    answer(chain, &request, Answer::Output(response(200, body)));
}

struct Says {
    status: u16,
    cache_write: u64,
}

const FINE: Says = Says {
    status: 200,
    cache_write: 0,
};

const LIMITED: Says = Says {
    status: 429,
    cache_write: 0,
};

fn says(chain: &MockChain, service: &str, pinned: Option<&str>, account: &str, said: Says) {
    let (request, sent) = open(chain, service, model_wire::TURN);
    assert_eq!(sent.as_deref(), pinned, "the account the call names");
    if said.status == LIMITED.status {
        let failure = model_wire::Failure::new(Class::Limited, "limited");
        let limited = http::Response {
            status: said.status,
            headers: limited_headers(account),
            body: serde_json::to_vec(&failure).unwrap(),
        };
        return answer(chain, &request, Answer::Output(abi::encode(&limited)));
    }
    let text = Block::Text {
        text: "hello back".into(),
        citations: Vec::new(),
    };
    let usage = Usage {
        input: 10,
        output: 5,
        cache_read: 0,
        cache_write: said.cache_write,
    };
    let headers = answer_headers(account);
    replied(chain, &request, vec![text], usage, headers);
}

fn refused(chain: &MockChain, pinned: Option<&str>, message: &str) {
    let (request, sent) = open(chain, SERVICE, model_wire::TURN);
    assert_eq!(sent.as_deref(), pinned, "the account the call names");
    let failure = model_wire::Failure::new(Class::Provider, message);
    let body = serde_json::to_value(&failure).unwrap();
    answer(chain, &request, Answer::Output(response(400, body)));
}

fn route(chain: &MockChain, thread: u64) -> Option<(String, Option<String>)> {
    let Reply::Route(route) = chain.query(PROGRAM, &Query::Route { thread }).unwrap() else {
        panic!("a route answers as one")
    };
    route.map(|route| (route.service, route.account))
}

fn on(service: &str, account: &str) -> Option<(String, Option<String>)> {
    Some((service.to_owned(), Some(account.to_owned())))
}

fn answerers(chain: &MockChain, thread: u64) -> Vec<Answerer> {
    let asked = Query::Answerers {
        thread,
        page: PageRequest::every(),
    };
    let Reply::Answerers(page) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("answerers answer as a page")
    };
    page.items
}

fn cache_writes(chain: &MockChain, thread: u64) -> Vec<u64> {
    let turns = frames(chain, thread)
        .into_iter()
        .filter_map(|body| match body {
            Body::Turn { usage, .. } => Some(usage.cache_write),
            _ => None,
        });
    turns.collect()
}

fn configured(chain: &MockChain, more: &str) {
    let text = md(&scout()).replace("max_tokens = 1024\n", &format!("max_tokens = 1024\n{more}"));
    commit(chain, ADA, CONFIG, &text);
}

#[test]
fn a_call_goes_to_the_account_used_longest_ago_and_the_next_prefers_the_one_that_answered() {
    let mut world = world();
    offered(&mut world, &["a", "b"]);
    let chain = &world.chain;
    let thread = world.mention("m1", "hello");
    chain.at(4, 0);
    learned(chain, SERVICE);
    chain.at(5, 0);
    says(chain, SERVICE, None, "b", FINE);
    assert_eq!(route(chain, thread), on(SERVICE, "b"));
    world.mention("m2", "again");
    chain.at(6, 0);
    says(chain, SERVICE, Some("b"), "b", FINE);
    let moved: Vec<bool> = answerers(chain, thread)
        .iter()
        .map(|row| row.moved)
        .collect();
    assert_eq!(moved, [false, false]);
    new_thread_retiring_the_current_one(&world);
    let second = world.mention("m3", "a new one");
    assert_ne!(second, thread);
    chain.at(7, 0);
    says(chain, SERVICE, None, "a", FINE);
    assert_eq!(route(chain, second), on(SERVICE, "a"));
}

#[test]
fn with_one_ready_account_a_429_waits_for_the_models_wait() {
    let world = world();
    let chain = &world.chain;
    let thread = world.mention("m1", "hello");
    chain.at(6, 0);
    learned(chain, SERVICE);
    chain.at(7, 0);
    says(chain, SERVICE, None, ACCOUNT, FINE);
    world.mention("m2", "again");
    chain.at(8, 0);
    says(chain, SERVICE, Some(ACCOUNT), ACCOUNT, LIMITED);
    let told = notices(chain, thread);
    let waits = "harness asks the model again once the model's wait ends at 4000000000 (seconds since the epoch) (attempt 1)";
    assert!(told.last().unwrap().ends_with(waits), "{told:?}");
}

#[test]
fn a_429_on_the_threads_account_asks_again_next_block_on_another() {
    let mut world = world();
    offered(&mut world, &["a", "b"]);
    let chain = &world.chain;
    let thread = world.mention("m1", "hello");
    chain.at(4, 0);
    learned(chain, SERVICE);
    chain.at(5, 0);
    let written = |cache_write| Says {
        cache_write,
        ..FINE
    };
    says(chain, SERVICE, None, "b", written(1000));
    world.mention("m2", "and now?");
    chain.at(6, 0);
    says(chain, SERVICE, Some("b"), "b", LIMITED);
    let told = notices(chain, thread);
    let again = "harness asks the model again at block 7, on the ready account used longest ago (attempt 1)";
    assert!(told.last().unwrap().ends_with(again), "{told:?}");
    chain.at(7, 0);
    chain.at(8, 0);
    says(chain, SERVICE, None, "a", written(1200));
    assert_eq!(route(chain, thread), on(SERVICE, "a"));
    world.mention("m3", "once more");
    chain.at(9, 0);
    says(chain, SERVICE, Some("a"), "a", written(0));
    let rows: Vec<(Option<String>, bool)> = answerers(chain, thread)
        .into_iter()
        .map(|row| (row.account, row.moved))
        .collect();
    let on = |account: &str, moved| (Some(account.to_owned()), moved);
    assert_eq!(rows, [on("a", false), on("a", true), on("b", false)]);
    assert_eq!(cache_writes(chain, thread), [1000, 1200, 0]);
}

#[test]
fn a_provider_refusal_is_final_without_an_account_fallback() {
    let mut world = world();
    offered(&mut world, &["a", "b"]);
    let chain = &world.chain;
    let thread = world.mention("m1", "hello");
    chain.at(4, 0);
    learned(chain, SERVICE);
    chain.at(5, 0);
    says(chain, SERVICE, None, "b", FINE);
    world.mention("m2", "and now?");
    chain.at(6, 0);
    refused(chain, Some("b"), "bad request");
    chain.at(7, 0);
    chain.at(8, 0);
    assert!(none_open(chain, SERVICE, model_wire::TURN));
    let told = notices(chain, thread);
    let last = told.last().unwrap();
    let gave_up = last.contains("bad request") && !last.contains("asks the model again");
    assert!(gave_up, "{told:?}");
}

#[test]
fn a_failed_answer_asks_again_preferring_the_account_that_answered() {
    let mut world = world();
    offered(&mut world, &["a", "b"]);
    let chain = &world.chain;
    let thread = world.mention("m1", "hello");
    chain.at(4, 0);
    learned(chain, SERVICE);
    chain.at(5, 0);
    says(chain, SERVICE, None, "b", FINE);
    world.mention("m2", "and now?");
    chain.at(6, 0);
    let (request, pinned) = open(chain, SERVICE, model_wire::TURN);
    assert_eq!(pinned.as_deref(), Some("b"));
    answer(
        chain,
        &request,
        Answer::Failed("the service is down".into()),
    );
    chain.at(7, 0);
    chain.at(8, 0);
    says(chain, SERVICE, Some("b"), "b", FINE);
    assert_eq!(route(chain, thread), on(SERVICE, "b"));
}

#[test]
fn a_service_the_front_matter_names_pins_nothing() {
    let world = world();
    let chain = &world.chain;
    configured(chain, "service = \"elsewhere\"\n");
    let thread = world.mention("m1", "hello");
    chain.at(6, 0);
    learned(chain, SERVICE);
    chain.at(7, 0);
    says(chain, SERVICE, None, "a", FINE);
    assert_eq!(route(chain, thread), on(SERVICE, "a"));
}

#[test]
fn a_first_call_is_asked_unpinned() {
    let world = world();
    let chain = &world.chain;
    let thread = world.mention("m1", "hello");
    chain.at(2, 0);
    learned(chain, SERVICE);
    chain.at(3, 0);
    says(chain, SERVICE, None, "", FINE);
    assert_eq!(route(chain, thread), Some((SERVICE.to_owned(), None)));
    let [only]: [Answerer; 1] = answerers(chain, thread).try_into().unwrap();
    assert!(!only.moved);
}

#[test]
fn an_answer_naming_no_account_records_none_though_the_call_preferred_one() {
    let mut world = world();
    offered(&mut world, &["a", "b"]);
    let chain = &world.chain;
    let thread = world.mention("m1", "hello");
    chain.at(4, 0);
    learned(chain, SERVICE);
    chain.at(5, 0);
    says(chain, SERVICE, None, "b", FINE);
    world.mention("m2", "and now?");
    chain.at(6, 0);
    let (request, pinned) = open(chain, SERVICE, model_wire::TURN);
    assert_eq!(pinned.as_deref(), Some("b"));
    let text = Block::Text {
        text: "hello back".into(),
        citations: Vec::new(),
    };
    replied(chain, &request, vec![text], Usage::default(), Vec::new());
    assert_eq!(route(chain, thread), Some((SERVICE.to_owned(), None)));
}

#[test]
fn a_call_moved_near_the_threshold_does_not_compact_on_the_account_it_moves_to() {
    let mut world = world();
    offered(&mut world, &["a", "b"]);
    let chain = &world.chain;
    configured(chain, "compact_at = 2000\n");
    let thread = world.mention("m1", "remember the plan");
    chain.at(4, 0);
    learned(chain, SERVICE);
    chain.at(5, 0);
    says(
        chain,
        SERVICE,
        None,
        "b",
        Says {
            cache_write: 1000,
            ..FINE
        },
    );
    assert_eq!(thread_row(chain, thread).context, Context::Measured(1015));
    world.mention("m2", "and now?");
    chain.at(6, 0);
    says(chain, SERVICE, Some("b"), "b", LIMITED);
    chain.at(7, 0);
    chain.at(8, 0);
    assert!(
        none_open(chain, SERVICE, model_wire::SUMMARY),
        "a turn, not a summary"
    );
    says(chain, SERVICE, None, "a", FINE);
    assert_eq!(route(chain, thread), on(SERVICE, "a"));
    world.mention("m3", "back again");
    let (_, pinned) = open(chain, SERVICE, model_wire::TURN);
    assert_eq!(
        pinned.as_deref(),
        Some("a"),
        "the next call prefers the account that answered last"
    );
}

#[test]
fn a_pin_reads_from_the_front_matter_and_leaves_the_config_as_it_was() {
    let text = md(&scout()).replace(
        "max_tokens = 1024\n",
        &format!("max_tokens = 1024\nservice = \"{SERVICE}\"\n"),
    );
    let (config, pin) = Config::parse_pinned(text.as_bytes()).unwrap();
    assert_eq!(config, scout());
    let pinned = crate::config::Pin {
        provider: Some(PROVIDER.into()),
        ..Pin::default()
    };
    assert_eq!(pin, pinned);
}

fn searched(chain: &MockChain, service: &str, account: &str) {
    let (request, _) = open(chain, service, model_wire::TURN);
    let result = json!({
        "type": "web_search_tool_result",
        "tool_use_id": "srvtoolu_1",
        "content": [{
            "type": "web_search_result",
            "url": "https://ducktape.example",
            "title": "Ducktape",
            "encrypted_content": "EqgfCioIARgB",
        }],
    });
    let citation = json!({
        "type": "web_search_result_location",
        "url": "https://ducktape.example",
        "title": "Ducktape",
        "encrypted_index": "Eo8BCioIAhgB",
        "cited_text": "Ducktape is a network.",
    });
    let said = vec![
        Block::ServerToolUse {
            id: "srvtoolu_1".into(),
            name: "web_search".into(),
            input: json!({ "query": "ducktape" }).to_string(),
        },
        Block::ServerToolResult {
            sealed: result.to_string(),
        },
        Block::Text {
            text: "Ducktape is a network.".into(),
            citations: vec![citation.to_string()],
        },
    ];
    let usage = Usage {
        input: 10,
        output: 5,
        ..Usage::default()
    };
    let headers = answer_headers(account);
    replied(chain, &request, said, usage, headers);
}

fn spelled_for(chain: &MockChain, call: &Called, account: &str) -> String {
    let mut asked: model_wire::Request = serde_json::from_value(body(chain, call)).unwrap();
    asked.target = model_wire::Target::Pinned {
        service: SERVICE.into(),
        account: account.into(),
    };
    to_anthropic(&asked, anthropic::Ask::Turn).to_string()
}

fn minted_absent(sent: &str) {
    for minted in [
        "EqgfCioIARgB",
        "Eo8BCioIAhgB",
        r#""type":"server_tool_use""#,
        r#""type":"web_search_tool_result""#,
    ] {
        assert!(
            !sent.contains(minted),
            "{minted} reached another account: {sent}"
        );
    }
    assert!(sent.contains("Ducktape https://ducktape.example"), "{sent}");
    assert!(sent.contains("Ducktape is a network."), "{sent}");
}

fn assistant_lanes(sent: &Value) -> Vec<Value> {
    let messages = sent["messages"].as_array().expect("a request's messages");
    let spoken = messages
        .iter()
        .filter(|message| message["role"] == "assistant");
    spoken.map(|message| message["lane"].clone()).collect()
}

#[test]
fn a_search_goes_whole_to_the_account_that_answered_it_and_as_plain_text_once_a_429_moves_the_call()
{
    let mut world = world();
    offered(&mut world, &["a", "b"]);
    let chain = &world.chain;
    let thread = world.mention("m1", "look it up");
    chain.at(4, 0);
    learned(chain, SERVICE);
    chain.at(5, 0);
    searched(chain, SERVICE, "b");
    world.mention("m2", "and now?");
    chain.at(6, 0);
    let (own, pinned) = open(chain, SERVICE, model_wire::TURN);
    assert_eq!(pinned.as_deref(), Some("b"));
    let sent = body(chain, &own);
    let lane = json!({ "provider": PROVIDER, "model": MODEL, "service": SERVICE, "account": "b" });
    assert_eq!(
        assistant_lanes(&sent),
        std::slice::from_ref(&lane),
        "the lane preserves who answered"
    );
    let text = sent.to_string();
    for minted in ["EqgfCioIARgB", r#""kind":"server_tool_use""#] {
        assert!(
            text.contains(minted),
            "{minted} goes back to its account: {text}"
        );
    }
    says(chain, SERVICE, Some("b"), "b", LIMITED);
    chain.at(7, 0);
    chain.at(8, 0);
    let (moved, pinned) = open(chain, SERVICE, model_wire::TURN);
    assert_eq!(pinned, None);
    let sent = body(chain, &moved);
    assert_eq!(assistant_lanes(&sent), [lane]);
    minted_absent(&spelled_for(chain, &moved, "a"));
    says(chain, SERVICE, None, "a", FINE);
    assert_eq!(route(chain, thread), on(SERVICE, "a"));
    world.mention("m3", "back again");
    let (next, pinned) = open(chain, SERVICE, model_wire::TURN);
    assert_eq!(pinned.as_deref(), Some("a"));
    minted_absent(&spelled_for(chain, &next, "a"));
}

#[test]
fn the_fourth_429_spends_the_allowance() {
    let mut world = world();
    offered(&mut world, &["a", "b", "c", "d"]);
    let chain = &world.chain;
    let thread = world.mention("m1", "hello");
    chain.at(4, 0);
    learned(chain, SERVICE);
    let mut height = 5;
    chain.at(height, 0);
    for account in ["b", "c", "d", "a"] {
        says(chain, SERVICE, None, account, LIMITED);
        height += 2;
        chain.at(height - 1, 0);
        chain.at(height, 0);
    }
    let told = notices(chain, thread);
    let spent = told.last().unwrap();
    assert!(spent.contains("automatic retries are spent"), "{told:?}");
}

#[test]
fn a_call_its_node_lost_is_asked_again_on_the_same_service() {
    let mut world = world();
    offered(&mut world, &["a"]);
    let chain = &world.chain;
    let thread = world.mention("m1", "hello");
    chain.at(10, 0);
    learned(chain, SERVICE);
    chain.at(11, 0);
    says(chain, SERVICE, None, "a", FINE);
    world.mention("m2", "and now?");
    chain.at(12, 0);
    let (request, _) = open(chain, SERVICE, model_wire::TURN);
    lost_after_an_event(chain, &request, "the halo restarted");
    let told = notices(chain, thread);
    let again = "harness asks the model again at block 13 (attempt 1)";
    assert!(told.last().unwrap().ends_with(again), "{told:?}");
    chain.at(13, 0);
    chain.at(14, 0);
    open(chain, SERVICE, model_wire::TURN);
}
