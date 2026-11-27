//! Harness model turns, streamed replies and agent-authored tool writes, each model call answered
//! by the node model is placed on.
use super::*;

use abi::role::reads;
use egress::{RELAY, RequestRow, http};
use harness::{Body, Flow, Op, Partial, Query, Reply, Said, ThreadRow};
use serde_json::{Value, json};

const NODE: u64 = 1;
const ADA: u64 = 11;
const BO: u64 = 12;
const SERVICE: &str = "models";
const CONFIG: &str = "/home/Ada/agents/scout.md";

fn apps() -> Vec<Founding> {
    [
        ("egress", "egress"),
        (model::PROGRAM, "model"),
        (attribution::PROGRAM, "attribution"),
        ("harness", "harness"),
        ("files", "files"),
        ("chat", "chat"),
        (conversations::PROGRAM, "conversations"),
    ]
    .into_iter()
    .map(|(id, name)| {
        let mut app = founding(id, &program(name));
        if id == chat::PROGRAM || id == conversations::PROGRAM {
            app.params = abi::encode(&vec![harness::PROGRAM.to_owned()]);
        }
        app
    })
    .collect()
}

const FORGE_COMMIT: &str = r#"name = "forge_commit"
description = "Commit files to a forge repository as one git commit on a branch, as your account, and push it."

[input.repo]
description = "a repository name; a new name creates it"
type = "string"

[input.files]
description = "the files to write, each its path and content"
type = "array"

[input.message]
description = "the commit message"
type = "string"

[returns]
json = "$forge.json"

[[step]]
as = "forge"
op = "forge"

[step.body.tool.commit]
files = "$files"
message = "$message"
repo = "$repo"
"#;

fn with_forge() -> Vec<Founding> {
    let mut apps = apps();
    let schema = program::schema::interface::<forge::Forge>();
    apps.push(Founding {
        program: forge::PROGRAM.to_owned(),
        code: with_schema(program("forge"), &schema),
        params: abi::encode(&super::discussion_tests::bounds()),
        roles: Vec::new(),
    });
    apps
}

fn leb(mut value: usize) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let byte = (value & 0x7f) as u8;
        value >>= 7;
        match value {
            0 => {
                out.push(byte);
                return out;
            }
            _ => out.push(byte | 0x80),
        }
    }
}

fn with_schema(mut code: Vec<u8>, schema: &borsh::schema::BorshSchemaContainer) -> Vec<u8> {
    let name = program::schema::SECTION.as_bytes();
    let mut section = leb(name.len());
    section.extend(name);
    section.extend(borsh::to_vec(schema).unwrap());
    code.push(0);
    code.extend(leb(section.len()));
    code.extend(section);
    code
}

fn schemed_apps() -> Vec<Founding> {
    let mut apps = apps();
    for app in &mut apps {
        if app.program == chat::PROGRAM {
            let schema = program::schema::interface::<chat::Chat>();
            app.code = with_schema(app.code.clone(), &schema);
        }
        if app.program == conversations::PROGRAM {
            let schema = program::schema::interface::<conversations::Conversations>();
            app.code = with_schema(app.code.clone(), &schema);
        }
    }
    apps
}

const READS: &[u8] = b"read/";

impl Net {
    fn asked_reads(&self) -> Vec<(u64, reads::Row)> {
        self.host
            .view(Layer::Confirmed)
            .scan(PARKED, &Scan::prefix(READS))
            .unwrap()
            .into_iter()
            .map(|row| {
                let id = u64::from_be_bytes(row.key[READS.len()..].try_into().unwrap());
                (id, abi::decode::<reads::Row>(&row.value).unwrap())
            })
            .filter(|(_, row)| matches!(row.state, reads::State::Asked))
            .collect()
    }

    async fn answer_reads(&mut self) {
        loop {
            let asked = self.asked_reads();
            if asked.is_empty() {
                return;
            }
            for (id, row) in asked {
                self.answer_read(id, row).await;
            }
        }
    }

    async fn answer_read(&mut self, id: u64, row: reads::Row) {
        let reply = Box::pin(self.host.query(
            Layer::Confirmed,
            self.time(),
            Origin::Program(row.requester.clone()),
            &row.target,
            row.query.clone(),
        ))
        .await
        .unwrap()
        .unwrap();
        let stored = self.stored(reads::KIND, &reply);
        let entry = reads::Entry {
            id: stored.id,
            len: stored.len,
            kind: stored.kind,
        };
        let answer = abi::encode(&reads::Op::Answer {
            id,
            at: row.made,
            outcome: Ok(entry),
        });
        let by_each_founder = FOUNDERS
            .iter()
            .map(|seed| self.submission(&public(*seed), reads::PROGRAM, answer.clone()))
            .collect();
        self.block(by_each_founder).await;
        let key = [READS, &id.to_be_bytes()].concat();
        let putting = self
            .host
            .view(Layer::Confirmed)
            .get(PARKED, &key)
            .unwrap()
            .expect("the assigned member's answer is putting the read's blob");
        let putting: reads::Row = abi::decode(&putting).unwrap();
        let reads::State::Putting { bundle, .. } = putting.state else {
            panic!("the read is not putting its blob: {putting:?}");
        };
        self.receipted(bundle, &FOUNDERS).await;
        let ready = abi::encode(&reads::Op::Ready { id });
        let submission = self.submission(&public(NODE), reads::PROGRAM, ready);
        let applied = self.block(vec![submission]).await;
        output_of(&applied.submissions[0]);
    }

