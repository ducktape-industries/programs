//! Sealed rooms on MLS: a device's KeyPackages, a group's commits checked against its leaf table and
//! identity's device records, and posts held while the group is behind, over openmls devices.
use std::rc::Rc;

use ::program::{Error, Origin, Sibling, code};
use identity_contract::mock::{Roster, identity_role};
use mls_groups::testing::{
    BasicCredential, Handset, MlsKeyPackage, OpenMlsProvider, Registry, Shared, bytes,
};

use super::*;
use crate::Block;

const ROOM: &str = "dm-1-2";
const TEAM: &str = "team";

fn laptop(account: u64) -> Vec<u8> {
    account.to_be_bytes().to_vec()
}

fn phone(account: u64) -> Vec<u8> {
    vec![account as u8, 2]
}

fn tablet(account: u64) -> Vec<u8> {
    vec![account as u8, 3]
}

fn held_keys() -> Roster {
    let held = (1..=7u64).flat_map(|n| [(laptop(n), n), (phone(n), n), (tablet(n), n)]);
    Roster {
        keys: held.collect(),
        profiles: roster().into_iter().map(|p| (p.number, p)).collect(),
    }
}

fn identity_answer(roster: &Roster, registry: &Registry, request: &[u8]) -> Result<Vec<u8>, Error> {
    match mls_groups::testing::identity_answer(registry, request) {
        Some(answer) => Ok(answer),
        None => identity_role(roster, request),
    }
}

fn handset(registry: &Shared, account: u64, key: Vec<u8>) -> Handset {
    let room = |id: &str| {
        let (id, generation) = crate::placed(id);
        crate::group_id(b"net", &crate::place_at(&super::key(id), generation))
    };
    mls_groups::testing::handset(registry, ROOMS, b"net", room, account, key)
}

impl Talk {
    fn from(&mut self, who: &Principal, key: &[u8], op: Op) -> Result<(), Error> {
        self.height += 1;
        let ctx = (self.store).exec(self.env(Origin::Signed(key.to_vec()), Some(who.clone())));
        self.store
            .attempt(|| crate::Conversations::execute(&ctx, op))
    }
}

fn refusal(result: Result<(), Error>) -> String {
    match result {
        Ok(()) => panic!("taken, where a refusal was due"),
        Err(refused) => refused.code,
    }
}

fn dm() -> (Talk, Shared) {
    let mut chat = Talk::default();
    let registry: Shared = Rc::default();
    let roster = held_keys();
    let shared = registry.clone();
    let answer: Sibling =
        Box::new(move |_, request| identity_answer(&roster, &shared.borrow(), request));
    let identity = MockHost::role(abi::role::IDENTITY);
    chat.store.borrow_mut().siblings.insert(identity, answer);
    chat.open_dm(1, 2);
    (chat, registry)
}

fn publish(chat: &mut Talk, handset: &Handset, who: &Principal) -> MlsKeyPackage {
    let package = handset.key_package();
    let op = Op::PublishKeyPackages {
        program: ROOMS.into(),
        key_packages: vec![bytes(&package)],
        last_resort: None,
    };
    chat.from(who, &handset.key, op).unwrap();
    package
}

fn seal_group(root_key: &str) -> Op {
    Op::SealGroup {
        resource: room(root_key),
    }
}

fn commit_in(root_key: &str, commit: Vec<u8>, welcome: Option<Vec<u8>>) -> Op {
    Op::Commit {
        resource: room(root_key),
        commit,
        welcome,
    }
}

fn post_mls(root_key: &str, message_id: &str, message: Vec<u8>) -> Op {
    Op::PostMls {
        at: at(root_key, None),
        message_id: message_id.into(),
        message,
        in_timeline: false,
    }
}

fn group(chat: &Talk, root_key: &str) -> Option<crate::Group> {
    let asked = Query::Group {
        resource: room(root_key),
    };
    let Reply::Group(group) = chat.ask(asked) else {
        panic!("Group answers Group");
    };
    group
}

fn welcome_of(chat: &Talk, root_key: &str, epoch: u64) -> Option<Vec<u8>> {
    let asked = Query::Welcome {
        resource: room(root_key),
        epoch,
    };
    let Reply::Welcome(welcome) = chat.ask(asked) else {
        panic!("Welcome answers Welcome");
    };
    welcome
}

fn seq_of(chat: &Talk, message_id: &str) -> u64 {
    let held = crate::state::MESSAGE_IDS.get(&chat.reads(), &message_id.to_owned());
    held.unwrap().expect("the message was written").1
}

fn mls_posts(chat: &Talk, root_key: &str, after: u64) -> Vec<crate::MlsRow> {
    let asked = Query::MlsSealed {
        resource: room(root_key),
        after,
        limit: 10,
    };
    let Reply::MlsSealed(rows) = chat.ask(asked) else {
        panic!("MlsSealed answers MlsSealed");
    };
    rows
}

fn usable(chat: &Talk, device: &[u8]) -> Option<Vec<u8>> {
    let asked = Query::KeyPackages {
        program: ROOMS.into(),
        devices: vec![device.to_vec()],
    };
    let Reply::KeyPackages(mut answered) = chat.ask(asked) else {
        panic!("KeyPackages answers KeyPackages");
    };
    answered.remove(0).1
}

fn swept(chat: &Talk) -> (u64, u64) {
    let Reply::Swept { swept, head } = chat.ask(Query::Swept) else {
        panic!("Swept answers Swept");
    };
    (swept, head)
}

fn accounts_of(group: &crate::Group) -> Vec<Option<u64>> {
    let leaves = group.leaves.iter();
    leaves
        .map(|leaf| leaf.as_ref().map(|leaf| leaf.account))
        .collect()
}

fn joined(chat: &mut Talk, registry: &Shared) -> (Handset, Handset) {
    let mut ada = handset(registry, 1, laptop(1));
    let mut bo = handset(registry, 2, laptop(2));
    let bos = publish(chat, &bo, &BO);
    chat.from(&ADA, &ada.key.clone(), seal_group(ROOM)).unwrap();
    ada.found(ROOM);
    let (commit, welcome) = ada.add(&[bos]);
    chat.from(
        &ADA,
        &ada.key.clone(),
        commit_in(ROOM, commit, Some(welcome)),
    )
    .unwrap();
    ada.merge();
    bo.join(&welcome_of(chat, ROOM, 0).unwrap());
    (ada, bo)
}

