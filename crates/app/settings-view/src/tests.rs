use crate::Settings;
use abi::open::Open;
use identity::{Change, Contract as Identity, Known, Reference, Which};
use identity_role as identity;
use ownership_role::Contract as Ownership;
use validators_role::Contract as Validators;
use view::methods::{
    BlobGet, ChainHeads, ChainTx, ClipboardWrite, Head, HostSession, NamedChanges, Query, Session,
    Submit, Submitted,
};
use view::testing::{StreamSender, TestAppContext};
use view::{Theme, wire};

mod heard;
mod keys;
mod name;
mod phone;
mod photo;
mod rings;
mod trust;

const CHAIN: &str = "garage#0a1b2c3d";
const HARNESS: &str = "ducktape-industries/harness";
const SHARING: &str = "acme/sharing";

fn person(number: u64, name: &str) -> identity::Account {
    let keys = vec![identity::Key {
        scheme: abi::Scheme::Ed25519,
        key: number.to_be_bytes().to_vec(),
        label: None,
        added_at: 1,
    }];
    account(number, name, identity::Control::User { keys })
}

fn ada() -> identity::Account {
    person(9, "Ada")
}

fn identity_moves(cx: &mut TestAppContext) {
    cx.host().stand::<Identity>().moved();
    cx.run_until_parked();
}

fn press(cx: &TestAppContext, key: &str) -> wire::Event {
    let handler = cx.interactivity(key).on_click.expect("a click route");
    wire::Event::Click {
        handler,
        event: (&view::ClickEvent::default()).into(),
    }
}

fn page<T>(items: Vec<T>) -> identity::PageRows<T> {
    identity::PageRows { items, next: None }
}

fn stands(accounts: &[identity::Account], asked: identity::Query) -> identity::Reply {
    let nobody_blocked = || match &asked {
        identity::Query::Find {
            which: Which::BlockedBy(_),
            ..
        } => identity::Reply::Listed(identity::KnownPage {
            accounts: page(Vec::new()),
            all: None,
        }),
        asked => panic!("unexpected query: {asked:?}"),
    };
    identity::mock::held(accounts, &asked).unwrap_or_else(nobody_blocked)
}

fn standing(cx: &TestAppContext, accounts: Vec<identity::Account>) {
    let accounts: Vec<_> = accounts.into_iter().chain([ada()]).collect();
    (cx.host()).handle::<Query<Identity>>(move |asked| Ok(stands(&accounts, asked)));
}

/// Whoever fills the ownership role says that `owners` own the network.
fn owned_by(cx: &TestAppContext, owners: Vec<u64>) {
    use ownership_role::{Grouped, Party, Query as Asks, Reply, WhichGroup, WhichMembers};
    cx.host().fills(abi::role::OWNERSHIP, Some(SHARING));
    cx.host().handle::<Query<Ownership>>(move |asked| {
        let Asks::GroupWith {
            of: WhichGroup::Owners,
            members: WhichMembers::All(_),
        } = asked
        else {
            panic!("who owns the network, nothing more: {asked:?}");
        };
        Ok(Reply::GroupWith(Some(Open::of(&Grouped {
            id: 1,
            name: "Owners".into(),
            manager: Party::Group(1),
            members: page(owners.clone()),
        }))))
    });
}

/// Whoever fills the validators role says which of `validating` are asked about.
fn validated_by(cx: &TestAppContext, validating: &'static [&'static [u8]]) {
    use validators_role::{Computer, Query as Asks, Reply, Role, WhichComputers};
    cx.host().handle::<Query<Validators>>(move |asked| {
        let Asks::Computers {
            of: WhichComputers::These(keys),
            ..
        } = asked
        else {
            panic!("the computers of some keys, nothing more: {asked:?}");
        };
        let seated = keys
            .iter()
            .filter(|key| validating.contains(&key.as_slice()));
        let seated = seated.map(|key| {
            Open::of(&Computer {
                key: key.clone(),
                role: Some(Role::Validator),
                address: Some("127.0.0.1:19001".into()),
                halo: "node.example.org:9100".into(),
                signs: true,
                speaks: Vec::new(),
                runs: None,
                seating: None,
            })
        });
        Ok(Reply::Computers(page(seated.collect())))
    });
}

