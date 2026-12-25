//! Whether agents here open web pages: turned off and on by the vote, and what each way waits for.
use abi::role::halo::Capability as Grant;
use egress_contract as egress;
use halo_contract as halo;
use valset::{Motion, Op};
use view::testing::TestAppContext;

use super::host::*;

const GO: &str = "network-agree-web";

fn role(role: &str, op: Vec<u8>) -> Motion {
    Motion::Role {
        role: role.into(),
        op,
    }
}

fn switched(servers: egress::Servers) -> Motion {
    let op = egress::Op::Servers {
        service: egress::HTTP.into(),
        servers,
    };
    role(abi::role::EGRESS, abi::encode(&op))
}

fn offers_http() -> Motion {
    let op = halo::Op::ChangeOptional {
        program: egress::PROGRAM.into(),
        add: vec![Grant::Http],
        remove: Vec::new(),
    };
    role(abi::role::HALO, abi::encode(&op))
}

fn shows(web: Web, net: Net) -> TestAppContext {
    let mut cx = open(Net {
        web: Some(web),
        ..net
    });
    press(&mut cx, "web-access");
    cx
}

#[test]
fn the_only_validator_turns_web_access_off_and_on_again() {
    let mut cx = shows(Web::on(), Net::alone());
    let services = "Services someone registered still reach the web. Taking a computer’s web permission away on the Nodes page stops them there.";
    reads(
        &cx,
        &[
            "Agents here can open public web pages.",
            services,
            "Turn off",
        ],
    );
    press(&mut cx, GO);
    let off = Op::Vote(switched(egress::Servers::Nobody));
    assert_eq!(sent(&cx), std::slice::from_ref(&off));
    reads(
        &cx,
        &["Agents here cannot open public web pages.", "Turn on"],
    );
    press(&mut cx, GO);
    let on = Op::Vote(switched(egress::Servers::Anyone));
    assert_eq!(sent(&cx), [off, on]);
    reads(&cx, &["Turn off"]);
}

#[test]
fn turning_it_on_first_votes_egress_what_its_code_asks_a_node_for() {
    let unoffered = Web {
        offered: false,
        ..Web::off()
    };
    let chosen_alone = Web {
        offered: false,
        served: false,
        ..Web::on()
    };
    let both = vec![offers_http(), switched(egress::Servers::Anyone)];
    for (web, motions) in [(unoffered, both), (chosen_alone, vec![offers_http()])] {
        let mut cx = shows(web, Net::alone());
        let allows = "Let ducktape-industries/egress, on a node whose owner also allows it, call out to the web";
        reads(&cx, &[allows, "Turn on"]);
        press(&mut cx, GO);
        let votes: Vec<Op> = motions.into_iter().map(Op::Vote).collect();
        assert_eq!(sent(&cx), votes);
        reads(&cx, &["Turn off"]);
    }
}

#[test]
fn an_open_vote_to_turn_it_off_is_agreed_with_and_taken_back() {
    let motion = switched(egress::Servers::Nobody);
    let mut cx = shows(
        Web::on(),
        Net {
            waiting: vec![waits(&motion, vec![node_key(1)])],
            ..Net::default()
        },
    );
    reads(&cx, &["1 of 4 votes", "Kevin. 3 more needed"]);
    press(&mut cx, GO);
    assert_eq!(sent(&cx), [joined(motion.clone())]);
    press(&mut cx, "network-take-back-web");
    assert_eq!(sent(&cx)[1..], [Op::Unvote(motion)]);
    reads(&cx, &["Kevin. 3 more needed"]);
}

#[test]
fn web_access_no_computer_answers_for_says_so_until_one_does() {
    let (mut cx, held) = on_chain(Net {
        web: Some(Web {
            served: false,
            ..Web::on()
        }),
        ..Net::alone()
    });
    press(&mut cx, "web-access");
    reads(&cx, &["Needs a node", "Turn off"]);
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
            "Egress, which opens web pages for agents here, is too old for this. Update it in Apps first.",
        ),
        (
            newer,
            "Egress asks for something this page is too old to name, so web access cannot be turned on from here. Update Validators in Apps first.",
        ),
    ] {
        let web = Web {
            offered: false,
            states,
            ..Web::off()
        };
        let mut cx = shows(web, Net::alone());
        reads(&cx, &[says]);
        has_none(&cx, &[GO]);
        press(&mut cx, "network-to-apps");
        assert!(visited(&cx).ends_with("ducktape-industries/updates"));
    }
}

#[test]
fn a_reader_without_a_vote_sees_how_it_stands_and_who_decides() {
    let cx = shows(
        Web::on(),
        Net {
            voices: 0,
            ..Net::default()
        },
    );
    reads(
        &cx,
        &["Agents here can open public web pages.", "Who decides"],
    );
    has_none(&cx, &[GO]);
}
