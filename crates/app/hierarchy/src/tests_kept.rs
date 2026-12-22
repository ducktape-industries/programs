//! Kept folders (Personal Workspaces) over a MockHost: only their owner reads or changes what sits
//! within them, a resource goes in only when its program says the owner alone holds it, and its
//! program is told when it goes in or comes out.
use std::collections::BTreeMap;

use ::program::{Error, MockHost, Program, ProgramId, Sibling};
use identity_contract::mock::{HostIdentity as _, Roster};
use programs_contract::mock::Renamer;

use crate::*;

const ORTHORY: u64 = 15;
const TECH: u64 = 21;
const PAGES: &str = "ducktape-industries/pages";
const MINE: &str = "@ducktape-industries/pages/7";
const SHARED: &str = "@ducktape-industries/pages/8";
const ROOM: &str = "chat/general";
const ALONE: Tags = Tags {
    query: 31,
    reply: 30,
};
const KEPT: u8 = 20;

fn key(account: u64) -> Vec<u8> {
    format!("key-{account}").into_bytes()
}

fn orthorys_page_alone(request: &[u8]) -> Result<Vec<u8>, Error> {
    let (tag, fields) = request.split_first().unwrap();
    assert_eq!(*tag, ALONE.query);
    let (rest, account): (String, u64) = abi::decode(fields).unwrap();
    let is_orthorys_page_seven = rest == "7" && account == ORTHORY;
    let mut answer = vec![ALONE.reply];
    answer.extend(abi::encode(&is_orthorys_page_seven));
    Ok(answer)
}

fn host() -> MockHost {
    let host = MockHost::default();
    let renamer = MockHost::default();
    host.sibling::<Renamer>(MockHost::role(abi::role::PROGRAMS), &renamer);
    Renamer::execute(&renamer.exec(MockHost::env("programs")), Vec::new()).unwrap();
    host.identity(Roster {
        keys: BTreeMap::from([(key(ORTHORY), ORTHORY), (key(TECH), TECH)]),
        profiles: BTreeMap::new(),
    });
    let pages: Sibling = Box::new(|_, request| orthorys_page_alone(request));
    host.borrow_mut().siblings.insert(PAGES.into(), pages);
    host
}

fn send(host: &MockHost, account: u64, op: Op) -> Result<(), Error> {
    let env = MockHost::env(PROGRAM).signed(key(account), Some(account));
    host.attempt(|| Hierarchy::execute(&host.exec(env), op))
}

fn ask(host: &MockHost, account: u64, query: Query) -> Result<Reply, Error> {
    let env = MockHost::env(PROGRAM).signed(key(account), None);
    Hierarchy::query(&host.query(env), query)
}

fn pages_keeps(host: &MockHost) {
    let env = MockHost::env(PROGRAM).from_program(PAGES, None);
    let hooks = Hooks {
        alone: ALONE,
        kept: KEPT,
    };
    host.attempt(|| Hierarchy::execute(&host.exec(env), Op::Keep { hooks }))
        .unwrap();
}

fn made(host: &MockHost, account: u64, op: Op) -> FolderId {
    send(host, account, op).unwrap();
    abi::decode(&host.borrow().output).unwrap()
}

fn kept_folder(host: &MockHost, account: u64) -> FolderId {
    let op = Op::CreateKept {
        name: "Personal Workspace".into(),
        description: String::new(),
        spot: Spot::Last,
    };
    made(host, account, op)
}

fn shared(host: &MockHost, name: &str) -> FolderId {
    let op = Op::CreateFolder {
        name: name.into(),
        description: String::new(),
        parent: None,
        spot: Spot::Last,
    };
    made(host, TECH, op)
}

fn file(host: &MockHost, account: u64, address: &str, parent: Parent) -> Result<(), Error> {
    let filings = vec![Filing {
        address: address.into(),
        parent,
        spot: Spot::Last,
    }];
    send(host, account, Op::File { filings })
}

fn pages_made(host: &MockHost, address: &str, by: u64, parent: Parent) -> Result<(), Error> {
    let env = MockHost::env(PROGRAM).from_program(PAGES, None);
    let op = Op::RegisterMade {
        address: address.into(),
        by,
        parent,
    };
    host.attempt(|| Hierarchy::execute(&host.exec(env), op))
}

fn unfile(host: &MockHost, account: u64, address: &str) -> Result<(), Error> {
    let addresses = vec![address.into()];
    send(host, account, Op::Unfile { addresses })
}

fn level(parent: Parent) -> Query {
    let page = PageRequest {
        after: None,
        limit: Some(50),
    };
    Query::Level { parent, page }
}

