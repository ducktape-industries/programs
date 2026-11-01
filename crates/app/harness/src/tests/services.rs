//! Placement on the account resources picks, preferring the one that answered, a 429 moving the
//! call to another account, account history, and the unplaced route through the harness wire.
use super::accounts::{
    answer_headers, from_node, harness_wired, limited_headers, offer_busy, offer_state, offered,
    pinned_to, replied,
};
use super::*;
use model_wire::{Block, Class, Usage};

const TWO: &str = "models-two";

fn two_services(world: &World) {
    let chain = &world.chain;
    let register = egress::Op::Register {
        service: TWO.into(),
    };
    let assign = egress::Op::Assign {
        service: TWO.into(),
        nodes: vec![NODE.to_vec()],
    };
    for op in [register, assign] {
        chain.submit(signed(ADA), egress::PROGRAM, &op).unwrap();
    }
    let serve = egress::Op::Serve {
        services: vec![SERVICE.into(), RELAY.into(), TWO.into()],
    };
    from_node(chain, &serve);
    let both = [(SERVICE, Wire::Harness), (TWO, Wire::Harness)];
    chain
        .submit(signed(ADA), PROGRAM, &set_route(&both))
        .unwrap();
}

fn requests_at(chain: &MockChain, service: &str, target: &str) -> Vec<RequestRow> {
    let at = |row: &RequestRow| matches!(&row.request, Request::Http { head, .. } if head.target == target);
    assigned(chain, service).into_iter().filter(at).collect()
}

