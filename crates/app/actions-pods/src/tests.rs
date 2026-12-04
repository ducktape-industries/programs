// actions-pods on a MockChain with the scheduler and awaits roles, a stand-in for actions and one
// for compute, the test playing the machine that claims a run: an offer run the block after, the
// check claimed, its run asked of compute, the run's events heard and the check reported.
use ::program::section::{CUSTOM, MODULE};
use ::program::{
    Awaiting, BlobId, Ctx, Error, ExecCtx, MockChain, MockHost, Origin, Program, ProgramId,
    QueryCtx, Reply as Wanted, Scheme, Ticket, code, invalid, not_found, wrong_state,
};
use actions::{CheckRow, Input, Job, Need, Offer, Output, OutputsRow, PageResponse, State};
use awaits_contract::Resolve as _;
use borsh::{BorshDeserialize, BorshSerialize};
use programs::{Entry, Genesis, Programs};
use serde_json::{Value, json};
use store::{Item, Map};
use valset::{Genesis as Founding, Member, Valset};

use crate::*;

const ADA: [u8; 32] = [1; 32];
const BO: [u8; 32] = [2; 32];
const OWNER: &[u8] = b"owner-key";
const COMMIT: &str = "1111111111111111111111111111111111111111";
const PASSED: &str = "run 1 ended: exit code 0";

type Report = (u64, State, String, Option<String>);

const REFUSED: u64 = 9;
const AGAIN: u64 = 3;
// A check that needs job `build`, met by check BUILT; and one whose need, met by STRAYED, names an
// output that climbs out of its folder.
const NEEDY: u64 = 5;
const ASTRAY: u64 = 6;
const BUILT: u64 = 11;
const STRAYED: u64 = 12;
const TRUSTING: u64 = 17;
// A check whose job states cpu = "4", and one whose cpu is no whole count of cores.
const CORED: u64 = 18;
const UNCOUNTED: u64 = 19;

const CLAIMED: Item<Vec<u64>> = Item::new("claimed");
const REPORTS: Item<Vec<Report>> = Item::new("reports");
const RERUN: Item<bool> = Item::new("rerun");
const OUTS: Item<Vec<(u64, Vec<Output>)>> = Item::new("outs");
const REGISTERED: Item<Vec<Vec<String>>> = Item::new("registered");

const ASKED: Map<u64, Asked> = Map::new("asked/");
const COUNT: Item<u64> = Item::new("count");
const CANCELLED: Item<Vec<u64>> = Item::new("cancelled");

struct Stand;

impl Program for Stand {
    const NAME: &'static str = actions::PROGRAM;
    type Op = actions::Op;
    type Query = actions::Query;
    type Reply = actions::Reply;

    fn execute(ctx: &ExecCtx, op: actions::Op) -> Result<(), Error> {
        match op {
            actions::Op::Register { labels, .. } => {
                let mut registered = REGISTERED.get(ctx)?.unwrap_or_default();
                registered.push(labels);
                REGISTERED.put(ctx, &registered);
                Ok(())
            }
            actions::Op::Claim { check } if check == REFUSED => Err(invalid(
                "the stand-in refuses this claim for its own reasons",
            )),
            actions::Op::Claim { check } => {
                if state_of(ctx, check)? != State::Queued {
                    return Err(wrong_state(format!("check {check} is not queued")));
                }
                let mut claimed = CLAIMED.get(ctx)?.unwrap_or_default();
                claimed.push(check);
                CLAIMED.put(ctx, &claimed);
                Ok(())
            }
            actions::Op::Report {
                check,
                state,
                summary,
                log,
            } => {
                let now = state_of(ctx, check)?;
                let moot = matches!(state, State::Errored | State::Superseded);
                let unclaimed = now == State::Queued && moot;
                if now != State::Running && !unclaimed {
                    return Err(wrong_state(format!("check {check} is not running")));
                }
                let mut reports = REPORTS.get(ctx)?.unwrap_or_default();
                reports.push((check, state, summary, log));
                REPORTS.put(ctx, &reports);
                Ok(())
            }
            actions::Op::Rerun { .. } => {
                RERUN.put(ctx, &true);
                Ok(())
            }
            actions::Op::Outputs { check, files } => {
                let mut kept = OUTS.get(ctx)?.unwrap_or_default();
                kept.push((check, files));
                OUTS.put(ctx, &kept);
                Ok(())
            }
            _ => Err(invalid("the stand-in takes registers, claims and reports")),
        }
    }

