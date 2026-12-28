use super::*;
use mls_member::{Heard, Member, Past};

mod guide;
mod handover;

fn group_of(chain: &[u8], place: &str) -> Vec<u8> {
    [chain, place.as_bytes()].concat()
}

fn member(account: u64) -> Member {
    Member::new(b"net", account, group_of).unwrap()
}

fn seeded() {
    if !mls_member::random::seeded() {
        mls_member::random::seed([7; 32]);
    }
}

const DEVICES: &str = "devices/chat/1/0";

fn archive_of(member: &Member) -> [u8; KEY] {
    as_key(member.export(DEVICES, ARCHIVE_LABEL, KEY).unwrap()).unwrap()
}

fn next_archive_of(member: &Member) -> [u8; KEY] {
    as_key(member.export_pending(DEVICES, ARCHIVE_LABEL, KEY).unwrap()).unwrap()
}
const ROOM: &str = "dm-1-2";

#[test]
fn the_chain_walks_from_a_newer_archive_key_down_to_an_older_one() {
    seeded();
    let keys: Vec<[u8; KEY]> = (0..4u8).map(|n| [n; KEY]).collect();
    let links: BTreeMap<u64, Vec<u8>> = (1..4u64)
        .map(|epoch| {
            let label = chain_label(DEVICES, epoch);
            let sealed = seal(&keys[epoch as usize], &label, &keys[epoch as usize - 1]).unwrap();
            (epoch, sealed)
        })
        .collect();
    assert_eq!(walk(DEVICES, keys[3], 3, 0, &links).unwrap(), keys[0]);
    assert_eq!(walk(DEVICES, keys[3], 3, 3, &links).unwrap(), keys[3]);
    let mut gap = links.clone();
    gap.remove(&2);
    assert!(
        walk(DEVICES, keys[3], 3, 0, &gap).is_none(),
        "a missing link stops the walk"
    );
    assert!(
        walk(DEVICES, keys[2], 3, 0, &links).is_none(),
        "a link opens only under the key of its own epoch"
    );
}

#[test]
fn a_device_added_to_the_device_group_later_opens_posts_from_before_it_joined_its_own_accounts_too()
{
    seeded();
    let mut ada = member(1);
    let mut bo = member(2);
    let mut ada_phone = member(1);
    ada.found(ROOM).unwrap();
    let (_, welcome) = ada
        .propose(ROOM, &[bo.key_package(false).unwrap()], &[])
        .unwrap();
    ada.settle(ROOM, true).unwrap();
    bo.join(ROOM, &welcome.unwrap()).unwrap();
    ada.found(DEVICES).unwrap();

    let entered = ada.snapshot(ROOM).unwrap();
    let key = archive_of(&ada);
    let resource = Resource::new("chat", "channel", ROOM);
    let label = row_label(&resource, 0, 1, 1);
    let archived = seal(&key, &label, &entered).unwrap();
    let hello = bo.say(ROOM, b"hello").unwrap();
    assert!(matches!(ada.hear(ROOM, &hello), Ok(Heard::Said(..))));
    let mine = ada.say(ROOM, b"mine").unwrap();

    let package = ada_phone.key_package(false).unwrap();
    let (_, welcome) = ada.propose(DEVICES, &[package], &[]).unwrap();
    let next = next_archive_of(&ada);
    let link = seal(&next, &chain_label(DEVICES, 1), &key).unwrap();
    ada.settle(DEVICES, true).unwrap();
    ada_phone.join(DEVICES, &welcome.unwrap()).unwrap();

    let top = archive_of(&ada_phone);
    assert_eq!(top, next, "both devices export one archive key");
    let links = BTreeMap::from([(1, link)]);
    let reached = walk(DEVICES, top, 1, 0, &links).unwrap();
    let snapshot = open(&reached, &label, &archived).unwrap();
    assert!(open(&reached, &row_label(&resource, 0, 1, 2), &archived).is_none());
    let mut past = Past::open(&snapshot).unwrap();
    let bo_is = conversations::credential(b"net", 2);
    let ada_is = conversations::credential(b"net", 1);
    assert!(
        matches!(past.hear(&hello), Ok(Heard::Said(said, by)) if said == b"hello" && by == bo_is)
    );
    assert!(
        matches!(past.hear(&mine), Ok(Heard::Said(said, by)) if said == b"mine" && by == ada_is),
        "the account's own post from the archived device opens too"
    );
}

