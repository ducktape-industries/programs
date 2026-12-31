//! The workspace over a MockHost: folders and entries in their order, filing and moving, where each
//! address is filed, what deleting a folder leaves, who may write, a program's rename, and the
//! order entries arrive in, and an address under its program's former id.
use ::program::{Env, Error, MockHost, Program, QueryCtx, Work, carried_in, interface_code};
use borsh::BorshSchema;
use programs_role::mock::Renamer;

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

/// Every program until a test says otherwise: it answers no question any program may.
struct Quiet;

impl Program for Quiet {
    const NAME: &'static str = "quiet";
    const TABLES: &'static [::program::schema::Table] = &[];
    type Op = ();
    type Query = ();
    type Reply = ();

    fn query(_ctx: &QueryCtx, _query: ()) -> Result<(), Error> {
        Ok(())
    }
}

/// Has every program of the network run the interface of this one.
pub(crate) fn all_answer_as<P: Program>(host: &MockHost)
where
    P::Op: BorshSchema,
    P::Query: BorshSchema,
    P::Reply: BorshSchema,
{
    let role = MockHost::role(abi::role::PROGRAMS);
    let mut held = host.borrow_mut();
    let others = held.siblings.remove(&role).unwrap();
    let code = interface_code::<P>();
    let answers = move |env: Env, asked: &[u8]| match abi::decode(asked) {
        Ok(programs_role::Query::Carries {
            programs, sections, ..
        }) => {
            let carried = |_: &str| Some(carried_in(&code, &sections));
            Ok(abi::encode(&programs_role::mock::carries(
                programs, carried,
            )))
        }
        _ => others(env, asked),
    };
    held.siblings.insert(role, Box::new(answers));
}

pub(crate) fn all_are_quiet(host: &MockHost) {
    all_answer_as::<Quiet>(host);
}

pub(crate) fn host() -> MockHost {
    let host = MockHost::default();
    renamed(&host, &[]);
    host
}

pub(crate) fn renamed(host: &MockHost, renames: &[(&str, &str)]) {
    let renamer = MockHost::default();
    host.sibling::<Renamer>(MockHost::role(abi::role::PROGRAMS), &renamer);
    let renames = renames
        .iter()
        .map(|(from, to)| ((*from).to_owned(), (*to).to_owned()))
        .collect();
    Renamer::execute(&renamer.exec(MockHost::env("programs")), renames).unwrap();
    all_are_quiet(host);
}

pub(crate) fn send(host: &MockHost, account: u64, op: Op) -> Result<(), Error> {
    let key = format!("key-{account}").into_bytes();
    let env = env().signed(key, Some(account));
    host.attempt(|| Hierarchy::execute(&host.exec(env), op))
}

fn ask(host: &MockHost, query: Query) -> Reply {
    Hierarchy::query(&host.query(env()), query).unwrap()
}

pub(crate) fn make(host: &MockHost, name: &str, parent: Option<FolderId>, spot: Spot) -> FolderId {
    let op = Op::CreateFolder {
        name: name.into(),
        description: String::new(),
        parent,
        spot,
    };
    send(host, TECH, op).unwrap();
    abi::decode(&host.borrow().output).unwrap()
}

pub(crate) fn file(
    host: &MockHost,
    address: &str,
    parent: Parent,
    spot: Spot,
) -> Result<(), Error> {
    let filings = vec![Filing {
        address: address.into(),
        parent,
        spot,
    }];
    send(host, TECH, Op::File { filings })
}

