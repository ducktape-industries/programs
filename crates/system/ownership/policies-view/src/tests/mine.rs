//! The first page, on both designs: the reader's policies in words, what new items in each scope start on, and each op
//! its sheets send.
use super::*;
use ownership_contract::{Op, Reach};

fn sent(cx: &TestAppContext) -> Vec<Op> {
    cx.host().requests::<Submit<Ownership>>()
}

fn edit(cx: &mut TestAppContext) {
    click(cx, "policies/2");
    click(cx, "policies/2/edit");
}

fn editing() -> TestAppContext {
    let mut cx = opened();
    edit(&mut cx);
    cx
}

fn amended(name: Option<&str>, add: &[&str], remove: &[&str]) -> Op {
    let programs = |names: &[&str]| {
        let named = names.iter().map(|name| Party::Program((*name).into()));
        named.collect()
    };
    Op::Amend {
        policy: 2,
        name: name.map(Into::into),
        add: programs(add),
        remove: programs(remove),
    }
}

#[test]
fn the_pane_says_each_policy_in_words_and_what_new_items_use() {
    let cx = opened();
    for text in [
        "Open (built in)",
        "Anyone · never changes",
        "Only me (built in)",
        "Team",
        "You, Ada and board",
        "Everything",
        "Everything in Rooms",
        "Everything in acme/files",
        "Chat channels",
        "Chat messages",
        "Everything in acme/shop",
        "Orders",
        "shop.shelf",
        "Inherit · Only me",
    ] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
    assert!(cx.interactivity("policies/1").on_click.is_none());
    assert!(cx.interactivity("policies/3").on_click.is_none());
    assert!(cx.interactivity("policies/2").on_click.is_some());
    for scope in [
        "all",
        "program-acme/shop",
        "program-acme/rooms",
        "program-acme/files",
        "kind-shop.order",
    ] {
        let row = format!("policies/default/{scope}");
        assert!(cx.find(&row).is_some(), "{row}");
    }
}

/// Docked, a sheet as tall as what it holds would take the choices down with the list that goes.
#[test]
fn on_a_phone_who_may_write_is_chosen_in_a_sheet_that_keeps_its_height() {
    let mut cx = opened();
    on_a_phone(&mut cx);
    click(&mut cx, "policies/2");
    cx.assert_fitted_sheet("policies/sheet");
    click(&mut cx, "policies/2/edit");
    for choice in ["anyone", "specific", "owner"] {
        click(&mut cx, &format!("policies/edit/write/{choice}"));
        cx.assert_steady_sheet("policies/sheet");
    }
}

#[test]
fn a_new_policy_is_named_and_lists_whom_it_lets_write() {
    let mut cx = opened();
    click(&mut cx, "policies/new");
    click(&mut cx, "policies/edit/submit");
    assert!(cx.has_text("Name the policy."), "{:?}", cx.texts());
    assert!(sent(&cx).is_empty());
    cx.simulate_input("policies/edit/name", "Reviewers");
    click(&mut cx, "policies/edit/write/specific");
    cx.simulate_input("policies/edit/person", "#9");
    click(&mut cx, "policies/edit/people/add");
    assert!(cx.find("policies/edit/people/9").is_some());
    click(&mut cx, "policies/edit/submit");
    let write = Writers::Listed(vec![Party::Account(9)]);
    let created = Op::Create {
        name: "Reviewers".into(),
        write,
    };
    assert_eq!(sent(&cx), [created]);
    assert!(cx.find("policies/sheet").is_none());
}

#[test]
fn an_edit_starts_from_the_policy_and_sends_what_changed() {
    let mut cx = editing();
    assert!(cx.find("policies/edit/people/9").is_some());
    assert!(cx.has_text("Ada"), "{:?}", cx.texts());
    click(&mut cx, "policies/edit/people/program-board/remove");
    click(&mut cx, "policies/edit/submit");
    assert_eq!(sent(&cx), [amended(None, &[], &["board"])]);
}

#[test]
fn what_changed_elsewhere_while_a_policy_is_edited_is_not_written_back() {
    let mut cx = editing();
    cx.simulate_input("policies/edit/name", "Crew");
    let without_ada = Writers::Listed(vec![Party::Program("board".into())]);
    team_is(&cx, "Team", without_ada);
    cx.host().stand::<Ownership>().moved();
    cx.run_until_parked();
    assert!(cx.find("policies/edit/people/9").is_none());
    cx.simulate_input("policies/edit/person", "#9");
    click(&mut cx, "policies/edit/people/add");
    click(&mut cx, "policies/edit/people/9/remove");
    click(&mut cx, "policies/edit/submit");
    assert_eq!(sent(&cx), [amended(Some("Crew"), &[], &[])]);
}

