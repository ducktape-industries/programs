//! Every step of a conversation as a person reads it on its page: each call on one row that unfolds
//! to what was sent and what came back, the messages alone, what was refused alone, and nothing
//! drawn of what says nothing.
use super::conversation::{at, calls, holds, in_general, returns, says, tells, tells_none, turn};
use super::*;

const CALL: &str = "step-2-1";
const RECORD: &str = "conversation-record";
const LOG: &str = "c41a90e2 payments: timeout 3s -> 0.8s";
const DAY: u64 = 24 * 60 * 60 * 1000;

pub(super) fn record_of(net: Net, phone: bool) -> (TestAppContext, Shared) {
    let (mut cx, shared) = seated(net, EDDY);
    if phone {
        cx.simulate_touch(true);
        cx.simulate_resize(390., 844.);
        cx.run_until_parked();
    }
    opens_the_conversation(&mut cx);
    (cx, shared)
}

pub(super) fn pick(cx: &mut TestAppContext, phone: bool, name: &str) {
    if phone {
        presses(cx, &["record-picks"]);
    }
    presses(cx, &[&format!("record-pick-{name}")]);
}

fn of(frames: Vec<Frame>) -> Net {
    let mut net = Net::default();
    holds(&mut net, 7, frames);
    net.threads[0].asking = Asking::Idle;
    net
}

fn is_drawn(cx: &TestAppContext, keys: &[&str]) -> Vec<bool> {
    keys.iter().map(|key| cx.find(key).is_some()).collect()
}

fn thought(text: &str) -> Said {
    Said::Thinking {
        text: text.into(),
        signature: "sig".into(),
    }
}

#[test]
fn an_idle_empty_record_says_so_until_its_first_message() {
    for phone in [true, false] {
        let (mut cx, shared) = record_of(of(Vec::new()), phone);
        assert!(cx.has_text("No activity yet"));
        holds(
            &mut shared.borrow_mut(),
            7,
            vec![in_general(1, "First request.")],
        );
        cx.host().stand::<harness::Harness>().moved();
        cx.run_until_parked();
        assert!(!cx.has_text("No activity yet"));
        assert!(cx.has_text("First request."));
    }
}

#[test]
fn a_coding_agents_record_names_the_list_and_the_page_but_keeps_the_address_it_sent() {
    let address = "https://example.org/w/%EC%84%9C%EC%9A%B8%20%EC%97%AD%2F%3F%23%0A%FF%";
    for phone in [true, false] {
        let mut said = vec![thought("**Check the list.**")];
        for (id, name, title) in [
            ("a", "other", "write_todos"),
            ("b", "search", "Seoul Station"),
            ("c", "fetch", address),
        ] {
            said.push(Said::ServerToolUse {
                id: id.into(),
                name: name.into(),
                input: serde_json::json!({"title":title}).to_string(),
            });
            let result = serde_json::json!({
                "type": "step_result", "tool_use_id": id, "status": "completed",
            });
            said.push(Said::ServerToolResult(result.to_string()));
        }
        let net = of(vec![
            in_general(1, "Where is it?"),
            turn(2, said, Stop::EndTurn),
        ]);
        let (mut cx, _) = record_of(net, phone);
        presses(&mut cx, &["work-1"]);
        tells(&cx, "step-2-0", &["Check the list."]);
        tells(&cx, "step-2-1", &["Updating the to-do list"]);
        tells(&cx, "step-2-2", &["Searching", "Seoul Station"]);
        tells(
            &cx,
            "step-2-3",
            &[
                "Opening a web page",
                "https://example.org/w/서울 역%2F%3F%23%0A%FF%",
            ],
        );
        tells_none(
            &cx,
            RECORD,
            &["**", "Explorer", "write_todos", "another kind", "%EC%84"],
        );
        presses(&mut cx, &["step-2-3-press"]);
        tells(&cx, "step-2-3", &["Sent", address]);
    }
}

