// Each check against messages openmls makes: a group's adds, removes and self-update, a member's
// application message, and the leaf placement every member computes.
use openmls::prelude::KeyPackage as MlsKeyPackage;
use openmls::prelude::{tls_codec::*, *};
use openmls_basic_credential::SignatureKeyPair;
use openmls_rust_crypto::OpenMlsRustCrypto;
use openmls_traits::OpenMlsProvider;

use super::*;

const SUITE: Ciphersuite = Ciphersuite::MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519;

struct Device {
    provider: OpenMlsRustCrypto,
    signer: SignatureKeyPair,
    credential: CredentialWithKey,
}

fn device(identity: &[u8]) -> Device {
    let provider = OpenMlsRustCrypto::default();
    let signer = SignatureKeyPair::new(SUITE.signature_algorithm()).unwrap();
    signer.store(provider.storage()).unwrap();
    let credential = CredentialWithKey {
        credential: BasicCredential::new(identity.to_vec()).into(),
        signature_key: signer.public().into(),
    };
    Device {
        provider,
        signer,
        credential,
    }
}

fn key_package_of(device: &Device) -> MlsKeyPackage {
    MlsKeyPackage::builder()
        .build(
            SUITE,
            &device.provider,
            &device.signer,
            device.credential.clone(),
        )
        .unwrap()
        .key_package()
        .clone()
}

fn group(creator: &Device) -> MlsGroup {
    let config = MlsGroupCreateConfig::builder()
        .ciphersuite(SUITE)
        .wire_format_policy(MIXED_PLAINTEXT_WIRE_FORMAT_POLICY)
        .use_ratchet_tree_extension(true)
        .build();
    MlsGroup::new(
        &creator.provider,
        &creator.signer,
        &config,
        creator.credential.clone(),
    )
    .unwrap()
}

fn wire(message: &MlsMessageOut) -> Vec<u8> {
    message.tls_serialize_detached().unwrap()
}

fn commit_of(
    group: &mut MlsGroup,
    by: &Device,
    adds: Vec<MlsKeyPackage>,
    removes: &[u32],
    update: bool,
) -> (MlsMessageOut, Option<MlsMessageOut>) {
    let bundle = group
        .commit_builder()
        .propose_adds(adds)
        .propose_removals(removes.iter().map(|leaf| LeafNodeIndex::new(*leaf)))
        .force_self_update(update)
        .load_psks(by.provider.storage())
        .unwrap()
        .build(by.provider.rand(), by.provider.crypto(), &by.signer, |_| {
            true
        })
        .unwrap()
        .stage_commit(&by.provider)
        .unwrap();
    let (commit, welcome, _) = bundle.into_messages();
    (commit, welcome)
}

#[test]
fn a_commit_that_adds_names_each_key_package_whole_with_its_leaf() {
    let alice = device(b"alice");
    let bob = device(b"bob");
    let carol = device(b"carol");
    let mut group = group(&alice);
    let packages = [key_package_of(&bob), key_package_of(&carol)];
    let (commit_out, _) = commit_of(&mut group, &alice, packages.to_vec(), &[], false);
    group.merge_pending_commit(&alice.provider).unwrap();

    let read = commit(&wire(&commit_out)).unwrap();
    assert_eq!(read.group_id, group.group_id().as_slice());
    assert_eq!(read.epoch, 0);
    assert_eq!(read.committer, 0);
    assert_eq!(read.removes, Vec::<u32>::new());
    assert_eq!(read.adds.len(), 2);
    for (added, package) in read.adds.iter().zip(&packages) {
        assert_eq!(
            added.key_package_bytes,
            package.tls_serialize_detached().unwrap()
        );
        assert_eq!(
            added.key_package,
            key_package(&added.key_package_bytes).unwrap()
        );
        assert_eq!(added.key_package.cipher_suite, X25519_SUITE);
        assert_eq!(
            added.key_package.leaf.signature_key,
            package.leaf_node().signature_key().as_slice()
        );
    }
    assert_eq!(read.adds[0].key_package.leaf.identity, b"bob");
    assert_eq!(read.adds[1].key_package.leaf.identity, b"carol");
}

#[test]
fn a_commit_that_removes_names_the_leaf_and_carries_the_committers_new_leaf() {
    let alice = device(b"alice");
    let bob = device(b"bob");
    let mut group = group(&alice);
    commit_of(&mut group, &alice, vec![key_package_of(&bob)], &[], false);
    group.merge_pending_commit(&alice.provider).unwrap();
    let (commit_out, _) = commit_of(&mut group, &alice, vec![], &[1], false);

    let read = commit(&wire(&commit_out)).unwrap();
    assert_eq!(read.epoch, 1);
    assert_eq!(read.removes, [1]);
    assert!(read.adds.is_empty());
    let path = read.path_leaf.expect("a remove carries a path");
    assert_eq!(path.signature_key, alice.signer.public());
    assert_eq!(path.identity, b"alice");
}

