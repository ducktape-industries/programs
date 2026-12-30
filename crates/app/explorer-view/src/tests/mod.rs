//! A node the explorer reads, played by the fake host: a short chain, three accounts, one
//! validator and `programs`, each answered as the program would. The modules split the tests by
//! what they cover.
mod access;
mod days;
mod describe;
mod detail;
mod faces;
mod follow;
mod heads;
mod heard;
mod large_blocks;
mod late;
mod pages;
mod phone;
mod screens;
mod search;
mod sending;
mod sent;
mod transactions;
mod window;

pub(crate) use std::cell::RefCell;
pub(crate) use std::rc::Rc;

pub(crate) use crate::*;
pub(crate) use abi::BlobId;
pub(crate) use activity::Activity;
pub(crate) use identity_role::Contract as Identity;
pub(crate) use identity_role::{Known, Reference, Which};
pub(crate) use programs_role::Contract as Programs;
pub(crate) use programs_role::{Came, Course, Holder, Pending};
pub(crate) use validators_role::Contract as Valset;
pub(crate) use validators_role::Voter;
pub(crate) use validators_role::mock::Network as Validators;
pub(crate) use view::host::Error;
pub(crate) use view::methods::{
    BlobManifest, Block, BlockAsk, BlockRef, Capability, CarriedView, ChainBlock, ChainBlocks,
    ChainFacts, ChainHeads, ChainStatus, ChainTx, ChainTxs, ClipboardWrite, Description, FactsAsk,
    Head, HostRoute, HostSession, Located, Manifested, NodeStatus, Outcome, ProgramDescribe, Query,
    Receipt, Session, Tip, Tx, TxAsk, TxRef, Value,
};
pub(crate) use view::testing::TestAppContext;

pub(crate) const ADA: [u8; 32] = [1; 32];
pub(crate) const ADAS_PHONE: [u8; 32] = [3; 32];
pub(crate) const STRANGER: [u8; 32] = [2; 32];
pub(crate) const VALIDATOR: [u8; 32] = [9; 32];
pub(crate) const T0: u64 = 1_790_000_000_000;
const BUILDERS: u64 = 4;
/// the account of the program `release`, which the vote let put new code under every name
pub(crate) const RELEASE: u64 = 7;

pub(crate) fn renamed(channel: &str, text: &str) -> Vec<u8> {
    borsh::to_vec(&chat::Op::RenameChannel {
        channel_id: channel.into(),
        name: text.into(),
    })
    .unwrap()
}

pub(crate) fn tx(seed: u8, signer: [u8; 32], target: &str, payload: Vec<u8>) -> Tx {
    Tx {
        hash: [seed; 32],
        signer: signer.to_vec(),
        anchor: Tip {
            height: 10,
            id: [10; 32],
        },
        target: target.into(),
        size: payload.len() as u32,
        payload: Some(payload),
        receipt: None,
    }
}

pub(crate) fn receipt(
    program: &str,
    refused: Option<(&str, &str)>,
    nested: Vec<Receipt>,
) -> Receipt {
    let outcome = match refused {
        None => Outcome::Applied { output: Vec::new() },
        Some((code, message)) => Outcome::Rejected(Error {
            code: code.into(),
            message: message.into(),
        }),
    };
    Receipt {
        program: program.into(),
        outcome,
        events: Vec::new(),
        nested,
    }
}

