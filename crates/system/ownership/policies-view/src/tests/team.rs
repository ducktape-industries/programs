//! The page of one team, and what each of its rows opens.
use super::*;

#[test]
fn a_link_to_a_team_shows_its_manager_members_and_policies_and_one_opens_its_page() {
    let mut cx = opened();
    goes(&mut cx, "group/4");
    has(
        &cx,
        &[
            "deployers",
            "Group #4",
            "Managed by",
            "Maya",
            "Ada",
            "account 9",
            "deploy",
            "old deploy",
            "Retired",
        ],
    );
    for more in ["policies/team/policies-more", "policies/team/members-more"] {
        assert!(
            cx.find(more).is_none(),
            "a listing that ended offers no more"
        );
    }
    click(&mut cx, "policies/team/member/9");
    let person = "duck://testnet-0a1b2c3d/@acme/people/9";
    assert_eq!(last_link(&cx).as_deref(), Some(person));
    click(&mut cx, "policies/team/policy/30");
    has(
        &cx,
        &[
            "Policy #30",
            "Owner",
            "deployers (group)",
            "Can edit",
            "Anyone",
            "In use",
            "Under this policy",
            "rota",
        ],
    );
    click(&mut cx, "policies/policy/owner/link");
    let team = "duck://testnet-0a1b2c3d/ownership/group/4";
    assert_eq!(last_link(&cx).as_deref(), Some(team));
}

#[test]
fn a_team_no_one_made_says_so() {
    let mut cx = opened();
    goes(&mut cx, "group/12");
    has(
        &cx,
        &["Group #12", "Ownership holds no group by this number."],
    );
}

#[test]
fn where_no_screen_shows_people_a_member_opens_nothing() {
    let mut cx = opened();
    cx.host().fills(abi::role::IDENTITY, None);
    goes(&mut cx, "group/4");
    let row = cx.interactivity("policies/team/manager");
    assert!(row.on_click.is_none(), "it leads nowhere");
}
