use super::Live;
use super::*;
use crate::village_data::Standing;
use crate::{
    resident::{self, FrameRef, RIG, SeatId},
    town_assets,
};
use files::{BlobId, Node};
use std::{cell::RefCell, rc::Rc};
use view::prelude::*;
use view::testing::{FakeHost, TestAppContext};

fn scope() -> Scope {
    Scope {
        network: "foreign#12345678".into(),
        viewer: 7,
        signer: "key".into(),
    }
}
fn agent(account: u64) -> Agent {
    Agent {
        account,
        name: format!("display{account}"),
        manager: 1,
        standing: Standing::Active,
        configuration_problem: None,
        current: None,
        conversations: vec![],
    }
}
fn live(accounts: &[u64]) -> Live {
    let mut l = Live::default();
    l.set_scope(Some(scope()));
    l.members(&accounts.iter().copied().map(agent).collect::<Vec<_>>());
    l
}
fn stamp(account: u64, id: u8) -> Stamp {
    Stamp {
        path: format!("/home/real{account}/town/resident.json"),
        file: BlobId::Sha256([id; 32]),
        size: 200,
    }
}
fn manifest(account: u64, seat: Option<SeatId>) -> Manifest {
    Manifest {
        format_version: 1,
        owner: account,
        role: resident::Role::Resident,
        mode: resident::Mode::Still,
        rig: RIG.into(),
        idle_down: FrameRef {
            sha256: "ab".repeat(32),
            bytes: 100,
        },
        greeting: Some("Authored, not a status".into()),
        seat,
    }
}
fn metadata(account: u64) -> Checked {
    Checked::Metadata {
        stamp: stamp(account, 1),
        manifest: manifest(account, None),
    }
}
#[test]
fn burst_coalesces_failed_stamp_is_sticky_until_changed_or_forced() {
    let mut l = live(&[9]);
    let r = l.begin().unwrap();
    for _ in 0..99 {
        l.invalidate(false);
    }
    l.finish(&r, Ok(Checked::Failed(stamp(9, 1), "bad metadata".into())));
    let next = l.begin().unwrap();
    assert!(matches!(&next.work,Work::Check{previous:Some(s),force:false} if s==&stamp(9,1)));
    l.finish(&next, Ok(Checked::Unchanged));
    assert_eq!(l.error(9), Some("bad metadata"));
    assert!(l.begin().is_none());
    l.invalidate(true);
    assert!(matches!(
        l.begin().unwrap().work,
        Work::Check { force: true, .. }
    ));
}
#[test]
fn repeated_membership_never_reloads_and_removal_scope_and_ticket_reject_stale() {
    let mut l = live(&[9]);
    let old = l.begin().unwrap();
    l.members(&[]);
    l.members(&[agent(9)]);
    let new = l.begin().unwrap();
    assert!(!l.finish(&old, Ok(metadata(9))));
    assert!(l.finish(&new, Ok(Checked::Missing)));
    for _ in 0..200 {
        l.members(&[agent(9)]);
    }
    assert!(l.begin().is_none());
    l.invalidate(false);
    let old = l.begin().unwrap();
    let mut next = scope();
    next.signer = "other".into();
    l.set_scope(Some(next));
    l.members(&[agent(9)]);
    assert!(!l.finish(&old, Ok(metadata(9))));
    assert!(l.metadata(9).is_none());
    assert!(l.plan().provisional());
    l.set_scope(None);
    l.members(&[agent(9)]);
    assert!(l.begin().is_none());
    assert!(l.plan().placements.is_empty());
}
#[test]
fn resident_membership_excludes_revoked_but_not_suspended_and_has_no_walker_input() {
    let mut l = live(&[1, 2]);
    let mut revoked = agent(1);
    revoked.standing = Standing::Revoked;
    let mut suspended = agent(2);
    suspended.standing = Standing::Suspended;
    l.members(&[revoked, suspended]);
    assert_eq!(l.rows.keys().copied().collect::<Vec<_>>(), vec![2]);
    let first = l.begin().unwrap();
    l.finish(&first, Ok(Checked::Missing));
    let before = l.plan();
    l.members(&[agent(2)]);
    assert_eq!(l.plan(), before);
    assert!(l.begin().is_none());
}