#[test]
fn a_rooms_first_group_keeps_the_archive_label_it_had_and_a_later_one_names_its_start() {
    let resource = Resource::new("chat", "channel", ROOM);
    let first = row_label(&resource, 0, 1, 5);
    assert_eq!(first, format!("archive {} 1 5", resource.key()));
    assert_eq!(
        row_label(&resource, 2, 1, 5),
        format!("archive 2//{} 1 5", resource.key())
    );
}

#[test]
fn a_device_group_place_reads_under_any_name_its_program_is_kept_under() {
    for program in ["chat", "ducktape-industries/chat"] {
        let place = super::devices_place(program, 7, 2);
        let read = Some((program.to_owned(), 7, 2));
        assert_eq!(super::devices_of(&place), read, "{place}");
    }
    for place in [
        "devices/chat/x/2",
        "devices/7/2",
        "general",
        "/chat room general",
    ] {
        assert_eq!(super::devices_of(place), None, "{place}");
    }
}

#[test]
fn a_founder_carries_the_earlier_generations_key_under_the_new_groups_first_key_alone() {
    seeded();
    let mut ada = member(1);
    let earlier = "devices/chat/1/3";
    let next = "devices/chat/1/4";
    ada.found(earlier).unwrap();
    ada.found(next).unwrap();
    let kept = as_key(ada.export(earlier, ARCHIVE_LABEL, KEY).unwrap()).unwrap();
    let first = as_key(ada.export(next, ARCHIVE_LABEL, KEY).unwrap()).unwrap();
    let sealed = seal(&first, &chain_label(next, 0), &carried(3, 5, &kept)).unwrap();
    assert_eq!(carry_open(&first, next, &sealed).unwrap(), (3, 5, kept));
    assert!(
        carry_open(&kept, next, &sealed).is_none(),
        "only the new group's first key opens it"
    );
    assert!(
        carry_open(&first, earlier, &sealed).is_none(),
        "a carry opens only as its own group's"
    );
    let short = seal(&first, &chain_label(next, 0), &kept).unwrap();
    assert!(
        carry_open(&first, next, &short).is_none(),
        "a link of epoch 0 that is no carry"
    );
}

fn device(n: u8) -> Target {
    Target {
        device: vec![n],
        mls_signature_key: [n; 32],
        agreement_key: [0; 32],
    }
}

fn seat(target: &Target) -> Option<Leaf> {
    Some(Leaf {
        device: target.device.clone(),
        account: 1,
        mls_signature_key: target.mls_signature_key,
        added: 0,
        rejoining: false,
    })
}

#[test]
fn beside_an_account_leaf_a_seated_device_keeps_its_seat_until_it_reads_through_the_account_leaf() {
    let (entered, unseated, account) = (device(1), device(2), device(9));
    let group = Group {
        group_id: vec![],
        epoch: 2,
        leaves: vec![seat(&account), seat(&entered)],
        behind: false,
        seated: vec![],
    };
    let targets = vec![entered.clone(), unseated.clone()];
    assert_eq!(
        seats_kept(&group, targets.clone(), false, [0; 32]),
        vec![entered.clone()],
        "another member keeps a device seated under its own leaf and adds none"
    );
    assert_eq!(
        seats_kept(&group, targets.clone(), true, [7; 32]),
        vec![entered.clone()],
        "a device reading by the account leaf keeps its account's other seats"
    );
    assert_eq!(
        seats_kept(&group, targets, true, entered.mls_signature_key),
        Vec::<Target>::new(),
        "the device itself lets its own seat go once it reads by the account leaf"
    );
}
