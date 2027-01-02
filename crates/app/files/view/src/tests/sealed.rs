//! Sealed folders over the rig's real files, ownership and identity: dev seals an empty
//! guarded folder at a press, a file written below it lands as a 64-hex name holding only an
//! envelope, and ada's device, added by the seal's commit, opens its name and bytes.
mod personal;
mod standing;

use files::{Change, Op, PageRequest, Query, Reply};
use mls_member::Member;
use std::cell::Cell;
use std::rc::Rc;

use view::methods::{HostRandom, HostSession, KeySign, Query as Ask, Signing, Submit};

use super::*;
use crate::sealed::crypt::{self, Folder};
use crate::sealed::segments;
use crate::state::PREVIEW;
use crate::words;

const NET: &str = "net";
const FOLDER: &str = "/shared/finance";

fn phone(net: &Network, account: u64) -> Member {
    let member = Member::new(NET.as_bytes(), account, files::group_id).unwrap();
    enters(net, account, &member);
    let packages = Op::PublishKeyPackages {
        key_packages: vec![member.key_package(false).unwrap()],
        last_resort: Some(member.key_package(true).unwrap()),
    };
    net.submit(account, files::PROGRAM, &packages).unwrap();
    member
}

fn enters(net: &Network, account: u64, member: &Member) {
    let agreement_key = [account as u8; 32];
    let mls_signature_key = member.signature_key();
    let key = net.key_of(account);
    let message = identity::device_entry_message(
        NET.as_bytes(),
        account,
        &key,
        &agreement_key,
        &mls_signature_key,
    );
    let signing = Signing {
        purpose: identity::DEVICE_ENTRY_PURPOSE.into(),
        message,
    };
    let entry = identity::Op::PublishDeviceEntry {
        kind: identity::DeviceKind::Person,
        program: files::PROGRAM.into(),
        agreement_key,
        mls_signature_key,
        signature: net.view_sign(account, files::PROGRAM, &signing),
    };
    net.submit(account, identity::PROGRAM, &entry).unwrap();
}

fn rigged(net: &Network) -> TestAppContext {
    let mut cx = TestAppContext::new();
    net.back(&cx.host());
    let me = net.me();
    let signer = net.clone();
    cx.host()
        .handle::<KeySign>(move |signing| Ok(signer.view_sign(me, files::PROGRAM, &signing)));
    let drawn = Rc::new(Cell::new(0u8));
    cx.host().handle::<HostRandom>(move |n| {
        drawn.set(drawn.get().wrapping_add(1));
        Ok(vec![drawn.get(); n as usize])
    });
    let sessions = cx.host().stream::<HostSession>();
    cx.open::<Files>();
    sessions.send(net.session());
    cx.run_until_parked();
    cx
}

fn press(cx: &mut TestAppContext, id: &str) {
    cx.simulate_click(id);
    cx.run_until_parked();
}

fn says_who_reads(cx: &TestAppContext, id: &str, sentence: &str) {
    assert!(cx.has_text(sentence), "{:?}", cx.texts());
    let row = cx.interactivity(id);
    let label = row.aria.label.as_deref().unwrap();
    assert!(label.ends_with(sentence.trim_end_matches('.')), "{label}");
}

fn listed(net: &Network, path: &str) -> Vec<files::EntryInfo> {
    let asked = Query::List {
        path: path.into(),
        at: None,
        page: PageRequest::every(),
    };
    match net.query(files::PROGRAM, &asked) {
        Ok(Reply::Listing { entries, .. }) => entries.items,
        other => panic!("files lists {path}: {other:?}"),
    }
}

fn sealed_state(net: &Network, path: &str) -> files::SealedState {
    let asked = Query::Sealed { path: path.into() };
    match net.query(files::PROGRAM, &asked) {
        Ok(Reply::Sealed(Some(state))) => state,
        other => panic!("{path} is sealed: {other:?}"),
    }
}

