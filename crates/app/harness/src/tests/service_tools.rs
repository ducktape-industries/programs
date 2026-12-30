//! Tool-file steps that call an egress service as the agent: answered whole, or streamed with no
//! deadline; a refusal in the service's words or named by its status and media type, an absent
//! optional input left out, and an image answer kept in files and shown.
mod catalog;

use base64::Engine;

use super::*;
use crate::schema::tests::packed;

const LOCAL: &str = "shell-host";

const READ: &str = r#"name = "read"
description = "Read a file on the computer."

[input]
path = { type = "string", description = "an absolute path" }
offset = { type = "integer", description = "the first line", optional = true }

[[step]]
service = "shell-host"
target = "/v1/read"
body = { path = "$path", offset = "$offset" }
as = "read"
"#;

const BASH: &str = r#"name = "bash"
description = "Run a command on the computer."

[input]
command = { type = "string", description = "the shell text" }

[[step]]
service = "shell-host"
target = "/v1/bash"
body = { command = "$command" }
stream = true
"#;

pub(super) fn local(world: World) -> World {
    let chain = &world.chain;
    answered_by_the_node(chain, LOCAL);
    for (name, text) in [("read", READ), ("bash", BASH)] {
        commit(chain, ADA, &format!("/home/Scout/tools/{name}.toml"), text);
    }
    world
}

pub(super) fn asked(chain: &MockChain) -> Vec<RequestRow> {
    assigned(chain, LOCAL)
}

fn head_of(row: &RequestRow) -> http::Head {
    match &row.request {
        Request::Http { head, .. } => head.clone(),
        Request::Relay { .. } | Request::Crosspond { .. } => {
            panic!("a service step asks over HTTP")
        }
    }
}

fn sender(chain: &MockChain, id: u64) -> Option<AccountNumber> {
    let asked = egress::Query::Sender { id };
    let egress::Reply::Sender(sender) = chain.query(egress::PROGRAM, &asked).unwrap() else {
        panic!("Sender answers Sender")
    };
    sender
}

fn raw(status: u16, media: &str, body: &[u8]) -> Answer {
    let headers = vec![("content-type".to_owned(), media.to_owned())];
    Answer::Output(abi::encode(&http::Response {
        status,
        headers,
        body: body.to_vec(),
    }))
}

fn png(width: u32, height: u32) -> Vec<u8> {
    let plain = ::image::RgbImage::from_pixel(width, height, ::image::Rgb([40, 120, 200]));
    let mut bytes = Vec::new();
    let mut cursor = std::io::Cursor::new(&mut bytes);
    plain
        .write_to(&mut cursor, ::image::ImageFormat::Png)
        .unwrap();
    bytes
}

#[test]
fn a_service_step_asks_as_the_agent_leaves_an_absent_optional_input_out_and_binds_the_answer() {
    let world = local(world());
    let chain = &world.chain;
    let thread = world.opened("m1", "read it", Some(WINDOW));
    let (model, _) = open_request(chain);
    let offered = provider_body(chain, &model);
    let tools = offered["tools"].as_array().unwrap();
    let read = tools.iter().find(|tool| tool["name"] == "read").unwrap();
    assert_eq!(read["input_schema"]["required"], json!(["path"]));
    let calls = [
        ("r_all", "read", json!({ "path": "/etc/hosts" })),
        (
            "r_from",
            "read",
            json!({ "path": "/etc/hosts", "offset": 3 }),
        ),
    ];
    turn(chain, 3, &calls);
    chain.at(5, 0);
    let rows = asked(chain);
    assert_eq!(rows.len(), 2, "{rows:?}");
    for row in &rows {
        assert_eq!(target(row), "/v1/read");
        assert!(row.delivery.whole());
        let head = head_of(row);
        assert_eq!(head.method, http::Method::Post);
        let json = ("content-type".to_owned(), "application/json".to_owned());
        assert_eq!(head.headers, [json]);
        assert_eq!(sender(chain, row.id), Some(world.agent));
        let sent = body(chain, row);
        let out = match sent.get("offset") {
            None => {
                assert_eq!(sent, json!({ "path": "/etc/hosts" }));
                json!({ "text": "1\tlocalhost" })
            }
            Some(_) => {
                assert_eq!(sent, json!({ "path": "/etc/hosts", "offset": 3 }));
                json!({ "text": "3\tnothing" })
            }
        };
        answer(chain, &row, Answer::Output(response(200, out)));
    }
    assert_eq!(
        json_result(chain, thread, "r_all"),
        json!({ "ok": true, "read": { "text": "1\tlocalhost" } })
    );
    assert_eq!(
        json_result(chain, thread, "r_from"),
        json!({ "ok": true, "read": { "text": "3\tnothing" } })
    );
}

#[test]
fn a_refusal_reads_in_the_services_words_or_by_its_status_and_media_type() {
    let world = local(world());
    let chain = &world.chain;
    let thread = world.opened("m1", "read it", Some(WINDOW));
    let calls = [
        ("r_gone", "read", json!({ "path": "/nope" })),
        ("r_off", "read", json!({ "path": "/off" })),
        ("r_empty", "read", json!({ "path": "/empty" })),
    ];
    turn(chain, 3, &calls);
    chain.at(5, 0);
    for row in asked(chain) {
        let refused = match provider_body(chain, &row)["path"].as_str().unwrap() {
            "/nope" => Answer::Output(response(404, json!({ "error": "no file /nope" }))),
            "/off" => raw(530, "text/html; charset=UTF-8", b"<html>error 1033</html>"),
            _ => raw(502, "text/plain", b""),
        };
        answer(chain, &row, refused);
    }
    let gone = refusal(chain, thread, "r_gone");
    let said = "step 1 (service shell-host): shell-host answered 404: no file /nope";
    assert!(
        gone.starts_with(code::NOT_FOUND) && gone.contains(said),
        "{gone}"
    );
    let off = refusal(chain, thread, "r_off");
    let said = "shell-host answered 530 with a text/html body, not JSON";
    assert!(off.contains(said) && !off.contains("<html>"), "{off}");
    let empty = refusal(chain, thread, "r_empty");
    assert!(
        empty.contains("shell-host answered 502 with no body"),
        "{empty}"
    );
}

