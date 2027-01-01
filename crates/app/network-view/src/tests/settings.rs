//! Each setting's value as the list shows it, the vote a press or an entry starts, and what comes of
//! it once enough validators agree, or why none can be started.
use valset::{Motion, NextBlockTime, Op, QueryPolicy, Setting as Voted, Valset};
use view::methods::{Lead, Query, ShareText, Submit, refusal};
use view::wire;

use super::host::*;

const SHARE: &str = "network-link-share";
const BACK: &str = "network-pane-page-back";
const START: &str = "network-start";
const CHANGES_AT: &str = "Changes at 3:40 PM";
const YOURS: &str = "This waits for your approval.";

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

#[test]
fn the_page_shows_the_values_it_knows_and_leaves_the_others_to_their_own_screens() {
    let cx = settings(Net {
        keepers: KEEPERS,
        ..Net::default()
    });
    reads(
        &cx,
        &[
            "wasabi",
            "wasabi-725bcad1",
            "A club for cooks",
            "Members",
            "6, and 2 agents",
            "Computers",
            "11",
            "Operations",
            "Nothing waiting",
            "New computers",
            "By invite",
            "Computer limit",
            "16",
            "Reading",
            "Anyone",
            "Reached from anywhere",
            "Not yet",
            "Save interval",
            "1 second",
            "Work limits",
            "None",
            "Preparing updates",
            "1,024 MB",
            "Web access",
            "Updates from",
            "Logo and introduction",
        ],
    );
    assert!(!cx.has_text(say!(in_vote)), "{:?}", cx.texts());
}

#[test]
fn a_setting_another_program_keeps_is_changed_on_the_screen_of_whichever_fills_its_role() {
    let settings_of = ["web-access", "updates-from", "logo"]
        .into_iter()
        .zip(KEEPERS);
    for (setting, (_, keeper)) in settings_of {
        for touch in [false, true] {
            let mut cx = settings(Net {
                keepers: KEEPERS,
                touch,
                ..Net::default()
            });
            for value in ["On", "No workspace", "Edit"] {
                assert!(!cx.has_text(value));
            }
            let asks = cx.host().requests::<view::methods::NamedQuery>();
            let to_keepers = asks
                .iter()
                .filter(|ask| KEEPERS.iter().any(|(_, program)| ask.target == *program));
            let public = cx.host().requests::<Query<profile_trait::Asked>>();
            assert!(!public.is_empty());
            assert_eq!(to_keepers.count(), public.len());
            press(&mut cx, setting);
            let framed = format!("network-{setting}");
            let Some(wire::Node::Embed { link, .. }) = cx.find(&framed) else {
                panic!("the pane of {setting} frames no screen: {:?}", cx.texts())
            };
            assert!(link.ends_with(&format!("/@{keeper}")), "{link}");
        }
    }
}

#[test]
fn what_the_network_does_not_run_has_no_row() {
    let cx = settings(Net {
        halo: false,
        ..Net::default()
    });
    has_none(&cx, &["short-link", "updates-from", "web-access", "logo"]);
    assert!(cx.find("block-time").is_some(), "{:?}", cx.texts());
}

const LINK: &str = "duck://wasabi-725bcad1";
const ON_THE_WEB: &str = "https://wasabi.example.org";

fn by_its_link() -> Option<Lead> {
    Some(Lead::Link(LINK.to_owned()))
}

fn by_an_address() -> Option<Lead> {
    Some(Lead::Address(ON_THE_WEB.to_owned()))
}

#[test]
fn whether_it_has_a_link_is_decided_in_nodes_one_press_away() {
    let turns = [
        (by_its_link(), "Change…"),
        (by_an_address(), "Give it a link…"),
        (Some(Lead::Nothing), "Give it a link…"),
        (None, "Change…"),
    ];
    for (lead, turns) in turns {
        for touch in [false, true] {
            let mut cx = settings(Net {
                touch,
                lead: lead.clone(),
                ..Net::default()
            });
            press(&mut cx, "short-link");
            reads(&cx, &[turns]);
            press(&mut cx, "network-to-meeting");
            assert_eq!(visited(&cx), "duck://wasabi-725bcad1/halo/meet");
            assert!(sent(&cx).is_empty());
        }
    }
}

