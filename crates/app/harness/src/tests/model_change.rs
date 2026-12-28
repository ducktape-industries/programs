//! Model changes preserve one conversation and let its actual destination answer apply the pin.
use super::accounts::from_node;
use super::*;

pub(super) fn settings(model: &str) -> ModelKept {
    ModelKept {
        model: model.into(),
        provider: model_wire::anthropic::PROVIDER.into(),
        max_tokens: 1024,
        thinking: None,
        compact_at: None,
        service: None,
    }
}

fn asked(world: &World, key: &[u8], thread: u64, compact: bool) -> Result<Vec<u8>, Error> {
    let change = Op::ChangeModel {
        thread,
        expected: settings(MODEL),
        destination: settings("claude-next"),
        compact,
    };
    world.chain.submit(signed(key), PROGRAM, &change)
}

pub(super) fn change(world: &World, thread: u64, compact: bool) {
    asked(world, ADA, thread, compact).unwrap();
}

pub(super) fn status(chain: &MockChain, thread: u64) -> ModelChange {
    let Reply::ModelChange(Some(change)) = chain
        .query(PROGRAM, &Query::ModelChange { thread })
        .unwrap()
    else {
        panic!()
    };
    change
}

fn kept(chain: &MockChain, thread: u64) -> Option<ModelKept> {
    let Reply::ConversationModels(page) = chain
        .query(
            PROGRAM,
            &Query::ConversationModels {
                agent: thread_row(chain, thread).agent,
                page: PageRequest::default(),
            },
        )
        .unwrap()
    else {
        panic!()
    };
    page.items
        .into_iter()
        .find(|row| row.thread == thread)
        .and_then(|row| row.kept)
}

pub(super) fn destination_window(chain: &MockChain, window: u64) {
    let (request, head) = open_request(chain);
    assert_eq!(path(&head), model_wire::model_path("claude-next"));
    answer(
        chain,
        &request,
        Answer::Output(response(
            200,
            json!({ "type": "model", "id": "claude-next", "max_input_tokens": window }),
        )),
    );
}

fn is_refused_to_a_stranger_and_taken_from_who_runs_the_agent(found: fn() -> World) {
    let world = found();
    let thread = world.opened("m1", "pending", Some(WINDOW));
    let before = thread_row(&world.chain, thread);
    let refused = asked(&world, BO, thread, false).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED, "{}", refused.message);
    assert_eq!(thread_row(&world.chain, thread), before, "no line is said");
    assert_eq!(kept(&world.chain, thread), Some(settings(MODEL)));
    let latest = Query::ModelChange { thread };
    let latest = world.chain.query(PROGRAM, &latest).unwrap();
    assert!(matches!(latest, Reply::ModelChange(None)));

    let taken_from = |world: &World, key: &[u8], account: AccountNumber| {
        let thread = world.opened("m1", "pending", Some(WINDOW));
        asked(world, key, thread, false).unwrap();
        let by = status(&world.chain, thread).requested_by;
        assert_eq!(by, Principal::Account(account));
    };
    let world = found();
    taken_from(&world, ADA, world.ada);
    let world = found();
    taken_from(&world, &key_of(world.agent), world.agent);
    let mut world = found();
    world.chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    super::conversations::names_owners(&world, vec![world.bo]);
    taken_from(&world, BO, world.bo);
}

#[test]
fn the_agent_its_manager_and_the_networks_owners_change_a_model_and_a_stranger_does_not() {
    is_refused_to_a_stranger_and_taken_from_who_runs_the_agent(world);
}

#[test]
fn who_changes_a_model_is_the_same_where_no_program_fills_the_access_role() {
    is_refused_to_a_stranger_and_taken_from_who_runs_the_agent(world_without_access);
    let mut world = world_without_access();
    world.chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    super::conversations::names_owners(&world, vec![world.ada]);
    let thread = world.opened("m1", "pending", Some(WINDOW));
    let refused = asked(&world, BO, thread, false).unwrap_err().message;
    let owners = format!(
        "its manager (account {}), a member of the network's owners group or whom",
        world.ada
    );
    assert!(refused.contains(&owners), "{refused}");
}

