//! Sealed folders over openmls devices: a folder's group sealed on a reader's device, commits that
//! follow its read policy (ownership seated beside) and identity's removals, and writes held to
//! name ids below the folder, its current epoch and a wrap.
use std::rc::Rc;

use ::program::Sibling;
use identity_contract::mock::{Roster, identity_role};
use mls_groups::testing::{Handset, MlsKeyPackage, Shared, bytes};
use ownership::{Party as Owner, Writers};
use shareable_trait::Shareable;

use super::*;
use crate::sight::{Asked, Sight};

const FOLDER: &str = "/shared/company";
const ID: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const MOVED: &[u8] = &[11; 32];
const ANOTHER: &[u8] = &[12; 32];

fn laptop(account: u64) -> Vec<u8> {
    vec![account as u8; 32]
}

fn people() -> Roster {
    let agent = Profile {
        kind: Kind::System("dee".into()),
        ..profile(4, "dee")
    };
    let profiles = [profile(1, "ada"), profile(2, "bo"), profile(3, "cy"), agent];
    let laptops = (1..=4u64).map(|n| (laptop(n), n));
    Roster {
        keys: laptops
            .chain([(MOVED, 1), (ANOTHER, 1)].map(|(key, n)| (key.to_vec(), n)))
            .collect(),
        profiles: profiles.into_iter().map(|p| (p.number, p)).collect(),
    }
}

fn group_of(folder: &str) -> Vec<u8> {
    abi::encode(&(b"net".to_vec(), PROGRAM.to_owned(), folder.to_owned()))
}

struct Folder {
    host: MockHost,
    owners: MockHost,
    registry: Shared,
    height: u64,
}

impl Folder {
    fn new() -> Folder {
        let host = host();
        let registry: Shared = Rc::default();
        let (roster, shared) = (people(), registry.clone());
        let answer: Sibling =
            Box::new(move |_, request| {
                match mls_groups::testing::identity_answer(&shared.borrow(), request) {
                    Some(answer) => Ok(answer),
                    None => identity_role(&roster, request),
                }
            });
        let identity = MockHost::role(abi::role::IDENTITY);
        host.borrow_mut().siblings.insert(identity, answer);
        let owners = MockHost::default();
        owners.identity(people());
        host.sibling::<ownership::Ownership>(MockHost::role(abi::role::OWNERSHIP), &owners);
        Folder {
            host,
            owners,
            registry,
            height: 1,
        }
    }

    fn env(&mut self, program: &str, account: u64, key: &[u8]) -> Env {
        self.height += 1;
        Env {
            height: self.height,
            ..MockHost::env(program).signed(key.to_vec(), Some(account))
        }
    }

    fn run(&mut self, account: u64, key: &[u8], op: Op) -> Result<(), Error> {
        let env = self.env(PROGRAM, account, key);
        let ctx = self.host.exec(env);
        self.host.attempt(|| Files::execute(&ctx, op))
    }

    fn own(&mut self, account: u64, op: ownership::Op) -> u64 {
        let env = self.env(ownership::PROGRAM, account, &laptop(account));
        let ctx = self.owners.exec(env);
        ownership::Ownership::execute(&ctx, op).unwrap();
        abi::decode(&self.owners.take_output()).unwrap_or_default()
    }

    fn policy(&mut self, name: &str, write: Writers) -> u64 {
        let name = name.into();
        self.own(1, ownership::Op::Create { name, write })
    }

    fn handset(&self, account: u64) -> Handset {
        let registry = &self.registry;
        mls_groups::testing::handset(
            registry,
            PROGRAM,
            b"net",
            group_of,
            account,
            laptop(account),
        )
    }

    fn publish(&mut self, device: &Handset) -> MlsKeyPackage {
        let package = device.key_package();
        let op = Op::PublishKeyPackages {
            key_packages: vec![bytes(&package)],
            last_resort: None,
        };
        let account = u64::from(device.key[0]);
        self.run(account, &device.key.clone(), op).unwrap();
        package
    }

    fn ask(&self, query: Query) -> Reply {
        Files::query(&self.host.query(MockHost::env(PROGRAM)), query).unwrap()
    }

    fn ask_as(&self, key: Option<&[u8]>, query: Query) -> Reply {
        Files::query(&self.host.query(env_of(key)), query).unwrap()
    }

    fn state(&self) -> SealedState {
        let asked = Query::Sealed {
            path: format!("{FOLDER}/{ID}"),
        };
        let Reply::Sealed(Some(state)) = self.ask(asked) else {
            panic!("{FOLDER} is sealed");
        };
        state
    }

    fn sealed_put(&self, epoch: u64, name: &str, wrap: Option<&str>) -> Change {
        let mut meta = BTreeMap::from([(crate::sealed::EPOCH.to_owned(), epoch.to_string())]);
        if let Some(wrap) = wrap {
            meta.insert(crate::sealed::WRAP.to_owned(), wrap.to_owned());
        }
        Change::Put {
            path: format!("{FOLDER}/{name}"),
            exec: false,
            meta,
            content: chunks(&self.host, b"ciphertext"),
        }
    }
}

