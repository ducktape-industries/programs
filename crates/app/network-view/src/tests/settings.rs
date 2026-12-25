//! Each setting's value as the list shows it, and how it is changed: by one validator alone, by
//! several, once new rules begin, or not from here.
use valset::{Motion, Op, QueryPolicy, Setting as Voted};

use super::host::*;

const CHANGES_AT: &str = "Changes at 3:40 PM";
const IF_NOT: &str = "If you do not want it, leave it: it stays as it is until 4 validators agree.";

fn seconds(millis: u64) -> Motion {
    Motion::Setting(Voted::BlockTime { millis })
}

fn waiting(motion: &Motion, voters: &[usize]) -> Net {
    let voters = voters.iter().map(|at| node_key(*at)).collect();
    Net {
        waiting: vec![waits(motion, voters)],
        ..Net::default()
    }
}

fn agree(motion: &Motion) -> String {
    format!("network-agree-{}", id(motion))
}

fn take_back(motion: &Motion) -> String {
    format!("network-take-back-{}", id(motion))
}

#[test]
fn every_setting_stands_in_the_list_with_its_value() {
    let cx = open(Net {
        has_a_logo: true,
        web: Some(Web::on()),
        releases: Some(Releases::follows_sealpond()),
        ..Net::default()
    });
    reads(
        &cx,
        &[
            "5 validators · 11 computers · you hold a validator vote",
            "Software version",
            "Up to date",
            "Updates from",
            "sealpond",
            "New computers",
            "By invite",
            "Computer limit",
            "16",
            "Reading",
            "With a key",
            "Block time",
            "1 second",
            "Work limits",
            "None",
            "Preparing updates",
            "1,024 MB",
            "Web access",
            "On",
            "Logo",
        ],
    );
    assert!(!cx.has_text("Waiting for votes"), "{:?}", cx.texts());
}

#[test]
fn what_the_network_does_not_run_has_no_row() {
    let cx = open(Net::default());
    has_none(&cx, &["updates-from", "web-access", "logo"]);
    assert!(cx.find("block-time").is_some(), "{:?}", cx.texts());
}

#[test]
fn the_only_validator_changes_a_setting_by_one_press() {
    let mut cx = open(Net::alone());
    reads(&cx, &["1 validator · 3 computers · you hold its vote"]);
    press(&mut cx, "block-time");
    let texts = cx.texts();
    let enough = "You are the only validator here, so your press is enough.";
    assert!(
        texts.iter().any(|text| text.starts_with(enough)),
        "{texts:?}"
    );
    enter(&mut cx, "network-seconds", "2");
    reads(&cx, &["Change"]);
    press(&mut cx, "network-propose");
    assert_eq!(sent(&cx), [Op::Vote(seconds(2000))]);
    reads(
        &cx,
        &[
            CHANGES_AT,
            "1 second",
            "From 3:40 PM",
            "2 seconds",
            "The validators agreed. It changes for everyone at once.",
        ],
    );
}

#[test]
fn a_change_is_proposed_agreed_with_and_taken_back() {
    let mut cx = open(Net::default());
    press(&mut cx, "block-time");
    reads(&cx, &["Propose"]);
    enter(&mut cx, "network-seconds", "0.5");
    press(&mut cx, "network-propose");
    let motion = seconds(500);
    reads(
        &cx,
        &[
            "Waiting for votes",
            "1 of 4 votes",
            "0.5 seconds instead of 1 second",
            "Agreed",
            "You. 3 more needed",
            "The other validators were told, and agree on this page.",
        ],
    );
    has_none(&cx, &[&agree(&motion), "network-propose"]);
    press(&mut cx, &take_back(&motion));
    assert_eq!(sent(&cx), [Op::Vote(motion.clone()), Op::Unvote(motion)]);
    assert!(!cx.has_text("Waiting for votes"), "{:?}", cx.texts());
    assert!(cx.find("network-propose").is_some(), "{:?}", cx.texts());
}