#[test]
fn bold_is_an_authors_choice_in_a_message_but_not_in_a_thought() {
    use crate::spoken::Words;
    let bold = "**The log names the deploy.**";
    let plain = Words::of("The log names the deploy.");
    assert_ne!(Words::of(bold), plain);
    assert_eq!(Words::of_a_thought(bold), plain);
}

#[test]
fn the_clock_of_a_short_message_and_the_foot_of_an_open_one_copy_its_place_in_the_record() {
    for phone in [true, false] {
        let long = "Which of these invoices is due? ".repeat(16);
        let net = of(vec![in_general(1, "Please check."), in_general(2, &long)]);
        let (mut cx, _) = record_of(net, phone);
        assert!(cx.find("moment-2-0-meta").is_none());
        let clock = "moment-1-0-meta";
        let room = |cx: &TestAppContext| {
            let slot = &cx.node(clock).children()[1];
            cx.styles()[slot.style().unwrap()].size.width
        };
        let before = room(&cx);
        assert!(before.is_some());
        presses(&mut cx, &[clock]);
        assert_eq!(room(&cx), before);
        assert_eq!(cx.node(clock).children()[1].children().len(), 1);
        presses(&mut cx, &["moment-2-0-press", "moment-2-0-meta"]);
        let copied = cx.host().requests::<ClipboardWrite>();
        assert_eq!(copied.len(), 2);
        assert!(copied[0].starts_with("#1 · "));
        assert!(copied[1].starts_with("#2 · "));
    }
}

fn asked_and_told() -> Net {
    let post = posting("toolu_4", "The timeout moved.");
    of(vec![
        in_general(1, "Why is payments slow?"),
        calls(2, "forge_log"),
        returns(3, 2, "no such repository\nask forge_repos", true),
        turn(4, vec![post], Stop::ToolUse),
        returns(5, 4, "", false),
        says(6, "Told them in #general."),
    ])
}

fn posting(id: &str, text: &str) -> Said {
    Said::ToolUse {
        id: id.into(),
        name: "post".into(),
        input: serde_json::json!({"room":"general", "text":text}).to_string(),
    }
}

#[test]
fn a_post_refused_after_it_was_drawn_becomes_a_failed_step_even_beside_one_that_arrived() {
    for phone in [true, false] {
        for beside in [true, false] {
            let mut said = vec![posting("attempt", "It took three seconds.")];
            if beside {
                said.push(posting("other", "Checking now."));
            }
            let mut frames = vec![in_general(1, "How long?"), turn(2, said, Stop::ToolUse)];
            let (mut cx, shared) = record_of(of(frames.clone()), phone);
            tells(&cx, "moment-2-0", &["It took three seconds."]);
            frames.push(frame(
                3,
                Body::Result {
                    call: "attempt".into(),
                    tool: "post".into(),
                    text: "No longer a member".into(),
                    failed: true,
                },
            ));
            holds(&mut shared.borrow_mut(), 7, frames);
            cx.host().stand::<harness::Harness>().moved();
            cx.run_until_parked();
            assert!(cx.find("moment-2-1").is_none());
            if beside {
                tells(&cx, "moment-2-0", &["Checking now."]);
            } else {
                assert!(cx.find("moment-2-0").is_none());
            }
            let work = if beside { "work-2" } else { "work-1" };
            tells(&cx, work, &["1 failed"]);
            presses(&mut cx, &[work]);
            tells(&cx, "step-2-0", &["Posting failed", "No longer a member"]);
        }
    }
}

#[test]
fn a_call_stands_on_one_row_and_unfolds_to_what_was_sent_and_what_came_back() {
    for phone in [true, false] {
        let (mut cx, _) = record_of(Net::default(), phone);
        tells(&cx, CALL, &["Forge log", "20 payments"]);
        assert!(!cx.has_text(LOG), "{:?}", cx.texts());
        presses(&mut cx, &["step-2-1-press"]);
        let unfolded = [
            "Forge log",
            "Sent",
            "limit",
            "20",
            "repo",
            "payments",
            "Came back",
            LOG,
        ];
        tells(&cx, CALL, &unfolded);
        presses(&mut cx, &["step-2-1-press"]);
        assert!(!cx.has_text(LOG), "{:?}", cx.texts());
        assert!(!cx.has_text("Came back"), "{:?}", cx.texts());
    }
}

