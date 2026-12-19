//! forge-sync over a `MockHost` whose forge, crosspond, programs, halo and identity roles answer as
//! scripted: a mirror walked a page at a time to its pushes, restarts, bounds, and live packs.
use ::program::{
    AccountNumber, Env, Error, MessageId, MockHost, Outcome, Program, code, not_found,
};
use abi::Roles;
use abi::role::halo::Placement;
use crosspond_contract::{Carried, Carrying, Delivery};
use forge_sync_protocol::{Answer, Code, ForgeSyncPeer, Ref};
use gitcore::wire::pktline::{self, Pkt, Reader};
use identity_contract::mock::HostIdentity;
use identity_contract::{Kind, Profile};
use protocol::{Envelope, Peer, Protocol};

use crate::rules::PAGE;
use crate::{
    BlobId, ForgeSync, HashKind, Mirror, Op, PROGRAM, Pack, Packing, Query, Reply, Syncing,
};

const HOLDER: AccountNumber = 21;
const STRANGER: AccountNumber = 99;
const OWN: AccountNumber = 900;
const HERE: AccountNumber = abi::FOREIGN | 4;
const LINK: u64 = 3;
const LOCAL: &str = "upstream-programs";
const REPO: &str = "programs";
const CROSSPOND: &str = "crosspond";
const FORGE: &str = "ducktape-industries/forge";
const NODE: [u8; 32] = [5; 32];
const PACK: BlobId = BlobId::Sha256([7; 32]);
const LEN: u64 = 5;

fn oid(digit: char) -> String {
    digit.to_string().repeat(40)
}

fn roles() -> Roles {
    MockHost::roles()
        .iter()
        .map(|(role, program)| (role.to_owned(), program.clone()))
        .chain([
            (abi::role::CROSSPOND.to_owned(), CROSSPOND.into()),
            (forge_contract::ROLE.to_owned(), FORGE.into()),
        ])
        .collect()
}

fn base() -> Env {
    Env {
        roles: roles(),
        ..MockHost::env(PROGRAM)
    }
}

fn signed(account: AccountNumber) -> Env {
    base().signed(vec![account as u8; 32], Some(account))
}

fn node() -> Env {
    base().signed(NODE.to_vec(), None)
}

fn from_crosspond() -> Env {
    base().from_program(CROSSPOND, None)
}

fn delivered() -> Env {
    base().from_program(CROSSPOND, Some(HERE))
}

fn decoded<T: borsh::BorshDeserialize>(bytes: &[u8]) -> Result<T, Error> {
    abi::decode(bytes).map_err(::program::kernel::error_from)
}

fn unsupported(asked: impl std::fmt::Debug) -> Error {
    Error::new(code::UNSUPPORTED, format!("{asked:?}"))
}

fn forge_role(env: Env, request: &[u8]) -> Result<Vec<u8>, Error> {
    use forge_contract::{Query, RefName, Reply};
    match decoded::<Query>(request)? {
        Query::RefsAfter { repo, after, limit } => {
            let held: &[(&str, char)] = match repo.as_str() {
                REPO => &[("refs/heads/main", 'a')],
                LOCAL => &[
                    ("refs/heads/main", 'b'),
                    ("refs/heads/old", 'c'),
                    ("refs/tags/v1", 'd'),
                ],
                _ => return Err(not_found(format!("no repository {repo}"))),
            };
            let mut rows = held
                .iter()
                .filter(|(name, _)| after.as_deref().is_none_or(|after| *name > after))
                .map(|(name, digit)| RefName {
                    name: (*name).into(),
                    target: oid(*digit),
                });
            let refs: Vec<RefName> = rows.by_ref().take(limit as usize).collect();
            let more = rows.next().is_some();
            Ok(abi::encode(&Reply::RefsAfter {
                height: env.height,
                refs,
                more,
            }))
        }
        other => Err(unsupported(other)),
    }
}