#[test]
fn a_dm_seals_on_a_device_and_its_first_commit_adds_the_other_persons_published_device() {
    let (mut chat, registry) = dm();
    let mut ada = handset(&registry, 1, laptop(1));
    let mut bo = handset(&registry, 2, laptop(2));
    let bos = publish(&mut chat, &bo, &BO);
    assert_eq!(usable(&chat, &bo.key), Some(bytes(&bos)));
    let key = ada.key.clone();
    chat.from(&ADA, &key, seal_group(ROOM)).unwrap();
    let sealed = group(&chat, ROOM).unwrap();
    assert_eq!((sealed.epoch, sealed.behind), (0, true));
    assert_eq!(sealed.seated, [2]);
    assert_eq!(accounts_of(&sealed), [Some(1)]);

    ada.found(ROOM);
    let early = ada.say("too early");
    let held = refusal(chat.from(&ADA, &key, post_mls(ROOM, "early", early)));
    assert_eq!(
        held,
        code::WRONG_STATE,
        "the room waits for the commit that adds bo"
    );

    let (commit, welcome) = ada.add(&[bos]);
    chat.from(&ADA, &key, commit_in(ROOM, commit, Some(welcome)))
        .unwrap();
    ada.merge();
    let grown = group(&chat, ROOM).unwrap();
    assert_eq!((grown.epoch, grown.behind), (1, false));
    assert_eq!(accounts_of(&grown), [Some(1), Some(2)]);
    assert_eq!(usable(&chat, &bo.key), None, "the add used bo's package up");

    bo.join(&welcome_of(&chat, ROOM, 0).unwrap());
    let hello = ada.say("hello");
    chat.from(&ADA, &key, post_mls(ROOM, "hello", hello))
        .unwrap();
    let seq = seq_of(&chat, "hello");
    let posts = mls_posts(&chat, ROOM, seq - 1);
    assert_eq!((posts[0].epoch, posts[0].author.clone()), (1, ADA));
    assert_eq!(bo.hear(&posts[0].message), Ok(Some(b"hello".to_vec())));
    let shown = crate::state::message(&chat.reads(), &super::key(ROOM), seq).unwrap();
    assert_eq!(shown.blocks, [Block::paragraph(crate::SEALED)]);
    let told = crate::worded::text(&chat.reads(), &shown).unwrap();
    assert_eq!(
        told, "",
        "its notice says who wrote and why, never a line that reads as the message"
    );
    let carried = crate::worded::sealed(&chat.reads(), &shown)
        .unwrap()
        .unwrap();
    assert_eq!(carried.form, crate::SealedPost::FORM);
    assert_eq!(carried.message, posts[0].message, "and what opens to it");

    let stale = {
        let mut late = handset(&registry, 2, phone(2));
        late.found(ROOM);
        late.say("wrong group epoch")
    };
    let at_zero = refusal(chat.from(&BO, &bo.key.clone(), post_mls(ROOM, "stale", stale)));
    assert_eq!(at_zero, code::WRONG_STATE);

    let page = Op::ShowWebPage {
        resource: room(ROOM),
        seq,
        address: "https://example.com/post".into(),
        page: None,
    };
    assert_eq!(
        refusal(chat.from(&ADA, &key, page)),
        code::WRONG_STATE,
        "what a sealed message links is never said in the clear"
    );

    chat.ok(
        &ADA,
        Op::Delete {
            resource: room(ROOM),
            seq,
        },
    );
    assert!(mls_posts(&chat, ROOM, 0).is_empty());
}

#[test]
fn a_direct_room_is_announced_until_it_is_sealed_and_a_rename_of_its_program_keeps_it_unsaid() {
    let (mut chat, registry) = dm();
    let sealable = Access {
        group: Some(crate::group_id(b"net", &super::key(ROOM))),
        ..peers(&[1, 2])
    };
    chat.set_room(ROOM, sealable, ADA);
    chat.seat(ROOM, &BO, true);
    chat.announcing = true;
    let said = |chat: &Talk| announced(&chat.store, crate::POSTED_KIND).len();
    chat.ok(&ADA, post(ROOM, "open", "hello", None));
    let here = crate::Address::of(super::room(ROOM));
    let ends = |chat: &Talk| super::posts_watched::end(chat, &here, None);
    assert_eq!(ends(&chat), Some(store::ends::WaitEnd::AnAct));
    assert_eq!(
        said(&chat),
        1,
        "a room that may be sealed is not sealed yet"
    );

    let (mut ada, _) = joined(&mut chat, &registry);
    let key = ada.key.clone();
    let first = ada.say("first");
    chat.from(&ADA, &key, post_mls(ROOM, "first", first))
        .unwrap();
    assert_eq!(said(&chat), 0, "a sealed room says nothing");
    assert_eq!(ends(&chat), None, "so nothing there ends a wait");

    let renamed = "o/rooms";
    chat.store.sibling::<Rooms>(renamed, &chat.rooms);
    <crate::Conversations as Program>::renamed(&chat.next(&ADA), ROOMS, renamed).unwrap();
    let second = ada.say("second");
    chat.from(&ADA, &key, post_mls(ROOM, "second", second))
        .unwrap();
    assert_eq!(said(&chat), 0, "it is sealed under any name");
}

#[test]
fn a_sealed_room_still_announces_whom_it_let_go() {
    let (mut chat, registry) = dm();
    let _devices = joined(&mut chat, &registry);
    chat.announcing = true;
    let let_go = Op::Follow {
        resource: room(ROOM),
        account: 2,
        following: false,
    };
    chat.ok(&ROOM_PROGRAM, let_go);
    assert_eq!(announced(&chat.store, crate::ACCESS_KIND).len(), 1);
}

#[test]
fn a_commit_is_taken_at_the_groups_epoch_from_its_committers_device_adding_published_packages() {
    let (mut chat, registry) = dm();
    let mut ada = handset(&registry, 1, laptop(1));
    let ada_phone = handset(&registry, 1, phone(1));
    let bo = handset(&registry, 2, laptop(2));
    let bos = publish(&mut chat, &bo, &BO);
    let key = ada.key.clone();
    chat.from(&ADA, &key, seal_group(ROOM)).unwrap();
    ada.found(ROOM);

    let (commit, welcome) = ada.add(&[bo.key_package()]);
    let unpublished = refusal(chat.from(&ADA, &key, commit_in(ROOM, commit, Some(welcome))));
    assert_eq!(unpublished, code::INVALID_INPUT);
    ada.clear();

    let (commit, welcome) = ada.add(&[bos]);
    let framed_elsewhere = commit_in(ROOM, commit.clone(), Some(welcome.clone()));
    assert_eq!(
        refusal(chat.from(&ADA, &ada_phone.key, framed_elsewhere)),
        code::UNAUTHORIZED
    );
    assert_eq!(
        refusal(chat.from(&ADA, &key, commit_in(ROOM, commit.clone(), None))),
        code::INVALID_INPUT,
        "an add carries its welcome"
    );
    assert_eq!(
        refusal(chat.from(&ADA, &key, commit_in(ROOM, b"garbage".to_vec(), None))),
        code::INVALID_INPUT
    );
    chat.from(
        &ADA,
        &key,
        commit_in(ROOM, commit.clone(), Some(welcome.clone())),
    )
    .unwrap();
    ada.merge();
    assert_eq!(
        refusal(chat.from(&ADA, &key, commit_in(ROOM, commit, Some(welcome)))),
        code::WRONG_STATE,
        "the same commit again is at a past epoch"
    );
}

#[test]
fn a_gone_device_holds_the_room_from_the_block_it_left_until_a_commit_removes_its_leaf() {
    let (mut chat, registry) = dm();
    let (mut ada, mut bo) = joined(&mut chat, &registry);
    let key = ada.key.clone();
    registry.borrow_mut().remove(&bo.key);

    let first = ada.say("still there?");
    assert!(group(&chat, ROOM).unwrap().behind);
    let behind = refusal(chat.from(&ADA, &key, post_mls(ROOM, "m1", first)));
    assert_eq!(behind, code::WRONG_STATE, "commit first");

    let keeps_the_leaf = ada.update();
    assert_eq!(
        refusal(chat.from(&ADA, &key, commit_in(ROOM, keeps_the_leaf, None))),
        code::WRONG_STATE
    );
    ada.clear();
    let removal = ada.remove(&[1]);
    chat.from(&ADA, &key, commit_in(ROOM, removal, None))
        .unwrap();
    ada.merge();
    let left = group(&chat, ROOM).unwrap();
    assert_eq!((left.epoch, left.behind), (2, false));
    assert_eq!(accounts_of(&left), [Some(1)]);

    let after = ada.say("after");
    let post = |message: &str| post_mls(ROOM, message, after.clone());
    let unread = chat.from(&ADA, &key, post("m2")).unwrap_err();
    assert_eq!(unread.code, code::WRONG_STATE, "bo would never open it");
    let said = "offers no KeyPackage to add it by";
    assert!(unread.message.contains(said), "{}", unread.message);
    publish(&mut chat, &handset(&registry, 2, phone(2)), &BO);
    let seatable = chat.from(&ADA, &key, post("m3")).unwrap_err();
    let said = "commit first: account 2 holds no leaf";
    assert!(seatable.message.contains(said), "{}", seatable.message);
    assert!(
        bo.hear(&after).is_err(),
        "a removed device reads nothing after"
    );
}