pub(crate) fn chain(tip: u64) -> Vec<Block> {
    (0..=tip)
        .map(|height| Block {
            height,
            id: [(height as u8).wrapping_add(100); 32],
            parent: [(height as u8).wrapping_add(99); 32],
            time: T0 + height * 1000,
            epoch: height / 10,
            proposer: Some(VALIDATOR.to_vec()),
            txs: match height {
                11 => vec![
                    Tx {
                        receipt: Some(receipt(
                            "chat",
                            None,
                            vec![receipt(
                                "notify",
                                None,
                                vec![receipt(
                                    "mail",
                                    Some(("capacity", "the inbox is full")),
                                    Vec::new(),
                                )],
                            )],
                        )),
                        ..tx(0xa1, ADA, "chat", renamed("design", "hello there"))
                    },
                    tx(
                        0xc3,
                        ADA,
                        "chat",
                        renamed(&chat::dm_channel_id(7, 3), "ping"),
                    ),
                ],
                12 => vec![Tx {
                    receipt: Some(receipt(
                        "mystery",
                        Some(("unauthorized", "not a member")),
                        Vec::new(),
                    )),
                    ..tx(0xb2, STRANGER, "mystery", vec![1, 2, 3, 4])
                }],
                _ => Vec::new(),
            },
        })
        .collect()
}

pub(crate) fn listed(block: &Block, most: u32) -> Block {
    Block {
        txs: block.txs.iter().map(|tx| capped(tx, most)).collect(),
        ..block.clone()
    }
}

fn capped(tx: &Tx, most: u32) -> Tx {
    let within = tx.size <= most;
    Tx {
        payload: tx.payload.clone().filter(|_| within),
        ..tx.clone()
    }
}

fn located(chain: &[Block], ask: TxAsk) -> Option<Located> {
    chain.iter().find_map(|block| {
        let position = match ask.tx {
            TxRef::At { height, position } => (block.height == height).then_some(position)?,
            TxRef::Hash(hash) => block.txs.iter().position(|tx| tx.hash == hash)? as u32,
        };
        let tx = block.txs.get(position as usize)?;
        Some(Located {
            height: block.height,
            position,
            time: block.time,
            tx: capped(tx, ask.most),
        })
    })
}

pub(crate) fn serve(cx: &TestAppContext, chain: impl Fn() -> Vec<Block> + Clone + 'static) {
    let host = cx.host();
    let held = chain.clone();
    host.handle::<ChainFacts>(move |ask| Ok(rig::facts_page(&held(), &ask)));
    let held = chain.clone();
    host.handle::<ChainTxs>(move |range| Ok(rig::tx_page(&held(), &range)));
    let held = chain.clone();
    host.handle::<ChainBlock>(move |ask| {
        let held = held();
        let found = match ask.by {
            BlockRef::Height(height) => held.get(height as usize),
            BlockRef::Id(id) => held.iter().find(|block| block.id == id),
        };
        Ok(found.map(|block| listed(block, ask.most)))
    });
    host.handle::<ChainTx>(move |ask| Ok(located(&chain(), ask)));
}

pub(crate) type Asked = Rc<RefCell<Vec<view::methods::TxRange>>>;

pub(crate) fn answer_once(
    cx: &TestAppContext,
    chain: impl Fn() -> Vec<Block> + 'static,
    page: u32,
) -> Asked {
    let asked: Asked = Rc::new(RefCell::new(Vec::new()));
    let seen = asked.clone();
    cx.host().handle::<ChainTxs>(move |range| {
        let repeated = seen.borrow().contains(&range);
        assert!(
            !repeated,
            "chain.txs asked {range:?} again while its rows are still wanted, so the list reads it again and again"
        );
        seen.borrow_mut().push(range.clone());
        let clamped = view::methods::TxRange {
            limit: range.limit.min(page),
            ..range
        };
        Ok(rig::tx_page(&chain(), &clamped))
    });
    asked
}

pub(crate) fn name(cx: &TestAppContext, id: &str) -> Option<String> {
    match cx.find(id) {
        Some(view::wire::Node::Container(row)) => row
            .interactivity
            .as_ref()
            .unwrap()
            .aria
            .label
            .clone()
            .map(String::from),
        other => panic!("no row {id}: {other:?}"),
    }
}

pub(crate) fn status(height: u64) -> NodeStatus {
    NodeStatus {
        chain_id: "test#1".into(),
        block_time_ms: 1000,
        epoch_length: 10,
        height,
        epoch: (height + 1) / 10,
        ..NodeStatus::default()
    }
}