#[derive(Clone)]
struct Fixture {
    manifest: Vec<u8>,
    id: u8,
    changed_id: bool,
    user: bool,
    owner: u64,
    public: bool,
    symlink: bool,
    bad_snapshot: bool,
    reads: usize,
    gets: usize,
}
fn fixture(seat: Option<SeatId>, _unused: bool) -> Fixture {
    Fixture {
        manifest: serde_json::to_vec(&manifest(9, seat)).unwrap(),
        id: 1,
        changed_id: false,
        user: false,
        owner: 9,
        public: false,
        symlink: false,
        bad_snapshot: false,
        reads: 0,
        gets: 0,
    }
}

fn install(host: &FakeHost, state: Rc<RefCell<Fixture>>) {
    let f = state.clone();
    host.handle::<Query<identity::Identity>>(move |q| match q {
        identity::Query::Get { number } => Ok(identity::Reply::Account(Some(identity::Account {
            number,
            card: identity::Card {
                name: format!("real{number}"),
                avatar: None,
                bio: None,
                updated_at: 0,
            },
            control: if f.borrow().user {
                identity::Control::User { keys: vec![] }
            } else {
                identity::Control::Program {
                    category: identity::Category::Agent,
                    life: identity::Life::Active { keys: vec![] },
                    manager: 1,
                    script: None,
                }
            },
        }))),
        _ => panic!(),
    });
    let f = state.clone();
    host.handle::<Query<files::Files>>(move |q| {
        let mut f = f.borrow_mut();
        match q {
            files::Query::Stat { path, at } => {
                let is_file = path.ends_with(".json");
                let snapshot = if f.bad_snapshot && at.is_some() {
                    BlobId::Sha256([99; 32])
                } else {
                    BlobId::Sha256([2; 32])
                };
                Ok(files::Reply::Stat {
                    snapshot: Some(snapshot),
                    entry: Some(files::EntryInfo {
                        path,
                        node: if f.symlink && !is_file {
                            Node::Symlink {
                                target: "/home/elsewhere".into(),
                            }
                        } else if is_file {
                            Node::File {
                                file: BlobId::Sha256(
                                    [if f.changed_id && at.is_some() {
                                        f.id + 1
                                    } else {
                                        f.id
                                    }; 32],
                                ),
                                size: f.manifest.len() as u64,
                                exec: false,
                            }
                        } else {
                            Node::Dir {
                                tree: BlobId::Sha256([3; 32]),
                                entries: 1,
                            }
                        },
                        meta: BTreeMap::new(),
                    }),
                })
            }
            files::Query::Owner { .. } => {
                Ok(files::Reply::Owner(Some(files::Party::Account(f.owner))))
            }
            files::Query::Guarded { .. } => {
                Ok(files::Reply::Guarded(Some("/home/real9/town".into())))
            }
            files::Query::Read {
                path,
                at,
                offset,
                len,
            } => {
                assert_eq!(path, "/home/real9/town/resident.json");
                assert_eq!(at, Some(BlobId::Sha256([2; 32])));
                assert_eq!(offset, 0);
                assert_eq!(len, 4097);
                f.reads += 1;
                Ok(files::Reply::Contents(files::Contents {
                    snapshot: BlobId::Sha256([2; 32]),
                    size: f.manifest.len() as u64,
                    offset: 0,
                    bytes: f.manifest.clone(),
                    eof: true,
                }))
            }
            _ => panic!("unexpected files query: {q:?}"),
        }
    });
    let f = state.clone();
    host.handle::<Query<ownership::Ownership>>(move |_| {
        let f = f.borrow();
        Ok(ownership::Reply::Policy(Some(ownership::Policy {
            id: 1,
            owner: ownership::Party::Account(9),
            name: "owner".into(),
            write: if f.public {
                ownership::Writers::Anyone
            } else {
                ownership::Writers::Owner
            },
            retired: false,
            switched_to: None,
        })))
    });
    host.handle::<view::methods::BlobGet>(move |_| {
        let mut f = state.borrow_mut();
        f.gets += 1;
        Ok(None)
    });
}
#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Probe {
    #[serde(skip)]
    result: Option<Result<Checked, String>>,
    #[serde(skip)]
    task: Option<Task<()>>,
    #[serde(skip)]
    tasks: Vec<Option<Task<()>>>,
}
impl View for Probe {
    const NAME: &'static str = "Resident probe";
    const CAPABILITIES: &'static [Capability] = &[Capability::Program, Capability::Blob];
}
impl Render for Probe {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}
fn run(cx: &mut TestAppContext, r: Request) -> Entity<Probe> {
    let p = cx.open::<Probe>();
    cx.update(&p, |p, _, cx| {
        let host = cx.host();
        p.task = Some(cx.spawn(async move |this, cx| {
            let result = r.execute(&host).await;
            let _ = this.update(cx, |this, cx| {
                this.result = Some(result);
                cx.notify();
            });
        }));
    });
    cx.run_until_parked();
    p
}
fn take(cx: &mut TestAppContext, p: &Entity<Probe>) -> Result<Checked, String> {
    cx.update(p, |p, _, _| p.result.take().expect("completed"))
}
#[test]
fn owner_guard_symlink_snapshot_and_nonagent_are_fail_closed_before_blob_fetch() {
    for mode in 0..6 {
        let mut cx = TestAppContext::new();
        let mut f = fixture(Some(SeatId::Workshop), false);
        match mode {
            0 => f.owner = 17,
            1 => f.public = true,
            2 => f.symlink = true,
            3 => f.bad_snapshot = true,
            4 => f.user = true,
            5 => f.changed_id = true,
            _ => unreachable!(),
        };
        let state = Rc::new(RefCell::new(f));
        install(&cx.host(), state.clone());
        let mut l = live(&[9]);
        let r = l.begin().unwrap();
        let p = run(&mut cx, r.clone());
        l.finish(&r, take(&mut cx, &p));
        assert!(l.error(9).is_some(), "mode{mode}");
        assert!(l.metadata(9).is_none());
        assert_eq!(state.borrow().gets, 0);
    }
}
#[test]
fn role_path_is_authoritative_sibling_and_rejects_traversal() {
    assert_eq!(
        town_assets::Role::Resident.path("real9").unwrap(),
        "/home/real9/town/resident.json"
    );
    for name in ["", "..", "x/y", "x\\y", "bad\nname"] {
        assert!(town_assets::Role::Resident.path(name).is_err());
    }
}

