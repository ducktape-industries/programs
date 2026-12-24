use super::*;
use crate::{Asked, Gist, GistPart, GistTold};

fn kept(chain: &MockChain, thread: u64, bodies: Vec<Body>) {
    let exec = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let threads = crate::state::THREADS;
    let mut row = threads.get(&exec, &thread).unwrap().unwrap();
    for body in bodies {
        crate::turns::append(&exec, &mut row, body).unwrap();
    }
    threads.put(&exec, &thread, &row);
}

fn turn(said: Vec<Said>) -> Body {
    Body::Turn {
        model: "m".into(),
        config: BlobId::Sha256([0; 32]),
        said,
        stop: Stop::ToolUse,
        usage: Usage::default(),
    }
}

fn uses(id: &str, name: &str, input: Value) -> Said {
    Said::ToolUse {
        id: id.into(),
        name: name.into(),
        input: input.to_string(),
    }
}

fn back(call: &str, tool: &str, text: Value, failed: bool) -> Body {
    Body::Arrived {
        call: call.into(),
        tool: tool.into(),
        text: text.to_string(),
        failed,
    }
}

fn gists(chain: &MockChain, thread: u64, from: u64, page: PageRequest) -> PageResponse<Gist> {
    let asked = Query::Gists { thread, from, page };
    let Reply::Gists(gists) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("Gists answers Gists")
    };
    let read = |gist: abi::open::Open<Gist>| Ok(gist.read().expect("a gist"));
    gists.try_map(read).unwrap()
}

pub(super) fn told(chain: &MockChain, thread: u64, from: u64) -> Vec<Vec<GistTold>> {
    let gists = gists(chain, thread, from, PageRequest::every()).items;
    let read = |gist: Gist| gist.told.iter().map(|told| told.read().unwrap()).collect();
    gists.into_iter().map(read).collect()
}

fn part(call: &str, nth: u32) -> GistPart {
    GistPart {
        call: call.into(),
        nth,
    }
}

fn called(call: &str, nth: u32, doing: &str, kind: Option<ToolKind>) -> GistTold {
    GistTold::Called {
        part: part(call, nth),
        doing: doing.into(),
        kind,
    }
}

fn came_back(call: &str, links: &[&str]) -> GistTold {
    GistTold::CameBack {
        call: call.into(),
        links: links.iter().map(|link| (*link).to_owned()).collect(),
    }
}

#[test]
fn an_ask_says_who_said_it_and_where_and_a_turn_says_each_call_in_its_tools_words() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "look at it", Some(WINDOW));
    let first = told(chain, thread, 1).remove(0);
    let [
        GistTold::Asked(Asked {
            by, name, at, text, ..
        }),
    ] = first.as_slice()
    else {
        panic!("{first:?}")
    };
    assert_eq!(*by, Principal::Account(world.ada));
    assert!(name.is_some());
    assert_eq!(at.as_ref().unwrap().resource, chat::room("general"));
    assert!(text.contains("look at it"), "{text}");

    let from = frames(chain, thread).len() as u64 + 1;
    let words = Said::Text("Reading first.".into());
    kept(
        chain,
        thread,
        vec![turn(vec![
            words,
            uses("a", "chat_messages", json!({ "channel": "general" })),
            uses("b", "network_query", json!({ "program": "x/pages" })),
            uses("c", "network_call", json!({ "program": "x/pages" })),
            uses("d", "weather_read", json!({})),
            uses("e", "thread_topic", json!({ "topic": "reading" })),
        ])],
    );
    let looks = Some(ToolKind::Looks);
    assert_eq!(
        told(chain, thread, from),
        [vec![
            called("a", 0, "reading chat", looks),
            called("b", 0, "reading pages", looks),
            called("c", 0, "making a change in pages", Some(ToolKind::Writes)),
            called("d", 0, "weather read", None),
        ]],
        "words beside a call are no answer, and its topic is its own affair"
    );
}

#[test]
fn a_gather_is_the_calls_it_holds_and_the_parts_of_it_that_failed_are_named() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "tell both rooms", Some(WINDOW));
    let from = frames(chain, thread).len() as u64 + 1;
    let at = json!({ "resource": { "program": "chat", "kind": "room", "id": "general" } });
    let calls = json!({ "calls": [
        { "tool": "post", "input": { "at": at, "text": "One." } },
        { "tool": "files_write", "input": { "path": "/a" } },
    ] });
    let link = "duck://t-00000000/files/a";
    let results = json!({ "results": [
        { "tool": "post", "text": "no such room", "failed": true },
        { "tool": "files_write", "text": format!("{{\"link\":\"{link}\",\"n\":1}}"), "failed": false },
    ] });
    kept(
        chain,
        thread,
        vec![
            turn(vec![uses("g", "gather", calls)]),
            back("g", "gather", results, true),
        ],
    );
    let told = told(chain, thread, from);
    let [
        GistTold::Posted {
            part: posts,
            message,
            text,
            ..
        },
        rest @ ..,
    ] = told[0].as_slice()
    else {
        panic!("{told:?}")
    };
    assert_eq!((posts, text.as_str()), (&part("g", 0), "One."));
    assert_eq!(*message, format!("harness-{thread}-g-gather-0"));
    assert_eq!(
        rest,
        [called("g", 1, "writing a file", Some(ToolKind::Writes))]
    );
    assert_eq!(
        told[1],
        [
            came_back("g", &[link]),
            GistTold::Refused {
                call: "g".into(),
                parts: vec![0],
            },
        ]
    );
}

