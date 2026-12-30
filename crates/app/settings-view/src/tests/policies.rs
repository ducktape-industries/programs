//! The Policies pane, on both designs: the reader's policies in words, what new items in each
//! scope use, and each op its sheets send the ownership program.
use super::*;
use ownership::{Linked, Ownership, Party, Policy, Scope, ScopeDefault, Writers};

fn page<T>(items: Vec<T>) -> ownership::PageResponse<T> {
    ownership::PageResponse {
        height: 42,
        items,
        next: None,
    }
}

fn policy(id: u64, name: &str, write: Writers) -> Policy {
    Policy {
        id,
        owner: Party::Account(7),
        name: name.into(),
        write,
        retired: false,
        switched_to: None,
    }
}

pub(super) fn ada() -> identity::Profile {
    identity::Profile {
        number: 9,
        name: "Ada".into(),
        kind: identity::Kind::User,
    }
}

pub(super) fn owning(cx: &TestAppContext) {
    cx.host().handle::<view::methods::BlobSection>(|ask| {
        assert_eq!(ask.name, wire::manifest::MANIFEST_SECTION);
        let name = match ask.id.as_str() {
            id if id == format!("sha256:{}", "01".repeat(32)) => "Agents",
            id if id == format!("sha256:{}", "02".repeat(32)) => "Chat",
            id if id == format!("sha256:{}", "03".repeat(32)) => "Files",
            _ => return Ok(Some(view::methods::Sectioned { section: None })),
        };
        let text = format!("ducktape.view.manifest\n{name}\n\n\n640\n0123abcd\n\n\nnone\n");
        Ok(Some(view::methods::Sectioned {
            section: Some(text.into_bytes()),
        }))
    });
    let team = Writers::Listed(vec![Party::Account(9), Party::Program("board".into())]);
    team_is(cx, "Team", team);
}

fn team_is(cx: &TestAppContext, name: &'static str, team: Writers) {
    cx.host().handle::<Query<Ownership>>(move |q| {
        Ok(match q {
            ownership::Query::Policies {
                owner: Party::Account(7),
                ..
            } => ownership::Reply::Policies(page(vec![
                policy(1, ownership::OPEN_POLICY, Writers::Anyone),
                policy(2, name, team.clone()),
                policy(3, ownership::ONLY_ME, Writers::Owner),
            ])),
            ownership::Query::Open {
                owner: Party::Account(7),
            } => ownership::Reply::Open(Some(1)),
            ownership::Query::OnlyMe {
                owner: Party::Account(7),
            } => ownership::Reply::OnlyMe(Some(3)),
            ownership::Query::Defaults {
                owner: Party::Account(7),
                ..
            } => ownership::Reply::Defaults(page(vec![
                ScopeDefault {
                    scope: Scope::Kind("chat.message".into()),
                    policy: 2,
                },
                ScopeDefault {
                    scope: Scope::Program("ducktape-industries/files".into()),
                    policy: 2,
                },
            ])),
            ownership::Query::Linked { policy: 2, .. } => {
                let item = Linked {
                    program: "chat".into(),
                    key: vec![1],
                };
                ownership::Reply::Linked(page(vec![item; 3]))
            }
            q => panic!("unexpected query: {q:?}"),
        })
    });
}

fn ready() -> TestAppContext {
    let cx = fixture("ready", false);
    cx.host().handle::<Query<programs::Programs>>(|q| {
        let programs::Query::Program(program) = q else {
            panic!("unexpected programs query: {q:?}");
        };
        let code = match program.as_str() {
            HARNESS => Some(1),
            "ducktape-industries/chat" => Some(2),
            "ducktape-industries/files" => Some(3),
            "ducktape-industries/egress" => Some(4),
            _ => None,
        };
        let entry = code.map(|byte| programs::Entry {
            program,
            code: abi::BlobId::Sha256([byte; 32]),
            params: Vec::new(),
        });
        Ok(programs::Reply::Program { height: 42, entry })
    });
    cx
}

fn policies() -> TestAppContext {
    let mut cx = ready();
    cx.host()
        .handle::<Submit<Ownership>>(|_| Ok(view::testing::applied(Vec::new())));
    cx.simulate_click("settings/nav/policies");
    cx.run_until_parked();
    cx
}

fn sent(cx: &TestAppContext) -> Vec<ownership::Op> {
    cx.host().requests::<Submit<Ownership>>()
}

fn click(cx: &mut TestAppContext, key: &str) {
    cx.simulate_click(key);
    cx.run_until_parked();
}

fn edit(cx: &mut TestAppContext) {
    click(cx, "settings/policies/2");
    click(cx, "settings/policies/2/edit");
}

fn editing() -> TestAppContext {
    let mut cx = policies();
    edit(&mut cx);
    cx
}

