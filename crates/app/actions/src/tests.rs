//! Explicit source checks over forge: pushes and manual triggers, claims, reports and reruns.
use ::program::code;
use ::program::{Error, ExecCtx, HashKind, MockChain, Origin, Program, QueryCtx, Reply as Wanted};
use borsh::{BorshDeserialize, BorshSerialize};
use gitcore::wire::pktline;
use gitcore::{Commit, Hash, Kind, MemoryObjects, Mode, Object, Objects, Oid, Signature};
use gitcore::{Tree, TreeEntry, pack};
use identity_contract::mock::Profiles as _;
use store::Item;

use crate::*;

const OWNER: &[u8] = b"owner-key";
const OWNER_ACCOUNT: u64 = 11;
const STRANGER: &[u8] = b"stranger-key";
const STRANGER_ACCOUNT: u64 = 12;
const RUNNER: &str = "runner";
const RUNNER_ACCOUNT: u64 = 904;
const OFFERS: Item<Vec<u64>> = Item::new("offers");
const REFUSING: Item<bool> = Item::new("refusing");
const REPO: &str = "project";

const GATES: &str = r#"
name = "gates"

[on]
push = ["main"]

[[jobs]]
id = "gates"
runs-on = ["pods"]
image = "toolchain"
steps = ["make check"]

[jobs.env]
FEATURES = "a:b"

[[jobs.inputs]]
path = "/work/check.sh"
files = "/shared/work/check.sh"

[[jobs]]
id = "render"
runs-on = ["pods", "gpu"]
image = "toolchain"
steps = ["make render"]
"#;

const LOUD: &str = r#"
[on]
push = ["main"]

[notify]
channel = "engineering"

[[jobs]]
id = "gates"
runs-on = ["pods"]
image = "toolchain"
steps = ["make check"]
"#;

const JOBS: &str = r#"
[on]
push = ["j-*"]

[notify]
channel = "engineering"

[[jobs]]
id = "gates"
runs-on = ["pods"]
image = "toolchain"
steps = ["make check"]
"#;

const CHANGES: &str = r#"
[on]
change = ["opened", "updated"]

[[jobs]]
id = "review"
runs-on = ["pods"]
image = "toolchain"
steps = ["make review"]
"#;

const EVERY: &str = r#"
[on]
push = ["main"]
change = ["opened", "updated"]
dispatch = ["nightly"]

[[jobs]]
id = "gates"
runs-on = ["pods"]
image = "toolchain"
steps = ["make check"]
"#;

const SIXTEEN: &str = r#"
[on]
push = ["main"]

[[jobs]]
id = "gates"
runs-on = ["pods"]
image = "toolchain"
cpu = "16"
memory = "40Gi"
scratch = ["/var/tmp/target"]
steps = ["make check"]

[[jobs]]
id = "lint"
runs-on = ["pods"]
image = "toolchain"
steps = ["make lint"]
"#;

const TIMED: &str = r#"
[on]
push = ["main"]

[[jobs]]
id = "gates"
runs-on = ["pods"]
image = "toolchain"
timeout-minutes = 30
steps = ["make check"]

[[jobs]]
id = "lint"
runs-on = ["pods"]
image = "toolchain"
steps = ["make lint"]
"#;

const CLAUDE: &str = r#"
[on]
change = ["opened"]

[[jobs]]
id = "review"
runs-on = ["claude"]
steps = ["Review the diff."]
"#;

#[derive(Debug, BorshSerialize, BorshDeserialize)]
enum Runs {
    Register(Vec<String>),
    Offer(Offer),
    Refuse,
    Act(AccountNumber, Vec<u8>),
}

struct Runner;

impl Program for Runner {
    const NAME: &'static str = RUNNER;
    type Op = Runs;
    type Query = ();
    type Reply = Vec<u64>;

    fn execute(ctx: &ExecCtx, op: Runs) -> Result<(), Error> {
        match op {
            Runs::Register(labels) => {
                let register = Op::Register {
                    labels,
                    deliver: vec![1],
                };
                ctx.emit(PROGRAM, &register, Wanted::None);
            }
            Runs::Refuse => REFUSING.put(ctx, &true),
            Runs::Act(account, payload) => {
                ctx.emit_raw_as(account, forge::PROGRAM, payload, Wanted::None);
            }
            Runs::Offer(offer) => {
                ctx.env().sent_by(PROGRAM)?;
                if REFUSING.get(ctx)?.unwrap_or(false) {
                    return Err(::program::invalid("the runner is out of pods"));
                }
                let mut offers = OFFERS.get(ctx)?.unwrap_or_default();
                offers.push(offer.check);
                OFFERS.put(ctx, &offers);
            }
        }
        Ok(())
    }

    fn query(ctx: &QueryCtx, (): ()) -> Result<Vec<u64>, Error> {
        Ok(OFFERS.get(ctx)?.unwrap_or_default())
    }
}

fn bounds() -> forge::Bounds {
    forge::Bounds {
        max_objects: 10_000,
        max_delta_depth: 64,
        max_object_size: 1 << 20,
        push_walk: 1000,
        fetch_walk: 1000,
        merge_cost: 100_000,
        page_size: 128,
        log_walk: 1000,
        tree_walk: 256,
        diff_bytes: 4 << 20,
        blob_bytes: 1 << 20,
        record_bytes: 64 << 10,
    }
}

struct World {
    chain: MockChain,
    store: MemoryObjects,
    time: i64,
    height: std::cell::Cell<u64>,
}

fn world() -> World {
    world_with(|_| {})
}

fn world_with(before: impl FnOnce(&mut MockChain)) -> World {
    let mut chain = MockChain::default();
    chain.seat::<forge::Forge>(forge::PROGRAM);
    chain.seat::<chat::Chat>("chat");
    chain.seat::<conversations::Conversations>(conversations::PROGRAM);
    chain.seat::<access::Access>("access");
    chain.seat::<Actions>(PROGRAM);
    chain.seat::<Runner>(RUNNER);
    chain.seat::<::scheduler::Scheduler>(::scheduler::PROGRAM);
    chain.hold(OWNER, OWNER_ACCOUNT);
    chain.hold(STRANGER, STRANGER_ACCOUNT);
    let programs = [
        (forge::PROGRAM, 900),
        ("chat", 901),
        ("access", 902),
        (conversations::PROGRAM, 920),
        (PROGRAM, 903),
        (RUNNER, RUNNER_ACCOUNT),
    ];
    for (program, number) in programs {
        chain.register(program, number);
    }
    identity_contract::mock::answer_identity(&chain);
    chain.init(forge::PROGRAM, &bounds()).unwrap();
    chain.init(PROGRAM, &()).unwrap();
    chain
        .submit(Origin::Signed(OWNER.to_vec()), "chat", &chat::Op::Discuss)
        .unwrap();
    before(&mut chain);
    let create = forge::Op::Create {
        repo: REPO.into(),
        hash: HashKind::Sha1,
    };
    chain
        .submit(Origin::Signed(OWNER.to_vec()), forge::PROGRAM, &create)
        .unwrap();
    World {
        chain,
        store: MemoryObjects::new(Hash::Sha1),
        time: 1,
        height: std::cell::Cell::new(1),
    }
}

impl World {
    fn tree(&mut self, entries: &[(&str, Mode, Oid)]) -> Oid {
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
        self.store.put(Kind::Tree, &tree.serialize()).unwrap()
    }

    fn commit(&mut self, parents: &[Oid], workflows: &[(&str, &str)]) -> Oid {
        self.commit_files(parents, workflows, &[])
    }

    fn commit_files(
        &mut self,
        parents: &[Oid],
        workflows: &[(&str, &str)],
        extra: &[(&str, &[u8])],
    ) -> Oid {
        self.time += 1;
        let mut files = Vec::new();
        for (name, text) in workflows {
            let blob = self.store.put(Kind::Blob, text.as_bytes()).unwrap();
            files.push((*name, Mode::Regular, blob));
        }
        let workflows = self.tree(&files);
        let forge_dir = self.tree(&[("workflows", Mode::Directory, workflows)]);
        let own = format!("t{}", self.time);
        let mark = self.store.put(Kind::Blob, b"x\n").unwrap();
        let mut entries = vec![
            (".forge".to_owned(), Mode::Directory, forge_dir),
            (own, Mode::Regular, mark),
        ];
        for (path, bytes) in extra {
            let blob = self.store.put(Kind::Blob, bytes).unwrap();
            entries.push((path.to_string(), Mode::Regular, blob));
        }
        entries.sort_by(|a, b| a.0.cmp(&b.0));
        let named: Vec<(&str, Mode, Oid)> = entries
            .iter()
            .map(|(name, mode, id)| (name.as_str(), *mode, *id))
            .collect();
        let root = self.tree(&named);
        let signature = Signature {
            name: b"Ada".to_vec(),
            email: b"ada@example.com".to_vec(),
            time: self.time,
            offset_minutes: 0,
        };
        let commit = Commit {
            tree: root,
            parents: parents.to_vec(),
            author: signature.clone(),
            committer: signature,
            extra: Vec::new(),
            message: b"step\n".to_vec(),
        };
        self.store.put(Kind::Commit, &commit.serialize()).unwrap()
    }

    fn push(&self, old: Option<Oid>, new: Oid, branch: &str) {
        let objects: Vec<Object> = self
            .store
            .ids()
            .map(|id| self.store.get(id).unwrap().unwrap())
            .collect();
        let pack = pack::write(objects, Hash::Sha1).unwrap();
        let pack = self.chain.put_blob(forge::PACK_KIND, pack).unwrap();
        let old = old.unwrap_or(Hash::Sha1.zero());
        let mut request = Vec::new();
        let line = format!("{old} {new} refs/heads/{branch}\0report-status");
        pktline::push(&mut request, line.as_bytes());
        request.extend_from_slice(pktline::flush());
        let push = forge::Op::Push {
            repo: REPO.into(),
            request,
            pack: Some(pack),
        };
        self.forge(&push).unwrap();
    }

    fn forge(&self, op: &forge::Op) -> Result<Vec<u8>, Error> {
        let owner = Origin::Signed(OWNER.to_vec());
        self.chain.submit(owner, forge::PROGRAM, op)
    }

    fn act(&self, op: &Op) -> Result<Vec<u8>, Error> {
        self.chain
            .submit(Origin::Signed(OWNER.to_vec()), PROGRAM, op)
    }

    fn stranger(&self, op: &Op) -> Result<Vec<u8>, Error> {
        self.chain
            .submit(Origin::Signed(STRANGER.to_vec()), PROGRAM, op)
    }

    fn runner(&self, labels: &[&str]) {
        let labels = labels.iter().map(|label| label.to_string()).collect();
        let anyone = Origin::Signed(OWNER.to_vec());
        self.chain
            .submit(anyone, RUNNER, &Runs::Register(labels))
            .unwrap();
    }

