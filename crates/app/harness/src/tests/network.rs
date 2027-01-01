use std::collections::BTreeMap;

use ::program::schema::{interface, returns, roots};
use ::program::tools::Tools;
use ::program::{Error, Program, QueryCtx, invalid};
use borsh::schema::{BorshSchemaContainer, Definition, Fields};
use programs::Programs;

use super::*;
use crate::SearchPart;
use crate::schema::tests::{code_with, described_code, listed, module, packed, tooled};

fn schemed() -> World {
    schemed_with(tooled::<files::Files>())
}

fn schemed_with(files_code: Vec<u8>) -> World {
    schemed_listing(files_code, Vec::new())
}

fn schemed_listing(files_code: Vec<u8>, more: Vec<(&'static str, Vec<u8>)>) -> World {
    let mut world = world();
    world.chain.seat::<Programs>(programs::PROGRAM);
    let mut codes = vec![
        (chat::PROGRAM, tooled::<chat::Chat>()),
        (
            ::conversations::PROGRAM,
            packed::<::conversations::Conversations>(),
        ),
        (files::PROGRAM, files_code),
        (egress::PROGRAM, packed::<Egress>()),
        ("valset", module(&[])),
    ];
    codes.extend(more);
    listed(&world.chain, &codes);
    let closed = chat::Op::CreateChannel {
        channel_id: "closed".into(),
        name: "closed".into(),
        post_policy: chat::PostPolicy::MembersOnly,
    };
    world
        .chain
        .submit(signed(BO), chat::PROGRAM, &closed)
        .unwrap();
    world
}

fn called(world: &World, calls: &[(&str, &str, Value)]) -> u64 {
    let thread = world.opened("m1", "use the network", Some(WINDOW));
    turn(&world.chain, 3, calls);
    thread
}

fn turn(chain: &MockChain, height: u64, calls: &[(&str, &str, Value)]) {
    chain.at(height, 0);
    let uses: Vec<Value> = calls
        .iter()
        .map(|(id, tool, input)| tool_use(id, tool, input.clone()))
        .collect();
    model_says(chain, Value::Array(uses), "tool_use");
    chain.at(height + 1, 0);
    for (id, _, _) in calls {
        let_call_run(chain, id);
    }
}

fn json_result(chain: &MockChain, thread: u64, call: &str) -> Value {
    let (text, failed) = result_of(chain, thread, call);
    assert!(!failed, "{call}: {text}");
    serde_json::from_str(&text).unwrap()
}

fn refusal(chain: &MockChain, thread: u64, call: &str) -> String {
    let (text, failed) = result_of(chain, thread, call);
    assert!(failed, "{call}: {text}");
    text
}

pub(super) fn head(chain: &MockChain) -> BlobId {
    let files::Reply::Head(Some(head)) = chain.query(files::PROGRAM, &files::Query::Head).unwrap()
    else {
        panic!("files has a head")
    };
    head.id
}

#[test]
fn the_model_reads_a_programs_shapes_asks_its_queries_and_reads_the_replies() {
    let world = schemed();
    let chain = &world.chain;
    let calls = [
        (
            "s_chat",
            "network_schema",
            json!({ "program": chat::PROGRAM, "whole": true }),
        ),
        (
            "s_files",
            "network_schema",
            json!({ "program": files::PROGRAM, "whole": true }),
        ),
        (
            "q_chat",
            "network_query",
            json!({ "program": chat::PROGRAM, "query": { "channel": { "channel_id": "general" } } }),
        ),
        (
            "q_files",
            "network_query",
            json!({ "program": files::PROGRAM, "query": { "stat": { "path": CONFIG } } }),
        ),
    ];
    let thread = called(&world, &calls);

    let shape = json_result(chain, thread, "s_chat");
    assert_eq!(
        (
            &shape["program"],
            &shape["op"],
            &shape["query"],
            &shape["reply"]
        ),
        (
            &json!(chat::PROGRAM),
            &json!("Op"),
            &json!("Query"),
            &json!("Reply")
        )
    );
    assert_eq!(
        shape["types"]["Op"]["enum"]["create_channel"]["struct"]["name"],
        json!("string")
    );
    let files_shape = json_result(chain, thread, "s_files");
    assert_eq!(files_shape["types"]["Query"]["enum"]["head"], json!(null));

    let channel = json_result(chain, thread, "q_chat");
    let info = &channel["reply"]["channel"];
    assert_eq!(info["channel"]["name"], "general");
    let stat = json_result(chain, thread, "q_files");
    let snapshot = &stat["reply"]["stat"]["snapshot"];
    assert_eq!(
        *snapshot,
        json!({ "sha256": abi::hex(head(chain).digest()) })
    );
}

// the call that reads a file whose bytes storages alone have, so the read waits to be answered
fn notes_kept_elsewhere(chain: &MockChain) -> Value {
    let (path, text) = ("/shared/notes.md", "noted\n");
    commit(chain, ADA, path, text);
    chain.stow_away(&super::copies::chunk(text.as_bytes()));
    let read = json!({ "path": path, "offset": 0, "len": 64 });
    json!({ "program": files::PROGRAM, "query": { "read": read } })
}

#[test]
fn a_query_of_another_program_is_asked_of_that_program_itself_and_its_reply_read_back() {
    let world = schemed();
    let chain = &world.chain;
    let input = notes_kept_elsewhere(chain);
    let thread = world.opened("m1", "read the notes", Some(WINDOW));
    chain.at(3, 0);
    let read = tool_use("q_files", "network_query", input);
    model_says(chain, json!([read]), "tool_use");
    chain.at(4, 0);
    let asked: Vec<_> = chain.reads().into_iter().map(|(_, open)| open).collect();
    assert_eq!(asked.len(), 1, "one read is asked: {asked:?}");
    assert_eq!(
        asked[0].target,
        files::PROGRAM,
        "files is asked, not harness"
    );
    let its_own_query = ::program::asked_within(&asked[0].query);
    assert!(
        matches!(
            abi::decode::<files::Query>(&its_own_query),
            Ok(files::Query::Read { .. })
        ),
        "files is asked its own query"
    );
    assert_eq!(
        asked[0].query,
        ::program::reads_for(world.agent, its_own_query),
        "the query names the agent it is read for"
    );
    let_call_run(chain, "q_files");
    let read = json_result(chain, thread, "q_files");
    assert_eq!(
        read["reply"]["contents"]["snapshot"],
        json!({ "sha256": abi::hex(head(chain).digest()) })
    );
}

#[test]
fn a_program_whose_schema_declares_no_envelope_is_asked_the_bare_query() {
    let world = schemed_with(code_with(&before_returns(interface::<files::Files>())));
    let chain = &world.chain;
    let input = notes_kept_elsewhere(chain);
    world.opened("m1", "read the notes", Some(WINDOW));
    chain.at(3, 0);
    let read = tool_use("q_files", "network_query", input);
    model_says(chain, json!([read]), "tool_use");
    chain.at(4, 0);
    let asked: Vec<_> = chain.reads().into_iter().map(|(_, open)| open).collect();
    assert_eq!(asked.len(), 1, "one read is asked: {asked:?}");
    assert!(
        matches!(
            abi::decode::<files::Query>(&asked[0].query),
            Ok(files::Query::Read { .. })
        ),
        "a build from before the envelope could not read one"
    );
}

#[test]
fn an_agent_reads_its_own_tally_and_usage_from_a_tool_call_but_no_calls_answer() {
    let world = schemed_listing(
        packed::<files::Files>(),
        vec![(PROGRAM, packed::<crate::Harness>())],
    );
    let chain = &world.chain;
    let thread = world.opened("m1", "read your own usage", Some(WINDOW));
    let asked = |query: Value| json!({ "program": PROGRAM, "query": query });
    let calls = [
        (
            "q_tally",
            "network_query",
            asked(json!({ "tally": { "thread": thread } })),
        ),
        (
            "q_usage",
            "network_query",
            asked(json!({ "usage": {
                "agent": world.agent,
                "from": 0,
                "to": 1,
                "page": { "limit": 20 },
            } })),
        ),
        (
            "q_tool",
            "network_query",
            asked(json!({ "tool": { "thread": thread, "call": "q_tally" } })),
        ),
    ];
    turn(chain, 3, &calls);

    let Reply::Tally(tally) = chain.query(PROGRAM, &Query::Tally { thread }).unwrap() else {
        panic!("harness answers a tally")
    };
    assert!(tally.usage.input > 0);
    let read = json_result(chain, thread, "q_tally");
    assert_eq!(
        read["reply"]["tally"]["usage"],
        json!({
            "input": tally.usage.input,
            "output": tally.usage.output,
            "cache_read": tally.usage.cache_read,
            "cache_write": tally.usage.cache_write,
        })
    );

    let Reply::Usage(report) = chain
        .query(
            PROGRAM,
            &Query::Usage {
                agent: world.agent,
                from: 0,
                to: 1,
                page: PageRequest::every(),
            },
        )
        .unwrap()
    else {
        panic!("harness answers a usage page")
    };
    let turns = report
        .records
        .items
        .iter()
        .filter(|record| !matches!(record.kind, UsageKind::Tool { .. }))
        .count();
    assert!(turns > 0);
    let usage = json_result(chain, thread, "q_usage");
    let items = usage["reply"]["usage"]["records"]["items"]
        .as_array()
        .unwrap();
    let read_turns = items
        .iter()
        .filter(|record| record["kind"].get("tool").is_none())
        .count();
    assert_eq!(read_turns, turns);

    assert!(refusal(chain, thread, "q_tool").contains("not from inside another tool call"));
}

#[test]
fn an_op_is_the_agents_and_the_program_allows_or_refuses_it() {
    let world = schemed();
    let chain = &world.chain;
    let base = json!({ "sha256": abi::hex(head(chain).digest()) });
    let post = |channel: &str, id: &str| {
        json!({ "program": ::conversations::PROGRAM, "op": { "post": {
            "at": { "resource": { "program": chat::PROGRAM, "kind": "room", "id": channel }, "anchor": [] },
            "message_id": id,
            "blocks": [{ "paragraph": [{ "text": "hello", "marks": [] }] }],
            "in_timeline": false,
        } } })
    };
    let commit = |path: &str| {
        json!({ "program": files::PROGRAM, "op": { "commit": {
            "base": base,
            "message": "notes",
            "changes": [{ "mkdir": { "path": path } }],
        } } })
    };
    let calls = [
        ("c_post", "network_call", post("general", "net-1")),
        ("c_closed", "network_call", post("closed", "net-2")),
        ("c_home", "network_call", commit("/home/Scout/notes")),
        ("c_root", "network_call", commit("/home/Ada")),
    ];
    let thread = called(&world, &calls);

    assert_eq!(json_result(chain, thread, "c_post"), json!({ "ok": true }));
    let asked = ::conversations::Query::MessageById {
        message_id: "net-1".into(),
    };
    let ::conversations::Reply::Message(Some(posted)) =
        chain.query(::conversations::PROGRAM, &asked).unwrap()
    else {
        panic!("the post landed")
    };
    assert_eq!(posted.author, Principal::Account(world.agent));
    assert_eq!(posted.text, "hello");
    let closed = refusal(chain, thread, "c_closed");
    assert!(closed.starts_with(code::UNAUTHORIZED), "{closed}");

    let home = json_result(chain, thread, "c_home");
    let snapshot = json!({ "sha256": abi::hex(head(chain).digest()) });
    assert_eq!(home, json!({ "ok": true, "returned": snapshot }));
    let root = refusal(chain, thread, "c_root");
    assert!(root.starts_with(code::UNAUTHORIZED), "{root}");
}

#[test]
fn an_unknown_program_or_input_that_fits_no_shape_fails_with_its_reason() {
    let world = schemed();
    let chain = &world.chain;
    let calls = [
        (
            "u_schema",
            "network_schema",
            json!({ "program": "nowhere" }),
        ),
        (
            "u_query",
            "network_query",
            json!({ "program": "nowhere", "query": "head" }),
        ),
        ("u_plain", "network_schema", json!({ "program": "valset" })),
        (
            "m_variant",
            "network_query",
            json!({ "program": chat::PROGRAM, "query": { "shout": {} } }),
        ),
        (
            "m_field",
            "network_call",
            json!({ "program": ::conversations::PROGRAM, "op": { "react": { "resource": { "program": chat::PROGRAM, "kind": "room", "id": "general" }, "seq": "first", "emoji": "+1", "on": true } } }),
        ),
        (
            "m_missing",
            "network_call",
            json!({ "program": files::PROGRAM, "op": { "commit": { "message": "v1" } } }),
        ),
    ];
    let thread = called(&world, &calls);

    for call in ["u_schema", "u_query"] {
        let text = refusal(chain, thread, call);
        assert!(text.starts_with(code::UNKNOWN_PROGRAM), "{text}");
    }
    let plain = refusal(chain, thread, "u_plain");
    assert!(plain.starts_with(code::UNSUPPORTED), "{plain}");
    let variant = refusal(chain, thread, "m_variant");
    assert!(
        variant.starts_with(code::INVALID_INPUT) && variant.contains("shout"),
        "{variant}"
    );
    let field = refusal(chain, thread, "m_field");
    assert!(field.contains("op.react.seq"), "{field}");
    let missing = refusal(chain, thread, "m_missing");
    assert!(missing.contains("changes"), "{missing}");
}

#[test]
fn a_call_whose_input_is_not_an_object_of_its_fields_is_refused_before_it_runs() {
    let world = schemed();
    let chain = &world.chain;
    let thread = world.opened("m1", "use the network", Some(WINDOW));
    chain.at(3, 0);
    let calls = json!([
        tool_use("b_none", "network_call", json!({ "op": "leave" })),
        tool_use("b_text", "network_query", json!(chat::PROGRAM)),
    ]);
    model_says(chain, calls, "tool_use");
    let refused: Vec<String> = frames(chain, thread)
        .into_iter()
        .filter_map(|body| match body {
            Body::Refused { call, problem, .. } => Some(format!("{call}: {problem}")),
            _ => None,
        })
        .collect();
    assert_eq!(refused.len(), 2, "{refused:?}");
    assert!(
        refused[0].starts_with("b_none: network_call input"),
        "{refused:?}"
    );
    assert!(
        refused[1].starts_with("b_text: network_query input"),
        "{refused:?}"
    );
    assert!(assigned(chain, RELAY).is_empty());
}

// files' interface as a schema packed before interfaces named what ops return: op, query and
// reply alone.
fn before_returns(schema: BorshSchemaContainer) -> BorshSchemaContainer {
    let roots = roots(&schema).unwrap();
    let fields = [
        ("op", roots.op),
        ("query", roots.query),
        ("reply", roots.reply),
    ]
    .map(|(field, declaration)| (field.to_owned(), declaration.to_owned()));
    let mut definitions: BTreeMap<_, _> = schema
        .definitions()
        .map(|(declaration, definition)| (declaration.clone(), definition.clone()))
        .collect();
    let interface = Definition::Struct {
        fields: Fields::NamedFields(fields.to_vec()),
    };
    definitions.insert("Interface".to_owned(), interface);
    BorshSchemaContainer::new("Interface".to_owned(), definitions)
}

// files' op, query and reply, with tools that say nothing of what its ops return.
pub(super) struct Unsaid;

impl Program for Unsaid {
    const NAME: &'static str = files::PROGRAM;
    type Op = files::Op;
    type Query = files::Query;
    type Reply = files::Reply;
    const TABLES: &'static [::program::schema::Table] = &[];

    fn query(_: &QueryCtx, _: files::Query) -> Result<files::Reply, Error> {
        Err(invalid("only its schema is listed"))
    }
}

struct Misread;

impl Program for Misread {
    const NAME: &'static str = files::PROGRAM;
    type Op = files::Op;
    type Query = files::Query;
    type Reply = files::Reply;
    const TABLES: &'static [::program::schema::Table] = &[];

    fn tools() -> Tools {
        Tools {
            returns: const { &[returns::<u8>("Commit")] },
            ..Tools::default()
        }
    }

    fn query(_: &QueryCtx, _: files::Query) -> Result<files::Reply, Error> {
        Err(invalid("only its schema is listed"))
    }
}

pub(super) fn notes(chain: &MockChain) -> Value {
    let base = json!({ "sha256": abi::hex(head(chain).digest()) });
    json!({ "program": files::PROGRAM, "op": { "commit": {
        "base": base,
        "message": "notes",
        "changes": [{ "mkdir": { "path": "/home/Scout/notes" } }],
    } } })
}

// What the files `Commit` the agent calls answers, beside files' shapes, with `files_code` listed
// as files' code.
fn committed(files_code: Vec<u8>) -> (Value, Value, BlobId) {
    let world = schemed_with(files_code);
    let chain = &world.chain;
    let calls = [
        ("c_notes", "network_call", notes(chain)),
        (
            "s_files",
            "network_schema",
            json!({ "program": files::PROGRAM, "whole": true }),
        ),
    ];
    let thread = called(&world, &calls);
    let answer = json_result(chain, thread, "c_notes");
    let shape = json_result(chain, thread, "s_files");
    (answer, shape, head(chain))
}

pub(super) fn reads_as_nothing_more_than(answer: &Value, output: &[u8]) {
    let sha256 = abi::hex(<sha2::Sha256 as sha2::Digest>::digest(output).as_slice());
    assert_eq!(
        (&answer["len"], &answer["sha256"]),
        (&json!(output.len()), &json!(sha256)),
        "{answer}"
    );
    assert!(answer.get("returned").is_none(), "{answer}");
}

#[test]
fn an_output_a_schema_from_before_returns_names_no_type_for_says_why_with_its_length_and_sha256() {
    let before = before_returns(interface::<files::Files>());
    let (answer, shape, head) = committed(code_with(&before));
    reads_as_nothing_more_than(&answer, &abi::encode(&head));
    let unread = answer["unread"].as_str().unwrap();
    let why = format!(
        "the schema of program {} names no type for what its ops return",
        files::PROGRAM
    );
    assert!(unread.starts_with(&why), "{unread}");
    assert!(shape.get("returns").is_none(), "{shape}");
}

#[test]
fn an_op_whose_program_names_no_return_for_it_answers_its_length_and_sha256_and_names_the_op() {
    let (answer, shape, head) = committed(code_with(&interface::<Unsaid>()));
    reads_as_nothing_more_than(&answer, &abi::encode(&head));
    let unread = answer["unread"].as_str().unwrap();
    assert!(
        unread.contains("names no type for what its op commit returns"),
        "{unread}"
    );
    assert_eq!(shape["returns"], json!({}));
}

#[test]
fn an_output_that_does_not_read_as_its_declared_type_says_why_with_its_length_and_sha256() {
    let (answer, shape, head) = committed(code_with(&interface::<Misread>()));
    reads_as_nothing_more_than(&answer, &abi::encode(&head));
    let unread = answer["unread"].as_str().unwrap();
    let why = format!(
        "the output does not read as u8, the type the schema of program {} names for its op commit: ",
        files::PROGRAM
    );
    assert!(
        unread.starts_with(&why) && unread.ends_with("bytes are left after the value"),
        "{unread}"
    );
    assert_eq!(shape["returns"], json!({ "commit": "u8" }));
}

fn branch_oids(chain: &MockChain, branch: &str) -> Vec<String> {
    let asked = forge::Query::Log {
        repo: "notes".into(),
        from: forge::Revision::Ref(format!("refs/heads/{branch}").into_bytes()),
        exclude: None,
        page: PageRequest::first(16),
    };
    let forge::Reply::Log { page, .. } = chain.query(forge::PROGRAM, &asked).unwrap() else {
        panic!("a log answers Log")
    };
    page.items.into_iter().map(|commit| commit.oid).collect()
}

#[test]
fn a_forge_merge_reads_back_as_the_reply_forges_schema_names_for_it() {
    let mut world = super::forge_commit::forged(10_000);
    world.chain.seat::<Programs>(programs::PROGRAM);
    listed(&world.chain, &[(forge::PROGRAM, tooled::<forge::Forge>())]);
    let chain = &world.chain;
    let thread = world.opened("m1", "merge a branch", Some(WINDOW));
    let commit = |id: &'static str, branch: &str| {
        let file = json!({ "path": format!("{id}.md"), "content": id });
        let input = json!({ "repo": "notes", "branch": branch, "files": [file], "message": id });
        (id, "forge_commit", input)
    };
    turn(chain, 3, &[commit("c_main", "main")]);
    turn(chain, 5, &[commit("c_side", "side")]);
    // both commits carry one time, so a log may list them in either order
    let [main]: [String; 1] = branch_oids(chain, "main").try_into().unwrap();
    let side = branch_oids(chain, "side")
        .into_iter()
        .find(|oid| *oid != main)
        .unwrap();
    let merge = json!({ "program": forge::PROGRAM, "op": { "merge": {
        "repo": "notes",
        "into": abi::hex(b"refs/heads/main"),
        "from": { "ref": abi::hex(b"refs/heads/side") },
        "expected_into": main,
        "expected_from": side,
        "result": side,
        "change": null,
    } } });
    let log = |branch: &str| {
        let from = json!({ "ref": { "utf8": format!("refs/heads/{branch}") } });
        let page = json!({ "after": null, "limit": 1 });
        let log = json!({ "repo": "notes", "from": from, "exclude": null, "page": page });
        json!({ "program": forge::PROGRAM, "query": { "log": log } })
    };
    let calls = [
        ("c_merge", "network_call", merge),
        (
            "s_forge",
            "network_schema",
            json!({ "program": forge::PROGRAM, "whole": true }),
        ),
        ("q_side", "network_query", log("side")),
        ("q_gone", "network_query", log("gone")),
    ];
    turn(chain, 7, &calls);
    // a ref written as text inside an enum reads as its bytes, and one forge lacks is named
    let read = json_result(chain, thread, "q_side");
    assert_eq!(read["reply"]["log"]["tip"], json!(side), "{read}");
    let gone = refusal(chain, thread, "q_gone");
    assert!(gone.contains("no ref refs/heads/gone"), "{gone}");

    let merged = json_result(chain, thread, "c_merge");
    let reply = &merged["returned"]["merged"];
    assert_eq!(reply["oid"], json!(side), "{merged}");
    assert_eq!(reply["change"], json!(null), "{merged}");
    assert!(reply["height"].is_u64(), "{merged}");
    assert!(merged.get("unread").is_none(), "{merged}");
    let merged_main = branch_oids(chain, "main");
    assert!(
        merged_main.len() == 2 && merged_main.contains(&side),
        "{merged_main:?}"
    );
    let shape = json_result(chain, thread, "s_forge");
    assert_eq!(shape["returns"]["merge"], json!("OpReply"));
    assert!(shape["returns"].get("push").is_none(), "{shape}");
    let reply_shape = &shape["types"]["OpReply"]["enum"]["merged"];
    assert!(reply_shape.is_object(), "{shape}");
}