#[test]
fn a_self_update_carries_only_the_path() {
    let alice = device(b"alice");
    let mut group = group(&alice);
    let (commit_out, _) = commit_of(&mut group, &alice, vec![], &[], true);
    let read = commit(&wire(&commit_out)).unwrap();
    assert!(read.adds.is_empty());
    assert!(read.removes.is_empty());
    assert_eq!(read.path_leaf.unwrap().signature_key, alice.signer.public());
}

#[test]
fn an_application_message_tells_its_group_and_epoch_and_a_commit_is_no_application() {
    let alice = device(b"alice");
    let bob = device(b"bob");
    let mut group = group(&alice);
    let (commit_out, _) = commit_of(&mut group, &alice, vec![key_package_of(&bob)], &[], false);
    group.merge_pending_commit(&alice.provider).unwrap();
    let message = group
        .create_unconfirmed_message(&alice.provider, &alice.signer, b"hello")
        .unwrap()
        .message;

    let read = application(&wire(&message)).unwrap();
    assert_eq!(read.group_id, group.group_id().as_slice());
    assert_eq!(read.epoch, 1);
    assert_eq!(application(&wire(&commit_out)), Err(Refusal::WireFormat(1)));
    assert_eq!(commit(&wire(&message)), Err(Refusal::WireFormat(2)));
}

#[test]
fn a_cut_or_padded_message_is_refused() {
    let alice = device(b"alice");
    let bob = device(b"bob");
    let mut group = group(&alice);
    let (commit_out, _) = commit_of(&mut group, &alice, vec![key_package_of(&bob)], &[], false);
    let bytes = wire(&commit_out);
    for cut in [1, bytes.len() / 2, bytes.len() - 1] {
        assert_eq!(
            commit(&bytes[..cut]),
            Err(Refusal::Truncated),
            "cut at {cut}"
        );
    }
    let mut padded = bytes.clone();
    padded.push(0);
    assert_eq!(commit(&padded), Err(Refusal::Trailing));
}

#[test]
fn a_length_in_a_longer_form_than_it_needs_is_refused() {
    assert_eq!(
        Reader::new(&[0x40, 0x05]).vector(),
        Err(Refusal::LongerLengthThanNeeded)
    );
    assert_eq!(
        Reader::new(&[0x80, 0x00, 0x00, 0x05]).vector(),
        Err(Refusal::LongerLengthThanNeeded)
    );
    assert_eq!(
        Reader::new(&[0xc0]).vector(),
        Err(Refusal::LongerLengthThanNeeded)
    );
    assert_eq!(Reader::new(&[0x02, 7, 8]).vector(), Ok(&[7u8, 8][..]));
}

#[test]
fn removes_blank_their_leaves_and_adds_take_the_leftmost_blank_then_grow_the_tree() {
    let mut leaves = vec![Some('a'), Some('b'), Some('c'), Some('d')];
    assert_eq!(place(&mut leaves, &[1, 3], ['e']), Ok(vec![1]));
    assert_eq!(leaves, [Some('a'), Some('e'), Some('c')]);
    assert_eq!(place(&mut leaves, &[], ['f', 'g']), Ok(vec![3, 4]));
    assert_eq!(
        place(&mut leaves, &[9], []),
        Err(Refusal::LeafOutsideTree(9))
    );
    assert_eq!(
        place(&mut leaves, &[0, 0], []),
        Err(Refusal::RemovedTwice(0))
    );
    place(&mut leaves, &[2], []).unwrap();
    assert_eq!(
        place(&mut leaves, &[2], []),
        Err(Refusal::BlankLeafRemoved(2))
    );
}

#[test]
fn the_leaves_openmls_places_are_the_ones_place_computes() {
    let devices: Vec<Device> = [b"a".as_slice(), b"b", b"c", b"d", b"e"]
        .iter()
        .map(|identity| device(identity))
        .collect();
    let alice = &devices[0];
    let mut group = group(alice);
    let mut leaves = vec![Some(b"a".to_vec())];
    let packages: Vec<_> = devices[1..4].iter().map(key_package_of).collect();
    commit_of(&mut group, alice, packages, &[], false);
    group.merge_pending_commit(&alice.provider).unwrap();
    place(
        &mut leaves,
        &[],
        [b"b".to_vec(), b"c".to_vec(), b"d".to_vec()],
    )
    .unwrap();
    let (commit_out, _) = commit_of(&mut group, alice, vec![], &[1, 3], false);
    group.merge_pending_commit(&alice.provider).unwrap();
    let read = commit(&wire(&commit_out)).unwrap();
    place(&mut leaves, &read.removes, []).unwrap();
    let added = vec![key_package_of(&devices[4])];
    let (commit_out, _) = commit_of(&mut group, alice, added, &[], false);
    group.merge_pending_commit(&alice.provider).unwrap();
    let read = commit(&wire(&commit_out)).unwrap();
    let identities = read
        .adds
        .iter()
        .map(|added| added.key_package.leaf.identity.clone());
    place(&mut leaves, &read.removes, identities).unwrap();

    let mut held: Vec<Option<Vec<u8>>> = vec![None; leaves.len()];
    for member in group.members() {
        held[member.index.u32() as usize] = Some(member.credential.serialized_content().to_vec());
    }
    assert_eq!(held, leaves);
}