    fn offers(&self) -> Vec<u64> {
        self.chain.query(RUNNER, &()).unwrap()
    }

    fn checks(&self, commit: Oid) -> Vec<CheckRow> {
        let asked = Query::Checks {
            repo: REPO.into(),
            commit: commit.to_hex(),
            page: PageRequest::default(),
        };
        let Reply::Checks(page) = self.chain.query(PROGRAM, &asked).unwrap() else {
            panic!("checks answer Checks");
        };
        page.items
    }

    fn check(&self, id: u64) -> CheckRow {
        let Reply::Check(Some(check)) = self.chain.query(PROGRAM, &Query::Check { id }).unwrap()
        else {
            panic!("no check {id}");
        };
        check
    }

    fn tick(&self) {
        let height = self.height.get() + 2;
        self.height.set(height);
        self.chain.at(height, height * 1000);
    }

    fn statuses(&self, commit: Oid) -> Vec<(String, forge::CheckState)> {
        let asked = forge::Query::Statuses {
            repo: REPO.into(),
            commit: commit.to_hex(),
            page: PageRequest::first(16),
        };
        let reply = self.chain.query(forge::PROGRAM, &asked).unwrap();
        let forge::Reply::Statuses { page, .. } = reply else {
            panic!("statuses answer Statuses: {reply:?}");
        };
        let actions = forge::Principal::Account(903);
        assert!(page.items.iter().all(|status| status.reporter == actions));
        page.items
            .into_iter()
            .map(|status| (status.context, status.state))
            .collect()
    }

    fn runs(&self, event: Event, page: PageRequest) -> PageResponse<RunRow> {
        let asked = Query::Runs {
            repo: REPO.into(),
            event,
            page,
        };
        let Reply::Runs(page) = self.chain.query(PROGRAM, &asked).unwrap() else {
            panic!("runs answer Runs");
        };
        page
    }

    fn run(&self, id: u64) -> RunRow {
        let Reply::Run(Some(run)) = self.chain.query(PROGRAM, &Query::Run { id }).unwrap() else {
            panic!("no run {id}");
        };
        run
    }
}

fn jobs(checks: &[CheckRow]) -> Vec<(&str, State)> {
    checks
        .iter()
        .map(|check| (check.job.id.as_str(), check.state))
        .collect()
}

#[test]
fn a_push_to_a_branch_a_workflow_names_queues_a_check_per_job_and_offers_it() {
    let mut world = world();
    world.runner(&["pods"]);
    let root = world.commit(&[], &[("gates.toml", GATES)]);
    world.push(None, root, "main");
    let checks = world.checks(root);
    assert_eq!(
        jobs(&checks),
        [("gates", State::Queued), ("render", State::Queued)]
    );
    let gates = &checks[0];
    assert_eq!((gates.workflow.as_str(), gates.attempt), ("gates.toml", 1));
    assert_eq!(gates.job.env, [("FEATURES".to_owned(), "a:b".to_owned())]);
    assert_eq!(gates.job.inputs[0].files, "/shared/work/check.sh");
    let run = world.run(gates.run);
    let pushed = Event::Push {
        reference: b"refs/heads/main".to_vec(),
    };
    assert_eq!(
        (run.event, run.name, run.error),
        (pushed, Some("gates".into()), None)
    );
    assert_eq!(run.by, Some(Principal::Account(OWNER_ACCOUNT)));
    assert_eq!(world.offers(), [gates.id], "the runner lacks the gpu label");
    let other = world.commit(&[root], &[("gates.toml", GATES)]);
    world.push(None, other, "other");
    assert!(world.checks(other).is_empty(), "on.push names main alone");
}

#[test]
fn a_workflow_that_does_not_read_makes_a_run_that_says_why() {
    let mut world = world();
    let broken = "[on]\npush = [\"main\"]\nwhen = 1\n";
    let root = world.commit(&[], &[("broken.toml", broken), ("gates.toml", GATES)]);
    world.push(None, root, "main");
    let run = world.run(1);
    assert_eq!(run.workflow, "broken.toml");
    assert!(run.error.unwrap().contains("when"));
    assert_eq!(world.run(2).error, None);
    assert_eq!(world.checks(root).len(), 2, "gates.toml still runs");
}

#[test]
fn a_check_is_claimed_once_reported_once_and_rerun_as_its_next_attempt() {
    let mut world = world();
    world.runner(&["pods"]);
    let root = world.commit(&[], &[("gates.toml", GATES)]);
    world.push(None, root, "main");
    let report = |state| Op::Report {
        check: 1,
        state,
        summary: "exit code 0".into(),
        log: Some("/shared/actions/log".into()),
    };
    let unclaimed = world.act(&report(State::Passed)).unwrap_err();
    assert_eq!(unclaimed.code, code::WRONG_STATE);
    world.act(&Op::Claim { check: 1 }).unwrap();
    let twice = world.act(&Op::Claim { check: 1 }).unwrap_err();
    assert_eq!(twice.code, code::WRONG_STATE);
    assert_eq!(world.check(1).state, State::Running);
    let unended = world.act(&report(State::Running)).unwrap_err();
    assert_eq!(unended.code, code::INVALID_INPUT);
    world.act(&report(State::Passed)).unwrap();
    let told = [
        ("gates.toml#gates".to_owned(), forge::CheckState::Passed),
        ("gates.toml#render".to_owned(), forge::CheckState::Pending),
    ];
    assert_eq!(world.statuses(root), told);
    let passed = world.check(1);
    assert_eq!(passed.state, State::Passed);
    assert_eq!(
        (passed.claimant, passed.reporter),
        (Some(OWNER_ACCOUNT), Some(OWNER_ACCOUNT))
    );
    assert_eq!(
        world.act(&report(State::Failed)).unwrap_err().code,
        code::WRONG_STATE
    );
    world.act(&Op::Rerun { check: 1 }).unwrap();
    let again = world.check(3);
    assert_eq!(
        (again.job.id.as_str(), again.attempt, again.state),
        ("gates", 2, State::Queued)
    );
    assert_eq!(again.run, passed.run);
    assert_eq!(world.offers(), [1, 3]);
    let queued = world.act(&Op::Rerun { check: 3 }).unwrap_err();
    assert_eq!(queued.code, code::WRONG_STATE);
    world.act(&Op::Rerun { check: 1 }).unwrap();
    let after_newest = world.check(4);
    assert_eq!(
        (after_newest.job.id.as_str(), after_newest.attempt),
        ("gates", 3)
    );
    assert_eq!(after_newest.run, passed.run);
}

#[test]
fn a_job_that_states_what_its_runner_asks_keeps_it_as_written_for_every_attempt() {
    let mut world = world();
    let root = world.commit(&[], &[("sixteen.toml", SIXTEEN)]);
    world.push(None, root, "main");
    let asks = |world: &World, check: u64| {
        let Reply::Asks(asks) = world.chain.query(PROGRAM, &Query::Asks { check }).unwrap() else {
            panic!("asks answers Asks");
        };
        asks
    };
    let sixteen = Asks {
        cpu: Some("16".into()),
        memory: Some("40Gi".into()),
        scratch: vec!["/var/tmp/target".into()],
    };
    assert_eq!(asks(&world, 1), Some(sixteen.clone()));
    assert_eq!(asks(&world, 2), None, "lint states nothing");
    world.act(&Op::Claim { check: 1 }).unwrap();
    world.act(&Op::Rerun { check: 1 }).unwrap();
    assert_eq!(world.check(3).attempt, 2);
    assert_eq!(asks(&world, 3), Some(sixteen), "a rerun asks the same");
    let lots = SIXTEEN.replace("memory = \"40Gi\"", "memory = \"lots\"");
    let other = world.commit(&[root], &[("sixteen.toml", lots.as_str())]);
    world.push(Some(root), other, "main");
    assert_eq!(world.run(2).error, None, "actions reads no quantity");
}

#[test]
fn a_workflow_that_states_timeout_minutes_is_an_errored_run() {
    let mut world = world();
    let root = world.commit(&[], &[("timed.toml", TIMED)]);
    world.push(None, root, "main");
    assert!(world.checks(root).is_empty());
    let error = world.run(1).error.unwrap_or_default();
    assert!(error.contains("unknown field `timeout-minutes`"), "{error}");
}

#[test]
fn migrate_deletes_the_time_limit_rows_a_page_at_a_time_and_says_how_many() {
    let world = world();
    let host = world.chain.host(PROGRAM);
    let ctx = host.exec(::program::MockHost::env(PROGRAM));
    for check in [2, 4, 7] {
        crate::state::TIME_LIMITS.put(&ctx, &check, &30);
    }
    let migrate = |limit| {
        let said = world.act(&Op::Migrate { limit }).unwrap();
        u32::try_from_slice(&said).unwrap()
    };
    assert_eq!([migrate(2), migrate(2), migrate(2)], [2, 1, 0]);
    let read = host.query(::program::MockHost::env(PROGRAM));
    assert!(crate::state::TIME_LIMITS.all(&read).unwrap().is_empty());
}

#[test]
fn a_trigger_runs_every_workflow_at_a_commit() {
    let mut world = world();
    let root = world.commit(&[], &[("changes.toml", CHANGES)]);
    world.push(None, root, "main");
    world
        .act(&Op::Trigger {
            repo: REPO.into(),
            commit: root.to_hex(),
        })
        .unwrap();
    let checks = world.checks(root);
    assert_eq!(jobs(&checks), [("review", State::Queued)]);
    assert_eq!(world.run(checks[0].run).event, Event::Manual);
}

// A branch's runs list a page at a time, oldest first, apart from the run a trigger made at the
// same commit and from another branch's.
#[test]
fn runs_list_by_event_a_page_at_a_time_oldest_first() {
    let mut world = world();
    let root = world.commit(&[], &[("gates.toml", GATES)]);
    world.push(None, root, "main");
    let trigger = Op::Trigger {
        repo: REPO.into(),
        commit: root.to_hex(),
    };
    world.act(&trigger).unwrap();
    let next = world.commit(&[root], &[("gates.toml", GATES)]);
    world.push(Some(root), next, "main");
    let ids =
        |page: &PageResponse<RunRow>| -> Vec<u64> { page.items.iter().map(|run| run.id).collect() };
    let main = Event::Push {
        reference: b"refs/heads/main".to_vec(),
    };
    let first = world.runs(main.clone(), PageRequest::first(1));
    assert_eq!(ids(&first), [1]);
    let second = world.runs(main, PageRequest::resume(first.next, 1));
    assert_eq!((ids(&second), second.next), (vec![3], None));
    assert_eq!(second.items[0].commit, next.to_hex());
    assert_eq!(ids(&world.runs(Event::Manual, PageRequest::default())), [2]);
    let other = Event::Push {
        reference: b"refs/heads/other".to_vec(),
    };
    assert!(world.runs(other, PageRequest::default()).items.is_empty());
}