fn account(number: u64, name: &str, control: identity::Control) -> identity::Account {
    identity::Account {
        number,
        card: identity::Card {
            name: name.into(),
            avatar: None,
            bio: None,
            updated_at: 1,
        },
        control,
    }
}
fn maya(number: u64, label: &str) -> identity::Account {
    let keys = vec![identity::Key {
        scheme: abi::Scheme::Ed25519,
        key: vec![0xab, 0xcd],
        label: Some(label.into()),
        added_at: 1,
    }];
    account(number, "Maya", identity::Control::User { keys })
}
fn agent_of(manager: u64, life: identity::Life) -> identity::Control {
    identity::Control::Program {
        script: None,
        manager,
        category: identity::Category::Agent,
        life,
    }
}

fn unkeyed() -> identity::Life {
    identity::Life::Active { keys: Vec::new() }
}

fn scout() -> identity::Account {
    account(12, "Scout", agent_of(7, unkeyed()))
}

fn respond(cx: &TestAppContext) {
    standing(cx, vec![maya(7, "Laptop key"), scout()]);
    owned_by(cx, vec![1]);
    validated_by(cx, &[&[0xab, 0xcd]]);
    rings::told_by(cx, Some(rings::TELLS));
}

fn scout_seated(cx: &TestAppContext) {
    let keys = vec![identity::Key {
        scheme: abi::Scheme::Ed25519,
        key: vec![0xab, 0xcd],
        label: Some("Sandbox".into()),
        added_at: 1,
    }];
    let scout = account(12, "Scout", agent_of(7, identity::Life::Active { keys }));
    let accounts = [scout, account(13, "Relay", agent_of(12, unkeyed()))];
    (cx.host()).handle::<Query<Identity>>(move |asked| Ok(stands(&accounts, asked)));
}

fn fixture(state: &str, dark: bool) -> TestAppContext {
    seated(state, dark).0
}
fn seated(state: &str, dark: bool) -> (TestAppContext, StreamSender<HostSession>) {
    let mut cx = TestAppContext::new();
    let props = cx.host().stream::<HostSession>();
    respond(&cx);
    match state {
        "unregistered" => cx.host().handle::<Query<Identity>>(|asked| {
            let holds_it = vec![Reference::Key(vec![0xab, 0xcd])];
            assert_eq!(asked, identity::Query::Who { are: holds_it });
            Ok(stands(&[], asked))
        }),
        "suspended" => {
            cx.host()
                .handle::<BlobGet>(|_| Ok(Some(b"\x89PNG\r\n\x1a\nscout".to_vec())));
            let keys = maya(7, "Sandbox").keys().to_vec();
            let life = identity::Life::Suspended { keys };
            let mut scout = account(12, "Scout", agent_of(7, life));
            scout.card.avatar = Some(abi::BlobId::Sha256([12; 32]));
            standing(&cx, vec![scout]);
        }
        "scout" => scout_seated(&cx),
        "loading" => {
            cx.host().never::<Query<Identity>>();
        }
        "refused" => {
            cx.host()
                .refuse::<Query<Identity>>("unavailable", "Account query refused.");
        }
        "no-file-read" => cx.host().handle::<view::methods::HostMethods>(|()| {
            Ok(view::methods::Hosted {
                level: view::wire::WIRE_LEVEL,
                kinds: Vec::new(),
            })
        }),
        "before-host-answers" => cx.host().never::<view::methods::HostMethods>(),
        "before-add-device" => cx.host().handle::<view::methods::HostMethods>(|()| {
            Ok(view::methods::Hosted {
                level: view::methods::Place::ADD_DEVICE_SINCE_LEVEL - 1,
                kinds: view::methods::ALL
                    .iter()
                    .map(|kind| (*kind).to_owned())
                    .collect(),
            })
        }),
        _ => {}
    }
    cx.set_global(if dark { Theme::dark() } else { Theme::light() });
    cx.host().runs(&[HARNESS]);
    cx.host().fills(agents_trait::NAME, Some(HARNESS));
    cx.open::<Settings>();
    props.send(Session {
        signer: if state == "empty" {
            String::new()
        } else {
            "abcd".into()
        },
        account: match state {
            "empty" | "unregistered" | "suspended" => None,
            "scout" => Some(12),
            _ => Some(7),
        },
        chain_id: CHAIN.into(),
        endpoint: "http://127.0.0.1:19001".into(),
        ..Session::default()
    });
    cx.run_until_parked();
    (cx, props)
}
#[test]
fn four_states_are_honest() {
    assert!(fixture("loading", false).is_reading("Reading your account"));
    assert!(fixture("refused", false).has_text("Account query refused."));
    assert!(fixture("empty", false).has_text("No account"));
    let cx = fixture("ready", false);
    for text in [
        "Maya",
        "account 7",
        "Keys",
        "Laptop key",
        "Added 1 Jan 1970 · Ed25519 · abcd",
        "Validator",
    ] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
    assert!(!cx.has_text("Node"));
    assert!(cx.find("settings/app/body").is_none());
}

