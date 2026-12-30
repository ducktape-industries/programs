use super::*;
use abi::open::Open;
use identity::{AgreedAhead, AgreedWith, DoneFor, Entrusted, Holder, NamedOp, Op};
use ownership::Ownership;

const MAYA: u64 = 7;
const SCOUT: u64 = 12;
const OTTO: u64 = 9;
const PAGER: u64 = 31;
const BENCH: u64 = 40;
const OWNERS: u64 = 4;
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

/// What Maya's network says of who acts as her, as identity and ownership answer it.
#[derive(Clone, Default)]
struct Town {
    entrusted: Vec<Entrusted>,
    done: Vec<DoneFor>,
    agreed: Option<AgreedAhead>,
    /// The agents she has to name for the switch to cover them, each beside whom it is under.
    to_name: Vec<(identity::Profile, u64)>,
    owners: Vec<u64>,
}

impl Town {
    fn identity(&self, asked: identity::Query) -> identity::Reply {
        match asked {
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
                identity::Reply::AgreedAhead(self.agreed.as_ref().map(Open::of))
            }
            identity::Query::ToName { under } => {
                assert!(under.contains(&MAYA));
                let names = self.to_name.iter();
                let names = names.filter(|(_, manager)| under.contains(manager));
                let names = names.map(|(agent, _)| agent.number);
                identity::Reply::MayActFor(names.collect())
            }
            asked => {
                let agents = self.to_name.iter().map(|(agent, _)| agent.clone());
                let known = [
                    person(MAYA, "Maya"),
                    person(OTTO, "Otto"),
                    computer(BENCH, "Bench"),
                ];
                let known: Vec<_> = known.into_iter().chain(agents).collect();
                knows(&known, &[], asked)
            }
        }
    }

    fn opened(&self, touch: bool) -> TestAppContext {
        let (mut cx, props) = seated("ready", false);
        let town = self.clone();
        cx.host()
            .handle::<Query<Identity>>(move |asked| Ok(town.identity(asked)));
        let owners = self.owners.clone();
        cx.host().handle::<Query<Ownership>>(move |asked| {
            Ok(match asked {
                ownership::Query::Owners => {
                    ownership::Reply::Owners((!owners.is_empty()).then_some(OWNERS))
                }
                ownership::Query::Members { group: OWNERS, .. } => {
                    let items = owners.clone();
                    ownership::Reply::Members(ownership::PageResponse {
                        height: 42,
                        items,
                        next: None,
                    })
                }
                asked => policies::answers(asked),
            })
        });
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
        cx
    }

    /// Maya's Scout and Otto's Pager.
    fn staffed() -> Self {
        Self {
            to_name: vec![(agent(SCOUT, "Scout"), MAYA), (agent(PAGER, "Pager"), OTTO)],
            ..Self::default()
        }
    }

    fn unasked(mut self, others: &[(u64, bool, Option<u64>)]) -> Self {
        let others = others.iter().map(|&(account, stands, under)| AgreedWith {
            account,
            stands,
            under,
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
    let mut town = Town::staffed();
    town.entrusted = entrusted.to_vec();
    for touch in [false, true] {
        let mut cx = town.opened(touch);
        for words in ["Scout", "Forge: Squash merge, Merge ask · Task: Set status"] {
            assert!(cx.has_text(words), "touch {touch}: {:?}", cx.texts());
        }
        tap(&mut cx, "settings/acting/12/take-back");
        let taken = Op::TakeBack {
            to: scout,
            ops: [MERGES, ASKS, SETS].map(op).to_vec(),
        };
        assert_eq!(sent(&cx), [taken]);
    }
}

#[test]
fn one_switch_has_nobody_ask_the_person_and_names_the_agents_it_takes_by_name() {
    for touch in [false, true] {
        let mut cx = Town::staffed().opened(touch);
        let says = "Whatever your agents ask you to approve is done at once, as you.";
        assert!(cx.has_text(says), "touch {touch}: {:?}", cx.texts());
        tap(&mut cx, "settings/acting/unasked");
        let others = vec![SCOUT];
        assert_eq!(sent(&cx), [Op::AgreeAhead { others }]);
    }
}

#[test]
fn an_owner_of_the_network_agrees_with_the_other_owners_and_their_agents_and_is_told_so() {
    let mut town = Town::staffed();
    // a computer among them asks nobody anything
    town.owners = vec![MAYA, OTTO, BENCH];
    let mut cx = town.opened(false);
    let says = "Whatever your agents ask you to approve is done at once, as you. So is what the other owners of garage ask, and their agents.";
    assert!(cx.has_text(says), "{:?}", cx.texts());
    tap(&mut cx, "settings/acting/unasked");
    let others = vec![OTTO, SCOUT, PAGER];
    assert_eq!(sent(&cx), [Op::AgreeAhead { others }]);
}

#[test]
fn who_owns_no_network_agrees_with_none_of_its_owners() {
    let mut town = Town::staffed();
    town.owners = vec![OTTO];
    let mut cx = town.opened(false);
    tap(&mut cx, "settings/acting/unasked");
    let others = vec![SCOUT];
    assert_eq!(sent(&cx), [Op::AgreeAhead { others }]);
}

#[test]
fn one_press_has_the_person_asked_again() {
    for touch in [false, true] {
        let agreed = [(SCOUT, true, Some(MAYA))];
        let mut cx = Town::staffed().unasked(&agreed).opened(touch);
        assert!(
            cx.find("settings/acting/unasked/12").is_none(),
            "her own agents are what the switch says"
        );
        tap(&mut cx, "settings/acting/unasked");
        assert_eq!(sent(&cx), [Op::AskMeAgain]);
    }
}

#[test]
fn each_one_beside_the_persons_own_agents_can_be_left_out_with_the_agents_under_them() {
    let agreed = [
        (SCOUT, true, Some(MAYA)),
        (OTTO, true, None),
        (PAGER, true, Some(OTTO)),
        (18, false, None),
    ];
    let mut cx = Town::staffed().unasked(&agreed).opened(false);
    let says = "What they ask is done unasked, and what their agents ask";
    assert!(cx.has_text(says), "{:?}", cx.texts());
    let stopped = cx.find("settings/acting/unasked/18");
    assert!(stopped.is_some(), "one that doesn't count now can go too");
    let ottos = cx.find("settings/acting/unasked/31");
    assert!(ottos.is_none(), "Otto's row speaks for his agents");
    tap(&mut cx, "settings/acting/unasked/9/ask");
    let others = vec![SCOUT, 18];
    assert_eq!(sent(&cx), [Op::AgreeAhead { others }]);
}

#[test]
fn who_entrusted_nothing_is_told_how_an_agent_asks_until_nobody_has_to() {
    let cx = Town::default().opened(false);
    let told = cx.find("settings/acting/nobody");
    assert!(told.is_some(), "{:?}", cx.texts());
    assert!(cx.find("settings/done").is_none());
    let cx = Town::default().unasked(&[]).opened(false);
    let told = cx.find("settings/acting/nobody");
    assert!(told.is_none(), "{:?}", cx.texts());
}

#[test]
fn a_right_that_does_not_count_now_says_so_and_can_still_be_taken_back() {
    let mut town = Town::staffed();
    town.entrusted = vec![to(Holder::Account(SCOUT), MERGES, false)];
    let cx = town.opened(false);
    let why = "Not in use: Scout is stopped, or somebody else manages it now.";
    assert!(cx.has_text(why), "{:?}", cx.texts());
    assert!(cx.find("settings/acting/12/take-back").is_some());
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
    let mut town = Town::staffed();
    town.done = vec![act(SCOUT, MERGES), act(OTTO, VOTES)];
    for touch in [false, true] {
        let cx = town.opened(touch);
        for words in ["Scout", "Squash merge in Forge", "Otto", "Vote in Valset"] {
            assert!(cx.has_text(words), "touch {touch}: {:?}", cx.texts());
        }
    }
}

#[test]
fn a_refused_press_says_why_where_it_was_made() {
    let mut cx = Town::staffed().opened(false);
    let why = "Scout is ended.";
    cx.host().refuse::<Submit<Identity>>("wrong_state", why);
    tap(&mut cx, "settings/acting/unasked");
    let refused = cx.find("settings/acting/unasked/refused");
    assert!(refused.is_some(), "{:?}", cx.texts());
}

#[test]
fn an_agents_account_says_nothing_of_who_acts_as_it() {
    let cx = fixture("scout", false);
    assert!(cx.find("settings/acting").is_none());
}
