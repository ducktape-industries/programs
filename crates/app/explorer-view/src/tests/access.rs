//! What a reader changes on the Programs page: by its account, on a program
//! that is its to change, the op goes to the programs role; by its voices, a
//! motion goes to valset; with neither, nothing is pressable. The ops are read as the host receives them:
//! `requests::<Submit<P>>` answers only an `op.submit` addressed to `P`,
//! decoded from the bytes the view sent.
use super::*;
use crate::acting::{self, Edit, Form, Path};
use programs::{Change, Pending};
use valset::{Motion, Voted};
use view::methods::Submit;

pub(super) fn waiting() -> Vec<Pending> {
    vec![
        Pending {
            height: 120,
            change: Change::Remove("forge".into()),
            by: None,
        },
        Pending {
            height: 700,
            change: Change::Set(entry("chat", 0x77)),
            by: Some(3),
        },
    ]
}

const CODE: [u8; 32] = [0x7e; 32];

pub(super) fn reader(
    account: Option<u64>,
    signer: [u8; 32],
    votes: bool,
    scheduled: Vec<Pending>,
) -> TestAppContext {
    reader_on(account, signer, votes, scheduled, Vec::new(), 1000)
}

fn reader_on(
    account: Option<u64>,
    signer: [u8; 32],
    votes: bool,
    scheduled: Vec<Pending>,
    hooks: Vec<String>,
    block_ms: u64,
) -> TestAppContext {
    seated(account, signer, votes, scheduled, hooks, block_ms).0
}

pub(super) fn session_of(account: Option<u64>, signer: [u8; 32]) -> Session {
    Session {
        connected: true,
        chain_id: "test#1".into(),
        signer: abi::hex(&signer),
        account,
        endpoint: String::new(),
        ..Default::default()
    }
}

pub(super) fn seated(
    account: Option<u64>,
    signer: [u8; 32],
    votes: bool,
    scheduled: Vec<Pending>,
    hooks: Vec<String>,
    block_ms: u64,
) -> (TestAppContext, view::testing::StreamSender<HostSession>) {
    let mut cx = TestAppContext::new();
    let tip = Rc::new(RefCell::new(12));
    node(&mut cx, tip.clone());
    cx.host().handle::<ChainStatus>(move |()| {
        Ok(NodeStatus {
            block_time_ms: block_ms,
            ..status(12)
        })
    });
    programs_hooking(
        &cx,
        vec![entry("chat", 0xab), entry("identity", 0xcd)],
        vec![programs::View {
            name: "explorer".into(),
            view: BlobId::Sha256([0xef; 32]),
        }],
        scheduled,
        hooks,
        None,
    );
    cx.host().handle::<Query<Valset>>(move |query| {
        Ok(match query {
            valset::Query::Voices { .. } => valset::Reply::Voices(if votes {
                vec![VALIDATOR.to_vec()]
            } else {
                Vec::new()
            }),
            _ => valset::Reply::Validators(vec![VALIDATOR.to_vec()]),
        })
    });
    cx.host()
        .handle::<Submit<Programs>>(|_| Ok(view::testing::applied(Vec::new())));
    cx.host().handle::<Submit<Valset>>(|_| {
        Ok(view::testing::applied(abi::encode(&Voted::Counted {
            votes: 1,
            needed: 2,
        })))
    });
    cx.host().handle::<ChainTx>(move |ask| {
        if ask.tx != TxRef::Hash([0; 32]) {
            return Ok(located(&chain(*tip.borrow()), ask));
        }
        let mut vote = receipt(valset::PROGRAM, None, vec![]);
        vote.outcome = Outcome::Applied {
            output: abi::encode(&Voted::Counted {
                votes: 1,
                needed: 2,
            }),
        };
        Ok(Some(Located {
            tx: Tx {
                target: valset::PROGRAM.into(),
                receipt: Some(vote),
                ..Tx::default()
            },
            ..Located::default()
        }))
    });
    let session = cx.host().stream::<HostSession>();
    cx.open::<Explorer>();
    session.send(session_of(account, signer));
    cx.run_until_parked();
    cx.simulate_click("explorer-tab-programs");
    cx.run_until_parked();
    (cx, session)
}

pub(super) fn ada() -> TestAppContext {
    reader(Some(3), ADA, false, waiting())
}