#[test]
fn a_folder_sealed_at_a_press_holds_only_envelopes_that_another_readers_device_opens() {
    let net = seeded();
    let (dev, ada) = (net.me(), net.person("ada"));
    let mut theirs = phone(&net, ada);
    guarded(&net, dev, FOLDER);
    let listed_ada = ownership::Writers::Listed(vec![ownership::Party::Account(ada)]);
    let read = policy(&net, dev, "Finance", listed_ada);
    let recover = policy(&net, dev, "Owners", ownership::Writers::Owner);
    let mut cx = rigged(&net);
    press(&mut cx, "files/place/shared");
    press(&mut cx, "files/entry/finance");
    press(&mut cx, "files/seal/begin");
    press(&mut cx, &format!("files/seal/read/{read}"));
    press(&mut cx, &format!("files/seal/recover/{recover}"));
    press(&mut cx, &format!("files/seal/audit/{recover}"));
    press(&mut cx, "files/seal/seal");
    let state = sealed_state(&net, FOLDER);
    assert_eq!(
        (state.group.epoch, state.behind.clone()),
        (1, None),
        "{state:?}"
    );
    assert_eq!(state.group.leaves.iter().flatten().count(), 2);
    assert!(cx.has_text(say!(sealed)), "{:?}", cx.texts());
    says_who_reads(&cx, "files/sealed", say!(read_or_recovery_access));
    assert!(!cx.has_text(say!(only_you_can_read_files)));

    press(&mut cx, "files/begin/new-file");
    cx.simulate_input("files/write/name", "budget.md");
    cx.simulate_input("files/write/text", "Q4: 12k");
    press(&mut cx, "files/write/submit");
    assert!(cx.has_text("budget.md"), "{:?}", cx.texts());

    let entries = listed(&net, FOLDER);
    assert_eq!(entries.len(), 1, "{entries:?}");
    let file = &entries[0];
    let id = file.path.rsplit('/').next().unwrap().to_owned();
    assert_eq!(id.len(), 64, "a name id, not the name: {}", file.path);
    assert!(!format!("{file:?}").contains("budget"));

    let key = theirs.signature_key();
    let added = (state.group.leaves.iter().flatten())
        .find(|leaf| leaf.mls_signature_key == key)
        .expect("the seal's commit added ada's device")
        .added;
    let asked = Query::FolderWelcome {
        path: FOLDER.into(),
        epoch: added,
    };
    let Ok(Reply::Welcome(Some(welcome))) = net.query(files::PROGRAM, &asked) else {
        panic!("the commit that added ada carried a Welcome");
    };
    theirs.join(FOLDER, &welcome).unwrap();
    let folder = Folder {
        network: NET.as_bytes(),
        path: FOLDER,
    };
    let now: crypt::Secret = theirs
        .export(FOLDER, crypt::FOLDER_KEY, 32)
        .unwrap()
        .try_into()
        .unwrap();
    let asked = Query::Chain {
        path: FOLDER.into(),
        from: 1,
        limit: 10,
    };
    let Ok(Reply::Chain(links)) = net.query(files::PROGRAM, &asked) else {
        panic!("files answers the chain");
    };
    let first = folder
        .unchain(&now, 0, &links[0].1)
        .expect("the link opens");
    let names = folder.name_key(&first).unwrap();
    let name = folder.open_name(&names, &id, &file.meta[crate::sealed::NAME]);
    assert_eq!(name.as_deref(), Some("budget.md"));
    let wrap = &file.meta[files::sealed::WRAP];
    let dek = folder
        .unwrap(&now, 1, &id, wrap)
        .expect("the file's key opens");
    let asked = Query::Read {
        path: file.path.clone(),
        at: None,
        offset: 0,
        len: files::CHUNK_SIZE,
    };
    let Ok(Reply::Contents(read)) = net.query(files::PROGRAM, &asked) else {
        panic!("files reads the envelope");
    };
    let opened = segments::open(&dek, 0, true, &read.bytes);
    assert_eq!(opened.as_deref(), Ok(&b"Q4: 12k"[..]));
}

#[test]
fn a_readers_device_set_up_after_the_last_commit_is_offered_to_add_and_added() {
    let net = seeded();
    let (dev, ada) = (net.me(), net.person("ada"));
    guarded(&net, dev, FOLDER);
    let listed_ada = ownership::Writers::Listed(vec![ownership::Party::Account(ada)]);
    let read = policy(&net, dev, "Finance", listed_ada);
    let recover = policy(&net, dev, "Owners", ownership::Writers::Owner);
    let mut cx = rigged(&net);
    press(&mut cx, "files/place/shared");
    press(&mut cx, "files/entry/finance");
    press(&mut cx, "files/seal/begin");
    press(&mut cx, &format!("files/seal/read/{read}"));
    press(&mut cx, &format!("files/seal/recover/{recover}"));
    press(&mut cx, &format!("files/seal/audit/{recover}"));
    press(&mut cx, "files/seal/seal");
    let state = sealed_state(&net, FOLDER);
    let leaves = state.group.leaves.iter().flatten().count();
    assert_eq!((state.behind.clone(), leaves), (None, 1), "{state:?}");
    assert!(!cx.has_text(say!(add_them)), "{:?}", cx.texts());

    let _theirs = phone(&net, ada);
    press(&mut cx, "files/crumb:/shared");
    press(&mut cx, "files/entry/finance");
    assert!(cx.has_text(say!(add_them)), "{:?}", cx.texts());
    assert!(cx.has_text(&words::sealed_adding(1)), "{:?}", cx.texts());
    press(&mut cx, "files/sealed/act");
    let state = sealed_state(&net, FOLDER);
    assert_eq!(state.group.leaves.iter().flatten().count(), 2, "{state:?}");
    assert!(!cx.has_text(say!(add_them)), "{:?}", cx.texts());
}

