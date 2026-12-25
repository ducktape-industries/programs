//! What a folder shared with a group offers the group's members, and what it offers anyone else, as
//! the real ownership program judges both.
use ownership::{GroupId, Party, Writers};
use view::methods::LinkPlace;

use super::*;

const ROTA: &str = "/shared/rota";

fn press(cx: &mut TestAppContext, id: &str) {
    cx.simulate_click(id);
    cx.run_until_parked();
}

fn owned(net: &Network, who: u64, op: &ownership::Op) -> Vec<u8> {
    net.submit(who, ownership::PROGRAM, op).unwrap()
}

// Ada's folder and the week in it, and a group of `members` she manages.
fn a_rota(net: &Network, members: Vec<u64>) -> GroupId {
    let ada = net.person("ada");
    guarded(net, ada, ROTA);
    let week = put(net, "/shared/rota/week.txt", b"Monday: Ada");
    commit(net, ada, "Write the week", vec![week]);
    let kitchen = ownership::Op::CreateGroup {
        name: "Kitchen".into(),
        manager: Party::Account(ada),
        members,
    };
    abi::decode(&owned(net, ada, &kitchen)).expect("a group id")
}

fn shared_with(net: &Network, group: GroupId) {
    let ada = net.person("ada");
    let kitchen = Writers::Listed(vec![Party::Group(group)]);
    let relink = ownership::Op::Relink {
        program: files::PROGRAM.into(),
        key: files::guard_key(ROTA),
        policy: policy(net, ada, "Kitchen", kitchen),
    };
    owned(net, ada, &relink);
}

fn handed_to(net: &Network, group: GroupId) {
    let hand = ownership::Op::Transfer {
        program: files::PROGRAM.into(),
        key: files::guard_key(ROTA),
        to: Party::Group(group),
    };
    owned(net, net.person("ada"), &hand);
}

fn at_the_rota(net: &Network) -> TestAppContext {
    to_the_rota(desktop(net))
}

fn to_the_rota(mut cx: TestAppContext) -> TestAppContext {
    press(&mut cx, "files/place/shared");
    press(&mut cx, "files/entry/rota");
    cx
}

#[test]
fn a_folder_shared_with_a_group_is_its_members_to_write_and_nobody_elses() {
    for member in [true, false] {
        let net = seeded();
        let members = member.then(|| net.me());
        let group = a_rota(&net, members.into_iter().collect());
        shared_with(&net, group);
        let mut cx = at_the_rota(&net);
        assert!(cx.has_text("week.txt"), "{:?}", cx.texts());
        assert!(cx.has_text("ada and Kitchen (group)"), "{:?}", cx.texts());
        assert_eq!(
            cx.find("files/begin/new-folder").is_some(),
            member,
            "a member adds to the folder: {member}"
        );
        press(&mut cx, "files/entry/week.txt");
        assert_eq!(
            cx.find("files/begin/edit").is_some(),
            member,
            "a member writes the file: {member}"
        );
    }
}

#[test]
fn a_members_edit_of_a_file_shared_with_their_group_is_written() {
    let net = seeded();
    let group = a_rota(&net, vec![net.me()]);
    shared_with(&net, group);
    let mut cx = at_the_rota(&net);
    press(&mut cx, "files/entry/week.txt");
    press(&mut cx, "files/begin/edit");
    cx.simulate_input("files/write/text", "Tuesday: Dev");
    press(&mut cx, "files/write/submit");
    assert!(cx.has_text("Tuesday: Dev"), "{:?}", cx.texts());
    assert!(!cx.has_text("Monday: Ada"), "{:?}", cx.texts());
}

#[test]
fn a_folder_a_group_owns_is_its_members_to_hand_over_and_nobody_elses() {
    for member in [true, false] {
        let net = seeded();
        let members = member.then(|| net.me());
        let group = a_rota(&net, members.into_iter().collect());
        handed_to(&net, group);
        let mut cx = at_the_rota(&net);
        assert_eq!(cx.find("files/begin/new-folder").is_some(), member);
        press(&mut cx, "files-policy");
        for change in ["relink", "transfer"] {
            assert_eq!(
                cx.find(&format!("files-policy/{change}")).is_some(),
                member,
                "a member may {change} it: {member}"
            );
        }
    }
}

#[test]
fn a_press_on_a_folder_the_policy_governs_opens_it_with_no_sheet_over_it() {
    let net = seeded();
    let group = a_rota(&net, vec![net.me()]);
    shared_with(&net, group);
    let mut cx = to_the_rota(linked(&net));
    press(&mut cx, "files-policy");
    assert!(cx.find("files-policy/sheet").is_some(), "{:?}", cx.texts());
    let key: String = (files::guard_key(ROTA).iter())
        .map(|byte| format!("{byte:02x}"))
        .collect();
    press(
        &mut cx,
        &format!("files-policy/item/{}/{key}", files::PROGRAM),
    );
    let opened = cx.host().visited(LinkPlace::Here);
    let [link] = opened.as_slice() else {
        panic!("one press opens one folder: {opened:?}")
    };
    assert!(link.ends_with("/files/shared/rota"), "{link}");
    assert!(cx.find("files-policy/sheet").is_none(), "{:?}", cx.texts());
}