const PODS: &str = "pods";

pub(super) fn served(chain: &MockChain) {
    answered_by_the_node(chain, PODS);
}

pub(super) fn pods_get(target: &str) -> Value {
    json!({ "program": egress::PROGRAM, "op": { "request": {
        "request": { "http": {
            "service": PODS,
            "head": { "method": "get", "target": target, "headers": [] },
            "body": [],
        } },
        "delivery": "whole",
        "wait": null,
    } } })
}

pub(super) fn pods_answer(chain: &MockChain, target: &str, output: Vec<u8>) {
    let asked = |row: &RequestRow| match &row.request {
        Request::Http { head, .. } => head.target == target,
        Request::Relay { .. } | Request::Crosspond { .. } => false,
    };
    let rows = assigned(chain, PODS);
    let row = rows.iter().find(|row| asked(row)).expect("pods is asked");
    answer(chain, &row, Answer::Output(output));
}

pub(super) fn http_answer(status: u16, content_type: &str, body: &[u8]) -> Vec<u8> {
    abi::encode(&http::Response {
        status,
        headers: vec![("content-type".into(), content_type.into())],
        body: body.to_vec(),
    })
}

#[test]
fn an_http_answer_egress_delivers_whole_reads_as_its_status_headers_and_body() {
    let world = schemed();
    let chain = &world.chain;
    served(chain);
    let calls = [
        ("h_json", "network_call", pods_get("/v1/pods")),
        ("h_text", "network_call", pods_get("/v1/pods/p/logs")),
        ("h_bytes", "network_call", pods_get("/v1/pods/p/blob")),
        ("h_broken", "network_call", pods_get("/v1/usage")),
    ];
    let thread = called(&world, &calls);
    chain.at(5, 0);
    let pod = br#"{"pod": {"name": "duckpond-1"}}"#;
    let created = http_answer(201, "application/json", pod);
    let logs = http_answer(200, "text/plain", b"fetched\nbuilt\n");
    let bytes = http_answer(200, "application/octet-stream", &[0xff, 0, 0xfe]);
    pods_answer(chain, "/v1/pods", created);
    pods_answer(chain, "/v1/pods/p/logs", logs);
    pods_answer(chain, "/v1/pods/p/blob", bytes);
    pods_answer(chain, "/v1/usage", b"no response".to_vec());

    assert_eq!(
        json_result(chain, thread, "h_json"),
        json!({
            "ok": true,
            "status": 201,
            "headers": [["content-type", "application/json"]],
            "body": { "pod": { "name": "duckpond-1" } },
            "body_as": "json",
        })
    );
    assert_eq!(
        json_result(chain, thread, "h_text"),
        json!({
            "ok": true,
            "status": 200,
            "headers": [["content-type", "text/plain"]],
            "body": "fetched\nbuilt\n",
            "body_as": "text",
        })
    );
    let raw = json_result(chain, thread, "h_bytes");
    assert_eq!(
        (&raw["body"], &raw["body_as"]),
        (&json!("ff00fe"), &json!("hex"))
    );
    assert!(raw.get("returned").is_none(), "{raw}");
    let broken = json_result(chain, thread, "h_broken");
    reads_as_nothing_more_than(&broken, b"no response");
    assert!(broken.get("status").is_none(), "{broken}");
    let unread = broken["unread"].as_str().unwrap();
    assert!(
        unread.starts_with("the answer is no HTTP response"),
        "{unread}"
    );
}