    fn query(ctx: &QueryCtx, query: actions::Query) -> Result<actions::Reply, Error> {
        match query {
            actions::Query::Check { id } => Ok(actions::Reply::Check(Some(row_now(ctx, id)?))),
            actions::Query::Checks { .. } => {
                let mut ids = vec![1];
                if RERUN.get(ctx)?.unwrap_or(false) {
                    ids.push(AGAIN);
                }
                let items = ids
                    .into_iter()
                    .map(|id| row_now(ctx, id))
                    .collect::<Result<Vec<_>, Error>>()?;
                let height = ctx.env().height;
                let page = PageResponse {
                    height,
                    items,
                    next: None,
                };
                Ok(actions::Reply::Checks(page))
            }
            actions::Query::Needs { check } => Ok(actions::Reply::Needs(needs_of(check))),
            actions::Query::Outputs { check } => Ok(actions::Reply::Outputs(outputs_of(check))),
            actions::Query::Asks { check } => Ok(actions::Reply::Asks(asks_of(check))),
            _ => Err(invalid("the stand-in answers checks")),
        }
    }
}

// The stand-in for compute: a run asked parks its caller until the test, as the machine that
// claimed it, ends it, or until it expires or is cancelled unclaimed; its events go to the
// caller's deliver tag as compute's queue sends them.
#[derive(Clone, Debug, BorshSerialize, BorshDeserialize)]
struct Asked {
    requester: ProgramId,
    body: Vec<u8>,
    want: compute::Want,
    every: u64,
    keep: String,
    deliver: Vec<u8>,
    ticket: Ticket,
    claimed: bool,
}

struct Machine;

impl Program for Machine {
    const NAME: &'static str = compute::PROGRAM;
    type Op = compute::Op;
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, _: ()) -> Result<(), Error> {
        Err(invalid("the stand-in answers no query"))
    }
}

fn asked(ctx: &QueryCtx, id: u64) -> Result<Asked, Error> {
    ASKED
        .get(ctx, &id)?
        .ok_or_else(|| not_found(format!("no open run {id}")))
}

fn closed(ctx: &ExecCtx, id: u64, answer: Result<Vec<u8>, Error>) -> Result<(), Error> {
    let run = asked(ctx, id)?;
    ASKED.remove(ctx, &id);
    ctx.resolve(run.ticket, answer).map(drop)
}

impl Awaiting for Machine {
    async fn execute(ctx: Ctx, op: compute::Op) -> Result<(), Error> {
        match op {
            compute::Op::Run {
                body,
                want,
                every,
                keep,
                deliver,
                ..
            } => {
                let requester = ctx.env().sending_program()?;
                let id = COUNT.get(&ctx)?.unwrap_or(0) + 1;
                COUNT.put(&ctx, &id);
                let ticket = ctx.defer()?;
                let run = Asked {
                    requester,
                    body,
                    want,
                    every,
                    keep,
                    deliver,
                    ticket,
                    claimed: false,
                };
                ASKED.put(&ctx, &id, &run);
                Ok(())
            }
            compute::Op::Claim { id } => {
                let mut run = asked(&ctx, id)?;
                run.claimed = true;
                ASKED.put(&ctx, &id, &run);
                Ok(())
            }
            compute::Op::Cancel { id } => {
                let run = asked(&ctx, id)?;
                let mut cancelled = CANCELLED.get(&ctx)?.unwrap_or_default();
                cancelled.push(id);
                CANCELLED.put(&ctx, &cancelled);
                match run.claimed {
                    true => Ok(()),
                    false => {
                        let withdrawn =
                            Error::new("queue_withdrawn", format!("run {id} was cancelled"));
                        closed(&ctx, id, Err(withdrawn))
                    }
                }
            }
            compute::Op::Events(events) => {
                for event in events {
                    let run = asked(&ctx, event.id)?;
                    let mut payload = run.deliver.clone();
                    payload.extend(abi::encode(&event));
                    ctx.emit_raw(run.requester, payload, Wanted::Wanted);
                }
                Ok(())
            }
            compute::Op::End { id, end, .. } => {
                let answer = match end {
                    compute::End::Complete(output) => Ok(output),
                    compute::End::Cut(why) => Err(Error::new("queue_stream_cut", why)),
                    compute::End::Lost(why) => Err(Error::new("queue_node_lost", why)),
                };
                closed(&ctx, id, answer)
            }
            compute::Op::Expire { id } => {
                let expired = Error::new("queue_expired", format!("request {id} expired"));
                closed(&ctx, id, Err(expired))
            }
            _ => Err(invalid(
                "the stand-in takes runs, claims, cancels, events and ends",
            )),
        }
    }
}

fn needs_of(check: u64) -> Vec<Need> {
    let met = match check {
        NEEDY => BUILT,
        ASTRAY => STRAYED,
        _ => return Vec::new(),
    };
    vec![Need {
        job: "build".into(),
        check: Some(met),
    }]
}

