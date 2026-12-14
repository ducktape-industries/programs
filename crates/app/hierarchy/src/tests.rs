//! The workspace over a MockHost: folders and entries in their order, filing and moving, where each
//! address is filed, what deleting a folder leaves, who may write, a program's rename, and the
//! order entries arrive in.
use ::program::{Env, Error, MockHost, Program};

use crate::*;

const ORTHORY: u64 = 15;
const TECH: u64 = 21;

const ROOM: &str = "chat/channel-18ef38e906c64991-1796717325387357";
const OTHER_ROOM: &str = "chat/general";
const PAGE: &str = "@ducktape-industries/pages/1796975457";
const SUB_PAGE: &str = "@ducktape-industries/pages/1796975458";

fn env() -> Env {
    Env {
        height: 77,
        ..MockHost::env(PROGRAM)
    }
}

fn send(host: &MockHost, account: u64, op: Op) -> Result<(), Error> {
    let key = format!("key-{account}").into_bytes();
    let env = env().signed(key, Some(account));
    host.attempt(|| Hierarchy::execute(&host.exec(env), op))
}

fn ask(host: &MockHost, query: Query) -> Reply {
    Hierarchy::query(&host.query(env()), query).unwrap()
}

fn make(host: &MockHost, name: &str, parent: Option<FolderId>, spot: Spot) -> FolderId {
    let op = Op::CreateFolder {
        name: name.into(),
        description: String::new(),
        parent,
        spot,
    };
    send(host, TECH, op).unwrap();
    abi::decode(&host.borrow().output).unwrap()
}

fn file(host: &MockHost, address: &str, parent: Parent, spot: Spot) -> Result<(), Error> {
    let filings = vec![Filing {
        address: address.into(),
        parent,
        spot,
    }];
    send(host, TECH, Op::File { filings })
}

fn level(host: &MockHost, parent: Parent) -> Vec<String> {
    let page = PageRequest {
        after: None,
        limit: Some(50),
    };
    match ask(host, Query::Level { parent, page }) {
        Reply::Level(rows) => rows
            .items
            .into_iter()
            .map(|row| match row {
                Placed::Folder(folder) => format!("folder {}", folder.name),
                Placed::Entry(entry) => entry.address,
            })
            .collect(),
        other => panic!("{other:?}"),
    }
}

fn filed(host: &MockHost, address: &str) -> Option<Parent> {
    match ask(
        host,
        Query::Where {
            addresses: vec![address.into()],
        },
    ) {
        Reply::Where(answers) => answers.into_iter().next().unwrap().1,
        other => panic!("{other:?}"),
    }
}

