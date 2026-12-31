//! The command that stays open from one turn of a talk to the next: what the next hears of it, when it is
//! ended instead, and how it is answered while no turn goes on.
use super::*;
use crate::staying::NOBODY_HEARS;
use crate::talk::NOBODY_HEARD;

/// The lines a command was told.
type Heard = Rc<RefCell<Vec<Value>>>;

/// An agent that answers each message with its text, and what it was told.
fn answers_each() -> (Desk, Heard) {
    writes_down(gardener(|line| vec![words("It is dry."), over(line)]))
}

fn writes_down(mut desk: Desk) -> (Desk, Heard) {
    let told = Heard::default();
    let mut script = desk.script;
    let hears = told.clone();
    desk.script = Box::new(move |line| {
        hears.borrow_mut().push(line.clone());
        script(line)
    });
    (desk, told)
}

fn methods(told: &Heard) -> Vec<String> {
    let of = |line: &Value| line["method"].as_str().map(str::to_owned);
    told.borrow().iter().filter_map(of).collect()
}

fn asks_with(desk: &mut Desk, tool: Tool) {
    let request = Request {
        tools: vec![tool],
        ..request()
    };
    let body = serde_json::to_vec(&json!(request)).unwrap();
    desk.blobs.insert(REQUEST, body);
}

#[test]
fn the_next_turn_goes_on_in_the_same_command_which_opens_its_session_once() {
    let (mut desk, told) = answers_each();
    desk.plays(None);
    desk.has_answered();
    for _ in 0..2 {
        desk.plays_the_next();
        desk.has_answered();
        let said = ["begins", "words: It is dry.", "over: EndTurn"];
        assert_eq!(desk.said(), said, "nothing of the answer before");
    }
    assert_eq!(desk.processes.len(), 1);
    let once = ["initialize", "session/new"];
    let each = ["session/prompt"; 3];
    assert_eq!(methods(&told), [once.as_slice(), &each].concat());
    let told = told.borrow();
    let mut numbers: Vec<u64> = told.iter().filter_map(|line| line["id"].as_u64()).collect();
    let asked = numbers.len();
    numbers.dedup();
    assert_eq!(
        numbers.len(),
        asked,
        "an answer that comes late answers one ask alone"
    );
    assert!(numbers.is_sorted());
}