#[test]
fn a_reader_seated_or_unseated_holds_a_sealed_group_until_a_commit_matches_it() {
    let (mut chat, registry) = dm();
    chat.open_room(TEAM, Posting::Asked);
    chat.seat(TEAM, &BO, true);
    let mut ada = handset(&registry, 1, laptop(1));
    let bo = handset(&registry, 2, laptop(2));
    let cy = handset(&registry, 3, laptop(3));
    let key = ada.key.clone();
    let bos = publish(&mut chat, &bo, &BO);
    chat.from(&ADA, &key, seal_group(TEAM)).unwrap();
    ada.found(TEAM);
    let (commit, welcome) = ada.add(&[bos]);
    chat.from(&ADA, &key, commit_in(TEAM, commit, Some(welcome)))
        .unwrap();
    ada.merge();
    assert!(!group(&chat, TEAM).unwrap().behind);

    let cys = publish(&mut chat, &cy, &CY);
    chat.seat(TEAM, &CY, true);
    let held = group(&chat, TEAM).unwrap();
    assert_eq!((held.behind, held.seated), (true, vec![3]));
    let leaves_cy_out = ada.update();
    assert_eq!(
        refusal(chat.from(&ADA, &key, commit_in(TEAM, leaves_cy_out, None))),
        code::WRONG_STATE
    );
    ada.clear();
    let (commit, welcome) = ada.add(&[cys]);
    chat.from(&ADA, &key, commit_in(TEAM, commit, Some(welcome)))
        .unwrap();
    ada.merge();
    let grown = group(&chat, TEAM).unwrap();
    assert_eq!((grown.behind, grown.epoch), (false, 2));
    assert_eq!(accounts_of(&grown), [Some(1), Some(2), Some(3)]);

    chat.seat(TEAM, &BO, false);
    assert!(group(&chat, TEAM).unwrap().behind);
    let keeps_bo = ada.update();
    assert_eq!(
        refusal(chat.from(&ADA, &key, commit_in(TEAM, keeps_bo, None))),
        code::WRONG_STATE
    );
    ada.clear();
    let removal = ada.remove(&[1]);
    chat.from(&ADA, &key, commit_in(TEAM, removal, None))
        .unwrap();
    assert!(!group(&chat, TEAM).unwrap().behind);
}

fn sealable(posting: Posting) -> Access {
    let kept_to_members = posting != Posting::Anyone;
    Access {
        group: kept_to_members.then(|| crate::group_id(b"net", &super::key(TEAM))),
        ..open(posting)
    }
}

fn say(chat: &mut Talk, device: &mut Handset, id: &str) {
    let said = device.say(id);
    chat.from(&ADA, &device.key.clone(), post_mls(TEAM, id, said))
        .unwrap();
}

fn let_in(chat: &mut Talk, committer: &mut Handset, package: MlsKeyPackage) {
    let (commit, welcome) = committer.add(&[package]);
    let commit = commit_in(TEAM, commit, Some(welcome));
    chat.from(&ADA, &committer.key.clone(), commit).unwrap();
    committer.merge();
}

fn sealed_team(chat: &mut Talk, registry: &Shared) -> Handset {
    chat.set_room(TEAM, sealable(Posting::Asked), ADA);
    chat.seat(TEAM, &BO, true);
    let mut ada = handset(registry, 1, laptop(1));
    let bos = publish(chat, &handset(registry, 2, laptop(2)), &BO);
    chat.from(&ADA, &ada.key.clone(), seal_group(TEAM)).unwrap();
    ada.found(TEAM);
    let_in(chat, &mut ada, bos);
    ada
}

#[test]
fn a_sealed_conversation_cannot_be_opened_and_goes_on_taking_posts_and_commits() {
    let (mut chat, registry) = dm();
    let mut ada = sealed_team(&mut chat, &registry);
    let retell = Op::Retell {
        kind: KIND.into(),
        id: TEAM.into(),
    };
    let row = |posting, archived| Row {
        access: sealable(posting),
        opener: ADA,
        posters: vec![BO],
        archived,
    };
    let told = |chat: &mut Talk, row| {
        let id = TEAM.into();
        chat.rooms_do(RoomsOp::Open { id, row });
    };

    told(&mut chat, row(Posting::Anyone, false));
    assert_eq!(
        chat.refused(&ROOM_PROGRAM, retell.clone()),
        code::WRONG_STATE
    );
    told(&mut chat, row(Posting::Asked, true));
    chat.ok(&ROOM_PROGRAM, retell.clone());
    told(&mut chat, row(Posting::Anyone, true));
    assert_eq!(
        chat.refused(&ROOM_PROGRAM, retell.clone()),
        code::WRONG_STATE,
        "nor while it is closed, to open with it"
    );
    told(&mut chat, row(Posting::Asked, false));
    chat.ok(&ROOM_PROGRAM, retell);

    say(&mut chat, &mut ada, "before");
    let cys = publish(&mut chat, &handset(&registry, 3, laptop(3)), &CY);
    chat.seat(TEAM, &CY, true);
    let_in(&mut chat, &mut ada, cys);
    say(&mut chat, &mut ada, "after");
    let said = mls_posts(&chat, TEAM, 0).into_iter();
    let said: Vec<String> = said.map(|row| row.message_id).collect();
    assert_eq!(said, ["before", "after"]);
}

#[test]
fn a_sealed_message_is_answered_by_its_id_from_the_prediction_and_listed_once_a_block_carries_it() {
    let (mut chat, registry) = dm();
    let mut ada = sealed_team(&mut chat, &registry);
    say(&mut chat, &mut ada, "first");
    chat.store.predicting();
    say(&mut chat, &mut ada, "second");
    let by_id = |chat: &Talk, id: &str| {
        let message_id = id.into();
        let Reply::Message(row) = chat.ask(Query::MessageById { message_id }) else {
            panic!("MessageById answers a message");
        };
        row.map(|row| row.seq)
    };
    let listed = |chat: &Talk| {
        let rows = timeline(chat).into_iter().map(|row| row.seq);
        let sealed = mls_posts(chat, TEAM, 0).into_iter().map(|row| row.seq);
        (rows.collect::<Vec<_>>(), sealed.collect::<Vec<_>>())
    };
    let newest = |chat: &Talk| {
        let resources = vec![room(TEAM)];
        let Reply::Heads(heads) = chat.ask(Query::Heads { resources }) else {
            panic!("Heads answers heads");
        };
        heads.into_iter().map(|(_, seq)| seq).collect::<Vec<_>>()
    };
    let (first, second) = (seq_of(&chat, "first"), seq_of(&chat, "second"));
    assert_eq!(by_id(&chat, "second"), Some(second));
    assert_eq!(listed(&chat), (vec![first], vec![first]));
    assert_eq!(newest(&chat), [first], "nobody reads up to a place unsure");

    chat.store.carried();
    assert_eq!(listed(&chat), (vec![second, first], vec![first, second]));
    assert_eq!(newest(&chat), [second]);
}

fn timeline(chat: &Talk) -> Vec<crate::MsgRow> {
    let asked = Query::Roots {
        at: at(TEAM, None),
        viewer: vec![],
        page: PageRequest::every(),
    };
    let Reply::Roots(page) = chat.ask(asked) else {
        panic!("Roots answers roots");
    };
    page.items
}

#[test]
fn a_predicted_sealed_reply_moves_neither_the_count_nor_the_newest_reply_of_its_root() {
    let (mut chat, registry) = dm();
    let mut ada = sealed_team(&mut chat, &registry);
    say(&mut chat, &mut ada, "root");
    let root = seq_of(&chat, "root");
    chat.store.predicting();
    let reply = Op::PostMls {
        at: at(TEAM, Some(root)),
        message_id: "reply".into(),
        message: ada.say("reply"),
        in_timeline: false,
    };
    chat.from(&ADA, &ada.key.clone(), reply).unwrap();
    let answers = |chat: &Talk| {
        let message_id = "root".into();
        let Reply::Message(Some(by_id)) = chat.ask(Query::MessageById { message_id }) else {
            panic!("the root is there");
        };
        let asked = Query::Thread {
            resource: room(TEAM),
            root_seq: root,
            viewer: vec![],
            page: PageRequest::every(),
        };
        let Reply::Thread { root, replies } = chat.ask(asked) else {
            panic!("Thread answers a thread");
        };
        let mut rows = timeline(chat);
        rows.extend([by_id, root.expect("the root is there")]);
        let answered = rows
            .iter()
            .map(|row| (row.reply_count, row.last_reply_seq))
            .collect::<Vec<_>>();
        (answered, replies.items.len())
    };
    assert_eq!(answers(&chat), (vec![(0, None); 3], 0));

    chat.store.carried();
    let reply = seq_of(&chat, "reply");
    assert_eq!(answers(&chat), (vec![(1, Some(reply)); 3], 1));
}

