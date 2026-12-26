//! A network whose Validators or Programs app is from before a vote could be asked for or carry several
//! changes: what reads there, what goes first, and the votes a press casts in place of asking.
use updates_contract::{Brought, Op as Closing};
use view::methods::{BulkStep, Bulked, OpBulk};

use super::*;

const START: &str = "apps-update-checked";
pub const BOARD: &str = "ducktape-industries/board";
const AFTER_VALIDATORS: &str = "It goes once Validators has changed.";
const AFTER_PROGRAMS: &str = "It goes once Programs has changed.";
const GOES_AFTER: &str = "Chat goes after Validators: the Validators this network runs now does not know the vote for it yet. Start a vote for Chat once Validators has changed.";
const NEEDS_A_VOICE: &str = "This network cannot send its validators' people a request for this yet, so only one of them can start a vote, on this page.";
const EACH_VOTES_HERE: &str = "This also casts your vote. This network cannot send its validators' people a request for this yet, so each of them votes on this page, and it happens by itself once enough of them have.";

pub(super) fn ballot(waiting: &valset::Waiting) -> valset::Pending {
    valset::Pending {
        motion: abi::decode(waiting.motion.bytes()).expect("a kind of vote it knows"),
        voters: waiting.voters.clone(),
    }
}

/// Its valset and its programs are both too old, and it still lists the page that could only add.
fn from_before() -> Network {
    Network {
        older: vec!["valset", "programs"],
        runs: vec![
            ("valset", 4),
            ("programs", 3),
            ("identity", 5),
            (CROSSPOND, 6),
            (CHAT, 8),
        ],
        offers: new_valset(),
        lists_the_old_page: true,
        ..Network::default()
    }
}

/// Its validators vote in their own name, and what of one press programs took only a part of is undone.
fn voting(network: Network) -> (TestAppContext, Held) {
    let (cx, chain) = on_chain(network);
    let held = chain.clone();
    cx.host().handle::<OpBulk>(move |steps| {
        let mut chain = held.borrow_mut();
        for step in &steps {
            if step.target == valset::PROGRAM {
                chain.counts(&voted(step));
            }
        }
        Ok(Bulked::Applied {
            frame: [0; 32],
            until: 0,
            outputs: vec![Vec::new(); steps.len()],
        })
    });
    let held = chain.clone();
    cx.host().handle::<Submit<Valset>>(move |op| {
        let mut chain = held.borrow_mut();
        match op {
            valset::Op::Vote(motion) => chain.counts(&motion),
            valset::Op::Ask { motion, note } => chain.asks(&motion, note),
            op => panic!("unexpected op: {op:?}"),
        }
        Ok(view::testing::applied(Vec::new()))
    });
    (cx, chain)
}

impl Chain {
    /// The votes of the reader's validators are counted for `motion`, which comes about once it has
    /// enough.
    fn counts(&mut self, motion: &Motion) {
        let bytes = abi::encode(motion);
        let is_one = |waiting: &valset::Waiting| waiting.motion.bytes() == bytes;
        let waiting = self.motions.iter().find(|waiting| is_one(waiting)).cloned();
        let mut waiting = waiting.unwrap_or_else(|| cast(motion, &[]));
        self.motions.retain(|waiting| !is_one(waiting));
        let voices = (0..self.computers.voices).map(computers::node_key);
        waiting.voters.extend(voices);
        match waiting.voters.len() as u64 >= self.needed {
            true => self.carries_out(motion),
            false => self.motions.push(waiting),
        }
    }
}

fn voted(step: &BulkStep) -> Motion {
    match abi::decode(&step.body).unwrap() {
        valset::Op::Vote(motion) => motion,
        op => panic!("a valset from before Ask takes votes alone: {op:?}"),
    }
}

