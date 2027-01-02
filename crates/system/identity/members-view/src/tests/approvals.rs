//! What is done as the reader without their yes: whom they entrusted what, whose requests they aren't
//! asked about, and what was done in their name.
use super::own::{BENCH, MAYA, OTTO, PAGER, SCOUT, identity_moves, in_town, opened, tap};
use super::*;
use abi::open::Open;
use identity::{AgreedAhead, AgreedWith, DoneFor, Entrusted, Holder, NamedOp, Op};
use view::methods::refusal;
use view::testing::laid::laid;

const ADD: &str = "approvals/auto/add";
const MERGES: (&str, &str) = ("ducktape-industries/forge", "squash_merge");
const ASKS: (&str, &str) = ("ducktape-industries/forge", "merge_ask");
const SETS: (&str, &str) = ("ducktape-industries/task", "set_status");
const VOTES: (&str, &str) = ("valset", "vote");

fn op((program, op): (&str, &str)) -> NamedOp {
    NamedOp {
        program: program.into(),
        op: op.into(),
    }
}

fn to(to: Holder, named: (&str, &str), stands: bool) -> Entrusted {
    Entrusted {
        account: MAYA,
        to,
        op: op(named),
        since: 1,
        stands,
    }
}

/// What identity says of who acts as Maya, among the people and agents of her network.
#[derive(Clone, Default)]
struct Town {
    entrusted: Vec<Entrusted>,
    done: Vec<DoneFor>,
    agreed: Option<AgreedAhead>,
    /// Why identity doesn't say whose requests she agreed to ahead.
    refuses: Option<&'static str>,
}

impl Town {
    fn identity(&self, asked: &identity::Query) -> Option<Result<identity::Reply, Error>> {
        Some(Ok(match asked {
            identity::Query::Entrusted { account, .. } => {
                assert_eq!(*account, MAYA);
                identity::Reply::Entrusted(page(self.entrusted.iter().map(Open::of).collect()))
            }
            identity::Query::DoneFor { account, .. } => {
                assert_eq!(*account, MAYA);
                identity::Reply::DoneFor(page(self.done.iter().map(Open::of).collect()))
            }
            identity::Query::AgreedAhead { account } => {
                assert_eq!(*account, MAYA);
                if let Some(why) = self.refuses {
                    return Some(Err(Error::new("wrong_state", why)));
                }
                identity::Reply::AgreedAhead(self.agreed.as_ref().map(Open::of))
            }
            _ => return None,
        }))
    }

    fn answers(&self, cx: &TestAppContext) {
        let town = self.clone();
        let answers = in_town(move |asked| town.identity(asked));
        cx.host().handle::<Query<Identity>>(answers);
    }

    fn opened(&self, touch: bool) -> TestAppContext {
        opened("approvals", touch, |cx| self.answers(cx))
    }

    /// Each she listed, and whether they count now.
    fn unasked(mut self, others: &[(u64, bool)]) -> Self {
        let others = others.iter().map(|&(account, stands)| AgreedWith {
            account,
            stands,
            under: None,
        });
        self.agreed = Some(AgreedAhead {
            others: others.collect(),
            since: 1,
        });
        self
    }
}

fn sent(cx: &TestAppContext) -> Vec<Op> {
    cx.host().requests::<Submit<Identity>>()
}

#[test]
fn one_press_takes_back_all_an_agent_may_do_as_its_person() {
    let scout = Holder::Account(SCOUT);
    let entrusted = [MERGES, ASKS, SETS].map(|named| to(scout, named, true));
    let town = Town {
        entrusted: entrusted.to_vec(),
        ..Town::default()
    };
    for touch in [false, true] {
        let mut cx = town.opened(touch);
        for words in ["Scout", "Forge: Squash merge, Merge ask · Task: Set status"] {
            assert!(cx.has_text(words), "touch {touch}: {:?}", cx.texts());
        }
        tap(&mut cx, "approvals/12/take-back");
        let taken = Op::TakeBack {
            to: scout,
            ops: [MERGES, ASKS, SETS].map(op).to_vec(),
        };
        assert_eq!(sent(&cx), [taken]);
    }
}

/// Finds somebody by name in the list that adds, and picks them.
fn adds(cx: &mut TestAppContext, name: &str, account: u64) {
    cx.simulate_bounds(&format!("{ADD}-anchor"), (24., 120.), (420., 28.));
    cx.simulate_input(&format!("{ADD}-search"), name);
    cx.run_until_parked();
    tap(cx, &format!("{ADD}/{account}"));
}

#[test]
fn whoever_the_person_adds_is_covered_and_nobody_else_is_named() {
    for touch in [false, true] {
        let mut cx = Town::default().opened(touch);
        tap(&mut cx, ADD);
        adds(&mut cx, "sco", SCOUT);
        assert_eq!(sent(&cx), [Op::AgreeAheadTo { by: SCOUT }], "touch {touch}");
        assert!(cx.find(&format!("{ADD}-search")).is_none(), "it closed");
    }
}

#[test]
fn what_waited_on_another_device_says_so_until_it_is_approved_there() {
    let waits = "It waits for you in Approvals on your other device.";
    let mut cx = Town::default().opened(false);
    cx.host()
        .refuse::<Submit<Identity>>(refusal::ASKED_ELSEWHERE, waits);
    tap(&mut cx, ADD);
    adds(&mut cx, "sco", SCOUT);
    assert!(cx.has_text(waits), "{:?}", cx.texts());
    let approved = Town::default().unasked(&[(SCOUT, true)]);
    approved.answers(&cx);
    identity_moves(&mut cx);
    assert!(cx.has_text("Scout"), "{:?}", cx.texts());
    assert!(!cx.has_text(waits), "{:?}", cx.texts());
}

