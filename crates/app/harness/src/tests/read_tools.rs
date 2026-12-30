use super::*;
use ::program::Work;

const HAY: &str = "hay\n";
const NEEDLE: &str = "a needle\n";

pub(super) fn stacked(chain: &MockChain, files: usize) {
    stacked_with(chain, files, NEEDLE);
}

fn stacked_with(chain: &MockChain, files: usize, needle: &str) {
    let chunk = |text: &str| {
        let id = chain.put_blob(files::CHUNK, text.as_bytes().to_vec());
        (id.unwrap(), text.len() as u64)
    };
    let put = |path: String, (chunk, size): (BlobId, u64)| files::Change::Put {
        path,
        exec: false,
        meta: Default::default(),
        content: files::Content::Chunks {
            size,
            chunks: vec![chunk],
        },
    };
    let hay = chunk(HAY);
    let mut changes: Vec<files::Change> = (1..files)
        .map(|n| put(format!("/shared/stack/{n:04}.txt"), hay))
        .collect();
    changes.push(put("/shared/stack/needle.txt".into(), chunk(needle)));
    let commit = files::Op::Commit {
        base: None,
        message: "a stack".into(),
        changes,
    };
    chain.submit(signed(ADA), files::PROGRAM, &commit).unwrap();
}

fn recording_work(files: usize) -> (Work, Work) {
    let world = super::schedule::schemed();
    let chain = &world.chain;
    stacked(chain, files);
    let thread = world.opened("m1", "find the needle", Some(WINDOW));
    chain.at(3, 0);
    let input = json!({ "pattern": "needle", "prefix": "/shared/stack/" });
    let grep = tool_use("toolu_g", "files_grep", input);
    let held_open = json!({ "pattern": "hay", "prefix": "/shared/stack/" });
    let held_open = tool_use("toolu_h", "files_grep", held_open);
    model_says(chain, json!([grep, held_open]), "tool_use");
    world.mention("m2", "is it there?");
    chain.at(4, 0);
    let reads_of_the_grep = || {
        chain
            .reads()
            .into_iter()
            .filter(|(_, open)| reads_call(open, "toolu_g"))
            .map(|(id, _)| id)
            .collect::<Vec<_>>()
    };
    for id in reads_of_the_grep() {
        chain.answer_read(id).unwrap();
    }
    for program in [files::PROGRAM, PROGRAM] {
        chain.host(program).borrow_mut().work = Work::default();
    }
    for id in reads_of_the_grep() {
        chain.ready_read(id).unwrap();
    }
    let work = |program: &str| chain.host(program).borrow().work;
    let recorded = (work(files::PROGRAM), work(PROGRAM));
    let (text, failed) = result_of(chain, thread, "toolu_g");
    assert!(!failed, "{text}");
    assert!(text.contains("/shared/stack/needle.txt"), "{text}");
    recorded
}

#[test]
fn the_frame_that_records_a_grep_reads_no_file_and_costs_the_same_over_a_thousand_files_as_over_one()
 {
    let (files_one, harness_one) = recording_work(1);
    let (files_many, harness_many) = recording_work(1000);
    assert_eq!(
        files_many,
        Work::default(),
        "the frame that records a grep over 1000 files asks files nothing"
    );
    assert_eq!(
        files_one,
        Work::default(),
        "the frame that records a grep over 1 file asks files nothing"
    );
    assert_eq!(
        harness_one, harness_many,
        "harness's own work in that frame does not grow with the files the grep read"
    );
}

fn too_large() -> Vec<u8> {
    let error = json!({
        "type": "error",
        "error": { "type": "request_too_large", "message": "Request exceeds the maximum allowed number of bytes." },
    });
    response(413, error)
}

fn grepped(world: &World) -> u64 {
    let chain = &world.chain;
    stacked(chain, 3);
    let thread = world.opened("m1", "find the needle", Some(WINDOW));
    chain.at(3, 0);
    let input = json!({ "pattern": "needle", "prefix": "/shared/stack/" });
    let grep = tool_use("toolu_g", "files_grep", input);
    model_says(chain, json!([grep]), "tool_use");
    chain.at(4, 0);
    let_call_run(chain, "toolu_g");
    thread
}

fn read_seq(chain: &MockChain, thread: u64) -> u64 {
    let at = frames(chain, thread)
        .iter()
        .position(|body| matches!(body, Body::Read { .. }))
        .expect("the read is recorded");
    at as u64 + 1
}