fn env_of(key: Option<&[u8]>) -> Env {
    let key = key.map_or_else(Vec::new, <[u8]>::to_vec);
    MockHost::env(PROGRAM).signed(key, None)
}

fn plain(changes: Vec<Change>) -> Op {
    Op::Commit {
        base: None,
        message: "work".into(),
        changes,
    }
}

fn mkdir(path: &str) -> Op {
    plain(vec![Change::Mkdir { path: path.into() }])
}

fn seal(path: &str, read: u64, recover: u64) -> Op {
    Op::SealFolder {
        path: path.into(),
        read,
        recover,
        audit: recover,
        layout: Layout::Company,
    }
}

fn write(epoch: u64, changes: Vec<Change>) -> Op {
    Op::SealedCommit {
        folder: FOLDER.into(),
        epoch,
        base: None,
        message: "sealed".into(),
        changes,
    }
}

fn commit_folder(commit: Vec<u8>, welcome: Option<Vec<u8>>, chain: u8) -> Op {
    Op::CommitFolder {
        path: FOLDER.into(),
        commit,
        welcome,
        chain: vec![chain],
    }
}

fn refusal(result: Result<(), Error>) -> String {
    match result {
        Ok(()) => panic!("taken, where a refusal was due"),
        Err(refused) => refused.code,
    }
}

fn opened() -> (Folder, Handset, Handset, MlsKeyPackage, u64) {
    let mut folder = Folder::new();
    let ada = folder.handset(1);
    let bo = folder.handset(2);
    let key = ada.key.clone();
    folder.run(1, &key, mkdir(FOLDER)).unwrap();
    let guard = Op::Guard {
        path: FOLDER.into(),
    };
    folder.run(1, &key, guard).unwrap();
    let read = folder.policy("readers", Writers::Listed(vec![Owner::Account(2)]));
    let recover = folder.policy("owners", Writers::Owner);
    let package = folder.publish(&bo);
    folder.run(1, &key, seal(FOLDER, read, recover)).unwrap();
    (folder, ada, bo, package, read)
}

fn joined() -> (Folder, Handset, Handset, u64) {
    let (mut folder, mut ada, mut bo, package, read) = opened();
    ada.found(FOLDER);
    let (commit, welcome) = ada.add(&[package]);
    let key = ada.key.clone();
    folder
        .run(1, &key, commit_folder(commit, Some(welcome.clone()), 7))
        .unwrap();
    ada.merge();
    bo.join(&welcome);
    (folder, ada, bo, read)
}

#[test]
fn a_folder_seals_on_a_readers_device_and_takes_writes_once_a_commit_adds_every_reader() {
    let (mut folder, mut ada, mut bo, package, _) = opened();
    let state = folder.state();
    assert_eq!(state.folder, FOLDER);
    assert_eq!((state.group.epoch, state.group.leaves.len()), (0, 1));
    assert!(state.behind.is_some(), "bo reads it but holds no leaf yet");
    let early = folder.sealed_put(0, ID, Some("00"));
    let key = ada.key.clone();
    let held = folder.run(1, &key, write(0, vec![early]));
    assert_eq!(refusal(held), code::WRONG_STATE, "commit first");
    ada.found(FOLDER);
    let (commit, welcome) = ada.add(&[package]);
    let taken = folder.run(1, &key, commit_folder(commit, Some(welcome), 7));
    taken.unwrap();
    ada.merge();
    let asked = Query::FolderWelcome {
        path: FOLDER.into(),
        epoch: 0,
    };
    let Reply::Welcome(Some(welcome)) = folder.ask(asked) else {
        panic!("the commit at epoch 0 carried a welcome");
    };
    bo.join(&welcome);
    assert_eq!(bo.export("folder"), ada.export("folder"), "one folder key");
    let state = folder.state();
    assert_eq!((state.group.epoch, state.behind), (1, None));
    let asked = Query::Chain {
        path: FOLDER.into(),
        from: 0,
        limit: 10,
    };
    assert_eq!(folder.ask(asked), Reply::Chain(vec![(1, vec![7])]));
    let readers = |after: Option<u64>, limit: u32| {
        folder.ask(Query::Readers {
            path: format!("{FOLDER}/{ID}"),
            after,
            limit,
        })
    };
    assert_eq!(readers(None, 10), Reply::Readers(vec![1, 2]));
    assert_eq!(readers(Some(1), 1), Reply::Readers(vec![2]));
    assert_eq!(readers(Some(2), 10), Reply::Readers(Vec::new()));
    let file = folder.sealed_put(1, ID, Some("00"));
    folder
        .run(2, &bo.key.clone(), write(1, vec![file]))
        .unwrap();
    let asked = Query::Stat {
        path: format!("{FOLDER}/{ID}"),
        at: None,
    };
    let Reply::Stat { entry, .. } = folder.ask(asked) else {
        panic!("Stat answers an entry");
    };
    assert!(entry.is_some(), "bo's write is there");
}

