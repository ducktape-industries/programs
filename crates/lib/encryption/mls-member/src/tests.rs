use super::*;

const ROOM: &str = "dm-1-2";

fn group_of(chain: &[u8], place: &str) -> Vec<u8> {
    [chain, place.as_bytes()].concat()
}

fn member(account: u64) -> Member {
    Member::new(b"net", account, group_of).unwrap()
}

#[test]
fn a_founder_adds_a_device_by_its_key_package_and_both_hear_each_other_after_a_reload() {
    let mut ada = member(1);
    let mut bo = member(2);
    ada.found(ROOM).unwrap();
    let package = bo.key_package(false).unwrap();
    let (commit, welcome) = ada.propose(ROOM, &[package], &[]).unwrap();
    assert!(!commit.is_empty());
    let next = ada.export_pending(ROOM, "key", 32).unwrap();
    assert_ne!(next, ada.export(ROOM, "key", 32).unwrap());
    ada.settle(ROOM, true).unwrap();
    assert_eq!(
        ada.export(ROOM, "key", 32).unwrap(),
        next,
        "the pending epoch's secret is the next one"
    );
    bo.join(ROOM, &welcome.expect("an add carries a Welcome"))
        .unwrap();
    assert_eq!((ada.epoch(ROOM), bo.epoch(ROOM)), (Some(1), Some(1)));
    assert_eq!(bo.leaf(ROOM), Some(1));
    assert_eq!(
        ada.export(ROOM, "key", 32).unwrap(),
        bo.export(ROOM, "key", 32).unwrap(),
        "one exported secret"
    );

    let hello = ada.say(ROOM, b"hello").unwrap();
    let mut bo = Member::load(b"net", 2, group_of, &bo.kept()).unwrap();
    let ada_is = mls_groups::credential(b"net", 1);
    assert!(
        matches!(bo.hear(ROOM, &hello), Ok(Heard::Said(said, by)) if said == b"hello" && by == ada_is)
    );
    assert!(bo.hear(ROOM, &hello).is_err(), "a message key opens once");

    let removed = ada.propose(ROOM, &[], &[1]).unwrap().0;
    ada.settle(ROOM, true).unwrap();
    assert!(matches!(bo.hear(ROOM, &removed), Ok(Heard::Removed)));
    assert_eq!(bo.epoch(ROOM), None);
}

#[test]
fn an_offer_whose_dates_have_long_passed_is_taken_and_joined() {
    let mut founder = member(1);
    let mut late = member(2);
    let dated = openmls::prelude::Lifetime::init(1, 2);
    let bundle = KeyPackage::builder()
        .leaf_node_capabilities(vc_capabilities())
        .leaf_node_extensions(vc_extensions().unwrap())
        .key_package_lifetime(dated)
        .build(SUITE, &late.provider, &late.signer, late.credential())
        .unwrap();
    let package = bundle.key_package().tls_serialize_detached().unwrap();
    assert_eq!(late.last_resort(&package), Some(false));
    founder.found("room").unwrap();
    let (_, welcome) = founder.propose("room", &[package], &[]).unwrap();
    late.join("room", &welcome.unwrap()).unwrap();
    assert_eq!(late.epoch("room"), Some(1));
}

#[test]
fn a_commit_the_program_refused_is_cleared_and_the_one_it_took_is_heard() {
    let mut ada = member(1);
    let mut bo = member(2);
    let mut cy = member(3);
    ada.found(ROOM).unwrap();
    let (_, welcome) = ada
        .propose(ROOM, &[bo.key_package(false).unwrap()], &[])
        .unwrap();
    ada.settle(ROOM, true).unwrap();
    bo.join(ROOM, &welcome.unwrap()).unwrap();

    let last = cy.key_package(true).unwrap();
    assert_eq!(ada.last_resort(&last), Some(true));
    let taken = bo
        .propose(ROOM, &[cy.key_package(false).unwrap()], &[])
        .unwrap();
    assert_eq!(bo.pending(ROOM), Some(taken.0.clone()));
    ada.propose(ROOM, &[last], &[]).unwrap();
    bo.settle(ROOM, true).unwrap();
    ada.settle(ROOM, false).unwrap();
    assert!(matches!(ada.hear(ROOM, &taken.0), Ok(Heard::Moved)));
    cy.join(ROOM, &taken.1.unwrap()).unwrap();
    assert_eq!(
        (ada.epoch(ROOM), bo.epoch(ROOM), cy.epoch(ROOM)),
        (Some(2), Some(2), Some(2))
    );
}

