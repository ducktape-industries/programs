// actions-pods on a MockChain with egress, the scheduler and awaits roles and a stand-in for
// actions, the test playing egress's node and the compute machine behind it: an offer run the
// block after, the run started, the check claimed, the run waited on as a stream, its outputs
// recorded, the run let go and the check reported.
use ::program::section::{CUSTOM, MODULE};
use ::program::{
    BlobId, Error, ExecCtx, MockChain, MockHost, Origin, Program, QueryCtx, Scheme, code, invalid,
    wrong_state,
};
use abi::role::egress::{
    Answer, DEFAULT_WAIT, Event, Op as Egress, Request, RequestRow, StreamEnd, http,
};
use actions::{CheckRow, Input, Job, Need, Offer, Output, OutputsRow, PageResponse, State};
use programs::{Entry, Genesis, Programs};
use serde_json::{Value, json};
use store::Item;
use valset::{Genesis as Founding, Member, Valset};

use crate::*;

const ADA: [u8; 32] = [1; 32];
const BO: [u8; 32] = [2; 32];
const OWNER: &[u8] = b"owner-key";
const STRANGER: &[u8] = b"stranger-key";
const COMMIT: &str = "1111111111111111111111111111111111111111";
const PASSED: &str = "run duckpond-7 ended: exit code 0";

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
const TRUSTED: &str = "compute-trusted";

const CLAIMED: Item<Vec<u64>> = Item::new("claimed");
const REPORTS: Item<Vec<Report>> = Item::new("reports");
const RERUN: Item<bool> = Item::new("rerun");
const OUTS: Item<Vec<(u64, Vec<Output>)>> = Item::new("outs");
const REGISTERED: Item<Vec<Vec<String>>> = Item::new("registered");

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
    chain.seat_awaiting::<egress::Egress>(egress::PROGRAM);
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
    chain
        .submit(owner.clone(), identity::PROGRAM, &create)
        .unwrap();
    let register = Egress::Register {
        service: SERVICE.into(),
    };
    let assign = Egress::Assign {
        service: SERVICE.into(),
        nodes: vec![ADA.to_vec()],
    };
    let serve = Egress::Serve {
        services: vec![SERVICE.into(), TRUSTED.into()],
    };
    let register_trusted = Egress::Register {
        service: TRUSTED.into(),
    };
    let assign_trusted = Egress::Assign {
        service: TRUSTED.into(),
        nodes: vec![ADA.to_vec()],
    };
    for op in [register, assign, register_trusted, assign_trusted] {
        chain.submit(owner.clone(), egress::PROGRAM, &op).unwrap();
    }
    chain
        .submit(Origin::Signed(ADA.to_vec()), egress::PROGRAM, &serve)
        .unwrap();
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