#[test]
fn a_reader_who_waits_to_be_added_is_told_what_ends_the_wait_and_what_can_be_started() {
    let net = seeded();
    let (dev, ada) = (net.me(), net.person("ada"));
    let theirs = phone(&net, ada);
    let ops = "/shared/ops";
    guarded(&net, ada, ops);
    let listed_dev = ownership::Writers::Listed(vec![ownership::Party::Account(dev)]);
    let read = policy(&net, ada, "Ops", listed_dev);
    let seal = Op::SealFolder {
        path: ops.into(),
        read,
        recover: read,
        audit: read,
        layout: files::Layout::Company,
    };
    net.submit(ada, files::PROGRAM, &seal).unwrap();
    let mut cx = rigged(&net);
    press(&mut cx, "files/place/shared");
    press(&mut cx, "files/entry/ops");
    assert!(
        cx.has_text(say!(this_device_cant_open_sealed)),
        "{:?}",
        cx.texts()
    );
    press(&mut cx, "files/sealed/act");
    assert!(
        cx.has_text(say!(waiting_for_reader_to_add)),
        "{:?}",
        cx.texts()
    );
    assert!(
        cx.find("files/begin/new-file").is_none(),
        "no write until a commit adds it"
    );
    assert!(
        cx.has_text(say!(once_another_readers_device_opens_this)),
        "{:?}",
        cx.texts()
    );

    let _instead = phone(&net, ada);
    press(&mut cx, "files/crumb:/shared");
    press(&mut cx, "files/entry/ops");
    assert!(
        cx.has_text(say!(no_readers_device_can_open)),
        "{:?}",
        cx.texts()
    );

    let start = Op::SealFolderBeside {
        path: ops.into(),
        key: sealed_state(&net, ops).group.group_id,
        to: "/shared/ops-2".into(),
    };
    net.submit(ada, files::PROGRAM, &start).unwrap();
    enters(&net, ada, &theirs);
    press(&mut cx, "files/crumb:/shared");
    press(&mut cx, "files/entry/ops");
    assert!(
        cx.has_text(say!(waiting_for_reader_to_add)),
        "{:?}",
        cx.texts()
    );
    assert!(
        cx.has_text(say!(once_another_readers_device_opens)),
        "no other is started beside ops-2: {:?}",
        cx.texts()
    );
    assert!(
        cx.has_text(&words::open_folder("ops-2")),
        "{:?}",
        cx.texts()
    );
}

fn sealed_finance(net: &Network) -> TestAppContext {
    let dev = net.me();
    guarded(net, dev, FOLDER);
    let read = policy(net, dev, "Finance", ownership::Writers::Owner);
    let mut cx = rigged(net);
    press(&mut cx, "files/place/shared");
    press(&mut cx, "files/entry/finance");
    press(&mut cx, "files/seal/begin");
    press(&mut cx, &format!("files/seal/read/{read}"));
    press(&mut cx, &format!("files/seal/recover/{read}"));
    press(&mut cx, &format!("files/seal/audit/{read}"));
    press(&mut cx, "files/seal/seal");
    assert!(cx.has_text(say!(sealed)), "{:?}", cx.texts());
    cx
}

fn writes(cx: &mut TestAppContext, name: &str, text: &str) {
    press(cx, "files/begin/new-file");
    cx.simulate_input("files/write/name", name);
    cx.simulate_input("files/write/text", text);
    press(cx, "files/write/submit");
}

fn listings(cx: &TestAppContext) -> usize {
    let asked = cx.host().requests::<Ask<files::Files>>();
    let lists = |query: &&Query| matches!(query, Query::Folder { path, .. } if path == FOLDER);
    asked.iter().filter(lists).count()
}

#[test]
fn one_file_of_a_sealed_folder_is_found_without_listing_the_folder() {
    let net = seeded();
    let mut cx = sealed_finance(&net);
    writes(&mut cx, "budget.md", "Q4: 12k");
    writes(&mut cx, "plan.md", "Q1: 9k");
    press(&mut cx, "files/crumb:/shared");
    press(&mut cx, "files/entry/finance");
    let before = listings(&cx);
    press(&mut cx, "files/entry/plan.md");
    assert!(shows(&cx, "Q1: 9k"), "{:?}", cx.texts());
    assert_eq!(listings(&cx), before, "its own entry was asked, alone");
    says_who_reads(&cx, "files/file-sealed", say!(read_or_recovery_access));
    assert!(!cx.has_text(say!(only_you_can_read_this_file)));
}

const FULL: &str = "the ledger is full";

fn refuses_what_it_held(cx: &mut TestAppContext) {
    cx.host().refuse::<Submit<files::Files>>("refused", FULL);
    cx.host().answer_held::<Submit<files::Files>>();
    cx.run_until_parked();
}

