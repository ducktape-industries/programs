//! What programs register over a MockHost: Ungrouped and personal lists, who may register or end,
//! what ending a resource takes out and lets go, filing once a program registers all, the sweep
//! of entries left by earlier removals, a program's rename, registering under a parent, and a move.
use ::program::{Env, Error, MockHost, Origin, Program};
use programs_contract::mock::Renamer;

use crate::*;

const TECH: u64 = 21;
const PAGES: &str = "ducktape-industries/pages";
const CHAT: &str = "chat";
const PAGE: &str = "@ducktape-industries/pages/7";
const OTHER_PAGE: &str = "@ducktape-industries/pages/8";
const CHILD_PAGE: &str = "@ducktape-industries/pages/9";
const BLOCK_OF_PAGE: &str = "@ducktape-industries/pages/7/156501";
const ROOM: &str = "chat/design";
const DM: &str = "chat/dm-15-18";
const OTHER_DM: &str = "chat/dm-15-21";

fn env() -> Env {
    Env {
        height: 77,
        ..MockHost::env(PROGRAM)
    }
}

fn host() -> MockHost {
    let host = MockHost::default();
    renamed(&host, &[]);
    host
}

fn renamed(host: &MockHost, renames: &[(&str, &str)]) {
    let renamer = MockHost::default();
    host.sibling::<Renamer>(MockHost::role(abi::role::PROGRAMS), &renamer);
    let renames = renames
        .iter()
        .map(|(from, to)| ((*from).to_owned(), (*to).to_owned()))
        .collect();
    Renamer::execute(&renamer.exec(MockHost::env("programs")), renames).unwrap();
}

fn by_program(host: &MockHost, program: &str, op: Op) -> Result<(), Error> {
    let env = Env {
        origin: Origin::Program(program.into()),
        ..env()
    };
    host.attempt(|| Hierarchy::execute(&host.exec(env), op))
}

fn by_account(host: &MockHost, op: Op) -> Result<(), Error> {
    let key = format!("key-{TECH}").into_bytes();
    let env = env().signed(key, Some(TECH));
    host.attempt(|| Hierarchy::execute(&host.exec(env), op))
}

fn ask(host: &MockHost, query: Query) -> Reply {
    Hierarchy::query(&host.query(env()), query).unwrap()
}

fn first_page() -> PageRequest {
    PageRequest {
        after: None,
        limit: Some(50),
    }
}

fn register(host: &MockHost, program: &str, address: &str, members: &[u64]) -> Result<(), Error> {
    let resources = vec![Registration {
        address: address.into(),
        members: members.to_vec(),
        under: None,
    }];
    by_program(host, program, Op::Register { resources })
}

fn end(host: &MockHost, program: &str, address: &str) -> Result<(), Error> {
    let addresses = vec![address.into()];
    by_program(host, program, Op::End { addresses })
}

fn file(host: &MockHost, address: &str, parent: Parent) -> Result<(), Error> {
    let filings = vec![Filing {
        address: address.into(),
        parent,
        spot: Spot::Last,
    }];
    by_account(host, Op::File { filings })
}

fn folder(host: &MockHost, name: &str) -> FolderId {
    let op = Op::CreateFolder {
        name: name.into(),
        description: String::new(),
        parent: None,
        spot: Spot::Last,
    };
    by_account(host, op).unwrap();
    abi::decode(&host.borrow().output).unwrap()
}

fn ungrouped(host: &MockHost, program: &str) -> Vec<String> {
    let query = Query::Ungrouped {
        program: program.into(),
        page: first_page(),
    };
    match ask(host, query) {
        Reply::Ungrouped(rows) => rows.items,
        other => panic!("{other:?}"),
    }
}

fn personal(host: &MockHost, account: u64) -> Vec<String> {
    let query = Query::Personal {
        account,
        page: first_page(),
    };
    match ask(host, query) {
        Reply::Personal(rows) => rows.items,
        other => panic!("{other:?}"),
    }
}

fn are_ungrouped(host: &MockHost, addresses: &[&str]) -> Vec<bool> {
    let addresses: Vec<String> = addresses.iter().map(|at| (*at).to_owned()).collect();
    match ask(host, Query::IsUngrouped { addresses }) {
        Reply::IsUngrouped(answers) => answers.into_iter().map(|(_, is)| is).collect(),
        other => panic!("{other:?}"),
    }
}

fn filed(host: &MockHost, address: &str) -> Option<Parent> {
    let addresses = vec![address.into()];
    match ask(host, Query::Where { addresses }) {
        Reply::Where(answers) => answers.into_iter().next().unwrap().1,
        other => panic!("{other:?}"),
    }
}

