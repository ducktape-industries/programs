//! Who can edit a repository and a change (`policies.rs`): the rows and sheets say what ownership
//! records, its owner relinks from them, and what the reader may do follows the item's policy once
//! read, the rule from before policies for an item with no record.
use abi::open::Open;
use identity_role::PageRows;
use ownership_role::{
    Contract, Grouped, Letting, Of, Op, Owned, Party, Policy, Query, Reply, WhichGroup, Writers,
};
use program::Party as Listed;

use super::*;

fn custody() -> Vec<u8> {
    forge::owned_repo_key("project")
}

fn settings_row_key() -> Vec<u8> {
    forge::owned_settings_key("project")
}

fn authorship() -> Vec<u8> {
    forge::owned_change_key("project", 1)
}

fn account(number: u64) -> Party {
    Party::Account(number)
}

fn a_policy(id: u64, owner: u64, name: &str, write: Writers) -> Policy {
    Policy {
        id,
        owner: account(owner),
        name: name.into(),
        write,
        retired: false,
        switched_to: None,
    }
}

const RAE: u64 = 2;
// a group with Rae in it and no one else
const TEAM: u64 = 4;

type Held = (Vec<u8>, u64, Policy);

/// Whose something of `owner`'s is under a policy, and who of `asked` may write it.
fn under(owner: u64, policy: &Policy, asked: &[u64]) -> Owned {
    let lists = |number: u64, parties: &[Party]| {
        let team = (number == RAE).then_some(Party::Group(TEAM));
        let mut acts_for = team.into_iter().chain([account(number)]);
        acts_for.any(|party| parties.contains(&party))
    };
    let may = |number: &u64| match &policy.write {
        Writers::Anyone => true,
        Writers::Owner => *number == owner,
        Writers::Listed(parties) => (*number == owner) | lists(*number, parties),
    };
    Owned {
        owner: account(owner),
        policy: policy.id,
        policy_owner: policy.owner.clone(),
        name: policy.name.clone(),
        write: policy.write.clone(),
        retired: policy.retired,
        revision: 1,
        lets: asked.iter().copied().filter(may).collect(),
    }
}

fn owned(cx: &TestAppContext, records: Vec<Held>, policies: Vec<Policy>) {
    cx.host().handle::<ProgramQuery<Contract>>(move |query| {
        Ok(match query {
            Query::Rule {
                of: Of::Item { key, .. },
                lets,
            } => {
                let held = records.iter().find(|(held, ..)| *held == key);
                let held = held.map(|(_, owner, policy)| under(*owner, policy, &lets));
                Reply::Rule(held.as_ref().map(Open::of))
            }
            Query::Policies { .. } => Reply::Policies(PageResponse {
                height: 1,
                items: policies.clone(),
                next: None,
            }),
            Query::GroupWith {
                of: WhichGroup::Number(id),
                ..
            } => {
                let kitchen = Grouped {
                    id,
                    name: "kitchen".into(),
                    manager: account(1),
                    members: PageRows {
                        items: Vec::new(),
                        next: None,
                    },
                };
                Reply::GroupWith((id == TEAM).then(|| Open::of(&kitchen)))
            }
            query => panic!("unexpected ownership query: {query:?}"),
        })
    });
    cx.host()
        .handle::<Submit<Contract>>(|_| Ok(view::testing::applied(Vec::new())));
}

fn opened_owned(
    account: u64,
    records: Vec<Held>,
    policies: Vec<Policy>,
) -> (TestAppContext, Entity<Forge>) {
    let (mut cx, view) = booted_as("default", account);
    owned(&cx, records, policies);
    cx.simulate_click("forge-repo-project-open");
    cx.run_until_parked();
    (cx, view)
}