#[test]
fn a_streamed_step_answers_at_once_and_wakes_its_conversation_with_the_streams_end() {
    let world = local(world());
    let chain = &world.chain;
    let thread = world.opened("m1", "build it", Some(WINDOW));
    turn(
        chain,
        3,
        &[("b1", "bash", json!({ "command": "cargo test" }))],
    );
    let streams = json_result(chain, thread, "b1");
    assert_eq!(streams["streaming"], json!(true), "{streams}");
    assert_eq!(
        asked(chain).len(),
        1,
        "the stream opens in the call's block"
    );
    chain.at(5, 1000);
    chain.at(6, 2000);
    chain.at(7, 3000);
    let [row]: [RequestRow; 1] = asked(chain).try_into().unwrap();
    assert_eq!(target(&row), "/v1/bash");
    assert_eq!(
        row.delivery,
        egress::Delivery::Events {
            deliver: heard_as(1)
        }
    );
    let beats = |name: &str| name.eq_ignore_ascii_case("every");
    let asks_a_beat = (head_of(&row).headers.iter()).any(|(name, _)| beats(name));
    assert!(!asks_a_beat, "no beat is asked of the service: {row:?}");
    assert_eq!(
        provider_body(chain, &row),
        json!({ "command": "cargo test" })
    );
    assert_eq!(sender(chain, row.id), Some(world.agent));
    event(chain, &row, 0, "event: alive\ndata: {}");
    event(chain, &row, 1, ": ping");
    assert!(told(chain, thread).is_empty(), "a heartbeat wakes no one");
    let ended =
        "event: ended\ndata: {\"id\": 7, \"exit_code\": 0, \"stdout\": \"ok\", \"stderr\": \"\"}";
    event(chain, &row, 2, ended);
    let [woke]: [String; 1] = told(chain, thread).try_into().unwrap();
    assert!(
        woke.starts_with("harness call tool=bash call=b1 about=\"shell-host /v1/bash\" ended\n"),
        "{woke}"
    );
    assert!(woke.contains(r#""stdout":"ok""#), "{woke}");
}

#[test]
fn an_image_answer_is_kept_in_the_agents_home_and_shown_to_the_model_in_its_result() {
    let world = local(world());
    let chain = &world.chain;
    let thread = world.opened("m1", "look", Some(WINDOW));
    turn(
        chain,
        3,
        &[("i1", "read", json!({ "path": "/tmp/shot.png" }))],
    );
    world.mention("m2", "what does it show?");
    chain.at(5, 0);
    let [row]: [RequestRow; 1] = asked(chain).try_into().unwrap();
    let bytes = png(64, 48);
    answer(chain, &row, raw(200, "image/png", &bytes));
    let seen = json_result(chain, thread, "i1");
    let path = format!("/home/Scout/seen/{thread}-i1-1.png");
    let read = &seen["read"];
    assert_eq!(read["path"], json!(path), "{seen}");
    assert_eq!(
        (
            &read["media_type"],
            &read["size"],
            &read["width"],
            &read["height"]
        ),
        (
            &json!("image/png"),
            &json!(bytes.len()),
            &json!(64),
            &json!(48)
        ),
        "{seen}"
    );
    let stat = files::Query::Stat {
        path: path.clone(),
        at: None,
    };
    let files::Reply::Stat { entry, .. } = chain.query(files::PROGRAM, &stat).unwrap() else {
        panic!("Stat answers Stat")
    };
    assert!(entry.is_some(), "files holds {path}");
    chain.at(6, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Looking." }]),
        "end_turn",
    );
    let messages = sent_messages(chain);
    let content = messages.last().unwrap()["content"].as_array().unwrap();
    let heading = content[0]["text"].as_str().unwrap_or_default();
    assert!(heading.starts_with("Result of tool call i1"), "{content:?}");
    let images: Vec<&Value> = content
        .iter()
        .filter(|block| block["type"] == "image")
        .collect();
    let [image] = images[..] else {
        panic!("one image in the result: {content:?}");
    };
    let data = image["source"]["data"].as_str().unwrap();
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(data)
        .unwrap();
    assert_eq!(decoded, bytes);
}

#[test]
fn a_service_step_that_streams_before_the_end_or_names_no_target_or_service_is_left_out() {
    let world = local(world());
    let chain = &world.chain;
    let early = BASH.replace("name = \"bash\"", "name = \"early\"").replace(
        "stream = true\n",
        "stream = true\n\n[[step]]\nservice = \"shell-host\"\ntarget = \"/v1/after\"\n",
    );
    let aimless = READ
        .replace("name = \"read\"", "name = \"aimless\"")
        .replace("target = \"/v1/read\"\n", "");
    let reserved = READ
        .replace("name = \"read\"", "name = \"reserved\"")
        .replace("service = \"shell-host\"", "service = \"http\"");
    let verb = READ.replace("name = \"read\"", "name = \"verb\"").replace(
        "target = \"/v1/read\"",
        "method = \"FETCH\"\ntarget = \"/v1/read\"",
    );
    let streamed = BASH
        .replace("name = \"bash\"", "name = \"streamed\"")
        .replace("stream = true\n", "stream = true\nkeep = \"/tmp/kept\"\n");
    for (name, text) in [
        ("streamed", streamed),
        ("early", early),
        ("aimless", aimless),
        ("reserved", reserved),
        ("verb", verb),
    ] {
        commit(chain, ADA, &format!("/home/Scout/tools/{name}.toml"), &text);
    }
    let asked = Query::AgentTools { agent: world.agent };
    let Reply::AgentTools(tools) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("AgentTools answers AgentTools")
    };
    let said = [
        "tool streamed: step 1 (service shell-host): keep holds an HTTP answer",
        "tool early: step 1: only the last step streams",
        "tool aimless: step 1: a service step names its target",
        "tool reserved: step 1: http is no egress service's name",
        "tool verb: step 1: method FETCH is none of GET, POST, PUT, PATCH and DELETE",
    ];
    for line in said {
        assert!(
            tools
                .problems
                .iter()
                .any(|problem| problem.starts_with(line)),
            "{line} in {:?}",
            tools.problems
        );
    }
}

#[test]
fn a_stream_whose_own_run_is_refused_wakes_its_conversation_with_why() {
    let mut world = local(world());
    let thread = world.opened("m1", "build it", Some(WINDOW));
    super::own_runs::runs_come_a_block_later(&mut world);
    let chain = &world.chain;
    turn(
        chain,
        3,
        &[("b1", "bash", json!({ "command": "cargo test" }))],
    );
    let streams = json_result(chain, thread, "b1");
    assert_eq!(streams["streaming"], json!(true), "{streams}");
    super::own_runs::runs_are_refused(chain);
    let [woke]: [String; 1] = told(chain, thread).try_into().unwrap();
    assert!(woke.contains(super::own_runs::WHY), "{woke}");
}

#[test]
fn a_refused_stream_wakes_its_conversation_with_the_services_refusal() {
    let world = local(world());
    let chain = &world.chain;
    let thread = world.opened("m1", "build it", Some(WINDOW));
    turn(chain, 3, &[("b1", "bash", json!({ "command": "nope" }))]);
    chain.at(5, 1000);
    chain.at(6, 2000);
    chain.at(7, 3000);
    let [row]: [RequestRow; 1] = asked(chain).try_into().unwrap();
    event(chain, &row, 0, "event: alive\ndata: {}");
    let refused = "event: refused\ndata: {\"status\": 500, \"error\": \"no shell\"}";
    event(chain, &row, 1, refused);
    let [woke]: [String; 1] = told(chain, thread).try_into().unwrap();
    assert!(
        woke.starts_with(
            "harness call tool=bash call=b1 about=\"shell-host /v1/bash\" ended\n{\"refused\":"
        ),
        "{woke}"
    );
    assert!(woke.contains("no shell") && woke.contains("500"), "{woke}");
}

fn put(chain: &MockChain, path: &str, bytes: &[u8]) -> BlobId {
    let base = match chain.query(files::PROGRAM, &files::Query::Head).unwrap() {
        files::Reply::Head(head) => head.map(|row| row.id),
        other => panic!("{other:?}"),
    };
    let chunk = chain.put_blob(files::CHUNK, bytes.to_vec()).unwrap();
    let put = files::Change::Put {
        path: path.into(),
        exec: false,
        meta: Default::default(),
        content: files::Content::Chunks {
            size: bytes.len() as u64,
            chunks: vec![chunk],
        },
    };
    let commit = files::Op::Commit {
        base,
        message: "seen before".into(),
        changes: vec![put],
    };
    abi::decode(&chain.submit(signed(ADA), files::PROGRAM, &commit).unwrap()).unwrap()
}

#[test]
fn an_image_a_rerun_brings_again_keeps_its_file_and_one_that_changed_is_written_over() {
    let world = local(world());
    let chain = &world.chain;
    let thread = world.opened("m1", "look", Some(WINDOW));
    let same = png(64, 48);
    put(chain, &format!("/home/Scout/seen/{thread}-i1-1.png"), &same);
    let older = put(chain, &format!("/home/Scout/seen/{thread}-i2-1.png"), &same);
    let calls = [
        ("i1", "read", json!({ "path": "/tmp/same.png" })),
        ("i2", "read", json!({ "path": "/tmp/new.png" })),
    ];
    turn(chain, 3, &calls);
    chain.at(5, 0);
    let (same_rows, new_rows): (Vec<RequestRow>, Vec<RequestRow>) = asked(chain)
        .into_iter()
        .partition(|row| body(chain, row)["path"] == "/tmp/same.png");
    let ([same_row], [new_row]) = (&same_rows[..], &new_rows[..]) else {
        panic!("one read of each: {same_rows:?} {new_rows:?}")
    };
    answer(chain, &same_row, raw(200, "image/png", &same));
    let again = json_result(chain, thread, "i1");
    assert_eq!(
        again["read"]["snapshot"],
        json!(abi::hex(older.digest())),
        "the same bytes keep the file and commit nothing: {again}"
    );
    let newer = png(32, 16);
    answer(chain, &new_row, raw(200, "image/png", &newer));
    let changed = json_result(chain, thread, "i2");
    let snapshot = changed["read"]["snapshot"].as_str().unwrap();
    assert_ne!(snapshot, abi::hex(older.digest()), "{changed}");
    assert_eq!(
        (&changed["read"]["width"], &changed["read"]["height"]),
        (&json!(32), &json!(16)),
        "{changed}"
    );
}

const FETCH: &str = r#"name = "fetch"
description = "Fetch a file by its path."

[input]
path = { type = "string", description = "the file's path" }
tag = { type = "string", description = "a query value" }

[[step]]
service = "shell-host"
method = "GET"
target = "/v1/files$path?tag=$tag"
as = "file"
"#;

#[test]
fn a_target_fills_each_value_percent_encoded_keeping_slashes_only_before_its_query() {
    let world = local(world());
    let chain = &world.chain;
    commit(chain, ADA, "/home/Scout/tools/fetch.toml", FETCH);
    world.opened("m1", "fetch it", Some(WINDOW));
    let input = json!({ "path": "/home/a b?c#d&e%f", "tag": "x y&z=/#%" });
    turn(chain, 3, &[("f1", "fetch", input)]);
    chain.at(5, 0);
    let [row]: [RequestRow; 1] = asked(chain).try_into().unwrap();
    assert_eq!(
        target(&row),
        "/v1/files/home/a%20b%3Fc%23d%26e%25f?tag=x%20y%26z%3D%2F%23%25"
    );
}

#[test]
fn a_lost_service_stream_says_what_it_ran_may_still_be_running_on_that_service() {
    let world = local(world());
    let chain = &world.chain;
    let thread = world.opened("m1", "build it", Some(WINDOW));
    turn(
        chain,
        3,
        &[("b1", "bash", json!({ "command": "cargo test" }))],
    );
    chain.at(5, 1000);
    chain.at(6, 2000);
    chain.at(7, 3000);
    let [row]: [RequestRow; 1] = asked(chain).try_into().unwrap();
    event(chain, &row, 0, "event: alive\ndata: {}");
    let end = egress::Op::EndStream {
        id: row.id,
        events: 1,
        end: egress::StreamEnd::Complete {
            status: 200,
            headers: vec![("content-type".into(), "text/event-stream".into())],
        },
    };
    chain.submit(signed(&NODE), egress::PROGRAM, &end).unwrap();
    let [woke]: [String; 1] = told(chain, thread).try_into().unwrap();
    let lost = "harness call tool=bash call=b1 about=\"shell-host /v1/bash\" closed-early status=200 \
                running-on=shell-host\n";
    assert!(woke.starts_with(lost), "{woke}");
    let said = "what it ran may still be running there, so check before running it again";
    assert!(woke.contains(said), "{woke}");
    assert!(
        !woke.contains("build.sh") && !woke.contains("pod"),
        "{woke}"
    );
}

pub(super) fn turn(chain: &MockChain, height: u64, calls: &[(&str, &str, Value)]) {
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

fn target(row: &RequestRow) -> String {
    match &row.request {
        Request::Http { head, .. } => head.target.clone(),
        Request::Relay { .. } | Request::Crosspond { .. } => String::new(),
    }
}

pub(super) fn told(chain: &MockChain, thread: u64) -> Vec<String> {
    frames(chain, thread)
        .into_iter()
        .chain(held(chain, thread))
        .filter_map(|body| match body {
            body @ Body::Harness { .. } => Some(body.text()),
            _ => None,
        })
        .collect()
}

pub(super) fn event(chain: &MockChain, row: &RequestRow, seq: u64, data: &str) {
    let event = egress::Event {
        id: row.id,
        seq,
        data: data.as_bytes().to_vec(),
    };
    let op = egress::Op::Events(vec![event]);
    chain.submit(signed(&NODE), egress::PROGRAM, &op).unwrap();
}

fn on_its_line(chain: &MockChain, thread: u64, call: &str) -> Option<BlobId> {
    let line = [
        thread.to_be_bytes().as_slice(),
        b"/tool/",
        call.as_bytes(),
        b"/",
    ]
    .concat();
    let host = chain.host(PROGRAM).borrow();
    host.lines
        .iter()
        .find(|((holder, at), _)| holder == PROGRAM && *at == line)
        .map(|(_, id)| *id)
}

fn body_part(row: &RequestRow) -> BlobId {
    match &row.request {
        Request::Http { body, .. } => body[0],
        Request::Relay { .. } | Request::Crosspond { .. } => panic!("an HTTP request"),
    }
}

#[test]
fn a_service_steps_request_body_is_held_on_its_call_line_until_its_answer_comes_back() {
    let world = local(world());
    let chain = &world.chain;
    let thread = world.opened("m1", "read it", Some(WINDOW));
    turn(chain, 3, &[("h1", "read", json!({ "path": "/etc/hosts" }))]);
    chain.at(5, 0);
    let [row]: [RequestRow; 1] = asked(chain).try_into().unwrap();
    assert_eq!(on_its_line(chain, thread, "h1"), Some(body_part(&row)));
    let out = json!({ "text": "1\tlocalhost" });
    answer(chain, &row, Answer::Output(response(200, out.clone())));
    assert_eq!(json_result(chain, thread, "h1")["read"], out);
    assert_eq!(on_its_line(chain, thread, "h1"), None);
}

#[test]
fn a_streamed_steps_request_body_is_held_until_its_stream_ends() {
    let world = local(world());
    let chain = &world.chain;
    let thread = world.opened("m1", "build it", Some(WINDOW));
    turn(
        chain,
        3,
        &[("b1", "bash", json!({ "command": "cargo test" }))],
    );
    chain.at(5, 1000);
    chain.at(6, 2000);
    chain.at(7, 3000);
    let [row]: [RequestRow; 1] = asked(chain).try_into().unwrap();
    assert_eq!(on_its_line(chain, thread, "b1"), Some(body_part(&row)));
    event(chain, &row, 0, "event: alive\ndata: {}");
    assert_eq!(on_its_line(chain, thread, "b1"), Some(body_part(&row)));
    event(chain, &row, 1, "event: ended\ndata: {\"exit_code\": 0}");
    assert_eq!(on_its_line(chain, thread, "b1"), None);
}

#[test]
fn a_note_on_a_stream_is_told_to_its_conversation_and_the_stream_goes_on_to_its_end() {
    let world = local(world());
    let chain = &world.chain;
    let thread = world.opened("m1", "build it", Some(WINDOW));
    turn(
        chain,
        3,
        &[("b1", "bash", json!({ "command": "cargo test" }))],
    );
    chain.at(5, 1000);
    chain.at(6, 2000);
    chain.at(7, 3000);
    let [row]: [RequestRow; 1] = asked(chain).try_into().unwrap();
    let line = "pod duckpond-7 is pending, waiting to be placed: 0/1 nodes are available";
    let note = format!("event: note\ndata: {{\"line\": \"{line}\"}}");
    event(chain, &row, 0, &note);
    let noted = told(chain, thread);
    assert_eq!(noted.len(), 1, "{noted:?}");
    let still = "harness call tool=bash call=b1 about=\"shell-host /v1/bash\" notes\n";
    assert!(
        noted[0].starts_with(still) && noted[0].contains(line),
        "{noted:?}"
    );
    assert_eq!(on_its_line(chain, thread, "b1"), Some(body_part(&row)));
    event(chain, &row, 1, "event: ended\ndata: {\"exit_code\": 0}");
    let woke = told(chain, thread);
    assert_eq!(woke.len(), 2, "{woke:?}");
    let ended = "harness call tool=bash call=b1 about=\"shell-host /v1/bash\" ended\n";
    assert!(woke[1].starts_with(ended), "{woke:?}");
    assert_eq!(on_its_line(chain, thread, "b1"), None);
}

const KEEP: &str = r#"name = "keep"
description = "Ask and keep the answer."

[input]
to = { type = "string", description = "the folder" }

[[step]]
service = "shell-host"
method = "GET"
target = "/v1/raw"
keep = "$to/answer"
as = "got"
"#;

const ASK: &str = r#"name = "ask"
description = "Ask through egress and keep the answer."

[input]

[[step]]
op = "ducktape-industries/egress"
body = { request = { request = { http = { service = "shell-host", head = { method = "get", target = "/v1/raw", headers = [["accept", "*/*"]] }, body = [] } }, delivery = "whole" } }
keep = "/home/Scout/kept/asked"
as = "got"
"#;

fn read_bytes(chain: &MockChain, path: &str) -> Vec<u8> {
    let asked = files::Query::Read {
        path: path.into(),
        at: None,
        offset: 0,
        len: u64::MAX,
    };
    let files::Reply::Contents(contents) = chain.query(files::PROGRAM, &asked).unwrap() else {
        panic!("Read answers Contents")
    };
    contents.bytes
}

fn kept_whole(tool: &str, text: &str, input: Value, path: &str) {
    let mut world = local(world());
    world.chain.seat::<programs::Programs>(programs::PROGRAM);
    let chain = &world.chain;
    let egress = packed::<Egress>();
    let files = crate::schema::tests::module(&[]);
    let codes = [(egress::PROGRAM, egress), (files::PROGRAM, files)];
    crate::schema::tests::listed(chain, &codes);
    commit(chain, ADA, &format!("/home/Scout/tools/{tool}.toml"), text);
    let thread = world.opened("m1", "keep it", Some(WINDOW));
    turn(chain, 3, &[("k1", tool, input)]);
    chain.at(5, 0);
    let [row]: [RequestRow; 1] = asked(chain).try_into().unwrap();
    assert_eq!(head_of(&row).method, http::Method::Get);
    let bytes = b"no such file\0\xff".to_vec();
    answer(chain, &row, raw(404, "text/plain", &bytes));
    let result = json_result(chain, thread, "k1");
    let got = &result["got"];
    let head = (&got["path"], &got["status"], &got["size"], &got["headers"]);
    let media = json!([["content-type", "text/plain"]]);
    assert_eq!(
        head,
        (&json!(path), &json!(404), &json!(14), &media),
        "{result}"
    );
    assert!(got["snapshot"].is_string(), "{result}");
    assert_eq!(read_bytes(chain, path), bytes);
}

#[test]
fn a_service_steps_kept_answer_is_written_whole_whatever_its_status_and_its_head_bound() {
    let input = json!({ "to": "/home/Scout/kept" });
    kept_whole("keep", KEEP, input, "/home/Scout/kept/answer");
}

#[test]
fn an_egress_op_steps_kept_answer_is_written_whole_whatever_its_status_and_its_head_bound() {
    kept_whole("ask", ASK, json!({}), "/home/Scout/kept/asked");
}

#[test]
fn control_iteration_waits_for_each_service_completion_and_binds_its_reply() {
    let world = local(world());
    let chain = &world.chain;
    let text = r#"name = "composed"
description = "Compose service calls without exposing intermediate replies."
[[step]]
each = ["a", "b"]
as = "item"
[[step.do]]
service = "shell-host"
target = "/first"
body = { item = "$item" }
as = "reply"
[[step.do]]
service = "shell-host"
target = "/second"
body = { item = "$item", token = "$reply.token" }
[returns]
text = "done"
"#;
    commit(chain, ADA, "/home/Scout/tools/composed.toml", text);
    let thread = world.opened("m1", "compose it", Some(WINDOW));
    turn(chain, 3, &[("c1", "composed", json!({}))]);
    for (height, item, path) in [
        (5, "a", "/first"),
        (6, "a", "/second"),
        (7, "b", "/first"),
        (8, "b", "/second"),
    ] {
        chain.at(height, 0);
        let rows = asked(chain);
        let [row] = rows.as_slice() else {
            panic!("one pending send: {rows:?}")
        };
        assert_eq!(target(row), path);
        assert_eq!(sender(chain, row.id), Some(world.agent));
        let expected = match path {
            "/first" => json!({ "item": item }),
            _ => json!({ "item": item, "token": format!("{item}-token") }),
        };
        assert_eq!(body(chain, row), expected);
        answer(
            chain,
            &row,
            Answer::Output(response(200, json!({ "token": format!("{item}-token") }))),
        );
    }
    assert!(asked(chain).is_empty());
    assert_eq!(
        json_result(chain, thread, "c1"),
        json!({ "ok": true, "text": "done" })
    );
}

use ::workspace;

const WORKSPACE_NODE: [u8; 32] = [5; 32];
const WORKSPACE_LABEL: &str = "host=ada";

fn wanting_the_label() -> String {
    format!("{{ labels = [\"{WORKSPACE_LABEL}\"] }}")
}

fn workspace_tools() -> [(&'static str, String); 3] {
    let node = wanting_the_label();
    let read = format!(
        "name = \"read\"\ndescription = \"Read a file on the computer.\"\n\n[input]\npath = {{ type = \"string\", description = \"a path\" }}\noffset = {{ type = \"integer\", description = \"the first line\", optional = true }}\n\n[[step]]\nworkspace = {node}\ntool = \"read\"\nbody = {{ path = \"$path\", offset = \"$offset\" }}\nas = \"read\"\n"
    );
    let bash = format!(
        "name = \"bash\"\ndescription = \"Run a command on the computer.\"\n\n[input]\ncommand = {{ type = \"string\", description = \"the shell text\" }}\n\n[[step]]\nworkspace = {node}\ntool = \"bash\"\nbody = {{ command = \"$command\" }}\nstream = true\n"
    );
    let screenshot = format!(
        "name = \"screenshot\"\ndescription = \"See the computer's screen.\"\n\n[[step]]\nworkspace = {node}\ntool = \"screenshot\"\nas = \"shot\"\n"
    );
    [("read", read), ("bash", bash), ("screenshot", screenshot)]
}

fn described(chain: &MockChain, node: &[u8], accepts: Vec<halo::Capability>) {
    use ::program::Program as _;
    let store = chain.host(halo::PROGRAM);
    let env = ::program::Env {
        origin: ::program::Origin::Signed(node.to_vec()),
        ..::program::MockHost::env(halo::PROGRAM)
    };
    let act = abi::carrier::Act::Halo(abi::carrier::halo::Act::Describe { accepts });
    store
        .attempt(|| halo::Halo::carrier(&store.exec(env), act))
        .unwrap();
}

fn granted_and_named(chain: &MockChain, grants: Vec<halo::Capability>) {
    let by_the_vote = ::program::Origin::Program("valset".into());
    let granted = halo::Op::Grants {
        program: workspace::PROGRAM.into(),
        grants: Some(halo::Grants {
            grants,
            targets: Vec::new(),
        }),
    };
    chain
        .submit(by_the_vote.clone(), halo::PROGRAM, &granted)
        .unwrap();
    let asked = halo::Query::Placements {
        node: WORKSPACE_NODE.to_vec(),
        after: None,
        limit: None,
    };
    let halo::Reply::Placements { placements, .. } = chain.query(halo::PROGRAM, &asked).unwrap()
    else {
        panic!("halo answers Placements with the node's placements")
    };
    let placed = (placements.iter())
        .find(|placement| placement.program == workspace::PROGRAM)
        .unwrap();
    let terms = halo::Terms {
        labels: vec![WORKSPACE_LABEL.into()],
        reserved: false,
        callers: None,
    };
    let named = halo::Op::Terms {
        id: placed.id,
        terms: Some(terms),
    };
    chain.submit(by_the_vote, halo::PROGRAM, &named).unwrap();
}

pub(super) fn workspaced(mut world: World) -> World {
    world
        .chain
        .seat_awaiting::<workspace_chain::Workspace>(workspace::PROGRAM);
    let chain = &world.chain;
    let register = halo::Op::Register { owner: world.ada };
    chain
        .submit(signed(&WORKSPACE_NODE), halo::PROGRAM, &register)
        .unwrap();
    let claim = halo::Op::Claim {
        node: WORKSPACE_NODE.to_vec(),
    };
    chain.submit(signed(ADA), halo::PROGRAM, &claim).unwrap();
    let screened = vec![halo::Capability::Shell, halo::Capability::Screen];
    crate::tests::attached_by(chain, ADA, &WORKSPACE_NODE);
    let allow = halo::Op::Allow {
        node: WORKSPACE_NODE.to_vec(),
        grants: screened.clone(),
    };
    chain.submit(signed(ADA), halo::PROGRAM, &allow).unwrap();
    described(chain, &WORKSPACE_NODE, screened.clone());
    crate::tests::placed_by_the_vote(chain, &WORKSPACE_NODE, workspace::PROGRAM);
    let lets = halo::Op::AllowProgram {
        node: WORKSPACE_NODE.to_vec(),
        program: workspace::PROGRAM.into(),
        add: screened.clone(),
        remove: Vec::new(),
    };
    chain.submit(signed(ADA), halo::PROGRAM, &lets).unwrap();
    granted_and_named(chain, screened);
    for (name, text) in workspace_tools() {
        commit(chain, ADA, &format!("/home/Scout/tools/{name}.toml"), &text);
    }
    world
}

fn workspace_rows(chain: &MockChain) -> Vec<workspace::Row> {
    let asked = workspace::Query::Pending {
        node: WORKSPACE_NODE.to_vec(),
        page: PageRequest::first(10),
    };
    let workspace::Reply::Pending(page) = chain.query(workspace::PROGRAM, &asked).unwrap() else {
        panic!("Pending answers a page")
    };
    page.items
}

fn as_workspace(chain: &MockChain, op: &workspace::Op) {
    chain
        .submit(signed(&WORKSPACE_NODE), workspace::PROGRAM, op)
        .unwrap();
}

fn handed_row(chain: &MockChain) -> workspace::Row {
    let [row]: [workspace::Row; 1] = workspace_rows(chain).try_into().unwrap();
    row
}

#[test]
fn a_workspace_step_asks_the_nodes_placement_as_the_agent_and_binds_its_answer() {
    let world = workspaced(world());
    let chain = &world.chain;
    let thread = world.opened("m1", "read it", Some(WINDOW));
    turn(chain, 3, &[("r1", "read", json!({ "path": "/etc/hosts" }))]);
    chain.at(5, 0);
    let row = handed_row(chain);
    chain.at(6, 0);
    assert_eq!(row.requester, harness());
    assert!(row.delivery.whole());
    let workspace::Calling { call, .. } = abi::decode(&row.ask).unwrap();
    let read = workspace::Tool::Read {
        path: "/etc/hosts".into(),
        offset: None,
        limit: None,
        pages: None,
    };
    assert_eq!(
        call,
        workspace::ToolCall {
            tool: read,
            every: None
        }
    );
    let Answer::Output(output) = raw(200, "application/json", br#"{"text":"1\tlocalhost"}"#) else {
        unreachable!()
    };
    let answer = workspace::Op::Answer {
        id: row.id,
        answer: workspace::Answer::Output(output),
    };
    as_workspace(chain, &answer);
    assert_eq!(
        json_result(chain, thread, "r1"),
        json!({ "ok": true, "read": { "text": "1\tlocalhost" } })
    );
}

const HEAD: &str = "\"head\"";

fn workspaced_with_its_interface() -> World {
    with_workspaces_interface(world())
}

fn with_workspaces_interface(mut world: World) -> World {
    world.chain.seat::<programs::Programs>(programs::PROGRAM);
    let codes = [
        (egress::PROGRAM, packed::<Egress>()),
        (files::PROGRAM, packed::<files::Files>()),
        (workspace::PROGRAM, packed::<workspace_chain::Workspace>()),
    ];
    crate::schema::tests::listed(&world.chain, &codes);
    workspaced(world)
}

fn by_hand(delivery: &Value, carry: Option<Vec<u8>>) -> Value {
    json!({ "program": workspace::PROGRAM, "op": { "route_to": {
        "node": null,
        "want": { "labels": [WORKSPACE_LABEL] },
        "call": {
            "tool": { "bash": {
                "command": format!("ducktape query files '{HEAD}'"),
                "background": false,
            } },
            "every": null,
        },
        "delivery": delivery,
        "wait": null,
        "carry": carry.map(|carry| abi::hex(&carry)),
    } } })
}

fn asked_by_its_command(chain: &MockChain, row: &workspace::Row) -> Result<Vec<u8>, Error> {
    let asked = workspace::Op::Act {
        id: row.id,
        program: files::PROGRAM.into(),
        request: workspace::CarriedRequest::Query(HEAD.into()),
        ask: "00".into(),
    };
    chain.submit(signed(&WORKSPACE_NODE), workspace::PROGRAM, &asked)
}

#[test]
fn a_command_an_agent_sends_by_hand_asks_the_network_as_the_agent() {
    let world = workspaced_with_its_interface();
    let chain = &world.chain;
    let thread = world.opened("m1", "tidy the reports", Some(WINDOW));
    let sent = by_hand(&json!("whole"), None);
    turn(chain, 3, &[("c1", "network_call", sent)]);
    chain.at(5, 0);
    let row = handed_row(chain);
    chain.at(6, 0);
    let said = asked_by_its_command(chain, &row).unwrap();
    let said: workspace::CarriedAnswer = abi::decode(&said).unwrap();
    assert!(
        matches!(said, workspace::CarriedAnswer::Answered(_)),
        "{said:?}"
    );
    let Answer::Output(output) = raw(200, "application/json", br#"{"exit_code":0}"#) else {
        unreachable!()
    };
    let answer = workspace::Op::Answer {
        id: row.id,
        answer: workspace::Answer::Output(output),
    };
    as_workspace(chain, &answer);
    let read = json!({
        "ok": true,
        "node": abi::hex(&WORKSPACE_NODE),
        "status": 200,
        "body": { "exit_code": 0 },
    });
    assert_eq!(json_result(chain, thread, "c1"), read);
}

#[test]
fn a_command_an_agent_books_asks_nothing_as_the_agent_whatever_the_agent_wrote() {
    let world = workspaced_with_its_interface();
    let chain = &world.chain;
    let thread = world.opened("m1", "tidy the reports tonight", Some(WINDOW));
    let mut booked = by_hand(&json!("whole"), Some(carried_as(thread, "b1")));
    booked["height"] = json!(10);
    turn(chain, 3, &[("b1", "schedule_run", booked)]);
    chain.at(10, 0);
    chain.at(11, 0);
    let row = handed_row(chain);
    assert_eq!(row.requester, harness());
    chain.at(12, 0);
    let refused = asked_by_its_command(chain, &row).unwrap_err().message;
    assert!(refused.contains("routed without a carry"), "{refused}");
}

#[test]
fn a_command_of_a_workspace_out_of_the_role_asks_nothing_whatever_the_agent_wrote() {
    let roles = ::program::MockHost::roles_with(workspace_trait::NAME, "acme/shed");
    let world = with_workspaces_interface(world_founded(PROGRAM, roles));
    let chain = &world.chain;
    world.opened("m1", "tidy the reports", Some(WINDOW));
    let sent = by_hand(&json!("whole"), Some(heard_as(1)));
    turn(chain, 3, &[("c1", "network_call", sent)]);
    chain.at(5, 0);
    let row = handed_row(chain);
    assert_eq!(row.requester, harness());
    chain.at(6, 0);
    let refused = asked_by_its_command(chain, &row).unwrap_err().message;
    assert!(refused.contains("routed without a carry"), "{refused}");
}

#[test]
fn an_op_an_agent_writes_itself_streams_nothing_back_by_whichever_road_it_goes() {
    for streams in ["events", "batches"] {
        let world = workspaced_with_its_interface();
        let chain = &world.chain;
        let deliver = abi::hex(&heard_as(1));
        let follow = format!(
            "name = \"follow\"\ndescription = \"Follow a listing.\"\n\n[[step]]\nop = \"{}\"\nbody = {{ route_to = {{ want = {{ labels = [\"{WORKSPACE_LABEL}\"] }}, call = {{ tool = {{ glob = {{ pattern = \"*.csv\" }} }} }}, delivery = {{ {streams} = {{ deliver = \"{deliver}\" }} }} }} }}\n",
            workspace::PROGRAM
        );
        commit(chain, ADA, "/home/Scout/tools/follow.toml", &follow);
        let thread = world.opened("m1", "follow the build", Some(WINDOW));
        let delivery = json!({ (streams): { "deliver": deliver } });
        let sent = by_hand(&delivery, None);
        let mut booked = sent.clone();
        booked["height"] = json!(10);
        let mut requested = super::network::pods_get("/v1/pods/p");
        requested["op"]["request"]["delivery"] = delivery;
        let calls = [
            ("c1", "network_call", by_hand(&json!("whole"), None)),
            ("n1", "network_call", sent.clone()),
            ("f1", "follow", json!({})),
            ("b1", "schedule_run", booked),
            ("e1", "network_call", requested),
        ];
        turn(chain, 3, &calls);
        let carried = Op::Carried {
            thread,
            call: "c1".into(),
            carried: workspace::Carried {
                call: 9,
                agent: world.agent,
                program: workspace::PROGRAM.into(),
                request: workspace::CarriedRequest::Op(sent["op"].to_string()),
                ask: "00".into(),
            },
        };
        let from = Origin::Program(workspace::PROGRAM.into());
        let commanded = chain.submit(from, PROGRAM, &carried).unwrap();
        let workspace::CarriedAnswer::Refused(commanded) = abi::decode(&commanded).unwrap() else {
            panic!("a command's call that streams back is sent")
        };
        let entry = json_result(chain, thread, "b1")["entry"].as_u64().unwrap();
        chain.at(10, 0);
        chain.at(11, 0);
        let ran = super::schedule::booking(chain, entry).unwrap().ran.unwrap();
        assert!(ran.failed, "{}", ran.text);
        let by_road = [
            refusal(chain, thread, "n1"),
            refusal(chain, thread, "f1"),
            commanded,
            ran.text,
        ];
        for said in by_road {
            assert!(said.contains("with delivery whole"), "{streams}: {said}");
        }
        let requested = refusal(chain, thread, "e1");
        assert!(
            requested.contains("answered to the program that asks for it"),
            "{streams}: {requested}"
        );
        assert_eq!(workspace_rows(chain).len(), 1, "{streams}: c1's alone");
    }
}

fn screen_png(width: u32, height: u32) -> Vec<u8> {
    let screen = ::image::RgbImage::from_pixel(width, height, ::image::Rgb([20, 20, 20]));
    let mut bytes = Vec::new();
    ::image::DynamicImage::from(screen)
        .write_to(
            &mut std::io::Cursor::new(&mut bytes),
            ::image::ImageFormat::Png,
        )
        .unwrap();
    bytes
}

fn picture_asked(chain: &MockChain) -> workspace::Row {
    turn(
        chain,
        3,
        &[("p1", "read", json!({ "path": "/tmp/shot.png" }))],
    );
    chain.at(5, 0);
    let row = handed_row(chain);
    chain.at(6, 0);
    row
}

fn picture_named(chain: &MockChain, row: &workspace::Row, bytes: &[u8]) -> BlobId {
    let chunk = chain.put_blob(files::CHUNK, bytes.to_vec()).unwrap();
    let format = model_wire::picture::format(bytes).unwrap();
    let (width, height) = model_wire::picture::dimensions(bytes, format).unwrap();
    let picture = workspace::Picture {
        media: format.media().to_owned(),
        size: bytes.len() as u64,
        chunks: vec![abi::hex(chunk.digest())],
        width: Some(width),
        height: Some(height),
        plain: model_wire::picture::plain_jpeg(bytes),
    };
    let named = serde_json::to_vec(&picture).unwrap();
    let Answer::Output(output) = raw(200, workspace::PICTURE, &named) else {
        unreachable!()
    };
    let answer = workspace::Op::Answer {
        id: row.id,
        answer: workspace::Answer::Output(output),
    };
    as_workspace(chain, &answer);
    chain.end_custody_as_its_putter_does(&chunk);
    chunk
}

fn picture_answered(chain: &MockChain, bytes: &[u8]) -> BlobId {
    let row = picture_asked(chain);
    picture_named(chain, &row, bytes)
}

#[test]
fn a_picture_a_workspace_names_is_kept_as_the_file_of_its_chunks_and_shown_by_them() {
    let world = workspaced(world());
    let chain = &world.chain;
    let thread = world.opened("m1", "look at the shot", Some(WINDOW));
    let bytes = screen_png(64, 40);
    let chunk = picture_answered(chain, &bytes);
    let seen = json_result(chain, thread, "p1");
    let path = format!("/home/Scout/seen/{thread}-p1-1.png");
    let read = &seen["read"];
    let said = [
        ("path", json!(path)),
        ("media_type", json!("image/png")),
        ("size", json!(bytes.len())),
        ("width", json!(64)),
        ("height", json!(40)),
    ];
    for (field, value) in said {
        assert_eq!(read[field], value, "{field}: {seen}");
    }
    assert_eq!(read_bytes(chain, &path), bytes);
    chain.at(7, 0);
    let (request, _) = open_request(chain);
    let wired = body(chain, &request).to_string();
    let kept = json!({
        "kind": "kept",
        "media": "image/png",
        "blobs": [abi::hex(chunk.digest())],
    });
    assert!(wired.contains(&kept.to_string()), "{wired}");
}

// what the model is asked of a picture a workspace names while no member reads anything
fn asked_with_no_member_reading(chain: &MockChain, bytes: &[u8]) -> String {
    let row = picture_asked(chain);
    chain.serve_reads(false);
    picture_named(chain, &row, bytes);
    chain.at(7, 0);
    let (asked, _) = open_request(chain);
    body(chain, &asked).to_string()
}

#[test]
fn a_plain_jpeg_a_workspace_names_is_shown_with_no_member_reading_it() {
    let world = workspaced(world());
    let chain = &world.chain;
    world.opened("m1", "look at the shot", Some(WINDOW));
    let bytes = super::pictures::grained_jpeg(64, 40, 80);
    let wired = asked_with_no_member_reading(chain, &bytes);
    let said = format!(
        "image/jpeg, {}, 64×40 px",
        heard_text::amount(bytes.len() as u64)
    );
    assert!(wired.contains(&said), "{wired}");
    let blobs = super::pictures::chunk_names(&bytes);
    let kept = json!({ "kind": "kept", "media": "image/jpeg", "blobs": blobs });
    assert_eq!(super::pictures::named_in_a_request(chain), [kept]);
}

#[test]
fn a_picture_a_workspace_names_is_read_where_it_is_no_plain_jpeg_the_model_looks_at_whole() {
    let whole = super::pictures::grained_jpeg(64, 40, 80);
    let cut_short = whole[..whole.len() - 2].to_vec();
    let large = super::pictures::grained_jpeg(1600, 40, 80);
    for bytes in [screen_png(64, 40), cut_short, large] {
        let world = workspaced(world());
        let chain = &world.chain;
        world.opened("m1", "look at the shot", Some(WINDOW));
        let wired = asked_with_no_member_reading(chain, &bytes);
        assert!(wired.contains("not shown yet"), "{wired}");
        assert_eq!(
            super::pictures::named_in_a_request(chain),
            Vec::<Value>::new()
        );
    }
}

#[test]
fn a_kept_picture_a_workspace_names_is_written_whole_under_the_type_it_has() {
    let world = workspaced(world());
    let chain = &world.chain;
    let node = wanting_the_label();
    let path = "/home/Scout/kept/shot.png";
    let tool = format!(
        "name = \"read\"\ndescription = \"Keep a file of the computer.\"\n\n[input]\npath = {{ type = \"string\", description = \"a path\" }}\n\n[[step]]\nworkspace = {node}\ntool = \"read\"\nbody = {{ path = \"$path\" }}\nkeep = \"{path}\"\nas = \"got\"\n"
    );
    commit(chain, ADA, "/home/Scout/tools/read.toml", &tool);
    let thread = world.opened("m1", "keep the shot", Some(WINDOW));
    let bytes = screen_png(64, 40);
    picture_answered(chain, &bytes);
    let result = json_result(chain, thread, "p1");
    let got = &result["got"];
    let head = (&got["path"], &got["status"], &got["size"], &got["headers"]);
    let media = json!([["content-type", "image/png"]]);
    assert_eq!(
        head,
        (&json!(path), &json!(200), &json!(bytes.len()), &media),
        "{result}"
    );
    assert_eq!(read_bytes(chain, path), bytes);
}

fn screenshot_answered(chain: &MockChain) -> (workspace::Row, BlobId, Vec<u8>) {
    turn(chain, 3, &[("s1", "screenshot", json!({}))]);
    chain.at(5, 0);
    let row = handed_row(chain);
    chain.at(6, 0);
    let png = screen_png(64, 40);
    let blob = chain.put_blob("screenshot", png.clone()).unwrap();
    let shot = workspace::Screenshot {
        blob,
        len: png.len() as u64,
        width: 64,
        height: 40,
        display: "main".to_owned(),
    };
    let Answer::Output(output) = raw(200, workspace::SCREENSHOT, &abi::encode(&shot)) else {
        unreachable!()
    };
    let answer = workspace::Op::Answer {
        id: row.id,
        answer: workspace::Answer::Output(output),
    };
    as_workspace(chain, &answer);
    (row, blob, png)
}

#[test]
fn a_workspace_screenshot_is_held_for_the_conversation_and_reaches_the_model_node_sealed() {
    let world = workspaced(world());
    let chain = &world.chain;
    let thread = world.opened("m1", "look at the screen", Some(WINDOW));
    let (row, blob, png) = screenshot_answered(chain);
    let workspace::Calling { call, .. } = abi::decode(&row.ask).unwrap();
    let longest = Some(crate::pictures::LONGEST_SIDE_LOOKED_AT);
    assert_eq!(call.tool, workspace::Tool::Screenshot { longest });
    let said = json!({
        "blob": abi::hex(blob.digest()),
        "size": png.len(),
        "width": 64,
        "height": 40,
        "display": "main",
    });
    assert_eq!(
        json_result(chain, thread, "s1"),
        json!({ "ok": true, "shot": said })
    );
    chain.at(7, 0);
    let (request, _) = open_request(chain);
    let wired = body(chain, &request);
    let shown: Vec<Value> = (wired["messages"].as_array().unwrap().iter())
        .flat_map(|message| message["blocks"].as_array().cloned().unwrap_or_default())
        .flat_map(|block| block["content"].as_array().cloned().unwrap_or_default())
        .collect();
    let sealed = json!({
        "kind": "sealed_image",
        "media": "image/png",
        "blob": abi::hex(blob.digest()),
        "agent": abi::decode::<workspace::Calling>(&row.ask).unwrap().agent,
        "node": abi::hex(&row.node),
    });
    assert!(
        shown.contains(&sealed),
        "the screenshot reaches the model node sealed: {shown:?}"
    );
    let read = (shown.iter()).any(|part| part["kind"] == "image");
    assert!(!read, "harness never reads the screenshot: {shown:?}");
}

#[test]
fn a_screenshot_kept_before_sealing_still_reads_and_reaches_the_model_as_words() {
    use crate::pictures::{Picture, PictureSource};
    use crate::state::{CALL_PICTURES, PICTURES};
    let world = workspaced(world());
    let chain = &world.chain;
    let thread = world.opened("m1", "look at the screen", Some(WINDOW));
    let (_, blob, png) = screenshot_answered(chain);
    let unsealed = |pictures: Vec<Picture>| -> Vec<Picture> {
        (pictures.into_iter())
            .map(|picture| Picture {
                source: PictureSource::Blob {
                    blob,
                    len: png.len() as u64,
                },
                ..picture
            })
            .collect()
    };
    {
        let ctx = chain.host(&harness()).exec(chain.env(harness()));
        let kept = PICTURES.scan(&ctx, PICTURES.prefix_of(&thread)).unwrap();
        let called = CALL_PICTURES
            .scan(&ctx, CALL_PICTURES.prefix_of(&thread))
            .unwrap();
        assert!(
            !kept.is_empty() || !called.is_empty(),
            "the screenshot is kept"
        );
        for (key, pictures) in kept {
            PICTURES.put(&ctx, &key, &unsealed(pictures));
        }
        for (key, pictures) in called {
            CALL_PICTURES.put(&ctx, &key, &unsealed(pictures));
        }
    }
    chain.at(7, 0);
    let (request, _) = open_request(chain);
    let refused = json!({
        "type": "error",
        "error": { "type": "invalid_request_error", "message": "messages.0.content.2.image" },
    });
    answer(chain, &request, Answer::Output(response(400, refused)));
    chain.at(8, 0);
    let (request, _) = open_request(chain);
    let wired = body(chain, &request).to_string();
    assert!(
        wired.contains("taken before screenshots were sealed"),
        "{wired}"
    );
    assert!(!wired.contains("sealed_image"), "{wired}");
    assert!(!wired.contains("\"kind\":\"image\""), "{wired}");
}

#[test]
fn a_step_that_would_keep_or_stream_a_screenshot_is_refused_and_asks_no_node() {
    let node = wanting_the_label();
    for taken in ["stream = true\n", "keep = \"/home/Scout/kept/shot\"\n"] {
        let world = workspaced(world());
        let chain = &world.chain;
        let tool = format!(
            "name = \"screenshot\"\ndescription = \"See the computer's screen.\"\n\n[[step]]\nworkspace = {node}\ntool = \"screenshot\"\n{taken}"
        );
        commit(chain, ADA, "/home/Scout/tools/screenshot.toml", &tool);
        let thread = world.opened("m1", "look at the screen", Some(WINDOW));
        turn(chain, 3, &[("s1", "screenshot", json!({}))]);
        chain.at(5, 0);
        let said = refusal(chain, thread, "s1");
        assert!(
            said.contains("neither keeps nor streams"),
            "{taken}: {said}"
        );
        assert!(workspace_rows(chain).is_empty(), "{taken}");
    }
}

#[test]
fn a_streamed_workspace_step_is_paced_by_its_every_and_wakes_with_the_end_workspace_sends() {
    let world = workspaced(world());
    let chain = &world.chain;
    let thread = world.opened("m1", "build it", Some(WINDOW));
    turn(
        chain,
        3,
        &[("b1", "bash", json!({ "command": "cargo test" }))],
    );
    let streams = json_result(chain, thread, "b1");
    assert_eq!(streams["streaming"], json!(true), "{streams}");
    chain.at(5, 1000);
    chain.at(6, 2000);
    chain.at(7, 3000);
    let row = handed_row(chain);
    assert_eq!(
        row.delivery,
        workspace::Delivery::Events {
            deliver: heard_as(1)
        }
    );
    let workspace::Calling { call, .. } = abi::decode(&row.ask).unwrap();
    assert_eq!(call.every, None);
    chain.at(8, 4000);
    let said = |seq: u64, data: &str| {
        workspace::Op::Events(vec![workspace::Event {
            id: row.id,
            seq,
            data: data.as_bytes().to_vec(),
        }])
    };
    as_workspace(chain, &said(0, "event: alive\ndata: {\"id\":7}"));
    assert!(told(chain, thread).is_empty(), "a heartbeat wakes no one");
    let ended = "event: ended\ndata: {\"id\": 7, \"exit_code\": 0, \"stdout\": \"ok\"}";
    as_workspace(chain, &said(1, ended));
    let [woke]: [String; 1] = told(chain, thread).try_into().unwrap();
    assert!(
        woke.starts_with(
            "harness call tool=bash call=b1 about=\"workspace bash: cargo test\" ended\n"
        ),
        "{woke}"
    );
    assert!(woke.contains(r#""stdout":"ok""#), "{woke}");
}

pub(super) const LOOK: &str = r#"name = "look"
description = "Read the hosts of one computer."

[input]
node = { type = "string", description = "the computer's node" }

[[step]]
workspace = { node = "$node" }
tool = "read"
body = { path = "/etc/hosts" }
as = "read"
"#;

#[test]
fn a_workspace_step_that_names_a_node_runs_there_or_says_that_node_takes_none() {
    let world = workspaced(world());
    let chain = &world.chain;
    commit(chain, ADA, "/home/Scout/tools/look.toml", LOOK);
    let thread = world.opened("m1", "look there", Some(WINDOW));
    let (here, other) = (abi::hex(&WORKSPACE_NODE), abi::hex(&[6; 32]));
    let calls = [
        ("o1", "look", json!({ "node": other })),
        ("h1", "look", json!({ "node": here })),
    ];
    turn(chain, 3, &calls);
    chain.at(5, 0);
    let refused = refusal(chain, thread, "o1");
    assert!(
        refused.contains(&format!("node {other} does not run")),
        "{refused}"
    );
    assert_eq!(handed_row(chain).node, WORKSPACE_NODE);
}

const LATER: &str = r#"name = "later"
description = "Start a command and go on."

[input]
command = { type = "string", description = "the shell text" }

[[step]]
workspace = { labels = ["host=shell"] }
tool = "bash"
body = { command = "$command", background = true }
"#;

#[test]
fn a_background_command_wakes_its_conversation_where_it_starts_and_once_it_ends() {
    let world = workspaced(world());
    let chain = &world.chain;
    let labelled = LATER.replace("host=shell", WORKSPACE_LABEL);
    commit(chain, ADA, "/home/Scout/tools/later.toml", &labelled);
    let thread = world.opened("m1", "build it", Some(WINDOW));
    turn(chain, 3, &[("b1", "later", json!({ "command": "make" }))]);
    let streams = json_result(chain, thread, "b1");
    assert_eq!(streams["streaming"], json!(true), "{streams}");
    chain.at(5, 1000);
    chain.at(6, 2000);
    chain.at(7, 3000);
    let row = handed_row(chain);
    let said = |seq: u64, data: &str| {
        workspace::Op::Events(vec![workspace::Event {
            id: row.id,
            seq,
            data: data.as_bytes().to_vec(),
        }])
    };
    let note = "event: note\ndata: {\"started\": {\"id\": 1, \"log\": \"/w/1.log\"}}";
    as_workspace(chain, &said(0, note));
    let started = told(chain, thread);
    assert_eq!(started.len(), 1, "{started:?}");
    assert!(started[0].contains("/w/1.log"), "{started:?}");
    as_workspace(chain, &said(1, "event: ended\ndata: {\"exit_code\": 0}"));
    let woke = told(chain, thread);
    assert_eq!(woke.len(), 2, "{woke:?}");
    let ended = "harness call tool=later call=b1 about=\"workspace bash: make\" ended\n";
    assert!(woke[1].starts_with(ended), "{woke:?}");
}

#[test]
fn a_streamed_workspace_step_a_swap_cut_off_hears_an_end_that_sends_no_beat() {
    let world = workspaced(super::stranded::listed_world());
    let chain = &world.chain;
    let thread = world.opened("m1", "build it", Some(WINDOW));
    turn(
        chain,
        3,
        &[("b1", "bash", json!({ "command": "cargo test" }))],
    );
    chain.at(5, 1000);
    chain.at(6, 2000);
    chain.at(7, 3000);
    let row = handed_row(chain);
    super::stranded::updated(chain, 8);
    chain.cancel_parked(PROGRAM);
    chain
        .submit(signed(ADA), PROGRAM, &Op::Resume { thread })
        .unwrap();
    assert!(
        told(chain, thread).is_empty(),
        "workspace still holds the call"
    );
    chain.at(9, 0);
    let lost = workspace::Op::Answer {
        id: row.id,
        answer: workspace::Answer::Lost("the node restarted".into()),
    };
    as_workspace(chain, &lost);
    let [woke]: [String; 1] = told(chain, thread).try_into().unwrap();
    assert!(
        woke.starts_with("harness call tool=bash call=b1 about=\"workspace bash: cargo test\""),
        "{woke}"
    );
    assert!(woke.contains("the node restarted"), "{woke}");
}

const COMPUTE_NODE: [u8; 32] = [6; 32];

pub(super) const ACCEPTED: &str = r#"harness call tool=build call=c1 about="compute run" notes
{"accepted":{"at":"@ducktape-industries/compute/run/1","run":1},"line":"compute accepted run 1 (/shared/runs/1)"}"#;

pub(super) fn computed(mut world: World) -> World {
    world
        .chain
        .seat_awaiting::<compute_chain::Compute>(compute::PROGRAM);
    let chain = &world.chain;
    let register = halo::Op::Register { owner: world.ada };
    chain
        .submit(signed(&COMPUTE_NODE), halo::PROGRAM, &register)
        .unwrap();
    let claim = halo::Op::Claim {
        node: COMPUTE_NODE.to_vec(),
    };
    chain.submit(signed(ADA), halo::PROGRAM, &claim).unwrap();
    crate::tests::attached_by(chain, ADA, &COMPUTE_NODE);
    crate::tests::placed_by_the_vote(chain, &COMPUTE_NODE, compute::PROGRAM);
    ruled(chain, &["host=a"]);
    let offer = compute::Offer {
        read: Vec::new(),
        toolchains: Vec::new(),
        connect: None,
    };
    let offered = compute::Op::Offer {
        node: COMPUTE_NODE.to_vec(),
        offer: Some(offer),
    };
    chain
        .submit(signed(ADA), compute::PROGRAM, &offered)
        .unwrap();
    let build = "name = \"build\"\ndescription = \"Run a build.\"\n\n[input]\ncommand = { type = \"array\", description = \"the command\" }\n\n[[step]]\ncompute = { labels = [\"host=a\"] }\nbody = { command = \"$command\", keep = { to = \"/shared/runs/1\" } }\n";
    commit(chain, ADA, "/home/Scout/tools/build.toml", build);
    world
}

fn ruled(chain: &MockChain, labels: &[&str]) {
    let asked = halo::Query::Placements {
        node: COMPUTE_NODE.to_vec(),
        after: None,
        limit: None,
    };
    let halo::Reply::Placements { placements, .. } = chain.query(halo::PROGRAM, &asked).unwrap()
    else {
        panic!("Placements answers a page")
    };
    let terms = halo::Op::Terms {
        id: placements[0].id,
        terms: Some(halo::Terms {
            labels: labels.iter().map(|label| label.to_string()).collect(),
            reserved: false,
            callers: None,
        }),
    };
    let by_the_vote = ::program::Origin::Program("valset".into());
    chain.submit(by_the_vote, halo::PROGRAM, &terms).unwrap();
}

pub(super) fn as_compute(chain: &MockChain, op: &compute::Op) {
    chain
        .submit(signed(&COMPUTE_NODE), compute::PROGRAM, op)
        .unwrap();
}

pub(super) fn filled(chain: &MockChain) {
    as_compute(
        chain,
        &compute::Op::Fill {
            node: COMPUTE_NODE.to_vec(),
        },
    );
}

#[test]
fn a_compute_step_hands_its_run_as_the_agent_to_its_node_and_wakes_with_its_notes_and_end() {
    let world = computed(world());
    let chain = &world.chain;
    let thread = world.opened("m1", "build it", Some(WINDOW));
    turn(chain, 3, &[("c1", "build", json!({ "command": ["true"] }))]);
    let streams = json_result(chain, thread, "c1");
    assert_eq!(streams["streaming"], json!(true), "{streams}");
    chain.at(5, 1000);
    chain.at(6, 2000);
    chain.at(7, 3000);
    filled(chain);
    let query = compute_chain::Query::Run { id: 1 };
    let compute_chain::Reply::Run(Some(compute_chain::State::Handed { call: row, .. })) =
        chain.query(compute::PROGRAM, &query).unwrap()
    else {
        panic!("compute handed the run to the node with room for it")
    };
    assert_eq!(row.node, COMPUTE_NODE);
    assert_eq!(row.requester, harness());
    let run: compute::Run = abi::decode(&row.ask).unwrap();
    assert_eq!(run.account, world.agent);
    assert_eq!(run.want.labels, ["host=a"]);
    assert_eq!(run.keep, "/shared/runs/1");
    let body: serde_json::Value = serde_json::from_slice(&run.body).unwrap();
    assert_eq!(body["command"], json!(["true"]));
    chain.at(8, 4000);
    let note = compute::Event {
        id: 1,
        seq: 0,
        data: compute::stream::event(compute::stream::NOTE, r#"{"line":"run 1 is running"}"#),
    };
    as_compute(chain, &compute::Op::Events(vec![note]));
    let kept = compute::KeptFiles {
        outcome: compute::Outcome::Passed,
        exit_code: Some(0),
        line: "exit code 0".into(),
        tail: "ok".into(),
        files: Vec::new(),
        outputs: Vec::new(),
    };
    let sent = compute::Op::KeptFiles {
        id: 1,
        events: 1,
        kept,
    };
    as_compute(chain, &sent);
    let woke = told(chain, thread);
    let noted = woke.iter().any(|line| line.contains("run 1 is running"));
    assert!(noted, "{woke:?}");
    let ended_line = "harness call tool=build call=c1 about=\"compute run\" ended\n";
    let ended = (woke.iter()).any(|line| line.starts_with(ended_line));
    assert!(ended, "{woke:?}");
}

fn queued_run(world: &World) -> u64 {
    let chain = &world.chain;
    let thread = world.opened("m1", "build it", Some(WINDOW));
    turn(chain, 3, &[("c1", "build", json!({ "command": ["true"] }))]);
    chain.at(5, 1000);
    chain.at(6, 2000);
    chain.at(7, 3000);
    filled(chain);
    thread
}

fn passed(events: u64) -> compute::Op {
    let kept = compute::KeptFiles {
        outcome: compute::Outcome::Passed,
        exit_code: Some(0),
        line: "exit code 0".into(),
        tail: "ok".into(),
        files: Vec::new(),
        outputs: Vec::new(),
    };
    compute::Op::KeptFiles {
        id: 1,
        events,
        kept,
    }
}

#[test]
fn a_compute_run_queued_for_a_thousand_blocks_still_wakes_with_its_end() {
    let world = computed(world());
    let chain = &world.chain;
    ruled(chain, &["host=b"]);
    let thread = queued_run(&world);
    chain.at(1_007, 9000);
    let [waits]: [String; 1] = told(chain, thread).try_into().unwrap();
    assert!(
        waits.contains("run 1 (/shared/runs/1), which waits: "),
        "{waits}"
    );
    ruled(chain, &["host=a"]);
    filled(chain);
    chain.at(1_008, 10_000);
    as_compute(chain, &passed(0));
    let [accepted, woke]: [String; 2] = told(chain, thread).try_into().unwrap();
    assert_eq!(accepted, waits);
    let ended = "harness call tool=build call=c1 about=\"compute run\" ended\n";
    assert!(woke.starts_with(ended), "{woke}");
}

#[test]
fn a_compute_run_its_node_cuts_wakes_its_conversation_with_why() {
    let world = computed(world());
    let chain = &world.chain;
    let thread = queued_run(&world);
    chain.at(8, 4000);
    let cut = compute::Op::End {
        id: 1,
        events: 0,
        end: compute::End::Cut("the halo was killed".into()),
    };
    as_compute(chain, &cut);
    let [accepted, woke]: [String; 2] = told(chain, thread).try_into().unwrap();
    assert_eq!(accepted, ACCEPTED);
    let ended = "harness call tool=build call=c1 about=\"compute run\" ended\n";
    assert!(woke.starts_with(ended), "{woke}");
    assert!(woke.contains("the halo was killed"), "{woke}");
}

const WHERE: &str = r#"name = "built"
description = "Run a build on the machine named."

[input]
where = { type = "string", description = "the label the run wants" }
command = { type = "array", description = "the command" }

[[step]]
compute = { labels = ["$where"] }
body = { command = "$command", keep = { to = "/shared/runs/1" } }
"#;

#[test]
fn a_compute_step_s_labels_are_filled_from_its_input_as_its_body_is() {
    let world = computed(world());
    let chain = &world.chain;
    commit(chain, ADA, "/home/Scout/tools/built.toml", WHERE);
    let _thread = world.opened("m1", "build it", Some(WINDOW));
    let input = json!({ "where": "host=a", "command": ["true"] });
    turn(chain, 3, &[("c1", "built", input)]);
    chain.at(5, 1000);
    chain.at(6, 2000);
    chain.at(7, 3000);
    filled(chain);
    let query = compute_chain::Query::Run { id: 1 };
    let compute_chain::Reply::Run(Some(compute_chain::State::Handed { call: row, .. })) =
        chain.query(compute::PROGRAM, &query).unwrap()
    else {
        panic!("compute handed the run to the node that carries its filled label")
    };
    let run: compute::Run = abi::decode(&row.ask).unwrap();
    assert_eq!(run.want.labels, ["host=a"]);
}

#[test]
fn a_compute_step_whose_labels_name_no_input_is_left_out_naming_the_step_and_the_reference() {
    let world = computed(world());
    let chain = &world.chain;
    let stray = WHERE
        .replace("name = \"built\"", "name = \"stray\"")
        .replace("[\"$where\"]", "[\"$label\"]");
    commit(chain, ADA, "/home/Scout/tools/stray.toml", &stray);
    let asked = Query::AgentTools { agent: world.agent };
    let Reply::AgentTools(listed) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("AgentTools answers AgentTools")
    };
    let why = "tool stray: step 1 (compute runner): labels: $label names no input and no earlier step's `as`";
    assert!(
        listed.problems.iter().any(|problem| problem == why),
        "{:?}",
        listed.problems
    );
}