fn top(host: &MockHost, account: u64) -> Vec<Child> {
    match ask(host, account, level(Parent::Top)).unwrap() {
        Reply::Level(rows) => rows
            .items
            .into_iter()
            .map(|row| match row {
                Placed::Folder(folder) => Child::Folder(folder.id),
                Placed::Entry(entry) => Child::Entry(entry.address),
            })
            .collect(),
        other => panic!("{other:?}"),
    }
}

fn filed(host: &MockHost, account: u64, address: &str) -> Option<Parent> {
    let addresses = vec![address.into()];
    match ask(host, account, Query::Where { addresses }).unwrap() {
        Reply::Where(answers) => answers.into_iter().next().unwrap().1,
        other => panic!("{other:?}"),
    }
}

fn told(host: &MockHost) -> Vec<String> {
    let pages = ProgramId::from(PAGES);
    host.take_emitted()
        .into_iter()
        .filter(|emitted| emitted.message.target == pages)
        .map(|emitted| {
            let (tag, rest) = emitted.message.payload.split_first().unwrap();
            assert_eq!(*tag, KEPT);
            abi::decode(rest).unwrap()
        })
        .collect()
}

#[test]
fn a_kept_folder_and_what_it_holds_are_read_by_its_owner_alone() {
    let host = host();
    pages_keeps(&host);
    let folder = kept_folder(&host, ORTHORY);
    file(&host, ORTHORY, MINE, Parent::Folder(folder)).unwrap();

    assert_eq!(top(&host, ORTHORY), [Child::Folder(folder)]);
    assert!(top(&host, TECH).is_empty());
    assert!(ask(&host, ORTHORY, level(Parent::Folder(folder))).is_ok());
    assert!(ask(&host, TECH, level(Parent::Folder(folder))).is_err());

    for (account, shown) in [(ORTHORY, true), (TECH, false)] {
        assert_eq!(filed(&host, account, MINE).is_some(), shown);
        let addresses = vec![MINE.to_owned()];
        match ask(&host, account, Query::Folder { folder }).unwrap() {
            Reply::Folder(row) => assert_eq!(row.is_some(), shown),
            other => panic!("{other:?}"),
        }
        match ask(&host, account, Query::Trails { addresses }).unwrap() {
            Reply::Trails(trails) => assert_eq!(trails[0].1.is_some(), shown),
            other => panic!("{other:?}"),
        }
        let arrivals = Query::Arrivals {
            after: 0,
            limit: None,
        };
        match ask(&host, account, arrivals).unwrap() {
            Reply::Arrivals(arrivals) => assert_eq!(arrivals.arrived.len(), usize::from(shown)),
            other => panic!("{other:?}"),
        }
    }

    let children = vec![
        Child::Folder(folder),
        Child::Entry(MINE.into()),
        Child::Entry(SHARED.into()),
    ];
    let Reply::Kept(kept) = ask(&host, TECH, Query::Kept { children }).unwrap() else {
        panic!("kept answers Kept");
    };
    let owners: Vec<Option<u64>> = kept.into_iter().map(|(_, owner)| owner).collect();
    assert_eq!(owners, [Some(ORTHORY), Some(ORTHORY), None]);
}

#[test]
fn only_what_its_program_says_is_the_owners_alone_goes_in() {
    let host = host();
    let folder = kept_folder(&host, ORTHORY);
    assert!(
        file(&host, ORTHORY, MINE, Parent::Folder(folder)).is_err(),
        "pages has named no keep hooks yet"
    );
    pages_keeps(&host);
    assert!(file(&host, ORTHORY, SHARED, Parent::Folder(folder)).is_err());
    assert!(file(&host, ORTHORY, ROOM, Parent::Folder(folder)).is_err());
    assert!(file(&host, TECH, MINE, Parent::Folder(folder)).is_err());
    host.take_emitted();

    file(&host, ORTHORY, MINE, Parent::Folder(folder)).unwrap();
    assert_eq!(told(&host), ["7"]);
}

