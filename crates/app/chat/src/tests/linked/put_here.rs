//! The files an app puts for its account's own message, beside files itself on a network founded
//! with chat's root: each is its uploader's alone to write and the program's they name to take it
//! out, so it goes once the message names it no more, whoever made it so.
use super::taken_out::{beside_files, standing};
use super::*;

const PLAN: &str = "plan.txt";

fn files_head(chain: &MockChain) -> crate::BlobId {
    let files::Reply::Head(Some(head)) = chain.query(files::PROGRAM, &files::Query::Head).unwrap()
    else {
        panic!("files keeps a commit");
    };
    head.id
}

fn put(chain: &MockChain, key: &[u8], message: &str, name: &str, by: Option<&str>) -> Block {
    let path = format!("/chat/quiet/{message}/{name}");
    let bytes = name.as_bytes().to_vec();
    let size = bytes.len() as u64;
    let chunk = chain.put_blob(files::CHUNK, bytes).unwrap();
    let mut meta = BTreeMap::from([(files::PUT_FOR.to_owned(), message.to_owned())]);
    meta.extend(by.map(|program| (files::TAKEN_OUT_BY.to_owned(), program.to_owned())));
    let commit = files::Op::Commit {
        base: None,
        message: format!("Attach {name}"),
        changes: vec![files::Change::Put {
            path: path.clone(),
            exec: false,
            meta,
            content: files::Content::Chunks {
                size,
                chunks: vec![chunk],
            },
        }],
    };
    let made = chain.submit(signed(key), files::PROGRAM, &commit).unwrap();
    let crate::BlobId::Sha256(snapshot) = abi::decode(&made).unwrap() else {
        panic!("a snapshot is named by its sha256");
    };
    Block::Attachment(Attachment {
        path,
        snapshot,
        name: name.into(),
        size,
        content_type: "text/plain".into(),
    })
}

fn say(chain: &MockChain, key: &[u8], id: &str, blocks: Vec<Block>) {
    write(chain, key, &posted("quiet", id, blocks)).unwrap();
}

fn author_deletes(chain: &MockChain, key: &[u8], id: &str) {
    let delete = conversations::Op::Delete {
        resource: room("quiet"),
        seq: by_id(chain, id).seq,
    };
    write(chain, key, &delete).unwrap();
    assert!(by_id(chain, id).deleted);
}

fn rooms_owner_deletes(chain: &MockChain, id: &str) {
    let delete = Op::DeleteMessage {
        channel_id: "quiet".into(),
        seq: by_id(chain, id).seq,
    };
    chain.submit(signed(ADA), crate::PROGRAM, &delete).unwrap();
    assert!(by_id(chain, id).deleted);
}

fn refused(chain: &MockChain, id: &str) -> Vec<Vec<String>> {
    let asked = conversations::Query::Refused {
        message_id: id.into(),
    };
    let conversations::Reply::Refused(refused) =
        chain.query(conversations::PROGRAM, &asked).unwrap()
    else {
        panic!("Refused answers what was refused");
    };
    refused.into_iter().map(|one| one.files).collect()
}

fn remove(chain: &MockChain, by: Origin, path: &str) -> Result<Vec<u8>, Error> {
    let commit = files::Op::Commit {
        base: Some(files_head(chain)),
        message: "not theirs".into(),
        changes: vec![files::Change::Remove { path: path.into() }],
    };
    chain.submit(by, files::PROGRAM, &commit)
}

#[test]
fn a_persons_file_goes_with_the_message_they_or_the_rooms_owner_deletes() {
    let chain = beside_files();
    for (key, id) in [(ADA, "m1"), (BO, "m2"), (BO, "m3")] {
        let file = put(&chain, key, id, PLAN, Some(conversations::PROGRAM));
        say(&chain, key, id, vec![file]);
    }
    assert_eq!(standing(&chain).len(), 3);
    author_deletes(&chain, ADA, "m1");
    author_deletes(&chain, BO, "m2");
    assert_eq!(standing(&chain), ["/chat/quiet/m3/plan.txt"]);
    rooms_owner_deletes(&chain, "m3");
    assert!(standing(&chain).is_empty());
    for id in ["m1", "m2", "m3"] {
        assert!(refused(&chain, id).is_empty(), "{id}");
    }
}

#[test]
fn an_edit_takes_out_the_persons_file_it_drops_and_leaves_the_other() {
    let chain = beside_files();
    let taker = Some(conversations::PROGRAM);
    let plan = put(&chain, BO, "m1", PLAN, taker);
    let notes = put(&chain, BO, "m1", "notes.txt", taker);
    say(&chain, BO, "m1", vec![plan, notes.clone()]);
    let edit = conversations::Op::Edit {
        resource: room("quiet"),
        seq: by_id(&chain, "m1").seq,
        blocks: vec![notes],
        base_rev: None,
    };
    write(&chain, BO, &edit).unwrap();
    assert_eq!(standing(&chain), ["/chat/quiet/m1/notes.txt"]);
}

#[test]
fn a_file_whose_uploader_named_nobody_to_take_it_out_stays_and_the_message_says_so() {
    let chain = beside_files();
    let file = put(&chain, ADA, "m1", PLAN, None);
    say(&chain, ADA, "m1", vec![file]);
    author_deletes(&chain, ADA, "m1");
    assert_eq!(standing(&chain), ["/chat/quiet/m1/plan.txt"]);
    assert_eq!(
        refused(&chain, "m1"),
        [vec!["/chat/quiet/m1/plan.txt".to_owned()]]
    );
}

#[test]
fn nobody_but_its_uploader_and_whom_they_named_writes_a_persons_file() {
    let chain = beside_files();
    let path = "/chat/quiet/m1/plan.txt";
    put(&chain, ADA, "m1", PLAN, Some(conversations::PROGRAM));
    for other in [signed(BO), Origin::Program(attribution::PROGRAM.into())] {
        let refusal = remove(&chain, other, path);
        assert_eq!(code_of(refusal), code::UNAUTHORIZED);
    }
    assert_eq!(standing(&chain), [path]);
    remove(&chain, signed(ADA), path).unwrap();
    assert!(standing(&chain).is_empty());
}
