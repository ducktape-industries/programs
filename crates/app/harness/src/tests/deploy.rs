use super::forge_tools::{answered, head, refusal, seeded, turn, world};
use super::*;
use crate::schema::tests::{code_with, forge_code, module, packed};
use ::program::schema::interface;
use ::program::source::{SECTION, Source};

struct Validators;

impl ::program::Program for Validators {
    const NAME: &'static str = "valset";
    type Op = valset_contract::Op;
    type Query = valset_contract::Query;
    type Reply = valset_contract::Reply;
    const TABLES: &'static [::program::schema::Table] = &[];

    fn execute(_: &::program::ExecCtx, _: Self::Op) -> Result<(), ::program::Error> {
        Ok(())
    }

    fn query(_: &::program::QueryCtx, asked: Self::Query) -> Result<Self::Reply, ::program::Error> {
        match asked {
            valset_contract::Query::Limits => Ok(valset_contract::Reply::Limits {
                now: None,
                next: None,
            }),
            _ => Err(::program::invalid(
                "the validators fixture takes votes and sets no limits",
            )),
        }
    }
}

struct NoForge;

impl ::program::Program for NoForge {
    const NAME: &'static str = forge::PROGRAM;
    type Op = forge::Op;
    type Query = forge::Query;
    type Reply = forge::Reply;
    const TABLES: &'static [::program::schema::Table] = &[];

    fn execute(_: &::program::ExecCtx, _: Self::Op) -> Result<(), ::program::Error> {
        Err(::program::Error::new(code::UNKNOWN_PROGRAM, forge::PROGRAM))
    }

    fn query(_: &::program::QueryCtx, _: Self::Query) -> Result<Self::Reply, ::program::Error> {
        Err(::program::Error::new(code::UNKNOWN_PROGRAM, forge::PROGRAM))
    }
}

fn stamped(chain: &MockChain, repo: &str, commit: &str) -> BlobId {
    let source = abi::encode(&Source {
        repo: repo.into(),
        commit: commit.into(),
    });
    chain
        .put_blob(
            programs::CODE_KIND,
            module(&[(SECTION, &source), ("build", b"repacked")]),
        )
        .unwrap()
}

fn fixture() -> (World, u64, String, String, String, BlobId) {
    let mut world = world();
    world.chain.seat::<programs::Programs>(programs::PROGRAM);
    world.chain.seat::<Validators>("valset");
    let codes = [
        (programs::PROGRAM, packed::<programs::Programs>()),
        (chat::PROGRAM, packed::<chat::Chat>()),
        (files::PROGRAM, packed::<files::Files>()),
        (PROGRAM, packed::<Harness>()),
        (forge::PROGRAM, forge_code()),
        (egress::PROGRAM, packed::<Egress>()),
        ("worker", module(&[])),
        ("valset", code_with(&interface::<Validators>())),
    ];
    let roles = world.chain.env(PROGRAM).roles;
    let mut entries: Vec<programs::Entry> = codes
        .into_iter()
        .map(|(program, code)| programs::Entry {
            program: program.into(),
            code: world.chain.put_blob(programs::CODE_KIND, code).unwrap(),
            params: match program {
                files::PROGRAM => files_params(),
                chat::PROGRAM => chat_params(),
                _ => Vec::new(),
            },
        })
        .collect();
    let placed = (crate::tests::HALO_PLACED.iter()).map(|program| program.to_string());
    let unlisted = roles
        .iter()
        .map(|(_, program)| program.clone())
        .chain(placed);
    for program in unlisted {
        if !entries.iter().any(|entry| entry.program == program) {
            entries.push(programs::Entry {
                program,
                code: world
                    .chain
                    .put_blob(programs::CODE_KIND, module(&[]))
                    .unwrap(),
                params: Vec::new(),
            });
        }
    }
    world
        .chain
        .init(
            programs::PROGRAM,
            &programs::Genesis {
                programs: entries,
                blobs: Vec::new(),
                hooks: Vec::new(),
                roles,
                founder: None,
                params: Vec::new(),
            },
        )
        .unwrap();
    world
        .chain
        .submit(
            Origin::Program("valset".into()),
            programs::PROGRAM,
            &programs::Op::Own {
                program: "worker".into(),
                holder: programs::Holder::Account(world.agent),
            },
        )
        .unwrap();
    let thread = world.opened("deploy", "preserve source ancestry", Some(WINDOW));
    let live = seeded(&world, thread);
    let older = head(&world.chain, "notes", "main");
    turn(
        &world.chain,
        7,
        &[(
            "next",
            "forge_commit",
            json!({
                "repo":"notes", "branch":"dev", "files":[{"path":"next", "content":"next"}], "message":"next"
            }),
        )],
    );
    let next = answered(&world.chain, thread, "next")["commit"]
        .as_str()
        .unwrap()
        .to_owned();
    let previous = at(&world.chain, 8);
    let source = abi::encode(&Source {
        repo: "notes".into(),
        commit: live.clone(),
    });
    let code = world
        .chain
        .put_blob(programs::CODE_KIND, module(&[(SECTION, &source)]))
        .unwrap();
    world
        .chain
        .submit(
            Origin::Program("valset".into()),
            programs::PROGRAM,
            &programs::Op::ScheduleOverIn {
                blocks: 1,
                change: programs::Change::Set(programs::Entry {
                    program: "worker".into(),
                    code,
                    params: Vec::new(),
                }),
                expected: Some(previous),
            },
        )
        .unwrap();
    world.chain.at(10, 1_760_000_000_000);
    (world, thread, older, live, next, code)
}

