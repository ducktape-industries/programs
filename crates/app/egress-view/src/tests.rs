//! Whether agents here open web pages: the vote that turns it off and on, and what each way waits for.
use std::cell::RefCell;
use std::rc::Rc;

use ::egress::Egress as WebProgram;
use abi::open::Open;
use abi::role;
use egress_contract::{self as egress, Contract as Egress, Servers};
use halo_role::{self as halo, Capability as Grant};
use program::{Program, requires};
use programs_role::{self as programs, Contract as Programs};
use setting_view::testing::{
    self, Held as Voting, Votes, asked, has_none, hears, key, page, part, passes, press, reads,
    seated,
};
use validators_role::{Contract as Validators, Motion, Op, Part};
use view::methods::{
    BlobSection, Description, FrameLayout, Framing, FramingGiven, LinkVisit, ProgramDescribe,
    Sectioned, Submit,
};
use view::prelude::*;
use view::testing::TestAppContext;

use crate::WebAccess;

const SOFTWARE: &str = "acme/software";
const TURN: &str = "web-turn";
const ALLOWS: &str = "Let ducktape-industries/egress, on a computer whose owner also allows it, call out to the web.";

type Held = Rc<RefCell<Web>>;

/// How the web stands: whether a node serves it, whom the vote let answer, whether halo offers egress the grant, and what
/// egress's running code states.
#[derive(Clone)]
struct Web {
    served: bool,
    servers: Option<Servers>,
    offered: bool,
    states: &'static [Grant],
}

impl Web {
    fn on() -> Self {
        Self {
            served: true,
            servers: Some(Servers::Anyone),
            offered: true,
            states: &[Grant::Http],
        }
    }

    fn off() -> Self {
        Self {
            served: false,
            servers: Some(Servers::Nobody),
            ..Self::on()
        }
    }

    fn egress(&self, query: egress::Query) -> egress::Reply {
        match query {
            egress::Query::ServingPage { page: asked, .. } => {
                let (keys, next) = match (self.served, asked.after.as_deref()) {
                    (false, _) => (Vec::new(), None),
                    (true, None) => (Vec::new(), Some(vec![1])),
                    (true, Some([1])) => (vec![key(0)], Some(vec![2])),
                    (true, Some(after)) => panic!("a node was named before {after:?}"),
                };
                egress::Reply::ServingPage(egress::PageResponse { next, ..page(keys) })
            }
            egress::Query::Servers { .. } => egress::Reply::Servers(self.servers.clone()),
            other => panic!("unexpected query: {other:?}"),
        }
    }

    fn halo(&self, query: halo::Query) -> halo::Reply {
        match query {
            halo::Query::Permits {
                programs,
                node: None,
            } => {
                assert_eq!(programs, [egress::PROGRAM]);
                let stands = halo::Permitted {
                    grants: halo::Grants {
                        grants: vec![Grant::Submit],
                        targets: Vec::new(),
                    },
                    optional: self.offered.then_some(Grant::Http).into_iter().collect(),
                    ..halo::Permitted::default()
                };
                halo::Reply::Permits(vec![Some(Open::of(&stands))])
            }
            other => panic!("unexpected query: {other:?}"),
        }
    }

    fn section(&self) -> Option<Vec<u8>> {
        let stated = requires::Stated {
            halo: Some(requires::StatedHalo {
                grants: vec![Grant::Submit],
                targets: Vec::new(),
                optional: self.states.to_vec(),
            }),
            ..requires::Stated::default()
        };
        (!self.states.is_empty()).then(|| requires::write(&stated))
    }

    /// What the parts of a vote that passed do.
    fn takes(&mut self, motion: &Motion) {
        for motion in vote_view::open::motions(motion) {
            let Motion::Role { role, op } = motion else {
                panic!("the page asks two roles alone: {motion:?}")
            };
            if role == role::HALO {
                self.offered = true;
                continue;
            }
            let op = abi::decode::<egress::Op>(&op).expect("an egress op");
            let egress::Op::Servers { servers, .. } = op else {
                panic!("not the web's switch: {op:?}")
            };
            self.served = servers != Servers::Nobody;
            self.servers = Some(servers);
        }
    }
}