fn amended(name: Option<&str>, add: &[&str], remove: &[&str]) -> ownership::Op {
    let programs = |names: &[&str]| {
        let named = names.iter().map(|name| Party::Program((*name).into()));
        named.collect()
    };
    ownership::Op::Amend {
        policy: 2,
        name: name.map(Into::into),
        add: programs(add),
        remove: programs(remove),
    }
}

#[test]
fn both_designs_name_the_running_app_but_set_the_default_by_address() {
    for phone in [false, true] {
        let mut cx = ready();
        cx.host()
            .handle::<Submit<Ownership>>(|_| Ok(view::testing::applied(Vec::new())));
        let writers = Writers::Listed(vec![Party::Program(HARNESS.into())]);
        team_is(&cx, "Team", writers);
        if phone {
            cx.simulate_touch(true);
            cx.simulate_resize(390., 844.);
            click(&mut cx, "settings/strip/policies");
        } else {
            click(&mut cx, "settings/nav/policies");
        }
        let writer = format!("Agents ({HARNESS})");
        let caption = format!("You and {writer}");
        assert!(cx.has_text(&caption), "{:?}", cx.texts());
        for (id, title) in [
            (HARNESS, "Everything in Agents"),
            ("ducktape-industries/chat", "Everything in Chat"),
            (
                "ducktape-industries/egress",
                "Everything in External services",
            ),
        ] {
            assert!(cx.has_text(title), "{:?}", cx.texts());
            click(&mut cx, &format!("settings/policies/default/program-{id}"));
            let head = cx.node("settings/policies/default/head-title");
            let titled = head
                .children()
                .iter()
                .any(|child| matches!(child, wire::Node::Text(text) if text.content == title));
            assert!(titled, "{title}: {:?}", cx.texts());
            click(&mut cx, "settings/policies/default/pick/2");
            let set = ownership::Op::SetDefault {
                scope: Scope::Program(id.into()),
                policy: Some(2),
            };
            assert_eq!(sent(&cx).last(), Some(&set));
        }
        edit(&mut cx);
        assert!(cx.has_text(&writer), "{:?}", cx.texts());
    }
}

#[test]
fn the_pane_says_each_policy_in_words_and_what_new_items_use() {
    let cx = policies();
    for text in [
        "Open (built in)",
        "Anyone · never changes",
        "Only me (built in)",
        "Team",
        "You, Ada and board",
        "Everything",
        "Everything in Chat",
        "Everything in Files",
        "Chat messages",
        "External services",
        "Agents' conversations",
        "Inherit · Only me",
    ] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
    assert!(cx.interactivity("settings/policies/1").on_click.is_none());
    assert!(cx.interactivity("settings/policies/3").on_click.is_none());
    assert!(cx.interactivity("settings/policies/2").on_click.is_some());
    for scope in [
        "all",
        "program-ducktape-industries/egress",
        "program-ducktape-industries/files",
        "kind-egress.service",
    ] {
        let row = format!("settings/policies/default/{scope}");
        assert!(cx.find(&row).is_some(), "{row}");
    }
}

/// Docked, a sheet as tall as what it holds would take the choices down with the list that goes.
#[test]
fn on_a_phone_who_may_write_is_chosen_in_a_sheet_that_keeps_its_height() {
    let mut cx = policies();
    phone::on_phone(&mut cx);
    click(&mut cx, "settings/policies/2");
    cx.assert_steady_sheet("settings/policies/sheet");
    click(&mut cx, "settings/policies/2/edit");
    for choice in ["anyone", "specific", "manager"] {
        click(&mut cx, &format!("settings/policies/edit/write/{choice}"));
        cx.assert_steady_sheet("settings/policies/sheet");
    }
}

#[test]
fn a_new_policy_is_named_and_lists_whom_it_lets_write() {
    let mut cx = policies();
    click(&mut cx, "settings/policies/new");
    click(&mut cx, "settings/policies/edit/submit");
    assert!(cx.has_text("Name the policy."), "{:?}", cx.texts());
    assert!(sent(&cx).is_empty());
    cx.simulate_input("settings/policies/edit/name", "Reviewers");
    click(&mut cx, "settings/policies/edit/write/specific");
    cx.simulate_input("settings/policies/edit/person", "#9");
    click(&mut cx, "settings/policies/edit/people/add");
    assert!(cx.find("settings/policies/edit/people/9").is_some());
    click(&mut cx, "settings/policies/edit/submit");
    let write = Writers::Listed(vec![Party::Account(9)]);
    let created = ownership::Op::Create {
        name: "Reviewers".into(),
        write,
    };
    assert_eq!(sent(&cx), [created]);
    assert!(cx.find("settings/policies/sheet").is_none());
}