#[test]
fn a_folder_seals_without_asking_among_lists_while_its_owner_has_only_one() {
    let net = seeded();
    guarded(&net, net.me(), FOLDER);
    let mut cx = rigged(&net);
    press(&mut cx, "files/place/shared");
    press(&mut cx, "files/entry/finance");
    press(&mut cx, "files/seal/begin");
    press(&mut cx, "files/seal/seal");
    assert_eq!(sealed_state(&net, FOLDER).behind, None);
}

#[test]
fn a_seal_that_ends_after_its_form_closed_leaves_the_next_form_alone() {
    let net = seeded();
    let dev = net.me();
    guarded(&net, dev, FOLDER);
    guarded(&net, dev, "/shared/legal");
    let read = policy(&net, dev, "Finance", ownership::Writers::Owner);
    let mut cx = rigged(&net);
    press(&mut cx, "files/place/shared");
    press(&mut cx, "files/entry/finance");
    press(&mut cx, "files/seal/begin");
    for role in ["read", "recover", "audit"] {
        press(&mut cx, &format!("files/seal/{role}/{read}"));
    }
    cx.host().never::<Submit<files::Files>>();
    press(&mut cx, "files/seal/seal");
    press(&mut cx, "files/seal/cancel");
    press(&mut cx, "files/crumb:/shared");
    press(&mut cx, "files/entry/legal");
    press(&mut cx, "files/seal/begin");
    refuses_what_it_held(&mut cx);
    assert!(cx.find("files/seal").is_some(), "the next form stays open");
    assert!(cx.find("files/seal/refused").is_none());
    assert!(shows(&cx, FULL), "the page says it: {:?}", cx.texts());
}

#[test]
fn a_device_one_reader_left_setting_up_says_nothing_to_the_next() {
    let net = seeded();
    sealed_finance(&net);
    let mut laptop = rigged(&net);
    press(&mut laptop, "files/place/shared");
    press(&mut laptop, "files/entry/finance");
    laptop.host().never::<Submit<files::Files>>();
    press(&mut laptop, "files/sealed/act");
    press(&mut laptop, "files/crumb:/shared");
    laptop.host().stream::<HostSession>().send(Session {
        account: Some(net.person("ada")),
        ..net.session()
    });
    laptop.run_until_parked();
    refuses_what_it_held(&mut laptop);
    assert!(!shows(&laptop, FULL), "{:?}", laptop.texts());
}

#[test]
fn a_group_folder_no_device_can_open_is_removed_at_a_press() {
    let net = seeded();
    sealed_finance(&net);
    let mut laptop = rigged(&net);
    press(&mut laptop, "files/place/shared");
    press(&mut laptop, "files/entry/finance");
    assert!(
        laptop.has_text(say!(this_device_cant_open_sealed)),
        "{:?}",
        laptop.texts()
    );
    press(&mut laptop, "files/sealed/act");
    assert!(
        laptop.has_text(say!(no_readers_device_can_open)),
        "{:?}",
        laptop.texts()
    );
    press(&mut laptop, "files/sealed/delete");
    laptop.simulate_slide_to("files/sealed/delete-confirm");
    laptop.run_until_parked();
    let left = listed(&net, "/shared");
    assert!(left.iter().all(|entry| entry.path != FOLDER), "{left:?}");
    assert!(
        !laptop.has_text(say!(no_readers_device_can_open)),
        "{:?}",
        laptop.texts()
    );
}

#[test]
fn a_folder_sealed_again_while_its_page_asks_to_delete_it_is_not_the_one_asked_about() {
    let net = seeded();
    let dev = net.me();
    sealed_finance(&net);
    let mut laptop = rigged(&net);
    press(&mut laptop, "files/place/shared");
    press(&mut laptop, "files/entry/finance");
    press(&mut laptop, "files/sealed/act");
    assert!(
        laptop.has_text(say!(no_readers_device_can_open)),
        "{:?}",
        laptop.texts()
    );
    press(&mut laptop, "files/sealed/delete");
    let slides =
        |laptop: &TestAppContext| laptop.find("files/sealed/delete-confirm-grip").is_some();
    assert!(slides(&laptop));

    let lost = sealed_state(&net, FOLDER);
    let close = Op::CloseSealed {
        path: FOLDER.into(),
        key: lost.group.group_id.clone(),
    };
    net.submit(dev, files::PROGRAM, &close).unwrap();
    guarded(&net, dev, FOLDER);
    let seal = Op::SealFolder {
        path: FOLDER.into(),
        read: lost.sealed.read,
        recover: lost.sealed.recover,
        audit: lost.sealed.audit,
        layout: lost.sealed.layout,
    };
    net.submit(dev, files::PROGRAM, &seal).unwrap();
    let again = sealed_state(&net, FOLDER).group.group_id;
    assert_ne!(again, lost.group.group_id);

    laptop.run_until_parked();
    assert!(!slides(&laptop), "{:?}", laptop.texts());
    assert_eq!(sealed_state(&net, FOLDER).group.group_id, again);
}