#[test]
fn a_write_in_a_sealed_folder_is_announced_to_those_who_read_it() {
    let (mut folder, ada, _, _) = joined();
    folder.host.take_emissions();
    let sealed = folder.sealed_put(1, ID, Some("00"));
    let env = watchers::announcing_as(folder.env(PROGRAM, 1, &ada.key));
    let ctx = folder.host.exec(env);
    let written = || Files::execute(&ctx, write(1, vec![sealed]));
    folder.host.attempt(written).unwrap();
    let told = watchers::announced_to(&folder.host).into_iter();
    let readers: Vec<_> = told.map(|(_, readers)| readers).collect();
    assert_eq!(readers, [Some(vec![1, 2])]);
}

#[test]
fn a_sealed_write_holds_name_ids_below_the_folder_at_its_epoch_with_a_wrap() {
    let (mut folder, ada, bo, _) = joined();
    let key = bo.key.clone();
    let clear = put(&folder.host, &format!("{FOLDER}/{ID}"), "in clear");
    let held = folder.run(2, &key, plain(vec![clear]));
    assert_eq!(refusal(held), code::WRONG_STATE, "a plain commit");
    let link = Change::Symlink {
        path: format!("{FOLDER}/{ID}"),
        target: "/shared".into(),
    };
    let outside = Change::Mkdir {
        path: format!("/shared/{ID}"),
    };
    let refused = [
        (
            folder.sealed_put(1, "notes.md", Some("00")),
            "a name in clear",
        ),
        (
            folder.sealed_put(0, ID, Some("00")),
            "a wrap under another epoch",
        ),
        (folder.sealed_put(1, ID, None), "no wrap"),
        (link, "a symlink"),
        (outside, "a path outside the folder"),
    ];
    for (change, why) in refused {
        let held = folder.run(2, &key, write(1, vec![change]));
        assert_eq!(refusal(held), code::INVALID_INPUT, "{why}");
    }
    let old = folder.sealed_put(0, ID, Some("00"));
    let held = folder.run(2, &key, write(0, vec![old]));
    assert_eq!(refusal(held), code::WRONG_STATE, "an epoch gone by");
    let stranger = folder.handset(3);
    let file = folder.sealed_put(1, ID, Some("00"));
    let held = folder.run(3, &stranger.key.clone(), write(1, vec![file]));
    assert_eq!(
        refusal(held),
        code::UNAUTHORIZED,
        "a device holding no leaf"
    );
    let unguard = Op::Unguard {
        path: FOLDER.into(),
    };
    let held = folder.run(1, &ada.key.clone(), unguard);
    assert_eq!(refusal(held), code::WRONG_STATE, "its guard stays");
    let drop = plain(vec![Change::Remove {
        path: "/shared".into(),
    }]);
    let held = folder.run(1, &ada.key.clone(), drop);
    assert_eq!(refusal(held), code::WRONG_STATE, "a folder above it goes");
}

#[test]
fn a_read_policy_edit_holds_the_folder_until_a_commit_matches_its_readers() {
    let (mut folder, mut ada, _bo, read) = joined();
    let edit = ownership::Op::Edit {
        policy: read,
        name: "readers".into(),
        write: Writers::Owner,
    };
    folder.own(1, edit);
    let state = folder.state();
    assert!(
        state.behind.is_some(),
        "the policy moved past the folder's commit"
    );
    let key = ada.key.clone();
    let file = folder.sealed_put(1, ID, Some("00"));
    let held = folder.run(1, &key, write(1, vec![file]));
    assert_eq!(refusal(held), code::WRONG_STATE, "commit first");
    let removed = ada.remove(&[1]);
    folder
        .run(1, &key, commit_folder(removed, None, 8))
        .unwrap();
    ada.merge();
    assert_eq!(folder.state().behind, None);
    let file = folder.sealed_put(2, ID, Some("00"));
    folder.run(1, &key, write(2, vec![file])).unwrap();
}

#[test]
fn a_gone_device_holds_the_folder_from_the_block_it_left_until_a_commit_removes_its_leaf() {
    let (mut folder, mut ada, bo, _) = joined();
    folder.registry.borrow_mut().remove(&bo.key);
    assert!(
        folder.state().behind.is_some(),
        "a key of a reader left since the folder's commit"
    );
    let key = ada.key.clone();
    let file = folder.sealed_put(1, ID, Some("00"));
    let held = folder.run(1, &key, write(1, vec![file]));
    assert_eq!(refusal(held), code::WRONG_STATE, "commit first");
    let removed = ada.remove(&[1]);
    folder
        .run(1, &key, commit_folder(removed, None, 9))
        .unwrap();
    ada.merge();
    assert_eq!(folder.state().behind, None);
    let file = folder.sealed_put(2, ID, Some("00"));
    folder.run(1, &key, write(2, vec![file])).unwrap();
}

