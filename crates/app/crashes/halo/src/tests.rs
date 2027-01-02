//! The door over a host that answers each call it makes: a request, a folder in memory, and the network, which
//! takes ops and hands reads.
use std::collections::BTreeMap;

use abi::BlobId;
use abi::role::halo::{
    Contents, FOLLOW, FollowAsk, HttpAnswer, LANE as LANE_TARGET, LaneAsk, Row, Rows, SUBMIT,
    WORKDIR, WorkdirAsk,
};
use crashes_contract::{Crash, DrawingReason, Frame, MOST_KEPT, MOST_READ, Ran};
use halo_queue::Delivery;
use program::{Called, Env, MockHost, ProgramId, invalid, not_found, unauthorized};
use store::{Map, Set};

use super::*;

/// The report the guide gives, whole.
const SENT: &str = r#"{
  "app": "4f1d0c6b2a9e8d7c5b3a190f8e6d4c2b0a917f35",
  "on": "macos",
  "program": "acme/orders",
  "commit": "9c2e7a1b4d6f8035e1c9a7b5d3f10e2c4a6b8d70",
  "code": "5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e",
  "place": "orders-view/src/table.rs:212",
  "trap": "panic",
  "stack": [{"function": 812, "offset": 184220}, {"function": 340, "offset": null}],
  "binary": null
}"#;

const NODE: [u8; 32] = [7; 32];
const PLACED: Event = Event::Placed { id: 4 };
const CALLS: Map<u64, (Call, u64)> = Map::new("queue/call/");
const ASSIGNED: Set<(Vec<u8>, u64)> = Set::new("queue/assigned/");

struct Computer {
    time: u64,
    body: Vec<u8>,
    files: BTreeMap<String, Vec<u8>>,
    takes: Result<Takes, Error>,
    lands: Result<(), Error>,
    landed: Vec<Op>,
}

fn placement() -> Placement {
    Placement {
        id: 4,
        node: NODE.to_vec(),
        program: PROGRAM.into(),
        code: BlobId::Sha256([1; 32]),
        grants: Vec::new(),
        folder: None,
        by: 1,
        since: 1,
    }
}

fn computer() -> Computer {
    Computer {
        time: 1_000,
        body: Vec::new(),
        files: BTreeMap::new(),
        takes: Ok(Takes::Ours),
        lands: Ok(()),
        landed: Vec::new(),
    }
}

impl Computer {
    fn filed(&mut self, ask: WorkdirAsk) -> Result<Vec<u8>, Error> {
        Ok(match ask {
            WorkdirAsk::Read { path } => match self.files.get(&path).cloned() {
                Some(bytes) => abi::encode(&Contents { path, bytes }),
                None => return Err(not_found(path)),
            },
            WorkdirAsk::Keep { path, bytes } => {
                self.files.insert(path, bytes);
                Vec::new()
            }
            WorkdirAsk::Delete { path } => abi::encode(&self.files.remove(&path).is_some()),
            other => panic!("the door asks its folder no {other:?}"),
        })
    }

    fn answers(&mut self, call: &Called, env: &mut Env) -> Result<Vec<u8>, Error> {
        env.time = self.time;
        match call.target.as_str() {
            HOLD | SUBMIT | FOLLOW => Ok(Vec::new()),
            PLACEMENT => Ok(abi::encode(&placement())),
            WORKDIR => self.filed(abi::decode(&call.payload).unwrap()),
            LANE_TARGET => Ok(match abi::decode(&call.payload).unwrap() {
                LaneAsk::Read { .. } => {
                    let most = self.body.len().min(4096);
                    self.body.drain(..most).collect()
                }
                LaneAsk::Write { bytes, .. } => {
                    self.body = bytes;
                    Vec::new()
                }
                _ => Vec::new(),
            }),
            QUERY => {
                let ask: QueryAsk = abi::decode(&call.payload).unwrap();
                if ask.program != PROGRAM {
                    return Ok(abi::encode(&halo_role::Reply::Lane(None)));
                }
                let Query::Takes { .. } = abi::decode(&ask.query).unwrap() else {
                    panic!("the door asks Takes alone")
                };
                Ok(abi::encode(&Reply::Takes(self.takes.clone()?)))
            }
            LAND => {
                let (program, op): (ProgramId, Vec<u8>) = abi::decode(&call.payload).unwrap();
                assert_eq!(program, PROGRAM);
                self.lands.clone()?;
                self.landed.push(abi::decode(&op).unwrap());
                Ok(Vec::new())
            }
            other => panic!("the door calls no {other}"),
        }
    }

