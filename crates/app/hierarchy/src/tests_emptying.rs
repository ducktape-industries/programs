//! A folder deleted with what is in it, over a MockHost whose pages and tasks say whose each is: what
//! the query names, in which order and in pages of any length, and what stands once those ops are sent.
//! A page goes by its own program's op, which can bring it back, and a task is only over.
use ::program::implements::Called;
use ::program::{Error, MockHost, Program, Sibling, code};
use resource_trait::Leaves;

use crate::tests_by_trait::{made, tells_as};
use crate::tests_kept::{
    ORTHORY, PAGES, TECH, file, filed, from_pages, host, kept_folder, send, shared,
};
use crate::*;

const TASKS: &str = "ducktape-industries/task";
const GUIDE: &str = "@ducktape-industries/pages/1";
const UNDER_GUIDE: &str = "@ducktape-industries/pages/11";
const TASK_UNDER_GUIDE: &str = "@ducktape-industries/task/15";
const NOTES: &str = "@ducktape-industries/pages/12";
const ORTHORYS: &str = "@ducktape-industries/pages/2";
const UNDER_ORTHORYS: &str = "@ducktape-industries/pages/13";
const A_FILE: &str = "@ducktape-industries/files/shared/plan.md";
const A_TASK: &str = "@ducktape-industries/task/14";
const ORTHORYS_TASK: &str = "@ducktape-industries/task/2";

/// What is numbered from 1 on is tech's, and any other is orthory's.
fn removal(tail: &[String], by: u64, leaves: Leaves) -> Option<resource_trait::Removal> {
    let maker = match tail[0].starts_with('1') {
        true => TECH,
        false => ORTHORY,
    };
    let op = format!("remove {}", tail[0]).into_bytes();
    (maker == by).then_some(resource_trait::Removal { op, leaves })
}

fn answering(leaves: Leaves) -> Sibling {
    Box::new(move |_, request| {
        if Called::opened::<personal_trait::Op, personal_trait::Query>(request).is_some() {
            return Ok(abi::encode(&personal_trait::Reply::Alone(true)));
        }
        let asked = Called::opened::<resource_trait::Op, resource_trait::Query>(request);
        let Some(resource_trait::Query::Removals { tails, by }) = asked else {
            panic!("a program is asked how each of its things is taken away");
        };
        let removals = (tails.iter()).map(|tail| removal(tail, by, leaves));
        let removals = removals.collect();
        Ok(abi::encode(&resource_trait::Reply::Removals(removals)))
    })
}

fn network() -> MockHost {
    let host = host();
    let files: Sibling = Box::new(|_, _| Err(Error::new(code::UNSUPPORTED, "built before that")));
    let mut chain = host.borrow_mut();
    chain
        .siblings
        .insert(PAGES.into(), answering(Leaves::AWayBack));
    chain
        .siblings
        .insert(TASKS.into(), answering(Leaves::Itself));
    (chain.siblings).insert("ducktape-industries/files".into(), files);
    drop(chain);
    host
}

fn asked(host: &MockHost, folder: FolderId, by: u64, page: PageRequest) -> Result<Reply, Error> {
    let env = MockHost::env(PROGRAM).signed(format!("key-{by}").into_bytes(), None);
    Hierarchy::query(&host.query(env), Query::Emptying { folder, by, page })
}

fn a_page(host: &MockHost, folder: FolderId, by: u64, page: PageRequest) -> PageResponse<Leaving> {
    match asked(host, folder, by, page).unwrap() {
        Reply::Emptying(page) => page,
        other => panic!("emptying answers another reply: {other:?}"),
    }
}

fn emptying(host: &MockHost, folder: FolderId, by: u64) -> Vec<Leaving> {
    a_page(host, folder, by, PageRequest::first(50)).items
}

fn is_deleted(host: &MockHost, folder: FolderId, by: u64) -> bool {
    let refused = asked(host, folder, by, PageRequest::first(50)).unwrap_err();
    refused.code == code::NOT_FOUND
}

/// tech's page with a page and a task under it, a folder within with another page, a page of orthory's
/// with one of tech's under it, a file, whose program tells of no way to take one away, and a task.
fn a_folder_of_things(host: &MockHost) -> (FolderId, FolderId) {
    let top = shared(host, "Tutorials");
    let within = made_within(host, TECH, top);
    let tree = [
        (GUIDE, Parent::Folder(top)),
        (UNDER_GUIDE, Parent::Entry(GUIDE.into())),
        (TASK_UNDER_GUIDE, Parent::Entry(GUIDE.into())),
        (NOTES, Parent::Folder(within)),
        (ORTHORYS, Parent::Folder(top)),
        (UNDER_ORTHORYS, Parent::Entry(ORTHORYS.into())),
        (A_FILE, Parent::Folder(top)),
        (A_TASK, Parent::Folder(top)),
    ];
    for (address, parent) in tree {
        file(host, TECH, address, parent).unwrap();
    }
    (top, within)
}

