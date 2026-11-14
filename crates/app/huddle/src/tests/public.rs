use super::*;
use crate::PublicRoom;
use store::{PageRequest, PageResponse};

fn room(line: &Line, id: &str) -> Option<PublicRoom> {
    let Reply::PublicRoom(room) =
        Huddle::query(&line.reads(), Query::PublicRoom { id: id.into() }).unwrap()
    else {
        panic!("public room reply");
    };
    room
}

fn rooms(line: &Line, page: PageRequest) -> PageResponse<PublicRoom> {
    let Reply::PublicRooms(rooms) =
        Huddle::query(&line.reads(), Query::PublicRooms { page }).unwrap()
    else {
        panic!("public rooms reply");
    };
    rooms
}

#[test]
fn public_join_is_not_an_invitation_and_end_revokes_every_seat() {
    let mut line = Line::default();
    line.ok(
        ADA,
        Op::Start {
            call: "private".into(),
            invited: vec![],
        },
    );
    assert!(room(&line, "private").is_none());
    assert_eq!(
        line.refused(
            BO,
            Op::Join {
                call: "private".into()
            }
        ),
        code::UNAUTHORIZED
    );
    line.ok(
        ADA,
        Op::StartPublic {
            call: CALL.into(),
            title: Some("  Team room  ".into()),
        },
    );
    line.ok(BO, Op::Join { call: CALL.into() });
    let listed = room(&line, CALL).unwrap();
    assert_eq!(listed.title.as_deref(), Some("Team room"));
    assert_eq!((listed.creator, listed.participants), (ADA, 2));
    assert!(line.call().invited.is_empty());
    assert!(!line.call().asked(BO));
    assert_eq!(line.call().people().collect::<Vec<_>>(), vec![ADA, BO]);
    assert!(line.ringing(BO).is_empty());
    assert_eq!(line.mine(BO), vec![CALL.to_owned()]);
    assert_eq!(line.row(CALL, Some(BO)), Some(seat()));
    assert!(line.row(CALL, None).is_none());
    line.ok(ADA, Op::End { call: CALL.into() });
    assert!(room(&line, CALL).is_none());
    assert!(line.row(CALL, Some(ADA)).is_none());
    assert!(line.row(CALL, Some(BO)).is_none());
    assert!(line.mine(BO).is_empty());
}

#[test]
fn public_leave_rejoin_and_last_leave_own_the_actual_seats() {
    let mut line = Line::default();
    line.ok(
        ADA,
        Op::StartPublic {
            call: CALL.into(),
            title: Some("  ".into()),
        },
    );
    assert!(room(&line, CALL).unwrap().title.is_none());
    line.ok(BO, Op::Join { call: CALL.into() });
    line.ok(BO, Op::Leave { call: CALL.into() });
    assert!(line.row(CALL, Some(BO)).is_none());
    assert!(line.mine(BO).is_empty());
    line.ok(BO, Op::Join { call: CALL.into() });
    assert_eq!(room(&line, CALL).unwrap().participants, 2);
    line.ok(ADA, Op::Leave { call: CALL.into() });
    line.ok(BO, Op::Leave { call: CALL.into() });
    assert!(room(&line, CALL).is_none());
    assert!(rooms(&line, PageRequest::default()).items.is_empty());
    assert!(line.row(CALL, Some(BO)).is_none());
    assert_eq!(
        line.refused(CY, Op::Join { call: CALL.into() }),
        code::UNAUTHORIZED
    );
}

#[test]
fn bounded_candidate_pages_reach_all_active_rooms_after_empty_pages() {
    let mut line = Line::default();
    for n in 0..40 {
        line.ok(
            ADA,
            Op::StartPublic {
                call: format!("room-{n:03}"),
                title: None,
            },
        );
    }
    for n in 0..40 {
        let id = format!("room-{n:03}");
        line.ok(ADA, Op::End { call: id.clone() });
        let ctx = line.store.exec(line.env());
        crate::state::PUBLIC.put(&ctx, &id, &None);
    }
    line.now = WAIT_SECONDS + 1;
    for n in 40..80 {
        line.ok(
            ADA,
            Op::StartPublic {
                call: format!("room-{n:03}"),
                title: None,
            },
        );
    }
    let first = rooms(&line, PageRequest::default());
    assert!(first.items.is_empty(), "{first:?}");
    assert!(first.next.is_some());
    let mut after = None;
    let mut cursors = std::collections::BTreeSet::new();
    let mut ids = Vec::new();
    loop {
        let page = rooms(
            &line,
            PageRequest {
                after,
                limit: Some(2),
            },
        );
        assert!(page.items.len() <= 2);
        ids.extend(page.items.into_iter().map(|room| room.id));
        match page.next {
            Some(next) => {
                assert!(cursors.insert(next.clone()));
                after = Some(next);
            }
            None => break,
        }
    }
    assert_eq!(
        ids,
        (40..80).map(|n| format!("room-{n:03}")).collect::<Vec<_>>()
    );
}

#[test]
fn a_public_host_alone_stays_discoverable_and_joinable_past_private_waits() {
    let mut line = Line::default();
    line.ok(
        ADA,
        Op::StartPublic {
            call: CALL.into(),
            title: None,
        },
    );
    line.now = WAIT_SECONDS / 2;
    line.ok(ADA, Op::Join { call: CALL.into() });
    line.now = WAIT_SECONDS;
    line.ok(ADA, Op::Join { call: CALL.into() });
    line.now = WAIT_SECONDS + RING_SECONDS + 1;
    assert!(
        room(&line, CALL).is_some(),
        "public hosting must not expire like an unanswered private call"
    );
    assert!(
        rooms(&line, PageRequest::default())
            .items
            .iter()
            .any(|room| room.id == CALL)
    );
    line.ok(BO, Op::Join { call: CALL.into() });
    assert_eq!(room(&line, CALL).unwrap().participants, 2);
}

#[test]
fn a_public_host_gone_unheard_is_listed_no_more() {
    let mut line = Line::default();
    line.ok(
        ADA,
        Op::StartPublic {
            call: CALL.into(),
            title: None,
        },
    );
    line.now = WAIT_SECONDS;
    assert!(room(&line, CALL).is_none());
}
