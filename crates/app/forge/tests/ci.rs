mod common;
use common::story::*;
use common::talk::{Talk, Told, heard, told};
use common::*;
use forge::{CheckState, CiCheck, CiNeed, CiOutput, CiState, CommitStatus, Principal, Watched};

const MAIN: &[u8] = b"refs/heads/main";
const FORGE: u64 = 900;
const COMPUTE: u64 = 904;
const WATCHER: u64 = 901;
const RUNNER: &[u8] = b"talker";
const RUNNER_ACCOUNT: u64 = 4;

const ON_PUSH: &str = r#"
[on]
push = ["main"]

[[jobs]]
id = "build"
runs-on = ["mac"]
runners = [4]
steps = ["make"]

[[jobs]]
id = "sign"
runs-on = ["sign"]
runners = [4]
needs = ["build"]
steps = ["sign"]
"#;

const ON_MERGE_ONLY: &str = r#"
[on]

[[jobs]]
id = "build"
runs-on = ["mac"]
runners = [4]
steps = ["make"]

[[jobs]]
id = "lint"
runs-on = ["mac"]
runners = [4]
steps = ["lint"]
"#;

const ON_PUSH_ON_COMPUTE: &str = r#"
[on]
push = ["main"]

[[jobs]]
id = "build"
runs-on = ["trusted"]
steps = ["make"]
"#;

const ON_PUSH_GOING_ON_ONCE_STARTED: &str = r#"
[on]
push = ["main"]

[[jobs]]
id = "build"
runs-on = ["mac"]
runners = [4]
steps = ["make"]
"#;

const ON_DISPATCH_GOING_ON_ONCE_STARTED: &str = r#"
[on]
dispatch = ["nightly"]

[[jobs]]
id = "build"
runs-on = ["mac"]
runners = [4]
steps = ["make"]

[[jobs]]
id = "mirror"
runs-on = ["mac"]
runners = [4]
needs = ["build"]
steps = ["mirror"]
"#;

const ON_CHANGE: &str = r#"
[on]
change = ["opened", "updated"]

[[jobs]]
id = "build"
runs-on = ["mac"]
runners = [4]
steps = ["make"]
"#;

const NAME_HOLDER: store::Item<u64> = store::Item::new("holder");

type AskedRun = (compute::Want, Vec<u8>, program::Ticket, Vec<u8>);

const ASKED: store::Item<Vec<AskedRun>> = store::Item::new("asked");

/// compute as forge meets it: a run parks its caller on a ticket until the run ends, so only a
/// caller that awaits it may ask; a cancel withdraws every run asked.
struct Compute;

impl program::Program for Compute {
    const NAME: &'static str = compute::PROGRAM;
    type Op = compute::Op;
    type Query = ();
    type Reply = Vec<AskedRun>;

    fn query(ctx: &program::QueryCtx, (): ()) -> Result<Vec<AskedRun>, program::Error> {
        Ok(ASKED.get(ctx)?.unwrap_or_default())
    }
}

impl program::Awaiting for Compute {
    async fn execute(ctx: program::Ctx, op: compute::Op) -> Result<(), program::Error> {
        use awaits_contract::Resolve as _;
        match op {
            compute::Op::Run {
                want,
                deliver,
                body,
                ..
            } => {
                let ticket = ctx.defer()?;
                let mut asked = ASKED.get(&ctx)?.unwrap_or_default();
                let accepted = compute::Event {
                    id: asked.len() as u64 + 1,
                    seq: 0,
                    data: b"event: note\ndata: {}\n".to_vec(),
                };
                let payload = [deliver.clone(), abi::encode(&accepted)].concat();
                ctx.emit_raw(forge::PROGRAM, payload, program::Reply::Wanted);
                asked.push((want, deliver, ticket, body));
                ASKED.put(&ctx, &asked);
                Ok(())
            }
            compute::Op::Cancel { .. } => {
                for (_, _, ticket, _) in ASKED.get(&ctx)?.unwrap_or_default() {
                    let withdrawn = program::Error::new("queue_withdrawn", "the run was withdrawn");
                    ctx.resolve(ticket, Err(withdrawn))?;
                }
                ASKED.put(&ctx, &Vec::new());
                Ok(())
            }
            _ => Err(program::invalid("the stand-in takes runs and cancels")),
        }
    }
}

/// The programs role as far as `AdoptRequired` asks it: who holds forge's name.
struct Names;

impl program::Program for Names {
    const NAME: &'static str = "programs";
    type Op = u64;
    type Query = programs_contract::Query;
    type Reply = programs_contract::Reply;

    fn execute(ctx: &program::ExecCtx, holder: u64) -> Result<(), program::Error> {
        NAME_HOLDER.put(ctx, &holder);
        Ok(())
    }

    fn query(
        ctx: &program::QueryCtx,
        query: programs_contract::Query,
    ) -> Result<programs_contract::Reply, program::Error> {
        let programs_contract::Query::Owner(_) = query else {
            return Err(program::Error::new(
                program::code::UNSUPPORTED,
                format!("the test's programs role answers only Owner, not {query:?}"),
            ));
        };
        Ok(programs_contract::Reply::Owner {
            height: 0,
            holder: NAME_HOLDER
                .get(ctx)?
                .map(programs_contract::Holder::Account),
        })
    }
}

fn directory(store: &mut MemoryObjects, entries: &[(&str, Mode, Oid)]) -> Oid {
    let tree = Tree {
        entries: entries
            .iter()
            .map(|(name, mode, id)| TreeEntry {
                mode: *mode,
                name: name.as_bytes().to_vec(),
                id: *id,
            })
            .collect(),
    };
    store.put(Kind::Tree, &tree.serialize()).unwrap()
}

fn with_workflow(store: &mut MemoryObjects, parents: &[Oid], workflow: Option<&str>) -> Oid {
    with_workflow_at(store, parents, workflow, TIME as i64)
}

fn with_workflow_at(
    store: &mut MemoryObjects,
    parents: &[Oid],
    workflow: Option<&str>,
    time: i64,
) -> Oid {
    let readme = blob(store, b"# Project\n");
    let mut root = Vec::new();
    if let Some(workflow) = workflow {
        let file = blob(store, workflow.as_bytes());
        let workflows = directory(store, &[("ci.toml", Mode::Regular, file)]);
        let dot_forge = directory(store, &[("workflows", Mode::Directory, workflows)]);
        root.push((".forge", Mode::Directory, dot_forge));
    }
    root.push(("README.md", Mode::Regular, readme));
    let tree = directory(store, &root);
    commit(store, tree, parents, time, "step")
}

fn push(rig: &mut Rig, store: &MemoryObjects, commands: &[(Oid, Oid, &str)]) {
    let pack = held_blob(
        &rig.sandbox,
        forge::PACK_KIND,
        &pack_of(store, &all_ids(store)),
    );
    rig.execute(&Op::Push {
        repo: REPO.into(),
        request: push_request(commands),
        pack: Some(pack),
    })
    .unwrap();
    forget(&rig.sandbox, pack);
}

fn zero() -> Oid {
    Oid::Sha1([0; 20])
}

fn checks(rig: &Rig, commit: &str) -> Vec<CiCheck> {
    let query = Query::Checks {
        repo: REPO.into(),
        commit: commit.into(),
        page: PageRequest::default(),
    };
    match abi::decode::<Reply>(&rig.query(&query).unwrap()).unwrap() {
        Reply::Checks { page, .. } => page.items,
        other => panic!("{other:?}"),
    }
}

fn check_of(rig: &Rig, commit: &str, job: &str) -> CiCheck {
    checks(rig, commit)
        .into_iter()
        .filter(|check| check.job.id == job)
        .max_by_key(|check| check.attempt)
        .unwrap_or_else(|| panic!("no check of {job}"))
}

