use super::*;
use crate::{Category, Kind, Profile, Standing};

const BOT: Principal = Principal::Account(902);
const RUN: u64 = 13;
const GONE: u64 = 14;

fn run_by_bot(talk: &Talk, gone: Standing) {
    let agent = |number, standing| Profile {
        number,
        name: format!("agent{number}"),
        kind: Kind::Program {
            script: Some(identity_contract::Script {
                calls: "bot".into(),
                config: String::new(),
            }),
            manager: 1,
            category: Category::Agent,
            standing,
        },
    };
    let mut accounts = roster();
    accounts.extend([agent(RUN, Standing::Active), agent(GONE, gone)]);
    talk.store.identity(accounts);
}

fn answer_for(account: u64, answering: bool) -> Op {
    Op::AnswerFor {
        account,
        resource: room(GENERAL),
        thread: Some(1),
        answering,
    }
}

fn answering(talk: &Talk) -> Vec<u64> {
    let asked = Query::Answering {
        resource: room(GENERAL),
        thread: Some(1),
        page: PageRequest::every(),
    };
    match talk.ask(asked) {
        Reply::Answering(page) => page.items,
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_program_that_runs_an_account_takes_its_answer_back_once_it_is_revoked() {
    let mut talk = Talk::with_room(Posting::Anyone);
    run_by_bot(&talk, Standing::Active);
    talk.ok(&BOT, answer_for(RUN, true));
    talk.ok(&BOT, answer_for(GONE, true));
    assert_eq!(answering(&talk), [RUN, GONE]);

    run_by_bot(&talk, Standing::Revoked);
    talk.ok(&BOT, answer_for(GONE, false));
    assert_eq!(answering(&talk), [RUN]);
}

#[test]
fn no_one_but_the_program_that_runs_an_account_answers_for_it() {
    let mut talk = Talk::with_room(Posting::Anyone);
    run_by_bot(&talk, Standing::Active);
    let unauthorized = code::UNAUTHORIZED;
    assert_eq!(talk.refused(&FORGE, answer_for(RUN, true)), unauthorized);
    assert_eq!(talk.refused(&ADA, answer_for(RUN, true)), unauthorized);
    assert_eq!(talk.refused(&BOT, answer_for(1, true)), unauthorized);
    assert!(answering(&talk).is_empty());
}