#[test]
fn an_edit_starts_from_the_policy_and_sends_what_changed() {
    let mut cx = editing();
    assert!(cx.find("settings/policies/edit/people/9").is_some());
    assert!(cx.has_text("Ada"), "{:?}", cx.texts());
    click(
        &mut cx,
        "settings/policies/edit/people/program-board/remove",
    );
    click(&mut cx, "settings/policies/edit/submit");
    assert_eq!(sent(&cx), [amended(None, &[], &["board"])]);
}

#[test]
fn what_changed_elsewhere_while_a_policy_is_edited_is_not_written_back() {
    let mut cx = editing();
    cx.simulate_input("settings/policies/edit/name", "Crew");
    let without_ada = Writers::Listed(vec![Party::Program("board".into())]);
    team_is(&cx, "Team", without_ada);
    cx.host().stand::<Ownership>().moved();
    cx.run_until_parked();
    assert!(cx.find("settings/policies/edit/people/9").is_none());
    cx.simulate_input("settings/policies/edit/person", "#9");
    click(&mut cx, "settings/policies/edit/people/add");
    click(&mut cx, "settings/policies/edit/people/9/remove");
    click(&mut cx, "settings/policies/edit/submit");
    assert_eq!(sent(&cx), [amended(Some("Crew"), &[], &[])]);
}

#[test]
fn who_may_write_picked_anew_is_sent_without_the_name_or_the_people_the_sheet_read() {
    let mut cx = editing();
    click(&mut cx, "settings/policies/edit/submit");
    assert!(cx.find("settings/policies/sheet").is_none());
    assert!(sent(&cx).is_empty(), "nothing was changed");
    edit(&mut cx);
    click(&mut cx, "settings/policies/edit/write/anyone");
    click(&mut cx, "settings/policies/edit/submit");
    let opened = ownership::Op::Regrant {
        policy: 2,
        name: None,
        to: ownership::Reach::Anyone,
        add: Vec::new(),
        remove: Vec::new(),
    };
    assert_eq!(sent(&cx), [opened]);
}