#[test]
fn an_op_or_query_written_as_json_text_is_read_as_the_json_it_holds() {
    let world = schemed();
    let chain = &world.chain;
    let query = json!({ "channel": { "channel_id": "general" } }).to_string();
    let op = json!({ "post": {
        "at": { "resource": { "program": chat::PROGRAM, "kind": "room", "id": "general" }, "anchor": [] },
        "message_id": "net-text",
        "blocks": [{ "paragraph": [{ "text": "hello", "marks": [] }] }],
        "in_timeline": false,
    } })
    .to_string();
    let calls = [
        (
            "q_text",
            "network_query",
            json!({ "program": chat::PROGRAM, "query": query }),
        ),
        (
            "c_text",
            "network_call",
            json!({ "program": ::conversations::PROGRAM, "op": op }),
        ),
        (
            "q_unit",
            "network_query",
            json!({ "program": files::PROGRAM, "query": "head" }),
        ),
    ];
    let thread = called(&world, &calls);

    let channel = json_result(chain, thread, "q_text");
    assert_eq!(channel["reply"]["channel"]["channel"]["name"], "general");
    assert_eq!(json_result(chain, thread, "c_text"), json!({ "ok": true }));
    let asked = ::conversations::Query::MessageById {
        message_id: "net-text".into(),
    };
    let ::conversations::Reply::Message(Some(posted)) =
        chain.query(::conversations::PROGRAM, &asked).unwrap()
    else {
        panic!("the post landed")
    };
    assert_eq!(posted.text, "hello");
    let head = json_result(chain, thread, "q_unit");
    assert!(head["reply"]["head"].is_object(), "{head}");
}

