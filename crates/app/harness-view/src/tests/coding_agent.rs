//! An agent whose turns a program does on its person's own computer stands on every screen as one that
//! accounts answer does. Where nobody takes its turns it says why in that program's words, and leads to
//! no accounts, which would mend nothing. What is said of a conversation goes by that one alone, since
//! one that began may go on where no new one does.
use super::failing::{at_rest, failing};
use super::roster::on_a_phone;
use super::setup::{open_setup, pinned};
use super::*;

pub(super) const UNTAKEN: &str =
    "Eddy has approved no command yet that starts Scout, so the message waits there";

pub(super) fn run_by_a_program(mut net: Net) -> Net {
    for setup in &mut net.setups {
        if let Configured::Provided { provider, .. } = &mut setup.configured {
            *provider = TAKES_TURNS.into();
        }
    }
    net.serving.clear();
    net
}

fn untaken(net: Net) -> Net {
    Net {
        untaken: Some(UNTAKEN),
        ..run_by_a_program(net)
    }
}

fn in_a_window(net: Net) -> (TestAppContext, Shared) {
    seated(net, EDDY)
}

type Made = fn() -> Net;

const LISTED: [fn(Net) -> (TestAppContext, Shared); 2] = [in_a_window, on_a_phone];

#[test]
fn it_rests_works_and_stops_on_the_list_as_an_agent_of_any_account_does() {
    let resting = || at_rest(Vec::new());
    let stopped = || at_rest(vec![failing(7, 2)]);
    let each: [(&str, Made); 3] = [
        ("Idle", resting),
        ("Working", Net::default),
        ("Stuck", stopped),
    ];
    for listed in LISTED {
        for (state, net) in each {
            let (by_an_account, _) = listed(net());
            assert!(by_an_account.has_text(state), "{state}");
            let (by_a_program, _) = listed(run_by_a_program(net()));
            assert_eq!(by_a_program.texts(), by_an_account.texts(), "{state}");
        }
    }
}

#[test]
fn its_pages_say_nothing_of_accounts_while_its_turns_are_taken() {
    for listed in LISTED {
        let (mut cx, _) = listed(run_by_a_program(Net::default()));
        presses(&mut cx, &["agent-12", "agent-tab-conversations"]);
        assert!(cx.find("agent-unserved").is_none(), "{:?}", cx.texts());
        presses(&mut cx, &["thread-7"]);
        opens_its_usage(&mut cx);
        assert!(cx.find("thread-unserved").is_none(), "{:?}", cx.texts());
        assert!(cx.has_text("Working"), "{:?}", cx.texts());
    }
}

fn whose_closing_ends(closing_ends: Option<bool>) -> Net {
    run_by_a_program(Net {
        closing_ends,
        ..Net::default()
    })
}

#[test]
fn it_stays_open_until_its_conversation_is_closed_where_that_ends_it() {
    const STAYS: &str = "Scout stays open between messages, and so does what it started, until this conversation is closed.";
    for listed in LISTED {
        for closing_ends in [Some(true), Some(false), None] {
            let (mut cx, _) = listed(whose_closing_ends(closing_ends));
            presses(
                &mut cx,
                &["agent-12", "agent-tab-conversations", "thread-7"],
            );
            opens_its_usage(&mut cx);
            let says_so = cx.has_text(STAYS);
            assert_eq!(says_so, closing_ends == Some(true), "{:?}", cx.texts());
        }
    }
}

#[test]
fn who_closes_its_conversation_reads_that_it_remembers_and_whether_what_it_left_running_ends() {
    let remembers =
        "Close this conversation? The next message opens it again, and Scout still remembers it.";
    let ends = format!("{remembers} What Scout left running ends.");
    for (closing_ends, asks) in [(Some(true), ends.as_str()), (Some(false), remembers)] {
        let (mut cx, _) = in_a_window(whose_closing_ends(closing_ends));
        presses(
            &mut cx,
            &["agent-12", "agent-tab-conversations", "thread-7"],
        );
        opens_its_usage(&mut cx);
        presses(&mut cx, &["thread-close"]);
        assert!(cx.has_text(asks), "{:?}", cx.texts());
    }
}