pub(crate) fn account(number: u64, name: &str, control: identity::Control) -> identity::Account {
    identity::Account {
        number,
        card: identity::Card {
            name: name.into(),
            avatar: None,
            bio: None,
            updated_at: 0,
        },
        control,
    }
}

fn device(key: [u8; 32], label: &str) -> identity::Key {
    identity::Key {
        scheme: abi::Scheme::Ed25519,
        key: key.to_vec(),
        label: Some(label.into()),
        added_at: 0,
    }
}

pub(crate) fn ada() -> identity::Account {
    let keys = vec![device(ADA, "laptop")];
    account(3, "Ada", identity::Control::User { keys })
}

pub(crate) fn ada_with_a_phone() -> identity::Account {
    let keys = vec![device(ADA, "laptop"), device(ADAS_PHONE, "phone")];
    account(3, "Ada", identity::Control::User { keys })
}

pub(crate) fn scout() -> identity::Account {
    account(
        5,
        "Scout",
        identity::Control::Program {
            script: None,
            manager: 3,
            category: identity::Category::Agent,
            life: identity::Life::Suspended { keys: Vec::new() },
        },
    )
}

pub(crate) fn forge() -> identity::Account {
    account(
        6,
        "forge",
        identity::Control::System {
            program: "forge".into(),
        },
    )
}
pub(crate) fn gone() -> identity::Account {
    account(
        13,
        "Gone",
        identity::Control::Program {
            script: None,
            manager: 3,
            category: identity::Category::Agent,
            life: identity::Life::Revoked,
        },
    )
}

pub(crate) fn holder(signer: &[u8]) -> Option<u64> {
    (signer == ADA || signer == ADAS_PHONE).then_some(3)
}

fn whole<T>(items: Vec<T>) -> activity::PageResponse<T> {
    activity::PageResponse {
        height: 1,
        items,
        next: None,
    }
}

fn page_of(
    frames: impl Iterator<Item = activity::Frame>,
    asked: &activity::PageRequest,
) -> activity::PageResponse<activity::Frame> {
    let key = |frame: &activity::Frame| {
        let height = (u64::MAX - frame.height).to_be_bytes();
        let position = (u32::MAX - frame.position).to_be_bytes();
        [&height[..], &position[..]].concat()
    };
    let after = |frame: &activity::Frame| asked.after.as_ref().is_none_or(|at| key(frame) > *at);
    let mut frames = frames.filter(after);
    let items: Vec<activity::Frame> = frames.by_ref().take(asked.limit() as usize).collect();
    let next = frames.next().and(items.last()).map(key);
    activity::PageResponse {
        height: 1,
        items,
        next,
    }
}

fn sent_of(frame: activity::Frame) -> abi::open::Open<activity::Sent> {
    let sent = activity::Sent {
        height: frame.height,
        position: frame.position,
        time: frame.time,
        program: frame.target,
        applied: frame.applied,
    };
    sent.into()
}

fn days_of(times: impl Iterator<Item = u64>) -> Vec<abi::open::Open<activity::Day>> {
    let mut days = std::collections::BTreeMap::new();
    for time in times {
        let hour = time / 3_600_000;
        let hours: &mut [u32; 24] = days.entry(hour / 24).or_default();
        hours[(hour % 24) as usize] += 1;
    }
    let days = days.into_iter().rev();
    days.map(|(day, hours)| activity::Day { day, hours }.into())
        .collect()
}

pub(crate) fn index(cx: &TestAppContext, chain: impl Fn() -> Vec<Block> + 'static) {
    index_holding(cx, chain, |_| false);
}

