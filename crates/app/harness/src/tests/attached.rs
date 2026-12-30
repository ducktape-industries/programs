//! What an agent is told of a file a message attaches: where to open it, whether it hears the message,
//! hears it handed on or reads it through the chat tools, or that files does not show it.
use super::pictures::{attached, last_content, let_go_of_its_root, mentioned, png, put, texts};
use super::*;

const SHEET: &str = "/chat/general/m1/prices.csv";
const SHOT: &str = "/chat/general/m1/shot.png";
const PLAN: &str = "/shared/plan.md";
const ELSEWHERE: &str = "/shared/from-another-network.json";

fn sheet(chain: &MockChain) -> (::conversations::Block, String) {
    let at = put(chain, SHEET, b"tea,3\n");
    let snapshot = abi::hex(at.digest());
    let told = format!(
        "[attached file prices.csv (files {SHEET} at snapshot {snapshot}): text/csv, 6 bytes]"
    );
    (attached(SHEET, at, "text/csv", 6), told)
}

fn posted(world: &World, text: &str, files: Vec<::conversations::Block>) {
    let mut blocks = ::conversations::parse_message(text);
    blocks.extend(files);
    let op = ::conversations::Op::Post {
        at: ::conversations::Address::in_thread(chat::room("general"), None),
        message_id: "files".into(),
        blocks,
        in_timeline: false,
    };
    let sent = world
        .chain
        .submit(signed(ADA), ::conversations::PROGRAM, &op);
    sent.unwrap();
}

#[test]
fn a_file_a_message_brings_is_heard_with_where_to_open_it() {
    let world = world();
    let (sheet, told) = sheet(&world.chain);
    mentioned(&world, vec![sheet]);
    let content = last_content(&world.chain);
    let heard = format!("look at this {told}");
    let is_told = texts(&content).iter().any(|text| text.contains(&heard));
    assert!(is_told, "{content:?}");
}

#[test]
fn the_chat_tools_read_each_file_with_where_to_open_it_or_that_files_does_not_show_it() {
    let world = super::schedule::schemed();
    let chain = &world.chain;
    let (sheet, sheet_told) = sheet(chain);
    let picture = png(2, 2);
    let shot = put(chain, SHOT, &picture);
    let plan = put(chain, PLAN, b"first");
    put(chain, PLAN, b"second");
    let_go_of_its_root(chain, plan);
    let never_here = BlobId::Sha256([7; 32]);
    let files = vec![
        sheet,
        attached(SHOT, shot, "image/png", picture.len()),
        attached(PLAN, plan, "text/markdown", 5),
        attached(ELSEWHERE, never_here, "application/json", 9),
    ];
    posted(&world, "the prices", files);
    let thread = world.opened("m2", "read the prices", Some(WINDOW));
    chain.at(3, 0);
    let room = json!({ "channel": "general" });
    let root = json!({ "channel": "general", "root": 1 });
    let calls = json!([
        tool_use("toolu_room", "chat_messages", room),
        tool_use("toolu_thread", "chat_thread", root),
        tool_use("toolu_find", "chat_search", json!({ "text": "prices" })),
    ]);
    model_says(chain, calls, "tool_use");
    chain.at(4, 0);
    let shot_told = format!(
        "[attached file shot.png (files {SHOT} at snapshot {}): image/png, {} bytes]",
        abi::hex(shot.digest()),
        picture.len()
    );
    let not_shown = |name: &str, kind: &str, path: &str| {
        format!(
            "[attached file {name}: {kind}, not in files at {path} as it was sent; ask for it again if you need it]"
        )
    };
    let told = [
        sheet_told,
        shot_told,
        not_shown("plan.md", "text/markdown, 5 bytes", PLAN),
        not_shown(
            "from-another-network.json",
            "application/json, 9 bytes",
            ELSEWHERE,
        ),
    ]
    .join(" ");
    for call in ["toolu_room", "toolu_thread", "toolu_find"] {
        let_call_run(chain, call);
        let (text, failed) = result_of(chain, thread, call);
        assert!(!failed, "{text}");
        assert!(text.contains(&told), "{call}: {text}");
    }
}

#[test]
fn a_message_handed_on_unanswered_still_says_where_its_picture_is() {
    let world = world();
    let chain = &world.chain;
    let picture = png(2, 2);
    let shot = put(chain, SHOT, &picture);
    let files = vec![attached(SHOT, shot, "image/png", picture.len())];
    let first = mentioned(&world, files);
    let renew = Op::NewThread { agent: world.agent };
    let second = chain.submit(signed(ADA), PROGRAM, &renew).unwrap();
    let second: u64 = abi::decode(&second).unwrap();
    chain.at(3, 0);
    let said = json!([{ "type": "text", "text": "Noted." }]);
    model_says(chain, said, "end_turn");
    assert!(thread_row(chain, first).closed);
    let told = frames(chain, second).into_iter().chain(held(chain, second));
    let told: Vec<String> = told
        .filter(|body| matches!(body, Body::Heard { .. }))
        .map(|body| body.text())
        .collect();
    let at = abi::hex(shot.digest());
    let opens = format!("[attached file shot.png (files {SHOT} at snapshot {at}): image/png");
    let [told] = &told[..] else {
        panic!("the message is handed on: {told:?}");
    };
    assert!(told.contains(&opens), "{told}");
}