#[test]
fn kept_bytes_open_only_under_their_key_and_label() {
    let key = [7u8; 32];
    let sealed = kept::seal(&key, [1u8; 24], "mls/state", b"groups").unwrap();
    assert_eq!(
        kept::open(&key, "mls/state", &sealed).as_deref(),
        Some(&b"groups"[..])
    );
    assert_eq!(kept::open(&key, "mls/post/x/1", &sealed), None);
    assert_eq!(kept::open(&[8u8; 32], "mls/state", &sealed), None);
}

#[test]
fn changes_remove_gone_and_rejoining_leaves_and_add_leafless_devices() {
    let leaf = |device: u8, rejoining: bool| {
        Some(mls_groups::Leaf {
            device: vec![device],
            account: u64::from(device),
            mls_signature_key: [device; 32],
            added: 0,
            rejoining,
        })
    };
    let group = mls_groups::Group {
        group_id: vec![0],
        epoch: 3,
        leaves: vec![leaf(1, false), None, leaf(2, false), leaf(3, true)],
        behind: true,
        seated: Vec::new(),
    };
    let target = |device: u8| Target {
        device: vec![device],
        mls_signature_key: [device; 32],
    };
    let renewed = Target {
        device: vec![1],
        mls_signature_key: [9; 32],
    };
    let wanted = [renewed, target(3), target(4)];
    assert_eq!(
        changes(&group, &wanted),
        (vec![0, 2, 3], vec![vec![1], vec![3], vec![4]])
    );
}

#[test]
fn a_snapshot_taken_on_entering_an_epoch_opens_its_messages_after_the_device_used_their_keys() {
    let mut ada = member(1);
    let mut bo = member(2);
    ada.found(ROOM).unwrap();
    ada.found("dm-1-3").unwrap();
    let package = bo.key_package(false).unwrap();
    let (_, welcome) = ada.propose(ROOM, &[package], &[]).unwrap();
    ada.settle(ROOM, true).unwrap();
    bo.join(ROOM, &welcome.expect("an add carries a Welcome"))
        .unwrap();
    let entered = bo.snapshot(ROOM).unwrap();

    let hello = ada.say(ROOM, b"hello").unwrap();
    let mine = bo.say(ROOM, b"mine").unwrap();
    assert!(matches!(bo.hear(ROOM, &hello), Ok(Heard::Said(..))));
    assert!(bo.hear(ROOM, &hello).is_err(), "a message key opens once");

    let mut past = Past::open(&entered).unwrap();
    assert_eq!(past.epoch(), 1);
    let ada_is = mls_groups::credential(b"net", 1);
    assert!(
        matches!(past.hear(&hello), Ok(Heard::Said(said, by)) if said == b"hello" && by == ada_is)
    );
    let bo_is = mls_groups::credential(b"net", 2);
    assert!(
        matches!(past.hear(&mine), Ok(Heard::Said(said, by)) if said == b"mine" && by == bo_is),
        "the snapshot holder's own post opens too"
    );
    let other = ada.say("dm-1-3", b"elsewhere").unwrap();
    assert!(past.hear(&other).is_err(), "a snapshot holds one group");

    let removed = ada.propose(ROOM, &[], &[1]).unwrap().0;
    ada.settle(ROOM, true).unwrap();
    let mut past = Past::open(&entered).unwrap();
    assert!(matches!(past.hear(&removed), Ok(Heard::Removed)));
}