fn crosspond_role(_: Env, request: &[u8]) -> Result<Vec<u8>, Error> {
    use crosspond_contract::{Query, Reply};
    match decoded::<Query>(request)? {
        Query::Heard { .. } => Ok(abi::encode(&Reply::Spoken(Some(
            forge_sync_protocol::ForgeSync::VERSIONS.to_vec(),
        )))),
        other => Err(unsupported(other)),
    }
}

fn programs_role(env: Env, request: &[u8]) -> Result<Vec<u8>, Error> {
    use programs::{Holder, Query, Reply};
    match decoded::<Query>(request)? {
        Query::Owner(_) => Ok(abi::encode(&Reply::Owner {
            height: env.height,
            holder: Some(Holder::Account(HOLDER)),
        })),
        other => Err(unsupported(other)),
    }
}

fn halo_role(env: Env, request: &[u8]) -> Result<Vec<u8>, Error> {
    use halo_contract::{Query, Reply};
    match decoded::<Query>(request)? {
        Query::Placements { node, .. } => {
            let ours = node == NODE;
            let placed = Placement {
                id: 1,
                node,
                program: PROGRAM.into(),
                code: BlobId::Sha256([1; 32]),
                grants: Vec::new(),
                folder: None,
                by: HOLDER,
                since: 1,
            };
            Ok(abi::encode(&Reply::Placements {
                height: env.height,
                placements: ours.then_some(placed).into_iter().collect(),
                next: None,
            }))
        }
        other => Err(unsupported(other)),
    }
}

fn host() -> MockHost {
    let host = MockHost::default();
    host.identity(vec![Profile {
        number: OWN,
        name: "forge-sync".to_owned(),
        kind: Kind::System(PROGRAM.into()),
    }]);
    {
        let mut mock = host.borrow_mut();
        mock.siblings
            .insert("programs".into(), Box::new(programs_role));
        mock.siblings
            .insert(CROSSPOND.into(), Box::new(crosspond_role));
        mock.siblings.insert(FORGE.into(), Box::new(forge_role));
        mock.siblings.insert("halo".into(), Box::new(halo_role));
        let body = vec![0; LEN as usize];
        mock.blobs.insert(
            PACK,
            abi::Blob {
                kind: "pack".to_owned(),
                body,
            },
        );
    }
    host
}

fn run(host: &MockHost, env: Env, op: Op) -> Result<(), Error> {
    host.attempt(|| ForgeSync::execute(&host.exec(env), op))
}

fn replied(host: &MockHost, target: &str, seq: u64, outcome: Outcome) {
    let id = MessageId {
        program: target.into(),
        seq,
    };
    ForgeSync::reply(&host.exec(base()), &id, &outcome).unwrap();
}

fn peer() -> Peer {
    Peer {
        link: LINK,
        account: 40,
        here: HERE,
        version: *forge_sync_protocol::ForgeSync::VERSIONS.last().unwrap(),
        via: None,
    }
}

fn sent_to(host: &MockHost, target: &str) -> Vec<(u64, Vec<u8>)> {
    host.take_emitted()
        .into_iter()
        .enumerate()
        .filter(|(_, emitted)| emitted.message.target == target)
        .map(|(seq, emitted)| (seq as u64, emitted.message.payload))
        .collect()
}

fn crosspond_ops(host: &MockHost) -> Vec<(u64, crosspond_contract::Op)> {
    sent_to(host, CROSSPOND)
        .into_iter()
        .map(|(seq, payload)| (seq, decoded(&payload).unwrap()))
        .collect()
}

fn said(op: &crosspond_contract::Op) -> forge_sync_protocol::Op {
    let crosspond_contract::Op::SendAbout { op, port, .. } = op else {
        panic!("{op:?} is no send");
    };
    assert_eq!(port, forge_sync_protocol::ForgeSync::ROLE);
    let envelope: Envelope = decoded(op).unwrap();
    decoded(&envelope.op).unwrap()
}

fn answer(host: &MockHost, ask: u64, answer: Answer) {
    let delivery = Delivery {
        to: LINK,
        seq: 1,
        result: Ok(abi::encode(&answer)),
    };
    let op = Op::Answered {
        local: LOCAL.into(),
        ask,
        delivery,
    };
    run(host, from_crosspond(), op).unwrap();
}