fn asks_of(check: u64) -> Option<actions::Asks> {
    let cpu = match check {
        CORED => "4",
        UNCOUNTED => "500m",
        _ => return None,
    };
    Some(actions::Asks {
        cpu: Some(cpu.into()),
        ..actions::Asks::default()
    })
}

fn outputs_of(check: u64) -> Option<OutputsRow> {
    let path = match check {
        BUILT => "dist/app.tar.gz",
        STRAYED => "../../etc/passwd",
        _ => return None,
    };
    let files = vec![Output {
        path: path.into(),
        blob: BlobId::Sha256([0xab; 32]),
        size: 7,
    }];
    Some(OutputsRow { by: 1, files })
}

fn state_of(ctx: &QueryCtx, id: u64) -> Result<State, Error> {
    let reports = REPORTS.get(ctx)?.unwrap_or_default();
    if let Some((_, state, _, _)) = reports.iter().find(|report| report.0 == id) {
        return Ok(*state);
    }
    let claimed = CLAIMED.get(ctx)?.unwrap_or_default();
    Ok(match claimed.contains(&id) {
        true => State::Running,
        false => State::Queued,
    })
}

fn row_now(ctx: &QueryCtx, id: u64) -> Result<CheckRow, Error> {
    Ok(CheckRow {
        state: state_of(ctx, id)?,
        ..check_row(id)
    })
}

fn check_row(id: u64) -> CheckRow {
    CheckRow {
        id,
        run: 1,
        repo: "programs".into(),
        commit: COMMIT.into(),
        workflow: "gates.toml".into(),
        attempt: if id == AGAIN { 2 } else { 1 },
        job: Job {
            id: "gates".into(),
            runs_on: match id == TRUSTING {
                true => vec!["pods".into(), "trusted".into()],
                false => vec!["pods".into()],
            },
            image: "toolchain".into(),
            steps: vec!["cargo test --locked".into()],
            env: vec![("FEATURE_SETS".into(), "forge:program".into())],
            inputs: vec![Input {
                path: "/work/fixture-input".into(),
                files: "/shared/work/fixture-input".into(),
            }],
        },
        state: State::Queued,
        claimant: None,
        reporter: None,
        queued: 1,
        started: None,
        finished: None,
        summary: String::new(),
        log: None,
    }
}

struct Node {
    chain: MockChain,
    height: u64,
    time: u64,
}

fn node() -> Node {
    let mut chain = MockChain::founded(MockHost::roles());
    chain.seat::<identity::Identity>(identity::PROGRAM);
    chain.seat::<Valset>("valset");
    chain.seat::<awaits::Awaits>(awaits::PROGRAM);
    chain.seat::<::scheduler::Scheduler>(::scheduler::PROGRAM);
    chain.seat::<access::Access>("access");
    chain.seat_awaiting::<Machine>(compute::PROGRAM);
    chain.seat::<Stand>(actions::PROGRAM);
    chain.seat_awaiting::<ActionsPods>(PROGRAM);
    let members = [ADA, BO].map(|key| Member {
        key: key.to_vec(),
        address: None,
        halo: "node.example.org:9100".into(),
    });
    let genesis = Founding {
        validators: members.to_vec(),
        member_cap: 8,
        queries: valset_contract::QueryPolicy::Signed,
    };
    chain.init("valset", &genesis).unwrap();
    let create = identity::Op::Create {
        name: "Owner".into(),
        scheme: Scheme::Ed25519,
    };
    let owner = Origin::Signed(OWNER.to_vec());
    chain.submit(owner, identity::PROGRAM, &create).unwrap();
    chain.init(PROGRAM, &runner_config()).unwrap();
    chain.seat::<Programs>(programs::PROGRAM);
    listed(&chain, b"0");
    chain.at(2, 1_000);
    Node {
        chain,
        height: 2,
        time: 1_000,
    }
}

fn code(build: &[u8]) -> Vec<u8> {
    let name = b"ducktape.build";
    let mut body = vec![name.len() as u8];
    body.extend(name);
    body.extend(build);
    let mut code = MODULE.to_vec();
    code.extend([1, 1, 0, CUSTOM, body.len() as u8]);
    code.extend(body);
    code
}

fn trusted() -> compute::Want {
    compute::Want {
        labels: vec!["trusted".into()],
    }
}

fn runner_config() -> Config {
    Config {
        labels: vec!["pods".into()],
        wants: vec![("trusted".into(), trusted())],
        lines: vec!["refs/heads/dev".into()],
    }
}