#[test]
fn what_the_readers_app_says_leads_here_stands_to_scan_and_to_copy() {
    let (closed, open) = (QueryPolicy::Closed, QueryPolicy::Open);
    let (link, address) = ((by_its_link(), LINK), (by_an_address(), ON_THE_WEB));
    for ((lead, to), reading, does) in [
        (link.clone(), closed, say!(type_it_on_any_phone)),
        (link, open, say!(type_it_on_any_phone_where_anyone_joins)),
        (
            address.clone(),
            closed,
            say!(open_it_in_any_browser_by_invite),
        ),
        (
            address,
            open,
            say!(open_it_in_any_browser_where_anyone_joins),
        ),
    ] {
        for touch in [false, true] {
            let mut cx = settings(Net {
                touch,
                lead: lead.clone(),
                reading,
                ..Net::default()
            });
            reads(&cx, &[to]);
            assert!(cx.find("network-link-code").is_some(), "{:?}", cx.texts());
            assert_eq!(copied(&mut cx, "network-link-copy"), to);
            reads(&cx, &[does]);
            assert!(cx.host().requests::<ShareText>().is_empty());
            if touch {
                cx.host().handle::<ShareText>(|_| Ok(()));
                press(&mut cx, SHARE);
                assert_eq!(cx.host().requests::<ShareText>(), [to]);
            } else {
                has_none(&cx, &[SHARE]);
            }
            press(&mut cx, "short-link");
            has_none(&cx, &["network-link-copy", "network-link-code", SHARE]);
        }
    }
}

#[test]
fn a_phone_offers_share_only_if_the_app_does_and_says_when_it_refuses() {
    let mut cx = settings(Net {
        touch: true,
        lead: by_its_link(),
        without_share: true,
        ..Net::default()
    });
    has_none(&cx, &[SHARE]);
    assert_eq!(copied(&mut cx, "network-link-copy"), LINK);
    let mut cx = settings(Net {
        touch: true,
        lead: by_its_link(),
        ..Net::default()
    });
    cx.host()
        .refuse::<ShareText>("needs_gesture", "Press again.");
    press(&mut cx, SHARE);
    assert_eq!(cx.answers(), [(1, say!(could_not_share))]);
}

#[test]
fn a_network_that_nothing_leads_to_says_what_still_works() {
    let mut cx = settings(Net {
        touch: true,
        ..Net::default()
    });

    let still = say!(yours_and_invited_still_get_in);
    reads(&cx, &["wasabi has no link yet", still]);
    has_none(&cx, &["network-link-code", "network-link-copy", SHARE]);
    press(&mut cx, "network-give-link");
    assert_eq!(visited(&cx), "duck://wasabi-725bcad1/halo/meet");
}

#[test]
fn under_an_app_that_does_not_say_what_leads_here_nothing_is_claimed_of_the_link() {
    let cx = settings(Net {
        lead: None,
        ..Net::default()
    });
    assert!(!cx.has_text(say!(none_yet)), "{:?}", cx.texts());

    has_none(
        &cx,
        &[
            "network-link-title",
            "network-link-code",
            "network-link-copy",
            SHARE,
        ],
    );
}

#[test]
fn the_press_that_asks_turns_alone_and_until_its_vote_stands_there() {
    let (mut cx, held) = settings_on_chain(Net {
        limits: Some((Some(valset::Limits::LEAST), None)),
        ..Net::alone()
    });
    press(&mut cx, "work-limits");
    cx.host().never::<Submit<Valset>>();
    press(&mut cx, "network-no-limits");
    assert!(is_busy(&cx, "network-no-limits"));
    assert!(!is_busy(&cx, START), "nothing is sent from the fields");
    takes_submits(&cx, &held);
    cx.host().never::<Query<Valset>>();
    cx.host().answer_held::<Submit<Valset>>();
    cx.run_until_parked();
    assert!(is_busy(&cx, "network-no-limits"), "{:?}", cx.texts());
    valset_reads(&cx, held);
    cx.host().answer_held::<Query<Valset>>();
    cx.run_until_parked();
    reads(&cx, &["Work limits: None"]);
    has_none(&cx, &["network-no-limits"]);
    assert!(!is_busy(&cx, START));
}