#[test]
fn existing_history_stays_and_pin_changes_only_after_destination_answers() {
    let world = world();
    let chain = &world.chain;
    commit(chain, ADA, "/home/Ada/opening.md", "Keep this opening.");
    let text = md(&scout()).replacen("+++\n", "+++\nopens_with = [\"/home/Ada/opening.md\"]\n", 1);
    commit(chain, ADA, CONFIG, &text);
    let thread = world.opened("m1", "Keep this decision", Some(WINDOW));
    chain.at(3, 0);
    super::kept::done(chain);
    let before = thread_row(chain, thread);
    change(&world, thread, false);
    assert_eq!(status(chain, thread).state, ModelChangeState::Pending);
    chain.at(4, 0);
    destination_window(chain, WINDOW);
    let (request, _) = open_request(chain);
    let sent = provider_body(chain, &request);
    assert_eq!(sent["model"], "claude-next");
    assert!(sent.to_string().contains("Keep this decision"));
    assert_eq!(sent["system"][0]["text"], "Keep this opening.");
    let last = &sent["messages"].as_array().unwrap().last().unwrap();
    assert_eq!(last["role"], "user");
    let told = last.to_string();
    assert!(told.contains("harness model-change time="), "{told}");
    assert!(told.contains("Z\\nmodel "), "{told}");
    assert_eq!(kept(chain, thread), Some(settings(MODEL)));
    chain.at(5, 0);
    answer(
        chain,
        &request,
        Answer::Output(response(
            200,
            json!({
                "id": "msg_destination", "type":"message", "role":"assistant", "model":"claude-next", "content":[{"type":"text", "text":"continuing"}], "stop_reason":"end_turn", "usage":{"input_tokens":10,"output_tokens":5}
            }),
        )),
    );
    assert!(matches!(
        status(chain, thread).state,
        ModelChangeState::Applied { .. }
    ));
    assert_eq!(kept(chain, thread), Some(settings("claude-next")));
    let after = thread_row(chain, thread);
    assert_eq!(after.id, before.id);
    assert_eq!(after.place, before.place);
    assert_eq!(after.manager, before.manager);
    assert!(after.frames > before.frames);
}

#[test]
fn smaller_destination_compacts_with_source_first() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "first", Some(WINDOW));
    chain.at(3, 0);
    super::kept::done(chain);
    world.mention("m2", "second");
    chain.at(4, 0);
    super::kept::done(chain);
    change(&world, thread, true);
    chain.at(5, 0);
    destination_window(chain, 4000);
    let (request, head) = open_request(chain);
    assert_eq!(path(&head), model_wire::SUMMARY);
    assert_eq!(provider_body(chain, &request)["model"], MODEL);
    chain.at(6, 0);
    summarized(chain, "retained decisions");
    let (request, _) = open_request(chain);
    let sent = provider_body(chain, &request);
    assert_eq!(sent["model"], "claude-next");
    assert!(sent.to_string().contains("retained decisions"));
    assert_eq!(status(chain, thread).state, ModelChangeState::Prepared);
}

#[test]
fn compacting_on_the_settings_it_has_goes_on_where_asking_for_no_change_does_nothing() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "first", Some(WINDOW));
    chain.at(3, 0);
    super::kept::done(chain);
    let same = |compact| {
        let change = Op::ChangeModel {
            thread,
            expected: settings(MODEL),
            destination: settings(MODEL),
            compact,
        };
        chain.submit(signed(ADA), PROGRAM, &change).unwrap();
        let asked = Query::ModelChange { thread };
        let Reply::ModelChange(change) = chain.query(PROGRAM, &asked).unwrap() else {
            panic!("ModelChange answers a change or none")
        };
        change
    };
    assert_eq!(same(false), None);
    let compacting = same(true).expect("compacting is a change by itself");
    assert_eq!(compacting.destination, settings(MODEL));
}

#[test]
fn request_during_active_model_waits_for_that_actual_answer() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "pending", Some(WINDOW));
    let (original, _) = open_request(chain);
    change(&world, thread, false);
    assert_eq!(open_request(chain).0.id, original.id);
    chain.at(3, 0);
    super::kept::done(chain);
    chain.at(4, 0);
    destination_window(chain, WINDOW);
    let sent = provider_body(chain, &open_request(chain).0);
    assert_eq!(sent["model"], "claude-next");
    let last = &sent["messages"].as_array().unwrap().last().unwrap();
    assert_eq!(last["role"], "user");
    let told = last.to_string();
    assert!(told.contains("harness model-change time="), "{told}");
    assert!(told.contains("Z\\nmodel "), "{told}");
}