fn read_of(chain: &MockChain, thread: u64) -> (BlobId, u64, u64) {
    frames(chain, thread)
        .into_iter()
        .chain(held(chain, thread))
        .find_map(|body| match body {
            Body::Read { blob, len, at, .. } => Some((blob, len, at)),
            _ => None,
        })
        .expect("the grep's result is a read")
}

fn sends(row: &Called, blob: &BlobId) -> bool {
    row.parts().iter().any(|part| part == blob)
}

#[test]
fn a_read_result_goes_to_the_model_as_its_own_blob_after_the_height_it_was_read_at() {
    let world = super::schedule::schemed();
    let chain = &world.chain;
    let thread = grepped(&world);
    let (blob, _, at) = read_of(chain, thread);
    let (asked, _) = open_request(chain);
    assert!(
        sends(&asked, &blob),
        "the result's blob is a part of the request as it was put"
    );
    let sent = body(chain, &asked).to_string();
    assert!(sent.contains(&format!("read at h{at}: ")), "{sent}");
    assert!(sent.contains("/shared/stack/needle.txt"), "{sent}");
    chain.at(5, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Found it." }]),
        "end_turn",
    );
    world.mention("m2", "again");
    assert!(
        thread_row(chain, thread).tail_from > 3,
        "the result sits in a sealed message"
    );
    let (again, _) = open_request(chain);
    assert!(
        sends(&again, &blob),
        "a sealed message sends the result's blob too"
    );
    let resent = body(chain, &again).to_string();
    assert!(resent.contains("/shared/stack/needle.txt"), "{resent}");
}

#[test]
fn thread_read_reads_a_read_results_words_from_its_blob() {
    let world = super::schedule::schemed();
    let chain = &world.chain;
    let thread = grepped(&world);
    let (_, _, at) = read_of(chain, thread);
    chain.at(5, 0);
    let call = tool_use(
        "toolu_r",
        "thread_read",
        json!({ "frame": read_seq(chain, thread) }),
    );
    model_says(chain, json!([call]), "tool_use");
    chain.at(6, 0);
    let_call_run(chain, "toolu_r");
    let (read, failed) = result_of(chain, thread, "toolu_r");
    assert!(!failed, "{read}");
    let read: Value = serde_json::from_str(&read).unwrap();
    let text = read["text"].as_str().unwrap();
    assert!(text.contains(&format!("read at h{at}: {{")), "{text}");
    assert!(text.contains("/shared/stack/needle.txt"), "{text}");
}

#[test]
fn a_read_result_a_request_is_too_large_with_is_left_out_as_a_note_and_its_blob_goes_no_more() {
    let world = super::schedule::schemed();
    let chain = &world.chain;
    let thread = grepped(&world);
    let (blob, len, _) = read_of(chain, thread);
    let (refused, _) = open_request(chain);
    assert!(sends(&refused, &blob));
    chain.at(5, 0);
    answer(chain, &refused, Answer::Output(too_large()));
    let (asked, _) = open_request(chain);
    assert!(
        !sends(&asked, &blob),
        "the request asked again leaves the result's blob out"
    );
    let sent = body(chain, &asked).to_string();
    let note = format!(
        "left out of your context: frame {} is {len} bytes, too large",
        read_seq(chain, thread)
    );
    assert!(sent.contains(&note), "{sent}");
    let Reply::Withheld(left_out) = chain.query(PROGRAM, &Query::Withheld { thread }).unwrap()
    else {
        panic!()
    };
    let seq = read_seq(chain, thread);
    assert_eq!(left_out, [WithheldFrame { seq, size: len }]);
}

#[test]
fn with_no_member_serving_reads_a_read_tool_fails_at_once_saying_so() {
    let world = super::schedule::schemed();
    let chain = &world.chain;
    let thread = world.opened("m1", "find the needle", Some(WINDOW));
    chain.serve_reads(false);
    chain.at(3, 0);
    let grep = tool_use("toolu_g", "files_grep", json!({ "pattern": "needle" }));
    model_says(chain, json!([grep]), "tool_use");
    assert!(chain.reads().is_empty(), "nothing waits on a member");
    let (text, failed) = result_of(chain, thread, "toolu_g");
    assert!(failed, "{text}");
    assert!(text.contains("no member node serves reads"), "{text}");
}