pub(crate) fn index_holding(
    cx: &TestAppContext,
    chain: impl Fn() -> Vec<Block> + 'static,
    is_held: impl Fn(&activity::Query) -> bool + 'static,
) {
    cx.host().handle_or_hold::<Query<Activity>>(move |query| {
        if is_held(&query) {
            return None;
        }
        let frames = chain().into_iter().rev().flat_map(|block| {
            let txs = block.txs.into_iter().enumerate().rev();
            txs.map(move |(position, tx)| {
                let frame = activity::Frame {
                    height: block.height,
                    position: position as u32,
                    time: block.time,
                    signer: tx.signer.clone(),
                    target: tx.target,
                    applied: tx
                        .receipt
                        .as_ref()
                        .is_none_or(|run| matches!(run.outcome, Outcome::Applied { .. })),
                };
                (holder(&tx.signer), frame)
            })
        });
        Some(Ok(match query {
            activity::Query::Acted {
                account,
                page: asked,
            } => {
                let acted = frames
                    .filter(|(holder, _)| *holder == Some(account))
                    .map(|(_, frame)| frame);
                activity::Reply::Frames(page_of(acted, &asked))
            }
            activity::Query::UsedBy { accounts } => {
                let mut used: Vec<activity::Used> = Vec::new();
                for (holder, frame) in frames {
                    let Some(account) = holder.filter(|holder| accounts.contains(holder)) else {
                        continue;
                    };
                    let counted = used
                        .iter_mut()
                        .find(|used| (used.account, &used.program) == (account, &frame.target));
                    match counted {
                        Some(used) => used.frames += 1,
                        None => used.push(activity::Used {
                            account,
                            program: frame.target,
                            frames: 1,
                        }),
                    }
                }
                used.sort_by(|a, b| (a.account, &a.program).cmp(&(b.account, &b.program)));
                activity::Reply::UsedBy(used)
            }
            activity::Query::Days { account, page } => {
                let acted = frames.filter(|(holder, _)| *holder == Some(account));
                let days = days_of(acted.map(|(_, frame)| frame.time));
                activity::Reply::Days(whole(
                    days.into_iter().take(page.limit() as usize).collect(),
                ))
            }
            activity::Query::SentTo {
                account,
                program,
                page: asked,
            } => {
                let sent = frames
                    .filter(|(holder, _)| *holder == Some(account))
                    .map(|(_, frame)| frame)
                    .filter(|frame| frame.target == program);
                activity::Reply::Sent(page_of(sent, &asked).map(sent_of))
            }
            activity::Query::SentAt {
                account,
                height,
                position,
            } => {
                let mut acted = frames
                    .filter(|(holder, _)| *holder == Some(account))
                    .map(|(_, frame)| frame);
                let sent = acted.find(|frame| (frame.height, frame.position) == (height, position));
                activity::Reply::SentAt(sent.map(sent_of))
            }
            other => panic!("unexpected activity query: {other:?}"),
        }))
    });
}

pub(crate) fn accounts(cx: &TestAppContext, accounts: Vec<identity::Account>) {
    cx.host().handle::<Query<Identity>>(recorded(accounts));
}

pub(crate) fn recorded(
    accounts: Vec<identity::Account>,
) -> impl Fn(identity_role::Query) -> Result<identity_role::Reply, view::host::Error> {
    let release = identity::Control::System {
        program: "release".into(),
    };
    let release = [account(RELEASE, "release", release)];
    move |query| {
        if let identity_role::Query::Find {
            which: Which::Every,
            page,
        } = &query
        {
            let after = page.after.as_ref().map_or(0, |after| after[0] as usize);
            let rest = accounts.iter().skip(after);
            let items: Vec<_> = rest
                .take(page.limit() as usize)
                .map(|account| abi::open::Open::of(&Known::of(account)))
                .collect();
            let next = after + items.len();
            let next = (next < accounts.len()).then(|| vec![next as u8]);
            return Ok(identity_role::Reply::Listed(identity_role::KnownPage {
                accounts: identity_role::PageRows { items, next },
                all: None,
            }));
        }
        if let identity_role::Query::Refuses { pairs, .. } = &query {
            return Ok(identity_role::Reply::Refuses(vec![false; pairs.len()]));
        }
        let is_of_a_program = matches!(
            &query,
            identity_role::Query::Who { are } if matches!(are.as_slice(), [Reference::Program(_)])
        );
        let answer = match is_of_a_program {
            true => identity_role::mock::held(&release, &query),
            false => identity_role::mock::held(&accounts, &query),
        };
        Ok(answer.unwrap_or_else(|| panic!("unexpected identity query: {query:?}")))
    }
}

