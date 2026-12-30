// Groups: who manages one, who acts for it, and what a group owns.

use super::*;

fn vote(chain: &MockChain, op: &Op) -> Result<Vec<u8>, Error> {
    chain.submit(Origin::Program("valset".into()), PROGRAM, op)
}

fn group_from(output: Vec<u8>) -> GroupId {
    abi::decode(&output).unwrap()
}

fn owners(chain: &MockChain, members: Vec<AccountNumber>) -> GroupId {
    let op = Op::CreateGroup {
        name: "owners".into(),
        manager: Party::Vote,
        members,
    };
    group_from(vote(chain, &op).unwrap())
}

fn listed(chain: &MockChain, group: GroupId) -> Vec<AccountNumber> {
    let query = Query::Members {
        group,
        page: PageRequest::default(),
    };
    let Reply::Members(page) = ask(chain, query) else {
        panic!("Members answers members")
    };
    page.items
}

fn grouped(chain: &MockChain, of: WhichGroup, accounts: &[AccountNumber]) -> Option<Grouped> {
    let members = WhichMembers::These(accounts.to_vec());
    let Reply::GroupWith(grouped) = ask(chain, Query::GroupWith { of, members }) else {
        panic!("GroupWith answers the group it names")
    };
    grouped.map(|grouped| grouped.read().unwrap())
}

fn members(group: GroupId, add: Vec<AccountNumber>, remove: Vec<AccountNumber>) -> Op {
    Op::SetMembers { group, add, remove }
}

#[test]
fn a_group_the_vote_manages_changes_only_by_the_vote() {
    let chain = chain();
    let owners = owners(&chain, vec![1]);
    let Reply::Group(group) = ask(&chain, Query::Group { id: owners }) else {
        panic!("Group answers a group")
    };
    let made = Group {
        id: owners,
        name: "owners".into(),
        manager: Party::Vote,
    };
    assert_eq!(group, Some(made));
    let by_a_member = act(&chain, "ada", &members(owners, vec![2], Vec::new())).unwrap_err();
    assert_eq!(by_a_member.code, code::UNAUTHORIZED);
    let made_for_the_vote = Op::CreateGroup {
        name: "owners".into(),
        manager: Party::Vote,
        members: vec![1],
    };
    let hers = group_from(act(&chain, "ada", &made_for_the_vote).unwrap());
    let once_made = act(&chain, "ada", &members(hers, vec![2], Vec::new())).unwrap_err();
    assert_eq!(once_made.code, code::UNAUTHORIZED);
    vote(&chain, &members(owners, vec![2], Vec::new())).unwrap();
    assert_eq!(listed(&chain, owners), [1, 2]);
    vote(&chain, &members(owners, Vec::new(), vec![1])).unwrap();
    assert_eq!(listed(&chain, owners), [2]);
    let Reply::InGroup(ada_in) = ask(
        &chain,
        Query::InGroup {
            group: owners,
            account: 1,
        },
    ) else {
        panic!("InGroup answers whether")
    };
    assert!(!ada_in);
}

#[test]
fn the_vote_alone_names_the_group_that_owns_the_network_and_may_name_another() {
    let chain = chain();
    let first = owners(&chain, vec![1]);
    let second = owners(&chain, vec![2]);
    assert_eq!(ask(&chain, Query::Owners), Reply::Owners(None));
    let named = |group| Op::NameOwners { group };
    let by_a_member = act(&chain, "ada", &named(first)).unwrap_err();
    assert_eq!(by_a_member.code, code::UNAUTHORIZED);
    let missing = vote(&chain, &named(second + 1)).unwrap_err();
    assert_eq!(missing.code, code::NOT_FOUND);
    assert_eq!(ask(&chain, Query::Owners), Reply::Owners(None));
    assert_eq!(grouped(&chain, WhichGroup::Owners, &[1, 2]), None);
    for (group, member) in [(first, 1), (second, 2)] {
        vote(&chain, &named(group)).unwrap();
        assert_eq!(ask(&chain, Query::Owners), Reply::Owners(Some(group)));
        let owners = grouped(&chain, WhichGroup::Owners, &[1, 2, 3]).unwrap();
        assert_eq!((owners.id, owners.manager), (group, Party::Vote));
        assert_eq!(owners.members.items, [member]);
        let by_number = grouped(&chain, WhichGroup::Number(group), &[]).unwrap();
        assert_eq!(
            (by_number.name, by_number.members.items),
            (owners.name, vec![])
        );
    }
    let of = WhichGroup::Owners;
    let members = WhichMembers::All(PageRequest::first(10));
    let Reply::GroupWith(Some(all)) = ask(&chain, Query::GroupWith { of, members }) else {
        panic!("GroupWith answers the group it names")
    };
    assert_eq!(all.read().unwrap().members.items, listed(&chain, second));
}

