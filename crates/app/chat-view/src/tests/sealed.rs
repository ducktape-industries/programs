//! Sealed rooms on MLS (J-997) over the rig's real chat and identity: this device publishes its chat
//! entry at a press, a DM between two people seals once both are published, each post goes as an
//! MLS message the other person's device opens, and a device that came or went is committed in or out
//! as soon as a device already in the room reads it.
use super::*;
use crate::member::Said;
use mls_member::{Heard, Member};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use view::methods::{
    ChainStatus, KeySign, NodeStatus, Signing, StoreSecretGet, StoreSecretSet, Submitted,
};
use view::rig::Network;

const NET: &[u8] = b"net";

struct Phone {
    account: u64,
    member: Member,
}

fn talk_query(net: &Network, query: conversations::Query) -> conversations::Reply {
    net.query(conversations::PROGRAM, &query).unwrap()
}

fn sealed_id(chain: &[u8], room: &str) -> Vec<u8> {
    <crate::member::Rooms as mls_view::Program>::group_id(chain, room)
}

fn group_of(net: &Network, room: &str) -> Option<conversations::Group> {
    let asked = conversations::Query::Group {
        resource: ::chat::room(room),
    };
    let conversations::Reply::Group(group) = talk_query(net, asked) else {
        panic!("Group answers Group");
    };
    group
}

fn phone(net: &Network, account: u64) -> Phone {
    let member = Member::new(NET, account, sealed_id).unwrap();
    let agreement_key = [account as u8; 32];
    let mls_signature_key = member.signature_key();
    let key = net.key_of(account);
    let message =
        identity::device_entry_message(NET, account, &key, &agreement_key, &mls_signature_key);
    let signing = Signing {
        purpose: identity::DEVICE_ENTRY_PURPOSE.into(),
        message,
    };
    let entry = identity::Op::PublishDeviceEntry {
        kind: identity::DeviceKind::Person,
        program: chat::PROGRAM.into(),
        agreement_key,
        mls_signature_key,
        signature: net.view_sign(account, chat::PROGRAM, &signing),
    };
    net.submit(account, identity::PROGRAM, &entry).unwrap();
    let packages = conversations::Op::PublishKeyPackages {
        program: chat::PROGRAM.into(),
        key_packages: vec![member.key_package(false).unwrap()],
        last_resort: Some(member.key_package(true).unwrap()),
    };
    net.submit(account, conversations::PROGRAM, &packages)
        .unwrap();
    Phone { account, member }
}

impl Phone {
    fn join(&mut self, net: &Network, room: &str) {
        let group = group_of(net, room).expect("the room has a group");
        let key = self.member.signature_key();
        let leaf = (group.leaves.iter().flatten())
            .find(|leaf| leaf.mls_signature_key == key)
            .expect("a commit added this phone");
        let asked = conversations::Query::Welcome {
            resource: ::chat::room(room),
            epoch: leaf.added,
        };
        let conversations::Reply::Welcome(Some(welcome)) = talk_query(net, asked) else {
            panic!("the commit that added this phone carried a Welcome");
        };
        self.member.join(room, &welcome).unwrap();
    }

    fn catch_up(&mut self, net: &Network, room: &str) {
        let group = group_of(net, room).expect("the room has a group");
        let mine = self.member.epoch(room).expect("in the group");
        let asked = conversations::Query::Commits {
            resource: ::chat::room(room),
            from: mine,
            limit: 10,
        };
        let conversations::Reply::Commits(commits) = talk_query(net, asked) else {
            panic!("Commits answers Commits");
        };
        for (_, commit) in commits.into_iter().take((group.epoch - mine) as usize) {
            let _ = self.member.hear(room, &commit).unwrap();
        }
    }

    fn read(&mut self, net: &Network, room: &str) -> Vec<String> {
        let asked = conversations::Query::MlsSealed {
            resource: ::chat::room(room),
            after: self.member.cursor(room),
            limit: 50,
        };
        let conversations::Reply::MlsSealed(rows) = talk_query(net, asked) else {
            panic!("MlsSealed answers MlsSealed");
        };
        let mut said = Vec::new();
        for row in rows {
            self.member.read_to(room, row.seq);
            if row.author == Principal::Account(self.account) {
                continue;
            }
            if let Ok(Heard::Said(plain, _)) = self.member.hear(room, &row.message) {
                let opened: Said = borsh::from_slice(&plain).unwrap();
                said.push(format!("{:?}", opened.blocks));
            }
        }
        said
    }