fn sweep(host: &MockHost, program: &str) -> Result<Option<Vec<u8>>, Error> {
    let op = Op::Sweep {
        program: program.into(),
        page: first_page(),
    };
    by_account(host, op)?;
    Ok(abi::decode(&host.borrow().output).unwrap())
}

#[test]
fn a_registered_resource_is_ungrouped_until_filed_and_again_once_taken_out() {
    let host = host();
    register(&host, PAGES, PAGE, &[]).unwrap();
    register(&host, PAGES, OTHER_PAGE, &[]).unwrap();
    assert_eq!(ungrouped(&host, PAGES), [PAGE, OTHER_PAGE]);
    assert_eq!(are_ungrouped(&host, &[PAGE, OTHER_PAGE]), [true, true]);
    let design = folder(&host, "design");
    file(&host, PAGE, Parent::Folder(design)).unwrap();
    assert_eq!(ungrouped(&host, PAGES), [OTHER_PAGE]);
    assert_eq!(are_ungrouped(&host, &[PAGE, OTHER_PAGE]), [false, true]);
    by_account(
        &host,
        Op::Unfile {
            addresses: vec![PAGE.into()],
        },
    )
    .unwrap();
    assert_eq!(ungrouped(&host, PAGES), [PAGE, OTHER_PAGE]);
    file(&host, PAGE, Parent::Folder(design)).unwrap();
    by_account(&host, Op::DeleteFolder { folder: design }).unwrap();
    assert_eq!(filed(&host, PAGE), None);
    assert_eq!(ungrouped(&host, PAGES), [PAGE, OTHER_PAGE]);
}

#[test]
fn a_resource_for_its_members_alone_is_theirs_newest_first_and_never_in_the_shared_tree() {
    let host = host();
    file(&host, DM, Parent::Top).unwrap();
    register(&host, CHAT, DM, &[18, 15]).unwrap();
    register(&host, CHAT, OTHER_DM, &[15, 21]).unwrap();
    register(&host, CHAT, ROOM, &[]).unwrap();
    assert_eq!(filed(&host, DM), None);
    assert_eq!(personal(&host, 15), [OTHER_DM, DM]);
    assert_eq!(personal(&host, 18), [DM]);
    assert_eq!(personal(&host, 21), [OTHER_DM]);
    assert_eq!(ungrouped(&host, CHAT), [ROOM]);
    let never_registered = "chat/never-made";
    assert_eq!(
        are_ungrouped(&host, &[DM, ROOM, never_registered, "no address"]),
        [false, true, false, false],
        "only what may be filed, though each of them is filed nowhere"
    );
    assert!(file(&host, DM, Parent::Top).is_err());
    assert!(file(&host, ROOM, Parent::Entry(DM.into())).is_err());
    register(&host, CHAT, DM, &[]).unwrap();
    assert_eq!(personal(&host, 18), Vec::<String>::new());
    assert_eq!(ungrouped(&host, CHAT), [ROOM, DM]);
}

#[test]
fn only_the_program_an_address_names_registers_or_ends_it() {
    let host = host();
    assert!(register(&host, CHAT, PAGE, &[]).is_err());
    assert!(by_account(&host, register_op(PAGE)).is_err());
    register(&host, PAGES, PAGE, &[]).unwrap();
    assert!(end(&host, CHAT, PAGE).is_err());
    assert_eq!(ungrouped(&host, PAGES), [PAGE]);
}

fn register_op(address: &str) -> Op {
    Op::Register {
        resources: vec![Registration {
            address: address.into(),
            members: vec![],
            under: None,
        }],
    }
}

#[test]
fn ending_a_resource_takes_it_and_what_is_below_its_path_out_and_lets_go_what_it_held() {
    let host = host();
    for page in [PAGE, CHILD_PAGE, BLOCK_OF_PAGE] {
        register(&host, PAGES, page, &[]).unwrap();
    }
    let design = folder(&host, "design");
    file(&host, PAGE, Parent::Folder(design)).unwrap();
    file(&host, CHILD_PAGE, Parent::Entry(PAGE.into())).unwrap();
    file(&host, BLOCK_OF_PAGE, Parent::Top).unwrap();
    file(&host, ROOM, Parent::Entry(CHILD_PAGE.into())).unwrap();
    end(&host, PAGES, PAGE).unwrap();
    assert_eq!(filed(&host, PAGE), None);
    assert_eq!(filed(&host, BLOCK_OF_PAGE), None);
    assert_eq!(filed(&host, CHILD_PAGE), None);
    assert_eq!(filed(&host, ROOM), Some(Parent::Entry(CHILD_PAGE.into())));
    assert_eq!(ungrouped(&host, PAGES), [CHILD_PAGE]);
}