#[test]
fn accepted_change_finishes_a_new_native_pause_on_the_source_model() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "pending native request", Some(WINDOW));
    change(&world, thread, false);
    chain.at(3, 0);
    model_says(
        chain,
        json!([
            {"type":"server_tool_use","id":"native_search","name":"web_search","input":{"query":"pending"}},
            {"type":"web_search_tool_result","tool_use_id":"native_search","content":[]}
        ]),
        "pause_turn",
    );
    let (request, _) = open_request(chain);
    assert_eq!(provider_body(chain, &request)["model"], MODEL);
    assert_eq!(status(chain, thread).state, ModelChangeState::Pending);
    chain.at(4, 0);
    super::kept::done(chain);
    chain.at(5, 0);
    destination_window(chain, WINDOW);
    assert_eq!(
        provider_body(chain, &open_request(chain).0)["model"],
        "claude-next"
    );
}

#[test]
fn stale_request_refuses_without_altering_model_or_history() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "pending", Some(WINDOW));
    let before = thread_row(chain, thread);
    let error = chain
        .submit(
            signed(ADA),
            PROGRAM,
            &Op::ChangeModel {
                thread,
                expected: settings("wrong"),
                destination: settings("claude-next"),
                compact: false,
            },
        )
        .unwrap_err();
    assert_eq!(error.code, ::program::wrong_state("").code);
    assert_eq!(thread_row(chain, thread), before);
    assert_eq!(kept(chain, thread), Some(settings(MODEL)));
}

#[test]
fn wrong_answer_model_does_not_claim_application() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "pending", Some(WINDOW));
    chain.at(3, 0);
    super::kept::done(chain);
    change(&world, thread, false);
    chain.at(4, 0);
    destination_window(chain, WINDOW);
    chain.at(5, 0);
    super::kept::done(chain);
    assert!(matches!(
        status(chain, thread).state,
        ModelChangeState::Failed { .. }
    ));
    assert_eq!(kept(chain, thread), Some(settings(MODEL)));
}

fn portable_answer(chain: &MockChain, thread: u64, model: &str, provider: &str) {
    let (request, _) = super::accounts::turn_open(chain, thread);
    let reply = model_wire::Reply {
        model: model.into(),
        lane: model_wire::Lane::of(provider, model),
        said: vec![model_wire::Block::Text {
            text: "portable reply".into(),
            citations: Vec::new(),
        }],
        stop: model_wire::Stop::EndTurn,
        usage: model_wire::Usage::default(),
        prompt: None,
        context: None,
        stop_details: None,
    };
    from_node(
        chain,
        NodeSaid::Events(vec![model::Event {
            id: request.id,
            seq: 0,
            data: model_wire::sse(&model_wire::Event::Reply(reply)).into_bytes(),
        }]),
    );
    from_node(
        chain,
        NodeSaid::End {
            id: request.id,
            events: 1,
            end: model::End::Complete(abi::encode(&http::Response {
                status: 200,
                headers: Vec::new(),
                body: Vec::new(),
            })),
        },
    );
}