    fn say(&mut self, net: &Network, room: &str, message_id: &str, text: &str) {
        let said = Said {
            message_id: message_id.into(),
            blocks: vec![conversations::Block::paragraph(text)],
        };
        let message = self
            .member
            .say(room, &borsh::to_vec(&said).unwrap())
            .unwrap();
        let post = conversations::Op::PostMls {
            at: conversations::Address::in_thread(::chat::room(&room), None),
            message_id: message_id.into(),
            message,
            in_timeline: false,
        };
        net.submit(self.account, conversations::PROGRAM, &post)
            .unwrap();
    }
}

fn network() -> (Network, u64, u64) {
    let net = Network::new();
    net.seat::<::chat::Chat>(chat::PROGRAM);
    net.seat::<::conversations::Conversations>(conversations::PROGRAM);
    let me = net.me();
    net.submit(me, chat::PROGRAM, &chat::Op::Discuss).unwrap();
    let bo = net.person("bo");
    (net, me, bo)
}

fn rigged(net: &Network) -> TestAppContext {
    let mut cx = TestAppContext::new();
    quiet_methods(&mut cx);
    backing(net, &cx.host());
    cx
}

fn backing(net: &Network, host: &view::testing::FakeHost) {
    net.back(host);
    let asking = net.clone();
    host.handle::<Ask<Identity>>(move |query| asking.query(identity::PROGRAM, &query));
    host.handle::<Ask<ownership::Ownership>>(|query| {
        Ok(match query {
            ownership::Query::Record { .. } => ownership::Reply::Record(None),
            ownership::Query::Effective { .. } => ownership::Reply::Policy(None),
            query => panic!("unexpected ownership query: {query:?}"),
        })
    });
    let me = net.me();
    let signer = net.clone();
    host.handle::<KeySign>(move |signing| Ok(signer.view_sign(me, chat::PROGRAM, &signing)));
    let status = net.clone();
    host.handle::<ChainStatus>(move |()| {
        Ok(NodeStatus {
            chain_id: "net".into(),
            ..status.status()
        })
    });
    let ids = Rc::new(Cell::new(0u64));
    host.handle::<HostId>(move |kind| {
        ids.set(ids.get() + 1);
        Ok(format!("{kind}-{}", ids.get()))
    });
}

fn linked(net: &Network) -> view::methods::Session {
    view::methods::Session {
        chain_id: "testnet#0a1b2c3d".into(),
        ..net.session()
    }
}

fn opened(cx: &mut TestAppContext, net: &Network) -> Entity<Chat> {
    let view = cx.open::<Chat>();
    cx.host().stream::<HostSession>().send(linked(net));
    cx.host().stream::<HostVisible>().send(true);
    cx.run_until_parked();
    view
}

fn backed(net: &Network, room: &str) -> (TestAppContext, Entity<Chat>) {
    let mut cx = rigged(net);
    let view = opened(&mut cx, net);
    let id = room.to_owned();
    cx.update(&view, |chat, _, cx| chat.choose(id, cx));
    cx.run_until_parked();
    cx.update(&view, |chat, _, cx| chat.publish_at_press(cx));
    cx.run_until_parked();
    (cx, view)
}

fn heard(cx: &mut TestAppContext, view: &Entity<Chat>) {
    cx.update(view, |_, _, cx| cx.notify());
    cx.run_until_parked();
}

fn typed(cx: &mut TestAppContext, room: &str, text: &str) {
    let editor = format!("draft-{room}/editor");
    cx.simulate_input(&editor, text);
    cx.simulate_field_key(&editor, "enter");
    cx.run_until_parked();
}

fn submitted(cx: &TestAppContext) -> Vec<conversations::Op> {
    cx.host()
        .requests::<Submit<::conversations::Conversations>>()
}

fn dm(net: &Network, me: u64, peer: u64) -> String {
    let open = Op::CreateDmChannel {
        counterpart: peer,
        name: "dm".into(),
    };
    net.submit(me, chat::PROGRAM, &open).unwrap();
    chat::dm_channel_id(me, peer)
}