#[test]
fn a_predicted_sealed_message_lights_nothing_and_an_older_one_unread_still_does() {
    let (mut chat, registry) = dm();
    let mut ada = sealed_team(&mut chat, &registry);
    say(&mut chat, &mut ada, "first");
    let first = seq_of(&chat, "first");
    chat.store.predicting();
    say(&mut chat, &mut ada, "second");
    let unread_past = |chat: &Talk, seq| {
        let asked = Query::Unread {
            places: vec![(at(TEAM, None), crate::ReadPosition::at(seq))],
        };
        let Reply::Unread(lit) = super::blocked::ask_as(chat, &BO, asked) else {
            panic!("Unread answers one bool a place");
        };
        lit[0]
    };
    assert!(unread_past(&chat, first - 1), "the one a block carries");
    assert!(!unread_past(&chat, first), "no block carries the second");

    chat.store.carried();
    assert!(unread_past(&chat, first));
}

#[test]
fn a_sealed_message_is_not_listed_at_a_place_a_block_gave_to_another() {
    let (mut chat, registry) = dm();
    let mut ada = sealed_team(&mut chat, &registry);
    say(&mut chat, &mut ada, "first");
    let before = chat.store.borrow().state.clone();
    say(&mut chat, &mut ada, "landed");
    let landed_at = seq_of(&chat, "landed");
    let block = std::mem::replace(&mut chat.store.borrow_mut().state, before);
    say(&mut chat, &mut ada, "predicted");
    assert_eq!(seq_of(&chat, "predicted"), landed_at);
    chat.store.borrow_mut().committed_before_the_prediction = Some(block);
    let listed: Vec<String> = timeline(&chat)
        .into_iter()
        .map(|row| row.message_id)
        .collect();
    assert_eq!(listed, ["first"]);
}

#[test]
fn an_unsealed_conversation_opens_and_closes_and_opens_again() {
    let (mut chat, _) = dm();
    chat.open_room(TEAM, Posting::Asked);
    let hello = |id: &str| post(TEAM, id, "hello", None);
    assert_eq!(chat.refused(&CY, hello("kept")), code::UNAUTHORIZED);
    chat.set_posting(TEAM, Posting::Anyone);
    chat.ok(&CY, hello("open"));
    chat.set_posting(TEAM, Posting::Asked);
    assert_eq!(chat.refused(&CY, hello("kept again")), code::UNAUTHORIZED);
    chat.set_posting(TEAM, Posting::Anyone);
    chat.ok(&CY, hello("open again"));
}

#[test]
fn while_it_is_closed_only_its_program_says_whom_a_sealed_conversation_follows() {
    let (mut chat, registry) = dm();
    let mut ada = sealed_team(&mut chat, &registry);
    let _cys = publish(&mut chat, &handset(&registry, 3, laptop(3)), &CY);
    chat.archive(TEAM, true);
    for (who, account, following) in [(&CY, 3, true), (&BO, 2, false)] {
        let follow = Op::Follow {
            resource: room(TEAM),
            account,
            following,
        };
        assert_eq!(chat.refused(who, follow), code::UNAUTHORIZED);
    }
    chat.archive(TEAM, false);
    let update = ada.update();
    chat.from(&ADA, &ada.key.clone(), commit_in(TEAM, update, None))
        .unwrap();
    ada.merge();
    say(&mut chat, &mut ada, "still here");
}

#[test]
fn who_followed_it_while_it_was_open_and_is_no_member_is_no_reader_once_it_is_sealed() {
    let (mut chat, registry) = dm();
    let members = rooms::members_tags();
    chat.ok(&ROOM_PROGRAM, Op::RegisterMembers { members });
    chat.open_room(TEAM, Posting::Anyone);
    chat.seat(TEAM, &BO, true);
    let follow = Op::Follow {
        resource: room(TEAM),
        account: 3,
        following: true,
    };
    chat.ok(&CY, follow);
    let _cys = publish(&mut chat, &handset(&registry, 3, laptop(3)), &CY);
    chat.set_posting(TEAM, Posting::Asked);

    let mut ada = handset(&registry, 1, laptop(1));
    let bos = publish(&mut chat, &handset(&registry, 2, laptop(2)), &BO);
    chat.from(&ADA, &ada.key.clone(), seal_group(TEAM)).unwrap();
    ada.found(TEAM);
    assert_eq!(group(&chat, TEAM).unwrap().seated, [2]);
    let_in(&mut chat, &mut ada, bos);
    say(&mut chat, &mut ada, "members alone");
}

#[test]
fn a_key_package_carries_its_devices_chat_key_and_its_account_and_one_time_ones_go_first() {
    let (mut chat, registry) = dm();
    let bo = handset(&registry, 2, laptop(2));
    let other = handset(&registry, 2, phone(2));
    let publish_op = |package: Vec<u8>| Op::PublishKeyPackages {
        program: ROOMS.into(),
        key_packages: vec![package],
        last_resort: None,
    };
    let others = bytes(&other.key_package());
    assert_eq!(
        refusal(chat.from(&BO, &bo.key.clone(), publish_op(others))),
        code::INVALID_INPUT,
        "its leaf key is another device's"
    );
    let mut posing = handset(&registry, 2, tablet(2));
    posing.credential.credential = BasicCredential::new(crate::credential(b"net", 1)).into();
    let named_ada = bytes(&posing.key_package());
    assert_eq!(
        refusal(chat.from(&BO, &posing.key.clone(), publish_op(named_ada))),
        code::INVALID_INPUT,
        "its credential names another account"
    );
    assert_eq!(
        refusal(chat.from(&BO, &bo.key.clone(), publish_op(b"garbage".to_vec()))),
        code::INVALID_INPUT
    );
    let unlisted = handset(&registry, 1, phone(1));
    registry.borrow_mut().remove(&unlisted.key);
    let package = bytes(&unlisted.key_package());
    assert_eq!(
        refusal(chat.from(&ADA, &unlisted.key.clone(), publish_op(package))),
        code::UNAUTHORIZED,
        "a device with no chat entry in identity publishes nothing"
    );

    let one_time = bytes(&bo.key_package());
    let last = bytes(&bo.key_package());
    let both = Op::PublishKeyPackages {
        program: ROOMS.into(),
        key_packages: vec![one_time.clone()],
        last_resort: Some(last.clone()),
    };
    chat.from(&BO, &bo.key.clone(), both).unwrap();
    assert_eq!(usable(&chat, &bo.key), Some(one_time));
}

#[test]
fn a_room_sealed_before_mls_keeps_its_history_readable_and_takes_a_group() {
    let (mut chat, registry) = dm();
    chat.ok(&ADA, post(ROOM, "old", "before", None));
    let seq = seq_of(&chat, "old");
    {
        let ctx = chat.next(&ADA);
        crate::state::ROOM_EPOCHS.put(&ctx, &super::key(ROOM), &3);
        let body = crate::state::Body {
            epoch: 3,
            nonce: [7; 24],
            ct: b"opaque".to_vec(),
        };
        crate::state::SEALED_BODIES.put(&ctx, &(super::key(ROOM), seq), &body);
    }
    let asked = Query::Sealed {
        resource: room(ROOM),
        seqs: vec![seq],
    };
    let Reply::Sealed(old) = chat.ask(asked) else {
        panic!("Sealed answers Sealed");
    };
    assert_eq!((old[0].epoch, old[0].ct.clone()), (3, b"opaque".to_vec()));

    let mut ada = handset(&registry, 1, laptop(1));
    let key = ada.key.clone();
    ada.found(ROOM);
    let early = ada.say("new");
    assert_eq!(
        refusal(chat.from(&ADA, &key, post_mls(ROOM, "new", early))),
        code::WRONG_STATE,
        "a room sealed before MLS awaits its group"
    );
    assert_eq!(
        chat.refused(&ADA, post(ROOM, "plain", "in the clear", None)),
        code::WRONG_STATE
    );
    chat.from(&ADA, &key, seal_group(ROOM)).unwrap();
    assert_eq!(group(&chat, ROOM).unwrap().seated, [2]);
}