fn statuses(rig: &Rig, commit: &str) -> Vec<CommitStatus> {
    let query = Query::Statuses {
        repo: REPO.into(),
        commit: commit.into(),
        page: PageRequest::default(),
    };
    match abi::decode::<Reply>(&rig.query(&query).unwrap()).unwrap() {
        Reply::Statuses { page, .. } => page.items,
        other => panic!("{other:?}"),
    }
}

fn queued_for(rig: &Rig, account: u64) -> Vec<u64> {
    let query = Query::Queued {
        account,
        page: PageRequest::default(),
    };
    match abi::decode::<Reply>(&rig.query(&query).unwrap()).unwrap() {
        Reply::Queued { page, .. } => page.items.into_iter().map(|check| check.id).collect(),
        other => panic!("{other:?}"),
    }
}

fn as_runner(rig: &mut Rig, op: &Op) -> Result<Vec<u8>, program::Error> {
    rig.actor = RUNNER.to_vec();
    let ran = rig.execute(op);
    rig.actor = TESTER.to_vec();
    ran
}

fn passed(check: u64) -> Op {
    Op::Report {
        check,
        state: CiState::Passed,
        summary: "ok".into(),
        log: Some(format!("/home/runner/{check}/log")),
    }
}

#[test]
fn a_job_on_compute_asks_its_own_cache_line_awaits_its_run_and_errs_when_the_run_comes_back_refused()
 {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    with_compute(&mut rig);
    let mut store = MemoryObjects::new(Hash::Sha1);
    let tip = with_workflow(&mut store, &[], Some(ON_PUSH_ON_COMPUTE));
    push(&mut rig, &store, &[(zero(), tip, "refs/heads/main")]);
    let commit = tip.to_hex();
    assert_eq!(check_of(&rig, &commit, "build").state, CiState::Queued);

    for second in 1..=2 {
        rig.advance();
        rig.sandbox.chain.at(rig.height, TIME + second * 1_000);
    }
    let asked: Vec<AskedRun> = rig.sandbox.chain.query(compute::PROGRAM, &()).unwrap();
    let [(want, deliver, _, body)] = asked.try_into().expect("one run asked of compute");
    assert_eq!(want.labels, ["trusted"]);
    let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
    let line = format!("{REPO}/ci/build refs/heads/main");
    assert_eq!(
        body["cache"],
        serde_json::json!({"line": line, "writes": true})
    );
    assert_eq!(body["ahead"], false, "no change waits on a push's run");
    let build = check_of(&rig, &commit, "build");
    let event = compute::Event {
        id: 1,
        seq: 0,
        data: Vec::new(),
    };
    let heard = abi::encode(&Op::Heard {
        check: build.id,
        event: event.clone(),
    });
    assert_eq!([deliver, abi::encode(&event)].concat(), heard);
    assert_eq!(build.state, CiState::Running);

    rig.advance();
    rig.sandbox.chain.at(rig.height, TIME + 3_000);
    let anyone = program::Origin::Signed(TESTER.to_vec());
    let cancel = compute::Op::Cancel { id: 1 };
    rig.sandbox
        .chain
        .submit(anyone, compute::PROGRAM, &cancel)
        .unwrap();
    let build = check_of(&rig, &commit, "build");
    assert_eq!(build.state, CiState::Errored);
    assert!(
        build.summary.starts_with("its compute run ended unheard: "),
        "{}",
        build.summary
    );
}

#[test]
fn a_run_reads_back_by_its_id_with_who_started_it() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let mut store = MemoryObjects::new(Hash::Sha1);
    let tip = with_workflow(&mut store, &[], Some(ON_PUSH));
    push(&mut rig, &store, &[(zero(), tip, "refs/heads/main")]);
    let build = check_of(&rig, &tip.to_hex(), "build");

    let run_of = |id| match abi::decode::<Reply>(&rig.query(&Query::Run { id }).unwrap()).unwrap() {
        Reply::Run { run, .. } => run,
        other => panic!("{other:?}"),
    };
    let run = run_of(build.run).expect("the check's run");
    assert_eq!(run.id, build.run);
    assert_eq!(run.commit, tip.to_hex());
    assert_eq!(run.by, Some(rig.principal(TESTER)));
    assert_eq!(run_of(build.run + 100), None);
}

#[test]
fn a_push_queues_each_job_for_the_accounts_it_names_and_reports_it_as_forge() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let mut store = MemoryObjects::new(Hash::Sha1);
    let tip = with_workflow(&mut store, &[], Some(ON_PUSH));
    push(&mut rig, &store, &[(zero(), tip, "refs/heads/main")]);
    let commit = tip.to_hex();

    let build = check_of(&rig, &commit, "build");
    let sign = check_of(&rig, &commit, "sign");
    assert_eq!(build.state, CiState::Queued);
    assert_eq!(sign.state, CiState::Waiting);
    assert_eq!(queued_for(&rig, RUNNER_ACCOUNT), [build.id]);

    rig.actor = b"reviewer".to_vec();
    let stranger = rig.refused(&Op::Claim { check: build.id });
    assert_eq!(stranger.code, code::UNAUTHORIZED);
    rig.actor = TESTER.to_vec();

    as_runner(&mut rig, &Op::Claim { check: build.id }).unwrap();
    assert_eq!(check_of(&rig, &commit, "build").state, CiState::Running);
    assert!(queued_for(&rig, RUNNER_ACCOUNT).is_empty());
    as_runner(&mut rig, &passed(build.id)).unwrap();

    assert_eq!(check_of(&rig, &commit, "sign").state, CiState::Queued);
    let needs = match abi::decode::<Reply>(&rig.query(&Query::Needs { check: sign.id }).unwrap())
        .unwrap()
    {
        Reply::Needs { needs, .. } => needs,
        other => panic!("{other:?}"),
    };
    assert_eq!(
        needs,
        [CiNeed {
            job: "build".into(),
            check: Some(build.id),
        }]
    );
    let build_status = statuses(&rig, &commit)
        .into_iter()
        .find(|status| status.context == "ci.toml#build")
        .expect("build's status");
    assert_eq!(build_status.reporter, Principal::Account(FORGE));
    assert_eq!(build_status.state, CheckState::Passed);
}

#[test]
fn a_failed_need_skips_what_waits_on_it_and_a_rerun_that_passes_brings_it_back() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let mut store = MemoryObjects::new(Hash::Sha1);
    let tip = with_workflow(&mut store, &[], Some(ON_PUSH));
    push(&mut rig, &store, &[(zero(), tip, "refs/heads/main")]);
    let commit = tip.to_hex();
    let build = check_of(&rig, &commit, "build");

    as_runner(&mut rig, &Op::Claim { check: build.id }).unwrap();
    let failed = Op::Report {
        check: build.id,
        state: CiState::Failed,
        summary: "red".into(),
        log: None,
    };
    as_runner(&mut rig, &failed).unwrap();
    assert_eq!(check_of(&rig, &commit, "sign").state, CiState::Skipped);

    rig.execute(&Op::Rerun { check: build.id }).unwrap();
    let again = check_of(&rig, &commit, "build");
    assert_eq!(again.attempt, 2);
    as_runner(&mut rig, &Op::Claim { check: again.id }).unwrap();
    as_runner(&mut rig, &passed(again.id)).unwrap();
    let sign = check_of(&rig, &commit, "sign");
    assert_eq!((sign.attempt, sign.state), (2, CiState::Queued));
}

#[test]
fn the_next_push_replaces_what_its_branch_has_not_started() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let mut store = MemoryObjects::new(Hash::Sha1);
    let first = with_workflow(&mut store, &[], Some(ON_PUSH));
    push(&mut rig, &store, &[(zero(), first, "refs/heads/main")]);
    let second = with_workflow(&mut store, &[first], Some(ON_PUSH));
    push(&mut rig, &store, &[(first, second, "refs/heads/main")]);

    let old = check_of(&rig, &first.to_hex(), "build");
    assert_eq!(old.state, CiState::Superseded);
    let old_status = statuses(&rig, &first.to_hex())
        .into_iter()
        .find(|status| status.context == "ci.toml#build")
        .expect("the superseded build keeps its status");
    let superseded = CheckState::Superseded {
        by: Some(second.to_hex()),
    };
    assert_eq!(old_status.state, superseded);
    assert_eq!(
        check_of(&rig, &second.to_hex(), "build").state,
        CiState::Queued
    );
    assert_eq!(
        queued_for(&rig, RUNNER_ACCOUNT),
        [check_of(&rig, &second.to_hex(), "build").id]
    );
}