#[test]
fn what_was_sent_and_what_came_back_are_named_by_what_they_open_and_describe_what_they_draw() {
    let (mut cx, _) = record_of(Net::default(), false);
    presses(&mut cx, &["step-2-1-press"]);
    let heard = |key: &str| {
        let aria = &cx.interactivity(key).aria;
        let words = [&aria.label, &aria.description];
        words.map(|words| words.as_deref().unwrap_or_default().to_owned())
    };
    assert_eq!(
        heard("payload-step-2-1-sent"),
        ["Open what was sent", "limit: 20. repo: payments"]
    );
    let [name, came_back] = heard("payload-step-2-1-back");
    assert_eq!(name, "Open what came back");
    assert!(came_back.contains(LOG), "{came_back}");
}

#[test]
fn what_was_sent_and_what_came_back_open_whole_and_leave_the_call_as_it_was() {
    for phone in [true, false] {
        let (mut cx, _) = record_of(Net::default(), phone);
        presses(&mut cx, &["step-2-1-press", "payload-step-2-1-sent"]);
        tells(
            &cx,
            "payload-detail",
            &["Sent", "limit", "20", "repo", "payments"],
        );
        presses(&mut cx, &["payload-close", "payload-step-2-1-back"]);
        tells(&cx, "payload-detail", &["Came back", LOG]);
        presses(&mut cx, &["payload-close"]);
        assert!(cx.find("payload-detail").is_none());
        tells(&cx, CALL, &["Sent", "Came back", LOG]);
    }
}

#[test]
fn the_messages_stand_alone_with_who_said_each_and_where() {
    for phone in [true, false] {
        let (mut cx, _) = record_of(asked_and_told(), phone);
        pick(&mut cx, phone, "messages");
        tells(
            &cx,
            RECORD,
            &[
                "general",
                "Eddy",
                "Why is payments slow?",
                "Scout",
                "The timeout moved.",
                "Written but not sent",
                "Told them in #general.",
            ],
        );
        tells_none(&cx, RECORD, &["Forge log", "no such repository", "Post"]);
        tells_none(&cx, "moment-6-0", &["Scout"]);
        pick(&mut cx, phone, "all");
        tells(&cx, "work-1", &["1 failed"]);
        assert!(cx.find("step-2-0").is_none());
        presses(&mut cx, &["work-1"]);
        tells(
            &cx,
            RECORD,
            &[
                "Why is payments slow?",
                "Forge log failed",
                "The timeout moved.",
            ],
        );
    }
}

#[test]
fn the_step_its_detail_and_failed_all_take_the_streams_outcome_from_harness() {
    for phone in [true, false] {
        let notice = harness::HarnessNotice::Call {
            tool: "build".into(),
            call: "toolu_2".into(),
            about: "build".into(),
            said: harness::CallSaid::Ended {
                said: r#"{"exit_code":0,"message":"receipt"}"#.into(),
            },
        };
        let mut net = of(vec![
            in_general(1, "Build it"),
            calls(2, "build"),
            frame(3, Body::Harness { notice }),
            says(4, "I saw the result."),
        ]);
        net.stream_failures
            .insert("toolu_2".into(), "the runner stopped".into());
        let (mut cx, _) = record_of(net, phone);
        tells(&cx, "work-1", &["1 failed"]);
        presses(&mut cx, &["work-1"]);
        tells(&cx, "step-2-0", &["Build failed", "the runner stopped"]);
        presses(&mut cx, &["step-2-0-press"]);
        tells(&cx, "step-2-0", &["Refused", "receipt"]);
        presses(&mut cx, &["step-2-0-press"]);
        pick(&mut cx, phone, "failed");
        tells(&cx, "step-3-0", &["Build failed", "the runner stopped"]);
        presses(&mut cx, &["step-3-0-press"]);
        tells(&cx, "step-3-0", &["Refused", "receipt"]);
    }
}