fn change_owned(
    account: u64,
    records: Vec<Held>,
    policies: Vec<Policy>,
) -> (TestAppContext, Entity<Forge>) {
    let (mut cx, view) = opened_owned(account, records, policies);
    cx.simulate_click("forge-tab-changes");
    cx.run_until_parked();
    cx.simulate_click("forge-change-1");
    cx.run_until_parked();
    (cx, view)
}

fn access_anyone(cx: &TestAppContext) {
    cx.host()
        .handle::<ProgramQuery<access_role::Contract>>(|query| {
            Ok(match query {
                access_role::Query::Writers { .. } => {
                    access_role::Reply::Writers(access_role::Writers::Anyone)
                }
                other => panic!("unexpected access query: {other:?}"),
            })
        });
}

fn opened_open(
    account: u64,
    records: Vec<Held>,
    policies: Vec<Policy>,
) -> (TestAppContext, Entity<Forge>) {
    let (mut cx, view) = booted_as("default", account);
    owned(&cx, records, policies);
    access_anyone(&cx);
    cx.simulate_click("forge-repo-project-open");
    cx.run_until_parked();
    (cx, view)
}

fn change_open(
    account: u64,
    records: Vec<Held>,
    policies: Vec<Policy>,
) -> (TestAppContext, Entity<Forge>) {
    let (mut cx, view) = opened_open(account, records, policies);
    cx.simulate_click("forge-tab-changes");
    cx.run_until_parked();
    cx.simulate_click("forge-change-1");
    cx.run_until_parked();
    (cx, view)
}

fn settings(cx: &mut TestAppContext) {
    cx.simulate_click("forge-tab-settings");
    cx.run_until_parked();
}

#[test]
fn the_settings_say_who_can_edit_the_repository_and_its_owner_relinks_it() {
    let mine = a_policy(4, 1, "Only me", Writers::Owner);
    let team = a_policy(5, 1, "Team", Writers::Listed(vec![account(2)]));
    let (mut cx, _) = opened_owned(1, vec![(custody(), 1, mine.clone())], vec![mine, team]);
    settings(&mut cx);
    assert!(cx.has_text("Only you"), "{:?}", cx.texts());
    cx.simulate_click("forge-repo-policy");
    cx.run_until_parked();
    cx.assert_steady_sheet("forge-repo-policy/sheet");
    cx.simulate_click("forge-repo-policy/relink");
    cx.run_until_parked();
    assert!(cx.has_text("In use · Only you"), "{:?}", cx.texts());
    cx.assert_steady_sheet("forge-repo-policy/sheet");
    assert!(cx.has_text("You and Rae"), "{:?}", cx.texts());
    cx.simulate_click("forge-repo-policy/relink/5");
    cx.run_until_parked();
    let sent = cx.host().requests::<Submit<Contract>>();
    assert!(
        matches!(sent.as_slice(), [Op::LetWrite { program, key, like: Some(5), .. }] if program == forge::PROGRAM && *key == custody()),
        "{sent:?}"
    );
    assert!(
        cx.find("forge-repo-policy/sheet").is_none(),
        "the landed relink closes it"
    );
}

#[test]
fn the_repository_policy_decides_merge_and_settings_over_an_open_access_list() {
    let team = a_policy(5, 1, "Team", Writers::Listed(vec![account(2)]));
    let records = || vec![(custody(), 1, team.clone())];
    let (cx, _) = change_open(2, records(), vec![team.clone()]);
    assert!(!disabled(&cx, "forge-merge"), "the policy admits Rae");
    assert!(!cx.has_text(&words::MERGED_BY_WRITERS));
    let (mut cx, _) = opened_open(2, records(), vec![team.clone()]);
    settings(&mut cx);
    assert!(!disabled(&cx, "forge-settings-save"));
    assert!(
        disabled(&cx, "forge-settings-grant"),
        "access's list stays its owner's to set"
    );
    let (cx, _) = change_open(9, records(), vec![team]);
    assert!(disabled(&cx, "forge-merge"), "the policy leaves Wren out");
    assert!(cx.has_text(&words::MERGED_BY_WRITERS), "{:?}", cx.texts());
}

