//! pages' link labels read the way a view reads them: through its own schema, page by page.
use ::program::{MockHost, Program};

use crate::*;

fn run(host: &MockHost, account: u64, height: u64, op: Op) {
    let env = ::program::Env {
        height,
        roles: MockHost::roles_with(notifications_contract::ROLE, attribution::PROGRAM),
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
    made(&host, 10, "", 2);
    made(&host, 11, "  ", 2);
    run(&host, 1, 3, Op::RemovePage { page: 8 });
    let asked = [
        path(&["7"]),
        path(&["7", "12"]),
        path(&["7", "12", "comments"]),
        path(&["7", "v", "3"]),
        path(&["8"]),
        path(&["9"]),
        path(&["10"]),
        path(&["11"]),
        path(&["7", "x", "3"]),
        path(&["seven"]),
    ];
    let roadmap = Some("Roadmap".to_owned());
    for limit in [1, 2, 20] {
        assert_eq!(
            labels(&host, &asked, limit),
            vec![
                (path(&["10"]), Some(UNTITLED.to_owned())),
                (path(&["11"]), Some(UNTITLED.to_owned())),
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

fn mentioned_objects(host: &MockHost) -> Vec<attribution::Object> {
    host.take_emissions()
        .into_iter()
        .filter(|message| message.target == attribution::PROGRAM)
        .filter_map(|message| match abi::decode(&message.payload) {
            Ok(notifications_contract::Op::ReportWorded { report, .. }) => Some(report.object),
            _ => None,
        })
        .collect()
}

fn label(host: &MockHost, kind: &str, id: &str) -> Option<conversations::Label> {
    let asked = Query::Label {
        kind: kind.into(),
        id: id.into(),
    };
    match Pages::query(&host.query(MockHost::env(PROGRAM)), asked).unwrap() {
        Reply::Label(label) => label,
        other => panic!("Label answers a label, not {other:?}"),
    }
}

#[test]
fn a_mention_in_a_block_or_a_version_note_is_named_by_its_page_and_links_where_it_stands() {
    let host = MockHost::default();
    made(&host, 7, "Roadmap", 1);
    host.take_emissions();
    let mention = vec![Marked {
        start: 0,
        end: 5,
        style: Style::Mention("<@21>".into()),
    }];
    let typed = Op::Edit {
        page: 7,
        tag: 0,
        edits: vec![BlockEdit::Insert {
            block: 5,
            parent: None,
            after: None,
            kind: Kind::Paragraph,
            text: "@tech look".into(),
            marks: mention.clone(),
        }],
    };
    run(&host, 1, 2, typed);
    let freeze = Op::Freeze {
        page: 7,
        note: "@tech v1".into(),
        marks: mention,
    };
    run(&host, 1, 3, freeze);
    let told = mentioned_objects(&host);
    let named = |parts: &[&str]| {
        Some(conversations::Label {
            title: "Roadmap".into(),
            path: path(parts),
        })
    };
    let read_back = |host: &MockHost| -> Vec<_> {
        (told.iter())
            .map(|object| label(host, object.kind(), object.id()))
            .collect()
    };
    assert_eq!(
        read_back(&host),
        vec![named(&["7", "5"]), named(&["7", "v", "1"])]
    );
    assert_eq!(label(&host, "page", "7"), named(&["7"]));
    for (kind, id) in [
        ("block", "7"),
        ("block", "7.x"),
        ("version", "7.1"),
        ("run", "7.1"),
    ] {
        assert_eq!(label(&host, kind, id), None, "{kind} {id}");
    }
    run(&host, 1, 4, Op::RemovePage { page: 7 });
    assert_eq!(read_back(&host), vec![None, None]);
}

fn place_of(host: &MockHost, kind: &str, id: &str) -> Option<conversations::Address> {
    let asked = Query::PlaceOf {
        kind: kind.into(),
        id: id.into(),
    };
    match Pages::query(&host.query(MockHost::env(PROGRAM)), asked).unwrap() {
        Reply::Place(place) => place,
        other => panic!("PlaceOf answers a place, not {other:?}"),
    }
}

#[test]
fn a_page_block_or_version_sits_in_its_pages_conversation_and_a_block_where_its_comments_are() {
    let host = MockHost::default();
    made(&host, 7, "Roadmap", 1);
    first_block(&host, 7, 5, "Ship the comment row", 2);
    made(&host, 8, "Gone", 3);
    first_block(&host, 8, 5, "Also gone", 4);
    run(&host, 1, 5, Op::RemovePage { page: 8 });
    let page = conversations::Address::of(crate::discussed::resource(7));
    let comments = crate::discussed::block_address(7, 5);
    assert_eq!(place_of(&host, "block", "7.5"), Some(comments));
    assert_eq!(place_of(&host, "page", "7"), Some(page.clone()));
    assert_eq!(place_of(&host, "version", "7.v1"), Some(page));
    assert_eq!(place_of(&host, "block", "7.6"), None);
    assert_eq!(place_of(&host, "block", "8.5"), None);
    assert_eq!(place_of(&host, "block", "7"), None);
    assert_eq!(place_of(&host, "run", "7.1"), None);
}

#[test]
fn a_link_to_a_block_or_its_comments_names_the_blocks_place_whether_or_not_it_is_there() {
    let host = MockHost::default();
    let named = |tail: &[&str]| {
        let tail = tail.iter().map(|part| part.to_string()).collect();
        let asked = Query::LinkPlace { tail };
        match Pages::query(&host.query(MockHost::env(PROGRAM)), asked).unwrap() {
            Reply::Place(place) => place,
            other => panic!("LinkPlace answers a place, not {other:?}"),
        }
    };
    let page = conversations::Address::of(crate::discussed::resource(7));
    let block = crate::discussed::block_address(7, 5);
    assert_eq!(named(&["7"]), Some(page));
    assert_eq!(named(&["7", "5"]), Some(block.clone()));
    assert_eq!(named(&["7", "5", "comments"]), Some(block));
    assert_eq!(named(&["7", "v", "1"]), None);
    assert_eq!(named(&["7", "run", "1"]), None);
    assert_eq!(named(&["7", "5", "6"]), None);
    assert_eq!(named(&["roadmap"]), None);
    assert_eq!(named(&[]), None);
}

#[test]
fn the_link_place_hook_pages_registers_asks_its_link_place_query() {
    let fresh = MockHost::default();
    Pages::init(&fresh.exec(MockHost::env(PROGRAM)), &[]).unwrap();
    let to = ::program::ProgramId::from(conversations::PROGRAM);
    let registered = (fresh.take_emitted().into_iter())
        .filter(|emitted| emitted.message.target == to)
        .filter_map(|emitted| abi::decode::<conversations::Op>(&emitted.message.payload).ok())
        .find_map(|op| match op {
            conversations::Op::RegisterLinkPlace { link_place } => Some(link_place),
            _ => None,
        })
        .expect("pages registers a link place hook");
    let tail = vec!["7".to_owned(), "5".to_owned()];
    let mut asked = vec![registered.query];
    asked.extend(abi::encode(&tail));
    let expected = Query::LinkPlace { tail };
    assert_eq!(abi::decode::<Query>(&asked).unwrap(), expected);
    assert_eq!(abi::encode(&Reply::Place(None))[0], registered.reply);
}

#[test]
fn the_place_hook_pages_registers_asks_its_place_of_query() {
    let fresh = MockHost::default();
    Pages::init(&fresh.exec(MockHost::env(PROGRAM)), &[]).unwrap();
    let to = ::program::ProgramId::from(conversations::PROGRAM);
    let registered = (fresh.take_emitted().into_iter())
        .filter(|emitted| emitted.message.target == to)
        .filter_map(|emitted| abi::decode::<conversations::Op>(&emitted.message.payload).ok())
        .find_map(|op| match op {
            conversations::Op::RegisterPlaceOf { place_of } => Some(place_of),
            _ => None,
        })
        .expect("pages registers a place hook");
    let mut asked = vec![registered.query];
    asked.extend(abi::encode(&(
        crate::discussed::BLOCK.to_owned(),
        "7.5".to_owned(),
    )));
    let expected = Query::PlaceOf {
        kind: crate::discussed::BLOCK.into(),
        id: "7.5".into(),
    };
    assert_eq!(abi::decode::<Query>(&asked).unwrap(), expected);
    assert_eq!(abi::encode(&Reply::Place(None))[0], registered.reply);
}