/// What the press sent last voted for, and the op it ended with.
fn sent_last(cx: &TestAppContext) -> (Vec<Motion>, Option<Closing>) {
    let steps = cx.host().requests::<OpBulk>().pop().expect("a press");
    let (votes, closes): (Vec<&BulkStep>, Vec<&BulkStep>) = steps
        .iter()
        .partition(|step| step.target == valset::PROGRAM);
    let closing = closes.first().map(|step| {
        assert_eq!(step.target, updates_contract::PROGRAM);
        assert_eq!(steps.last(), Some(*step));
        abi::decode(&step.body).unwrap()
    });
    (votes.into_iter().map(voted).collect(), closing)
}

fn to_programs(op: &Op) -> Motion {
    Motion::Role {
        role: abi::role::PROGRAMS.into(),
        op: abi::encode(op),
    }
}

fn alone(step: Step) -> Motion {
    to_programs(&Op::ScheduleOverIn {
        blocks: NOTICE,
        change: step.change,
        expected: step.expected,
    })
}

/// A vote for each of what changes together, by the names of the apps.
fn first_set() -> Vec<Motion> {
    let steps = [
        to(CROSSPOND, NEW_CROSSPOND, 6),
        to("identity", IDENTITY, 5),
        to("programs", NEW_PROGRAMS, 3),
        to("valset", NEW_VALSET, 4),
    ];
    steps.map(alone).into()
}

fn closed_by(passes: bool) -> Closing {
    let brought = [
        (CROSSPOND, NEW_CROSSPOND),
        ("identity", IDENTITY),
        ("programs", NEW_PROGRAMS),
        ("valset", NEW_VALSET),
    ];
    let brought = brought.map(|(program, code)| Brought {
        program: program.into(),
        code: blob(code),
    });
    Closing::WholeNow {
        changes: brought.into(),
        passes,
    }
}

fn is_removed(name: &str) -> Motion {
    alone(Step {
        change: Change::RemoveView(name.into()),
        expected: Some(blob(LIVE)),
        after: Vec::new(),
    })
}

fn sorted(mut votes: Vec<Motion>) -> Vec<Vec<u8>> {
    votes.sort_by_key(abi::encode);
    votes.iter().map(abi::encode).collect()
}

#[test]
fn one_press_brings_what_can_ask_and_the_rest_goes_by_a_vote_that_is_asked_for() {
    let (mut cx, chain) = voting(from_before());
    reads(&cx, &["Not checked"]);
    press(&mut cx, "apps-update-all");
    reads(&cx, &[AFTER_VALIDATORS, EACH_VOTES_HERE]);
    has_none(&cx, &["apps-says"]);
    press(&mut cx, START);
    let (votes, closing) = sent_last(&cx);
    let mut all = first_set();
    all.push(is_removed(OLD_PAGE));
    assert_eq!(sorted(votes), sorted(all));
    assert_eq!(closing, Some(closed_by(true)));
    assert!(asked(&cx).is_empty());
    cx.host().landed();
    comes(&mut cx, &chain, LANDS);

    press(&mut cx, "apps-check-all");
    press(&mut cx, START);
    assert_eq!(
        asked(&cx).iter().map(changed).collect::<Vec<_>>(),
        [named(&[CHAT])]
    );
}

#[test]
fn an_app_asked_for_by_itself_waits_for_what_can_ask() {
    let (mut cx, _chain) = voting(from_before());
    press(&mut cx, &format!("app-{CHAT}"));
    press(&mut cx, "apps-update");
    reads(
        &cx,
        &[
            "Updates first",
            "Start a vote for 4 apps",
            GOES_AFTER,
            EACH_VOTES_HERE,
        ],
    );
    press(&mut cx, START);
    let (votes, _) = sent_last(&cx);
    assert_eq!(sorted(votes), sorted(first_set()));
}

#[test]
fn a_valset_that_can_ask_still_votes_for_a_programs_that_takes_one_change_at_a_time() {
    let (mut cx, _chain) = voting(Network {
        ran: vec![("valset", NEW_VALSET, LIVE)],
        lists_the_old_page: false,
        ..from_before()
    });
    press(&mut cx, "apps-update-all");
    reads(&cx, &[AFTER_PROGRAMS, EACH_VOTES_HERE]);
    press(&mut cx, START);
    let (votes, _) = sent_last(&cx);
    let mut first = first_set();
    first.pop();
    assert_eq!(sorted(votes), sorted(first));
    assert!(asked(&cx).is_empty());
}