fn upgrade(height: u64) -> programs::Op {
    programs::Op::ScheduleOver {
        scheduled: programs::Scheduled {
            height,
            change: Change::Set(programs::Entry {
                code: BlobId::Sha256(CODE),
                ..entry("chat", 0xab)
            }),
        },
        expected: Some(entry("chat", 0xab).code),
    }
}

#[test]
fn an_accounts_upgrade_goes_to_the_programs_as_it_was_typed() {
    let mut cx = ada();
    cx.simulate_click("explorer-upgrade-chat");
    cx.run_until_parked();
    assert!(
        cx.find("explorer-programs-list").is_some(),
        "the press opened no transactions"
    );
    assert!(cx.has_text("Upgrade chat"), "{:?}", cx.texts());
    assert!(cx.has_text("Close"), "the form closes; Cancel is a row's");
    assert!(cx.has_text("Params kept: 3 bytes, as chat runs now."));
    let earliest = 12 + 1 + programs::NOTICE;
    for said in [
        "Code id",
        "At block",
        &format!("Block {earliest} or later."),
        "The validators get 60 blocks to look, and can cancel it until it lands.",
    ] {
        assert!(cx.has_text(said), "{said}: {:?}", cx.texts());
    }
    assert!(
        cx.find("explorer-form-sheet").is_some(),
        "over the page it was pressed on"
    );
    cx.simulate_input("explorer-form-code", &format!("sha256:{}", abi::hex(&CODE)));
    cx.simulate_click("explorer-form-submit");
    cx.run_until_parked();
    let sent = cx.host().requests::<Submit<Programs>>();
    let height = 12 + programs::NOTICE + 30;
    assert_eq!(sent, [upgrade(height)]);
    assert_eq!(abi::encode(&sent[0]), abi::encode(&upgrade(height)));
    assert!(cx.host().requests::<Submit<Valset>>().is_empty());
    assert!(cx.find("explorer-form").is_none(), "the form closes");
    assert!(cx.has_text("Sent to the programs role: Schedule · chat."));
}

