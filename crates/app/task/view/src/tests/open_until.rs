//! What an opened task may not be finished before: its details say so and open it, and offer no way to
//! finish the task that would be refused, until the block that settles it.
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use ::task::KeptOpen;

use super::parts::a_block_moved_it;
use super::waits::{EDDY, open_task, seat};
use super::*;

const HELD: u32 = 1111;

fn held(settled: Arc<AtomicBool>, touch: bool) -> TestAppContext {
    let mut cx = hosted(false);
    cx.host()
        .handle::<Asked<::task::Task>>(move |query| match query {
            Query::KeptOpen { tasks, .. } => {
                let kept = KeptOpen {
                    until: CHANGE.into(),
                    at: at(21, NOW - HOUR),
                };
                let is_held = tasks.contains(&HELD) && !settled.load(Ordering::Relaxed);
                let kept = is_held.then(|| (HELD, kept.into()));
                Ok(Reply::KeptOpen(page(kept.into_iter().collect())))
            }
            query => answer(query, false),
        });
    cx.open::<Tasks>();
    seat(&mut cx, Some(EDDY), touch);
    cx
}

#[test]
fn a_task_kept_open_says_until_what_and_is_finished_only_once_that_is_settled() {
    for touch in [false, true] {
        let settled = Arc::new(AtomicBool::new(false));
        let mut cx = held(settled.clone(), touch);
        open_task(&mut cx, HELD);
        details(&mut cx);
        has(&cx, &["Stays open until this is settled"]);
        for act in ["task-done", "task-cancel"] {
            assert!(cx.find(act).is_none(), "{act} would be refused");
        }
        press(&mut cx, "task-open-until");
        assert_eq!(cx.host().visited(LinkPlace::Beside), [CHANGE]);
        settled.store(true, Ordering::Relaxed);
        a_block_moved_it(&mut cx);
        assert!(cx.find("task-open-until").is_none());
        assert!(cx.find("task-done").is_some());
    }
}
