//! The limit a network sets on a new file: who sets it, the file it refuses in words that name it,
//! and the files here before it, which it leaves alone.
use super::*;

const LARGE: &str = "eleven byte";

fn set(host: &MockHost, env: Env, bytes: Option<u64>) -> Result<(), Error> {
    host.attempt(|| Files::execute(&host.exec(env), Op::SetFileLimit { bytes }))
}

fn limit(host: &MockHost) -> Option<u64> {
    match ask(host, Query::FileLimit).unwrap() {
        Reply::FileLimit(bytes) => bytes,
        other => panic!("{other:?}"),
    }
}

fn work(host: &MockHost, change: Change) -> Result<BlobId, Error> {
    commit(host, ada(), head(host), vec![change])
}

#[test]
fn only_the_holder_of_files_name_sets_the_limit_and_lifts_it() {
    let host = host();
    assert_eq!(limit(&host), None);
    let by_another = set(&host, bo(), Some(10)).unwrap_err();
    assert_eq!(by_another.code, code::UNAUTHORIZED, "{by_another:?}");
    set(&host, ada(), Some(10)).unwrap();
    assert_eq!(limit(&host), Some(10));
    set(&host, ada(), None).unwrap();
    assert_eq!(limit(&host), None);
}

#[test]
fn a_commit_of_a_larger_file_is_refused_naming_its_path_its_size_and_the_limit() {
    let host = host();
    set(&host, ada(), Some(10)).unwrap();
    let refusal = work(&host, put(&host, "/shared/video.bin", LARGE)).unwrap_err();
    assert_eq!(refusal.code, code::CAPACITY, "{refusal:?}");
    for said in ["/shared/video.bin is 11 bytes", "at most 10 bytes"] {
        assert!(refusal.message.contains(said), "{}", refusal.message);
    }
    assert_eq!(head(&host), None);
    work(&host, put(&host, "/shared/video.bin", "ten bytes!")).unwrap();
}

#[test]
fn a_larger_file_here_before_the_limit_reads_moves_and_is_put_again_as_it_is() {
    let host = host();
    work(&host, put(&host, "/shared/old", LARGE)).unwrap();
    set(&host, ada(), Some(10)).unwrap();
    assert_eq!(text(&host, "/shared/old", None).unwrap(), LARGE);
    let executable = Change::Put {
        path: "/shared/old".into(),
        exec: true,
        meta: BTreeMap::new(),
        content: chunks(&host, LARGE.as_bytes()),
    };
    work(&host, executable).unwrap();
    let moved = Change::Move {
        from: "/shared/old".into(),
        to: "/shared/moved".into(),
    };
    work(&host, moved).unwrap();
    assert_eq!(text(&host, "/shared/moved", None).unwrap(), LARGE);
    let rewritten = put(&host, "/shared/moved", "ELEVEN BYTE");
    let refusal = work(&host, rewritten).unwrap_err();
    assert_eq!(refusal.code, code::CAPACITY, "{refusal:?}");
    let copied = put(&host, "/shared/copy", LARGE);
    let refusal = work(&host, copied).unwrap_err();
    assert_eq!(refusal.code, code::CAPACITY, "{refusal:?}");
}
