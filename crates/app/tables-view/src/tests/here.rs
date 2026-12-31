//! Two people with one table open over the test relay: who is in a cell to write in it shows to the
//! other for as long as they are, and who only looks doesn't.
use tables_contract::{Drawn, presence};
use view::methods::{HostRandom, HostVisible};
use view::testing::Relay;

use super::ways::save;
use super::*;

const ROOM: &str = "table/1";
/// As the relay counts the views linked to it.
const KIRI: u64 = 1;
const TANE: u64 = 2;

fn sits(cx: &mut TestAppContext, relay: &Relay, account: u64, route: &str) {
    relay.link(cx);
    let known = [(KIRI, "Kiri"), (TANE, "Tane Hale")].map(|(number, name)| {
        Known::from(Profile {
            number,
            name: name.into(),
            kind: Whose::User,
        })
    });
    let host = cx.host();
    host.handle::<Asked<identity_role::Contract>>(move |asked| {
        Ok(found(&known, &asked).expect("whom the view asks identity for"))
    });
    host.handle::<HostRandom>(|n| Ok(vec![7; n as usize]));
    seated(cx, Some(account), route);
    cx.host().stream::<HostVisible>().send(true);
    cx.run_until_parked();
}

fn both(net: &Net, relay: &Relay, route: &str) -> [TestAppContext; 2] {
    [KIRI, TANE].map(|account| {
        let mut cx = handled(net);
        sits(&mut cx, relay, account, route);
        cx
    })
}

fn hear(people: &mut [TestAppContext; 2]) {
    for _ in 0..6 {
        for cx in people.iter_mut() {
            cx.run_until_parked();
        }
    }
}

/// The cells of the first columns in which it says that somebody is writing.
fn written(cx: &TestAppContext) -> Vec<(u64, u32)> {
    let cells = (1..=4).flat_map(|row| (1..=4).map(move |column| (row, column)));
    let says_so = |at: &(u64, u32)| {
        let cell = cx.find(&format!("cell-{}-{}", at.0, at.1));
        cell.is_some_and(|cell| format!("{cell:?}").contains("is writing here"))
    };
    cells.filter(says_so).collect()
}

fn is_alone(cx: &TestAppContext) -> bool {
    written(cx).is_empty()
}

#[test]
fn a_cell_somebody_is_in_says_so_to_the_others_until_they_leave_it() {
    let net = Net::started();
    let relay = Relay::new();
    let mut people = both(&net, &relay, "1");
    hear(&mut people);
    assert!(is_alone(&people[1]), "who only looks is told to nobody");

    press(&mut people[0], "cell-2-3");
    hear(&mut people);
    assert_eq!(written(&people[1]), [(2, 3)]);
    assert!(format!("{:?}", people[1].node("table-row-2")).contains("Kiri"));
    assert!(is_alone(&people[0]), "nobody is told of themselves");

    key(&mut people[0], "cell-2-3", "tab");
    hear(&mut people);
    assert_eq!(written(&people[1]), [(2, 4)]);

    key(&mut people[0], "cell-2-4", "escape");
    hear(&mut people);
    assert!(is_alone(&people[1]));
    press(&mut people[0], "cell-3-1");
    hear(&mut people);
    assert_eq!(
        written(&people[1]),
        [(3, 1)],
        "back in a cell, on a track anew"
    );
}

#[test]
fn two_who_are_in_one_cell_each_see_the_other() {
    let net = Net::started();
    let relay = Relay::new();
    let mut people = both(&net, &relay, "1");
    for cx in &mut people {
        press(cx, "cell-2-1");
    }
    hear(&mut people);
    let row = |cx: &TestAppContext| format!("{:?}", cx.node("table-row-2"));
    assert!(row(&people[0]).contains("Tane Hale"));
    assert!(row(&people[1]).contains("Kiri"));
}

#[test]
fn a_page_that_is_put_away_says_nothing_until_it_is_back() {
    let net = Net::started();
    let relay = Relay::new();
    let mut people = both(&net, &relay, "1");
    press(&mut people[0], "cell-2-1");
    people[0].host().stream::<HostVisible>().send(false);
    hear(&mut people);
    assert!(is_alone(&people[1]));
    people[0].host().stream::<HostVisible>().send(true);
    hear(&mut people);
    assert_eq!(written(&people[1]), [(2, 1)]);
    relay.reconnects(&people[0]);
    hear(&mut people);
    assert_eq!(written(&people[1]), [(2, 1)]);
}

#[test]
fn whoever_comes_first_opens_the_room_and_whoever_comes_later_hears_who_is_there() {
    let net = Net::started();
    let relay = Relay::new();
    relay.hold(ROOM);
    let mut first = handled(&net);
    sits(&mut first, &relay, KIRI, "1");
    press(&mut first, "cell-2-1");
    assert_eq!(sent(&first), [Op::PrepareLive { table: 1 }]);
    relay.grant(ROOM, None, presence::grant());
    let mut later = handled(&net);
    sits(&mut later, &relay, TANE, "1");
    assert!(sent(&later).is_empty());
    let mut people = [first, later];
    hear(&mut people);
    assert_eq!(written(&people[1]), [(2, 1)]);
}

#[test]
fn where_a_row_is_drawn_as_one_thing_it_says_who_is_in_it() {
    let net = Net::started();
    net.does(ADA, save("Board", Some("Stage"), Drawn::Board));
    let relay = Relay::new();
    let mut people = both(&net, &relay, "1");
    press(&mut people[0], "cell-2-1");
    people[1]
        .host()
        .stream::<HostRoute>()
        .send("1/view/1".into());
    hear(&mut people);
    let says_so = |cx: &TestAppContext, id: &str| {
        let node = cx.find(id).map(|node| format!("{node:?}"));
        node.is_some_and(|node| node.contains("Kiri is writing here"))
    };
    assert!(says_so(&people[1], "table-card-2"));
    assert!(!says_so(&people[1], "table-card-3"));
    people[1].simulate_touch(true);
    people[1].host().stream::<HostRoute>().send("1".into());
    hear(&mut people);
    assert!(says_so(&people[1], "table-row-2"));
}
