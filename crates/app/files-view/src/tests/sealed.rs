//! Sealed folders (J-997) over the rig's real files, ownership and identity: dev seals an empty
//! guarded folder at a press, a file written below it lands as a 64-hex name holding only an
//! envelope, and ada's device, added by the seal's commit, opens its name and bytes.
mod personal;

use files::{Change, Op, PageRequest, Query, Reply};
use mls_member::Member;
use std::cell::Cell;
use std::rc::Rc;

use view::methods::{
    ChainStatus, HostRandom, HostSession, KeySign, NodeStatus, Query as Ask, Signing,
};

use super::*;
use crate::sealed::crypt::{self, Folder};
use crate::state::PREVIEW;
use crate::words;

const NET: &str = "net";
const FOLDER: &str = "/shared/finance";

fn phone(net: &Network, account: u64) -> Member {
    let member = Member::new(NET.as_bytes(), account, files::group_id).unwrap();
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
    let packages = Op::PublishKeyPackages {
        key_packages: vec![member.key_package(false).unwrap()],
        last_resort: Some(member.key_package(true).unwrap()),
    };
    net.submit(account, files::PROGRAM, &packages).unwrap();
    member
}

fn policy(net: &Network, who: u64, name: &str, write: ownership::Writers) -> u64 {
    let made = ownership::Op::Create {
        name: name.into(),
        write,
    };
    let made = net.submit(who, ownership::PROGRAM, &made).unwrap();
    abi::decode(&made).expect("a policy id")
}

fn guarded(net: &Network, who: u64, path: &str) {
    commit(
        net,
        who,
        "Make a folder",
        vec![Change::Mkdir { path: path.into() }],
    );
    let guard = Op::Guard { path: path.into() };
    net.submit(who, files::PROGRAM, &guard).unwrap();
}

fn rigged(net: &Network) -> TestAppContext {
    let mut cx = TestAppContext::new();
    net.back(&cx.host());
    let me = net.me();
    let signer = net.clone();
    cx.host()
        .handle::<KeySign>(move |signing| Ok(signer.view_sign(me, files::PROGRAM, &signing)));
    let status = net.clone();
    cx.host().handle::<ChainStatus>(move |()| {
        Ok(NodeStatus {
            chain_id: NET.into(),
            ..status.status()
        })
    });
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
    mls_member::set_time(net.status().time);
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
    assert!(cx.has_text(words::SEALED), "{:?}", cx.texts());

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
    let opened = crypt::open_segment(&dek, 0, true, &read.bytes);
    assert_eq!(opened.as_deref(), Some(&b"Q4: 12k"[..]));
}

#[test]
fn a_readers_device_set_up_after_the_last_commit_is_offered_to_add_and_added() {
    let net = seeded();
    mls_member::set_time(net.status().time);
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
    assert!(!cx.has_text(words::SEALED_ADD_VERB), "{:?}", cx.texts());

    let _theirs = phone(&net, ada);
    press(&mut cx, "files/crumb:/shared");
    press(&mut cx, "files/entry/finance");
    assert!(cx.has_text(words::SEALED_ADD_VERB), "{:?}", cx.texts());
    assert!(cx.has_text(&words::sealed_adding(1)), "{:?}", cx.texts());
    press(&mut cx, "files/sealed/act");
    let state = sealed_state(&net, FOLDER);
    assert_eq!(state.group.leaves.iter().flatten().count(), 2, "{state:?}");
    assert!(!cx.has_text(words::SEALED_ADD_VERB), "{:?}", cx.texts());
}

#[test]
fn a_reader_whose_device_is_not_set_up_sets_it_up_and_then_waits_to_be_added() {
    let net = seeded();
    mls_member::set_time(net.status().time);
    let (dev, ada) = (net.me(), net.person("ada"));
    let _theirs = phone(&net, ada);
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
    assert!(cx.has_text(words::SEALED_UNPUBLISHED), "{:?}", cx.texts());
    press(&mut cx, "files/sealed/act");
    assert!(cx.has_text(words::SEALED_WAITING), "{:?}", cx.texts());
    assert!(
        cx.find("files/begin/new-file").is_none(),
        "no write until a commit adds it"
    );
}

fn sealed_finance(net: &Network) -> TestAppContext {
    mls_member::set_time(net.status().time);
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
    assert!(cx.has_text(words::SEALED), "{:?}", cx.texts());
    cx
}

#[test]
fn a_sealed_file_past_one_segment_lands_a_segment_a_chunk_and_opens_only_its_preview() {
    let net = seeded();
    let mut cx = sealed_finance(&net);
    let text = "a".repeat(crypt::SEGMENT as usize + 100);
    press(&mut cx, "files/begin/new-file");
    cx.simulate_input("files/write/name", "big.txt");
    cx.simulate_input("files/write/text", &text);
    press(&mut cx, "files/write/submit");
    let entries = listed(&net, FOLDER);
    assert_eq!(entries.len(), 1, "{entries:?}");
    let files::Node::File { size, .. } = &entries[0].node else {
        panic!("a file: {entries:?}");
    };
    assert_eq!(*size, crypt::sealed_size(text.len() as u64));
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
    let reads = Rc::new(Cell::new(0));
    let counted = reads.clone();
    let chain = net.clone();
    cx.host().handle::<Ask<files::Files>>(move |query| {
        let reads_it = matches!(&query, Query::Read { path, .. } if *path == sealed_path);
        counted.set(counted.get() + usize::from(reads_it));
        chain.query(files::PROGRAM, &query)
    });
    let other = put(&net, "/shared/other.txt", b"other");
    commit(&net, net.me(), "Another file", vec![other]);
    cx.run_until_parked();
    assert_eq!(reads.get(), 1, "its first segment again, no more");
    assert!(cx.find("files-schema-Op/Post").is_some());
}

#[test]
fn a_sealed_folder_searches_its_names_and_text_on_this_device_and_opens_what_it_found() {
    let net = seeded();
    mls_member::set_time(net.status().time);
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
}

#[test]
fn a_company_folder_with_no_node_device_says_so_and_searches_nowhere_else() {
    let net = seeded();
    mls_member::set_time(net.status().time);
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
        cx.has_text(words::SEARCH_COMPANY_CAPTION),
        "{:?}",
        cx.texts()
    );
    cx.simulate_input("files/sealed/search", "budget");
    cx.simulate_submit("files/sealed/search");
    cx.run_until_parked();
    assert!(cx.has_text(words::NO_NODE), "{:?}", cx.texts());
}

#[test]
fn a_readers_device_stamped_a_day_after_founding_is_added_by_the_seal() {
    let net = seeded();
    let tip = net.status().time + 24 * 60 * 60 * 1000;
    let (dev, ada) = (net.me(), net.person("ada"));
    net.at(tip);
    guarded(&net, dev, FOLDER);
    mls_member::set_time(tip);
    let theirs = phone(&net, ada);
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
    let key = theirs.signature_key();
    let added = (state.group.leaves.iter().flatten()).any(|leaf| leaf.mls_signature_key == key);
    assert!(added && state.behind.is_none(), "{state:?}");
}