// A world whose chat code tells of its ops and queries as founding packs it, beside files' code,
// which carries only its schema, valset's, which carries neither, and odd's, whose tools section
// is no JSON object.
fn described() -> World {
    let mut world = world();
    world.chain.seat::<Programs>(programs::PROGRAM);
    let chat_code = described_code(
        &interface::<chat::Chat>(),
        &<chat::Chat as Program>::tools(),
    );
    let conversations_code = described_code(
        &interface::<::conversations::Conversations>(),
        &<::conversations::Conversations as Program>::tools(),
    );
    let codes = [
        (chat::PROGRAM, chat_code),
        (::conversations::PROGRAM, conversations_code),
        (files::PROGRAM, packed::<files::Files>()),
        ("valset", module(&[])),
        ("odd", module(&[(::program::tools::SECTION, b"[]")])),
    ];
    listed(&world.chain, &codes);
    world
}

#[test]
fn the_model_finds_a_program_unfolds_one_op_and_sends_its_example_edited() {
    let world = described();
    let chain = &world.chain;
    let told = <::conversations::Conversations as Program>::tools();
    let post = told.ops.iter().find(|tool| tool.variant == "Post");
    let post = post.unwrap().description;
    let calls = [
        ("d_all", "network_schema", json!({})),
        (
            "d_conversations",
            "network_schema",
            json!({ "program": ::conversations::PROGRAM }),
        ),
        (
            "d_files",
            "network_schema",
            json!({ "program": files::PROGRAM, "whole": null }),
        ),
        (
            "d_post",
            "network_schema",
            json!({ "program": ::conversations::PROGRAM, "op": "post" }),
        ),
        (
            "d_roots",
            "network_schema",
            json!({ "program": ::conversations::PROGRAM, "query": "Roots" }),
        ),
        (
            "d_commit",
            "network_schema",
            json!({ "program": files::PROGRAM, "op": "commit" }),
        ),
        (
            "d_whole",
            "network_schema",
            json!({ "program": chat::PROGRAM, "whole": true }),
        ),
    ];
    let thread = called(&world, &calls);

    let all = json_result(chain, thread, "d_all");
    let about = |program: &str| {
        let rows = all["programs"].as_array().unwrap();
        let row = rows.iter().find(|row| row["program"] == program);
        row.map(|row| row["about"].clone())
    };
    assert_eq!(
        about(::conversations::PROGRAM),
        Some(json!(told.about)),
        "{all}"
    );
    assert_eq!(about(files::PROGRAM), Some(Value::Null), "{all}");
    assert_eq!(about("valset"), Some(Value::Null), "{all}");
    let rows = all["programs"].as_array().unwrap();
    let odd = rows.iter().find(|row| row["program"] == "odd").unwrap();
    let unread = odd["unread"].as_str().unwrap();
    assert!(
        unread.contains("the tools section is no JSON object"),
        "{all}"
    );

    let whole = json_result(chain, thread, "d_whole");
    let of_chat = <chat::Chat as Program>::tools();
    let creates = of_chat.ops.iter().find(|op| op.variant == "CreateChannel");
    let (first, _) = creates.unwrap().description.split_once(". ").unwrap();
    assert_eq!(
        whole["does"]["ops"]["create_channel"], first,
        "what an op does stands beside its shape, a sentence of it"
    );
    assert!(
        whole["types"]["Op"]["enum"]["create_channel"].is_object(),
        "{whole}"
    );

    let index = json_result(chain, thread, "d_conversations");
    assert_eq!(index["about"], json!(told.about));
    assert_eq!(index["ops"]["post"], json!(post));
    assert!(index["queries"]["roots"].is_string(), "{index}");
    assert!(
        index.get("note").is_none() && index.get("types").is_none(),
        "{index}"
    );
    let plain = json_result(chain, thread, "d_files");
    assert_eq!(plain["ops"]["commit"], Value::Null, "{plain}");
    let note = plain["note"].as_str().unwrap();
    assert!(note.contains("describes none of its ops"), "{note}");

    let unfolded = json_result(chain, thread, "d_post");
    assert_eq!(unfolded["description"], json!(post));
    let in_timeline = &unfolded["shape"]["post"]["struct"]["in_timeline"];
    assert_eq!(*in_timeline, json!("bool"), "{unfolded}");
    let types = unfolded["types"].as_object().unwrap();
    assert!(
        !types.is_empty() && !types.contains_key("Op") && !types.contains_key("Query"),
        "{unfolded}"
    );
    assert!(unfolded.get("returns").is_none(), "{unfolded}");
    let roots = json_result(chain, thread, "d_roots");
    assert!(roots["description"].is_string(), "{roots}");
    assert!(roots["example"]["roots"].is_object(), "{roots}");
    assert!(roots["returns"].is_object(), "{roots}");
    let commit = json_result(chain, thread, "d_commit");
    assert!(commit.get("description").is_none(), "{commit}");
    assert!(commit["example"]["commit"].is_object(), "{commit}");
    let returned = commit["returns"].as_str().unwrap();
    assert!(commit["types"][returned].is_object(), "{commit}");

    let mut example = unfolded["example"].clone();
    example["post"]["at"] = json!({ "resource": { "program": chat::PROGRAM, "kind": "room", "id": "general" }, "anchor": [] });
    example["post"]["message_id"] = json!("from-example");
    let send = json!({ "program": ::conversations::PROGRAM, "op": example });
    turn(chain, 5, &[("c_example", "network_call", send)]);
    assert_eq!(
        json_result(chain, thread, "c_example"),
        json!({ "ok": true })
    );
    let asked = ::conversations::Query::MessageById {
        message_id: "from-example".into(),
    };
    let ::conversations::Reply::Message(Some(posted)) =
        chain.query(::conversations::PROGRAM, &asked).unwrap()
    else {
        panic!("the example's post landed")
    };
    assert_eq!(posted.author, Principal::Account(world.agent));
}