fn governs(net: &Network, path: &str) -> ownership::Policy {
    let asked = ownership::Query::Effective {
        program: files::PROGRAM.into(),
        key: files::guard_key(path),
    };
    match net.query(ownership::PROGRAM, &asked) {
        Ok(ownership::Reply::Policy(Some(policy))) => policy,
        other => panic!("{path} is guarded: {other:?}"),
    }
}

#[test]
fn a_network_that_runs_no_bulk_yet_starts_no_folder_beside_a_lost_one_and_says_so() {
    let net = seeded();
    sealed_finance(&net);
    let mut laptop = rigged(&net);
    let why = laptop.host().runs_no_bulk();
    press(&mut laptop, "files/place/shared");
    press(&mut laptop, "files/entry/finance");
    press(&mut laptop, "files/sealed/act");
    assert!(
        laptop.has_text(say!(no_readers_device_can_open)),
        "{:?}",
        laptop.texts()
    );
    press(&mut laptop, "files/sealed/act");
    let texts = laptop.texts();
    assert!(texts.iter().any(|text| text.contains(&why)), "{texts:?}");
    assert!(!texts.iter().any(|text| text.contains("finance-2")));
}

#[test]
fn a_group_folder_no_device_can_open_is_kept_at_a_press_beside_a_new_one() {
    let net = seeded();
    let mut lost = sealed_finance(&net);
    press(&mut lost, "files/begin/new-file");
    lost.simulate_input("files/write/name", "budget.md");
    lost.simulate_input("files/write/text", "Q4: 12k");
    press(&mut lost, "files/write/submit");
    let mut laptop = rigged(&net);
    press(&mut laptop, "files/place/shared");
    press(&mut laptop, "files/entry/finance");
    press(&mut laptop, "files/sealed/act");
    assert!(
        laptop.has_text(say!(no_readers_device_can_open)),
        "{:?}",
        laptop.texts()
    );
    assert!(
        !laptop.has_text(say!(nothing_here_yet)),
        "{:?}",
        laptop.texts()
    );
    let was = sealed_state(&net, FOLDER);

    press(&mut laptop, "files/sealed/act");
    let next = sealed_state(&net, "/shared/finance-2");
    assert_eq!(next.sealed.read, was.sealed.read);
    assert_eq!(sealed_state(&net, FOLDER).group, was.group);
    assert_eq!(listed(&net, FOLDER).len(), 1);
    assert!(
        laptop.has_text(&words::kept_beside("finance-2")),
        "{:?}",
        laptop.texts()
    );
    press(&mut laptop, "files/sealed/open");
    assert!(
        laptop.find("files/begin/new-file").is_some(),
        "the device that started it writes in it: {:?}",
        laptop.texts()
    );

    lost.run_until_parked();
    press(&mut lost, "files/crumb:/shared");
    press(&mut lost, "files/entry/finance");
    assert!(
        lost.has_text(say!(this_device_cant_open_sealed)),
        "{:?}",
        lost.texts()
    );
    press(&mut lost, "files/sealed/act");
    assert!(
        lost.has_text("budget.md"),
        "the device that kept the key opens the old one: {:?}",
        lost.texts()
    );
    assert!(
        lost.has_text(say!(reader_or_device_left)),
        "{:?}",
        lost.texts()
    );
    press(&mut lost, "files/sealed/act");
    assert!(
        lost.has_text(&words::started_beside("finance-2")),
        "once the readers are updated: {:?}",
        lost.texts()
    );
    assert!(lost.has_text("budget.md"), "{:?}", lost.texts());
}

#[test]
fn a_reader_who_writes_another_persons_lost_folder_starts_one_both_of_them_write() {
    let net = seeded();
    let (dev, ada) = (net.me(), net.person("ada"));
    let _gone = phone(&net, ada);
    let ops = "/shared/ops";
    guarded(&net, ada, ops);
    let listed_dev = ownership::Writers::Listed(vec![ownership::Party::Account(dev)]);
    let read = policy(&net, ada, "Ops", listed_dev);
    let relink = ownership::Op::Relink {
        program: files::PROGRAM.into(),
        key: files::guard_key(ops),
        policy: read,
    };
    net.submit(ada, ownership::PROGRAM, &relink).unwrap();
    let seal = Op::SealFolder {
        path: ops.into(),
        read,
        recover: read,
        audit: read,
        layout: files::Layout::Company,
    };
    net.submit(ada, files::PROGRAM, &seal).unwrap();
    let _theirs = phone(&net, ada);

    let mut cx = rigged(&net);
    press(&mut cx, "files/place/shared");
    press(&mut cx, "files/entry/ops");
    press(&mut cx, "files/sealed/act");
    assert!(
        cx.has_text(say!(no_readers_device_can_open)),
        "{:?}",
        cx.texts()
    );
    press(&mut cx, "files/sealed/act");
    let next = sealed_state(&net, "/shared/ops-2");
    assert_eq!(next.sealed.read, read);
    assert_eq!(
        next.group.leaves.iter().flatten().count(),
        2,
        "ada's device is in it: {next:?}"
    );
    let writes = governs(&net, "/shared/ops-2");
    assert_eq!(writes.owner, ownership::Party::Account(dev));
    let listed_ada = ownership::Writers::Listed(vec![ownership::Party::Account(ada)]);
    assert_eq!(writes.write, listed_ada);
}