#[test]
fn four_resident_tasks_max_and_every_overflow_metadata_row_is_checked() {
    let mut l = live(&(1..=50).collect::<Vec<_>>());
    let mut requests = Vec::new();
    for _ in 0..4 {
        requests.push(l.begin().unwrap());
    }
    assert!(l.begin().is_none());
    let first = requests.remove(0);
    l.finish(&first, Ok(Checked::Missing));
    let next = l.begin().unwrap();
    assert_eq!(next.identity.account, 5);
    // Completion order cannot become the slot authority.
    for r in requests.iter().rev() {
        l.finish(r, Ok(Checked::Missing));
    }
    l.finish(&next, Ok(Checked::Missing));
    for account in 6..=50 {
        let r = l.begin().unwrap();
        assert_eq!(r.identity.account, account);
        l.finish(&r, Ok(Checked::Missing));
    }
    assert!(!l.plan().provisional());
    assert_eq!(l.plan().overflow.len(), 20);
}

#[test]
fn shared_budget_bounds_actual_resident_host_work_and_cancellation_unblocks_fifo() {
    let mut cx = TestAppContext::new();
    cx.host().never::<Query<identity::Identity>>();
    let budget = crate::town_read_budget::Budget::default();
    let request = |a| Request {
        epoch: 1,
        ticket: a,
        identity: Identity {
            network: scope().network,
            account: a,
        },
        budget: budget.clone(),
        resolve: true,
        resolved: None,
        work: Work::Check {
            previous: None,
            force: false,
        },
    };
    let probe = cx.open::<Probe>();
    for a in 1..=6 {
        let r = request(a);
        cx.update(&probe, |p, _, cx| {
            let host = cx.host();
            p.tasks.push(Some(cx.spawn(async move |_, _| {
                let _ = r.execute(&host).await;
            })));
        });
    }
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<Query<identity::Identity>>().len(), 4);
    // Cancel a queued waiter (5); it must not block 6 when an active job drops.
    cx.update(&probe, |p, _, _| {
        p.tasks[4].take();
    });
    cx.run_until_parked();
    cx.update(&probe, |p, _, _| {
        p.tasks[0].take();
    });
    cx.run_until_parked();
    let requests = cx.host().requests::<Query<identity::Identity>>();
    assert_eq!(requests.len(), 5);
    assert!(matches!(
        requests.last(),
        Some(identity::Query::Get { number: 6 })
    ));
    cx.update(&probe, |p, _, _| p.tasks.clear());
    cx.run_until_parked();
    let state = Rc::new(RefCell::new(fixture(None, false)));
    install(&cx.host(), state);
    let p = run(&mut cx, request(9));
    assert!(
        matches!(take(&mut cx,&p),Ok(Checked::Resolved(_,inner)) if matches!(*inner,Ok(Checked::Metadata{..})))
    );
}
#[test]
fn resident_attach_scope_clear_cancels_inflight_host_reads_and_releases_shared_budget() {
    let mut cx = TestAppContext::new();
    cx.host().never::<Query<identity::Identity>>();
    let mut l = live(&[9]);
    let r = l.begin().unwrap();
    let p = cx.open::<Probe>();
    let task = cx.update(&p, |_, _, cx| {
        let host = cx.host();
        let r = r.clone();
        cx.spawn(async move |_, _| {
            let _ = r.execute(&host).await;
        })
    });
    l.attach(&r, task);
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<Query<identity::Identity>>().len(), 1);
    l.set_scope(None);
    cx.run_until_parked();
    assert!(!l.finish(&r, Ok(Checked::Missing)));
    l.set_scope(Some(scope()));
    l.members(&[agent(9)]);
    let state = Rc::new(RefCell::new(fixture(None, false)));
    install(&cx.host(), state);
    let next = l.begin().unwrap();
    let p = run(&mut cx, next.clone());
    assert!(l.finish(&next, take(&mut cx, &p)));
    assert!(l.metadata(9).is_some());
}

