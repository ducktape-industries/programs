//! What tables tells and answers the rest of the network: its names, its links, its talk, and the
//! workspace a table stands in.
use hierarchy_trait::Op as Told;
use resource_trait::{Posting, Resources, What as Where};
use store::found::{LinksFound, LinksInside};
use store::labels::LinkPreviews;

use super::*;

const WORKSPACE: &str = "workspace-tree";
const ADDRESS: &str = "@ducktape-industries/tables/1";

fn told_by(host: &MockHost, op: Op) -> Vec<Told> {
    let roles = MockHost::roles_with(hierarchy_trait::NAME, WORKSPACE);
    let env = env().signed(ADA.to_le_bytes().to_vec(), Some(ADA));
    let ctx = host.exec(Env { roles, ..env });
    host.take_emitted();
    host.attempt(|| Tables::execute(&ctx, op)).unwrap();
    let emitted = host.take_emitted().into_iter();
    emitted
        .filter(|emitted| emitted.message.target == WORKSPACE)
        .map(|emitted| hierarchy_trait::mock::told(&emitted.message.payload))
        .collect()
}

fn found(host: &MockHost, text: &str) -> Vec<String> {
    let asked = Query::LinksFound(LinksFound {
        text: text.into(),
        page: PageRequest::default(),
    });
    let Reply::LinksFound(page) = ask(host, asked) else {
        panic!("no links")
    };
    let links = page.items.iter().filter_map(|link| link.read());
    links.map(|link| link.name).collect()
}

#[test]
fn whoever_has_a_table_open_may_say_which_cell_they_are_in_until_it_is_removed() {
    let host = started();
    let granted = |table: u64| {
        let key = program::live::key(&presence::room(table), None);
        let grant: Option<program::live::Grant> = host.query(env()).record(key).unwrap();
        grant
    };
    let opens = |table: u64| {
        let env = env().signed(GRACE.to_le_bytes().to_vec(), Some(GRACE));
        host.attempt(|| Tables::execute(&host.exec(env), Op::PrepareLive { table }))
    };
    assert_eq!(granted(1), None);
    opens(1).unwrap();
    opens(1).unwrap();
    assert_eq!(granted(1), Some(presence::grant()));
    assert!(opens(2).is_err());
    assert_eq!(granted(2), None);
    let removes = Op::Remove {
        table: 1,
        from: None,
    };
    send(&host, ADA, removes);
    assert!(opens(1).is_err());
}

#[test]
fn a_table_is_told_to_the_workspace_and_leaves_every_list_until_it_is_brought_back() {
    let host = host();
    let made = hierarchy_trait::Made {
        address: ADDRESS.into(),
        members: vec![],
        under: None,
        by: Some(ADA),
    };
    assert_eq!(told_by(&host, customers()), [Told::Made(vec![made])]);
    assert_eq!(told_by(&host, add(&ROWS)), []);
    assert_eq!(found(&host, "custom"), ["Customers"]);
    let remove = Op::Remove {
        table: 1,
        from: None,
    };
    assert_eq!(told_by(&host, remove), [Told::Ended(vec![ADDRESS.into()])]);
    assert_eq!(found(&host, "custom"), [""; 0]);
    let listed = |removed: bool| {
        let asked = Query::Tables {
            removed: Some(removed),
            page: PageRequest::default(),
        };
        let Reply::Tables(page) = ask(&host, asked) else {
            panic!("no tables")
        };
        page.items.len()
    };
    assert_eq!((listed(false), listed(true)), (0, 1));
    let refused = refusal(&host, ADA, write(vec![cell(1, "Name", "Any")]));
    assert!(refused.contains("take_back with change 3"), "{refused}");
    let refused = refusal(&host, ADA, take_back(&[2]));
    assert!(refused.contains("take that one back first"), "{refused}");
    let back = told_by(&host, take_back(&[3]));
    assert_eq!(back, [Told::BroughtBack(ADDRESS.into())]);
    assert_eq!(found(&host, "customers"), ["Customers"]);
    assert_eq!(said(&host, "Name")[0], "Northside Dental");
}

#[test]
fn a_link_is_called_by_what_it_leads_to() {
    let host = started();
    let path = |parts: &[&str]| words(parts);
    let asked = Query::LinkPreviews(LinkPreviews {
        paths: vec![
            path(&["1"]),
            path(&["1", "row", "1"]),
            path(&["1", "row", "99"]),
            path(&["9"]),
        ],
        page: PageRequest::every(),
    });
    let Reply::LinkPreviews(page) = ask(&host, asked) else {
        panic!("no labels")
    };
    let labels: Vec<Option<String>> = page.items.into_iter().map(|(_, label)| label).collect();
    let row = Some("Northside Dental · Customers".to_owned());
    assert_eq!(labels, [Some("Customers".to_owned()), row, None, None]);
}

#[test]
fn a_search_of_the_whole_network_finds_the_row_that_says_it() {
    let host = started();
    let asked = Query::LinksInside(LinksInside {
        texts: words(&["northside", "nowhere"]),
        limit: 5,
    });
    let Reply::LinksInside(inside) = ask(&host, asked) else {
        panic!("nothing read")
    };
    assert_eq!(inside.unread, None);
    let link = inside.found[0].links[0].read().unwrap();
    assert_eq!(link.address, format!("{ADDRESS}/row/1"));
    assert_eq!(
        (link.name.as_str(), link.beside.as_str()),
        ("Northside Dental", "Customers")
    );
    assert!(inside.found[1].links.is_empty());
}

#[test]
fn people_talk_about_a_table_and_a_row_until_the_table_is_taken_off() {
    let host = started();
    let posting = |host: &MockHost| {
        let access = <Tables as Resources>::access(&host.query(env()), "table", "1").unwrap();
        access.map(|access| access.posting)
    };
    assert_eq!(posting(&host), Some(Posting::Anyone));
    let tail = words(&["1", "row", "1"]);
    let said = Tables::describe(&host.query(env()), Where::Link { tail }).unwrap();
    let at = said.unwrap().at;
    let of_the_row = Where::Object {
        kind: at.resource.kind.clone(),
        id: at.resource.id.clone(),
        part: at.anchor.clone(),
    };
    let named = Tables::describe(&host.query(env()), of_the_row).unwrap();
    assert_eq!(named.unwrap().label.unwrap().title, "Northside Dental");
    let remove = Op::Remove {
        table: 1,
        from: None,
    };
    send(&host, ADA, remove);
    assert_eq!(posting(&host), Some(Posting::Closed));
}
