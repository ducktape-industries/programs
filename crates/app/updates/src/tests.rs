//! updates over a MockHost whose programs role answers what is scheduled, one change a page, or which
//! apps stand here.
use ::program::{Env, Error, MockHost, Program, code};
use abi::open::Open;
use programs_role::{
    Came, Change, Course, Entry, PageRows, Pending, Query as ProgramsQuery, Reply as ProgramsReply,
    UnderName, View, Which,
};

use crate::*;

const AT: u64 = 190;

fn named(program: &str, code: u8) -> Named {
    Named {
        height: AT,
        program: program.into(),
        code: BlobId::Sha256([code; 32]),
    }
}

fn waits(program: &str, code: u8) -> Course {
    Course {
        height: AT,
        change: Change::Set(Entry {
            program: program.into(),
            code: BlobId::Sha256([code; 32]),
            params: vec![5],
        }),
        by: None,
        asked: None,
        source: None,
        came: Came::Waits { after: Vec::new() },
    }
}

fn host(waiting: Vec<Course>) -> MockHost {
    let host = MockHost::default();
    host.borrow_mut().siblings.insert(
        MockHost::role(abi::role::PROGRAMS),
        Box::new(move |_: Env, request: &[u8]| {
            let ProgramsQuery::Changes {
                of: Which::Waiting,
                page,
            } = abi::decode(request).unwrap()
            else {
                panic!("updates asks programs only which changes wait");
            };
            let at = page.after.map_or(0, |after| usize::from(after[0]));
            let next = at + 1;
            Ok(abi::encode(&ProgramsReply::Changes {
                as_one: true,
                page: PageRows {
                    items: waiting.get(at).map(Open::of).into_iter().collect(),
                    next: (next < waiting.len()).then(|| vec![next as u8]),
                },
            }))
        }),
    );
    host
}

fn whole(waiting: Vec<Course>, changes: Vec<Named>) -> Result<(), Error> {
    let host = host(waiting);
    host.attempt(|| Updates::execute(&host.exec(MockHost::env(PROGRAM)), Op::Whole { changes }))
}

#[test]
fn changes_that_all_stand_or_none_of_which_does_are_kept() {
    let sent = || vec![named("identity", 7), named("valset", 8)];
    let both = vec![waits("chat", 3), waits("identity", 7), waits("valset", 8)];
    assert_eq!(whole(both, sent()), Ok(()));
    assert_eq!(whole(vec![waits("chat", 3)], sent()), Ok(()));
    assert_eq!(whole(Vec::new(), sent()), Ok(()));
}

#[test]
fn one_change_programs_did_not_take_refuses_them_all_naming_it() {
    let sent = || vec![named("identity", 7), named("valset", 8)];
    let refused = |waiting| whole(waiting, sent()).unwrap_err();
    let missing = refused(vec![waits("identity", 7)]);
    assert_eq!(missing.code, code::WRONG_STATE);
    let names_it = missing.message.contains("every one but valset");
    assert!(names_it, "{missing:?}");
    let sent_more = vec![named("identity", 7), named("valset", 8), named("chat", 3)];
    let still_stands = whole(vec![waits("chat", 3)], sent_more).unwrap_err();
    assert!(
        still_stands.message.contains("only chat"),
        "{still_stands:?}"
    );
    let another_code = refused(vec![waits("identity", 7), waits("valset", 9)]);
    assert_eq!(another_code.code, code::WRONG_STATE);
}