#[test]
fn a_group_owns_a_row_its_accounts_manage_and_its_policy_lets_another_group_write() {
    let chain = chain();
    let owners = owners(&chain, vec![1]);
    let under_owners = |name: &str| Op::CreateGroup {
        name: name.into(),
        manager: Party::Group(owners),
        members: Vec::new(),
    };
    let members_group = group_from(act(&chain, "bob", &under_owners("members")).unwrap());
    let joins = members(members_group, vec![2], Vec::new());
    let refused = act(&chain, "bob", &joins).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    act(&chain, "ada", &joins).unwrap();
    note(&chain, "ada", "n/repo", Some("made")).unwrap();
    let handed = Op::Transfer {
        program: "notes".into(),
        key: b"n/repo".to_vec(),
        to: Party::Group(owners),
    };
    act(&chain, "ada", &handed).unwrap();
    assert_eq!(
        record(&chain, "n/repo").unwrap().owner,
        Party::Group(owners)
    );
    let push = Op::CreateFor {
        owner: Party::Group(owners),
        name: "Members push".into(),
        write: Writers::Listed(vec![Party::Group(members_group)]),
    };
    let refused = act(&chain, "bob", &push).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    let policy: PolicyId = abi::decode(&act(&chain, "ada", &push).unwrap()).unwrap();
    let relink = Op::Relink {
        program: "notes".into(),
        key: b"n/repo".to_vec(),
        policy,
    };
    assert_eq!(
        act(&chain, "bob", &relink).unwrap_err().code,
        code::UNAUTHORIZED
    );
    act(&chain, "ada", &relink).unwrap();
    note(&chain, "bob", "n/repo", Some("pushed")).unwrap();
    assert_eq!(notes(&chain, "n/repo"), Some(b"pushed".to_vec()));
    act(&chain, "ada", &members(members_group, Vec::new(), vec![2])).unwrap();
    let refused = note(&chain, "bob", "n/repo", Some("again")).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    note(&chain, "ada", "n/repo", Some("owner")).unwrap();
}

#[test]
fn a_team_made_for_somebody_is_theirs_from_the_start() {
    let chain = chain();
    let team = Op::CreateGroup {
        name: "launch".into(),
        manager: BOB,
        members: vec![2],
    };
    let team = group_from(act(&chain, "ada", &team).unwrap());
    let by_its_maker = act(&chain, "ada", &members(team, vec![1], Vec::new())).unwrap_err();
    assert_eq!(by_its_maker.code, code::UNAUTHORIZED);
    act(&chain, "bob", &members(team, vec![1], Vec::new())).unwrap();
    assert_eq!(listed(&chain, team), [1, 2]);
}

#[test]
fn a_group_names_only_parties_and_accounts_that_exist() {
    let chain = chain();
    let with_a_stranger = Op::CreateGroup {
        name: "team".into(),
        manager: ADA,
        members: vec![3],
    };
    let refused = act(&chain, "ada", &with_a_stranger).unwrap_err();
    assert_eq!(refused.code, code::NOT_FOUND);
    let under_no_group = Op::CreateGroup {
        name: "team".into(),
        manager: Party::Group(9),
        members: Vec::new(),
    };
    let refused = act(&chain, "ada", &under_no_group).unwrap_err();
    assert_eq!(refused.code, code::NOT_FOUND);
    let under_a_program = Op::CreateGroup {
        name: "team".into(),
        manager: Party::Program("notes".into()),
        members: Vec::new(),
    };
    let refused = act(&chain, "ada", &under_a_program).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
    let team = group_from(
        act(
            &chain,
            "ada",
            &Op::CreateGroup {
                name: "team".into(),
                manager: ADA,
                members: vec![1, 2],
            },
        )
        .unwrap(),
    );
    let handed = Op::EditGroup {
        group: team,
        name: "team".into(),
        manager: Party::Group(team),
    };
    act(&chain, "ada", &handed).unwrap();
    let to_a_program = Op::EditGroup {
        group: team,
        name: "team".into(),
        manager: Party::Program("notes".into()),
    };
    let refused = act(&chain, "bob", &to_a_program).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
    act(&chain, "bob", &members(team, Vec::new(), vec![1])).unwrap();
    assert_eq!(listed(&chain, team), [2]);
    let team_writes = Op::CreateFor {
        owner: ADA,
        name: "team".into(),
        write: Writers::Listed(vec![Party::Group(team)]),
    };
    let policy: PolicyId = abi::decode(&act(&chain, "ada", &team_writes).unwrap()).unwrap();
    let admits = |account| {
        let Reply::Admits(admitted) = ask(&chain, Query::Admits { policy, account }) else {
            panic!("Admits answers whether")
        };
        admitted
    };
    assert_eq!((admits(1), admits(2), admits(3)), (true, true, false));
}

#[test]
fn a_team_known_by_its_name_is_found_a_page_at_a_time() {
    let chain = chain();
    let owners = owners(&chain, vec![1]);
    let made = act(
        &chain,
        "ada",
        &Op::CreateGroup {
            name: "Launch".into(),
            manager: ADA,
            members: vec![2],
        },
    );
    let launch = group_from(made.unwrap());
    let page_from = |after| {
        let page = PageRequest {
            after,
            limit: Some(1),
        };
        let Reply::Groups(rows) = ask(&chain, Query::Groups { page }) else {
            panic!("Groups answers groups")
        };
        rows
    };
    let first = page_from(None);
    let second = page_from(first.next.clone());
    let named = |rows: &store::PageRows<Group>| -> Vec<(GroupId, String, Party)> {
        (rows.items.iter())
            .map(|group| (group.id, group.name.clone(), group.manager.clone()))
            .collect()
    };
    assert_eq!(named(&first), [(owners, "owners".into(), Party::Vote)]);
    assert_eq!(named(&second), [(launch, "Launch".into(), ADA)]);
    assert_eq!(second.next, None);
}