#[test]
fn a_post_names_the_message_it_stands_as() {
    let world = schedule::schemed();
    let chain = &world.chain;
    let thread = world.opened("m1", "say it twice", Some(WINDOW));
    chain.at(3, 0);
    let post = |text: &str| json!({ "at": room_at("general"), "text": text });
    let gathered = json!({ "calls": [{ "tool": "post", "input": post("Two.") }] });
    let calls = json!([
        tool_use("a", "post", post("One.")),
        tool_use("b", "gather", gathered),
    ]);
    model_says(chain, calls, "tool_use");
    chain.at(4, 0);
    let_call_run(chain, "a");
    let_call_run(chain, "b");
    chain.at(5, 0);
    let_call_run(chain, "b-gather-0");
    let told = told(chain, thread, 1);
    let posted = told.iter().flatten().filter_map(|told| match told {
        GistTold::Posted { message, text, .. } => Some((message.clone(), text.as_str())),
        _ => None,
    });
    let posted: Vec<(String, &str)> = posted.collect();
    assert_eq!(posted.len(), 2, "{told:?}");
    for (message_id, text) in posted {
        let asked = ::conversations::Query::MessageById { message_id };
        let answered = chain.query(::conversations::PROGRAM, &asked).unwrap();
        let ::conversations::Reply::Message(Some(row)) = answered else {
            panic!("{text} stands under another id")
        };
        assert_eq!(row.text, text);
    }
}

#[test]
fn a_call_refused_whole_names_no_part() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "go", Some(WINDOW));
    let from = frames(chain, thread).len() as u64 + 1;
    let refused = Body::Refused {
        call: "a".into(),
        tool: "files_write".into(),
        problem: "unauthorized: not yours".into(),
    };
    kept(chain, thread, vec![refused]);
    let refused = GistTold::Refused {
        call: "a".into(),
        parts: Vec::new(),
    };
    assert_eq!(told(chain, thread, from), [[refused]]);
}

/// The words a turn of these says it ended on, `None` where it goes on.
fn ended(said: Vec<Said>) -> Option<Option<String>> {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "go", Some(WINDOW));
    let from = frames(chain, thread).len() as u64 + 1;
    kept(chain, thread, vec![turn(said)]);
    let last = told(chain, thread, from).concat().pop();
    last.and_then(|told| match told {
        GistTold::Ended { text } => Some(text),
        _ => None,
    })
}

#[test]
fn a_turn_ends_where_nothing_it_called_brings_an_answer_back() {
    let words = || Said::Text("Nothing is left.".into());
    let post = || {
        uses(
            "p",
            "post",
            json!({ "at": room_at("general"), "text": "Done." }),
        )
    };
    let wait = |detach: bool| {
        let input = json!({ "event": { "in": 5 }, "detach": detach });
        uses("w", "wait_for", input)
    };
    let gather = |calls: Value| uses("g", "gather", json!({ "calls": calls }));
    let topic = || uses("t", "thread_topic", json!({ "topic": "reading" }));
    let read = || uses("r", "files_read", json!({ "path": "/a" }));
    assert_eq!(ended(vec![words()]), Some(Some("Nothing is left.".into())));
    let ends = [
        vec![words(), post()],
        vec![post(), topic()],
        vec![post(), wait(false)],
        vec![topic(), wait(false)],
        vec![gather(
            json!([{ "tool": "wait_for", "input": { "event": { "in": 5 } } }]),
        )],
    ];
    for said in ends {
        assert_eq!(ended(said.clone()), Some(None), "{said:?}");
    }
    let goes_on = [
        vec![topic()],
        vec![post(), read()],
        vec![post(), wait(true)],
        vec![gather(json!([
            { "tool": "wait_for", "input": { "event": { "in": 5 } } },
            { "tool": "files_read", "input": { "path": "/a" } },
        ]))],
        vec![gather(json!([]))],
    ];
    for said in goes_on {
        assert_eq!(ended(said.clone()), None, "{said:?}");
    }
}

#[test]
fn gists_page_as_the_frames_they_are_of() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "go", Some(WINDOW));
    let from = frames(chain, thread).len() as u64 + 1;
    let said = |text: &str| turn(vec![Said::Text(text.into())]);
    kept(chain, thread, vec![said("one"), said("two"), said("three")]);
    let seqs = |page: &PageResponse<Gist>| -> Vec<u64> {
        page.items.iter().map(|gist| gist.seq).collect()
    };
    let one = gists(chain, thread, from, PageRequest::first(1));
    assert_eq!(seqs(&one), [from]);
    let rest = gists(chain, thread, from, PageRequest::resume(one.next, 9));
    assert_eq!((seqs(&rest), rest.next), (vec![from + 1, from + 2], None));
    let none = gists(chain, thread + 1, 1, PageRequest::every());
    assert!(none.items.is_empty(), "no such conversation");
}