fn door(group: &MlsGroup, member: &Device) -> Vec<u8> {
    let info = group
        .export_group_info(member.provider.crypto(), &member.signer, true)
        .unwrap();
    wire(&info)
}

fn enter(door: &[u8], joiner: &Device) -> (MlsGroup, MlsMessageOut) {
    let MlsMessageBodyIn::GroupInfo(info) =
        MlsMessageIn::tls_deserialize_exact(door).unwrap().extract()
    else {
        panic!("the door is a GroupInfo");
    };
    let config = MlsGroupJoinConfig::builder()
        .wire_format_policy(MIXED_PLAINTEXT_WIRE_FORMAT_POLICY)
        .use_ratchet_tree_extension(true)
        .build();
    let (joined, bundle) = MlsGroup::external_commit_builder()
        .with_config(config)
        .build_group(&joiner.provider, info, joiner.credential.clone())
        .unwrap()
        .load_psks(joiner.provider.storage())
        .unwrap()
        .build(
            joiner.provider.rand(),
            joiner.provider.crypto(),
            &joiner.signer,
            |_| true,
        )
        .unwrap()
        .finalize(&joiner.provider)
        .unwrap();
    let (commit, _, _) = bundle.into_contents();
    (joined, commit)
}

#[test]
fn a_groups_door_names_its_group_and_epoch() {
    let alice = device(b"alice");
    let bob = device(b"bob");
    let mut group = group(&alice);
    commit_of(&mut group, &alice, vec![key_package_of(&bob)], &[], false);
    group.merge_pending_commit(&alice.provider).unwrap();

    let read = group_info(&door(&group, &alice)).unwrap();
    assert_eq!(read.group_id, group.group_id().as_slice());
    assert_eq!(read.epoch, 1);
}

#[test]
fn a_new_member_enters_by_its_own_commit_with_its_leaf_on_the_path() {
    let alice = device(b"alice");
    let bob = device(b"bob");
    let group = group(&alice);
    let (_, commit_out) = enter(&door(&group, &alice), &bob);

    let read = external_commit(&wire(&commit_out)).unwrap();
    assert_eq!(read.group_id, group.group_id().as_slice());
    assert_eq!(read.epoch, 0);
    assert!(read.removes.is_empty());
    assert_eq!(read.leaf.signature_key, bob.signer.public());
    assert_eq!(read.leaf.identity, b"bob");
}

#[test]
fn a_device_that_lost_its_state_enters_again_removing_its_old_leaf() {
    let alice = device(b"alice");
    let bob = device(b"bob");
    let group = group(&alice);
    let (_, first) = enter(&door(&group, &alice), &bob);
    let mut group = group;
    group
        .process_message(
            &alice.provider,
            MlsMessageIn::tls_deserialize_exact(wire(&first))
                .unwrap()
                .try_into_protocol_message()
                .unwrap(),
        )
        .map(|processed| match processed.into_content() {
            ProcessedMessageContent::StagedCommitMessage(staged) => {
                group.merge_staged_commit(&alice.provider, *staged).unwrap()
            }
            _ => panic!("a commit"),
        })
        .unwrap();

    let (_, again) = enter(&door(&group, &alice), &bob);
    let read = external_commit(&wire(&again)).unwrap();
    assert_eq!(read.epoch, 1);
    assert_eq!(read.removes, [1]);
    assert_eq!(read.leaf.signature_key, bob.signer.public());
}

#[test]
fn each_reader_refuses_the_other_kind_of_commit() {
    let alice = device(b"alice");
    let bob = device(b"bob");
    let mut group = group(&alice);
    let (_, entered) = enter(&door(&group, &alice), &bob);
    let (member, _) = commit_of(&mut group, &alice, vec![], &[], true);

    assert_eq!(
        commit(&wire(&entered)),
        Err(Refusal::Sender(NEW_MEMBER_COMMIT))
    );
    assert_eq!(
        external_commit(&wire(&member)),
        Err(Refusal::Sender(MEMBER))
    );
    assert_eq!(
        group_info(&wire(&member)),
        Err(Refusal::WireFormat(PUBLIC_MESSAGE))
    );
}