#[test]
fn who_may_write_picked_anew_is_sent_without_the_name_or_the_people_the_sheet_read() {
    let mut cx = editing();
    click(&mut cx, "policies/edit/submit");
    assert!(cx.find("policies/sheet").is_none());
    assert!(sent(&cx).is_empty(), "nothing was changed");
    edit(&mut cx);
    click(&mut cx, "policies/edit/write/anyone");
    click(&mut cx, "policies/edit/submit");
    let opened = Op::Regrant {
        policy: 2,
        name: None,
        to: Reach::Anyone,
        add: Vec::new(),
        remove: Vec::new(),
    };
    assert_eq!(sent(&cx), [opened]);
}

#[test]
fn a_policy_narrowed_to_people_sends_whom_this_sheet_added_and_not_the_name_it_read() {
    let mut cx = opened();
    team_is(&cx, "Team", Writers::Anyone);
    cx.host().stand::<Ownership>().moved();
    cx.run_until_parked();
    edit(&mut cx);
    click(&mut cx, "policies/edit/write/specific");
    cx.simulate_input("policies/edit/person", "#9");
    click(&mut cx, "policies/edit/people/add");
    team_is(&cx, "Crew", Writers::Anyone);
    cx.host().stand::<Ownership>().moved();
    cx.run_until_parked();
    click(&mut cx, "policies/edit/submit");
    let narrowed = Op::Regrant {
        policy: 2,
        name: None,
        to: Reach::Listed,
        add: vec![Party::Account(9)],
        remove: Vec::new(),
    };
    assert_eq!(sent(&cx), [narrowed]);
}

#[test]
fn an_edit_refused_since_its_items_went_elsewhere_keeps_its_words_beside_the_reason() {
    let mut cx = editing();
    let went = "policy Team (#2) handed its items to Crew (#4), which says who may write them now";
    cx.host().refuse::<Submit<Ownership>>("wrong_state", went);
    cx.simulate_input("policies/edit/name", "Friends");
    click(&mut cx, "policies/edit/submit");
    let told = format!("That didn’t go through: {went}");
    assert!(cx.has_text(&told), "{:?}", cx.texts());
    assert_eq!(
        cx.field_text("policies/edit/name").as_deref(),
        Some("Friends")
    );
}

#[test]
fn a_person_found_after_the_sheet_closed_joins_no_other_policy() {
    let mut cx = editing();
    cx.host().never::<Query<People>>();
    cx.simulate_input("policies/edit/person", "#9");
    click(&mut cx, "policies/edit/people/add");
    click(&mut cx, "policies/edit/cancel");
    click(&mut cx, "policies/new");
    click(&mut cx, "policies/edit/write/specific");
    respond(&cx);
    cx.host().answer_held::<Query<People>>();
    cx.run_until_parked();
    assert!(cx.find("policies/edit/people/9").is_none());
}

#[test]
fn a_save_refused_while_another_page_is_shown_is_told_on_its_own_sheet() {
    let mut cx = editing();
    cx.host().never::<Submit<Ownership>>();
    cx.simulate_input("policies/edit/name", "Crew");
    click(&mut cx, "policies/edit/submit");
    let cancel = cx.interactivity("policies/edit/cancel");
    assert!(cancel.on_click.is_none(), "a save out holds its sheet");
    cx.simulate_dismiss("policies/sheet");
    cx.run_until_parked();
    assert!(cx.find("policies/sheet").is_some());
    goes(&mut cx, "policy/30");
    assert!(cx.find("policies/sheet").is_none());
    cx.host()
        .refuse::<Submit<Ownership>>("invalid", "that name is taken");
    cx.host().answer_held::<Submit<Ownership>>();
    cx.run_until_parked();
    goes(&mut cx, "");
    let refused = "That didn’t go through: that name is taken";
    assert!(cx.has_text(refused), "{:?}", cx.texts());
    let typed = cx.field_text("policies/edit/name");
    assert_eq!(typed.as_deref(), Some("Crew"));
    click(&mut cx, "policies/edit/cancel");
    click(&mut cx, "policies/new");
    assert!(!cx.has_text(refused), "{:?}", cx.texts());
}

#[test]
fn a_sheet_open_over_a_policy_comes_back_with_a_snapshot() {
    let mut cx = editing();
    cx.simulate_input("policies/edit/name", "Crew");
    let snapshot = cx.snapshot().unwrap();
    cx.restore::<Policies>(&snapshot).unwrap();
    sits(&mut cx, Some(7));
    cx.run_until_parked();
    assert_eq!(cx.field_text("policies/edit/name").as_deref(), Some("Crew"));
}