#[test]
fn what_was_refused_stands_alone_with_why_and_unfolds_to_all_of_it() {
    for phone in [true, false] {
        let mut net = asked_and_told();
        net.calls = vec![CallRow {
            thread: 7,
            id: "toolu_2".into(),
            tool: "forge_log".into(),
            input: r#"{"repo":"paymets"}"#.into(),
            made: 9002,
            state: CallState::Done {
                height: 9003,
                failed: true,
            },
        }];
        let (mut cx, _) = record_of(net, phone);
        presses(&mut cx, &["work-1"]);
        tells(&cx, "step-2-0", &["Forge log failed", "no such repository"]);
        pick(&mut cx, phone, "failed");
        assert_eq!(
            is_drawn(&cx, &["told-1", "step-3-0", "told-4", "told-6"]),
            [false, true, false, false]
        );
        tells(&cx, "step-3-0", &["Forge log failed", "no such repository"]);
        let aria = &cx.interactivity("step-3-0-press").aria;
        let name = aria.label.as_deref().unwrap_or_default();
        assert_eq!(
            name,
            "Forge log. Failed: no such repository\nask forge_repos"
        );
        assert!(aria.description.as_deref().unwrap_or_default().is_empty());
        presses(&mut cx, &["step-3-0-press"]);
        let unfolded = ["Sent", "repo", "paymets", "Refused", "ask forge_repos"];
        tells(&cx, "step-3-0", &unfolded);
    }
}

#[test]
fn a_record_nothing_failed_in_and_one_nobody_wrote_in_say_so() {
    let (mut cx, _) = record_of(Net::default(), true);
    pick(&mut cx, true, "failed");
    assert!(cx.has_text("Nothing failed"), "{:?}", cx.texts());

    let net = of(vec![calls(1, "forge_log"), returns(2, 1, "", false)]);
    let (mut cx, _) = record_of(net, true);
    pick(&mut cx, true, "messages");
    assert!(cx.has_text("Nothing asked or answered"), "{:?}", cx.texts());
}

#[test]
fn each_call_of_a_gather_has_a_row_of_its_own_and_its_own_part_of_the_answer() {
    let gather = Said::ToolUse {
        id: "toolu_1".into(),
        name: "gather".into(),
        input: r#"{"calls":[
            {"tool":"files_read","input":{"path":"/shared/ledger.md"}},
            {"tool":"functions.forge_log","input":{"repo":"payments"}}
        ]}"#
        .into(),
    };
    let answer = r#"{"results":[
        {"tool":"files_read","failed":false,"text":"Due on the first."},
        {"tool":"forge_log","failed":true,"text":"no such repository"}
    ]}"#;
    let net = of(vec![
        turn(1, vec![gather], Stop::ToolUse),
        returns(2, 1, answer, false),
    ]);
    let (mut cx, _) = record_of(net, true);
    tells(&cx, "step-1-0", &["Files read", "/shared/ledger.md"]);
    tells(&cx, "step-1-1", &["Forge log", "payments"]);
    assert!(!cx.has_text("gather"), "{:?}", cx.texts());
    presses(&mut cx, &["step-1-1-press"]);
    tells(
        &cx,
        "step-1-1",
        &["Sent", "payments", "Refused", "no such repository"],
    );
    tells_none(&cx, "step-1-0", &["Due on the first."]);
    presses(&mut cx, &["step-1-0-press"]);
    tells(&cx, "step-1-0", &["Sent", "Came back", "Due on the first."]);
}