#[test]
fn cross_provider_uses_portable_history_not_source_reasoning() {
    use super::accounts::{model_read_on, turn_open};
    let world = world();
    let chain = &world.chain;
    holds_account(chain, model_wire::codex::PROVIDER, ACCOUNT, false);
    let thread = world.opened("m1", "preserve my decision", Some(WINDOW));
    chain.at(3, 0);
    model_says(
        chain,
        json!([{ "type":"thinking", "thinking":"private-thought", "signature":"old-seal" }, {"type":"text", "text":"public answer"}]),
        "end_turn",
    );
    let destination = ModelKept {
        provider: model_wire::codex::PROVIDER.into(),
        model: "gpt-test".into(),
        ..settings(MODEL)
    };
    chain
        .submit(
            signed(ADA),
            PROGRAM,
            &Op::ChangeModel {
                thread,
                expected: settings(MODEL),
                destination: destination.clone(),
                compact: false,
            },
        )
        .unwrap();
    chain.at(4, 0);
    let codex = model_wire::codex::PROVIDER;
    model_read_on(chain, codex, "gpt-test", codex);
    let (request, _) = turn_open(chain, thread);
    let sent: model_wire::Request = serde_json::from_value(body(chain, &request)).unwrap();
    let fitted = model_wire::fit::fit(&sent, model_wire::codex::PROVIDER);
    let text = serde_json::to_string(&fitted).unwrap();
    assert!(text.contains("preserve my decision"));
    assert!(text.contains("public answer"));
    assert!(!text.contains("private-thought"));
    assert!(!text.contains("old-seal"));
    assert_eq!(kept(chain, thread), Some(settings(MODEL)));
    chain.at(5, 0);
    portable_answer(chain, thread, "gpt-test", model_wire::codex::PROVIDER);
    assert_eq!(kept(chain, thread), Some(destination.clone()));
    assert!(matches!(
        status(chain, thread).state,
        ModelChangeState::Applied { .. }
    ));
    chain
        .submit(
            signed(ADA),
            PROGRAM,
            &Op::ChangeModel {
                thread,
                expected: destination,
                destination: settings(MODEL),
                compact: false,
            },
        )
        .unwrap();
    chain.at(6, 0);
    let (request, _) = turn_open(chain, thread);
    let sent: model_wire::Request = serde_json::from_value(body(chain, &request)).unwrap();
    let fitted = model_wire::fit::fit(&sent, model_wire::anthropic::PROVIDER);
    assert!(
        serde_json::to_string(&fitted)
            .unwrap()
            .contains("portable reply")
    );
    chain.at(7, 0);
    portable_answer(chain, thread, MODEL, model_wire::anthropic::PROVIDER);
    assert_eq!(kept(chain, thread), Some(settings(MODEL)));
    assert!(matches!(
        status(chain, thread).state,
        ModelChangeState::Applied { .. }
    ));
}

#[test]
fn outstanding_ordinary_tool_is_not_replayed_or_a_switch_gate() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "post once", Some(WINDOW));
    chain.at(3, 0);
    model_says(
        chain,
        json!([tool_use(
            "toolu_once",
            "post",
            json!({"at":room_at("general"), "text":"one post"})
        )]),
        "tool_use",
    );
    change(&world, thread, false);
    world.mention("m2", "and now?");
    chain.at(5, 0);
    destination_window(chain, WINDOW);
    assert_eq!(
        provider_body(chain, &open_request(chain).0)["model"],
        "claude-next"
    );
    assert!(assigned(chain, RELAY).is_empty());
    let_call_run(chain, "toolu_once");
    let Reply::Call(Some(call)) = chain
        .query(
            PROGRAM,
            &Query::Call {
                thread,
                call: "toolu_once".into(),
            },
        )
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(call.thread, thread);
}

#[test]
fn destination_overflow_reuses_source_compaction_without_losing_the_input() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "first", Some(WINDOW));
    chain.at(3, 0);
    super::kept::done(chain);
    world.mention("m2", "unanswered decision");
    chain.at(4, 0);
    super::kept::done(chain);
    change(&world, thread, false);
    chain.at(5, 0);
    destination_window(chain, WINDOW);
    chain.at(6, 0);
    refused_as_too_long(chain);
    let (request, head) = open_request(chain);
    assert_eq!(path(&head), model_wire::SUMMARY);
    assert_eq!(provider_body(chain, &request)["model"], MODEL);
    assert_eq!(kept(chain, thread), Some(settings(MODEL)));
    chain.at(7, 0);
    summarized(chain, "source summary after actual target overflow");
    let (request, _) = open_request(chain);
    assert_eq!(provider_body(chain, &request)["model"], "claude-next");
    assert!(
        frames(chain, thread)
            .iter()
            .any(|body| body.text().contains("unanswered decision"))
    );
}