#[test]
fn a_runner_that_registers_late_hears_what_is_queued_and_only_forge_says_what_moved() {
    let mut world = world();
    let root = world.commit(&[], &[("gates.toml", GATES)]);
    world.push(None, root, "main");
    world.runner(&["pods", "gpu"]);
    assert_eq!(world.offers(), [1, 2]);
    let moved = forge::Watched::Moved {
        repo: REPO.into(),
        reference: b"refs/heads/main".to_vec(),
        old: None,
        new: Some(root.to_hex()),
        by: None,
    };
    let forged = world.act(&Op::Watched(moved.clone())).unwrap_err();
    assert_eq!(forged.code, code::UNAUTHORIZED);
    assert_eq!(abi::encode(&Op::Watched(moved))[..1], watching());
}

#[test]
fn a_push_whose_check_ends_red_says_so_in_the_workflow_channel() {
    let mut world = world();
    let create = chat::Op::CreateChannel {
        channel_id: "engineering".into(),
        name: "engineering".into(),
        post_policy: chat::PostPolicy::Open,
    };
    let owner = Origin::Signed(OWNER.to_vec());
    world.chain.submit(owner, chat::PROGRAM, &create).unwrap();
    let root = world.commit(&[], &[("loud.toml", LOUD)]);
    world.push(None, root, "main");
    assert_eq!(world.run(1).notify, Some("engineering".into()));
    let report = |check, state| Op::Report {
        check,
        state,
        summary: "GATES FAIL: clippy".into(),
        log: Some("/shared/actions/log".into()),
    };
    world.act(&Op::Claim { check: 1 }).unwrap();
    world.act(&report(1, State::Failed)).unwrap();
    let told = conversations::Query::MessageById {
        message_id: "actions-check-1".into(),
    };
    let conversations::Reply::Message(Some(row)) =
        world.chain.query(conversations::PROGRAM, &told).unwrap()
    else {
        panic!("the red check is told in engineering");
    };
    let notice = row.notice().expect("the red check is a notice");
    assert_eq!(notice.kind, "check");
    assert_eq!(notice.group, "check 1");
    assert_eq!(notice.subject, "loud.toml on project main");
    assert_eq!(notice.status, conversations::message::Status::Failed);
    assert_eq!(notice.concerns, [OWNER_ACCOUNT], "the pusher alone");
    assert_eq!(notice.link.as_deref(), Some("files/shared/actions/log"));
    let short = &root.to_hex()[..12];
    assert_eq!(
        notice.detail,
        format!("failed at {short}: check 1 (job gates, attempt 1). GATES FAIL: clippy")
    );
    world.act(&Op::Rerun { check: 1 }).unwrap();
    world.act(&Op::Claim { check: 2 }).unwrap();
    world.act(&report(2, State::Passed)).unwrap();
    let quiet = conversations::Query::MessageById {
        message_id: "actions-check-2".into(),
    };
    let reply: conversations::Reply = world.chain.query(conversations::PROGRAM, &quiet).unwrap();
    assert_eq!(
        reply,
        conversations::Reply::Message(None),
        "a green check says nothing"
    );
}

fn world_with_forge_chat(reporters: &[u64]) -> World {
    let world = world_with(|chain| {
        chain.seat::<forge_chat::ForgeChat>(forge_chat::PROGRAM);
        chain.register(forge_chat::PROGRAM, 905);
        chain.init(forge_chat::PROGRAM, &()).unwrap();
    });
    let owner = || Origin::Signed(OWNER.to_vec());
    for room in ["engineering", "j-7"] {
        let create = chat::Op::CreateChannel {
            channel_id: room.into(),
            name: room.into(),
            post_policy: chat::PostPolicy::Open,
        };
        world.chain.submit(owner(), chat::PROGRAM, &create).unwrap();
    }
    let rules = forge_chat::Op::SetRules {
        rules: vec![forge_chat::Rule {
            branch: "j-{}/".into(),
            room: "j-{}".into(),
        }],
    };
    world
        .chain
        .submit(owner(), forge_chat::PROGRAM, &rules)
        .unwrap();
    let reporters = forge_chat::Op::SetReporters {
        reporters: reporters
            .iter()
            .map(|account| ::program::Principal::Account(*account))
            .collect(),
    };
    world
        .chain
        .submit(owner(), forge_chat::PROGRAM, &reporters)
        .unwrap();
    world
}

fn fail(world: &World, check: u64) {
    world.act(&Op::Claim { check }).unwrap();
    let failed = Op::Report {
        check,
        state: State::Failed,
        summary: "GATES FAIL: clippy".into(),
        log: None,
    };
    world.act(&failed).unwrap();
}

fn told_by_actions(world: &World, check: u64) -> Option<conversations::MsgRow> {
    let asked = conversations::Query::MessageById {
        message_id: format!("actions-check-{check}"),
    };
    let conversations::Reply::Message(row) =
        world.chain.query(conversations::PROGRAM, &asked).unwrap()
    else {
        panic!("MessageById answers a message");
    };
    row
}

fn check_notices(world: &World, room: &str) -> Vec<conversations::Notice> {
    let roots = conversations::Query::Roots {
        at: conversations::Address::of(chat::room(room)),
        page: store::PageRequest::default(),
        viewer: Vec::new(),
    };
    let conversations::Reply::Roots(page) =
        world.chain.query(conversations::PROGRAM, &roots).unwrap()
    else {
        panic!("Roots answers rows");
    };
    page.items
        .iter()
        .filter_map(|row| row.notice().cloned())
        .filter(|notice| notice.group.starts_with("check "))
        .collect()
}

#[test]
fn a_red_push_to_a_branch_the_rules_give_a_room_is_told_there_by_actions() {
    let mut world = world_with_forge_chat(&[]);
    let root = world.commit(&[], &[("jobs.toml", JOBS)]);
    world.push(None, root, "j-7/teach");
    let next = world.commit(&[root], &[("jobs.toml", JOBS)]);
    world.push(None, next, "j-6/teach");
    fail(&world, 1);
    fail(&world, 2);
    let in_room = told_by_actions(&world, 1).expect("j-7/teach's red check is told");
    assert_eq!(
        in_room.root_key,
        chat::room("j-7").key(),
        "j-7/teach maps to j-7"
    );
    let notice = in_room.notice().expect("the red check is a notice");
    assert_eq!(notice.subject, "jobs.toml on project j-7/teach");
    assert_eq!(notice.concerns, [OWNER_ACCOUNT], "the pusher alone");
    let elsewhere = told_by_actions(&world, 2).expect("j-6/teach's red check is told");
    assert_eq!(
        elsewhere.root_key,
        chat::room("engineering").key(),
        "chat holds no j-6, so the workflow's channel"
    );
}

#[test]
fn a_red_push_on_a_mirrored_changes_head_is_told_once_by_forge_chat() {
    let mut world = world_with_forge_chat(&[903]);
    let root = world.commit(&[], &[("jobs.toml", JOBS)]);
    world.push(None, root, "main");
    let next = world.commit(&[root], &[("jobs.toml", JOBS)]);
    world.push(None, next, "j-7/teach");
    let open = forge::Op::ChangeOpen {
        repo: REPO.into(),
        from: forge::Revision::Ref(b"refs/heads/j-7/teach".to_vec()),
        into: b"refs/heads/main".to_vec(),
        title: "Teach".into(),
        body: String::new(),
        reviewers: Vec::new(),
    };
    world.forge(&open).unwrap();
    fail(&world, 1);
    assert!(
        told_by_actions(&world, 1).is_none(),
        "forge-chat tells the status of the change's head in j-7"
    );
    let checks = check_notices(&world, "j-7");
    let [notice] = checks.as_slice() else {
        panic!("j-7 holds one notice of the red check, got {checks:?}");
    };
    assert_eq!(notice.status, conversations::message::Status::Failed);
    assert_eq!(notice.concerns, [OWNER_ACCOUNT], "the change's author");
}

#[test]
fn a_channel_that_refuses_the_line_leaves_the_report_standing() {
    let mut world = world();
    let root = world.commit(&[], &[("loud.toml", LOUD)]);
    world.push(None, root, "main");
    world.act(&Op::Claim { check: 1 }).unwrap();
    let errored = Op::Report {
        check: 1,
        state: State::Errored,
        summary: "the pods service answered 502".into(),
        log: None,
    };
    world.act(&errored).unwrap();
    assert_eq!(
        world.check(1).state,
        State::Errored,
        "no channel engineering exists"
    );
}

#[test]
fn an_account_registers_as_a_runner_hears_no_offer_and_claims_and_reports_what_it_finds_queued() {
    let mut world = world();
    let root = world.commit(&[], &[("changes.toml", CLAUDE)]);
    world.push(None, root, "main");
    world
        .act(&Op::Register {
            labels: vec!["claude".into()],
            deliver: Vec::new(),
        })
        .unwrap();
    let Reply::Runners(runners) = world
        .chain
        .query(
            PROGRAM,
            &Query::Runners {
                page: PageRequest::default(),
            },
        )
        .unwrap()
    else {
        panic!("runners answer Runners");
    };
    let runner = RunnerRow {
        account: OWNER_ACCOUNT,
        labels: vec!["claude".into()],
        program: None,
        deliver: Vec::new(),
    };
    assert_eq!(runners.items, [runner]);
    world
        .act(&Op::Trigger {
            repo: REPO.into(),
            commit: root.to_hex(),
        })
        .unwrap();
    let Reply::Queued(queued) = world
        .chain
        .query(
            PROGRAM,
            &Query::Queued {
                page: PageRequest::default(),
            },
        )
        .unwrap()
    else {
        panic!("queued answers Queued");
    };
    let found: Vec<(u64, &[String])> = queued
        .items
        .iter()
        .map(|check| (check.id, check.job.runs_on.as_slice()))
        .collect();
    assert_eq!(found, [(1, ["claude".to_owned()].as_slice())]);
    assert!(world.offers().is_empty(), "an account is sent no offer");
    world.act(&Op::Claim { check: 1 }).unwrap();
    let report = Op::Report {
        check: 1,
        state: State::Failed,
        summary: "1 finding".into(),
        log: Some("/shared/actions/project/log".into()),
    };
    world.act(&report).unwrap();
    let check = world.check(1);
    assert_eq!(
        (check.state, check.claimant, check.reporter),
        (State::Failed, Some(OWNER_ACCOUNT), Some(OWNER_ACCOUNT))
    );
    let told = ("changes.toml#review".to_owned(), forge::CheckState::Failed);
    assert_eq!(world.statuses(root), [told]);
}