#[test]
fn a_call_that_has_not_come_back_says_so_until_it_does() {
    let mut net = Net::default();
    net.frames.pop();
    net.threads[0].frames = 2;
    net.calls[0].state = CallState::Writing;
    let (mut cx, shared) = record_of(net, true);
    presses(&mut cx, &["step-2-1-press"]);
    assert!(cx.has_text("Has not come back yet"), "{:?}", cx.texts());
    let came = Body::Result {
        call: "toolu_01".into(),
        tool: "forge_log".into(),
        text: LOG.into(),
        failed: false,
    };
    {
        let mut net = shared.borrow_mut();
        net.frames.push((7, frame(3, came)));
        net.threads[0].frames = 3;
    }
    cx.host().stand::<harness::Harness>().moved();
    cx.run_until_parked();
    tells(&cx, CALL, &["Came back", LOG]);
    assert!(!cx.has_text("Has not come back yet"), "{:?}", cx.texts());
}

#[test]
fn a_thought_that_says_nothing_has_no_row() {
    let net = of(vec![turn(
        1,
        vec![
            thought(""),
            thought("**The log names the deploy.**"),
            Said::Text("It was the deploy.".into()),
        ],
        Stop::EndTurn,
    )]);
    let (cx, _) = record_of(net, true);
    tells(
        &cx,
        RECORD,
        &[
            "Today",
            "The log names the deploy.",
            "Written but not sent",
            "It was the deploy.",
        ],
    );
    tells_none(&cx, "step-1-0", &["**", "Thinking"]);
    tells_none(&cx, "moment-1-0", &["Scout"]);
    assert!(cx.find("step-1-1").is_none(), "{:?}", cx.texts());
}

#[test]
fn a_day_stands_over_its_first_step_in_all_of_the_record_and_in_the_messages() {
    let mut yesterday = at(8, 12, post(1, "Send the invoices"));
    yesterday.time -= DAY;
    let mut its_step = at(8, 20, calls(2, "forge_log"));
    its_step.time -= DAY;
    let net = of(vec![
        yesterday,
        its_step,
        at(8, 21, returns(3, 2, "", false)),
        at(8, 40, says(4, "They are sent.")),
    ]);
    let (mut cx, _) = record_of(net, true);
    let days = ["Yesterday", "Send the invoices", "Today", "They are sent."];
    tells(&cx, RECORD, &days);
    let said = |cx: &TestAppContext| {
        let texts = cx.texts();
        let days = texts.iter().filter(|text| days.contains(&text.as_str()));
        days.count()
    };
    assert_eq!(said(&cx), days.len(), "each once: {:?}", cx.texts());
    pick(&mut cx, true, "messages");
    tells(&cx, RECORD, &days);
    assert_eq!(said(&cx), days.len(), "each once: {:?}", cx.texts());
}

#[test]
fn a_record_that_could_not_be_read_says_why_and_is_read_when_asked_again() {
    let net = Net {
        refuses: Some(|query| match query {
            harness::Query::FramesFrom { page, .. } => page.limit != Some(1),
            _ => false,
        }),
        ..Net::default()
    };
    let (mut cx, shared) = record_of(net, true);
    let why = "record-unread-refused";
    assert!(cx.find(why).is_some(), "{:?}", cx.texts());
    assert!(cx.has_text("Not read"), "{:?}", cx.texts());
    shared.borrow_mut().refuses = None;
    presses(&mut cx, &["record-unread-retry"]);
    assert!(cx.find(why).is_none(), "{:?}", cx.texts());
    tells(&cx, CALL, &["Forge log", "20 payments"]);
}

#[test]
fn a_step_taken_draws_no_row_that_stood_before_it() {
    let (mut cx, shared) = record_of(Net::default(), true);
    cx.memo_checks(false);
    cx.drawn_until_parked();
    {
        let mut net = shared.borrow_mut();
        net.frames.push((7, calls(4, "forge_read")));
        net.threads[0].frames = 4;
    }
    cx.host().stand::<harness::Harness>().moved();
    let drawn = cx.drawn_until_parked();
    assert!(cx.has_text("Forge read"), "{:?}", cx.texts());
    let steps = drawn.iter().filter(|part| part.starts_with("did-"));
    let steps: std::collections::BTreeSet<&str> = steps.map(String::as_str).collect();
    assert_eq!(steps, ["did-4-All"].into());
}