fn mirror(host: &MockHost) -> Mirror {
    let asked = Query::Mirror {
        local: LOCAL.into(),
    };
    match ForgeSync::query(&host.query(base()), asked).unwrap() {
        Reply::Mirror(Some(row)) => row,
        other => panic!("{other:?}"),
    }
}

fn pack_row(host: &MockHost, n: u64) -> Option<Pack> {
    match ForgeSync::query(&host.query(base()), Query::Pack { n }).unwrap() {
        Reply::Pack(row) => row,
        other => panic!("{other:?}"),
    }
}

fn mirror_op() -> Op {
    Op::Mirror {
        local: LOCAL.into(),
        link: LINK,
        repo: REPO.into(),
        hash: HashKind::Sha1,
    }
}

fn sync_op() -> Op {
    Op::Sync {
        local: LOCAL.into(),
    }
}

fn compare_op() -> Op {
    Op::Compare {
        local: LOCAL.into(),
    }
}

fn proven(name: &str, digit: char) -> Ref {
    Ref {
        name: name.into(),
        oid: oid(digit),
    }
}

fn code_of() -> Code {
    Code {
        blob: PACK,
        len: LEN,
    }
}

fn lines(request: &[u8]) -> Vec<String> {
    Reader::new(request)
        .filter_map(|pkt| match pkt.unwrap() {
            Pkt::Data(line) => Some(String::from_utf8(line.to_vec()).unwrap()),
            _ => None,
        })
        .map(|line| line.trim_end_matches("\0report-status").to_owned())
        .collect()
}

fn report(said: &[&str]) -> Vec<u8> {
    let mut out = Vec::new();
    for line in said {
        pktline::push(&mut out, format!("{line}\n").as_bytes());
    }
    out.extend_from_slice(pktline::flush());
    out
}

fn asked_pack(host: &MockHost, ask: u64) -> u64 {
    host.attempt(|| {
        <ForgeSync as ForgeSyncPeer>::pack(
            &host.exec(delivered()),
            &peer(),
            REPO.into(),
            vec![oid('a')],
            Vec::new(),
            ask,
        )
    })
    .unwrap()
}

fn told_packed(host: &MockHost, ask: u64) {
    host.attempt(|| {
        <ForgeSync as ForgeSyncPeer>::packed(&host.exec(delivered()), &peer(), ask, code_of())
    })
    .unwrap();
}

fn pushed(host: &MockHost) -> (u64, String, Option<BlobId>, Vec<String>) {
    let (seq, push) = sent_to(host, FORGE).remove(0);
    let forge_contract::Op::Push {
        repo,
        request,
        pack,
    } = decoded(&push).unwrap()
    else {
        panic!("forge was sent no push");
    };
    let mut commands = lines(&request);
    commands.sort();
    (seq, repo, pack, commands)
}

fn fetching(host: &MockHost, ask: u64) -> u64 {
    host.take_emitted();
    told_packed(host, ask);
    let sent = crosspond_ops(host);
    let (seq, crosspond_contract::Op::Request { blob, len, .. }) = &sent[0] else {
        panic!("{sent:?}");
    };
    assert_eq!((*blob, *len), (PACK, LEN));
    *seq
}

#[test]
fn a_mirror_is_made_by_the_names_holder_as_a_forge_repository_forge_sync_alone_writes() {
    let host = host();
    let refused = run(&host, signed(STRANGER), mirror_op()).unwrap_err();
    assert!(refused.message.contains("only the validators' vote"));
    run(&host, signed(HOLDER), mirror_op()).unwrap();
    let forge: Vec<forge_contract::Op> = sent_to(&host, FORGE)
        .into_iter()
        .map(|(_, payload)| decoded(&payload).unwrap())
        .collect();
    let [
        forge_contract::Op::Create { repo, hash },
        forge_contract::Op::Configure {
            repo: configured,
            settings,
        },
    ] = forge.as_slice()
    else {
        panic!("{forge:?}");
    };
    assert_eq!(repo, LOCAL);
    assert_eq!(*hash, HashKind::Sha1);
    assert_eq!(configured, LOCAL);
    assert!(settings.allow_force);
    assert!(settings.allow_delete);
    assert_eq!(mirror(&host).state, Syncing::Idle);
    let again = run(&host, signed(HOLDER), mirror_op()).unwrap_err();
    assert!(again.message.contains("exists already"));
}

