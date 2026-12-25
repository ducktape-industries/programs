//! How a request's link stands: on whom it waits as answers come in, and its outcome. And how many
//! wait on whoever reads what approvals says of itself.
use ::program::MockChain;
use ::store::glance::{GlanceMark, LinkGlances};
use ::store::standings::{LinkStandings, On, Stage, Standing, Tone};

use super::{ASKER, EDDY, ORTHORY, answer, ask, chain, probe, signed};
use crate::{Op, PROGRAM, PageRequest, Query, Reply, Target};

fn standing(chain: &MockChain, n: u64) -> Option<Standing> {
    let asked = Query::LinkStandings(LinkStandings {
        paths: vec![vec![n.to_string()]],
        page: PageRequest::default(),
    });
    let Reply::LinkStandings(page) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("a page of standings");
    };
    let (_, standing) = page.items.into_iter().next().expect("the path asked");
    standing
}

fn stage(chain: &MockChain, n: u64) -> Stage {
    standing(chain, n).expect("a request that moved").stage
}

fn over(word: &str, tone: Tone) -> Stage {
    Stage::Over {
        word: word.into(),
        tone,
    }
}

fn glance(chain: &MockChain, reader: u64) -> Option<String> {
    let asked = Query::LinkGlances(LinkGlances {
        paths: vec![Vec::new()],
        page: PageRequest::default(),
    });
    let answered = chain.query_as(signed(reader), PROGRAM, &asked).unwrap();
    let Reply::LinkGlances(page) = answered else {
        panic!("a page of glances");
    };
    let glance = page.items[0].1.as_ref()?.read().unwrap();
    assert_eq!(glance.mark, GlanceMark::Due);
    Some(glance.words)
}

#[test]
fn a_glance_counts_the_requests_that_still_wait_on_whoever_reads_it() {
    let chain = chain();
    assert_eq!(glance(&chain, ORTHORY), None);
    let n = ask(&chain, probe(), vec![ORTHORY, EDDY]);
    ask(&chain, probe(), vec![ORTHORY]);
    assert_eq!(glance(&chain, ORTHORY).as_deref(), Some("2 wait on you"));
    assert_eq!(glance(&chain, EDDY).as_deref(), Some("1 waits on you"));
    assert_eq!(glance(&chain, ASKER), None);
    answer(&chain, EDDY, Op::Decline { n }).unwrap();
    assert_eq!(glance(&chain, EDDY), None);
}

#[test]
fn an_open_request_waits_on_the_signers_still_to_answer() {
    let chain = chain();
    let one = ask(&chain, probe(), vec![ORTHORY]);
    let on = On::Account(ORTHORY);
    assert_eq!(stage(&chain, one), Stage::Waiting { on });
    let vote = Target::Vote {
        role: "egress".into(),
        op: vec![7],
    };
    let n = ask(&chain, vote, vec![ORTHORY, EDDY]);
    let on = On::Accounts(vec![ORTHORY, EDDY]);
    assert_eq!(stage(&chain, n), Stage::Waiting { on });
    answer(&chain, ORTHORY, Op::Ran { n }).unwrap();
    let on = On::Account(EDDY);
    assert_eq!(stage(&chain, n), Stage::Waiting { on });
    answer(&chain, EDDY, Op::Decline { n }).unwrap();
    assert_eq!(stage(&chain, n), over("Answered", Tone::Quiet));
}

#[test]
fn an_ended_request_is_over_in_the_word_its_link_status_says() {
    let chain = chain();
    let ends = [
        (Op::Ran { n: 1 }, ORTHORY, over("Approved", Tone::Good)),
        (
            Op::Decline { n: 2 },
            ORTHORY,
            over("Declined", Tone::Danger),
        ),
        (Op::Withdraw { n: 3 }, ASKER, over("Withdrawn", Tone::Quiet)),
    ];
    for (op, by, ends) in ends {
        let n = ask(&chain, probe(), vec![ORTHORY, EDDY]);
        answer(&chain, by, op).unwrap();
        assert_eq!(stage(&chain, n), ends);
    }
    assert_eq!(standing(&chain, 9), None);
}