#[test]
fn a_read_result_is_held_by_its_frame_and_reads_the_same_once_its_conversation_lets_go() {
    let world = super::schedule::schemed();
    let chain = &world.chain;
    let thread = grepped(&world);
    let (blob, _, _) = read_of(chain, thread);
    let said = result_of(chain, thread, "toolu_g");
    let at = (thread, read_seq(chain, thread));
    let by_its_frame = [crate::state::FRAMES.read_line(&at)];
    assert_eq!(
        holding(chain, &blob),
        by_its_frame,
        "its frame holds the result, and the call that ended no more"
    );
    let host = chain.host(PROGRAM);
    {
        let exec = host.exec(::program::MockHost::env(PROGRAM));
        let mut row = crate::state::THREADS.get(&exec, &thread).unwrap().unwrap();
        crate::turns::let_go(&exec, &mut row).unwrap();
    }
    assert_eq!(holding(chain, &blob), by_its_frame);
    assert_eq!(result_of(chain, thread, "toolu_g"), said);
}

#[test]
fn a_read_that_lands_after_its_conversation_closed_is_held_on_no_line() {
    let world = super::schedule::schemed();
    let chain = &world.chain;
    let thread = world.opened("m1", "find the needle", Some(WINDOW));
    chain.at(3, 0);
    let grep = tool_use("toolu_g", "files_grep", json!({ "pattern": "needle" }));
    model_says(chain, json!([grep]), "tool_use");
    chain.at(4, 0);
    chain
        .submit(signed(ADA), PROGRAM, &Op::Close { thread })
        .unwrap();
    let blob = read_back(chain, "toolu_g");
    let held = holding(chain, &blob);
    assert!(
        held.is_empty(),
        "a read whose conversation closed is held on no line: {held:?}"
    );
    let (text, failed) = result_of(chain, thread, "toolu_g");
    assert!(failed, "{text}");
    assert!(
        text.contains("the thread closed before the call ran"),
        "{text}"
    );
}

#[test]
fn thread_search_finds_words_only_a_read_results_blob_holds() {
    let world = super::schedule::schemed();
    let chain = &world.chain;
    let thread = grepped(&world);
    chain.at(5, 0);
    let pattern = "/shared/stack/needle.txt";
    let call = tool_use("toolu_s", "thread_search", json!({ "pattern": pattern }));
    model_says(chain, json!([call]), "tool_use");
    chain.at(6, 0);
    let_call_run(chain, "toolu_s");
    let (said, failed) = result_of(chain, thread, "toolu_s");
    assert!(!failed, "{said}");
    let said: Value = serde_json::from_str(&said).unwrap();
    let in_the_read = said["hits"]
        .as_array()
        .unwrap()
        .iter()
        .any(|hit| hit["frame"] == read_seq(chain, thread));
    assert!(in_the_read, "the grep's result is searched: {said}");
}

#[test]
fn a_window_too_small_leaves_out_the_read_whose_blob_is_largest_though_its_frame_says_little() {
    let world = super::schedule::schemed();
    let chain = &world.chain;
    stacked_with(chain, 12, &NEEDLE.repeat(2000));
    let thread = world.opened("m1", "find the needles", Some(WINDOW));
    chain.at(3, 0);
    let grep = json!({ "pattern": "needle", "prefix": "/shared/stack/", "mode": "lines", "limit": 100000 });
    let grep = tool_use("toolu_g", "files_grep", grep);
    let list = tool_use("toolu_l", "network_accounts", json!({}));
    model_says(chain, json!([grep, list]), "tool_use");
    let_call_run(chain, "toolu_g");
    chain.at(4, 0);
    let_call_run(chain, "toolu_l");
    let (blob, len, _) = read_of(chain, thread);
    let (listed, failed) = result_of(chain, thread, "toolu_l");
    assert!(!failed, "{listed}");
    let mark = crate::reading::mark(&blob).len();
    let weighs = (listed.len() > mark * 2) && (len > listed.len() as u64 * 2);
    assert!(
        weighs,
        "the listing outweighs the read's mark, and the read's blob the listing: {} {} {len}",
        mark,
        listed.len()
    );
    let seq = frames(chain, thread)
        .iter()
        .position(|body| matches!(body, Body::Read { .. }))
        .unwrap() as u64
        + 1;
    chain.at(5, 0);
    refused_as_too_long(chain);
    chain.at(6, 0);
    summarized(chain, "Ada asked for the needles.");
    chain.at(7, 0);
    refused_as_too_long(chain);
    let Reply::Withheld(left_out) = chain.query(PROGRAM, &Query::Withheld { thread }).unwrap()
    else {
        panic!()
    };
    assert_eq!(left_out, [WithheldFrame { seq, size: len }]);
    let told = notices(chain, thread);
    assert!(
        told.last()
            .unwrap()
            .starts_with("the result of files_grep call toolu_g alone does not fit"),
        "{told:?}"
    );
}