#[test]
fn a_folder_seals_guarded_empty_read_by_people_and_apart_from_another_sealed_folder() {
    let mut folder = Folder::new();
    let ada = folder.handset(1);
    let key = ada.key.clone();
    folder.run(1, &key, mkdir(FOLDER)).unwrap();
    let mine = folder.policy("mine", Writers::Owner);
    let anyone = folder.policy("anyone", Writers::Anyone);
    let held = folder.run(1, &key, seal(FOLDER, mine, mine));
    assert_eq!(refusal(held), code::WRONG_STATE, "no guard of its own");
    let guard = Op::Guard {
        path: FOLDER.into(),
    };
    folder.run(1, &key, guard).unwrap();
    let held = folder.run(1, &key, seal(FOLDER, anyone, mine));
    assert_eq!(
        refusal(held),
        code::INVALID_INPUT,
        "a policy that lets anyone in"
    );
    let clear = put(&folder.host, &format!("{FOLDER}/notes.md"), "in clear");
    folder.run(1, &key, plain(vec![clear])).unwrap();
    let held = folder.run(1, &key, seal(FOLDER, mine, mine));
    assert_eq!(refusal(held), code::WRONG_STATE, "a folder holding files");
    let inner = format!("{FOLDER}/inner");
    folder.run(1, &key, mkdir(&inner)).unwrap();
    let guard = Op::Guard {
        path: inner.clone(),
    };
    folder.run(1, &key, guard).unwrap();
    folder.run(1, &key, seal(&inner, mine, mine)).unwrap();
    let below = format!("{inner}/{ID}");
    let made = Op::SealedCommit {
        folder: inner.clone(),
        epoch: 0,
        base: None,
        message: "a folder".into(),
        changes: vec![Change::Mkdir {
            path: below.clone(),
        }],
    };
    folder.run(1, &key, made).unwrap();
    let guard = Op::Guard {
        path: below.clone(),
    };
    folder.run(1, &key, guard).unwrap();
    let held = folder.run(1, &key, seal(&below, mine, mine));
    assert_eq!(refusal(held), code::WRONG_STATE, "inside a sealed folder");
}

#[test]
fn a_reader_added_to_the_read_policy_holds_the_folder_until_a_commit_adds_its_device() {
    let (mut folder, mut ada, _bo, read) = joined();
    let cy = folder.handset(3);
    let package = folder.publish(&cy);
    let edit = ownership::Op::Edit {
        policy: read,
        name: "readers".into(),
        write: Writers::Listed(vec![Owner::Account(2), Owner::Account(3)]),
    };
    folder.own(1, edit);
    assert!(folder.state().behind.is_some(), "cy reads it now");
    let key = ada.key.clone();
    let empty = ada.update();
    let held = folder.run(1, &key, commit_folder(empty, None, 8));
    assert_eq!(refusal(held), code::WRONG_STATE, "cy holds no leaf");
    ada.clear();
    let (commit, welcome) = ada.add(&[package]);
    folder
        .run(1, &key, commit_folder(commit, Some(welcome), 8))
        .unwrap();
    ada.merge();
    assert_eq!(folder.state().behind, None);
}

#[test]
fn a_sealed_write_goes_as_the_account_whose_device_holds_the_leaf() {
    let (mut folder, _ada, bo, _) = joined();
    let file = folder.sealed_put(1, ID, Some("00"));
    let env = folder.env(PROGRAM, 2, &bo.key);
    let env = Env {
        sender: Some(Principal::Account(900)),
        ..env
    };
    let ctx = folder.host.exec(env);
    let held = folder
        .host
        .attempt(|| Files::execute(&ctx, write(1, vec![file])));
    assert_eq!(
        refusal(held),
        code::UNAUTHORIZED,
        "a program's account in bo's frame"
    );
}

#[test]
fn nothing_is_put_over_a_folder_holding_a_sealed_one() {
    let mut folder = Folder::new();
    let ada = folder.handset(1);
    let key = ada.key.clone();
    let inner = format!("{FOLDER}/inner");
    folder.run(1, &key, mkdir(FOLDER)).unwrap();
    folder.run(1, &key, mkdir(&inner)).unwrap();
    let guard = Op::Guard {
        path: inner.clone(),
    };
    folder.run(1, &key, guard).unwrap();
    let mine = folder.policy("mine", Writers::Owner);
    folder.run(1, &key, seal(&inner, mine, mine)).unwrap();
    let over = put(&folder.host, FOLDER, "a file over it");
    let held = folder.run(1, &key, plain(vec![over]));
    assert_eq!(refusal(held), code::WRONG_STATE, "a file put over it");
    let link = Change::Symlink {
        path: FOLDER.into(),
        target: "/shared".into(),
    };
    let held = folder.run(1, &key, plain(vec![link]));
    assert_eq!(refusal(held), code::WRONG_STATE, "a link put over it");
    let asked = Query::SealedTo {
        paths: vec![inner.clone(), FOLDER.into()],
    };
    let Reply::SealedTo(sealed) = folder.ask(asked) else {
        panic!("SealedTo answers for each path")
    };
    let sealed: Vec<_> = (sealed.iter())
        .map(|to| to.as_ref().and_then(|to| to.read()))
        .collect();
    assert_eq!(sealed, [Some(SealedTo::Group), None], "a group's own path");
    let asked = Query::Sealed { path: inner };
    assert!(
        matches!(folder.ask(asked), Reply::Sealed(Some(_))),
        "still sealed"
    );
}

