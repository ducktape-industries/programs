//! The workspace extension's placed code without a halo: each tool's reading and printing, what it
//! follows, and a background command, a stop and a search against a fake host.
use abi::BlobId;
use abi::role::halo::{
    self, BlobsAsk, BlobsPut, Capability, Contents, Ended, Event, FOLLOW, FollowAsk, Found, Heads,
    Lock, LockAsk, PLACEMENT, Placement, ProcessAsk, QueryAsk, Rows, SUBMIT, Started, Waited,
    Walked, WorkdirAsk,
};
use blob::contract::{Op as Blobs, Released};
use contract::{Answer, Calling, Delivery, Op, PICTURE, Picture, Told, Tool, Want, stream};
use halo_queue::Call;
use program::awaiting::{Step, resume, start};
use program::{Called, MockHost, Placed as _};
use regex::RegexBuilder;
use serde_json::json;
use store::{Map, Set};

use crate::answer::{self, Refused, Whole};
use crate::ask::{self, Asked};
use crate::files;
use crate::hosted::Shell;
use crate::long;
use crate::many;
use crate::runs;
use crate::search::{self, Around, Mode};
use crate::{WorkspaceHalo, claims_followed, claims_moved};

#[test]
fn a_whole_answer_streamed_says_ended_or_refused_as_event_stream_lines() {
    let refused = Whole::refused(&Refused::new(404, "gone"));
    assert_eq!(refused.status, 404);
    assert_eq!(refused.body, br#"{"error":"gone"}"#);
    let gone = br#"{"status":404,"error":"gone"}"#;
    let told = [b"event: refused\ndata: ".as_slice(), gone, b"\n"].concat();
    assert_eq!(answer::said(&refused).event(), told);
    let hi = answer::said(&Whole::text("hi".into()));
    assert_eq!(hi, Told::Ended(json!("hi")));
}

#[test]
fn text_reads_numbered_from_its_offset_and_a_pdf_page_by_page() {
    let files::Rows::Said(said) = files::numbered("a\nb\nc\n", Some(2), Some(1)) else {
        panic!("a short line fits an answer");
    };
    assert_eq!(said, "     2\tb\n");
    assert_eq!(
        files::pages_of("one\u{c}\u{c}three"),
        "--- page 1 ---\none\n--- page 3 ---\nthree"
    );
}

#[test]
fn an_edit_replaces_one_occurrence_or_all_and_refuses_an_ambiguous_one() {
    let text = "a b a";
    let status = |old: &str, new: &str| {
        files::edited("f", text, old, new, false)
            .unwrap_err()
            .status
    };
    assert_eq!(
        files::edited("f", text, "b", "c", false),
        Ok(("a c a".to_owned(), 1))
    );
    assert_eq!(status("a", "x"), 409);
    assert_eq!(
        files::edited("f", text, "a", "x", true),
        Ok(("x b x".to_owned(), 2))
    );
    assert_eq!(status("z", "x"), 409);
    assert_eq!(status("", "x"), 400);
    assert_eq!(status("a", "a"), 400);
}

#[test]
fn grep_reads_its_mode_and_prints_matches_with_their_context_as_ripgrep_does() {
    assert_eq!(search::mode_of(None), Ok(Mode::Files));
    assert_eq!(search::mode_of(Some("count")), Ok(Mode::Count));
    assert_eq!(search::mode_of(Some("x")).unwrap_err().status, 400);
    let regex = RegexBuilder::new("hit").multi_line(true).build().unwrap();
    let lines = search::matched_lines("a\nhit\nb\nc\nd\nhit\n", &regex, false);
    let mut out = String::new();
    let mut grouped = false;
    let around = Around {
        before: 1,
        after: 0,
    };
    search::printed("/w/f", &lines, around, &mut out, &mut grouped);
    assert_eq!(out, "/w/f-1-a\n/w/f:2:hit\n--\n/w/f-5-d\n/w/f:6:hit\n");
    let spanning = RegexBuilder::new("a.b")
        .dot_matches_new_line(true)
        .build()
        .unwrap();
    let lines = search::matched_lines("x\na\nb\ny\n", &spanning, true);
    let matched: Vec<bool> = lines.iter().map(|(_, matched)| *matched).collect();
    assert_eq!(matched, [false, true, true, false]);
}

#[test]
fn an_agent_reaches_its_own_folder_unless_its_nodes_owner_set_it_otherwise() {
    use abi::role::halo::{Env, Isolation, Opened, ProcessAsk, Scope, WorkdirAsk};

    use crate::hosted::Shell;
    let shell = |reach| Shell::of(66, reach);
    let argv = || vec!["ls".to_owned()];
    let own = Scope {
        folder: "66".into(),
        opened: Vec::new(),
    };
    assert_eq!(
        shell(None).kept("7-3".into(), argv(), true),
        ProcessAsk::KeptIn {
            env: Env {
                scope: own,
                isolation: Isolation::Folder,
            },
            name: "7-3".into(),
            argv: argv(),
            background: true,
        }
    );
    let kube = contract::Opened {
        path: "/home/o/.kube".into(),
        writable: false,
    };
    let confined = shell(Some(contract::Reach::Confined { opened: vec![kube] }));
    let opened = Scope {
        folder: "66".into(),
        opened: vec![Opened {
            path: "/home/o/.kube".into(),
            writable: false,
        }],
    };
    assert_eq!(
        confined.read("a".into()),
        WorkdirAsk::ReadWithin {
            scope: opened,
            path: "a".into(),
        }
    );
    let unconfined = shell(Some(contract::Reach::Unconfined));
    assert_eq!(
        unconfined.walk(None, None, None, 5),
        WorkdirAsk::Walk {
            path: None,
            glob: None,
            after: None,
            limit: 5,
        }
    );
}

#[test]
fn glob_lists_the_newest_first() {
    let found = |path: &str, modified_ms| Found {
        path: path.to_owned(),
        modified_ms,
    };
    let files = vec![found("/a", 1), found("/c", 2), found("/b", 2)];
    assert_eq!(search::listed(files), "/b\n/c\n/a");
    assert_eq!(search::listed(Vec::new()), "no files");
}

fn rows(text: &str, offset: Option<u64>) -> String {
    match files::numbered(text, offset, None) {
        files::Rows::Said(rows) => rows,
        files::Rows::Cut { number, .. } => panic!("line {number} fits no answer"),
    }
}

#[test]
fn a_long_file_is_read_a_part_at_a_time_and_each_part_says_where_the_next_begins() {
    let text: String = (1..=9_000).map(|n| format!("line {n}\n")).collect();
    let mut offset = 1;
    let mut read = Vec::new();
    loop {
        let part = rows(&text, Some(offset));
        assert!(part.len() < long::PART + 100, "{}", part.len());
        let (rows, notes): (Vec<&str>, Vec<&str>) =
            part.lines().partition(|line| line.contains('\t'));
        read.extend(
            rows.iter()
                .map(|row| row.split('\t').nth(1).unwrap().to_owned()),
        );
        let Some(note) = notes.first() else { break };
        let next = note.rsplit(' ').next().unwrap().trim_end_matches(']');
        offset = next.parse().unwrap();
        assert_eq!(offset, read.len() as u64 + 1);
    }
    assert_eq!(read.len(), 9_000);
    assert_eq!(read.last().map(String::as_str), Some("line 9000"));
}

#[test]
fn a_line_longer_than_an_answer_is_read_on_to_its_end_from_the_file_its_answer_names() {
    let long_line = "가나".repeat(long::PART);
    let text = format!("before\n{long_line}\nafter\n");
    assert!(rows(&text, None).ends_with("[the file goes on: read it on from offset 2]\n"));
    let files::Rows::Cut { number, line } = files::numbered(&text, Some(2), None) else {
        panic!("a line this long fits no answer");
    };
    assert_eq!((number, line), (2, long_line.as_str()));

    let parts = files::parts_of(line);
    let kept = parts.join("\n");
    let said = files::cut(
        (number, line),
        parts[0],
        Ok("/w/.answers/3-line-2.txt".to_owned()),
    );
    let (start, note) = said.split_once('\n').unwrap();
    assert!(start.len() < long::PART);
    assert!(
        note.contains(
            "at /w/.answers/3-line-2.txt, a part a line, where read goes on from offset 2"
        )
    );
    assert!(note.ends_with("at offset 3 of this file]\n"));

    let mut read = start.split_once('\t').unwrap().1.to_owned();
    for offset in 2..=parts.len() as u64 {
        let answer = rows(&kept, Some(offset));
        read.push_str(answer.lines().next().unwrap().split_once('\t').unwrap().1);
    }
    assert_eq!(read, long_line);
    assert_eq!(rows(&text, Some(3)), "     3\tafter\n");

    let full = crate::answer::Refused::new(500, "the disk is full");
    let unkept = files::cut((number, line), parts[0], Err(full));
    assert!(unkept.contains("the rest is in no file: the disk is full. The line after it is at"));
}

#[test]
fn a_long_answer_shows_whole_lines_of_its_start_and_a_command_whole_lines_of_its_end() {
    let text: String = (1..=9_000).map(|n| format!("line {n}\n")).collect();
    let first = long::first_of(&text);
    assert!(first.len() <= long::PART);
    assert!(text.starts_with(first) & first.ends_with('\n'));
    let next = first.lines().count() + 1;
    let said = long::goes_on(&text, Ok("/w/.answers/3-grep.txt".to_owned()));
    assert!(said.ends_with(&format!(
        "all of it is at /w/.answers/3-grep.txt, where read goes on from offset {next}]\n"
    )));
    let full = crate::answer::Refused::new(500, "the disk is full");
    let unkept = long::goes_on(&text, Err(full));
    assert!(unkept.ends_with("the rest is in no file: the disk is full]\n"));
    let last = long::last_of(text.as_bytes());
    assert!(last.len() <= long::PART);
    assert!(last.starts_with(b"line ") & text.as_bytes().ends_with(last));
    let one_line = "가".repeat(long::PART);
    let said = long::goes_on(&one_line, Ok("/w/.answers/3-grep.txt".to_owned()));
    assert!(said.ends_with("where read goes on from offset 1]\n"));
    let end = std::str::from_utf8(long::last_of(one_line.as_bytes()));
    assert!(end.is_ok_and(|end| one_line.ends_with(end)));
}

#[test]
fn an_ended_command_says_its_output_and_hex_for_bytes_that_are_not_text() {
    let ended = Ended {
        exit_code: None,
        signal: Some(9),
        stdout: b"out".to_vec(),
        stderr: vec![0xff],
    };
    let command = runs::Command {
        call: 3,
        requester: "caller".into(),
        node: vec![7; 2],
        started: Started {
            id: 9,
            pid: 77,
            log: None,
        },
    };
    let said = serde_json::to_value(runs::said(&command, ended)).unwrap();
    assert_eq!(
        said,
        json!({
            "id": 3, "node": "0707", "exit_code": null, "signal": 9,
            "stdout": "out", "stderr_hex": "ff",
        })
    );
}

#[test]
fn a_pointer_tool_carries_the_size_its_pixel_was_read_on_and_keys_are_named_ones() {
    use abi::role::halo::{Button, InputAsk, Key, Pixel, Seen};
    let click = contract::Tool::Click {
        x: 3,
        y: 4,
        width: 800,
        height: 600,
        button: None,
        count: None,
    };
    let clicked = InputAsk::Click {
        at: Pixel { x: 3, y: 4 },
        seen: Seen {
            width: 800,
            height: 600,
        },
        button: Button::Left,
        count: 1,
    };
    assert_eq!(crate::desktop::asked(click).ok(), Some(clicked));
    let names = ["ctrl", "f5", "c"].map(str::to_owned).to_vec();
    let chord = crate::desktop::asked(contract::Tool::Key { keys: names }).ok();
    let keys = vec![Key::Control, Key::Function(5), Key::Char("c".to_owned())];
    assert_eq!(chord, Some(InputAsk::Key { keys }));
    for unnamed in ["hyper", "f25", "ab"] {
        let keys = vec![unnamed.to_owned()];
        assert!(crate::desktop::asked(contract::Tool::Key { keys }).is_err());
    }
}

#[test]
fn a_shell_reads_and_stops_only_the_runs_its_own_env_started() {
    use abi::role::halo::{Env, Isolation, ProcessAsk, Scope};

    use crate::hosted::Shell;
    let in_folder = |folder: &str, isolation| Env {
        scope: Scope {
            folder: folder.into(),
            opened: Vec::new(),
        },
        isolation,
    };
    let confined = (None, in_folder("21", Isolation::Folder));
    let unconfined = contract::Reach::Unconfined;
    let unconfined = (Some(unconfined), in_folder("", Isolation::Unconfined));
    for (reach, env) in [confined, unconfined] {
        let shell = Shell::of(21, reach);
        let next = ProcessAsk::NextIn {
            env: env.clone(),
            id: 4,
            every_ms: None,
        };
        assert_eq!(shell.next(4), next);
        let beside = ProcessAsk::NextBeside {
            env: env.clone(),
            id: 4,
            every_ms: None,
            held: vec!["aa".into()],
        };
        assert_eq!(shell.next_beside(4, vec!["aa".into()]), beside);
        assert_eq!(shell.stop(4), ProcessAsk::StopIn { env, id: 4 });
    }
}

#[test]
fn a_command_left_to_new_code_goes_on_while_held_and_is_cut_for_its_reason_once_not() {
    use abi::role::halo::Started;

    use crate::{GONE, Left, left};
    let started = Started {
        id: 9,
        pid: 0,
        log: None,
    };
    assert_eq!(left(Ok(Some(started.clone()))), Left::Held(started));
    assert_eq!(left(Ok(None)), Left::Cut(GONE.to_owned()));
    let refused = Refused::new(400, "a name kept here is one plain folder name");
    assert_eq!(
        left(Err(refused)),
        Left::Cut("a name kept here is one plain folder name".into())
    );
}

#[test]
fn every_bash_command_is_taken_up_by_new_code_and_no_other_tool() {
    use contract::Tool;

    use crate::resumes;
    let bash = |background| Tool::Bash {
        command: "ls".into(),
        background,
    };
    assert_eq!(resumes(&bash(false)), Some(false));
    assert_eq!(resumes(&bash(true)), Some(true));
    assert_eq!(resumes(&Tool::Stop { id: 1 }), None);
}

#[test]
fn an_ask_reads_as_a_call_a_query_or_a_put_and_is_answered_or_refused() {
    let call = ask::read(br#"{"call":{"program":"chat","op":{"join":{}}}}"#).unwrap();
    let join = Asked::Call {
        program: "chat".to_owned(),
        op: json!({ "join": {} }),
    };
    assert_eq!(call, join);
    let put = ask::read(br#"{"blob_put":{"kind":"web"}}"#).unwrap();
    assert_eq!(
        put,
        Asked::BlobPut {
            kind: "web".to_owned()
        }
    );
    assert!(ask::read(b"{}").is_err());
    assert_eq!(ask::answer_of(Ok(json!(7))), json!({ "answered": 7 }));
    let refused = ask::answer_of(Err("no".to_owned()));
    assert_eq!(refused, json!({ "refused": "no" }));
    let blob = abi::BlobId::Sha1([1; 20]);
    assert_eq!(ask::blob_id(&blob), json!({ "sha1": "01".repeat(20) }));
}

#[test]
fn a_command_that_takes_asks_starts_and_is_answered_in_its_agents_reach() {
    use abi::role::halo::{Env, Isolation, ProcessAsk, Scope};
    let env = Env {
        scope: Scope {
            folder: "9".into(),
            opened: Vec::new(),
        },
        isolation: Isolation::Folder,
    };
    let shell = Shell::of(9, None);
    let start = ProcessAsk::AskingIn {
        env: env.clone(),
        name: "4-1".into(),
        argv: vec!["bash".into()],
    };
    assert_eq!(shell.asking("4-1".into(), vec!["bash".into()]), start);
    let answer = ProcessAsk::AnswerIn {
        env,
        id: 3,
        ask: "ab".into(),
        answer: Vec::new(),
    };
    assert_eq!(shell.answer(3, "ab".into(), Vec::new()), answer);
}

#[test]
fn a_full_agent_runs_in_its_folder_and_reaches_what_was_opened_to_it() {
    use abi::role::halo::{Env, Isolation, Opened, ProcessAsk, Scope, WorkdirAsk};

    use crate::hosted::Shell;
    let kube = contract::Opened {
        path: "/home/o/.kube".into(),
        writable: false,
    };
    let full = contract::Reach::Full {
        opened: vec![kube],
        connect: vec![443],
    };
    let shell = Shell::of(66, Some(full));
    let scope = Scope {
        folder: "66".into(),
        opened: vec![Opened {
            path: "/home/o/.kube".into(),
            writable: false,
        }],
    };
    let env = Env {
        scope: scope.clone(),
        isolation: Isolation::Full { connect: vec![443] },
    };
    let argv = || vec!["ls".to_owned()];
    assert_eq!(
        shell.run(argv()),
        ProcessAsk::RunIn {
            env: env.clone(),
            argv: argv(),
        }
    );
    assert_eq!(shell.stop(4), ProcessAsk::StopIn { env, id: 4 });
    assert_eq!(
        shell.read("a".into()),
        WorkdirAsk::ReadWithin {
            scope,
            path: "a".into(),
        }
    );
}

#[test]
fn an_unconfined_agent_runs_in_the_placements_folder_and_reads_plainly() {
    use abi::role::halo::{Env, Isolation, ProcessAsk, Scope, WorkdirAsk};

    use crate::hosted::Shell;
    let open = Shell::of(66, Some(contract::Reach::Unconfined));
    let env = Env {
        scope: Scope {
            folder: String::new(),
            opened: Vec::new(),
        },
        isolation: Isolation::Unconfined,
    };
    assert_eq!(
        open.kept("7-3".into(), vec!["ls".into()], true),
        ProcessAsk::KeptIn {
            env,
            name: "7-3".into(),
            argv: vec!["ls".into()],
            background: true,
        }
    );
    assert_eq!(open.read("a".into()), WorkdirAsk::Read { path: "a".into() });
}

#[test]
fn a_command_is_stopped_as_the_chain_puts_a_row_to_stop_it_and_at_a_load_while_the_row_stands() {
    use abi::role::halo::{Event, Seeding};

    use crate::runs::{STOPPING_FOLLOWED, followed, stopping};
    let key = |call: u64| workspace::STOPPING.key(&(vec![7; 32], call, 3u64));
    assert!(key(1).starts_with(&followed("workspace", &[7; 32]).prefixes[0]));
    let agent = abi::encode(&21u64);
    let changed = |id| Event::Changed {
        id,
        since: 1,
        height: 2,
        writes: vec![(key(4), None), (key(5), Some(agent.clone()))],
    };
    let put = stopping(&changed(STOPPING_FOLLOWED)).unwrap();
    assert_eq!(put, Some(vec![(5, 3)]));
    assert_eq!(stopping(&changed(halo_queue::FOLLOWED)).unwrap(), None);
    let loaded = Event::Seeded {
        id: STOPPING_FOLLOWED,
        since: 0,
        height: 9,
        entries: vec![(key(6), agent.clone())],
        after: Seeding::Load,
    };
    assert_eq!(stopping(&loaded).unwrap(), Some(vec![(6, 3)]));
}

const NODE: [u8; 32] = [7; 32];
const AGENT: u64 = 21;
const HELD: u64 = 8;
const ANSWERS_LATER: &str = "egress";
const BLOBS: &str = "blobs";
const BUNDLE: u64 = 40;
const UPLOADED: &[u8] = b"up";

const CALLS: Map<u64, (Call, u64)> = Map::new("queue/call/");
const ASSIGNED: Set<(Vec<u8>, u64)> = Set::new("queue/assigned/");

fn call(id: u64, assigned: u64, tool: Tool, delivery: Delivery) -> Call {
    let calling = Calling {
        agent: AGENT,
        call: contract::ToolCall { tool, every: None },
    };
    Call {
        id,
        node: NODE.to_vec(),
        requester: "caller".into(),
        ask: abi::encode(&calling),
        delivery,
        assigned,
    }
}

fn chunk_id(kind: &str, body: &[u8]) -> BlobId {
    blob::id_of(abi::HashKind::Sha256, &blob::frame(kind, body).unwrap()).unwrap()
}

fn in_the_blobs_role() -> programs_contract::Reply {
    programs_contract::Reply::Roles(abi::Roles::from_iter([(abi::role::BLOBS, BLOBS)]))
}

fn goes_to(asked: &Called, program: &str) -> bool {
    let (to, _): (String, Vec<u8>) = abi::decode(&asked.payload).unwrap();
    to == program
}

fn handing(ids: &[u64]) -> Event {
    let assigned = |id: &u64| (ASSIGNED.key(&(NODE.to_vec(), *id)), Some(Vec::new()));
    Event::Changed {
        id: halo_queue::FOLLOWED,
        since: 10,
        height: 12,
        writes: ids.iter().map(assigned).collect(),
    }
}

#[derive(Default)]
struct Computer {
    calls: Vec<Call>,
    kept: Vec<(Vec<u8>, Vec<u8>)>,
    asks: Vec<(String, serde_json::Value)>,
    asked: Vec<ProcessAsk>,
    read: Vec<QueryAsk>,
    said: Vec<Op>,
    runs_on: Option<u64>,
    file: Option<String>,
    folder: Option<tempfile::TempDir>,
    locks: Vec<Vec<u8>>,
    takes: Vec<u8>,
    ends_unanswered: bool,
    ended: bool,
    put: Vec<(String, Vec<u8>)>,
    let_go: Vec<Blobs>,
    lets_go: LetsGo,
    refuses: Option<&'static str>,
    asked_in_turn: Vec<String>,
    its_slot_takes: bool,
}

/// When a block takes the release of a bundle.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum LetsGo {
    #[default]
    AsAsked,
    OnceTheCallIsAnswered,
    WhileTheCommandRuns,
    Never,
}

impl Computer {
    fn waits_for(&self, asked: &Called) -> bool {
        match asked.target.as_str() {
            halo::LAND if goes_to(asked, BLOBS) => {
                let is_answered = matches!(self.said.last(), Some(Op::Answer { .. }));
                self.lets_go == LetsGo::OnceTheCallIsAnswered && !is_answered
            }
            halo::LAND if self.ends_unanswered => !self.ended,
            halo::LAND => self.asks.len() > 1,
            halo::PROCESS => match abi::decode(&asked.payload).unwrap() {
                ProcessAsk::NextIn { id, .. } => self.runs_on == Some(id),
                ProcessAsk::NextBeside { held, .. } => {
                    let all_held = self.asks.iter().all(|(ask, _)| held.contains(ask));
                    let goes_on = !self.asks.is_empty() && !self.ends_unanswered;
                    let runs_until_let_go = self.lets_go == LetsGo::WhileTheCommandRuns;
                    let waits_on = runs_until_let_go && self.let_go.is_empty();
                    all_held && (goes_on || waits_on)
                }
                _ => false,
            },
            _ => false,
        }
    }

    fn waited(&mut self, asked: Option<(String, serde_json::Value)>) -> Waited {
        self.ended = asked.is_none();
        match asked {
            Some((ask, body)) => Waited::Asked {
                ask,
                body: body.to_string().into_bytes(),
            },
            None => Waited::Ended(Ended {
                exit_code: Some(0),
                signal: None,
                stdout: Vec::new(),
                stderr: Vec::new(),
            }),
        }
    }

    fn processed(&mut self, ask: ProcessAsk) -> Vec<u8> {
        let answer = match &ask {
            ProcessAsk::KeptIn { .. } | ProcessAsk::AskingIn { .. } => abi::encode(&Started {
                id: 9,
                pid: 77,
                log: Some("/w/9.log".into()),
            }),
            ProcessAsk::Held { .. } => abi::encode(&Some(Started {
                id: HELD,
                pid: 77,
                log: None,
            })),
            ProcessAsk::NextIn { .. } => {
                let asked = self.asks.pop();
                abi::encode(&self.waited(asked))
            }
            ProcessAsk::NextBeside { held, .. } => {
                let mut asks = self.asks.iter();
                let asked = asks.find(|(ask, _)| !held.contains(ask)).cloned();
                abi::encode(&self.waited(asked))
            }
            ProcessAsk::AnswerIn { ask, .. } => {
                self.asks.retain(|(asked, _)| asked != ask);
                Vec::new()
            }
            ProcessAsk::PutAskedIn { kind, .. } => abi::encode(&halo::AskedPut {
                bundle: BUNDLE,
                blob: chunk_id(kind, UPLOADED),
                len: 9,
                size: UPLOADED.len() as u64,
            }),
            ProcessAsk::StopIn { .. } => abi::encode(&Some(halo::Stopped {
                stopped: true,
                exit_code: None,
                signal: Some(9),
            })),
            ProcessAsk::RunIn { argv, .. } => {
                let mut command = std::process::Command::new(&argv[0]);
                let output = command.args(&argv[1..]).output().unwrap();
                abi::encode(&Ended {
                    exit_code: output.status.code(),
                    signal: None,
                    stdout: output.stdout,
                    stderr: output.stderr,
                })
            }
            other => panic!("{other:?}"),
        };
        self.asked.push(ask);
        answer
    }

    fn filed(&mut self, ask: WorkdirAsk) -> Result<Vec<u8>, program::Error> {
        let at = |path: String| format!("/w/21/{path}");
        match ask {
            WorkdirAsk::WalkWithin { after, limit, .. } => {
                let folder = self.folder.as_ref().unwrap();
                Ok(abi::encode(&a_page_of(folder.path(), after, limit)))
            }
            WorkdirAsk::ReadWithin { path, .. } if self.folder.is_some() => {
                let bytes = std::fs::read(&path).map_err(|_| program::not_found("no file"))?;
                Ok(abi::encode(&Contents { path, bytes }))
            }
            WorkdirAsk::ReadWithin { path, .. } => {
                let text = self.file.clone();
                let bytes = text.ok_or_else(|| program::not_found("no file"))?;
                Ok(abi::encode(&Contents {
                    path: at(path),
                    bytes: bytes.into_bytes(),
                }))
            }
            WorkdirAsk::WriteWithin { path, bytes, .. } => {
                self.file = Some(String::from_utf8(bytes).unwrap());
                Ok(abi::encode(&at(path)))
            }
            other => panic!("{other:?}"),
        }
    }

    fn locked(&mut self, ask: LockAsk) -> Vec<u8> {
        match ask {
            LockAsk::Take { name } if self.locks.contains(&name) => abi::encode(&Lock::Busy),
            LockAsk::Take { name } => {
                self.locks.push(name);
                abi::encode(&Lock::Taken)
            }
            LockAsk::Release { name } => {
                self.locks.retain(|held| *held != name);
                abi::encode(&())
            }
        }
    }

    fn answered(&mut self, asked: &Called) -> Result<Vec<u8>, program::Error> {
        self.asked_in_turn.push(asked.target.to_string());
        let answer = match asked.target.as_str() {
            halo::WORKDIR => self.filed(abi::decode(&asked.payload).unwrap())?,
            halo::LOCK => self.locked(abi::decode(&asked.payload).unwrap()),
            halo::PROCESS_TAKES => abi::encode(&self.takes),
            halo::PLACEMENT => abi::encode(&placement()),
            halo::PROCESS => self.processed(abi::decode(&asked.payload).unwrap()),
            halo::SUBMIT => {
                let (_, op): (String, Vec<u8>) = abi::decode(&asked.payload).unwrap();
                self.said.push(abi::decode(&op).unwrap());
                Vec::new()
            }
            halo::QUERY => {
                let ask: QueryAsk = abi::decode(&asked.payload).unwrap();
                if ask.program == programs_contract::PROGRAM {
                    return Ok(abi::encode(&in_the_blobs_role()));
                }
                if ask.program == abi::role::HALO {
                    let asked: halo_contract::Query = abi::decode(&ask.query).unwrap();
                    let whose = halo_contract::Query::Takes {
                        id: placement().id,
                        labels: vec!["host=a".into()],
                        caller: Some(AGENT),
                    };
                    assert_eq!(asked, whose);
                    let takes = halo_contract::Reply::Takes(self.its_slot_takes);
                    return Ok(abi::encode(&takes));
                }
                self.read.push(ask);
                abi::encode(&contract::CarriedAnswer::Answered("7".into()))
            }
            halo::BLOBS_PUT => {
                let ask: BlobsAsk = abi::decode(&asked.payload).unwrap();
                let blobs = ask.blobs.iter().map(|(kind, body)| chunk_id(kind, body));
                let put = BlobsPut {
                    bundle: Some(BUNDLE),
                    blobs: blobs.collect(),
                };
                self.put.extend(ask.blobs);
                abi::encode(&put)
            }
            halo::LAND => {
                let (to, op): (String, Vec<u8>) = abi::decode(&asked.payload).unwrap();
                if to == BLOBS {
                    if self.lets_go == LetsGo::Never {
                        return Err(program::unauthorized("the node lets nothing go"));
                    }
                    self.let_go.push(abi::decode(&op).unwrap());
                    return Ok(abi::encode(&Released {
                        released: 1,
                        next: None,
                    }));
                }
                let op: Op = abi::decode(&op).unwrap();
                let waits = matches!(&op, Op::Act { program, .. } if program == ANSWERS_LATER);
                self.said.push(op);
                match (waits, self.refuses) {
                    (true, _) => Vec::new(),
                    (false, Some(why)) => {
                        abi::encode(&contract::CarriedAnswer::Refused(why.into()))
                    }
                    (false, None) => abi::encode(&contract::CarriedAnswer::Answered("7".into())),
                }
            }
            other => panic!("workspace asked {other}"),
        };
        Ok(answer)
    }

    fn is_handed(&mut self, id: u64) {
        self.is_handed_each(&[id]);
    }

    fn is_handed_each(&mut self, ids: &[u64]) {
        self.hears(&handing(ids));
    }

    fn loads_holding(&mut self, id: u64) {
        self.loads(&[id]);
    }

    fn loads(&mut self, ids: &[u64]) {
        let entry = |id: &u64| (ASSIGNED.key(&(NODE.to_vec(), *id)), Vec::new());
        self.hears(&Event::Seeded {
            id: halo_queue::FOLLOWED,
            since: 11,
            height: 12,
            entries: ids.iter().map(entry).collect(),
            after: halo::Seeding::Load,
        });
    }

    fn hears(&mut self, event: &Event) {
        self.runs(event).unwrap();
    }

    fn runs(&mut self, event: &Event) -> Result<(), program::Error> {
        let host = MockHost::default();
        let open =
            (self.calls.iter()).map(|call| (CALLS.key(&call.id), abi::encode(&(call, 1u64))));
        let held: Vec<_> = open.chain(self.kept.clone()).collect();
        let rows = Box::new(move |_, asked: &[u8]| {
            let asked: abi::Scan = abi::decode(asked).unwrap();
            let rows = (held.iter().filter(|(key, _)| *key == asked.lo))
                .map(|(key, value)| halo::Row {
                    key: key.clone(),
                    value: value.clone(),
                })
                .collect();
            Ok(abi::encode(&halo::Rows { rows, next: None }))
        });
        host.borrow_mut()
            .siblings
            .insert(contract::PROGRAM.into(), rows);
        let env = || MockHost::env(contract::PROGRAM);
        let mut step = start::<WorkspaceHalo>(host.exec(env()), &abi::encode(event));
        let mut calls = Vec::new();
        loop {
            let parked = match step {
                Step::Done(done) => return done,
                Step::Parked(parked) => parked,
            };
            calls.extend(host.take_calls());
            let Some(next) = calls.iter().position(|asked| !self.waits_for(asked)) else {
                return Ok(());
            };
            let asked = calls.remove(next);
            let answer = self.answered(&asked);
            step = resume(parked, env(), asked.ticket, answer);
        }
    }
}

#[test]
fn a_background_commands_stream_says_where_it_runs_first_and_its_end_once_it_ends() {
    let build = Tool::Bash {
        command: "make".into(),
        background: true,
    };
    let streamed = Delivery::Events {
        deliver: Vec::new(),
    };
    let mut computer = Computer {
        calls: vec![call(4, 11, build, streamed)],
        ..Computer::default()
    };
    computer.is_handed(4);
    let node = abi::hex(&NODE);
    let [
        Op::Events(first),
        Op::Events(last),
        Op::End {
            id: 4, events: 2, ..
        },
    ] = &computer.said[..]
    else {
        panic!("{:?}", computer.said);
    };
    let started = json!({
        "line": format!("command 4 runs on node {node}"),
        "started": { "id": 4, "node": node, "pid": 77, "log": "/w/9.log" },
    });
    assert_eq!(told(&first[0]), (stream::NOTE.to_owned(), started));
    let ended = json!({
        "id": 4, "node": node, "log": "/w/9.log", "exit_code": 0, "stdout": "", "stderr": "",
    });
    assert_eq!(told(&last[0]), (stream::ENDED.to_owned(), ended));
}

fn told(event: &contract::Event) -> (String, serde_json::Value) {
    let (word, data) = stream::read(&event.data);
    (word, serde_json::from_str(&data).unwrap())
}

fn querying(reads: Option<&[u8]>, begins: fn(&mut Computer, u64)) -> Computer {
    let bash = Tool::Bash {
        command: "ducktape query files '\"head\"'".into(),
        background: false,
    };
    let asked = json!({ "query": { "program": "files", "query": "head" } });
    let row = |key: Vec<u8>, prefix: &[u8]| (key, abi::encode(&prefix.to_vec()));
    let mut kept = vec![row(workspace::CARRIES.key(&4u64), b"carry")];
    kept.extend(reads.map(|reads| row(workspace::READS.key(&4u64), reads)));
    let mut computer = Computer {
        calls: vec![call(4, 11, bash, Delivery::Whole)],
        kept,
        asks: vec![("ab".into(), asked)],
        ..Computer::default()
    };
    begins(&mut computer, 4);
    let answered = computer.asked.iter().find_map(|asked| match asked {
        ProcessAsk::AnswerIn { ask, answer, .. } => Some((ask.as_str(), answer.as_slice())),
        _ => None,
    });
    assert_eq!(answered, Some(("ab", br#"{"answered":7}"#.as_slice())));
    computer
}

#[test]
fn a_commands_query_is_asked_of_its_calls_maker_under_the_reads_it_gave_and_sends_nothing() {
    let started = querying(Some(b"reads"), Computer::is_handed);
    let resumed = querying(Some(b"reads"), Computer::loads_holding);
    let read = contract::CarriedQuery {
        call: 4,
        program: "files".into(),
        query: "\"head\"".into(),
    };
    let to_maker = QueryAsk {
        program: "caller".into(),
        query: [b"reads".as_slice(), &abi::encode(&read)].concat(),
    };
    for computer in [started, resumed] {
        assert_eq!(computer.read, std::slice::from_ref(&to_maker));
        let sent = &computer.said[..];
        assert!(matches!(sent, [Op::Answer { id: 4, .. }]), "{sent:?}");
    }
}

#[test]
fn a_commands_query_goes_by_act_where_its_calls_maker_gave_no_reads() {
    let computer = querying(None, Computer::is_handed);
    assert_eq!(computer.read, []);
    let act = Op::Act {
        id: 4,
        program: "files".into(),
        request: contract::CarriedRequest::Query("\"head\"".into()),
        ask: "ab".into(),
    };
    let [first, Op::Answer { id: 4, .. }] = &computer.said[..] else {
        panic!("{:?}", computer.said);
    };
    assert_eq!(*first, act);
}

#[test]
fn an_op_that_lands_unanswered_is_told_to_its_command_as_under_way() {
    let bash = Tool::Bash {
        command: "ducktape call egress '\"ask\"'".into(),
        background: false,
    };
    let asked = json!({ "call": { "program": ANSWERS_LATER, "op": "ask" } });
    let mut computer = Computer {
        calls: vec![call(4, 11, bash, Delivery::Whole)],
        kept: vec![(
            workspace::CARRIES.key(&4u64),
            abi::encode(&b"carry".to_vec()),
        )],
        asks: vec![("ab".into(), asked)],
        ..Computer::default()
    };
    computer.is_handed(4);
    let answers = (computer.asked.drain(..)).filter_map(|asked| match asked {
        ProcessAsk::AnswerIn { answer, .. } => Some(answer),
        _ => None,
    });
    let [answer] = &answers.collect::<Vec<_>>()[..] else {
        panic!("one ask is answered once");
    };
    let said: serde_json::Value = serde_json::from_slice(answer).unwrap();
    let under_way = said["answered"]["under_way"].as_str();
    assert!(
        under_way.is_some_and(|said| said.contains("later block")),
        "{said}"
    );
}

fn statuses(said: &[Op]) -> Vec<(u64, u16)> {
    let status = |op: &Op| match op {
        Op::Answer {
            id,
            answer: Answer::Output(output),
        } => {
            let response: halo::http::Response = abi::decode(output).unwrap();
            (*id, response.status)
        }
        other => panic!("{other:?}"),
    };
    let mut statuses: Vec<_> = said.iter().map(status).collect();
    statuses.sort_unstable();
    statuses
}

fn edit(path: &str, old: &str, new: &str) -> Tool {
    Tool::Edit {
        path: path.into(),
        old: old.into(),
        new: new.into(),
        all: None,
    }
}

fn write(path: &str, content: &str) -> Tool {
    Tool::Write {
        path: path.into(),
        content: content.into(),
    }
}

#[test]
fn of_two_calls_changing_one_file_at_once_the_second_is_refused_and_lands_sent_again() {
    let one = || edit("notes.md", "one", "1");
    for (first, second, once, both) in [
        (one(), edit("notes.md", "two", "2"), "1 two", "1 2"),
        (one(), write("./notes.md", "whole"), "1 two", "whole"),
        (write("a/../notes.md", "one!"), one(), "one!", "1!"),
        (write("notes.md", "a"), write("notes.md", "b"), "a", "b"),
    ] {
        let mut computer = Computer {
            calls: vec![
                call(4, 11, first, Delivery::Whole),
                call(5, 11, second, Delivery::Whole),
            ],
            file: Some("one two".into()),
            ..Computer::default()
        };
        computer.is_handed_each(&[4, 5]);
        assert_eq!(statuses(&computer.said), [(4, 200), (5, 409)]);
        assert_eq!(computer.file.as_deref(), Some(once));
        computer.said.clear();
        computer.is_handed(5);
        assert_eq!(statuses(&computer.said), [(5, 200)]);
        assert_eq!(computer.file.as_deref(), Some(both));
    }
}

#[test]
fn a_file_that_is_not_there_is_written_with_no_lock() {
    let mut computer = Computer {
        calls: vec![call(4, 11, write("notes.md", "new"), Delivery::Whole)],
        ..Computer::default()
    };
    computer.is_handed(4);
    assert_eq!(statuses(&computer.said), [(4, 200)]);
    assert_eq!(computer.file.as_deref(), Some("new"));
}

#[test]
fn a_call_handed_as_a_load_takes_up_a_running_command_is_answered_without_waiting_for_it() {
    let bash = |command: &str| Tool::Bash {
        command: command.into(),
        background: false,
    };
    let mut computer = Computer {
        calls: vec![
            call(4, 9, bash("make"), Delivery::Whole),
            call(5, 12, bash("ls"), Delivery::Whole),
        ],
        runs_on: Some(HELD),
        ..Computer::default()
    };
    computer.loads(&[4, 5]);
    let held = |asked: &&ProcessAsk| matches!(asked, ProcessAsk::Held { .. });
    assert_eq!(computer.asked.iter().filter(held).count(), 1);
    let said = &computer.said[..];
    assert!(matches!(said, [Op::Answer { id: 5, .. }]), "{said:?}");
}

#[test]
fn stop_ends_the_command_of_the_call_it_names() {
    let running = Tool::Bash {
        command: "make".into(),
        background: true,
    };
    let mut computer = Computer {
        calls: vec![
            call(4, 9, running, Delivery::Whole),
            call(5, 11, Tool::Stop { id: 4 }, Delivery::Whole),
        ],
        ..Computer::default()
    };
    computer.is_handed(5);
    let [
        ProcessAsk::Held { name },
        ProcessAsk::StopIn { id: HELD, .. },
    ] = &computer.asked[..]
    else {
        panic!("{:?}", computer.asked);
    };
    assert_eq!(name, "4-9");
    let [
        Op::Answer {
            id: 5,
            answer: Answer::Output(output),
        },
    ] = &computer.said[..]
    else {
        panic!("{:?}", computer.said);
    };
    let response: halo::http::Response = abi::decode(output).unwrap();
    let said: serde_json::Value = serde_json::from_slice(&response.body).unwrap();
    assert_eq!(said["id"], json!(4));
    assert_eq!(said["stopped"], json!(true));
}

#[test]
fn a_call_its_slot_takes_no_more_is_refused_before_it_starts() {
    let command = Tool::Bash {
        command: "ls".into(),
        background: false,
    };
    let want = Want {
        labels: vec!["host=a".into()],
    };
    let handed = |its_slot_takes| {
        let mut computer = Computer {
            calls: vec![call(7, 11, command.clone(), Delivery::Whole)],
            kept: vec![(workspace::ROUTED.key(&7u64), abi::encode(&want))],
            its_slot_takes,
            ..Computer::default()
        };
        computer.is_handed(7);
        computer
    };
    let let_in = handed(true);
    assert!(!let_in.asked.is_empty(), "it starts");
    let shut_out = handed(false);
    assert!(shut_out.asked.is_empty(), "nothing of it starts");
    assert_eq!(statuses(&shut_out.said), [(7, 403)]);
}

fn placement() -> Placement {
    Placement {
        id: 4,
        node: vec![7; 32],
        program: contract::PROGRAM.to_owned(),
        code: BlobId::Sha256([1; 32]),
        grants: vec![Capability::Shell],
        folder: None,
        by: 1,
        since: 1,
    }
}

#[test]
fn a_placement_takes_no_heads_and_follows_the_queue_and_its_terms_to_claim() {
    assert_eq!(WorkspaceHalo::HEADS, Heads::None);
    let host = MockHost::placed();
    let no_program_hears = abi::encode(&Rows {
        rows: Vec::new(),
        next: None,
    });
    host.borrow_mut().siblings.insert(
        "halo".into(),
        Box::new(move |_, _| Ok(no_program_hears.clone())),
    );
    let env = || MockHost::env(contract::PROGRAM);
    let left = Event::Unfinished {
        since: 3,
        height: 5,
        why: "the node stopped".to_owned(),
    };
    let mut step = start::<WorkspaceHalo>(host.exec(env()), &abi::encode(&left));
    let mut follows: Vec<FollowAsk> = Vec::new();
    let mut submitted: Vec<(String, Vec<u8>)> = Vec::new();
    while let Step::Parked(parked) = step {
        let calls = host.take_calls();
        assert_eq!(calls.len(), 1);
        let answer = match calls[0].target.as_str() {
            PLACEMENT => abi::encode(&placement()),
            FOLLOW => {
                follows.push(abi::decode(&calls[0].payload).unwrap());
                Vec::new()
            }
            SUBMIT => {
                submitted.push(abi::decode(&calls[0].payload).unwrap());
                Vec::new()
            }
            other => panic!("a placement that opens its follows asks no {other}"),
        };
        step = resume(parked, env(), calls[0].ticket, Ok(answer));
    }
    assert!(matches!(step, Step::Done(Ok(()))));
    let queue = claims_followed(contract::PROGRAM);
    let terms = halo_queue::terms_followed("halo", 4);
    assert!(follows.contains(&queue));
    assert!(follows.contains(&terms));
    let stopping = runs::followed(contract::PROGRAM, &[7; 32]);
    assert!(follows.contains(&stopping));
    let ids: std::collections::BTreeSet<u32> = follows.iter().map(|follow| follow.id).collect();
    assert_eq!((follows.len(), ids.len()), (4, 4));
    let hear = abi::encode(&contract::Op::Hear);
    assert_eq!(submitted, [(contract::PROGRAM.to_owned(), hear)]);
    let changed = |id| Event::Changed {
        id,
        since: 5,
        height: 6,
        writes: Vec::new(),
    };
    assert!(claims_moved(&changed(queue.id)));
    assert!(claims_moved(&changed(terms.id)));
    assert!(!claims_moved(&changed(halo_queue::FOLLOWED)));
}

fn asking_beside(asks: &[(&str, serde_json::Value)]) -> Computer {
    let bash = Tool::Bash {
        command: "ducktape call files '\"sweep\"' & ducktape query files '\"head\"'".into(),
        background: false,
    };
    let prefix = |prefix: &str| abi::encode(&prefix.as_bytes().to_vec());
    Computer {
        calls: vec![call(4, 11, bash, Delivery::Whole)],
        kept: vec![
            (workspace::CARRIES.key(&4u64), prefix("carry")),
            (workspace::READS.key(&4u64), prefix("reads")),
        ],
        asks: (asks.iter())
            .map(|(ask, body)| ((*ask).to_owned(), body.clone()))
            .collect(),
        takes: (0..=28).collect(),
        ..Computer::default()
    }
}

#[test]
fn an_ask_made_while_an_op_lands_is_answered_without_waiting_for_it() {
    let op = json!({ "call": { "program": "files", "op": "sweep" } });
    let query = json!({ "query": { "program": "files", "query": "head" } });
    let mut computer = asking_beside(&[("aa", op), ("ab", query)]);
    computer.is_handed(4);
    let answers = computer.asked.iter().filter_map(|asked| match asked {
        ProcessAsk::AnswerIn { ask, .. } => Some(ask.as_str()),
        _ => None,
    });
    assert_eq!(answers.collect::<Vec<_>>(), ["ab", "aa"]);
    let said = &computer.said[..];
    let once = matches!(said, [Op::Act { .. }, Op::Answer { id: 4, .. }]);
    assert!(once, "{said:?}");
}

#[test]
fn a_command_that_ends_before_its_op_lands_is_answered_once_it_has() {
    let op = json!({ "call": { "program": "files", "op": "sweep" } });
    let mut computer = Computer {
        ends_unanswered: true,
        ..asking_beside(&[("aa", op)])
    };
    computer.is_handed(4);
    let said = &computer.said[..];
    let in_turn = matches!(said, [Op::Act { .. }, Op::Answer { id: 4, .. }]);
    assert!(in_turn, "{said:?}");
}

fn uploading(lets_go: LetsGo) -> Computer {
    Computer {
        lets_go,
        ..asking_beside(&[("aa", json!({ "blob_put": { "kind": "web" } }))])
    }
}

fn answers(computer: &Computer) -> Vec<serde_json::Value> {
    let answers = computer.asked.iter().filter_map(|asked| match asked {
        ProcessAsk::AnswerIn { answer, .. } => Some(serde_json::from_slice(answer).unwrap()),
        _ => None,
    });
    answers.collect()
}

fn nodes_own_let_go() -> [Blobs; 1] {
    [Blobs::Release {
        from: BUNDLE,
        to: BUNDLE + 1,
        kind: "web".into(),
    }]
}

#[test]
fn an_upload_answers_its_command_and_its_call_before_the_nodes_own_bundle_is_let_go() {
    let asked_beside: Vec<u8> = (0..=28).collect();
    for takes in [asked_beside, Vec::new()] {
        let mut computer = Computer {
            takes,
            ..uploading(LetsGo::OnceTheCallIsAnswered)
        };
        computer.is_handed(4);
        let id = json!({ "sha256": abi::hex(chunk_id("web", UPLOADED).digest()) });
        let said = json!({ "answered": {
            "blob": id["sha256"],
            "in_network_call": id,
            "entry": { "id": id, "kind": "web", "len": 9 },
            "size": 2,
            "bundle": 7,
        }});
        assert_eq!(answers(&computer), [said]);
        let sent = &computer.said[..];
        let once = matches!(sent, [Op::Act { .. }, Op::Answer { id: 4, .. }]);
        assert!(once, "{sent:?}");
        assert_eq!(computer.let_go, nodes_own_let_go());
    }
}

#[test]
fn a_command_that_goes_on_after_its_upload_holds_the_nodes_own_bundle_no_longer() {
    let mut computer = uploading(LetsGo::WhileTheCommandRuns);
    computer.is_handed(4);
    assert_eq!(computer.let_go, nodes_own_let_go());
    let sent = &computer.said[..];
    let once = matches!(sent, [Op::Act { .. }, Op::Answer { id: 4, .. }]);
    assert!(once, "{sent:?}");
}

#[test]
fn an_upload_whose_put_is_refused_says_so_and_leaves_no_bundle() {
    let mut computer = Computer {
        refuses: Some("no such kind"),
        ..uploading(LetsGo::AsAsked)
    };
    computer.is_handed(4);
    assert_eq!(answers(&computer), [json!({ "refused": "no such kind" })]);
    assert_eq!(computer.let_go, nodes_own_let_go());
}

#[test]
fn a_bundle_that_is_not_let_go_is_said_by_the_run_and_takes_nothing_from_the_upload() {
    let mut computer = uploading(LetsGo::Never);
    let ran = computer.runs(&handing(&[4]));
    assert!(ran.is_err_and(|error| error.message.contains("lets nothing go")));
    let said = &answers(&computer)[..];
    assert!(matches!(said, [said] if said["answered"]["size"] == 2));
    assert_eq!(statuses(&computer.said[1..]), [(4, 200)]);
}

fn gif(size: usize) -> String {
    let sides = "GIF89a \0\u{10}\0";
    format!("{sides}{}", "x".repeat(size - sides.len()))
}

fn reading_a_file_of(text: &str) -> Computer {
    let read = Tool::Read {
        path: "shot.gif".into(),
        offset: None,
        limit: None,
        pages: None,
    };
    Computer {
        calls: vec![call(4, 11, read, Delivery::Whole)],
        file: Some(text.to_owned()),
        ..Computer::default()
    }
}

#[test]
fn a_picture_a_call_reads_is_put_as_files_chunks_and_named_in_its_answer_and_let_go_after() {
    let chunk = usize::try_from(files_contract::CHUNK_SIZE).unwrap();
    let picture = gif(chunk + 3);
    let mut computer = reading_a_file_of(&picture);
    computer.is_handed(4);
    let (first, rest) = picture.as_bytes().split_at(chunk);
    let kind = files_contract::CHUNK;
    assert_eq!(
        computer.put,
        [
            (kind.to_owned(), first.to_vec()),
            (kind.to_owned(), rest.to_vec())
        ]
    );
    let [
        Op::Answer {
            id: 4,
            answer: Answer::Output(output),
        },
    ] = &computer.said[..]
    else {
        panic!("a picture is answered once: {:?}", computer.said);
    };
    let response: halo::http::Response = abi::decode(output).unwrap();
    let typed = ("content-type".to_owned(), PICTURE.to_owned());
    assert_eq!(response.headers, [typed]);
    let hex = |bytes| abi::hex(chunk_id(kind, bytes).digest());
    let said = Picture {
        media: "image/gif".to_owned(),
        size: picture.len() as u64,
        chunks: vec![hex(first), hex(rest)],
        width: Some(32),
        height: Some(16),
        plain: false,
    };
    assert_eq!(
        serde_json::from_slice::<Picture>(&response.body).unwrap(),
        said
    );
    let released = Blobs::Release {
        from: BUNDLE,
        to: BUNDLE + 1,
        kind: kind.to_owned(),
    };
    assert_eq!(computer.let_go, [released]);
    let asked = computer.asked_in_turn.iter().map(String::as_str);
    let once_put: Vec<&str> = asked
        .skip_while(|target| *target != halo::BLOBS_PUT)
        .collect();
    let answered_then_let_go = [halo::BLOBS_PUT, halo::LAND, halo::QUERY, halo::LAND];
    assert_eq!(once_put, answered_then_let_go);
}

#[test]
fn a_picture_asked_for_as_a_stream_is_refused_and_none_of_it_is_said() {
    let streamed = Delivery::Events {
        deliver: Vec::new(),
    };
    let mut computer = reading_a_file_of(&gif(64));
    computer.calls[0].delivery = streamed;
    computer.is_handed(4);
    assert!(computer.put.is_empty());
    let [Op::Events(events), Op::End { .. }] = &computer.said[..] else {
        panic!("a stream says one event and its end: {:?}", computer.said);
    };
    let (word, said) = told(&events[0]);
    assert_eq!(
        (word.as_str(), &said["status"]),
        (stream::REFUSED, &json!(400))
    );
    let why = said["error"].as_str().unwrap();
    assert!(why.contains("answered whole"), "{why}");
}

#[test]
fn a_text_a_call_reads_stands_in_its_answer_and_puts_no_blob() {
    let mut computer = reading_a_file_of("one\ntwo\n");
    computer.is_handed(4);
    assert!(computer.put.is_empty());
    assert!(computer.let_go.is_empty());
    let [
        Op::Answer {
            answer: Answer::Output(output),
            ..
        },
    ] = &computer.said[..]
    else {
        panic!("a text is answered once: {:?}", computer.said);
    };
    let response: halo::http::Response = abi::decode(output).unwrap();
    assert_eq!(response.body, b"     1\tone\n     2\ttwo\n");
}

fn a_page_of(folder: &std::path::Path, after: Option<u64>, limit: u64) -> Walked {
    let entries = std::fs::read_dir(folder).unwrap();
    let mut paths: Vec<_> = entries.map(|entry| entry.unwrap().path()).collect();
    paths.sort();
    let after = after.unwrap_or(0);
    let left = &paths[usize::try_from(after).unwrap()..];
    let page = &left[..left.len().min(usize::try_from(limit).unwrap())];
    Walked {
        files: page
            .iter()
            .map(|path| Found {
                path: path.display().to_string(),
                modified_ms: 0,
            })
            .collect(),
        next: (page.len() < left.len()).then(|| after + page.len() as u64),
    }
}

fn searched(folder: tempfile::TempDir, pattern: &str) -> (String, usize) {
    let grep = Tool::Grep {
        pattern: pattern.into(),
        path: None,
        glob: None,
        ignore_case: None,
        output_mode: Some("content".into()),
        before: None,
        after: None,
        context: None,
        multiline: None,
    };
    let mut computer = Computer {
        calls: vec![call(4, 11, grep, Delivery::Whole)],
        folder: Some(folder),
        ..Computer::default()
    };
    computer.is_handed(4);
    let [
        Op::Answer {
            answer: Answer::Output(output),
            ..
        },
    ] = &computer.said[..]
    else {
        panic!("a search is answered once: {:?}", computer.said);
    };
    let response: halo::http::Response = abi::decode(output).unwrap();
    let starts_a_process =
        |target: &&String| [halo::WORKDIR, halo::PROCESS].contains(&target.as_str());
    let started = computer.asked_in_turn.iter().filter(starts_a_process);
    let said = String::from_utf8(response.body).unwrap();
    (said, started.count())
}

#[test]
fn a_search_of_a_thousand_files_starts_a_few_processes_and_says_every_match() {
    let folder = tempfile::tempdir().unwrap();
    let path = |number: usize| folder.path().join(format!("{number:0>200}"));
    for number in 0..1000 {
        std::fs::write(path(number), format!("line\nhit {number}\n")).unwrap();
    }
    let lines: String = [7, 500, 999]
        .map(|number| format!("{}:2:hit {number}\n", path(number).display()))
        .concat();
    let (said, started) = searched(folder, "^hit (7|500|999)$");
    assert_eq!(said, lines);
    assert!(started < 10, "{started} processes for 1000 files");
}

#[test]
fn a_search_reads_a_file_longer_than_a_command_prints_and_every_file_beside_it() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name);
    let long_line = format!("{}\n", "x".repeat(1 << 20));
    let long = long_line.repeat(1 + many::MOST_BYTES_PRINTED / long_line.len());
    for (name, text) in [
        ("a", "hit".to_owned()),
        ("b", String::new()),
        ("c it's \"two\"\nlines %s", "hit\n".to_owned()),
        ("d", format!("{long}hit\n")),
        ("e", "hit\nbinary\0\nhit\n".to_owned()),
        ("g", "hit\n".to_owned()),
    ] {
        std::fs::write(at(name), text).unwrap();
    }
    std::os::unix::fs::symlink(at("gone"), at("f")).unwrap();
    let long_lines = long.matches('\n').count();
    let hit = |name: &str, line: usize| format!("{}:{line}:hit\n", at(name).display());
    let lines = [
        hit("a", 1),
        hit("c it's \"two\"\nlines %s", 1),
        hit("d", long_lines + 1),
        hit("e", 1),
        hit("g", 1),
    ]
    .concat();
    let (said, _) = searched(folder, "^hit$");
    assert_eq!(said, lines);
}

#[test]
fn a_search_whose_command_ended_before_it_printed_every_file_is_refused() {
    let paths = ["/w/a".to_owned(), "/w/b".to_owned()];
    let refused = many::parted(4, &paths, b"\x004 /w/a\0one").unwrap_err();
    assert_eq!(refused.status, 500);
    assert!(refused.error.contains("/w/b"), "{}", refused.error);
}
