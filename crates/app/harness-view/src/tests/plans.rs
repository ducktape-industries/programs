//! The page of an agent that runs in a person's own coding agent says how much of that person's plan is used,
//! over its tabs. What nobody told is said as that, and an agent that uses up nobody's plan says nothing of
//! one.
use harness_provider_trait::{Lasts, Left, Limit, Plan, Query as Asks};

use super::coding_agent::run_by_a_program;
use super::roster::on_a_phone;
use super::*;

const HOUR: u64 = 3_600_000;

fn in_a_window(net: Net) -> (TestAppContext, Shared) {
    seated(net, EDDY)
}

const SEATED: [fn(Net) -> (TestAppContext, Shared); 2] = [in_a_window, on_a_phone];

fn limit(part: &str, minutes: u64, used: u32, resets: Option<u64>) -> Open<Limit> {
    Open::of(&Limit {
        name: None,
        part: Some(part.into()),
        lasts: Some(Lasts::Minutes(minutes)),
        used,
        resets,
    })
}

fn read(used_since: bool) -> Left {
    Left::Read {
        at: NOW - HOUR,
        used_since,
        limits: vec![
            limit("Gemini Models", 10_080, 120_000, Some(NOW + 9 * HOUR)),
            limit("Gemini Models", 300, 340_000, Some(NOW + HOUR)),
            limit("Claude and GPT models", 300, 0, None),
        ],
    }
}

fn plan(left: Left) -> Vec<Plan> {
    vec![Plan {
        owner: ADA,
        name: "Antigravity".into(),
        left,
    }]
}

fn using(left: Left) -> Net {
    Net {
        plans: plan(left),
        ..run_by_a_program(Net::default())
    }
}

fn says(cx: &TestAppContext, words: &str) {
    let said = written(cx, "agent-plans");
    assert!(said.iter().any(|said| said == words), "{words}: {said:?}");
}

#[test]
fn it_says_whose_plan_how_much_of_each_limit_is_used_and_when_that_was_read() {
    for seated in SEATED {
        let (mut cx, shared) = seated(using(read(false)));
        presses(&mut cx, &["agent-12"]);
        says(&cx, "Ada's Antigravity plan");
        let said = written(&cx, "agent-plans");
        let at = |words: &str| said.iter().position(|said| said == words);
        let limits = [
            "5 hours, Gemini Models",
            "7 days, Gemini Models",
            "5 hours, Claude and GPT models",
        ];
        let limits = limits.map(at);
        assert!(limits.is_sorted() && limits[0].is_some(), "{said:?}");
        says(&cx, "34% used");
        says(
            &cx,
            &format!("Resets {}", limits_view::moment(NOW + HOUR, NOW)),
        );
        let as_of = format!("As of {}", limits_view::moment(NOW - HOUR, NOW));
        says(&cx, &as_of);
        shared.borrow_mut().plans = plan(read(true));
        cx.host().landed();
        cx.run_until_parked();
        says(&cx, &format!("{as_of} · used since"));
    }
}

#[test]
fn it_stands_over_every_tab() {
    let (mut cx, _) = in_a_window(using(read(false)));
    presses(&mut cx, &["agent-12"]);
    for tab in ["agent-tab-conversations", "agent-tab-setup"] {
        presses(&mut cx, &[tab]);
        says(&cx, "34% used");
    }
}

#[test]
fn a_limit_that_is_full_again_loses_its_bar_as_time_passes() {
    let (mut cx, _) = in_a_window(using(read(false)));
    presses(&mut cx, &["agent-12"]);
    cx.host().stream::<ChainHeads>().send(Head {
        height: 9011,
        time: NOW + HOUR,
        ..Head::default()
    });
    cx.run_until_parked();
    let at = limits_view::moment(NOW + HOUR, NOW + HOUR);
    says(
        &cx,
        &format!("5 hours, Gemini Models: 34% used, reset {at}, not read since"),
    );
    let said = written(&cx, "agent-plans");
    assert!(!said.iter().any(|said| said == "34% used"), "{said:?}");
    says(&cx, "12% used");
}

#[test]
fn what_is_not_known_is_said_and_no_figure_stands_for_it() {
    let each = [
        (
            Left::Unsaid,
            "Antigravity doesn't say how much of its plan is left.",
        ),
        (Left::NotYet, "Not read yet. Scout's next answer reads it."),
        (
            Left::Unread { at: NOW },
            "Could not be read with Scout's last answer.",
        ),
    ];
    for seated in SEATED {
        for (left, words) in &each {
            let (mut cx, _) = seated(using(left.clone()));
            presses(&mut cx, &["agent-12"]);
            says(&cx, words);
            let said = written(&cx, "agent-plans").concat();
            assert!(!said.contains('%'), "{said}");
        }
    }
}

#[test]
fn the_plans_are_asked_of_the_program_its_own_says_it_works_through_and_for_that_agent() {
    let (mut cx, _) = in_a_window(using(read(false)));
    presses(&mut cx, &["agent-12"]);
    let asked = cx.host().requests::<Query<harness_provider_trait::Asked>>();
    let of_its_own = Asks::Of {
        provider: TAKES_TURNS.into(),
        asker: Some(SCOUT),
    };
    assert!(asked.contains(&Asks::Through), "{asked:?}");
    assert!(asked.contains(&of_its_own), "{asked:?}");
}

#[test]
fn an_agent_that_uses_up_nobodys_plan_says_nothing_of_one() {
    for seated in SEATED {
        for net in [Net::default(), run_by_a_program(Net::default())] {
            let (mut cx, _) = seated(net);
            presses(&mut cx, &["agent-12"]);
            assert!(cx.find("agent-tabs").is_some(), "{:?}", cx.texts());
            assert!(cx.find("agent-plans").is_none(), "{:?}", cx.texts());
        }
    }
}

#[test]
fn a_program_that_fails_at_the_plans_leaves_the_rest_of_the_page() {
    let (mut cx, _) = in_a_window(Net {
        fails_at_plans: true,
        ..using(read(false))
    });
    presses(&mut cx, &["agent-12", "agent-tab-conversations"]);
    assert!(cx.find("thread-7").is_some(), "{:?}", cx.texts());
    assert!(cx.find("agent-plans").is_none(), "{:?}", cx.texts());
}