fn listed(chain: &MockChain, build: &[u8]) {
    let entry = |program: &str, code: Vec<u8>| Entry {
        program: program.into(),
        code: chain.put_blob(programs::CODE_KIND, code).unwrap(),
        params: match program == PROGRAM {
            true => abi::encode(&runner_config()),
            false => Vec::new(),
        },
    };
    let genesis = Genesis {
        programs: vec![entry(PROGRAM, code(build)), entry("valset", code(b""))],
        views: Vec::new(),
        hooks: Vec::new(),
        roles: ::program::Roles::default(),
        namespaces: Vec::new(),
    };
    chain.init(programs::PROGRAM, &genesis).unwrap();
}

impl Node {
    fn after(&mut self, ms: u64) {
        self.height += 1;
        self.time += ms;
        self.chain.at(self.height, self.time);
    }

    fn offer(&self, check: u64) -> Result<Vec<u8>, Error> {
        let from_actions = Origin::Program(actions::PROGRAM.into());
        self.chain
            .submit(from_actions, PROGRAM, &Op::Offer(Offer { check }))
    }

    // The check offered and its scheduled run taken, two seconds of blocks apart.
    fn started(&mut self, check: u64) {
        self.offer(check).unwrap();
        self.after(2_000);
        self.after(0);
    }

    fn sweep(&self) {
        let anyone = Origin::Signed(OWNER.to_vec());
        self.chain.submit(anyone, PROGRAM, &Op::Sweep).unwrap();
    }

    fn asked(&self) -> Vec<(u64, Asked)> {
        let machine = self.chain.host(compute::PROGRAM);
        let read = machine.query(MockHost::env(compute::PROGRAM));
        ASKED.all(&read).unwrap()
    }

    fn ask(&self) -> (u64, Asked) {
        let [run] = self.asked().try_into().expect("one run asked");
        run
    }

    fn body(&self) -> Value {
        serde_json::from_slice(&self.ask().1.body).unwrap()
    }

    fn cancelled(&self) -> Vec<u64> {
        let machine = self.chain.host(compute::PROGRAM);
        let read = machine.query(MockHost::env(compute::PROGRAM));
        CANCELLED.get(&read).unwrap().unwrap_or_default()
    }

    fn machine(&self, op: &compute::Op) {
        let ada = Origin::Signed(ADA.to_vec());
        self.chain.submit(ada, compute::PROGRAM, op).unwrap();
    }

    fn claim(&self, id: u64) {
        self.machine(&compute::Op::Claim { id });
    }

    fn say(&self, id: u64, seq: u64, name: &str, said: Value) {
        let event = Event {
            id,
            seq,
            data: compute::event(name, &said.to_string()),
        };
        self.machine(&compute::Op::Events(vec![event]));
    }

    fn beat(&self, id: u64, seq: u64, log: Value) {
        self.say(id, seq, "alive", json!({"run": id, "log": log}));
    }

    fn end_stream(&self, id: u64, events: u64) {
        let end = compute::End::Complete(compute::stream_end());
        self.machine(&compute::Op::End { id, events, end });
    }

    fn ended(&self, id: u64, seq: u64, end: Value) {
        self.say(id, seq, "ended", end);
        self.end_stream(id, seq + 1);
    }

    fn refused(&self, id: u64, why: &str) {
        self.say(id, 0, "refused", json!({"run": id, "error": why}));
        self.end_stream(id, 1);
    }

    fn reports(&self) -> Vec<Report> {
        let stand = self.chain.host(actions::PROGRAM);
        let read = stand.query(MockHost::env(actions::PROGRAM));
        REPORTS.get(&read).unwrap().unwrap_or_default()
    }

    fn report_by_hand(&self, check: u64) {
        let report = actions::Op::Report {
            check,
            state: State::Passed,
            summary: "a person ran it".into(),
            log: None,
        };
        let owner = Origin::Signed(OWNER.to_vec());
        self.chain.submit(owner, actions::PROGRAM, &report).unwrap();
    }

    fn registered(&self) -> Vec<Vec<String>> {
        let stand = self.chain.host(actions::PROGRAM);
        let read = stand.query(MockHost::env(actions::PROGRAM));
        REGISTERED.get(&read).unwrap().unwrap_or_default()
    }

    fn outputs(&self) -> Vec<(u64, Vec<Output>)> {
        let stand = self.chain.host(actions::PROGRAM);
        let read = stand.query(MockHost::env(actions::PROGRAM));
        OUTS.get(&read).unwrap().unwrap_or_default()
    }

    fn run(&self, check: u64) -> Option<RunView> {
        let Reply::Run(row) = self.chain.query(PROGRAM, &Query::Run { check }).unwrap() else {
            panic!("run answers Run");
        };
        row
    }