#[test]
fn a_push_replaces_a_queued_run_of_its_branch_and_leaves_a_started_one_to_finish() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let mut store = MemoryObjects::new(Hash::Sha1);
    let first = with_workflow(&mut store, &[], Some(ON_PUSH_GOING_ON_ONCE_STARTED));
    push(&mut rig, &store, &[(zero(), first, "refs/heads/main")]);
    let started = check_of(&rig, &first.to_hex(), "build");
    as_runner(&mut rig, &Op::Claim { check: started.id }).unwrap();
    let second = with_workflow(&mut store, &[first], Some(ON_PUSH_GOING_ON_ONCE_STARTED));
    push(&mut rig, &store, &[(first, second, "refs/heads/main")]);
    let queued = check_of(&rig, &second.to_hex(), "build");
    let third = with_workflow(&mut store, &[second], Some(ON_PUSH_GOING_ON_ONCE_STARTED));
    push(&mut rig, &store, &[(second, third, "refs/heads/main")]);

    assert_eq!(
        check_of(&rig, &first.to_hex(), "build").state,
        CiState::Running
    );
    assert_eq!(
        check_of(&rig, &second.to_hex(), "build").state,
        CiState::Superseded
    );
    let replaced_status = statuses(&rig, &second.to_hex())
        .into_iter()
        .find(|status| status.context == "ci.toml#build")
        .expect("the replaced build keeps its status");
    let superseded = CheckState::Superseded {
        by: Some(third.to_hex()),
    };
    assert_eq!(replaced_status.state, superseded);
    let newest = check_of(&rig, &third.to_hex(), "build");
    assert_eq!(newest.state, CiState::Queued);
    let runner_queue = queued_for(&rig, RUNNER_ACCOUNT);
    assert!(runner_queue.contains(&newest.id));
    assert!(!runner_queue.contains(&queued.id));

    as_runner(&mut rig, &passed(started.id)).unwrap();
    assert_eq!(
        check_of(&rig, &first.to_hex(), "build").state,
        CiState::Passed
    );
}

#[test]
fn the_first_latest_run_replaces_only_its_file_on_a_shared_push_line() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let mut store = MemoryObjects::new(Hash::Sha1);
    let old = ON_PUSH_GOING_ON_ONCE_STARTED.replace("build", "release");
    let latest = old.replace("[on]", "[on]\nsupersede = 'latest'");
    let mut tip = |parents: &[Oid], release: &str| {
        let build = blob(&mut store, release.as_bytes());
        let tests = blob(&mut store, ON_PUSH_GOING_ON_ONCE_STARTED.as_bytes());
        let files = [
            ("release.toml", Mode::Regular, build),
            ("tests.toml", Mode::Regular, tests),
        ];
        let workflows = directory(&mut store, &files);
        let folder = directory(&mut store, &[("workflows", Mode::Directory, workflows)]);
        let tree = directory(&mut store, &[(".forge", Mode::Directory, folder)]);
        commit(&mut store, tree, parents, TIME as i64, "step")
    };
    let first = tip(&[], &old);
    let second = tip(&[first], &latest);
    push(&mut rig, &store, &[(zero(), first, "refs/heads/main")]);
    let tests = check_of(&rig, &first.to_hex(), "build");
    let release = check_of(&rig, &first.to_hex(), "release");
    for check in [release.id, tests.id] {
        as_runner(&mut rig, &Op::Claim { check }).unwrap();
    }
    push(&mut rig, &store, &[(first, second, "refs/heads/main")]);
    as_runner(&mut rig, &passed(tests.id)).unwrap();
    assert!(as_runner(&mut rig, &passed(release.id)).is_err());
    assert!(rig.execute(&Op::Rerun { check: release.id }).is_err());
}

#[test]
fn latest_replaces_started_queued_and_waiting_jobs_but_not_another_channel() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let mut store = MemoryObjects::new(Hash::Sha1);
    let latest = "[on]\nsupersede = 'latest'\ndispatch = ['stable']";
    let workflow = ON_PUSH.replace("[on]", latest)
        + "\n[[jobs]]\nid = 'linux'\nruns-on = ['linux']\nrunners = [4]\nsteps = ['make']";
    let first = with_workflow(&mut store, &[], Some(&workflow));
    push(&mut rig, &store, &[(zero(), first, "refs/heads/main")]);
    let linux = check_of(&rig, &first.to_hex(), "linux");
    as_runner(&mut rig, &Op::Claim { check: linux.id }).unwrap();
    let stable = Op::Dispatch {
        repo: REPO.into(),
        event_type: "stable".into(),
        payload: Vec::new(),
        at: forge::Revision::Ref(MAIN.to_vec()),
    };
    rig.execute(&stable).unwrap();
    rig.execute(&stable).unwrap();
    let second = with_workflow(&mut store, &[first], Some(&workflow));
    push(&mut rig, &store, &[(first, second, "refs/heads/main")]);
    let old = checks(&rig, &first.to_hex());
    let (replaced, kept): (Vec<_>, Vec<_>) = old.iter().partition(|c| c.run == linux.run);
    assert_eq!(replaced.len(), 3);
    assert!(replaced.iter().all(|c| c.state == CiState::Superseded));
    assert_eq!(kept.len(), 3);
    assert!(kept.iter().all(|c| c.state.going()));
    assert!(as_runner(&mut rig, &passed(linux.id)).is_err());
    assert!(rig.execute(&Op::Rerun { check: linux.id }).is_err());
    assert_eq!(checks(&rig, &second.to_hex()).len(), 3);
}

#[test]
fn latest_withdraws_the_run_compute_accepted_even_before_the_node_speaks() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    with_compute(&mut rig);
    let mut store = MemoryObjects::new(Hash::Sha1);
    let workflow = ON_PUSH_ON_COMPUTE.replace("[on]", "[on]\nsupersede = 'latest'");
    let first = with_workflow(&mut store, &[], Some(&workflow));
    push(&mut rig, &store, &[(zero(), first, "refs/heads/main")]);
    inputs_asked_for(&mut rig, &first.to_hex());
    let old = check_of(&rig, &first.to_hex(), "build");
    assert_eq!(old.state, CiState::Running);
    let second = with_workflow(&mut store, &[first], Some(&workflow));
    push(&mut rig, &store, &[(first, second, "refs/heads/main")]);
    let asked: Vec<AskedRun> = rig.sandbox.chain.query(compute::PROGRAM, &()).unwrap();
    assert!(asked.is_empty());
    let event = compute::Event {
        id: 1,
        seq: 0,
        data: b"event: ended\ndata: {\"outcome\":\"passed\"}\n".to_vec(),
    };
    let late = Op::Heard {
        check: old.id,
        event,
    };
    let from = program::Origin::Program(compute::PROGRAM.into());
    rig.sandbox
        .chain
        .submit(from, forge::PROGRAM, &late)
        .unwrap();
    let ended = check_of(&rig, &first.to_hex(), "build");
    assert_eq!(ended.state, CiState::Superseded);
    let status = statuses(&rig, &first.to_hex()).pop().unwrap();
    let by = Some(second.to_hex());
    assert_eq!(status.state, CheckState::Superseded { by });
}