    async fn read_text(&self, blob: &BlobId) -> String {
        let framed = self
            .blob(blob)
            .await
            .expect("a read's result is on the network");
        let start = framed.iter().position(|byte| *byte == 0).unwrap() + 1;
        let quoted = [b"\"".as_slice(), &framed[start..], b"\""].concat();
        serde_json::from_slice(&quoted).expect("a read's result is JSON-escaped text")
    }

    async fn assigned(&self, service: &str) -> Vec<RequestRow> {
        let asked = egress::Query::Assigned {
            key: public(NODE),
            page: PageRequest::every(),
        };
        let egress::Reply::Assigned(rows) = self.ask(egress::PROGRAM, &asked).await else {
            panic!()
        };
        rows.items
            .into_iter()
            .filter(|row| row.request.service() == service)
            .collect()
    }

    async fn called(&self) -> Vec<Called> {
        let asked = model::Query::Pending {
            node: public(NODE),
            page: PageRequest::every(),
        };
        let model::Reply::Pending(rows) = self.ask(model::PROGRAM, &asked).await else {
            panic!()
        };
        rows.items
            .into_iter()
            .map(|row| Called {
                id: row.id,
                delivery: row.delivery,
                ask: abi::decode(&row.ask).expect("a call's ask is model's"),
            })
            .collect()
    }

    async fn joined(&self, call: &Called) -> Value {
        let mut body = Vec::new();
        for part in &call.ask.body {
            let framed = self.blob(part).await.expect("a part is on the network");
            let start = framed.iter().position(|byte| *byte == 0).unwrap() + 1;
            body.extend(&framed[start..]);
        }
        serde_json::from_slice(&body).expect("the parts join into one JSON request")
    }

    async fn answer(&mut self, id: u64, output: Vec<u8>) {
        let op = model::Op::Answer {
            id,
            answer: model::Answer::Output(output),
        };
        self.apply(&public(NODE), model::PROGRAM, &op).await;
    }

    async fn relay_answer(&mut self, id: u64, output: Vec<u8>) {
        let op = egress::Op::Answer {
            id,
            answer: egress::Answer::Output(output),
        };
        self.apply(&public(NODE), egress::PROGRAM, &op).await;
    }

    async fn stream(&mut self, id: u64, events: &[Value], seqs: std::ops::Range<usize>) {
        let frame = seqs
            .map(|seq| {
                let event = &events[seq];
                let data = format!("event: {}\ndata: {event}", event["type"].as_str().unwrap());
                model::Event {
                    id,
                    seq: seq as u64,
                    data: data.into_bytes(),
                }
            })
            .collect();
        self.apply(&public(NODE), model::PROGRAM, &model::Op::Events(frame))
            .await;
    }

    async fn end_stream(&mut self, id: u64, events: u64) {
        let end = http::Response {
            status: 200,
            headers: vec![("content-type".into(), "text/event-stream".into())],
            body: Vec::new(),
        };
        let op = model::Op::End {
            id,
            events,
            end: model::End::Complete(abi::encode(&end)),
        };
        self.apply(&public(NODE), model::PROGRAM, &op).await;
    }

    async fn partial(&self, thread: u64) -> Option<Partial> {
        let Reply::Partial(partial) = self.ask(harness::PROGRAM, &Query::Partial { thread }).await
        else {
            panic!()
        };
        partial
    }

    async fn threads(&self, agent: u64) -> Vec<ThreadRow> {
        let asked = Query::Threads {
            agent,
            page: PageRequest::every(),
        };
        let Reply::Threads(page) = self.ask(harness::PROGRAM, &asked).await else {
            panic!()
        };
        page.items
    }

    async fn frames(&self, thread: u64) -> Vec<Body> {
        let asked = Query::Frames {
            thread,
            page: PageRequest::every(),
        };
        let Reply::Frames(page) = self.ask(harness::PROGRAM, &asked).await else {
            panic!()
        };
        page.items.into_iter().map(|frame| frame.body).collect()
    }