#[test]
fn a_runner_that_refuses_its_offer_errs_the_check_saying_why() {
    let mut world = world();
    world.runner(&["pods"]);
    let anyone = Origin::Signed(OWNER.to_vec());
    world.chain.submit(anyone, RUNNER, &Runs::Refuse).unwrap();
    let root = world.commit(&[], &[("gates.toml", GATES)]);
    world.push(None, root, "main");
    let checks = world.checks(root);
    assert_eq!(
        jobs(&checks),
        [("gates", State::Errored), ("render", State::Queued)],
        "render needs gpu, which no runner offers"
    );
    assert_eq!(
        checks[0].summary,
        "runner refused the offer: the runner is out of pods"
    );
    let told = world.statuses(root);
    assert!(
        told.contains(&("gates.toml#gates".to_owned(), forge::CheckState::Errored)),
        "{told:?}"
    );
}

#[test]
fn a_queued_check_ends_errored_unclaimed_but_passes_only_once_claimed() {
    let mut world = world();
    let root = world.commit(&[], &[("gates.toml", GATES)]);
    world.push(None, root, "main");
    let report = |state| Op::Report {
        check: 2,
        state,
        summary: "the claim was refused: messages nest deeper than 8".into(),
        log: None,
    };
    assert_eq!(
        world.act(&report(State::Passed)).unwrap_err().code,
        code::WRONG_STATE
    );
    world.act(&report(State::Errored)).unwrap();
    let errored = world.check(2);
    assert_eq!((errored.state, errored.claimant), (State::Errored, None));
    assert_eq!(
        world.act(&Op::Claim { check: 2 }).unwrap_err().code,
        code::WRONG_STATE
    );
}

#[test]
fn a_newer_push_to_the_branch_supersedes_its_open_checks_and_says_nothing_in_the_channel() {
    let mut world = world();
    let create = chat::Op::CreateChannel {
        channel_id: "engineering".into(),
        name: "engineering".into(),
        post_policy: chat::PostPolicy::Open,
    };
    let owner = Origin::Signed(OWNER.to_vec());
    world.chain.submit(owner, chat::PROGRAM, &create).unwrap();
    let root = world.commit(&[], &[("loud.toml", LOUD)]);
    world.push(None, root, "main");
    world.act(&Op::Claim { check: 1 }).unwrap();
    let other = world.commit(&[root], &[("loud.toml", LOUD)]);
    world.push(None, other, "other");
    assert_eq!(world.check(1).state, State::Running, "another branch moved");
    let next = world.commit(&[root], &[("loud.toml", LOUD)]);
    world.push(Some(root), next, "main");
    let check = world.check(1);
    let why = format!("superseded by a push of {} to main", &next.to_hex()[..12]);
    assert_eq!((check.state, check.summary), (State::Superseded, why));
    let told = ("loud.toml#gates".to_owned(), forge::CheckState::Errored);
    assert_eq!(world.statuses(root), [told]);
    let quiet = conversations::Query::MessageById {
        message_id: "actions-check-1".into(),
    };
    let reply: conversations::Reply = world.chain.query(conversations::PROGRAM, &quiet).unwrap();
    assert_eq!(
        reply,
        conversations::Reply::Message(None),
        "superseded is not red"
    );
    let by_hand = Op::Report {
        check: 2,
        state: State::Superseded,
        summary: "swept".into(),
        log: None,
    };
    world.act(&by_hand).unwrap();
    assert_eq!(world.check(2).state, State::Superseded);
}

// A release: a publish that needs two builds, named before them.
const RELEASE: &str = r#"
[on]
push = ["main"]

[[jobs]]
id = "publish"
runs-on = ["pods"]
image = "toolchain"
needs = ["linux", "mac"]
steps = ["make publish"]

[[jobs]]
id = "linux"
runs-on = ["pods"]
image = "toolchain"
steps = ["make linux"]

[[jobs]]
id = "mac"
runs-on = ["pods"]
image = "toolchain"
steps = ["make mac"]
"#;

// Three jobs in a line, each needing the one before.
const LINE: &str = r#"
[on]
push = ["main"]

[[jobs]]
id = "build"
runs-on = ["pods"]
image = "toolchain"
steps = ["make build"]

[[jobs]]
id = "sign"
runs-on = ["pods"]
image = "toolchain"
needs = ["build"]
steps = ["make sign"]

[[jobs]]
id = "publish"
runs-on = ["pods"]
image = "toolchain"
needs = ["sign"]
steps = ["make publish"]
"#;

fn end(world: &World, check: u64, state: State) {
    world.act(&Op::Claim { check }).unwrap();
    let report = Op::Report {
        check,
        state,
        summary: String::new(),
        log: None,
    };
    world.act(&report).unwrap();
}

fn needs(world: &World, check: u64) -> Vec<Need> {
    let Reply::Needs(needs) = world.chain.query(PROGRAM, &Query::Needs { check }).unwrap() else {
        panic!("needs answers Needs");
    };
    needs
}

#[test]
fn a_job_waits_until_every_job_it_needs_has_passed_and_only_then_is_offered() {
    let mut world = world();
    world.runner(&["pods"]);
    let root = world.commit(&[], &[("release.toml", RELEASE)]);
    world.push(None, root, "main");
    let checks = world.checks(root);
    assert_eq!(
        jobs(&checks),
        [
            ("publish", State::Waiting),
            ("linux", State::Queued),
            ("mac", State::Queued)
        ]
    );
    assert_eq!(
        world.offers(),
        [2, 3],
        "no runner is offered a waiting check"
    );
    let pending = (
        "release.toml#publish".to_owned(),
        forge::CheckState::Pending,
    );
    assert!(world.statuses(root).contains(&pending));
    let early = world.act(&Op::Claim { check: 1 }).unwrap_err();
    assert_eq!(early.code, code::WRONG_STATE);
    let unmet = |job: &str| Need {
        job: job.into(),
        check: None,
    };
    assert_eq!(needs(&world, 1), [unmet("linux"), unmet("mac")]);
    end(&world, 2, State::Passed);
    assert_eq!(world.check(1).state, State::Waiting, "mac has not passed");
    end(&world, 3, State::Passed);
    assert_eq!(world.check(1).state, State::Queued);
    assert_eq!(world.offers(), [2, 3, 1]);
    let met = |job: &str, check| Need {
        job: job.into(),
        check: Some(check),
    };
    assert_eq!(needs(&world, 1), [met("linux", 2), met("mac", 3)]);
}

#[test]
fn a_need_that_fails_skips_all_that_wait_on_it_and_a_rerun_waits_on_its_newest_attempt() {
    let mut world = world();
    let root = world.commit(&[], &[("line.toml", LINE)]);
    world.push(None, root, "main");
    end(&world, 1, State::Failed);
    let checks = world.checks(root);
    assert_eq!(
        jobs(&checks),
        [
            ("build", State::Failed),
            ("sign", State::Skipped),
            ("publish", State::Skipped)
        ]
    );
    assert_eq!(
        checks[1].summary,
        "needs `build`, whose check 1 ended failed"
    );
    assert_eq!(
        checks[2].summary,
        "needs `sign`, whose check 2 ended skipped"
    );
    let skipped = ("line.toml#publish".to_owned(), forge::CheckState::Errored);
    assert!(world.statuses(root).contains(&skipped));
    world.act(&Op::Rerun { check: 1 }).unwrap();
    world.act(&Op::Rerun { check: 2 }).unwrap();
    assert_eq!(world.check(4).state, State::Queued);
    assert_eq!(
        world.check(5).state,
        State::Waiting,
        "build's newest attempt is queued"
    );
    let waiting = world.act(&Op::Rerun { check: 5 }).unwrap_err();
    assert_eq!(waiting.code, code::WRONG_STATE);
    end(&world, 4, State::Passed);
    assert_eq!(world.check(5).state, State::Queued);
}

#[test]
fn a_waiting_check_is_superseded_with_its_run_and_a_need_that_cannot_be_met_says_why() {
    let mut world = world();
    let root = world.commit(&[], &[("line.toml", LINE)]);
    world.push(None, root, "main");
    let next = world.commit(&[root], &[("line.toml", LINE)]);
    world.push(Some(root), next, "main");
    let states: Vec<State> = world.checks(root).iter().map(|check| check.state).collect();
    assert_eq!(states, [State::Superseded; 3]);
    let needs = "needs = [\"build\"]";
    let cases = [
        (
            "needs = [\"lint\"]",
            "job \"sign\" needs \"lint\", which is no job of this file",
        ),
        ("needs = [\"sign\"]", "job \"sign\" needs itself"),
        (
            "needs = [\"publish\"]",
            "jobs sign, publish need each other in a loop",
        ),
    ];
    let mut parent = next;
    for (run, (need, why)) in (3..).zip(cases) {
        let text = LINE.replace(needs, need);
        let commit = world.commit(&[parent], &[("line.toml", text.as_str())]);
        world.push(Some(parent), commit, "main");
        parent = commit;
        assert!(world.checks(commit).is_empty());
        assert_eq!(world.run(run).error.as_deref(), Some(why));
    }
}

#[test]
fn a_later_attempt_of_a_job_holds_its_output_on_the_line_the_earlier_one_held() {
    let mut world = world();
    let root = world.commit(&[], &[("gates.toml", GATES)]);
    world.push(None, root, "main");
    let built = |check: u64, blob: BlobId| Op::Outputs {
        check,
        files: vec![Output {
            path: "app.tar.gz".into(),
            blob,
            size: 5,
        }],
    };
    let first = world.chain.put_blob("output", b"first".to_vec()).unwrap();
    world.act(&Op::Claim { check: 1 }).unwrap();
    world.act(&built(1, first)).unwrap();
    assert_eq!(held(&world), [first]);
    let passed = Op::Report {
        check: 1,
        state: State::Passed,
        summary: String::new(),
        log: None,
    };
    world.act(&passed).unwrap();
    world.act(&Op::Rerun { check: 1 }).unwrap();
    let second = world.chain.put_blob("output", b"second".to_vec()).unwrap();
    world.act(&Op::Claim { check: 3 }).unwrap();
    world.act(&built(3, second)).unwrap();
    assert_eq!(held(&world), [second]);
}

#[test]
fn releasing_old_outputs_lets_go_of_the_lines_held_per_lane_and_keeps_those_of_runs() {
    let mut world = world();
    let files = [("keeping.toml", KEEPING)];
    let root = world.commit(&[], &files);
    world.push(None, root, "main");
    let old = world.chain.put_blob("output", b"old".to_vec()).unwrap();
    let line = b"o-per-lane".to_vec();
    world
        .chain
        .host(PROGRAM)
        .borrow_mut()
        .lines
        .insert((PROGRAM.into(), line), old);
    let new = world.chain.put_blob("output", b"new".to_vec()).unwrap();
    built(&world, job_check(&world, root, "build").id, new);
    assert_eq!(held(&world), [old, new]);
    world.act(&Op::ReleaseOldOutputs).unwrap();
    assert_eq!(held(&world), [new]);
}

