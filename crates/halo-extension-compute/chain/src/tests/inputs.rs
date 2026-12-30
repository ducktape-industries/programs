//! What a run's body names in files: read as the run is asked, so its computer is handed what files held
//! then however long it waited, and refused there and then where files holds no such thing.
use super::outputs::{head, with_files};
use super::*;

pub(super) fn changed(chain: &MockChain, changes: Vec<files::Change>) {
    let commit = files::Op::Commit {
        base: head(chain),
        message: "what a run is placed".into(),
        changes,
    };
    chain
        .submit(Origin::Signed(OTHER_KEY.to_vec()), files::PROGRAM, &commit)
        .unwrap();
}

pub(super) fn written(chain: &MockChain, path: &str, text: &str) -> Value {
    let body = text.as_bytes().to_vec();
    let size = body.len() as u64;
    let chunk = chain.put_blob(files::CHUNK, body).unwrap();
    let put = files::Change::Put {
        path: path.into(),
        exec: false,
        meta: Default::default(),
        content: files::Content::Chunks {
            size,
            chunks: vec![chunk],
        },
    };
    changed(chain, vec![put]);
    json!({ "sha256": abi::hex(chunk.digest()) })
}

fn placed(chain: &MockChain, id: u64) -> Value {
    let ask = match state(chain, id) {
        Some(State::Queued(queued)) => queued.ask,
        Some(State::Handed { call, .. }) => call.ask,
        other => panic!("run {id} is open: {other:?}"),
    };
    let run: Run = abi::decode(&ask).unwrap();
    serde_json::from_slice::<Value>(&run.body).unwrap()["inputs"].take()
}

fn naming(path: &str) -> String {
    let input = json!({ "path": "in", "files": { "path": path } });
    json!({ "command": ["true"], "inputs": [input] }).to_string()
}

#[test]
fn a_run_is_placed_the_file_it_named_as_it_stood_when_the_run_was_asked() {
    let World { chain, agent } = with_files();
    let first = written(&chain, "/shared/notes", "first");
    run_asking(
        &chain,
        agent,
        naming("/shared/notes").as_bytes(),
        &["host=z"],
        None,
        None,
    );
    let asked = json!([{ "path": "in", "chunks": [first] }]);
    assert_eq!(placed(&chain, 1), asked, "it waits for a computer");
    assert_eq!(held(&chain).len(), 1, "its chunk is held until it ends");

    written(&chain, "/shared/notes", "second");
    offered(&chain, OWNER_KEY, NODE, Some(offer(&["host=z"], false))).unwrap();
    assert_eq!(handed(&chain, 1), Some(NODE));
    assert_eq!(placed(&chain, 1), asked);
}

#[test]
fn a_folder_is_placed_as_every_file_under_it() {
    let World { chain, agent } = with_files();
    let one = written(&chain, "/shared/tools/one.py", "one");
    let two = written(&chain, "/shared/tools/lib/two.py", "two");
    written(&chain, "/shared/tools-old/three.py", "three");
    let folder = naming("/shared/tools");
    run_asking(&chain, agent, folder.as_bytes(), &[], None, None);
    let every = json!([
        { "path": "in/lib/two.py", "chunks": [two] },
        { "path": "in/one.py", "chunks": [one] },
    ]);
    assert_eq!(placed(&chain, 1), every);
}

#[test]
fn a_run_naming_what_files_does_not_hold_is_refused_as_it_is_asked() {
    let World { chain, agent } = with_files();
    written(&chain, "/shared/folder/one", "one");
    let link = files::Change::Symlink {
        path: "/shared/folder/link".into(),
        target: "/shared/elsewhere".into(),
    };
    changed(&chain, vec![link]);
    for (path, why) in [
        ("/shared/nothing", "files holds nothing at /shared/nothing"),
        ("/shared/folder", "/shared/folder/link in files is a link"),
        (
            "/shared/folder/link",
            "/shared/folder/link in files is a link",
        ),
    ] {
        let refused = refused(&chain, agent, naming(path));
        assert!(refused.contains(why), "{refused}");
    }
    assert_eq!(state(&chain, 1), None, "a refused run is never queued");
}

fn refused(chain: &MockChain, agent: u64, body: String) -> String {
    let op = Op::Run {
        body: body.into_bytes(),
        want: Want::default(),
        every: 0,
        keep: "/shared/x".into(),
        deliver: heard_tag(),
        wait: None,
        unclaimed: None,
    };
    ask(chain, agent, op);
    caller(chain).0.pop().unwrap().unwrap_err().message
}

#[test]
fn a_run_no_computer_could_start_is_refused_as_it_is_asked() {
    let World { chain, agent } = with_files();
    offered(&chain, OWNER_KEY, NODE, Some(offer(&[], false))).unwrap();
    let branch = json!({ "repo": "tools", "commit": "refs/heads/main" });
    let inputs = json!([{ "path": "tools", "forge": branch }]);
    let named_by_branch = json!({ "command": ["true"], "inputs": inputs });
    let elsewhere = json!({ "command": ["true"], "workdir": "../elsewhere" });
    for (body, why) in [
        (named_by_branch, "\"refs/heads/main\" is no full object id"),
        (elsewhere, "../elsewhere reaches outside"),
    ] {
        let refused = refused(&chain, agent, body.to_string());
        assert!(refused.contains(why), "{refused}");
    }
    assert_eq!(state(&chain, 1), None, "no computer is handed it");
}