#[test]
fn a_press_says_whom_it_asks_and_that_it_changes_at_once_where_enough_agreed_ahead() {
    let says = |agreed: &[u64]| {
        let mut cx = settings(Net {
            agreed: agreed.to_vec(),
            ..Net::default()
        });
        press(&mut cx, "block-time");
        cx
    };
    let some = "Nothing changes yet. You, Orthory and Sam each get a request in Approvals. Once it is approved, it happens by itself.";
    reads(&says(&[2, 3]), &[some]);
    let mut cx = says(&[2, 3, 4, 5]);
    let enough =
        "It happens at once, since Kevin, Mina, Orthory and Sam already agreed to what you ask.";
    reads(&cx, &[enough]);
    enter(&mut cx, "network-seconds", "2");
    press(&mut cx, START);
    assert_eq!(sent(&cx), [ask(seconds(2000))]);
    assert_eq!(cx.heard(), ["Sent: Save interval"]);
}

#[test]
fn a_press_starts_a_vote_and_the_setting_changes_once_enough_validators_agree() {
    let motion = seconds(500);
    let (mut cx, held) = settings_on_chain(Net::default());
    press(&mut cx, "block-time");
    let soon = "It changes for everyone at once, around 3:40 PM at the earliest.";
    reads(&cx, &[soon, "Ask"]);
    enter(&mut cx, "network-seconds", "0.5");
    press(&mut cx, START);
    assert_eq!(sent(&cx), [ask(motion.clone())]);
    reads(
        &cx,
        &[
            "Save interval: 0.5 seconds",
            "0 of 4 approved",
            YOURS,
            "1 second",
        ],
    );
    press(&mut cx, &format!("vote-approve-{}", id(&motion)));
    let request = format!("acme/approvals/{REQUEST}");
    assert!(visited(&cx).ends_with(&request), "{}", visited(&cx));
    approve(&mut cx, &held, &motion, &[0]);
    reads(
        &cx,
        &[
            "1 of 4 approved",
            "Waiting for Kevin, Mina, Orthory and Sam to approve. It happens by itself once enough have approved.",
        ],
    );
    assert!(!cx.has_text(YOURS), "{:?}", cx.texts());
    approve(&mut cx, &held, &motion, &[1, 2, 3]);
    reads(
        &cx,
        &[
            CHANGES_AT,
            "Now",
            "1 second",
            "From 3:40 PM",
            "0.5 seconds",
            "The validators agreed. It changes for everyone at once.",
        ],
    );
    assert!(!cx.has_text(say!(in_vote)), "{:?}", cx.texts());
    assert_eq!(sent(&cx).len(), 1, "no press of the page is a vote");
}

/// No row changes as it takes effect, so the page asks again as its block comes.
#[test]
fn a_value_that_waits_for_its_block_stands_on_an_open_page_as_that_block_comes() {
    let next = NextBlockTime {
        millis: 2000,
        from: EPOCH,
    };
    for is_read_again_before_it_hears in [false, true] {
        let (mut cx, held) = settings_on_chain(Net {
            block_time: Some((None, Some(next))),
            ..Net::default()
        });
        held.borrow_mut().block_time = Some((Some(2000), None));
        comes(&mut cx, EPOCH - 1, 0);
        reads(&cx, &[CHANGES_AT]);
        stands_unheard_at(&cx, EPOCH);
        if is_read_again_before_it_hears {
            reads_again_under_another_key(&mut cx);
        }
        comes(&mut cx, EPOCH, 0);
        reads(&cx, &["2 seconds"]);
    }
}

#[test]
fn a_time_a_setting_changes_at_moves_with_blocks_that_come_late() {
    let next = NextBlockTime {
        millis: 2000,
        from: EPOCH,
    };
    let mut cx = settings(Net {
        block_time: Some((None, Some(next))),
        ..Net::default()
    });
    let five_minutes = 5 * 60_000;
    comes(&mut cx, HEIGHT + 1, five_minutes);
    reads(&cx, &["Changes at 3:45 PM"]);
}