#[test]
fn a_policy_narrowed_to_people_sends_whom_this_sheet_added_and_not_the_name_it_read() {
    let mut cx = policies();
    team_is(&cx, "Team", Writers::Anyone);
    cx.host().stand::<Ownership>().moved();
    cx.run_until_parked();
    edit(&mut cx);
    click(&mut cx, "settings/policies/edit/write/specific");
    cx.simulate_input("settings/policies/edit/person", "#9");
    click(&mut cx, "settings/policies/edit/people/add");
    team_is(&cx, "Crew", Writers::Anyone);
    cx.host().stand::<Ownership>().moved();
    cx.run_until_parked();
    click(&mut cx, "settings/policies/edit/submit");
    let narrowed = ownership::Op::Regrant {
        policy: 2,
        name: None,
        to: ownership::Reach::Listed,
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
    cx.simulate_input("settings/policies/edit/name", "Friends");
    click(&mut cx, "settings/policies/edit/submit");
    let told = format!("That didn’t go through: {went}");
    assert!(cx.has_text(&told), "{:?}", cx.texts());
    assert_eq!(
        cx.field_text("settings/policies/edit/name").as_deref(),
        Some("Friends")
    );
}

#[test]
fn a_person_found_after_the_sheet_closed_joins_no_other_policy() {
    let mut cx = editing();
    cx.host().never::<Query<Identity>>();
    cx.simulate_input("settings/policies/edit/person", "#9");
    click(&mut cx, "settings/policies/edit/people/add");
    click(&mut cx, "settings/policies/edit/cancel");
    click(&mut cx, "settings/policies/new");
    click(&mut cx, "settings/policies/edit/write/specific");
    respond(&cx);
    cx.host().answer_held::<Query<Identity>>();
    cx.run_until_parked();
    assert!(cx.find("settings/policies/edit/people/9").is_none());
}

#[test]
fn a_save_refused_while_another_section_is_shown_is_told_on_its_own_sheet() {
    let mut cx = editing();
    cx.host().never::<Submit<Ownership>>();
    cx.simulate_input("settings/policies/edit/name", "Crew");
    click(&mut cx, "settings/policies/edit/submit");
    let cancel = cx.interactivity("settings/policies/edit/cancel");
    assert!(cancel.on_click.is_none(), "a save out holds its sheet");
    cx.simulate_dismiss("settings/policies/sheet");
    cx.run_until_parked();
    assert!(cx.find("settings/policies/sheet").is_some());
    click(&mut cx, "settings/nav/agents");
    assert!(cx.find("settings/policies/sheet").is_none());
    cx.host()
        .refuse::<Submit<Ownership>>("invalid", "that name is taken");
    cx.host().answer_held::<Submit<Ownership>>();
    cx.run_until_parked();
    click(&mut cx, "settings/nav/policies");
    let refused = "That didn’t go through: that name is taken";
    assert!(cx.has_text(refused), "{:?}", cx.texts());
    assert_eq!(
        cx.field_text("settings/policies/edit/name").as_deref(),
        Some("Crew")
    );
    click(&mut cx, "settings/policies/edit/cancel");
    click(&mut cx, "settings/policies/new");
    assert!(!cx.has_text(refused), "{:?}", cx.texts());
}

#[test]
fn a_sheet_open_over_a_policy_comes_back_with_a_snapshot() {
    let mut cx = editing();
    cx.simulate_input("settings/policies/edit/name", "Crew");
    let snapshot = cx.snapshot().unwrap();
    cx.restore::<Settings>(&snapshot).unwrap();
    cx.run_until_parked();
    assert_eq!(
        cx.field_text("settings/policies/edit/name").as_deref(),
        Some("Crew")
    );
}

#[test]
fn remove_says_how_many_items_keep_the_policy_and_retires_it() {
    let mut cx = policies();
    click(&mut cx, "settings/policies/2");
    click(&mut cx, "settings/policies/2/remove");
    cx.assert_steady_sheet("settings/policies/sheet");
    assert!(cx.has_text("On it now: 3 items."), "{:?}", cx.texts());
    click(&mut cx, "settings/policies/remove/submit");
    assert_eq!(sent(&cx), [ownership::Op::Retire { policy: 2 }]);
    assert!(cx.find("settings/policies/sheet").is_none());
}

#[test]
fn move_switches_everything_to_the_policy_picked() {
    let mut cx = policies();
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    click(&mut cx, "settings/policies/2");
    click(&mut cx, "settings/policies/2/move");
    cx.assert_steady_sheet("settings/policies/sheet");
    assert!(cx.has_text("On it now: 3 items."), "{:?}", cx.texts());
    assert!(cx.find("settings/policies/move/2").is_none());
    click(&mut cx, "settings/policies/move/1");
    assert_eq!(sent(&cx), [ownership::Op::Switch { from: 2, to: 1 }]);
}

#[test]
fn a_default_is_picked_and_put_back_to_inherit() {
    let mut cx = policies();
    click(&mut cx, "settings/policies/default/kind-chat.channel");
    cx.assert_steady_sheet("settings/policies/sheet");
    click(&mut cx, "settings/policies/default/pick/2");
    click(&mut cx, "settings/policies/default/kind-chat.message");
    assert!(
        cx.has_text("In use · You, Ada and board"),
        "{:?}",
        cx.texts()
    );
    click(&mut cx, "settings/policies/default/inherit");
    let channel = Scope::Kind("chat.channel".into());
    let message = Scope::Kind("chat.message".into());
    let set = |scope, policy| ownership::Op::SetDefault { scope, policy };
    assert_eq!(sent(&cx), [set(channel, Some(2)), set(message, None)]);
    click(&mut cx, "settings/policies/default/kind-chat.message");
    click(&mut cx, "settings/policies/default/pick/2");
    assert_eq!(sent(&cx).len(), 2);
}

#[test]
fn a_refusal_stays_on_its_sheet() {
    let mut cx = policies();
    cx.host()
        .refuse::<Submit<Ownership>>("unauthorized", "policy Team (#2) is account 8's");
    click(&mut cx, "settings/policies/2");
    click(&mut cx, "settings/policies/2/remove");
    click(&mut cx, "settings/policies/remove/submit");
    assert!(
        cx.has_text("That didn’t go through: policy Team (#2) is account 8's"),
        "{:?}",
        cx.texts()
    );
    assert!(cx.find("settings/policies/sheet").is_some());
}

#[test]
fn a_policy_written_elsewhere_shows_as_it_now_stands() {
    let mut cx = policies();
    assert!(cx.has_text("Team"), "{:?}", cx.texts());
    phone::on_phone(&mut cx);
    click(&mut cx, "settings/policies/2");
    cx.assert_steady_sheet("settings/policies/sheet");
    team_is(&cx, "Crew", Writers::Owner);
    cx.host().stand::<Ownership>().moved();
    cx.run_until_parked();
    cx.assert_steady_sheet("settings/policies/sheet");
    assert!(cx.has_text("Crew"), "{:?}", cx.texts());
    assert!(!cx.has_text("Team"), "{:?}", cx.texts());
}

#[test]
fn on_a_phone_the_strip_opens_policies_and_back_closes_a_sheet() {
    let mut cx = fixture("ready", false);
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    click(&mut cx, "settings/strip/policies");
    assert!(cx.has_text("You, Ada and board"), "{:?}", cx.texts());
    click(&mut cx, "settings/policies/2");
    assert!(cx.find("settings/policies/sheet").is_some());
    assert!(cx.back_handler().is_some());
    cx.simulate_back();
    cx.run_until_parked();
    assert!(cx.find("settings/policies/sheet").is_none());
    assert_eq!(cx.back_handler(), None);
}
