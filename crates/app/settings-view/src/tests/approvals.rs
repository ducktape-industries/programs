use super::*;
use abi::open::Open;
use identity::{AgreedAhead, AgreedWith, DoneFor, Entrusted, Holder, NamedOp, Op};
use view::host::Error;
use view::testing::laid::laid;

const MAYA: u64 = 7;
const SCOUT: u64 = 12;
const OTTO: u64 = 8;
const PAGER: u64 = 31;
const BENCH: u64 = 40;
const ADD: &str = "settings/approvals/auto/add";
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

fn page<T>(items: Vec<T>) -> identity::PageResponse<T> {
    identity::PageResponse {
        height: 42,
        items,
        next: None,
    }
}

fn computer(number: u64, name: &str) -> identity::Profile {
    let kind = identity::Kind::Program {
        script: None,
        manager: MAYA,
        category: identity::Category::Computer,
        standing: identity::Standing::Active,
    };
    profile(number, name, kind)
}

fn agent(number: u64, name: &str) -> identity::Profile {
    let kind = identity::Kind::Program {
        script: None,
        manager: MAYA,
        category: identity::Category::Agent,
        standing: identity::Standing::Active,
    };
    profile(number, name, kind)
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
    fn identity(&self, asked: identity::Query) -> Result<identity::Reply, Error> {
        Ok(match asked {
            identity::Query::Get { number } => {
                identity::Reply::Account(Some(maya(number, "Laptop key")))
            }
            identity::Query::Managed { .. } => identity::Reply::Accounts(page(Vec::new())),
            identity::Query::Entrusted { account, .. } => {
                assert_eq!(account, MAYA);
                identity::Reply::Entrusted(page(self.entrusted.iter().map(Open::of).collect()))
            }
            identity::Query::DoneFor { account, .. } => {
                assert_eq!(account, MAYA);
                identity::Reply::DoneFor(page(self.done.iter().map(Open::of).collect()))
            }
            identity::Query::AgreedAhead { account } => {
                assert_eq!(account, MAYA);
                if let Some(why) = self.refuses {
                    return Err(Error::new("wrong_state", why));
                }
                identity::Reply::AgreedAhead(self.agreed.as_ref().map(Open::of))
            }
            asked => {
                let known = [
                    person(MAYA, "Maya"),
                    person(OTTO, "Otto"),
                    agent(SCOUT, "Scout"),
                    agent(PAGER, "Pager"),
                    computer(BENCH, "Bench"),
                ];
                knows(&known, &[], asked)
            }
        })
    }

    fn opened(&self, touch: bool) -> TestAppContext {
        let (mut cx, props) = seated("ready", false);
        let town = self.clone();
        cx.host()
            .handle::<Query<Identity>>(move |asked| town.identity(asked));
        cx.host()
            .handle::<Submit<Identity>>(|_| Ok(view::testing::applied(Vec::new())));
        if touch {
            cx.simulate_touch(true);
            cx.simulate_resize(390., 844.);
        }
        props.send(Session {
            signer: "abcd".into(),
            account: Some(MAYA),
            chain_id: "garage#0a1b2c3d".into(),
            endpoint: "http://127.0.0.1:19001".into(),
            ..Session::default()
        });
        cx.run_until_parked();
        let routes = cx.host().stream::<view::methods::HostRoute>();
        routes.send("approvals".into());
        cx.run_until_parked();
        cx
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

fn tap(cx: &mut TestAppContext, key: &str) {
    cx.simulate_click(key);
    cx.run_until_parked();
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
        tap(&mut cx, "settings/approvals/12/take-back");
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
        let others = vec![SCOUT];
        assert_eq!(sent(&cx), [Op::AgreeAhead { others }], "touch {touch}");
        assert!(cx.find(&format!("{ADD}-search")).is_none(), "it closed");
    }
}

#[test]
fn the_switch_opens_the_list_while_nobody_is_on_it_and_sends_nothing_by_itself() {
    let mut cx = Town::default().opened(false);
    tap(&mut cx, "settings/approvals/auto");
    assert!(sent(&cx).is_empty());
    adds(&mut cx, "otto", OTTO);
    let others = vec![OTTO];
    assert_eq!(sent(&cx), [Op::AgreeAhead { others }]);
}

#[test]
fn one_more_is_added_beside_those_who_count_and_no_stopped_one_comes_back_with_it() {
    let agreed = [(OTTO, true), (PAGER, false)];
    let mut cx = Town::default().unasked(&agreed).opened(false);
    tap(&mut cx, ADD);
    adds(&mut cx, "sco", SCOUT);
    let others = vec![OTTO, SCOUT];
    assert_eq!(sent(&cx), [Op::AgreeAhead { others }]);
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
        tap(&mut cx, "settings/approvals/auto");
        assert_eq!(sent(&cx), [Op::AskMeAgain]);
    }
}

#[test]
fn each_one_on_the_list_can_be_taken_off_alone() {
    let agreed = [(SCOUT, true), (OTTO, true), (PAGER, false)];
    let mut cx = Town::default().unasked(&agreed).opened(false);
    let why = "Not in use: Pager is stopped, or somebody else manages it now.";
    assert!(cx.has_text(why), "{:?}", cx.texts());
    assert!(cx.find("settings/approvals/auto/31/ask").is_some());
    tap(&mut cx, "settings/approvals/auto/8/ask");
    let all = Op::TakeBack {
        to: Holder::Account(OTTO),
        ops: Vec::new(),
    };
    assert_eq!(sent(&cx), [all]);
}

#[test]
fn who_entrusted_nothing_is_told_how_an_agent_asks_until_nobody_has_to() {
    let cx = Town::default().opened(false);
    let told = cx.find("settings/approvals/nobody");
    assert!(told.is_some(), "{:?}", cx.texts());
    assert!(cx.find("settings/approvals/done").is_none());
    let cx = Town::default().unasked(&[(SCOUT, true)]).opened(false);
    let told = cx.find("settings/approvals/nobody");
    assert!(told.is_none(), "{:?}", cx.texts());
}

#[test]
fn how_an_agent_asks_is_read_whole_on_a_phone() {
    let row = "settings/approvals/nobody";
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
    assert!(cx.find("settings/approvals/12/take-back").is_some());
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
    let refused = cx.find("settings/approvals/auto/refused");
    assert!(refused.is_some(), "{:?}", cx.texts());
}

#[test]
fn an_agents_account_has_no_approvals_and_a_link_there_opens_its_account() {
    let mut cx = fixture("scout", false);
    assert!(cx.find("settings/nav/approvals").is_none());
    let routes = cx.host().stream::<view::methods::HostRoute>();
    routes.send("approvals".into());
    cx.run_until_parked();
    assert!(cx.find("settings/approvals").is_none());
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
        assert!(cx.find("settings/approvals/auto").is_none());
        let town = Town::default();
        cx.host()
            .handle::<Query<Identity>>(move |asked| town.identity(asked));
        tap(&mut cx, "settings/approvals-retry");
        assert!(cx.find("settings/approvals/auto").is_some());
    }
}