/// orthory's page with a task of theirs under it, in a folder of their Personal Workspace.
fn a_personal_folder_of_things(host: &MockHost) -> (FolderId, FolderId) {
    let kept = kept_folder(host, ORTHORY);
    let within = made_within(host, ORTHORY, kept);
    tells_as(host, PAGES, made(ORTHORYS, None, ORTHORY)).unwrap();
    tells_as(host, TASKS, made(ORTHORYS_TASK, None, ORTHORY)).unwrap();
    file(host, ORTHORY, ORTHORYS, Parent::Folder(within)).unwrap();
    let under = Parent::Entry(ORTHORYS.into());
    file(host, ORTHORY, ORTHORYS_TASK, under).unwrap();
    (kept, within)
}

fn made_within(host: &MockHost, by: u64, top: FolderId) -> FolderId {
    let within = Op::CreateFolder {
        name: "More".into(),
        description: String::new(),
        parent: Some(top),
        spot: Spot::First,
    };
    send(host, by, within).unwrap();
    abi::decode(&host.borrow().output).unwrap()
}

fn named(child: &Child) -> String {
    match child {
        Child::Folder(folder) => format!("folder {folder}"),
        Child::Entry(address) => address.clone(),
    }
}

fn names(listed: &[Leaving]) -> Vec<String> {
    listed.iter().map(|one| named(&one.child)).collect()
}

/// What is sent, in words: another program's op as that program wrote it.
fn said(sends: &Option<Vec<Sends>>) -> Option<Vec<String>> {
    let said = sends.as_ref()?.iter().map(|sends| {
        if sends.program != PROGRAM {
            return String::from_utf8(sends.payload.clone()).unwrap();
        }
        match abi::decode(&sends.payload).unwrap() {
            Op::DeleteFolder { folder } => format!("delete folder {folder}"),
            Op::Unfile { addresses } => format!("unfile {}", addresses.join(" ")),
            Op::UnfileKept { addresses } => format!("unfile kept {}", addresses.join(" ")),
            other => panic!("{other:?} deletes no folder"),
        }
    });
    Some(said.collect())
}

/// Does what whoever deletes the folder does: sends each op in its order. A page removed tells the
/// workspace that it ended, as pages does, and a task cancelled stands where it is filed.
fn sent(host: &MockHost, by: u64, ops: impl IntoIterator<Item = Option<Vec<Sends>>>) {
    let ops = ops
        .into_iter()
        .flat_map(|sends| sends.expect("nothing keeps the folder"));
    for Sends { program, payload } in ops {
        if program == PROGRAM {
            send(host, by, abi::decode(&payload).unwrap()).unwrap();
            continue;
        }
        if program == TASKS {
            continue;
        }
        assert_eq!(program, PAGES);
        let removed = String::from_utf8(payload).unwrap();
        let page = removed.strip_prefix("remove ").unwrap();
        let addresses = vec![format!("@{PAGES}/{page}")];
        from_pages(host, Op::End { addresses }).unwrap();
    }
}

fn trail(host: &MockHost, address: &str) -> Option<Vec<Step>> {
    let addresses = vec![address.to_owned()];
    let env = MockHost::env(PROGRAM);
    let Reply::Trails(trails) =
        Hierarchy::query(&host.query(env), Query::Trails { addresses }).unwrap()
    else {
        panic!("trails answers another reply");
    };
    trails.into_iter().next().unwrap().1
}

#[test]
fn everything_in_a_folder_is_named_before_what_holds_it_with_the_ops_of_whoever_deletes() {
    let host = network();
    let (top, within) = a_folder_of_things(&host);
    let listed = emptying(&host, top, TECH);
    let deletes = [within, top].map(|folder| format!("delete folder {folder}"));
    let folders = [within, top].map(|folder| format!("folder {folder}"));
    let unfiles = |address: &str| format!("unfile {address}");
    let expected: Vec<(&str, Fate, Vec<String>, Vec<String>)> = vec![
        (
            NOTES,
            Fate::Recoverable,
            vec!["remove 12".into()],
            vec![unfiles(NOTES)],
        ),
        (
            &folders[0],
            Fate::Gone,
            vec![deletes[0].clone()],
            vec![deletes[0].clone()],
        ),
        (
            UNDER_GUIDE,
            Fate::Recoverable,
            vec!["remove 11".into()],
            vec![],
        ),
        (
            TASK_UNDER_GUIDE,
            Fate::Ended,
            vec!["remove 15".into()],
            vec![],
        ),
        (
            GUIDE,
            Fate::Recoverable,
            vec!["remove 1".into()],
            vec![unfiles(GUIDE)],
        ),
        (
            UNDER_ORTHORYS,
            Fate::Recoverable,
            vec!["remove 13".into()],
            vec![],
        ),
        (
            ORTHORYS,
            Fate::Stays,
            vec![unfiles(ORTHORYS)],
            vec![unfiles(ORTHORYS)],
        ),
        (
            A_FILE,
            Fate::Stays,
            vec![unfiles(A_FILE)],
            vec![unfiles(A_FILE)],
        ),
        (
            A_TASK,
            Fate::Ended,
            vec!["remove 14".into(), unfiles(A_TASK)],
            vec![unfiles(A_TASK)],
        ),
        (
            &folders[1],
            Fate::Gone,
            vec![deletes[1].clone()],
            vec![deletes[1].clone()],
        ),
    ];
    assert_eq!(listed.len(), expected.len());
    for (one, (name, fate, with_all, alone)) in listed.iter().zip(expected) {
        assert_eq!(named(&one.child), name);
        assert_eq!(one.fate, fate, "{name}");
        assert_eq!(said(&one.with_all), Some(with_all), "{name}");
        assert_eq!(said(&one.alone), Some(alone), "{name}");
    }
}