    async fn held(&self, thread: u64) -> Vec<Body> {
        let Reply::Held(held) = self.ask(harness::PROGRAM, &Query::Held { thread }).await else {
            panic!()
        };
        held
    }

    async fn results(&self, thread: u64) -> Vec<(String, String, bool)> {
        let mut bodies = self.frames(thread).await;
        bodies.extend(self.held(thread).await);
        let mut results = Vec::new();
        for body in bodies {
            match body {
                Body::Result {
                    call, text, failed, ..
                }
                | Body::Arrived {
                    call, text, failed, ..
                } => results.push((call, text, failed)),
                Body::Read { call, blob, .. } => {
                    results.push((call, self.read_text(&blob).await, false))
                }
                _ => {}
            }
        }
        results
    }
}

fn model_reply(content: Value, stop: &str) -> Vec<u8> {
    let body = json!({
        "model": "claude-test",
        "content": content,
        "stop_reason": stop,
        "usage": { "input_tokens": 1, "output_tokens": 1 },
    });
    abi::encode(&http::Response {
        status: 200,
        headers: Vec::new(),
        body: body.to_string().into_bytes(),
    })
}

// the pin the agent's file names: the provider whose route reaches its model
fn provided() -> harness::Pin {
    harness::Pin {
        service: None,
        provider: Some("anthropic".into()),
        ..harness::Pin::default()
    }
}

async fn configured(net: &mut Net, config: &harness::Config) -> Vec<files::Change> {
    vec![files::Change::Put {
        path: CONFIG.into(),
        exec: false,
        meta: Default::default(),
        content: net.chunks(config.write(&provided()).as_bytes()).await,
    }]
}

async fn kept(net: &mut Net, key: &[u8]) {
    let owner_only = access::Op::Set {
        program: files::PROGRAM.into(),
        key: CONFIG.into(),
        list: Some(files::Ownership::Owner),
    };
    net.apply(key, access::PROGRAM, &owner_only).await;
}

#[derive(Debug)]
struct Called {
    id: u64,
    delivery: model::Delivery,
    ask: model::Ask,
}

struct Scout {
    agent: u64,
    snapshot: BlobId,
    thread: ThreadRow,
    asked: Called,
}

#[derive(Clone, Copy)]
enum ScoutInput {
    Canonical,
    Bound,
    Private,
}

async fn mentioned(net: &mut Net) -> Scout {
    mentioned_in(net, ScoutInput::Canonical).await
}

async fn mentioned_in(net: &mut Net, input: ScoutInput) -> Scout {
    let serve = egress::Op::Serve {
        services: vec![RELAY.into()],
    };
    net.apply(&public(NODE), egress::PROGRAM, &serve).await;
    let create = identity::Op::Create {
        name: "Ada".into(),
        scheme: Scheme::Ed25519,
    };
    let ada: u64 = abi::decode(&net.apply(&public(ADA), identity::PROGRAM, &create).await).unwrap();
    let register = halo::Op::Register { owner: ada };
    net.apply(&public(NODE), halo::PROGRAM, &register).await;
    let claim = halo::Op::Claim { node: public(NODE) };
    net.apply(&public(ADA), halo::PROGRAM, &claim).await;
    let place = halo::Op::Place {
        node: public(NODE),
        program: model::PROGRAM.into(),
        code: BlobId::Sha256([9; 32]),
        grants: Vec::new(),
        folder: None,
        listen: Vec::new(),
    };
    net.apply(&public(ADA), halo::PROGRAM, &place).await;
    let provider = format!("{SERVICE}.{ada}");
    let add = model::Op::Add {
        node: public(NODE),
        provider: provider.clone(),
        name: "ada".into(),
        base: "https://api.anthropic.com".into(),
        kind: model::Kind::Key,
        sealed: b"sealed".to_vec(),
    };
    net.apply(&public(ADA), model::PROGRAM, &add).await;
    let ready = model::Op::Account {
        provider: provider.clone(),
        name: "ada".into(),
        state: model::State::Ready,
    };
    net.apply(&public(NODE), model::PROGRAM, &ready).await;
    let create = identity::Op::CreateAgent {
        name: "Scout".into(),
    };
    let agent: u64 =
        abi::decode(&net.apply(&public(ADA), identity::PROGRAM, &create).await).unwrap();
    let config = harness::Config {
        model: "claude-test".into(),
        max_tokens: 512,
        wait: None,
        thinking: None,
        server_tools: Vec::new(),
        listen: Vec::new(),
        compact_at: None,
        single_conversation: false,
        system: "Keep notes in /shared.".into(),
    };
    let commit = files::Op::Commit {
        base: None,
        message: "configure Scout".into(),
        changes: configured(net, &config).await,
    };
    let snapshot: BlobId =
        abi::decode(&net.apply(&public(ADA), files::PROGRAM, &commit).await).unwrap();
    kept(net, &public(ADA)).await;
    let script = identity::Op::SetScript {
        account: agent,
        script: Some(identity::Script {
            calls: harness::PROGRAM.into(),
            config: CONFIG.into(),
        }),
    };
    net.apply(&public(ADA), identity::PROGRAM, &script).await;
    let route = Op::SetRoute {
        provider: "anthropic".into(),
        services: vec![harness::RouteService {
            service: provider,
            wire: harness::Wire::AnthropicMessages,
        }],
    };
    net.apply(&public(ADA), harness::PROGRAM, &route).await;
    let general = chat::Op::CreateChannel {
        channel_id: "general".into(),
        name: "general".into(),
        post_policy: chat::PostPolicy::Open,
    };
    net.apply(&public(ADA), chat::PROGRAM, &chat::Op::Discuss)
        .await;
    net.apply(&public(ADA), chat::PROGRAM, &general).await;
    if matches!(input, ScoutInput::Bound) {
        let open = Op::OpenThread {
            agent,
            place: harness::Place::Channel {
                channel: "general".into(),
            },
        };
        net.apply(&public(ADA), harness::PROGRAM, &open).await;
    }
    let channel_id = if matches!(input, ScoutInput::Private) {
        let create = chat::Op::CreateDmChannel {
            counterpart: agent,
            name: "private".into(),
        };
        net.apply(&public(ADA), chat::PROGRAM, &create).await;
        chat::dm_channel_id(ada, agent)
    } else {
        "general".into()
    };
    let mention = conversations::Op::Post {
        at: conversations::Address::in_thread(chat::room(&channel_id), None),
        message_id: "m1".into(),
        blocks: conversations::parse_message(&format!("<@{agent}> note that the network is up")),
        in_timeline: false,
    };
    net.apply(&public(ADA), conversations::PROGRAM, &mention)
        .await;

    let [thread] = net.threads(agent).await.try_into().unwrap();
    let [models] = net.called().await.try_into().unwrap();
    assert_eq!(models.ask.head.target, "/v1/models/claude-test");
    let info = json!({ "type": "model", "id": "claude-test", "max_input_tokens": 200_000 });
    let window = abi::encode(&http::Response {
        status: 200,
        headers: Vec::new(),
        body: info.to_string().into_bytes(),
    });
    net.answer(models.id, window).await;
    let [asked] = net.called().await.try_into().unwrap();
    Scout {
        agent,
        snapshot,
        thread,
        asked,
    }
}