#[test]
fn another_validator_agrees_and_the_last_vote_it_needs_changes_it() {
    let motion = seconds(2000);
    for (voters, says) in [
        (vec![1], IF_NOT),
        (vec![1, 2, 3], "Yours is the last vote it needs."),
    ] {
        let mut cx = open(waiting(&motion, &voters));
        press(&mut cx, "block-time");
        let texts = cx.texts();
        assert!(texts.iter().any(|text| text.contains(says)), "{texts:?}");
        assert!(
            texts.iter().any(|text| text.starts_with("Kevin")),
            "{texts:?}"
        );
        press(&mut cx, &agree(&motion));
        assert_eq!(sent(&cx), [Op::Vote(motion.clone())]);
        let passes = voters.len() == 3;
        assert_eq!(cx.has_text(CHANGES_AT), passes, "{:?}", cx.texts());
        assert_eq!(cx.has_text("2 of 4 votes"), !passes, "{:?}", cx.texts());
    }
}

#[test]
fn an_open_vote_keeps_no_one_from_proposing_another_value() {
    let mut cx = open(waiting(&seconds(60_000), &[1]));
    press(&mut cx, "block-time");
    has_none(&cx, &["network-propose"]);
    press(&mut cx, "network-another");
    enter(&mut cx, "network-seconds", "2");
    press(&mut cx, "network-propose");
    assert_eq!(sent(&cx), [Op::Vote(seconds(2000))]);
    reads(&cx, &["60 seconds", "2 seconds"]);
}

#[test]
fn who_joins_and_who_reads_are_each_turned_by_a_press() {
    let turns = [
        (
            "new-computers",
            "network-door-open",
            Motion::Door { open: true },
            "Open to anyone",
        ),
        (
            "new-computers",
            "network-door-shut",
            Motion::Door { open: false },
            "By invite",
        ),
        (
            "reading",
            "network-reading-turn",
            Motion::Queries {
                policy: QueryPolicy::Open,
            },
            "Anyone",
        ),
        (
            "reading",
            "network-reading-turn",
            Motion::Queries {
                policy: QueryPolicy::Signed,
            },
            "With a key",
        ),
    ];
    let mut cx = open(Net::alone());
    let mut votes = Vec::new();
    for (row, id, motion, reads_now) in turns {
        press(&mut cx, row);
        press(&mut cx, id);
        votes.push(Op::Vote(motion));
        assert_eq!(sent(&cx), votes);
        reads(&cx, &[reads_now]);
    }
}

#[test]
fn the_most_computers_and_the_work_limits_take_what_is_entered() {
    let mut cx = open(Net::alone());
    press(&mut cx, "computer-limit");
    enter(&mut cx, "network-members", "40");
    press(&mut cx, "network-propose");
    press(&mut cx, "work-limits");
    has_none(&cx, &["network-no-limits"]);
    enter(&mut cx, "network-run-work", "900");
    enter(&mut cx, "network-run-memory", "128");
    enter(&mut cx, "network-block-work", "1,000");
    press(&mut cx, "network-propose");
    let limits = valset::Limits {
        fuel: 900_000_000,
        memory_bytes: 128 << 20,
        block_fuel: 1_000_000_000,
    };
    let votes = [
        Voted::MemberCap { members: 40 },
        Voted::Limits(Some(limits)),
    ];
    assert_eq!(
        sent(&cx),
        votes.map(|setting| Op::Vote(Motion::Setting(setting)))
    );
}

#[test]
fn the_memory_for_preparing_an_update_waits_for_its_rules_and_then_takes_an_entry() {
    let mut cx = open(Net::alone());
    press(&mut cx, "preparing-updates");
    has_none(&cx, &["network-propose"]);
    reads(&cx, &["1,024 MB", "Who decides"]);
    let mut cx = open(Net {
        protocol: PREPARED,
        ..Net::alone()
    });
    press(&mut cx, "preparing-updates");
    for entry in ["0", "a lot"] {
        enter(&mut cx, "network-preparing-memory", entry);
        press(&mut cx, "network-propose");
        reads(&cx, &["Memory takes a whole number, 1 or more."]);
    }
    enter(&mut cx, "network-preparing-memory", "2,048");
    press(&mut cx, "network-propose");
    let bytes = 2048 << 20;
    let motion = Motion::Setting(Voted::PreparationMemory { bytes });
    assert_eq!(sent(&cx), [Op::Vote(motion)]);
    reads(&cx, &["2,048 MB"]);
}