fn set(candidate: BlobId, expected: BlobId) -> Value {
    json!({"program":"programs", "op":{"schedule_over":{
        "scheduled":{"height":1000,"change":{"set":{
            "program":"worker","code":{"sha256":abi::hex(candidate.digest())},"params":""
        }}}, "expected":{"sha256":abi::hex(expected.digest())}
    }}})
}

fn at(chain: &MockChain, height: u64) -> BlobId {
    let programs::Reply::Programs(entries) = chain
        .query(programs::PROGRAM, &programs::Query::At(height))
        .unwrap()
    else {
        panic!("At")
    };
    entries
        .into_iter()
        .find(|entry| entry.program == "worker")
        .unwrap()
        .code
}

#[test]
fn an_agent_set_refuses_an_ancestor_and_accepts_equal_or_descendant_sources() {
    for choice in ["older", "equal", "next"] {
        let (world, thread, older, live, next, expected) = fixture();
        let commit = match choice {
            "older" => older,
            "equal" => live,
            _ => next,
        };
        let candidate = stamped(&world.chain, "notes", &commit);
        turn(
            &world.chain,
            11,
            &[("set", "network_call", set(candidate, expected))],
        );
        if choice == "older" {
            assert!(refusal(&world.chain, thread, "set").starts_with(code::WRONG_STATE));
            assert_eq!(at(&world.chain, 1000), expected);
        } else {
            answered(&world.chain, thread, "set");
            assert_eq!(at(&world.chain, 1000), candidate);
        }
    }
}

#[test]
fn a_divergent_or_unresolvable_candidate_never_reaches_scheduled_state() {
    for (choice, told) in [
        ("divergent", "into its branch, build that and send it"),
        ("divergent copy", "into its branch, build that and send it"),
        ("missing", "to a repository here, then send this again"),
        ("missing copy", "to a repository here, then send this again"),
        ("unstamped", "pack it from a committed checkout"),
        ("broken", code::WRONG_STATE),
    ] {
        let (world, thread, _, _, _, expected) = fixture();
        turn(
            &world.chain,
            11,
            &[(
                "branch",
                "forge_commit",
                json!({
                    "repo":"notes", "branch":"other", "from":"main",
                    "files":[{"path":"other", "content":"other"}], "message":"other"
                }),
            )],
        );
        let other = answered(&world.chain, thread, "branch")["commit"]
            .as_str()
            .unwrap()
            .to_owned();
        let candidate = match choice {
            "missing" => stamped(&world.chain, "notes", &"f".repeat(40)),
            "missing copy" => stamped(&world.chain, "elsewhere", &"f".repeat(40)),
            "divergent copy" => stamped(&world.chain, "elsewhere", &other),
            "unstamped" => world
                .chain
                .put_blob(programs::CODE_KIND, module(&[]))
                .unwrap(),
            "broken" => world
                .chain
                .put_blob(programs::CODE_KIND, module(&[(SECTION, b"broken")]))
                .unwrap(),
            _ => stamped(&world.chain, "notes", &other),
        };
        turn(
            &world.chain,
            13,
            &[("set", "network_call", set(candidate, expected))],
        );
        let refused = refusal(&world.chain, thread, "set");
        assert!(refused.contains(told), "{choice}: {refused}");
        assert_eq!(at(&world.chain, 1000), expected);
    }
}