#[test]
fn an_agents_configuration_is_its_managers_to_change_whoever_takes_the_managers_name() {
    deterministic::Runner::default().start(|context| async move {
        let dir = tempfile::tempdir().unwrap();
        let mut net = Net::found_with(context, dir.path(), apps(), Vec::new(), MEMBER_CAP).await;
        let named = |name: &str| identity::Op::Create {
            name: name.into(),
            scheme: Scheme::Ed25519,
        };
        let ada: u64 = abi::decode(
            &net.apply(&public(ADA), identity::PROGRAM, &named("Ada"))
                .await,
        )
        .unwrap();
        let bo: u64 = abi::decode(
            &net.apply(&public(BO), identity::PROGRAM, &named("Bo"))
                .await,
        )
        .unwrap();
        let config = harness::Config {
            model: "claude-test".into(),
            max_tokens: 512,
            wait: None,
            thinking: None,
            server_tools: Vec::new(),
            listen: Vec::new(),
            compact_at: None,
            single_conversation: false,
            system: "Mine.".into(),
        };
        let commit = |base, changes| files::Op::Commit {
            base,
            message: "configure Scout".into(),
            changes,
        };
        let changes = configured(&mut net, &config).await;
        let first: BlobId = abi::decode(
            &net.apply(&public(ADA), files::PROGRAM, &commit(None, changes))
                .await,
        )
        .unwrap();
        kept(&mut net, &public(ADA)).await;
        let asked = access::Query::Writers {
            program: files::PROGRAM.into(),
            key: CONFIG.into(),
        };
        let access::Reply::Writers(writers) = net.ask(access::PROGRAM, &asked).await else {
            panic!()
        };
        assert_eq!(
            writers,
            access_contract::Writers::Listed {
                at: CONFIG.into(),
                owner: Some(files::Party::Account(ada)),
                list: files::Ownership::Owner,
            }
        );

        let rename = |account, name: &str| identity::Op::SetName {
            account,
            name: name.into(),
        };
        net.apply(&public(ADA), identity::PROGRAM, &rename(ada, "Ada L"))
            .await;
        net.apply(&public(BO), identity::PROGRAM, &rename(bo, "Ada"))
            .await;
        let theirs = net.chunks(b"theirs").await;
        let theirs = commit(
            Some(first),
            vec![files::Change::Put {
                path: CONFIG.into(),
                exec: false,
                meta: Default::default(),
                content: theirs,
            }],
        );
        assert_eq!(
            net.refuse(&public(BO), files::PROGRAM, &theirs).await,
            reason::UNAUTHORIZED
        );
        let changes = configured(&mut net, &config).await;
        net.apply(&public(ADA), files::PROGRAM, &commit(Some(first), changes))
            .await;
    });
}