#[test]
fn a_variant_the_program_lacks_or_a_mixed_ask_is_refused_with_what_there_is() {
    let world = described();
    let chain = &world.chain;
    let calls = [
        (
            "r_variant",
            "network_schema",
            json!({ "program": chat::PROGRAM, "op": "Shout" }),
        ),
        (
            "r_side",
            "network_schema",
            json!({ "program": chat::PROGRAM, "query": "create_channel" }),
        ),
        (
            "r_both",
            "network_schema",
            json!({ "program": chat::PROGRAM, "op": "create_channel", "whole": true }),
        ),
        (
            "r_alone",
            "network_schema",
            json!({ "op": "create_channel" }),
        ),
    ];
    let thread = called(&world, &calls);

    let variant = refusal(chain, thread, "r_variant");
    assert!(
        variant.starts_with(code::INVALID_INPUT)
            && variant.contains(&format!(
                "program {} has no op shout; its ops are ",
                chat::PROGRAM
            ))
            && variant.contains("create_channel"),
        "{variant}"
    );
    let side = refusal(chain, thread, "r_side");
    assert!(
        side.contains("create_channel is an op, not a query"),
        "{side}"
    );
    for call in ["r_both", "r_alone"] {
        let text = refusal(chain, thread, call);
        assert!(text.starts_with(code::INVALID_INPUT), "{text}");
    }
}