#[test]
fn questions_outside_the_record_keep_their_message_numbers() {
    for phone in [true, false] {
        let mut net = of(vec![in_general(1, "Earlier")]);
        for seq in [31, 32] {
            let room = rooms_trait::room(harness_contract::rooms::ROWS, "general");
            let owed = harness::Owed {
                id: seq + 50,
                at: resource_trait::Address::of(room),
                seq,
                message_id: format!("ask-{seq}"),
                author: Principal::Account(EDDY),
            };
            net.holdings.push((
                7,
                harness::Holding::Owes {
                    owed,
                    name: "Eddy".into(),
                },
            ));
        }
        let (mut cx, _) = record_of(net, phone);
        presses(&mut cx, &["record-holds-head"]);
        tells(&cx, "record-holds-0", &["Reply due Eddy · Message 31"]);
        tells(&cx, "record-holds-1", &["Reply due Eddy · Message 32"]);
    }
}

#[test]
fn what_is_owed_names_the_exact_message_even_from_the_same_person_in_the_same_room() {
    let asked = |seq, owed, text: &str| {
        let mut frame = in_general(seq, text);
        let Body::Heard { items } = &mut frame.body else {
            panic!("a question")
        };
        items[0].envelope.seq = Some(30 + seq);
        items[0].via = harness::Via::Owed {
            owed,
            wait: None,
            closed: None,
        };
        frame
    };
    for phone in [true, false] {
        let mut net = of(vec![
            asked(1, 81, "What broke?"),
            asked(2, 82, "Who fixed it?"),
            turn(
                3,
                vec![Said::ToolUse {
                    id: "eyes".into(),
                    name: "chat_react".into(),
                    input: serde_json::json!({"channel":"general","seq":31,"emoji":"👀"})
                        .to_string(),
                }],
                Stop::ToolUse,
            ),
        ]);
        let room = rooms_trait::room(harness_contract::rooms::ROWS, "general");
        let owed = harness::Owed {
            id: 81,
            at: resource_trait::Address::of(room),
            seq: 31,
            message_id: "ask-31".into(),
            author: Principal::Account(EDDY),
        };
        net.holdings.push((
            7,
            harness::Holding::Owes {
                owed,
                name: "Eddy".into(),
            },
        ));
        let (mut cx, shared) = record_of(net, phone);
        tells(&cx, "record-holds-head", &["Owes Eddy a reply"]);
        tells(&cx, "moment-1-0", &["Mentioned · Reply due", "What broke?"]);
        tells(&cx, RECORD, &["Reacted with 👀"]);
        tells_none(&cx, RECORD, &["Answered with"]);
        tells_none(
            &cx,
            "moment-2-0",
            &["Reply due", "Replied", "without a reply"],
        );
        tells(&cx, "moment-2-0", &["while working", "Who fixed it?"]);
        presses(&mut cx, &["record-holds-head"]);
        tells(&cx, "record-holds-0", &["Reply due Eddy", "What broke?"]);
        tells_none(&cx, "record-holds-0", &["Who fixed it?"]);
        {
            let mut net = shared.borrow_mut();
            net.holdings.clear();
            net.settlements = vec![
                (
                    81,
                    harness::Settlement::Replied {
                        time: 1_760_000_007_000,
                    },
                ),
                (82, harness::Settlement::Marked),
            ];
        }
        cx.host().stand::<harness::Harness>().moved();
        cx.run_until_parked();
        tells_none(&cx, "moment-1-0", &["Reply due"]);
        tells(&cx, "moment-1-0", &["Replied in 6 s", "What broke?"]);
        tells(
            &cx,
            "moment-2-0",
            &["Marked answered without a reply", "Who fixed it?"],
        );
    }
}