#[test]
fn the_change_details_say_who_can_edit_it_and_its_policy_decides_edit() {
    let open = a_policy(3, 1, "Open", Writers::Anyone);
    let (cx, _) = change_open(2, vec![(authorship(), 1, open.clone())], vec![open]);
    assert!(cx.find("forge-change-policy").is_some());
    assert!(cx.has_text("Anyone"), "{:?}", cx.texts());
    assert!(
        !disabled(&cx, "forge-edit-change"),
        "the change's policy admits Rae"
    );
    assert!(
        !disabled(&cx, "forge-merge"),
        "the repository has no record, so no policy narrows it: the guard leaves it open"
    );
}

#[test]
fn the_owner_on_record_decides_and_an_author_still_closes_their_own_change() {
    let tals = a_policy(6, 4, "Only me", Writers::Owner);
    let records = || vec![(custody(), 4, tals.clone())];
    let (cx, _) = change_owned(1, records(), vec![tals.clone()]);
    assert!(disabled(&cx, "forge-merge"));
    assert!(!disabled(&cx, "forge-close-change"));
    let (mut cx, _) = opened_owned(1, records(), vec![tals]);
    settings(&mut cx);
    assert!(cx.has_text("Only Tal"), "{:?}", cx.texts());
    assert!(disabled(&cx, "forge-settings-save"));
    assert!(
        disabled(&cx, "forge-settings-grant"),
        "the owner on record sets who writes it"
    );
}

fn no_program_gates_access(cx: &TestAppContext) {
    cx.host().fills(abi::role::ACCESS, None);
}

fn owned_ops(cx: &TestAppContext) -> Vec<Op> {
    cx.host().requests::<Submit<Contract>>()
}

fn amends(add: Vec<Party>, remove: Vec<Party>) -> Op {
    Op::LetWrite {
        program: forge::PROGRAM.into(),
        key: custody(),
        name: "project writers".into(),
        to: Letting::Amended { add, remove },
        like: None,
    }
}

fn lets_rae_in() -> Op {
    amends(vec![account(RAE)], Vec::new())
}

fn grant_rae(cx: &mut TestAppContext) {
    settings(cx);
    cx.simulate_input("forge-settings-grant-input", "2");
    cx.simulate_click("forge-settings-grant");
    cx.run_until_parked();
}

#[test]
fn a_grant_says_who_comes() {
    let mine = a_policy(4, 1, "Only me", Writers::Owner);
    let records = vec![(custody(), 1, mine.clone())];
    let (mut cx, _) = opened_owned(1, records, vec![mine]);
    grant_rae(&mut cx);
    assert_eq!(
        amended_lists(&cx),
        [(vec![2], vec![])],
        "access's list too, while access gates"
    );
    assert_eq!(owned_ops(&cx), [lets_rae_in()]);
}

#[test]
fn a_member_of_a_group_the_policy_lists_merges_and_the_settings_name_the_group() {
    let team = a_policy(5, 1, "Team", Writers::Listed(vec![Party::Group(TEAM)]));
    let records = || vec![(custody(), 1, team.clone())];
    let (cx, _) = change_open(RAE, records(), vec![team.clone()]);
    assert!(!disabled(&cx, "forge-merge"), "Rae is in the group");
    let (cx, _) = change_open(9, records(), vec![team.clone()]);
    assert!(disabled(&cx, "forge-merge"), "Wren is not");
    let (mut cx, _) = opened_open(1, records(), vec![team.clone()]);
    settings(&mut cx);
    let named = cx.node(&format!("forge-writer-group-{TEAM}"));
    assert!(says(named, "kitchen (group)"), "{:?}", cx.texts());
}