#[test]
fn destination_that_still_overflows_cannot_discard_or_recompact_the_same_prefix() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "retained decision", Some(WINDOW));
    chain.at(3, 0);
    super::kept::done(chain);
    change(&world, thread, true);
    chain.at(4, 0);
    destination_window(chain, WINDOW);
    chain.at(5, 0);
    summarized(chain, "portable decision");
    chain.at(6, 0);
    refused_as_too_long(chain);
    assert!(matches!(
        status(chain, thread).state,
        ModelChangeState::Failed { .. }
    ));
    assert!(called(chain).is_empty());
    assert_eq!(kept(chain, thread), Some(settings(MODEL)));
    assert!(
        frames(chain, thread)
            .iter()
            .any(|body| body.text().contains("retained decision"))
    );
}

#[test]
fn native_pause_is_not_silently_abandoned() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "search", Some(WINDOW));
    chain.at(3, 0);
    model_says(
        chain,
        json!([{ "type":"server_tool_use", "id":"native_pending", "name":"web_search", "input":{"query":"pending"} }]),
        "pause_turn",
    );
    let before = thread_row(chain, thread);
    assert!(before.paused());
    let error = chain
        .submit(
            signed(ADA),
            PROGRAM,
            &Op::ChangeModel {
                thread,
                expected: settings(MODEL),
                destination: settings("claude-next"),
                compact: false,
            },
        )
        .unwrap_err();
    assert_eq!(error.code, ::program::wrong_state("").code);
    assert_eq!(thread_row(chain, thread), before);
}

#[test]
fn a_destination_of_a_provider_model_serves_none_of_is_refused_at_request() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "retain", Some(WINDOW));
    chain.at(3, 0);
    super::kept::done(chain);
    let refused = chain
        .submit(
            signed(ADA),
            PROGRAM,
            &Op::ChangeModel {
                thread,
                expected: settings(MODEL),
                destination: ModelKept {
                    provider: "unrouted".into(),
                    ..settings("other")
                },
                compact: false,
            },
        )
        .unwrap_err();
    assert!(
        format!("{refused:?}").contains("model serves no provider unrouted"),
        "{refused:?}"
    );
    let Reply::ModelChange(recorded) = chain
        .query(PROGRAM, &Query::ModelChange { thread })
        .unwrap()
    else {
        panic!()
    };
    assert!(recorded.is_none());
    assert_eq!(kept(chain, thread), Some(settings(MODEL)));
    assert!(called(chain).is_empty());
    world.mention("m2", "still answered");
    chain.at(4, 0);
    let (request, _) = open_request(chain);
    assert_eq!(provider_body(chain, &request)["model"], MODEL);
}

#[test]
fn summary_failure_keeps_the_old_model_and_original_input() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "do not drop", Some(WINDOW));
    chain.at(3, 0);
    super::kept::done(chain);
    world.mention("m2", "recent");
    chain.at(4, 0);
    super::kept::done(chain);
    change(&world, thread, true);
    chain.at(5, 0);
    destination_window(chain, WINDOW);
    chain.at(6, 0);
    let (request, _) = open_request(chain);
    answer(
        chain,
        &request,
        Answer::Output(response(
            400,
            json!({"error":{"message":"summary refused"}}),
        )),
    );
    assert!(matches!(
        status(chain, thread).state,
        ModelChangeState::Failed { .. }
    ));
    assert_eq!(kept(chain, thread), Some(settings(MODEL)));
    assert!(
        frames(chain, thread)
            .iter()
            .any(|body| body.text().contains("do not drop"))
    );
}

#[test]
fn a_failed_change_goes_on_with_the_kept_settings() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "pending", Some(WINDOW));
    chain.at(3, 0);
    super::kept::done(chain);
    change(&world, thread, false);
    chain.at(4, 0);
    destination_window(chain, WINDOW);
    chain.at(5, 0);
    super::kept::done(chain);
    assert!(matches!(
        status(chain, thread).state,
        ModelChangeState::Failed { .. }
    ));
    assert!(
        chain
            .submit(signed(BO), PROGRAM, &Op::Retry { thread })
            .is_err()
    );
    world.mention("m2", "after the failed change");
    chain.at(6, 0);
    let (request, _) = open_request(chain);
    let sent = provider_body(chain, &request);
    assert_eq!(sent["model"], MODEL);
    assert!(sent.to_string().contains("after the failed change"));
    assert_eq!(kept(chain, thread), Some(settings(MODEL)));
}