#[test]
fn a_file_that_still_names_on_supersede_is_superseded_as_its_line_says() {
    let never = ON_PUSH.replace(
        "push = [\"main\"]\n",
        "push = [\"main\"]\nsupersede = \"never\"\n",
    );
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let mut store = MemoryObjects::new(Hash::Sha1);
    let first = with_workflow(&mut store, &[], Some(&never));
    push(&mut rig, &store, &[(zero(), first, "refs/heads/main")]);
    let second = with_workflow(&mut store, &[first], Some(&never));
    push(&mut rig, &store, &[(first, second, "refs/heads/main")]);

    assert_eq!(
        check_of(&rig, &first.to_hex(), "build").state,
        CiState::Superseded
    );
    assert_eq!(
        check_of(&rig, &second.to_hex(), "build").state,
        CiState::Queued
    );
}

#[test]
fn a_new_change_head_ends_its_older_heads_run_even_once_started() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let mut store = MemoryObjects::new(Hash::Sha1);
    let base = with_workflow_at(&mut store, &[], None, TIME as i64);
    let first = with_workflow_at(&mut store, &[base], Some(ON_CHANGE), TIME as i64 + 1);
    push(
        &mut rig,
        &store,
        &[
            (zero(), base, "refs/heads/main"),
            (zero(), first, "refs/heads/topic"),
        ],
    );
    rig.execute(&Op::ChangeOpen {
        repo: REPO.into(),
        from: reference("topic"),
        into: MAIN.to_vec(),
        title: "Topic".into(),
        body: String::new(),
        reviewers: Vec::new(),
    })
    .unwrap();
    let started = check_of(&rig, &first.to_hex(), "build");
    as_runner(&mut rig, &Op::Claim { check: started.id }).unwrap();
    let second = with_workflow_at(&mut store, &[first], Some(ON_CHANGE), TIME as i64 + 2);
    push(&mut rig, &store, &[(first, second, "refs/heads/topic")]);

    assert_eq!(
        check_of(&rig, &first.to_hex(), "build").state,
        CiState::Superseded
    );
    assert_eq!(
        check_of(&rig, &second.to_hex(), "build").state,
        CiState::Queued
    );
    assert!(as_runner(&mut rig, &passed(started.id)).is_err());
}

#[test]
fn a_started_run_goes_on_past_a_newer_push_until_the_newer_run_passes_whole() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let mut store = MemoryObjects::new(Hash::Sha1);
    let first = with_workflow(&mut store, &[], Some(ON_PUSH_GOING_ON_ONCE_STARTED));
    push(&mut rig, &store, &[(zero(), first, "refs/heads/main")]);
    let old = check_of(&rig, &first.to_hex(), "build");
    as_runner(&mut rig, &Op::Claim { check: old.id }).unwrap();
    let second = with_workflow(&mut store, &[first], Some(ON_PUSH_GOING_ON_ONCE_STARTED));
    push(&mut rig, &store, &[(first, second, "refs/heads/main")]);
    assert_eq!(
        check_of(&rig, &first.to_hex(), "build").state,
        CiState::Running
    );

    let newer = check_of(&rig, &second.to_hex(), "build");
    as_runner(&mut rig, &Op::Claim { check: newer.id }).unwrap();
    as_runner(&mut rig, &passed(newer.id)).unwrap();

    assert_eq!(
        check_of(&rig, &first.to_hex(), "build").state,
        CiState::Superseded
    );
    let old_status = statuses(&rig, &first.to_hex())
        .into_iter()
        .find(|status| status.context == "ci.toml#build")
        .expect("the overtaken build keeps its status");
    let superseded = CheckState::Superseded {
        by: Some(second.to_hex()),
    };
    assert_eq!(old_status.state, superseded);
    assert!(as_runner(&mut rig, &passed(old.id)).is_err());
}

#[test]
fn a_run_overtaken_at_its_own_commit_leaves_the_newer_runs_statuses_standing() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let mut store = MemoryObjects::new(Hash::Sha1);
    let tip = with_workflow(&mut store, &[], Some(ON_DISPATCH_GOING_ON_ONCE_STARTED));
    push(&mut rig, &store, &[(zero(), tip, "refs/heads/main")]);
    let commit = tip.to_hex();
    let nightly = |payload: &[u8]| Op::Dispatch {
        repo: REPO.into(),
        event_type: "nightly".into(),
        payload: payload.to_vec(),
        at: forge::Revision::Ref(MAIN.to_vec()),
    };
    rig.execute(&nightly(b"first")).unwrap();
    let old = check_of(&rig, &commit, "build");
    as_runner(&mut rig, &Op::Claim { check: old.id }).unwrap();
    rig.execute(&nightly(b"second")).unwrap();

    let newer_build = checks(&rig, &commit)
        .into_iter()
        .find(|check| check.job.id == "build" && check.run != old.run)
        .expect("the newer dispatch queues its own build");
    as_runner(
        &mut rig,
        &Op::Claim {
            check: newer_build.id,
        },
    )
    .unwrap();
    as_runner(&mut rig, &passed(newer_build.id)).unwrap();
    let newer_mirror = checks(&rig, &commit)
        .into_iter()
        .find(|check| check.job.id == "mirror" && check.run == newer_build.run)
        .expect("the newer dispatch queues its own mirror");
    as_runner(
        &mut rig,
        &Op::Claim {
            check: newer_mirror.id,
        },
    )
    .unwrap();
    as_runner(&mut rig, &passed(newer_mirror.id)).unwrap();

    let old_states: Vec<CiState> = checks(&rig, &commit)
        .into_iter()
        .filter(|check| check.run == old.run)
        .map(|check| check.state)
        .collect();
    assert_eq!(old_states, vec![CiState::Superseded, CiState::Superseded]);
    let standing: Vec<(String, CheckState)> = statuses(&rig, &commit)
        .into_iter()
        .map(|status| (status.context, status.state))
        .collect();
    let passed_whole = vec![
        ("ci.toml#build".to_owned(), CheckState::Passed),
        ("ci.toml#mirror".to_owned(), CheckState::Passed),
    ];
    assert_eq!(standing, passed_whole);
    assert!(as_runner(&mut rig, &passed(old.id)).is_err());
}

#[test]
fn a_rerun_of_a_running_check_leaves_its_status_pending() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let mut store = MemoryObjects::new(Hash::Sha1);
    let tip = with_workflow(&mut store, &[], Some(ON_PUSH));
    push(&mut rig, &store, &[(zero(), tip, "refs/heads/main")]);
    let commit = tip.to_hex();
    let build = check_of(&rig, &commit, "build");
    as_runner(&mut rig, &Op::Claim { check: build.id }).unwrap();

    rig.execute(&Op::Rerun { check: build.id }).unwrap();

    assert_eq!(check_of(&rig, &commit, "build").attempt, 2);
    let first = checks(&rig, &commit)
        .into_iter()
        .find(|check| check.id == build.id)
        .expect("the first attempt stays readable");
    assert_eq!(first.state, CiState::Superseded);
    let status = statuses(&rig, &commit)
        .into_iter()
        .find(|status| status.context == "ci.toml#build")
        .expect("the build keeps its status");
    assert_eq!(status.state, CheckState::Pending);
}

fn staged_with_required(rig: &mut Rig, required: &[&str]) -> String {
    staged_with(rig, ON_MERGE_ONLY, required)
}

fn staged_with(rig: &mut Rig, workflow: &str, required: &[&str]) -> String {
    let mut store = MemoryObjects::new(Hash::Sha1);
    let base = with_workflow(&mut store, &[], None);
    let feature = with_workflow(&mut store, &[base], Some(workflow));
    push(
        rig,
        &store,
        &[
            (zero(), base, "refs/heads/main"),
            (zero(), feature, "refs/heads/feature"),
        ],
    );
    for context in required {
        rig.execute(&Op::RequireStatus {
            repo: REPO.into(),
            context: (*context).into(),
            reporter: Principal::Account(FORGE),
            required: true,
        })
        .unwrap();
    }
    rig.execute(&Op::ChangeOpen {
        repo: REPO.into(),
        from: reference("feature"),
        into: MAIN.to_vec(),
        title: "Feature".into(),
        body: String::new(),
        reviewers: Vec::new(),
    })
    .unwrap();
    rig.execute(&Op::MergeAsk {
        repo: REPO.into(),
        n: 1,
        expected_from: feature.to_hex(),
    })
    .unwrap();
    rig.sandbox
        .heard()
        .into_iter()
        .find_map(|event| match event {
            Watched::Staged { commit, .. } => Some(commit),
            _ => None,
        })
        .expect("the change is staged")
}

