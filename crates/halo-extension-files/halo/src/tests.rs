//! The files placement's own choices: which searches a head answers and a load fails, how each is
//! answered when a step fails, and the halo secret names its device's keys and index are kept under.
use std::cell::RefCell;

use contract::{Answer, Asked, Sealed};
use error::Error;
use futures::executor::block_on;
use program::{invalid, not_found, wrong_state};

use crate::{answer_all, due, left, secret_name};

fn sealed() -> Sealed {
    Sealed {
        wrapped: Vec::new(),
        nonce: [0; 24],
        body: Vec::new(),
    }
}

fn asked(id: u64, at: u64) -> Asked {
    Asked {
        id,
        folder: "/shared/company/board".into(),
        asker: 2,
        node: vec![7; 32],
        to: [5; 32],
        query: sealed(),
        asked: at,
        expires: at + 64,
    }
}

fn ids(searches: Vec<Asked>) -> Vec<u64> {
    searches.into_iter().map(|asked| asked.id).collect()
}

#[test]
fn a_head_answers_the_searches_asked_since_the_last_and_a_load_fails_those_asked_before_it() {
    let searches = || vec![asked(1, 4), asked(2, 5), asked(3, 7), asked(4, 9)];
    assert_eq!(ids(due(searches(), 4, 7)), [2, 3]);
    assert_eq!(ids(left(searches(), 7)), [1, 2, 3]);
}

#[test]
fn a_secret_name_is_one_the_halo_keeps_and_tells_names_apart() {
    let names = [
        "files-seal/device",
        "files-mls/state",
        "files-index//shared/company/board",
        "files-index//shared/company/board/",
    ];
    let kept: Vec<String> = names.iter().map(|name| secret_name(name)).collect();
    for name in &kept {
        let plain = name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte));
        assert!(plain && !name.starts_with('.'), "{name}");
    }
    let distinct: std::collections::BTreeSet<&String> = kept.iter().collect();
    assert_eq!(distinct.len(), names.len());
    assert_eq!(secret_name(names[0]), kept[0]);
}

fn told(answer: &Answer) -> String {
    match answer {
        Answer::Hits(_) => "hits".to_owned(),
        Answer::Failed(why) => why.clone(),
    }
}

fn answers(ready: Result<u64, Error>) -> (Vec<(u64, String)>, Result<(), Error>) {
    let sent = RefCell::new(Vec::new());
    let search = |me: u64, asked: Asked| async move {
        assert_eq!(me, 9);
        match asked.id {
            1 => Err(invalid("no company folder")),
            _ => Ok(sealed()),
        }
    };
    let send = |id: u64, answer: Answer| {
        sent.borrow_mut().push((id, told(&answer)));
        async move {
            match id {
                2 => Err(wrong_state("refused")),
                _ => Ok(()),
            }
        }
    };
    let searches = vec![asked(1, 5), asked(2, 6), asked(3, 7)];
    let ended = block_on(answer_all(searches, ready, search, send));
    (sent.into_inner(), ended)
}

#[test]
fn each_due_search_is_answered_and_a_refused_answer_stops_none_after_it() {
    let (sent, ended) = answers(Ok(9));
    let hits = "hits".to_owned();
    let expected = vec![
        (1, "no company folder".to_owned()),
        (2, hits.clone()),
        (3, hits),
    ];
    assert_eq!(sent, expected);
    assert_eq!(ended.unwrap_err().message, "refused");
}

#[test]
fn a_step_failed_before_the_searches_fails_each_of_them_with_why() {
    let (sent, ended) = answers(Err(not_found("node acts as no account")));
    let why = "node acts as no account".to_owned();
    let expected = vec![(1, why.clone()), (2, why.clone()), (3, why)];
    assert_eq!(sent, expected);
    assert_eq!(ended.unwrap_err().message, "node acts as no account");
}
