//! A change whose checks have not run (`ci.rs`): the line on the desktop and the phone, who it offers
//! the button to, what a press sends and what is said after it, whatever program fills the role, and
//! nothing where none does.
use super::*;
use forge_ci_contract::Unstarted;
use std::cell::Cell;
use std::rc::Rc;
use view::methods::{Call, NamedQuery, NamedSubmit, Submitted, decode, encode};

const RUNS_CHECKS_HERE: &str = "somebody/checks";
const LINE: &str = "forge-ci";
pub(super) const BUTTON: &str = "forge-ci-start";
pub(super) const OWNER: u64 = 1;
const REVIEWER: u64 = 2;
const WRITER: u64 = 9;

#[derive(Clone)]
pub(super) struct Checks {
    unstarted: Rc<Cell<Option<Unstarted>>>,
    starts: u64,
}

impl Checks {
    pub(super) fn off(starts: u64) -> Checks {
        Checks::unstarted(Some(Unstarted::Off), starts)
    }

    fn unstarted(why: Option<Unstarted>, starts: u64) -> Checks {
        Checks {
            unstarted: Rc::new(Cell::new(why)),
            starts,
        }
    }

    fn fill_the_role(&self, cx: &TestAppContext) {
        cx.host()
            .fills(forge_ci_contract::ROLE, Some(RUNS_CHECKS_HERE));
        cx.host()
            .handle::<ProgramQuery<programs::Programs>>(|query| {
                let filled = vec![programs::Filled {
                    role: forge_ci_contract::ROLE.into(),
                    program: RUNS_CHECKS_HERE.into(),
                    office: true,
                }];
                Ok(match query {
                    programs::Query::Roles => programs::Reply::Roles(programs::every_role(filled)),
                    query => panic!("unexpected programs query: {query:?}"),
                })
            });
        let unstarted = self.unstarted.clone();
        cx.host().handle::<NamedQuery>(move |call| {
            assert_eq!(call.target, RUNS_CHECKS_HERE);
            let asked: forge_ci_contract::Query = decode(&call.body).unwrap();
            let of_the_change = forge_ci_contract::Query::Unstarted {
                repo: "project".into(),
                change: 1,
            };
            assert_eq!(asked, of_the_change);
            Ok(encode(&forge_ci_contract::Reply::Unstarted(
                unstarted.get(),
            )))
        });
        let (unstarted, starts) = (self.unstarted.clone(), self.starts);
        cx.host().handle::<NamedSubmit>(move |_| {
            unstarted.set(None);
            Ok(view::testing::applied(encode(&starts)))
        });
    }

    fn on_the_desktop(&self, account: u64) -> TestAppContext {
        let (mut cx, _view) = booted_with(account, &TestAppContext::new(), |cx| {
            configure(cx, "default");
            nothing_reported(cx);
            self.fill_the_role(cx);
        });
        for id in [
            "forge-repo-project-open",
            "forge-tab-changes",
            "forge-change-1",
        ] {
            press(&mut cx, id);
        }
        cx
    }

    fn on_the_phone(&self, account: u64) -> TestAppContext {
        let mut cx = phone_tests::phone_with(account, |cx| {
            configure(cx, "default");
            nothing_reported(cx);
            self.fill_the_role(cx);
        });
        for id in [
            "forge-repo-project",
            "forge-tab-changes",
            "forge-change-project-1",
        ] {
            press(&mut cx, id);
        }
        cx
    }

    pub(super) fn on_both(&self, account: u64) -> [TestAppContext; 2] {
        [self.on_the_desktop(account), self.on_the_phone(account)]
    }
}

fn nothing_reported(cx: &mut TestAppContext) {
    cx.host().handle::<Ask>(|query| {
        let mut said = answer(&query, "default");
        if let Reply::Statuses { page, .. } = &mut said {
            page.items.clear();
        }
        Ok(said)
    });
}

pub(super) fn press(cx: &mut TestAppContext, id: &str) {
    cx.simulate_click(id);
    cx.run_until_parked();
}

pub(super) fn says(cx: &TestAppContext, said: &str) -> bool {
    cx.texts().iter().any(|text| text.contains(said))
}

fn sent(cx: &TestAppContext) -> Vec<Call> {
    cx.host().requests::<NamedSubmit>()
}

fn asks_of_ci(op: &forge_ci_contract::Op) -> Call {
    Call {
        target: RUNS_CHECKS_HERE.into(),
        body: encode(op),
    }
}

#[test]
fn whoever_may_change_the_settings_turns_ci_on_from_the_change_and_its_head_starts() {
    let screens = [
        Checks::off(1).on_the_desktop(OWNER),
        Checks::off(1).on_the_phone(OWNER),
    ];
    for mut cx in screens {
        assert!(
            says(&cx, say!(workflow_files_are_here_but)),
            "{:?}",
            cx.texts()
        );
        assert!(
            !says(&cx, say!(nothing_has_reported_on_this)),
            "{:?}",
            cx.texts()
        );

        press(&mut cx, BUTTON);

        let enroll = forge_ci_contract::Op::Enroll {
            repo: "project".into(),
            change: Some(1),
        };
        assert_eq!(sent(&cx), [asks_of_ci(&enroll)]);
        assert!(cx.find(LINE).is_none(), "{:?}", cx.texts());
    }
}