#[test]
fn a_sealed_folder_its_paths_and_its_commits_show_only_to_its_readers() {
    let (mut folder, _, bo, _) = joined();
    let key = bo.key.clone();
    let open = put(&folder.host, "/shared/open.md", "open");
    folder.run(2, &key, plain(vec![open])).unwrap();
    let reader = laptop(2);
    let Reply::Head(Some(before)) = folder.ask_as(Some(&reader), Query::Head) else {
        panic!("a head");
    };
    let sealed = folder.sealed_put(1, ID, Some("00"));
    folder.run(2, &key, write(1, vec![sealed])).unwrap();
    let Reply::Head(Some(after)) = folder.ask_as(Some(&reader), Query::Head) else {
        panic!("a head");
    };
    let walked = crate::state::NamesWalk::Done;
    crate::state::NAMES_WALK.put(&folder.host.exec(env_of(None)), &walked);
    let file = format!("{FOLDER}/{ID}");
    let fresh = PageRequest::default;
    let askers = [
        (Some(laptop(2)), true, 1, "a listed reader"),
        (Some(laptop(1)), true, 1, "the owner of both policies"),
        (
            Some(laptop(3)),
            false,
            2,
            "an account neither policy admits",
        ),
        (None, false, 0, "an unsigned query"),
    ];
    for (key, sees, policies, who) in askers {
        let key = key.as_deref();
        let ctx = folder.host.query(env_of(key));
        let sight = Sight::of(&ctx);
        let hides = sight.hides(&crate::paths::segments(FOLDER).unwrap());
        assert_eq!(hides.unwrap(), !sees, "hidden, {who}");
        let asked = Asked { paths: 2, policies };
        assert_eq!(sight.newly_asked(), asked, "what telling it took, {who}");
        let at = None;
        let path = file.clone();
        let Reply::Stat { entry, .. } = folder.ask_as(key, Query::Stat { path, at }) else {
            panic!("a stat");
        };
        assert_eq!(entry.is_some(), sees, "stat, {who}");
        let (path, page) = ("/shared".to_owned(), fresh());
        let Reply::Listing { entries, .. } = folder.ask_as(key, Query::List { path, at, page })
        else {
            panic!("a listing");
        };
        let listed = entries.items.iter().any(|entry| entry.path == FOLDER);
        assert_eq!(listed, sees, "list, {who}");
        let (prefix, page) = ("/shared/".to_owned(), fresh());
        let Reply::Listing { entries, .. } = folder.ask_as(key, Query::Find { prefix, at, page })
        else {
            panic!("a find");
        };
        let paths: Vec<&str> = entries
            .items
            .iter()
            .map(|entry| entry.path.as_str())
            .collect();
        assert!(paths.contains(&"/shared/open.md"), "find, {who}: {paths:?}");
        let found = paths.iter().any(|path| path.starts_with(FOLDER));
        assert_eq!(found, sees, "find, {who}: {paths:?}");
        let named = |text: &str| {
            let (text, under, page) = (text.to_owned(), "/".to_owned(), fresh());
            let query = Query::FindByName { text, under, page };
            let Reply::Rows(rows) = folder.ask_as(key, query) else {
                panic!("rows");
            };
            rows.items.len()
        };
        let its_name = FOLDER.rsplit('/').next().unwrap();
        assert_eq!(named(its_name), usize::from(sees), "its name, {who}");
        assert_eq!(named(&ID[..8]), 0, "a name below it, {who}");
        let Reply::History(rows) = folder.ask_as(key, Query::History { page: fresh() }) else {
            panic!("a history");
        };
        let messages: Vec<&str> = rows.items.iter().map(|row| row.message.as_str()).collect();
        assert_eq!(
            messages.contains(&"sealed"),
            sees,
            "history, {who}: {messages:?}"
        );
        let kept = rows.items.iter().any(|row| row.id == after.id);
        assert!(kept, "history keeps every commit, {who}");
        let Reply::History(rows) = folder.ask_as(key, Query::Commits { page: fresh() }) else {
            panic!("the commits to read");
        };
        let read = rows.items.iter().any(|row| row.id == after.id);
        assert_eq!(read, sees, "a commit to read, {who}");
        let Reply::Head(Some(head)) = folder.ask_as(key, Query::Head) else {
            panic!("a head, {who}");
        };
        assert_eq!(head.id, after.id, "head, {who}");
        let shown = (
            head.message == "sealed",
            head.author == ::program::Principal::Account(2),
        );
        assert_eq!(shown, (sees, sees), "head's message and author, {who}");
        let shown = head.message.is_empty() && head.author == ::program::Principal::Root;
        assert_eq!(shown, !sees, "a hidden head is redacted, {who}");
        let Reply::Snapshot(Some(row)) = folder.ask_as(key, Query::Snapshot { id: after.id })
        else {
            panic!("a snapshot, {who}");
        };
        assert_eq!(row, head, "snapshot, {who}");
        let (path, at) = (file.clone(), None);
        let read = Query::Read {
            path,
            at,
            offset: 0,
            len: 4,
        };
        let read = Files::query(&folder.host.query(env_of(key)), read);
        assert_eq!(read.is_ok(), sees, "read, {who}");
        let (prefix, page) = ("/shared/".to_owned(), fresh());
        let grep = Query::GrepFiles {
            patterns: vec!["e".to_owned()],
            fold: Fold::Exact,
            prefix,
            at,
            count: false,
            page,
        };
        let Reply::Matched { files, .. } = folder.ask_as(key, grep) else {
            panic!("a grep, {who}");
        };
        let grepped = files.items.iter().any(|hit| hit.path.starts_with(FOLDER));
        assert_eq!(grepped, sees, "grep, {who}");
        let path = file.clone();
        let Reply::Owner(owner) = folder.ask_as(key, Query::Owner { path }) else {
            panic!("an owner, {who}");
        };
        assert_eq!(owner.is_some(), sees, "owner, {who}");
        let (from, to, prefix) = (before.id, after.id, "/shared".to_owned());
        let Reply::Diff(changed) = folder.ask_as(key, Query::Diff { from, to, prefix }) else {
            panic!("a diff");
        };
        assert_eq!(!changed.is_empty(), sees, "diff, {who}: {changed:?}");
        let path = file.clone();
        let Reply::Guarded(guard) = folder.ask_as(key, Query::Guarded { path }) else {
            panic!("a guard");
        };
        assert_eq!(guard.is_some(), sees, "guarded, {who}");
        let (path, page) = ("/shared".to_owned(), PageRequest::every());
        let Reply::Paths(beneath) = folder.ask_as(key, Query::GuardedBeneath { path, page }) else {
            panic!("guards beneath a path");
        };
        assert_eq!(!beneath.items.is_empty(), sees, "beneath, {who}");
    }
}