fn two_and_an_offer() -> (Member, Member, Vec<u8>) {
    let (mut ada, mut bo, cy) = (member(1), member(2), member(3));
    ada.found(ROOM).unwrap();
    let package = bo.key_package(false).unwrap();
    let (_, welcome) = ada.propose(ROOM, &[package], &[]).unwrap();
    ada.settle(ROOM, true).unwrap();
    bo.join(ROOM, &welcome.unwrap()).unwrap();
    let offer = cy.key_package(false).unwrap();
    (ada, bo, offer)
}

#[test]
fn what_a_member_sealed_each_time_from_the_start_of_an_epoch_opens_though_one_key_sealed_it_all() {
    let (mut ada, bo, _) = two_and_an_offer();
    let entered = ada.snapshot(ROOM).unwrap();
    let mut past = Past::open(&bo.snapshot(ROOM).unwrap()).unwrap();
    let texts: [&[u8]; 4] = [b"one", b"two", b"three", b"four"];
    for (nth, text) in texts.into_iter().enumerate() {
        if nth < 3 {
            ada.adopt(ROOM, &entered).unwrap();
        }
        let sent = ada.say(ROOM, text).unwrap();
        let heard = past.hear(&sent);
        assert!(matches!(&heard, Ok(Heard::Said(said, _)) if said == text));
    }
}

#[test]
fn a_reader_opens_what_is_said_in_its_epoch_and_follows_no_commit() {
    let (mut ada, bo, cy) = two_and_an_offer();
    let reader = bo.reader(ROOM).unwrap();
    let hello = ada.say(ROOM, b"hello").unwrap();
    let heard = Past::open(&reader).unwrap().hear(&hello);
    assert!(matches!(heard, Ok(Heard::Said(said, _)) if said == b"hello"));

    let followed = |held: &[u8], commit: &[u8]| Past::open(held).unwrap().hear(commit);
    let whole = bo.snapshot(ROOM).unwrap();
    let (adds, _) = ada.propose(ROOM, &[cy], &[]).unwrap();
    let (moves, _) = ada.advertise(ROOM).unwrap();
    for commit in [adds, moves] {
        assert!(matches!(followed(&whole, &commit), Ok(Heard::Moved)));
        assert!(followed(&reader, &commit).is_err());
    }
}

#[test]
fn a_reader_holds_the_messages_of_one_epoch_and_no_secret_of_another() {
    let (mut ada, mut bo, cy) = two_and_an_offer();
    let before = ada.say(ROOM, b"before").unwrap();
    let (commit, _) = ada.advertise(ROOM).unwrap();
    ada.settle(ROOM, true).unwrap();
    assert!(matches!(bo.hear(ROOM, &commit), Ok(Heard::Moved)));
    bo.propose(ROOM, &[cy], &[]).unwrap();

    let reader = bo.reader(ROOM).unwrap();
    let lent: Snapshot = borsh::from_slice(&reader).unwrap();
    let held = bo.provider.storage().values.read().unwrap().clone();
    let shared = (lent.values.iter()).filter(|(key, value)| held.get(key) == Some(value));
    let shared: Vec<String> = shared
        .map(|(key, _)| {
            let label = key.iter().take_while(|byte| byte.is_ascii_alphabetic());
            label.map(|byte| *byte as char).collect()
        })
        .collect();
    let messages_and_who_says_them = [
        "ConfirmationTag",
        "GroupContext",
        "InterimTranscriptHash",
        "MessageSecrets",
        "MlsGroupJoinConfig",
        "OwnLeafNodeIndex",
        "Tree",
    ];
    assert_eq!(shared, messages_and_who_says_them);

    let mut reader = Past::open(&reader).unwrap();
    let now = ada.say(ROOM, b"now").unwrap();
    assert!(matches!(reader.hear(&now), Ok(Heard::Said(said, _)) if said == b"now"));
    assert!(reader.hear(&before).is_err());
}