#[test]
fn a_dm_between_two_people_seals_on_mls_at_a_press_and_each_device_opens_the_others_posts() {
    let (net, me, bo) = network();
    let mut theirs = phone(&net, bo);
    let room = dm(&net, me, bo);
    let (mut cx, view) = backed(&net, &room);
    let signed = cx.host().requests::<KeySign>();
    assert_eq!(
        signed.len(),
        1,
        "the press signs this device's chat entry once"
    );
    assert_eq!(signed[0].purpose, identity::DEVICE_ENTRY_PURPOSE);
    let group = group_of(&net, &room).expect("the DM sealed");
    assert_eq!((group.epoch, group.behind), (1, false));
    assert_eq!(group.leaves.iter().flatten().count(), 2, "{group:?}");

    theirs.join(&net, &room);
    typed(&mut cx, &room, "a sealed hello");
    let posted = submitted(&cx);
    assert!(
        !posted
            .iter()
            .any(|op| matches!(op, conversations::Op::Post { .. }))
    );
    assert!(
        posted
            .iter()
            .any(|op| matches!(op, conversations::Op::PostMls { .. }))
    );
    assert!(theirs.read(&net, &room).concat().contains("a sealed hello"));

    theirs.say(&net, &room, "from-bo", "hello back under seal");
    heard(&mut cx, &view);
    assert!(cx.has_text("hello back under seal"), "{:?}", cx.texts());
    assert!(
        cx.has_text("a sealed hello"),
        "its own post opens from what it kept"
    );
    assert!(cx.has_text(words::SEALED_LOCK));
}

#[test]
fn a_sealed_dm_notice_reads_its_text_where_the_notifier_shares_the_devices_member() {
    let (net, me, bo) = network();
    let mut theirs = phone(&net, bo);
    let room = dm(&net, me, bo);
    let (cx, _view) = backed(&net, &room);
    theirs.join(&net, &room);
    let mut notices = view::testing::TestNotifier::<crate::notifier::ChatNotices>::new();
    let host = notices.host();
    backing(&net, &host);
    host.share_store(&cx.host());
    notices.start();
    host.stream::<HostSession>().send(linked(&net));
    notices.run_until_parked();

    theirs.say(&net, &room, "from-bo", "a sealed hello on the lock screen");
    notices.run_until_parked();
    let about = host.requests::<view::methods::NotifyPostAbout>();
    let posted: Vec<_> = about.into_iter().map(|about| about.notice).collect();
    assert!(
        posted
            .iter()
            .any(|post| post.body.contains("a sealed hello on the lock screen")),
        "{posted:?}"
    );
    assert!(
        !posted
            .iter()
            .any(|post| post.body.contains(conversations::SEALED)),
        "{posted:?}"
    );

    let worded_here = (posted.iter())
        .find(|post| post.body.contains("a sealed hello on the lock screen"))
        .cloned()
        .unwrap();
    let carried = view::methods::Notification {
        body: conversations::SEALED.into(),
        ..worded_here
    };
    host.stream::<view::methods::NotifyOpening>()
        .send(carried.clone());
    notices.run_until_parked();
    let worded = host.requests::<view::methods::NotifyOpened>();
    let opened_here = worded.iter().any(|worded| {
        let named = worded.tag == carried.tag && worded.link == carried.link;
        let reads = (worded.notice.as_ref())
            .is_some_and(|notice| notice.body.contains("a sealed hello on the lock screen"));
        named && reads
    });
    assert!(opened_here, "{worded:?}");
}

#[test]
fn a_quote_of_a_sealed_post_reads_its_opened_text() {
    let (net, me, bo) = network();
    let mut theirs = phone(&net, bo);
    let room = dm(&net, me, bo);
    let (mut cx, view) = backed(&net, &room);
    theirs.join(&net, &room);
    theirs.say(&net, &room, "from-bo", "quote me under seal");
    heard(&mut cx, &view);
    let seq = view.read(|chat| chat.shown(Pane::Timeline).map(|row| row.seq).max());
    let seq = seq.expect("bo's post shows");
    cx.update(&view, |chat, window, cx| {
        chat.quote_message(Pane::Timeline, seq, window, cx)
    });
    cx.run_until_parked();
    let key = format!("draft-{room}");
    let preview =
        view.read(|chat| (chat.drafts.get(&key)).and_then(|draft| draft.quote_preview.clone()));
    assert!(
        preview
            .as_deref()
            .is_some_and(|preview| preview.contains("quote me under seal")),
        "{preview:?}"
    );
    assert!(!preview.unwrap().contains(conversations::SEALED));
}