#[test]
fn the_menu_opens_one_pane_at_a_time() {
    let mut cx = fixture("ready", false);
    for pane in ["account", "notifications"] {
        assert!(cx.find(&format!("settings/nav/{pane}")).is_some(), "{pane}");
    }
    assert!(cx.find("settings/nav/agents").is_none());
    assert!(cx.find("settings/nav/invites").is_none());
    cx.simulate_click("settings/nav/notifications");
    cx.run_until_parked();
    assert!(cx.find("settings/notifications").is_some());
    assert!(cx.find("settings/key/0").is_none());
    let cx = fixture("unregistered", false);
    assert!(cx.find("settings/nav/agents").is_none());
}

#[test]
fn the_tabs_stand_as_they_will_before_the_account_is_read() {
    let cx = fixture("loading", false);
    for pane in ["account", "notifications"] {
        let tab = format!("settings/nav/{pane}");
        assert!(cx.find(&tab).is_some(), "{pane}: {:?}", cx.texts());
    }
    assert!(cx.find("settings/account/loading").is_some());
}

#[test]
fn what_other_programs_screens_show_is_a_way_there_and_a_way_from_before_goes_on_there() {
    let last = |cx: &TestAppContext| {
        let opened = cx.host().visited(view::methods::LinkPlace::Here);
        opened.last().cloned()
    };
    for (section, role, theirs) in [
        (
            "policies",
            abi::role::OWNERSHIP,
            "duck://garage-0a1b2c3d/@acme/sharing",
        ),
        (
            "approvals",
            abi::role::IDENTITY,
            "duck://garage-0a1b2c3d/identity/approvals",
        ),
        (
            "invites",
            abi::role::IDENTITY,
            "duck://garage-0a1b2c3d/identity/invites",
        ),
        (
            "agents",
            agents_trait::NAME,
            "duck://garage-0a1b2c3d/@ducktape-industries/harness/agents",
        ),
    ] {
        let way = format!("settings/nav/{section}");
        let strip = format!("settings/strip/{section}");
        let retired = matches!(section, "agents" | "invites");
        let mut cx = fixture("ready", false);
        if retired {
            assert!(cx.find(&way).is_none());
        } else {
            assert_eq!(cx.interactivity(&way).role, Some(view::Role::Link));
            cx.simulate_click(&way);
            assert_eq!(last(&cx).as_deref(), Some(theirs));
        }
        let mut cx = fixture("ready", false);
        phone::on_phone(&mut cx);
        if retired {
            assert!(cx.find(&strip).is_none());
        } else {
            cx.simulate_click(&strip);
            assert_eq!(last(&cx).as_deref(), Some(theirs));
        }
        let mut cx = fixture("ready", false);
        let routes = cx.host().stream::<view::methods::HostRoute>();
        routes.send(section.into());
        cx.run_until_parked();
        assert_eq!(last(&cx).as_deref(), Some(theirs));
        assert!(
            cx.find("settings/account/data").is_some(),
            "nothing else moved"
        );
        cx.host().fills(role, None);
        cx.run_until_parked();
        assert!(cx.find(&way).is_none(), "{section}");
        routes.send(section.into());
        cx.run_until_parked();
        assert!(cx.find(view::design::OPENS_NOTHING).is_some(), "{section}");
    }
}