#[test]
fn a_sealed_file_past_one_segment_lands_a_segment_a_chunk_and_opens_only_its_preview() {
    let net = seeded();
    let mut cx = sealed_finance(&net);
    let text = "a".repeat(segments::SEGMENT as usize + 100);
    press(&mut cx, "files/begin/new-file");
    cx.simulate_input("files/write/name", "big.txt");
    cx.simulate_input("files/write/text", &text);
    press(&mut cx, "files/write/submit");
    let entries = listed(&net, FOLDER);
    assert_eq!(entries.len(), 1, "{entries:?}");
    let files::Node::File { size, .. } = &entries[0].node else {
        panic!("a file: {entries:?}");
    };
    assert_eq!(*size, segments::sealed_size(text.len() as u64));
    assert!(*size > files::CHUNK_SIZE, "two segments, two chunks");

    press(&mut cx, "files/entry/big.txt");
    let cut = words::cut(text.len() as u64);
    assert!(cx.has_text(&cut), "{:?}", cx.texts());
}

fn open_sealed_schema(cx: &mut TestAppContext) {
    let record = format!("{MESSAGING_001}{}", " ".repeat(PREVIEW as usize));
    press(cx, "files/begin/new-file");
    cx.simulate_input("files/write/name", "big.schema");
    cx.simulate_input("files/write/text", &record);
    press(cx, "files/write/submit");
    press(cx, "files/entry/big.schema");
}

#[test]
fn a_sealed_schema_past_the_preview_is_read_whole_and_drawn() {
    let net = seeded();
    let mut cx = sealed_finance(&net);
    open_sealed_schema(&mut cx);
    assert!(cx.find("files-schema-Op/Post").is_some());
}

#[test]
fn a_sealed_schema_on_screen_is_not_read_whole_again_by_a_commit_that_leaves_it() {
    let net = seeded();
    let mut cx = sealed_finance(&net);
    open_sealed_schema(&mut cx);
    let sealed_path = listed(&net, FOLDER)[0].path.clone();
    let reads = |cx: &TestAppContext| {
        let asked = cx.host().requests::<Ask<files::Files>>();
        let of_it =
            |query: &&Query| matches!(query, Query::Read { path, .. } if *path == sealed_path);
        asked.iter().filter(of_it).count()
    };
    let before = reads(&cx);
    let other = put(&net, "/shared/other.txt", b"other");
    commit(&net, net.me(), "Another file", vec![other]);
    cx.run_until_parked();
    assert_eq!(reads(&cx), before, "no segment of it is read again");
    assert!(cx.find("files-schema-Op/Post").is_some());
}

#[test]
fn a_sealed_folder_searches_its_names_and_text_on_this_device_and_opens_what_it_found() {
    let net = seeded();
    let dev = net.me();
    guarded(&net, dev, FOLDER);
    let read = policy(&net, dev, "Finance", ownership::Writers::Owner);
    let mut cx = rigged(&net);
    press(&mut cx, "files/place/shared");
    press(&mut cx, "files/entry/finance");
    press(&mut cx, "files/seal/begin");
    press(&mut cx, &format!("files/seal/read/{read}"));
    press(&mut cx, &format!("files/seal/recover/{read}"));
    press(&mut cx, &format!("files/seal/audit/{read}"));
    press(&mut cx, "files/seal/layout/shared");
    press(&mut cx, "files/seal/seal");
    says_who_reads(&cx, "files/sealed", say!(read_or_recovery_access));
    for (name, text) in [
        ("budget.md", "Q4: 12k"),
        ("notes.md", "the budget review moved"),
    ] {
        press(&mut cx, "files/begin/new-file");
        cx.simulate_input("files/write/name", name);
        cx.simulate_input("files/write/text", text);
        press(&mut cx, "files/write/submit");
    }

    cx.simulate_input("files/sealed/search", "budget");
    cx.simulate_submit("files/sealed/search");
    cx.run_until_parked();
    assert!(cx.has_text(&words::found(2)), "{:?}", cx.texts());
    assert!(
        cx.has_text("finance · the budget review moved"),
        "{:?}",
        cx.texts()
    );

    cx.simulate_input("files/sealed/search", "payroll");
    cx.simulate_submit("files/sealed/search");
    cx.run_until_parked();
    assert!(
        cx.has_text(&words::nothing_matches("payroll")),
        "{:?}",
        cx.texts()
    );

    cx.simulate_input("files/sealed/search", "12K");
    cx.simulate_submit("files/sealed/search");
    cx.run_until_parked();
    assert!(cx.has_text(&words::found(1)), "{:?}", cx.texts());
    press(&mut cx, "files/found/0");
    assert!(cx.has_text("Q4: 12k"), "{:?}", cx.texts());
    assert!(
        cx.find("files/save").is_none(),
        "a sealed file's chunks are ciphertext"
    );

    press(&mut cx, "files/begin/edit");
    cx.simulate_input("files/write/text", "Q4: 15k");
    press(&mut cx, "files/write/submit");
    press(&mut cx, &format!("files/crumb:{FOLDER}"));
    cx.simulate_input("files/sealed/search", "15k");
    cx.simulate_submit("files/sealed/search");
    cx.run_until_parked();
    assert!(
        cx.has_text(&words::found(1)),
        "an edited file is read again: {:?}",
        cx.texts()
    );
    cx.simulate_input("files/sealed/search", "12k");
    cx.simulate_submit("files/sealed/search");
    cx.run_until_parked();
    assert!(
        cx.has_text(&words::nothing_matches("12k")),
        "{:?}",
        cx.texts()
    );
    assert!(cx.interactivity("files/sealed/search/clear").occlude);
    press(&mut cx, "files/sealed/search/clear");
    assert!(!cx.has_text(&words::nothing_matches("12k")));
    assert!(cx.find("files/sealed/search/clear").is_none());
}