fn reopened(net: &Network, cx: &mut TestAppContext, view: &Entity<Chat>, room: &str) {
    let other = dm(net, net.me(), net.person("cy"));
    cx.update(view, |chat, _, cx| chat.choose(other, cx));
    cx.run_until_parked();
    let id = room.to_owned();
    cx.update(view, |chat, _, cx| chat.choose(id, cx));
    cx.run_until_parked();
}

fn read_with_no_post(cx: &TestAppContext, before: usize) {
    let read = submitted(cx).split_off(before);
    assert!(
        read.iter()
            .any(|op| matches!(op, conversations::Op::Commit { .. })),
        "{read:?}"
    );
    assert!(
        !read
            .iter()
            .any(|op| matches!(op, conversations::Op::PostMls { .. })),
        "{read:?}"
    );
}

#[test]
fn a_device_gone_from_identity_is_committed_out_when_a_device_in_the_room_reads_it() {
    let (net, me, bo) = network();
    let mut theirs = phone(&net, bo);
    let room = dm(&net, me, bo);
    let (mut cx, view) = backed(&net, &room);
    theirs.join(&net, &room);
    let before = submitted(&cx).len();
    let retire = identity::Op::RetireDeviceEntry {
        program: chat::PROGRAM.into(),
    };
    net.submit(bo, identity::PROGRAM, &retire).unwrap();
    reopened(&net, &mut cx, &view, &room);

    read_with_no_post(&cx, before);
    let group = group_of(&net, &room).unwrap();
    assert_eq!(group.leaves.iter().flatten().count(), 1, "{group:?}");
    theirs.catch_up(&net, &room);
    assert_eq!(
        theirs.member.epoch(&room),
        None,
        "the gone phone heard its removal"
    );
}

fn commits(cx: &TestAppContext, before: usize) -> usize {
    (submitted(cx).split_off(before).iter())
        .filter(|op| matches!(op, conversations::Op::Commit { .. }))
        .count()
}

fn sealed_group(net: &Network, me: u64, bo: u64) -> (TestAppContext, Entity<Chat>, String) {
    let room = "design".to_owned();
    let open = Op::CreateChannel {
        channel_id: room.clone(),
        name: "design".into(),
        post_policy: chat::PostPolicy::MembersOnly,
    };
    net.submit(me, chat::PROGRAM, &open).unwrap();
    let seat = Op::SetMembership {
        channel_id: room.clone(),
        member: true,
        principal: Principal::Account(bo),
    };
    net.submit(me, chat::PROGRAM, &seat).unwrap();
    let (mut cx, view) = backed(net, &room);
    let id = room.clone();
    cx.update(&view, |chat, _, cx| chat.seal_conversation(id, cx));
    cx.run_until_parked();
    let sealed = group_of(net, &room).expect("the room sealed");
    assert_eq!(sealed.leaves.iter().flatten().count(), 1, "{sealed:?}");
    (cx, view, room)
}

#[test]
fn an_archived_sealed_room_owes_no_commit_when_a_device_in_it_reads_it() {
    let (net, me, bo) = network();
    let (mut cx, view, room) = sealed_group(&net, me, bo);
    let archive = Op::SetChannelArchived {
        channel_id: room.clone(),
        archived: true,
    };
    net.submit(me, chat::PROGRAM, &archive).unwrap();
    let before = submitted(&cx).len();
    let _theirs = phone(&net, bo);
    heard(&mut cx, &view);
    reopened(&net, &mut cx, &view, &room);
    assert_eq!(
        commits(&cx, before),
        0,
        "{:?}",
        submitted(&cx).split_off(before)
    );
}

#[test]
fn a_device_new_to_a_sealed_room_is_committed_in_when_a_device_in_the_room_reads_it() {
    let (net, me, bo) = network();
    let (mut cx, view, room) = sealed_group(&net, me, bo);
    let before = submitted(&cx).len();
    let mut theirs = phone(&net, bo);
    heard(&mut cx, &view);
    read_with_no_post(&cx, before);
    let on_read = commits(&cx, before);
    theirs.join(&net, &room);
    typed(&mut cx, &room, "to the device that joined");
    let group = group_of(&net, &room).unwrap();
    let said = theirs.read(&net, &room).concat();
    assert!(
        said.contains("to the device that joined"),
        "{said:?}: {on_read} commits on read, {} in all, to {group:?}",
        commits(&cx, before)
    );
}