#[test]
fn a_sync_walks_both_sides_a_page_at_a_time_pushing_each_pages_changes_with_its_own_pack() {
    let host = host();
    run(&host, signed(HOLDER), mirror_op()).unwrap();
    host.take_emitted();
    run(&host, signed(STRANGER), sync_op()).unwrap();
    let sent = crosspond_ops(&host);
    assert!(matches!(
        said(&sent[0].1),
        forge_sync_protocol::Op::Refs { after: None, .. }
    ));
    let busy = run(&host, signed(STRANGER), sync_op()).unwrap_err();
    assert!(busy.message.contains("only the validators' vote"));
    answer(
        &host,
        1,
        Answer::Refs {
            refs: vec![
                proven("refs/heads/feature", 'f'),
                proven("refs/heads/main", 'e'),
            ],
            next: Some("refs/heads/main".into()),
        },
    );
    assert_eq!(sent_to(&host, "scheduler").len(), 1);
    assert_eq!(
        mirror(&host).state,
        Syncing::Stepping {
            after: None,
            bound: Some("refs/heads/main".into())
        }
    );
    run(&host, signed(STRANGER), compare_op()).unwrap();
    let sent = crosspond_ops(&host);
    let forge_sync_protocol::Op::Pack {
        repo,
        wants,
        haves,
        ask,
    } = said(&sent[0].1)
    else {
        panic!("{sent:?}");
    };
    assert_eq!(repo, REPO);
    assert_eq!(wants, vec![oid('e'), oid('f')]);
    assert_eq!(haves, vec![oid('b')]);
    answer(&host, ask, Answer::Packing { n: 9 });
    assert!(matches!(
        mirror(&host).state,
        Syncing::Packing { n: Some(9), .. }
    ));
    let seq = fetching(&host, ask);
    replied(
        &host,
        CROSSPOND,
        seq,
        Outcome::Applied {
            output: abi::encode(&77u64),
        },
    );
    let landed = Op::Carried {
        local: LOCAL.into(),
        carried: Carried {
            request: 77,
            blob: PACK,
            state: Carrying::Received,
        },
    };
    run(&host, from_crosspond(), landed).unwrap();
    let (seq, repo, pack, commands) = pushed(&host);
    let zero = oid('0');
    assert_eq!((repo.as_str(), pack), (LOCAL, Some(PACK)));
    assert_eq!(
        commands,
        vec![
            format!("{zero} {} refs/heads/feature", oid('f')),
            format!("{} {} refs/heads/main", oid('b'), oid('e')),
        ]
    );
    let landing = run(&host, signed(HOLDER), sync_op()).unwrap_err();
    assert!(landing.message.contains("pushing a page"));
    let output = report(&["unpack ok", "ok refs/heads/feature", "ok refs/heads/main"]);
    replied(&host, FORGE, seq, Outcome::Applied { output });
    let sent = crosspond_ops(&host);
    assert!(matches!(
        said(&sent[0].1),
        forge_sync_protocol::Op::Refs { after: Some(after), .. } if after == "refs/heads/main"
    ));
    answer(
        &host,
        3,
        Answer::Refs {
            refs: vec![proven("refs/tags/v1", 'd')],
            next: None,
        },
    );
    run(&host, signed(STRANGER), compare_op()).unwrap();
    let (seq, repo, pack, commands) = pushed(&host);
    assert_eq!((repo.as_str(), pack), (LOCAL, None));
    assert_eq!(
        commands,
        vec![format!("{} {zero} refs/heads/old", oid('c'))]
    );
    let output = report(&["unpack ok", "ok refs/heads/old"]);
    replied(&host, FORGE, seq, Outcome::Applied { output });
    let synced = mirror(&host);
    assert_eq!(synced.state, Syncing::Idle);
    assert_eq!(synced.synced, Some(1));
}

