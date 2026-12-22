//! updates over a MockHost whose programs role answers what is scheduled, one change a page.
use ::program::{Env, Error, MockHost, Program, code};
use programs_contract::{
    Change, Entry, PageResponse, Pending, Query as ProgramsQuery, Reply as ProgramsReply, View,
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

fn waits(program: &str, code: u8) -> Pending {
    Pending {
        height: AT,
        change: Change::Set(Entry {
            program: program.into(),
            code: BlobId::Sha256([code; 32]),
            params: vec![5],
        }),
        by: None,
    }
}

fn host(waiting: Vec<Pending>) -> MockHost {
    let host = MockHost::default();
    host.borrow_mut().siblings.insert(
        MockHost::role(abi::role::PROGRAMS),
        Box::new(move |_: Env, request: &[u8]| {
            let ProgramsQuery::Scheduled { page } = abi::decode(request).unwrap() else {
                panic!("updates asks programs only Scheduled");
            };
            let at = page.after.map_or(0, |after| usize::from(after[0]));
            let next = at + 1;
            Ok(abi::encode(&ProgramsReply::Scheduled(PageResponse {
                height: 10,
                items: waiting.get(at).cloned().into_iter().collect(),
                next: (next < waiting.len()).then(|| vec![next as u8]),
            })))
        }),
    );
    host
}

fn whole(waiting: Vec<Pending>, changes: Vec<Named>) -> Result<(), Error> {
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
    let mut another_block = waits("valset", 8);
    another_block.height = AT + 1;
    let another_block = refused(vec![waits("identity", 7), another_block]);
    assert_eq!(another_block.code, code::WRONG_STATE);
}

#[test]
fn scheduled_answers_the_changes_that_stand_a_view_among_them() {
    let view = Pending {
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