#[test]
fn no_approvals_for_an_agent_or_an_unregistered_key() {
    let cx = fixture("scout", false);
    assert!(cx.find("settings/nav/approvals").is_none());
    assert!(cx.find("settings/nav/invites").is_none());
    let cx = fixture("unregistered", false);
    assert!(cx.find("settings/nav/approvals").is_none());
    assert!(cx.find("settings/nav/policies").is_none());
    assert!(cx.find("settings/nav/invites").is_none());
}

#[test]
fn a_route_opens_the_section_it_names_and_any_other_is_said_over_the_one_that_is_open() {
    let mut cx = fixture("ready", false);
    let routes = cx.host().stream::<view::methods::HostRoute>();
    cx.simulate_link_to_nothing("elsewhere");
    assert!(cx.find("settings/account/data").is_some());
    routes.send("notifications".into());
    cx.run_until_parked();
    assert!(cx.find("settings/notifications").is_some());
    let is_said = |cx: &TestAppContext| cx.find(view::design::OPENS_NOTHING).is_some();
    assert!(!is_said(&cx));
    cx.simulate_link_to_nothing("elsewhere");
    cx.simulate_click("settings/nav/account");
    cx.run_until_parked();
    assert!(!is_said(&cx));
    cx.simulate_link_to_nothing("elsewhere");
    routes.send(String::new());
    cx.run_until_parked();
    assert!(!is_said(&cx), "settings' own link");
    cx.simulate_touch(true);
    cx.run_until_parked();
    cx.simulate_link_to_nothing("elsewhere");
}

#[test]
fn every_section_shown_here_has_its_row_in_the_apps_account_menu() {
    use crate::state::MENUS;
    let rows: Vec<&str> = MENUS.iter().map(|row| row.route).collect();
    assert_eq!(rows, ["account", "notifications"]);
    assert!(MENUS.iter().all(|row| row.menu == view::Menu::Account));
}

#[test]
fn an_arrow_on_the_menu_opens_the_next_section() {
    let mut cx = fixture("ready", false);
    let nav = cx.interactivity("settings/nav");
    assert_eq!(nav.role, Some(view::Role::TabList));
    assert_eq!(nav.aria.label.as_deref(), Some("Settings"));
    assert_eq!(
        nav.aria.orientation,
        Some(view::design::Orientation::Vertical)
    );
    assert!(nav.focusable && nav.tab_stop == Some(true));
    assert!(!cx.interactivity("settings/nav/account").focusable);
    assert!(
        cx.interactivity("settings/nav/account")
            .aria
            .active_descendant
    );
    cx.simulate_focus("settings/nav");
    cx.simulate_key_down("settings/nav", "down");
    cx.run_until_parked();
    assert!(cx.find("settings/notifications").is_some());
    cx.simulate_key_down("settings/nav", "down");
    cx.run_until_parked();
    assert!(cx.find("settings/account/data").is_some());
    let account = cx.interactivity("settings/nav/account");
    assert_eq!(account.aria.selected, Some(true));
    assert!(account.aria.active_descendant);
    cx.simulate_key_down("settings/nav", "up");
    cx.run_until_parked();
    assert!(cx.find("settings/notifications").is_some());
    let opened = cx.host().visited(view::methods::LinkPlace::Here);
    assert!(opened.is_empty(), "no arrow leaves this screen: {opened:?}");
}