#[test]
fn nothing_is_swept_and_only_a_commit_takes_a_gone_device_out() {
    let (mut chat, registry) = dm();
    let (_ada, bo) = joined(&mut chat, &registry);
    registry.borrow_mut().remove(&bo.key);
    assert_eq!(swept(&chat), (0, 0));
    chat.ok(&CY, Op::Sweep { limit: 10 });
    assert_eq!(swept(&chat), (0, 0));
    assert!(group(&chat, ROOM).unwrap().behind);
}

#[test]
fn only_a_persons_device_holds_key_packages_and_only_a_leaf_posts() {
    let (mut chat, registry) = dm();
    let (mut ada, _bo) = joined(&mut chat, &registry);
    let node = handset(&registry, 2, phone(2));
    if let Some(device) = registry.borrow_mut().devices.get_mut(&node.key) {
        device.kind = ::identity::DeviceKind::Node;
    }
    let packages = Op::PublishKeyPackages {
        program: ROOMS.into(),
        key_packages: vec![bytes(&node.key_package())],
        last_resort: None,
    };
    assert_eq!(
        refusal(chat.from(&BO, &node.key, packages)),
        code::UNAUTHORIZED
    );
    assert_eq!(usable(&chat, &node.key), None);

    let unleaved = handset(&registry, 1, phone(1));
    let said = ada.say("from a key the group never added");
    let posted = chat.from(&ADA, &unleaved.key, post_mls(ROOM, "m1", said));
    assert_eq!(refusal(posted), code::UNAUTHORIZED);
}

#[test]
fn a_device_that_replaces_its_chat_entry_is_removed_and_added_again_in_one_commit() {
    let (mut chat, registry) = dm();
    let (mut ada, old) = joined(&mut chat, &registry);
    publish(&mut chat, &old, &BO);
    let mut bo = handset(&registry, 2, old.key.clone());
    registry.borrow_mut().removed.push(::identity::Removed {
        seq: 1,
        key: bo.key.clone(),
        account: 2,
        program: Some(ROOMS.into()),
    });
    let fresh = publish(&mut chat, &bo, &BO);
    assert_eq!(
        usable(&chat, &bo.key),
        Some(bytes(&fresh)),
        "none under the old key"
    );
    assert!(group(&chat, ROOM).unwrap().behind);

    let (commit, welcome) = ada.replace(&[1], vec![fresh]);
    chat.from(
        &ADA,
        &ada.key.clone(),
        commit_in(ROOM, commit, Some(welcome)),
    )
    .unwrap();
    ada.merge();
    let regrouped = group(&chat, ROOM).unwrap();
    assert_eq!((regrouped.epoch, regrouped.behind), (2, false));
    assert_eq!(accounts_of(&regrouped), [Some(1), Some(2)]);

    bo.join(&welcome_of(&chat, ROOM, 1).unwrap());
    let said = ada.say("again");
    chat.from(&ADA, &ada.key.clone(), post_mls(ROOM, "m1", said.clone()))
        .unwrap();
    assert_eq!(bo.hear(&said).unwrap(), Some(b"again".to_vec()));
}

#[test]
fn a_device_that_cannot_join_asks_to_rejoin_and_is_removed_and_added_again_in_one_commit() {
    let (mut chat, registry) = dm();
    let (mut ada, mut bo) = joined(&mut chat, &registry);
    let stranger = handset(&registry, 1, phone(1));
    let asked = Op::Rejoin {
        resource: room(ROOM),
    };
    assert_eq!(
        refusal(chat.from(&ADA, &stranger.key, asked.clone())),
        code::UNAUTHORIZED
    );
    chat.from(&BO, &bo.key.clone(), asked).unwrap();
    let marked = group(&chat, ROOM).unwrap();
    assert!(marked.behind);
    assert!(marked.leaves[1].as_ref().unwrap().rejoining);

    let keeps_the_leaf = ada.update();
    assert_eq!(
        refusal(chat.from(
            &ADA,
            &ada.key.clone(),
            commit_in(ROOM, keeps_the_leaf, None)
        )),
        code::WRONG_STATE
    );
    ada.clear();
    let again = publish(&mut chat, &bo, &BO);
    let (commit, welcome) = ada.replace(&[1], vec![again]);
    chat.from(
        &ADA,
        &ada.key.clone(),
        commit_in(ROOM, commit, Some(welcome)),
    )
    .unwrap();
    ada.merge();
    let regrouped = group(&chat, ROOM).unwrap();
    assert_eq!((regrouped.epoch, regrouped.behind), (2, false));
    assert!(!regrouped.leaves[1].as_ref().unwrap().rejoining);

    let mut left = bo.group.take().unwrap();
    left.delete(bo.provider.storage()).unwrap();
    bo.join(&welcome_of(&chat, ROOM, 1).unwrap());
    let said = ada.say("back in");
    chat.from(&ADA, &ada.key.clone(), post_mls(ROOM, "m1", said.clone()))
        .unwrap();
    assert_eq!(bo.hear(&said).unwrap(), Some(b"back in".to_vec()));
}

#[test]
fn a_handed_key_package_is_taken_only_under_its_programs_entry() {
    let (mut chat, registry) = dm();
    let ada = handset(&registry, 1, phone(1));
    let package = bytes(&ada.key_package());
    let adopt = |chat: &mut Talk, program: &str, device: Vec<u8>| {
        let ctx = chat.next(&ROOM_PROGRAM);
        let program = ::program::ProgramId::from(program);
        let bytes = package.clone();
        chat.store
            .attempt(|| {
                mls_groups::adopt_key_package::<mls_groups::Asked>(
                    &ctx,
                    &program,
                    device,
                    bytes,
                    false,
                    crate::sealed::PEOPLE,
                )
            })
            .unwrap()
    };
    assert!(!adopt(&mut chat, "elsewhere", phone(1)));
    assert!(!adopt(&mut chat, ROOMS, phone(2)));
    assert_eq!(usable(&chat, &phone(1)), None);
    assert!(adopt(&mut chat, ROOMS, phone(1)));
    assert_eq!(usable(&chat, &phone(1)), Some(package));
}

fn account_handset(registry: &Shared, account: u64) -> Handset {
    handset(
        registry,
        account,
        mls_groups::account_device(ROOMS, account),
    )
}

fn signature_key(handset: &Handset) -> [u8; 32] {
    handset.signer.public().try_into().unwrap()
}

fn found_in_identity(
    registry: &Shared,
    account: u64,
    epoch: u64,
    key: [u8; 32],
    devices: &[Vec<u8>],
) {
    let group = mls_groups::testing::DeviceGroup {
        generation: 3,
        epoch,
        behind: false,
        mls_signature_key: Some(key),
        devices: devices.to_vec(),
    };
    let at = (ROOMS.into(), account);
    registry.borrow_mut().groups.insert(at, group);
}