    fn runs(&mut self, host: MockHost, event: &Event) {
        let (done, _) =
            host.run_placed_as_time_goes::<Door>(event, |call, env| self.answers(call, env));
        done.unwrap();
    }

    fn asked(&mut self, method: &str, path: &str, body: &str) -> u16 {
        self.body = body.as_bytes().to_vec();
        let event = Event::Lane {
            lane: LANE.into(),
            arrived: Arrived::Http {
                stream: Default::default(),
                asked: HttpAsked {
                    method: method.into(),
                    path: path.into(),
                    query: String::new(),
                    headers: Vec::new(),
                },
            },
        };
        self.runs(MockHost::placed(), &event);
        let length = u32::from_le_bytes(self.body[..4].try_into().unwrap()) as usize;
        let head: HttpAnswer = abi::decode(&self.body[4..4 + length]).unwrap();
        head.status
    }

    fn is_sent(&mut self, body: &str) -> u16 {
        self.asked("POST", "/", body)
    }

    /// What it answers a read the network hands it.
    fn is_read(&mut self, from: u64) -> Found {
        let handed = |writes| Event::Changed {
            id: halo_queue::FOLLOWED,
            since: 10,
            height: 12,
            writes,
        };
        self.is_handed(from, handed)
    }

    fn is_handed(
        &mut self,
        from: u64,
        event: impl FnOnce(Vec<(Vec<u8>, Option<Vec<u8>>)>) -> Event,
    ) -> Found {
        let call = Call {
            id: 4,
            node: NODE.to_vec(),
            requester: "harness".into(),
            ask: abi::encode(&from),
            delivery: Delivery::Whole,
            assigned: 11,
        };
        let (key, value) = (CALLS.key(&call.id), abi::encode(&(&call, 1u64)));
        let rows = Box::new(move |_, asked: &[u8]| {
            let asked: abi::Scan = abi::decode(asked).unwrap();
            let row = (asked.lo == key).then(|| Row {
                key: key.clone(),
                value: value.clone(),
            });
            let rows = row.into_iter().collect();
            Ok(abi::encode(&Rows { rows, next: None }))
        });
        let host = MockHost::placed();
        host.borrow_mut().siblings.insert(PROGRAM.into(), rows);
        let key = ASSIGNED.key(&(NODE.to_vec(), call.id));
        self.runs(host, &event(vec![(key, Some(Vec::new()))]));
        match self.landed.pop() {
            Some(Op::Answer { id: 4, found }) => found,
            other => panic!("the read is answered, not {other:?}"),
        }
    }

    fn page(&mut self, from: u64) -> (Vec<Crash>, Option<u64>) {
        let Found::Page(page) = self.is_read(from) else {
            panic!("a read answers crashes")
        };
        let Page { crashes, next, .. } = page.read().unwrap();
        (crashes.iter().filter_map(Open::read).collect(), next)
    }

    fn left_unread(&mut self, from: u64) -> Option<u64> {
        match self.is_read(from) {
            Found::Page(page) => page.read().unwrap().unread,
            Found::Failed(why) => panic!("a read answers crashes, not {why}"),
        }
    }

    fn numbers(&mut self, from: u64) -> (Vec<u64>, Option<u64>) {
        let (crashes, next) = self.page(from);
        (crashes.iter().map(|crash| crash.number).collect(), next)
    }
}

fn with(part: &str, instead: &str) -> String {
    assert!(SENT.contains(part), "{part}");
    SENT.replacen(part, instead, 1)
}

