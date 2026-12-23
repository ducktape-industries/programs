//! The answers each account gave, newest first: listed as each lands, and by IndexHistory for
//! the answers given before approvals kept the list.
use super::*;
use crate::{Answer, AnsweredRequest, PageResponse};

fn page_of_history(
    chain: &MockChain,
    signer: AccountNumber,
    page: PageRequest,
) -> Result<PageResponse<AnsweredRequest>, Error> {
    match chain.query(PROGRAM, &Query::History { signer, page })? {
        Reply::History(page) => Ok(page),
        other => panic!("{other:?}"),
    }
}

fn history(chain: &MockChain, signer: AccountNumber) -> Vec<(u64, u64, Answered)> {
    page_of_history(chain, signer, PageRequest::default())
        .unwrap()
        .items
        .into_iter()
        .map(|row| (row.n, row.height, row.answered))
        .collect()
}

fn index_history(chain: &MockChain, page: PageRequest) -> Option<Vec<u8>> {
    let walked = chain
        .submit(signed(STRANGER), PROGRAM, &Op::IndexHistory { page })
        .unwrap();
    abi::decode(&walked).unwrap()
}

fn egress_vote() -> Target {
    Target::Vote {
        role: "egress".into(),
        op: vec![7],
    }
}

#[test]
fn a_signer_lists_their_own_answers_newest_first() {
    let chain = chain();
    let first = ask(&chain, probe(), vec![ORTHORY]);
    let shared = ask(&chain, probe(), vec![ORTHORY, EDDY]);
    let third = ask(&chain, probe(), vec![ORTHORY]);
    chain.at(5, 0);
    answer(&chain, ORTHORY, Op::Ran { n: shared }).unwrap();
    chain.at(7, 0);
    answer(&chain, ORTHORY, Op::Decline { n: first }).unwrap();
    answer(&chain, ORTHORY, Op::Ran { n: third }).unwrap();
    assert_eq!(
        history(&chain, ORTHORY),
        [
            (third, 7, Answered::Ran),
            (first, 7, Answered::Declined),
            (shared, 5, Answered::Ran)
        ]
    );
    assert!(
        history(&chain, EDDY).is_empty(),
        "another signer closed it first"
    );
    assert!(history(&chain, ASKER).is_empty(), "asking is no answer");
    let newest = page_of_history(&chain, ORTHORY, PageRequest::first(1)).unwrap();
    assert_eq!(
        newest.items,
        [AnsweredRequest {
            n: third,
            asker: ASKER,
            why: "let tech write a file".into(),
            height: 7,
            answered: Answered::Ran,
        }]
    );
}

#[test]
fn an_answer_stays_listed_while_its_vote_is_open_and_once_its_request_is_withdrawn() {
    let chain = chain();
    let n = ask(&chain, egress_vote(), vec![ORTHORY, EDDY]);
    chain.at(3, 0);
    answer(&chain, ORTHORY, Op::Ran { n }).unwrap();
    assert_eq!(approval(&chain, n).state, State::Open);
    assert_eq!(history(&chain, ORTHORY), [(n, 3, Answered::Ran)]);
    answer(&chain, ASKER, Op::Withdraw { n }).unwrap();
    assert_eq!(approval(&chain, n).state, State::Withdrawn);
    assert_eq!(history(&chain, ORTHORY), [(n, 3, Answered::Ran)]);
    assert!(history(&chain, EDDY).is_empty());
}