#[test]
fn a_merge_line_runs_only_the_required_jobs_on_its_squash_and_lands_when_they_pass() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let staged = staged_with_required(&mut rig, &["ci.toml#build"]);
    let jobs: Vec<String> = checks(&rig, &staged)
        .into_iter()
        .map(|check| check.job.id)
        .collect();
    assert_eq!(jobs, ["build"]);

    let build = check_of(&rig, &staged, "build");
    as_runner(&mut rig, &Op::Claim { check: build.id }).unwrap();
    as_runner(&mut rig, &passed(build.id)).unwrap();
    let landed = rig
        .sandbox
        .heard()
        .into_iter()
        .filter_map(|event| match event {
            Watched::Moved { reference, new, .. } if reference == MAIN => new,
            _ => None,
        })
        .next_back();
    assert_eq!(landed, Some(staged));
}

#[test]
fn a_merge_lines_run_goes_ahead_of_forges_other_queued_runs() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    with_compute(&mut rig);
    staged_with(&mut rig, ON_PUSH_ON_COMPUTE, &["ci.toml#build"]);
    for second in 1..=2 {
        rig.advance();
        rig.sandbox.chain.at(rig.height, TIME + second * 1_000);
    }
    let asked: Vec<AskedRun> = rig.sandbox.chain.query(compute::PROGRAM, &()).unwrap();
    let [(_, _, _, body)] = asked.try_into().expect("one run asked of compute");
    let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(body["ahead"], true);
}

const PACKED_FROM_THE_MERGE: &str = r#"
[on]
push = ["main"]

[[jobs]]
id = "build"
runs-on = ["mac"]
runners = [4]
steps = ["make"]

[[jobs]]
id = "pack"
runs-on = ["mac"]
runners = [4]
needs = ["ci.toml#build"]
steps = ["pack"]
"#;

#[test]
fn a_push_job_that_needs_another_runs_job_takes_the_check_the_merge_line_passed_at_its_commit() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let staged = staged_with(&mut rig, PACKED_FROM_THE_MERGE, &["ci.toml#build"]);
    let build = check_of(&rig, &staged, "build");
    as_runner(&mut rig, &Op::Claim { check: build.id }).unwrap();
    as_runner(&mut rig, &passed(build.id)).unwrap();

    let pack = check_of(&rig, &staged, "pack");
    assert_eq!(pack.state, CiState::Queued);
    let asked = Query::Needs { check: pack.id };
    let needs = match abi::decode::<Reply>(&rig.query(&asked).unwrap()).unwrap() {
        Reply::Needs { needs, .. } => needs,
        other => panic!("{other:?}"),
    };
    assert_eq!(
        needs,
        [CiNeed {
            job: "ci.toml#build".into(),
            check: Some(build.id)
        }]
    );
}

#[test]
fn a_job_that_needs_a_check_no_other_run_of_its_commit_passed_is_skipped_saying_so() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let mut store = MemoryObjects::new(Hash::Sha1);
    let tip = with_workflow(&mut store, &[], Some(PACKED_FROM_THE_MERGE));
    push(&mut rig, &store, &[(zero(), tip, "refs/heads/main")]);

    let pack = check_of(&rig, &tip.to_hex(), "pack");
    assert_eq!(pack.state, CiState::Skipped);
    assert_eq!(
        pack.summary,
        "needs `ci.toml#build`, which no other run of this commit passed and still keeps"
    );
}

const BUILDS_ON_PUSH: &str = r#"
[on]
push = ["main"]

[[jobs]]
id = "build"
runs-on = ["mac"]
runners = [4]
steps = ["make"]
"#;

const PACKS_ON_DISPATCH: &str = r#"
[on]
dispatch = ["pack"]

[[jobs]]
id = "pack"
runs-on = ["mac"]
runners = [4]
needs = ["ci.toml#build"]
steps = ["pack"]
"#;

fn builds_and_packs(store: &mut MemoryObjects, parents: &[Oid], time: i64) -> Oid {
    let builds = blob(store, BUILDS_ON_PUSH.as_bytes());
    let packs = blob(store, PACKS_ON_DISPATCH.as_bytes());
    let workflows = directory(
        store,
        &[
            ("ci.toml", Mode::Regular, builds),
            ("pack.toml", Mode::Regular, packs),
        ],
    );
    let dot_forge = directory(store, &[("workflows", Mode::Directory, workflows)]);
    let tree = directory(store, &[(".forge", Mode::Directory, dot_forge)]);
    commit(store, tree, parents, time, "step")
}

fn built_keeping(rig: &mut Rig, commit: &str, code: &[u8]) -> BlobId {
    let build = check_of(rig, commit, "build");
    as_runner(rig, &Op::Claim { check: build.id }).unwrap();
    let blob = held_blob(&rig.sandbox, "program", code);
    let files = vec![CiOutput {
        path: "founding/forge.wasm".into(),
        blob,
        size: code.len() as u64,
    }];
    as_runner(
        rig,
        &Op::Outputs {
            check: build.id,
            files,
        },
    )
    .unwrap();
    as_runner(rig, &passed(build.id)).unwrap();
    blob
}

fn forge_holds(rig: &Rig, blob: BlobId) -> usize {
    rig.sandbox
        .forge
        .borrow()
        .lines
        .values()
        .filter(|held| **held == blob)
        .count()
}

#[test]
fn a_need_on_another_run_takes_only_outputs_forge_still_holds_and_holds_them_for_its_own_run() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let mut store = MemoryObjects::new(Hash::Sha1);
    let first = builds_and_packs(&mut store, &[], TIME as i64);
    let second = builds_and_packs(&mut store, &[first], TIME as i64 + 1);
    push(&mut rig, &store, &[(zero(), first, "refs/heads/main")]);
    let first_code = built_keeping(&mut rig, &first.to_hex(), b"first");
    push(&mut rig, &store, &[(first, second, "refs/heads/main")]);
    let second_code = built_keeping(&mut rig, &second.to_hex(), b"second");
    assert_eq!(forge_holds(&rig, first_code), 0);
    assert_eq!(forge_holds(&rig, second_code), 1);

    for at in [first, second] {
        rig.execute(&Op::Dispatch {
            repo: REPO.into(),
            event_type: "pack".into(),
            payload: Vec::new(),
            at: forge::Revision::Oid(at.to_hex()),
        })
        .unwrap();
    }

    let stale = check_of(&rig, &first.to_hex(), "pack");
    assert_eq!(stale.state, CiState::Skipped);
    assert_eq!(
        stale.summary,
        "needs `ci.toml#build`, which no other run of this commit passed and still keeps"
    );
    assert_eq!(
        check_of(&rig, &second.to_hex(), "pack").state,
        CiState::Queued
    );
    assert_eq!(forge_holds(&rig, second_code), 2);
}

#[test]
fn a_merge_runs_outputs_stay_held_for_its_target_once_it_lands_and_go_once_its_change_closes() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let staged = staged_with_required(&mut rig, &["ci.toml#build"]);
    let landed = built_keeping(&mut rig, &staged, b"landed");
    assert_eq!(forge_holds(&rig, landed), 1);

    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let staged = staged_with_required(&mut rig, &["ci.toml#build", "ci.toml#lint"]);
    let closed = built_keeping(&mut rig, &staged, b"closed");
    assert_eq!(forge_holds(&rig, closed), 1);
    rig.execute(&Op::ChangeClose {
        repo: REPO.into(),
        n: 1,
    })
    .unwrap();
    assert_eq!(forge_holds(&rig, closed), 0);
}