fn held(world: &World) -> Vec<BlobId> {
    world
        .chain
        .host(PROGRAM)
        .borrow()
        .lines
        .values()
        .copied()
        .collect()
}

fn built(world: &World, check: u64, blob: BlobId) {
    world.act(&Op::Claim { check }).unwrap();
    let files = vec![Output {
        path: "app.tar.gz".into(),
        blob,
        size: 5,
    }];
    world.act(&Op::Outputs { check, files }).unwrap();
    let report = Op::Report {
        check,
        state: State::Passed,
        summary: String::new(),
        log: None,
    };
    world.act(&report).unwrap();
}

fn newest_attempt(world: &World, commit: Oid, job: &str) -> u64 {
    world
        .checks(commit)
        .into_iter()
        .filter(|check| check.job.id == job)
        .max_by_key(|check| check.attempt)
        .expect("the job has a check at the commit")
        .id
}

#[test]
fn two_runs_of_a_lane_hold_their_outputs_apart_until_the_newer_one_passes() {
    let mut world = world();
    let files = [("keeping.toml", KEEPING)];
    let root = world.commit(&[], &files);
    world.push(None, root, "main");
    let first = world.chain.put_blob("output", b"first".to_vec()).unwrap();
    built(&world, job_check(&world, root, "build").id, first);
    let next = world.commit(&[root], &files);
    world.push(Some(root), next, "main");
    let second = world.chain.put_blob("output", b"second".to_vec()).unwrap();
    built(&world, job_check(&world, next, "build").id, second);
    assert_eq!(held(&world), [first, second]);
    end(&world, job_check(&world, root, "publish").id, State::Passed);
    assert_eq!(held(&world), [first, second], "no newer run has passed");
    end(&world, job_check(&world, next, "publish").id, State::Passed);
    assert_eq!(held(&world), [second]);
}

#[test]
fn a_failed_run_keeps_its_outputs_for_a_rerun_and_lets_the_older_passed_run_go_once_it_passes() {
    let mut world = world();
    let files = [("keeping.toml", KEEPING)];
    let root = world.commit(&[], &files);
    world.push(None, root, "main");
    let first = world.chain.put_blob("output", b"first".to_vec()).unwrap();
    built(&world, job_check(&world, root, "build").id, first);
    end(&world, job_check(&world, root, "publish").id, State::Passed);
    let next = world.commit(&[root], &files);
    world.push(Some(root), next, "main");
    let second = world.chain.put_blob("output", b"second".to_vec()).unwrap();
    built(&world, job_check(&world, next, "build").id, second);
    let publish = job_check(&world, next, "publish").id;
    end(&world, publish, State::Failed);
    assert_eq!(
        held(&world),
        [first, second],
        "a failed run lets nothing go"
    );
    world.act(&Op::Rerun { check: publish }).unwrap();
    end(
        &world,
        newest_attempt(&world, next, "publish"),
        State::Passed,
    );
    assert_eq!(held(&world), [second]);
}

#[test]
fn a_run_whose_workflow_does_not_read_lets_no_held_run_go_when_a_newer_push_supersedes_it() {
    let mut world = world();
    let files = [("keeping.toml", KEEPING)];
    let root = world.commit(&[], &files);
    world.push(None, root, "main");
    let first = world.chain.put_blob("output", b"first".to_vec()).unwrap();
    built(&world, job_check(&world, root, "build").id, first);
    end(&world, job_check(&world, root, "publish").id, State::Passed);
    let next = world.commit(&[root], &files);
    world.push(Some(root), next, "main");
    let second = world.chain.put_blob("output", b"second".to_vec()).unwrap();
    built(&world, job_check(&world, next, "build").id, second);
    end(&world, job_check(&world, next, "publish").id, State::Failed);
    let looped = KEEPING.replace("needs = [\"build\"]", "needs = [\"publish\"]");
    let broken = world.commit(&[next], &[("keeping.toml", looped.as_str())]);
    world.push(Some(next), broken, "main");
    assert!(world.checks(broken).is_empty());
    let last = world.commit(&[broken], &files);
    world.push(Some(broken), last, "main");
    assert_eq!(held(&world), [first, second], "nothing newer passed");
}

#[test]
fn a_running_check_records_its_outputs_by_blob_and_who_said_so() {
    let mut world = world();
    let root = world.commit(&[], &[("release.toml", RELEASE)]);
    world.push(None, root, "main");
    let blob = world.chain.put_blob("chunk", b"tarball".to_vec()).unwrap();
    let files = vec![Output {
        path: "ducktape-app.tar.gz".into(),
        blob,
        size: 7,
    }];
    let said = Op::Outputs {
        check: 2,
        files: files.clone(),
    };
    assert_eq!(world.act(&said).unwrap_err().code, code::WRONG_STATE);
    world.act(&Op::Claim { check: 2 }).unwrap();
    world.act(&said).unwrap();
    let asked = Query::Outputs { check: 2 };
    let Reply::Outputs(Some(row)) = world.chain.query(PROGRAM, &asked).unwrap() else {
        panic!("outputs answers Outputs");
    };
    assert_eq!(
        row,
        OutputsRow {
            by: OWNER_ACCOUNT,
            files
        }
    );
    let Reply::Outputs(none) = world
        .chain
        .query(PROGRAM, &Query::Outputs { check: 3 })
        .unwrap()
    else {
        panic!("outputs answers Outputs");
    };
    assert_eq!(none, None);
}

// A running check's report and outputs are its claimant's alone, so no other account marks it
// passed or swaps what it built; a queued check any account may still end errored or superseded,
// as claiming it first would let it.
#[test]
fn only_the_account_that_claimed_a_check_reports_it_or_records_its_outputs() {
    let mut world = world();
    let root = world.commit(&[], &[("gates.toml", GATES)]);
    world.push(None, root, "main");
    world.act(&Op::Claim { check: 1 }).unwrap();
    let passed = Op::Report {
        check: 1,
        state: State::Passed,
        summary: "exit code 0".into(),
        log: None,
    };
    let forged = world.stranger(&passed).unwrap_err();
    assert_eq!(forged.code, code::UNAUTHORIZED);
    let blob = world.chain.put_blob("chunk", b"forged".to_vec()).unwrap();
    let swapped = Op::Outputs {
        check: 1,
        files: vec![Output {
            path: "app.tar.gz".into(),
            blob,
            size: 6,
        }],
    };
    assert_eq!(
        world.stranger(&swapped).unwrap_err().code,
        code::UNAUTHORIZED
    );
    let Reply::Outputs(none) = world
        .chain
        .query(PROGRAM, &Query::Outputs { check: 1 })
        .unwrap()
    else {
        panic!("outputs answers Outputs");
    };
    assert_eq!(none, None, "the stranger's outputs were not kept");
    assert_eq!(world.check(1).state, State::Running);
    world.act(&swapped).unwrap();
    world.act(&passed).unwrap();
    let check = world.check(1);
    assert_eq!(
        (check.state, check.reporter),
        (State::Passed, Some(OWNER_ACCOUNT))
    );
    let errored = Op::Report {
        check: 2,
        state: State::Errored,
        summary: "no runner took it".into(),
        log: None,
    };
    world.stranger(&errored).unwrap();
    let check = world.check(2);
    assert_eq!(
        (check.state, check.reporter),
        (State::Errored, Some(STRANGER_ACCOUNT))
    );
}

// A job that names its runners: only they claim it or end it unclaimed, so a stranger can neither
// run it nor end it; a rerun keeps the names, and a job that names none is open as before.
const NAMED_JOBS: &str = r#"
[on]
push = ["main"]

[[jobs]]
id = "gates"
runs-on = ["pods"]
image = "toolchain"
runners = [11]
steps = ["make check"]

[[jobs]]
id = "lint"
runs-on = ["pods"]
image = "toolchain"
steps = ["make lint"]
"#;

#[test]
fn a_job_that_names_its_runners_is_claimed_reported_and_given_outputs_by_them_alone() {
    let mut world = world();
    world.runner(&["pods"]);
    let root = world.commit(&[], &[("named.toml", NAMED_JOBS)]);
    world.push(None, root, "main");
    assert_eq!(
        world.offers(),
        [2],
        "the program runner is not named, so hears only lint"
    );
    let claimed = world.stranger(&Op::Claim { check: 1 }).unwrap_err();
    assert_eq!(claimed.code, code::UNAUTHORIZED);
    let errored = |check| Op::Report {
        check,
        state: State::Errored,
        summary: "no runner".into(),
        log: None,
    };
    assert_eq!(
        world.stranger(&errored(1)).unwrap_err().code,
        code::UNAUTHORIZED
    );
    assert_eq!(world.check(1).state, State::Queued);
    world.act(&Op::Claim { check: 1 }).unwrap();
    let passed = Op::Report {
        check: 1,
        state: State::Passed,
        summary: String::new(),
        log: None,
    };
    let blob = world.chain.put_blob("chunk", b"built".to_vec()).unwrap();
    let outputs = Op::Outputs {
        check: 1,
        files: vec![Output {
            path: "built".into(),
            blob,
            size: 5,
        }],
    };
    assert_eq!(
        world.stranger(&outputs).unwrap_err().code,
        code::UNAUTHORIZED
    );
    assert_eq!(
        world.stranger(&passed).unwrap_err().code,
        code::UNAUTHORIZED
    );
    world.act(&outputs).unwrap();
    world.act(&passed).unwrap();
    world.stranger(&Op::Rerun { check: 1 }).unwrap();
    let again = world.check(3);
    assert_eq!((again.job.id.as_str(), again.attempt), ("gates", 2));
    assert_eq!(
        world.stranger(&Op::Claim { check: 3 }).unwrap_err().code,
        code::UNAUTHORIZED,
        "a rerun keeps the names"
    );
    world.stranger(&Op::Claim { check: 2 }).unwrap();
    let lint = Op::Report {
        check: 2,
        state: State::Passed,
        summary: String::new(),
        log: None,
    };
    world.stranger(&lint).unwrap();
    assert_eq!(world.check(2).reporter, Some(STRANGER_ACCOUNT));
}

#[test]
fn a_job_that_names_no_runner_in_its_list_is_an_errored_run() {
    let mut world = world();
    let text = NAMED_JOBS.replace("runners = [11]", "runners = []");
    let root = world.commit(&[], &[("named.toml", text.as_str())]);
    world.push(None, root, "main");
    assert!(world.checks(root).is_empty());
    let why = "job \"gates\": runners names at least one account; leave it out for any runner";
    assert_eq!(world.run(1).error.as_deref(), Some(why));
}

