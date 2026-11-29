//! pages' link labels read the way a view reads them: through its own schema, page by page.
use ::program::{MockHost, Program};

use crate::*;

fn run(host: &MockHost, account: u64, height: u64, op: Op) {
    let env = ::program::Env {
        height,
        ..MockHost::env(PROGRAM).signed([account as u8; 32], Some(account))
    };
    Pages::execute(&host.exec(env), op).unwrap();
}

fn made(host: &MockHost, page: PageId, title: &str, height: u64) {
    let op = Op::CreatePage {
        page,
        place: Place::Shared,
        parent: None,
        title: title.into(),
    };
    run(host, 1, height, op);
}

fn path(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|part| part.to_string()).collect()
}

fn labels(
    host: &MockHost,
    paths: &[Vec<String>],
    limit: u64,
) -> Vec<(Vec<String>, Option<String>)> {
    conformance::labels::read::<Pages>(host, MockHost::env(PROGRAM), paths, limit)
}

#[test]
fn a_page_block_and_version_link_read_as_the_title_and_a_removed_or_unknown_page_as_none() {
    let host = MockHost::default();
    made(&host, 7, "Roadmap", 1);
    made(&host, 8, "Gone", 2);
    run(&host, 1, 3, Op::RemovePage { page: 8 });
    let asked = [
        path(&["7"]),
        path(&["7", "12"]),
        path(&["7", "v", "3"]),
        path(&["8"]),
        path(&["9"]),
        path(&["7", "x", "3"]),
        path(&["seven"]),
    ];
    let roadmap = Some("Roadmap".to_owned());
    for limit in [1, 2, 20] {
        assert_eq!(
            labels(&host, &asked, limit),
            vec![
                (path(&["7"]), roadmap.clone()),
                (path(&["7", "12"]), roadmap.clone()),
                (path(&["7", "v", "3"]), roadmap.clone()),
                (path(&["7", "x", "3"]), None),
                (path(&["8"]), None),
                (path(&["9"]), None),
                (path(&["seven"]), None),
            ],
            "at limit {limit}"
        );
    }
}