#[test]
fn a_member_of_a_group_the_policy_lists_merges_only_where_access_lets_them_too() {
    let team = a_policy(5, 1, "Team", Writers::Listed(vec![Party::Group(TEAM)]));
    for (listed, merges) in [(RAE, true), (9, false)] {
        let (mut cx, _) = booted_as("default", RAE);
        owned(&cx, vec![(custody(), 1, team.clone())], vec![team.clone()]);
        access_lists(&cx, Ownership::Listed(vec![Listed::Account(listed)]));
        for press in [
            "forge-repo-project-open",
            "forge-tab-changes",
            "forge-change-1",
        ] {
            cx.simulate_click(press);
            cx.run_until_parked();
        }
        assert_eq!(
            !disabled(&cx, "forge-merge"),
            merges,
            "access lists {listed}"
        );
    }
}

#[test]
fn a_grant_and_a_revoke_send_back_no_one_they_read() {
    let both = Writers::Listed(vec![Party::Group(3), account(9)]);
    let team = a_policy(5, 1, "Team", both);
    let records = vec![(custody(), 1, team.clone())];
    let (mut cx, _) = opened_owned(1, records, vec![team]);
    grant_rae(&mut cx);
    cx.simulate_click("forge-settings-revoke-acct-9");
    cx.run_until_parked();
    assert_eq!(amended_lists(&cx), [(vec![2], vec![]), (vec![], vec![9])]);
    let without_wren = amends(Vec::new(), vec![account(9)]);
    assert_eq!(
        owned_ops(&cx),
        [lets_rae_in(), without_wren],
        "neither the group nor anyone another device took off meanwhile is named"
    );
}

#[test]
fn everyone_revoked_leaves_the_repository_to_its_owner_alone() {
    let open = a_policy(3, 1, "Open", Writers::Anyone);
    let mine = a_policy(4, 1, "Only me", Writers::Owner);
    let records = vec![(custody(), 1, open.clone())];
    let (mut cx, _) = opened_open(1, records, vec![open, mine]);
    no_program_gates_access(&cx);
    settings(&mut cx);
    cx.simulate_click("forge-settings-revoke-everyone");
    cx.run_until_parked();
    let sent = owned_ops(&cx);
    assert!(
        matches!(
            sent.as_slice(),
            [Op::LetWrite {
                to: Letting::Whole(Writers::Owner),
                ..
            }]
        ),
        "{sent:?}"
    );
}

#[test]
fn a_refused_grant_leaves_its_number_in_the_field_and_a_landed_one_lets_it_go() {
    let mine = a_policy(4, 1, "Only me", Writers::Owner);
    let (mut cx, _) = opened_owned(1, vec![(custody(), 1, mine.clone())], vec![mine]);
    no_program_gates_access(&cx);
    cx.host().handle::<Submit<Contract>>(|_| {
        Err(view::host::Error::new(
            ::program::code::UNAUTHORIZED,
            "project is account 4's",
        ))
    });
    grant_rae(&mut cx);
    let typed = |cx: &TestAppContext| cx.field_text("forge-settings-grant-input");
    assert_eq!(typed(&cx).as_deref(), Some("2"));
    let texts = cx.texts();
    assert!(
        texts.iter().any(|text| text.contains("account 4's")),
        "{texts:?}"
    );
    cx.host()
        .handle::<Submit<Contract>>(|_| Ok(view::testing::applied(Vec::new())));
    cx.simulate_click("forge-settings-grant");
    cx.run_until_parked();
    assert_eq!(typed(&cx).as_deref(), Some(""));
}

#[test]
fn a_grant_of_two_ops_on_a_network_that_runs_no_bulk_yet_sets_neither_and_says_so() {
    let mine = a_policy(4, 1, "Only me", Writers::Owner);
    let records = vec![(custody(), 1, mine.clone())];
    let (mut cx, _) = opened_owned(1, records, vec![mine]);
    let why = cx.host().runs_no_bulk();
    grant_rae(&mut cx);
    let texts = cx.texts();
    assert!(texts.iter().any(|text| text.contains(&why)), "{texts:?}");
    assert!(amended_lists(&cx).is_empty());
    assert!(owned_ops(&cx).is_empty());
}

