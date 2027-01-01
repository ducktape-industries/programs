use ::program::ProgramId;
use files_contract::tool::{ListArgs, ReadArgs, ToolQuery};
use identity_role::mock::Profiles as _;

use super::*;

fn uploaded(host: &MockHost, bytes: &[u8]) -> BlobId {
    host.exec(MockHost::env("upload"))
        .blob_put(HashKind::Sha256, CHUNK, bytes)
        .unwrap()
}

fn put_ids(path: &str, size: u64, chunks: Vec<BlobId>) -> Change {
    Change::Put {
        path: path.into(),
        exec: false,
        meta: BTreeMap::new(),
        content: Content::Chunks { size, chunks },
    }
}

fn remove(path: &str) -> Change {
    Change::Remove { path: path.into() }
}

fn no_commit_holds(host: &MockHost) {
    assert!(
        host.borrow()
            .lines
            .keys()
            .all(|(_, line)| !line.starts_with(b"c"))
    );
}

#[test]
fn paths_share_content_without_owning_or_retiring_the_upload() {
    let host = host();
    let id = uploaded(&host, b"shared");
    commit(
        &host,
        ada(),
        None,
        vec![
            put_ids("/shared/a", 6, vec![id]),
            put_ids("/shared/b", 6, vec![id]),
        ],
    )
    .unwrap();
    host.exec(MockHost::env("upload")).blob_release(id);
    commit(&host, ada(), head(&host), vec![remove("/shared/a")]).unwrap();
    assert_eq!(text(&host, "/shared/b", None).unwrap(), "shared");
    commit(&host, ada(), head(&host), vec![remove("/shared/b")]).unwrap();
    assert!(!host.borrow().blobs.contains_key(&id));
    no_commit_holds(&host);
}

#[test]
fn replacement_and_moves_keep_last_path_content_readable_until_new_paths_hold_it() {
    let host = host();
    let id = uploaded(&host, b"x");
    commit(
        &host,
        ada(),
        None,
        vec![put_ids("/shared/d/a", 1, vec![id])],
    )
    .unwrap();
    host.exec(MockHost::env("upload")).blob_release(id);
    commit(
        &host,
        ada(),
        head(&host),
        vec![put_ids("/shared/d/a", 1, vec![id])],
    )
    .unwrap();
    commit(
        &host,
        ada(),
        head(&host),
        vec![Change::Move {
            from: "/shared/d".into(),
            to: "/shared/m".into(),
        }],
    )
    .unwrap();
    assert_eq!(text(&host, "/shared/m/a", None).unwrap(), "x");
    no_commit_holds(&host);
    commit(
        &host,
        ada(),
        head(&host),
        vec![
            Change::Move {
                from: "/shared/m".into(),
                to: "/shared/d".into(),
            },
            put_ids("/shared/m/a", 1, vec![id]),
        ],
    )
    .unwrap();
    assert_eq!(text(&host, "/shared/m/a", None).unwrap(), "x");
    assert_eq!(text(&host, "/shared/d/a", None).unwrap(), "x");
    commit(&host, ada(), head(&host), vec![remove("/shared/m")]).unwrap();
    assert!(host.borrow().blobs.contains_key(&id));
    commit(&host, ada(), head(&host), vec![remove("/shared/d")]).unwrap();
    assert!(!host.borrow().blobs.contains_key(&id));
    no_commit_holds(&host);
}

#[test]
fn repeated_chunks_shrink_and_empty_replacement_releases_last_hold() {
    let host = host();
    let id = uploaded(&host, &vec![b'x'; CHUNK_SIZE as usize]);
    commit(
        &host,
        ada(),
        None,
        vec![put_ids("/shared/a", CHUNK_SIZE * 2, vec![id, id])],
    )
    .unwrap();
    host.exec(MockHost::env("upload")).blob_release(id);
    commit(
        &host,
        ada(),
        head(&host),
        vec![put_ids("/shared/a", CHUNK_SIZE, vec![id])],
    )
    .unwrap();
    assert_eq!(
        text(&host, "/shared/a", None).unwrap().len() as u64,
        CHUNK_SIZE
    );
    commit(
        &host,
        ada(),
        head(&host),
        vec![put_ids("/shared/a", 0, Vec::new())],
    )
    .unwrap();
    assert!(!host.borrow().blobs.contains_key(&id));
    no_commit_holds(&host);
}

