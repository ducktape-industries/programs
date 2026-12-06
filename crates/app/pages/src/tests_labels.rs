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
        path(&["7", "12", "comments"]),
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
                (path(&["7", "12", "comments"]), roadmap.clone()),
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

fn first_block(host: &MockHost, page: PageId, block: BlockId, text: &str, height: u64) {
    let typed = Op::Edit {
        page,
        tag: 0,
        edits: vec![BlockEdit::Insert {
            block,
            parent: None,
            after: None,
            kind: Kind::Paragraph,
            text: text.into(),
            marks: Vec::new(),
        }],
    };
    run(host, 1, height, typed);
}

fn part_label(
    host: &MockHost,
    page: &str,
    anchor: Vec<conversations::Part>,
) -> Option<conversations::Label> {
    let asked = Query::PartLabel {
        kind: crate::discussed::PAGE.into(),
        id: page.into(),
        anchor,
    };
    match Pages::query(&host.query(MockHost::env(PROGRAM)), asked).unwrap() {
        Reply::Label(label) => label,
        other => panic!("PartLabel answers a label, not {other:?}"),
    }
}

fn block(id: &str) -> Vec<conversations::Part> {
    vec![conversations::Part::new(crate::discussed::BLOCK, id)]
}

#[test]
fn a_block_is_named_by_its_first_line_and_links_to_its_comments_in_its_page() {
    let host = MockHost::default();
    made(&host, 7, "Roadmap", 1);
    first_block(&host, 7, 5, "Ship the comment row", 2);
    made(&host, 8, "Gone", 3);
    first_block(&host, 8, 5, "Also gone", 4);
    run(&host, 1, 5, Op::RemovePage { page: 8 });
    let named = conversations::Label {
        title: "Ship the comment row".into(),
        path: path(&["7", "5", "comments"]),
    };
    assert_eq!(part_label(&host, "7", block("5")), Some(named));
    assert_eq!(part_label(&host, "7", block("6")), None);
    assert_eq!(part_label(&host, "8", block("5")), None);
    assert_eq!(part_label(&host, "7", Vec::new()), None);
    let deeper = [block("5"), block("6")].concat();
    assert_eq!(part_label(&host, "7", deeper), None);
    let cell = vec![conversations::Part::new("cell", "5")];
    assert_eq!(part_label(&host, "7", cell), None);
}

#[test]
fn the_part_label_hook_pages_registers_asks_its_part_label_query() {
    let fresh = MockHost::default();
    Pages::init(&fresh.exec(MockHost::env(PROGRAM)), &[]).unwrap();
    let to = ::program::ProgramId::from(conversations::PROGRAM);
    let registered = (fresh.take_emitted().into_iter())
        .filter(|emitted| emitted.message.target == to)
        .filter_map(|emitted| abi::decode::<conversations::Op>(&emitted.message.payload).ok())
        .find_map(|op| match op {
            conversations::Op::RegisterPartLabel { part_label } => Some(part_label),
            _ => None,
        })
        .expect("pages registers a part label hook");
    let anchor = block("5");
    let mut asked = vec![registered.query];
    asked.extend(abi::encode(&(
        crate::discussed::PAGE.to_owned(),
        "7".to_owned(),
        anchor.clone(),
    )));
    let expected = Query::PartLabel {
        kind: crate::discussed::PAGE.into(),
        id: "7".into(),
        anchor,
    };
    assert_eq!(abi::decode::<Query>(&asked).unwrap(), expected);
    let answered = abi::encode(&Reply::Label(None));
    assert_eq!(answered[0], registered.reply);
}