#[test]
fn a_state_kept_by_the_build_before_virtual_clients_loads_hears_and_speaks() {
    let mut ada = Member::load(b"net", 1, group_of, include_bytes!("kept/ada")).unwrap();
    let mut bo = Member::load(b"net", 2, group_of, include_bytes!("kept/bo")).unwrap();
    assert!(matches!(
        ada.hear(ROOM, include_bytes!("kept/after")),
        Ok(Heard::Said(said, _)) if said == b"after"
    ));
    let again = ada.say(ROOM, b"again").unwrap();
    assert!(matches!(
        bo.hear(ROOM, &again),
        Ok(Heard::Said(said, _)) if said == b"again"
    ));
}

const DEVICES: &str = "devices/chat/1/0";

#[test]
fn two_devices_of_an_account_share_its_leaf_in_a_room_through_their_device_group() {
    let mut laptop = member(1);
    let mut phone = member(1);
    let mut bo = member(2);
    laptop.found(DEVICES).unwrap();
    let phone_package = phone.key_package(false).unwrap();
    let (_, welcome) = laptop.propose(DEVICES, &[phone_package], &[]).unwrap();
    laptop.settle(DEVICES, true).unwrap();
    phone
        .join(DEVICES, &welcome.expect("an add carries a Welcome"))
        .unwrap();

    assert!(
        laptop.all_vc(DEVICES),
        "both devices advertise the virtual-client component"
    );
    let emulation = laptop.emulate(DEVICES).unwrap();
    assert_eq!(
        phone.emulate(DEVICES).unwrap(),
        emulation,
        "both devices name one emulation epoch"
    );
    let (key, held) = laptop.account_key().unwrap();
    assert_eq!(laptop.hold_account_key(&held).unwrap(), key);
    assert_eq!(phone.hold_account_key(&held).unwrap(), key);
    let (packages, upload) = laptop.account_key_packages(&key, &emulation, 2).unwrap();
    assert_eq!(packages.len(), 2);
    laptop.retain(DEVICES, &upload).unwrap();
    phone.retain(DEVICES, &upload).unwrap();

    bo.found(ROOM).unwrap();
    let (_, welcome) = bo.propose(ROOM, &packages[..1], &[]).unwrap();
    bo.settle(ROOM, true).unwrap();
    let welcome = welcome.expect("an add carries a Welcome");
    laptop.join(ROOM, &welcome).unwrap();
    phone.join(ROOM, &welcome).unwrap();
    assert_eq!(
        (laptop.leaf(ROOM), phone.leaf(ROOM)),
        (Some(1), Some(1)),
        "one leaf for both devices"
    );

    assert!(laptop.shared(ROOM) && phone.shared(ROOM) && !bo.shared(ROOM));
    assert!(!laptop.shared(DEVICES));
    assert!(
        !laptop.bound(ROOM) && !phone.bound(ROOM),
        "a Welcome binds no emulation epoch"
    );
    let unconfirmed = phone.say_unconfirmed(ROOM, b"held back").unwrap();
    assert!(
        matches!(bo.hear(ROOM, &unconfirmed.message), Ok(Heard::Said(said, _)) if said == b"held back")
    );
    assert!(matches!(
        laptop.hear(ROOM, &unconfirmed.message),
        Ok(Heard::Said(..))
    ));
    phone
        .confirm(ROOM, unconfirmed.epoch, unconfirmed.generation)
        .unwrap();
    let account_is = mls_groups::credential(b"net", 1);
    let hello = laptop.say(ROOM, b"from the laptop").unwrap();
    assert!(
        matches!(bo.hear(ROOM, &hello), Ok(Heard::Said(said, by)) if said == b"from the laptop" && by == account_is)
    );
    assert!(
        matches!(phone.hear(ROOM, &hello), Ok(Heard::Said(said, _)) if said == b"from the laptop"),
        "a sibling opens the other's post through the shared leaf"
    );
    let reply = phone.say(ROOM, b"from the phone").unwrap();
    assert!(matches!(bo.hear(ROOM, &reply), Ok(Heard::Said(said, _)) if said == b"from the phone"));
    assert!(
        matches!(laptop.hear(ROOM, &reply), Ok(Heard::Said(said, _)) if said == b"from the phone")
    );

    let (commit, _) = phone
        .propose_emulated(ROOM, &emulation, None, &[], &[])
        .unwrap();
    phone.settle(ROOM, true).unwrap();
    assert!(matches!(bo.hear(ROOM, &commit), Ok(Heard::Moved)));
    assert!(
        matches!(laptop.hear(ROOM, &commit), Ok(Heard::Moved)),
        "a sibling follows the other's commit through the shared leaf"
    );
    assert_eq!(
        (laptop.epoch(ROOM), phone.epoch(ROOM), bo.epoch(ROOM)),
        (Some(2), Some(2), Some(2))
    );
    assert_eq!(
        laptop.export(ROOM, "key", 32).unwrap(),
        bo.export(ROOM, "key", 32).unwrap()
    );
    let after = laptop.say(ROOM, b"after the phone's commit").unwrap();
    assert!(
        matches!(bo.hear(ROOM, &after), Ok(Heard::Said(said, _)) if said == b"after the phone's commit")
    );
    assert!(
        laptop.bound(ROOM) && phone.bound(ROOM),
        "an account leaf's commit binds its epoch on both devices"
    );
    let named = laptop.say_unconfirmed(ROOM, b"named").unwrap();
    assert!(
        named.generation_id.is_some(),
        "a post at a bound epoch names its generation"
    );

    let (rotated, kept) = laptop.account_key().unwrap();
    assert_eq!(laptop.hold_account_key(&kept).unwrap(), rotated);
    assert_eq!(phone.hold_account_key(&kept).unwrap(), rotated);
    let (commit, _) = phone
        .propose_emulated(ROOM, &emulation, Some(rotated), &[], &[])
        .unwrap();
    phone.settle(ROOM, true).unwrap();
    assert!(matches!(bo.hear(ROOM, &commit), Ok(Heard::Moved)));
    assert!(
        matches!(laptop.hear(ROOM, &commit), Ok(Heard::Moved)),
        "a sibling follows the account leaf onto its new key"
    );
    let renewed = laptop.say(ROOM, b"under the new key").unwrap();
    assert!(
        matches!(bo.hear(ROOM, &renewed), Ok(Heard::Said(said, _)) if said == b"under the new key")
    );
}

