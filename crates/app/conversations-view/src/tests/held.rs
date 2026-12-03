//! What the view holds of the open conversation is what the reader reaches from where they stand:
//! rows far below a reader who read up go, and the room reads on as a window off its head.
use super::*;

fn room_of_rows(newest: u64) -> Room {
    let rows: Vec<MsgRow> = (1..=newest).map(|seq| row(seq, 7, "a row")).collect();
    Room {
        id: place(),
        at_tail: true,
        messages: Loadable::Ready(rows.into()),
        ..Room::default()
    }
}

fn held(room: &Room) -> Vec<u64> {
    (room.messages.ready().into_iter().flatten())
        .map(|row| row.seq)
        .collect()
}

#[test]
fn rows_far_below_a_reader_who_read_up_go_and_the_room_reads_on_as_a_window_off_its_head() {
    let mut room = room_of_rows(100);
    let kept = room.held_past(20, 10);
    assert_eq!(kept, Some(30), "a screenful below the last row shown stays");
    room.keep_to(30);
    assert_eq!(held(&room), (1..=30).collect::<Vec<_>>());
    assert!(room.landed, "the rows below are read again at the foot");
    assert!(!room.at_tail);
}

#[test]
fn rows_within_two_screenfuls_below_stay() {
    let room = room_of_rows(100);
    assert_eq!(room.held_past(80, 10), None);
}

#[test]
fn an_open_threads_root_below_stays_with_every_row_above_it() {
    let mut room = room_of_rows(100);
    room.threads.insert(
        60,
        Thread {
            root: 60,
            ..Thread::default()
        },
    );
    assert_eq!(room.held_past(20, 10), Some(60));
}
