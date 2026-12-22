//! A page read again over the rows its reader still has: only what is new or answered differently
//! comes whole, and the page put together from both is the page read afresh.
use super::*;
use crate::reread::RowsHeld;
use crate::{MsgRow, RowNow, Rows};

fn thread_of(root: u64, viewer: Principal) -> Rows {
    Rows::Thread {
        resource: room(GENERAL),
        root_seq: root,
        viewer: vec![viewer],
        page: PageRequest::every(),
    }
}

fn roots(viewer: Principal) -> Rows {
    Rows::Roots {
        at: at(GENERAL, None),
        viewer: vec![viewer],
        page: PageRequest::every(),
    }
}

fn around(seq: u64) -> Rows {
    Rows::Around {
        at: at(GENERAL, None),
        seq,
        viewer: vec![ADA],
        page: PageRequest::every(),
    }
}

fn reread(chat: &Talk, read: &Rows, held: &RowsHeld) -> (Option<RowNow>, Vec<RowNow>) {
    let asked = Query::Reread {
        read: read.clone(),
        held: held.named(),
    };
    let Reply::Reread { root, rows } = chat.ask(asked) else {
        panic!("a page read again");
    };
    (root, rows.items)
}

fn afresh(chat: &Talk, read: &Rows) -> Vec<MsgRow> {
    match chat.ask(read.clone().into()) {
        Reply::Roots(page) => page.items,
        Reply::Messages(rows) => rows,
        Reply::Thread { root, replies } => root.into_iter().chain(replies.items).collect(),
        reply => panic!("not a page of messages: {reply:?}"),
    }
}

fn whole(rows: &[RowNow]) -> Vec<u64> {
    rows.iter()
        .filter_map(|row| match row {
            RowNow::Row(row) => Some(row.seq),
            RowNow::Held(_) => None,
        })
        .collect()
}

fn a_thread_of_three() -> Talk {
    let mut chat = Talk::with_room(Posting::Anyone);
    chat.post(&BO, "root", "how about it?", None);
    chat.post(&ADA, "first", "yes", Some(1));
    chat.post(&BO, "second", "then today", Some(1));
    chat
}

#[test]
fn a_page_held_whole_crosses_as_its_seqs_and_one_held_nowhere_comes_whole() {
    let chat = a_thread_of_three();
    for read in [thread_of(1, ADA), roots(ADA), around(1)] {
        let rows = afresh(&chat, &read);
        let held: RowsHeld = rows.iter().collect();
        let (root, now) = reread(&chat, &read, &held);
        let now: Vec<RowNow> = root.into_iter().chain(now).collect();
        assert_eq!(whole(&now), Vec::<u64>::new(), "nothing held comes again");
        assert_eq!(held.rows(now).expect("every row is held"), rows);
        let nothing = RowsHeld::default();
        let (root, now) = reread(&chat, &read, &nothing);
        let now = root.into_iter().chain(now).collect();
        assert_eq!(nothing.rows(now).expect("every row is whole"), rows);
    }
}

#[test]
fn an_edit_a_delete_a_reaction_and_a_new_reply_come_whole_and_the_rest_stay_held() {
    let read = thread_of(1, ADA);
    let changes: [(Op, &[u64]); 4] = [
        (edit(3, "then tomorrow"), &[3]),
        (delete(3), &[1, 3]),
        (react(2, "👍", true), &[2]),
        (post(GENERAL, "third", "done", Some(1)), &[1, 4]),
    ];
    for (change, moved) in changes {
        let mut chat = a_thread_of_three();
        let held: RowsHeld = afresh(&chat, &read).iter().collect();
        chat.ok(&BO, change.clone());
        let (root, now) = reread(&chat, &read, &held);
        let now: Vec<RowNow> = root.into_iter().chain(now).collect();
        assert_eq!(whole(&now), moved, "after {change:?}");
        assert_eq!(
            held.rows(now).expect("the rest is held"),
            afresh(&chat, &read),
            "the page is the one read afresh after {change:?}"
        );
    }
}

#[test]
fn a_row_another_reader_held_comes_whole_where_their_mark_is_on_it() {
    let mut chat = a_thread_of_three();
    chat.ok(&ADA, react(2, "👍", true));
    let held: RowsHeld = afresh(&chat, &thread_of(1, ADA)).iter().collect();
    let (_, now) = reread(&chat, &thread_of(1, CY), &held);
    assert_eq!(whole(&now), [2], "the mark on it was ada's own");
}

#[test]
fn a_row_answered_as_held_that_the_reader_has_not_is_refused() {
    let refused = RowsHeld::default().rows(vec![RowNow::Held(7)]);
    assert_eq!(refused.expect_err("nothing is held").code, "row_not_held");
}