#[test]
fn exhausted_destination_retries_fail_the_transition_and_keep_the_source_pin() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "retained input", Some(WINDOW));
    chain.at(3, 0);
    super::kept::done(chain);
    change(&world, thread, false);
    chain.at(4, 0);
    destination_window(chain, WINDOW);
    let mut height = 5;
    for attempt in 1..=4 {
        chain.at(height, 0);
        let (request, _) = open_request(chain);
        answer(
            chain,
            &request,
            Answer::Output(response(
                429,
                json!({"type":"error","error":{"type":"rate_limit_error","message":"target unavailable"}}),
            )),
        );
        if attempt < 4 {
            height += (1u64 << (attempt - 1)) + 1;
        }
    }
    assert!(matches!(
        status(chain, thread).state,
        ModelChangeState::Failed { .. }
    ));
    assert_eq!(kept(chain, thread), Some(settings(MODEL)));
    world.mention("m2", "after the spent destination");
    chain.at(height + 1, 0);
    let (request, _) = open_request(chain);
    assert_eq!(provider_body(chain, &request)["model"], MODEL);
    assert!(matches!(
        status(chain, thread).state,
        ModelChangeState::Failed { .. }
    ));
    assert_eq!(kept(chain, thread), Some(settings(MODEL)));
}

#[test]
fn a_compaction_on_the_source_provider_is_never_sent_as_the_destinations_account() {
    use super::accounts::{model_read_on, offered_on};
    let mut world = world();
    offered_on(&mut world, SERVICE, &["g"]);
    let chain = &world.chain;
    holds_account(chain, model_wire::codex::PROVIDER, ACCOUNT, false);
    let thread = world.opened("m1", "preserve my decision", Some(WINDOW));
    chain.at(3, 0);
    super::kept::done(chain);
    let destination = ModelKept {
        provider: model_wire::codex::PROVIDER.into(),
        model: "gpt-test".into(),
        ..settings(MODEL)
    };
    let change = Op::ChangeModel {
        thread,
        expected: settings(MODEL),
        destination,
        compact: true,
    };
    chain.submit(signed(ADA), PROGRAM, &change).unwrap();
    chain.at(4, 0);
    let codex = model_wire::codex::PROVIDER;
    model_read_on(chain, codex, "gpt-test", codex);
    let (request, head) = open_request(chain);
    assert_eq!(path(&head), model_wire::SUMMARY);
    let target = body(chain, &request)["target"].clone();
    assert_eq!(
        target["kind"], "unpinned",
        "the source has no offer: {target}"
    );
}

#[test]
fn a_destination_refused_for_good_gives_its_account_back() {
    let mut world = world();
    super::accounts::offered(&mut world, &["a"]);
    let chain = &world.chain;
    let thread = world.opened("m1", "first", Some(WINDOW));
    chain.at(3, 0);
    super::kept::done(chain);
    change(&world, thread, false);
    chain.at(4, 0);
    destination_window(chain, WINDOW);
    chain.at(5, 0);
    let (request, _) = open_request(chain);
    let failure = model_wire::Failure::new(model_wire::Class::Provider, "bad request");
    let body = serde_json::to_value(&failure).unwrap();
    answer(chain, &request, Answer::Output(response(400, body)));
    assert!(matches!(
        status(chain, thread).state,
        ModelChangeState::Failed { .. }
    ));
    world.mention("m2", "after the refused destination");
    chain.at(6, 0);
    let (request, _) = open_request(chain);
    assert_eq!(provider_body(chain, &request)["model"], MODEL);
}

#[test]
fn a_change_names_each_setting_it_moves() {
    let provider = model_wire::anthropic::PROVIDER;
    let compacting = ModelKept {
        compact_at: Some(450_000),
        ..settings(MODEL)
    };
    assert_eq!(
        crate::wire::notice::model_changes(&settings(MODEL), &compacting),
        format!("model unchanged ({provider}/{MODEL}), compact_at default → 450000")
    );
    let thinking = ModelKept {
        thinking: Some(crate::config::Thinking::High),
        ..settings("claude-next")
    };
    assert_eq!(
        crate::wire::notice::model_changes(&settings(MODEL), &thinking),
        format!("model {provider}/{MODEL} → {provider}/claude-next, thinking default → high")
    );
}
