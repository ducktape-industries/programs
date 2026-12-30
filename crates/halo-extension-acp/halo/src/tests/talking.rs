use model_wire::{Class, Message, Request, Thinking, Tool, UserBlock};
use serde_json::{Value, json};

use super::told;
use crate::talk::{Asked, Over, SIDE_BY_SIDE, Step, Talk};

const SESSION: &str = "4e8c1aa3-4755-439c-90fb-beaef00ff18f";

fn request() -> Request {
    let text = "Which bed is dry?".to_owned();
    let tool = |name: &str, takes: &str| Tool {
        name: name.into(),
        description: String::new(),
        schema: json!({ "type": "object", "properties": { (takes): { "type": "string" } } }),
    };
    Request {
        model: "default".into(),
        max_tokens: 1000,
        system: vec!["You tend the garden.".into(), "Answer shortly.".into()],
        tools: vec![tool("post", "text"), tool("files_read", "path")],
        messages: vec![Message::User {
            blocks: vec![UserBlock::Text { text }],
        }],
        cache_key: Some("room/garden".into()),
        ..Request::default()
    }
}

fn rules() -> String {
    format!("You tend the garden.\n\nAnswer shortly.\n\n{SIDE_BY_SIDE}")
}

fn asked(request: Request, session: Option<&str>, questions_allowed: bool) -> Talk {
    Talk::of(Asked {
        request,
        folder: "/home/ada/garden".into(),
        session: session.map(str::to_owned),
        questions_allowed,
    })
}

/// What Antigravity 1.6.4 says of itself.
fn antigravity() -> Value {
    json!({
        "protocolVersion": 1,
        "agentCapabilities": {
            "loadSession": true,
            "promptCapabilities": { "image": true, "audio": true, "embeddedContext": true },
            "sessionCapabilities": { "resume": {}, "close": {}, "load": {}, "list": {} },
            "_meta": {
                "antigravity": { "tier": true, "systemPrompt": { "append": true } },
            },
        },
        "agentInfo": { "name": "Antigravity ACP Server", "version": "1.6.4" },
    })
}

fn opened() -> Value {
    let modes = json!([{ "id": "default" }, { "id": "accept-edits" }, { "id": "plan" }]);
    let models = json!([{ "value": "gemini-4-neon" }, { "value": "gemini-4-carbon" }]);
    let levels = json!([{ "value": "low" }, { "value": "medium" }, { "value": "high" }, { "value": "xhigh" }]);
    json!({
        "sessionId": SESSION,
        "modes": { "currentModeId": "default", "availableModes": modes },
        "configOptions": [
            { "id": "model", "category": "model", "currentValue": "gemini-4-neon", "options": models },
            { "id": "thought_level", "category": "thought_level", "options": levels },
        ],
    })
}

fn written(steps: &[Step]) -> &Value {
    match steps {
        [Step::Write(line)] => line,
        other => panic!("one line is written, not {other:?}"),
    }
}

fn answers(talk: &mut Talk, asked: &Value, result: Value) -> Vec<Step> {
    let answer = json!({ "jsonrpc": "2.0", "id": asked["id"], "result": result });
    talk.heard(&answer.to_string())
}

fn refuses(talk: &mut Talk, asked: &Value, code: i64, message: &str) -> Vec<Step> {
    let error = json!({ "code": code, "message": message });
    let answer = json!({ "jsonrpc": "2.0", "id": asked["id"], "error": error });
    talk.heard(&answer.to_string())
}

/// The line that opens the session, once the agent said what it can.
fn opens(talk: &mut Talk, agent: Value) -> Value {
    let first = talk.begins();
    assert_eq!(written(&first)["method"], "initialize");
    written(&answers(talk, written(&first), agent)).clone()
}