fn refused_drawing(reason: &str, at: Option<&str>) -> serde_json::Value {
    let mut report: serde_json::Value = serde_json::from_str(SENT).unwrap();
    let fields = report.as_object_mut().unwrap();
    fields.remove("place");
    fields.remove("stack");
    fields.remove("binary");
    report["trap"] = "frame_refused".into();
    report["refusal"] = serde_json::json!({"reason": reason});
    if let Some(at) = at {
        report["refusal"]["at"] = serde_json::from_str(at).unwrap();
    }
    report
}

#[test]
fn a_refused_drawing_is_grouped_by_reason_and_position_without_the_packing() {
    let here = refused_drawing("duplicate_id", Some("[2,1]"));
    let mut repacked = here.clone();
    repacked["code"] = "7c".repeat(32).into();
    let mut computer = computer();
    for report in [
        here,
        repacked,
        refused_drawing("duplicate_id", Some("[2,0]")),
        refused_drawing("invalid_drawing", Some("[2,1]")),
        refused_drawing("invalid_drawing", Some("[]")),
        refused_drawing("invalid_drawing", None),
    ] {
        assert_eq!(computer.is_sent(&report.to_string()), 200, "{report}");
    }
    let (crashes, next) = computer.page(1);
    assert_eq!(next, None);
    assert_eq!(
        crashes.iter().map(|crash| crash.count).collect::<Vec<_>>(),
        [2, 1, 1, 1, 1]
    );
    let at = |crash: &Crash| {
        crash
            .report
            .read()
            .unwrap()
            .refusal
            .0
            .unwrap()
            .read()
            .unwrap()
    };
    assert_eq!(at(&crashes[0]).reason, DrawingReason::DuplicateId);
    assert_eq!(at(&crashes[0]).at, Some(vec![2, 1]));
    assert_eq!(at(&crashes[3]).at, Some(vec![]));
    assert_eq!(at(&crashes[4]).at, None);
}

#[test]
fn a_drawing_refusal_takes_only_a_known_reason_and_child_indices() {
    let mut computer = computer();
    let plain = refused_drawing("duplicate_id", Some("[2,1]"));
    let mut with_field = |field: &str, value: serde_json::Value| {
        let mut report = plain.clone();
        report[field] = value;
        assert_eq!(computer.is_sent(&report.to_string()), 400, "{report}");
    };
    for value in [
        serde_json::Value::Null,
        serde_json::json!({"reason": "duplicate_id", "at": [2,1], "key": "someone's words"}),
        serde_json::json!({"reason": "duplicate_id", "at": [2,"1"]}),
        serde_json::json!({"reason": "duplicate_id", "at": [-1]}),
        serde_json::json!({"reason": "duplicate_id", "at": [4294967296_u64]}),
        serde_json::json!({"reason": "duplicate_id", "at": vec![0; 65]}),
        serde_json::json!({"reason": "unrecognized"}),
        serde_json::json!({"at": [2,1]}),
    ] {
        with_field("refusal", value);
    }
    with_field("trap", "unknown".into());
    with_field("program", serde_json::Value::Null);
    with_field("place", "orders-view/src/table.rs:212".into());
    with_field("stack", serde_json::json!([{"offset": 1}]));
    with_field("binary", "0123456789abcdef0123456789abcdef".into());
    assert!(computer.page(1).0.is_empty());
}

#[test]
fn a_kept_report_from_before_drawings_had_a_reason_still_reads_and_groups() {
    let mut computer = computer();
    assert_eq!(computer.is_sent(SENT), 200);
    let report = as_sent();
    let old = abi::encode(&(
        &report.app,
        &report.on,
        &report.program,
        &report.place,
        &report.trap,
        &report.stack,
        &report.binary,
    ));
    let mut crash = computer.page(1).0.pop().unwrap();
    crash.report = Open::carried(old);
    computer
        .files
        .insert("crashes/1".into(), abi::encode(&Open::of(&crash)));
    assert_eq!(computer.is_sent(SENT), 200);
    let (crashes, _) = computer.page(1);
    assert_eq!(crashes.len(), 1);
    assert_eq!(crashes[0].count, 2);
    assert_eq!(crashes[0].report.read(), Some(report));
    assert_eq!(crashes[0].report.bytes(), crash.report.bytes());
}