#[test]
fn a_company_folder_with_no_node_device_says_so_and_searches_nowhere_else() {
    let net = seeded();
    let dev = net.me();
    guarded(&net, dev, FOLDER);
    let read = policy(&net, dev, "Finance", ownership::Writers::Owner);
    let mut cx = rigged(&net);
    press(&mut cx, "files/place/shared");
    press(&mut cx, "files/entry/finance");
    press(&mut cx, "files/seal/begin");
    press(&mut cx, &format!("files/seal/read/{read}"));
    press(&mut cx, &format!("files/seal/recover/{read}"));
    press(&mut cx, &format!("files/seal/audit/{read}"));
    press(&mut cx, "files/seal/seal");
    assert!(
        cx.has_text(say!(searched_on_your_companys_node)),
        "{:?}",
        cx.texts()
    );
    cx.simulate_input("files/sealed/search", "budget");
    cx.simulate_submit("files/sealed/search");
    cx.run_until_parked();
    assert!(
        cx.has_text(say!(no_company_node_reads_this)),
        "{:?}",
        cx.texts()
    );
}

fn asked_of_files(cx: &TestAppContext) -> String {
    format!("{:?}", cx.host().requests::<Ask<files::Files>>())
}

fn written_in(cx: &mut TestAppContext, name: &str, text: &str) {
    press(cx, "files/begin/new-file");
    cx.simulate_input("files/write/name", name);
    cx.simulate_input("files/write/text", text);
    press(cx, "files/write/submit");
}

#[test]
fn what_a_sealed_folder_holds_is_in_no_snapshot() {
    let net = seeded();
    let mut cx = sealed_finance(&net);
    written_in(&mut cx, "salaries.md", "Mina earns 40");
    press(&mut cx, "files/entry/salaries.md");
    assert!(cx.has_text("Mina earns 40"), "{:?}", cx.texts());
    let bytes = cx.snapshot().unwrap();
    let kept = String::from_utf8_lossy(&bytes);
    assert!(!kept.contains("salaries"), "{kept}");
    assert!(!kept.contains("Mina earns"), "{kept}");
    assert!(kept.contains(FOLDER), "the folder's own name is no secret");
    let shown = format!("{:?}", cx.host().requests::<view::methods::HostShowing>());
    assert!(
        !shown.contains("salaries"),
        "the app keeps it with its windows: {shown}"
    );
    cx.restore::<Files>(&bytes).unwrap();
    cx.host().stream::<HostSession>().send(net.session());
    cx.run_until_parked();
    assert!(cx.has_text("salaries.md"), "{:?}", cx.texts());
}

fn written_elsewhere(net: &Network, change: Change) {
    let op = Op::SealedCommit {
        folder: FOLDER.into(),
        epoch: sealed_state(net, FOLDER).group.epoch,
        base: head(net),
        message: "Elsewhere".into(),
        changes: vec![change],
    };
    net.submit(net.me(), files::PROGRAM, &op).unwrap();
}

/// The one file of the sealed folder as it lies there, to put again once it was written over.
fn lying(net: &Network) -> Change {
    let entry = listed(net, FOLDER).remove(0);
    let files::Node::File { file, size, exec } = entry.node else {
        panic!("a file: {entry:?}");
    };
    let asked = files::Query::Spans {
        file,
        offset: 0,
        len: size,
    };
    let spans = match net.query(files::PROGRAM, &asked) {
        Ok(files::Reply::Spans(Some(held))) => held.spans,
        other => panic!("files answers its spans: {other:?}"),
    };
    let chunks = spans.into_iter().map(|span| span.blob).collect();
    Change::Put {
        path: entry.path,
        exec,
        meta: entry.meta,
        content: files::Content::Chunks { size, chunks },
    }
}