fn noded(layout: Layout) -> (Folder, Handset, Vec<MlsKeyPackage>) {
    let mut folder = Folder::new();
    let ada = folder.handset(1);
    let bo = folder.handset(2);
    let node = folder.handset(3);
    (folder.registry.borrow_mut().devices.get_mut(&node.key))
        .expect("the node's device is registered")
        .kind = identity_contract::DeviceKind::Node;
    let key = ada.key.clone();
    folder.run(1, &key, mkdir(FOLDER)).unwrap();
    let guard = Op::Guard {
        path: FOLDER.into(),
    };
    folder.run(1, &key, guard).unwrap();
    let readers = Writers::Listed(vec![Owner::Account(2), Owner::Account(3)]);
    let read = folder.policy("readers", readers);
    let recover = folder.policy("owners", Writers::Owner);
    let packages = vec![folder.publish(&bo), folder.publish(&node)];
    let sealing = Op::SealFolder {
        path: FOLDER.into(),
        read,
        recover,
        audit: recover,
        layout,
    };
    folder.run(1, &key, sealing).unwrap();
    (folder, ada, packages)
}

#[test]
fn a_company_folder_seats_its_node_device_and_a_shared_one_people_alone() {
    let (mut folder, mut ada, packages) = noded(Layout::Company);
    ada.found(FOLDER);
    let (commit, welcome) = ada.add(&packages);
    let key = ada.key.clone();
    folder
        .run(1, &key, commit_folder(commit, Some(welcome), 7))
        .unwrap();
    let state = folder.state();
    assert_eq!(state.group.leaves.iter().flatten().count(), 3);
    assert!(state.behind.is_none(), "{:?}", state.behind);

    let (mut folder, mut ada, packages) = noded(Layout::Shared);
    ada.found(FOLDER);
    let node_first = [packages[1].clone(), packages[0].clone()];
    let (commit, welcome) = ada.add(&node_first);
    let key = ada.key.clone();
    let held = folder.run(1, &key, commit_folder(commit, Some(welcome), 7));
    assert_eq!(
        refusal(held),
        code::WRONG_STATE,
        "a shared folder seats no node device"
    );
    ada.clear();
    let (commit, welcome) = ada.add(&packages[..1]);
    folder
        .run(1, &key, commit_folder(commit, Some(welcome), 7))
        .unwrap();
    let state = folder.state();
    assert_eq!(state.group.leaves.iter().flatten().count(), 2);
    assert!(state.behind.is_none(), "{:?}", state.behind);
}