fn kept_before_identity(
    chat: &mut Talk,
    account: u64,
    device: Vec<u8>,
    key: [u8; 32],
    package: Vec<u8>,
) {
    let devices = format!("devices/{ROOMS}/{account}/0");
    let leaf = crate::Leaf {
        device: device.clone(),
        account,
        mls_signature_key: [0; 32],
        added: 0,
        rejoining: false,
    };
    let group = crate::Group {
        group_id: vec![1],
        epoch: 1,
        leaves: vec![Some(leaf)],
        behind: false,
        seated: Vec::new(),
    };
    let row = crate::AccountKey {
        devices: devices.clone(),
        epoch: 1,
        mls_signature_key: key,
        sealed: vec![9; 88],
        uploads: 0,
        retired: false,
    };
    chat.height += 1;
    let ctx = (chat.store).exec(chat.env(Origin::Signed(device), None));
    let base = format!("devices/{ROOMS}/{account}");
    crate::state::DEVICE_GENERATIONS.put(&ctx, &base, &0);
    mls_groups::GROUPS.put(&ctx, &devices, &group);
    crate::state::ACCOUNT_KEYS.put(&ctx, &(ROOMS.to_owned(), account), &row);
    let held = mls_groups::account_device(ROOMS, account);
    let kept = mls_groups::adopt_key_package::<crate::legacy::Legacy>(
        &ctx,
        &ROOMS.to_owned(),
        held,
        package,
        true,
        crate::sealed::PEOPLE,
    );
    assert_eq!(kept.map_err(|refused| refused.code), Ok(true));
}

fn as_account(message_id: &str, message: Vec<u8>, generation: u8) -> Op {
    Op::PostAccountMls {
        at: at(ROOM, None),
        message_id: message_id.into(),
        message,
        in_timeline: false,
        generation_id: vec![generation; 32],
    }
}

fn archive(epoch: u64, generation: u64, devices_epoch: u64, sealed: Vec<u8>) -> Op {
    Op::Archive {
        resource: room(ROOM),
        epoch,
        generation,
        devices_epoch,
        sealed,
    }
}

fn pool(chat: &Talk, account: u64) -> Option<crate::AccountPool> {
    let asked = Query::AccountPool {
        program: ROOMS.into(),
        account,
    };
    let Reply::AccountPool(pool) = chat.ask(asked) else {
        panic!("AccountPool answers AccountPool");
    };
    pool
}

fn leaf_keys(chat: &Talk, accounts: Vec<u64>) -> Vec<Option<[u8; 32]>> {
    let asked = Query::LeafKeys {
        program: ROOMS.into(),
        accounts,
    };
    let Reply::LeafKeys(keys) = chat.ask(asked) else {
        panic!("LeafKeys answers LeafKeys");
    };
    keys
}

fn room_with_account_leaf(
    chat: &mut Talk,
    registry: &Shared,
    account: &mut Handset,
    package: MlsKeyPackage,
) -> Handset {
    let mut bo = handset(registry, 2, laptop(2));
    let bo_key = bo.key.clone();
    chat.from(&BO, &bo_key, seal_group(ROOM)).unwrap();
    bo.found(ROOM);
    let (commit, welcome) = bo.add(&[package]);
    chat.from(&BO, &bo_key, commit_in(ROOM, commit, Some(welcome)))
        .unwrap();
    bo.merge();
    let leaves = group(chat, ROOM).unwrap().leaves;
    let account_leaf = leaves[1].as_ref().map(|leaf| leaf.device.clone());
    assert_eq!(account_leaf, Some(account.key.clone()));
    account.join(&welcome_of(chat, ROOM, 0).unwrap());
    bo
}

#[test]
fn an_account_yet_to_found_its_group_in_identity_stands_on_the_rows_kept_here_until_a_key_departs()
{
    let (mut chat, registry) = dm();
    let mut account = account_handset(&registry, 1);
    let package = account.key_package();
    let key = signature_key(&account);
    kept_before_identity(&mut chat, 1, laptop(1), key, bytes(&package));
    assert_eq!(usable(&chat, &account.key), Some(bytes(&package)));
    let asked = Query::DeviceGroup {
        program: ROOMS.into(),
        account: 1,
    };
    let Reply::DeviceGroup(kept) = chat.ask(asked) else {
        panic!("DeviceGroup answers DeviceGroup");
    };
    assert_eq!(
        kept.map(|(generation, group)| (generation, group.epoch)),
        Some((0, 1)),
        "a device that moves the account still reads what was kept"
    );
    let mut bo = room_with_account_leaf(&mut chat, &registry, &mut account, package.clone());
    let bo_key = bo.key.clone();

    let hello = account.say("on the rows kept here");
    assert_eq!(
        refusal(chat.from(&ADA, &phone(1), as_account("outside", hello.clone(), 1))),
        code::UNAUTHORIZED,
        "a device outside the kept device group does not act for the account leaf"
    );
    chat.from(&ADA, &laptop(1), as_account("inside", hello.clone(), 1))
        .unwrap();
    assert_eq!(bo.hear(&hello), Ok(Some(b"on the rows kept here".to_vec())));
    assert_eq!(
        leaf_keys(&chat, vec![1, 2]),
        vec![Some(key), None],
        "the kept key stands for the account that has not moved, and none for one with no leaf key"
    );

    let identitys_now = [
        Op::SealDevices {
            program: ROOMS.into(),
            generation: 1,
        },
        Op::CommitDevices {
            program: ROOMS.into(),
            commit: vec![1],
            welcome: None,
            chain: vec![7; 48],
        },
        Op::AccountKey {
            program: ROOMS.into(),
            generation: 0,
            epoch: 1,
            mls_signature_key: key,
            sealed: vec![9; 88],
        },
        Op::PublishAccountKeyPackages {
            program: ROOMS.into(),
            key_packages: vec![bytes(&package)],
            last_resort: None,
            upload: vec![5; 40],
        },
    ];
    for op in identitys_now {
        assert_eq!(
            refusal(chat.from(&ADA, &laptop(1), op)),
            code::WRONG_STATE,
            "a device group and its account key are founded and kept in identity"
        );
    }

    let adas_phone = handset(&registry, 1, phone(1));
    registry.borrow_mut().remove(&adas_phone.key);
    assert!(
        group(&chat, ROOM).unwrap().behind,
        "a key of an account in the room left, in the block it left"
    );
    let after = account.say("after a key left");
    assert_eq!(
        refusal(chat.from(&ADA, &laptop(1), as_account("after", after, 2))),
        code::WRONG_STATE,
        "commit first"
    );
    assert_eq!(
        usable(&chat, &account.key),
        None,
        "the kept account key stands no more once a key of its account departed"
    );
    assert_eq!(leaf_keys(&chat, vec![1, 2]), vec![None, None]);
    let keeps_the_leaf = bo.update();
    assert_eq!(
        refusal(chat.from(&BO, &bo_key, commit_in(ROOM, keeps_the_leaf, None))),
        code::WRONG_STATE,
        "the leaf under the kept account key is removed"
    );
    bo.clear();
    let removal = bo.remove(&[1]);
    chat.from(&BO, &bo_key, commit_in(ROOM, removal, None))
        .unwrap();
    let left = group(&chat, ROOM).unwrap();
    assert_eq!((left.epoch, left.behind), (2, false));

    index_seats(&mut chat);
    let kept = |chat: &Talk| {
        let at = (ROOMS.to_owned(), 1);
        crate::state::ACCOUNT_KEYS.get(&chat.reads(), &at).unwrap()
    };
    assert!(kept(&chat).is_some(), "identity holds no key for it yet");
    bo.merge();
    let next = account_handset(&registry, 1);
    found_in_identity(&registry, 1, 5, signature_key(&next), &[laptop(1)]);
    let moved = next.key_package();
    let publish = Op::PublishAccountKeyPackages {
        program: ROOMS.into(),
        key_packages: vec![bytes(&moved)],
        last_resort: None,
        upload: vec![5; 40],
    };
    chat.from(&ADA, &laptop(1), publish).unwrap();
    let (commit, welcome) = bo.add(&[moved]);
    chat.from(&BO, &bo_key, commit_in(ROOM, commit, Some(welcome)))
        .unwrap();
    assert_eq!(
        kept(&chat),
        None,
        "the kept key goes once identity's stands, by a commit that only seats the account"
    );
}