#[test]
fn work_is_open_as_it_happens_and_folds_when_the_turn_ends() {
    for phone in [true, false] {
        let (mut cx, shared) = record_of(Net::default(), phone);
        assert!(cx.find(CALL).is_some());
        shared.borrow_mut().threads[0].asking = Asking::Idle;
        cx.host().stand::<harness::Harness>().moved();
        cx.run_until_parked();
        assert!(cx.find(CALL).is_none());
        presses(&mut cx, &["work-1"]);
        assert!(cx.find(CALL).is_some());
    }
}

#[test]
fn a_summary_and_each_instruction_open_to_the_words_that_reached_the_agent() {
    for phone in [true, false] {
        let summaries = Body::Compaction {
            wire: Wire::AnthropicMessages,
            block: r#"{"type":"compaction","content":"Ada asked about payments."}"#.into(),
        };
        let note = harness::HarnessNotice::Rules {
            channel: "general".into(),
            name: "general".into(),
            rules: Some(harness::RoomRules {
                path: None,
                text: "Use invoices.".into(),
            }),
        };
        let tools = harness::HarnessNotice::ToolsChanged {
            defined: vec![harness::ToolOffer {
                name: "lookup".into(),
                description: "Read one invoice.".into(),
                schema: "{}".into(),
            }],
            withdrawn: vec!["browse".into()],
        };
        let net = of(vec![
            in_general(1, "Who pays?"),
            frame(2, Body::Harness { notice: note }),
            frame(3, Body::Harness { notice: tools }),
            frame(4, summaries),
            in_general(5, "And when?"),
        ]);
        let (mut cx, _) = record_of(net, phone);
        tells(&cx, "moment-4-0", &["Earlier steps summarized"]);
        tells_none(&cx, "moment-4-0", &["Ada asked"]);
        presses(&mut cx, &["moment-4-0-press"]);
        tells(&cx, "moment-4-0", &["Ada asked about payments."]);
        tells_none(&cx, "moment-4-0", &["compaction"]);
        presses(&mut cx, &["moment-4-0-press", "work-1"]);
        tells_none(&cx, "moment-4-0", &["Ada asked"]);
        tells_none(&cx, "step-2-0", &["Use invoices."]);
        presses(&mut cx, &["step-2-0-press"]);
        tells(&cx, "step-2-0", &["Use invoices."]);
        presses(&mut cx, &["step-2-0-press", "step-3-0-press"]);
        tells_none(&cx, "step-2-0", &["Use invoices."]);
        tells(&cx, "step-3-0", &["Read one invoice.", "Removed browse"]);
    }
}

#[test]
fn a_message_keeps_the_words_it_quotes_and_a_post_can_carry_only_a_file() {
    for phone in [true, false] {
        let mut question = in_general(1, "Please send it.");
        let Body::Heard { items } = &mut question.body else {
            panic!("a question")
        };
        let message = &mut items[0].envelope;
        message.names = Some(harness::Named {
            author: Principal::Account(EDDY),
            name: "Eddy".into(),
            place: message.place.clone(),
            seq: 41,
            text: "I need the unpaid invoices.".into(),
        });
        let input = serde_json::json!({
            "room":"general", "text":"", "attachments":[{"path":"/shared/billing/May.pdf"}]
        });
        let post = Said::ToolUse {
            id: "send".into(),
            name: "post".into(),
            input: input.to_string(),
        };
        let (cx, _) = record_of(
            of(vec![question, turn(2, vec![post], Stop::ToolUse)]),
            phone,
        );
        tells(&cx, "moment-1-0", &["I need the unpaid invoices."]);
        tells(&cx, "moment-1-0", &["Please send it."]);
        tells(&cx, "moment-2-0", &["May.pdf"]);
        tells_none(&cx, "moment-2-0", &["/shared/"]);
    }
}