#[test]
fn whoever_holds_a_name_changes_its_program_and_a_voter_proposes_the_rest() {
    let cx = reader(Some(6), STRANGER, false, waiting());
    for press in [
        "explorer-upgrade-chat",
        "explorer-remove-chat",
        "explorer-upgrade-explorer",
        "explorer-cancel-1",
    ] {
        assert!(
            cx.find(press).is_none(),
            "{press} is Ada's, not account 6's"
        );
    }
    let cx = ada();
    assert!(cx.find("explorer-upgrade-chat").is_some());
    assert!(cx.find("explorer-remove-chat").is_some());
    assert!(cx.find("explorer-upgrade-identity").is_none());
    let mut cx = reader(Some(3), ADA, true, waiting());
    assert!(cx.has_text("Upgrade") && cx.has_text("Remove"));
    assert!(cx.find("explorer-upgrade-identity").is_some());
    assert!(cx.find("explorer-remove-identity").is_none());
    cx.simulate_click("explorer-upgrade-identity");
    cx.run_until_parked();
    assert!(
        cx.has_text("Propose upgrade · identity"),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn a_team_that_holds_a_name_is_named_and_each_of_its_members_changes_it() {
    let cx = reader(Some(5), STRANGER, false, waiting());
    assert!(cx.has_text("Builders"), "{:?}", cx.texts());
    assert!(cx.find("explorer-upgrade-explorer").is_some());
    assert!(
        cx.find("explorer-upgrade-chat").is_none(),
        "chat is Ada's alone"
    );
}

#[test]
fn what_programs_leaves_to_the_vote_is_not_offered_to_its_holder() {
    let mut cx = TestAppContext::new();
    node(&mut cx, Rc::new(RefCell::new(12)));
    let running = ["chat", "crosspond", "release"].map(|name| entry(name, 0xab));
    let its_own = Pending {
        height: 700,
        change: Change::Set(entry("release", 0x88)),
        by: Some(RELEASE),
    };
    programs_with(&cx, running.into(), Vec::new(), vec![its_own]);
    let session = cx.host().stream::<HostSession>();
    cx.open::<Explorer>();
    session.send(session_of(Some(3), ADA));
    cx.run_until_parked();
    cx.simulate_click("explorer-tab-programs");
    cx.run_until_parked();
    assert!(
        cx.find("explorer-upgrade-chat").is_some(),
        "{:?}",
        cx.texts()
    );
    for (name, why) in [
        ("crosspond", "it sends as other accounts"),
        ("release", "it may put new code under every name"),
    ] {
        for press in ["upgrade", "remove"] {
            let press = format!("explorer-{press}-{name}");
            assert!(cx.find(&press).is_none(), "{press}: {why}");
        }
    }
    assert!(
        cx.find("explorer-cancel-0").is_some(),
        "the change release made waits, and its holder takes it back"
    );
}

#[test]
fn a_reader_with_voices_and_no_account_proposes_the_same_change_to_the_vote() {
    let mut cx = reader(None, VALIDATOR, true, waiting());
    assert!(cx.has_text("Propose upgrade") && cx.has_text("Propose removal"));
    assert!(cx.find("explorer-upgrade-identity").is_some());
    assert!(cx.find("explorer-remove-identity").is_none());
    cx.simulate_click("explorer-upgrade-chat");
    cx.run_until_parked();
    assert!(cx.has_text("Propose upgrade · chat"));
    cx.simulate_input("explorer-form-code", &abi::hex(&CODE));
    cx.simulate_click("explorer-form-submit");
    cx.run_until_parked();
    let op = abi::encode(&upgrade(12 + 600));
    assert_eq!(
        cx.host().requests::<Submit<Valset>>(),
        [valset::Op::Vote(Motion::Role {
            role: abi::role::PROGRAMS.into(),
            op,
        })]
    );
    assert!(cx.host().requests::<Submit<Programs>>().is_empty());
    assert!(cx.has_text("Approved, 1 of 2 so far: Schedule · chat."));
}

#[test]
fn a_reader_with_neither_an_account_nor_voices_sees_who_and_presses_nothing() {
    let cx = reader(None, STRANGER, false, waiting());
    for press in [
        "explorer-upgrade-chat",
        "explorer-remove-chat",
        "explorer-upgrade-identity",
        "explorer-upgrade-explorer",
        "explorer-add",
        "explorer-cancel-0",
        "explorer-cancel-1",
    ] {
        assert!(cx.find(press).is_none(), "{press}");
    }
    assert!(
        cx.has_text("the network's approval"),
        "identity is a role's"
    );
    assert!(cx.has_text("Builders"), "the explorer is a team's");
    assert!(cx.has_text("by the network") && cx.has_text("by Ada"));
}

#[test]
fn access_says_who_changes_a_program() {
    let cx = ada();
    assert!(cx.has_text("Access"));
    assert!(cx.has_text("changes by an account wait 60 blocks (about 1 min)"));
    assert!(cx.has_text(
        "Whoever a program's row names changes its code. A program that fills a role is taken out only once whoever approves changes here agrees."
    ));
}

#[test]
fn the_waits_read_in_minutes_at_the_nodes_block_time() {
    let cx = reader_on(Some(3), ADA, false, waiting(), Vec::new(), 2000);
    assert!(
        cx.has_text("changes by an account wait 60 blocks (about 2 min)"),
        "{:?}",
        cx.texts()
    );
    assert!(cx.has_text("validators can cancel for 23 min"));
}

#[test]
fn a_hook_is_upgraded_by_its_holder_and_removed_only_by_vote() {
    let hooked = || vec!["chat".to_owned()];
    let cx = reader_on(Some(3), ADA, false, waiting(), hooked(), 1000);
    assert!(cx.find("explorer-hook-chat").is_some());
    assert!(cx.find("explorer-upgrade-chat").is_some());
    assert!(cx.find("explorer-remove-chat").is_none());
    let mut cx = reader_on(Some(3), ADA, true, waiting(), hooked(), 1000);
    assert!(cx.has_text("Upgrade") && cx.has_text("Propose removal"));
    cx.simulate_click("explorer-remove-chat");
    cx.run_until_parked();
    assert!(cx.has_text("Propose removal · chat"), "{:?}", cx.texts());
    cx.simulate_click("explorer-form-submit");
    cx.run_until_parked();
    let op = abi::encode(&programs::Op::ScheduleOver {
        scheduled: programs::Scheduled {
            height: 12 + 600,
            change: Change::Remove("chat".into()),
        },
        expected: Some(entry("chat", 0xab).code),
    });
    assert_eq!(
        cx.host().requests::<Submit<Valset>>(),
        [valset::Op::Vote(Motion::Role {
            role: abi::role::PROGRAMS.into(),
            op,
        })]
    );
    assert!(cx.host().requests::<Submit<Programs>>().is_empty());
}

#[test]
fn a_refusal_shows_in_the_form_in_the_hosts_words() {
    let mut cx = ada();
    let refusal = "Unlock a key first.";
    cx.host()
        .refuse::<Submit<Programs>>(view::methods::refusal::SESSION_LOCKED, refusal);
    cx.simulate_click("explorer-remove-chat");
    cx.run_until_parked();
    cx.simulate_click("explorer-form-submit");
    cx.run_until_parked();
    assert!(
        cx.find("explorer-form-problem").is_some(),
        "the form says why"
    );
    assert!(cx.find("explorer-note").is_none(), "and nothing else does");
    assert!(
        cx.has_text(&format!("Not sent: {refusal}")),
        "{:?}",
        cx.texts()
    );
    cx.host().never::<Submit<Programs>>();
    cx.simulate_click("explorer-form-submit");
    cx.run_until_parked();
    assert!(
        cx.find("explorer-form-problem").is_none(),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn a_change_that_is_due_and_has_not_landed_is_still_listed_and_says_it_waits() {
    let due = |program: &str, by| Pending {
        height: 1,
        change: Change::Set(entry(program, 0x77)),
        by,
    };
    let scheduled = vec![due("chat", Some(3)), due("identity", None)];
    let mut cx = reader(Some(3), STRANGER, false, scheduled);
    let waits = |cx: &TestAppContext, words: &str| {
        let said = cx.texts();
        said.iter().filter(|text| text.contains(words)).count()
    };
    assert_eq!(waits(&cx, "due, waits to land"), 2, "{:?}", cx.texts());
    assert_eq!(waits(&cx, "validators can cancel"), 0, "{:?}", cx.texts());
    assert!(cx.find("explorer-cancel-0").is_some());
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    assert_eq!(waits(&cx, "due, waits to land"), 2, "{:?}", cx.texts());
    assert_eq!(waits(&cx, "to look"), 0, "{:?}", cx.texts());
}

#[test]
fn a_scheduled_change_says_who_made_it_and_the_names_holder_cancels_it() {
    let mut scheduled = waiting();
    scheduled.push(Pending {
        height: 800,
        change: Change::Set(entry("chat", 0x88)),
        by: None,
    });
    let mut cx = reader(Some(3), ADA, false, scheduled);
    assert!(cx.has_text("by Ada") && cx.has_text("by the network"));
    assert!(cx.has_text("validators can cancel for 12 min"));
    assert!(
        cx.find("explorer-cancel-2").is_none(),
        "the vote's change of chat is not an account's to cancel"
    );
    cx.simulate_click("explorer-cancel-1");
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<Submit<Programs>>(),
        [programs::Op::Cancel {
            height: 700,
            program: "chat".into(),
        }]
    );
    let mut cx = reader(None, VALIDATOR, true, waiting());
    cx.simulate_click("explorer-cancel-0");
    cx.run_until_parked();
    let op = abi::encode(&programs::Op::Cancel {
        height: 120,
        program: "forge".into(),
    });
    assert_eq!(
        cx.host().requests::<Submit<Valset>>(),
        [valset::Op::Vote(Motion::Role {
            role: abi::role::PROGRAMS.into(),
            op,
        })]
    );
}

#[test]
fn a_cancel_on_its_way_is_busy_until_it_is_answered_and_the_next_one_waits() {
    let mut scheduled = waiting();
    scheduled.push(Pending {
        height: 900,
        change: Change::Set(entry("forge", 0x88)),
        by: Some(3),
    });
    let mut cx = reader(Some(3), ADA, false, scheduled);
    cx.host().never::<Submit<Programs>>();
    cx.simulate_click("explorer-cancel-1");
    cx.run_until_parked();
    let is_busy = |cx: &TestAppContext, id: &str| cx.interactivity(id).aria.busy;
    assert!(is_busy(&cx, "explorer-cancel-1") && !is_busy(&cx, "explorer-cancel-2"));
    let locked = view::methods::refusal::SESSION_LOCKED;
    cx.host()
        .refuse::<Submit<Programs>>(locked, "Unlock a key first.");
    cx.host().answer_held::<Submit<Programs>>();
    cx.run_until_parked();
    assert!(cx.lies_over_content("explorer-note"));
    assert!(!is_busy(&cx, "explorer-cancel-1"));
    cx.simulate_click("explorer-note-dismiss");
    cx.run_until_parked();
    assert!(cx.find("explorer-note").is_none(), "{:?}", cx.texts());
}

#[test]
fn any_account_adds_a_program_and_a_reader_with_none_does_not() {
    let cx = reader(Some(6), STRANGER, false, Vec::new());
    assert!(cx.find("explorer-add").is_some());
    let cx = reader(None, VALIDATOR, true, Vec::new());
    assert!(cx.find("explorer-add").is_none());
}

#[test]
fn a_form_builds_its_op_or_says_why_not() {
    let network = Network {
        programs: vec![entry("chat", 0xab)],
        ..Network::default()
    };
    let form = |edit: Edit, code: &str, height: &str| Form {
        edit,
        path: Path::Account,
        code: TextField::new(code),
        height: TextField::new(height),
        name: TextField::new("trade"),
        params: TextField::new("0a0b"),
        view: false,
        problem: None,
    };
    let code = abi::hex(&CODE);
    let upgrade_chat = Edit::Upgrade {
        name: "chat".into(),
        view: false,
    };
    assert_eq!(
        acting::built(&form(upgrade_chat.clone(), &code, "1,000"), &network, 12),
        Ok(upgrade(1000))
    );
    for (edit, code, height, why) in [
        (
            upgrade_chat.clone(),
            "sha256:12",
            "1000",
            "A code id is sha256: and 64 hex digits.",
        ),
        (
            upgrade_chat.clone(),
            code.as_str(),
            "soon",
            "The height is a block number.",
        ),
        (
            upgrade_chat,
            code.as_str(),
            "12",
            "Block 12 has passed: pick a later one.",
        ),
        (
            Edit::Upgrade {
                name: "gone".into(),
                view: false,
            },
            code.as_str(),
            "1000",
            "gone no longer runs here.",
        ),
    ] {
        assert_eq!(
            acting::built(&form(edit, code, height), &network, 12)
                .map_err(|problem| problem.sentence),
            Err(why.to_owned())
        );
    }
    let added = acting::built(&form(Edit::Add, &code, "1000"), &network, 12).unwrap();
    assert_eq!(
        added,
        programs::Op::ScheduleOver {
            scheduled: programs::Scheduled {
                height: 1000,
                change: Change::Set(programs::Entry {
                    program: "trade".into(),
                    code: BlobId::Sha256(CODE),
                    params: vec![10, 11],
                }),
            },
            expected: None,
        }
    );
    assert_eq!(acting::default_height(Path::Account, 12, 1000), 102);
    assert_eq!(acting::default_height(Path::Vote, 12, 1000), 612);
    assert_eq!(acting::default_height(Path::Vote, 12, 2000), 312);
}

#[test]
fn a_change_expects_the_code_the_page_shows_under_its_name() {
    let shown = BlobId::Sha256([0xef; 32]);
    let network = Network {
        programs: vec![entry("chat", 0xab)],
        views: vec![programs::View {
            name: "explorer".into(),
            view: shown,
        }],
        ..Network::default()
    };
    let form = |edit: Edit| Form {
        edit,
        path: Path::Account,
        code: TextField::new(abi::hex(&CODE)),
        height: TextField::new("1000"),
        name: TextField::new("trade"),
        params: TextField::new(""),
        view: false,
        problem: None,
    };
    let over = |change: Change, expected: Option<BlobId>| programs::Op::ScheduleOver {
        scheduled: programs::Scheduled {
            height: 1000,
            change,
        },
        expected,
    };
    let built =
        |edit: Edit| acting::built(&form(edit), &network, 12).map_err(|problem| problem.sentence);
    let chat = entry("chat", 0xab).code;
    assert_eq!(
        built(Edit::Remove {
            name: "chat".into(),
            view: false,
        }),
        Ok(over(Change::Remove("chat".into()), Some(chat)))
    );
    assert_eq!(
        built(Edit::Upgrade {
            name: "explorer".into(),
            view: true,
        }),
        Ok(over(
            Change::SetView(programs::View {
                name: "explorer".into(),
                view: BlobId::Sha256(CODE),
            }),
            Some(shown)
        ))
    );
    assert_eq!(
        built(Edit::Remove {
            name: "explorer".into(),
            view: true,
        }),
        Ok(over(Change::RemoveView("explorer".into()), Some(shown)))
    );
    assert_eq!(
        built(Edit::Remove {
            name: "gone".into(),
            view: false,
        }),
        Err("gone no longer runs here.".to_owned())
    );
    for edit in [
        Edit::Upgrade {
            name: "gone".into(),
            view: true,
        },
        Edit::Remove {
            name: "gone".into(),
            view: true,
        },
    ] {
        assert_eq!(
            built(edit),
            Err("gone is no longer listed here.".to_owned())
        );
    }
}