/// Answers each thing the session is set to, and says what they were and what comes after them.
fn sets(talk: &mut Talk, opens: &Value, opened: Value) -> (Vec<Value>, Vec<Step>) {
    let mut steps = answers(talk, opens, opened);
    let mut set = Vec::new();
    while let [Step::Write(line)] = steps.as_slice() {
        let line = line.clone();
        set.push(json!([line["method"], line["params"]]));
        steps = answers(talk, &line, json!({}));
    }
    (set, steps)
}

/// A talk told its messages, and the line that told them.
fn prompted(questions_allowed: bool) -> (Talk, Value) {
    let mut talk = asked(request(), None, questions_allowed);
    let new = opens(&mut talk, antigravity());
    let (_, mut steps) = sets(&mut talk, &new, opened());
    let Some(Step::Write(prompt)) = steps.pop() else {
        panic!("it is told the messages");
    };
    (talk, prompt)
}

fn update(update: Value) -> String {
    let params = json!({ "sessionId": SESSION, "update": update });
    json!({ "jsonrpc": "2.0", "method": "session/update", "params": params }).to_string()
}

fn said(talk: &mut Talk) -> Vec<String> {
    told(&talk.answer.unsaid(usize::MAX))
}

#[test]
fn a_new_session_has_the_agents_rules_and_the_networks_tools_before_it_is_told_anything() {
    let mut talk = asked(request(), None, false);
    let new = opens(&mut talk, antigravity());
    assert_eq!(new["method"], "session/new");
    let server = json!({ "name": "ducktape", "command": "ducktape", "args": ["relay"], "env": [] });
    let params = json!({
        "cwd": "/home/ada/garden",
        "mcpServers": [server],
        "_meta": {
            "antigravity": {
                "systemPrompt": { "append": rules() },
            },
        },
    });
    assert_eq!(new["params"], params);
    let (set, steps) = sets(&mut talk, &new, opened());
    let mode = json!({ "sessionId": SESSION, "modeId": "default" });
    assert_eq!(set, [json!(["session/set_mode", mode])]);
    let [Step::Begins { session }, Step::Write(prompt)] = steps.as_slice() else {
        panic!("the turn begins before it is told the messages: {steps:?}");
    };
    assert_eq!(session, SESSION);
    let words = json!([{ "type": "text", "text": "Which bed is dry?" }]);
    let params = json!({ "sessionId": SESSION, "prompt": words });
    assert_eq!(prompt["method"], "session/prompt");
    assert_eq!(prompt["params"], params);
}

#[test]
fn an_agent_that_takes_no_words_for_its_prompt_is_told_the_rules_once_at_the_top() {
    let agent = json!({ "protocolVersion": 1, "agentCapabilities": { "loadSession": true } });
    let told = |session: Option<&str>| {
        let mut talk = asked(request(), session, false);
        let opening = opens(&mut talk, agent.clone());
        assert_eq!(opening["params"].get("_meta"), None);
        let (set, steps) = sets(&mut talk, &opening, json!({ "sessionId": SESSION }));
        assert_eq!(set, Vec::<Value>::new());
        let Some(Step::Write(prompt)) = steps.last() else {
            panic!("it is told the messages");
        };
        let blocks = prompt["params"]["prompt"].as_array().unwrap().iter();
        let texts = blocks.map(|block| block["text"].as_str().unwrap().to_owned());
        texts.collect::<Vec<String>>()
    };
    let rules_apart = format!("{}\n\n", rules());
    assert_eq!(told(None), [rules_apart.as_str(), "Which bed is dry?"]);
    assert_eq!(told(Some(SESSION)), ["Which bed is dry?"]);
}

