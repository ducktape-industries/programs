use abi::open::Later;

use super::*;
use crate::{Asked, Gist, GistPart, GistTold, Since, Stretch};

pub(super) fn kept(chain: &MockChain, thread: u64, bodies: Vec<Body>) {
    let exec = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let threads = crate::state::THREADS;
    let mut row = threads.get(&exec, &thread).unwrap().unwrap();
    for body in bodies {
        crate::turns::append(&exec, &mut row, body).unwrap();
    }
    threads.put(&exec, &thread, &row);
}

pub(super) fn turn(said: Vec<Said>) -> Body {
    Body::Turn {
        model: "m".into(),
        config: BlobId::Sha256([0; 32]),
        said,
        stop: Stop::ToolUse,
        usage: Usage::default(),
    }
}

pub(super) fn uses(id: &str, name: &str, input: Value) -> Said {
    Said::ToolUse {
        id: id.into(),
        name: name.into(),
        input: input.to_string(),
    }
}

pub(super) fn back(call: &str, tool: &str, text: Value, failed: bool) -> Body {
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

pub(super) fn part(call: &str, nth: u32) -> GistPart {
    GistPart {
        call: call.into(),
        nth,
    }
}

pub(super) fn called(call: &str, nth: u32, doing: &str, kind: Option<ToolKind>) -> GistTold {
    GistTold::Called {
        part: part(call, nth),
        doing: doing.into(),
        kind,
    }
}

pub(super) fn came_back(call: &str, links: &[&str]) -> GistTold {
    GistTold::CameBack {
        call: call.into(),
        links: links.iter().map(|link| (*link).to_owned()).collect(),
        ended_badly: Later::default(),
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
            uses("a", "thread_search", json!({ "pattern": "heron" })),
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
            called("a", 0, "searching its own record", looks),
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
        { "tool": "functions.post", "input": { "at": at, "text": "One." } },
        { "tool": "blob_put", "input": { "kind": "part", "content": "a" } },
    ] });
    let link = "duck://t-00000000/files/a";
    let results = json!({ "results": [
        { "tool": "post", "text": "no such room", "failed": true },
        { "tool": "blob_put", "text": format!("{{\"link\":\"{link}\",\"n\":1}}"), "failed": false },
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
    let writes = Some(ToolKind::Writes);
    assert_eq!(
        told[0],
        [
            called("g", 0, "posting", writes),
            GistTold::Unsent { part: part("g", 0) },
            called("g", 1, "putting bytes on the network", writes),
        ]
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
fn a_link_a_call_answered_is_told_once_under_the_id_its_program_runs_under_now() {
    let world = buried::linked();
    let chain = &world.chain;
    let thread = world.opened("m1", "write it down", Some(WINDOW));
    let from = frames(chain, thread).len() as u64 + 1;
    let link = |network: &str, program: &str| {
        let path = ducklink::path(program, &["a"]).unwrap();
        format!("duck://{network}/{path}")
    };
    let (here, there) = ("net-11111111", "net-22222222");
    let wrote = json!({
        "former": link(here, FORMER_FILES),
        "now": link(here, files::PROGRAM),
        "there": link(there, FORMER_FILES),
    });
    kept(
        chain,
        thread,
        vec![
            turn(vec![uses("t", "blob_put", json!({}))]),
            back("t", "blob_put", wrote, false),
        ],
    );
    let links = [link(here, files::PROGRAM), link(there, FORMER_FILES)];
    let links = links.each_ref().map(String::as_str);
    assert_eq!(told(chain, thread, from)[1], [came_back("t", &links)]);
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
        tool: "blob_put".into(),
        problem: "unauthorized: not yours".into(),
    };
    kept(chain, thread, vec![refused]);
    let refused = GistTold::Refused {
        call: "a".into(),
        parts: Vec::new(),
    };
    assert_eq!(told(chain, thread, from), [[refused]]);
}

#[test]
fn a_turn_that_cites_a_source_names_it_once_without_the_providers_reference() {
    let citation = json!({"title":"Release notes", "encrypted_index":"opaque"}).to_string();
    let said = [
        Said::Text("See ".into()),
        Said::Cited {
            text: "this release.".into(),
            citations: vec![citation.clone(), citation],
        },
    ];
    let GistTold::Ended { text, sources } = GistTold::end_of(&said) else {
        panic!()
    };
    assert_eq!(text.as_deref(), Some("See this release."));
    assert_eq!(sources.0, ["Release notes"]);
}

/// The words a turn of these says it ended on, `None` where it goes on.
fn ended(said: Vec<Said>) -> Option<Option<String>> {
    let world = super::service_tools::local(world());
    let chain = &world.chain;
    let thread = world.opened("m1", "go", Some(WINDOW));
    let from = frames(chain, thread).len() as u64 + 1;
    kept(chain, thread, vec![turn(said)]);
    let last = told(chain, thread, from).concat().pop();
    last.and_then(|told| match told {
        GistTold::Ended { text, .. } => Some(text),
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
    let first_word = || {
        uses(
            "p",
            "post",
            json!({ "at": room_at("general"), "text": "On it.", "ends_turn": false }),
        )
    };
    let start = |detach: bool| {
        let input = json!({ "command": "cargo test", "detach": detach });
        uses("w", "bash", input)
    };
    let gather = |calls: Value| uses("g", "gather", json!({ "calls": calls }));
    let topic = || uses("t", "thread_topic", json!({ "topic": "reading" }));
    let last_topic = || {
        let topic = json!({ "topic": "read", "ends_turn": true });
        uses("t", "thread_topic", topic)
    };
    let op = |ends_turn: bool| json!({ "program": "x", "op": "y", "ends_turn": ends_turn });
    let sends = |ends_turn: bool| uses("o", "network_call", op(ends_turn));
    let read = || uses("r", "thread_read", json!({ "frame": 1 }));
    assert_eq!(ended(vec![words()]), Some(Some("Nothing is left.".into())));
    let ends = [
        vec![words(), post()],
        vec![post(), topic()],
        vec![post(), start(false)],
        vec![topic(), start(false)],
        vec![first_word(), last_topic()],
        vec![sends(true)],
        vec![sends(true), topic()],
        vec![gather(json!([
            { "tool": "network_call", "input": op(true) }
        ]))],
    ];
    for said in ends {
        assert_eq!(ended(said.clone()), Some(None), "{said:?}");
    }
    let goes_on = [
        vec![topic()],
        vec![first_word()],
        vec![first_word(), topic()],
        vec![last_topic(), first_word()],
        vec![sends(false)],
        vec![sends(true), first_word()],
        vec![gather(json!([
            { "tool": "network_call", "input": op(true) },
            { "tool": "network_call", "input": op(false) },
        ]))],
        vec![post(), read()],
        vec![post(), start(true)],
        vec![gather(json!([
            { "tool": "network_call", "input": op(true) },
            { "tool": "bash", "input": { "command": "cargo test" } },
        ]))],
        vec![gather(
            json!([{ "tool": "bash", "input": { "command": "cargo test" } }]),
        )],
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

fn between(
    chain: &MockChain,
    stretches: &[Stretch],
    page: PageRequest,
) -> (Vec<(u32, u64)>, Option<Vec<u8>>) {
    let stretches = stretches.to_vec();
    let asked = Query::GistsBetween { stretches, page };
    let Reply::GistsBetween(rows) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("GistsBetween answers GistsBetween")
    };
    let seqs = rows.items.iter();
    let seqs = seqs.map(|(nth, gist)| (*nth, gist.read().expect("a gist").seq));
    (seqs.collect(), rows.next)
}

fn answered_twice() -> (World, u64) {
    let world = world();
    let thread = world.opened("m1", "look at it", Some(WINDOW));
    let post = |text: &str| json!({ "at": room_at("general"), "text": text });
    schedule::turn_timed(&world, 3, 3_000, &[("a", "post", post("Looking."))]);
    world.mention("m2", "and now?");
    schedule::turn_timed(&world, 5, 5_000, &[("b", "post", post("Found it."))]);
    (world, thread)
}

fn posted(thread: u64, call: &str) -> String {
    format!("harness-{thread}-{call}")
}

fn to_the_post(thread: u64, since: Since, call: &str) -> Stretch {
    Stretch {
        thread,
        since,
        to: Some(posted(thread, call)),
    }
}

fn frame_of(chain: &MockChain, thread: u64, call: &str) -> u64 {
    let gists = gists(chain, thread, 1, PageRequest::every()).items;
    let posts = |gist: &&Gist| {
        gist.told.iter().filter_map(|told| told.read()).any(
            |told| matches!(told, GistTold::Posted { message, .. } if message == posted(thread, call)),
        )
    };
    gists.iter().find(posts).expect("its frame").seq
}

#[test]
fn what_led_to_a_post_is_every_frame_since_the_one_before_it_newest_first() {
    let (world, thread) = answered_twice();
    let chain = &world.chain;
    let (first, second) = (frame_of(chain, thread, "a"), frame_of(chain, thread, "b"));
    assert!(first < second);
    let since = Since::Post(posted(thread, "a"));
    let led = to_the_post(thread, since, "b");
    let (told, next) = between(chain, &[led], PageRequest::every());
    let expected: Vec<(u32, u64)> = (first..=second).rev().map(|seq| (0, seq)).collect();
    assert_eq!((told, next), (expected, None));
}

#[test]
fn a_stretch_begins_at_a_time_and_ends_where_the_conversation_stands_with_no_post_named() {
    let (world, thread) = answered_twice();
    let chain = &world.chain;
    let all = gists(chain, thread, 1, PageRequest::every()).items;
    let since = |time: u64| -> Vec<(u32, u64)> {
        let later = all.iter().rev().filter(|gist| gist.time >= time);
        later.map(|gist| (0, gist.seq)).collect()
    };
    let to_now = |time: u64| {
        let stretch = Stretch {
            thread,
            since: Since::Time(time),
            to: None,
        };
        between(chain, &[stretch], PageRequest::every()).0
    };
    assert_eq!(to_now(0), since(0));
    assert_eq!(to_now(5_000), since(5_000));
    assert!(to_now(5_000).len() < to_now(0).len());
    assert!(to_now(9_000).is_empty());
}

#[test]
fn stretches_page_as_one_listing_each_row_naming_its_own() {
    let (world, thread) = answered_twice();
    let chain = &world.chain;
    let stretches = [
        to_the_post(thread, Since::Post(posted(thread, "a")), "b"),
        to_the_post(thread, Since::Time(0), "a"),
    ];
    let (whole, _) = between(chain, &stretches, PageRequest::every());
    assert!(whole.iter().any(|(nth, _)| *nth == 0) && whole.iter().any(|(nth, _)| *nth == 1));
    for limit in 1..=whole.len() as u64 {
        let mut paged = Vec::new();
        let mut page = PageRequest::first(limit);
        loop {
            let (rows, next) = between(chain, &stretches, page);
            assert!(rows.len() as u64 <= limit);
            paged.extend(rows);
            if next.is_none() {
                break;
            }
            page = PageRequest::resume(next, limit);
        }
        assert_eq!(paged, whole, "{limit} at a time");
    }
}

#[test]
fn a_stretch_since_another_conversations_post_begins_at_the_time_that_was_made() {
    let (world, thread) = answered_twice();
    let chain = &world.chain;
    let exec = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let before = thread + 1;
    let (row, frame) = (
        crate::state::THREADS.get(&exec, &thread).unwrap().unwrap(),
        crate::state::FRAMES
            .get(&exec, &(thread, 1))
            .unwrap()
            .unwrap(),
    );
    let row = crate::ThreadRow {
        id: before,
        frames: 1,
        ..row
    };
    crate::state::THREADS.put(&exec, &before, &row);
    let frame = crate::Frame {
        seq: 1,
        time: 5_000,
        ..frame
    };
    crate::state::FRAMES
        .put(&exec, &(before, 1), &frame)
        .unwrap();
    let call = (before, "z".to_owned());
    crate::state::CALL_POSITIONS.put(&exec, &call, &(1, 0));
    crate::state::POST_ORIGINS.put(&exec, &posted(before, "z"), &call);
    let since = Since::Post(posted(before, "z"));
    let renewed = between(
        chain,
        &[to_the_post(thread, since, "b")],
        PageRequest::every(),
    );
    let timed = to_the_post(thread, Since::Time(5_000), "b");
    let timed = between(chain, &[timed], PageRequest::every());
    assert!(!timed.0.is_empty());
    assert_eq!(renewed, timed);
}

#[test]
fn a_post_the_conversation_did_not_make_leads_nowhere_and_the_rest_still_answer() {
    let (world, thread) = answered_twice();
    let chain = &world.chain;
    let since = || Since::Time(0);
    let elsewhere = Stretch {
        thread: thread + 1,
        ..to_the_post(thread, since(), "b")
    };
    let stretches = [
        to_the_post(thread, since(), "never"),
        to_the_post(thread, Since::Post(posted(thread, "never")), "b"),
        elsewhere,
        to_the_post(thread, since(), "a"),
    ];
    let (told, next) = between(chain, &stretches, PageRequest::every());
    assert_eq!(next, None);
    assert!(!told.is_empty() && told.iter().all(|(nth, _)| *nth == 3));
}

/// The post `b` of a turn that also calls a write `t`, a gather `g` and a quiet call `q`, and the
/// frame that holds it.
fn posted_beside_calls(world: &World, thread: u64) -> u64 {
    let chain = &world.chain;
    let wrote = json!({ "kind": "part", "content": "a" });
    let gathered = json!({ "calls": [
        { "tool": "blob_put", "input": wrote },
        { "tool": "blob_put", "input": wrote },
    ] });
    kept(
        chain,
        thread,
        vec![turn(vec![
            uses("t", "blob_put", wrote.clone()),
            uses("g", "gather", gathered),
            uses("q", "blob_put", wrote),
            uses(
                "b",
                "post",
                json!({ "at": room_at("general"), "text": "Done." }),
            ),
        ])],
    );
    let exec = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let frame = frames(chain, thread).len() as u64;
    let post = (thread, "b".to_owned());
    crate::state::CALL_POSITIONS.put(&exec, &post, &(frame, 3));
    crate::state::POST_ORIGINS.put(&exec, &posted(thread, "b"), &post);
    let quiet = crate::CallRow {
        thread,
        id: "q".into(),
        tool: "blob_put".into(),
        input: String::new(),
        made: 1,
        state: crate::CallState::Done {
            height: 2,
            failed: false,
        },
    };
    crate::state::CALLS.put(&exec, &(thread, "q".into()), &quiet);
    frame
}

#[test]
fn counts_stop_at_the_post_within_a_turn_even_when_another_turn_has_the_same_time() {
    let world = world();
    let thread = world.opened("m1", "do it", Some(WINDOW));
    let chain = &world.chain;
    chain.at(10, 10_000);
    let call = |id| uses(id, "files_read", json!({"path": "/shared/a"}));
    kept(chain, thread, vec![turn(vec![call("first")])]);
    let frame = posted_beside_calls(&world, thread);
    kept(chain, thread, vec![turn(vec![call("last")])]);
    let stretch = |since, to| agents_trait::Stretch {
        conversation: thread,
        since,
        to,
    };
    let message = posted(thread, "b");
    let counts = super::by_trait::steps(
        chain,
        vec![
            stretch(Since::Time(10_000), Some(message.clone())),
            stretch(Since::Frame(frame), Some(message.clone())),
            stretch(Since::Post(message), None),
            stretch(Since::Time(10_001), None),
        ],
    );
    assert_eq!(counts, [Some(5), Some(4), Some(1), Some(0)]);
}

fn ends_told(chain: &MockChain, stretch: Stretch) -> Vec<GistTold> {
    let asked = Query::GistsBetween {
        stretches: vec![stretch],
        page: PageRequest::first(1),
    };
    let Reply::GistsBetween(rows) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("GistsBetween answers GistsBetween")
    };
    let newest = rows.items[0].1.read().expect("a gist").told;
    let told = newest.iter().filter_map(|told| told.read());
    let ends =
        |told: &GistTold| matches!(told, GistTold::CameBack { .. } | GistTold::Refused { .. });
    told.filter(ends).collect()
}

#[test]
fn a_call_made_beside_a_post_tells_how_it_ended_though_that_was_said_after_it() {
    let world = world();
    let thread = world.opened("m1", "write it down", Some(WINDOW));
    let chain = &world.chain;
    let frame = posted_beside_calls(&world, thread);
    let led = || to_the_post(thread, Since::Time(0), "b");
    let quiet = came_back("q", &[]);
    assert_eq!(
        ends_told(chain, led()),
        std::slice::from_ref(&quiet),
        "two still run"
    );

    let page = "duck://t-00000000/pages/1";
    kept(
        chain,
        thread,
        vec![back("t", "blob_put", json!({ "page": page }), false)],
    );
    let wrote = came_back("t", &[page]);
    assert_eq!(ends_told(chain, led()), [wrote.clone(), quiet.clone()]);

    let results = json!({ "results": [
        { "tool": "blob_put", "text": page, "failed": false },
        { "tool": "blob_put", "text": "refused", "failed": true },
    ] });
    kept(
        chain,
        thread,
        vec![
            turn(vec![uses("later", "blob_put", json!({}))]),
            back("g", "gather", results, true),
            back("later", "blob_put", json!({}), false),
        ],
    );
    let gathered = came_back("g", &[page]);
    let refused = GistTold::Refused {
        call: "g".into(),
        parts: vec![1],
    };
    assert_eq!(
        ends_told(chain, led()),
        [wrote, gathered, refused, quiet],
        "and of no call made after the post"
    );

    let to_now = Stretch {
        to: None,
        since: Since::Post(posted(thread, "b")),
        thread,
    };
    let (told, _) = between(chain, &[to_now], PageRequest::every());
    assert_eq!(told.last(), Some(&(0, frame)));
}

#[test]
fn a_refused_call_from_before_its_end_was_kept_is_told_refused_by_its_own_row() {
    let (world, thread) = answered_twice();
    let chain = &world.chain;
    world.mention("m3", "once more");
    schedule::turn_timed(
        &world,
        7,
        7_000,
        &[
            ("bad", "no_such_tool", json!({})),
            (
                "c",
                "post",
                json!({ "at": room_at("general"), "text": "Third." }),
            ),
        ],
    );
    let exec = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let led = || to_the_post(thread, Since::Post(posted(thread, "b")), "c");
    let refused = GistTold::Refused {
        call: "bad".into(),
        parts: Vec::new(),
    };
    assert!(ends_told(chain, led()).contains(&refused));
    crate::state::CALL_ENDS.remove(&exec, &(thread, "bad".into()));
    assert!(ends_told(chain, led()).contains(&refused));
}

#[test]
fn an_attachment_alone_is_a_post_and_its_gist_names_the_file_not_its_path() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "send the invoices", Some(WINDOW));
    let from = frames(chain, thread).len() as u64 + 1;
    let post = uses(
        "send",
        "post",
        json!({
            "at":{"resource":{"program":"chat","kind":"room","id":"general"}},
            "text":"", "owed":[37,45], "attachments":[{"path":"/shared/billing/May.pdf","content_type":"application/pdf"}]
        }),
    );
    kept(chain, thread, vec![turn(vec![post])]);
    let seen = told(chain, thread, from);
    let [
        GistTold::Posted { text, with, .. },
        GistTold::Ended { text: None, .. },
    ] = seen[0].as_slice()
    else {
        panic!("{seen:?}")
    };
    assert!(text.is_empty());
    assert_eq!(with.0.files, ["May.pdf"]);
    assert_eq!(with.0.owed, [37, 45]);
}
