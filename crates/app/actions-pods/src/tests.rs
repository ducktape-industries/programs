// actions-pods on a MockChain with the scheduler and awaits roles, a stand-in for actions and one
// for compute, the test playing the machine that claims a run: an offer run the block after, the
// check claimed, its run asked of compute, the run's events heard and the check reported.
use ::program::section::{CUSTOM, MODULE};
use ::program::{
    Awaiting, BlobId, Ctx, Error, ExecCtx, MockChain, MockHost, Origin, Program, ProgramId,
    QueryCtx, Reply as Wanted, Scheme, Ticket, code, invalid, not_found, wrong_state,
};
use actions::{CheckRow, Input, Job, Need, Offer, Output, OutputsRow, PageResponse, State};
use borsh::{BorshDeserialize, BorshSerialize};
use programs::{Entry, Genesis, Programs};
use serde_json::{Value, json};
use store::{Item, Map};
use valset::{Genesis as Founding, Member, Valset};

use crate::*;

const ADA: [u8; 32] = [1; 32];
const BO: [u8; 32] = [2; 32];
const OWNER: &[u8] = b"owner-key";
const STRANGER: &[u8] = b"stranger-key";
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
const LIMITED: u64 = 16;
const TRUSTING: u64 = 17;
const TRUSTED: u64 = 150;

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
            actions::Query::TimeLimit { check } => {
                Ok(actions::Reply::TimeLimit((check == LIMITED).then_some(2)))
            }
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
        queries: abi::role::validators::QueryPolicy::Signed,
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
        labels: vec!["host=trusted".into()],
        owners: Some(TRUSTED),
    }
}