    fn progress(&self, check: u64) -> Option<Progress> {
        let asked = Query::Progress { check };
        let Reply::Progress(read) = self.chain.query(PROGRAM, &asked).unwrap() else {
            panic!("progress answers Progress");
        };
        read
    }

    fn pods(&self) -> Vec<(u64, crate::PodView)> {
        let page = crate::PageRequest::default();
        let Reply::Pods(rows) = self.chain.query(PROGRAM, &Query::Pods { page }).unwrap() else {
            panic!("pods answers Pods");
        };
        assert!(rows.next.is_none(), "a test holds fewer runs than a page");
        rows.items
    }

    fn held(&self) -> Vec<u64> {
        self.pods().into_iter().map(|(check, _)| check).collect()
    }

    fn machines(&self) -> Vec<(u64, crate::Machine)> {
        let pods = self.pods().into_iter();
        pods.map(|(check, held)| (check, held.machine)).collect()
    }
}

fn end(outcome: &str, line: &str) -> Value {
    let kept = json!({"path": kept_at(), "snapshot": {"sha256": "5a".repeat(32)}});
    json!({"run": 1, "outcome": outcome, "exit_code": 0, "line": line, "tail": "", "kept": kept, "outputs": null})
}

fn kept_at() -> String {
    format!("/home/actions-pods/checks/programs/{COMMIT}/gates/gates-1")
}

fn kept_log() -> String {
    format!("{}/log", kept_at())
}

fn passed() -> Vec<Report> {
    vec![(1, State::Passed, PASSED.to_owned(), Some(kept_log()))]
}

fn ran_to_its_end(end: Value) -> Node {
    let mut node = node();
    node.started(1);
    let (id, _) = node.ask();
    node.claim(id);
    node.after(1_000);
    node.ended(id, 0, end);
    node
}

#[test]
fn the_runner_registers_every_label_its_params_name_and_register_sends_them_again() {
    let node = node();
    assert_eq!(node.registered(), [["pods", "trusted"]]);
    let anyone = Origin::Signed(OWNER.to_vec());
    node.chain.submit(anyone, PROGRAM, &Op::Register).unwrap();
    assert_eq!(
        node.registered(),
        [["pods", "trusted"], ["pods", "trusted"]]
    );
}

#[test]
fn an_offered_check_is_claimed_and_asks_compute_one_run_of_its_job() {
    let mut node = node();
    node.started(1);
    assert!(node.reports().is_empty());
    assert_eq!(node.held(), [1]);
    let (_, run) = node.ask();
    assert_eq!(run.want, compute::Want::default());
    assert_eq!(run.every, 64_000, "half of a 64-block wait of 2 s blocks");
    assert_eq!(run.deliver, heard_as(1));
    assert_eq!(run.keep, kept_at());
    let body = node.body();
    assert_eq!(body["toolchain"], "toolchain");
    let forge = json!({"repo": "programs", "commit": COMMIT, "depth": 1});
    let forged = json!({"path": "programs", "forge": forge});
    assert_eq!(body["inputs"][0], forged);
    let given =
        json!({"path": "/work/fixture-input", "files": {"path": "/shared/work/fixture-input"}});
    assert_eq!(body["inputs"][1], given);
    assert_eq!(body["env"], json!({"FEATURE_SETS": "forge:program"}));
    assert_eq!(body["keep"], json!({"outputs": "blobs"}));
    let unheld = json!({"line": "programs refs/heads/dev", "writes": false});
    assert_eq!(body["cache"], unheld, "no forge here holds the commit");
    let label = body["label"].as_str().unwrap_or_default();
    assert!(label.starts_with("check ") && label.ends_with(" programs/gates/gates"));
    let script = "set -e\nexport NEEDS=\"$WORK/needs\"\ncd \"$WORK\"/'programs'\n\
                  printf '%s\\n' '$ cargo test --locked'\ncargo test --locked\n";
    assert_eq!(body["command"], json!(["sh", "-c", script]));
}

#[test]
fn a_check_writes_the_first_line_whose_ref_holds_its_commit_and_else_reads_the_first() {
    let lines = ["refs/heads/dev".to_owned(), "refs/heads/main".to_owned()];
    let on_main = crate::rules::line_for("app", &lines, |line| line == "refs/heads/main");
    assert_eq!(
        on_main,
        json!({"line": "app refs/heads/main", "writes": true})
    );
    let on_both = crate::rules::line_for("app", &lines, |_| true);
    assert_eq!(
        on_both,
        json!({"line": "app refs/heads/dev", "writes": true})
    );
    let nowhere = crate::rules::line_for("app", &lines, |_| false);
    assert_eq!(
        nowhere,
        json!({"line": "app refs/heads/dev", "writes": false})
    );
    let unlined = crate::rules::line_for("app", &[], |_| true);
    assert_eq!(unlined, serde_json::Value::Null);
}