#[test]
fn larger_letters_stand_the_menu_over_its_pane_and_the_arrows_across_walk_it() {
    let mut cx = fixture("ready", false);
    cx.simulate_resize(353., 420.);
    cx.run_until_parked();
    let nav = cx.interactivity("settings/nav");
    let across = Some(view::design::Orientation::Horizontal);
    assert_eq!(nav.aria.orientation, across);
    cx.simulate_focus("settings/nav");
    cx.simulate_key_down("settings/nav", "right");
    cx.run_until_parked();
    assert!(cx.find("settings/notifications").is_some());
}

#[test]
fn a_refusal_retries_and_a_snapshot_restores() {
    let mut cx = fixture("refused", false);
    respond(&cx);
    cx.simulate_click("settings/account-retry");
    cx.run_until_parked();
    assert!(cx.has_text("account 7"), "{:?}", cx.texts());
    let snapshot = cx.snapshot().unwrap();
    cx.restore::<Settings>(&snapshot).unwrap();
    cx.run_until_parked();
    assert!(cx.has_text("account 7"));
}
#[test]
fn export_settings_screens() {
    let Some(out) = ::view::testing::screens("SETTINGS_SCREEN_EXPORT", "settings/fixtures") else {
        return;
    };
    let mut manifest = Vec::new();
    for (i, state) in ["loading", "refused", "empty", "ready", "unregistered"]
        .into_iter()
        .enumerate()
    {
        for dark in [false, true] {
            let cx = fixture(state, dark);
            let theme = if dark { "dark" } else { "light" };
            let name = format!("{:02}-{state}-{theme}", i + 1);
            std::fs::write(
                out.join(format!("{name}.json")),
                serde_json::to_vec(&cx.whole_frame()).unwrap(),
            )
            .unwrap();
            let (width, height) = (820, 1100);
            manifest.push(serde_json::json!({"name":name,"theme":theme,"width":width,"height":height,"how":"TestAppContext + FakeHost"}));
        }
    }
    std::fs::write(
        out.join("manifest.json"),
        serde_json::to_vec_pretty(&manifest).unwrap(),
    )
    .unwrap();
}

#[test]
fn unregistered_key_keeps_its_standing() {
    let cx = fixture("unregistered", false);
    for text in [
        "Unregistered key",
        "Host key",
        "abcd · fingerprint 123D 4C7E",
        "Validator",
    ] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
}

#[test]
fn an_unregistered_keys_line_copies_the_whole_key() {
    let mut cx = fixture("unregistered", false);
    cx.host().handle::<ClipboardWrite>(|_| Ok(()));
    cx.simulate_click("settings/key/abcd/copy");
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<ClipboardWrite>(), ["abcd"]);
}

#[test]
fn no_key_offers_no_form_and_no_invite() {
    let cx = fixture("empty", false);
    assert!(cx.has_text("You can read here without an account. Writing takes one."));
    assert!(cx.find("settings/account/create/name").is_none());
    assert!(cx.find("settings/nav/account").is_some());
    assert!(cx.find("settings/nav/invites").is_none());
}