#[test]
fn remove_says_how_many_items_keep_the_policy_and_retires_it() {
    let mut cx = opened();
    click(&mut cx, "policies/2");
    click(&mut cx, "policies/2/remove");
    cx.assert_fitted_sheet("policies/sheet");
    assert!(cx.has_text("On it now: 3 items."), "{:?}", cx.texts());
    click(&mut cx, "policies/remove/submit");
    assert_eq!(sent(&cx), [Op::Retire { policy: 2 }]);
    assert!(cx.find("policies/sheet").is_none());
}

#[test]
fn move_switches_everything_to_the_policy_picked() {
    let mut cx = opened();
    click(&mut cx, "policies/2");
    click(&mut cx, "policies/2/move");
    cx.assert_steady_sheet("policies/sheet");
    assert!(cx.has_text("On it now: 3 items."), "{:?}", cx.texts());
    assert!(cx.find("policies/move/2").is_none());
    click(&mut cx, "policies/move/1");
    assert_eq!(sent(&cx), [Op::Switch { from: 2, to: 1 }]);
}

#[test]
fn a_default_is_picked_and_put_back_to_inherit() {
    let mut cx = opened();
    click(&mut cx, "policies/default/kind-chat.channel");
    cx.assert_steady_sheet("policies/sheet");
    click(&mut cx, "policies/default/pick/2");
    click(&mut cx, "policies/default/kind-chat.message");
    assert!(
        cx.has_text("In use · You, Ada and board"),
        "{:?}",
        cx.texts()
    );
    click(&mut cx, "policies/default/inherit");
    let channel = Scope::Kind("chat.channel".into());
    let message = Scope::Kind("chat.message".into());
    let set = |scope, policy| Op::SetDefault { scope, policy };
    assert_eq!(sent(&cx), [set(channel, Some(2)), set(message, None)]);
    click(&mut cx, "policies/default/kind-chat.message");
    click(&mut cx, "policies/default/pick/2");
    assert_eq!(sent(&cx).len(), 2);
}

#[test]
fn a_refusal_stays_on_its_sheet() {
    let mut cx = opened();
    cx.host()
        .refuse::<Submit<Ownership>>("unauthorized", "policy Team (#2) is account 8's");
    click(&mut cx, "policies/2");
    click(&mut cx, "policies/2/remove");
    click(&mut cx, "policies/remove/submit");
    assert!(
        cx.has_text("That didn’t go through: policy Team (#2) is account 8's"),
        "{:?}",
        cx.texts()
    );
    assert!(cx.find("policies/sheet").is_some());
}

#[test]
fn a_policy_written_elsewhere_shows_as_it_now_stands() {
    let mut cx = opened();
    assert!(cx.has_text("Team"), "{:?}", cx.texts());
    team_is(&cx, "Crew", Writers::Owner);
    cx.host().stand::<Ownership>().moved();
    cx.run_until_parked();
    assert!(cx.has_text("Crew"), "{:?}", cx.texts());
    assert!(!cx.has_text("Team"), "{:?}", cx.texts());
}

#[test]
fn on_a_phone_back_closes_a_sheet_and_nothing_under_it() {
    let mut cx = opened();
    on_a_phone(&mut cx);
    click(&mut cx, "policies/2");
    assert!(cx.find("policies/sheet").is_some());
    assert!(cx.back_handler().is_some());
    cx.simulate_back();
    cx.run_until_parked();
    assert!(cx.find("policies/sheet").is_none());
    assert_eq!(cx.back_handler(), None);
}

#[test]
fn who_reads_with_no_account_is_told_so_and_nothing_is_asked_for_them() {
    let mut cx = TestAppContext::new();
    respond(&cx);
    cx.open::<Policies>();
    sits(&mut cx, None);
    let told = "Policies belong to an account, and you have none here yet.";
    assert!(cx.has_text(told), "{:?}", cx.texts());
    let asked = cx.host().requests::<Query<Ownership>>();
    assert!(asked.is_empty(), "{asked:?}");
}

#[test]
fn another_account_reads_its_own_policies_and_no_sheet_of_the_one_before() {
    let mut cx = editing();
    sits(&mut cx, Some(9));
    assert!(cx.find("policies/sheet").is_none());
    assert!(!cx.has_text("Team"), "{:?}", cx.texts());
    let none = "No policies yet: only you may change what you own until you make one.";
    assert!(cx.has_text(none), "{:?}", cx.texts());
}

#[test]
fn everything_lies_in_nothing_wider_and_speaks_of_no_inheriting() {
    let mut cx = opened();
    let row = words(cx.find("policies/default/all").expect("the widest row"));
    assert!(row.contains("Only me"), "{row}");
    assert!(!row.contains("Inherit"), "{row}");
    click(&mut cx, "policies/default/all");
    let choice = words(cx.find("policies/default/inherit").expect("the way back"));
    assert!(choice.contains("Default"), "{choice}");
    assert!(!choice.contains("Inherit"), "{choice}");
}
