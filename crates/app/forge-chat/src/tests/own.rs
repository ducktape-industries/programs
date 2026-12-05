//! Each change's own room on the same MockChain: opened, seated and told each event to whom it
//! concerns, archived as it ends; a room forge opened before is found and talked in.
use super::*;

const OWN: &str = "ducktape-industries-forge-chat:project:1";
const FORGE_OPENED: &str = "forge:project:5";

fn channel(chain: &MockChain, room: &str) -> Option<(String, bool)> {
    let query = chat::Query::Channel {
        channel_id: room.into(),
    };
    let chat::Reply::Channel(info) = chain.query(chat::PROGRAM, &query).unwrap() else {
        panic!("Channel answers a channel");
    };
    info.map(|info| (info.channel.name, info.channel.archived))
}

fn seated(chain: &MockChain, room: &str, account: u64) -> bool {
    let query = chat::Query::Seated {
        principal: Principal::Account(account),
        channel_ids: vec![room.into()],
    };
    let chat::Reply::Seated(ids) = chain.query(chat::PROGRAM, &query).unwrap() else {
        panic!("Seated answers ids");
    };
    !ids.is_empty()
}

fn told(chain: &MockChain, room: &str) -> Vec<(String, String, Vec<u64>)> {
    notices(chain, room)
        .into_iter()
        .map(|notice| (notice.group, notice.detail, notice.concerns))
        .collect()
}

fn own_room(chain: &MockChain, n: u64) -> String {
    let asked = Query::OwnRoom {
        repo: "project".into(),
        n,
    };
    let Reply::OwnRoom(room) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("OwnRoom answers a room");
    };
    room
}

fn change_of_room(chain: &MockChain, room: &str) -> Option<(String, u64)> {
    let asked = Query::ChangeOfRoom { room: room.into() };
    let Reply::ChangeOfRoom(change) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("ChangeOfRoom answers a change");
    };
    change
}

fn line(group: &str, detail: &str, concerns: &[u64]) -> (String, String, Vec<u64>) {
    (group.into(), detail.into(), concerns.to_vec())
}

#[test]
fn a_change_opens_its_own_room_seats_its_people_and_tells_each_event_there_to_whom_it_concerns() {
    let chain = world();
    tell(&chain, opened(1, branch("j-7/teach"))).unwrap();
    assert_eq!(own_room(&chain, 1), OWN);
    assert_eq!(change_of_room(&chain, OWN), Some(("project".into(), 1)));
    assert_eq!(
        channel(&chain, OWN),
        Some(("pr/project#1 Teach 1".into(), false))
    );
    assert!(seated(&chain, OWN, ADA_ACCOUNT), "its author is seated");
    tell(&chain, reviewed(1)).unwrap();
    assert!(seated(&chain, OWN, BO_ACCOUNT), "who reviews is seated");
    let merged = Watched::Merged {
        repo: "project".into(),
        n: 1,
        oid: "2".repeat(40),
        by: Principal::Account(ADA_ACCOUNT),
    };
    tell(&chain, merged).unwrap();
    assert_eq!(
        told(&chain, OWN),
        [
            line("opened project 1", "opened", &[BO_ACCOUNT]),
            line(
                "review 1 project 1",
                "review 1: changes requested",
                &[ADA_ACCOUNT]
            ),
            line("merged project 1", "merged into dev", &[]),
        ]
    );
    assert_eq!(
        channel(&chain, OWN),
        Some(("pr/project#1 Teach 1".into(), true)),
        "the room is archived as its change ends"
    );
}

#[test]
fn a_change_whose_room_forge_opened_talks_there_and_its_refused_archive_is_told() {
    let chain = world();
    let create = chat::Op::CreateChannel {
        channel_id: FORGE_OPENED.into(),
        name: "pr/project#5 Teach 5".into(),
        post_policy: chat::PostPolicy::Open,
    };
    chain
        .submit(
            Origin::Program(forge::PROGRAM.into()),
            chat::PROGRAM,
            &create,
        )
        .unwrap();
    assert_eq!(own_room(&chain, 5), FORGE_OPENED);
    assert_eq!(
        change_of_room(&chain, FORGE_OPENED),
        Some(("project".into(), 5))
    );
    assert_eq!(change_of_room(&chain, "j-7"), None);
    let edited = Watched::Edited {
        repo: "project".into(),
        n: 5,
        asked: vec![Principal::Account(BO_ACCOUNT)],
        by: Some(Principal::Account(ADA_ACCOUNT)),
    };
    tell(&chain, edited).unwrap();
    assert!(
        seated(&chain, FORGE_OPENED, BO_ACCOUNT),
        "who is asked is seated"
    );
    let head = Watched::Head {
        repo: "project".into(),
        n: 5,
        head: "3".repeat(40),
        by: Some(Principal::Account(ADA_ACCOUNT)),
    };
    tell(&chain, head).unwrap();
    let closed = Watched::Closed {
        repo: "project".into(),
        n: 5,
        by: Principal::Account(ADA_ACCOUNT),
    };
    tell(&chain, closed).unwrap();
    let new_head = format!("new head {}", "3".repeat(40));
    let told = told(&chain, FORGE_OPENED);
    assert_eq!(
        told[..3],
        [
            line("requested project 5", "review requested", &[BO_ACCOUNT]),
            line("head project 5", &new_head, &[BO_ACCOUNT]),
            line("closed project 5", "closed", &[BO_ACCOUNT]),
        ]
    );
    assert_eq!(told[3].0, "archive refused project 5");
    assert_eq!(
        channel(&chain, FORGE_OPENED).map(|(_, archived)| archived),
        Some(false),
        "forge's room stays open until its owner's policy admits this program"
    );
}

#[test]
fn a_head_that_moves_on_a_change_with_no_one_to_tell_posts_nothing() {
    let chain = world();
    tell(&chain, opened(1, branch("j-7/teach"))).unwrap();
    let head = Watched::Head {
        repo: "project".into(),
        n: 1,
        head: "3".repeat(40),
        by: Some(Principal::Account(ADA_ACCOUNT)),
    };
    tell(&chain, head).unwrap();
    assert_eq!(
        told(&chain, OWN),
        [line("opened project 1", "opened", &[BO_ACCOUNT])]
    );
}

#[test]
fn a_change_that_leaves_its_merge_line_tells_its_author_why() {
    let chain = world();
    tell(&chain, opened(1, branch("j-7/teach"))).unwrap();
    let left = Watched::Left {
        repo: "project".into(),
        n: 1,
        into: b"refs/heads/dev".to_vec(),
        reason: "merge failed on its merge commit 222222222222".into(),
    };
    tell(&chain, left).unwrap();
    assert_eq!(
        told(&chain, OWN).last(),
        Some(&line(
            "left the merge line project 1",
            "left the merge line into dev: merge failed on its merge commit 222222222222",
            &[ADA_ACCOUNT]
        ))
    );
}
