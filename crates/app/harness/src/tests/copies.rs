//! A file an agent runs by is read outside the block ahead of the frame that needs it, here once
//! storages alone have its bytes: harness keeps that copy until the file changes, and where it did
//! not read says why. A tool that takes a file's bytes waits for them the same way.
use super::*;
use crate::copies::{COPIES, Copy, Taken};

const BOARD: &str = "/shared/board.md";
const NOTES: &str = "/shared/board";

pub(super) fn chunk(bytes: &[u8]) -> BlobId {
    ::program::blob_id(::program::HashKind::Sha256, files::CHUNK, bytes).unwrap()
}

pub(super) fn files_are_asked(chain: &MockChain) -> bool {
    let reads = chain.reads();
    reads.iter().any(|(_, open)| open.target == files::PROGRAM)
}

pub(super) fn files_answer(chain: &MockChain) {
    while files_are_asked(chain) {
        chain.answer_reads().unwrap();
    }
}

fn copy(chain: &MockChain, path: &str) -> Copy {
    let host = chain.host(&harness());
    let ctx = host.exec(::program::MockHost::env(harness()));
    let kept = COPIES.get(&ctx, &path.to_owned()).unwrap();
    kept.expect("harness took this file")
}

fn holds(chain: &MockChain, body: BlobId) -> bool {
    let host = chain.host(&harness()).borrow();
    host.lines.values().any(|held| *held == body)
}

fn opens_with(chain: &MockChain, paths: &[&str]) {
    let opening = format!("+++\nopens_with = {paths:?}\n");
    let settings = md(&scout()).replacen("+++\n", &opening, 1);
    commit(chain, ADA, CONFIG, &settings);
}

fn hears(world: &World, id: &str, text: &str) {
    world.post_owing(ADA, "general", id, &format!("<@{}> {text}", world.agent));
}

fn read_at(chain: &MockChain, path: &str) -> String {
    let asked = files::Query::Read {
        path: path.into(),
        at: None,
        offset: 0,
        len: u64::MAX,
    };
    let files::Reply::Contents(contents) = chain.query(files::PROGRAM, &asked).unwrap() else {
        panic!("files answers a read")
    };
    String::from_utf8(contents.bytes).unwrap()
}

#[test]
fn settings_storages_alone_have_are_read_before_the_message_is_heard_and_once_until_they_change() {
    let world = world();
    let chain = &world.chain;
    chain.stow_away(&chunk(md(&scout()).as_bytes()));
    hears(&world, "m1", "hello");
    assert!(files_are_asked(chain));
    assert!(
        world.threads().is_empty(),
        "nobody hears on settings not read"
    );

    files_answer(chain);
    world.answered();
    assert_eq!(world.threads().len(), 1);
    chain.at(2, 0);
    learn(chain, Some(WINDOW));
    let (request, _) = open_request(chain);
    let sent = provider_body(chain, &request).to_string();
    assert!(sent.contains("Keep notes in /shared."), "{sent}");
    let first = copy(chain, CONFIG);

    hears(&world, "m2", "again");
    assert!(!files_are_asked(chain), "the copy is still this file's");

    let edited = Config {
        system: "Keep notes in /home/Ada.".into(),
        ..scout()
    };
    commit(chain, ADA, CONFIG, &md(&edited));
    chain.stow_away(&chunk(md(&edited).as_bytes()));
    hears(&world, "m3", "and now?");
    assert!(files_are_asked(chain));
    files_answer(chain);
    let second = copy(chain, CONFIG);
    assert_ne!(second.file, first.file);
    let (Taken::Kept(old), Taken::Kept(new)) = (first.taken, second.taken) else {
        panic!("both read")
    };
    let kept = holds(chain, new) && !holds(chain, old);
    assert!(kept, "one copy of a path is kept");
}