#[test]
fn what_it_did_after_its_last_answer_shows_before_the_next_and_it_is_told_that_nobody_read_it() {
    let (mut desk, told) = answers_each();
    desk.plays(None);
    let command = desk.command();
    let done = vec![searches("s1", "is it wet"), has_looked("s1")];
    desk.does(command, done);
    desk.plays_the_next();
    let its_step = r#"step search: {"title":"is it wet"}"#;
    let answer = "words: It is dry.";
    let said = [
        "begins",
        its_step,
        &super::done("s1"),
        answer,
        "over: EndTurn",
    ];
    assert_eq!(desk.said(), said);
    let first_block = || {
        let told = told.borrow();
        let last = told.last().expect("it was prompted");
        last["params"]["prompt"][0]["text"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    assert_eq!(first_block(), "Which bed is dry?", "it said nothing");
    desk.does(command, vec![words("The pump "), words("is on.")]);
    desk.plays_the_next();
    let thought = "thoughts: The pump is on.";
    assert_eq!(desk.said(), ["begins", thought, answer, "over: EndTurn"]);
    assert!(first_block().starts_with(NOBODY_HEARD));
}

#[test]
fn nothing_an_agent_that_hides_did_after_its_last_answer_is_sent() {
    let (mut desk, told) = answers_each();
    desk.plays(None);
    desk.hides = Hides::From(0);
    let command = desk.command();
    let does = vec![words("The pump is on."), searches("s1", "is it wet")];
    desk.does(command, does);
    desk.plays_the_next();
    assert!(!desk.has_sent("pump"));
    assert!(!desk.has_sent("is it wet"));
    assert_eq!(desk.said().last().unwrap(), "over: EndTurn");
    let told = told.borrow();
    let first = &told.last().unwrap()["params"]["prompt"][0]["text"];
    assert!(first.as_str().unwrap().starts_with(NOBODY_HEARD));
}

#[test]
fn a_command_begun_with_what_holds_no_more_is_ended_before_another_opens_its_session() {
    let (mut desk, told) = answers_each();
    desk.plays(None);
    let of_the_tool = request().tools.remove(0);
    let reworded = Tool {
        description: "Writes in a room or a thread".into(),
        ..of_the_tool.clone()
    };
    asks_with(&mut desk, reworded);
    desk.plays_the_next();
    assert_eq!(desk.processes.len(), 1, "it takes the same");
    let takes_more = Tool {
        schema: json!({ "type": "object", "required": ["text"] }),
        ..of_the_tool
    };
    asks_with(&mut desk, takes_more);
    desk.plays_the_next();
    assert_eq!(desk.landed[0], Op::Stopped { id: TURN });
    assert!(matches!(desk.landed[1], Op::Began { .. }));
    assert!(matches!(desk.landed.last(), Some(Op::StaysOpen { .. })));
    assert!(desk.at(1).ended.is_some());
    assert_eq!(desk.processes.len(), 2);
    let anew = ["initialize", "session/resume", "session/prompt"];
    assert!(methods(&told).ends_with(&anew.map(str::to_owned)));
}

#[test]
fn each_turn_counts_what_it_used_itself_where_the_agent_sums_all_it_was_asked() {
    for (version, used) in [(SUMS_USAGE, [100, 100]), ("1.0", [100, 200])] {
        let its = json!({ "agentInfo": { "name": "Gardener", "version": version } });
        let mut sum = 0;
        let mut desk = says_of_itself(its, move |line| {
            sum += 100;
            let usage = json!({ "inputTokens": sum });
            vec![answer(
                line,
                json!({ "stopReason": "end_turn", "usage": usage }),
            )]
        });
        desk.plays(None);
        assert_eq!(desk.read_tokens(), used[0], "{version}");
        desk.plays_the_next();
        assert_eq!(desk.read_tokens(), used[1], "{version}");
    }
}

#[test]
fn a_turn_whose_command_ended_meanwhile_begins_in_another() {
    let (mut desk, _) = answers_each();
    desk.plays(None);
    desk.at(1).ended = Some(Some(1));
    desk.plays_the_next();
    assert_eq!(desk.landed[0], Op::Stopped { id: TURN });
    assert_eq!(
        desk.said(),
        ["begins", "words: It is dry.", "over: EndTurn"]
    );
    assert_eq!(desk.processes.len(), 2);
}

#[test]
fn a_turn_whose_command_is_to_stop_as_it_begins_does_so_in_another() {
    let (mut desk, _) = answers_each();
    desk.plays(None);
    desk.is_over_meanwhile = true;
    desk.plays_the_next();
    assert_eq!(desk.landed[0], Op::Stopped { id: TURN });
    assert_eq!(
        desk.said(),
        ["begins", "words: It is dry.", "over: EndTurn"]
    );
    assert!(desk.at(1).ended.is_some());
    assert_eq!(desk.processes.len(), 2);
}

#[test]
fn a_turn_the_open_command_cannot_take_begins_in_another() {
    let mut set = 0;
    let modes = json!({ "currentModeId": "swift", "availableModes": [{ "id": "swift" }, { "id": "careful" }] });
    let mut desk = answers_each().0;
    let mut script = desk.script;
    desk.script = Box::new(move |line| match line["method"].as_str() {
        Some("session/new" | "session/resume") => {
            vec![answer(line, json!({ "sessionId": "s-1", "modes": modes }))]
        }
        Some("session/set_mode") => {
            set += 1;
            let error = json!({ "code": -32603, "message": "not now" });
            let refused = json!({ "jsonrpc": "2.0", "id": line["id"], "error": error });
            match set {
                2 => vec![Does::Says(refused)],
                _ => vec![answer(line, json!({}))],
            }
        }
        _ => script(line),
    });
    desk.plays(None);
    desk.plays_the_next();
    let [stopped, began, .., over] = desk.landed.as_slice() else {
        panic!("it begins anew: {:?}", desk.landed);
    };
    assert_eq!(*stopped, Op::Stopped { id: TURN });
    assert!(matches!(began, Op::Began { id, .. } if *id == desk.turn));
    assert!(matches!(over, Op::StaysOpen { .. }));
    assert_eq!(desk.processes.len(), 2);
}

fn refuses(code: i64) -> Desk {
    gardener(move |line| {
        let error = json!({ "code": code, "message": "not now" });
        let refused = json!({ "jsonrpc": "2.0", "id": line["id"], "error": error });
        vec![words("Bed 3"), Does::Says(refused)]
    })
}

#[test]
fn an_agent_that_says_no_stays_open_with_what_it_started_and_hears_the_next_message() {
    let mut desk = refuses(-32603);
    desk.plays(None);
    desk.has_answered();
    assert!(desk.said().iter().any(|said| said.contains("not now")));
    desk.plays_the_next();
    desk.has_answered();
    assert_eq!(desk.processes.len(), 1);
}

#[test]
fn one_whose_sign_in_or_session_is_gone_is_begun_anew_by_the_next_message() {
    for code in [-32000, -32002] {
        let mut desk = refuses(code);
        desk.plays(None);
        assert_eq!(desk.end().0.status, 200);
        assert_eq!(desk.stands_open(), []);
        desk.plays_the_next();
        assert_eq!(desk.processes.len(), 2);
    }
}

#[test]
fn a_command_that_ends_in_its_turn_leaves_none_open() {
    let mut desk = gardener(|_| vec![words("Bed 3"), Does::Ends(1)]);
    desk.plays(None);
    assert_eq!(desk.end().0.status, 200);
    assert_eq!(desk.stands_open(), []);
}

#[test]
fn a_command_that_ends_its_turn_while_it_waits_for_a_call_is_told_that_this_goes_on() {
    let (mut desk, told) = writes_down(gardener(|line| match line["method"].as_str() {
        Some(_) => vec![asks_for_a_post()],
        None => Vec::new(),
    }));
    let its_third_ask = json!({ "id": (TURN << 20) + 3 });
    desk.later = vec![(5, over(&its_third_ask))];
    desk.plays(None);
    desk.has_answered();
    assert_eq!(desk.said(), ["begins", "call post: {}", "over: EndTurn"]);
    let told = told.borrow();
    let answered = &told.last().unwrap()["answered"]["result"]["content"][0]["text"];
    assert!(answered.as_str().unwrap().contains("is not done yet"));
}

#[test]
fn a_call_made_as_its_turn_ends_is_not_made_and_the_agent_hears_that() {
    let (mut desk, told) = writes_down(gardener(|line| match line["method"].as_str() {
        Some(_) => vec![asks_for_a_post(), over(line)],
        None => vec![Does::Ends(0)],
    }));
    desk.plays(None);
    desk.has_answered();
    assert_eq!(desk.said(), ["begins", "over: EndTurn"]);
    assert_eq!(desk.asks.len(), 1, "nothing says that it goes on");
    desk.listens();
    let told = told.borrow();
    let answered = &told.last().unwrap()["answered"]["result"];
    assert_eq!(answered["content"][0]["text"], NOBODY_HEARS);
}

/// What an agent whose steps its person allowed or not is answered between two turns: its call of a tool,
/// and its question about a step. It ends then.
fn answered_meanwhile(allows_all: bool) -> [Value; 2] {
    let (mut desk, told) = writes_down(gardener(|line| match line["method"].as_str() {
        Some("session/prompt") => vec![over(line)],
        None if line["answered"].is_object() => vec![asks("1", "rm beds.md")],
        _ => vec![Does::Ends(0)],
    }));
    desk.allows_all = allows_all;
    desk.plays(None);
    let before = told.borrow().len();
    desk.does(desk.command(), vec![asks_for_a_post()]);
    desk.listens();
    assert_eq!(
        desk.landed,
        [Op::Stopped { id: TURN }],
        "it ended by itself"
    );
    let told = told.borrow()[before..].to_vec();
    told.try_into().expect("one answer to each")
}

#[test]
fn between_two_turns_no_call_is_made_and_a_step_is_taken_only_where_all_were_allowed_ahead() {
    for (allows_all, outcome) in [
        (false, json!({ "outcome": "cancelled" })),
        (true, json!({ "outcome": "selected", "optionId": "allow" })),
    ] {
        let [call, step] = answered_meanwhile(allows_all);
        let not_made = json!({
            "content": [{ "type": "text", "text": NOBODY_HEARS }],
            "isError": true,
        });
        assert_eq!(call["answered"]["result"], not_made);
        assert_eq!(step["result"]["outcome"], outcome);
    }
}

#[test]
fn an_ask_for_the_tools_is_left_for_the_turn_that_knows_them() {
    let mut desk = gardener(|line| match line["method"].as_str() {
        Some(_) => vec![over(line)],
        None => vec![Does::Ends(0)],
    });
    desk.plays(None);
    let lists = json!({ "jsonrpc": "2.0", "id": 4, "method": "tools/list" });
    let command = desk.command();
    desk.does(command, vec![Does::Asks("07", lists), asks_for_a_post()]);
    desk.listens();
    let left = desk.asks.iter().map(|(ask, _)| ask.as_str());
    assert_eq!(left.collect::<Vec<_>>(), ["07"]);
}

#[test]
fn a_command_whose_agent_may_run_by_it_no_more_is_ended_while_it_waits() {
    for (may_run, landed) in [(true, vec![]), (false, vec![Op::Stopped { id: TURN }])] {
        let (mut desk, _) = answers_each();
        desk.plays(None);
        desk.landed.clear();
        desk.may_run = may_run;
        for question in [WHO_WAITS, WHERE_THEY_RUN] {
            desk.hears_an_answer(&[], question);
        }
        assert_eq!(desk.landed, landed);
        assert_eq!(desk.at(1).ended.is_some(), !may_run);
    }
}

#[test]
fn a_computer_follows_whether_an_agent_whose_command_waits_may_run_still() {
    let (mut desk, _) = answers_each();
    desk.plays(None);
    desk.at(1).ended = Some(Some(0));
    desk.listens();
    let who = identity_role::Query::Who {
        are: vec![Reference::Account(AGENT)],
    };
    assert_eq!(desk.asks_on(abi::role::IDENTITY), [abi::encode(&who)]);
    let commands = halo_role::commands_asked(PROGRAM, &NODE, "");
    assert!(
        desk.asks_on(abi::role::HALO)
            .contains(&abi::encode(&commands))
    );
}
