//! What kind of work is left in an opened task: its details say it as it stands with what was thought at first,
//! again once a block moved it, in the reader's language, and say nothing of a task nobody sized.
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use ::task::{Size, Sizing};

use super::parts::a_block_moved_it;
use super::waits::{EDDY, open_task, seat};
use super::*;

const SIZED: u32 = 1111;
const UNSIZED: u32 = 1188;

fn sized(settled: Arc<AtomicBool>) -> TestAppContext {
    let mut cx = hosted(false);
    cx.host()
        .handle::<Asked<::task::Task>>(move |query| match query {
            Query::Sizes { tasks, .. } => {
                let now = match settled.load(Ordering::Relaxed) {
                    true => Size::Small,
                    false => Size::Middle,
                };
                let said = Sizing {
                    first: Size::Middle,
                    most: Size::Middle,
                    now,
                    at: at(21, NOW - HOUR),
                };
                let said = tasks.contains(&SIZED).then(|| (SIZED, said.into()));
                Ok(Reply::Sizes(page(said.into_iter().collect())))
            }
            query => answer(query, false),
        });
    cx.open::<Tasks>();
    seat(&mut cx, Some(EDDY), false);
    cx
}

#[test]
fn the_details_say_the_kind_of_work_and_what_was_thought_at_first() {
    let settled = Arc::new(AtomicBool::new(false));
    let mut cx = sized(settled.clone());
    open_task(&mut cx, SIZED);
    details(&mut cx);
    reads_in_order(&cx, &["Kind of work", "Building"]);
    settled.store(true, Ordering::Relaxed);
    a_block_moved_it(&mut cx);
    reads_in_order(
        &cx,
        &["Kind of work", "Wrap-up now \u{b7} Building at first"],
    );
    cx.simulate_locale(&["ko-KR"]);
    cx.run_until_parked();
    reads_in_order(&cx, &["일의 종류", "지금 마무리 \u{b7} 처음에는 만들기"]);
}

#[test]
fn a_task_nobody_sized_says_nothing_of_it() {
    let mut cx = sized(Arc::default());
    open_task(&mut cx, UNSIZED);
    details(&mut cx);
    has(&cx, &["Status"]);
    assert!(!cx.has_text("Kind of work"));
}