#[test]
fn the_switch_opens_the_list_while_nobody_is_on_it_and_sends_nothing_by_itself() {
    let mut cx = Town::default().opened(false);
    tap(&mut cx, "approvals/auto");
    assert!(sent(&cx).is_empty());
    adds(&mut cx, "otto", OTTO);
    assert_eq!(sent(&cx), [Op::AgreeAheadTo { by: OTTO }]);
}

#[test]
fn one_more_is_added_alone_so_whoever_is_listed_stays_as_they_are() {
    let agreed = [(OTTO, true), (PAGER, false)];
    let mut cx = Town::default().unasked(&agreed).opened(false);
    tap(&mut cx, ADD);
    adds(&mut cx, "sco", SCOUT);
    assert_eq!(sent(&cx), [Op::AgreeAheadTo { by: SCOUT }]);
}

#[test]
fn the_list_offers_people_and_agents_who_are_not_on_it_yet() {
    let mut cx = Town::default().unasked(&[(OTTO, true)]).opened(false);
    tap(&mut cx, ADD);
    cx.simulate_bounds(&format!("{ADD}-anchor"), (24., 120.), (420., 28.));
    cx.run_until_parked();
    let offered = |account: u64| cx.find(&format!("{ADD}/{account}")).is_some();
    assert!(offered(SCOUT) && offered(PAGER));
    for (whose, account) in [("on it", OTTO), ("her own", MAYA), ("a computer's", BENCH)] {
        assert!(!offered(account), "{whose}");
    }
}

#[test]
fn one_press_has_the_person_asked_about_everyone_again() {
    for touch in [false, true] {
        let agreed = [(SCOUT, true), (OTTO, true)];
        let mut cx = Town::default().unasked(&agreed).opened(touch);
        tap(&mut cx, "approvals/auto");
        assert_eq!(sent(&cx), [Op::AskMeAgain]);
    }
}

#[test]
fn each_one_on_the_list_can_be_taken_off_alone() {
    let agreed = [(SCOUT, true), (OTTO, true), (PAGER, false)];
    let mut cx = Town::default().unasked(&agreed).opened(false);
    let why = "Not in use: Pager is stopped, or somebody else manages it now.";
    assert!(cx.has_text(why), "{:?}", cx.texts());
    assert!(cx.find("approvals/auto/31/ask").is_some());
    tap(&mut cx, "approvals/auto/8/ask");
    let all = Op::TakeBack {
        to: Holder::Account(OTTO),
        ops: Vec::new(),
    };
    assert_eq!(sent(&cx), [all]);
}

#[test]
fn who_entrusted_nothing_is_told_how_an_agent_asks_until_nobody_has_to() {
    let cx = Town::default().opened(false);
    let told = cx.find("approvals/nobody");
    assert!(told.is_some(), "{:?}", cx.texts());
    assert!(cx.find("approvals/done").is_none());
    let cx = Town::default().unasked(&[(SCOUT, true)]).opened(false);
    let told = cx.find("approvals/nobody");
    assert!(told.is_none(), "{:?}", cx.texts());
}

#[test]
fn how_an_agent_asks_is_read_whole_on_a_phone() {
    let row = "approvals/nobody";
    let cx = Town::default().opened(true);
    let laid = laid(cx.find(row).expect("the line"), cx.styles(), 390.);
    let edge = laid.place(row).expect("its row").right;
    for said in laid.said() {
        assert!(said.drawn.right <= edge, "{said:?} past {edge}");
    }
}

#[test]
fn a_right_that_does_not_count_now_says_so_and_can_still_be_taken_back() {
    let town = Town {
        entrusted: vec![to(Holder::Account(SCOUT), MERGES, false)],
        ..Town::default()
    };
    let cx = town.opened(false);
    let why = "Not in use: Scout is stopped, or somebody else manages it now.";
    assert!(cx.has_text(why), "{:?}", cx.texts());
    assert!(cx.find("approvals/12/take-back").is_some());
}

#[test]
fn what_was_done_as_the_person_names_who_did_it() {
    let act = |by: u64, named: (&str, &str)| DoneFor {
        account: MAYA,
        by,
        op: op(named),
        time: 1,
        height: 40,
    };
    let town = Town {
        done: vec![act(SCOUT, MERGES), act(OTTO, VOTES)],
        ..Town::default()
    };
    for touch in [false, true] {
        let cx = town.opened(touch);
        for words in ["Scout", "Squash merge in Forge", "Otto", "Vote in Valset"] {
            assert!(cx.has_text(words), "touch {touch}: {:?}", cx.texts());
        }
    }
}

#[test]
fn a_refused_press_says_why_where_it_was_made() {
    let mut cx = Town::default().opened(false);
    let why = "Scout is ended.";
    cx.host().refuse::<Submit<Identity>>("wrong_state", why);
    tap(&mut cx, ADD);
    adds(&mut cx, "sco", SCOUT);
    let refused = cx.find("approvals/auto/refused");
    assert!(refused.is_some(), "{:?}", cx.texts());
}

#[test]
fn a_refused_read_says_why_in_place_of_a_switch_that_may_be_wrong() {
    let why = "The node is catching up.";
    let town = Town {
        refuses: Some(why),
        ..Town::default()
    };
    for touch in [false, true] {
        let mut cx = town.opened(touch);
        assert!(cx.has_text(why), "touch {touch}: {:?}", cx.texts());
        assert!(cx.find("approvals/auto").is_none());
        Town::default().answers(&cx);
        tap(&mut cx, "approvals-retry");
        assert!(cx.find("approvals/auto").is_some());
    }
}