#[test]
fn a_check_whose_job_runs_on_a_mapped_label_asks_that_labels_want() {
    for (check, want) in [(TRUSTING, trusted()), (1, compute::Want::default())] {
        let mut node = node();
        node.started(check);
        assert_eq!(node.ask().1.want, want);
    }
}

#[test]
fn a_check_whose_job_states_cpu_asks_that_many_cores_and_one_stating_none_asks_the_machine() {
    for (check, cores) in [(CORED, json!(4)), (1, Value::Null)] {
        let mut node = node();
        node.started(check);
        assert_eq!(node.body()["cores"], cores);
    }
}

#[test]
fn a_check_whose_cpu_is_no_whole_count_of_cores_errs_and_asks_no_run() {
    let mut node = node();
    node.started(UNCOUNTED);
    let why = "its job's cpu \"500m\" is not a whole count of cores above zero";
    assert_eq!(
        node.reports(),
        [(UNCOUNTED, State::Errored, why.to_owned(), None)]
    );
    assert!(node.asked().is_empty() && node.held().is_empty());
}

#[test]
fn a_run_that_ends_passed_passes_the_check_with_the_outputs_it_kept() {
    let mut kept = end("passed", PASSED);
    let blob = "ab".repeat(32);
    kept["outputs"] = json!([{"path": "summary.txt", "blob": {"sha256": blob}, "size": 5}]);
    let node = ran_to_its_end(kept);
    assert_eq!(node.reports(), passed());
    let output = Output {
        path: "summary.txt".into(),
        blob: BlobId::Sha256([0xab; 32]),
        size: 5,
    };
    assert_eq!(node.outputs(), [(1, vec![output])]);
    assert!(node.held().is_empty() && node.asked().is_empty());
    let row = node.run(1).unwrap();
    assert_eq!(
        (row.machine, row.block_ms, row.every),
        (crate::Machine::LetGo(Some(1)), 2_000, 64)
    );
}

#[test]
fn a_held_run_reads_as_queued_for_a_machine_until_a_machine_claims_it() {
    let mut node = node();
    node.started(1);
    let (id, _) = node.ask();
    let check = node.held()[0];
    assert_eq!(
        node.run(check).unwrap().machine,
        crate::Machine::QueuedForAMachine
    );
    assert_eq!(
        node.machines(),
        [(check, crate::Machine::QueuedForAMachine)]
    );
    node.claim(id);
    node.beat(id, 0, json!({"bytes": 0, "line": ""}));
    assert_eq!(
        node.run(check).unwrap().machine,
        crate::Machine::Claimed(id)
    );
    assert_eq!(node.machines(), [(check, crate::Machine::Claimed(id))]);
    let lost = json!({"run": id, "node": "ada", "why": "its node left"});
    let line = format!("run {id} was lost by node ada (its node left) and is queued again");
    node.say(id, 1, "note", json!({"line": line, "requeued": lost}));
    assert_eq!(
        node.run(check).unwrap().machine,
        crate::Machine::QueuedForAMachine
    );
    assert_eq!(
        node.machines(),
        [(check, crate::Machine::QueuedForAMachine)]
    );
    node.claim(id);
    node.beat(id, 2, json!({"bytes": 9, "line": "compiling"}));
    assert_eq!(
        node.run(check).unwrap().machine,
        crate::Machine::Claimed(id)
    );
    assert_eq!(node.machines(), [(check, crate::Machine::Claimed(id))]);
}

#[test]
fn a_run_that_failed_fails_the_check_and_one_whose_log_was_not_kept_links_none() {
    let failed = ran_to_its_end(end("failed", "run 1 ended: exit code 1"));
    let reports = failed.reports();
    assert_eq!(reports[0].1, State::Failed);
    assert_eq!(reports[0].3, Some(kept_log()));
    let mut unkept = end("errored", "run 1 ended: its log and out were not kept");
    unkept["kept"] = Value::Null;
    let errored = ran_to_its_end(unkept);
    let reports = errored.reports();
    assert_eq!((reports[0].1, reports[0].3.clone()), (State::Errored, None));
}

#[test]
fn a_passed_run_whose_log_and_out_were_not_kept_errs_its_check() {
    let mut unkept = end("passed", PASSED);
    unkept["kept"] = Value::Null;
    let node = ran_to_its_end(unkept);
    let reports = node.reports();
    assert_eq!((reports[0].1, reports[0].3.clone()), (State::Errored, None));
}