#[test]
fn a_suspended_agents_key_reads_as_such_and_creates_nothing() {
    let cx = fixture("suspended", false);
    assert!(cx.has_text("Scout"), "{:?}", cx.texts());
    assert!(cx.has_text("This key belongs to Scout, suspended by its manager."));
    let read = cx.host().requests::<BlobGet>();
    assert_eq!(read.len(), 1, "Scout's own picture, once: {read:?}");
    assert!(cx.find("settings/account/create").is_none());
}
#[test]
fn unregistered_key_creates_an_account() {
    let (mut cx, props) = seated("unregistered", false);
    assert!(cx.has_text(
        "Your key isn't linked to an account yet. An account gives you a name others see."
    ));

    cx.simulate_click("settings/account/create/submit");
    cx.run_until_parked();
    assert!(cx.has_text("Enter an account name."));
    assert!(cx.host().requests::<Submit<Identity>>().is_empty());

    cx.host()
        .refuse::<Submit<Identity>>("invalid", "a name is not empty");
    cx.simulate_input("settings/account/create/name", "Maya");
    cx.simulate_submit("settings/account/create/name");
    cx.run_until_parked();
    assert!(cx.has_text("That didn’t go through: a name is not empty"));

    cx.host().handle::<Submit<Identity>>(|op| {
        assert!(matches!(
            op,
            identity::Op::Create { ref name, scheme: abi::Scheme::Ed25519 } if name == "Maya"
        ));
        Ok(view::testing::applied(Vec::new()))
    });
    cx.host().handle::<Query<Identity>>(|asked| {
        let by_key = matches!(&asked, identity::Query::Who { are }
            if matches!(are[..], [Reference::Key(_)]));
        let made = maya(9, "Host key");
        Ok(match by_key {
            true => stands(&[], asked),
            false => stands(&[made], asked),
        })
    });
    cx.simulate_click("settings/account/create/submit");
    cx.run_until_parked();
    assert!(says(&cx, "settings/account/create/submit", "Creating"));
    props.send(Session {
        signer: "abcd".into(),
        account: Some(9),
        chain_id: CHAIN.into(),
        endpoint: "http://127.0.0.1:19001".into(),
        ..Session::default()
    });
    cx.run_until_parked();
    assert!(cx.has_text("Maya"), "{:?}", cx.texts());
    assert!(cx.has_text("account 9"), "{:?}", cx.texts());
    assert!(cx.find("settings/account/create/name").is_none());
}

fn says(cx: &TestAppContext, key: &str, words: &str) -> bool {
    cx.interactivity(key).aria.label.as_deref() == Some(words)
}

#[test]
fn create_account_disables_controls_while_busy() {
    let mut cx = fixture("unregistered", false);
    cx.host().never::<Submit<Identity>>();
    cx.simulate_input("settings/account/create/name", "Maya");
    cx.simulate_click("settings/account/create/submit");
    cx.run_until_parked();
    assert!(says(&cx, "settings/account/create/submit", "Creating"));
    let Some(wire::Node::Container(wire::ContainerNode {
        interactivity: Some(interactivity),
        ..
    })) = cx.find("settings/account/create/submit")
    else {
        panic!("settings/account/create/submit button")
    };
    assert_eq!(interactivity.aria.disabled, Some(true));
    assert!(interactivity.on_click.is_none());
    let Some(wire::Node::Field { options, .. }) = cx.find("settings/account/create/name") else {
        panic!("settings/account/create/name input")
    };
    assert!(options.disabled);
}

#[test]
fn a_view_replaced_while_a_write_is_out_leaves_its_form_free() {
    let mut cx = fixture("unregistered", false);
    cx.host().never::<Submit<Identity>>();
    cx.simulate_input("settings/account/create/name", "Maya");
    cx.simulate_click("settings/account/create/submit");
    cx.run_until_parked();
    let submit = "settings/account/create/submit";
    assert!(says(&cx, submit, "Creating"), "{:?}", cx.texts());
    let snapshot = cx.snapshot().unwrap();
    cx.restore::<Settings>(&snapshot).unwrap();
    cx.run_until_parked();
    assert!(!says(&cx, submit, "Creating"), "{:?}", cx.texts());
    let name = cx.field_text("settings/account/create/name");
    assert_eq!(name.as_deref(), Some("Maya"));
}

fn seat(cx: &mut TestAppContext, props: &StreamSender<HostSession>, account: Option<u64>) {
    match account {
        None => standing(cx, Vec::new()),
        Some(12) => scout_seated(cx),
        Some(_) => respond(cx),
    }
    props.send(Session {
        signer: "abcd".into(),
        account,
        chain_id: CHAIN.into(),
        endpoint: "http://127.0.0.1:19001".into(),
        ..Session::default()
    });
    cx.run_until_parked();
}

