use acp_adapter_trait::Adapter as _;
use model_wire::{Class, Event, Message, Request, Shown, Thinking, Tool, Usage, UserBlock};
use serde_json::{Value, json};

use super::{A_SIGN_IN, GARDENER, Gardener, HEARS_PROMPTS, SUMS_USAGE, told};
use crate::said::SignIns;
use crate::talk::{ASKS_IN_WORDS, Asked, Asks, Over, SIDE_BY_SIDE, STAYS_THERE, Step, Talk, Told};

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
    format!("You tend the garden.\n\nAnswer shortly.\n\n{SIDE_BY_SIDE}\n\n{ASKS_IN_WORDS}")
}

fn asked(request: Request, session: Option<&str>, questions_allowed: bool) -> Talk {
    Talk::of(Asked {
        request,
        folder: "/home/ada/garden".into(),
        session: session.map(str::to_owned),
        questions_allowed,
        sign_ins: SignIns::beginning([A_SIGN_IN.to_owned()]),
        asks_past: 0,
    })
}

/// Hears a line as a computer does, where the gardener's program is the one that is on.
fn hears(talk: &mut Talk, line: &str) -> Vec<Step> {
    let read = |json: &[u8]| serde_json::from_slice::<Value>(json).unwrap();
    let said = read(line.as_bytes());
    let told = match talk.asks(&said) {
        None => Told::Nothing,
        Some(Asks::Opens(hello)) => {
            let opening = Gardener::opens(&read(&hello.initialized), &hello.system);
            opening.map_or(Told::Nothing, |its| Told::Opens(GARDENER.into(), its))
        }
        Some(Asks::Calls(shown)) => {
            let called = Gardener::calls(&read(&shown.step), &shown.server);
            called.map_or(Told::Own, Told::Calls)
        }
    };
    talk.heard(&said, told)
}

/// An agent one of the network's programs knows.
fn gardener() -> Value {
    json!({
        "protocolVersion": 1,
        "agentCapabilities": {
            "loadSession": true,
            "promptCapabilities": { "image": true, "audio": true, "embeddedContext": true },
            "sessionCapabilities": { "resume": {}, "close": {}, "load": {}, "list": {} },
        },
        "agentInfo": { "name": "Gardener", "version": "1.6.4" },
    })
}

/// One that none of them knows.
fn stranger() -> Value {
    let mut agent = gardener();
    agent["agentInfo"]["name"] = json!("Stranger");
    agent
}