#[test]
fn an_account_no_person_holds_seals_no_folder_from_a_person_device() {
    let mut folder = Folder::new();
    let dee = folder.handset(4);
    let key = dee.key.clone();
    folder.run(4, &key, mkdir(FOLDER)).unwrap();
    let guard = Op::Guard {
        path: FOLDER.into(),
    };
    folder.run(4, &key, guard).unwrap();
    let readers = Writers::Listed(vec![Owner::Account(4)]);
    let name = "readers".into();
    let read = folder.own(
        4,
        ownership::Op::Create {
            name,
            write: readers,
        },
    );
    let name = "owners".into();
    let recover = folder.own(
        4,
        ownership::Op::Create {
            name,
            write: Writers::Owner,
        },
    );
    let sealing = Op::SealFolder {
        path: FOLDER.into(),
        read,
        recover,
        audit: recover,
        layout: Layout::Company,
    };
    let sealed = folder.run(4, &key, sealing);
    assert_eq!(
        refusal(sealed),
        code::WRONG_STATE,
        "a person-kind device is a person's"
    );
}

#[test]
fn a_device_that_changed_its_signing_key_takes_its_leaf_over_by_a_commit_and_writes_on() {
    let (mut folder, mut ada, _, _) = joined();
    let registry = folder.registry.clone();
    let mut device = registry.borrow().devices[&ada.key].clone();
    device.key = MOVED.to_vec();
    registry.borrow_mut().remove(&ada.key);
    registry.borrow_mut().devices.insert(MOVED.to_vec(), device);
    let key = ANOTHER.to_vec();
    mls_groups::testing::handset(&registry, PROGRAM, b"net", group_of, 1, key);

    let commit = ada.update();
    let held = folder.run(1, ANOTHER, commit_folder(commit.clone(), None, 8));
    assert_eq!(
        refusal(held),
        code::UNAUTHORIZED,
        "a device of the account that publishes another MLS key"
    );
    folder
        .run(1, MOVED, commit_folder(commit, None, 8))
        .unwrap();
    ada.merge();
    let state = folder.state();
    assert_eq!((state.group.epoch, state.behind.clone()), (2, None));
    let seats = state.group.leaves.iter().flatten();
    let seats: Vec<&[u8]> = seats.map(|leaf| leaf.device.as_slice()).collect();
    assert_eq!(seats, [MOVED, laptop(2).as_slice()]);
    let file = folder.sealed_put(2, ID, Some("00"));
    folder.run(1, MOVED, write(2, vec![file])).unwrap();
}

#[test]
fn a_folder_no_device_of_which_is_left_is_closed_and_its_path_sealed_again_as_the_next_start() {
    let (mut folder, ada, bo, read) = joined();
    let file = folder.sealed_put(1, ID, Some("00"));
    folder
        .run(2, &bo.key.clone(), write(1, vec![file]))
        .unwrap();
    let sealed = folder.state().group.group_id;
    let start = |folder: &Folder| {
        folder.ask(Query::FolderStart {
            path: FOLDER.into(),
        })
    };
    assert_eq!(start(&folder), Reply::FolderStart(0));
    let close = |key: Vec<u8>| Op::CloseSealed {
        path: FOLDER.into(),
        key,
    };
    let key = ada.key.clone();
    let held = folder.run(1, &key, close(b"another".to_vec()));
    assert_eq!(refusal(held), code::WRONG_STATE, "another seal's key");
    folder.run(1, &key, close(sealed.clone())).unwrap();
    assert_eq!(start(&folder), Reply::FolderStart(1));
    let asked = Query::Sealed {
        path: FOLDER.into(),
    };
    assert_eq!(folder.ask(asked), Reply::Sealed(None));
    let held = folder.run(1, &key, close(sealed.clone()));
    assert_eq!(refusal(held), code::NOT_FOUND, "closed already");

    folder
        .run(1, &key, mkdir_at_head(&folder.host, FOLDER))
        .unwrap();
    let guard = Op::Guard {
        path: FOLDER.into(),
    };
    folder.run(1, &key, guard).unwrap();
    let mine = folder.policy("mine", Writers::Owner);
    folder.run(1, &key, seal(FOLDER, read, mine)).unwrap();
    let again = folder.state().group;
    assert_ne!(again.group_id, sealed);
    assert_eq!(mls_groups::generation_of(&again.group_id), 1);
    assert_eq!((again.epoch, again.leaves.len()), (0, 1));
    let links = Query::Chain {
        path: FOLDER.into(),
        from: 0,
        limit: 10,
    };
    let commits = Query::FolderCommits {
        path: FOLDER.into(),
        from: 0,
        limit: 10,
    };
    let welcome = Query::FolderWelcome {
        path: FOLDER.into(),
        epoch: 0,
    };
    assert_eq!(folder.ask(links), Reply::Chain(Vec::new()));
    assert_eq!(folder.ask(commits), Reply::Commits(Vec::new()));
    assert_eq!(folder.ask(welcome), Reply::Welcome(None));
}

fn mkdir_at_head(host: &MockHost, path: &str) -> Op {
    Op::Commit {
        base: head(host),
        message: "again".into(),
        changes: vec![Change::Mkdir { path: path.into() }],
    }
}