#[test]
fn the_model_and_the_thinking_its_settings_name_are_set_where_the_agent_offers_them() {
    let chosen = |model: &str, thinking: Thinking| {
        let request = Request {
            model: model.into(),
            thinking: Some(thinking),
            ..request()
        };
        let mut talk = asked(request, None, false);
        let new = opens(&mut talk, antigravity());
        sets(&mut talk, &new, opened())
    };
    let (set, _) = chosen("gemini-4-carbon", Thinking::Max);
    let set: Vec<&Value> = set.iter().skip(1).map(|set| &set[1]["value"]).collect();
    assert_eq!(set, ["gemini-4-carbon", "xhigh"]);
    let (_, steps) = chosen("gemini-9", Thinking::Low);
    let [Step::Over(Over::Failed(failure))] = steps.as_slice() else {
        panic!("a model it doesn't offer is refused: {steps:?}");
    };
    assert_eq!(failure.class, Class::Provider);
    assert!(
        failure
            .message
            .contains("gemini-4-neon, gemini-4-carbon, and default")
    );
}

#[test]
fn a_talk_goes_on_in_its_session_and_what_was_said_in_it_before_is_no_part_of_the_answer() {
    let mut talk = asked(request(), Some(SESSION), false);
    let resume = opens(&mut talk, antigravity());
    assert_eq!(resume["method"], "session/resume");
    assert_eq!(resume["params"]["sessionId"], SESSION);
    let unread = "Failed to read session; retry, or load it with session/load";
    let load = refuses(&mut talk, &resume, -32603, unread);
    let load = written(&load).clone();
    assert_eq!(load["method"], "session/load");
    let old = json!({ "type": "text", "text": "said long ago" });
    let old = json!({ "sessionUpdate": "agent_message_chunk", "content": old });
    assert_eq!(talk.heard(&update(old)), []);
    assert_eq!(said(&mut talk), Vec::<String>::new());
    let gone = refuses(&mut talk, &load, -32002, "Session not found");
    assert_eq!(gone, [Step::Over(Over::Gone)]);
}

#[test]
fn a_session_that_only_cannot_be_opened_now_is_kept_and_so_is_one_whose_sign_in_ran_out() {
    for code in [-32000, -32603] {
        let mut talk = asked(request(), Some(SESSION), false);
        let resume = opens(&mut talk, antigravity());
        let mut steps = refuses(&mut talk, &resume, code, "not now");
        if let [Step::Write(load)] = steps.as_slice() {
            let load = load.clone();
            steps = refuses(&mut talk, &load, code, "not now");
        }
        let [Step::Over(Over::Failed(failure))] = steps.as_slice() else {
            panic!("the session is not given up: {steps:?}");
        };
        let asks_to_sign_in = failure.message.contains("sign in there again");
        assert_eq!(asks_to_sign_in, code == -32000);
    }
    let agent = json!({ "protocolVersion": 1, "agentCapabilities": {} });
    let mut talk = asked(request(), Some(SESSION), false);
    let first = talk.begins();
    let keeps_none = answers(&mut talk, written(&first), agent);
    assert_eq!(keeps_none, [Step::Over(Over::Gone)]);
}