fn a_dm_with_the_agent(world: &World) -> String {
    let open = chat::Op::CreateDmChannel {
        counterpart: world.agent,
        name: "bo and scout".into(),
    };
    world
        .chain
        .submit(signed(BO), chat::PROGRAM, &open)
        .unwrap();
    let room = chat::dm_channel_id(world.bo, world.agent);
    let post = ::conversations::Op::Post {
        at: ::conversations::Address::in_thread(chat::room(&room), None),
        message_id: "dm-1".into(),
        blocks: ::conversations::parse_message("only for the two of us"),
        in_timeline: false,
    };
    world
        .chain
        .submit(signed(BO), ::conversations::PROGRAM, &post)
        .unwrap();
    room
}

#[test]
fn an_agent_reads_its_direct_room_through_its_tools() {
    let world = schemed();
    let room = a_dm_with_the_agent(&world);
    let roots = json!({ "roots": { "at": { "resource": { "program": chat::PROGRAM, "kind": "room", "id": room }, "anchor": [] }, "viewer": [], "page": {} } });
    let calls = [
        ("m_dm", "chat_messages", json!({ "channel": room })),
        (
            "q_dm",
            "network_query",
            json!({ "program": ::conversations::PROGRAM, "query": roots }),
        ),
    ];
    let thread = called(&world, &calls);
    let read = json_result(&world.chain, thread, "m_dm");
    assert_eq!(read["messages"][0]["text"], "only for the two of us");
    let queried = json_result(&world.chain, thread, "q_dm");
    let first = &queried["reply"]["roots"]["items"][0];
    assert_eq!(first["text"], "only for the two of us");
}

#[test]
fn an_agents_list_of_rooms_says_when_each_was_last_spoken_in() {
    let world = schemed();
    let said_at = world.chain.env(PROGRAM).time;
    let every = ("rooms", "chat_channels", json!({}));
    let by_name = ("named", "chat_channels", json!({ "name": "general" }));
    let thread = called(&world, &[every, by_name]);
    for call in ["rooms", "named"] {
        let read = json_result(&world.chain, thread, call);
        let rooms = read["channels"].as_array().unwrap();
        let of = |id: &str| rooms.iter().find(|room| room["id"] == id);
        let general = of("general").unwrap_or_else(|| panic!("{read}"));
        assert_eq!(general["last_said"], tool_answers::utc(said_at), "{read}");
        if let Some(quiet) = of("closed") {
            assert_eq!(quiet["last_said"], Value::Null, "{read}");
        }
    }
}

#[test]
fn an_agent_that_reads_a_room_is_told_which_message_another_left_unanswered_and_why() {
    let world = schemed();
    let chain = &world.chain;
    let stuck = world.opened("m1", "when do we open?", Some(WINDOW));
    chain.at(3, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "At ten." }]),
        "end_turn",
    );
    let asks = format!("<@{}> on Sundays too?", world.agent);
    super::buried::in_thread(&world, BO, "m2", &asks);
    chain.at(5, 0);
    super::final_errors::fails(chain);
    let reader = super::buried::another_agent(&world, "reader");
    let thread = super::accounts::mention_of(&world, reader, "m3", "look after the room");
    let thread_of = |root: u64| json!({ "channel": "general", "root": root });
    let calls = [
        ("m_room", "chat_messages", json!({ "channel": "general" })),
        ("t_stuck", "chat_thread", thread_of(1)),
    ];
    turn(chain, 7, &calls);
    let read = json_result(chain, thread, "t_stuck");
    let replies = read["replies"].as_array().unwrap();
    let sundays = replies.iter().find(|reply| reply["text"] == asks.as_str());
    let sundays = sundays.unwrap_or_else(|| panic!("{read}"));
    for call in ["m_room", "t_stuck"] {
        let read = json_result(chain, thread, call);
        let [left] = read["unanswered"].as_array().unwrap().as_slice() else {
            panic!("the reader itself is at work: {read}")
        };
        let agent = left["agent"].as_str().unwrap();
        assert!(
            agent.ends_with(&format!("(account {})", world.agent)),
            "{agent}"
        );
        assert_eq!(left["conversation"], stuck);
        assert_eq!(
            (&left["message"], &left["thread"], &left["state"]),
            (&sundays["seq"], &json!(1), &json!("stopped")),
            "the first message has its answer"
        );
        let why = left["why"].as_str().unwrap();
        assert!(why.contains("malformed request"), "{why}");
    }
    let room = json_result(chain, thread, "m_room");
    let own = room["messages"][0]["seq"].as_u64().unwrap();
    assert_ne!(own, 1);
    turn(chain, 9, &[("t_own", "chat_thread", thread_of(own))]);
    let own = json_result(chain, thread, "t_own");
    assert!(own.get("unanswered").is_none(), "{own}");
}

#[test]
fn one_that_answers_in_place_left_the_message_that_asked_it() {
    let world = schemed();
    let chain = &world.chain;
    let room = a_dm_with_the_agent(&world);
    chain.at(2, 0);
    learn(chain, Some(WINDOW));
    chain.at(3, 0);
    super::final_errors::fails(chain);
    let general = Place::Channel {
        channel: "general".into(),
    };
    let thread = super::buried::opened(&world, world.agent, general);
    world.mention("m2", "how is our room?");
    let dm = json!({ "channel": room });
    turn(chain, 5, &[("m_dm", "chat_messages", dm)]);
    let read = json_result(chain, thread, "m_dm");
    let root = read["messages"][0]["seq"].as_u64().unwrap();
    assert_eq!(read["messages"][0]["text"], "only for the two of us");
    let left = &read["unanswered"][0];
    assert_eq!(
        (&left["message"], &left["thread"]),
        (&json!(root), &json!(root))
    );
    chain.at(7, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Nobody answered." }]),
        "end_turn",
    );
    let under = ::conversations::Address::in_thread(chat::room(&room), Some(root));
    super::buried::said(&world, BO, under, "dm-2", "and now?");
    chain.at(9, 0);
    super::final_errors::fails(chain);
    world.mention("m3", "and the thread there?");
    let asked = json!({ "channel": room, "root": root });
    turn(chain, 11, &[("t_dm", "chat_thread", asked)]);
    let read = json_result(chain, thread, "t_dm");
    let left = &read["unanswered"][0];
    assert_eq!(read["replies"][0]["text"], "and now?", "{read}");
    assert_eq!(
        (&left["message"], &left["thread"]),
        (&read["replies"][0]["seq"], &json!(root)),
        "{read}"
    );
}