fn switched(servers: Servers) -> Part {
    let op = egress::Op::Servers {
        service: egress::HTTP.into(),
        servers,
    };
    part(role::EGRESS, abi::encode(&op))
}

fn offers_http() -> Part {
    let op = halo::Op::Permit {
        program: egress::PROGRAM.into(),
        add: halo::Grants::default(),
        optional: vec![Grant::Http],
    };
    part(role::HALO, abi::encode(&op))
}

fn shows(web: Web, votes: Votes) -> (TestAppContext, Held, Voting) {
    let mut cx = TestAppContext::new();
    let held = Rc::new(RefCell::new(web));
    cx.host().fills(software_trait::NAME, Some(SOFTWARE));
    cx.host().handle::<Query<Programs>>(|query| match query {
        programs::Query::Program(program) => Ok(programs::Reply::Program {
            height: 1,
            entry: Some(programs::Entry {
                program,
                code: abi::BlobId::Sha256([1; 32]),
                params: Vec::new(),
            }),
        }),
        other => panic!("unexpected query: {other:?}"),
    });
    let web = held.clone();
    cx.host()
        .handle::<Query<Egress>>(move |query| Ok(web.borrow().egress(query)));
    let web = held.clone();
    cx.host()
        .handle::<Query<halo::Contract>>(move |query| Ok(web.borrow().halo(query)));
    let web = held.clone();
    cx.host().handle::<BlobSection>(move |_| {
        let section = web.borrow().section();
        Ok(Some(Sectioned { section }))
    });
    cx.host()
        .handle::<ProgramDescribe>(|_| Ok(Some(Description::default())));
    let voting = testing::answers(&cx, votes);
    cx.open::<WebAccess>();
    seated(&mut cx, &voting);
    (cx, held, voting)
}

#[test]
fn web_access_is_turned_off_and_on_again_by_a_vote_each() {
    let (mut cx, held, votes) = shows(Web::on(), Votes::alone());
    let services = "Services someone registered still reach the web. Taking a computer’s web permission away on the Computers page stops them there.";
    reads(
        &cx,
        &[
            "Web access",
            "Agents here can open public web pages.",
            services,
            "Ask to turn it off",
        ],
    );
    press(&mut cx, TURN);
    let off = switched(Servers::Nobody).motion();
    assert_eq!(asked(&cx), std::slice::from_ref(&off));
    hears(&cx, "Asked for approval: Web access");
    reads(&cx, &["Request to turn web access off", "0 of 1 approved"]);
    has_none(&cx, &[TURN]);
    passes(&mut cx, &votes, &off, || held.borrow_mut().takes(&off));
    reads(
        &cx,
        &[
            "Agents here cannot open public web pages.",
            "Ask to turn it on",
        ],
    );
    press(&mut cx, TURN);
    let on = switched(Servers::Anyone).motion();
    assert_eq!(&asked(&cx)[1..], std::slice::from_ref(&on));
    passes(&mut cx, &votes, &on, || held.borrow_mut().takes(&on));
    reads(&cx, &["Ask to turn it off"]);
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
    let both = Motion::Together(vec![offers_http(), switched(Servers::Anyone)]);
    let one = "Request to turn web access on";
    let more = "Request to turn web access on, with 1 other change";
    let offered = offers_http().motion();
    for (web, motion, title) in [(unoffered, both, more), (chosen_alone, offered, one)] {
        let (mut cx, held, votes) = shows(web, Votes::alone());
        reads(&cx, &[ALLOWS, "Ask to turn it on"]);
        press(&mut cx, TURN);
        let ask = Op::Propose {
            motion: motion.clone(),
            note: ALLOWS.into(),
            from: None,
        };
        assert_eq!(cx.host().requests::<Submit<Validators>>(), [ask]);
        reads(&cx, &[title, "0 of 1 approved"]);
        has_none(&cx, &[TURN]);
        passes(&mut cx, &votes, &motion, || {
            let mut web = held.borrow_mut();
            web.takes(&motion);
            web.served = true;
        });
        reads(&cx, &["Ask to turn it off"]);
    }
}

