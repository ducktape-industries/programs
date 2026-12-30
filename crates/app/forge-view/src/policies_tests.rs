//! Who can edit a repository and a change (`policies.rs`): the rows and sheets say what ownership
//! records, its owner relinks from them, and what the reader may do follows the item's policy once
//! read, the rule from before policies for an item with no record.
use super::*;
use ownership::{Op as Owned, Writers};

fn custody() -> Vec<u8> {
    forge::owned_repo_key("project")
}

fn settings_row_key() -> Vec<u8> {
    forge::owned_settings_key("project")
}

fn authorship() -> Vec<u8> {
    forge::owned_change_key("project", 1)
}

fn account(number: u64) -> ownership::Party {
    ownership::Party::Account(number)
}

fn a_policy(id: u64, owner: u64, name: &str, write: Writers) -> ownership::Policy {
    ownership::Policy {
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

type Held = (Vec<u8>, u64, ownership::Policy);

fn owned(cx: &TestAppContext, records: Vec<Held>, policies: Vec<ownership::Policy>) {
    cx.host()
        .handle::<ProgramQuery<ownership::Ownership>>(move |query| {
            let held = |asked: &Vec<u8>| records.iter().find(|(key, ..)| key == asked);
            let named = |id: u64| {
                let held = records.iter().map(|(.., policy)| policy);
                held.chain(&policies).find(|policy| policy.id == id)
            };
            Ok(match query {
                ownership::Query::Record { key, .. } => {
                    ownership::Reply::Record(held(&key).map(|(_, owner, policy)| {
                        ownership::Record {
                            owner: account(*owner),
                            policy: policy.id,
                            kind: None,
                        }
                    }))
                }
                ownership::Query::Effective { key, .. } => {
                    ownership::Reply::Policy(held(&key).map(|(.., policy)| policy.clone()))
                }
                ownership::Query::Policies { .. } => {
                    ownership::Reply::Policies(ownership::PageResponse {
                        height: 1,
                        items: policies.clone(),
                        next: None,
                    })
                }
                ownership::Query::Defaults { .. } => {
                    ownership::Reply::Defaults(ownership::PageResponse {
                        height: 1,
                        items: Vec::new(),
                        next: None,
                    })
                }
                ownership::Query::OnlyMe { .. } => ownership::Reply::OnlyMe(None),
                ownership::Query::Open { .. } => {
                    ownership::Reply::Open(policies.first().map(|policy| policy.id))
                }
                ownership::Query::Policy { id } => ownership::Reply::Policy(named(id).cloned()),
                ownership::Query::Admits {
                    policy: asked,
                    account,
                } => {
                    let admits = |policy: &ownership::Policy| match &policy.write {
                        ownership::Writers::Anyone => true,
                        ownership::Writers::Owner => false,
                        ownership::Writers::Listed(parties) => {
                            let team = (account == RAE).then_some(ownership::Party::Group(TEAM));
                            let mut acts_for = team.into_iter().chain([self::account(account)]);
                            acts_for.any(|party| parties.contains(&party))
                        }
                    };
                    ownership::Reply::Admits(named(asked).is_some_and(admits))
                }
                ownership::Query::Linked { .. } => {
                    ownership::Reply::Linked(ownership::PageResponse {
                        height: 1,
                        items: Vec::new(),
                        next: None,
                    })
                }
                ownership::Query::SwitchedInto { .. } => {
                    ownership::Reply::SwitchedInto(ownership::PageRows {
                        items: Vec::new(),
                        next: None,
                    })
                }
                ownership::Query::Group { id } => {
                    ownership::Reply::Group((id == TEAM).then(|| ownership::Group {
                        id,
                        name: "kitchen".into(),
                        manager: ownership::Party::Account(1),
                    }))
                }
                query => panic!("unexpected ownership query: {query:?}"),
            })
        });
    cx.host()
        .handle::<Submit<ownership::Ownership>>(|_| Ok(view::testing::applied(Vec::new())));
}

fn opened_owned(
    account: u64,
    records: Vec<Held>,
    policies: Vec<ownership::Policy>,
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
    policies: Vec<ownership::Policy>,
) -> (TestAppContext, Entity<Forge>) {
    let (mut cx, view) = opened_owned(account, records, policies);
    cx.simulate_click("forge-tab-changes");
    cx.run_until_parked();
    cx.simulate_click("forge-change-1");
    cx.run_until_parked();
    (cx, view)
}

fn access_anyone(cx: &TestAppContext) {
    cx.host().handle::<ProgramQuery<access::Access>>(|query| {
        Ok(match query {
            access::Query::Writers { .. } => {
                access::Reply::Writers(access_contract::Writers::Anyone)
            }
            access::Query::List { .. } => access::Reply::List(None),
            other => panic!("unexpected access query: {other:?}"),
        })
    });
}

fn opened_open(
    account: u64,
    records: Vec<Held>,
    policies: Vec<ownership::Policy>,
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
    policies: Vec<ownership::Policy>,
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
    let sent = cx.host().requests::<Submit<ownership::Ownership>>();
    assert!(
        matches!(sent.as_slice(), [Owned::Relink { program, key, policy: 5 }] if program == forge::PROGRAM && *key == custody()),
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

fn roles(cx: &TestAppContext, access: bool) {
    cx.host()
        .handle::<ProgramQuery<programs::Programs>>(move |query| {
            Ok(match query {
                programs::Query::Roles => {
                    let bound = access.then_some((abi::role::ACCESS, "access"));
                    programs::Reply::Roles(abi::Roles::from_iter(bound))
                }
                query => panic!("unexpected programs query: {query:?}"),
            })
        });
}

fn owned_ops(cx: &TestAppContext) -> Vec<Owned> {
    cx.host().requests::<Submit<ownership::Ownership>>()
}

fn lets_rae_in(like: Option<u64>) -> Owned {
    Owned::AmendItem {
        program: forge::PROGRAM.into(),
        key: custody(),
        name: "project writers".into(),
        add: vec![account(2)],
        remove: Vec::new(),
        like,
    }
}

fn grant_rae(cx: &mut TestAppContext) {
    settings(cx);
    cx.simulate_input("forge-settings-grant-input", "2");
    cx.simulate_click("forge-settings-grant");
    cx.run_until_parked();
}

#[test]
fn a_grant_says_who_comes_and_names_its_owners_policy_that_lets_the_same_write() {
    let mine = a_policy(4, 1, "Only me", Writers::Owner);
    let team = a_policy(5, 1, "Team", Writers::Listed(vec![account(2)]));
    let records = vec![(custody(), 1, mine.clone())];
    let (mut cx, _) = opened_owned(1, records, vec![mine, team]);
    grant_rae(&mut cx);
    assert_eq!(
        amended_lists(&cx),
        [(vec![2], vec![])],
        "access's list too, while access gates"
    );
    assert_eq!(owned_ops(&cx), [lets_rae_in(Some(5))]);
}

#[test]
fn a_member_of_a_group_the_policy_lists_merges_and_the_settings_name_the_group() {
    let team = a_policy(
        5,
        1,
        "Team",
        Writers::Listed(vec![ownership::Party::Group(TEAM)]),
    );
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
    let team = a_policy(
        5,
        1,
        "Team",
        Writers::Listed(vec![ownership::Party::Group(TEAM)]),
    );
    for (listed, merges) in [(RAE, true), (9, false)] {
        let (mut cx, _) = booted_as("default", RAE);
        owned(&cx, vec![(custody(), 1, team.clone())], vec![team.clone()]);
        access_lists(&cx, Ownership::Listed(vec![Party::Account(listed)]));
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
    let both = Writers::Listed(vec![ownership::Party::Group(3), account(9)]);
    let team = a_policy(5, 1, "Team", both);
    let records = vec![(custody(), 1, team.clone())];
    let (mut cx, _) = opened_owned(1, records, vec![team]);
    grant_rae(&mut cx);
    cx.simulate_click("forge-settings-revoke-acct-9");
    cx.run_until_parked();
    assert_eq!(amended_lists(&cx), [(vec![2], vec![]), (vec![], vec![9])]);
    let without_wren = Owned::AmendItem {
        program: forge::PROGRAM.into(),
        key: custody(),
        name: "project writers".into(),
        add: Vec::new(),
        remove: vec![account(9)],
        like: None,
    };
    assert_eq!(
        owned_ops(&cx),
        [lets_rae_in(None), without_wren],
        "neither the group nor anyone another device took off meanwhile is named"
    );
}

#[test]
fn everyone_revoked_leaves_the_repository_to_its_owner_alone() {
    let open = a_policy(3, 1, "Open", Writers::Anyone);
    let mine = a_policy(4, 1, "Only me", Writers::Owner);
    let records = vec![(custody(), 1, open.clone())];
    let (mut cx, _) = opened_open(1, records, vec![open, mine]);
    roles(&cx, false);
    settings(&mut cx);
    cx.simulate_click("forge-settings-revoke-everyone");
    cx.run_until_parked();
    let sent = owned_ops(&cx);
    assert!(
        matches!(sent.as_slice(), [Owned::Relink { policy: 4, .. }]),
        "{sent:?}"
    );
}

#[test]
fn a_refused_grant_leaves_its_number_in_the_field_and_a_landed_one_lets_it_go() {
    let mine = a_policy(4, 1, "Only me", Writers::Owner);
    let (mut cx, _) = opened_owned(1, vec![(custody(), 1, mine.clone())], vec![mine]);
    roles(&cx, false);
    cx.host().handle::<Submit<ownership::Ownership>>(|_| {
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
        .handle::<Submit<ownership::Ownership>>(|_| Ok(view::testing::applied(Vec::new())));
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
    roles(&cx, false);
    cx.host().runs_no_bulk();
    grant_rae(&mut cx);
    assert!(
        cx.host().requests::<Submit<access::Access>>().is_empty(),
        "access is unbound: nothing is sent to it"
    );
    assert_eq!(owned_ops(&cx), [lets_rae_in(None)]);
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
        cx.assert_steady_sheet("forge-repo-policy/sheet");
        let tals = a_policy(6, 4, "Tal's own", Writers::Owner);
        owned(&cx, vec![(custody(), 4, tals.clone())], vec![tals]);
        cx.host().stand::<ownership::Ownership>().moved();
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
        .handle::<ProgramQuery<access::Access>>(move |query| {
            Ok(match query {
                access::Query::Writers { key, .. } => {
                    access::Reply::Writers(access_contract::Writers::Listed {
                        at: key,
                        owner: Some(Party::Account(1)),
                        list: list.clone(),
                    })
                }
                access::Query::List { .. } => access::Reply::List(Some(list.clone())),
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
    let chat = ownership::Party::Program("chat".into());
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
    let chat = ownership::Party::Program("chat".into());
    let team = ownership::Party::Group(TEAM);
    let listed = Writers::Listed(vec![chat, team, ownership::Party::Vote]);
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
    cx.host().never::<ProgramQuery<ownership::Ownership>>();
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
    let sent = cx.host().requests::<Submit<ownership::Ownership>>();
    assert!(
        matches!(sent.as_slice(), [Owned::Relink { key, policy: 5, .. }] if *key == settings_row_key()),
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