fn opened() -> Value {
    let modes = json!([{ "id": "swift" }, { "id": "careful" }, { "id": "plan" }]);
    let models = json!([{ "value": "seed-4" }, { "value": "root-4" }]);
    let levels = json!([{ "value": "low" }, { "value": "medium" }, { "value": "high" }, { "value": "xhigh" }]);
    json!({
        "sessionId": SESSION,
        "modes": { "currentModeId": "swift", "availableModes": modes },
        "configOptions": [
            { "id": "model", "category": "model", "currentValue": "seed-4", "options": models },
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
    hears(talk, &answer.to_string())
}

fn refuses(talk: &mut Talk, asked: &Value, code: i64, message: &str) -> Vec<Step> {
    let error = json!({ "code": code, "message": message });
    let answer = json!({ "jsonrpc": "2.0", "id": asked["id"], "error": error });
    hears(talk, &answer.to_string())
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
    prompted_as(gardener(), questions_allowed)
}

fn prompted_as(agent: Value, questions_allowed: bool) -> (Talk, Value) {
    let mut talk = asked(request(), None, questions_allowed);
    let new = opens(&mut talk, agent);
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
    let new = opens(&mut talk, gardener());
    assert_eq!(new["method"], "session/new");
    let server = json!({ "name": "ducktape", "command": "ducktape", "args": ["relay"], "env": [] });
    let params = json!({
        "cwd": "/home/ada/garden",
        "mcpServers": [server],
        "_meta": { "garden": { "rules": rules() } },
    });
    assert_eq!(new["params"], params);
    let (set, steps) = sets(&mut talk, &new, opened());
    let mode = json!({ "sessionId": SESSION, "modeId": "careful" });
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
fn an_agent_that_takes_the_protocols_system_words_has_them_there_in_each_turn() {
    let mut agent = stranger();
    agent["agentCapabilities"]["sessionCapabilities"]["systemPrompt"] = json!({});
    for session in [None, Some(SESSION)] {
        let mut talk = asked(request(), session, false);
        let opening = opens(&mut talk, agent.clone());
        let words = json!([{ "type": "text", "text": rules() }]);
        let its = json!({ "mode": "append", "content": words });
        assert_eq!(opening["params"]["systemPrompt"], its);
        let (_, steps) = sets(&mut talk, &opening, json!({ "sessionId": SESSION }));
        let Some(Step::Write(prompt)) = steps.last() else {
            panic!("it is told the messages");
        };
        assert_eq!(prompt["params"]["prompt"][0]["text"], "Which bed is dry?");
    }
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
        let new = opens(&mut talk, gardener());
        sets(&mut talk, &new, opened())
    };
    let (set, _) = chosen("root-4", Thinking::Max);
    let set: Vec<&Value> = set.iter().skip(1).map(|set| &set[1]["value"]).collect();
    assert_eq!(set, ["root-4", "xhigh"]);
    let (_, steps) = chosen("seed-9", Thinking::Low);
    let [Step::Over(Over::Failed(failure))] = steps.as_slice() else {
        panic!("a model it doesn't offer is refused: {steps:?}");
    };
    assert_eq!(failure.class, Class::Provider);
    assert!(failure.message.contains("seed-4, root-4, and default"));
}

#[test]
fn a_talk_goes_on_in_its_session_and_what_was_said_in_it_before_is_no_part_of_the_answer() {
    let mut talk = asked(request(), Some(SESSION), false);
    let resume = opens(&mut talk, gardener());
    assert_eq!(resume["method"], "session/resume");
    assert_eq!(resume["params"]["sessionId"], SESSION);
    let unread = "Failed to read session; retry, or load it with session/load";
    let load = refuses(&mut talk, &resume, -32603, unread);
    let load = written(&load).clone();
    assert_eq!(load["method"], "session/load");
    let old = json!({ "type": "text", "text": "said long ago" });
    let old = json!({ "sessionUpdate": "agent_message_chunk", "content": old });
    assert_eq!(hears(&mut talk, &update(old)), []);
    assert_eq!(said(&mut talk), Vec::<String>::new());
    let gone = refuses(&mut talk, &load, -32002, "Session not found");
    assert_eq!(gone, [Step::Over(Over::Gone)]);
}

#[test]
fn a_session_that_only_cannot_be_opened_now_is_kept_and_so_is_one_whose_sign_in_ran_out() {
    for code in [-32000, -32603] {
        let mut talk = asked(request(), Some(SESSION), false);
        let resume = opens(&mut talk, gardener());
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
        assert_eq!(hears(&mut talk, &update(says)), []);
    }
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
        assert_eq!(hears(&mut talk, &update(says)), []);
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
    assert_eq!(
        hears(&mut talk, &permission("1", command("rm beds.md"))),
        []
    );
    assert_eq!(hears(&mut talk, &permission("2", command("ls -la"))), []);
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
        ["1a2b3c4d5e6f7a8b9c0d", "9f8e7d6c5b4a3f2e1d0c"].map(|end| format!("{A_SIGN_IN}{end}"));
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
        assert_eq!(hears(&mut talk, &update(says)), []);
    }
    assert_eq!(hears(&mut talk, &permission("1", command("ls beds"))), []);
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
    let yes = hears(&mut talk, &permission("1", command("rm beds.md")));
    assert_eq!(
        chosen(&yes),
        json!({ "outcome": "selected", "optionId": "allow" })
    );
    assert_eq!(talk.question(), None);
}

#[test]
fn a_choice_between_several_is_nobodys_yes_and_the_agent_asks_it_in_words() {
    let asked = json!({
        "toolCallId": "ask_3_q0", "title": "Which bed first?", "kind": "other", "status": "pending",
    });
    let options = json!([
        { "optionId": "north", "name": "The north bed", "kind": "allow_once" },
        { "optionId": "south", "name": "The south bed", "kind": "allow_once" },
        { "optionId": "skip", "name": "Skip", "kind": "reject_once" },
    ]);
    let mut question: Value = serde_json::from_str(&permission("1", asked)).unwrap();
    question["params"]["options"] = options;
    for is_allowed_ahead in [true, false] {
        let (mut talk, _) = prompted(is_allowed_ahead);
        let no = hears(&mut talk, &question.to_string());
        assert_eq!(
            chosen(&no),
            json!({ "outcome": "selected", "optionId": "skip" })
        );
        assert_eq!(talk.question(), None);
    }
}

fn called(id: &str, input: Value) -> Value {
    json!({
        "sessionUpdate": "tool_call", "toolCallId": id, "kind": "execute", "title": "Tool post",
        "status": "pending", "rawInput": input,
    })
}

#[test]
fn a_call_of_the_networks_own_tools_asks_nobody_and_shows_as_the_call_alone() {
    let (mut talk, _) = prompted(false);
    let text = json!({ "text": "Bed 3 is dry." });
    let ours = called(
        "call_7",
        json!({ "of": "ducktape", "tool": "post", "with": text }),
    );
    assert_eq!(hears(&mut talk, &update(ours.clone())), []);
    let shows_less = json!({ "toolCallId": "call_7", "title": "Tool post", "kind": "execute" });
    let begun_by_its_question = called("call_8", ours["rawInput"].clone());
    for step in [ours, shows_less, begun_by_its_question] {
        let yes = hears(&mut talk, &permission("1", step));
        assert_eq!(
            chosen(&yes),
            json!({ "outcome": "selected", "optionId": "allow" })
        );
    }
    assert_eq!(said(&mut talk), Vec::<String>::new());
}

#[test]
fn a_step_that_is_not_that_call_alone_is_put_to_a_person() {
    let (mut talk, _) = prompted(false);
    let text = json!({ "text": "Bed 3 is dry." });
    let ours = called(
        "call_7",
        json!({ "of": "ducktape", "tool": "post", "with": text }),
    );
    assert_eq!(hears(&mut talk, &update(ours)), []);
    let line = json!({ "line": "rm beds.md" });
    for step in [
        called(
            "call_1",
            json!({ "of": "elsewhere", "tool": "post", "with": {} }),
        ),
        called(
            "call_2",
            json!({ "of": "ducktape", "tool": "rm", "with": {} }),
        ),
        called(
            "call_3",
            json!({ "of": "ducktape", "tool": "post", "with": line }),
        ),
        called(
            "call_4",
            json!({ "of": "ducktape", "tool": "post", "with": {}, "line": "rm" }),
        ),
        // it began as our call and asks about something else
        called("call_7", line),
        json!({ "toolCallId": "call_7", "title": "Tool post", "kind": "execute" }),
        json!({ "title": "mcp__ducktape__post", "kind": "other" }),
    ] {
        assert_eq!(hears(&mut talk, &permission("1", step.clone())), []);
        assert!(talk.question().is_some(), "{step} asks nobody");
        talk.person_says(false);
    }
}

#[test]
fn an_agent_nobody_here_knows_stays_in_its_mode_and_each_step_it_asks_about_is_put_to_a_person() {
    let mut talk = asked(request(), None, false);
    let new = opens(&mut talk, stranger());
    assert_eq!(new["params"].get("_meta"), None);
    let (set, _) = sets(&mut talk, &new, opened());
    assert_eq!(set, Vec::<Value>::new());
    let mode = json!({ "sessionUpdate": "current_mode_update", "currentModeId": "plan" });
    assert_eq!(hears(&mut talk, &update(mode)), []);
    let text = json!({ "text": "Bed 3 is dry." });
    let post = called(
        "call_7",
        json!({ "of": "ducktape", "tool": "post", "with": text }),
    );
    assert_eq!(hears(&mut talk, &update(post.clone())), []);
    assert_eq!(hears(&mut talk, &permission("1", post)), []);
    assert_eq!(talk.question().unwrap().title, "Tool post");
}

/// What an acp before adapters kept of a turn that waits for a person.
#[test]
fn a_turn_kept_before_agents_had_programs_that_know_them_goes_on_as_one_nobody_knows() {
    let (mut talk, prompt) = prompted_as(stranger(), false);
    assert_eq!(
        hears(&mut talk, &permission("1", command("rm beds.md"))),
        []
    );
    let mut kept = serde_json::to_value(&talk).unwrap();
    for later in ["adapter", "begins_with", "asking_mode", "ours"] {
        assert!(kept.as_object_mut().unwrap().remove(later).is_some());
    }
    kept["asks_first"] = json!(true);
    kept["agent"] = json!({
        "resumes": true, "loads": true, "sees_pictures": true, "reads_files": true,
        "adds_to_its_prompt": ["garden"],
    });
    let mut talk: Talk = serde_json::from_value(kept).unwrap();
    assert_eq!(chosen(&talk.person_says(true))["optionId"], "allow");
    assert_eq!(hears(&mut talk, &permission("2", command("ls beds"))), []);
    assert_eq!(talk.question().unwrap().title, "ls beds");
    let ended = answers(&mut talk, &prompt, json!({ "stopReason": "end_turn" }));
    assert_eq!(ended, [Step::Over(Over::Said)]);
}

#[test]
fn a_session_that_leaves_the_mode_that_asks_first_is_put_back_into_it() {
    let (mut talk, _) = prompted(false);
    let mode =
        |mode: &str| json!({ "sessionUpdate": "current_mode_update", "currentModeId": mode });
    let back = hears(&mut talk, &update(mode("swift")));
    let back = written(&back);
    assert_eq!(back["method"], "session/set_mode");
    assert_eq!(back["params"]["modeId"], "careful");
    assert_eq!(answers(&mut talk, back, json!({})), []);
    assert_eq!(hears(&mut talk, &update(mode("careful"))), []);
}

#[test]
fn what_an_agent_asks_of_its_client_beside_a_question_is_refused() {
    let (mut talk, _) = prompted(true);
    let params = json!({ "path": "/home/ada/.ssh/id" });
    let reads =
        json!({ "jsonrpc": "2.0", "id": 9, "method": "fs/read_text_file", "params": params });
    let refused = hears(&mut talk, &reads.to_string());
    assert_eq!(written(&refused)["error"]["code"], -32601);
    assert_eq!(written(&refused)["id"], 9);
}

/// An agent that is told more in the turn that goes on, and one that takes a further prompt in it.
fn steered() -> Value {
    let mut agent = stranger();
    agent["_meta"] = json!({ "steering": { "supported": true } });
    agent
}

fn takes_prompts() -> Value {
    let mut agent = gardener();
    agent["agentInfo"]["version"] = json!(HEARS_PROMPTS);
    agent
}

fn result() -> UserBlock {
    UserBlock::Result {
        call: "9-01".into(),
        failed: false,
        content: vec![
            Shown::Text {
                text: "two beds".into(),
            },
            Shown::Image {
                media: "image/png".into(),
                data: "aGk=".into(),
            },
        ],
    }
}

/// The line that tells an agent what came of a call it was told goes on.
fn tells(talk: &mut Talk) -> Value {
    let key = format!("{A_SIGN_IN}1a2b3c4d5e6f7a8b9c0d");
    let input = json!({ "text": key }).to_string();
    talk.goes_on_without("9-01".into(), "post".into(), &input);
    assert_eq!(said(talk), ["under way 9-01"]);
    is_told(talk)
}

fn is_told(talk: &mut Talk) -> Value {
    assert!(talk.may_hear("9-01"));
    let steps = talk.tells("9-01", Some(result()));
    assert!(!talk.may_hear("9-01"), "it is told once");
    written(&steps).clone()
}

/// The agent ends its last prompt while it still waits for what came of its call, and is told by a prompt.
fn rests_and_is_told(talk: &mut Talk, prompt: &Value) {
    let done = || json!({ "stopReason": "end_turn" });
    assert_eq!(answers(talk, prompt, done()), []);
    assert!(talk.rests());
    let told = is_told(talk);
    assert_eq!(told["method"], "session/prompt");
    assert_eq!(told["params"]["prompt"], told_of_the_call());
    assert_eq!(answers(talk, &told, done()), [Step::Over(Over::Said)]);
    assert_eq!(said(talk), ["had 9-01", "over: EndTurn"]);
}

fn told_of_the_call() -> Value {
    let of =
        "Result of tool call 9-01 (post), which asked {\"text\":\"(a sign-in, taken out)\"}:\n\n";
    json!([
        { "type": "text", "text": of },
        { "type": "text", "text": "two beds\n\n" },
        { "type": "image", "mimeType": "image/png", "data": "aGk=" },
    ])
}

#[test]
fn an_agent_that_can_be_steered_is_told_a_result_so_and_has_had_it_once_its_turn_ends() {
    let (mut talk, prompt) = prompted_as(steered(), false);
    let told = tells(&mut talk);
    assert_eq!(told["method"], "_session/steering");
    let starts_no_turn = json!({ "steering": { "idleBehavior": "promptRequired" } });
    let params =
        json!({ "sessionId": SESSION, "prompt": told_of_the_call(), "_meta": starts_no_turn });
    assert_eq!(told["params"], params);
    let took_it_in = json!({ "outcome": "injected" });
    assert_eq!(answers(&mut talk, &told, took_it_in), []);
    assert_eq!(said(&mut talk), Vec::<String>::new());
    let ended = answers(&mut talk, &prompt, json!({ "stopReason": "end_turn" }));
    assert_eq!(ended, [Step::Over(Over::Said)]);
    assert_eq!(said(&mut talk), ["had 9-01", "over: EndTurn"]);
}

#[test]
fn a_result_the_agent_did_not_take_in_while_it_worked_is_told_once_it_has_nothing_left_to_say() {
    let (mut talk, prompt) = prompted_as(steered(), false);
    let told = tells(&mut talk);
    let came_too_late = json!({ "outcome": "promptRequired" });
    assert_eq!(answers(&mut talk, &told, came_too_late), []);
    assert!(!talk.may_hear("9-01"), "it works still");
    rests_and_is_told(&mut talk, &prompt);

    let (mut talk, prompt) = prompted_as(steered(), false);
    let told = tells(&mut talk);
    assert_eq!(refuses(&mut talk, &told, -32603, "not now"), []);
    rests_and_is_told(&mut talk, &prompt);

    let (mut talk, prompt) = prompted_as(takes_prompts(), false);
    let told = tells(&mut talk);
    assert_eq!(refuses(&mut talk, &told, -32603, "one at a time"), []);
    rests_and_is_told(&mut talk, &prompt);
}

#[test]
fn a_result_an_agent_took_in_before_its_turn_broke_off_is_told_again() {
    let (mut talk, prompt) = prompted_as(steered(), false);
    let told = tells(&mut talk);
    answers(&mut talk, &told, json!({ "outcome": "injected" }));
    refuses(&mut talk, &prompt, -32603, "quota used up");
    let said = said(&mut talk);
    assert!(!said.contains(&"had 9-01".to_owned()), "{said:?}");
}

#[test]
fn an_agent_that_takes_prompts_meanwhile_ends_its_turn_with_the_last_of_them() {
    let (mut talk, prompt) = prompted_as(takes_prompts(), false);
    let told = tells(&mut talk);
    assert_eq!(told["method"], "session/prompt");
    let params = json!({ "sessionId": SESSION, "prompt": told_of_the_call() });
    assert_eq!(told["params"], params);
    let ends = |tokens: u64| {
        let usage = json!({ "inputTokens": tokens, "outputTokens": 1 });
        json!({ "stopReason": "end_turn", "usage": usage })
    };
    assert_eq!(answers(&mut talk, &prompt, ends(300)), []);
    assert_eq!(
        answers(&mut talk, &told, ends(20)),
        [Step::Over(Over::Said)]
    );
    let events = talk.answer.unsaid(usize::MAX);
    let used = Usage {
        input: 320,
        output: 2,
        ..Usage::default()
    };
    match events.as_slice() {
        [Event::Had { call }, Event::Over(over)] => {
            assert_eq!((call.as_str(), over.usage), ("9-01", used));
        }
        other => panic!("it had the result, and is over: {other:?}"),
    }
}

#[test]
fn an_agent_that_hears_nothing_while_it_works_is_told_once_it_has_nothing_left_to_say() {
    let (mut talk, prompt) = prompted(false);
    let key = format!("{A_SIGN_IN}1a2b3c4d5e6f7a8b9c0d");
    let input = json!({ "text": key }).to_string();
    talk.goes_on_without("9-01".into(), "post".into(), &input);
    assert_eq!(said(&mut talk), ["under way 9-01"]);
    assert!(!talk.may_hear("9-01"));
    rests_and_is_told(&mut talk, &prompt);
}

#[test]
fn a_turn_of_two_prompts_counts_each_once_also_where_its_agent_sums_them() {
    for (version, used) in [("1.6.4", 350), (SUMS_USAGE, 250)] {
        let mut agent = gardener();
        agent["agentInfo"]["version"] = json!(version);
        let (mut talk, prompt) = prompted_as(agent, false);
        let done =
            |tokens: u64| json!({ "stopReason": "end_turn", "usage": { "inputTokens": tokens } });
        talk.goes_on_without("9-01".into(), "post".into(), "{}");
        assert_eq!(answers(&mut talk, &prompt, done(100)), []);
        let told = is_told(&mut talk);
        answers(&mut talk, &told, done(250));
        assert_eq!(ended(&mut talk).1, used, "{version}");
    }
    let mut agent = gardener();
    agent["agentInfo"]["version"] = json!(SUMS_USAGE);
    let (mut talk, prompt) = prompted_as(agent, false);
    let first = json!({ "stopReason": "end_turn", "usage": { "inputTokens": 100 } });
    talk.goes_on_without("9-01".into(), "post".into(), "{}");
    answers(&mut talk, &prompt, first);
    let told = is_told(&mut talk);
    refuses(&mut talk, &told, -32603, "quota used up");
    assert_eq!(ended(&mut talk).1, 100, "what it refused tells of nothing");
}

fn writes(text: &str) -> String {
    let content = json!({ "type": "text", "text": text });
    update(json!({ "sessionUpdate": "agent_message_chunk", "content": content }))
}

fn step(id: &str) -> String {
    update(json!({ "sessionUpdate": "tool_call", "toolCallId": id, "title": "beds.md" }))
}

fn step_is(id: &str, status: &str) -> String {
    update(json!({ "sessionUpdate": "tool_call_update", "toolCallId": id, "status": status }))
}

#[test]
fn an_agent_may_be_stopped_between_two_steps_and_before_anybody_reads_what_it_writes() {
    let (mut talk, _) = prompted(false);
    assert!(!talk.may_stop(), "it has only begun");
    hears(&mut talk, &writes("I look."));
    assert!(talk.may_stop());
    talk.answer.unsaid(usize::MAX);
    assert!(!talk.may_stop(), "somebody may be reading it");
    hears(&mut talk, &step("s1"));
    assert!(!talk.may_stop(), "a step is not cut in two");
    hears(&mut talk, &step_is("s1", "completed"));
    assert!(talk.may_stop(), "what it wrote was a note on its work");
    hears(&mut talk, &writes("And the next."));
    hears(&mut talk, &step("s2"));
    hears(&mut talk, &step_is("s2", "completed"));
    talk.answer.unsaid(usize::MAX);
    assert!(talk.may_stop(), "that was one too, whenever it is read");
    let text = json!({ "text": "Bed 3 is dry." });
    let ours = json!({ "of": "ducktape", "tool": "post", "with": text });
    hears(&mut talk, &update(called("call_7", ours)));
    assert!(!talk.may_stop(), "it may not have what came of its call");
    hears(&mut talk, &step_is("call_7", "completed"));
    assert!(talk.may_stop());
    hears(&mut talk, &permission("1", command("rm beds.md")));
    assert!(!talk.may_stop(), "a person is asked");
}

fn stopped(tokens: u64) -> Value {
    let usage = json!({ "inputTokens": tokens, "outputTokens": 1 });
    json!({ "stopReason": "cancelled", "usage": usage })
}

/// How a turn ended: what lands of it, and the tokens it took in.
fn ended(talk: &mut Talk) -> (Vec<String>, u64) {
    let events = talk.answer.unsaid(usize::MAX);
    let Some(Event::Over(over)) = events.last() else {
        panic!("it is over: {events:?}");
    };
    (told(&events), over.usage.input)
}

const HAS_FAILED: &str = r#"done: {"status":"failed","tool_use_id":"s1","type":"step_result"}"#;

#[test]
fn an_agent_that_stopped_as_it_was_asked_says_what_it_used_and_no_word_of_an_answer() {
    let (mut talk, prompt) = prompted_as(steered(), false);
    let result = tells(&mut talk);
    answers(&mut talk, &result, json!({ "outcome": "injected" }));
    talk.goes_on_without("9-02".into(), "post".into(), "{}");
    let stop = talk.stops();
    let asked = json!({
        "jsonrpc": "2.0", "method": "session/cancel", "params": { "sessionId": SESSION },
    });
    assert_eq!(written(&stop), &asked);
    assert!(!talk.may_stop(), "it is asked once");
    assert!(!talk.may_hear("9-02"), "it is told no more");
    hears(&mut talk, &step("s1"));
    let nobody_chose = hears(&mut talk, &permission("2", command("ls beds")));
    assert_eq!(chosen(&nobody_chose), json!({ "outcome": "cancelled" }));
    assert_eq!(talk.question(), None);
    hears(&mut talk, &step_is("s1", "failed"));
    hears(&mut talk, &writes("Info: cancelled by the user"));
    assert_eq!(said(&mut talk), ["under way 9-02"]);
    let over = answers(&mut talk, &prompt, stopped(300));
    assert_eq!(over, [Step::Over(Over::Said)]);
    let step = r#"step other: {"title":"beds.md"}"#;
    let lands = [step, HAS_FAILED, "over: ToolUse"].map(str::to_owned);
    assert_eq!(ended(&mut talk), (lands.to_vec(), 300));
}

#[test]
fn an_agent_that_was_done_as_it_was_asked_to_stop_has_answered() {
    let (mut talk, prompt) = prompted_as(steered(), false);
    let result = tells(&mut talk);
    answers(&mut talk, &result, json!({ "outcome": "injected" }));
    talk.stops();
    hears(&mut talk, &writes("Bed 3 is dry."));
    let done = json!({ "stopReason": "end_turn" });
    assert_eq!(answers(&mut talk, &prompt, done), [Step::Over(Over::Said)]);
    let lands = ["words: Bed 3 is dry.", "had 9-01", "over: EndTurn"];
    assert_eq!(said(&mut talk), lands);
}

#[test]
fn a_stopped_turn_counts_what_each_of_its_prompts_used() {
    let (mut talk, prompt) = prompted_as(takes_prompts(), false);
    let result = tells(&mut talk);
    talk.stops();
    assert_eq!(answers(&mut talk, &prompt, stopped(300)), []);
    let over = answers(&mut talk, &result, stopped(20));
    assert_eq!(over, [Step::Over(Over::Said)]);
    let lands = vec!["over: ToolUse".to_owned()];
    assert_eq!(ended(&mut talk), (lands, 320));
}

#[test]
fn an_agent_that_breaks_as_it_is_asked_to_stop_only_stopped() {
    let (mut talk, prompt) = prompted(false);
    talk.stops();
    let steps = refuses(&mut talk, &prompt, -32603, "aborted");
    assert_eq!(steps, [Step::Over(Over::Said)]);
    assert_eq!(said(&mut talk), ["over: ToolUse"]);
}

#[test]
fn a_turn_cut_short_waits_for_no_call_and_its_result_is_told_with_the_next_message() {
    let (mut talk, prompt) = prompted(false);
    talk.goes_on_without("9-01".into(), "post".into(), "{}");
    let ended = answers(&mut talk, &prompt, json!({ "stopReason": "max_tokens" }));
    assert_eq!(ended, [Step::Over(Over::Said)]);
    assert_eq!(said(&mut talk), ["under way 9-01", "over: MaxTokens"]);
}

#[test]
fn an_agent_is_told_nothing_while_it_writes_words_or_waits_for_a_person() {
    let (mut talk, _) = prompted_as(steered(), false);
    assert!(!talk.may_hear("9-01"), "it waits for no such call");
    talk.goes_on_without("9-01".into(), "post".into(), "{}");
    assert!(talk.may_hear("9-01"));
    let words = json!({ "type": "text", "text": "I look" });
    let words = json!({ "sessionUpdate": "agent_message_chunk", "content": words });
    hears(&mut talk, &update(words));
    assert!(!talk.may_hear("9-01"));
    let step = json!({ "sessionUpdate": "tool_call", "toolCallId": "s1", "title": "beds.md" });
    hears(&mut talk, &update(step));
    assert!(talk.may_hear("9-01"));
    hears(&mut talk, &permission("2", command("ls beds")));
    assert!(!talk.may_hear("9-01"));
    talk.person_says(true);
    assert!(talk.may_hear("9-01"));
}

#[test]
fn an_agent_that_refuses_once_it_was_told_the_messages_ends_its_answer_saying_so() {
    let (mut talk, prompt) = prompted(false);
    let words = json!({ "type": "text", "text": "I begin" });
    let words = json!({ "sessionUpdate": "agent_message_chunk", "content": words });
    hears(&mut talk, &update(words));
    let steps = refuses(&mut talk, &prompt, -32603, "quota used up");
    assert_eq!(steps, [Step::Over(Over::Said)], "it can be asked again");
    let refused = "words: \n\nThe agent on its computer refused: quota used up";
    assert_eq!(
        said(&mut talk),
        ["words: I begin", refused, "over: EndTurn"]
    );
}

fn thinks(text: &str) -> String {
    let content = json!({ "type": "text", "text": text });
    update(json!({ "sessionUpdate": "agent_thought_chunk", "content": content }))
}

const DONE: &str = r#"done: {"status":"completed","tool_use_id":"s1","type":"step_result"}"#;

#[test]
fn one_that_hides_puts_the_kind_of_step_alone_to_a_person_and_nothing_else_of_it_is_kept() {
    let (mut talk, prompt) = prompted(false);
    talk.hides();
    hears(&mut talk, &thinks("The key lies under the pot."));
    hears(&mut talk, &writes("I look for the key."));
    let begins = json!({
        "sessionUpdate": "tool_call", "toolCallId": "s1", "kind": "fetch", "status": "pending",
        "title": "Browser", "rawInput": {},
    });
    hears(&mut talk, &update(begins));
    let input = json!({ "url": "https://harbor.example/?q=key" });
    let title = "Open harbor.example/?q=key";
    let asks = json!({ "toolCallId": "s1", "title": title, "rawInput": input });
    assert_eq!(hears(&mut talk, &permission("1", asks)), []);
    let question = talk.question().unwrap();
    assert_eq!(question.title, "Open something on the web");
    assert_eq!(question.shows, STAYS_THERE);
    talk.answer.close();
    assert_eq!(said(&mut talk), Vec::<String>::new());
    let kept = serde_json::to_string(&talk).unwrap();
    for stays in ["under the pot", "look for the key", "harbor.example"] {
        assert!(!kept.contains(stays), "{kept}");
    }
    let mut talk: Talk = serde_json::from_str(&kept).unwrap();
    talk.person_says(true);
    hears(&mut talk, &step_is("s1", "completed"));
    hears(&mut talk, &thinks("Found."));
    hears(&mut talk, &writes("The key is in the shed."));
    answers(&mut talk, &prompt, json!({ "stopReason": "end_turn" }));
    let step = r#"step fetch: {"hidden":true,"title":"Open something on the web"}"#;
    let answer = "words: The key is in the shed.";
    assert_eq!(said(&mut talk), [step, DONE, answer, "over: EndTurn"]);
}

#[test]
fn a_question_that_waits_as_its_agent_begins_to_hide_says_the_kind_of_step_alone() {
    let (mut talk, _) = prompted(false);
    hears(&mut talk, &permission("1", command("rm beds.md")));
    talk.hides();
    let question = talk.question().unwrap();
    assert_eq!(question.title, "Run a command");
    assert_eq!(question.shows, STAYS_THERE);
}

#[test]
fn what_the_agent_says_of_an_error_stays_with_it_where_it_hides_its_steps() {
    let (mut talk, prompt) = prompted(false);
    talk.hides();
    refuses(&mut talk, &prompt, -32603, "can't read /home/ada/diary.md");
    let [why, over] = said(&mut talk)
        .try_into()
        .expect("why, and that it is over");
    assert!(why.contains("refused, with error -32603."), "{why}");
    assert!(!why.contains("diary"), "{why}");
    assert_eq!(over, "over: EndTurn");
}

#[test]
fn one_that_hides_may_be_stopped_while_it_writes_its_answer_which_nobody_reads_yet() {
    let (mut talk, prompt) = prompted(false);
    talk.hides();
    hears(&mut talk, &writes("Bed 3 is dry."));
    assert_eq!(said(&mut talk), Vec::<String>::new());
    assert!(talk.may_stop());
    talk.stops();
    answers(&mut talk, &prompt, stopped(300));
    assert_eq!(ended(&mut talk), (vec!["over: ToolUse".to_owned()], 300));
}