#[test]
fn a_second_instance_on_the_device_reads_on_from_the_member_the_first_moved() {
    let (net, me, bo) = network();
    let (mut first, view, room) = sealed_group(&net, me, bo);
    let mut second = rigged(&net);
    second.host().share_store(&first.host());
    let pane = opened(&mut second, &net);
    let id = room.clone();
    second.update(&pane, |chat, _, cx| chat.choose(id, cx));
    second.run_until_parked();
    let (first_before, second_before) = (submitted(&first).len(), submitted(&second).len());

    let mut theirs = phone(&net, bo);
    heard(&mut first, &view);
    heard(&mut second, &pane);
    let committed = commits(&first, first_before) + commits(&second, second_before);
    assert_eq!(committed, 1, "one instance commits the new device in, once");

    theirs.join(&net, &room);
    theirs.say(&net, &room, "from-bo", "read on past the commit");
    heard(&mut second, &pane);
    assert!(
        second.has_text("read on past the commit"),
        "{:?}",
        second.texts()
    );
    heard(&mut first, &view);
    assert!(
        first.has_text("read on past the commit"),
        "{:?}",
        first.texts()
    );
}

fn offered(net: &Network, account: u64) -> Vec<u8> {
    let asked = conversations::Query::KeyPackages {
        program: chat::PROGRAM.into(),
        devices: vec![net.key_of(account)],
    };
    let conversations::Reply::KeyPackages(mut offered) = talk_query(net, asked) else {
        panic!("KeyPackages answers KeyPackages");
    };
    offered
        .remove(0)
        .1
        .expect("the device published KeyPackages")
}

#[test]
fn a_device_whose_welcome_does_not_open_asks_to_rejoin_and_is_added_again_in_that_room() {
    let (net, me, bo) = network();
    let room = dm(&net, me, bo);
    let (mut cx, view) = backed(&net, &room);
    assert!(group_of(&net, &room).is_none(), "bo has no device yet");
    let mut theirs = phone(&net, bo);
    let seal = conversations::Op::SealGroup {
        resource: ::chat::room(&room),
    };
    net.submit(bo, conversations::PROGRAM, &seal).unwrap();
    theirs.member.found(&room).unwrap();
    let (commit, _) = theirs
        .member
        .propose(&room, &[offered(&net, me)], &[])
        .unwrap();
    let broken = conversations::Op::Commit {
        resource: ::chat::room(&room),
        commit,
        welcome: Some(vec![0; 8]),
    };
    net.submit(bo, conversations::PROGRAM, &broken).unwrap();
    theirs.member.settle(&room, true).unwrap();
    heard(&mut cx, &view);
    assert!(
        submitted(&cx)
            .iter()
            .any(|op| matches!(op, conversations::Op::Rejoin { .. }))
    );
    let marked = group_of(&net, &room).unwrap();
    assert!(marked.behind && marked.leaves[1].as_ref().unwrap().rejoining);
    assert!(cx.has_text(words::SEAL_WAITING), "{:?}", cx.texts());

    let again = offered(&net, me);
    let (commit, welcome) = theirs.member.propose(&room, &[again], &[1]).unwrap();
    let readd = conversations::Op::Commit {
        resource: ::chat::room(&room),
        commit,
        welcome,
    };
    net.submit(bo, conversations::PROGRAM, &readd).unwrap();
    theirs.member.settle(&room, true).unwrap();
    heard(&mut cx, &view);
    theirs.say(&net, &room, "from-bo", "after starting over");
    heard(&mut cx, &view);
    assert!(cx.has_text("after starting over"), "{:?}", cx.texts());
    let signed = cx.host().requests::<KeySign>();
    assert_eq!(
        signed.len(),
        1,
        "no new entry, no press: the device keeps its key and its rooms"
    );
}

#[test]
fn a_dm_with_a_person_who_published_no_device_stays_open_and_says_so() {
    let (net, me, bo) = network();
    let room = dm(&net, me, bo);
    let (cx, _view) = backed(&net, &room);
    assert!(group_of(&net, &room).is_none());
    assert!(
        !submitted(&cx)
            .iter()
            .any(|op| matches!(op, conversations::Op::SealGroup { .. }))
    );
    assert!(cx.has_text(words::SEAL_PENDING), "{:?}", cx.texts());
}

type Pool = Rc<RefCell<Vec<conversations::Op>>>;

fn pooled(net: &Network) -> Pool {
    let pool = Pool::default();
    let held = pool.clone();
    let until = net.height() + 256;
    net.handle::<Submit<::conversations::Conversations>>(move |op| {
        held.borrow_mut().push(op);
        Ok(Submitted::Applied {
            frame: [0; 32],
            until,
            output: Vec::new(),
        })
    });
    pool
}