#[test]
fn a_change_that_leaves_its_merge_line_supersedes_what_its_merge_run_still_runs() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let staged = staged_with_required(&mut rig, &["ci.toml#build", "ci.toml#lint"]);
    let build = check_of(&rig, &staged, "build");
    assert_eq!(check_of(&rig, &staged, "lint").state, CiState::Queued);

    as_runner(&mut rig, &Op::Claim { check: build.id }).unwrap();
    let failed = Op::Report {
        check: build.id,
        state: CiState::Failed,
        summary: "red".into(),
        log: None,
    };
    as_runner(&mut rig, &failed).unwrap();

    let left = rig
        .sandbox
        .heard()
        .into_iter()
        .any(|event| matches!(event, Watched::Left { n: 1, .. }));
    assert!(
        left,
        "a failed required check takes the change out of the line"
    );
    assert_eq!(check_of(&rig, &staged, "lint").state, CiState::Superseded);
    assert!(queued_for(&rig, RUNNER_ACCOUNT).is_empty());
}

#[test]
fn adopting_the_old_ci_asks_its_required_statuses_of_forge() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let _names = rig.sandbox.chain.seat::<Names>("programs");
    let Principal::Account(tester) = rig.principal(TESTER) else {
        panic!("the tester signs as an account");
    };
    let adopt = Op::AdoptRequired {
        from: "watcher".into(),
        after: None,
        limit: 10,
    };
    let refused = rig.refused(&adopt);
    assert_eq!(refused.code, program::code::UNAUTHORIZED, "{refused:?}");
    let holds = program::Origin::Signed(TESTER.to_vec());
    rig.sandbox
        .chain
        .submit(holds, "programs", &tester)
        .unwrap();
    rig.execute(&Op::RequireStatus {
        repo: REPO.into(),
        context: "ci.toml#build".into(),
        reporter: Principal::Account(WATCHER),
        required: true,
    })
    .unwrap();
    rig.execute(&adopt).unwrap();
    let query = Query::StatusRequired {
        repo: REPO.into(),
        page: PageRequest::default(),
    };
    let required = match abi::decode::<Reply>(&rig.query(&query).unwrap()).unwrap() {
        Reply::StatusRequired { page, .. } => page.items,
        other => panic!("{other:?}"),
    };
    assert_eq!(
        required,
        [("ci.toml#build".to_owned(), Principal::Account(FORGE))]
    );
}

const ON_CHANGE_ON_COMPUTE: &str = r#"
[on]
change = ["opened"]

[[jobs]]
id = "check"
runs-on = ["trusted"]
steps = ["make check"]
"#;

const PLACES_A_FORGE_INPUT: &str = r#"
[on]
push = ["main"]

[[jobs]]
id = "lint"
runs-on = ["trusted"]
steps = ["make lint"]
inputs = [{path = "tools", forge = {repo = "{repo}", rev = "{rev}"}}]
"#;

fn with_compute(rig: &mut Rig) {
    rig.sandbox.chain.seat::<awaits::Awaits>(awaits::PROGRAM);
    rig.sandbox
        .chain
        .seat::<scheduler::Scheduler>(scheduler::PROGRAM);
    rig.sandbox.chain.seat_awaiting::<Compute>(compute::PROGRAM);
    rig.sandbox.chain.register(compute::PROGRAM, COMPUTE);
}

fn inputs_asked_for(rig: &mut Rig, commit: &str) -> serde_json::Value {
    for second in 1..=2 {
        rig.advance();
        rig.sandbox.chain.at(rig.height, TIME + second * 1_000);
    }
    let asked: Vec<AskedRun> = rig.sandbox.chain.query(compute::PROGRAM, &()).unwrap();
    asked
        .into_iter()
        .map(|(_, _, _, body)| serde_json::from_slice::<serde_json::Value>(&body).unwrap())
        .map(|body| body["inputs"].clone())
        .find(|inputs| inputs[0]["forge"]["commit"] == commit)
        .unwrap_or_else(|| panic!("no run asked of compute checks out {commit}"))
}

const KEEPS_CODE_ON_COMPUTE: &str = r#"
[on]
push = ["main"]

[[jobs]]
id = "build"
runs-on = ["trusted"]
outputs = "program"
steps = ["make"]

[[jobs]]
id = "lint"
runs-on = ["trusted"]
steps = ["make lint"]
"#;

#[test]
fn a_job_that_names_a_kind_has_compute_keep_its_outputs_as_blobs_of_that_kind() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    with_compute(&mut rig);
    let mut store = MemoryObjects::new(Hash::Sha1);
    let tip = with_workflow(&mut store, &[], Some(KEEPS_CODE_ON_COMPUTE));
    push(&mut rig, &store, &[(zero(), tip, "refs/heads/main")]);
    for second in 1..=2 {
        rig.advance();
        rig.sandbox.chain.at(rig.height, TIME + second * 1_000);
    }

    let asked: Vec<AskedRun> = rig.sandbox.chain.query(compute::PROGRAM, &()).unwrap();
    let bodies: Vec<serde_json::Value> = asked
        .into_iter()
        .map(|(_, _, _, body)| serde_json::from_slice(&body).unwrap())
        .collect();
    let keep_of = |job: &str| {
        let label = format!("/ci/{job}");
        bodies
            .iter()
            .find(|body| {
                body["label"]
                    .as_str()
                    .is_some_and(|named| named.ends_with(&label))
            })
            .map(|body| body["keep"].clone())
    };
    assert_eq!(
        keep_of("build"),
        Some(serde_json::json!({"outputs": "blobs", "kind": "program"}))
    );
    assert_eq!(
        keep_of("lint"),
        Some(serde_json::json!({"outputs": "blobs"}))
    );
}

#[test]
fn a_push_checks_out_the_branchs_previous_head_down_to_its_merge_base() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    with_compute(&mut rig);
    let mut store = MemoryObjects::new(Hash::Sha1);
    let first = with_workflow(&mut store, &[], Some(ON_PUSH_ON_COMPUTE));
    let second = with_workflow(&mut store, &[first], Some(ON_PUSH_ON_COMPUTE));
    push(&mut rig, &store, &[(zero(), first, "refs/heads/main")]);
    push(&mut rig, &store, &[(first, second, "refs/heads/main")]);

    let inputs = inputs_asked_for(&mut rig, &second.to_hex());
    let target = serde_json::json!({"branch": "main", "commit": first.to_hex(), "depth": 1});
    assert_eq!(inputs[0]["path"], REPO);
    assert_eq!(inputs[0]["forge"]["depth"], 2);
    assert_eq!(inputs[0]["forge"]["target"], target);
}

#[test]
fn a_change_checks_out_its_target_head_down_to_their_merge_base() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    with_compute(&mut rig);
    let mut store = MemoryObjects::new(Hash::Sha1);
    let base = with_workflow_at(&mut store, &[], None, TIME as i64);
    let moved = with_workflow_at(&mut store, &[base], None, TIME as i64 + 1);
    let topic = with_workflow_at(
        &mut store,
        &[base],
        Some(ON_CHANGE_ON_COMPUTE),
        TIME as i64 + 2,
    );
    push(
        &mut rig,
        &store,
        &[
            (zero(), moved, "refs/heads/main"),
            (zero(), topic, "refs/heads/topic"),
        ],
    );
    rig.execute(&Op::ChangeOpen {
        repo: REPO.into(),
        from: reference("topic"),
        into: MAIN.to_vec(),
        title: "Topic".into(),
        body: String::new(),
        reviewers: Vec::new(),
    })
    .unwrap();

    let inputs = inputs_asked_for(&mut rig, &topic.to_hex());
    let target = serde_json::json!({"branch": "main", "commit": moved.to_hex(), "depth": 2});
    assert_eq!(inputs[0]["forge"]["depth"], 2);
    assert_eq!(inputs[0]["forge"]["target"], target);
}