mod late;
mod named;

#[test]
fn a_refused_commit_drops_the_pending_one_it_cleared_and_an_overtaken_own_commit_keeps_the_group() {
    let mut ada = member(1);
    ada.found(ROOM).unwrap();
    ada.advertise(ROOM).unwrap();
    assert!(ada.pending(ROOM).is_some());
    let refused = ada.propose(ROOM, &[b"no package".to_vec()], &[]);
    assert!(refused.is_err());
    assert_eq!(
        ada.pending(ROOM),
        None,
        "the commit it cleared is no longer pending"
    );

    ada.advertise(ROOM).unwrap();
    ada.settle(ROOM, false).unwrap();
    assert_eq!(
        ada.epoch(ROOM),
        Some(0),
        "an own commit that did not land leaves the group where it was"
    );
}

#[test]
fn a_form_leads_with_its_version_and_bytes_with_none_are_the_first() {
    let written = form::write(b"held");
    assert_eq!(written, b"\xffmls\x01held");
    assert_eq!(form::read(&written).unwrap(), b"held");
    assert_eq!(form::read(b"held").unwrap(), b"held");
    let later = form::read(b"\xffmls\x02held").unwrap_err();
    assert!(later.0.contains("form 2"), "{later:?}");
    assert!(form::is_later(b"\xffmls\x02held"));
    for kept in [&written, &b"held"[..], b"\xffmls"] {
        assert!(!form::is_later(kept));
    }
}