#[test]
fn an_account_leaf_stands_on_identitys_key_and_each_device_of_its_group_there_acts_for_it() {
    let (mut chat, registry) = dm();
    let mut account = account_handset(&registry, 1);
    let adas_phone = handset(&registry, 1, phone(1));
    let key = signature_key(&account);
    let package = account.key_package();
    let publish_account = |upload: Vec<u8>| Op::PublishAccountKeyPackages {
        program: ROOMS.into(),
        key_packages: vec![bytes(&package)],
        last_resort: None,
        upload,
    };
    assert_eq!(
        refusal(chat.from(&ADA, &laptop(1), publish_account(vec![5; 40]))),
        code::WRONG_STATE,
        "the account has no device group in identity yet"
    );
    found_in_identity(&registry, 1, 5, key, &[laptop(1), phone(1)]);
    assert_eq!(
        refusal(chat.from(&ADA, &laptop(1), publish_account(vec![]))),
        code::INVALID_INPUT,
        "account packages carry their upload for the other devices"
    );
    assert_eq!(
        refusal(chat.from(&ADA, &tablet(1), publish_account(vec![5; 40]))),
        code::UNAUTHORIZED,
        "only a device of the device group publishes the account leaf's packages"
    );
    chat.from(&ADA, &laptop(1), publish_account(vec![5; 40]))
        .unwrap();
    assert_eq!(usable(&chat, &account.key), Some(bytes(&package)));
    let tagged = crate::AccountPool {
        generation: 3,
        epoch: 5,
        uploads: 1,
    };
    assert_eq!(pool(&chat, 1), Some(tagged));

    let mut bo = room_with_account_leaf(&mut chat, &registry, &mut account, package);
    let hello = account.say("from the account leaf");
    assert_eq!(
        refusal(chat.from(&ADA, &tablet(1), as_account("outside", hello.clone(), 1))),
        code::UNAUTHORIZED,
        "a device outside the device group does not act for the account leaf"
    );
    assert_eq!(
        refusal(chat.from(&ADA, &adas_phone.key, post_mls(ROOM, "own", hello.clone()))),
        code::UNAUTHORIZED,
        "a device that holds no leaf of its own posts as the account leaf"
    );
    chat.from(
        &ADA,
        &adas_phone.key,
        as_account("inside", hello.clone(), 1),
    )
    .unwrap();
    assert_eq!(
        refusal(chat.from(&ADA, &laptop(1), as_account("twice", hello, 1))),
        code::WRONG_STATE,
        "one post a generation id an epoch"
    );
    let seq = seq_of(&chat, "inside");
    let posts = mls_posts(&chat, ROOM, seq - 1);
    assert_eq!(
        bo.hear(&posts[0].message),
        Ok(Some(b"from the account leaf".to_vec()))
    );

    assert_eq!(
        refusal(chat.from(&ADA, &tablet(1), archive(1, 3, 5, vec![1]))),
        code::UNAUTHORIZED,
        "an archive row comes from a device of the account's device group"
    );
    assert_eq!(
        refusal(chat.from(&ADA, &laptop(1), archive(2, 3, 5, vec![1]))),
        code::INVALID_INPUT,
        "the room is at epoch 1"
    );
    assert_eq!(
        refusal(chat.from(&ADA, &laptop(1), archive(1, 0, 5, vec![1]))),
        code::WRONG_STATE,
        "rows go under the device group's generation in identity"
    );
    assert_eq!(
        refusal(chat.from(&ADA, &laptop(1), archive(1, 3, 6, vec![1]))),
        code::INVALID_INPUT,
        "the device group is at epoch 5"
    );
    chat.from(&ADA, &laptop(1), archive(1, 3, 5, vec![1]))
        .unwrap();
    chat.from(&ADA, &adas_phone.key, archive(1, 3, 4, vec![2]))
        .unwrap();
    let asked = Query::Archived {
        resource: room(ROOM),
        account: 1,
        from: 0,
        limit: 10,
    };
    let Reply::Archived(rows) = chat.ask(asked) else {
        panic!("Archived answers Archived");
    };
    assert_eq!(
        rows,
        [crate::ArchiveRow {
            epoch: 1,
            generation: 3,
            devices_epoch: 5,
            sealed: vec![1],
        }],
        "the first row for an epoch stays"
    );

    let rejoin = Op::Rejoin {
        resource: room(ROOM),
    };
    assert_eq!(
        refusal(chat.from(&ADA, &adas_phone.key, rejoin)),
        code::UNAUTHORIZED,
        "a leaf an account holds takes no rejoin: one device's trouble is not its account's"
    );
    assert!(!group(&chat, ROOM).unwrap().behind);

    let next = account_handset(&registry, 1);
    let at = (ROOMS.into(), 1);
    registry
        .borrow_mut()
        .groups
        .get_mut(&at)
        .unwrap()
        .mls_signature_key = Some(signature_key(&next));
    assert!(
        group(&chat, ROOM).unwrap().behind,
        "identity keeps another account key than the leaf's"
    );
    let late = account.say("under the replaced key");
    assert_eq!(
        refusal(chat.from(&ADA, &laptop(1), as_account("late", late, 2))),
        code::WRONG_STATE,
        "commit first"
    );
}

#[test]
fn a_new_batch_of_account_packages_replaces_the_one_offered_and_names_its_device_groups_epoch() {
    let (mut chat, registry) = dm();
    let account = account_handset(&registry, 1);
    found_in_identity(&registry, 1, 5, signature_key(&account), &[laptop(1)]);
    let batch = |package: &MlsKeyPackage, upload: u8| Op::PublishAccountKeyPackages {
        program: ROOMS.into(),
        key_packages: vec![bytes(package)],
        last_resort: None,
        upload: vec![upload; 40],
    };
    let first = account.key_package();
    chat.from(&ADA, &laptop(1), batch(&first, 5)).unwrap();
    assert_eq!(usable(&chat, &account.key), Some(bytes(&first)));

    let at = (ROOMS.into(), 1);
    registry.borrow_mut().groups.get_mut(&at).unwrap().epoch = 6;
    let second = account.key_package();
    chat.from(&ADA, &laptop(1), batch(&second, 6)).unwrap();
    assert_eq!(
        usable(&chat, &account.key),
        Some(bytes(&second)),
        "the batch made under the earlier epoch is offered no more"
    );
    let tagged = crate::AccountPool {
        generation: 3,
        epoch: 6,
        uploads: 2,
    };
    assert_eq!(pool(&chat, 1), Some(tagged));
    let asked = Query::PoolUploads {
        program: ROOMS.into(),
        account: 1,
        from: 0,
        limit: 10,
    };
    let Reply::PoolUploads(uploads) = chat.ask(asked) else {
        panic!("PoolUploads answers PoolUploads");
    };
    let made_under: Vec<(u64, u64, u64, Vec<u8>)> = uploads
        .into_iter()
        .map(|(n, upload)| (n, upload.generation, upload.epoch, upload.sealed))
        .collect();
    assert_eq!(made_under, [(0, 3, 5, vec![5; 40]), (1, 3, 6, vec![6; 40])]);
}

fn old_seats(chat: &Talk, who: &Principal) -> Vec<crate::AccountSeat> {
    let asked = Query::OldSeats {
        program: ROOMS.into(),
        after: None,
        limit: 10,
    };
    let ctx = chat.store.query(chat.env(signer(who), Some(who.clone())));
    let Reply::OldSeats { seats, next } = crate::Conversations::query(&ctx, asked).unwrap() else {
        panic!("OldSeats answers OldSeats");
    };
    assert_eq!(next, None);
    seats
}

fn index_seats(chat: &mut Talk) {
    let index = Op::IndexSeats { limit: 1 };
    let done = |chat: &Talk| {
        crate::seats::INDEXING.get(&chat.reads()).unwrap() == Some(crate::seats::Indexing::Done)
    };
    while !done(chat) {
        chat.from(&CY, &laptop(3), index.clone()).unwrap();
    }
}