#[test]
fn a_history_page_resumes_after_its_last_row_and_only_for_its_own_signer() {
    let chain = chain();
    let oldest = ask(&chain, probe(), vec![ORTHORY]);
    let middle = ask(&chain, probe(), vec![ORTHORY]);
    let newest = ask(&chain, probe(), vec![ORTHORY]);
    chain.at(2, 0);
    answer(&chain, ORTHORY, Op::Ran { n: oldest }).unwrap();
    chain.at(3, 0);
    answer(&chain, ORTHORY, Op::Ran { n: middle }).unwrap();
    chain.at(4, 0);
    answer(&chain, ORTHORY, Op::Ran { n: newest }).unwrap();
    let numbers = |page: &PageResponse<AnsweredRequest>| -> Vec<u64> {
        page.items.iter().map(|row| row.n).collect()
    };
    let first = page_of_history(&chain, ORTHORY, PageRequest::first(2)).unwrap();
    assert_eq!(numbers(&first), [newest, middle]);
    let resumed = PageRequest::resume(first.next.clone(), 2);
    let rest = page_of_history(&chain, ORTHORY, resumed.clone()).unwrap();
    assert_eq!((numbers(&rest), rest.next), (vec![oldest], None));
    let refused = page_of_history(&chain, EDDY, resumed).unwrap_err();
    assert_eq!(refused.code, code::STALE);
}

#[test]
fn index_history_lists_the_answers_given_before_the_list_was_kept() {
    let chain = chain();
    let first = ask(&chain, probe(), vec![ORTHORY]);
    let voted = ask(&chain, egress_vote(), vec![ORTHORY, EDDY]);
    let open = ask(&chain, probe(), vec![EDDY]);
    chain.at(4, 0);
    answer(&chain, ORTHORY, Op::Decline { n: first }).unwrap();
    answer(&chain, EDDY, Op::Ran { n: voted }).unwrap();
    chain.at(6, 0);
    answer(&chain, ORTHORY, Op::Ran { n: voted }).unwrap();
    let orthorys = [(voted, 6, Answered::Ran), (first, 4, Answered::Declined)];
    assert_eq!(history(&chain, ORTHORY), orthorys);
    chain
        .host(PROGRAM)
        .borrow_mut()
        .state
        .retain(|key, _| !crate::state::ANSWERED.owns(key));
    assert!(history(&chain, ORTHORY).is_empty());
    assert!(history(&chain, EDDY).is_empty());
    let mut next = index_history(&chain, PageRequest::first(1));
    assert!(next.is_some());
    chain.at(9, 0);
    answer(&chain, EDDY, Op::Decline { n: open }).unwrap();
    while next.is_some() {
        next = index_history(&chain, PageRequest::resume(next, 1));
    }
    let eddys = [(open, 9, Answered::Declined), (voted, 4, Answered::Ran)];
    assert_eq!(history(&chain, ORTHORY), orthorys);
    assert_eq!(history(&chain, EDDY), eddys);
    assert_eq!(index_history(&chain, PageRequest::every()), None);
    assert_eq!(history(&chain, ORTHORY), orthorys);
    assert_eq!(history(&chain, EDDY), eddys);
}

#[test]
fn each_listed_row_reads_the_answer_given_at_its_own_block() {
    let chain = chain();
    let n = ask(&chain, probe(), vec![ORTHORY]);
    let mut answered_twice = approval(&chain, n);
    answered_twice.state = State::Closed;
    answered_twice.answers = vec![
        Answer {
            by: ORTHORY,
            height: 3,
            answered: Answered::Sent,
        },
        Answer {
            by: ORTHORY,
            height: 5,
            answered: Answered::Applied { height: 5 },
        },
    ];
    chain.host(PROGRAM).borrow_mut().state.insert(
        crate::state::APPROVALS.key(&n),
        abi::encode(&answered_twice),
    );
    assert_eq!(index_history(&chain, PageRequest::default()), None);
    assert_eq!(
        history(&chain, ORTHORY),
        [
            (n, 5, Answered::Applied { height: 5 }),
            (n, 3, Answered::Sent)
        ]
    );
}

#[test]
fn an_upgrade_walks_every_move_over_what_an_earlier_build_kept() {
    let chain = chain();
    ask(&chain, probe(), vec![ORTHORY]);
    moves::walked(
        || chain.host(PROGRAM).exec(chain.env(PROGRAM)),
        crate::upgrade::MOVES,
    );
}