#[test]
fn a_receipted_read_arrives_as_blob_backed_new_input_not_a_second_tool_result() {
    let world = super::schedule::schemed();
    let chain = &world.chain;
    stacked(chain, 3);
    let thread = world.opened("m1", "find the needle", Some(WINDOW));
    chain.at(3, 0);
    let grep = tool_use(
        "toolu_late",
        "files_grep",
        json!({
            "pattern": "needle", "prefix": "/shared/stack/",
        }),
    );
    model_says(chain, json!([grep]), "tool_use");
    chain.at(4, 0);
    let (ticket, _) = chain
        .reads()
        .into_iter()
        .find(|(_, row)| reads_call(row, "toolu_late"))
        .expect("the read was assigned");
    chain.answer_read(ticket).unwrap();
    world.mention("m2", "anything yet?");
    chain.at(5, 0);
    assert!(
        frames(chain, thread)
            .iter()
            .any(|body| matches!(body, Body::Receipt { call, .. } if call == "toolu_late"))
    );
    let said = json!([{ "type": "text", "text": "Waiting for the grep." }]);
    model_says(chain, said, "end_turn");
    assert_eq!(thread_row(chain, thread).asking, Asking::Idle);
    chain.at(6, 0);
    chain.ready_read(ticket).unwrap();
    assert_eq!(
        called(chain).len(),
        1,
        "a read arriving while idle starts the next ask without a settle window"
    );
    let (blob, len, at) = frames(chain, thread)
        .into_iter()
        .find_map(|body| match body {
            Body::Read {
                call,
                blob,
                len,
                at,
                ..
            } if call == "toolu_late" => Some((blob, len, at)),
            _ => None,
        })
        .expect("the late read is new input");
    assert!(len > 0);
    assert_eq!(at, 4);
    let (asked, _) = open_request(chain);
    assert!(
        sends(&asked, &blob),
        "the late read stays its own request part"
    );
    let sent = provider_body(chain, &asked);
    let messages = sent["messages"].as_array().unwrap();
    let last = messages.last().unwrap();
    assert_eq!(last["role"], "user");
    let blocks = last["content"].as_array().unwrap();
    assert!(
        blocks.iter().all(|block| block["type"] != "tool_result"),
        "{last}"
    );
    let text = last["content"][0]["text"].as_str().unwrap();
    assert!(
        text.starts_with("Result of tool call toolu_late (files_grep), which asked {"),
        "{text}"
    );
    assert!(text.contains("read at h4:"), "{text}");
    assert!(text.contains("/shared/stack/needle.txt"), "{text}");
    let answers = messages
        .iter()
        .flat_map(|message| message["content"].as_array().unwrap())
        .filter(|block| block["type"] == "tool_result" && block["tool_use_id"] == "toolu_late")
        .collect::<Vec<_>>();
    assert_eq!(
        answers.len(),
        1,
        "the receipt is the call's sole tool_result"
    );
}

#[test]
fn a_group_sealed_before_its_reads_were_checked_is_sealed_again_once_and_names_a_bad_part() {
    let world = super::schedule::schemed();
    let chain = &world.chain;
    let thread = grepped(&world);
    chain.at(5, 0);
    let said = |text: &str| json!([{ "type": "text", "text": text }]);
    model_says(chain, said("Found it."), "end_turn");
    chain.at(6, 0);
    world.mention("m2", "and now?");
    chain.at(7, 0);
    model_says(chain, said("Still found."), "end_turn");
    let (blob, _, _) = read_of(chain, thread);
    let mut bad = chain.host(PROGRAM).borrow().blobs[&blob].clone();
    std::rc::Rc::make_mut(&mut bad).body = b"raw\ncontrol".to_vec();
    chain.drop_blob(&blob);
    chain.host(PROGRAM).borrow_mut().blobs.insert(blob, bad);
    let unchecked = crate::state::SPLICES_CHECKED.key(&thread);
    let marked = chain.host(PROGRAM).borrow_mut().state.remove(&unchecked);
    assert!(marked.is_some(), "the thread's splices were marked checked");
    chain.at(8, 0);
    world.mention("m3", "once more");
    let (request, _) = open_request(chain);
    assert!(
        !sends(&request, &blob),
        "the unchecked part is sealed again"
    );
    let sent = body(chain, &request).to_string();
    let hex = abi::hex(blob.digest());
    assert!(
        sent.contains(&format!("request part {hex} left out")),
        "{sent}"
    );
}