#[test]
fn a_copy_of_a_repository_under_a_name_of_its_own_continues_the_live_code() {
    let (world, thread, _, _, next, expected) = fixture();
    let candidate = stamped(&world.chain, "elsewhere", &next);
    turn(
        &world.chain,
        11,
        &[("set", "network_call", set(candidate, expected))],
    );
    answered(&world.chain, thread, "set");
    assert_eq!(at(&world.chain, 1000), candidate);
}

fn relative(input: Value) -> Value {
    let op = &input["op"]["schedule_over"];
    json!({"program":"programs", "op":{"schedule_over_in":{
        "blocks":programs::NOTICE,"change":op["scheduled"]["change"],"expected":op["expected"]
    }}})
}

#[test]
fn relative_sets_use_the_same_lineage_check() {
    let (world, thread, older, _, next, expected) = fixture();
    let old = stamped(&world.chain, "notes", &older);
    turn(
        &world.chain,
        11,
        &[("old", "network_call", relative(set(old, expected)))],
    );
    assert!(refusal(&world.chain, thread, "old").starts_with(code::WRONG_STATE));
    assert_eq!(at(&world.chain, 1000), expected);
    let new = stamped(&world.chain, "notes", &next);
    turn(
        &world.chain,
        13,
        &[("new", "network_call", relative(set(new, expected)))],
    );
    answered(&world.chain, thread, "new");
    assert_eq!(at(&world.chain, 1000), new);
}

#[test]
fn booked_sets_recheck_live_sources_when_they_execute() {
    let (world, thread, _, _, next, expected) = fixture();
    let candidate = stamped(&world.chain, "notes", &next);
    let mut input = set(candidate, expected);
    input["height"] = json!(20);
    turn(&world.chain, 11, &[("book", "schedule_run", input)]);
    let entry = answered(&world.chain, thread, "book")["entry"]
        .as_u64()
        .unwrap();
    turn(
        &world.chain,
        13,
        &[(
            "other",
            "forge_commit",
            json!({
                "repo":"notes", "branch":"other", "from":"main",
                "files":[{"path":"other", "content":"other"}], "message":"other"
            }),
        )],
    );
    let other = answered(&world.chain, thread, "other")["commit"]
        .as_str()
        .unwrap()
        .to_owned();
    let moved = stamped(&world.chain, "notes", &other);
    world
        .chain
        .submit(
            Origin::Program("valset".into()),
            programs::PROGRAM,
            &programs::Op::ScheduleOverIn {
                blocks: 1,
                change: programs::Change::Set(programs::Entry {
                    program: "worker".into(),
                    code: moved,
                    params: Vec::new(),
                }),
                expected: Some(expected),
            },
        )
        .unwrap();
    world.chain.at(21, 0);
    let Reply::Booking(Some(booked)) = world
        .chain
        .query(PROGRAM, &Query::Booking { entry })
        .unwrap()
    else {
        panic!("booking")
    };
    let ran = booked.ran.unwrap();
    assert!(ran.failed);
    assert!(ran.text.contains("does not descend"));
    assert_eq!(at(&world.chain, 1000), moved);
}

#[test]
fn lineage_validation_preserves_the_programs_expected_code_contract() {
    let (world, thread, older, _, next, expected) = fixture();
    let stale = stamped(&world.chain, "notes", &older);
    let candidate = stamped(&world.chain, "notes", &next);
    turn(
        &world.chain,
        11,
        &[("set", "network_call", set(candidate, stale))],
    );
    assert!(refusal(&world.chain, thread, "set").starts_with(code::WRONG_STATE));
    assert_eq!(at(&world.chain, 1000), expected);
}

fn unstamped_live(world: &World, expected: BlobId) -> BlobId {
    let unstamped = world
        .chain
        .put_blob(programs::CODE_KIND, module(&[]))
        .unwrap();
    live(world, expected, unstamped)
}

fn live(world: &World, expected: BlobId, code: BlobId) -> BlobId {
    world
        .chain
        .submit(
            Origin::Program("valset".into()),
            programs::PROGRAM,
            &programs::Op::ScheduleOverIn {
                blocks: 1,
                change: programs::Change::Set(programs::Entry {
                    program: "worker".into(),
                    code,
                    params: Vec::new(),
                }),
                expected: Some(expected),
            },
        )
        .unwrap();
    code
}

#[test]
fn a_live_commit_this_forge_does_not_hold_is_left_to_the_vote_whatever_is_named_like_it() {
    for (live_repo, candidate_repo) in [
        ("unheld", "unheld"),
        ("unheld", "elsewhere"),
        ("unheld", "notes"),
        ("notes", "notes"),
        ("notes", "elsewhere"),
    ] {
        let (world, thread, _, _, next, expected) = fixture();
        let unheld = stamped(&world.chain, live_repo, &"a".repeat(40));
        let unheld = live(&world, expected, unheld);
        let candidate = stamped(&world.chain, candidate_repo, &next);
        turn(
            &world.chain,
            11,
            &[("set", "network_call", set(candidate, unheld))],
        );
        answered(&world.chain, thread, "set");
        assert_eq!(at(&world.chain, 1000), candidate);
    }
}