fn runner_config() -> Config {
    Config {
        labels: vec!["pods".into()],
        wants: vec![("trusted".into(), trusted())],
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

    fn run(&self, check: u64) -> Option<RunRow> {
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

    fn held(&self) -> Vec<u64> {
        let Reply::Pods(rows) = self.chain.query(PROGRAM, &Query::Pods).unwrap() else {
            panic!("pods answers Pods");
        };
        rows.into_iter().map(|(check, _)| check).collect()
    }

    fn concurrent(&self, most: u64) -> Result<Vec<u8>, Error> {
        let owner = Origin::Signed(OWNER.to_vec());
        self.chain
            .submit(owner, PROGRAM, &Op::SetConcurrent { most })
    }

    fn listed_by_the_vote(&mut self) {
        self.chain.seat::<Programs>(programs::PROGRAM);
        listed(&self.chain, b"0");
    }

    fn held_by_owner(&mut self) {
        self.listed_by_the_vote();
        let asked = identity::Query::OfKey {
            key: OWNER.to_vec(),
        };
        let identity::Reply::Number(Some(owner)) =
            self.chain.query(identity::PROGRAM, &asked).unwrap()
        else {
            panic!("the owner key acts as an account");
        };
        let own = programs::Op::Own {
            program: PROGRAM.into(),
            holder: programs::Holder::Account(owner),
        };
        let vote = Origin::Program(MockHost::role(abi::role::VALIDATORS));
        self.chain.submit(vote, programs::PROGRAM, &own).unwrap();
    }

    fn concurrency(&self) -> u64 {
        let Reply::Concurrent(most) = self.chain.query(PROGRAM, &Query::Concurrent).unwrap() else {
            panic!("concurrent answers Concurrent");
        };
        most
    }

    fn waiting(&self) -> Vec<u64> {
        let Reply::Waiting(checks) = self.chain.query(PROGRAM, &Query::Waiting).unwrap() else {
            panic!("waiting answers Waiting");
        };
        checks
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
    let label = body["label"].as_str().unwrap_or_default();
    assert!(label.starts_with("check ") && label.ends_with(" programs/gates/gates"));
    let script = "set -e\nexport NEEDS=\"$WORK/needs\"\ncd \"$WORK\"/'programs'\n\
                  printf '%s\\n' '$ cargo test --locked'\ncargo test --locked\n";
    assert_eq!(body["command"], json!(["sh", "-c", script]));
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
    assert_eq!((row.run, row.block_ms, row.every), (Some(1), 2_000, 64));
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
    node.held_by_owner();
    node.concurrent(2).unwrap();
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
fn a_check_past_the_runners_concurrency_waits_for_one_of_its_runs_to_end() {
    let mut node = node();
    assert_eq!(node.concurrency(), 1);
    node.offer(1).unwrap();
    node.offer(2).unwrap();
    node.after(2_000);
    node.after(0);
    let (id, _) = node.ask();
    assert_eq!(node.waiting(), [2]);
    node.claim(id);
    node.ended(id, 0, end("passed", PASSED));
    node.after(1_000);
    node.after(0);
    let (next, run) = node.ask();
    assert_eq!(
        (next, run.deliver),
        (id + 1, heard_as(2)),
        "check 2 runs once the first run ends"
    );
    assert!(node.waiting().is_empty());

    let mut wide = crate::tests::node();
    wide.held_by_owner();
    wide.concurrent(2).unwrap();
    assert_eq!(wide.concurrency(), 2);
    wide.offer(1).unwrap();
    wide.offer(2).unwrap();
    wide.after(2_000);
    wide.after(0);
    assert_eq!(wide.asked().len(), 2, "two runs at once");
    let none = wide.concurrent(0).unwrap_err();
    assert_eq!(none.code, code::INVALID_INPUT);
}

#[test]
fn only_the_vote_or_an_account_holding_the_name_sets_how_many_runs_it_holds() {
    let mut held = node();
    held.held_by_owner();
    let stranger = Origin::Signed(STRANGER.to_vec());
    let create = identity::Op::Create {
        name: "Stranger".into(),
        scheme: Scheme::Ed25519,
    };
    held.chain
        .submit(stranger.clone(), identity::PROGRAM, &create)
        .unwrap();
    let eight = Op::SetConcurrent { most: 8 };
    let refused = held.chain.submit(stranger, PROGRAM, &eight).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED, "{}", refused.message);
    assert_eq!(held.concurrency(), 1);
    held.concurrent(2).unwrap();
    assert_eq!(held.concurrency(), 2);

    let mut voted = node();
    voted.listed_by_the_vote();
    let refused = voted.concurrent(2).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED, "{}", refused.message);
    let vote = Origin::Program(MockHost::role(abi::role::VALIDATORS));
    let three = Op::SetConcurrent { most: 3 };
    voted.chain.submit(vote, PROGRAM, &three).unwrap();
    assert_eq!(voted.concurrency(), 3);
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
fn a_check_past_its_time_limit_is_stopped_and_fails_naming_the_limit_and_its_tail() {
    let mut node = node();
    node.started(LIMITED);
    let (id, _) = node.ask();
    node.claim(id);
    node.after(120_000);
    node.beat(id, 0, json!({"bytes": 9, "line": "compiling"}));
    assert_eq!(node.cancelled(), [id]);
    let mut stopped = end("cancelled", "run 1 ended: cancelled");
    stopped["tail"] = json!("compiling\nstill compiling");
    node.ended(id, 1, stopped);
    let reports = node.reports();
    assert_eq!(reports.len(), 1, "{reports:?}");
    let (check, state, summary, log) = &reports[0];
    assert_eq!((*check, *state), (LIMITED, State::Failed));
    let said = "ran 120 s, past the job's time limit (timeout-minutes = 2); the log ends:\n\
                compiling\nstill compiling";
    assert_eq!(summary, said);
    assert_eq!(log.as_deref(), Some(kept_log().as_str()));
    assert!(node.held().is_empty());
}

#[test]
fn a_check_whose_run_waits_unclaimed_past_its_time_limit_fails_at_the_sweep() {
    let mut node = node();
    node.started(LIMITED);
    let (id, _) = node.ask();
    node.after(120_000);
    node.sweep();
    let why = "waited 120 s for a machine, past the job's time limit (timeout-minutes = 2)";
    assert_eq!(
        node.reports(),
        [(LIMITED, State::Failed, why.to_owned(), None)]
    );
    assert!(node.held().is_empty());
    node.claim(id);
    node.beat(id, 0, json!({"bytes": 9, "line": "compiling"}));
    assert_eq!(node.cancelled(), [id]);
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