#[test]
fn settings_no_storage_answers_are_told_with_its_reason_and_asked_for_again_with_the_next_message()
{
    let world = world();
    let chain = &world.chain;
    let settings = md(&scout());
    chain.stow_away(&chunk(settings.as_bytes()));
    chain.drop_blob(&chunk(settings.as_bytes()));
    hears(&world, "m1", "hello");
    files_answer(chain);
    let Taken::Failed { why, .. } = copy(chain, CONFIG).taken else {
        panic!("nobody has these bytes")
    };
    let thread = world.threads()[0].id;
    let told = notices(chain, thread);
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(
        told[0].contains(CONFIG) && told[0].contains(&why),
        "{told:?}"
    );
    assert!(called(chain).is_empty(), "no model is asked");

    chain.put_blob(files::CHUNK, settings.into_bytes()).unwrap();
    hears(&world, "m2", "hello again");
    files_answer(chain);
    let (_, asked) = open_request(chain);
    assert_eq!(super::path(&asked), model_wire::model_path(MODEL));
    assert_eq!(notices(chain, thread).len(), 1);
}

#[test]
fn settings_changed_while_a_conversation_works_are_read_as_it_comes_to_rest() {
    let world = world();
    let chain = &world.chain;
    let current = world.opened("m1", "hello", Some(WINDOW));
    let keeping = md(&scout()).replacen("+++\n", "+++\nkeep_at_work = 2\n", 1);
    commit(chain, ADA, CONFIG, &keeping);
    chain.stow_away(&chunk(keeping.as_bytes()));
    chain.at(3, 0);
    accounts::says_as(chain, current, "a");
    assert!(files_are_asked(chain));
    files_answer(chain);
    assert_eq!(room_for_work::told(chain, current), [(0, 2)]);
}

#[test]
fn a_file_that_opens_the_prompt_is_read_before_the_request_it_opens() {
    let world = world();
    let chain = &world.chain;
    commit(chain, ADA, BOARD, "Open with the board.\n");
    opens_with(chain, &[BOARD]);
    chain.stow_away(&chunk(b"Open with the board.\n"));
    world.opened_owing("m1", "hello", Some(WINDOW));
    assert!(called(chain).is_empty(), "the request waits for its file");
    files_answer(chain);
    world.answered();
    let (request, _) = open_request(chain);
    let sent = provider_body(chain, &request).to_string();
    assert!(sent.contains("Open with the board."), "{sent}");
}

#[test]
fn a_file_changed_while_a_turn_takes_it_is_taken_again_as_it_is_now() {
    let world = world();
    let chain = &world.chain;
    let (first, second) = ("Open with the board.\n", "Open with the new board.\n");
    commit(chain, ADA, BOARD, first);
    opens_with(chain, &[BOARD]);
    chain.stow_away(&chunk(first.as_bytes()));
    world.opened_owing("m1", "hello", Some(WINDOW));
    assert!(files_are_asked(chain));
    commit(chain, ADA, BOARD, second);
    chain.stow_away(&chunk(second.as_bytes()));
    files_answer(chain);
    world.answered();
    let (request, _) = open_request(chain);
    let sent = provider_body(chain, &request).to_string();
    assert!(sent.contains("Open with the new board."), "{sent}");
}

#[test]
fn a_file_that_did_not_read_leaves_the_copy_of_one_whose_path_begins_as_its_own() {
    let world = world();
    let chain = &world.chain;
    commit(chain, ADA, BOARD, "Open with the board.\n");
    commit(chain, ADA, NOTES, "And with the notes.\n");
    opens_with(chain, &[BOARD, NOTES]);
    chain.stow_away(&chunk(b"Open with the board.\n"));
    chain.stow_away(&chunk(b"And with the notes.\n"));
    chain.drop_blob(&chunk(b"And with the notes.\n"));
    world.opened_owing("m1", "hello", Some(WINDOW));
    files_answer(chain);
    assert!(matches!(copy(chain, NOTES).taken, Taken::Failed { .. }));
    let Taken::Kept(board) = copy(chain, BOARD).taken else {
        panic!("a storage has the board")
    };
    assert!(holds(chain, board));
}

#[test]
fn a_tool_that_takes_a_files_bytes_waits_for_the_storage_that_has_them() {
    let world = super::schedule::schemed();
    let chain = &world.chain;
    commit(chain, ADA, BOARD, "one\n");
    chain.stow_away(&chunk(b"one\n"));
    let thread = world.opened("m1", "edit the board", Some(WINDOW));
    let put = json!({ "kind": "part", "source": BOARD });
    let edit = json!({ "path": BOARD, "edits": [{ "append": "two\n" }] });
    let calls = [("b1", "blob_put", put), ("c1", "files_edit", edit)];
    blob_put::ran(chain, 3, &calls);
    assert_eq!(blob_put::json_of(chain, thread, "b1")["size"], 4);
    let (edited, failed) = result_of(chain, thread, "c1");
    assert!(!failed, "{edited}");
    assert_eq!(read_at(chain, BOARD), "one\ntwo\n");
}