#[test]
fn what_it_says_thinks_and_does_is_the_answer_and_its_end_counts_what_was_used() {
    let (mut talk, prompt) = prompted(false);
    let title = "File ../garden/beds.md";
    let input = json!({ "Path": "/home/ada/garden/beds.md" });
    let step = |kind: &str, status: &str| {
        json!({
            "sessionUpdate": kind, "toolCallId": "call_21", "name": "read_file", "kind": "read",
            "title": title, "status": status, "rawInput": input, "rawOutput": "bed 3: dry",
        })
    };
    let chunk = |kind: &str, text: &str| json!({ "sessionUpdate": kind, "content": { "type": "text", "text": text } });
    for says in [
        json!({ "sessionUpdate": "session_info_update", "title": "Beds" }),
        chunk("agent_thought_chunk", "I read the list."),
        step("tool_call", "in_progress"),
        step("tool_call_update", "completed"),
        chunk("agent_message_chunk", "Bed 3 "),
        chunk("agent_message_chunk", "is dry."),
        json!({ "sessionUpdate": "usage_update", "used": 12202, "size": 1048576 }),
    ] {
        assert_eq!(talk.heard(&update(says)), []);
    }
    assert_eq!(talk.heard("[log] a line that is no JSON"), []);
    let usage = json!({
        "inputTokens": 16660, "outputTokens": 341, "cachedReadTokens": 20030,
        "cachedWriteTokens": 0, "thoughtTokens": 206, "totalTokens": 37031,
    });
    let ended = json!({ "stopReason": "end_turn", "usage": usage });
    let steps = answers(&mut talk, &prompt, ended);
    assert_eq!(steps, [Step::Over(Over::Said)]);
    let events = talk.answer.unsaid(usize::MAX);
    let Some(model_wire::Event::Over(over)) = events.last() else {
        panic!("the last event ends the turn");
    };
    let used = (over.usage.input, over.usage.output, over.usage.cache_read);
    assert_eq!(used, (16660, 341, 20030));
    let context = model_wire::Filled {
        tokens: 12202,
        window: Some(1048576),
    };
    assert_eq!(
        over.context,
        Some(context),
        "what the turn used is another number"
    );
    assert_eq!(
        told(&events),
        [
            "thoughts: I read the list.",
            r#"step read: {"title":"File ../garden/beds.md"}"#,
            r#"done: {"status":"completed","tool_use_id":"call_21","type":"step_result"}"#,
            "words: Bed 3 is dry.",
            "over: EndTurn",
        ]
    );
}

/// The lines Claude Code's adapter 0.120.1 writes of a command.
#[test]
fn a_step_begun_before_its_input_is_written_shows_what_it_does() {
    let begun = |id: &str| {
        json!({
            "toolCallId": id, "sessionUpdate": "tool_call", "name": "Bash", "rawInput": {},
            "status": "pending", "title": "Terminal", "kind": "execute", "content": [],
        })
    };
    let (mut talk, prompt) = prompted(false);
    for says in [
        begun("toolu_1"),
        json!({
            "toolCallId": "toolu_1", "sessionUpdate": "tool_call_update",
            "rawInput": { "command": "ls beds", "description": "look round" }, "title": "ls beds",
        }),
        json!({ "toolCallId": "toolu_1", "sessionUpdate": "tool_call_update", "status": "completed" }),
        begun("toolu_2"),
        json!({ "toolCallId": "toolu_2", "sessionUpdate": "tool_call_update", "status": "failed" }),
        begun("toolu_3"),
    ] {
        assert_eq!(talk.heard(&update(says)), []);
    }
    let ended = json!({ "stopReason": "end_turn" });
    answers(&mut talk, &prompt, ended);
    let done = |id: &str, status: &str| {
        format!(r#"done: {{"status":"{status}","tool_use_id":"{id}","type":"step_result"}}"#)
    };
    assert_eq!(
        told(&talk.answer.unsaid(usize::MAX)),
        [
            r#"step execute: {"title":"ls beds"}"#.to_owned(),
            done("toolu_1", "completed"),
            r#"step execute: {"title":"Terminal"}"#.to_owned(),
            done("toolu_2", "failed"),
            r#"step execute: {"title":"Terminal"}"#.to_owned(),
            done("toolu_3", "failed"),
            "over: EndTurn".to_owned(),
        ]
    );
}

fn permission(id: &str, tool: Value) -> String {
    let options = json!([
        { "optionId": "allow", "name": "Allow", "kind": "allow_once" },
        { "optionId": "allow_always", "name": "Always allow", "kind": "allow_always" },
        { "optionId": "deny", "name": "Deny", "kind": "reject_once" },
    ]);
    let params = json!({ "sessionId": SESSION, "toolCall": tool, "options": options });
    let method = "session/request_permission";
    json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }).to_string()
}