#[test]
fn what_a_program_registers_as_an_account_makes_it_is_kept_from_the_first_or_not_made() {
    let host = host();
    pages_keeps(&host);
    let folder = kept_folder(&host, ORTHORY);
    host.take_emitted();
    let within = || Parent::Folder(folder);
    assert!(pages_made(&host, MINE, TECH, within()).is_err());
    assert!(
        pages_made(&host, SHARED, ORTHORY, within()).is_err(),
        "a page others write is no one's alone"
    );
    let from_another_program = Op::RegisterMade {
        address: MINE.into(),
        by: ORTHORY,
        parent: within(),
    };
    assert!(send(&host, ORTHORY, from_another_program).is_err());
    assert_eq!(filed(&host, ORTHORY, MINE), None);
    assert!(told(&host).is_empty());

    pages_made(&host, MINE, ORTHORY, within()).unwrap();
    assert_eq!(filed(&host, ORTHORY, MINE), Some(within()));
    assert_eq!(filed(&host, TECH, MINE), None, "never read by anyone else");
    assert_eq!(told(&host), ["7"]);

    let from_a_linked_network = abi::FOREIGN | TECH;
    let under_mine = Parent::Entry(MINE.into());
    assert!(pages_made(&host, SHARED, from_a_linked_network, under_mine).is_err());
    pages_made(&host, SHARED, from_a_linked_network, Parent::Top).unwrap();
    assert_eq!(filed(&host, TECH, SHARED), None, "made, and left Ungrouped");
}

#[test]
fn what_sits_in_a_kept_folder_is_changed_by_its_owner_alone() {
    let host = host();
    pages_keeps(&host);
    let folder = kept_folder(&host, ORTHORY);
    let team = shared(&host, "team");
    file(&host, ORTHORY, MINE, Parent::Folder(folder)).unwrap();

    assert!(file(&host, TECH, MINE, Parent::Top).is_err());
    assert!(unfile(&host, TECH, MINE).is_err());
    let rename = Op::RenameFolder {
        folder,
        name: "mine now".into(),
    };
    assert!(send(&host, TECH, rename).is_err());
    let inside = Op::CreateFolder {
        name: "inside".into(),
        description: String::new(),
        parent: Some(folder),
        spot: Spot::Last,
    };
    assert!(send(&host, TECH, inside.clone()).is_err());
    let notes = made(&host, ORTHORY, inside);
    assert!(send(&host, TECH, Op::DeleteFolder { folder }).is_err());
    assert!(
        send(&host, ORTHORY, Op::DeleteFolder { folder }).is_err(),
        "it still holds page 7"
    );

    let to_the_team = Op::MoveFolder {
        folder,
        parent: Some(team),
        spot: Spot::Last,
    };
    assert!(send(&host, ORTHORY, to_the_team).is_err());
    let notes_out = Op::MoveFolder {
        folder: notes,
        parent: None,
        spot: Spot::Last,
    };
    assert!(send(&host, ORTHORY, notes_out).is_err());
    let team_in = Op::MoveFolder {
        folder: team,
        parent: Some(folder),
        spot: Spot::Last,
    };
    assert!(send(&host, ORTHORY, team_in).is_err());
    assert!(send(&host, ORTHORY, Op::DeleteFolder { folder: notes }).is_ok());
}

#[test]
fn taking_an_entry_out_shows_it_again_and_tells_its_program() {
    let host = host();
    pages_keeps(&host);
    let folder = kept_folder(&host, ORTHORY);
    file(&host, ORTHORY, MINE, Parent::Folder(folder)).unwrap();
    host.take_emitted();

    file(&host, ORTHORY, MINE, Parent::Top).unwrap();
    assert_eq!(told(&host), ["7"]);
    assert_eq!(filed(&host, TECH, MINE), Some(Parent::Top));

    file(&host, ORTHORY, MINE, Parent::Folder(folder)).unwrap();
    unfile(&host, ORTHORY, MINE).unwrap();
    assert_eq!(told(&host), ["7", "7"]);
    assert!(send(&host, ORTHORY, Op::DeleteFolder { folder }).is_ok());
}

#[test]
fn an_entry_holding_entries_does_not_cross_into_a_kept_folder() {
    let host = host();
    pages_keeps(&host);
    let folder = kept_folder(&host, ORTHORY);
    file(&host, ORTHORY, MINE, Parent::Top).unwrap();
    file(&host, TECH, SHARED, Parent::Entry(MINE.into())).unwrap();

    assert!(file(&host, ORTHORY, MINE, Parent::Folder(folder)).is_err());
}

#[test]
fn file_by_path_passes_over_another_accounts_kept_folder() {
    let host = host();
    let folder = kept_folder(&host, ORTHORY);
    let by_path = Op::FileByPath {
        address: ROOM.into(),
        folders: vec!["Personal Workspace".into()],
    };
    send(&host, TECH, by_path).unwrap();

    let Some(Parent::Folder(filed_in)) = filed(&host, TECH, ROOM) else {
        panic!("the room is filed in a folder");
    };
    assert_ne!(filed_in, folder);
    assert_eq!(top(&host, TECH), [Child::Folder(filed_in)]);
}