#[test]
fn the_only_validator_approves_what_they_started_too() {
    let (mut cx, held) = settings_on_chain(Net::alone());
    press(&mut cx, "network-to-votes");
    reads(
        &cx,
        &["1 validator · 3 computers · you approve its changes"],
    );
    press(&mut cx, "network-to-settings");
    press(&mut cx, "new-computers");
    press(&mut cx, "network-door-open");
    let motion = Motion::Door { open: true };
    assert_eq!(sent(&cx), [ask(motion.clone())]);
    reads(&cx, &["By invite", "0 of 1 approved", YOURS]);
    approve(&mut cx, &held, &motion, &[0]);
    reads(&cx, &["Open to anyone"]);
}

#[test]
fn a_vote_that_is_open_leads_to_its_own_page_and_keeps_no_one_from_proposing_another_value() {
    let minute = seconds(60_000);
    let mut cx = settings(waiting(&minute, &[1]));
    reads(&cx, &[say!(in_vote), "1 waiting"]);
    press(&mut cx, "block-time");
    reads(
        &cx,
        &["Save interval: 60 seconds", "Propose something else"],
    );
    press(&mut cx, &format!("vote-see-{}", id(&minute)));
    let page = format!("duck://wasabi-725bcad1/valset/vote/{}", id(&minute));
    assert_eq!(visited(&cx), page);
    enter(&mut cx, "network-seconds", "2");
    press(&mut cx, START);
    assert_eq!(sent(&cx), [ask(seconds(2000))]);
    reads(
        &cx,
        &["Save interval: 60 seconds", "Save interval: 2 seconds"],
    );
}

#[test]
fn what_is_in_a_vote_already_is_not_asked_for_again() {
    let mut cx = settings(waiting(&seconds(2000), &[1]));
    press(&mut cx, "block-time");
    enter(&mut cx, "network-seconds", "2");
    press(&mut cx, START);
    reads(&cx, &["Exactly this is waiting for approval already."]);
    let mut cx = settings(waiting(&Motion::Door { open: true }, &[1]));
    press(&mut cx, "new-computers");
    has_none(&cx, &["network-door-open"]);
    assert!(!cx.has_text("Propose something else"), "{:?}", cx.texts());
    assert!(sent(&cx).is_empty());
}

#[test]
fn who_joins_and_who_reads_are_each_turned_by_a_press() {
    let reading = |policy| Motion::Queries { policy };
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
            reading(QueryPolicy::Closed),
            "Only people here",
        ),
        (
            "reading",
            "network-reading-turn",
            reading(QueryPolicy::Signed),
            "Anyone",
        ),
    ];
    let (mut cx, held) = settings_on_chain(Net {
        protocol: CLOSED,
        ..Net::alone()
    });
    let mut asked = Vec::new();
    for (row, id, motion, reads_now) in turns {
        press(&mut cx, row);
        press(&mut cx, id);
        approve(&mut cx, &held, &motion, &[0]);
        asked.push(ask(motion));
        assert_eq!(sent(&cx), asked);
        reads(&cx, &[reads_now]);
        press(&mut cx, BACK);
    }
}

#[test]
fn a_network_only_its_people_read_says_what_stays_open_and_takes_computers_by_invite_alone() {
    let mut cx = settings(Net {
        protocol: CLOSED,
        reading: QueryPolicy::Closed,
        ..Net::alone()
    });
    press(&mut cx, "reading");
    let read = "People with an account here and this workspace’s computers read what is here. New people and new computers come in by invite only.";
    reads(
        &cx,
        &["Only people here", read, "Still open to people here"],
    );
    press(&mut cx, BACK);
    press(&mut cx, "new-computers");
    reads(&cx, &["By invite"]);
    has_none(&cx, &["network-door-open", "network-door-shut"]);
}

#[test]
fn only_people_here_waits_for_the_rules_every_computer_enforces_it_by() {
    let mut cx = settings(Net {
        protocol: CLOSED - 1,
        ..Net::alone()
    });
    press(&mut cx, "reading");
    has_none(&cx, &["network-reading-turn"]);
    let waits = "It stays as it was set when this workspace began. Changing it needs the newer rules that Core in Software begins.";
    reads(&cx, &["Anyone", waits]);
}