#[test]
fn with_access_unbound_a_grant_is_one_op_that_a_network_running_no_bulk_yet_takes() {
    let mine = a_policy(4, 1, "Only me", Writers::Owner);
    let (mut cx, _) = opened_owned(1, vec![(custody(), 1, mine.clone())], vec![mine]);
    no_program_gates_access(&cx);
    cx.host().runs_no_bulk();
    grant_rae(&mut cx);
    assert!(
        cx.host()
            .requests::<Submit<access_role::Contract>>()
            .is_empty(),
        "access is unbound: nothing is sent to it"
    );
    assert_eq!(owned_ops(&cx), [lets_rae_in()]);
}

#[test]
fn the_policy_in_use_picked_again_closes_the_sheet_and_sends_nothing() {
    let mine = a_policy(4, 1, "Only me", Writers::Owner);
    let records = vec![(custody(), 1, mine.clone())];
    let (mut cx, _) = opened_owned(1, records, vec![mine]);
    settings(&mut cx);
    for id in [
        "forge-repo-policy",
        "forge-repo-policy/relink",
        "forge-repo-policy/relink/4",
    ] {
        cx.simulate_click(id);
        cx.run_until_parked();
    }
    assert!(cx.find("forge-repo-policy/sheet").is_none());
    assert!(owned_ops(&cx).is_empty());
}

#[test]
fn a_repository_handed_over_while_its_owners_sheet_is_open_says_whose_it_is() {
    for opens in ["forge-repo-policy/relink", "forge-repo-policy/transfer"] {
        let mine = a_policy(4, 1, "Only me", Writers::Owner);
        let records = vec![(custody(), 1, mine.clone())];
        let (mut cx, _) = opened_owned(1, records, vec![mine]);
        settings(&mut cx);
        for id in ["forge-repo-policy", opens] {
            cx.simulate_click(id);
            cx.run_until_parked();
        }
        assert!(cx.find(&format!("{opens}/head")).is_some());
        if opens == "forge-repo-policy/transfer" {
            cx.assert_fitted_sheet("forge-repo-policy/sheet");
        } else {
            cx.assert_steady_sheet("forge-repo-policy/sheet");
        }
        let tals = a_policy(6, 4, "Tal's own", Writers::Owner);
        owned(&cx, vec![(custody(), 4, tals.clone())], vec![tals]);
        cx.host().stand::<Contract>().moved();
        cx.run_until_parked();
        assert!(cx.find(&format!("{opens}/head")).is_none(), "{opens}");
        cx.assert_steady_sheet("forge-repo-policy/sheet");
        assert!(cx.has_text("Only Tal"), "{:?}", cx.texts());
        assert!(
            cx.find("forge-repo-policy/relink").is_none(),
            "nothing of Tal's is offered to change"
        );
    }
}

#[test]
fn on_a_phone_the_settings_and_the_details_carry_the_rows_and_back_closes_the_sheet() {
    let mine = a_policy(4, 1, "Only me", Writers::Owner);
    let records = vec![
        (custody(), 1, mine.clone()),
        (authorship(), 1, mine.clone()),
    ];
    let mut cx = TestAppContext::new();
    configure(&mut cx, "default");
    owned(&cx, records, vec![mine]);
    let props = cx.host().stream::<HostSession>();
    let _view = cx.open::<Forge>();
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    props.send(seat(b"owner", Some(1)));
    cx.run_until_parked();
    let press = |cx: &mut TestAppContext, id: &str| {
        cx.simulate_click(id);
        cx.run_until_parked();
    };
    press(&mut cx, "forge-repo-project");
    press(&mut cx, "forge-tab-settings");
    assert!(cx.has_text("Only you"), "{:?}", cx.texts());
    press(&mut cx, "forge-repo-policy");
    cx.assert_steady_sheet("forge-repo-policy/sheet");
    cx.simulate_back();
    cx.run_until_parked();
    assert!(cx.find("forge-repo-policy/sheet").is_none());
    assert!(
        cx.find("forge-page-repo").is_some(),
        "Back closed the sheet, not the page"
    );
    press(&mut cx, "forge-tab-changes");
    press(&mut cx, "forge-change-project-1");
    press(&mut cx, "forge-change-tab-details");
    assert!(cx.find("forge-change-policy").is_some());
    press(&mut cx, "forge-change-policy");
    cx.assert_steady_sheet("forge-change-policy/sheet");
}