pub(crate) fn level(host: &MockHost, parent: Parent) -> Vec<String> {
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

pub(crate) fn filed(host: &MockHost, address: &str) -> Option<Parent> {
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

pub(crate) fn the_folder(host: &MockHost, folder: FolderId) -> Option<Folder> {
    match ask(host, Query::Folder { folder }) {
        Reply::Folder(row) => row,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_level_keeps_its_folders_and_entries_in_one_order() {
    let host = host();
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
    let host = host();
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
    let host = host();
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
    let host = host();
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
    let host = host();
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
    let host = host();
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
    let host = host();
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
    let host = host();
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
    let host = host();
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
fn file_under_the_page_itself_not_a_folder_named_by_its_address() {
    let host = host();
    let child = "@ducktape-industries/pages/9";
    file(&host, PAGE, Parent::Top, Spot::Last).unwrap();
    file(&host, SUB_PAGE, Parent::Entry(PAGE.into()), Spot::Last).unwrap();
    file(&host, child, Parent::Top, Spot::Last).unwrap();
    for folders in [
        vec![PAGE.into(), SUB_PAGE.into()],
        vec!["docs".into(), format!(" {SUB_PAGE} ")],
    ] {
        let path = Op::FileByPath {
            address: child.into(),
            folders,
        };
        assert_eq!(
            send(&host, TECH, path).unwrap_err().code,
            ::program::code::INVALID_INPUT
        );
        assert_eq!(level(&host, Parent::Top), [PAGE, child]);
        assert_eq!(filed(&host, child), Some(Parent::Top));
    }
    let parent = Parent::Entry(SUB_PAGE.into());
    file(&host, child, parent.clone(), Spot::Last).unwrap();
    assert_eq!(level(&host, parent), [child]);
}

#[test]
fn folder_names_can_contain_slashes_and_at_signs_but_not_be_addresses_or_links() {
    let host = host();
    renamed(&host, &[("chat", "ducktape-industries/chat")]);
    let folder = make(&host, "R&D / 2027", None, Spot::Last);
    make(&host, "@team", None, Spot::Last);
    for name in [
        PAGE,
        OTHER_ROOM,
        "@ducktape-industries/chat",
        " duck://example-0a1b2c3d/chat/general ",
    ] {
        let ops = [
            Op::CreateFolder {
                name: name.into(),
                description: String::new(),
                parent: None,
                spot: Spot::Last,
            },
            Op::CreateKept {
                name: name.into(),
                description: String::new(),
                spot: Spot::Last,
            },
            Op::RenameFolder {
                folder,
                name: name.into(),
            },
            Op::FileByPath {
                address: ROOM.into(),
                folders: vec![name.into()],
            },
        ];
        for op in ops {
            assert_eq!(
                send(&host, TECH, op).unwrap_err().code,
                ::program::code::INVALID_INPUT
            );
        }
    }
    assert_eq!(
        level(&host, Parent::Top),
        ["folder R&D / 2027", "folder @team"]
    );
}

#[test]
fn a_slash_in_a_name_is_no_address_where_the_program_does_not_run() {
    let host = host();
    let role = MockHost::role(abi::role::PROGRAMS);
    let others = host.borrow_mut().siblings.remove(&role).unwrap();
    let answers = move |env: Env, asked: &[u8]| match abi::decode(asked) {
        Ok(programs_role::Query::Program(program))
            if matches!(program.as_str(), "ios" | "24" | "team/notes") =>
        {
            Ok(abi::encode(&programs_role::Reply::Program {
                height: env.height,
                entry: None,
            }))
        }
        _ => others(env, asked),
    };
    host.borrow_mut().siblings.insert(role, Box::new(answers));

    for name in ["ios/android", "24/7", "@team/notes"] {
        let folder = make(&host, name, None, Spot::Last);
        let path = Op::FileByPath {
            address: ROOM.into(),
            folders: vec![name.into()],
        };
        send(&host, TECH, path).unwrap();
        assert_eq!(filed(&host, ROOM), Some(Parent::Folder(folder)));
    }
}

#[test]
fn a_folder_an_earlier_build_named_with_an_address_still_works_by_number() {
    use crate::state::{FOLDERS, NAMED};

    let host = host();
    let folder = make(&host, "notes", None, Spot::Last);
    let mut row = the_folder(&host, folder).unwrap();
    let ctx = host.exec(env());
    finding::let_go(&ctx, &row).unwrap();
    NAMED.remove(&ctx, &(None, row.name, folder));
    row.name = PAGE.into();
    NAMED.insert(&ctx, &(None, row.name.clone(), folder));
    FOLDERS.put(&ctx, &folder, &row);
    finding::note(&ctx, &row).unwrap();

    assert_eq!(the_folder(&host, folder).unwrap().name, PAGE);
    let path = Op::FileByPath {
        address: ROOM.into(),
        folders: vec![PAGE.into()],
    };
    assert_eq!(
        send(&host, TECH, path).unwrap_err().code,
        ::program::code::INVALID_INPUT
    );
    let outer = make(&host, "docs", None, Spot::Last);
    let moved = Op::MoveFolder {
        folder,
        parent: Some(outer),
        spot: Spot::Last,
    };
    send(&host, TECH, moved).unwrap();
    assert_eq!(
        level(&host, Parent::Folder(outer)),
        [format!("folder {PAGE}")]
    );
    let rename = Op::RenameFolder {
        folder,
        name: "notes".into(),
    };
    send(&host, TECH, rename).unwrap();
    assert_eq!(level(&host, Parent::Folder(outer)), ["folder notes"]);
    send(&host, TECH, Op::DeleteFolder { folder }).unwrap();
    assert_eq!(the_folder(&host, folder), None);
}

#[test]
fn filing_by_path_makes_the_missing_folders_once_and_reuses_them() {
    let host = host();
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
fn nothing_is_filed_at_or_under_an_address_of_the_workspaces_own() {
    let host = host();
    let folder = ducklink::path(PROGRAM, &["kept", "112"]).unwrap();
    let under_it = Parent::Entry(folder.clone());
    let refused = file(&host, PAGE, under_it, Spot::Last).unwrap_err();
    assert_eq!(refused.code, ::program::code::INVALID_INPUT);
    assert!(
        refused.message.contains("{\"folder\": <n>}"),
        "{}",
        refused.message
    );
    assert_eq!(filed(&host, PAGE), None);
    assert!(file(&host, &folder, Parent::Top, Spot::Last).is_err());
}

#[test]
fn an_address_is_taken_in_its_one_spelling_only() {
    let host = host();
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
    let pond = file(&host, "chat/pond@5", Parent::Top, Spot::Last).unwrap_err();
    let rule = "every other byte as `%XX`, and `pond@5` does not.";
    assert!(pond.message.ends_with(rule), "{}", pond.message);
    file(&host, "chat/pond%405", Parent::Top, Spot::Last).unwrap();
    file(&host, OTHER_ROOM, Parent::Top, Spot::Last).unwrap();
    file(&host, "@ducktape-industries/pages", Parent::Top, Spot::Last).unwrap();
}

#[test]
fn an_address_under_its_programs_former_id_is_filed_and_found_under_its_id_now() {
    let host = host();
    renamed(&host, &[("chat", "ducktape-industries/chat")]);
    let former = "chat/tf-alive";
    let now = "@ducktape-industries/chat/tf-alive";
    let tf = make(&host, "tf", None, Spot::Last);
    file(&host, former, Parent::Folder(tf), Spot::Last).unwrap();
    assert_eq!(level(&host, Parent::Folder(tf)), [now]);
    assert_eq!(filed(&host, now), Some(Parent::Folder(tf)));
    assert_eq!(filed(&host, former), Some(Parent::Folder(tf)));
    file(&host, PAGE, Parent::Entry(former.into()), Spot::Last).unwrap();
    assert_eq!(filed(&host, PAGE), Some(Parent::Entry(now.into())));
    assert_eq!(level(&host, Parent::Entry(former.into())), [PAGE]);
    let unfile = Op::Unfile {
        addresses: vec![former.into()],
    };
    send(&host, TECH, unfile).unwrap();
    assert_eq!(filed(&host, now), None);
}

#[test]
fn an_account_of_a_linked_network_changes_nothing() {
    let host = host();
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
fn a_renamed_programs_entries_and_what_they_hold_are_read_under_its_new_id_and_its_former() {
    let host = host();
    let tf = make(&host, "tf", None, Spot::Last);
    file(&host, PAGE, Parent::Folder(tf), Spot::Last).unwrap();
    file(&host, SUB_PAGE, Parent::Entry(PAGE.into()), Spot::Last).unwrap();
    file(&host, ROOM, Parent::Entry(PAGE.into()), Spot::Last).unwrap();
    host.attempt(|| Hierarchy::renamed(&host.exec(env()), "ducktape-industries/pages", "pages"))
        .unwrap();
    let page = "pages/1796975457";
    let sub_page = "pages/1796975458";
    assert_eq!(filed(&host, PAGE), Some(Parent::Folder(tf)));
    assert_eq!(filed(&host, page), Some(Parent::Folder(tf)));
    assert_eq!(filed(&host, sub_page), Some(Parent::Entry(page.into())));
    assert_eq!(filed(&host, ROOM), Some(Parent::Entry(page.into())));
    assert_eq!(level(&host, Parent::Folder(tf)), [page]);
    assert_eq!(level(&host, Parent::Entry(page.into())), [sub_page, ROOM]);
    assert_eq!(level(&host, Parent::Entry(PAGE.into())), [sub_page, ROOM]);
    file(&host, page, Parent::Top, Spot::After(Child::Folder(tf))).unwrap();
    assert_eq!(filed(&host, sub_page), Some(Parent::Entry(page.into())));
    assert!(level(&host, Parent::Folder(tf)).is_empty());
}

#[test]
fn a_programs_rename_is_the_same_work_however_many_entries_name_it() {
    let work = |entries: u64| {
        let host = host();
        for entry in 0..entries {
            let page = format!("@ducktape-industries/pages/{entry}");
            file(&host, &page, Parent::Top, Spot::Last).unwrap();
        }
        host.borrow_mut().work = Work::default();
        Hierarchy::renamed(&host.exec(env()), "ducktape-industries/pages", "pages").unwrap();
        host.borrow().work
    };
    assert_eq!(work(1), work(100));
}

#[test]
fn what_sits_under_a_renamed_programs_entries_is_read_there_filed_or_not() {
    let host = host();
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
}

#[test]
fn a_level_pages_by_its_cursor() {
    let host = host();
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
    let host = host();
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

fn trail(host: &MockHost, address: &str) -> Option<Vec<Step>> {
    let addresses = vec![address.to_owned()];
    match ask(host, Query::Trails { addresses }) {
        Reply::Trails(answers) => answers.into_iter().next().unwrap().1,
        other => panic!("{other:?}"),
    }
}

fn folder_step(folder: FolderId, name: &str) -> Step {
    Step::Folder {
        folder,
        name: name.into(),
    }
}

#[test]
fn trails_name_every_folder_and_entry_an_address_sits_within_from_the_top_down() {
    let host = host();
    let outer = make(&host, "outer", None, Spot::Last);
    let inner = make(&host, "inner", Some(outer), Spot::Last);
    file(&host, PAGE, Parent::Folder(inner), Spot::Last).unwrap();
    file(&host, SUB_PAGE, Parent::Entry(PAGE.into()), Spot::Last).unwrap();
    file(&host, ROOM, Parent::Top, Spot::Last).unwrap();
    let into_the_page = vec![
        folder_step(outer, "outer"),
        folder_step(inner, "inner"),
        Step::Entry(PAGE.into()),
    ];
    assert_eq!(trail(&host, SUB_PAGE), Some(into_the_page));
    let into_inner = vec![folder_step(outer, "outer"), folder_step(inner, "inner")];
    assert_eq!(trail(&host, PAGE), Some(into_inner));
    assert_eq!(trail(&host, ROOM), Some(Vec::new()));
    assert_eq!(trail(&host, OTHER_ROOM), None);
    assert_eq!(trail(&host, "not an address"), None);
    let addresses = vec![ROOM.to_owned(), OTHER_ROOM.to_owned()];
    let Reply::Trails(answers) = ask(&host, Query::Trails { addresses }) else {
        panic!("trails answers trails");
    };
    assert_eq!(
        answers,
        [
            (ROOM.to_owned(), Some(Vec::new())),
            (OTHER_ROOM.to_owned(), None)
        ]
    );
}

#[test]
fn a_trail_follows_a_rename_or_a_move_and_stops_at_an_ungrouped_entry() {
    let host = host();
    let outer = make(&host, "outer", None, Spot::Last);
    file(&host, PAGE, Parent::Folder(outer), Spot::Last).unwrap();
    file(&host, SUB_PAGE, Parent::Entry(PAGE.into()), Spot::Last).unwrap();
    let rename = Op::RenameFolder {
        folder: outer,
        name: "renamed".into(),
    };
    send(&host, TECH, rename).unwrap();
    assert_eq!(
        trail(&host, PAGE),
        Some(vec![folder_step(outer, "renamed")])
    );
    file(&host, PAGE, Parent::Top, Spot::Last).unwrap();
    assert_eq!(trail(&host, SUB_PAGE), Some(vec![Step::Entry(PAGE.into())]));
    let unfile = Op::Unfile {
        addresses: vec![PAGE.into()],
    };
    send(&host, TECH, unfile).unwrap();
    assert_eq!(trail(&host, PAGE), None);
    assert_eq!(trail(&host, SUB_PAGE), Some(vec![Step::Entry(PAGE.into())]));
    file(&host, PAGE, Parent::Folder(outer), Spot::Last).unwrap();
    send(&host, TECH, Op::DeleteFolder { folder: outer }).unwrap();
    assert_eq!(trail(&host, PAGE), None);
    assert_eq!(trail(&host, SUB_PAGE), Some(vec![Step::Entry(PAGE.into())]));
}