#[test]
fn a_vote_that_opens_a_closed_network_says_that_a_key_is_needed() {
    let signed = Motion::Queries {
        policy: QueryPolicy::Signed,
    };
    let mut cx = settings(Net {
        reading: QueryPolicy::Closed,
        ..waiting(&signed, &[1])
    });
    press(&mut cx, "reading");
    reads(&cx, &["Reading: Anyone with a key"]);
}

#[test]
fn a_vote_between_the_two_ways_anyone_reads_says_what_it_changes() {
    let open = Motion::Queries {
        policy: QueryPolicy::Open,
    };
    let mut cx = settings(waiting(&open, &[1]));
    press(&mut cx, "reading");
    reads(&cx, &["Reading: Anyone, without a key too"]);
}

#[test]
fn the_most_computers_and_the_work_limits_take_what_is_entered() {
    let mut cx = settings(Net::alone());
    press(&mut cx, "computer-limit");
    enter(&mut cx, "network-members", "40");
    press(&mut cx, START);
    press(&mut cx, BACK);
    press(&mut cx, "work-limits");
    has_none(&cx, &["network-no-limits"]);
    enter(&mut cx, "network-run-work", "900");
    enter(&mut cx, "network-run-memory", "128");
    enter(&mut cx, "network-block-work", "1,000");
    press(&mut cx, START);
    let limits = valset::Limits {
        fuel: 900_000_000,
        memory_bytes: 128 << 20,
        block_fuel: 1_000_000_000,
    };
    let asked = [
        Voted::MemberCap { members: 40 },
        Voted::Limits(Some(limits)),
    ];
    let asked: Vec<Op> = asked.map(|setting| ask(Motion::Setting(setting))).into();
    assert_eq!(sent(&cx), asked);
    reads(
        &cx,
        &["Work limits: 900 million steps and 128 MB a run, 1,000 million steps a save"],
    );
}

#[test]
fn the_memory_for_preparing_an_update_waits_for_its_rules_and_then_takes_an_entry() {
    let mut cx = settings(Net::alone());
    press(&mut cx, "preparing-updates");
    has_none(&cx, &[START]);
    reads(&cx, &["1,024 MB"]);
    let mut cx = settings(Net {
        protocol: PREPARED,
        ..Net::alone()
    });
    press(&mut cx, "preparing-updates");
    for entry in ["0", "a lot"] {
        enter(&mut cx, "network-preparing-memory", entry);
        press(&mut cx, START);
        reads(&cx, &["Memory takes a whole number, 1 or more."]);
    }
    enter(&mut cx, "network-preparing-memory", "2,048");
    press(&mut cx, START);
    let bytes = 2048 << 20;
    let motion = Motion::Setting(Voted::PreparationMemory { bytes });
    assert_eq!(sent(&cx), [ask(motion)]);
    reads(&cx, &["Preparing updates: 2,048 MB"]);
}

#[test]
fn a_row_says_what_one_run_may_use_and_its_page_what_a_block_may_too() {
    let limits = valset::Limits {
        fuel: 2_000_000_000,
        memory_bytes: 256 << 20,
        block_fuel: 10_000_000_000,
    };
    let mut cx = settings(Net {
        limits: Some((Some(limits), None)),
        ..Net::alone()
    });
    let whole = "2,000 million steps and 256 MB a run, 10,000 million steps a save";
    let short = "2,000 million steps, 256 MB";
    assert_eq!(under(&cx, "Work limits")[0], short);
    assert!(!cx.has_text(whole), "{:?}", cx.texts());
    press(&mut cx, "work-limits");
    assert!(!cx.has_text(short));
    reads(&cx, &[whole]);
}

#[test]
fn limits_that_stand_can_be_taken_away() {
    let mut cx = settings(Net {
        limits: Some((Some(valset::Limits::LEAST), None)),
        ..Net::alone()
    });
    press(&mut cx, "work-limits");
    press(&mut cx, "network-no-limits");
    assert_eq!(sent(&cx), [ask(Motion::Setting(Voted::Limits(None)))]);
    reads(&cx, &["Work limits: None"]);
}

#[test]
fn what_cannot_be_read_as_a_value_is_said_and_not_sent() {
    let mut cx = settings(Net::alone());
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
        press(&mut cx, START);
        reads(&cx, &[says]);
        press(&mut cx, BACK);
    }
    assert!(sent(&cx).is_empty());
}