#[test]
fn a_mentioned_agent_answers_through_elected_nodes_and_writes_as_itself() {
    deterministic::Runner::default().start(|context| async move {
        let dir = tempfile::tempdir().unwrap();
        let mut net = Net::found_with(context, dir.path(), apps(), Vec::new(), MEMBER_CAP).await;
        let attribution::Reply::Registered(registered) = net
            .ask(attribution::PROGRAM, &attribution::Query::Registered)
            .await
        else {
            panic!()
        };
        assert_eq!(
            registered,
            [harness::PROGRAM.to_owned()],
            "founding ran harness's init, which registered it with attribution"
        );
        let Scout {
            agent,
            snapshot,
            thread,
            asked,
        } = mentioned(&mut net).await;
        let sent = net.joined(&asked).await;
        assert_eq!(sent["max_tokens"], 512);
        let text = sent["messages"][0]["content"][0]["text"].as_str().unwrap();
        assert!(
            text.contains("mentioned you in chat channel general"),
            "{text}"
        );
        assert!(text.ends_with("note that the network is up"), "{text}");
        assert_eq!(sent["system"][0]["text"], "Keep notes in /shared.");
        assert!(
            sent["system"][1]["text"]
                .as_str()
                .unwrap()
                .starts_with("ducktape resource manual\n- Account: Scout, account ")
        );

        let write = json!([{
            "type": "tool_use",
            "id": "toolu_1",
            "name": "files_write",
            "input": { "path": "/shared/status.md", "content": "up" },
        }]);
        net.answer(asked.id, model_reply(write, "tool_use")).await;
        let frames = net.frames(thread.id).await;
        let [Body::Post { .. }, Body::Turn { config, .. }, Body::Receipt { call, .. }] =
            frames.as_slice()
        else {
            panic!("the write is called after its turn: {frames:?}");
        };
        let held = net.held(thread.id).await;
        let [
            Body::Arrived {
                call: arrived,
                tool,
                text: result,
                failed: false,
                ..
            },
        ] = held.as_slice()
        else {
            panic!("the write's result waits for the follow-up turn: {held:?}");
        };
        assert_eq!(*config, snapshot);
        assert_eq!(call, "toolu_1");
        assert_eq!(arrived, call);
        assert_eq!(tool, "files_write");
        assert!(net.assigned(RELAY).await.is_empty());
        let [next] = net.called().await.try_into().unwrap();
        assert_eq!(net.parked(), 1, "the thread waits for its model reply");
        let rows = net
            .host
            .view(Layer::Confirmed)
            .scan(PARKED, &Scan::prefix(b"prepare/"))
            .unwrap();
        assert!(rows.is_empty(), "the write needs no native preparation");
        let asked = files::Query::Read {
            path: "/shared/status.md".into(),
            at: None,
            offset: 0,
            len: 16,
        };
        let files::Reply::Contents(contents) = net.ask(files::PROGRAM, &asked).await else {
            panic!()
        };
        assert_eq!(contents.bytes, b"up");
        let files::Reply::Head(Some(head)) = net.ask(files::PROGRAM, &files::Query::Head).await
        else {
            panic!()
        };
        assert_eq!(
            head.author,
            program::Principal::Account(agent),
            "the agent is the writer"
        );

        let [asking] = net.called().await.try_into().unwrap();
        assert_eq!(asking.id, next.id, "the write has one follow-up ask");
        let results = net.results(thread.id).await;
        assert!(
            matches!(&results[..], [(call, _, false)] if call == "toolu_1"),
            "{results:?}"
        );
        let messages = net.joined(&next).await["messages"]
            .as_array()
            .unwrap()
            .clone();
        assert_eq!(messages.len(), 3);
        let answered = &messages[2]["content"][0];
        assert_eq!(
            (&answered["type"], &answered["tool_use_id"]),
            (&json!("tool_result"), &json!("toolu_1"))
        );
        assert_eq!(
            answered["content"],
            json!(Body::receipt("toolu_1")),
            "the follow-up ask went out while the write awaited, so it carries the receipt"
        );
        assert_eq!(messages[2]["content"].as_array().unwrap().len(), 1);
        assert_eq!(
            next.delivery,
            egress::Delivery::Batches {
                deliver: harness::streamed_batch_as(thread.id)
            }
        );
        let start = json!({
            "type": "message_start",
            "message": {
                "model": "claude-test",
                "content": [],
                "usage": { "input_tokens": 1, "output_tokens": 1 },
            },
        });
        let block = json!({
            "type": "content_block_start",
            "index": 0,
            "content_block": { "type": "text", "text": "" },
        });
        let delta = |text: &str| {
            json!({
                "type": "content_block_delta",
                "index": 0,
                "delta": { "type": "text_delta", "text": text },
            })
        };
        let events = [
            start,
            block,
            delta("Not"),
            delta("ed."),
            json!({ "type": "content_block_stop", "index": 0 }),
            json!({
                "type": "message_delta",
                "delta": { "stop_reason": "end_turn" },
                "usage": { "output_tokens": 2 },
            }),
            json!({ "type": "message_stop" }),
        ];
        net.stream(next.id, &events, 0..3).await;
        let growing = net.partial(thread.id).await.unwrap();
        assert_eq!(
            (growing.said, growing.flow),
            (vec![Said::Text("Not".into())], Flow::Open)
        );
        net.stream(next.id, &events, 3..events.len()).await;
        assert_eq!(net.parked(), 1, "the loop waits until the stream ends");
        net.end_stream(next.id, events.len() as u64).await;
        let partial = net.partial(thread.id).await;
        assert!(
            partial
                .as_ref()
                .is_none_or(|partial| partial.said.is_empty()),
            "the finished reply leaves the partial: {partial:?}"
        );
        let frames = net.frames(thread.id).await;
        let Some(Body::Turn { said, usage, .. }) = frames
            .iter()
            .rev()
            .find(|body| matches!(body, Body::Turn { .. }))
        else {
            panic!("the streamed reply is the thread's last turn: {frames:?}");
        };
        assert_eq!(said, &[Said::Text("Noted.".into())]);
        assert_eq!((usage.input, usage.output), (1, 2));

        assert!(
            net.held(thread.id).await.is_empty(),
            "the turn's end lets the write's result in"
        );
        let delivered = net.frames(thread.id).await;
        assert!(
            delivered.iter().any(
                |body| matches!(body, Body::Arrived { call, text, .. } if call == "toolu_1" && text == result)
            ),
            "{delivered:?}"
        );
        let snapshot: Value = serde_json::from_str(result).unwrap();
        let snapshot = snapshot["snapshot"].as_str().unwrap().to_owned();
        let [last] = net.called().await.try_into().unwrap();
        let told = net.joined(&last).await["messages"].to_string();
        assert!(told.contains(&snapshot), "the next turn reads the write's result: {told}");
        let done = json!([{ "type": "text", "text": "Done." }]);
        net.answer(last.id, model_reply(done, "end_turn")).await;
        assert!(net.held(thread.id).await.is_empty());
        assert_eq!(net.partial(thread.id).await, None);
        assert!(net.called().await.is_empty());
        assert_eq!(net.parked(), 0, "the loop finished");
    });
}