#[test]
fn a_stuck_sync_restarts_under_a_fresh_ask_cancelling_its_fetch_and_late_answers_are_ignored() {
    let host = host();
    run(&host, signed(HOLDER), mirror_op()).unwrap();
    run(&host, signed(STRANGER), sync_op()).unwrap();
    let main = || Answer::Refs {
        refs: vec![proven("refs/heads/main", 'e')],
        next: None,
    };
    answer(&host, 1, main());
    run(&host, signed(STRANGER), compare_op()).unwrap();
    let seq = fetching(&host, 2);
    replied(
        &host,
        CROSSPOND,
        seq,
        Outcome::Applied {
            output: abi::encode(&77u64),
        },
    );
    let refused = run(&host, signed(STRANGER), sync_op()).unwrap_err();
    assert!(refused.message.contains("only the validators' vote"));
    run(&host, signed(HOLDER), sync_op()).unwrap();
    let sent = crosspond_ops(&host);
    assert!(matches!(
        sent[0].1,
        crosspond_contract::Op::Cancel { request: 77 }
    ));
    assert!(matches!(
        said(&sent[1].1),
        forge_sync_protocol::Op::Refs { after: None, .. }
    ));
    let restarted = Syncing::Reading {
        ask: 3,
        after: None,
    };
    assert_eq!(mirror(&host).state, restarted);
    let late = Op::Carried {
        local: LOCAL.into(),
        carried: Carried {
            request: 77,
            blob: PACK,
            state: Carrying::Received,
        },
    };
    run(&host, from_crosspond(), late).unwrap();
    answer(&host, 1, main());
    assert_eq!(mirror(&host).state, restarted);
    assert!(sent_to(&host, FORGE).is_empty());

    answer(&host, 3, main());
    run(&host, signed(STRANGER), compare_op()).unwrap();
    let seq = fetching(&host, 4);
    run(&host, signed(HOLDER), sync_op()).unwrap();
    let sent = crosspond_ops(&host);
    assert_eq!(sent.len(), 1, "a request not yet numbered is not cancelled");
    replied(
        &host,
        CROSSPOND,
        seq,
        Outcome::Applied {
            output: abi::encode(&78u64),
        },
    );
    let sent = crosspond_ops(&host);
    assert!(matches!(
        sent[0].1,
        crosspond_contract::Op::Cancel { request: 78 }
    ));
    assert!(matches!(
        mirror(&host).state,
        Syncing::Reading { ask: 5, .. }
    ));
    let stale = host.attempt(|| {
        <ForgeSync as ForgeSyncPeer>::packed(&host.exec(delivered()), &peer(), 2, code_of())
    });
    assert!(stale.unwrap_err().message.contains("asked no pack 2"));
}

#[test]
fn a_page_past_its_bound_or_out_of_name_order_fails_the_sync_and_a_pack_past_a_page_is_refused() {
    let host = host();
    run(&host, signed(HOLDER), mirror_op()).unwrap();
    run(&host, signed(STRANGER), sync_op()).unwrap();
    let many = (0..=PAGE)
        .map(|at| proven(&format!("refs/heads/b{at:03}"), 'e'))
        .collect();
    answer(
        &host,
        1,
        Answer::Refs {
            refs: many,
            next: None,
        },
    );
    assert!(matches!(
        mirror(&host).state,
        Syncing::Failed { why } if why.contains("past a page")
    ));
    run(&host, signed(STRANGER), sync_op()).unwrap();
    let unordered = vec![
        proven("refs/heads/main", 'e'),
        proven("refs/heads/feature", 'f'),
    ];
    answer(
        &host,
        2,
        Answer::Refs {
            refs: unordered,
            next: None,
        },
    );
    assert!(matches!(
        mirror(&host).state,
        Syncing::Failed { why } if why.contains("in name order")
    ));
    let asking = |repo: &str, wants: Vec<String>| {
        host.attempt(|| {
            <ForgeSync as ForgeSyncPeer>::pack(
                &host.exec(delivered()),
                &peer(),
                repo.into(),
                wants,
                Vec::new(),
                9,
            )
        })
    };
    let past = (0..=PAGE).map(|at| format!("{at:040x}")).collect();
    let refused = asking(REPO, past).unwrap_err();
    assert!(refused.message.contains("at most"));
    let unheld = asking("nowhere", vec![oid('a')]).unwrap_err();
    assert!(unheld.message.contains("no repository"));
}