#[test]
fn a_change_that_waits_already_for_another_block_refuses_the_set_saying_whose_and_which() {
    let already = |program: &str, code, by| Course {
        height: AT + 1,
        by,
        ..waits(program, code)
    };
    let sent = || {
        let apps = [("identity", 7), ("valset", 8), ("chat", 3)];
        apps.map(|(program, code)| named(program, code)).to_vec()
    };
    let refused = |waiting| whole(waiting, sent()).unwrap_err().message;
    let one = refused(vec![
        waits("identity", 7),
        waits("valset", 8),
        already("chat", 3, Some(15)),
    ]);
    assert_eq!(
        one,
        "of 3 changes sent together every one but chat would stand scheduled, so none is kept: account 15 scheduled chat already, for block 191"
    );
    let and_one_untaken = refused(vec![waits("identity", 7), already("valset", 8, None)]);
    assert_eq!(
        and_one_untaken,
        "of 3 changes sent together only identity would stand scheduled, so none is kept: the validators' vote scheduled valset already, for block 191; programs refused some of them, or votes for some are still being counted"
    );
    let all_already = ["identity", "valset", "chat"].into_iter().zip([7, 8, 3]);
    let all_already = all_already.map(|(program, code)| already(program, code, Some(15)));
    assert_eq!(whole(all_already.collect(), sent()), Ok(()));
}

fn whole_now(waiting: Vec<Course>, passes: bool) -> Result<(), Error> {
    let brought = |program: &str, code: u8| Brought {
        program: program.into(),
        code: BlobId::Sha256([code; 32]),
    };
    let changes = vec![brought("identity", 7), brought("valset", 8)];
    let host = host(waiting);
    let op = Op::WholeNow { changes, passes };
    host.attempt(|| Updates::execute(&host.exec(MockHost::env(PROGRAM)), op))
}

#[test]
fn votes_that_name_no_block_are_kept_where_all_they_bring_waits_for_one() {
    let at = |height, program: &str, code| Course {
        height,
        ..waits(program, code)
    };
    for passes in [true, false] {
        let both = vec![
            at(200, "chat", 3),
            at(190, "identity", 7),
            at(190, "valset", 8),
        ];
        assert_eq!(whole_now(both, passes), Ok(()));
        let one = whole_now(vec![at(190, "identity", 7)], passes).unwrap_err();
        assert!(one.message.contains("every one but valset"), "{one:?}");
        let apart = vec![at(190, "identity", 7), at(191, "valset", 8)];
        let apart = whole_now(apart, passes).unwrap_err();
        assert!(apart.message.contains("scheduled"), "{apart:?}");
    }
}

#[test]
fn votes_that_passed_and_brought_nothing_are_refused_and_votes_still_counted_are_kept() {
    let elsewhere = || vec![waits("chat", 3)];
    assert_eq!(whole_now(elsewhere(), false), Ok(()));
    let refused = whole_now(elsewhere(), true).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
    let says_whose = refused.message.contains("programs refused them all");
    assert!(says_whose, "{refused:?}");
}

#[test]
fn scheduled_answers_the_changes_that_stand_a_view_among_them() {
    let view = Course {
        change: Change::SetView(View {
            name: "explorer".into(),
            view: BlobId::Sha256([4; 32]),
        }),
        ..waits("explorer", 4)
    };
    let host = host(vec![waits("identity", 7), view]);
    let asked = Query::Scheduled {
        changes: vec![named("explorer", 4), named("valset", 8)],
    };
    let answered = Updates::query(&host.query(MockHost::env(PROGRAM)), asked).unwrap();
    assert_eq!(answered, Reply::Scheduled(vec![named("explorer", 4)]));
}

fn stands_here(here: &'static [&'static str], coming: &'static [&'static str]) -> MockHost {
    let host = MockHost::default();
    let stands = move |name: String| {
        let runs = here.contains(&name.as_str()).then(|| Entry {
            program: name.clone(),
            code: BlobId::Sha256([1; 32]),
            params: Vec::new(),
        });
        let waits = coming.contains(&name.as_str()).then(|| Pending {
            height: AT,
            change: waits(&name, 1).change,
            by: None,
        });
        Open::of(&UnderName {
            program: runs,
            waits: waits.into_iter().collect(),
            ..UnderName::unheld(name)
        })
    };
    host.borrow_mut().siblings.insert(
        MockHost::role(abi::role::PROGRAMS),
        Box::new(move |_: Env, request: &[u8]| {
            let ProgramsQuery::Names { names, .. } = abi::decode(request).unwrap() else {
                panic!("updates asks programs which apps stand here");
            };
            let standing = names.into_iter().map(stands).collect();
            Ok(abi::encode(&ProgramsReply::Names(standing)))
        }),
    );
    host
}