#[test]
fn a_valset_that_can_ask_asks_for_a_core_while_the_programs_go_first() {
    let (mut cx, _chain) = voting(Network {
        ran: vec![("valset", NEW_VALSET, LIVE)],
        computers: Computers {
            offers: Some(computers::new_core()),
            ..Computers::default()
        },
        ..from_before()
    });
    press(&mut cx, "apps-update-all");
    let waits = cx.texts();
    let waits = waits.iter().filter(|text| *text == AFTER_PROGRAMS);
    assert_eq!(waits.count(), 2, "Chat and the core: {:?}", cx.texts());
    press(&mut cx, "the-core");
    press(&mut cx, "apps-core-ask");
    let asked = asked(&cx);
    let is_the_core = matches!(asked.as_slice(), [Motion::CoreUpdate(_)]);
    assert!(is_the_core, "{asked:?}");
    assert!(cx.host().requests::<OpBulk>().is_empty());
}

#[test]
fn each_validator_joins_by_the_same_press_and_the_last_one_passes_it() {
    let two = |motions| Network {
        needed: 2,
        motions,
        computers: Computers {
            validators: 2,
            ..Computers::default()
        },
        lists_the_old_page: false,
        ..from_before()
    };
    let (mut cx, chain) = voting(two(Vec::new()));
    press(&mut cx, "apps-update-all");
    press(&mut cx, START);
    let (first, closing) = sent_last(&cx);
    assert_eq!(closing, Some(closed_by(false)));
    assert!(chain.borrow().waiting.is_empty());
    cx.host().landed();
    cx.run_until_parked();
    reads(
        &cx,
        &[
            "In a vote",
            "1 of 2 agreed",
            "Programs, Accounts, Crosspond and Validators",
        ],
    );
    has_none(&cx, &[START]);

    let by_the_other = first.iter().map(|motion| cast(motion, &[1])).collect();
    let (mut cx, chain) = voting(two(by_the_other));
    press(&mut cx, "apps-update-all");
    press(&mut cx, START);
    let (second, closing) = sent_last(&cx);
    assert_eq!(second, first);
    assert_eq!(closing, Some(closed_by(true)));
    assert_eq!(chain.borrow().waiting.len(), first.len());
}

#[test]
fn a_reader_who_votes_for_nobody_is_told_who_starts_it() {
    let mut cx = network(Network {
        computers: Computers {
            voices: 0,
            ..Computers::default()
        },
        ..from_before()
    });
    press(&mut cx, "apps-update-all");
    reads(&cx, &[NEEDS_A_VOICE]);
    has_none(&cx, &[START]);
}

#[test]
fn an_app_of_the_readers_own_that_needs_a_vote_is_added_by_nobody_who_votes_for_nobody() {
    let (mut cx, chain) = voting(Network {
        computers: Computers {
            voices: 0,
            ..Computers::default()
        },
        offers: vec![
            offered("valset", "Validators", NEW_VALSET),
            offered(OWN, "Own", NEW_OWN),
        ],
        takes_connections: vec![NEW_OWN],
        ..from_before()
    });
    press(&mut cx, &format!("app-{OWN}"));
    press(&mut cx, "apps-add");
    reads(&cx, &[NEEDS_A_VOICE]);
    assert!(cx.host().requests::<OpBulk>().is_empty());
    assert!(cx.host().requests::<Submit<Valset>>().is_empty());
    assert!(chain.borrow().waiting.is_empty(), "{:?}", cx.texts());
}

fn from_before_with_nothing_that_waits() -> Network {
    let mut network = from_before();
    network.runs.retain(|(app, _)| *app != CHAT);
    network
}