#[test]
fn a_passed_run_whose_outputs_were_not_recorded_errs_its_check_and_says_why() {
    let mut kept = end("passed", PASSED);
    kept["outputs"] = json!([{"path": "summary.txt", "blob": "sha256:zz"}]);
    let node = ran_to_its_end(kept);
    let reports = node.reports();
    assert_eq!(reports[0].1, State::Errored);
    let said = &reports[0].2;
    assert!(said.contains("the outputs were not recorded"), "{said}");
    assert!(node.outputs().is_empty());
}

#[test]
fn a_run_its_machine_refuses_errs_the_check_and_leaves_nothing_to_stop() {
    let mut node = node();
    node.started(1);
    let (id, _) = node.ask();
    node.claim(id);
    node.refused(id, "this machine holds no toolchain toolchain");
    let why = "this machine holds no toolchain toolchain".to_owned();
    assert_eq!(node.reports(), [(1, State::Errored, why, None)]);
    assert!(node.held().is_empty() && node.asked().is_empty());
    assert!(node.cancelled().is_empty());
}

#[test]
fn a_run_compute_refuses_before_any_event_reads_as_let_go_with_no_run() {
    let mut node = node();
    node.started(1);
    let (id, _) = node.ask();
    node.machine(&compute::Op::Expire { id });
    assert_eq!(node.reports()[0].1, State::Errored);
    assert_eq!(node.run(1).unwrap().machine, crate::Machine::LetGo(None));
    assert!(node.machines().is_empty());
}

#[test]
fn a_run_whose_call_comes_back_refused_unheard_errs_the_check() {
    let mut node = node();
    node.started(1);
    let (id, _) = node.ask();
    node.claim(id);
    node.beat(id, 0, json!({"bytes": 9, "line": "compiling"}));
    node.machine(&compute::Op::Expire { id });
    let reports = node.reports();
    assert_eq!(reports.len(), 1, "{reports:?}");
    assert_eq!(reports[0].1, State::Errored);
    let said = &reports[0].2;
    assert!(said.starts_with("its run ended unheard: "), "{said}");
    assert!(node.held().is_empty());
}

#[test]
fn a_claim_refused_for_any_reason_but_its_state_errs_the_check_and_asks_no_run() {
    let mut node = node();
    node.started(REFUSED);
    let reports = node.reports();
    assert_eq!(reports.len(), 1, "{reports:?}");
    assert_eq!(reports[0].1, State::Errored);
    let said = &reports[0].2;
    assert!(said.starts_with("the claim was refused"), "{said}");
    assert!(node.held().is_empty() && node.asked().is_empty());
}

#[test]
fn only_actions_offers_only_this_program_runs_and_only_compute_is_heard() {
    let node = node();
    let signed = Origin::Signed(OWNER.to_vec());
    let offer = Op::Offer(Offer { check: 1 });
    let offered = node
        .chain
        .submit(signed.clone(), PROGRAM, &offer)
        .unwrap_err();
    assert_eq!(offered.code, code::UNAUTHORIZED);
    let unscheduled = node
        .chain
        .submit(
            Origin::Program(PROGRAM.into()),
            PROGRAM,
            &Op::Run { check: 1 },
        )
        .unwrap_err();
    assert_eq!(unscheduled.code, code::UNAUTHORIZED);
    let event = Event {
        id: 1,
        seq: 0,
        data: compute::event("ended", "{}"),
    };
    let heard = Op::Heard { check: 1, event };
    let refused = node.chain.submit(signed, PROGRAM, &heard).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
}

#[test]
fn a_rerun_stops_the_earlier_attempts_run_and_reports_it_superseded() {
    let mut node = node();
    node.started(1);
    let (first, _) = node.ask();
    node.claim(first);
    node.beat(first, 0, json!({"bytes": 9, "line": "compiling"}));
    let rerun = actions::Op::Rerun { check: 1 };
    let owner = Origin::Signed(OWNER.to_vec());
    node.chain.submit(owner, actions::PROGRAM, &rerun).unwrap();
    node.offer(AGAIN).unwrap();
    node.after(1_000);
    node.after(0);
    assert_eq!(node.cancelled(), [first]);
    let why = "superseded by check 3 (attempt 2)".to_owned();
    assert_eq!(
        node.reports(),
        [(1, State::Superseded, why, Some(kept_log()))],
        "a superseded check names where its log is kept"
    );
    assert_eq!(node.held(), [AGAIN]);
    let again = node.asked().into_iter().find(|(id, _)| *id != first);
    let (_, again) = again.expect("the rerun asks a run of its own");
    assert_eq!((again.deliver, again.every), (heard_as(AGAIN), 32_000));
}