#[test]
fn files_filter_skips_other_homes_and_never_resolves_identity_even_on_changed_blob() {
    let mut cx = TestAppContext::new();
    let state = Rc::new(RefCell::new(fixture(Some(SeatId::Workshop), false)));
    install(&cx.host(), state.clone());
    let mut l = live(&[9]);
    let r = l.begin().unwrap();
    let p = run(&mut cx, r.clone());
    l.finish(&r, take(&mut cx, &p));
    let identity_reads = cx.host().requests::<Query<identity::Identity>>().len();
    assert_eq!(identity_reads, 1);
    let changed = |path: &str| view::methods::Change {
        height: 1,
        keys: vec![
            b"head".to_vec(),
            [b"touched/".as_slice(), path.as_bytes(), &[0, 0]].concat(),
            [b"changed/".as_slice(), b"/home", &[0, 0]].concat(),
        ],
    };
    l.files_changed(Some(&changed("/home/other/log")));
    assert!(l.begin().is_none());
    l.files_changed(Some(&changed("/home/real9/town/resident.json")));
    let r = l.begin().unwrap();
    let p = run(&mut cx, r.clone());
    l.finish(&r, take(&mut cx, &p));
    assert_eq!(state.borrow().reads, 1);
    assert_eq!(state.borrow().gets, 0);
    assert_eq!(
        cx.host().requests::<Query<identity::Identity>>().len(),
        identity_reads
    );
    state.borrow_mut().id = 2;
    l.files_changed(None);
    let r = l.begin().unwrap();
    let p = run(&mut cx, r.clone());
    l.finish(&r, take(&mut cx, &p));
    assert_eq!(state.borrow().reads, 2);
    assert_eq!(state.borrow().gets, 0);
    assert_eq!(
        cx.host().requests::<Query<identity::Identity>>().len(),
        identity_reads
    );
    l.identity_changed();
    let r = l.begin().unwrap();
    let p = run(&mut cx, r.clone());
    l.finish(&r, take(&mut cx, &p));
    assert_eq!(
        cx.host().requests::<Query<identity::Identity>>().len(),
        identity_reads + 1
    );
}

#[test]
fn identity_role_revocation_drops_claim_and_files_cannot_resurrect_cached_agent() {
    let mut cx = TestAppContext::new();
    let state = Rc::new(RefCell::new(fixture(Some(SeatId::Workshop), false)));
    install(&cx.host(), state.clone());
    let mut l = live(&[9]);
    let r = l.begin().unwrap();
    let p = run(&mut cx, r.clone());
    l.finish(&r, take(&mut cx, &p));
    assert!(l.metadata(9).is_some());
    state.borrow_mut().user = true;
    l.identity_changed();
    let r = l.begin().unwrap();
    let p = run(&mut cx, r.clone());
    l.finish(&r, take(&mut cx, &p));
    assert!(l.metadata(9).is_none());
    assert_eq!(l.plan().placements[&9].place, seats::Place::Generic(0));
    l.files_changed(None);
    assert!(l.begin().is_none());
    state.borrow_mut().user = false;
    l.identity_changed();
    let r = l.begin().unwrap();
    let p = run(&mut cx, r.clone());
    l.finish(&r, take(&mut cx, &p));
    assert!(l.metadata(9).is_some());
}