fn open(chain: &MockChain, service: &str, target: &str) -> (RequestRow, Option<String>) {
    let rows = requests_at(chain, service, target);
    let count = rows.len();
    let Ok([row]) = <[RequestRow; 1]>::try_from(rows) else {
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
    answer(chain, request.id, Answer::Output(response(200, body)));
}

struct Says {
    status: u16,
    used: &'static str,
    cache_write: u64,
}

const FINE: Says = Says {
    status: 200,
    used: "0.5",
    cache_write: 0,
};

const LIMITED: Says = Says {
    status: 429,
    used: "1",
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
        return answer(chain, request.id, Answer::Output(abi::encode(&limited)));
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
    let headers = answer_headers(account, said.used, "allowed");
    replied(chain, &request, vec![text], usage, headers);
}

fn refused(chain: &MockChain, pinned: Option<&str>, message: &str) {
    let (request, sent) = open(chain, SERVICE, model_wire::TURN);
    assert_eq!(sent.as_deref(), pinned, "the account the call names");
    let failure = model_wire::Failure::new(Class::Provider, message);
    let body = serde_json::to_value(&failure).unwrap();
    answer(chain, request.id, Answer::Output(response(400, body)));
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

fn budget_answer(chain: &MockChain, pool: &str, used: &str, status: &str, reset: u64) {
    let (request, pinned) = open(chain, SERVICE, model_wire::TURN);
    assert_eq!(pinned, None);
    let mut headers = answer_headers("a", used, status);
    for (name, value) in &mut headers {
        if name == "x-harness-window-5h-reset" {
            *value = reset.to_string();
        }
    }
    headers.push(("x-harness-pool".into(), pool.into()));
    replied(chain, &request, vec![], Usage::default(), headers);
}

#[test]
fn an_unread_member_keeps_a_mixed_pool_eligible() {
    let world = world();
    let chain = &world.chain;
    two_services(&world);
    world.mention("m1", "hello");
    chain.at(6, 0);
    learned(chain, SERVICE);
    chain.at(7, 0);
    budget_answer(chain, "a,b", "1", "rejected", 100);
    world.mention("m2", "again");
    let (_, account) = open(chain, SERVICE, model_wire::TURN);
    assert_eq!(
        account, None,
        "ccs chooses the eligible member, not the last answerer"
    );
}

#[test]
fn a_call_goes_to_the_account_with_most_room_and_the_next_prefers_the_one_that_answered() {
    let mut world = world();
    harness_wired(&world);
    offered(&mut world, &["a", "b"]);
    let chain = &world.chain;
    let thread = world.mention("m1", "hello");
    chain.at(4, 0);
    learned(chain, SERVICE);
    chain.at(5, 0);
    says(chain, SERVICE, Some("a"), "a", FINE);
    assert_eq!(route(chain, thread), on(SERVICE, "a"));
    world.mention("m2", "again");
    chain.at(6, 0);
    says(chain, SERVICE, Some("a"), "a", FINE);
    let moved: Vec<bool> = answerers(chain, thread)
        .iter()
        .map(|row| row.moved)
        .collect();
    assert_eq!(moved, [false, false]);
    new_thread_retiring_the_current_one(&world);
    let second = world.mention("m3", "a new one");
    assert_ne!(second, thread);
    chain.at(7, 0);
    says(chain, SERVICE, Some("b"), "b", FINE);
    assert_eq!(route(chain, second), on(SERVICE, "b"));
}

#[test]
fn with_no_model_kind_a_call_goes_unpinned_to_the_routes_first_service_and_a_429_waits() {
    let world = world();
    let chain = &world.chain;
    two_services(&world);
    let thread = world.mention("m1", "hello");
    chain.at(6, 0);
    learned(chain, SERVICE);
    chain.at(7, 0);
    says(chain, SERVICE, None, "a", FINE);
    world.mention("m2", "again");
    chain.at(8, 0);
    says(chain, SERVICE, None, "a", LIMITED);
    let told = notices(chain, thread);
    let waits = "harness asks the model again once the model's wait ends at 4000000000 (seconds since the epoch) (attempt 1)";
    assert!(told.last().unwrap().ends_with(waits), "{told:?}");
    assert!(none_open(chain, TWO, model_wire::TURN));
}

#[test]
fn a_429_on_the_threads_account_asks_again_next_block_on_another_and_passes_the_first_over() {
    let mut world = world();
    harness_wired(&world);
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
    says(chain, SERVICE, Some("a"), "a", written(1000));
    world.mention("m2", "and now?");
    chain.at(6, 0);
    says(chain, SERVICE, Some("a"), "a", LIMITED);
    let told = notices(chain, thread);
    let again = "harness asks the model again at block 7, placed again on the account with most room (attempt 1)";
    assert!(told.last().unwrap().ends_with(again), "{told:?}");
    assert_eq!(offer_state(chain, "a"), resources::OfferState::Missed);
    chain.at(7, 0);
    chain.at(8, 0);
    says(chain, SERVICE, Some("b"), "b", written(1200));
    assert_eq!(route(chain, thread), on(SERVICE, "b"));
    world.mention("m3", "once more");
    chain.at(9, 0);
    says(chain, SERVICE, Some("b"), "b", written(0));
    let rows: Vec<(Option<String>, bool)> = answerers(chain, thread)
        .into_iter()
        .map(|row| (row.account, row.moved))
        .collect();
    let on = |account: &str, moved| (Some(account.to_owned()), moved);
    assert_eq!(rows, [on("b", false), on("b", true), on("a", false)]);
    assert_eq!(cache_writes(chain, thread), [1000, 1200, 0]);
}

#[test]
fn a_provider_refusal_is_final_without_an_account_fallback() {
    let mut world = world();
    harness_wired(&world);
    offered(&mut world, &["a", "b"]);
    let chain = &world.chain;
    let thread = world.mention("m1", "hello");
    chain.at(4, 0);
    learned(chain, SERVICE);
    chain.at(5, 0);
    says(chain, SERVICE, Some("a"), "a", FINE);
    world.mention("m2", "and now?");
    chain.at(6, 0);
    refused(chain, Some("a"), "bad request");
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
    harness_wired(&world);
    offered(&mut world, &["a", "b"]);
    let chain = &world.chain;
    let thread = world.mention("m1", "hello");
    chain.at(4, 0);
    learned(chain, SERVICE);
    chain.at(5, 0);
    says(chain, SERVICE, Some("a"), "a", FINE);
    world.mention("m2", "and now?");
    chain.at(6, 0);
    let (request, pinned) = open(chain, SERVICE, model_wire::TURN);
    assert_eq!(pinned.as_deref(), Some("a"));
    answer(
        chain,
        request.id,
        Answer::Failed("the service is down".into()),
    );
    assert_eq!(offer_state(chain, "a"), resources::OfferState::Ready);
    chain.at(7, 0);
    chain.at(8, 0);
    says(chain, SERVICE, Some("a"), "a", FINE);
    assert_eq!(route(chain, thread), on(SERVICE, "a"));
}

#[test]
fn service_front_matter_never_restricts_a_provider_route() {
    let world = world();
    let chain = &world.chain;
    two_services(&world);
    configured(chain, "service = \"elsewhere\"\n");
    let thread = world.mention("m1", "hello");
    chain.at(6, 0);
    learned(chain, SERVICE);
    chain.at(7, 0);
    says(chain, SERVICE, None, "a", FINE);
    assert_eq!(route(chain, thread), on(SERVICE, "a"));
}

#[test]
fn a_one_service_route_is_asked_unpinned() {
    let world = world();
    let chain = &world.chain;
    harness_wired(&world);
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
fn the_anthropic_wire_names_no_account_even_once_one_answered_and_sends_its_search_as_words() {
    let world = world();
    let chain = &world.chain;
    let anthropic = set_route(&[(SERVICE, Wire::AnthropicMessages)]);
    chain.submit(signed(ADA), PROGRAM, &anthropic).unwrap();
    let thread = world.mention("m1", "hello");
    chain.at(2, 0);
    let (request, _) = open_request(chain);
    let info = json!({ "type": "model", "id": MODEL, "max_input_tokens": WINDOW });
    answer_raw(chain, request.id, Answer::Output(response(200, info)));
    chain.at(3, 0);
    let (request, _) = open_request(chain);
    let searched = json!([
        { "type": "server_tool_use", "id": "srvtoolu_1", "name": "web_search", "input": { "query": "ducktape" } },
        {
            "type": "web_search_tool_result",
            "tool_use_id": "srvtoolu_1",
            "content": [{ "type": "web_search_result", "url": "https://ducktape.example", "title": "Ducktape", "encrypted_content": "EqgfCioIARgB" }],
        },
        { "type": "text", "text": "hi" },
    ]);
    let said = reply(searched, "end_turn", 10);
    let mut said: http::Response = abi::decode(&said).unwrap();
    said.headers = answer_headers("a", "0.5", "allowed");
    answer_raw(chain, request.id, Answer::Output(abi::encode(&said)));
    assert_eq!(route(chain, thread), on(SERVICE, "a"));
    world.mention("m2", "and now?");
    chain.at(4, 0);
    let (request, head) = open_request(chain);
    let named = head.headers.iter().any(|(key, _)| key.contains("account"));
    assert!(!named, "{:?}", head.headers);
    let sent = body(chain, &request);
    assert!(sent.get("target").is_none(), "{sent}");
    let text = sent.to_string();
    assert!(!text.contains("EqgfCioIARgB"), "{text}");
    assert!(text.contains("https://ducktape.example"), "{text}");
}

#[test]
fn an_answer_naming_no_account_records_none_though_the_call_preferred_one() {
    let mut world = world();
    harness_wired(&world);
    offered(&mut world, &["a", "b"]);
    let chain = &world.chain;
    let thread = world.mention("m1", "hello");
    chain.at(4, 0);
    learned(chain, SERVICE);
    chain.at(5, 0);
    says(chain, SERVICE, Some("a"), "a", FINE);
    world.mention("m2", "and now?");
    chain.at(6, 0);
    let (request, pinned) = open(chain, SERVICE, model_wire::TURN);
    assert_eq!(pinned.as_deref(), Some("a"));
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
    harness_wired(&world);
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
        Some("a"),
        "a",
        Says {
            cache_write: 1000,
            ..FINE
        },
    );
    assert_eq!(thread_row(chain, thread).context, Context::Measured(1015));
    world.mention("m2", "and now?");
    chain.at(6, 0);
    says(chain, SERVICE, Some("a"), "a", LIMITED);
    chain.at(7, 0);
    chain.at(8, 0);
    assert!(
        none_open(chain, SERVICE, model_wire::SUMMARY),
        "a turn, not a summary"
    );
    says(chain, SERVICE, Some("b"), "b", FINE);
    assert_eq!(route(chain, thread), on(SERVICE, "b"));
    world.mention("m3", "back again");
    let (_, pinned) = open(chain, SERVICE, model_wire::TURN);
    assert_eq!(
        pinned.as_deref(),
        Some("b"),
        "the next call prefers the account that answered last"
    );
}

#[test]
fn a_route_lists_its_services_in_order_once_each() {
    let world = world();
    let chain = &world.chain;
    two_services(&world);
    let set = |services: &[&str]| {
        let listed: Vec<(&str, Wire)> = services
            .iter()
            .map(|service| (*service, Wire::Harness))
            .collect();
        set_route(&listed)
    };
    let listed = || {
        let asked = Query::ProviderRoute {
            provider: PROVIDER.into(),
        };
        let Reply::ProviderRoute(Some(row)) = chain.query(PROGRAM, &asked).unwrap() else {
            panic!("the route is set")
        };
        let services = row.services.into_iter().map(|entry| entry.service);
        services.collect::<Vec<String>>()
    };
    assert_eq!(listed(), [SERVICE, TWO]);
    chain
        .submit(signed(ADA), PROGRAM, &set(&[TWO, TWO, SERVICE]))
        .unwrap();
    assert_eq!(listed(), [TWO, SERVICE]);
    assert!(chain.submit(signed(ADA), PROGRAM, &set(&[])).is_err());
    let key = crate::state::PROVIDER_ROUTES.key(&PROVIDER.to_owned());
    assert_eq!(written(&key), Some(Written::Route));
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
        service: Some(SERVICE.into()),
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
    let headers = answer_headers(account, "0.5", "allowed");
    replied(chain, &request, said, usage, headers);
}

fn minted_absent(sent: &str) {
    for minted in [
        "EqgfCioIARgB",
        "Eo8BCioIAhgB",
        r#""kind":"server_tool_use""#,
        r#""kind":"server_tool_result""#,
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
    harness_wired(&world);
    offered(&mut world, &["a", "b"]);
    let chain = &world.chain;
    let thread = world.mention("m1", "look it up");
    chain.at(4, 0);
    learned(chain, SERVICE);
    chain.at(5, 0);
    searched(chain, SERVICE, "a");
    world.mention("m2", "and now?");
    chain.at(6, 0);
    let (own, pinned) = open(chain, SERVICE, model_wire::TURN);
    assert_eq!(pinned.as_deref(), Some("a"));
    let sent = body(chain, &own);
    let lane = json!({ "provider": PROVIDER, "model": MODEL, "service": SERVICE, "account": "a" });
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
    says(chain, SERVICE, Some("a"), "a", LIMITED);
    chain.at(7, 0);
    chain.at(8, 0);
    let (moved, pinned) = open(chain, SERVICE, model_wire::TURN);
    assert_eq!(pinned.as_deref(), Some("b"));
    let sent = body(chain, &moved);
    assert_eq!(assistant_lanes(&sent), [lane]);
    minted_absent(&sent.to_string());
    says(chain, SERVICE, Some("b"), "b", FINE);
    assert_eq!(route(chain, thread), on(SERVICE, "b"));
    world.mention("m3", "back again");
    let (next, pinned) = open(chain, SERVICE, model_wire::TURN);
    assert_eq!(pinned.as_deref(), Some("b"));
    minted_absent(&body(chain, &next).to_string());
}

#[test]
fn service_edits_pin_neither_existing_nor_new_conversations() {
    let mut world = world();
    two_services(&world);
    offered(&mut world, &["a", "b"]);
    let chain = &world.chain;
    configured(chain, &format!("service = \"{SERVICE}\"\n"));
    let thread = world.mention("m1", "hello");
    chain.at(6, 0);
    learned(chain, SERVICE);
    chain.at(7, 0);
    says(chain, SERVICE, Some("a"), "a", FINE);
    configured(chain, &format!("service = \"{TWO}\"\n"));
    world.mention("m2", "and now?");
    chain.at(8, 0);
    assert!(
        none_open(chain, TWO, model_wire::TURN),
        "the provider route determines placement"
    );
    says(chain, SERVICE, Some("a"), "a", FINE);
    new_thread_retiring_the_current_one(&world);
    let fresh = world.mention("m3", "a new one");
    assert_ne!(fresh, thread);
    chain.at(9, 0);
    says(chain, SERVICE, Some("b"), "b", FINE);
}

#[test]
fn closing_a_conversation_gives_its_account_back() {
    let mut world = world();
    harness_wired(&world);
    offered(&mut world, &["a"]);
    let chain = &world.chain;
    let thread = world.mention("m1", "hello");
    chain.at(4, 0);
    learned(chain, SERVICE);
    chain.at(5, 0);
    let (_, pinned) = open(chain, SERVICE, model_wire::TURN);
    assert_eq!(pinned.as_deref(), Some("a"));
    assert_eq!(offer_busy(chain, "a"), 1);
    chain
        .submit(signed(ADA), PROGRAM, &Op::Close { thread })
        .unwrap();
    assert_eq!(offer_busy(chain, "a"), 0);
}

#[test]
fn the_fourth_429_spends_the_allowance_and_still_passes_its_account_over() {
    let mut world = world();
    harness_wired(&world);
    offered(&mut world, &["a", "b", "c", "d"]);
    let chain = &world.chain;
    let thread = world.mention("m1", "hello");
    chain.at(4, 0);
    learned(chain, SERVICE);
    let mut height = 5;
    chain.at(height, 0);
    for account in ["a", "b", "c", "d"] {
        says(chain, SERVICE, Some(account), account, LIMITED);
        height += 2;
        chain.at(height - 1, 0);
        chain.at(height, 0);
    }
    let told = notices(chain, thread);
    let spent = told.last().unwrap();
    assert!(spent.contains("automatic retries are spent"), "{told:?}");
    for account in ["a", "b", "c", "d"] {
        assert_eq!(offer_state(chain, account), resources::OfferState::Missed);
    }
}

#[test]
fn a_placed_call_speaks_the_harness_wire_whatever_wire_the_route_lists_for_its_service() {
    let mut world = world();
    let route = set_route(&[(SERVICE, Wire::AnthropicMessages)]);
    world.chain.submit(signed(ADA), PROGRAM, &route).unwrap();
    offered(&mut world, &["a"]);
    let chain = &world.chain;
    world.mention("m1", "hello");
    chain.at(4, 0);
    learned(chain, SERVICE);
    chain.at(5, 0);
    let (_, pinned) = open(chain, SERVICE, model_wire::TURN);
    assert_eq!(pinned.as_deref(), Some("a"));
}

#[test]
fn a_service_that_fails_to_connect_is_passed_over_for_the_routes_next_until_an_answer() {
    let mut world = world();
    offered(&mut world, &["a"]);
    two_services(&world);
    let chain = &world.chain;
    let thread = world.mention("m1", "hello");
    chain.at(10, 0);
    learned(chain, SERVICE);
    chain.at(11, 0);
    says(chain, SERVICE, Some("a"), "a", FINE);
    world.mention("m2", "and now?");
    chain.at(12, 0);
    let (request, _) = open(chain, SERVICE, model_wire::TURN);
    let message = "reaching ccs: Connection refused";
    let refused = json!({"error": {"type": "api_error", "message": message}});
    answer(chain, request.id, Answer::Output(response(502, refused)));
    let told = notices(chain, thread);
    let again = format!("at block 13 on the next service of its route, past {SERVICE} (attempt 1)");
    assert!(told.last().unwrap().ends_with(&again), "{told:?}");
    chain.at(13, 0);
    chain.at(14, 0);
    assert!(none_open(chain, SERVICE, model_wire::TURN));
    says(chain, TWO, None, "z", FINE);
    assert_eq!(route(chain, thread), on(TWO, "z"));
    world.mention("m3", "once more");
    chain.at(15, 0);
    says(chain, SERVICE, Some("a"), "a", FINE);
    assert_eq!(route(chain, thread), on(SERVICE, "a"));
}