#[test]
fn an_agent_queries_and_calls_a_program_through_the_schema_its_code_carries() {
    deterministic::Runner::default().start(|context| async move {
        let dir = tempfile::tempdir().unwrap();
        let mut net =
            Net::found_with(context, dir.path(), schemed_apps(), Vec::new(), MEMBER_CAP).await;
        let Scout {
            agent,
            thread,
            asked,
            ..
        } = mentioned(&mut net).await;
        let post = json!({ "post": {
            "at": { "resource": { "program": "chat", "kind": "room", "id": "general" }, "anchor": [] },
            "message_id": "net-1",
            "blocks": [{ "paragraph": [{ "text": "hello", "marks": [] }] }],
            "in_timeline": false,
        } });
        let calls = json!([
            { "type": "tool_use", "id": "toolu_s", "name": "network_schema", "input": { "program": conversations::PROGRAM, "whole": true } },
            { "type": "tool_use", "id": "toolu_q", "name": "network_query", "input": { "program": "chat", "query": { "channel": { "channel_id": "general" } } } },
            { "type": "tool_use", "id": "toolu_c", "name": "network_call", "input": { "program": conversations::PROGRAM, "op": post } },
            { "type": "tool_use", "id": "toolu_f", "name": "network_schema", "input": { "program": "files" } },
        ]);
        net.answer(asked.id, model_reply(calls, "tool_use")).await;
        for relay in net.assigned(RELAY).await {
            net.relay_answer(relay.id, Vec::new()).await;
        }
        net.answer_reads().await;
        let results = net.results(thread.id).await;
        let result = |id: &str| {
            results
                .iter()
                .find(|(call, _, _)| call == id)
                .map(|(_, text, failed)| (text.clone(), *failed))
                .unwrap_or_else(|| panic!("{id} has a result: {results:?}"))
        };
        let (shape, failed) = result("toolu_s");
        assert!(!failed, "{shape}");
        let shape: Value = serde_json::from_str(&shape).unwrap();
        assert_eq!(shape["types"]["Op"]["enum"]["post"]["struct"]["in_timeline"], json!("bool"));
        let (channel, failed) = result("toolu_q");
        assert!(!failed, "{channel}");
        let channel: Value = serde_json::from_str(&channel).unwrap();
        assert_eq!(channel["reply"]["channel"]["channel"]["name"], "general");
        let (posted, failed) = result("toolu_c");
        assert!(!failed, "{posted}");
        let asked = conversations::Query::MessageById {
            message_id: "net-1".into(),
        };
        let conversations::Reply::Message(Some(row)) = net.ask(conversations::PROGRAM, &asked).await else {
            panic!("the agent's post landed")
        };
        assert_eq!(row.author, program::Principal::Account(agent));
        assert_eq!(row.text, "hello");
        let (unschemed, failed) = result("toolu_f");
        assert!(failed && unschemed.starts_with(reason::UNSUPPORTED), "{unschemed}");
    });
}