#[test]
fn whoever_may_push_starts_the_checks_that_did_not_run() {
    let missed = || Checks::unstarted(Some(Unstarted::Missed), 1);
    let screens = [
        missed().on_the_desktop(WRITER),
        missed().on_the_phone(WRITER),
    ];
    for mut cx in screens {
        assert!(
            says(&cx, say!(checks_of_this_change_have)),
            "{:?}",
            cx.texts()
        );
        assert!(
            !says(&cx, say!(nothing_has_reported_on_this)),
            "{:?}",
            cx.texts()
        );

        press(&mut cx, BUTTON);

        let start = forge_ci_contract::Op::Start {
            repo: "project".into(),
            change: 1,
        };
        assert_eq!(sent(&cx), [asks_of_ci(&start)]);
        assert!(cx.find(LINE).is_none(), "{:?}", cx.texts());
    }
}

#[test]
fn whoever_may_not_push_reads_who_can_start_the_checks_that_did_not_run() {
    let missed = Checks::unstarted(Some(Unstarted::Missed), 1);
    for cx in missed.on_both(REVIEWER) {
        assert!(
            says(&cx, say!(checks_of_this_change_have_not)),
            "{:?}",
            cx.texts()
        );
        assert!(cx.find(BUTTON).is_none(), "{:?}", cx.texts());
    }
}

#[test]
fn a_press_that_started_nothing_says_ci_begins_with_the_next_push() {
    let screens = [
        Checks::off(0).on_the_desktop(OWNER),
        Checks::off(0).on_the_phone(OWNER),
    ];
    for mut cx in screens {
        press(&mut cx, BUTTON);

        assert!(says(&cx, say!(ci_is_on_it_begins)), "{:?}", cx.texts());
        assert!(
            !says(&cx, say!(workflow_files_are_here_but)),
            "{:?}",
            cx.texts()
        );
        assert!(cx.find(BUTTON).is_none(), "{:?}", cx.texts());
    }
}

#[test]
fn a_press_after_someone_else_turned_ci_on_offers_to_start_the_checks_that_did_not_run() {
    for mut cx in Checks::off(0).on_both(OWNER) {
        cx.host().handle::<NamedQuery>(|_| {
            let missed = forge_ci_contract::Reply::Unstarted(Some(Unstarted::Missed));
            Ok(encode(&missed))
        });

        press(&mut cx, BUTTON);

        assert!(
            says(&cx, say!(checks_of_this_change_have)),
            "{:?}",
            cx.texts()
        );
        assert!(!says(&cx, say!(ci_is_on_it_begins)), "{:?}", cx.texts());
        assert!(cx.find(BUTTON).is_some(), "{:?}", cx.texts());
    }
}

#[test]
fn a_refused_press_says_why_and_leaves_the_button() {
    for mut cx in Checks::off(1).on_both(OWNER) {
        cx.host().handle::<NamedSubmit>(|_| {
            Ok(Submitted::Refused {
                frame: [0; 32],
                until: 0,
                refusal: view::host::Error::new("unauthorized", "only the settings' writers"),
            })
        });

        press(&mut cx, BUTTON);

        assert!(says(&cx, "only the settings' writers"), "{:?}", cx.texts());
        assert!(cx.find(BUTTON).is_some(), "{:?}", cx.texts());
    }
}

#[test]
fn whoever_may_not_reads_who_can() {
    for cx in Checks::off(1).on_both(REVIEWER) {
        assert!(says(&cx, "Only Ada can turn it on."), "{:?}", cx.texts());
        assert!(cx.find(BUTTON).is_none(), "{:?}", cx.texts());
    }
}

#[test]
fn a_change_ci_answers_for_shows_no_line() {
    for cx in Checks::unstarted(None, 1).on_both(OWNER) {
        assert!(cx.find(LINE).is_none(), "{:?}", cx.texts());
        assert!(
            says(&cx, say!(nothing_has_reported_on_this)),
            "{:?}",
            cx.texts()
        );
    }
}

#[test]
fn the_line_goes_once_someone_else_turned_ci_on() {
    let checks = Checks::off(1);
    let mut cx = checks.on_the_desktop(OWNER);
    assert!(cx.find(LINE).is_some(), "{:?}", cx.texts());

    checks.unstarted.set(None);
    cx.host().landed();
    cx.run_until_parked();

    assert!(cx.find(LINE).is_none(), "{:?}", cx.texts());
}

#[test]
fn a_network_that_fills_no_ci_role_shows_nothing_and_asks_nobody() {
    let (cx, _view) = change_screen_as("default", ChangeTab::Conversation, OWNER);
    let phone = phone_tests::change("default");
    for cx in [cx, phone] {
        assert!(cx.find(LINE).is_none(), "{:?}", cx.texts());
        assert!(cx.host().requests::<NamedSubmit>().is_empty());
    }
}