#[test]
fn one_nobody_can_start_says_why_and_leads_to_no_accounts_until_somebody_can() {
    for listed in LISTED {
        let (mut cx, shared) = listed(untaken(Net::default()));
        assert!(cx.has_text("Can't answer"), "{:?}", cx.texts());
        assert!(cx.has_text(UNTAKEN), "{:?}", cx.texts());
        presses(&mut cx, &["agent-12", "agent-tab-conversations"]);
        assert!(cx.find("agent-unserved").is_some(), "{:?}", cx.texts());
        assert!(cx.has_text(UNTAKEN), "{:?}", cx.texts());
        assert!(cx.find("agent-unserved-models").is_none());
        presses(&mut cx, &["thread-7"]);
        opens_its_usage(&mut cx);
        assert!(cx.find("thread-unserved").is_some(), "{:?}", cx.texts());
        assert!(cx.has_text("Can't answer"), "{:?}", cx.texts());
        assert!(cx.find("thread-unserved-models").is_none());
        shared.borrow_mut().untaken = None;
        cx.host().stand::<harness::Harness>().moved();
        cx.run_until_parked();
        assert!(cx.find("thread-unserved").is_none(), "{:?}", cx.texts());
        assert!(cx.has_text("Working"), "{:?}", cx.texts());
    }
}

#[test]
fn one_that_goes_on_where_no_new_one_begins_reads_as_at_work_until_it_rests() {
    for listed in LISTED {
        let net = Net {
            begun: vec![7],
            ..untaken(Net::default())
        };
        let (mut cx, shared) = listed(net);
        assert_eq!(written(&cx, "agent-12-state"), ["Working"]);
        assert_eq!(written(&cx, "agent-24-state"), ["Can't answer"]);
        shared.borrow_mut().threads[0].asking = Asking::Idle;
        cx.host().stand::<harness::Harness>().moved();
        cx.run_until_parked();
        assert_eq!(written(&cx, "agent-12-state"), ["Can't answer"]);
        presses(&mut cx, &["agent-12", "agent-tab-conversations"]);
        assert!(cx.find("agent-unserved").is_some(), "{:?}", cx.texts());
        presses(&mut cx, &["thread-7"]);
        opens_its_usage(&mut cx);
        assert_eq!(written(&cx, "thread-state"), ["Idle"]);
        assert!(cx.find("thread-unserved").is_none(), "{:?}", cx.texts());
        shared.borrow_mut().begun.clear();
        cx.host().stand::<harness::Harness>().moved();
        cx.run_until_parked();
        assert_eq!(written(&cx, "thread-state"), ["Can't answer"]);
        assert!(cx.find("thread-unserved").is_some(), "{:?}", cx.texts());
    }
}

#[test]
fn one_whose_accounts_are_ready_and_not_asked_says_why_and_leads_to_none() {
    let why = "anthropic is called by acme/calls-anthropic here, and not by acme/calls-it-too";
    for listed in LISTED {
        let (mut cx, _) = listed(Net {
            untaken: Some(why),
            ..Net::default()
        });
        assert_eq!(written(&cx, "agent-12-state"), ["Can't answer"]);
        assert!(cx.has_text(why), "{:?}", cx.texts());
        presses(&mut cx, &["agent-12"]);
        assert!(cx.find("agent-unserved").is_some(), "{:?}", cx.texts());
        assert!(cx.has_text(why), "{:?}", cx.texts());
        assert!(cx.find("agent-unserved-models").is_none());
    }
}

#[test]
fn its_setup_misses_no_account_of_what_its_file_names() {
    let (mut cx, _) = seated(run_by_a_program(pinned()), EDDY);
    files_take(&cx);
    open_setup(&mut cx);
    assert!(cx.find("setup-provider-unheld").is_none());
    let said = cx.find("setup-provider-no-account");
    assert!(said.is_some(), "{:?}", cx.texts());
}