fn access_closed_to_its_owner(cx: &TestAppContext) {
    access_lists(cx, Ownership::Owner);
}

fn access_lists(cx: &TestAppContext, list: Ownership) {
    cx.host()
        .handle::<ProgramQuery<access_role::Contract>>(move |query| {
            Ok(match query {
                access_role::Query::Writers { key, .. } => {
                    access_role::Reply::Writers(access_role::Writers::Listed {
                        at: key,
                        owner: Some(Listed::Account(1)),
                        list: list.clone(),
                    })
                }
                other => panic!("unexpected access query: {other:?}"),
            })
        });
}

fn says(node: &view::wire::Node, words: &str) -> bool {
    match node {
        view::wire::Node::Text(text) => text.content == words,
        _ => node.children().iter().any(|child| says(child, words)),
    }
}

fn first_words(node: &view::wire::Node) -> Option<&str> {
    match node {
        view::wire::Node::Text(text) => Some(&text.content),
        _ => node.children().iter().find_map(first_words),
    }
}

#[test]
fn the_repository_and_its_editors_sheet_name_the_program_that_can_write() {
    let chat = Party::Program("chat".into());
    let team = a_policy(6, 1, "Writers", Writers::Listed(vec![chat]));
    let (mut cx, _) = opened_open(1, vec![(custody(), 1, team.clone())], vec![team]);
    settings(&mut cx);
    assert!(cx.has_text("You and Channels (chat)"), "{:?}", cx.texts());
    assert!(cx.has_text("Channels (chat)"), "{:?}", cx.texts());
    cx.simulate_click("forge-repo-policy");
    cx.run_until_parked();
    fn names_chat(node: &view::wire::Node) -> bool {
        match node {
            view::wire::Node::Text(text) => text.content == "Channels (chat)",
            _ => node.children().iter().any(names_chat),
        }
    }
    assert!(names_chat(cx.node("forge-repo-policy/editors")));
}

#[test]
fn a_writer_that_is_no_account_wears_its_letter_and_never_a_face_still_to_come() {
    let chat = Party::Program("chat".into());
    let team = Party::Group(TEAM);
    let listed = Writers::Listed(vec![chat, team, Party::Vote]);
    let group = format!("forge-writer-group-{TEAM}");
    for (write, rows) in [
        (
            listed,
            vec![
                ("forge-writer-program-chat", "C"),
                (&*group, "K"),
                ("forge-writer-vote", "S"),
            ],
        ),
        (Writers::Anyone, vec![("forge-writer-everyone", "E")]),
    ] {
        let policy = a_policy(6, 1, "Writers", write);
        let (mut cx, _) = opened_open(1, vec![(custody(), 1, policy.clone())], vec![policy]);
        settings(&mut cx);
        for (row, letter) in rows {
            let first = first_words(cx.node(row));
            assert_eq!(first, Some(letter), "{row}: {:?}", cx.texts());
        }
    }
}