#[test]
fn a_network_that_runs_no_forge_leaves_the_lineage_to_the_vote() {
    let (mut world, thread, _, _, next, expected) = fixture();
    world.chain.seat::<NoForge>(forge::PROGRAM);
    let candidate = stamped(&world.chain, "elsewhere", &next);
    turn(
        &world.chain,
        11,
        &[("set", "network_call", set(candidate, expected))],
    );
    answered(&world.chain, thread, "set");
    assert_eq!(at(&world.chain, 1000), candidate);
}

#[test]
fn unstamped_live_code_refuses_an_unstamped_replacement_but_not_the_unchanged_code() {
    let (world, thread, _, _, _, expected) = fixture();
    let unstamped = unstamped_live(&world, expected);
    let rebuilt = world
        .chain
        .put_blob(programs::CODE_KIND, module(&[("build", b"rebuilt")]))
        .unwrap();
    turn(
        &world.chain,
        11,
        &[("set", "network_call", set(rebuilt, unstamped))],
    );
    let refused = refusal(&world.chain, thread, "set");
    assert!(refused.starts_with(code::WRONG_STATE), "{refused}");
    assert!(
        refused.contains("candidate has no source commit"),
        "{refused}"
    );
    assert_eq!(at(&world.chain, 1000), unstamped);
    turn(
        &world.chain,
        13,
        &[("same", "network_call", set(unstamped, unstamped))],
    );
    answered(&world.chain, thread, "same");
    assert_eq!(at(&world.chain, 1000), unstamped);
}

#[test]
fn unstamped_live_code_takes_a_stamped_candidate_as_its_first_stamp() {
    let (world, thread, _, _, next, expected) = fixture();
    let unstamped = unstamped_live(&world, expected);
    let candidate = stamped(&world.chain, "notes", &next);
    turn(
        &world.chain,
        11,
        &[("set", "network_call", set(candidate, unstamped))],
    );
    answered(&world.chain, thread, "set");
    assert_eq!(at(&world.chain, 1000), candidate);
}

#[test]
fn a_set_with_no_live_code_has_no_ancestry_to_preserve() {
    let (world, thread, _, _, _, expected) = fixture();
    world
        .chain
        .submit(
            Origin::Program("valset".into()),
            programs::PROGRAM,
            &programs::Op::ScheduleOverIn {
                blocks: 1,
                change: programs::Change::Remove("worker".into()),
                expected: Some(expected),
            },
        )
        .unwrap();
    let candidate = world
        .chain
        .put_blob(programs::CODE_KIND, module(&[]))
        .unwrap();
    let mut input = set(candidate, expected);
    input["op"]["schedule_over"]["expected"] = Value::Null;
    turn(&world.chain, 11, &[("set", "network_call", input)]);
    answered(&world.chain, thread, "set");
    assert_eq!(at(&world.chain, 1000), candidate);
}

fn rolled_back(mut input: Value) -> Value {
    input["rollback"] = json!(true);
    input
}