fn runner_config() -> Config {
    Config {
        labels: vec!["pods".into()],
        services: vec![("trusted".into(), TRUSTED.into())],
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

    // A request's whole wait passes unanswered while its node runs: the node signs Serve again
    // after the request, as a running noded does, so its expiry takes nothing off.
    fn outwait(&mut self) {
        self.after(1_000);
        self.serve_again();
        for _ in 0..DEFAULT_WAIT {
            self.after(1_000);
        }
    }

    // A request's whole wait passes with its node gone silent: the expiry takes the node off the
    // service, and what is asked next finds no node serving it.
    fn outwait_a_silent_node(&mut self) {
        for _ in 0..=DEFAULT_WAIT {
            self.after(1_000);
        }
    }

    fn serve_again(&self) {
        self.node(&Egress::Serve {
            services: vec![SERVICE.into(), TRUSTED.into()],
        });
    }

    fn offer(&self, check: u64) -> Result<Vec<u8>, Error> {
        let from_actions = Origin::Program(actions::PROGRAM.into());
        self.chain
            .submit(from_actions, PROGRAM, &Op::Offer(Offer { check }))
    }

    fn sweep(&self) {
        let anyone = Origin::Signed(OWNER.to_vec());
        self.chain.submit(anyone, PROGRAM, &Op::Sweep).unwrap();
    }

    fn open(&self) -> Vec<RequestRow> {
        let asked = egress::Query::Assigned { key: ADA.to_vec() };
        let egress::Reply::Requests(rows) = self.chain.query(egress::PROGRAM, &asked).unwrap()
        else {
            panic!("assigned answers Requests");
        };
        rows
    }

    fn pending(&self) -> RequestRow {
        let [row] = self.open().try_into().expect("one request in flight");
        row
    }

    fn pending_to(&self, method: &str, target: &str) -> RequestRow {
        let rows: Vec<RequestRow> = self
            .open()
            .into_iter()
            .filter(|row| aimed(row) == sent(method, target))
            .collect();
        let [row] = rows.try_into().expect("one request so aimed");
        row
    }

    fn idle(&self) -> bool {
        self.open().is_empty()
    }

    fn node(&self, op: &Egress) {
        let ada = Origin::Signed(ADA.to_vec());
        self.chain.submit(ada, egress::PROGRAM, op).unwrap();
    }

    fn reply(&self, row: &RequestRow, status: u16, body: Value) {
        let response = http::Response {
            status,
            headers: vec![("content-type".into(), "application/json".into())],
            body: serde_json::to_vec(&body).unwrap(),
        };
        let answer = Egress::Answer {
            id: row.id,
            answer: Answer::Output(abi::encode(&response)),
        };
        self.node(&answer);
    }

    fn answer(&mut self, ms: u64, status: u16, body: Value) -> (String, String) {
        self.after(ms);
        let row = self.pending();
        self.reply(&row, status, body);
        aimed(&row)
    }

    fn answer_to(&mut self, ms: u64, method: &str, target: &str, status: u16, body: Value) {
        self.after(ms);
        let row = self.pending_to(method, target);
        self.reply(&row, status, body);
    }

    fn ended(&mut self, wait: &RequestRow, seq: u64, end: Value) {
        self.after(1_000);
        let ended = Event {
            id: wait.id,
            seq,
            data: format!("event: ended\ndata: {end}").into_bytes(),
        };
        self.node(&Egress::Events(vec![ended]));
        let end = StreamEnd::Complete {
            status: 200,
            headers: vec![("content-type".into(), "text/event-stream".into())],
        };
        let finished = Egress::EndStream {
            id: wait.id,
            events: seq + 1,
            end,
        };
        self.node(&finished);
    }

    fn beat(&mut self, wait: &RequestRow, seq: u64, log: Value) {
        self.after(1_000);
        let said = json!({"run": "duckpond-7", "log": log});
        let alive = Event {
            id: wait.id,
            seq,
            data: format!("event: alive\ndata: {said}").into_bytes(),
        };
        self.node(&Egress::Events(vec![alive]));
    }

    fn stopped(&mut self, run: &str, tail: &str) {
        let said = json!({"run": run, "forgotten": true, "tail": tail});
        self.answer_to(1_000, "DELETE", &format!("/v1/runs/{run}"), 200, said);
    }

    fn body(&self, row: &RequestRow) -> Value {
        let Request::Http { body, .. } = &row.request else {
            panic!("an http request");
        };
        let blob = self.chain.host(PROGRAM).borrow().blobs[&body[0]].clone();
        serde_json::from_slice(&blob.body).unwrap()
    }

    fn reports(&self) -> Vec<Report> {
        let stand = self.chain.host(actions::PROGRAM);
        let read = stand.query(MockHost::env(actions::PROGRAM));
        REPORTS.get(&read).unwrap().unwrap_or_default()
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

    fn pods(&self) -> Vec<(u64, PodRow)> {
        let Reply::Pods(rows) = self.chain.query(PROGRAM, &Query::Pods).unwrap() else {
            panic!("pods answers Pods");
        };
        rows
    }

    fn held(&self) -> Vec<u64> {
        self.pods().into_iter().map(|(check, _)| check).collect()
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

fn aimed(row: &RequestRow) -> (String, String) {
    let Request::Http { head, .. } = &row.request else {
        panic!("an http request");
    };
    (head.method.as_str().to_owned(), head.target.clone())
}

fn sent(method: &str, target: &str) -> (String, String) {
    (method.to_owned(), target.to_owned())
}

fn run(name: &str) -> Value {
    json!({"run": {"name": name, "requester": 38, "placement": [1, 1]}})
}

fn end(outcome: &str, line: &str) -> Value {
    let kept = json!({"snapshot": "5ae2"});
    json!({"line": line, "outcome": outcome, "kept": kept, "outputs": [], "tail": "", "run": "duckpond-7"})
}

fn kept_log() -> String {
    format!("/home/actions-pods/checks/programs/{COMMIT}/gates/gates-1/log")
}

fn passed() -> Vec<Report> {
    vec![(1, State::Passed, PASSED.to_owned(), Some(kept_log()))]
}

fn waiting_on_its_run(node: &mut Node) -> RequestRow {
    node.offer(1).unwrap();
    node.after(2_000);
    node.after(0);
    node.answer(500, 201, run("duckpond-7"));
    let wait = node.pending();
    let every = sent("GET", "/v1/runs/duckpond-7/wait?every=64");
    assert_eq!(aimed(&wait), every);
    wait
}

fn ran_to_its_end(end: Value) -> Node {
    let mut node = node();
    node.offer(1).unwrap();
    node.after(2_000);
    node.after(0);
    let made = node.pending();
    assert_eq!(aimed(&made), sent("POST", "/v1/runs"));
    let body = node.body(&made);
    assert_eq!(body["toolchain"], "toolchain");
    let forged = json!({"path": "programs", "forge": {"repo": "programs", "commit": COMMIT}});
    assert_eq!(body["inputs"][0], forged);
    let given =
        json!({"path": "/work/fixture-input", "files": {"path": "/shared/work/fixture-input"}});
    assert_eq!(body["inputs"][1], given);
    assert_eq!(body["env"], json!({"FEATURE_SETS": "forge:program"}));
    let keep = format!("/home/actions-pods/checks/programs/{COMMIT}/gates/gates-1");
    assert_eq!(body["keep"], json!({"to": keep, "outputs": "blobs"}));
    let label = body["label"].as_str().unwrap_or_default();
    assert!(label.starts_with("check ") && label.ends_with(" programs/gates/gates"));
    assert_eq!(
        body["hold"], true,
        "the run stays until this runner lets it go"
    );
    let script = "set -e\nexport NEEDS=\"$WORK/needs\"\ncd \"$WORK\"/'programs'\n\
                  printf '%s\\n' '$ cargo test --locked'\ncargo test --locked\n";
    assert_eq!(body["command"], json!(["sh", "-c", script]));
    node.answer(500, 201, run("duckpond-7"));
    let wait = node.pending();
    let every = sent("GET", "/v1/runs/duckpond-7/wait?every=64");
    assert_eq!(aimed(&wait), every);
    node.ended(&wait, 0, end);
    node.stopped("duckpond-7", "");
    node
}

fn service_of(row: &RequestRow) -> String {
    let Request::Http { service, .. } = &row.request else {
        panic!("an http request");
    };
    service.clone()
}

#[test]
fn a_check_whose_job_runs_on_a_mapped_label_starts_its_run_through_that_service() {
    for (check, service) in [(TRUSTING, TRUSTED), (1, SERVICE)] {
        let mut node = node();
        node.offer(check).unwrap();
        node.after(2_000);
        node.after(0);
        let made = node.pending();
        assert_eq!(aimed(&made), sent("POST", "/v1/runs"));
        assert_eq!(service_of(&made), service);
    }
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
fn an_offered_check_runs_on_a_machine_and_passes_with_the_outputs_it_kept() {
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
    assert!(node.held().is_empty() && node.idle());
    let row = node.run(1).unwrap();
    assert_eq!(row.pod.as_deref(), Some("duckpond-7"));
    assert_eq!((row.block_ms, row.every), (2_000, 64));
}

#[test]
fn a_run_that_failed_fails_the_check_and_one_whose_log_was_not_kept_links_none() {
    let failed = ran_to_its_end(end("failed", "run duckpond-7 ended: exit code 1"));
    let reports = failed.reports();
    assert_eq!(reports[0].1, State::Failed);
    assert_eq!(reports[0].3, Some(kept_log()));
    let mut unkept = end(
        "errored",
        "run duckpond-7 ended: its log and out were not kept",
    );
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
    node.offer(1).unwrap();
    node.after(2_000);
    node.after(0);
    let refused = json!({"error": "this machine holds no toolchain toolchain"});
    node.answer(500, 422, refused);
    node.after(1_000);
    let why = "/v1/runs answered 422: this machine holds no toolchain toolchain".to_owned();
    assert_eq!(node.reports(), [(1, State::Errored, why, None)]);
    assert!(node.idle() && node.held().is_empty());
}

#[test]
fn a_claim_refused_for_any_reason_but_its_state_errs_the_check_and_stops_its_run() {
    let mut node = node();
    node.offer(REFUSED).unwrap();
    node.after(2_000);
    node.after(0);
    node.answer(500, 201, run("duckpond-7"));
    node.stopped("duckpond-7", "");
    let reports = node.reports();
    assert_eq!(reports.len(), 1, "{reports:?}");
    assert_eq!(reports[0].1, State::Errored);
    let said = &reports[0].2;
    assert!(said.starts_with("the claim was refused"), "{said}");
    assert!(node.held().is_empty());
}

#[test]
fn only_actions_offers_only_this_program_runs_and_only_egress_is_heard() {
    let mut node = node();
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
    let resumed = node
        .chain
        .submit(signed.clone(), PROGRAM, &Op::Resume { check: 1 })
        .unwrap_err();
    assert_eq!(resumed.code, code::UNAUTHORIZED);
    let event = Event {
        id: 1,
        seq: 0,
        data: b"event: ended\ndata: {}".to_vec(),
    };
    let heard = node
        .chain
        .submit(signed, PROGRAM, &Op::Heard(event))
        .unwrap_err();
    assert_eq!(heard.code, code::UNAUTHORIZED);
    node.after(1_000);
    assert!(node.idle());
}

#[test]
fn a_run_no_machine_started_waits_and_the_sweep_it_books_asks_again() {
    let mut node = node();
    node.offer(1).unwrap();
    node.after(2_000);
    node.after(0);
    let unstarted = json!({"error": "no machine answered"});
    node.answer(500, 502, unstarted.clone());
    assert!(
        node.reports().is_empty(),
        "a run not started is not the check's end"
    );
    assert_eq!(node.waiting(), [1]);
    for _ in 1..DEFAULT_WAIT {
        node.after(1_000);
    }
    assert!(node.idle(), "nothing tries again before the booked Sweep");
    node.after(1_000);
    node.after(0);
    node.answer_to(500, "POST", "/v1/runs", 502, unstarted);
    assert_eq!(
        node.waiting(),
        [1],
        "still waiting, so another Sweep is booked"
    );
    for _ in 0..DEFAULT_WAIT {
        node.after(1_000);
    }
    node.after(0);
    node.answer_to(500, "POST", "/v1/runs", 201, run("duckpond-7"));
    assert!(node.waiting().is_empty() && node.reports().is_empty());
    assert_eq!(node.held(), [1]);
}

#[test]
fn a_run_request_egress_let_expire_waits_and_the_sweep_it_books_asks_again() {
    let mut node = node();
    node.offer(1).unwrap();
    node.after(2_000);
    node.after(0);
    assert_eq!(aimed(&node.pending()), sent("POST", "/v1/runs"));
    node.outwait_a_silent_node();
    assert!(
        node.reports().is_empty(),
        "a request egress did not carry is not the check's end"
    );
    assert_eq!(node.waiting(), [1]);
    assert!(node.held().is_empty());
    node.serve_again();
    let mut blocks = 0;
    while node.idle() {
        node.after(1_000);
        blocks += 1;
        assert!(blocks <= DEFAULT_WAIT + 2, "the booked Sweep asks again");
    }
    node.answer_to(500, "POST", "/v1/runs", 201, run("duckpond-7"));
    assert!(node.waiting().is_empty() && node.reports().is_empty());
    assert_eq!(node.held(), [1]);
}

#[test]
fn a_run_whose_wait_and_read_both_expire_is_waited_on_again_at_the_block_time_since_the_booking() {
    let mut node = node();
    waiting_on_its_run(&mut node);
    for _ in 0..=DEFAULT_WAIT {
        node.after(1_100);
    }
    assert!(node.reports().is_empty(), "{:?}", node.reports());
    node.serve_again();
    let mut blocks = 0;
    while node.idle() {
        node.after(1_000);
        blocks += 1;
        assert!(blocks <= DEFAULT_WAIT + 2, "the booked Resume waits again");
    }
    assert!(node.reports().is_empty(), "{:?}", node.reports());
    assert_eq!(
        aimed(&node.pending()),
        sent("GET", "/v1/runs/duckpond-7/wait?every=32")
    );
}

#[test]
fn a_run_request_its_serving_node_failed_errs_the_check_as_no_blip() {
    let mut node = node();
    node.offer(1).unwrap();
    node.after(2_000);
    node.after(0);
    node.after(500);
    let made = node.pending();
    assert_eq!(aimed(&made), sent("POST", "/v1/runs"));
    node.node(&Egress::Answer {
        id: made.id,
        answer: Answer::Failed("connection refused".into()),
    });
    let reports = node.reports();
    assert_eq!(reports.len(), 1, "{reports:?}");
    assert_eq!(reports[0].1, State::Errored);
    assert!(node.waiting().is_empty() && node.held().is_empty());
}

fn expire_wait_and_read_run(node: &mut Node) {
    waiting_on_its_run(node);
    node.outwait();
}

#[test]
fn a_run_that_outlives_its_wait_is_read_and_waited_on_again_at_the_beat_its_blocks_measured() {
    let mut node = node();
    expire_wait_and_read_run(&mut node);
    let running = json!({"event": "note", "data": {"line": "run duckpond-7 is running"}});
    let read = node.answer(1_000, 200, running);
    assert_eq!(read, sent("GET", "/v1/runs/duckpond-7"));
    let again = node.pending();
    assert_eq!(
        aimed(&again),
        sent("GET", "/v1/runs/duckpond-7/wait?every=32")
    );
    node.ended(&again, 0, end("passed", PASSED));
    node.stopped("duckpond-7", "");
    assert_eq!(node.reports(), passed());
}

#[test]
fn a_run_that_ended_while_its_wait_was_broken_reports_how_it_ended() {
    let mut node = node();
    expire_wait_and_read_run(&mut node);
    let line = "run duckpond-7 ended: exit code 2";
    let ended = json!({"event": "ended", "data": end("failed", line)});
    let read = node.answer(1_000, 200, ended);
    assert_eq!(read, sent("GET", "/v1/runs/duckpond-7"));
    node.stopped("duckpond-7", "");
    let failed = vec![(1, State::Failed, line.to_owned(), Some(kept_log()))];
    assert_eq!(node.reports(), failed);
}

#[test]
fn a_run_its_machine_no_longer_holds_errs_the_check() {
    let mut node = node();
    expire_wait_and_read_run(&mut node);
    let gone = json!({"error": "run duckpond-7 is not on this machine"});
    node.answer(1_000, 404, gone);
    node.stopped("duckpond-7", "");
    let reports = node.reports();
    assert_eq!(reports.len(), 1, "{reports:?}");
    assert_eq!(reports[0].1, State::Errored);
    assert!(
        reports[0].2.contains("not on this machine"),
        "{}",
        reports[0].2
    );
}

fn cut_off_by_an_update(node: &mut Node) -> RequestRow {
    node.chain.seat::<Programs>(programs::PROGRAM);
    listed(&node.chain, b"1");
    let cut = waiting_on_its_run(node);
    listed(&node.chain, b"2");
    node.chain.cancel_parked(PROGRAM);
    cut
}

fn taken_up_with_no_sweep(node: &mut Node, cut: &RequestRow) -> RequestRow {
    node.after(2_000);
    node.after(0);
    let again: Vec<RequestRow> = node
        .open()
        .into_iter()
        .filter(|row| row.id != cut.id)
        .collect();
    let [again] = again
        .try_into()
        .expect("one Resume took the run up, with no Sweep sent");
    assert_eq!(
        aimed(&again),
        sent("GET", "/v1/runs/duckpond-7/wait?every=64")
    );
    again
}

#[test]
fn a_run_an_update_cut_off_is_taken_up_by_a_sweep_and_reports_how_it_ended() {
    let mut node = node();
    node.chain.seat::<Programs>(programs::PROGRAM);
    listed(&node.chain, b"1");
    waiting_on_its_run(&mut node);
    let [(1, before)]: [(u64, PodRow); 1] = node.pods().try_into().unwrap() else {
        panic!("check 1's run is held");
    };
    assert!(
        before.code.is_some(),
        "the run names the code that started it"
    );
    listed(&node.chain, b"2");
    node.chain.cancel_parked(PROGRAM);
    node.outwait();
    assert!(node.idle() && node.reports().is_empty());
    node.sweep();
    node.sweep();
    node.after(2_000);
    node.after(0);
    let again = node.pending();
    assert_eq!(
        aimed(&again),
        sent("GET", "/v1/runs/duckpond-7/wait?every=64"),
        "one Resume, at the block the Sweep measured"
    );
    let [(1, after)]: [(u64, PodRow); 1] = node.pods().try_into().unwrap() else {
        panic!("check 1's run is held");
    };
    assert!(after.code.is_some() && after.code != before.code);
    node.ended(&again, 0, end("passed", PASSED));
    node.stopped("duckpond-7", "");
    assert_eq!(node.reports(), passed());
    assert!(node.held().is_empty());
}

#[test]
fn a_run_an_update_cut_off_is_taken_up_by_its_next_beat_with_no_sweep() {
    let mut node = node();
    let cut = cut_off_by_an_update(&mut node);
    node.beat(&cut, 0, json!({"bytes": 3, "line": "ok"}));
    let again = taken_up_with_no_sweep(&mut node, &cut);
    node.ended(&cut, 1, end("passed", PASSED));
    node.ended(&again, 0, end("passed", PASSED));
    node.stopped("duckpond-7", "");
    assert_eq!(node.reports(), passed());
    assert!(node.held().is_empty());
}

#[test]
fn a_run_that_ended_after_an_update_cut_off_its_frame_is_taken_up_by_its_end() {
    let mut node = node();
    let cut = cut_off_by_an_update(&mut node);
    node.ended(&cut, 0, end("passed", PASSED));
    let again = taken_up_with_no_sweep(&mut node, &cut);
    node.ended(&again, 0, end("passed", PASSED));
    node.stopped("duckpond-7", "");
    assert_eq!(node.reports(), passed());
    assert!(node.held().is_empty());
}

#[test]
fn a_rerun_stops_the_earlier_attempts_run_and_reports_it_superseded() {
    let mut node = node();
    waiting_on_its_run(&mut node);
    let rerun = actions::Op::Rerun { check: 1 };
    let owner = Origin::Signed(OWNER.to_vec());
    node.chain.submit(owner, actions::PROGRAM, &rerun).unwrap();
    node.offer(AGAIN).unwrap();
    node.after(1_000);
    node.after(0);
    node.stopped("duckpond-7", "");
    node.answer_to(500, "POST", "/v1/runs", 201, run("duckpond-8"));
    let why = "superseded by check 3 (attempt 2)".to_owned();
    assert_eq!(
        node.reports(),
        [(1, State::Superseded, why, Some(kept_log()))],
        "a superseded check names where its log is kept"
    );
    assert_eq!(node.held(), [AGAIN]);
    node.pending_to("GET", "/v1/runs/duckpond-8/wait?every=32");
}

#[test]
fn a_sweep_stops_the_run_of_a_check_that_ended_and_leaves_a_live_run_alone() {
    let mut node = node();
    node.held_by_owner();
    node.concurrent(2).unwrap();
    waiting_on_its_run(&mut node);
    node.offer(2).unwrap();
    node.after(1_000);
    node.after(0);
    node.answer_to(500, "POST", "/v1/runs", 201, run("duckpond-8"));
    node.pending_to("GET", "/v1/runs/duckpond-8/wait?every=32");
    let report = actions::Op::Report {
        check: 1,
        state: State::Passed,
        summary: "a person ran it".into(),
        log: None,
    };
    let owner = Origin::Signed(OWNER.to_vec());
    node.chain.submit(owner, actions::PROGRAM, &report).unwrap();
    node.sweep();
    node.stopped("duckpond-7", "");
    assert_eq!(node.held(), [2]);
    let deletes = node
        .open()
        .iter()
        .filter(|row| aimed(row).0 == "DELETE")
        .count();
    assert_eq!(deletes, 0, "check 2's run is left alone");
}

#[test]
fn a_check_past_the_runners_concurrency_waits_for_one_of_its_runs_to_end() {
    let mut node = node();
    assert_eq!(node.concurrency(), 1);
    node.offer(1).unwrap();
    node.offer(2).unwrap();
    node.after(2_000);
    node.after(0);
    let made = node.pending();
    assert_eq!(aimed(&made), sent("POST", "/v1/runs"), "one run, not two");
    assert_eq!(node.waiting(), [2]);
    node.answer(500, 201, run("duckpond-7"));
    let wait = node.pending();
    node.ended(&wait, 0, end("passed", PASSED));
    node.stopped("duckpond-7", "");
    node.after(1_000);
    node.after(0);
    let next = node.pending();
    assert_eq!(
        aimed(&next),
        sent("POST", "/v1/runs"),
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
    let posts = wide
        .open()
        .iter()
        .filter(|row| aimed(row) == sent("POST", "/v1/runs"))
        .count();
    assert_eq!(posts, 2, "two runs at once");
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
    node.offer(NEEDY).unwrap();
    node.after(2_000);
    node.after(0);
    let made = node.pending_to("POST", "/v1/runs");
    let body = node.body(&made);
    let blob = json!({"sha256": "ab".repeat(32)});
    let needed = json!({"path": "needs/build/dist/app.tar.gz", "blob": blob});
    assert_eq!(body["inputs"][2], needed);
}

#[test]
fn a_needed_output_that_would_leave_its_folder_errs_the_check_and_starts_no_run() {
    let mut node = node();
    node.offer(ASTRAY).unwrap();
    node.after(2_000);
    node.after(0);
    node.after(1_000);
    let why = "check output \"../../etc/passwd\" of `build` would land outside needs/build";
    assert_eq!(
        node.reports(),
        [(ASTRAY, State::Errored, why.to_owned(), None)]
    );
    assert!(node.idle());
}

#[test]
fn a_check_past_its_time_limit_is_stopped_and_fails_naming_the_limit_and_its_tail() {
    let mut node = node();
    node.offer(LIMITED).unwrap();
    node.after(2_000);
    node.after(0);
    node.answer(500, 201, run("duckpond-7"));
    let wait = node.pending();
    node.after(119_000);
    node.beat(&wait, 0, json!({"bytes": 9, "line": "compiling"}));
    node.stopped("duckpond-7", "compiling\nstill compiling");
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
fn each_beat_keeps_the_logs_size_and_last_line_until_the_check_ends() {
    let mut node = node();
    let wait = waiting_on_its_run(&mut node);
    assert_eq!(node.progress(1), None);
    node.beat(&wait, 0, json!({"bytes": 4096, "line": "Compiling app"}));
    let read = node.progress(1).expect("a beat that reads the log is kept");
    let line = "Compiling app".to_owned();
    assert_eq!(read.log, LogRead::Read { bytes: 4096, line });
    node.beat(&wait, 1, json!({"error": "No such file or directory"}));
    let unread = node.progress(1).unwrap().log;
    assert_eq!(unread, LogRead::Unread("No such file or directory".into()));
    node.ended(&wait, 2, end("passed", PASSED));
    node.stopped("duckpond-7", "");
    assert_eq!(node.reports(), passed());
    assert_eq!(node.progress(1), None, "an ended check keeps no progress");
}