#[test]
fn an_agents_own_as_naming_another_reader_is_refused() {
    let world = schemed();
    let room = a_dm_with_the_agent(&world);
    let roots = ::conversations::Query::Roots {
        at: ::conversations::Address::of(chat::room(&room)),
        viewer: vec![],
        page: PageRequest::every(),
    };
    let reader = json!({ "account": world.bo });
    let asked = json!({ "as": { "reader": reader, "query": chat::hex(&abi::encode(&roots)) } });
    let calls = [(
        "q_as",
        "network_query",
        json!({ "program": ::conversations::PROGRAM, "query": asked }),
    )];
    let thread = called(&world, &calls);
    let refused = refusal(&world.chain, thread, "q_as");
    assert!(refused.contains("no As naming another"), "{refused}");
}

#[test]
fn an_agent_starts_itself_a_fresh_conversation_its_managers_list_and_policy_refuse_others() {
    let mut world = world();
    world.chain.seat::<Programs>(programs::PROGRAM);
    world.chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    listed(&world.chain, &[(PROGRAM, packed::<Harness>())]);
    let chain = &world.chain;
    let agent = world.agent;
    let claim = Op::ClaimConversations { agent };
    chain.submit(signed(ADA), PROGRAM, &claim).unwrap();
    let strict = ownership::Op::Create {
        name: "mine".into(),
        write: ownership::Writers::Owner,
    };
    let made = chain
        .submit(signed(ADA), ownership::PROGRAM, &strict)
        .unwrap();
    let relink = ownership::Op::Relink {
        program: PROGRAM.into(),
        key: crate::state::CONVERSATIONS.key(&agent),
        policy: abi::decode(&made).unwrap(),
    };
    chain
        .submit(signed(ADA), ownership::PROGRAM, &relink)
        .unwrap();
    let refused = chain
        .submit(signed(BO), PROGRAM, &Op::NewThread { agent })
        .unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED, "anyone else still asks");

    let calls = [
        (
            "n_self",
            "network_call",
            json!({ "program": PROGRAM, "op": { "new_thread": { "agent": agent } } }),
        ),
        (
            "f_self",
            "network_call",
            json!({ "program": PROGRAM, "op": { "fork_thread": { "agent": agent } } }),
        ),
    ];
    let thread = called(&world, &calls);
    let renewed = json_result(chain, thread, "n_self");
    let fresh = renewed["returned"]
        .as_u64()
        .expect("the fresh conversation's id");
    assert_ne!(fresh, thread);
    let forked = refusal(chain, thread, "f_self");
    assert!(forked.starts_with(code::UNAUTHORIZED), "{forked}");
}

#[test]
fn every_request_carries_the_programs_as_their_live_code_declares_them_and_a_new_roster_moves_it() {
    let world = described();
    let chain = &world.chain;
    world.opened("m1", "what runs here?", Some(WINDOW));
    let list = || {
        let (request, _) = open_request(chain);
        let body = super::adapted::provider_body(chain, &request);
        let blocks = body["system"].as_array().unwrap().clone();
        let texts: Vec<String> = blocks
            .iter()
            .filter_map(|block| block["text"].as_str().map(str::to_owned))
            .collect();
        let found = texts
            .into_iter()
            .find(|text| text.starts_with("ducktape network programs:"));
        found.unwrap_or_else(|| panic!("no program list in {body}"))
    };
    let told = <chat::Chat as Program>::tools();
    let first = list();
    let chat_line = first
        .lines()
        .find(|line| line.starts_with(&format!("- {}: ", chat::PROGRAM)))
        .unwrap();
    assert!(chat_line.contains(told.about), "{chat_line}");
    assert!(chat_line.contains("create_channel"), "{chat_line}");
    assert!(chat_line.contains("members"), "{chat_line}");
    assert!(chat_line.contains("seated"), "{chat_line}");
    let files_line = first
        .lines()
        .find(|line| line.starts_with(&format!("- {}: ", files::PROGRAM)))
        .unwrap();
    assert!(
        files_line.contains("declares nothing of what it does") && files_line.contains("commit"),
        "{files_line}"
    );
    let odd = first
        .lines()
        .find(|line| line.starts_with("- odd: "))
        .unwrap();
    assert!(odd.contains("does not read"), "{odd}");
    assert!(!first.contains("- fresh: "), "{first}");
    let chat_code = described_code(
        &interface::<chat::Chat>(),
        &<chat::Chat as Program>::tools(),
    );
    let mut own = <chat::Chat as Program>::tools();
    own.about = "A program of its own.";
    let codes = [
        (chat::PROGRAM, chat_code),
        (files::PROGRAM, packed::<files::Files>()),
        ("fresh", described_code(&interface::<chat::Chat>(), &own)),
    ];
    listed(chain, &codes);
    turn(chain, 3, &[("d_all", "network_schema", json!({}))]);
    assert_eq!(
        list(),
        first,
        "the conversation keeps the list its cache holds"
    );
    let (request, _) = open_request(chain);
    let said = super::adapted::provider_body(chain, &request)["messages"].to_string();
    let fresh = format!("- fresh: {}", own.about);
    assert!(said.contains(&fresh), "{said}");
}

#[test]
fn the_list_of_however_many_programs_is_read_a_page_at_a_time_before_a_question() {
    let many = 3 * store::LISTED;
    let named = |n: u64| format!("program-{n:02}");
    let mut shared = <chat::Chat as Program>::tools();
    shared.about = "One code under many names.";
    let code = described_code(&interface::<chat::Chat>(), &shared);
    let more = (0..many).map(|n| (&*named(n).leak(), code.clone()));
    let world = schemed_listing(tooled::<files::Files>(), more.collect());
    let chain = &world.chain;
    {
        let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
        let roster = crate::schema::roster(&ctx).unwrap();
        let told = crate::network_list::told(&ctx, Ok(&roster)).unwrap();
        let crate::network_list::Told::Unread(page) = told else {
            panic!("no line was read yet")
        };
        assert_eq!(page.len() as u64, store::LISTED);
        let (program, code) = page[0].clone();
        crate::network_list::unread(&ctx, program, code, super::own_runs::WHY).unwrap();
    }
    world.opened("m1", "what runs here?", Some(WINDOW));
    let (request, _) = open_request(chain);
    let asked = super::adapted::provider_body(chain, &request)["system"].to_string();
    for n in 0..many {
        assert!(asked.contains(&named(n)), "{} is not in {asked}", named(n));
    }
    let alike = format!("{}, {}, ", named(1), named(2));
    assert!(
        asked.contains(&alike),
        "what they say alike stands once: {asked}"
    );
    assert!(asked.contains(super::own_runs::WHY), "{asked}");
}