pub(crate) fn node(cx: &mut TestAppContext, tip: Rc<RefCell<u64>>) {
    let host = cx.host();
    let head = tip.clone();
    host.handle::<ChainStatus>(move |()| Ok(status(*head.borrow())));
    let head = tip.clone();
    index(cx, move || chain(*head.borrow()));
    serve(cx, move || chain(*tip.borrow()));
    accounts(cx, vec![ada(), scout(), forge(), gone()]);
    validates(cx, Vec::new());
    respond(cx);
    describes(cx);
    manifests(cx);
}

pub(crate) fn validates(cx: &TestAppContext, voters: Vec<Voter>) {
    let network = Validators {
        voters,
        ..Validators::of([VALIDATOR.to_vec()])
    };
    cx.host()
        .handle::<Query<Valset>>(move |query| network.answer(query));
}

fn manifest(name: &str, capabilities: Vec<Capability>) -> view::wire::manifest::Manifest {
    view::wire::manifest::Manifest {
        wire_id: "0123abcd".into(),
        name: name.into(),
        description: format!("{name}, as the suite plays it."),
        capabilities,
        min_width: 480,
        targets: vec!["chat".into()],
        icon: "icons/chat.svg".into(),
        tint: Tint::Blue,
        width: None,
    }
}

fn every_view_names_link_twice(cx: &TestAppContext) {
    cx.host().handle::<BlobManifest>(|_| {
        let named = vec![Capability::Link, Capability::Clock, Capability::Link];
        Ok(Some(Manifested {
            size: 2_400_000,
            view: Some(CarriedView {
                size: 1_900_000,
                manifest: Some(manifest("Chat", named)),
            }),
        }))
    });
}

pub(crate) fn manifests(cx: &TestAppContext) {
    cx.host().handle::<BlobManifest>(|id| {
        Ok(match id.as_str() {
            CHAT_CODE => Some(Manifested {
                size: 2_400_000,
                view: Some(CarriedView {
                    size: 1_900_000,
                    manifest: Some(manifest(
                        "Chat",
                        vec![
                            Capability::Chain,
                            Capability::Program,
                            Capability::Op,
                            Capability::Clipboard,
                            Capability::Notify,
                            Capability::Store,
                        ],
                    )),
                }),
            }),
            IDENTITY_CODE => Some(Manifested {
                size: 130_000,
                view: None,
            }),
            EXPLORER_CODE => Some(Manifested {
                size: 1_200_000,
                view: Some(CarriedView {
                    size: 1_200_000,
                    manifest: Some(manifest(
                        "Explorer",
                        vec![Capability::Chain, Capability::Clock],
                    )),
                }),
            }),
            _ => None,
        })
    });
}

pub(crate) const CHAT_CODE: &str =
    "sha256:abababababababababababababababababababababababababababababababab";
pub(crate) const IDENTITY_CODE: &str =
    "sha256:cdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcd";
pub(crate) const EXPLORER_CODE: &str =
    "sha256:efefefefefefefefefefefefefefefefefefefefefefefefefefefefefefefef";

pub(crate) const STAMP: &str = "4cd69803b2faa3996ce1ddadbbc9b1d6e7641133";

/// Chat's code names the commit it was built from, and identity's holds another section alone.
fn carry_their_sections(cx: &TestAppContext) {
    let source = abi::encode(&programs_role::Source {
        repo: "programs".into(),
        commit: STAMP.into(),
    });
    let host = cx.host();
    host.carries(::program::source::SECTION, &[("chat", &source)]);
    host.carries(::program::schema::SECTION, &[("identity", &[])]);
}