fn at_line(line: u64) -> String {
    with("table.rs:212", &format!("table.rs:{line}"))
}

fn of_the_app(commit: char, offset: u64) -> String {
    let commit = commit.to_string().repeat(40);
    format!(
        r#"{{"app": "{commit}", "on": "ios", "program": null, "commit": null, "code": null,
        "place": null, "trap": "SIGTRAP", "stack": [{{"function": null, "offset": {offset}}}],
        "binary": "0123456789abcdef0123456789abcdef"}}"#
    )
}

fn as_sent() -> Report {
    Report {
        app: "4f1d0c6b2a9e8d7c5b3a190f8e6d4c2b0a917f35".into(),
        on: "macos".into(),
        program: Some(Open::from(Ran {
            program: "acme/orders".into(),
            commit: "9c2e7a1b4d6f8035e1c9a7b5d3f10e2c4a6b8d70".into(),
            code: BlobId::Sha256([0x5e; 32]),
        })),
        place: Some("orders-view/src/table.rs:212".into()),
        trap: "panic".into(),
        stack: vec![
            Open::from(Frame {
                function: Some(812),
                offset: Some(184_220),
            }),
            Open::from(Frame {
                function: Some(340),
                offset: None,
            }),
        ],
        binary: None,
        refusal: Default::default(),
    }
}

#[test]
fn a_report_as_the_guide_gives_it_is_read_as_it_was_sent() {
    let mut computer = computer();
    assert_eq!(computer.is_sent(SENT), 200);
    let crash = Crash {
        number: 1,
        count: 1,
        first: 1_000,
        last: 1_000,
        on: vec!["macos".into()],
        report: as_sent().into(),
    };
    assert_eq!(computer.page(1), (vec![crash], None));
    let guide = include_str!("../../README.md");
    let lines = |text: &str| text.split_whitespace().collect::<String>();
    assert!(
        lines(guide).contains(&lines(SENT)),
        "the guide gives {SENT}"
    );
}

#[test]
fn the_network_is_told_once_however_many_come_and_again_once_all_were_read() {
    let mut computer = computer();
    for line in 1..=50 {
        assert_eq!(computer.is_sent(&at_line(line)), 200);
    }
    assert_eq!(computer.landed, [Op::Arrived { from: 1 }]);
    let mut next = Some(1);
    while let Some(from) = next {
        next = computer.numbers(from).1;
        computer.is_sent(&at_line(100 + from));
        let is_more_left = next.is_some();
        assert_eq!(computer.landed.len(), if is_more_left { 1 } else { 2 });
    }
    assert_eq!(computer.landed[1], Op::Arrived { from: 56 });
}

#[test]
fn a_read_from_further_on_leaves_what_came_before_it_unread() {
    let mut computer = computer();
    for line in 1..=30 {
        computer.is_sent(&at_line(line));
    }
    assert_eq!(computer.left_unread(30), Some(1));
    assert_eq!(computer.left_unread(31), Some(1));
    computer.is_sent(&at_line(31));
    assert_eq!(computer.landed, [Op::Arrived { from: 1 }]);
    assert_eq!(computer.left_unread(1), Some(11));
    assert_eq!(computer.left_unread(1), Some(11), "read once more");
    assert_eq!(computer.left_unread(11), Some(21));
    assert_eq!(computer.left_unread(21), Some(31));
    assert_eq!(computer.left_unread(31), None);
    computer.is_sent(&at_line(32));
    assert_eq!(computer.landed[1], Op::Arrived { from: 32 });
}

/// The network was told, and the disk was full or the folder went.
#[test]
fn a_folder_that_holds_nothing_has_nothing_unread() {
    let mut computer = computer();
    computer.is_sent(SENT);
    computer.files.clear();
    assert_eq!(computer.left_unread(1), None);
    assert_eq!(computer.is_sent(SENT), 200);
    let from_the_first = || Op::Arrived { from: 1 };
    assert_eq!(computer.landed, [from_the_first(), from_the_first()]);
}