#[test]
fn a_setting_whose_rules_have_not_begun_says_what_it_waits_for() {
    let mut cx = settings(Net {
        protocol: RUNNING,
        ..Net::default()
    });
    let waits = "It stays as it was set when this workspace began. Changing it needs the newer rules that Core in Software begins.";
    for row in ["computer-limit", "block-time", "work-limits"] {
        press(&mut cx, row);
        reads(&cx, &[waits]);
        has_none(&cx, &[START]);
        press(&mut cx, "network-to-software");
        assert!(visited(&cx).ends_with("/software"));
        press(&mut cx, BACK);
    }

    press(&mut cx, "new-computers");
    assert!(cx.find("network-door-open").is_some(), "{:?}", cx.texts());
}

#[test]
fn a_valset_too_old_to_say_leaves_what_it_can_say() {
    let mut cx = settings(Net {
        door: None,
        cap: None,
        block_time: None,
        limits: None,
        preparing: None,
        ..Net::default()
    });
    reads(&cx, &["Anyone", "Not known"]);
    press(&mut cx, "block-time");
    let first = "The part of this workspace that counts approvals is from before this could be changed. Update Operations in Software first.";
    reads(&cx, &[first]);
    press(&mut cx, BACK);
    press(&mut cx, "new-computers");
    for id in ["network-door-open", "network-door-shut"] {
        assert!(cx.find(id).is_some(), "{id}: {:?}", cx.texts());
    }
}

#[test]
fn whoever_has_an_account_starts_a_vote_and_a_reader_without_one_is_told_who_can() {
    let mut cx = settings(Net {
        voices: 0,
        ..Net::default()
    });
    press(&mut cx, "network-to-votes");
    reads(&cx, &["5 validators · 11 computers"]);
    press(&mut cx, "network-to-settings");
    press(&mut cx, "new-computers");
    press(&mut cx, "network-door-open");
    assert_eq!(sent(&cx), [ask(Motion::Door { open: true })]);
    assert!(!cx.has_text(YOURS), "{:?}", cx.texts());
    let mut cx = settings(Net {
        voices: 0,
        account: None,
        ..Net::default()
    });
    for row in ["new-computers", "block-time"] {
        press(&mut cx, row);
        reads(
            &cx,
            &["Only someone with an account here can ask for this."],
        );
        has_none(&cx, &["network-door-open", "network-seconds", START]);
        press(&mut cx, BACK);
    }
}

#[test]
fn a_setting_gets_a_page_of_its_own_on_both_screens() {
    for touch in [true, false] {
        let mut cx = settings(Net {
            touch,
            ..Net::alone()
        });
        has_none(&cx, &["network-pane-page"]);
        press(&mut cx, "new-computers");
        assert!(cx.find("network-pane-page").is_some(), "{:?}", cx.texts());
        let texts = cx.texts();
        let named = texts.iter().filter(|text| *text == "New computers");
        assert_eq!(named.count(), 1, "its head alone names it: {texts:?}");
        press(&mut cx, "network-door-open");
        assert_eq!(sent(&cx), [ask(Motion::Door { open: true })]);
    }
}

#[test]
fn what_the_reader_declines_on_the_apps_card_leaves_the_setting_as_it_stood() {
    let mut cx = settings(Net::alone());
    press(&mut cx, "new-computers");
    let stood = cx.texts();
    cx.host()
        .refuse::<Submit<valset::Valset>>(refusal::CONSENT_REFUSED, "the person did not confirm");
    press(&mut cx, "network-door-open");
    assert_eq!(cx.texts(), stood);
    assert!(!is_busy(&cx, "network-door-open"));
}

#[test]
fn a_page_already_open_follows_what_others_change() {
    let (mut cx, held) = settings_on_chain(Net::default());
    press(&mut cx, "block-time");
    held.borrow_mut().waiting = vec![waits(&seconds(2000), vec![node_key(1)])];
    cx.host().stand::<valset::Valset>().moved();
    cx.run_until_parked();
    reads(&cx, &["1 of 4 approved", "Save interval: 2 seconds"]);
}
