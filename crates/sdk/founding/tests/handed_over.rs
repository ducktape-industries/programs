//! What a network founded from the template does with a room and a repository their owner hands
//! over: the new owner changes them, the old one no longer does, and forge lists the repository as
//! the new owner's.
use borsh::BorshSerialize;
use identity_role::mock::answer_identity;
use ownership::Party;
use program::{Blob, BlobId, MockChain, Origin, Roles, code, interface_code};

const ADA: &[u8] = b"ada-key";
const BO: &[u8] = b"bo-key";
const BO_ACCOUNT: u64 = 2;
/// The code a chain with no roster names for every program on it.
const EVERYONES: BlobId = BlobId::Sha256([0; 32]);

fn signed(key: &[u8]) -> Origin {
    Origin::Signed(key.to_vec())
}

fn founded() -> MockChain {
    let template: toml::Table = founding::founded().unwrap().parse().unwrap();
    let programs: Vec<(&str, Vec<&str>)> = template["programs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| {
            let roles = entry.get("roles").and_then(|roles| roles.as_array());
            let roles = roles.into_iter().flatten().filter_map(|role| role.as_str());
            (entry["id"].as_str().unwrap(), roles.collect())
        })
        .collect();
    let bound = programs
        .iter()
        .flat_map(|(program, roles)| roles.iter().map(|role| (*role, *program)));
    let mut chain = MockChain::founded(Roles::from_iter(bound));
    answer_identity(&chain);
    chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    chain.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
    chain.seat::<hierarchy::Hierarchy>(hierarchy::PROGRAM);
    chain.seat::<attribution::Attribution>(attribution::PROGRAM);
    chain.seat::<subscriptions::Subscriptions>(subscriptions::PROGRAM);
    chain.seat::<conversations::Conversations>(conversations::PROGRAM);
    chain.seat::<chat::Chat>(chat::PROGRAM);
    chain.seat_awaiting::<forge::Forge>(forge::PROGRAM);
    for (number, (program, _)) in (900..).zip(&programs) {
        chain.register(program, number);
    }
    chain.hold(ADA, 1);
    chain.hold(BO, BO_ACCOUNT);
    chain
        .init(forge::PROGRAM, &founding::forge_bounds())
        .unwrap();
    chain
}

fn hand_to_bo(chain: &MockChain, program: &str, key: Vec<u8>) {
    let transfer = ownership::Op::Transfer {
        program: program.into(),
        key,
        to: Party::Account(BO_ACCOUNT),
    };
    chain
        .submit(signed(ADA), ownership::PROGRAM, &transfer)
        .unwrap();
}

fn repositories_of(chain: &MockChain, owner: u64) -> Vec<String> {
    let asked = forge::Query::OwnedRepos {
        owner: Party::Account(owner),
        page: forge::PageRequest::first(8),
    };
    let forge::Reply::OwnedRepos { page, .. } = chain.query(forge::PROGRAM, &asked).unwrap() else {
        panic!("OwnedRepos answers cards")
    };
    page.items.into_iter().map(|card| card.name).collect()
}

fn is_bos_alone<O: BorshSerialize>(chain: &MockChain, program: &str, op: &O) {
    let refused = chain.submit(signed(ADA), program, op).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED, "{}", refused.message);
    chain.submit(signed(BO), program, op).unwrap();
}

#[test]
fn a_room_handed_over_is_its_new_owners_to_change() {
    let chain = founded();
    let code = Blob {
        kind: "program".into(),
        body: interface_code::<chat::Chat>(),
    };
    let rooms = chain.host(chat::PROGRAM);
    rooms.borrow_mut().blobs.insert(EVERYONES, code);
    let run = |key, op: &chat::Op| chain.submit(signed(key), chat::PROGRAM, op).unwrap();
    chain.init(chat::PROGRAM, &()).unwrap();
    let general = || "general".to_owned();
    run(
        ADA,
        &chat::Op::CreateChannel {
            channel_id: general(),
            name: general(),
            post_policy: chat::PostPolicy::Open,
        },
    );
    hand_to_bo(&chain, chat::PROGRAM, chat::owned_key(&general()));
    let changes = [
        chat::Op::RenameChannel {
            channel_id: general(),
            name: "Bo's".into(),
        },
        chat::Op::SetPostPolicy {
            channel_id: general(),
            post_policy: chat::PostPolicy::MembersOnly,
        },
        chat::Op::SetChannelArchived {
            channel_id: general(),
            archived: true,
        },
    ];
    for op in &changes {
        is_bos_alone(&chain, chat::PROGRAM, op);
    }
}

#[test]
fn a_repository_handed_over_is_its_new_owners_to_change() {
    let chain = founded();
    let notes = || "notes".to_owned();
    let create = forge::Op::Create {
        repo: notes(),
        hash: program::HashKind::Sha1,
    };
    chain.submit(signed(ADA), forge::PROGRAM, &create).unwrap();
    assert_eq!(repositories_of(&chain, 1), [notes()]);
    for key in [
        forge::owned_repo_key(&notes()),
        forge::owned_settings_key(&notes()),
    ] {
        hand_to_bo(&chain, forge::PROGRAM, key);
    }
    assert_eq!(repositories_of(&chain, 1), [""; 0]);
    assert_eq!(repositories_of(&chain, BO_ACCOUNT), [notes()]);
    let changes = [
        forge::Op::Prune {
            repo: notes(),
            prefix: b"refs/heads/".to_vec(),
            after: None,
            limit: 8,
        },
        forge::Op::Configure {
            repo: notes(),
            settings: forge::Settings::default(),
        },
        forge::Op::Archive {
            repo: notes(),
            archived: true,
        },
    ];
    for op in &changes {
        is_bos_alone(&chain, forge::PROGRAM, op);
    }
}