#[test]
fn a_vote_others_opened_to_turn_it_off_stands_in_place_of_the_press() {
    let off = switched(Servers::Nobody).motion();
    let (cx, _, _) = shows(Web::on(), Votes::waits_for(off));
    reads(
        &cx,
        &[
            "Request to turn web access off",
            "1 of 4 approved",
            "This waits for your approval.",
        ],
    );
    has_none(&cx, &[TURN]);
}

#[test]
fn a_vote_for_another_op_of_egress_is_not_told_as_the_webs() {
    let op = egress::Op::Unregister {
        service: "weather".into(),
    };
    let other = part(role::EGRESS, abi::encode(&op)).motion();
    let (cx, _, _) = shows(Web::on(), Votes::waits_for(other));
    assert!(!cx.has_text("1 of 4 approved"), "{:?}", cx.texts());
    assert!(cx.find(TURN).is_some(), "{:?}", cx.texts());
}

#[test]
fn web_access_no_computer_answers_for_says_so_until_one_does() {
    let unserved = Web {
        served: false,
        ..Web::on()
    };
    let nobody = "Web access is on, but no computer here answers for it yet. One that runs Web access with the web permission, and not for its owner alone, does.";
    let (mut cx, held, _) = shows(unserved, Votes::alone());
    let switch = WebProgram::ON_A_COMPUTER.expect("a switch on the computer’s page");
    assert_eq!(switch.title, WebAccess::NAME);
    reads(
        &cx,
        &[
            switch.title,
            nobody,
            "Open Web access in Software",
            "Ask to turn it off",
        ],
    );
    *held.borrow_mut() = Web::on();
    cx.host().stand::<Egress>().moved();
    cx.run_until_parked();
    assert!(!cx.has_text(nobody), "{:?}", cx.texts());
    has_none(&cx, &["to-egress"]);
}

#[test]
fn an_egress_too_old_or_too_new_for_the_page_names_what_to_update() {
    let older: &'static [Grant] = &[];
    let newer: &'static [Grant] = &[Grant::Http, Grant::Other(200)];
    for (states, says) in [
        (
            older,
            "Web access, which opens web pages for agents here, is too old for this. Update it in Software first.",
        ),
        (
            newer,
            "Web access asks for something this page is too old to name, so it cannot be turned on from here. Update it in Software first.",
        ),
    ] {
        let web = Web {
            offered: false,
            states,
            ..Web::off()
        };
        let (mut cx, _, _) = shows(web, Votes::alone());
        reads(&cx, &[says]);
        has_none(&cx, &[TURN]);
        press(&mut cx, "to-egress");
        let visits = cx.host().requests::<LinkVisit>();
        let visited = &visits.last().expect("a link was opened").link;
        let page = format!("/@{SOFTWARE}/{}", egress::PROGRAM);
        assert!(visited.ends_with(&page), "{visited}");
    }
}

#[test]
fn a_reader_without_an_account_sees_how_it_stands_and_who_can_change_it() {
    let nobody = Votes {
        account: None,
        ..Votes::of_five()
    };
    let (cx, _, _) = shows(Web::on(), nobody);
    reads(
        &cx,
        &[
            "Agents here can open public web pages.",
            "Only someone with an account here can ask for this.",
        ],
    );
    has_none(&cx, &[TURN]);
}

#[test]
fn a_screen_that_frames_it_names_it_so_it_does_not_itself() {
    let (mut cx, _, _) = shows(Web::on(), Votes::alone());
    cx.host().stream::<FramingGiven>().send(Framing {
        layout: FrameLayout::Fit,
        ..Framing::default()
    });
    cx.run_until_parked();
    has_none(&cx, &["setting-title"]);
    reads(&cx, &["Agents here can open public web pages."]);
}