fn found(here: &'static [&'static str], text: &str) -> Vec<store::found::FoundLink> {
    let host = stands_here(here, &[]);
    let asked = Query::LinksFound(store::found::LinksFound {
        text: text.into(),
        page: store::PageRequest::first(20),
    });
    let answered = Updates::query(&host.query(MockHost::env(PROGRAM)), asked).unwrap();
    let Reply::LinksFound(page) = answered else {
        panic!("LinksFound answers links")
    };
    page.items.iter().map(|link| link.read().unwrap()).collect()
}

fn offered(host: &MockHost, limit: u64) -> Vec<Offer> {
    let mut offers = Vec::new();
    let mut page = store::PageRequest::first(limit);
    loop {
        let asked = Query::Offered { page };
        let answered = Updates::query(&host.query(MockHost::env(PROGRAM)), asked).unwrap();
        let Reply::Offered(answered) = answered else {
            panic!("Offered answers offers")
        };
        offers.extend(answered.items.iter().map(|offer| offer.read().unwrap()));
        match answered.next {
            Some(next) => page = store::PageRequest::resume(Some(next), limit),
            None => return offers,
        }
    }
}

#[test]
fn an_app_that_is_not_here_is_found_by_its_title_and_by_what_it_is_for() {
    let [email] = found(&[], "email").try_into().unwrap();
    let address = ducklink::path(PROGRAM, &["ducktape-industries", "email"]).unwrap();
    assert_eq!((email.address, email.name.as_str()), (address, "Email"));
    assert!(email.beside.ends_with("Not here yet: Software adds it"));
    let mail = found(&[], "answer mail");
    assert!(mail[0].name.starts_with("…answer mail"), "{mail:?}");
    assert!(mail[0].beside.starts_with("Email · "), "{mail:?}");
}

#[test]
fn an_app_that_is_not_here_is_found_by_the_words_people_ask_for_it_with() {
    let asked = [
        ("inbox", "email"),
        ("meeting recording", "transcripts"),
        ("transcription", "transcripts"),
        ("shared places", "sessions"),
        ("voice call", "speech"),
        ("whiteboard", "sketch"),
    ];
    for (words, app) in asked {
        let address = ducklink::path(PROGRAM, &["ducktape-industries", app]).unwrap();
        let links = found(&[], words);
        assert!(
            links.iter().any(|link| link.address == address),
            "{words}: {links:?}"
        );
    }
}

#[test]
fn an_app_that_runs_is_left_out() {
    assert_eq!(found(&["ducktape-industries/email"], "email"), []);
}

#[test]
fn every_app_that_is_not_here_is_listed_and_says_whether_it_is_on_its_way() {
    let at = |app: &str| ducklink::path(PROGRAM, &["ducktape-industries", app]).unwrap();
    let whole = offered(&stands_here(&[], &[]), 1_000);
    assert!(!whole.iter().any(|offer| offer.address == at("spotlight")));
    let email = whole.iter().find(|offer| offer.address == at("email"));
    let email = email.expect("a network without Email is offered it");
    assert_eq!((email.title.as_str(), email.coming), ("Email", false));
    assert!(!email.does.is_empty());
    let host = stands_here(
        &["ducktape-industries/email"],
        &["ducktape-industries/sketch"],
    );
    let left = offered(&host, 3);
    let addresses = |offers: &[Offer]| -> Vec<String> {
        offers.iter().map(|offer| offer.address.clone()).collect()
    };
    let mut but_email = addresses(&whole);
    but_email.retain(|address| *address != at("email"));
    assert_eq!(addresses(&left), but_email);
    let coming: Vec<&Offer> = left.iter().filter(|offer| offer.coming).collect();
    assert_eq!(coming.len(), 1);
    assert_eq!(coming[0].address, at("sketch"));
}