#[test]
fn remove_does_not_release_an_uploaders_or_another_programs_custody() {
    let host = host();
    let id = uploaded(&host, b"x");
    let reader = host.exec(MockHost::env("reader"));
    reader.blob_hold_on(id, b"pin".to_vec()).unwrap();
    commit(&host, ada(), None, vec![put_ids("/shared/a", 1, vec![id])]).unwrap();
    commit(&host, ada(), head(&host), vec![remove("/shared/a")]).unwrap();
    assert!(host.borrow().blobs.contains_key(&id));
    host.exec(MockHost::env("upload")).blob_release(id);
    assert!(host.borrow().blobs.contains_key(&id));
    reader.blob_release_lines(b"pin".to_vec());
    assert!(!host.borrow().blobs.contains_key(&id));
    no_commit_holds(&host);
}

#[test]
fn a_later_put_can_reuse_content_released_by_an_earlier_remove_in_the_same_commit() {
    let host = host();
    let id = uploaded(&host, b"x");
    commit(&host, ada(), None, vec![put_ids("/shared/a", 1, vec![id])]).unwrap();
    host.exec(MockHost::env("upload")).blob_release(id);
    commit(
        &host,
        ada(),
        head(&host),
        vec![remove("/shared/a"), put_ids("/shared/b", 1, vec![id])],
    )
    .unwrap();
    assert_eq!(text(&host, "/shared/b", None).unwrap(), "x");
    commit(&host, ada(), head(&host), vec![remove("/shared/b")]).unwrap();
    assert!(!host.borrow().blobs.contains_key(&id));
    no_commit_holds(&host);
}

#[test]
fn files_says_no_block_reads_a_chunk_and_of_no_other_object() {
    let host = host();
    let id = uploaded(&host, b"stowed");
    commit(&host, ada(), None, vec![put_ids("/shared/a", 6, vec![id])]).unwrap();
    let said = [(ProgramId::from(crate::PROGRAM), crate::CHUNK.to_owned())];
    assert_eq!(host.borrow().unread, said.into());
}

fn holding_a_file() -> (::program::MockChain, BlobId) {
    let mut chain = ::program::MockChain::default();
    chain.seat::<Files>(PROGRAM);
    chain.seat::<Files>("reader");
    chain.seat::<access::Access>("access");
    chain.seat::<Roster>(programs::PROGRAM);
    chain.hold(b"ada", 1);
    chain.profile(profile(1, "ada"));
    let id = chain.put_blob(CHUNK, b"stowed".to_vec()).unwrap();
    let commit = Op::Commit {
        base: None,
        message: "work".into(),
        changes: vec![put_ids("/shared/a", 6, vec![id])],
    };
    let ada = ::program::Origin::Signed(b"ada".to_vec());
    chain.submit(ada, PROGRAM, &commit).unwrap();
    (chain, id)
}

fn read_whole(path: &str) -> Query {
    Query::Read {
        path: path.into(),
        at: None,
        offset: 0,
        len: u64::MAX,
    }
}

fn stat_of(path: &str) -> Query {
    Query::Stat {
        path: path.into(),
        at: None,
    }
}