#[test]
fn two_edits_of_a_sealed_file_are_put_into_one_on_the_device_that_opens_it() {
    let net = seeded();
    let mut cx = sealed_finance(&net);
    written_in(&mut cx, "plan.txt", "rent\nfood");
    let theirs = lying(&net);
    press(&mut cx, "files/entry/plan.txt");
    press(&mut cx, "files/begin/edit");
    cx.simulate_input("files/write/text", "rent 40\nfood");
    press(&mut cx, "files/write/submit");
    press(&mut cx, "files/begin/edit");
    written_elsewhere(&net, theirs);
    cx.simulate_input("files/write/text", "rent 40\nfood 20");
    press(&mut cx, "files/write/submit");
    assert!(cx.find("files/write").is_none(), "{:?}", cx.texts());
    assert!(cx.has_text("rent\nfood 20"), "{:?}", cx.texts());
}

#[test]
fn a_save_in_a_sealed_folder_writes_over_nobody_and_brings_no_file_back() {
    let theirs = |net: &Network| {
        let entry = listed(net, FOLDER).remove(0);
        let Change::Put { exec, content, .. } = put(net, &entry.path, &[9; 64]) else {
            panic!("a put");
        };
        Change::Put {
            path: entry.path,
            exec,
            meta: entry.meta,
            content,
        }
    };
    let removed = |net: &Network| Change::Remove {
        path: listed(net, FOLDER).remove(0).path,
    };
    let unopened = "changed since the base snapshot";
    for (change, said) in [
        (theirs as fn(&Network) -> Change, unopened),
        (removed, say!(someone_removed_this_file_while)),
    ] {
        let net = seeded();
        let mut cx = sealed_finance(&net);
        written_in(&mut cx, "plan.txt", "first");
        press(&mut cx, "files/entry/plan.txt");
        written_elsewhere(&net, change(&net));
        let elsewhere = head(&net);
        assert!(cx.has_text("first"), "this device has not heard of it");
        press(&mut cx, "files/begin/edit");
        cx.simulate_input("files/write/text", "mine");
        press(&mut cx, "files/write/submit");
        assert!(shows(&cx, said), "{:?}", cx.texts());
        assert_eq!(head(&net), elsewhere, "nothing was written");
    }
}

#[test]
fn a_link_to_a_folder_below_a_seal_opens_it_and_tells_the_node_no_name() {
    let net = seeded();
    let mut cx = sealed_finance(&net);
    press(&mut cx, "files/begin/new-folder");
    cx.simulate_input("files/write/name", "layoffs");
    press(&mut cx, "files/write/submit");
    press(&mut cx, "files/entry/layoffs");
    written_in(&mut cx, "list.txt", "three names");
    let routes = cx.host().stream::<view::methods::HostRoute>();
    routes.send("shared".into());
    cx.run_until_parked();
    assert!(!cx.has_text("list.txt"), "{:?}", cx.texts());
    let asked_before = asked_of_files(&cx).len();
    routes.send(format!("{}/layoffs", FOLDER.trim_start_matches('/')));
    cx.run_until_parked();
    assert!(cx.has_text("list.txt"), "{:?}", cx.texts());
    let asked = asked_of_files(&cx);
    assert!(!asked[asked_before..].contains("layoffs"), "{asked}");
}

/// From inside a seal the folder it seals has a name in the open too, though it isn't one shown unsealed.
#[test]
fn going_up_to_a_sealed_folder_asks_for_none_of_its_envelopes_list() {
    let net = seeded();
    let mut cx = sealed_finance(&net);
    press(&mut cx, "files/begin/new-folder");
    cx.simulate_input("files/write/name", "layoffs");
    press(&mut cx, "files/write/submit");
    press(&mut cx, "files/entry/layoffs");
    let before = cx.host().requests::<Ask<files::Files>>().len();
    press(&mut cx, &format!("files/crumb:{FOLDER}"));
    assert!(cx.has_text("layoffs"), "{:?}", cx.texts());
    let asked = cx.host().requests::<Ask<files::Files>>();
    let lists = |query: &&Query| matches!(query, Query::Listing { path, .. } if path == FOLDER);
    let listed: Vec<&Query> = asked[before..].iter().filter(lists).collect();
    assert!(listed.is_empty(), "{listed:?}");
}

#[test]
fn a_sealed_page_is_never_handed_to_the_host_by_its_path() {
    let net = seeded();
    let mut cx = sealed_finance(&net);
    written_in(&mut cx, "memo.html", "<html><body>quiet</body></html>");
    press(&mut cx, "files/entry/memo.html");
    assert!(cx.find("files-html").is_none());
    assert!(shows(&cx, "quiet"), "{:?}", cx.texts());
}