#[test]
fn limits_that_stand_can_be_taken_away() {
    let mut cx = open(Net {
        limits: Some((Some(valset::Limits::LEAST), None)),
        ..Net::alone()
    });
    press(&mut cx, "work-limits");
    press(&mut cx, "network-no-limits");
    assert_eq!(sent(&cx), [Op::Vote(Motion::Setting(Voted::Limits(None)))]);
}

#[test]
fn what_cannot_be_read_as_a_value_is_said_and_not_sent() {
    let mut cx = open(Net::alone());
    for (row, id, text, says) in [
        (
            "block-time",
            "network-seconds",
            "soon",
            "Enter a time in seconds, like 2 or 0.5.",
        ),
        (
            "computer-limit",
            "network-members",
            "",
            "Enter a whole number of computers.",
        ),
        (
            "work-limits",
            "network-run-work",
            "10",
            "Work in one run takes a whole number, 500 or more.",
        ),
    ] {
        press(&mut cx, row);
        enter(&mut cx, id, text);
        press(&mut cx, "network-propose");
        reads(&cx, &[says]);
    }
    assert!(sent(&cx).is_empty());
}

#[test]
fn a_setting_whose_rules_have_not_begun_says_what_it_waits_for() {
    let mut cx = open(Net {
        protocol: RUNNING,
        ..Net::default()
    });
    for row in ["computer-limit", "block-time", "work-limits"] {
        press(&mut cx, row);
        reads(
            &cx,
            &[
                "It stays as it was set when this network began. Changing it needs the new rules that wait in Software version.",
                "Who decides",
            ],
        );
        has_none(&cx, &["network-propose"]);
    }
    press(&mut cx, "new-computers");
    assert!(cx.find("network-door-open").is_some(), "{:?}", cx.texts());
}

#[test]
fn a_valset_too_old_to_say_leaves_what_it_can_say() {
    let mut cx = open(Net {
        door: None,
        cap: None,
        block_time: None,
        limits: None,
        preparing: None,
        ..Net::default()
    });
    reads(&cx, &["With a key", "Not known"]);
    press(&mut cx, "block-time");
    let first = "The Validators app this network runs is from before this could be changed. Update Validators in Apps first.";
    reads(&cx, &[first]);
    press(&mut cx, "new-computers");
    for id in ["network-door-open", "network-door-shut"] {
        assert!(cx.find(id).is_some(), "{id}: {:?}", cx.texts());
    }
}

#[test]
fn a_reader_without_a_vote_reads_who_decides() {
    let motion = seconds(2000);
    let mut cx = open(Net {
        voices: 0,
        ..waiting(&motion, &[1])
    });
    reads(&cx, &["5 validators · 11 computers"]);
    press(&mut cx, "block-time");
    has_none(
        &cx,
        &[&agree(&motion), &take_back(&motion), "network-another"],
    );
    press(&mut cx, "computer-limit");
    reads(
        &cx,
        &[
            "The validators decide this together: Eddy, Kevin, Mina, Orthory and Sam. 4 of the 5 validators have to agree. To change it, ask one of them.",
        ],
    );
    has_none(&cx, &["network-propose"]);
}

#[test]
fn a_phone_opens_a_setting_on_a_page_of_its_own() {
    let mut cx = open(Net {
        touch: true,
        ..Net::alone()
    });
    has_none(&cx, &["network-setting-page"]);
    press(&mut cx, "new-computers");
    assert!(
        cx.find("network-setting-page").is_some(),
        "{:?}",
        cx.texts()
    );
    press(&mut cx, "network-door-open");
    assert_eq!(sent(&cx), [Op::Vote(Motion::Door { open: true })]);
}

#[test]
fn a_page_already_open_follows_what_others_change() {
    let (mut cx, held) = on_chain(Net::default());
    press(&mut cx, "block-time");
    held.borrow_mut().waiting = vec![waits(&seconds(2000), vec![node_key(1)])];
    cx.host().stand::<valset::Valset>().moved();
    cx.run_until_parked();
    reads(&cx, &["1 of 4 votes", "2 seconds instead of 1 second"]);
}