#[test]
fn an_accounts_seats_on_an_earlier_key_are_answered_to_it_alone_until_a_commit_moves_each() {
    let (mut chat, registry) = dm();
    let mut account = account_handset(&registry, 1);
    let package = account.key_package();
    let old = signature_key(&account);
    kept_before_identity(&mut chat, 1, laptop(1), old, bytes(&package));
    let mut bo = room_with_account_leaf(&mut chat, &registry, &mut account, package);
    let ctx = (chat.store).exec(chat.env(Origin::Root, Some(Principal::Root)));
    for seat in crate::seats::SEATS.all(&ctx).unwrap() {
        crate::seats::SEATS.remove(&ctx, &seat);
    }
    index_seats(&mut chat);

    let next = account_handset(&registry, 1);
    found_in_identity(&registry, 1, 5, signature_key(&next), &[laptop(1)]);
    let left = crate::AccountSeat {
        resource: room(ROOM),
        mls_signature_key: old,
    };
    assert_eq!(old_seats(&chat, &ADA), [left]);
    assert_eq!(old_seats(&chat, &BO), [], "an account is answered its own");

    let moved = next.key_package();
    let publish = Op::PublishAccountKeyPackages {
        program: ROOMS.into(),
        key_packages: vec![bytes(&moved)],
        last_resort: None,
        upload: vec![5; 40],
    };
    chat.from(&ADA, &laptop(1), publish).unwrap();
    let (commit, welcome) = bo.replace(&[1], vec![moved]);
    let key = bo.key.clone();
    chat.from(&BO, &key, commit_in(ROOM, commit, Some(welcome)))
        .unwrap();
    assert_eq!(old_seats(&chat, &ADA), []);
    let at = (ROOMS.to_owned(), 1);
    assert_eq!(
        crate::state::ACCOUNT_KEYS.get(&chat.reads(), &at).unwrap(),
        None,
        "the key kept before identity goes with the last seat on it"
    );
}

#[test]
fn no_device_enters_a_group_from_outside_it() {
    let (mut chat, registry) = dm();
    joined(&mut chat, &registry);
    let enter = Op::Enter {
        resource: room(ROOM),
        commit: vec![1],
    };
    assert_eq!(
        refusal(chat.from(&ADA, &tablet(1), enter)),
        code::WRONG_STATE
    );
    let door = Query::Door {
        resource: room(ROOM),
    };
    assert!(matches!(chat.ask(door), Reply::Welcome(None)));
}

fn restart(generation: u64) -> Op {
    Op::RestartGroup {
        resource: room(ROOM),
        generation,
    }
}

fn group_of(chat: &Talk, generation: u64) -> Option<crate::Group> {
    let asked = Query::GroupAt {
        resource: room(ROOM),
        generation,
    };
    let Reply::Group(group) = chat.ask(asked) else {
        panic!("GroupAt answers Group");
    };
    group
}

fn commits_of(chat: &Talk, generation: u64) -> Vec<(u64, Vec<u8>)> {
    let asked = Query::CommitsAt {
        resource: room(ROOM),
        generation,
        from: 0,
        limit: 10,
    };
    let Reply::Commits(commits) = chat.ask(asked) else {
        panic!("CommitsAt answers Commits");
    };
    commits
}

fn restarted(chat: &mut Talk, registry: &Shared) -> (Handset, Handset) {
    let place = crate::place_at(ROOM, 1);
    let mut ada = handset(registry, 1, phone(1));
    let mut bo = handset(registry, 2, phone(2));
    let bos = publish(chat, &bo, &BO);
    let key = ada.key.clone();
    chat.from(&ADA, &key, restart(1)).unwrap();
    ada.found(&place);
    let (commit, welcome) = ada.add(&[bos]);
    chat.from(&ADA, &key, commit_in(ROOM, commit, Some(welcome)))
        .unwrap();
    ada.merge();
    bo.join(&welcome_of(chat, ROOM, 0).unwrap());
    (ada, bo)
}

#[test]
fn a_room_whose_people_lost_every_device_starts_again_and_is_read() {
    let (mut chat, registry) = dm();
    let (mut ada, _) = joined(&mut chat, &registry);
    let before = ada.say("before");
    chat.from(&ADA, &ada.key.clone(), post_mls(ROOM, "m1", before.clone()))
        .unwrap();
    let ended = group(&chat, ROOM).unwrap();
    let ended_commits = commits_of(&chat, 0);
    registry.borrow_mut().remove(&laptop(1));
    registry.borrow_mut().remove(&laptop(2));

    let (mut ada, mut bo) = restarted(&mut chat, &registry);
    let now = group(&chat, ROOM).unwrap();
    assert_eq!(
        (now.epoch, now.behind, accounts_of(&now)),
        (1, false, vec![Some(1), Some(2)])
    );
    assert_eq!(crate::generation_of(&now.group_id), 1);
    let after = ada.say("after");
    chat.from(&ADA, &ada.key.clone(), post_mls(ROOM, "m2", after))
        .unwrap();
    let posts = mls_posts(&chat, ROOM, 0);
    let [first, second] = posts.as_slice() else {
        panic!("both posts are listed: {posts:?}");
    };
    assert_eq!(first.message, before);
    assert_eq!(bo.hear(&second.message), Ok(Some(b"after".to_vec())));

    let kept = group_of(&chat, 0).unwrap();
    assert_eq!((kept.group_id, kept.epoch), (ended.group_id, ended.epoch));
    assert_eq!(commits_of(&chat, 0), ended_commits);
    assert_ne!(commits_of(&chat, 1), ended_commits);
    assert_eq!(group_of(&chat, 1), Some(now));
    assert_eq!(group_of(&chat, 2), None);

    let restarts = Query::Restarts {
        resource: room(ROOM),
        from: 1,
        limit: 10,
    };
    let Reply::Restarts(restarts) = chat.ask(restarts) else {
        panic!("Restarts answers Restarts");
    };
    let begun = crate::Restart {
        generation: 1,
        newest: first.seq,
    };
    assert_eq!(restarts, vec![begun.into()]);
}

#[test]
fn of_two_devices_that_start_a_room_again_one_does_and_only_a_reader_may() {
    let (mut chat, registry) = dm();
    joined(&mut chat, &registry);
    let mine = handset(&registry, 1, phone(1));
    let theirs = handset(&registry, 2, phone(2));
    let cy = handset(&registry, 3, laptop(3));
    let outside = chat.from(&Principal::Account(3), &cy.key, restart(1));
    assert_eq!(refusal(outside), code::UNAUTHORIZED);
    chat.from(&ADA, &mine.key, restart(1)).unwrap();
    let late = chat.from(&BO, &theirs.key, restart(1));
    assert_eq!(refusal(late), code::WRONG_STATE);
    assert_eq!(accounts_of(&group(&chat, ROOM).unwrap()), vec![Some(1)]);
}

#[test]
fn a_post_of_the_group_that_ended_is_refused_and_its_archive_is_kept_under_it() {
    let (mut chat, registry) = dm();
    let (mut ada, _) = joined(&mut chat, &registry);
    let late = ada.say("late");
    let key = signature_key(&ada);
    found_in_identity(&registry, 1, 1, key, &[laptop(1), phone(1)]);
    restarted(&mut chat, &registry);
    let posted = chat.from(&ADA, &ada.key.clone(), post_mls(ROOM, "m1", late));
    assert_eq!(refusal(posted), code::UNAUTHORIZED);

    let archive_at = |room: u64, sealed: Vec<u8>| Op::ArchiveAt {
        resource: super::room(ROOM),
        room,
        epoch: 1,
        generation: 3,
        devices_epoch: 1,
        sealed,
    };
    chat.from(&ADA, &laptop(1), archive_at(0, vec![1])).unwrap();
    chat.from(&ADA, &phone(1), archive(1, 3, 1, vec![2]))
        .unwrap();
    let rows = |room: u64| {
        let asked = Query::ArchivedAt {
            resource: super::room(ROOM),
            room,
            account: 1,
            from: 0,
            limit: 10,
        };
        let Reply::Archived(rows) = chat.ask(asked) else {
            panic!("ArchivedAt answers Archived");
        };
        rows.into_iter().map(|row| row.sealed).collect::<Vec<_>>()
    };
    assert_eq!((rows(0), rows(1)), (vec![vec![1]], vec![vec![2]]));
    let unstarted = chat.from(&ADA, &phone(1), archive_at(2, vec![3]));
    assert_eq!(refusal(unstarted), code::WRONG_STATE);
}