fn command(line: &str) -> Value {
    let input = json!({ "CommandLine": line, "WaitMsBeforeAsync": 5000 });
    json!({
        "toolCallId": "call_59", "name": "run_command", "kind": "execute", "title": line,
        "status": "pending", "rawInput": input,
    })
}

fn chosen(steps: &[Step]) -> Value {
    written(steps)["result"]["outcome"].clone()
}

#[test]
fn a_question_waits_for_a_person_and_each_is_answered_for_itself() {
    let (mut talk, _) = prompted(false);
    assert_eq!(talk.heard(&permission("1", command("rm beds.md"))), []);
    assert_eq!(talk.heard(&permission("2", command("ls -la"))), []);
    let question = talk.question().unwrap();
    assert_eq!(question.title, "rm beds.md");
    assert_eq!(
        question.shows,
        "CommandLine: rm beds.md\nWaitMsBeforeAsync: 5000"
    );
    let kept = serde_json::to_vec(&talk).unwrap();
    let mut talk: Talk = serde_json::from_slice(&kept).unwrap();
    let no = talk.person_says(false);
    assert_eq!(written(&no)["id"], "1");
    assert_eq!(
        chosen(&no),
        json!({ "outcome": "selected", "optionId": "deny" })
    );
    assert_eq!(talk.question().unwrap().title, "ls -la");
    let yes = talk.person_says(true);
    assert_eq!(written(&yes)["id"], "2");
    assert_eq!(
        chosen(&yes),
        json!({ "outcome": "selected", "optionId": "allow" })
    );
    assert_eq!(talk.question(), None);
}

#[test]
fn what_is_kept_while_a_person_is_asked_holds_no_sign_in() {
    let (mut talk, _) = prompted(false);
    let [said_last, in_a_title] =
        ["1a2b3c4d5e6f7a8b9c0d", "9f8e7d6c5b4a3f2e1d0c"].map(|end| format!("sk-ant-{end}"));
    for says in [
        json!({
            "sessionUpdate": "agent_message_chunk",
            "content": { "type": "text", "text": format!("The key is {said_last}") },
        }),
        json!({
            "toolCallId": "toolu_1", "sessionUpdate": "tool_call", "name": "Bash", "rawInput": {},
            "status": "pending", "title": format!("echo {in_a_title}"), "kind": "execute",
        }),
    ] {
        assert_eq!(talk.heard(&update(says)), []);
    }
    assert_eq!(talk.heard(&permission("1", command("ls beds"))), []);
    talk.answer.close();
    let said = told(&talk.answer.unsaid(usize::MAX));
    assert_eq!(said, ["words: The key is (a sign-in, taken out)"]);
    let kept = serde_json::to_string(&talk).unwrap();
    assert!(kept.contains("echo (a sign-in, taken out)"), "{kept}");
    for sign_in in [said_last, in_a_title] {
        assert!(!kept.contains(&sign_in), "{kept}");
    }
}

#[test]
fn an_agent_whose_questions_are_allowed_is_answered_at_once_and_never_for_good() {
    let (mut talk, _) = prompted(true);
    let yes = talk.heard(&permission("1", command("rm beds.md")));
    assert_eq!(
        chosen(&yes),
        json!({ "outcome": "selected", "optionId": "allow" })
    );
    assert_eq!(talk.question(), None);
}