#[test]
fn a_mentioned_agent_commits_files_to_forge_as_itself() {
    deterministic::Runner::default().start(|context| async move {
        let dir = tempfile::tempdir().unwrap();
        let mut net =
            Net::found_with(context, dir.path(), with_forge(), Vec::new(), MEMBER_CAP).await;
        let Scout {
            agent,
            thread,
            asked,
            ..
        } = mentioned(&mut net).await;
        let tool = files::Op::Commit {
            base: None,
            message: "the forge_commit tool".into(),
            changes: vec![files::Change::Put {
                path: "/shared/tools/forge_commit.toml".into(),
                exec: false,
                meta: Default::default(),
                content: net.chunks(FORGE_COMMIT.as_bytes()).await,
            }],
        };
        net.apply(&public(ADA), files::PROGRAM, &tool).await;
        let commit = json!([{
            "type": "tool_use",
            "id": "toolu_1",
            "name": "forge_commit",
            "input": {
                "repo": "notes",
                "files": [{ "path": "status.md", "content": "up\n" }],
                "message": "Status",
            },
        }]);
        net.answer(asked.id, model_reply(commit, "tool_use")).await;
        net.tick().await;
        assert!(
            net.assigned(RELAY).await.is_empty(),
            "forge commits on chain"
        );
        net.answer_reads().await;
        let results = net.results(thread.id).await;
        let [(call, text, failed)] = &results[..] else {
            let frames = net.frames(thread.id).await;
            panic!("the call has one result: {results:?} in {frames:?}");
        };
        assert_eq!(call, "toolu_1");
        assert!(!failed, "{text}");

        let repo = forge::Query::Repo {
            repo: "notes".into(),
        };
        let forge::Reply::Repo { repo, .. } = net.ask(forge::PROGRAM, &repo).await else {
            panic!()
        };
        assert_eq!(
            repo.repo.owner,
            program::Principal::Account(agent),
            "the agent owns the repository its commit created"
        );
        let log = forge::Query::Log {
            repo: "notes".into(),
            from: forge::Revision::Ref(b"refs/heads/main".to_vec()),
            exclude: None,
            page: forge::PageRequest::first(4),
        };
        let forge::Reply::Log { page, .. } = net.ask(forge::PROGRAM, &log).await else {
            panic!()
        };
        let [commit] = page.items.try_into().unwrap();
        assert_eq!(
            (commit.author.name.as_slice(), commit.message.as_slice()),
            (b"Scout".as_slice(), b"Status\n".as_slice())
        );
        let tree = forge::Query::Tree {
            repo: "notes".into(),
            at: commit.oid,
            path: Vec::new(),
            page: forge::PageRequest::first(4),
        };
        let forge::Reply::Tree { page, .. } = net.ask(forge::PROGRAM, &tree).await else {
            panic!()
        };
        let [entry] = page.items.try_into().unwrap();
        assert_eq!(entry.name, b"status.md");
        let blob = forge::Query::Blob {
            repo: "notes".into(),
            oid: entry.oid,
            range: None,
        };
        let forge::Reply::Blob { blob, .. } = net.ask(forge::PROGRAM, &blob).await else {
            panic!()
        };
        assert_eq!(blob.bytes, b"up\n");
    });
}

async fn activity(net: &Net, channel: &str) -> Vec<harness::Activity> {
    let asked = Query::Activity {
        channel: channel.into(),
        page: PageRequest::default(),
        tool_limit: None,
    };
    let Reply::Activity(page) = net.ask(harness::PROGRAM, &asked).await else {
        panic!()
    };
    page.items
}

async fn message(net: &Net, message_id: &str) -> Option<conversations::MsgRow> {
    let asked = conversations::Query::MessageById {
        message_id: message_id.into(),
    };
    let conversations::Reply::Message(row) = net.ask(conversations::PROGRAM, &asked).await else {
        panic!()
    };
    row
}

