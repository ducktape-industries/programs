//! Tasks read in Korean: every word of its own that it draws or names a thing by is Korean, beside
//! what people and programs named, and it is English again once its reader is.
use conversation::frame::Piece;

use super::*;

const GIVEN: [&str; 23] = [
    "orthory",
    "chief",
    "eddy",
    "Eddy",
    "tech",
    "reviewer",
    "Op cards",
    "halo light proof",
    "Design boards",
    "reading the schema",
    "committing code",
    "Committing code",
    "Ops read as cards",
    "Cards read their schema",
    "Cards read the schema the program declares.",
    "tests.toml#crates",
    "interfaces.toml#schema",
    "Specification",
    "Related change",
    "Forge",
    "Pages",
    "programs",
    "/change/",
];

fn read_in(cx: &mut TestAppContext, language: &str) {
    cx.simulate_locale(&[language]);
    cx.run_until_parked();
}

fn is_korean(cx: &TestAppContext) {
    assert_eq!(cx.left_in_english(&GIVEN), [""; 0]);
}

fn in_a_window(task: &str) -> TestAppContext {
    let mut cx = routed(false, task);
    cx.simulate_resize(1600., 900.);
    cx.run_until_parked();
    cx
}

#[test]
fn the_list_and_the_opened_task_are_korean_and_english_again_with_their_reader() {
    let mut cx = picked_in_a_window(false);
    details(&mut cx);
    let english = cx.texts();
    read_in(&mut cx, "ko-KR");
    has(&cx, &["요청자", "담당자", "진행 중"]);
    is_korean(&cx);
    press(&mut cx, "task-sessions");
    press(&mut cx, "task-record");
    is_korean(&cx);
    press(&mut cx, "task-record");
    press(&mut cx, "task-sessions");
    read_in(&mut cx, "en-GB");
    assert_eq!(cx.texts(), english);
}

#[test]
fn a_task_being_made_and_a_list_with_none_are_korean() {
    let mut cx = making::seated(true);
    read_in(&mut cx, "ko-KR");
    is_korean(&cx);
    press(&mut cx, "tasks-new");
    has(&cx, &["해야 할 일"]);
    is_korean(&cx);
}

#[test]
fn the_flow_asks_for_its_rows_again_and_gets_them_in_the_language_read_now() {
    let mut cx = in_a_window("1188");
    let rows = |cx: &TestAppContext| talk_given(cx).rows.expect("the task answers rows");
    let first = rows(&cx);
    read_in(&mut cx, "ko-KR");
    assert_eq!(rows(&cx), first + 1);
    let read = rows_asked(&mut cx, 1, None);
    let opened = Piece::Text("이 할 일을 만들었습니다".into());
    assert_eq!(read.items[0].pieces, [opened]);
}

#[test]
fn a_check_outside_a_group_reads_in_korean_before_it_has_a_result() {
    let mut cx = in_a_window("1111");
    read_in(&mut cx, "ko-KR");
    details(&mut cx);
    cx.host()
        .handle::<Asked<::task::Task>>(|query| match query {
            Query::NewestSteps { .. } => {
                use forge::CheckState::{Pending, Superseded};
                let checks = [(2, Pending), (1, Superseded { by: None })];
                let rows = checks.map(|(seq, state)| {
                    let mut what = checked(state, "lint");
                    if let What::Happened { link, .. } = &mut what {
                        *link = None;
                    }
                    step(seq, what, 21, NOW)
                });
                Ok(Reply::Steps(page(rows.into())))
            }
            query => answer(query, false),
        });
    press(&mut cx, "task-record");
    for word in ["진행 중", "대체됨"] {
        let said = format!("lint 검사를 실행했습니다: {word}");
        assert!(cx.texts().iter().any(|text| text.contains(&said)));
    }
}