#[test]
fn unchanged_manifest_guard_widening_evicts_claim_without_identity_queries() {
    let mut cx = TestAppContext::new();
    let state = Rc::new(RefCell::new(fixture(Some(SeatId::Workshop), false)));
    install(&cx.host(), state.clone());
    let mut l = live(&[9]);
    let r = l.begin().unwrap();
    let p = run(&mut cx, r.clone());
    l.finish(&r, take(&mut cx, &p));
    assert!(l.metadata(9).is_some());
    let identities = cx.host().requests::<Query<identity::Identity>>().len();
    state.borrow_mut().public = true;
    let change = view::methods::Change {
        height: 2,
        keys: vec![files::guard_key("/home/real9/town")],
    };
    l.files_changed(Some(&change));
    let r = l.begin().unwrap();
    assert!(matches!(r.work, Work::Check { force: true, .. }));
    let p = run(&mut cx, r.clone());
    l.finish(&r, take(&mut cx, &p));
    assert!(l.metadata(9).is_none());
    assert!(l.error(9).unwrap().contains("owner-only"));
    assert_eq!(
        cx.host().requests::<Query<identity::Identity>>().len(),
        identities
    );
    assert_eq!(state.borrow().gets, 0);
    state.borrow_mut().public = false;
    l.files_changed(None);
    let r = l.begin().unwrap();
    let p = run(&mut cx, r.clone());
    l.finish(&r, take(&mut cx, &p));
    assert!(l.metadata(9).is_some());
    assert_eq!(
        cx.host().requests::<Query<identity::Identity>>().len(),
        identities
    );
}

#[test]
fn repeated_files_events_during_initial_identity_coalesce_without_losing_publish() {
    let mut l = live(&[9]);
    let first = l.begin().unwrap();
    for _ in 0..100 {
        l.files_changed(None);
    }
    l.finish(&first, Ok(Checked::Missing));
    let next = l.begin().unwrap();
    assert!(!next.resolve);
    assert!(matches!(next.work, Work::Check { force: true, .. }));
    l.finish(&next, Ok(Checked::Missing));
    assert!(l.begin().is_none());
}

#[test]
fn metadata_uses_no_image_io_for_generic_or_landmark_and_unchanged_reads_stay_cached() {
    for seat in [None, Some(SeatId::Workshop)] {
        let mut cx = TestAppContext::new();
        let state = Rc::new(RefCell::new(fixture(seat, false)));
        install(&cx.host(), state.clone());
        let mut l = live(&[9]);
        let r = l.begin().unwrap();
        let p = run(&mut cx, r.clone());
        assert!(l.finish(&r, take(&mut cx, &p)));
        assert_eq!(
            l.metadata(9).unwrap().greeting.as_deref(),
            Some("Authored, not a status")
        );
        if let Some(seat) = seat {
            assert_eq!(l.plan().placements[&9].place, seats::Place::Landmark(seat));
        }
        assert!(l.begin().is_none());
        l.invalidate(false);
        let r = l.begin().unwrap();
        let p = run(&mut cx, r.clone());
        l.finish(&r, take(&mut cx, &p));
        assert_eq!(state.borrow().reads, 1);
        assert_eq!(state.borrow().gets, 0);
        assert!(cx.host().requests::<view::methods::BlobGet>().is_empty());
        assert!(
            cx.host()
                .requests::<view::methods::Submit<files::Files>>()
                .is_empty()
        );
    }
}
#[test]
fn overflow_metadata_resolves_once_without_queuing_images() {
    let mut l = live(&(1..=40).collect::<Vec<_>>());
    for account in 1..=40 {
        let r = l.begin().unwrap();
        assert_eq!(r.identity.account, account);
        assert!(l.finish(&r, Ok(metadata(account))));
    }
    assert!(!l.plan().provisional());
    assert_eq!(l.plan().overflow.len(), 10);
    assert!(l.begin().is_none());
}