pub(crate) fn changing(pending: &[Pending]) -> programs_role::Reply {
    let courses = pending.iter().cloned().map(|pending| Course {
        height: pending.height,
        change: pending.change,
        by: pending.by,
        asked: None,
        source: None,
        came: Came::Waits { after: Vec::new() },
    });
    let items = courses.map(|course| abi::open::Open::of(&course)).collect();
    programs_role::Reply::Changes {
        as_one: false,
        page: programs_role::PageRows { items, next: None },
    }
}

/// These names as programs answers of them.
pub(crate) fn named(
    names: Vec<String>,
    holder: impl Fn(&str) -> Holder,
    hooks: &[String],
) -> programs_role::Reply {
    let named = names.into_iter().map(|name| {
        abi::open::Open::of(&programs_role::UnderName {
            holder: Some(holder(&name)),
            hears_all: hooks.contains(&name),
            ..programs_role::UnderName::unheld(name)
        })
    });
    programs_role::Reply::Names(named.collect())
}

pub(crate) fn entry(program: &str, code: u8) -> programs::Entry {
    programs::Entry {
        program: program.into(),
        code: BlobId::Sha256([code; 32]),
        params: vec![1, 2, 3],
    }
}

pub(crate) fn respond(cx: &mut TestAppContext) {
    programs_with(
        cx,
        vec![entry("chat", 0xab), entry("identity", 0xcd)],
        vec![programs::View {
            name: "explorer".into(),
            view: BlobId::Sha256([0xef; 32]),
        }],
        vec![programs::Pending {
            height: 120,
            change: programs::Change::Remove("forge".into()),
            by: None,
        }],
    );
}

pub(crate) fn programs_with(
    cx: &TestAppContext,
    programs: Vec<programs::Entry>,
    views: Vec<programs::View>,
    scheduled: Vec<programs::Pending>,
) {
    programs_hooking(cx, programs, views, scheduled, Vec::new(), None);
}

fn fill_the_roles(cx: &TestAppContext) {
    for (role, program) in [
        (abi::role::PROGRAMS, programs::PROGRAM),
        (abi::role::VALIDATORS, valset::PROGRAM),
        (abi::role::IDENTITY, identity::PROGRAM),
        (abi::role::BLOBS, "blobs"),
        (abi::role::AWAITS, "awaits"),
        (abi::role::EGRESS, "egress"),
        (abi::role::HALO, "halo"),
        (abi::role::CROSSPOND, "crosspond"),
    ] {
        cx.host().fills(role, Some(program));
    }
}

pub(crate) fn programs_hooking(
    cx: &TestAppContext,
    programs: Vec<programs::Entry>,
    views: Vec<programs::View>,
    scheduled: Vec<programs::Pending>,
    hooks: Vec<String>,
    keeps_rooms: Option<&str>,
) {
    fill_the_roles(cx);
    cx.host().fills(rooms_trait::NAME, keeps_rooms);
    carry_their_sections(cx);
    cx.host().handle::<Query<Programs>>(move |query| {
        Ok(match query {
            programs_role::Query::Roster => programs_role::Reply::Roster {
                height: 1,
                programs: programs.clone(),
                views: views.clone(),
            },
            programs_role::Query::Changes { .. } => changing(&scheduled),
            programs_role::Query::Program(name) => programs_role::Reply::Program {
                height: 1,
                entry: programs.iter().find(|entry| entry.program == name).cloned(),
            },
            programs_role::Query::Names { names, .. } => {
                let holder = |name: &str| match name {
                    "chat" | "forge" | "crosspond" | "release" => Holder::Account(3),
                    "explorer" => Holder::Group(BUILDERS),
                    _ => Holder::Vote,
                };
                named(names, holder, &hooks)
            }
            programs_role::Query::MayUpdate { account } => {
                programs_role::Reply::MayUpdate((account == RELEASE).then_some(true))
            }
            other => panic!("unexpected query: {other:?}"),
        })
    });
    cx.host()
        .handle::<Query<ownership_role::Contract>>(|query| {
            let ownership_role::Query::GroupWith {
                of: ownership_role::WhichGroup::Number(id),
                ..
            } = query
            else {
                panic!("unexpected query: {query:?}");
            };
            let builders = abi::open::Open::of(&ownership_role::Grouped {
                id,
                name: "Builders".into(),
                manager: ownership_role::Party::Account(3),
                members: ownership_role::PageRows {
                    items: vec![3, 5],
                    next: None,
                },
            });
            Ok(ownership_role::Reply::GroupWith(Some(builders)))
        });
}

