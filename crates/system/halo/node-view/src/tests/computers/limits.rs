//! How much of a computer the network may use, on its owner's page: none until the owner says, the fields
//! of what the computer can be held to, and what each says of what was typed.
use view::methods::LinkVisit;

use super::*;

pub(super) const MOST: Share = Share {
    cpu: Some(2400),
    memory: Some(125 << 30),
    disk: Some(931 << 30),
};

const LIMIT: Share = Share {
    cpu: Some(1920),
    memory: Some(64 << 30),
    disk: None,
};

fn held() -> Machine {
    Machine {
        most: Some(MOST),
        ..shed()
    }
}

fn opened(machine: Machine) -> (TestAppContext, Shared) {
    let (mut cx, world) = opens(&THIS, vec![machine]);
    click(&mut cx, &row(SHED));
    (cx, world)
}

fn types(cx: &mut TestAppContext, field: &str, typed: &str) {
    cx.simulate_input(field, typed);
    cx.run_until_parked();
}

/// Asks for LIMIT, not saved yet.
pub(super) fn sets_one(cx: &mut TestAppContext) {
    click(cx, "nodes-limits-change");
    types(cx, "nodes-limit-cpus", "19.2");
    types(cx, "nodes-limit-memory", "64");
}

fn limit_to(to: &Share) -> Op {
    Op::LimitUse {
        node: SHED.to_vec(),
        to: Open::of(to),
    }
}

#[test]
fn nothing_is_limited_until_the_owner_says_so_and_each_field_left_empty_stays_so() {
    let (mut cx, _) = opened(held());
    let said = "You set no limit. As shed is set up, what Workshop runs here can use up to 24 CPUs, 125 GB of \
                memory and 931 GB of disk.";
    assert!(cx.has_text(said), "{:?}", cx.texts());
    click(&mut cx, "nodes-limits-change");
    assert!(
        cx.has_text("How much of shed may Workshop use?"),
        "{:?}",
        cx.texts()
    );
    assert_eq!(
        cx.focused().and_then(|held| held.key()),
        Some("nodes-limit-cpus")
    );
    assert!(cx.has_text("of 24") && cx.has_text("of 125 GB"));
    click(&mut cx, "nodes-limits-no");
    sets_one(&mut cx);
    click(&mut cx, "nodes-limits-save");
    assert_eq!(sent(&cx), [limit_to(&LIMIT)]);
    let of = |kind: &str| texts_of(&cx, &format!("nodes-limited-nodes-limit-{kind}"));
    assert_eq!(of("cpus"), ["CPUs", "19.2", "of 24"]);
    assert_eq!(of("memory"), ["Memory", "64 GB", "of 125 GB"]);
    assert_eq!(of("disk"), ["Disk", "No limit"]);
}

#[test]
fn a_limit_is_changed_from_what_stands_and_taken_away_by_emptying_it() {
    let (mut cx, _) = opened(Machine {
        limit: LIMIT,
        ..held()
    });
    click(&mut cx, "nodes-limits-change");
    let stands = cx.field_text("nodes-limit-cpus");
    assert_eq!(stands.as_deref(), Some("19.2"));
    click(&mut cx, "nodes-limits-no");
    assert!(sent(&cx).is_empty() && cx.find("nodes-limit-cpus").is_none());
    click(&mut cx, "nodes-limits-change");
    types(&mut cx, "nodes-limit-cpus", "");
    types(&mut cx, "nodes-limit-memory", "");
    click(&mut cx, "nodes-limits-save");
    assert_eq!(sent(&cx), [limit_to(&Share::default())]);
    assert!(shows(&cx, "You set no limit. As shed is set up"));
}

#[test]
fn what_is_no_limit_is_said_at_its_field_and_nothing_is_sent() {
    let (mut cx, world) = opened(held());
    click(&mut cx, "nodes-limits-change");
    types(&mut cx, "nodes-limit-cpus", "most of it");
    types(&mut cx, "nodes-limit-disk", "0");
    click(&mut cx, "nodes-limits-save");
    assert!(sent(&cx).is_empty());
    assert_eq!(
        texts_of(&cx, "nodes-limit-cpus-problem"),
        [say!(enter_number_or_leave_empty)]
    );
    assert_eq!(
        texts_of(&cx, "nodes-limit-disk-problem"),
        [say!(with_zero_nothing_could_run)]
    );
    types(&mut cx, "nodes-limit-cpus", "16");
    types(&mut cx, "nodes-limit-disk", "");
    world.borrow_mut().refuses = Some("this computer is not yours".into());
    click(&mut cx, "nodes-limits-save");
    assert!(shows(&cx, "not yours"), "{:?}", cx.texts());
    assert_eq!(cx.field_text("nodes-limit-cpus").as_deref(), Some("16"));
    click(&mut cx, "nodes-limits-save");
    assert!(cx.find("nodes-limit-cpus").is_none(), "{:?}", cx.texts());
}

#[test]
fn a_computer_shows_only_the_limits_it_can_be_held_to() {
    let disk_alone = Share {
        cpu: None,
        memory: None,
        ..MOST
    };
    let (mut cx, _) = opened(Machine {
        most: Some(disk_alone),
        ..held()
    });
    click(&mut cx, "nodes-limits-change");
    assert_eq!(
        cx.focused().and_then(|held| held.key()),
        Some("nodes-limit-disk")
    );
    assert!(cx.find("nodes-limit-cpus").is_none() && cx.find("nodes-limit-memory").is_none());
    assert_eq!(
        texts_of(&cx, "nodes-limits-unkept"),
        ["Can't be limited on shed: CPUs, Memory. On a Mac, only disk can be."]
    );
    assert!(!cx.has_text(say!(what_needs_more_memory_is_stopped)));
}

#[test]
fn a_computer_from_before_limits_says_so_and_one_that_runs_nothing_shows_none() {
    let (cx, _) = opened(Machine {
        most: None,
        ..held()
    });
    assert_eq!(
        texts_of(&cx, "nodes-limits-older"),
        ["Ducktape on shed cannot keep a limit yet. Update it there, and set one here."]
    );
    assert!(cx.find("nodes-limits-change").is_none());
    let (cx, _) = opened(shed());
    assert!(
        cx.find("nodes-computer-limits").is_none(),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn what_is_used_opens_where_whatever_runs_builds_runs() {
    let runs = |machine: Machine| {
        let (mut cx, _) = opened(machine);
        cx.host().fills(runner_trait::NAME, Some(TESTS));
        cx.run_until_parked();
        cx
    };
    assert!(runs(held()).find("nodes-to-runner").is_none());
    let mut cx = runs(Machine {
        slots: vec![slot(4, TESTS, None)],
        ..held()
    });
    click(&mut cx, "nodes-to-runner");
    let visits = cx.host().requests::<LinkVisit>();
    let tests = "duck://workshop-0a1b2c3d/@example/tests";
    assert_eq!(visits.last().unwrap().link, tests);
    cx.host().fills(runner_trait::NAME, None);
    cx.run_until_parked();
    assert!(cx.find("nodes-to-runner").is_none());
}