fn branched(world: &World, thread: u64) -> String {
    turn(
        &world.chain,
        11,
        &[(
            "branch",
            "forge_commit",
            json!({
                "repo":"notes", "branch":"other", "from":"main",
                "files":[{"path":"other", "content":"other"}], "message":"other"
            }),
        )],
    );
    answered(&world.chain, thread, "branch")["commit"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[test]
fn an_explicit_rollback_passes_an_ancestor_but_never_a_divergent_candidate() {
    for choice in ["older", "divergent"] {
        let (world, thread, older, _, _, expected) = fixture();
        let commit = match choice {
            "older" => older,
            _ => branched(&world, thread),
        };
        let candidate = stamped(&world.chain, "notes", &commit);
        turn(
            &world.chain,
            13,
            &[("set", "network_call", rolled_back(set(candidate, expected)))],
        );
        if choice == "older" {
            answered(&world.chain, thread, "set");
            assert_eq!(at(&world.chain, 1000), candidate);
        } else {
            let refused = refusal(&world.chain, thread, "set");
            assert!(refused.contains("no ancestor of live Sources"), "{refused}");
            assert_eq!(at(&world.chain, 1000), expected);
        }
    }
}

fn since(vote: &Value) -> Value {
    let motion = vote["op"]["vote"].clone();
    json!({ "program": "valset", "op": { "vote_since": { "motion": motion, "since": 1 } } })
}

fn vote(candidate: BlobId, expected: BlobId) -> Value {
    let op = programs::Op::ScheduleOver {
        scheduled: programs::Scheduled {
            height: 1000,
            change: programs::Change::Set(programs::Entry {
                program: "worker".into(),
                code: candidate,
                params: Vec::new(),
            }),
        },
        expected: Some(expected),
    };
    json!({"program":"valset", "op":{"vote":{"role":{
        "role":"programs", "op":abi::hex(&abi::encode(&op))
    }}}})
}

#[test]
fn a_validators_vote_on_a_programs_set_is_checked_like_a_direct_set() {
    for choice in ["older", "next", "rollback", "divergent rollback"] {
        let (world, thread, older, _, next, expected) = fixture();
        let (commit, rollback) = match choice {
            "older" => (older, false),
            "next" => (next, false),
            "rollback" => (older, true),
            _ => (branched(&world, thread), true),
        };
        let candidate = stamped(&world.chain, "notes", &commit);
        let voted = vote(candidate, expected);
        let voted_since = since(&voted);
        let input = match rollback {
            true => rolled_back(voted),
            false => voted,
        };
        turn(&world.chain, 13, &[("vote", "network_call", input)]);
        match choice {
            "older" => {
                let refused = refusal(&world.chain, thread, "vote");
                assert!(
                    refused.contains("does not descend from live Sources"),
                    "{refused}"
                );
                turn(&world.chain, 15, &[("since", "network_call", voted_since)]);
                let refused = refusal(&world.chain, thread, "since");
                assert!(
                    refused.contains("does not descend from live Sources"),
                    "{refused}"
                );
            }
            "divergent rollback" => {
                let refused = refusal(&world.chain, thread, "vote");
                assert!(refused.contains("no ancestor of live Sources"), "{refused}");
            }
            _ => {
                answered(&world.chain, thread, "vote");
            }
        }
    }
}

#[test]
fn a_vote_on_anything_but_a_programs_set_is_not_read_as_one() {
    let (world, thread, _, _, _, _) = fixture();
    turn(
        &world.chain,
        11,
        &[(
            "door",
            "network_call",
            json!({"program":"valset", "op":{"vote":{"door":{"open":true}}}}),
        )],
    );
    answered(&world.chain, thread, "door");
}

#[test]
fn a_voted_publish_is_held_to_live_sources_like_a_set() {
    for choice in ["older", "next"] {
        let (world, thread, older, _, next, expected) = fixture();
        let commit = match choice {
            "older" => older,
            _ => next,
        };
        let candidate = stamped(&world.chain, "notes", &commit);
        let op = programs::Op::ScheduleOverIn {
            blocks: programs::NOTICE,
            change: programs::Change::Publish {
                entry: programs::Entry {
                    program: "worker".into(),
                    code: candidate,
                    params: Vec::new(),
                },
                roles: Vec::new(),
            },
            expected: Some(expected),
        };
        let input = json!({"program":"valset", "op":{"vote":{"role":{
            "role":"programs", "op":abi::hex(&abi::encode(&op))
        }}}});
        turn(&world.chain, 13, &[("publish", "network_call", input)]);
        if choice == "older" {
            let refused = refusal(&world.chain, thread, "publish");
            assert!(
                refused.contains("does not descend from live Sources"),
                "{refused}"
            );
        } else {
            answered(&world.chain, thread, "publish");
        }
    }
}

#[test]
fn each_change_of_a_vote_for_several_is_held_to_live_sources() {
    let (world, thread, older, _, _, expected) = fixture();
    let change = programs::Change::Set(programs::Entry {
        program: "worker".into(),
        code: stamped(&world.chain, "notes", &older),
        params: Vec::new(),
    });
    let several = programs::Op::ScheduleTogether {
        blocks: programs::NOTICE,
        changes: vec![programs::Step {
            change,
            expected: Some(expected),
            after: Vec::new(),
        }],
    };
    let part = json!({"role":{
        "role":"programs", "op":abi::hex(&abi::encode(&several)), "with":[]
    }});
    let input = json!({"program":"valset", "op":{"vote":{"together":[part]}}});
    turn(&world.chain, 13, &[("several", "network_call", input)]);
    let refused = refusal(&world.chain, thread, "several");
    assert!(
        refused.contains("does not descend from live Sources"),
        "{refused}"
    );
}