pub(crate) fn ready() -> (TestAppContext, Rc<RefCell<u64>>) {
    let mut cx = TestAppContext::new();
    let tip = Rc::new(RefCell::new(12));
    node(&mut cx, tip.clone());
    cx.open::<Explorer>();
    cx.run_until_parked();
    (cx, tip)
}

pub(crate) fn describes(cx: &mut TestAppContext) {
    fn with<T: borsh::BorshDeserialize>(
        op: &[u8],
        describe: fn(&T) -> Description,
    ) -> Option<Description> {
        borsh::from_slice(op).ok().map(|op| describe(&op))
    }
    cx.host().handle::<ProgramDescribe>(|(program, op)| {
        Ok(match program.as_str() {
            "chat" | chat::PROGRAM => with(&op, chat::describe),
            forge::PROGRAM => with(&op, forge::describe),
            "identity" => with(&op, identity::describe),
            "valset" => with(&op, valset::describe),
            programs::PROGRAM => with(&op, programs::describe),
            _ => None,
        })
    });
}

pub(crate) fn heavy(cx: &mut TestAppContext) -> Asked {
    let tip = WINDOW as u64;
    let chain: Vec<Block> = (0..=tip)
        .map(|height| {
            let seed = (height % 250) as u8;
            let mut tx = if height == tip {
                let push = forge::Op::Push {
                    repo: "app".into(),
                    request: vec![0x50; 1 << 20],
                    pack: None,
                };
                tx(0xfe, ADA, forge::PROGRAM, borsh::to_vec(&push).unwrap())
            } else {
                let text = format!("message {height}");
                tx(seed, ADA, chat::PROGRAM, renamed("design", &text))
            };
            tx.hash[..8].copy_from_slice(&height.to_le_bytes());
            Block {
                height,
                id: [seed; 32],
                parent: [seed.wrapping_sub(1); 32],
                time: T0 + height * 1000,
                epoch: height / 10,
                proposer: Some(VALIDATOR.to_vec()),
                txs: vec![tx],
            }
        })
        .collect();
    let host = cx.host();
    host.handle::<ChainStatus>(move |()| Ok(status(tip)));
    let indexed = chain.clone();
    index(cx, move || indexed.clone());
    let answered = chain.clone();
    serve(cx, move || chain.clone());
    accounts(cx, vec![ada()]);
    validates(cx, Vec::new());
    respond(cx);
    describes(cx);
    manifests(cx);
    answer_once(cx, move || answered.clone(), u32::MAX)
}

pub(crate) fn quiet_host(cx: &TestAppContext) {
    fill_the_roles(cx);
    let host = cx.host();
    host.never::<ChainStatus>();
    host.never::<ChainFacts>();
    host.never::<ChainTxs>();
    host.never::<ChainTx>();
    host.never::<Query<Identity>>();
    host.never::<Query<Valset>>();
    host.never::<Query<Programs>>();
    host.never::<Query<ownership_role::Contract>>();
    host.never::<Query<Activity>>();
    host.never::<ProgramDescribe>();
    host.never::<BlobManifest>();
}