#[test]
fn a_pack_told_under_a_number_this_network_never_asked_is_refused() {
    let host = host();
    let refused = host
        .attempt(|| {
            <ForgeSync as ForgeSyncPeer>::packed(&host.exec(delivered()), &peer(), 42, code_of())
        })
        .unwrap_err();
    assert!(refused.message.contains("asked no pack 42"));
}

#[test]
fn each_link_holds_one_live_pack_of_a_repository_and_a_newer_or_unpackable_one_lets_it_go() {
    let host = host();
    let first = asked_pack(&host, 5);
    assert_eq!(pack_row(&host, first).unwrap().state, Packing::Open);
    let built = |n| Op::Built { n, pack: code_of() };
    let refused = run(&host, signed(STRANGER), built(first)).unwrap_err();
    assert!(refused.message.contains("placed on"));
    run(&host, node(), built(first)).unwrap();
    let sent = crosspond_ops(&host);
    let crosspond_contract::Op::Offer { link, port, blobs } = &sent[0].1 else {
        panic!("{sent:?}");
    };
    assert_eq!(*link, LINK);
    assert_eq!(port, forge_sync_protocol::ForgeSync::ROLE);
    assert_eq!(*blobs, vec![(PACK, LEN)]);
    assert_eq!(
        said(&sent[1].1),
        forge_sync_protocol::Op::Packed {
            ask: 5,
            pack: code_of()
        }
    );
    let second = asked_pack(&host, 6);
    let sent = crosspond_ops(&host);
    let crosspond_contract::Op::Withdraw { blobs, .. } = &sent[0].1 else {
        panic!("{sent:?}");
    };
    assert_eq!(*blobs, vec![PACK]);
    assert_eq!(pack_row(&host, first), None);
    let third = asked_pack(&host, 7);
    assert!(
        crosspond_ops(&host).is_empty(),
        "an open pack offers nothing"
    );
    assert_eq!(pack_row(&host, second), None);
    let gone = run(&host, node(), built(second)).unwrap_err();
    assert!(gone.message.contains("no pack"));
    let why = "repository programs holds no such commit".to_owned();
    let unpackable = Op::Unpackable {
        n: third,
        why: why.clone(),
    };
    run(&host, node(), unpackable).unwrap();
    let sent = crosspond_ops(&host);
    assert_eq!(
        said(&sent[0].1),
        forge_sync_protocol::Op::Unpackable { ask: 7, why }
    );
    assert_eq!(pack_row(&host, third), None);
    asked_pack(&host, 8);
    assert!(crosspond_ops(&host).is_empty());
}

#[test]
fn refs_answer_forges_refs_a_page_at_a_time_after_a_ref_name() {
    let host = host();
    let page = |after: Option<&str>, limit| {
        host.attempt(|| {
            <ForgeSync as ForgeSyncPeer>::refs(
                &host.exec(delivered()),
                &peer(),
                LOCAL.into(),
                after.map(str::to_owned),
                limit,
            )
        })
        .unwrap()
    };
    let first = page(None, 2);
    assert_eq!(
        first.refs,
        vec![
            proven("refs/heads/main", 'b'),
            proven("refs/heads/old", 'c')
        ]
    );
    assert_eq!(first.next.as_deref(), Some("refs/heads/old"));
    let rest = page(first.next.as_deref(), 2);
    assert_eq!(rest.refs, vec![proven("refs/tags/v1", 'd')]);
    assert_eq!(rest.next, None);
}