// A rerun of a need that passes brings back what its failure skipped, one job at a time down the
// line, each as its next attempt.
#[test]
fn a_rerun_that_passes_brings_back_the_jobs_its_failure_skipped() {
    let mut world = world();
    let root = world.commit(&[], &[("line.toml", LINE)]);
    world.push(None, root, "main");
    end(&world, 1, State::Failed);
    world.act(&Op::Rerun { check: 1 }).unwrap();
    end(&world, 4, State::Passed);
    let sign = world.check(5);
    assert_eq!(
        (sign.job.id.as_str(), sign.attempt, sign.state),
        ("sign", 2, State::Queued)
    );
    let met = Need {
        job: "build".into(),
        check: Some(4),
    };
    assert_eq!(needs(&world, 5), [met]);
    assert_eq!(
        world.check(3).state,
        State::Skipped,
        "publish waits for sign to pass"
    );
    end(&world, 5, State::Passed);
    let publish = world.check(6);
    assert_eq!(
        (publish.job.id.as_str(), publish.attempt, publish.state),
        ("publish", 2, State::Queued)
    );
    end(&world, 6, State::Passed);
    assert_eq!(world.checks(root).len(), 6, "nothing more comes back");
}

const KEEPING: &str = r#"
[on]
push = ["main", "dev"]
change = ["opened", "updated"]
supersede = "unstarted"

[[jobs]]
id = "build"
runs-on = ["pods"]
image = "toolchain"
steps = ["make build"]

[[jobs]]
id = "publish"
runs-on = ["pods"]
image = "toolchain"
needs = ["build"]
steps = ["make publish"]
"#;

#[test]
fn a_push_branch_ending_in_a_star_takes_every_branch_that_starts_so() {
    let text = "[on]\npush = [\"j-*\", \"dev\"]\n\n[[jobs]]\nid = \"schema\"\nruns-on = [\"pods\"]\nimage = \"toolchain\"\nsteps = [\"make schema\"]\n";
    let workflow = crate::workflow::parse(text).unwrap();
    let pushed = |branch: &str| Event::Push {
        reference: format!("refs/heads/{branch}").into_bytes(),
    };
    assert!(workflow.starts_on(&pushed("j-762/charts")));
    assert!(workflow.starts_on(&pushed("dev")));
    assert!(!workflow.starts_on(&pushed("main")));
    assert!(!workflow.starts_on(&pushed("devs")));
    assert!(!workflow.starts_on(&Event::Push {
        reference: b"refs/tags/j-1".to_vec()
    }));
}

const NIGHTLY: &str = r#"
[on]
dispatch = ["nightly"]
trigger = false
supersede = "unstarted"

[[jobs]]
id = "build"
runs-on = ["pods"]
image = "toolchain"
steps = ["make build"]

[[jobs]]
id = "publish"
runs-on = ["pods"]
image = "toolchain"
needs = ["build"]
steps = ["make publish"]
"#;

const AGENT_ACCOUNT: u64 = 905;

fn job_check(world: &World, commit: Oid, job: &str) -> CheckRow {
    world
        .checks(commit)
        .into_iter()
        .find(|check| check.job.id == job)
        .expect("the job has a check at the commit")
}

fn states(checks: &[CheckRow]) -> Vec<State> {
    checks.iter().map(|check| check.state).collect()
}

fn dispatch(branch: &str, payload: &[u8]) -> forge::Op {
    dispatch_of("nightly", branch, payload)
}

fn dispatch_of(event_type: &str, branch: &str, payload: &[u8]) -> forge::Op {
    forge::Op::Dispatch {
        repo: REPO.into(),
        event_type: event_type.into(),
        payload: payload.to_vec(),
        at: forge::Revision::Ref(format!("refs/heads/{branch}").into_bytes()),
    }
}

fn dispatched_runs(world: &World) -> Vec<RunRow> {
    let nightly = Event::Dispatch {
        event_type: "nightly".into(),
    };
    world.runs(nightly, PageRequest::default()).items
}

#[derive(Debug)]
enum Who {
    Writer,
    Stranger,
    Agent,
}

fn forge_by(world: &World, who: &Who, op: &forge::Op) -> Result<Vec<u8>, Error> {
    let signed = |key: &[u8]| Origin::Signed(key.to_vec());
    match who {
        Who::Writer => world.chain.submit(signed(OWNER), forge::PROGRAM, op),
        Who::Stranger => world.chain.submit(signed(STRANGER), forge::PROGRAM, op),
        Who::Agent => {
            let relayed = Runs::Act(AGENT_ACCOUNT, abi::encode(op));
            world.chain.submit(signed(OWNER), RUNNER, &relayed)
        }
    }
}

fn has_ref(world: &World, name: &str) -> bool {
    let asked = forge::Query::RefNames {
        repo: REPO.into(),
        prefix: name.into(),
        page: PageRequest::default(),
    };
    let reply = world.chain.query(forge::PROGRAM, &asked).unwrap();
    let forge::Reply::RefNames { page, .. } = reply else {
        panic!("RefNames answers RefNames: {reply:?}");
    };
    !page.items.is_empty()
}

fn probe(world: &World, name: &str, at: Oid) -> forge::Op {
    let objects: Vec<Object> = world
        .store
        .ids()
        .map(|id| world.store.get(id).unwrap().unwrap())
        .collect();
    let pack = pack::write(objects, Hash::Sha1).unwrap();
    let pack = world.chain.put_blob(forge::PACK_KIND, pack).unwrap();
    let mut request = Vec::new();
    let line = format!("{} {at} {name}\0report-status", Hash::Sha1.zero());
    pktline::push(&mut request, line.as_bytes());
    request.extend_from_slice(pktline::flush());
    forge::Op::Push {
        repo: REPO.into(),
        request,
        pack: Some(pack),
    }
}

#[test]
fn a_claimed_run_of_a_keeping_workflow_runs_on_past_newer_pushes_while_every_other_run_gives_way() {
    let mut world = world();
    let files = [("loud.toml", LOUD), ("keeping.toml", KEEPING)];
    let root = world.commit(&[], &files);
    world.push(None, root, "main");
    let gates = job_check(&world, root, "gates").id;
    let build = job_check(&world, root, "build").id;
    world.act(&Op::Claim { check: gates }).unwrap();
    world.act(&Op::Claim { check: build }).unwrap();
    let next = world.commit(&[root], &files);
    world.push(Some(root), next, "main");
    assert_eq!(
        world.check(gates).state,
        State::Superseded,
        "a workflow that says nothing of supersede keeps today's rule"
    );
    assert_eq!(world.check(build).state, State::Running);
    assert_eq!(job_check(&world, root, "publish").state, State::Waiting);
    let last = world.commit(&[next], &files);
    world.push(Some(next), last, "main");
    assert_eq!(
        states(&world.checks(next)),
        [State::Superseded; 3],
        "a keeping run no runner took gives way"
    );
    assert_eq!(world.check(build).state, State::Running);
    let passed = Op::Report {
        check: build,
        state: State::Passed,
        summary: String::new(),
        log: None,
    };
    world.act(&passed).unwrap();
    assert_eq!(
        job_check(&world, root, "publish").state,
        State::Queued,
        "the taken run goes on to its end"
    );
}

#[test]
fn a_keeping_run_whose_build_passed_keeps_its_queued_publish_past_a_newer_push() {
    let mut world = world();
    let files = [("keeping.toml", KEEPING)];
    let root = world.commit(&[], &files);
    world.push(None, root, "main");
    let build = job_check(&world, root, "build").id;
    end(&world, build, State::Passed);
    assert_eq!(job_check(&world, root, "publish").state, State::Queued);
    let next = world.commit(&[root], &files);
    world.push(Some(root), next, "main");
    assert_eq!(
        job_check(&world, root, "publish").state,
        State::Queued,
        "publish of a taken run was superseded"
    );
}

#[test]
fn a_never_superseded_run_keeps_its_unclaimed_checks_past_newer_pushes() {
    let mut world = world();
    let never = KEEPING.replace("supersede = \"unstarted\"", "supersede = \"never\"");
    let files = [("never.toml", never.as_str())];
    let root = world.commit(&[], &files);
    world.push(None, root, "main");
    let next = world.commit(&[root], &files);
    world.push(Some(root), next, "main");
    let last = world.commit(&[next], &files);
    world.push(Some(next), last, "main");
    for commit in [root, next, last] {
        assert_eq!(
            states(&world.checks(commit)),
            [State::Queued, State::Waiting],
            "a newer push superseded a run that never gives way"
        );
    }
    end(&world, job_check(&world, root, "build").id, State::Passed);
    assert_eq!(job_check(&world, root, "publish").state, State::Queued);
}

#[test]
fn a_supersede_the_parser_does_not_know_refuses_the_file() {
    let odd = KEEPING.replace("supersede = \"unstarted\"", "supersede = \"always\"");
    let error = crate::workflow::parse(&odd)
        .err()
        .expect("the file is refused");
    assert_eq!(
        error,
        "on.supersede takes \"unstarted\" or \"never\", not \"always\""
    );
}

#[test]
fn a_keeping_run_gives_way_only_on_its_own_branch() {
    let mut world = world();
    let files = [("keeping.toml", KEEPING)];
    let root = world.commit(&[], &files);
    world.push(None, root, "main");
    let dev = world.commit(&[root], &files);
    world.push(None, dev, "dev");
    assert_eq!(states(&world.checks(root)), [State::Queued, State::Waiting]);
}

fn seat_agent(chain: &MockChain) {
    use identity_contract::{Category, Kind, Profile, Script, Standing};
    chain.profile(Profile {
        number: AGENT_ACCOUNT,
        name: "agent".into(),
        kind: Kind::Program {
            manager: OWNER_ACCOUNT,
            category: Category::Agent,
            standing: Standing::Active,
            script: Some(Script {
                calls: RUNNER.into(),
                config: String::new(),
            }),
        },
    });
}

fn verdicts(world: &mut World) -> Vec<(bool, bool)> {
    let root = world.commit(&[], &[("nightly.toml", NIGHTLY)]);
    world.push(None, root, "main");
    let mut verdicts = Vec::new();
    for who in [Who::Writer, Who::Stranger, Who::Agent] {
        let name = format!("refs/heads/probe-{who:?}");
        let _ = forge_by(world, &who, &probe(world, &name, root));
        let pushed = has_ref(world, &name);
        let before = dispatched_runs(world).len();
        let _ = forge_by(world, &who, &dispatch("main", b"from the test"));
        let ran = dispatched_runs(world).len() > before;
        verdicts.push((pushed, ran));
    }
    verdicts
}