#[test]
fn a_page_of_any_length_goes_on_where_the_one_before_it_ended() {
    let host = network();
    let (top, _) = a_folder_of_things(&host);
    let whole = emptying(&host, top, TECH);
    for limit in 1..=whole.len() as u64 {
        let mut read = Vec::new();
        let mut page = PageRequest::first(limit);
        loop {
            let one = a_page(&host, top, TECH, page);
            assert!(one.items.len() as u64 <= limit);
            read.extend(one.items);
            let Some(next) = one.next else {
                break;
            };
            page = PageRequest::resume(Some(next), limit);
        }
        assert_eq!(read, whole, "read {limit} at a time");
    }
}

#[test]
fn sent_in_that_order_they_delete_the_folder_and_leave_what_is_others() {
    let host = network();
    let (top, within) = a_folder_of_things(&host);
    let listed = emptying(&host, top, TECH);
    sent(&host, TECH, listed.into_iter().map(|one| one.with_all));
    assert!(is_deleted(&host, top, TECH));
    assert!(is_deleted(&host, within, TECH));
    assert_eq!(trail(&host, ORTHORYS), None);
    assert_eq!(trail(&host, A_TASK), None);
}

#[test]
fn the_folder_alone_goes_and_leaves_every_thing_and_what_is_under_it() {
    let host = network();
    let (top, _) = a_folder_of_things(&host);
    let listed = emptying(&host, top, ORTHORY);
    sent(&host, ORTHORY, listed.into_iter().map(|one| one.alone));
    assert_eq!(trail(&host, GUIDE), None);
    let guide = Step::Entry(GUIDE.into());
    assert_eq!(trail(&host, UNDER_GUIDE), Some(vec![guide]));
    assert!(is_deleted(&host, top, TECH));
}

#[test]
fn what_stays_of_a_folder_in_a_personal_workspace_stays_in_that_workspace() {
    let host = network();
    let (kept, within) = a_personal_folder_of_things(&host);
    let listed = emptying(&host, within, ORTHORY);
    let folder = format!("folder {within}");
    assert_eq!(names(&listed), [ORTHORYS_TASK, ORTHORYS, &folder]);
    sent(&host, ORTHORY, listed.into_iter().map(|one| one.with_all));
    assert!(is_deleted(&host, within, ORTHORY));
    let at_its_top = Some(Parent::Folder(kept));
    assert_eq!(filed(&host, ORTHORY, ORTHORYS_TASK), at_its_top);
    assert_eq!(filed(&host, TECH, ORTHORYS_TASK), None);

    let host = network();
    let (kept, within) = a_personal_folder_of_things(&host);
    let listed = emptying(&host, within, ORTHORY);
    sent(&host, ORTHORY, listed.into_iter().map(|one| one.alone));
    assert!(is_deleted(&host, within, ORTHORY));
    let at_its_top = Some(Parent::Folder(kept));
    assert_eq!(filed(&host, ORTHORY, ORTHORYS), at_its_top);
    let under_the_page = Some(Parent::Entry(ORTHORYS.into()));
    assert_eq!(filed(&host, ORTHORY, ORTHORYS_TASK), under_the_page);
}

#[test]
fn a_personal_workspace_goes_with_what_is_gone_and_stands_while_anything_in_it_would() {
    let host = network();
    let (kept, _) = a_personal_folder_of_things(&host);
    let listed = emptying(&host, kept, ORTHORY);
    let keep_it: Vec<(bool, bool)> = (listed.iter())
        .map(|one| (one.with_all.is_none(), one.alone.is_none()))
        .collect();
    let folder = (false, false);
    assert_eq!(keep_it, [(true, false), (false, true), folder, folder]);
    let refused = asked(&host, kept, TECH, PageRequest::first(50)).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);

    let host = network();
    let kept = kept_folder(&host, ORTHORY);
    tells_as(&host, PAGES, made(ORTHORYS, None, ORTHORY)).unwrap();
    file(&host, ORTHORY, ORTHORYS, Parent::Folder(kept)).unwrap();
    let listed = emptying(&host, kept, ORTHORY);
    sent(&host, ORTHORY, listed.into_iter().map(|one| one.with_all));
    assert!(is_deleted(&host, kept, ORTHORY));
}
