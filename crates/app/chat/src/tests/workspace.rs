//! What chat tells the program filling the hierarchy role: a room registered for everyone with who
//! makes it, a direct room for its two seats alone, one told of again as it is archived or opened again,
//! the rooms made before registered a page at a time, and chat landing beside that program telling it
//! from the block after.
use ::program::{Env, ExecCtx};

use super::*;

const WORKSPACE: &str = "workspace-tree";

impl Chat {
    fn beside_a_workspace(&mut self, who: &Principal) -> ExecCtx {
        self.height += 1;
        let env = self.env(signer(who), Some(who.clone()));
        let roles = (env.roles.iter())
            .map(|(role, program)| (role.to_owned(), program.clone()))
            .chain([(hierarchy_trait::NAME.to_owned(), WORKSPACE.to_owned())])
            .collect();
        self.store.exec(Env { roles, ..env })
    }

    fn told_the_workspace(&self) -> Vec<hierarchy_trait::Op> {
        (self.store.take_emitted().into_iter())
            .filter(|emitted| emitted.message.target == WORKSPACE)
            .map(|emitted| {
                assert!(
                    emitted.as_its_emitter(),
                    "chat tells the workspace as itself"
                );
                hierarchy_trait::mock::told(&emitted.message.payload)
            })
            .collect()
    }
}

fn registered(rooms: &[(&str, &[u64])]) -> hierarchy_trait::Op {
    let made = (rooms.iter())
        .map(|(room, members)| hierarchy_trait::Made {
            address: ducklink::path(crate::PROGRAM, &[*room]).unwrap(),
            members: members.to_vec(),
            under: None,
            by: None,
        })
        .collect();
    hierarchy_trait::Op::Made(made)
}

fn made_by(account: u64, room: &str, members: &[u64]) -> hierarchy_trait::Op {
    let hierarchy_trait::Op::Made(mut made) = registered(&[(room, members)]) else {
        panic!("registered tells what was made");
    };
    made[0].by = Some(account);
    hierarchy_trait::Op::Made(made)
}

fn dm_with_bo() -> Op {
    Op::CreateDmChannel {
        counterpart: 2,
        name: "ada and bo".into(),
    }
}

#[test]
fn a_room_is_registered_for_everyone_with_its_maker_and_a_direct_room_for_its_two_seats_alone() {
    let mut chat = Chat::default();
    let ctx = chat.beside_a_workspace(&ADA);
    crate::Chat::execute(&ctx, create("design", PostPolicy::Open)).unwrap();
    let ctx = chat.beside_a_workspace(&ADA);
    crate::Chat::execute(&ctx, dm_with_bo()).unwrap();
    let dm = crate::dm_channel_id(1, 2);
    assert_eq!(
        chat.told_the_workspace(),
        [made_by(1, "design", &[]), made_by(1, &dm, &[1, 2])]
    );
}

#[test]
fn a_room_is_told_of_again_as_it_is_archived_and_as_it_is_opened_again() {
    let mut chat = Chat::default();
    chat.ok(&ADA, create("design", PostPolicy::Open));
    chat.store.take_emitted();
    for archived in [true, false] {
        let ctx = chat.beside_a_workspace(&ADA);
        let archive = Op::SetChannelArchived {
            channel_id: "design".into(),
            archived,
        };
        crate::Chat::execute(&ctx, archive).unwrap();
        assert_eq!(chat.told_the_workspace(), [registered(&[("design", &[])])]);
    }
}

#[test]
fn the_rooms_made_before_are_registered_a_page_at_a_time_then_chat_registers_all() {
    let mut chat = Chat::default();
    chat.ok(&ADA, create("design", PostPolicy::Open));
    chat.ok(&ADA, create("general", PostPolicy::Open));
    chat.ok(&ADA, dm_with_bo());
    chat.store.take_emitted();
    let walk = |chat: &mut Chat, after: Option<Vec<u8>>| -> Option<Vec<u8>> {
        let list = PageRequest {
            after,
            limit: Some(2),
        };
        let ctx = chat.beside_a_workspace(&CY);
        crate::workspace::register_existing_page(&ctx, list).unwrap()
    };
    let dm = crate::dm_channel_id(1, 2);
    let next = walk(&mut chat, None);
    assert!(next.is_some());
    assert_eq!(
        chat.told_the_workspace(),
        [registered(&[("design", &[]), (dm.as_str(), &[1, 2])])]
    );
    assert_eq!(walk(&mut chat, next), None);
    assert_eq!(
        chat.told_the_workspace(),
        [
            registered(&[("general", &[])]),
            hierarchy_trait::Op::ToldAll
        ]
    );
}

