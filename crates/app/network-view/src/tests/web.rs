//! Whether agents here open web pages: the vote that turns it off and on, and what each way waits for.
use abi::role::halo::Capability as Grant;
use egress_contract as egress;
use valset::{Motion, Op, Part};
use view::testing::TestAppContext;

use super::host::*;

const TURN: &str = "network-web-turn";
const ALLOWS: &str =
    "Let ducktape-industries/egress, on a node whose owner also allows it, call out to the web.";

fn switched(servers: egress::Servers) -> Part {
    let op = egress::Op::Servers {
        service: egress::HTTP.into(),
        servers,
    };
    part(abi::role::EGRESS, abi::encode(&op))
}

fn offers_http() -> Part {
    let op = halo::Op::ChangeOptional {
        program: egress::PROGRAM.into(),
        add: vec![Grant::Http],
        remove: Vec::new(),
    };
    part(abi::role::HALO, abi::encode(&op))
}

fn shows(web: Web, net: Net) -> TestAppContext {
    shows_on_chain(web, net).0
}

fn shows_on_chain(web: Web, net: Net) -> (TestAppContext, Held) {
    let (mut cx, held) = settings_on_chain(Net {
        web: Some(web),
        ..net
    });
    press(&mut cx, "web-access");
    (cx, held)
}

#[test]
fn web_access_is_turned_off_and_on_again_by_a_vote_each() {
    let (mut cx, held) = shows_on_chain(Web::on(), Net::alone());
    let services = "Services someone registered still reach the web. Taking a computer’s web permission away on the Nodes page stops them there.";
    reads(
        &cx,
        &[
            "Agents here can open public web pages.",
            services,
            "Start a vote to turn it off",
        ],
    );
    press(&mut cx, TURN);
    let off = switched(egress::Servers::Nobody).motion();
    assert_eq!(sent(&cx), [ask(off.clone())]);
    reads(&cx, &["Web access: Off", "0 of 1 agreed"]);
    has_none(&cx, &[TURN]);
    approve(&mut cx, &held, &off, &[0]);
    reads(
        &cx,
        &[
            "Agents here cannot open public web pages.",
            "Start a vote to turn it on",
        ],
    );
    press(&mut cx, TURN);
    let on = switched(egress::Servers::Anyone).motion();
    assert_eq!(sent(&cx)[1..], [ask(on.clone())]);
    approve(&mut cx, &held, &on, &[0]);
    reads(&cx, &["Start a vote to turn it off"]);
}

#[test]
fn turning_it_on_gives_egress_what_its_code_asks_a_node_for_and_says_so_to_who_approves() {
    let unoffered = Web {
        offered: false,
        ..Web::off()
    };
    let chosen_alone = Web {
        offered: false,
        served: false,
        ..Web::on()
    };
    let both = Motion::Together(vec![offers_http(), switched(egress::Servers::Anyone)]);
    for (web, motion) in [(unoffered, both), (chosen_alone, offers_http().motion())] {
        let (mut cx, held) = shows_on_chain(web, Net::alone());
        reads(&cx, &[ALLOWS, "Start a vote to turn it on"]);
        press(&mut cx, TURN);
        let asked = Op::Ask {
            motion: motion.clone(),
            note: ALLOWS.into(),
        };
        assert_eq!(sent(&cx), [asked]);
        reads(&cx, &["0 of 1 agreed"]);
        has_none(&cx, &[TURN]);
        approve(&mut cx, &held, &motion, &[0]);
        reads(&cx, &["Start a vote to turn it off"]);
    }
}

#[test]
fn a_vote_others_opened_to_turn_it_off_stands_in_place_of_the_press() {
    let motion = switched(egress::Servers::Nobody).motion();
    let cx = shows(
        Web::on(),
        Net {
            waiting: vec![waits(&motion, vec![node_key(1)])],
            asked: vec![request(&motion, 2, &[READER, 3, 4, 5])],
            ..Net::default()
        },
    );
    reads(
        &cx,
        &[
            "Web access: Off",
            "1 of 4 agreed",
            "This waits for your approval.",
        ],
    );
    has_none(&cx, &[TURN]);
}

#[test]
fn web_access_no_computer_answers_for_says_so_until_one_does() {
    let unserved = Web {
        served: false,
        ..Web::on()
    };
    let (mut cx, held) = shows_on_chain(unserved, Net::alone());
    reads(
        &cx,
        &[
            "Needs a node",
            "Open Egress in Software",
            "Start a vote to turn it off",
        ],
    );
    held.borrow_mut().web = Some(Web::on());
    cx.host().stand::<egress::Contract>().moved();
    cx.run_until_parked();
    assert!(!cx.has_text("Needs a node"), "{:?}", cx.texts());
}

#[test]
fn an_egress_too_old_or_too_new_for_the_page_names_what_to_update() {
    let older: &'static [Grant] = &[];
    let newer: &'static [Grant] = &[Grant::Http, Grant::Other(200)];
    for (states, says) in [
        (
            older,
            "Egress, which opens web pages for agents here, is too old for this. Update it in Software first.",
        ),
        (
            newer,
            "Egress asks for something this page is too old to name, so web access cannot be turned on from here. Update Operations in Software first.",
        ),
    ] {
        let web = Web {
            offered: false,
            states,
            ..Web::off()
        };
        let mut cx = shows(web, Net::alone());
        reads(&cx, &[says]);
        has_none(&cx, &[TURN]);
        press(&mut cx, "network-to-software");
        assert!(visited(&cx).ends_with("ducktape-industries/updates"));
    }
}

#[test]
fn a_reader_without_an_account_sees_how_it_stands_and_who_can_change_it() {
    let cx = shows(
        Web::on(),
        Net {
            voices: 0,
            account: None,
            ..Net::default()
        },
    );
    reads(
        &cx,
        &[
            "Agents here can open public web pages.",
            "Only someone with an account here can start a vote.",
        ],
    );
    has_none(&cx, &[TURN]);
}