fn access_list(world: &World, list: ::program::Ownership) {
    let set = access::Op::Set {
        program: forge::PROGRAM.into(),
        key: REPO.into(),
        list: Some(list),
    };
    let owner = Origin::Signed(OWNER.to_vec());
    world.chain.submit(owner, "access", &set).unwrap();
}

#[test]
fn a_dispatch_meets_the_very_gate_a_push_meets_for_a_writer_a_stranger_and_an_agent() {
    let refused = (false, false);
    let admitted = (true, true);
    let mut owned = world_with(|chain| {
        chain.seat::<ownership::Ownership>(ownership::PROGRAM);
        let owner = || Origin::Signed(OWNER.to_vec());
        let mine = ownership::Op::Create {
            name: "mine".into(),
            write: ownership::Writers::Owner,
        };
        let made = chain.submit(owner(), ownership::PROGRAM, &mine).unwrap();
        let policy: ownership::PolicyId = abi::decode(&made).unwrap();
        let default = ownership::Op::SetDefault {
            scope: ownership::Scope::Kind("forge.repo".into()),
            policy: Some(policy),
        };
        chain.submit(owner(), ownership::PROGRAM, &default).unwrap();
        seat_agent(chain);
    });
    assert_eq!(
        verdicts(&mut owned),
        [admitted, refused, refused],
        "an owner-only ownership policy"
    );
    let mut relayed = world_with(|chain| seat_agent(chain));
    let through_runner = ::program::Party::Program(RUNNER.into());
    access_list(&relayed, ::program::Ownership::Listed(vec![through_runner]));
    assert_eq!(
        verdicts(&mut relayed),
        [admitted, refused, admitted],
        "an access list naming the program the agent writes through"
    );
    let mut alone = world_with(|chain| seat_agent(chain));
    access_list(&alone, ::program::Ownership::Owner);
    assert_eq!(
        verdicts(&mut alone),
        [admitted, refused, refused],
        "an owner-only access list"
    );
    let refusal = forge_by(&alone, &Who::Stranger, &dispatch("main", b"")).unwrap_err();
    assert_eq!(refusal.code, code::UNAUTHORIZED, "{}", refusal.message);
}

#[test]
fn a_dispatch_starts_only_the_workflows_whose_on_dispatch_names_its_event() {
    let mut world = world();
    let files = [("changes.toml", CHANGES), ("nightly.toml", NIGHTLY)];
    let root = world.commit(&[], &files);
    world.push(None, root, "main");
    world.forge(&dispatch("main", b"from the test")).unwrap();
    let runs = dispatched_runs(&world);
    let run = &runs[0];
    assert_eq!(
        (run.workflow.as_str(), run.by.clone()),
        ("nightly.toml", Some(Principal::Account(OWNER_ACCOUNT)))
    );
    let checks = world.checks(root);
    let started = [("build", State::Queued), ("publish", State::Waiting)];
    assert_eq!(jobs(&checks), started, "changes.toml names no dispatch");
    let payload = ("DISPATCH_PAYLOAD".to_owned(), "from the test".to_owned());
    assert!(
        checks[0].job.env.contains(&payload),
        "{:?}",
        checks[0].job.env
    );
}
#[test]
fn a_newer_dispatch_replaces_an_untaken_run_and_trigger_passes_over_a_workflow_that_says_trigger_false()
 {
    let mut world = world();
    let root = world.commit(&[], &[("changes.toml", CHANGES), ("nightly.toml", NIGHTLY)]);
    world.push(None, root, "dev");
    let trigger = Op::Trigger {
        repo: REPO.into(),
        commit: root.to_hex(),
    };
    world.act(&trigger).unwrap();
    assert_eq!(jobs(&world.checks(root)), [("review", State::Queued)]);
    world.forge(&dispatch("dev", b"one")).unwrap();
    world.forge(&dispatch("dev", b"two")).unwrap();
    let replaced = [
        State::Queued,
        State::Superseded,
        State::Superseded,
        State::Queued,
        State::Waiting,
    ];
    assert_eq!(
        states(&world.checks(root)),
        replaced,
        "the newer dispatch replaces the untaken run"
    );
    world.act(&Op::Claim { check: 4 }).unwrap();
    world.forge(&dispatch("dev", b"three")).unwrap();
    let kept = [
        State::Queued,
        State::Superseded,
        State::Superseded,
        State::Running,
        State::Waiting,
        State::Queued,
        State::Waiting,
    ];
    assert_eq!(
        states(&world.checks(root)),
        kept,
        "a dispatch never replaces a run a runner took"
    );
}

#[test]
fn a_payload_that_is_not_text_errs_only_the_workflows_that_name_its_event() {
    let mut world = world();
    let root = world.commit(&[], &[("changes.toml", CHANGES), ("nightly.toml", NIGHTLY)]);
    world.push(None, root, "dev");
    world.forge(&dispatch_of("deploy", "dev", &[0xff])).unwrap();
    let elsewhere = Event::Dispatch {
        event_type: "deploy".into(),
    };
    assert!(
        world
            .runs(elsewhere, PageRequest::default())
            .items
            .is_empty()
    );
    assert!(
        world.statuses(root).is_empty(),
        "a dispatch no workflow names leaves the commit's status alone"
    );
    world.forge(&dispatch("dev", &[0xff])).unwrap();
    let why = "the dispatch's payload is not UTF-8 text, which DISPATCH_PAYLOAD hands its jobs";
    let runs = dispatched_runs(&world);
    let errored = runs.last().unwrap();
    assert_eq!(
        (errored.workflow.as_str(), errored.error.as_deref()),
        ("nightly.toml", Some(why))
    );
    assert!(
        world.checks(root).is_empty(),
        "an errored run queues nothing"
    );
    let told = ("nightly.toml".to_owned(), forge::CheckState::Errored);
    assert_eq!(world.statuses(root), [told]);
}

const LOUD_NIGHTLY: &str = r#"
[on]
dispatch = ["nightly"]
trigger = false

[notify]
channel = "engineering"

[[jobs]]
id = "build"
runs-on = ["pods"]
image = "toolchain"
steps = ["make build"]
"#;

fn loud_nightly() -> (World, Oid) {
    let mut world = world();
    let create = chat::Op::CreateChannel {
        channel_id: "engineering".into(),
        name: "engineering".into(),
        post_policy: chat::PostPolicy::Open,
    };
    let owner = Origin::Signed(OWNER.to_vec());
    world.chain.submit(owner, chat::PROGRAM, &create).unwrap();
    let root = world.commit(&[], &[("nightly.toml", LOUD_NIGHTLY)]);
    world.push(None, root, "dev");
    (world, root)
}

fn told_notice(world: &World, message_id: String) -> conversations::Notice {
    let told = conversations::Query::MessageById { message_id };
    let conversations::Reply::Message(Some(row)) =
        world.chain.query(conversations::PROGRAM, &told).unwrap()
    else {
        panic!("the red dispatched run is told in engineering");
    };
    row.notice()
        .expect("the red dispatched run is a notice")
        .clone()
}

#[test]
fn a_dispatched_run_whose_check_ends_red_says_so_in_the_workflow_channel() {
    let (world, root) = loud_nightly();
    world.forge(&dispatch("dev", b"")).unwrap();
    let build = job_check(&world, root, "build").id;
    world.act(&Op::Claim { check: build }).unwrap();
    let failed = Op::Report {
        check: build,
        state: State::Failed,
        summary: "the dist build failed".into(),
        log: None,
    };
    world.act(&failed).unwrap();
    let notice = told_notice(&world, format!("actions-check-{build}"));
    assert_eq!(notice.subject, "nightly.toml on project dispatch nightly");
    assert_eq!(notice.group, format!("check {build}"));
    assert_eq!(notice.status, conversations::message::Status::Failed);
    assert_eq!(notice.concerns, [OWNER_ACCOUNT], "the dispatcher alone");
    let short = &root.to_hex()[..12];
    assert_eq!(
        notice.detail,
        format!("failed at {short}: check {build} (job build, attempt 1). the dist build failed")
    );
}

#[test]
fn a_dispatched_run_that_errs_before_it_queues_says_so_in_the_workflow_channel() {
    let (world, root) = loud_nightly();
    world.forge(&dispatch("dev", &[0xff])).unwrap();
    let runs = dispatched_runs(&world);
    let errored = runs.last().unwrap();
    let why = errored.error.clone().expect("the payload is not text");
    assert!(
        world.checks(root).is_empty(),
        "an errored run queues nothing"
    );
    let notice = told_notice(&world, format!("actions-run-{}", errored.id));
    assert_eq!(notice.subject, "nightly.toml on project dispatch nightly");
    assert_eq!(notice.group, format!("run {}", errored.id));
    assert_eq!(notice.status, conversations::message::Status::Failed);
    assert_eq!(notice.concerns, [OWNER_ACCOUNT], "the dispatcher alone");
    assert_eq!(notice.link, None);
    let short = &root.to_hex()[..12];
    assert_eq!(
        notice.detail,
        format!(
            "errored at {short}: run {}, before it queued a check. {why}",
            errored.id
        )
    );
}

#[test]
fn opening_and_updating_a_change_runs_its_change_workflows_at_its_source_head() {
    let mut world = world();
    let root = world.commit(&[], &[("changes.toml", CHANGES)]);
    world.push(None, root, "main");
    let feature = world.commit(&[root], &[("changes.toml", CHANGES)]);
    world.push(None, feature, "feature");
    world
        .forge(&forge::Op::ChangeOpen {
            repo: REPO.into(),
            from: forge::Revision::Ref(b"refs/heads/feature".to_vec()),
            into: b"refs/heads/main".to_vec(),
            title: "Feature".into(),
            body: String::new(),
            reviewers: Vec::new(),
        })
        .unwrap();
    world.tick();
    assert_eq!(jobs(&world.checks(feature)), [("review", State::Queued)]);
    assert_eq!(world.run(1).event, Event::Opened { n: 1 });
    let later = world.commit(&[feature], &[("changes.toml", CHANGES)]);
    world.push(Some(feature), later, "feature");
    world.tick();
    assert_eq!(
        jobs(&world.checks(feature)),
        [("review", State::Superseded)]
    );
    assert_eq!(jobs(&world.checks(later)), [("review", State::Queued)]);
    assert_eq!(world.run(2).event, Event::Updated { n: 1 });
    assert!(
        world
            .runs(Event::Preview { n: 1 }, PageRequest::first(1))
            .items
            .is_empty()
    );
    let refused = world
        .act(&Op::Preview {
            repo: REPO.into(),
            n: 1,
        })
        .unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
    world
        .act(&Op::Trigger {
            repo: REPO.into(),
            commit: later.to_hex(),
        })
        .unwrap();
    assert_eq!(
        jobs(&world.checks(later)),
        [("review", State::Queued), ("review", State::Queued)]
    );
    assert_eq!(world.run(3).event, Event::Manual);
}