#[test]
fn one_fault_is_one_crash_that_counts_and_says_nothing_new() {
    let mut computer = computer();
    computer.is_sent(SENT);
    computer.page(1);
    let packed_again = with("5e5e", "0a0a").replacen("macos", "ios", 1);
    for (time, sent) in [(2_000, packed_again.as_str()), (3_000, SENT)] {
        computer.time = time;
        assert_eq!(computer.is_sent(sent), 200);
    }
    assert_eq!(computer.landed, [Op::Arrived { from: 1 }]);
    let (crashes, None) = computer.page(1) else {
        panic!("one line of one commit is one crash")
    };
    let [crash] = &crashes[..] else {
        panic!("{crashes:?}")
    };
    assert_eq!((crash.count, crash.first, crash.last), (3, 1_000, 3_000));
    assert_eq!(crash.on, ["macos", "ios"]);
    computer.is_sent(&with("9c2e", "aa2e"));
    assert_eq!(computer.numbers(1).0, [1, 2], "the next build's is its own");
}

fn again(report: &str) -> String {
    report.replacen('{', r#"{"again": true,"#, 1)
}

#[test]
fn a_report_sent_again_counts_only_where_the_first_cannot_have_come() {
    let mut computer = computer();
    let counted = |computer: &mut Computer| {
        let (crashes, _) = computer.page(1);
        let each = crashes.iter().map(|crash| (crash.count, crash.on.len()));
        each.collect::<Vec<_>>()
    };
    assert_eq!(computer.is_sent(&again(SENT)), 200, "the first was lost");
    assert_eq!(counted(&mut computer), [(1, 1)]);
    computer.time = 2_000;
    assert_eq!(computer.is_sent(&again(SENT)), 200, "only its answer was");
    assert_eq!(counted(&mut computer), [(1, 1)]);
    assert_eq!(computer.page(1).0[0].last, 1_000);
    let from_a_phone = with("macos", "ios");
    assert_eq!(computer.is_sent(&again(&from_a_phone)), 200);
    assert_eq!(counted(&mut computer), [(2, 2)]);
    assert_eq!(computer.is_sent(SENT), 200, "another Mac's first");
    assert_eq!(counted(&mut computer), [(3, 2)]);
}

#[test]
fn without_a_place_a_crash_is_one_for_each_step_of_a_build() {
    let mut computer = computer();
    for report in [('a', 5), ('b', 5), ('b', 6), ('b', 5)] {
        assert_eq!(computer.is_sent(&of_the_app(report.0, report.1)), 200);
    }
    let (crashes, _) = computer.page(1);
    let counts: Vec<u64> = crashes.iter().map(|crash| crash.count).collect();
    assert_eq!(counts, [1, 2, 1]);
}

#[test]
fn a_crash_the_network_was_not_told_of_is_not_kept() {
    let mut computer = computer();
    computer.lands = Err(unauthorized("this computer places it no more"));
    assert_eq!(computer.is_sent(SENT), 503);
    assert!(computer.files.is_empty());
    computer.lands = Ok(());
    assert_eq!(computer.is_sent(SENT), 200);
    assert_eq!(computer.landed, [Op::Arrived { from: 1 }]);
}

#[test]
fn as_one_too_many_comes_the_one_that_came_first_goes() {
    let mut computer = computer();
    for line in 1..=MOST_KEPT + 1 {
        computer.is_sent(&at_line(line));
    }
    let of_each = 2 * MOST_KEPT as usize;
    assert_eq!(computer.files.len(), of_each + 1, "and one for the rest");
    let (numbers, next) = computer.numbers(1);
    assert_eq!((numbers[0], next), (2, Some(2 + MOST_READ)));
    computer.is_sent(&at_line(1));
    let newest = MOST_KEPT + 2;
    assert_eq!(computer.numbers(newest), (vec![newest], None));
}

#[test]
fn a_read_that_cannot_be_done_says_why_and_leaves_all_unread() {
    let mut computer = computer();
    computer.is_sent(SENT);
    let handed = |writes| Event::Unanswered {
        id: halo_queue::FOLLOWED,
        since: 10,
        height: 12,
        why: "the run was cut off".into(),
        writes,
    };
    let refused = computer.is_handed(1, handed);
    assert_eq!(refused, Found::Failed("the run was cut off".into()));
    let kept = computer.files.insert("state".into(), vec![9]).unwrap();
    let broken = computer.is_read(1);
    assert!(matches!(broken, Found::Failed(_)), "{broken:?}");
    computer.files.insert("state".into(), kept);
    computer.is_sent(&at_line(9));
    assert_eq!(computer.landed, [Op::Arrived { from: 1 }]);
    assert_eq!(computer.numbers(1), (vec![1, 2], None));
}

#[test]
fn what_was_not_made_here_is_turned_away_and_not_kept() {
    let why = String::from("the app was built from a commit no repository of it here holds");
    for (takes, status) in [
        (Ok(Takes::NotOurs { why }), 403),
        (Err(invalid("no program fills the role forge")), 503),
    ] {
        let mut computer = computer();
        computer.takes = takes;
        assert_eq!(computer.is_sent(SENT), status);
        assert!(computer.files.is_empty() && computer.landed.is_empty());
    }
}

#[test]
fn a_report_holds_no_words_and_nothing_more_than_the_app_shows() {
    let step = r#"{"function": 1, "offset": 1},"#;
    let mut computer = computer();
    computer.takes = Err(invalid("crashes is not asked"));
    for wrong in [
        "hello".to_owned(),
        with("{", r#"{"note": "hello","#),
        with("{", r#"{"again": "hello","#),
        with(r#""program": "acme/orders","#, ""),
        with(r#""acme/orders""#, "null"),
        with("4f1d0c6b2a9e8d7c5b3a190f8e6d4c2b0a917f35", "main"),
        with("9c2e7a1b4d6f8035e1c9a7b5d3f10e2c4a6b8d70", "main"),
        with("5e5e", ""),
        with("macos", "my computer"),
        with(r#""on": "macos","#, ""),
        with("orders-view/src/table.rs", "it is inside 'a' at table.rs"),
        with("panic", "please look"),
        with("[{", &format!("[{}{{", step.repeat(64))),
        with(r#""binary": null"#, r#""binary": "hello""#),
    ] {
        assert_eq!(computer.is_sent(&wrong), 400, "{wrong}");
    }
    let long = format!("{SENT}{}", " ".repeat(MOST_BYTES));
    assert_eq!(computer.is_sent(&long), 413);
    assert_eq!(computer.asked("GET", "/", SENT), 404);
    assert_eq!(computer.asked("POST", "/crashes", SENT), 404);
}

#[test]
fn a_computer_that_stood_off_tells_again_what_nobody_read() {
    let mut computer = computer();
    let starts = |computer: &mut Computer| computer.runs(MockHost::placed(), &PLACED);
    starts(&mut computer);
    assert_eq!(computer.landed, []);
    for line in 1..=3 {
        computer.is_sent(&at_line(line));
    }
    starts(&mut computer);
    let from_the_first = Op::Arrived { from: 1 };
    assert_eq!(
        computer.landed,
        [from_the_first.clone(), from_the_first.clone()]
    );
    computer.page(1);
    starts(&mut computer);
    assert_eq!(computer.landed.len(), 2);
}

#[test]
fn a_door_that_starts_opens_its_lane_and_follows_the_reads_of_its_computer() {
    let host = MockHost::placed();
    let mut computer = computer();
    let (ran, calls) =
        host.run_placed_as_time_goes::<Door>(&PLACED, |call, env| computer.answers(call, env));
    ran.unwrap();
    let submitted = calls.iter().filter(|call| call.target == SUBMIT);
    let submitted: Vec<(ProgramId, Vec<u8>)> = submitted
        .map(|call| abi::decode(&call.payload).unwrap())
        .collect();
    let open = abi::encode(&Op::OpenLanes);
    assert_eq!(submitted, [(ProgramId::from(PROGRAM), open)]);
    let follows = calls.iter().filter(|call| call.target == FOLLOW);
    let follows: Vec<FollowAsk> = follows
        .map(|call| abi::decode(&call.payload).unwrap())
        .collect();
    let reads = halo_queue::following(PROGRAM, vec![halo_queue::assigned_to(&NODE)]);
    assert_eq!(follows, [reads]);
}