#[test]
fn what_is_unticked_is_voted_for_by_nobody_and_the_old_page_goes_by_itself() {
    let removes_the_old_page = |chain: &Held| {
        let waiting = &chain.borrow().waiting;
        let changes: Vec<&Change> = waiting.iter().map(|pending| &pending.change).collect();
        assert_eq!(changes, [&Change::RemoveView(OLD_PAGE.into())]);
    };
    for network in [from_before(), from_before_with_nothing_that_waits()] {
        let (mut cx, chain) = voting(network);
        press(&mut cx, "apps-update-all");
        for id in ["valset", "programs", "identity", CROSSPOND, OLD_PAGE] {
            press(&mut cx, &format!("apps-tick-{id}"));
        }
        has_none(&cx, &[START]);
        press(&mut cx, &format!("apps-tick-{OLD_PAGE}"));
        press(&mut cx, START);
        removes_the_old_page(&chain);
    }

    for protocol in [abi::began::FIRST, Network::default().protocol] {
        let (mut cx, chain) = voting(Network {
            protocol,
            ..from_before()
        });
        press(&mut cx, &format!("app-{OLD_PAGE}"));
        press(&mut cx, "apps-update");
        removes_the_old_page(&chain);
    }
}

#[test]
fn where_one_press_sends_one_vote_what_goes_only_together_waits_for_newer_rules() {
    const RULES_FIRST: &str = "It goes only together with others, and this network's rules are from before one press could send several changes. Its validators begin newer rules under Network settings first.";
    let (mut cx, _chain) = voting(Network {
        protocol: abi::began::FIRST,
        lists_the_old_page: false,
        ..from_before()
    });
    press(&mut cx, "apps-update-all");
    reads(&cx, &[RULES_FIRST]);
    has_none(&cx, &[START]);

    let (mut cx, chain) = voting(Network {
        protocol: abi::began::FIRST,
        older: vec!["valset"],
        runs: vec![("valset", 4), ("files", 7)],
        offers: new_valset(),
        ..Network::default()
    });
    press(&mut cx, "app-valset");
    press(&mut cx, "apps-update");
    assert_eq!(chain.borrow().waiting.len(), 1, "{:?}", cx.texts());
}

#[test]
fn an_app_that_calls_what_only_a_newer_one_here_answers_is_not_added_before_it() {
    let (mut cx, _chain) = on_chain(Network {
        runs: vec![("identity", 5), (CROSSPOND, 6), (CHAT, 8)],
        offers: vec![offered(BOARD, "Board", CALLS_CHAT)],
        ..Network::default()
    });
    press(&mut cx, &format!("app-{BOARD}"));
    press(&mut cx, "apps-add");
    reads(&cx, &["Chat has to be updated first."]);
    assert!(asked(&cx).is_empty());
}

#[test]
fn a_change_to_come_there_is_taken_back_by_the_readers_own_vote() {
    let (mut cx, chain) = voting(from_before());
    press(&mut cx, "app-valset");
    press(&mut cx, "apps-update");
    press(&mut cx, START);
    cx.host().landed();
    cx.run_until_parked();
    assert!(!chain.borrow().waiting.is_empty(), "{:?}", cx.texts());
    press(&mut cx, "apps-take-back");
    let (votes, closing) = sent_last(&cx);
    let cancelled = named(&[CROSSPOND, "identity", "programs", "valset"]);
    let cancels = cancelled.iter().map(|program| {
        to_programs(&Op::Cancel {
            height: LANDS,
            program: program.clone(),
        })
    });
    assert_eq!(sorted(votes), sorted(cancels.collect()));
    assert_eq!(closing, None);
    assert!(chain.borrow().waiting.is_empty(), "{:?}", cx.texts());
}

#[test]
fn what_its_valset_cannot_keep_yet_is_not_offered_and_its_core_says_what_goes_first() {
    let mut cx = network(Network {
        lists: Lists::TheWebApp,
        offers: vec![offered("valset", "Operations", NEW_VALSET)],
        ..from_before()
    });
    has_none(&cx, &["app-web"]);
    press(&mut cx, "the-core");
    reads(
        &cx,
        &[
            "The Operations app that runs here is from before it could say how this network's core stands. Update that first.",
        ],
    );
}