#[test]
fn an_agent_reads_its_own_notices_and_no_one_elses() {
    let notices = packed::<attribution::Attribution>();
    let world = schemed_listing(
        packed::<files::Files>(),
        vec![(attribution::PROGRAM, notices)],
    );
    let notices_of = |recipient: u64| {
        json!({
            "program": attribution::PROGRAM,
            "query": { "live_notices": { "recipient": recipient, "page": { "limit": 5 } } }
        })
    };
    let thread = called(
        &world,
        &[
            ("q_mine", "network_query", notices_of(world.agent)),
            ("q_adas", "network_query", notices_of(world.ada)),
        ],
    );
    let mine = json_result(&world.chain, thread, "q_mine");
    assert!(mine["reply"]["notices"]["items"].is_array(), "{mine}");
    let adas = refusal(&world.chain, thread, "q_adas");
    assert!(adas.contains("unauthorized"), "{adas}");
}

#[test]
fn a_refusal_that_names_the_agents_own_account_says_it_is_the_agents() {
    let told = |refused: &str| crate::calls::told_which_is_it(12, refused.to_owned());
    let its_own = "unauthorized: account 12 does not manage account 120: account 1 does";
    assert_eq!(told(its_own), format!("{its_own} (account 12 is you)"));
    let others = "unauthorized: account 120 does not manage account 1";
    assert_eq!(told(others), others);
}

#[test]
fn a_search_that_finds_nothing_brings_the_search_of_everything_ready_to_send() {
    let world = schemed();
    let chain = &world.chain;
    let of_files = json!({ "pattern": "submarine" });
    let of_messages = json!({ "text": "submarine" });
    let of_rooms = json!({ "name": "submarine" });
    let found = json!({ "pattern": "a", "prefix": CONFIG });
    let page = json!({ "after": null, "limit": 5 });
    let asked = json!({ "text": "submarine", "viewer": [], "resource": null, "page": page });
    let of_messages_asked = json!({
        "program": ::conversations::PROGRAM,
        "query": { "text_search": asked },
    });
    let calls = [
        ("asked", "network_query", of_messages_asked),
        ("files", "files_grep", of_files),
        ("messages", "chat_search", of_messages),
        ("rooms", "chat_channels", of_rooms),
        ("found", "files_grep", found),
    ];
    let thread = called(&world, &calls);
    for (call, listed) in [("files", "files"), ("rooms", "channels")] {
        assert_eq!(json_result(chain, thread, call)[listed], json!([]));
    }
    for call in ["files", "messages", "rooms", "asked"] {
        let elsewhere = &json_result(chain, thread, call)["elsewhere"];
        assert_eq!(elsewhere["tool"], "network_search");
        assert_eq!(elsewhere["input"], json!({ "texts": ["submarine"] }));
    }
    let found = json_result(chain, thread, "found");
    assert_eq!(found["files"], json!([CONFIG]));
    assert_eq!(found["elsewhere"], Value::Null);
}

fn parts_asked(chain: &MockChain) -> Vec<(::program::Ticket, String, SearchPart)> {
    let open = chain.reads().into_iter();
    let parts = open.filter_map(|(id, open)| match abi::decode::<Query>(&open.query) {
        Ok(Query::Searched { program, part, .. }) => Some((id, program, part)),
        _ => None,
    });
    parts.collect()
}

fn of_program<'a>(told: &'a Value, program: &str) -> &'a Value {
    let found = told["found"].as_array().unwrap();
    let of_it = found.iter().find(|one| one["program"] == program);
    of_it.unwrap_or_else(|| panic!("nothing of {program}: {told}"))
}

#[test]
fn one_search_finds_a_room_by_its_name_and_a_message_by_its_words() {
    let world = schemed();
    let chain = &world.chain;
    world.post(ADA, "general", "k1", "the locker key is with Dana");
    let texts = json!({ "texts": ["closed", "locker", "submarine"] });
    let thread = called(&world, &[("s1", "network_search", texts)]);
    let parts = parts_asked(chain);
    let asked = |program: &str| -> Vec<SearchPart> {
        let of_it = parts.iter().filter(|(_, asked, _)| asked == program);
        of_it.map(|(_, _, part)| *part).collect()
    };
    assert_eq!(asked(chat::PROGRAM), [SearchPart::Found]);
    let of_files = asked(files::PROGRAM);
    assert_eq!(of_files, [SearchPart::Found, SearchPart::Inside]);
    for (id, _, _) in parts {
        answered_and_held(chain, id);
    }
    let told = json_result(chain, thread, "s1");
    let room = &of_program(&told, chat::PROGRAM)["links"][0];
    assert_eq!(room["name"], "closed", "{told}");
    assert!(room["link"].as_str().unwrap().contains("closed"), "{told}");
    let said = &of_program(&told, ::conversations::PROGRAM)["links"][0];
    assert!(said["says"].as_str().unwrap().contains("locker"), "{told}");
    assert_eq!(told["found_nothing"], json!(["submarine"]));
    assert_eq!(told["unanswered"], Value::Null);
}

#[test]
fn a_search_reads_what_a_program_takes_once_however_many_texts_it_looks_for() {
    let rows_read = |texts: Value| {
        let world = schemed();
        let chain = &world.chain;
        called(
            &world,
            &[("s1", "network_search", json!({ "texts": texts }))],
        );
        let of_chat = (parts_asked(chain).into_iter()).find(|(_, asked, _)| asked == chat::PROGRAM);
        let (id, _, _) = of_chat.unwrap();
        let host = chain.host(PROGRAM);
        let before = host.borrow().work;
        chain.answer_read(id).unwrap();
        let after = host.borrow().work;
        (
            after.gets - before.gets,
            after.scans - before.scans,
            after.blob_reads - before.blob_reads,
        )
    };
    assert_eq!(
        rows_read(json!(["closed", "locker", "submarine"])),
        rows_read(json!(["closed"]))
    );
}

#[test]
fn a_program_that_runs_out_over_every_text_is_asked_each_and_one_that_refuses_is_told() {
    let world = schemed();
    let chain = &world.chain;
    world.post(ADA, "general", "k1", "the locker key is with Dana");
    let texts = json!({ "texts": ["submarine", "locker"] });
    let thread = called(&world, &[("s1", "network_search", texts)]);
    for (id, program, _) in parts_asked(chain) {
        let refusal = match program.as_str() {
            ::conversations::PROGRAM => Error::new(::program::code::TRAP, "out of fuel"),
            chat::PROGRAM => invalid("no"),
            _ => {
                answered_and_held(chain, id);
                continue;
            }
        };
        chain.refuse_read(id, refusal).unwrap();
    }
    let again = parts_asked(chain);
    let parts: Vec<SearchPart> = again.iter().map(|(_, _, part)| *part).collect();
    assert_eq!(parts, [SearchPart::Text(0), SearchPart::Text(1)]);
    for (id, _, _) in again {
        answered_and_held(chain, id);
    }
    let told = json_result(chain, thread, "s1");
    let said = &of_program(&told, ::conversations::PROGRAM)["links"][0];
    assert!(said["says"].as_str().unwrap().contains("locker"), "{told}");
    assert_eq!(told["found_nothing"], json!(["submarine"]));
    let unanswered = told["unanswered"].as_array().unwrap();
    assert_eq!(unanswered.len(), 1, "{told}");
    assert_eq!(unanswered[0]["program"], chat::PROGRAM);
}