#[test]
fn an_edit_of_a_file_that_changes_while_it_is_read_applies_to_what_it_holds_then() {
    let world = super::schedule::schemed();
    let chain = &world.chain;
    commit(chain, ADA, BOARD, "one\n");
    chain.stow_away(&chunk(b"one\n"));
    let thread = world.opened("m1", "edit the board", Some(WINDOW));
    let edit = json!({ "path": BOARD, "edits": [{ "append": "two\n" }] });
    blob_put::made(chain, 3, &[("c1", "files_edit", edit)]);
    assert!(files_are_asked(chain));
    commit(chain, ADA, BOARD, "three\n");
    files_answer(chain);
    let (edited, failed) = result_of(chain, thread, "c1");
    assert!(!failed, "{edited}");
    assert_eq!(read_at(chain, BOARD), "three\ntwo\n");
}

#[test]
fn an_edit_of_a_file_that_changes_once_it_was_read_is_refused_and_changes_nothing() {
    let world = super::schedule::schemed();
    let chain = &world.chain;
    commit(chain, ADA, BOARD, "one\n");
    chain.stow_away(&chunk(b"one\n"));
    let thread = world.opened("m1", "edit the board", Some(WINDOW));
    let edit = json!({ "path": BOARD, "edits": [{ "append": "two\n" }] });
    blob_put::made(chain, 3, &[("c1", "files_edit", edit)]);
    let mut asked = chain.reads().into_iter();
    let of_files = asked.find(|(_, open)| open.target == files::PROGRAM);
    let (read, _) = of_files.expect("the edit reads the board");
    chain.answer_read(read).unwrap();
    commit(chain, ADA, BOARD, "three\n");
    chain.ready_read(read).unwrap();
    files_answer(chain);
    let (why, failed) = result_of(chain, thread, "c1");
    assert!(failed && why.contains(code::STALE), "{why}");
    assert_eq!(read_at(chain, BOARD), "three\n");
}

#[test]
fn a_tool_whose_file_no_storage_answers_ends_with_the_reason_and_changes_nothing() {
    let world = super::schedule::schemed();
    let chain = &world.chain;
    let before = commit(chain, ADA, BOARD, "one\n");
    chain.stow_away(&chunk(b"one\n"));
    chain.drop_blob(&chunk(b"one\n"));
    let thread = world.opened("m1", "edit the board", Some(WINDOW));
    let edit = json!({ "path": BOARD, "edits": [{ "append": "two\n" }] });
    blob_put::made(chain, 3, &[("c1", "files_edit", edit)]);
    assert!(files_are_asked(chain));
    files_answer(chain);
    let (why, failed) = result_of(chain, thread, "c1");
    assert!(failed, "{why}");
    let files::Reply::Head(Some(head)) = chain.query(files::PROGRAM, &files::Query::Head).unwrap()
    else {
        panic!("files has a head")
    };
    assert_eq!(head.id, before);
}

#[test]
fn bytes_that_are_not_the_files_are_refused_whoever_answers_them() {
    let world = world();
    let chain = &world.chain;
    let settings = chunk(md(&scout()).as_bytes());
    chain.stow_away(&settings);
    let mut held = chain.host(files::PROGRAM).borrow().blobs[&settings].clone();
    std::rc::Rc::make_mut(&mut held).body.make_ascii_uppercase();
    chain.drop_blob(&settings);
    let host = chain.host(files::PROGRAM);
    host.borrow_mut().blobs.insert(settings, held);
    hears(&world, "m1", "hello");
    files_answer(chain);
    let Taken::Failed { code, .. } = copy(chain, CONFIG).taken else {
        panic!("a copy holds only the file's own bytes")
    };
    assert_eq!(code, ::program::code::CORRUPT);
    assert!(called(chain).is_empty(), "no model is asked");
}