#[test]
fn a_program_that_registers_all_files_only_what_a_registration_for_everyone_covers() {
    let host = host();
    file(&host, OTHER_PAGE, Parent::Top).unwrap();
    register(&host, PAGES, PAGE, &[]).unwrap();
    by_program(&host, PAGES, Op::RegistersAll).unwrap();
    assert!(by_account(&host, Op::RegistersAll).is_err());
    file(&host, PAGE, Parent::Top).unwrap();
    file(&host, BLOCK_OF_PAGE, Parent::Entry(PAGE.into())).unwrap();
    assert!(file(&host, CHILD_PAGE, Parent::Top).is_err());
    assert!(file(&host, ROOM, Parent::Entry(CHILD_PAGE.into())).is_err());
    file(&host, ROOM, Parent::Entry(PAGE.into())).unwrap();
}

#[test]
fn the_sweep_ends_entries_no_registration_covers_and_waits_for_its_program_to_register_all() {
    let host = host();
    let gone_folder = folder(&host, "gone");
    file(&host, PAGE, Parent::Top).unwrap();
    file(&host, BLOCK_OF_PAGE, Parent::Top).unwrap();
    file(&host, OTHER_PAGE, Parent::Top).unwrap();
    file(&host, ROOM, Parent::Entry(OTHER_PAGE.into())).unwrap();
    file(&host, CHILD_PAGE, Parent::Folder(gone_folder)).unwrap();
    host.attempt(|| {
        let ctx = host.exec(env());
        crate::state::FOLDERS.remove(&ctx, &gone_folder);
        Ok(())
    })
    .unwrap();
    assert!(sweep(&host, PAGES).is_err());
    register(&host, PAGES, PAGE, &[]).unwrap();
    register(&host, PAGES, CHILD_PAGE, &[]).unwrap();
    by_program(&host, PAGES, Op::RegistersAll).unwrap();
    assert_eq!(sweep(&host, PAGES).unwrap(), None);
    assert_eq!(filed(&host, PAGE), Some(Parent::Top));
    assert_eq!(filed(&host, BLOCK_OF_PAGE), Some(Parent::Top));
    assert_eq!(filed(&host, OTHER_PAGE), None);
    assert_eq!(filed(&host, ROOM), None);
    assert_eq!(filed(&host, CHILD_PAGE), None);
    assert_eq!(ungrouped(&host, PAGES), [CHILD_PAGE]);
}

#[test]
fn a_programs_rename_carries_what_it_registered_and_reads_its_former_id_as_the_new() {
    let host = host();
    register(&host, PAGES, PAGE, &[]).unwrap();
    register(&host, CHAT, DM, &[15, 18]).unwrap();
    by_program(&host, PAGES, Op::RegistersAll).unwrap();
    host.attempt(|| Hierarchy::renamed(&host.exec(env()), PAGES, "pages"))
        .unwrap();
    host.attempt(|| Hierarchy::renamed(&host.exec(env()), CHAT, "ducktape-industries/chat"))
        .unwrap();
    renamed(
        &host,
        &[(PAGES, "pages"), (CHAT, "ducktape-industries/chat")],
    );
    assert_eq!(ungrouped(&host, "pages"), ["pages/7"]);
    assert_eq!(
        ungrouped(&host, PAGES),
        ["pages/7"],
        "a former id reads as the id it runs as now"
    );
    assert_eq!(are_ungrouped(&host, &[PAGE, "pages/7"]), [true, true]);
    assert_eq!(personal(&host, 18), ["@ducktape-industries/chat/dm-15-18"]);
    assert!(file(&host, "pages/8", Parent::Top).is_err());
    file(&host, "pages/7", Parent::Top).unwrap();
    let task = "@ducktape-industries/task/1";
    register_under(&host, TASK, task, Parent::Entry(PAGE.into())).unwrap();
    assert_eq!(filed(&host, task), Some(Parent::Entry("pages/7".into())));
}

fn register_under(
    host: &MockHost,
    program: &str,
    address: &str,
    under: Parent,
) -> Result<(), Error> {
    let resources = vec![Registration {
        address: address.into(),
        members: vec![],
        under: Some(under),
    }];
    by_program(host, program, Op::Register { resources })
}

fn level(host: &MockHost, parent: Parent) -> Vec<String> {
    let query = Query::Level {
        parent,
        page: first_page(),
    };
    match ask(host, query) {
        Reply::Level(rows) => (rows.items.into_iter())
            .map(|placed| match placed {
                Placed::Entry(entry) => entry.address,
                Placed::Folder(folder) => folder.name,
            })
            .collect(),
        other => panic!("{other:?}"),
    }
}