#[test]
fn a_program_s_op_is_refused_what_a_file_holds_once_a_storage_does_and_a_query_reads_it() {
    let (chain, id) = holding_a_file();
    let (read, stat) = (read_whole("/shared/a"), stat_of("/shared/a"));
    let in_an_op = |query: &Query| -> Result<Reply, Error> {
        let op = chain.host("reader").exec(chain.env("reader"));
        op.query(PROGRAM, query)
    };
    assert!(in_an_op(&read).is_ok());
    chain.stow_away(&id);
    let refused = in_an_op(&read).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
    assert!(refused.message.contains("through $reads"), "{refused:?}");
    assert!(in_an_op(&stat).is_ok());
    let Reply::Contents(contents) = chain.query(PROGRAM, &read).unwrap() else {
        panic!("Read answers contents");
    };
    assert_eq!(contents.bytes, b"stowed");
}

#[test]
fn a_program_s_query_reads_a_file_it_knows_from_its_chunks_wherever_they_are_kept_and_no_op_does() {
    let (chain, _) = holding_a_file();
    let kept = [vec![b'a'; CHUNK_SIZE as usize], b"end".to_vec()];
    let chunks = kept
        .clone()
        .map(|chunk| chain.put_blob(CHUNK, chunk).unwrap());
    let long = put_ids("/shared/long", CHUNK_SIZE + 3, chunks.to_vec());
    guards::commit(&chain, b"ada", vec![long]).unwrap();
    chunks.iter().for_each(|id| chain.stow_away(id));
    let reads = chain.host("reader").query(chain.env("reader"));
    let named = files_trait::file_at(&reads, "/shared/long", None).unwrap();
    let file = named.unwrap().file;
    assert!(files_trait::bytes(&reads, file).unwrap() == kept.concat());
    let op = chain.host("reader").exec(chain.env("reader"));
    assert_eq!(
        files_trait::bytes(&op, file).unwrap_err().code,
        code::WRONG_STATE
    );
    chain.drop_blob(&chunks[1]);
    assert_eq!(
        files_trait::bytes(&reads, file).unwrap_err().code,
        code::NOT_FOUND
    );
}

#[test]
fn an_op_of_a_network_that_lists_a_storage_is_refused_just_what_reads_contents_names() {
    let (chain, _) = holding_a_file();
    chain.list_a_storage();
    let op = chain.host("reader").exec(chain.env("reader"));
    assert!(op.in_op());
    let (prefix, patterns) = ("/shared".to_owned(), vec!["stow".to_owned()]);
    let (at, page) = (None, PageRequest::default());
    let queries = [
        read_whole("/shared/a"),
        Query::Grep {
            pattern: patterns[0].clone(),
            prefix: prefix.clone(),
            at,
            page: page.clone(),
        },
        Query::GrepAny {
            patterns: patterns.clone(),
            fold: Fold::Exact,
            prefix: prefix.clone(),
            at,
            page: page.clone(),
        },
        Query::GrepFiles {
            patterns,
            fold: Fold::Exact,
            prefix: prefix.clone(),
            at,
            count: false,
            page: page.clone(),
        },
        Query::LinkPreview {
            path: vec!["shared".into(), "a".into()],
            lines: 1,
        },
        stat_of("/shared/a"),
        Query::List {
            path: prefix.clone(),
            at,
            page: page.clone(),
        },
        Query::Find { prefix, at, page },
        Query::Tool(ToolQuery::Read(ReadArgs {
            path: "/shared/a".into(),
            snapshot: None,
            offset: None,
            length: None,
            lines: None,
            heading: None,
            whole: None,
        })),
        Query::Tool(ToolQuery::List(ListArgs {
            path: "/shared".into(),
            snapshot: None,
            cursor: None,
            limit: None,
        })),
    ];
    for query in queries {
        let answered: Result<Reply, Error> = op.query(PROGRAM, &query);
        let refused = answered.is_err_and(|error| error.code == code::WRONG_STATE);
        assert_eq!(refused, query.reads_contents(), "{query:?}");
        let outside: Result<Reply, Error> = chain.query(PROGRAM, &query);
        assert!(outside.is_ok(), "{query:?}");
    }
}