#[test]
fn every_trigger_a_workflow_declares_starts_a_run() {
    let mut world = world();
    let root = world.commit(&[], &[("every.toml", EVERY)]);
    world.push(None, root, "main");
    let feature = world.commit(&[root], &[("every.toml", EVERY)]);
    world.push(None, feature, "feature");
    let declared = [
        Event::Push {
            reference: b"refs/heads/main".to_vec(),
        },
        Event::Opened { n: 1 },
        Event::Updated { n: 1 },
        Event::Manual,
        Event::Dispatch {
            event_type: "nightly".into(),
        },
    ];
    for event in &declared {
        match event {
            Event::Push { .. } => {}
            Event::Opened { .. } => {
                let open = forge::Op::ChangeOpen {
                    repo: REPO.into(),
                    from: forge::Revision::Ref(b"refs/heads/feature".to_vec()),
                    into: b"refs/heads/main".to_vec(),
                    title: "Feature".into(),
                    body: String::new(),
                    reviewers: Vec::new(),
                };
                world.forge(&open).unwrap();
            }
            Event::Updated { .. } => {
                let later = world.commit(&[feature], &[("every.toml", EVERY)]);
                world.push(Some(feature), later, "feature");
            }
            Event::Manual => {
                let trigger = Op::Trigger {
                    repo: REPO.into(),
                    commit: root.to_hex(),
                };
                world.act(&trigger).unwrap();
            }
            Event::Dispatch { .. } => {
                world.forge(&dispatch("main", b"")).unwrap();
            }
            Event::Preview { .. } => unreachable!("no workflow declares a Preview"),
        }
        world.tick();
        let ran = world.runs(event.clone(), PageRequest::first(1)).items;
        assert_eq!(
            ran.len(),
            1,
            "{event:?}, which every.toml declares, starts a run"
        );
    }
    let every = crate::workflow::parse(EVERY).unwrap();
    assert!(!every.starts_on(&Event::Preview { n: 1 }));
}

#[test]
fn a_dispatch_a_taken_or_passed_run_at_its_commit_already_answers_starts_nothing() {
    let mut world = world();
    let root = world.commit(&[], &[("nightly.toml", NIGHTLY)]);
    world.push(None, root, "dev");
    world.forge(&dispatch("dev", b"")).unwrap();
    let build = job_check(&world, root, "build").id;
    world.act(&Op::Claim { check: build }).unwrap();
    world.forge(&dispatch("dev", b"")).unwrap();
    assert_eq!(
        states(&world.checks(root)),
        [State::Running, State::Waiting],
        "a taken run answers the same dispatch at its commit"
    );
    let passed = Op::Report {
        check: build,
        state: State::Passed,
        summary: String::new(),
        log: None,
    };
    world.act(&passed).unwrap();
    end(&world, job_check(&world, root, "publish").id, State::Passed);
    world.forge(&dispatch("dev", b"")).unwrap();
    assert_eq!(
        states(&world.checks(root)),
        [State::Passed, State::Passed],
        "a passed run answers it too"
    );
    let runs = dispatched_runs(&world);
    let short = &root.to_hex()[..12];
    let answered = format!(
        "run {} already answers this dispatch at {short}",
        runs[0].id
    );
    let errors: Vec<Option<&str>> = runs.iter().map(|run| run.error.as_deref()).collect();
    assert_eq!(
        errors,
        [None, Some(answered.as_str()), Some(answered.as_str())]
    );
    assert!(
        !world
            .statuses(root)
            .iter()
            .any(|(_, state)| *state == forge::CheckState::Errored),
        "an answered dispatch tells forge nothing"
    );
    world.forge(&dispatch("dev", b"another")).unwrap();
    assert_eq!(
        world.checks(root).len(),
        4,
        "another payload is another dispatch"
    );
    end(&world, 3, State::Failed);
    world.forge(&dispatch("dev", b"another")).unwrap();
    assert_eq!(world.checks(root).len(), 6, "a failed run answers nothing");
}

const MERGE_GATES: &str =
    "[on]\nmerge = true\n\n[[jobs]]\nid = \"unit\"\nruns-on = [\"pods\"]\nsteps = [\"true\"]\n";

fn staged_merge(world: &World) -> Option<forge::StagedMerge> {
    let asked = forge::Query::MergeLine {
        repo: REPO.into(),
        into: b"refs/heads/main".to_vec(),
        page: PageRequest::default(),
    };
    let reply = world.chain.query(forge::PROGRAM, &asked).unwrap();
    let forge::Reply::MergeLine { staged, .. } = reply else {
        panic!("a merge line answers MergeLine: {reply:?}");
    };
    staged
}

fn ask_to_merge(world: &mut World, workflows: &[(&str, &str)]) -> Oid {
    let require = forge::Op::RequireStatus {
        repo: REPO.into(),
        context: "merge".into(),
        reporter: forge::Principal::Account(903),
        required: true,
    };
    world.forge(&require).unwrap();
    let root = world.commit(&[], workflows);
    world.push(None, root, "main");
    let feature = world.commit(&[root], workflows);
    world.push(None, feature, "feature");
    let open = forge::Op::ChangeOpen {
        repo: REPO.into(),
        from: forge::Revision::Ref(b"refs/heads/feature".to_vec()),
        into: b"refs/heads/main".to_vec(),
        title: "Feature".into(),
        body: String::new(),
        reviewers: vec![forge::Principal::Account(STRANGER_ACCOUNT)],
    };
    world.forge(&open).unwrap();
    let ask = forge::Op::MergeAsk {
        repo: REPO.into(),
        n: 1,
        expected_from: feature.to_hex(),
    };
    world.forge(&ask).unwrap();
    let staged = staged_merge(world).expect("the change's squash is staged");
    Oid::from_hex(Hash::Sha1, staged.commit.as_bytes()).unwrap()
}

fn end_merge_check(world: &World, commit: Oid, state: State) {
    let checks = world.checks(commit);
    assert_eq!(checks.len(), 1, "one merge job");
    world
        .act(&Op::Claim {
            check: checks[0].id,
        })
        .unwrap();
    let report = Op::Report {
        check: checks[0].id,
        state,
        summary: "exit code".into(),
        log: None,
    };
    world.act(&report).unwrap();
}

#[test]
fn a_staged_merge_commit_runs_the_merge_workflows_and_lands_once_they_pass() {
    let mut world = world();
    world.runner(&["pods"]);
    let commit = ask_to_merge(&mut world, &[("merge.toml", MERGE_GATES)]);
    assert_eq!(
        world.statuses(commit),
        [("merge.toml#unit".to_owned(), forge::CheckState::Pending)]
    );
    end_merge_check(&world, commit, State::Passed);
    assert_eq!(
        world.statuses(commit),
        [
            ("merge".to_owned(), forge::CheckState::Passed),
            ("merge.toml#unit".to_owned(), forge::CheckState::Passed),
        ]
    );
    assert_eq!(staged_merge(&world), None);
}

#[test]
fn a_failed_merge_check_fails_the_merge_status_once() {
    let mut world = world();
    world.runner(&["pods"]);
    let commit = ask_to_merge(&mut world, &[("merge.toml", MERGE_GATES)]);
    end_merge_check(&world, commit, State::Failed);
    assert_eq!(
        world.statuses(commit),
        [
            ("merge".to_owned(), forge::CheckState::Failed),
            ("merge.toml#unit".to_owned(), forge::CheckState::Failed),
        ]
    );
    assert_eq!(staged_merge(&world), None);
    let runs = world.runs(Event::Preview { n: 1 }, PageRequest::default());
    assert_eq!(runs.items.len(), 1);
}

#[test]
fn a_merge_workflow_that_does_not_read_errors_the_merge_status() {
    let mut world = world();
    let broken = "[on]\nmerge = true\nwhen = 1\n";
    let require = forge::Op::RequireStatus {
        repo: REPO.into(),
        context: "merge".into(),
        reporter: forge::Principal::Account(903),
        required: true,
    };
    world.forge(&require).unwrap();
    let root = world.commit(&[], &[("broken.toml", broken)]);
    world.push(None, root, "main");
    let feature = world.commit(&[root], &[("broken.toml", broken)]);
    world.push(None, feature, "feature");
    let open = forge::Op::ChangeOpen {
        repo: REPO.into(),
        from: forge::Revision::Ref(b"refs/heads/feature".to_vec()),
        into: b"refs/heads/main".to_vec(),
        title: "Feature".into(),
        body: String::new(),
        reviewers: vec![forge::Principal::Account(STRANGER_ACCOUNT)],
    };
    world.forge(&open).unwrap();
    let ask = forge::Op::MergeAsk {
        repo: REPO.into(),
        n: 1,
        expected_from: feature.to_hex(),
    };
    world.forge(&ask).unwrap();
    assert_eq!(staged_merge(&world), None, "the errored merge took it out");
    let runs = world.runs(Event::Preview { n: 1 }, PageRequest::default());
    let commit = Oid::from_hex(Hash::Sha1, runs.items[0].commit.as_bytes()).unwrap();
    assert_eq!(
        world.statuses(commit),
        [
            ("broken.toml".to_owned(), forge::CheckState::Errored),
            ("merge".to_owned(), forge::CheckState::Errored),
        ]
    );
}

#[test]
fn a_merge_commit_with_no_merge_workflow_passes_at_once() {
    let mut world = world();
    let require = forge::Op::RequireStatus {
        repo: REPO.into(),
        context: "merge".into(),
        reporter: forge::Principal::Account(903),
        required: true,
    };
    world.forge(&require).unwrap();
    let root = world.commit(&[], &[("gates.toml", GATES)]);
    world.push(None, root, "main");
    let feature = world.commit(&[root], &[("gates.toml", GATES)]);
    world.push(None, feature, "feature");
    let open = forge::Op::ChangeOpen {
        repo: REPO.into(),
        from: forge::Revision::Ref(b"refs/heads/feature".to_vec()),
        into: b"refs/heads/main".to_vec(),
        title: "Feature".into(),
        body: String::new(),
        reviewers: vec![forge::Principal::Account(STRANGER_ACCOUNT)],
    };
    world.forge(&open).unwrap();
    let ask = forge::Op::MergeAsk {
        repo: REPO.into(),
        n: 1,
        expected_from: feature.to_hex(),
    };
    world.forge(&ask).unwrap();
    assert_eq!(staged_merge(&world), None, "it landed");
    let runs = world.runs(Event::Preview { n: 1 }, PageRequest::default());
    assert!(
        runs.items.is_empty(),
        "gates.toml runs on pushes, not merges"
    );
}