#[test]
fn an_access_list_narrower_than_the_policy_is_what_the_writers_row_and_merge_follow() {
    let open = a_policy(3, 1, "Open", Writers::Anyone);
    let (mut cx, _) = booted_as("default", 2);
    owned(&cx, vec![(custody(), 1, open.clone())], vec![open]);
    access_closed_to_its_owner(&cx);
    cx.simulate_click("forge-repo-project-open");
    cx.run_until_parked();
    settings(&mut cx);
    assert!(
        cx.find("forge-writer-everyone").is_none(),
        "access lets only the owner write: {:?}",
        cx.texts()
    );
    cx.simulate_click("forge-tab-changes");
    cx.run_until_parked();
    cx.simulate_click("forge-change-1");
    cx.run_until_parked();
    assert!(disabled(&cx, "forge-merge"), "access refuses Rae's merge");
}

#[test]
fn the_writers_row_lists_only_whom_both_the_policy_and_access_list() {
    let both = a_policy(
        6,
        1,
        "Rae and Wren",
        Writers::Listed(vec![account(2), account(9)]),
    );
    let (mut cx, _) = opened_owned(1, vec![(custody(), 1, both.clone())], vec![both]);
    settings(&mut cx);
    assert!(
        cx.find("forge-writer-acct-9").is_some(),
        "both list Wren: {:?}",
        cx.texts()
    );
    assert!(
        cx.find("forge-writer-acct-2").is_none(),
        "access leaves Rae out: {:?}",
        cx.texts()
    );
}

#[test]
fn settings_with_a_record_of_their_own_follow_it_and_their_owner_relinks_them() {
    let team = a_policy(5, 1, "Team", Writers::Listed(vec![account(2)]));
    let mine = a_policy(4, 1, "Only me", Writers::Owner);
    let records = || {
        vec![
            (custody(), 1, team.clone()),
            (settings_row_key(), 1, mine.clone()),
        ]
    };
    let policies = || vec![mine.clone(), team.clone()];
    let (cx, _) = change_open(2, records(), policies());
    assert!(
        !disabled(&cx, "forge-merge"),
        "the repository's policy admits Rae"
    );
    let (mut cx, view) = opened_open(2, records(), policies());
    settings(&mut cx);
    assert!(
        disabled(&cx, "forge-settings-save"),
        "the settings' own policy leaves Rae out"
    );
    assert!(
        cx.find("forge-settings-policy").is_some(),
        "{:?}",
        cx.texts()
    );
    cx.host().never::<ProgramQuery<Contract>>();
    cx.update(&view, |forge, _, cx| {
        forge.settings_policy = Default::default();
        cx.notify();
    });
    cx.run_until_parked();
    assert!(
        disabled(&cx, "forge-settings-save"),
        "until the settings are read, the owner rule holds, not the repository's policy"
    );
    let (mut cx, _) = opened_open(1, records(), policies());
    settings(&mut cx);
    assert!(cx.has_text("Who can change settings"), "{:?}", cx.texts());
    assert!(!disabled(&cx, "forge-settings-save"));
    cx.simulate_click("forge-settings-policy");
    cx.run_until_parked();
    cx.simulate_click("forge-settings-policy/relink");
    cx.run_until_parked();
    cx.simulate_click("forge-settings-policy/relink/5");
    cx.run_until_parked();
    let sent = cx.host().requests::<Submit<Contract>>();
    assert!(
        matches!(sent.as_slice(), [Op::LetWrite { key, like: Some(5), .. }] if *key == settings_row_key()),
        "{sent:?}"
    );
}

#[test]
fn settings_with_no_record_of_their_own_follow_the_repository_and_show_no_row() {
    let team = a_policy(5, 1, "Team", Writers::Listed(vec![account(2)]));
    let (mut cx, _) = opened_open(2, vec![(custody(), 1, team.clone())], vec![team]);
    settings(&mut cx);
    assert!(!disabled(&cx, "forge-settings-save"));
    assert!(
        cx.find("forge-settings-policy").is_none(),
        "{:?}",
        cx.texts()
    );
}
