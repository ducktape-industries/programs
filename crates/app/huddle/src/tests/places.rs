use super::*;
use crate::{Place, Placed};
use chat::{ChannelInfo, ChannelRow, PostPolicy, Principal};
use store::PageRequest;

const TEAM: &str = "team";
const LOBBY: &str = "lobby";
const SHUT: &str = "shut";

struct Rooms;

impl Program for Rooms {
    const NAME: &'static str = chat::PROGRAM;
    type Op = ();
    type Query = chat::Query;
    type Reply = chat::Reply;

    fn query(_ctx: &QueryCtx, query: chat::Query) -> Result<chat::Reply, Error> {
        match query {
            chat::Query::Channel { channel_id } => Ok(chat::Reply::Channel(room(&channel_id))),
            chat::Query::Seated {
                principal,
                channel_ids,
            } => Ok(chat::Reply::Seated(
                channel_ids
                    .into_iter()
                    .filter(|channel| seated(channel, &principal))
                    .collect(),
            )),
            other => panic!("huddle asked chat {other:?}"),
        }
    }
}

fn room(id: &str) -> Option<ChannelInfo> {
    let (post_policy, archived) = match id {
        TEAM => (PostPolicy::MembersOnly, false),
        LOBBY => (PostPolicy::Open, false),
        SHUT => (PostPolicy::Open, true),
        _ => return None,
    };
    Some(ChannelInfo {
        channel: ChannelRow {
            id: id.into(),
            name: id.into(),
            created_at: 0,
            post_policy,
            owner: Principal::Account(ADA),
            archived,
        },
        head_seq: 0,
        meta: Default::default(),
    })
}

fn seated(channel: &str, principal: &Principal) -> bool {
    let in_team = channel == TEAM;
    in_team && *principal == Principal::Account(BO)
}

fn line() -> Line {
    let line = Line::default();
    line.store
        .sibling::<Rooms>(chat::PROGRAM, &MockHost::default());
    line
}

fn at(channel: &str, thread: Option<u64>) -> Place {
    Place {
        channel: channel.into(),
        thread,
    }
}

fn start_in(call: &str, place: &Place) -> Op {
    Op::StartIn {
        call: call.into(),
        place: place.clone(),
        invited: vec![],
    }
}

fn join(call: &str) -> Op {
    Op::Join { call: call.into() }
}

fn leave(call: &str) -> Op {
    Op::Leave { call: call.into() }
}

fn in_place(line: &Line, place: &Place) -> Option<Placed> {
    let Reply::Placed(placed) = Huddle::query(
        &line.reads(),
        Query::InPlace {
            place: place.clone(),
        },
    )
    .unwrap() else {
        panic!("placed reply");
    };
    placed
}

fn label(line: &Line, call: &str) -> Option<String> {
    let Reply::LinkPreviews(page) = Huddle::query(
        &line.reads(),
        Query::LinkPreviews {
            paths: vec![vec!["call".into(), call.into()]],
            page: PageRequest {
                after: None,
                limit: Some(1),
            },
        },
    )
    .unwrap() else {
        panic!("link previews reply");
    };
    page.items.into_iter().next().and_then(|(_, label)| label)
}

#[test]
fn a_members_only_room_holds_one_live_call_that_its_members_join() {
    let mut line = line();
    let team = at(TEAM, None);
    assert_eq!(line.refused(CY, start_in("c1", &team)), code::UNAUTHORIZED);
    line.ok(BO, start_in("c1", &team));
    assert_eq!(
        in_place(&line, &team),
        Some(Placed {
            call: "c1".into(),
            caller: BO,
            joined: 1,
            started: 0,
        })
    );
    assert_eq!(
        line.refused(ADA, start_in("c2", &team)),
        code::ALREADY_EXISTS
    );
    assert_eq!(line.refused(CY, join("c1")), code::UNAUTHORIZED);
    line.ok(ADA, join("c1"));
    line.ok(ADA, join("c1"));
    assert_eq!(label(&line, "c1").as_deref(), Some("Huddle · live · 2"));
    line.now += 120;
    line.ok(ADA, leave("c1"));
    line.ok(BO, leave("c1"));
    assert_eq!(in_place(&line, &team), None);
    assert_eq!(label(&line, "c1").as_deref(), Some("Huddle · ended · 2m"));
    line.ok(ADA, start_in("c2", &team));
    assert_eq!(
        in_place(&line, &team).map(|placed| placed.call),
        Some("c2".to_owned())
    );
}