#[test]
fn a_sweep_stops_the_run_of_a_check_that_ended_and_leaves_a_live_run_alone() {
    let mut node = node();
    node.started(1);
    let (first, _) = node.ask();
    node.claim(first);
    node.beat(first, 0, json!({"bytes": 9, "line": "compiling"}));
    node.offer(2).unwrap();
    node.after(1_000);
    node.after(0);
    let second = first + 1;
    node.claim(second);
    node.beat(second, 0, json!({"bytes": 9, "line": "compiling"}));
    node.report_by_hand(1);
    node.sweep();
    assert_eq!(node.cancelled(), [first], "check 2's run is left alone");
    assert_eq!(node.held(), [2]);
}

#[test]
fn a_check_that_stops_running_before_its_run_is_claimed_has_that_run_stopped_at_its_first_event() {
    let mut node = node();
    node.started(1);
    let (id, _) = node.ask();
    node.report_by_hand(1);
    node.sweep();
    assert!(node.held().is_empty());
    assert!(node.cancelled().is_empty(), "no event named its run yet");
    node.claim(id);
    node.beat(id, 0, json!({"bytes": 9, "line": "compiling"}));
    assert_eq!(node.cancelled(), [id]);
    assert_eq!(node.progress(1), None);
}

#[test]
fn every_offered_check_asks_compute_its_run_at_once_whatever_runs_already() {
    let mut node = node();
    node.offer(1).unwrap();
    node.offer(2).unwrap();
    node.offer(3).unwrap();
    node.after(2_000);
    node.after(0);
    assert_eq!(
        node.asked().len(),
        3,
        "no count holds a check back: compute's machines admit runs by what they have free"
    );
}

#[test]
fn a_check_that_needs_a_job_has_its_outputs_placed_under_needs_in_its_work_tree() {
    let mut node = node();
    node.started(NEEDY);
    let blob = json!({"sha256": "ab".repeat(32)});
    let needed = json!({"path": "needs/build/dist/app.tar.gz", "blob": blob});
    assert_eq!(node.body()["inputs"][2], needed);
}

#[test]
fn a_needed_output_that_would_leave_its_folder_errs_the_check_and_asks_no_run() {
    let mut node = node();
    node.started(ASTRAY);
    let why = "check output \"../../etc/passwd\" of `build` would land outside needs/build";
    assert_eq!(
        node.reports(),
        [(ASTRAY, State::Errored, why.to_owned(), None)]
    );
    assert!(node.asked().is_empty() && node.held().is_empty());
}

#[test]
fn a_run_that_keeps_beating_is_never_stopped_for_how_long_it_runs() {
    let mut node = node();
    node.started(1);
    let (id, _) = node.ask();
    node.claim(id);
    node.beat(id, 0, json!({"bytes": 0, "line": ""}));
    node.after(86_400_000);
    node.sweep();
    node.beat(id, 1, json!({"bytes": 9, "line": "compiling"}));
    assert!(node.cancelled().is_empty() && node.reports().is_empty());
    assert_eq!(node.held(), [1]);
}

#[test]
fn migrate_deletes_the_started_rows_a_page_at_a_time_and_says_how_many() {
    let node = node();
    let host = node.chain.host(PROGRAM);
    let ctx = host.exec(MockHost::env(PROGRAM));
    for check in [3, 5, 8] {
        crate::rules::STARTED.put(&ctx, &check, &0);
    }
    let migrate = |limit| {
        let anyone = Origin::Signed(OWNER.to_vec());
        let op = Op::Migrate { limit };
        let said = node.chain.submit(anyone, PROGRAM, &op).unwrap();
        u32::try_from_slice(&said).unwrap()
    };
    assert_eq!([migrate(2), migrate(2), migrate(2)], [2, 1, 0]);
    let read = host.query(MockHost::env(PROGRAM));
    assert!(crate::rules::STARTED.all(&read).unwrap().is_empty());
}

#[test]
fn each_beat_keeps_the_logs_size_and_last_line_until_the_check_ends() {
    let mut node = node();
    node.started(1);
    let (id, _) = node.ask();
    node.claim(id);
    assert_eq!(node.progress(1), None);
    node.beat(id, 0, json!({"bytes": 4096, "line": "Compiling app"}));
    let read = node.progress(1).expect("a beat that reads the log is kept");
    let line = "Compiling app".to_owned();
    assert_eq!(read.log, LogRead::Read { bytes: 4096, line });
    node.beat(id, 1, json!({"error": "No such file or directory"}));
    let unread = node.progress(1).unwrap().log;
    assert_eq!(unread, LogRead::Unread("No such file or directory".into()));
    node.ended(id, 2, end("passed", PASSED));
    assert_eq!(node.reports(), passed());
    assert_eq!(node.progress(1), None, "an ended check keeps no progress");
}