const TASK: &str = "ducktape-industries/task";
const FILES: &str = "ducktape-industries/files";

#[test]
fn a_registration_said_again_as_it_stands_moves_nothing_and_files_only_what_is_filed_nowhere() {
    let host = host();
    register(&host, CHAT, DM, &[15, 18]).unwrap();
    register(&host, CHAT, OTHER_DM, &[15, 21]).unwrap();
    register(&host, CHAT, DM, &[18, 15, 15]).unwrap();
    assert_eq!(personal(&host, 15), [OTHER_DM, DM]);
    let task = "@ducktape-industries/task/1";
    register(&host, PAGES, PAGE, &[]).unwrap();
    file(&host, PAGE, Parent::Top).unwrap();
    register_under(&host, TASK, task, Parent::Entry(PAGE.into())).unwrap();
    assert_eq!(filed(&host, task), Some(Parent::Entry(PAGE.into())));
    file(&host, task, Parent::Top).unwrap();
    register_under(&host, TASK, task, Parent::Entry(PAGE.into())).unwrap();
    assert_eq!(filed(&host, task), Some(Parent::Top), "filed where it is");
    let addresses = vec![task.into()];
    by_account(&host, Op::Unfile { addresses }).unwrap();
    register(&host, TASK, task, &[]).unwrap();
    assert_eq!(
        filed(&host, task),
        None,
        "said with no parent, filed nowhere"
    );
    register_under(&host, TASK, task, Parent::Entry(PAGE.into())).unwrap();
    assert_eq!(filed(&host, task), Some(Parent::Entry(PAGE.into())));
}

#[test]
fn a_resource_registered_under_a_parent_is_filed_last_there_only_where_the_shared_tree_holds_it() {
    let host = host();
    let task = "@ducktape-industries/task/1";
    let in_a_dm = "@ducktape-industries/task/2";
    let under_a_removed_page = "@ducktape-industries/task/3";
    register(&host, CHAT, DM, &[15, 18]).unwrap();
    register(&host, PAGES, PAGE, &[]).unwrap();
    by_program(&host, PAGES, Op::RegistersAll).unwrap();
    file(&host, BLOCK_OF_PAGE, Parent::Entry(PAGE.into())).unwrap();
    register_under(&host, TASK, task, Parent::Entry(PAGE.into())).unwrap();
    register_under(&host, TASK, in_a_dm, Parent::Entry(DM.into())).unwrap();
    let removed = Parent::Entry(OTHER_PAGE.into());
    register_under(&host, TASK, under_a_removed_page, removed).unwrap();
    assert_eq!(filed(&host, task), Some(Parent::Entry(PAGE.into())));
    assert_eq!(
        level(&host, Parent::Entry(PAGE.into())),
        [BLOCK_OF_PAGE, task]
    );
    assert_eq!(filed(&host, in_a_dm), None);
    assert_eq!(filed(&host, under_a_removed_page), None);
    assert_eq!(ungrouped(&host, TASK), [in_a_dm, under_a_removed_page]);
    let misspelled = Parent::Entry("duck://chat/design".into());
    assert!(register_under(&host, TASK, "@ducktape-industries/task/4", misspelled).is_err());
}

#[test]
fn a_move_carries_what_was_filed_at_and_below_the_old_path_and_ends_what_it_replaces() {
    let host = host();
    let jobs = "@ducktape-industries/files/shared/jobs";
    let draft = "@ducktape-industries/files/shared/jobs/draft.md";
    let done = "@ducktape-industries/files/shared/done";
    let done_draft = "@ducktape-industries/files/shared/done/draft.md";
    let design = folder(&host, "design");
    file(&host, jobs, Parent::Folder(design)).unwrap();
    file(&host, draft, Parent::Entry(jobs.into())).unwrap();
    file(&host, ROOM, Parent::Entry(draft.into())).unwrap();
    file(&host, done, Parent::Top).unwrap();
    let moves = vec![(jobs.to_owned(), done.to_owned())];
    let carried = Op::Moved { moves };
    assert!(by_program(&host, CHAT, carried.clone()).is_err());
    by_program(&host, FILES, carried).unwrap();
    assert_eq!(filed(&host, jobs), None);
    assert_eq!(filed(&host, draft), None);
    assert_eq!(filed(&host, done), Some(Parent::Folder(design)));
    assert_eq!(level(&host, Parent::Top), ["design"]);
    assert_eq!(level(&host, Parent::Folder(design)), [done]);
    assert_eq!(level(&host, Parent::Entry(done.into())), [done_draft]);
    assert_eq!(filed(&host, ROOM), Some(Parent::Entry(done_draft.into())));
}