fn block(
    net: &Network,
    me: u64,
    pool: &Pool,
    cx: &mut TestAppContext,
    view: &Entity<Chat>,
) -> Vec<conversations::Op> {
    let ops: Vec<conversations::Op> = pool.borrow_mut().drain(..).collect();
    for op in &ops {
        let _ = net.submit(me, conversations::PROGRAM, op);
    }
    heard(cx, view);
    ops
}

fn blocks_until(
    net: &Network,
    me: u64,
    pool: &Pool,
    cx: &mut TestAppContext,
    view: &Entity<Chat>,
    held: impl Fn(&conversations::Op) -> bool,
) -> Vec<conversations::Op> {
    let mut landed = Vec::new();
    for _ in 0..4 {
        landed.extend(block(net, me, pool, cx, view));
        if landed.iter().any(&held) {
            break;
        }
    }
    landed
}

#[test]
fn a_seal_and_its_commit_are_read_once_a_block_holds_them_not_at_their_receipt() {
    let (net, me, bo) = network();
    let mut theirs = phone(&net, bo);
    let room = dm(&net, me, bo);
    let pool = pooled(&net);
    let (mut cx, view) = backed(&net, &room);
    let sealing = blocks_until(&net, me, &pool, &mut cx, &view, |op| {
        matches!(op, conversations::Op::SealGroup { .. })
    });
    assert!(
        !sealing
            .iter()
            .any(|op| matches!(op, conversations::Op::Commit { .. })),
        "nothing commits before a block holds the seal: {sealing:?}"
    );
    let founded = group_of(&net, &room).expect("a block holds the seal");
    assert_eq!((founded.epoch, founded.behind), (0, true));

    let committing = blocks_until(&net, me, &pool, &mut cx, &view, |op| {
        matches!(op, conversations::Op::Commit { .. })
    });
    assert!(
        committing
            .iter()
            .any(|op| matches!(op, conversations::Op::Commit { .. })),
        "the seal is committed once a block holds it: {committing:?}"
    );
    let group = group_of(&net, &room).expect("the DM sealed");
    assert_eq!((group.epoch, group.behind), (1, false));
    assert_eq!(group.leaves.iter().flatten().count(), 2, "{group:?}");

    theirs.join(&net, &room);
    typed(&mut cx, &room, "sealed once it landed");
    let posted = block(&net, me, &pool, &mut cx, &view);
    assert!(
        posted
            .iter()
            .any(|op| matches!(op, conversations::Op::PostMls { .. })),
        "{posted:?}"
    );
    assert!(
        theirs
            .read(&net, &room)
            .concat()
            .contains("sealed once it landed")
    );
}

#[test]
fn two_first_reads_at_once_keep_one_device_key_that_the_next_run_opens() {
    let (net, _, _) = network();
    let mut cx = rigged(&net);
    let secrets: Rc<RefCell<std::collections::BTreeMap<String, Vec<u8>>>> = Rc::default();
    let set = secrets.clone();
    cx.host().handle::<StoreSecretSet>(move |(key, value)| {
        match value {
            Some(value) => set.borrow_mut().insert(key, value),
            None => set.borrow_mut().remove(&key),
        };
        Ok(())
    });
    let drawn = Rc::new(Cell::new(0u8));
    cx.host().handle::<HostRandom>(move |n| {
        drawn.set(drawn.get() + 1);
        Ok(vec![drawn.get(); n as usize])
    });
    cx.host().never::<StoreSecretGet>();
    let first = opened(&mut cx, &net);
    cx.update(&first, |chat, _, cx| chat.read_device(cx));
    cx.run_until_parked();
    let got = secrets.clone();
    cx.host()
        .handle::<StoreSecretGet>(move |key| Ok(got.borrow().get(&key).cloned()));
    cx.host().answer_held::<StoreSecretGet>();
    cx.run_until_parked();
    cx.update(&first, |chat, _, cx| chat.publish_at_press(cx));
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<KeySign>().len(),
        1,
        "the press published this device's entry"
    );

    let again = opened(&mut cx, &net);
    let publication = cx.update(&again, |chat, _, _| chat.seals.publication);
    assert_eq!(
        publication,
        crate::sealing::Publication::Live,
        "the next run opens the MLS state the first kept, under the key it kept"
    );
}