#[test]
fn a_call_over_without_a_write_leaves_its_place_to_the_next() {
    let mut line = line();
    let team = at(TEAM, None);
    line.ok(BO, start_in("c1", &team));
    line.now += WAIT_SECONDS;
    assert_eq!(in_place(&line, &team), None);
    assert_eq!(label(&line, "c1").as_deref(), Some("Huddle · ended"));
    line.ok(ADA, start_in("c2", &team));
    assert_eq!(
        in_place(&line, &team).map(|placed| placed.call),
        Some("c2".to_owned())
    );
}

#[test]
fn a_place_call_whose_people_go_unheard_leaves_its_place_to_the_next() {
    let mut line = line();
    let team = at(TEAM, None);
    line.ok(BO, start_in("c1", &team));
    line.ok(ADA, join("c1"));
    line.now += WAIT_SECONDS / 2;
    line.ok(ADA, join("c1"));
    line.now += WAIT_SECONDS / 2;
    assert_eq!(
        in_place(&line, &team).map(|placed| placed.joined),
        Some(1),
        "Bo went unheard"
    );
    assert_eq!(label(&line, "c1").as_deref(), Some("Huddle · live · 1"));
    line.now += WAIT_SECONDS / 2;
    assert_eq!(in_place(&line, &team), None, "no one is heard");
    line.ok(ADA, start_in("c2", &team));
}

#[test]
fn joining_through_a_place_counts_toward_the_calls_room() {
    let mut line = line();
    let lobby = at(LOBBY, None);
    line.ok(ADA, start_in("c1", &lobby));
    for account in 100..100 + MAX_PEOPLE as u64 - 1 {
        line.ok(account, join("c1"));
    }
    assert_eq!(line.refused(99, join("c1")), code::CAPACITY);
    line.ok(100, join("c1"));
}

#[test]
fn joiners_gone_unheard_make_room_for_new_ones() {
    let mut line = line();
    let lobby = at(LOBBY, None);
    line.ok(ADA, start_in("c1", &lobby));
    for account in 100..100 + MAX_PEOPLE as u64 - 1 {
        line.ok(account, join("c1"));
    }
    assert_eq!(line.refused(99, join("c1")), code::CAPACITY);
    line.now += WAIT_SECONDS / 2;
    line.ok(ADA, join("c1"));
    line.ok(100, join("c1"));
    line.now += WAIT_SECONDS / 2;
    line.ok(99, join("c1"));
    assert_eq!(in_place(&line, &lobby).map(|placed| placed.joined), Some(3));
}

#[test]
fn threads_are_places_of_their_own_and_open_rooms_take_anyone() {
    let mut line = line();
    let lobby = at(LOBBY, None);
    let thread = at(LOBBY, Some(7));
    line.ok(CY, start_in("c1", &lobby));
    line.ok(CY, start_in("c2", &thread));
    let Reply::LiveChannels(live) = Huddle::query(
        &line.reads(),
        Query::InChannels {
            channels: vec![TEAM.into(), LOBBY.into(), "nowhere".into()],
        },
    )
    .unwrap() else {
        panic!("live channels reply");
    };
    assert_eq!(live, vec![LOBBY.to_owned()]);
    let Reply::HeldAt(held) =
        Huddle::query(&line.reads(), Query::HeldAt { call: "c2".into() }).unwrap()
    else {
        panic!("held at reply");
    };
    assert_eq!(held, Some(thread.clone()));
    line.ok(DEE, join("c2"));
    assert_eq!(
        in_place(&line, &thread).map(|placed| placed.joined),
        Some(2)
    );
    assert_eq!(
        line.refused(CY, start_in("c3", &at(SHUT, None))),
        code::UNAUTHORIZED
    );
    assert_eq!(
        line.refused(CY, start_in("c3", &at("nowhere", None))),
        code::UNAUTHORIZED
    );
}

#[test]
fn a_call_held_nowhere_still_takes_only_those_asked() {
    let mut line = line();
    line.ok(
        ADA,
        Op::Start {
            call: "c1".into(),
            invited: vec![BO],
        },
    );
    assert_eq!(line.refused(CY, join("c1")), code::UNAUTHORIZED);
    line.ok(BO, join("c1"));
    let Reply::HeldAt(held) =
        Huddle::query(&line.reads(), Query::HeldAt { call: "c1".into() }).unwrap()
    else {
        panic!("held at reply");
    };
    assert_eq!(held, None);
}