#[test]
fn a_lost_folder_stays_whole_beside_the_one_a_writer_starts_for_its_readers() {
    let (mut folder, ada, bo, _) = joined();
    let was = folder.state();
    let start = |key: Vec<u8>, to: &str| Op::SealFolderBeside {
        path: FOLDER.into(),
        key,
        to: to.into(),
    };
    let started = |folder: &Folder| {
        folder.ask(Query::FolderBeside {
            path: FOLDER.into(),
        })
    };
    let sealed = |folder: &Folder, path: &str| {
        let Reply::Sealed(Some(state)) = folder.ask(Query::Sealed { path: path.into() }) else {
            panic!("{path} is sealed");
        };
        state
    };
    const NEXT: &str = "/shared/company-2";
    const THIRD: &str = "/shared/company-3";
    let (key, group) = (ada.key.clone(), was.group.group_id.clone());
    assert_eq!(started(&folder), Reply::FolderBeside(None));
    let held = folder.run(1, &key, start(b"another".to_vec(), NEXT));
    assert_eq!(refusal(held), code::WRONG_STATE, "another seal's key");
    folder.run(1, &key, start(group.clone(), NEXT)).unwrap();
    assert_eq!(started(&folder), Reply::FolderBeside(Some(NEXT.into())));
    let next = sealed(&folder, NEXT);
    let policies = |state: &SealedState| {
        let sealed = &state.sealed;
        let layout = sealed.layout.clone();
        (sealed.read, sealed.recover, sealed.audit, layout)
    };
    assert_eq!(policies(&next), policies(&was));
    assert_eq!((next.group.epoch, next.group.leaves.len()), (0, 1));
    let held = folder.run(1, &key, start(group.clone(), THIRD));
    assert_eq!(
        refusal(held),
        code::WRONG_STATE,
        "one press starts one folder"
    );

    assert_eq!(folder.state().group, was.group, "the lost one is as it was");
    let file = folder.sealed_put(1, ID, Some("00"));
    folder
        .run(2, &bo.key.clone(), write(1, vec![file]))
        .expect("a device that still holds its key writes in it");

    let close = Op::CloseSealed {
        path: NEXT.into(),
        key: next.group.group_id,
    };
    folder.run(1, &key, close).unwrap();
    assert_eq!(started(&folder), Reply::FolderBeside(None));
    folder.run(1, &key, start(group, THIRD)).unwrap();
    assert_eq!(started(&folder), Reply::FolderBeside(Some(THIRD.into())));
}

#[test]
fn a_sealed_folder_and_what_lies_below_one_are_called_by_their_last_step_whoever_asks() {
    let (mut folder, ada, _, _) = joined();
    let file = folder.sealed_put(1, ID, Some("00"));
    folder
        .run(1, &ada.key.clone(), write(1, vec![file]))
        .unwrap();
    let nothing = ID.replace('0', "f");
    let paths: [&[&str]; 3] = [
        &["shared", "company"],
        &["shared", "company", ID],
        &["shared", "company", &nothing],
    ];
    let named = |path: &[&str]| {
        let title = path.last().copied().unwrap_or_default();
        ::store::things::Thing::named(path.iter().map(|step| step.to_string()).collect(), title)
    };
    let said =
        |key: Option<&[u8]>| conformance::things::of::<Files>(&folder.host, env_of(key), &paths);
    let below = [named(paths[1]), named(paths[2])].map(Some);
    let seen_by_a_reader = said(Some(&ada.key));
    assert_eq!(seen_by_a_reader[0], Some(named(paths[0]).found()));
    assert_eq!(seen_by_a_reader[1..], below);
    let seen_by_a_stranger = said(None);
    assert_eq!(seen_by_a_stranger[0], Some(named(paths[0])));
    assert_eq!(seen_by_a_stranger[1..], below);
}

#[test]
fn a_file_of_a_sealed_folder_is_shown_outside_to_nobody_whoever_opens_it() {
    let (mut folder, ada, bo, _) = joined();
    let epoch = folder.state().group.epoch;
    let sealed = folder.sealed_put(epoch, ID, Some("00"));
    folder
        .run(1, &ada.key.clone(), write(epoch, vec![sealed]))
        .unwrap();
    let path = format!("{FOLDER}/{ID}");
    let stat = Query::Stat {
        path: path.clone(),
        at: None,
    };
    let Reply::Stat { entry, .. } = folder.ask_as(Some(&bo.key), stat) else {
        panic!("Stat answers what stands at a path");
    };
    assert!(entry.is_some(), "its reader sees it");
    let by_its_reader = folder.host.query(env_of(Some(&bo.key)));
    for who in [None, Some(1), Some(2)] {
        let may = <Files as Shareable>::may_open(&by_its_reader, "file", &path, who);
        assert!(!may.unwrap());
    }
    let shown = <Files as Shareable>::shown(&by_its_reader, "file", &path, None);
    assert_eq!(shown.unwrap(), None);
}