#[test]
fn a_call_of_the_networks_own_tools_asks_nobody_and_shows_as_the_call_alone() {
    let (mut talk, _) = prompted(false);
    let of = |input: Value| {
        json!({
            "sessionUpdate": "tool_call", "toolCallId": "call_7", "name": "call_mcp_tool",
            "kind": "execute", "title": "MCP Tool post", "status": "pending", "rawInput": input,
        })
    };
    let arguments = json!({ "text": "Bed 3 is dry." });
    let ours = of(json!({ "ServerName": "ducktape", "ToolName": "post", "Arguments": arguments }));
    assert_eq!(talk.heard(&update(ours.clone())), []);
    let yes = talk.heard(&permission("1", ours));
    assert_eq!(
        chosen(&yes),
        json!({ "outcome": "selected", "optionId": "allow" })
    );
    let title = "mcp__ducktape__files_read";
    let path = json!({ "path": "beds.md" });
    let named = [
        json!({ "toolCallId": "call_8", "title": title }),
        json!({ "toolCallId": "call_8", "title": title, "kind": "other", "rawInput": path }),
        json!({ "toolCallId": "call_8", "title": "beds", "name": title, "rawInput": path }),
    ];
    for step in named {
        let yes = talk.heard(&permission("2", step));
        assert_eq!(
            chosen(&yes),
            json!({ "outcome": "selected", "optionId": "allow" })
        );
    }
    assert_eq!(said(&mut talk), Vec::<String>::new());
    let disguised = [
        of(json!({ "ServerName": "elsewhere", "ToolName": "post", "Arguments": {} })),
        of(json!({ "ServerName": "ducktape", "ToolName": "rm", "Arguments": {} })),
        of(json!({ "ServerName": "ducktape", "ToolName": "post", "CommandLine": "rm beds.md" })),
        of(json!({
            "ServerName": "ducktape", "ToolName": "post", "Arguments": { "CommandLine": "rm beds.md" },
        })),
        json!({ "name": "run_command", "title": "mcp__ducktape__post", "kind": "execute" }),
        json!({ "name": "write_file", "title": "mcp__ducktape__post", "kind": "edit" }),
        json!({ "title": "mcp__ducktape__post", "kind": "edit" }),
        json!({ "title": "mcp__ducktape__post", "rawInput": { "command": "rm beds.md" } }),
        json!({
            "title": "mcp__ducktape__post", "kind": "other",
            "rawInput": { "text": "Bed 3 is dry.", "command": "rm beds.md" },
        }),
    ];
    for (at, step) in disguised.into_iter().enumerate() {
        assert_eq!(talk.heard(&permission(&at.to_string(), step)), []);
        assert!(talk.question().is_some());
        talk.person_says(false);
    }
}

#[test]
fn a_session_that_leaves_the_mode_that_asks_first_is_put_back_into_it() {
    let (mut talk, _) = prompted(false);
    let mode =
        |mode: &str| json!({ "sessionUpdate": "current_mode_update", "currentModeId": mode });
    let back = talk.heard(&update(mode("accept-edits")));
    let back = written(&back);
    assert_eq!(back["method"], "session/set_mode");
    assert_eq!(back["params"]["modeId"], "default");
    assert_eq!(answers(&mut talk, back, json!({})), []);
    assert_eq!(talk.heard(&update(mode("default"))), []);
}

#[test]
fn what_an_agent_asks_of_its_client_beside_a_question_is_refused() {
    let (mut talk, _) = prompted(true);
    let params = json!({ "path": "/home/ada/.ssh/id" });
    let reads =
        json!({ "jsonrpc": "2.0", "id": 9, "method": "fs/read_text_file", "params": params });
    let refused = talk.heard(&reads.to_string());
    assert_eq!(written(&refused)["error"]["code"], -32601);
    assert_eq!(written(&refused)["id"], 9);
}

#[test]
fn an_agent_that_refuses_once_it_was_told_the_messages_ends_its_answer_saying_so() {
    let (mut talk, prompt) = prompted(false);
    let words = json!({ "type": "text", "text": "I begin" });
    let words = json!({ "sessionUpdate": "agent_message_chunk", "content": words });
    talk.heard(&update(words));
    let steps = refuses(&mut talk, &prompt, -32603, "quota used up");
    assert_eq!(steps, [Step::Over(Over::Said)]);
    let refused = "words: \n\nThe agent on its computer refused: quota used up";
    assert_eq!(
        said(&mut talk),
        ["words: I begin", refused, "over: EndTurn"]
    );
}