#[test]
fn a_streamed_post_forms_in_the_draft_lands_whole_and_a_mention_in_it_is_heard_once() {
    streamed_post(ScoutInput::Bound);
}

#[test]
fn a_private_streamed_post_stays_out_of_activity_lands_whole_and_its_mention_is_heard_once() {
    streamed_post(ScoutInput::Private);
}

#[test]
fn a_canonical_streamed_post_forms_in_the_draft_lands_whole_and_is_heard_once() {
    streamed_post(ScoutInput::Canonical);
}

fn streamed_post(input: ScoutInput) {
    deterministic::Runner::default().start(move |context| async move {
        let dir = tempfile::tempdir().unwrap();
        let mut net = Net::found_with(context, dir.path(), apps(), Vec::new(), MEMBER_CAP).await;
        let Scout {
            agent,
            thread,
            asked,
            ..
        } = mentioned_in(&mut net, input).await;
        let create = identity::Op::CreateAgent {
            name: "Echo".into(),
        };
        let echo: u64 =
            abi::decode(&net.apply(&public(ADA), identity::PROGRAM, &create).await).unwrap();
        let script = identity::Op::SetScript {
            account: echo,
            script: Some(identity::Script {
                calls: harness::PROGRAM.into(),
                config: CONFIG.into(),
            }),
        };
        net.apply(&public(ADA), identity::PROGRAM, &script).await;

        let piece = |json: String| {
            json!({
                "type": "content_block_delta",
                "index": 0,
                "delta": { "type": "input_json_delta", "partial_json": json },
            })
        };
        let events = [
            json!({
                "type": "message_start",
                "message": {
                    "model": "claude-test",
                    "content": [],
                    "usage": { "input_tokens": 1, "output_tokens": 1 },
                },
            }),
            json!({
                "type": "content_block_start",
                "index": 0,
                "content_block": { "type": "tool_use", "id": "toolu_p", "name": "chat_post", "input": {} },
            }),
            piece(format!(r#"{{"channel":"general","text":"<@{echo}> pl"#)),
            piece(r#"ease check"}"#.into()),
            json!({ "type": "content_block_stop", "index": 0 }),
            json!({
                "type": "message_delta",
                "delta": { "stop_reason": "tool_use" },
                "usage": { "output_tokens": 2 },
            }),
            json!({ "type": "message_stop" }),
        ];
        let id = format!("harness-{}-toolu_p", thread.id);
        net.stream(asked.id, &events, 0..3).await;
        assert_eq!(message(&net, &id).await, None, "nothing posts while it forms");
        let drafts = activity(&net, "general").await;
        if !matches!(input, ScoutInput::Private) {
            let [draft] = &drafts[..] else {
                panic!("the conversation's public answer in the room");
            };
            assert_eq!(draft.conversation, thread.id);
            assert_eq!(draft.agent, agent);
            assert_eq!(draft.state, harness::ActivityState::Answering);
            assert!(draft.text.contains(&format!("<@{echo}> pl")), "{draft:?}");
        } else {
            assert!(drafts.is_empty(), "unbound conversation leaked: {drafts:?}");
        }
        assert!(net.threads(echo).await.is_empty(), "a post still forming wakes no one");

        net.stream(asked.id, &events, 3..5).await;
        net.stream(asked.id, &events, 5..events.len()).await;
        net.end_stream(asked.id, events.len() as u64).await;
        net.tick().await;
        assert!(net.assigned(RELAY).await.is_empty(), "chat posts on chain");
        let whole = message(&net, &id).await.expect("the post lands once its call runs");
        assert_eq!(whole.author, program::Principal::Account(agent));
        assert_eq!(
            whole.blocks,
            conversations::parse_message(&format!("<@{echo}> please check"))
        );
        let frames = net.frames(thread.id).await;
        let [.., Body::Turn { .. }, Body::Result { call, .. }] = &frames[..] else {
            panic!("the turn, then its result in place: {frames:?}");
        };
        assert_eq!(call, "toolu_p");
        let results = net.results(thread.id).await;
        assert!(
            matches!(&results[..], [(call, _, false)] if call == "toolu_p"),
            "{results:?}"
        );

        if matches!(input, ScoutInput::Private) {
            assert!(activity(&net, "general").await.is_empty());
        }

        let [heard] = net.threads(echo).await.try_into().unwrap();
        let posts: Vec<String> = net
            .frames(heard.id)
            .await
            .into_iter()
            .filter_map(|body| match body {
                Body::Post { text, .. } => Some(text),
                _ => None,
            })
            .collect();
        let [post] = &posts[..] else {
            panic!("heard once: {posts:?}");
        };
        assert!(post.ends_with("please check"), "{post}");
    });
}