#[test]
fn chat_landing_in_the_block_that_fills_the_hierarchy_role_tells_it_from_the_block_after() {
    let mut chat = Chat::default();
    let landing = chat.next(&Principal::Root);
    <crate::Chat as ::program::Program>::init(&landing, &[]).unwrap();
    let sent = chat.store.take_emitted();
    let sent_to = |to: &str| (sent.iter().filter(|sent| sent.message.target == to)).count();
    assert_eq!((sent_to(WORKSPACE), sent_to("scheduler")), (0, 1));
    let ctx = chat.beside_a_workspace(&CY);
    crate::Chat::execute(&ctx, Op::CarryOn).unwrap();
    assert_eq!(chat.told_the_workspace(), [hierarchy_trait::Op::ToldAll]);
}

#[test]
fn a_room_linked_to_another_network_is_registered_for_everyone_like_any_room() {
    let mut chat = Chat::default();
    chat.ok(&ADA, create("design", PostPolicy::Open));
    chat.ok(&ADA, dm_with_bo());
    chat.store.take_emitted();
    let ctx = chat.beside_a_workspace(&ADA);
    let peer = crate::Peer {
        link: 1,
        channel_id: "design".into(),
    };
    crate::state::PEERS.put(&ctx, &"design".to_owned(), &peer);
    let list = PageRequest {
        after: None,
        limit: Some(10),
    };
    let ctx = chat.beside_a_workspace(&CY);
    crate::workspace::register_existing_page(&ctx, list).unwrap();
    let dm = crate::dm_channel_id(1, 2);
    assert_eq!(
        chat.told_the_workspace(),
        [
            registered(&[("design", &[]), (dm.as_str(), &[1, 2])]),
            hierarchy_trait::Op::ToldAll
        ]
    );
}

#[test]
fn an_upgrade_walks_every_move_over_what_an_earlier_build_kept() {
    let mut chat = Chat::default();
    chat.ok(&ADA, create("design", PostPolicy::Open));
    chat.store.take_emitted();
    moves::walked(|| chat.beside_a_workspace(&CY), crate::upgrade::MOVES);
    let told_a_walk = [registered(&[("design", &[])]), hierarchy_trait::Op::ToldAll];
    let told_by_both = [told_a_walk.clone(), told_a_walk].concat();
    assert_eq!(chat.told_the_workspace(), told_by_both);
}

fn taken_away(chat: &Chat, account: u64, tail: &[&str]) -> Option<Op> {
    let tail: Vec<String> = tail.iter().map(|part| (*part).to_owned()).collect();
    let ctx = chat.reads();
    let removal = <crate::Chat as resource_trait::Resources>::removal(&ctx, &tail, account);
    let removal = removal.unwrap()?;
    assert_eq!(
        removal.leaves,
        resource_trait::Leaves::Itself,
        "an archived room stands where it is filed"
    );
    Some(abi::decode(&removal.op).unwrap())
}

#[test]
fn a_rooms_owner_is_told_the_op_that_archives_it_and_nobody_is_of_a_direct_one() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    let direct = Op::CreateDmChannel {
        counterpart: 2,
        name: "the two of them".into(),
    };
    chat.ok(&ADA, direct);
    let archives = Op::SetChannelArchived {
        channel_id: "general".into(),
        archived: true,
    };
    assert_eq!(taken_away(&chat, 1, &["general"]), Some(archives.clone()));
    assert_eq!(taken_away(&chat, 2, &["general"]), None);
    assert_eq!(taken_away(&chat, 1, &["dm-1-2"]), None);
    chat.ok(&ADA, archives);
    for tail in [&["general"][..], &["nowhere"], &["general", "4"], &[]] {
        assert_eq!(taken_away(&chat, 1, tail), None);
    }
}