fn the_folder(host: &MockHost, folder: FolderId) -> Option<Folder> {
    match ask(host, Query::Folder { folder }) {
        Reply::Folder(row) => row,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_level_keeps_its_folders_and_entries_in_one_order() {
    let host = MockHost::default();
    let tf = make(&host, "tf", None, Spot::Last);
    make(&host, "ops", None, Spot::First);
    make(&host, "design", None, Spot::After(Child::Folder(tf)));
    file(&host, ROOM, Parent::Top, Spot::Last).unwrap();
    file(&host, PAGE, Parent::Top, Spot::First).unwrap();
    file(
        &host,
        OTHER_ROOM,
        Parent::Top,
        Spot::After(Child::Entry(PAGE.into())),
    )
    .unwrap();
    make(
        &host,
        "notes",
        None,
        Spot::Before(Child::Entry(ROOM.into())),
    );
    assert_eq!(
        level(&host, Parent::Top),
        [
            PAGE,
            OTHER_ROOM,
            "folder ops",
            "folder tf",
            "folder design",
            "folder notes",
            ROOM
        ]
    );
}

#[test]
fn a_spot_next_to_a_sibling_on_another_level_is_refused() {
    let host = MockHost::default();
    let tf = make(&host, "tf", None, Spot::Last);
    file(&host, ROOM, Parent::Folder(tf), Spot::Last).unwrap();
    let after_an_entry_elsewhere = Spot::After(Child::Entry(ROOM.into()));
    assert!(file(&host, PAGE, Parent::Top, after_an_entry_elsewhere).is_err());
    let before_an_entry_elsewhere = Spot::Before(Child::Entry(ROOM.into()));
    assert!(file(&host, PAGE, Parent::Top, before_an_entry_elsewhere).is_err());
    let before_a_folder_elsewhere = Spot::Before(Child::Folder(tf));
    assert!(file(&host, PAGE, Parent::Folder(tf), before_a_folder_elsewhere).is_err());
    assert_eq!(filed(&host, PAGE), None);
}

#[test]
fn a_spot_before_a_sibling_lands_right_before_it_even_at_the_front() {
    let host = MockHost::default();
    file(&host, PAGE, Parent::Top, Spot::Last).unwrap();
    file(&host, ROOM, Parent::Top, Spot::Last).unwrap();
    let tf = make(&host, "tf", None, Spot::Before(Child::Entry(PAGE.into())));
    assert_eq!(level(&host, Parent::Top), ["folder tf", PAGE, ROOM]);
    let between = Op::MoveFolder {
        folder: tf,
        parent: None,
        spot: Spot::Before(Child::Entry(ROOM.into())),
    };
    send(&host, TECH, between).unwrap();
    file(
        &host,
        OTHER_ROOM,
        Parent::Top,
        Spot::Before(Child::Folder(tf)),
    )
    .unwrap();
    assert_eq!(
        level(&host, Parent::Top),
        [PAGE, OTHER_ROOM, "folder tf", ROOM]
    );
}

#[test]
fn a_new_folder_made_last_goes_after_the_entries_there() {
    let host = MockHost::default();
    file(&host, PAGE, Parent::Top, Spot::Last).unwrap();
    make(&host, "tf", None, Spot::Last);
    let by_path = Op::FileByPath {
        address: ROOM.into(),
        folders: vec!["ops".into()],
    };
    send(&host, TECH, by_path).unwrap();
    assert_eq!(level(&host, Parent::Top), [PAGE, "folder tf", "folder ops"]);
}

#[test]
fn filing_again_moves_an_entry_and_unfiling_leaves_it_ungrouped() {
    let host = MockHost::default();
    let tf = make(&host, "tf", None, Spot::Last);
    let ops = make(&host, "ops", None, Spot::Last);
    file(&host, ROOM, Parent::Folder(tf), Spot::Last).unwrap();
    assert_eq!(filed(&host, ROOM), Some(Parent::Folder(tf)));
    file(&host, ROOM, Parent::Folder(ops), Spot::Last).unwrap();
    assert_eq!(filed(&host, ROOM), Some(Parent::Folder(ops)));
    assert!(level(&host, Parent::Folder(tf)).is_empty());
    assert_eq!(level(&host, Parent::Folder(ops)), [ROOM]);
    send(
        &host,
        TECH,
        Op::Unfile {
            addresses: vec![ROOM.into()],
        },
    )
    .unwrap();
    assert_eq!(filed(&host, ROOM), None);
    assert!(level(&host, Parent::Folder(ops)).is_empty());
}

#[test]
fn an_entry_holds_entries_but_never_itself_or_one_above_it() {
    let host = MockHost::default();
    file(&host, PAGE, Parent::Top, Spot::Last).unwrap();
    file(&host, SUB_PAGE, Parent::Entry(PAGE.into()), Spot::Last).unwrap();
    assert_eq!(level(&host, Parent::Entry(PAGE.into())), [SUB_PAGE]);
    assert_eq!(filed(&host, SUB_PAGE), Some(Parent::Entry(PAGE.into())));
    assert!(file(&host, PAGE, Parent::Entry(PAGE.into()), Spot::Last).is_err());
    assert!(file(&host, PAGE, Parent::Entry(SUB_PAGE.into()), Spot::Last).is_err());
    assert_eq!(filed(&host, PAGE), Some(Parent::Top));
}

#[test]
fn a_folder_never_moves_into_itself_or_a_folder_it_holds() {
    let host = MockHost::default();
    let outer = make(&host, "outer", None, Spot::Last);
    let inner = make(&host, "inner", Some(outer), Spot::Last);
    let into_itself = Op::MoveFolder {
        folder: outer,
        parent: Some(outer),
        spot: Spot::Last,
    };
    assert!(send(&host, TECH, into_itself).is_err());
    let into_what_it_holds = Op::MoveFolder {
        folder: outer,
        parent: Some(inner),
        spot: Spot::Last,
    };
    assert!(send(&host, TECH, into_what_it_holds).is_err());
    let out_to_the_top = Op::MoveFolder {
        folder: inner,
        parent: None,
        spot: Spot::First,
    };
    send(&host, TECH, out_to_the_top).unwrap();
    assert_eq!(level(&host, Parent::Top), ["folder inner", "folder outer"]);
    assert!(level(&host, Parent::Folder(outer)).is_empty());
}

#[test]
fn a_folder_holding_a_folder_stays_and_a_deleted_one_leaves_its_entries_ungrouped() {
    let host = MockHost::default();
    let outer = make(&host, "outer", None, Spot::Last);
    let inner = make(&host, "inner", Some(outer), Spot::Last);
    file(&host, ROOM, Parent::Folder(inner), Spot::Last).unwrap();
    assert!(send(&host, TECH, Op::DeleteFolder { folder: outer }).is_err());
    send(&host, TECH, Op::DeleteFolder { folder: inner }).unwrap();
    assert_eq!(the_folder(&host, inner), None);
    assert_eq!(filed(&host, ROOM), None);
    assert!(level(&host, Parent::Folder(outer)).is_empty());
    file(&host, ROOM, Parent::Folder(outer), Spot::Last).unwrap();
    assert_eq!(filed(&host, ROOM), Some(Parent::Folder(outer)));
    send(&host, TECH, Op::DeleteFolder { folder: outer }).unwrap();
    assert_eq!(level(&host, Parent::Top), Vec::<String>::new());
}

#[test]
fn renaming_and_describing_a_folder_keeps_its_place_and_stamps_who() {
    let host = MockHost::default();
    let tf = make(&host, "tf", None, Spot::Last);
    let renamed = Op::RenameFolder {
        folder: tf,
        name: "  marketing ".into(),
    };
    send(&host, ORTHORY, renamed).unwrap();
    let described = Op::DescribeFolder {
        folder: tf,
        description: "Launch and outreach".into(),
    };
    send(&host, ORTHORY, described).unwrap();
    let row = the_folder(&host, tf).unwrap();
    assert_eq!(row.name, "marketing");
    assert_eq!(row.description, "Launch and outreach");
    assert_eq!(
        row.changed,
        Stamp {
            by: ORTHORY,
            height: 77
        }
    );
    let blank = Op::RenameFolder {
        folder: tf,
        name: "   ".into(),
    };
    assert!(send(&host, ORTHORY, blank).is_err());
}

#[test]
fn filing_by_path_makes_the_missing_folders_once_and_reuses_them() {
    let host = MockHost::default();
    let path = |address: &str| Op::FileByPath {
        address: address.into(),
        folders: vec!["tf".into(), "launch".into()],
    };
    send(&host, TECH, path(ROOM)).unwrap();
    send(&host, TECH, path(OTHER_ROOM)).unwrap();
    assert_eq!(level(&host, Parent::Top), ["folder tf"]);
    let Some(Parent::Folder(launch)) = filed(&host, ROOM) else {
        panic!("filed under a folder");
    };
    assert_eq!(the_folder(&host, launch).unwrap().name, "launch");
    assert_eq!(level(&host, Parent::Folder(launch)), [ROOM, OTHER_ROOM]);
    let at_the_top = Op::FileByPath {
        address: PAGE.into(),
        folders: vec![],
    };
    send(&host, TECH, at_the_top).unwrap();
    assert_eq!(filed(&host, PAGE), Some(Parent::Top));
}

#[test]
fn an_address_is_taken_in_its_one_spelling_only() {
    let host = MockHost::default();
    let spellings = [
        "duck://duckpond-725bcad1/chat/general",
        "chat//general",
        "chat/general/",
        "chat/%67eneral",
        "",
    ];
    for spelling in spellings {
        assert!(
            file(&host, spelling, Parent::Top, Spot::Last).is_err(),
            "{spelling}"
        );
    }
    assert_eq!(filed(&host, "chat//general"), None);
    file(&host, OTHER_ROOM, Parent::Top, Spot::Last).unwrap();
    file(&host, "@ducktape-industries/pages", Parent::Top, Spot::Last).unwrap();
}

#[test]
fn an_account_of_a_linked_network_changes_nothing() {
    let host = MockHost::default();
    let foreign = abi::FOREIGN | ORTHORY;
    let made = Op::CreateFolder {
        name: "theirs".into(),
        description: String::new(),
        parent: None,
        spot: Spot::Last,
    };
    assert!(send(&host, foreign, made).is_err());
    let filings = vec![Filing {
        address: ROOM.into(),
        parent: Parent::Top,
        spot: Spot::Last,
    }];
    assert!(send(&host, foreign, Op::File { filings }).is_err());
    assert_eq!(filed(&host, ROOM), None);
    assert!(level(&host, Parent::Top).is_empty());
}

#[test]
fn a_programs_rename_moves_its_entries_and_what_they_hold() {
    let host = MockHost::default();
    let tf = make(&host, "tf", None, Spot::Last);
    file(&host, PAGE, Parent::Folder(tf), Spot::Last).unwrap();
    file(&host, SUB_PAGE, Parent::Entry(PAGE.into()), Spot::Last).unwrap();
    file(&host, ROOM, Parent::Entry(PAGE.into()), Spot::Last).unwrap();
    host.attempt(|| Hierarchy::renamed(&host.exec(env()), "ducktape-industries/pages", "pages"))
        .unwrap();
    let page = "pages/1796975457";
    let sub_page = "pages/1796975458";
    assert_eq!(filed(&host, PAGE), None);
    assert_eq!(filed(&host, page), Some(Parent::Folder(tf)));
    assert_eq!(filed(&host, sub_page), Some(Parent::Entry(page.into())));
    assert_eq!(filed(&host, ROOM), Some(Parent::Entry(page.into())));
    assert_eq!(level(&host, Parent::Folder(tf)), [page]);
    assert_eq!(level(&host, Parent::Entry(page.into())), [sub_page, ROOM]);
    assert!(level(&host, Parent::Entry(PAGE.into())).is_empty());
}

#[test]
fn a_programs_rename_moves_what_sits_under_its_entries_filed_or_not() {
    let host = MockHost::default();
    file(&host, SUB_PAGE, Parent::Entry(PAGE.into()), Spot::Last).unwrap();
    file(&host, ROOM, Parent::Entry(PAGE.into()), Spot::First).unwrap();
    assert_eq!(filed(&host, PAGE), None);
    host.attempt(|| Hierarchy::renamed(&host.exec(env()), "ducktape-industries/pages", "pages"))
        .unwrap();
    let page = "pages/1796975457";
    let sub_page = "pages/1796975458";
    assert_eq!(filed(&host, page), None);
    assert_eq!(filed(&host, sub_page), Some(Parent::Entry(page.into())));
    assert_eq!(filed(&host, ROOM), Some(Parent::Entry(page.into())));
    assert_eq!(level(&host, Parent::Entry(page.into())), [ROOM, sub_page]);
    assert!(level(&host, Parent::Entry(PAGE.into())).is_empty());
}

#[test]
fn a_level_pages_by_its_cursor() {
    let host = MockHost::default();
    for name in ["a", "b", "c"] {
        make(&host, name, None, Spot::Last);
    }
    let first = PageRequest {
        after: None,
        limit: Some(2),
    };
    let Reply::Level(page) = ask(
        &host,
        Query::Level {
            parent: Parent::Top,
            page: first,
        },
    ) else {
        panic!("a level");
    };
    assert_eq!(page.items.len(), 2);
    let rest = PageRequest {
        after: page.next,
        limit: Some(2),
    };
    let Reply::Level(page) = ask(
        &host,
        Query::Level {
            parent: Parent::Top,
            page: rest,
        },
    ) else {
        panic!("a level");
    };
    let names: Vec<_> = page
        .items
        .into_iter()
        .map(|row| match row {
            Placed::Folder(folder) => folder.name,
            Placed::Entry(entry) => entry.address,
        })
        .collect();
    assert_eq!(names, ["c"]);
    assert_eq!(page.next, None);
}

fn holds(host: &MockHost, addresses: &[&str]) -> Vec<bool> {
    let addresses = addresses.iter().map(|held| (*held).to_owned()).collect();
    match ask(host, Query::Holds { addresses }) {
        Reply::Holds(answers) => answers.into_iter().map(|(_, holds)| holds).collect(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn holds_says_which_entries_have_entries_under_them() {
    let host = MockHost::default();
    file(&host, PAGE, Parent::Top, Spot::Last).unwrap();
    file(&host, ROOM, Parent::Top, Spot::Last).unwrap();
    file(&host, SUB_PAGE, Parent::Entry(PAGE.into()), Spot::Last).unwrap();
    assert_eq!(
        holds(&host, &[PAGE, ROOM, SUB_PAGE, OTHER_ROOM, "not an address"]),
        [true, false, false, false, false]
    );
    send(
        &host,
        TECH,
        Op::Unfile {
            addresses: vec![SUB_PAGE.into()],
        },
    )
    .unwrap();
    assert_eq!(holds(&host, &[PAGE]), [false]);
}

fn arrivals(host: &MockHost, after: u64, limit: Option<u64>) -> Arrivals {
    let Reply::Arrivals(arrivals) = ask(host, Query::Arrivals { after, limit }) else {
        panic!("arrivals answers arrivals");
    };
    arrivals
}

fn arrived(arrivals: &Arrivals) -> Vec<(u64, &str)> {
    arrivals
        .arrived
        .iter()
        .map(|arrival| (arrival.number, arrival.address.as_str()))
        .collect()
}

#[test]
fn a_first_filing_takes_the_next_arrival_and_moving_keeps_it() {
    let host = MockHost::default();
    let tf = make(&host, "tf", None, Spot::Last);
    file(&host, PAGE, Parent::Folder(tf), Spot::Last).unwrap();
    file(&host, ROOM, Parent::Top, Spot::Last).unwrap();
    file(&host, PAGE, Parent::Top, Spot::First).unwrap();
    let all = arrivals(&host, 0, None);
    assert_eq!(arrived(&all), [(1, PAGE), (2, ROOM)]);
    assert_eq!(all.last, 2);
}

#[test]
fn unfiling_drops_an_arrival_and_filing_again_takes_a_new_one() {
    let host = MockHost::default();
    file(&host, PAGE, Parent::Top, Spot::Last).unwrap();
    file(&host, ROOM, Parent::Top, Spot::Last).unwrap();
    let addresses = vec![PAGE.to_owned()];
    send(&host, TECH, Op::Unfile { addresses }).unwrap();
    assert_eq!(arrived(&arrivals(&host, 0, None)), [(2, ROOM)]);
    file(&host, PAGE, Parent::Top, Spot::Last).unwrap();
    let all = arrivals(&host, 0, None);
    assert_eq!(arrived(&all), [(2, ROOM), (3, PAGE)]);
    assert_eq!(all.last, 3);
}

#[test]
fn arrivals_page_after_a_number_and_limit_zero_answers_the_last_alone() {
    let host = MockHost::default();
    for address in [PAGE, SUB_PAGE, ROOM, OTHER_ROOM] {
        file(&host, address, Parent::Top, Spot::Last).unwrap();
    }
    assert_eq!(
        arrived(&arrivals(&host, 1, Some(2))),
        [(2, SUB_PAGE), (3, ROOM)]
    );
    assert_eq!(arrived(&arrivals(&host, 3, Some(2))), [(4, OTHER_ROOM)]);
    let last_alone = arrivals(&host, 0, Some(0));
    assert!(last_alone.arrived.is_empty());
    assert_eq!(last_alone.last, 4);
    assert!(arrivals(&host, 4, None).arrived.is_empty());
}

#[test]
fn a_programs_rename_keeps_each_entrys_arrival_under_its_new_address() {
    let host = MockHost::default();
    file(&host, ROOM, Parent::Top, Spot::Last).unwrap();
    file(&host, PAGE, Parent::Top, Spot::Last).unwrap();
    host.attempt(|| Hierarchy::renamed(&host.exec(env()), "ducktape-industries/pages", "pages"))
        .unwrap();
    assert_eq!(
        arrived(&arrivals(&host, 0, None)),
        [(1, ROOM), (2, "pages/1796975457")]
    );
    let addresses = vec!["pages/1796975457".to_owned()];
    send(&host, TECH, Op::Unfile { addresses }).unwrap();
    assert_eq!(arrived(&arrivals(&host, 0, None)), [(1, ROOM)]);
}

fn kept_apart(host: &MockHost, holder: crate::state::Holder, position: &[u8], placed: Placed) {
    use crate::state::{ENTRIES, ENTRY_ROW, FOLDER_ROW, FOLDERS, LEVELS, NAMED, NEXT};
    host.attempt(|| {
        let ctx = host.exec(env());
        match placed.clone() {
            Placed::Folder(row) => {
                let row = Folder {
                    position: position.to_vec(),
                    ..row
                };
                NEXT.put(&ctx, &(row.id + 1));
                NAMED.insert(&ctx, &(row.parent, row.name.clone(), row.id));
                let level_row = (
                    holder.clone(),
                    FOLDER_ROW,
                    row.position.clone(),
                    Child::Folder(row.id),
                );
                LEVELS.insert(&ctx, &level_row);
                FOLDERS.put(&ctx, &row.id, &row);
            }
            Placed::Entry(row) => {
                let row = Entry {
                    position: position.to_vec(),
                    ..row
                };
                let key = crate::address::read(&row.address)?.key();
                let level_row = (
                    holder.clone(),
                    ENTRY_ROW,
                    row.position.clone(),
                    Child::Entry(row.address.clone()),
                );
                LEVELS.insert(&ctx, &level_row);
                ENTRIES.put(&ctx, &key, &row);
            }
        }
        Ok(())
    })
    .unwrap();
}

fn kept_folder(id: FolderId, name: &str, parent: Option<FolderId>) -> Placed {
    Placed::Folder(Folder {
        id,
        name: name.into(),
        description: String::new(),
        parent,
        position: Vec::new(),
        changed: Stamp {
            by: TECH,
            height: 1,
        },
    })
}

fn kept_entry(address: &str, parent: Parent) -> Placed {
    Placed::Entry(Entry {
        address: address.into(),
        parent,
        position: Vec::new(),
        changed: Stamp {
            by: TECH,
            height: 1,
        },
    })
}

fn migrate(host: &MockHost) -> bool {
    send(host, TECH, Op::MigrateOrder).unwrap();
    abi::decode(&host.borrow().output).unwrap()
}

#[test]
fn moving_the_order_keeps_each_level_as_it_showed_and_books_its_next_run() {
    use crate::state::Holder;
    let host = MockHost::default();
    kept_apart(&host, Holder::Top, &[0xc0], kept_entry(PAGE, Parent::Top));
    kept_apart(&host, Holder::Top, &[0x80], kept_folder(1, "실행", None));
    kept_apart(&host, Holder::Top, &[0xc0], kept_folder(2, "연결", None));
    kept_apart(&host, Holder::Top, &[0xe0], kept_entry(ROOM, Parent::Top));
    let rooms: Vec<String> = (0..25).map(|at| format!("chat/room-{at:02}")).collect();
    for (at, room) in rooms.iter().enumerate() {
        let position = [at as u8 + 1];
        kept_apart(
            &host,
            Holder::Folder(1),
            &position,
            kept_entry(room, Parent::Folder(1)),
        );
    }
    host.take_emissions();
    assert!(!migrate(&host), "29 rows take two runs of the store's page");
    let booked: Vec<_> = host
        .take_emissions()
        .into_iter()
        .map(|message| {
            let op: scheduler_contract::Op = abi::decode(&message.payload).unwrap();
            (message.target, op)
        })
        .collect();
    let next_run = scheduler_contract::Op::Schedule {
        height: 78,
        target: PROGRAM.into(),
        payload: abi::encode(&Op::MigrateOrder),
    };
    assert_eq!(booked, [(MockHost::role(abi::role::SCHEDULER), next_run)]);
    assert!(migrate(&host));
    assert!(
        host.take_emissions().is_empty(),
        "the last run books nothing"
    );
    let as_it_showed = ["folder 실행", "folder 연결", PAGE, ROOM];
    assert_eq!(level(&host, Parent::Top), as_it_showed);
    assert_eq!(level(&host, Parent::Folder(1)), rooms);
    assert!(migrate(&host), "a run with nothing left answers true");
    assert_eq!(level(&host, Parent::Top), as_it_showed);
    file(&host, ROOM, Parent::Top, Spot::First).unwrap();
    file(
        &host,
        OTHER_ROOM,
        Parent::Top,
        Spot::Before(Child::Folder(2)),
    )
    .unwrap();
    assert_eq!(
        level(&host, Parent::Top),
        [ROOM, "folder 실행", OTHER_ROOM, "folder 연결", PAGE]
    );
}

#[test]
fn while_the_order_moves_changes_and_levels_are_refused_naming_the_op() {
    use crate::state::Holder;
    let host = MockHost::default();
    kept_apart(&host, Holder::Top, &[0x80], kept_folder(1, "tf", None));
    let refused = file(&host, ROOM, Parent::Top, Spot::Last).unwrap_err();
    assert!(
        format!("{refused:?}").contains("migrate_order"),
        "{refused:?}"
    );
    let page = PageRequest {
        after: None,
        limit: Some(5),
    };
    let level_asked = Query::Level {
        parent: Parent::Top,
        page,
    };
    assert!(Hierarchy::query(&host.query(env()), level_asked).is_err());
    let holds_asked = Query::Holds {
        addresses: vec![PAGE.into()],
    };
    assert!(Hierarchy::query(&host.query(env()), holds_asked).is_err());
    assert_eq!(
        the_folder(&host, 1).map(|row| row.name),
        Some("tf".to_owned())
    );
    assert_eq!(filed(&host, ROOM), None);
    assert!(migrate(&host));
    file(&host, ROOM, Parent::Top, Spot::First).unwrap();
    assert_eq!(level(&host, Parent::Top), [ROOM, "folder tf"]);
}

#[test]
fn a_programs_rename_while_the_order_moves_moves_its_rows_into_the_one_order_first() {
    use crate::state::Holder;
    let host = MockHost::default();
    let page_at = crate::address::read(PAGE).unwrap();
    let under_the_page = Holder::Entry(page_at.program, page_at.rest);
    kept_apart(&host, Holder::Top, &[0x80], kept_entry(PAGE, Parent::Top));
    kept_apart(&host, Holder::Top, &[0xc0], kept_entry(ROOM, Parent::Top));
    let sub_page_row = kept_entry(SUB_PAGE, Parent::Entry(PAGE.into()));
    kept_apart(&host, under_the_page, &[0x80], sub_page_row);
    host.attempt(|| Hierarchy::renamed(&host.exec(env()), "ducktape-industries/pages", "pages"))
        .unwrap();
    assert!(migrate(&host));
    let page = "pages/1796975457";
    let sub_page = "pages/1796975458";
    assert_eq!(level(&host, Parent::Top), [page, ROOM]);
    assert_eq!(level(&host, Parent::Entry(page.into())), [sub_page]);
    assert_eq!(filed(&host, sub_page), Some(Parent::Entry(page.into())));
    assert!(level(&host, Parent::Entry(PAGE.into())).is_empty());
}