#[test]
fn every_form_ever_written_still_opens() {
    if std::env::var("FORMS_WRITE").is_ok() {
        write_forms();
    }
    let saved = |name: &str| {
        let at = format!("{}/src/kept/{name}", env!("CARGO_MANIFEST_DIR"));
        std::fs::read(&at).unwrap_or_else(|error| panic!("{at}: {error}"))
    };
    for version in ["0", "1"] {
        let mut past = Past::open(&saved(&format!("archive.{version}"))).unwrap();
        let emulation = past.binding().expect("an account leaf binds its epoch");
        assert_eq!(emulation, saved("emulation"));
        past.hold_share(&emulation, &saved(&format!("share.{version}")))
            .unwrap();
        assert!(matches!(
            past.hear(&saved("said")),
            Ok(Heard::Said(said, _)) if said == b"kept for good"
        ));
        let mut device = member(1);
        let key = (device.hold_account_key(&saved(&format!("account.{version}")))).unwrap();
        assert_eq!(key.to_vec(), saved("account.public"));
        let mut other = member(1);
        other
            .adopt(ROOM, &saved(&format!("archive.{version}")))
            .unwrap();
        assert_eq!(other.epoch(ROOM), Some(2));
    }
    member(1).hold_package(&saved("package.1")).unwrap();
    let (upload, welcome) = (saved("upload.0"), saved("welcome"));
    for upload in [form::write(&upload), upload] {
        let mut phone = Member::load(b"net", 1, group_of, &saved("phone")).unwrap();
        assert!(phone.join(ROOM, &welcome).is_err(), "it has no upload yet");
        phone.retain(DEVICES, &upload).unwrap();
        phone.join(ROOM, &welcome).unwrap();
        assert_eq!((phone.leaf(ROOM), phone.epoch(ROOM)), (Some(1), Some(1)));
    }
}

fn write_forms() {
    let mut laptop = member(1);
    let mut phone = member(1);
    let mut bo = member(2);
    laptop.found(DEVICES).unwrap();
    let package = phone.key_package(false).unwrap();
    let (_, welcome) = laptop.propose(DEVICES, &[package], &[]).unwrap();
    laptop.settle(DEVICES, true).unwrap();
    phone.join(DEVICES, &welcome.unwrap()).unwrap();
    let emulation = laptop.emulate(DEVICES).unwrap();
    phone.emulate(DEVICES).unwrap();
    let (key, account) = laptop.account_key().unwrap();
    laptop.hold_account_key(&account).unwrap();
    phone.hold_account_key(&account).unwrap();
    let (packages, upload) = laptop.account_key_packages(&key, &emulation, 1).unwrap();
    let phone_before_the_upload = phone.kept();
    phone.retain(DEVICES, &upload).unwrap();
    bo.found(ROOM).unwrap();
    let (_, welcome) = bo.propose(ROOM, &packages, &[]).unwrap();
    bo.settle(ROOM, true).unwrap();
    let welcome = welcome.unwrap();
    laptop.join(ROOM, &welcome).unwrap();
    phone.join(ROOM, &welcome).unwrap();
    let (commit, _) = laptop
        .propose_emulated(ROOM, &emulation, None, &[], &[])
        .unwrap();
    laptop.settle(ROOM, true).unwrap();
    phone.hear(ROOM, &commit).unwrap();
    let archive = phone.snapshot(ROOM).unwrap();
    let share = phone.share(&emulation).unwrap();
    let package = (laptop.account_packages(&key, &emulation, 1))
        .unwrap()
        .last_resort_keys;
    let said = laptop.say(ROOM, b"kept for good").unwrap();
    let out = std::env::var("OUT").unwrap();
    let kept = format!("{}/src/kept", env!("CARGO_MANIFEST_DIR"));
    for (name, bytes) in [
        ("archive.0", archive.clone()),
        ("archive.1", form::write(&archive)),
        ("share.0", share.clone()),
        ("share.1", form::write(&share)),
        ("account.0", account.clone()),
        ("account.1", form::write(&account)),
        ("package.1", form::write(&package)),
        ("account.public", key.to_vec()),
        ("emulation", emulation),
        ("said", said),
        ("phone", phone_before_the_upload),
        ("upload.0", upload),
        ("welcome", welcome),
    ] {
        let is_saved = std::path::Path::new(&format!("{kept}/{name}")).exists();
        if is_saved {
            continue;
        }
        for folder in [&out, &kept] {
            std::fs::write(format!("{folder}/{name}"), &bytes).unwrap();
        }
    }
}