#[test]
fn a_dispatch_reuses_only_a_run_with_the_same_inputs_even_for_a_waiting_job() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let mut store = MemoryObjects::new(Hash::Sha1);
    let workflow = format!(
        "{ON_DISPATCH_GOING_ON_ONCE_STARTED}inputs = [{{path = 'extra', forge = {{repo = '{REPO}', rev = 'extra'}}}}]"
    );
    let workflow = workflow.replace("[on]", "[on]\nsupersede = 'latest'");
    let tip = with_workflow(&mut store, &[], Some(&workflow));
    push(
        &mut rig,
        &store,
        &[
            (zero(), tip, "refs/heads/main"),
            (zero(), tip, "refs/heads/extra"),
        ],
    );
    let release = Op::Dispatch {
        repo: REPO.into(),
        event_type: "nightly".into(),
        payload: Vec::new(),
        at: forge::Revision::Ref(MAIN.to_vec()),
    };
    let commit = tip.to_hex();
    rig.execute(&release).unwrap();
    let build = check_of(&rig, &commit, "build");
    as_runner(&mut rig, &Op::Claim { check: build.id }).unwrap();
    rig.execute(&release).unwrap();
    assert_eq!(checks(&rig, &commit).len(), 2);

    let moved = with_workflow(&mut store, &[tip], None);
    push(&mut rig, &store, &[(tip, moved, "refs/heads/extra")]);
    rig.execute(&release).unwrap();
    let runs = checks(&rig, &commit);
    assert_eq!(runs.len(), 4);
    let mut replaced = runs.iter().filter(|c| c.run == build.run);
    assert!(replaced.all(|c| c.state == CiState::Superseded));
    for job in ["build", "mirror"] {
        let check = runs
            .iter()
            .find(|check| check.run != build.run && check.job.id == job)
            .unwrap();
        as_runner(&mut rig, &Op::Claim { check: check.id }).unwrap();
        as_runner(&mut rig, &passed(check.id)).unwrap();
    }
    rig.execute(&release).unwrap();
    assert_eq!(checks(&rig, &commit).len(), 4);
}

#[test]
fn a_forge_input_places_a_repositorys_commit_read_as_the_run_starts() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    with_compute(&mut rig);
    let mut store = MemoryObjects::new(Hash::Sha1);
    let workflow = PLACES_A_FORGE_INPUT
        .replace("{repo}", REPO)
        .replace("{rev}", "main");
    let tip = with_workflow(&mut store, &[], Some(&workflow));
    push(&mut rig, &store, &[(zero(), tip, "refs/heads/main")]);

    let commit = tip.to_hex();
    let inputs = inputs_asked_for(&mut rig, &commit);
    let placed = serde_json::json!({
        "path": "tools",
        "forge": {"repo": REPO, "commit": commit, "depth": 1},
    });
    assert_eq!(inputs[1], placed);
}

#[test]
fn a_forge_input_whose_rev_forge_cannot_read_errs_its_run_and_queues_no_check() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let mut store = MemoryObjects::new(Hash::Sha1);
    let workflow = PLACES_A_FORGE_INPUT
        .replace("{repo}", REPO)
        .replace("{rev}", "nowhere");
    let tip = with_workflow(&mut store, &[], Some(&workflow));
    push(&mut rig, &store, &[(zero(), tip, "refs/heads/main")]);

    let commit = tip.to_hex();
    let errored = statuses(&rig, &commit)
        .into_iter()
        .any(|status| status.context == "ci.toml" && status.state == CheckState::Errored);
    assert!(errored);
    assert!(checks(&rig, &commit).is_empty());
}

const TWO_JOBS: &str = r#"
[on]
change = ["opened", "updated"]

[[jobs]]
id = "build"
runs-on = ["mac"]
runners = [4]
steps = ["make"]

[[jobs]]
id = "mac"
runs-on = ["mac"]
runners = [4]
steps = ["check"]
"#;

fn open_topic(rig: &mut Rig) {
    rig.execute(&Op::ChangeOpen {
        repo: REPO.into(),
        from: reference("topic"),
        into: MAIN.to_vec(),
        title: "Topic".into(),
        body: String::new(),
        reviewers: Vec::new(),
    })
    .unwrap();
}

fn jobs_at(rig: &Rig, commit: &str) -> Vec<String> {
    let mut jobs: Vec<String> = checks(rig, commit)
        .into_iter()
        .map(|check| check.job.id)
        .collect();
    jobs.sort();
    jobs
}

#[test]
fn a_change_runs_its_targets_jobs_for_a_file_it_did_not_edit() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let mut store = MemoryObjects::new(Hash::Sha1);
    let base = with_workflow_at(&mut store, &[], Some(TWO_JOBS), TIME as i64);
    let topic = with_workflow_at(&mut store, &[base], Some(TWO_JOBS), TIME as i64 + 1);
    let main = with_workflow_at(&mut store, &[base], Some(ON_CHANGE), TIME as i64 + 2);
    push(
        &mut rig,
        &store,
        &[
            (zero(), main, "refs/heads/main"),
            (zero(), topic, "refs/heads/topic"),
        ],
    );

    open_topic(&mut rig);

    assert_eq!(jobs_at(&rig, &topic.to_hex()), ["build"]);
}

#[test]
fn a_change_that_edits_a_workflow_runs_its_own_version_of_it() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let mut store = MemoryObjects::new(Hash::Sha1);
    let base = with_workflow_at(&mut store, &[], Some(ON_CHANGE), TIME as i64);
    let topic = with_workflow_at(&mut store, &[base], Some(TWO_JOBS), TIME as i64 + 1);
    let main = with_workflow_at(&mut store, &[base], Some(ON_CHANGE), TIME as i64 + 2);
    push(
        &mut rig,
        &store,
        &[
            (zero(), main, "refs/heads/main"),
            (zero(), topic, "refs/heads/topic"),
        ],
    );

    open_topic(&mut rig);

    assert_eq!(jobs_at(&rig, &topic.to_hex()), ["build", "mac"]);
}

#[test]
fn a_push_that_drops_a_job_from_the_target_ends_it_on_the_open_changes_into_it() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let mut store = MemoryObjects::new(Hash::Sha1);
    let base = with_workflow_at(&mut store, &[], Some(TWO_JOBS), TIME as i64);
    let topic = with_workflow_at(&mut store, &[base], Some(TWO_JOBS), TIME as i64 + 1);
    push(
        &mut rig,
        &store,
        &[
            (zero(), base, "refs/heads/main"),
            (zero(), topic, "refs/heads/topic"),
        ],
    );
    open_topic(&mut rig);
    let head = topic.to_hex();
    assert_eq!(jobs_at(&rig, &head), ["build", "mac"]);

    let next = with_workflow_at(&mut store, &[base], Some(ON_CHANGE), TIME as i64 + 2);
    push(&mut rig, &store, &[(base, next, "refs/heads/main")]);

    assert_eq!(check_of(&rig, &head, "mac").state, CiState::Superseded);
    let build = check_of(&rig, &head, "build");
    assert_eq!(build.state, CiState::Queued);
    assert_eq!(queued_for(&rig, RUNNER_ACCOUNT), [build.id]);
}

#[test]
fn closing_a_change_ends_what_its_head_still_runs() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let mut store = MemoryObjects::new(Hash::Sha1);
    let base = with_workflow_at(&mut store, &[], Some(ON_CHANGE), TIME as i64);
    let topic = with_workflow_at(&mut store, &[base], Some(ON_CHANGE), TIME as i64 + 1);
    push(
        &mut rig,
        &store,
        &[
            (zero(), base, "refs/heads/main"),
            (zero(), topic, "refs/heads/topic"),
        ],
    );
    open_topic(&mut rig);

    rig.execute(&Op::ChangeClose {
        repo: REPO.into(),
        n: 1,
    })
    .unwrap();

    let build = check_of(&rig, &topic.to_hex(), "build");
    assert_eq!(build.state, CiState::Superseded);
    assert!(queued_for(&rig, RUNNER_ACCOUNT).is_empty());
}