#[test]
fn words_typed_wait_while_no_account_is_told_and_go_with_another() {
    let (mut cx, props) = seated("ready", false);
    cx.simulate_click("settings/name/change");
    let name = "settings/name/field";
    cx.simulate_input(name, "Pager");
    seat(&mut cx, &props, None);
    seat(&mut cx, &props, Some(7));
    assert_eq!(cx.field_text(name).as_deref(), Some("Pager"));
    seat(&mut cx, &props, Some(12));
    assert!(cx.find(name).is_none());
    cx.simulate_click("settings/name/change");
    assert_eq!(cx.field_text(name).as_deref(), Some("Scout"));
}

#[test]
fn a_rename_in_doubt_is_under_way_until_a_block_tells() {
    let mut cx = fixture("ready", false);
    let heads = cx.host().stream::<ChainHeads>();
    let _wrote = cx.host().stream::<NamedChanges>();
    cx.host().handle::<ChainTx>(|_| Ok(None));
    cx.host().handle::<Submit<Identity>>(|_| {
        Ok(Submitted::InDoubt {
            frame: [7; 32],
            until: 5,
        })
    });
    cx.simulate_click("settings/name/change");
    cx.simulate_input("settings/name/field", "New Maya");
    cx.simulate_click("settings/name/save");
    cx.run_until_parked();
    let lost = view::design::ended(&view::host::Ended::Lost).expect("a lost write is told");
    assert!(says(&cx, "settings/name/save", "Renaming"));
    assert!(!cx.has_text(&lost));
    heads.send(Head {
        height: 6,
        ..Head::default()
    });
    cx.run_until_parked();
    assert!(cx.has_text(&lost), "{:?}", cx.texts());
}

#[test]
fn a_field_is_named_apart_from_its_hint() {
    fn named(cx: &TestAppContext, key: &str) -> (String, String) {
        let Some(wire::Node::Field {
            options,
            placeholder,
            ..
        }) = cx.find(key)
        else {
            panic!("no field {key}");
        };
        (options.label.clone(), placeholder.clone())
    }
    let pair = |name: &str, hint: &str| (name.to_owned(), hint.to_owned());
    let cx = fixture("unregistered", false);
    assert_eq!(
        named(&cx, "settings/account/create/name"),
        pair("Name the new account", "Account name")
    );
}

#[test]
fn long_host_key_is_truncated_and_non_validator_standing_is_quiet() {
    let mut cx = TestAppContext::new();
    let props = cx.host().stream::<HostSession>();
    let long_key = vec![0x11; 32];
    let long_hex = abi::hex(&long_key);
    validated_by(&cx, &[]);
    (cx.host()).handle::<Query<Identity>>(|asked| Ok(stands(&[], asked)));
    cx.set_global(Theme::light());
    cx.host().runs(&[HARNESS]);
    cx.host().fills(agents_trait::NAME, Some(HARNESS));
    cx.open::<Settings>();
    props.send(Session {
        signer: long_hex.clone(),
        chain_id: CHAIN.into(),
        endpoint: "http://127.0.0.1:19001".into(),
        ..Session::default()
    });
    cx.run_until_parked();
    let truncated = format!("{}…{}", &long_hex[..8], &long_hex[long_hex.len() - 4..]);
    assert!(cx.has_text("Host key"), "{:?}", cx.texts());
    assert!(
        cx.texts().iter().any(|text| text.starts_with(&truncated)),
        "{:?}",
        cx.texts()
    );
    assert!(!cx.has_text("Validator"));
}

#[test]
fn an_account_that_moves_is_shown_as_it_now_stands() {
    let mut cx = fixture("ready", false);
    let mut renamed = maya(7, "Laptop key");
    renamed.card.name = "Maya R".into();
    let suspended = agent_of(7, identity::Life::Suspended { keys: Vec::new() });
    standing(&cx, vec![renamed, account(12, "Scout", suspended)]);
    cx.host().stand::<Identity>().moved();
    cx.run_until_parked();
    assert!(cx.has_text("Maya R"), "{:?}", cx.texts());
}

fn sent(cx: &TestAppContext) -> Vec<identity::Op> {
    cx.host().requests::<Submit<Identity>>()
}

fn changes(account: u64, change: Change) -> identity::Op {
    identity::Op::SetAccount {
        account,
        changes: vec![change],
    }
}