#[test]
fn a_rerun_of_a_job_the_target_dropped_is_refused() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let mut store = MemoryObjects::new(Hash::Sha1);
    let base = with_workflow_at(&mut store, &[], Some(TWO_JOBS), TIME as i64);
    let topic = with_workflow_at(&mut store, &[base], Some(TWO_JOBS), TIME as i64 + 1);
    push(
        &mut rig,
        &store,
        &[
            (zero(), base, "refs/heads/main"),
            (zero(), topic, "refs/heads/topic"),
        ],
    );
    open_topic(&mut rig);
    let head = topic.to_hex();
    let mac = check_of(&rig, &head, "mac");
    as_runner(&mut rig, &Op::Claim { check: mac.id }).unwrap();
    as_runner(&mut rig, &passed(mac.id)).unwrap();
    let next = with_workflow_at(&mut store, &[base], Some(ON_CHANGE), TIME as i64 + 2);
    push(&mut rig, &store, &[(base, next, "refs/heads/main")]);

    assert!(rig.execute(&Op::Rerun { check: mac.id }).is_err());
    assert_eq!(check_of(&rig, &head, "mac").attempt, 1);
}

const TWO_JOBS_ON_PODS: &str = r#"
[on]
change = ["opened", "updated"]

[[jobs]]
id = "build"
runs-on = ["pods"]
runners = [4]
steps = ["make"]

[[jobs]]
id = "mac"
runs-on = ["mac"]
runners = [4]
steps = ["check"]
"#;

#[test]
fn a_workflow_both_sides_edit_runs_as_the_two_merge() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let mut store = MemoryObjects::new(Hash::Sha1);
    let base = with_workflow_at(&mut store, &[], Some(TWO_JOBS), TIME as i64);
    let topic = with_workflow_at(&mut store, &[base], Some(TWO_JOBS_ON_PODS), TIME as i64 + 1);
    let main = with_workflow_at(&mut store, &[base], Some(ON_CHANGE), TIME as i64 + 2);
    push(
        &mut rig,
        &store,
        &[
            (zero(), main, "refs/heads/main"),
            (zero(), topic, "refs/heads/topic"),
        ],
    );

    open_topic(&mut rig);

    let head = topic.to_hex();
    assert_eq!(jobs_at(&rig, &head), ["build"]);
    assert_eq!(check_of(&rig, &head, "build").job.runs_on, ["pods"]);
}

#[test]
fn a_workflow_both_sides_edit_that_does_not_merge_errs_its_run() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let mut store = MemoryObjects::new(Hash::Sha1);
    let ours = ON_CHANGE.replace("make", "make all");
    let theirs = ON_CHANGE.replace("make", "make it");
    let base = with_workflow_at(&mut store, &[], Some(ON_CHANGE), TIME as i64);
    let topic = with_workflow_at(&mut store, &[base], Some(ours.as_str()), TIME as i64 + 1);
    let main = with_workflow_at(&mut store, &[base], Some(theirs.as_str()), TIME as i64 + 2);
    push(
        &mut rig,
        &store,
        &[
            (zero(), main, "refs/heads/main"),
            (zero(), topic, "refs/heads/topic"),
        ],
    );

    open_topic(&mut rig);

    let head = topic.to_hex();
    assert!(checks(&rig, &head).is_empty());
    let status = statuses(&rig, &head)
        .into_iter()
        .find(|status| status.context == "ci.toml")
        .expect("the file's run reports its error");
    assert_eq!(status.state, CheckState::Errored);
}

const TESTED_AND_RELEASED: &str = r#"
name = "tests"

[on]
push = ["main"]
dispatch = ["release"]

[[jobs]]
id = "build"
runs-on = ["mac"]
runners = [4]
steps = ["make"]
"#;

fn failed(check: u64) -> Op {
    Op::Report {
        check,
        state: CiState::Failed,
        summary: "exit code 101".into(),
        log: Some("/home/runner/checks/log".into()),
    }
}

fn end(rig: &mut Rig, commit: &str, report: fn(u64) -> Op) {
    let build = check_of(rig, commit, "build").id;
    as_runner(rig, &Op::Claim { check: build }).unwrap();
    as_runner(rig, &report(build)).unwrap();
}

fn red_checks_told(rig: &Rig) -> Vec<Told> {
    let mut notices = told(&heard(&rig.sandbox));
    notices.retain(|told| told.notice.kind == "check");
    notices
}

fn tested_main(rig: &mut Rig) -> (MemoryObjects, Oid) {
    rig.sandbox.chain.seat::<Talk>(conversations::PROGRAM);
    rig.sandbox.chain.register(conversations::PROGRAM, 905);
    let mut store = MemoryObjects::new(Hash::Sha1);
    let base = with_workflow(&mut store, &[], Some(TESTED_AND_RELEASED));
    push(rig, &store, &[(zero(), base, "refs/heads/main")]);
    (store, base)
}

fn lands_a_change(rig: &mut Rig, store: &mut MemoryObjects, base: Oid) -> String {
    let edited = format!("{TESTED_AND_RELEASED}# edited\n");
    let feature = with_workflow(store, &[base], Some(&edited));
    push(rig, store, &[(zero(), feature, "refs/heads/feature")]);
    rig.execute(&Op::ChangeOpen {
        repo: REPO.into(),
        from: reference("feature"),
        into: MAIN.to_vec(),
        title: "Feature".into(),
        body: String::new(),
        reviewers: Vec::new(),
    })
    .unwrap();
    rig.execute(&Op::MergeAsk {
        repo: REPO.into(),
        n: 1,
        expected_from: feature.to_hex(),
    })
    .unwrap();
    rig.sandbox
        .heard()
        .into_iter()
        .find_map(|event| match event {
            Watched::Merged { oid, .. } => Some(oid),
            _ => None,
        })
        .expect("the change lands")
}

#[test]
fn a_red_check_of_a_push_is_told_to_the_author_of_the_change_that_landed_it() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let (mut store, base) = tested_main(&mut rig);
    end(&mut rig, &base.to_hex(), passed);
    let landed = lands_a_change(&mut rig, &mut store, base);
    end(&mut rig, &landed, failed);

    let red = red_checks_told(&rig);
    let [red] = &red[..] else {
        panic!("one red check is told once, not {} times", red.len());
    };
    let its_change = forge::change_conversation(forge::PROGRAM, REPO, 1);
    assert_eq!(red.at, conversations::Address::of(its_change));
    assert_eq!(red.text.as_deref(), Some("<@1>"), "its author moves next");
    assert_eq!(red.notice.concerns, [1]);
    assert_eq!(red.notice.subject, format!("tests on {REPO} main"));
    let log = ducklink::path(files::PROGRAM, &["home", "runner", "checks", "log"]);
    assert_eq!(red.notice.link, log);
    let build = check_of(&rig, &landed, "build").id;
    let detail = format!(
        "failed at {}: check {build} (job build, attempt 1). exit code 101. \
         It last passed on main at {base}",
        &landed[..12]
    );
    assert_eq!(red.notice.detail, detail);
}

#[test]
fn a_red_check_that_never_passed_on_its_branch_names_no_commit_it_passed_at() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let (mut store, base) = tested_main(&mut rig);
    let landed = lands_a_change(&mut rig, &mut store, base);
    end(&mut rig, &landed, failed);
    let red = red_checks_told(&rig);
    let [red] = &red[..] else {
        panic!("one red check is told once, not {} times", red.len());
    };
    assert!(red.notice.detail.ends_with(". exit code 101"));
}

#[test]
fn a_red_check_no_change_landed_and_a_red_dispatch_are_told_in_no_change() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let (mut store, base) = tested_main(&mut rig);
    end(&mut rig, &base.to_hex(), failed);
    let landed = lands_a_change(&mut rig, &mut store, base);
    end(&mut rig, &landed, passed);
    rig.execute(&Op::Dispatch {
        repo: REPO.into(),
        event_type: "release".into(),
        payload: Vec::new(),
        at: forge::Revision::Oid(landed.clone()),
    })
    .unwrap();
    end(&mut rig, &landed, failed);
    assert!(red_checks_told(&rig).is_empty());
}
