use crate::Settings;
use identity::Identity;
use valset::Valset;
use view::methods::{
    BlobGet, ChainHeads, ChainTx, ClipboardWrite, Head, HostSession, LinkVisit, NamedChanges,
    Query, Session, Submit, Submitted,
};
use view::testing::{StreamSender, TestAppContext};
use view::{Theme, wire};

mod agents;
mod approvals;
mod guarding;
mod heard;
mod invites;
mod keys;
mod meeting;
mod name;
mod phone;
mod photo;
mod policies;
mod rings;
mod trust;

const HARNESS: &str = "ducktape-industries/harness";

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

// What identity answers an account that blocks nobody, lets nobody act as it, is asked about every
// request, and runs no network.
fn ungoverned(query: identity::Query) -> identity::Reply {
    match query {
        identity::Query::Blocked { .. } => identity::Reply::Blocked(identity::PageResponse {
            height: 42,
            items: Vec::new(),
            next: None,
        }),
        identity::Query::Operators { .. } => identity::Reply::Operators(identity::PageResponse {
            height: 42,
            items: vec![1],
            next: None,
        }),
        identity::Query::Entrusted { .. } => identity::Reply::Entrusted(identity::PageResponse {
            height: 42,
            items: Vec::new(),
            next: None,
        }),
        identity::Query::DoneFor { .. } => identity::Reply::DoneFor(identity::PageResponse {
            height: 42,
            items: Vec::new(),
            next: None,
        }),
        identity::Query::AgreedAhead { .. } => identity::Reply::AgreedAhead(None),
        identity::Query::Guards { .. } => identity::Reply::Guards(identity::PageResponse {
            height: 42,
            items: Vec::new(),
            next: None,
        }),
        identity::Query::RecoveryKeys { .. } => {
            identity::Reply::RecoveryKeys(identity::PageResponse {
                height: 42,
                items: Vec::new(),
                next: None,
            })
        }
        query => panic!("unexpected query: {query:?}"),
    }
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
fn scout() -> identity::Account {
    account(
        12,
        "Scout",
        identity::Control::Program {
            script: None,
            manager: 7,
            category: identity::Category::Agent,
            life: identity::Life::Active { keys: Vec::new() },
        },
    )
}

fn scout_is(cx: &TestAppContext, life: identity::Life) {
    cx.host().handle::<Query<Identity>>(move |q| {
        let life = life.clone();
        Ok(match q {
            identity::Query::Get { number } => {
                identity::Reply::Account(Some(maya(number, "Laptop key")))
            }
            identity::Query::Managed { by: 7, .. } => {
                let identity::Control::Program {
                    manager, category, ..
                } = scout().control
                else {
                    panic!()
                };
                let control = identity::Control::Program {
                    script: None,
                    manager,
                    category,
                    life,
                };
                identity::Reply::Accounts(identity::PageResponse {
                    height: 42,
                    items: vec![identity::Account { control, ..scout() }],
                    next: None,
                })
            }
            q => known(&[(12, identity::Ownership::Owner)], q),
        })
    });
}

fn respond(cx: &TestAppContext) {
    cx.host().handle::<Query<Identity>>(|q| {
        Ok(match q {
            identity::Query::Get { number } => {
                assert_eq!(number, 7);
                identity::Reply::Account(Some(maya(number, "Laptop key")))
            }
            identity::Query::Managed { by: 7, .. } => {
                identity::Reply::Accounts(identity::PageResponse {
                    height: 42,
                    items: vec![scout()],
                    next: None,
                })
            }
            identity::Query::Invites { maker: 7, .. } => {
                identity::Reply::Invites(identity::PageResponse {
                    height: 42,
                    items: Vec::new(),
                    next: None,
                })
            }
            q => known(&[(12, identity::Ownership::Owner)], q),
        })
    });
    cx.host().handle::<view::methods::InviteDevice>(|_| {
        Ok(view::methods::DeviceInvite {
            key: vec![0x6b; 32],
            text: invites::LINK.into(),
        })
    });
    policies::owning(cx);
    rings::kept(cx, &[]);
    meeting::names(cx, vec![meeting::server("relay.example.org:9100")]);
    cx.host().handle::<Query<Valset>>(|q| {
        Ok(match q {
            valset::Query::Membership { key } => {
                let validates = key == [0xab, 0xcd];
                valset::Reply::Membership(validates.then(|| valset::Membership {
                    key,
                    address: Some("127.0.0.1:19001".into()),
                    halo: "node.example.org:9100".into(),
                    role: valset::Role::Validator,
                }))
            }
            q => panic!("unexpected query: {q:?}"),
        })
    });
}
fn scout_seated(cx: &TestAppContext) {
    let keyed_scout = || {
        let keys = vec![identity::Key {
            scheme: abi::Scheme::Ed25519,
            key: vec![0xab, 0xcd],
            label: Some("Sandbox".into()),
            added_at: 1,
        }];
        identity::Account {
            control: identity::Control::Program {
                script: None,
                manager: 7,
                category: identity::Category::Agent,
                life: identity::Life::Active { keys },
            },
            ..scout()
        }
    };
    let relay = || {
        account(
            13,
            "Relay",
            identity::Control::Program {
                script: None,
                manager: 12,
                category: identity::Category::Agent,
                life: identity::Life::Active { keys: Vec::new() },
            },
        )
    };
    cx.host().handle::<Query<Identity>>(move |q| {
        Ok(match q {
            identity::Query::Get { number: 12 } => identity::Reply::Account(Some(keyed_scout())),
            identity::Query::Managed { by: 12, .. } => {
                identity::Reply::Accounts(identity::PageResponse {
                    height: 42,
                    items: vec![relay()],
                    next: None,
                })
            }
            q => known(&[(13, identity::Ownership::Owner)], q),
        })
    });
}
fn fixture(state: &str, dark: bool) -> TestAppContext {
    seated(state, dark).0
}
fn seated(state: &str, dark: bool) -> (TestAppContext, StreamSender<HostSession>) {
    let mut cx = TestAppContext::new();
    let props = cx.host().stream::<HostSession>();
    respond(&cx);
    match state {
        "unregistered" => cx.host().handle::<Query<Identity>>(|q| match q {
            identity::Query::Resolve { references } => {
                Ok(identity::Reply::Resolved(vec![None; references.len()]))
            }
            q => panic!("an unregistered key asks identity who holds it, nothing more: {q:?}"),
        }),
        "suspended" => {
            cx.host()
                .handle::<BlobGet>(|_| Ok(Some(b"\x89PNG\r\n\x1a\nscout".to_vec())));
            let mut scout = scout();
            scout.card.avatar = Some(abi::BlobId::Sha256([12; 32]));
            scout.control = identity::Control::Program {
                script: None,
                manager: 7,
                category: identity::Category::Agent,
                life: identity::Life::Suspended { keys: Vec::new() },
            };
            cx.host().handle::<Query<Identity>>(move |q| {
                Ok(match q {
                    identity::Query::Resolve { references } => {
                        assert_eq!(references, vec![identity::Reference::Key(vec![0xab, 0xcd])]);
                        identity::Reply::Resolved(vec![Some(12)])
                    }
                    identity::Query::Get { number: 12 } => {
                        identity::Reply::Account(Some(scout.clone()))
                    }
                    q => {
                        identity::mock::found(&[scout.face()], &q).unwrap_or_else(|| ungoverned(q))
                    }
                })
            })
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
        "before-guards" => {
            use view::methods::{self, Method as _};
            let since = [
                methods::WatchGuard::KIND,
                methods::NewGuard::KIND,
                methods::OpSubmitEach::KIND,
            ];
            let kinds = methods::ALL.iter().filter(|kind| !since.contains(kind));
            let before = methods::Hosted {
                level: methods::WatchGuard::SINCE - 1,
                kinds: kinds.map(|kind| (*kind).to_owned()).collect(),
            };
            cx.host().refuse_unlisted(&before);
            cx.host()
                .handle::<methods::HostMethods>(move |()| Ok(before.clone()));
        }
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
        endpoint: "http://127.0.0.1:19001".into(),
        ..Session::default()
    });
    cx.run_until_parked();
    if state == "invites" {
        cx.simulate_click("settings/nav/invites");
        cx.run_until_parked();
    }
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
    for pane in ["account", "notifications", "agents", "invites"] {
        assert!(cx.find(&format!("settings/nav/{pane}")).is_some(), "{pane}");
    }
    assert!(cx.find("settings/agents/12/suspend").is_none());
    cx.simulate_click("settings/nav/agents");
    cx.run_until_parked();
    assert!(cx.find("settings/agents/12/suspend").is_some());
    assert!(cx.find("settings/key/0").is_none());
    cx.simulate_click("settings/nav/invites");
    cx.run_until_parked();
    assert!(cx.find("settings/computer/add").is_some());
    let mut cx = fixture("unregistered", false);
    assert!(cx.find("settings/nav/agents").is_none());
    cx.simulate_click("settings/nav/invites");
    cx.run_until_parked();
    assert!(cx.find("settings/device-invite/button").is_some());
    assert!(
        cx.find("settings/computer/add").is_none(),
        "a computer is an account's"
    );
}

#[test]
fn the_tabs_stand_as_they_will_before_the_account_is_read() {
    let mut cx = fixture("loading", false);
    for pane in ["account", "notifications", "agents", "policies", "invites"] {
        let tab = format!("settings/nav/{pane}");
        assert!(cx.find(&tab).is_some(), "{pane}: {:?}", cx.texts());
    }
    cx.simulate_click("settings/nav/agents");
    cx.run_until_parked();
    assert!(cx.find("settings/account/loading").is_some());
}

#[test]
fn a_route_opens_the_section_it_names_and_any_other_is_said_over_the_one_that_is_open() {
    let mut cx = fixture("ready", false);
    let routes = cx.host().stream::<view::methods::HostRoute>();
    routes.send("agents".into());
    cx.run_until_parked();
    assert!(cx.find("settings/agents/12/suspend").is_some());
    assert!(cx.has_text("My agents"), "{:?}", cx.texts());
    cx.simulate_link_to_nothing("elsewhere");
    assert!(cx.find("settings/agents/12/suspend").is_some());
    routes.send("invites".into());
    cx.run_until_parked();
    assert!(cx.find("settings/computer/add").is_some());
    let is_said = |cx: &TestAppContext| cx.find(view::design::OPENS_NOTHING).is_some();
    assert!(!is_said(&cx));
    cx.simulate_link_to_nothing("elsewhere");
    cx.simulate_click("settings/nav/agents");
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
fn every_section_has_its_row_in_the_apps_account_menu_and_inviting_someone_stands_first() {
    use crate::state::{MENUS, Section};
    let rows = MENUS.iter().map(|row| row.route);
    let opened: Vec<_> = rows.map(|route| Section::of_slug(route).unwrap()).collect();
    assert_eq!(opened[0], Section::Invites);
    assert_eq!(opened.len(), Section::ALL.len());
    for section in Section::ALL {
        assert!(opened.contains(&section), "{section:?}");
    }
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
    assert!(cx.find("settings/approvals/auto").is_some());
    cx.simulate_key_down("settings/nav", "down");
    cx.simulate_key_down("settings/nav", "down");
    cx.run_until_parked();
    assert!(cx.find("settings/agents/12/suspend").is_some());
    let agents = cx.interactivity("settings/nav/agents");
    assert_eq!(agents.aria.selected, Some(true));
    assert!(agents.aria.active_descendant);
    cx.simulate_key_down("settings/nav", "up");
    cx.run_until_parked();
    assert!(cx.find("settings/notifications/answers").is_some());
    for _ in 0..3 {
        cx.simulate_key_down("settings/nav", "up");
    }
    cx.run_until_parked();
    assert!(cx.find("settings/computer/add").is_some());
    let make = cx.interactivity("settings/device-invite/button");
    let ring = &cx.styles()[make.focus_visible.expect("a focus ring")];
    assert_eq!(ring.border_color, Some(Theme::light().primary_foreground));
}

#[test]
fn the_agent_picked_opens_beside_the_list_or_under_its_own_row() {
    for (width, is_beside) in [(736., true), (600., false)] {
        let mut cx = fixture("ready", false);
        cx.simulate_resize(width, 576.);
        cx.simulate_click("settings/nav/agents");
        cx.run_until_parked();
        let texts = cx.texts();
        let at = |words: &str| texts.iter().position(|text| text == words);
        let detail = at("Suspend").expect("the first agent is picked");
        let last_row = at(say!(connect_external_agent)).expect("the list ends with it");
        assert_eq!(detail > last_row, is_beside, "{width}: {texts:?}");
    }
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
    assert!(cx.find("settings/approvals/auto").is_some());
}

#[test]
fn a_computer_is_added_in_nodes() {
    let mut cx = fixture("invites", false);
    cx.host().stream::<HostSession>().send(Session {
        signer: "abcd".into(),
        account: Some(7),
        chain_id: "garage#0a1b2c3d".into(),
        ..Session::default()
    });
    cx.run_until_parked();
    assert!(cx.has_text("Add a computer"), "{:?}", cx.texts());
    cx.simulate_click("settings/computer/add");
    cx.run_until_parked();
    let opened = cx.host().requests::<LinkVisit>();
    let links: Vec<&str> = opened.iter().map(|visit| visit.link.as_str()).collect();
    assert_eq!(links, ["duck://garage-0a1b2c3d/halo/add"]);
}
#[test]
fn an_invite_made_before_is_listed_from_identity_and_withdrawn_by_its_key() {
    let mut cx = fixture("invites", false);
    let earlier = vec![0x5a; 32];
    let standing = std::rc::Rc::new(std::cell::RefCell::new(vec![earlier.clone()]));
    let listed = standing.clone();
    cx.host().handle::<Query<Identity>>(move |q| {
        Ok(match q {
            identity::Query::Invites { maker: 7, page } => {
                assert_eq!(page.after, None);
                identity::Reply::Invites(identity::PageResponse {
                    height: 43,
                    items: listed.borrow().clone(),
                    next: None,
                })
            }
            identity::Query::Get { number } => {
                identity::Reply::Account(Some(maya(number, "Laptop key")))
            }
            identity::Query::Managed { .. } => identity::Reply::Accounts(identity::PageResponse {
                height: 43,
                items: vec![],
                next: None,
            }),
            q => known(&[], q),
        })
    });
    cx.simulate_click("settings/nav/account");
    cx.simulate_click("settings/nav/invites");
    cx.run_until_parked();
    assert!(cx.has_text("Unused invites"), "{:?}", cx.texts());
    assert!(cx.has_text("5a5a5a5a5a5a…"), "{:?}", cx.texts());
    let withdrawn = standing.clone();
    let key = earlier.clone();
    cx.host().handle::<Submit<Identity>>(move |op| {
        assert_eq!(op, identity::Op::WithdrawInvite { key: key.clone() });
        withdrawn.borrow_mut().clear();
        Ok(view::testing::applied(Vec::new()))
    });
    cx.simulate_click("settings/device-invites/5a5a5a5a5a5a/withdraw");
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<Submit<Identity>>().len(), 1);
    assert!(
        cx.has_text("No invite of yours stands unused."),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn invites_made_elsewhere_are_listed_while_invites_is_open_and_more_adds_to_them() {
    let mut cx = fixture("ready", false);
    let standing = std::rc::Rc::new(std::cell::Cell::new(0x5a));
    let first = standing.clone();
    cx.host().handle::<Query<Identity>>(move |q| {
        Ok(match q {
            identity::Query::Invites { maker: 7, page } => {
                let (key, next) = match page.after {
                    None => (first.get(), Some(vec![1])),
                    Some(_) => (0x7b, None),
                };
                identity::Reply::Invites(identity::PageResponse {
                    height: 43,
                    items: vec![vec![key; 32]],
                    next,
                })
            }
            identity::Query::Get { number } => {
                identity::Reply::Account(Some(maya(number, "Laptop key")))
            }
            identity::Query::Managed { .. } => identity::Reply::Accounts(identity::PageResponse {
                height: 43,
                items: Vec::new(),
                next: None,
            }),
            q => known(&[], q),
        })
    });
    cx.simulate_click("settings/nav/invites");
    cx.run_until_parked();
    assert!(cx.has_text("5a5a5a5a5a5a…") && !cx.has_text("7b7b7b7b7b7b…"));
    cx.simulate_click("settings/device-invites/more");
    cx.run_until_parked();
    assert!(cx.has_text("5a5a5a5a5a5a…") && cx.has_text("7b7b7b7b7b7b…"));
    assert!(cx.find("settings/device-invites/more").is_none());
    standing.set(0x6c);
    identity_moves(&mut cx);
    assert!(cx.has_text("6c6c6c6c6c6c…") && cx.has_text("7b7b7b7b7b7b…"));
    let why = "The node could not be reached.";
    cx.host().refuse::<Query<Identity>>("unavailable", why);
    identity_moves(&mut cx);
    assert!(cx.has_text("6c6c6c6c6c6c…") && cx.has_text(why));
    cx.host().never::<Query<Identity>>();
    cx.simulate_click("settings/device-invites/kept-retry");
    assert!(cx.has_text("6c6c6c6c6c6c…") && !cx.has_text(why));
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
    for (i, state) in [
        "loading",
        "refused",
        "empty",
        "ready",
        "agents",
        "agents-wide",
        "invites",
        "unregistered",
    ]
    .into_iter()
    .enumerate()
    {
        for dark in [false, true] {
            let cx = match state {
                "agents" => {
                    let mut cx = fixture("ready", dark);
                    cx.simulate_click("settings/nav/agents");
                    cx.run_until_parked();
                    cx
                }
                "agents-wide" => {
                    let mut cx = fixture("ready", dark);
                    cx.simulate_resize(1280., 900.);
                    cx.simulate_click("settings/nav/agents");
                    cx.run_until_parked();
                    cx
                }
                state => fixture(state, dark),
            };
            let theme = if dark { "dark" } else { "light" };
            let name = format!("{:02}-{state}-{theme}", i + 1);
            std::fs::write(
                out.join(format!("{name}.json")),
                serde_json::to_vec(&cx.whole_frame()).unwrap(),
            )
            .unwrap();
            let (width, height) = match state {
                "agents-wide" => (1280, 900),
                _ => (820, 1100),
            };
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
    cx.host().handle::<Query<Identity>>(|q| {
        Ok(match q {
            identity::Query::Resolve { references } => {
                identity::Reply::Resolved(vec![None; references.len()])
            }
            identity::Query::Get { number } => {
                assert_eq!(number, 9);
                identity::Reply::Account(Some(maya(number, "Host key")))
            }
            identity::Query::Managed { .. } => identity::Reply::Accounts(identity::PageResponse {
                height: 42,
                items: vec![],
                next: None,
            }),
            q => known(&[], q),
        })
    });
    cx.simulate_click("settings/account/create/submit");
    cx.run_until_parked();
    assert!(says(&cx, "settings/account/create/submit", "Creating"));
    props.send(Session {
        signer: "abcd".into(),
        account: Some(9),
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
        None => cx.host().handle::<Query<Identity>>(|q| match q {
            identity::Query::Resolve { references } => {
                Ok(identity::Reply::Resolved(vec![None; references.len()]))
            }
            q => Ok(known(&[(12, identity::Ownership::Owner)], q)),
        }),
        Some(12) => scout_seated(cx),
        Some(_) => respond(cx),
    }
    props.send(Session {
        signer: "abcd".into(),
        account,
        endpoint: "http://127.0.0.1:19001".into(),
        ..Session::default()
    });
    cx.run_until_parked();
}

#[test]
fn words_typed_wait_while_no_account_is_told_and_go_with_another() {
    let (mut cx, props) = seated("ready", false);
    cx.simulate_click("settings/nav/agents");
    cx.simulate_click("settings/agents/connect-row");
    let name = "settings/agents/create/name";
    cx.simulate_input(name, "Pager");
    seat(&mut cx, &props, None);
    seat(&mut cx, &props, Some(7));
    assert_eq!(cx.field_text(name).as_deref(), Some("Pager"));
    seat(&mut cx, &props, Some(12));
    cx.simulate_click("settings/agents/connect-row");
    cx.run_until_parked();
    assert_eq!(cx.field_text(name).as_deref(), Some(""));
}

#[test]
fn a_person_being_found_for_one_account_is_never_added_by_the_next() {
    let (mut cx, props) = seated("ready", false);
    cx.simulate_click("settings/nav/agents");
    cx.simulate_click("settings/agents/12/answers/specific");
    cx.simulate_input("settings/agents/12/answers/name", "#9");
    cx.host().never::<Query<Identity>>();
    cx.simulate_click("settings/agents/12/answers/add");
    cx.run_until_parked();
    seat(&mut cx, &props, Some(12));
    cx.host().answer_held::<Query<Identity>>();
    cx.run_until_parked();
    assert!(sent(&cx).is_empty(), "{:?}", sent(&cx));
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
    cx.simulate_click("settings/nav/agents");
    cx.simulate_click("settings/agents/12/rename");
    cx.simulate_input("settings/agents/12/name", "Pager");
    cx.simulate_click("settings/agents/12/rename");
    cx.run_until_parked();
    let lost = view::design::ended(&view::host::Ended::Lost).expect("a lost write is told");
    assert!(says(&cx, "settings/agents/12/rename", "Renaming"));
    assert!(!cx.has_text(&lost));
    heads.send(Head {
        height: 6,
        ..Head::default()
    });
    cx.run_until_parked();
    assert!(cx.has_text(&lost), "{:?}", cx.texts());
}

#[test]
fn a_name_left_as_it_opened_sends_nothing_and_a_refused_one_stays_with_why() {
    let mut cx = fixture("ready", false);
    cx.host().handle::<Submit<Identity>>(|_| {
        Ok(Submitted::Refused {
            frame: [7; 32],
            until: 5,
            refusal: view::host::Error::new("invalid_input", "a name is one line"),
        })
    });
    cx.simulate_click("settings/nav/agents");
    cx.simulate_click("settings/agents/12/rename");
    cx.simulate_click("settings/agents/12/rename");
    cx.run_until_parked();
    assert!(cx.host().requests::<Submit<Identity>>().is_empty());
    assert!(cx.find("settings/agents/12/name").is_none());
    cx.simulate_click("settings/agents/12/rename");
    cx.simulate_input("settings/agents/12/name", "Pager");
    cx.simulate_click("settings/agents/12/rename");
    cx.run_until_parked();
    let typed = cx.field_text("settings/agents/12/name");
    assert_eq!(typed.as_deref(), Some("Pager"));
    let said = "That didn’t go through: a name is one line";
    assert!(cx.has_text(said), "{:?}", cx.texts());
}

#[test]
fn a_rename_that_lands_leaves_the_field_open_for_another_agent() {
    let mut cx = fixture("ready", false);
    cx.host().handle::<Query<Identity>>(|q| {
        Ok(match q {
            identity::Query::Get { number } => {
                identity::Reply::Account(Some(maya(number, "Laptop key")))
            }
            identity::Query::Managed { by: 7, .. } => {
                identity::Reply::Accounts(identity::PageResponse {
                    height: 43,
                    items: vec![scout(), account(13, "Relay", scout().control)],
                    next: None,
                })
            }
            q => known(
                &[
                    (12, identity::Ownership::Owner),
                    (13, identity::Ownership::Owner),
                ],
                q,
            ),
        })
    });
    cx.host().stand::<Identity>().moved();
    cx.run_until_parked();
    cx.simulate_click("settings/nav/agents");
    cx.simulate_click("settings/agents/12/rename");
    cx.simulate_input("settings/agents/12/name", "Pager");
    cx.host().never::<Submit<Identity>>();
    cx.simulate_click("settings/agents/12/rename");
    cx.simulate_click("settings/agents/13/row");
    cx.simulate_click("settings/agents/13/rename");
    cx.simulate_input("settings/agents/13/name", "");
    cx.host()
        .handle::<Submit<Identity>>(|_| Ok(view::testing::applied(Vec::new())));
    cx.host().answer_held::<Submit<Identity>>();
    cx.run_until_parked();
    assert!(
        cx.find("settings/agents/13/name").is_some(),
        "{:?}",
        cx.texts()
    );
    cx.simulate_click("settings/agents/12/row");
    assert!(
        cx.find("settings/agents/12/name").is_none(),
        "{:?}",
        cx.texts()
    );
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
    let mut cx = fixture("ready", false);
    cx.simulate_click("settings/nav/agents");
    cx.simulate_click("settings/agents/connect-row");
    cx.run_until_parked();
    assert_eq!(
        named(&cx, "settings/agents/create/name"),
        pair("Name the new agent", "Agent name")
    );
    cx.simulate_click("settings/agents/12/row");
    cx.simulate_click("settings/agents/12/rename");
    cx.run_until_parked();
    for (key, name, hint) in [
        (
            "settings/agents/key/request",
            "Paste an agent's key request",
            "Agent key request",
        ),
        ("settings/agents/12/name", "Rename Scout", "New name"),
    ] {
        assert_eq!(named(&cx, key), pair(name, hint));
    }
}

#[test]
fn long_host_key_is_truncated_and_non_validator_standing_is_quiet() {
    let mut cx = TestAppContext::new();
    let props = cx.host().stream::<HostSession>();
    let long_key = vec![0x11; 32];
    let long_hex = abi::hex(&long_key);
    meeting::names(&cx, vec![meeting::server("relay.example.org:9100")]);
    cx.host().handle::<Query<Valset>>(|q| {
        Ok(match q {
            valset::Query::Membership { .. } => valset::Reply::Membership(None),
            q => panic!("unexpected query: {q:?}"),
        })
    });
    cx.host().handle::<Query<Identity>>(|q| match q {
        identity::Query::Resolve { .. } => Ok(identity::Reply::Resolved(vec![None])),
        q => Ok(ungoverned(q)),
    });
    cx.set_global(Theme::light());
    cx.host().runs(&[HARNESS]);
    cx.host().fills(agents_trait::NAME, Some(HARNESS));
    cx.open::<Settings>();
    props.send(Session {
        signer: long_hex.clone(),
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
fn a_person_creates_an_agent_and_adds_its_key() {
    let mut cx = fixture("ready", false);
    cx.simulate_click("settings/nav/agents");
    cx.run_until_parked();
    for text in ["Scout", "Active", "account 12 · 0 keys"] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
    cx.host().handle::<Submit<Identity>>(|op| {
        assert_eq!(op, identity::Op::CreateAgent { name: "Bot".into() });
        Ok(view::testing::applied(Vec::new()))
    });
    cx.simulate_click("settings/agents/connect-row");
    cx.simulate_input("settings/agents/create/name", " Bot ");
    cx.simulate_click("settings/agents/create/submit");
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<Submit<Identity>>().len(), 1);

    cx.simulate_click("settings/agents/12/row");
    cx.simulate_input("settings/agents/key/request", "zz");
    cx.simulate_click("settings/agents/key/submit");
    cx.run_until_parked();
    assert!(cx.has_text("That isn’t a key request for one of your agents."));
    let add = identity::Op::AddKey {
        scheme: abi::Scheme::Ed25519,
        label: Some("sandbox".into()),
        consent: identity::Consent {
            key: vec![0x51; 32],
            account: 12,
            expires_at: 500,
            proof: vec![0x52; 64],
        },
    };
    let expected = add.clone();
    cx.host().handle::<Submit<Identity>>(move |op| {
        assert_eq!(op, expected);
        Ok(view::testing::applied(Vec::new()))
    });
    cx.simulate_input("settings/agents/key/request", &abi::hex(&abi::encode(&add)));
    cx.simulate_click("settings/agents/key/submit");
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<Submit<Identity>>().len(), 2);
    assert!(!cx.has_text("That isn’t a key request for one of your agents."));
}

fn scripted(calls: &str) -> identity::Account {
    let identity::Control::Program {
        manager,
        category,
        life,
        ..
    } = scout().control
    else {
        panic!()
    };
    identity::Account {
        control: identity::Control::Program {
            script: Some(identity::Script {
                calls: calls.into(),
                config: "/home/maya/agents/scout.md".into(),
            }),
            manager,
            category,
            life,
        },
        ..scout()
    }
}

fn with_scout(state: &str, agent: identity::Account) -> TestAppContext {
    with_scout_on(state, agent, HARNESS)
}

fn with_scout_on(state: &str, agent: identity::Account, harness_now: &str) -> TestAppContext {
    let (mut cx, props) = seated(state, false);
    cx.host().fills(agents_trait::NAME, Some(harness_now));
    let harness_now = harness_now.to_owned();
    cx.host()
        .handle::<Query<programs::Programs>>(move |q| match q {
            programs::Query::Program(name) => Ok(programs::Reply::Program {
                height: 42,
                entry: (name == "harness" || name == harness_now).then(|| programs::Entry {
                    program: harness_now.clone(),
                    code: abi::BlobId::Sha256([8; 32]),
                    params: Vec::new(),
                }),
            }),
            q => panic!("unexpected programs query: {q:?}"),
        });
    let listed = agent.clone();
    cx.host().handle::<Query<Identity>>(move |q| {
        Ok(match q {
            identity::Query::Get { number } => {
                identity::Reply::Account(Some(maya(number, "Laptop key")))
            }
            identity::Query::Managed { by: 7, .. } => {
                identity::Reply::Accounts(identity::PageResponse {
                    height: 42,
                    items: vec![listed.clone()],
                    next: None,
                })
            }
            q => known(&[(12, identity::Ownership::Owner)], q),
        })
    });
    props.send(Session {
        signer: "abcd".into(),
        account: Some(7),
        chain_id: "garage#0a1b2c3d".into(),
        endpoint: "http://127.0.0.1:19001".into(),
        ..Session::default()
    });
    cx.run_until_parked();
    cx.simulate_click("settings/nav/agents");
    cx.run_until_parked();
    cx
}

#[test]
fn an_agent_run_here_keeps_its_photo_and_opens_its_page() {
    let mut cx = with_scout("ready", scripted(HARNESS));
    let runs = cx.find("settings/agents/12/runs");
    assert!(runs.is_none(), "{:?}", cx.texts());
    for gone in [
        "settings/agents/12/rename",
        "settings/agents/12/suspend",
        "settings/agents/12/revoke",
        "settings/agents/12/answering",
        "settings/agents/12/key/open",
        "settings/agents/12/run",
    ] {
        assert!(cx.find(gone).is_none(), "{gone}: {:?}", cx.texts());
    }
    assert!(cx.has_text("Open its page"), "{:?}", cx.texts());
    cx.simulate_click("settings/agents/12/open");
    assert_eq!(
        cx.host().visited(view::methods::LinkPlace::Here),
        ["duck://garage-0a1b2c3d/@ducktape-industries/harness/12".to_owned()]
    );
}

#[test]
fn an_agent_harness_runs_under_its_new_name_still_opens_in_agents() {
    let renamed = "ducktape-industries/harness";
    let cx = with_scout_on("ready", scripted(renamed), renamed);
    assert!(cx.has_text("Open its page"), "{:?}", cx.texts());
    assert!(
        cx.find("settings/agents/12/rename").is_none(),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn an_external_agent_takes_a_key_and_is_run_here_from_its_row() {
    let mut cx = with_scout("ready", scout());
    for text in ["External", "Add a key…", "Run it here…", "Who it answers"] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
    cx.simulate_click("settings/agents/12/run");
    assert_eq!(
        cx.host().visited(view::methods::LinkPlace::Here),
        ["duck://garage-0a1b2c3d/@ducktape-industries/harness/create/12".to_owned()]
    );
    cx.simulate_click("settings/agents/12/key/open");
    cx.run_until_parked();
    let asks = "On the agent's machine, sign a key request for account 12, then paste it here.";
    assert!(cx.has_text(asks), "{:?}", cx.texts());
    assert!(
        !cx.texts()
            .iter()
            .any(|text| text.contains("Created account")),
        "an agent that already existed: {:?}",
        cx.texts()
    );
}

#[test]
fn an_agent_is_taken_on_only_where_a_program_runs_agents() {
    let mut cx = with_scout("ready", scout());
    let offer = "settings/agents/12/run";
    assert!(cx.find(offer).is_some(), "{:?}", cx.texts());
    cx.host().fills(agents_trait::NAME, None);
    cx.run_until_parked();
    assert!(cx.find(offer).is_none(), "{:?}", cx.texts());
    let key = "settings/agents/12/key/open";
    assert!(cx.find(key).is_some(), "{:?}", cx.texts());
}

#[test]
fn an_agent_another_program_runs_keeps_every_action_in_account() {
    let cx = with_scout("ready", scripted("forge"));
    let runs = cx.find("settings/agents/12/runs");
    assert!(runs.is_none(), "{:?}", cx.texts());
    for kept in [
        "settings/agents/12/rename",
        "settings/agents/12/suspend",
        "settings/agents/12/revoke",
        "settings/agents/12/answering",
        "settings/agents/12/key/open",
    ] {
        assert!(cx.find(kept).is_some(), "{kept}: {:?}", cx.texts());
    }
    for gone in ["settings/agents/12/open", "settings/agents/12/run"] {
        assert!(cx.find(gone).is_none(), "{gone}: {:?}", cx.texts());
    }
}

#[test]
fn a_connected_agent_asks_for_its_key_next() {
    let mut cx = fixture("ready", false);
    cx.simulate_click("settings/nav/agents");
    cx.run_until_parked();
    assert!(cx.has_text("Connect an external agent"), "{:?}", cx.texts());
    cx.host()
        .handle::<Submit<Identity>>(|_| Ok(view::testing::applied(view::methods::encode(&31u64))));
    cx.simulate_click("settings/agents/connect-row");
    cx.simulate_input("settings/agents/create/name", "Pager");
    lists_pager(&cx);
    cx.simulate_click("settings/agents/create/submit");
    cx.run_until_parked();
    let asks = "Created account 31. On the agent's machine, sign a key request for account 31, then paste it here.";
    assert!(cx.has_text(asks), "{:?}", cx.texts());
}

#[test]
fn picking_another_agent_drops_the_key_request_for_the_last() {
    let mut cx = fixture("ready", false);
    cx.simulate_click("settings/nav/agents");
    cx.run_until_parked();
    let why = "Paste the key request the agent's device shows.";
    assert!(cx.has_text(why), "{:?}", cx.texts());
    cx.simulate_click("settings/agents/12/key/open");
    cx.run_until_parked();
    assert!(!cx.has_text(why), "{:?}", cx.texts());
    cx.simulate_click("settings/agents/connect-row");
    cx.simulate_click("settings/agents/12/row");
    cx.run_until_parked();
    assert!(cx.has_text(why), "{:?}", cx.texts());
}

#[test]
fn a_key_is_judged_by_its_own_membership_alone() {
    let cx = fixture("ready", false);
    let asked = cx.host().requests::<Query<Valset>>();
    assert!(!asked.is_empty());
    assert!(
        asked
            .iter()
            .all(|q| matches!(q, valset::Query::Membership { .. })),
        "{asked:?}"
    );
    assert!(cx.has_text("Validator"), "{:?}", cx.texts());
}

#[test]
fn an_agents_account_lists_its_agents_and_creates_one() {
    let mut cx = fixture("scout", false);
    cx.simulate_click("settings/nav/agents");
    cx.run_until_parked();
    for text in ["Relay", "account 13 · 0 keys"] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
    cx.host().handle::<Submit<Identity>>(|op| {
        assert_eq!(op, identity::Op::CreateAgent { name: "Bot".into() });
        Ok(view::testing::applied(Vec::new()))
    });
    cx.simulate_click("settings/agents/connect-row");
    cx.simulate_input("settings/agents/create/name", "Bot");
    cx.simulate_click("settings/agents/create/submit");
    cx.run_until_parked();
    assert_eq!(
        sent(&cx),
        [identity::Op::CreateAgent { name: "Bot".into() }]
    );
}

#[test]
fn a_manager_renames_suspends_and_revokes_an_agent() {
    let mut cx = fixture("ready", false);
    cx.simulate_click("settings/nav/agents");
    cx.run_until_parked();
    let sent = |cx: &TestAppContext| cx.host().requests::<Submit<Identity>>().len();
    assert!(cx.find("settings/agents/12/name").is_none());
    cx.simulate_click("settings/agents/12/rename");
    cx.run_until_parked();
    let Some(wire::Node::Field { value, .. }) = cx.find("settings/agents/12/name") else {
        panic!("the rename field")
    };
    assert_eq!(value, "Scout");
    assert!(says(&cx, "settings/agents/12/rename", "Save"));
    cx.simulate_input("settings/agents/12/name", " ");
    cx.simulate_click("settings/agents/12/rename");
    cx.run_until_parked();
    assert!(
        cx.has_text("Enter the agent's new name."),
        "{:?}",
        cx.texts()
    );
    assert_eq!(sent(&cx), 0);
    cx.host().handle::<Submit<Identity>>(|op| {
        assert_eq!(
            op,
            identity::Op::SetName {
                account: 12,
                name: "Scout II".into()
            }
        );
        Ok(view::testing::applied(Vec::new()))
    });
    cx.simulate_input("settings/agents/12/name", " Scout II ");
    cx.simulate_click("settings/agents/12/rename");
    cx.run_until_parked();
    assert_eq!(sent(&cx), 1);
    assert!(!cx.has_text("Enter the agent's new name."));
    assert!(
        cx.find("settings/agents/12/name").is_none(),
        "a rename that landed closes its field"
    );

    assert!(cx.find("settings/agents/12/suspend").is_some());
    assert!(cx.find("settings/agents/12/resume").is_none());
    cx.host().handle::<Submit<Identity>>(|op| {
        assert_eq!(op, identity::Op::Suspend { account: 12 });
        Ok(view::testing::applied(Vec::new()))
    });
    scout_is(&cx, identity::Life::Suspended { keys: Vec::new() });
    cx.simulate_click("settings/agents/12/suspend");
    cx.run_until_parked();
    assert_eq!(sent(&cx), 2);
    assert!(cx.has_text("Suspended"), "{:?}", cx.texts());
    assert!(cx.find("settings/agents/12/resume").is_some());
    let log = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let logged = log.clone();
    cx.host().handle::<Submit<Identity>>(move |op| {
        logged.borrow_mut().push(op);
        Ok(view::testing::applied(Vec::new()))
    });
    cx.simulate_click("settings/agents/12/resume");
    cx.run_until_parked();
    scout_is(&cx, identity::Life::Revoked);
    cx.simulate_click("settings/agents/12/revoke");
    cx.run_until_parked();
    assert!(
        !cx.has_text("Revoke for good"),
        "the view asks no confirmation of its own: the host does"
    );
    assert_eq!(
        *log.borrow(),
        [
            identity::Op::Resume { account: 12 },
            identity::Op::Revoke { account: 12 },
        ]
    );
    assert!(
        cx.find("settings/agents/12/label").is_none(),
        "a revoked agent leaves the list: {:?}",
        cx.texts()
    );
    for action in ["rename", "suspend", "resume", "revoke"] {
        assert!(cx.find(&format!("settings/agents/12/{action}")).is_none());
    }
}

#[test]
fn an_account_that_moves_is_shown_as_it_now_stands() {
    let mut cx = fixture("ready", false);
    cx.host().handle::<Query<Identity>>(|q| {
        Ok(match q {
            identity::Query::Get { number } => {
                let mut renamed = maya(number, "Laptop key");
                renamed.card.name = "Maya R".into();
                identity::Reply::Account(Some(renamed))
            }
            identity::Query::Managed { .. } => {
                let mut scout = scout();
                scout.control = identity::Control::Program {
                    script: None,
                    manager: 7,
                    category: identity::Category::Agent,
                    life: identity::Life::Suspended { keys: Vec::new() },
                };
                identity::Reply::Accounts(identity::PageResponse {
                    height: 43,
                    items: vec![scout],
                    next: None,
                })
            }
            q => known(&[(12, identity::Ownership::Owner)], q),
        })
    });
    cx.host().stand::<Identity>().moved();
    cx.run_until_parked();
    assert!(cx.has_text("Maya R"), "{:?}", cx.texts());
    cx.simulate_click("settings/nav/agents");
    cx.run_until_parked();
    assert!(
        cx.find("settings/agents/12/resume").is_some(),
        "{:?}",
        cx.texts()
    );
}

fn profile(number: u64, name: &str, kind: identity::Kind) -> identity::Profile {
    identity::Profile {
        number,
        name: name.into(),
        kind,
    }
}

fn person(number: u64, name: &str) -> identity::Profile {
    profile(number, name, identity::Kind::User)
}

fn knows(
    others: &[identity::Profile],
    answers: &[(u64, identity::Ownership)],
    asked: identity::Query,
) -> identity::Reply {
    let agent = |number: u64| {
        let kind = identity::Kind::Program {
            script: None,
            manager: 7,
            category: identity::Category::Agent,
            standing: identity::Standing::Active,
        };
        profile(number, "An agent", kind)
    };
    let answering = answers.iter().map(|(number, answers)| identity::Face {
        answers: Some(answers.clone()),
        ..agent(*number).into()
    });
    let others = others.iter().cloned().chain([policies::ada()]);
    let faces: Vec<identity::Face> = answering.chain(others.map(Into::into)).collect();
    let answer = identity::mock::found(&faces, &asked);
    answer.unwrap_or_else(|| ungoverned(asked))
}

fn known(answers: &[(u64, identity::Ownership)], asked: identity::Query) -> identity::Reply {
    knows(&[], answers, asked)
}

fn lists_pager(cx: &TestAppContext) {
    cx.host().handle::<Query<Identity>>(|q| {
        Ok(match q {
            identity::Query::Get { number } => {
                identity::Reply::Account(Some(maya(number, "Laptop key")))
            }
            identity::Query::Managed { by: 7, .. } => {
                identity::Reply::Accounts(identity::PageResponse {
                    height: 43,
                    items: vec![scout(), account(31, "Pager", scout().control)],
                    next: None,
                })
            }
            q => known(
                &[
                    (12, identity::Ownership::Owner),
                    (31, identity::Ownership::Anyone),
                ],
                q,
            ),
        })
    });
}

type Answers = std::rc::Rc<std::cell::RefCell<identity::Ownership>>;

fn listed(numbers: &[u64]) -> identity::Ownership {
    identity::Ownership::Listed(
        numbers
            .iter()
            .copied()
            .map(identity::Party::Account)
            .collect(),
    )
}

fn answering(ownership: identity::Ownership) -> (TestAppContext, Answers) {
    let mut cx = fixture("ready", false);
    let answers: Answers = std::rc::Rc::new(std::cell::RefCell::new(ownership));
    let read = answers.clone();
    let directory = [
        person(7, "Maya"),
        person(8, "Bob"),
        person(9, "Eve"),
        person(10, "Sam"),
        person(11, "sam"),
        profile(
            13,
            "Gone",
            identity::Kind::Program {
                script: None,
                manager: 7,
                category: identity::Category::Agent,
                standing: identity::Standing::Revoked,
            },
        ),
        profile(3, "forge", identity::Kind::System("forge".into())),
    ];
    cx.host().handle::<Query<Identity>>(move |q| {
        Ok(match q {
            identity::Query::Get { number } => {
                identity::Reply::Account(Some(maya(number, "Laptop key")))
            }
            identity::Query::Managed { by: 7, .. } => {
                identity::Reply::Accounts(identity::PageResponse {
                    height: 42,
                    items: vec![scout()],
                    next: None,
                })
            }
            q => knows(&directory, &[(12, read.borrow().clone())], q),
        })
    });
    let landed = answers.clone();
    cx.host().handle::<Submit<Identity>>(move |op| {
        let mut answers = landed.borrow_mut();
        *answers = match op {
            identity::Op::SetOwnership {
                account: 12,
                ownership,
            } => ownership,
            identity::Op::NarrowTo { account: 12, party } => {
                let mut listed = answers.listed().to_vec();
                listed.push(party);
                identity::Ownership::Listed(listed)
            }
            identity::Op::AnswerParty {
                account: 12,
                party,
                answered,
            } => {
                let mut listed = answers.listed().to_vec();
                listed.retain(|listed| *listed != party);
                listed.extend(answered.then_some(party));
                match listed.is_empty() {
                    true => identity::Ownership::Owner,
                    false => identity::Ownership::Listed(listed),
                }
            }
            op => panic!("unexpected op: {op:?}"),
        };
        Ok(view::testing::applied(Vec::new()))
    });
    cx.host().stand::<Identity>().moved();
    cx.simulate_click("settings/nav/agents");
    cx.run_until_parked();
    (cx, answers)
}

fn picked(cx: &TestAppContext) -> Vec<&'static str> {
    ["manager", "specific", "anyone"]
        .into_iter()
        .filter(|choice| {
            let segment = cx.interactivity(&format!("settings/agents/12/answers/{choice}"));
            segment.aria.toggled == Some(view::Toggled::True)
        })
        .collect()
}

fn sent(cx: &TestAppContext) -> Vec<identity::Op> {
    cx.host().requests::<Submit<Identity>>()
}

fn answers_sent(cx: &TestAppContext) -> Vec<identity::Op> {
    let answers = |op: &identity::Op| {
        matches!(
            op,
            identity::Op::SetOwnership { .. }
                | identity::Op::AnswerParty { .. }
                | identity::Op::NarrowTo { .. }
        )
    };
    sent(cx).into_iter().filter(answers).collect()
}

fn scout_answers(ownership: identity::Ownership) -> identity::Op {
    identity::Op::SetOwnership {
        account: 12,
        ownership,
    }
}

fn scout_answers_to(number: u64, answered: bool) -> identity::Op {
    identity::Op::AnswerParty {
        account: 12,
        party: identity::Party::Account(number),
        answered,
    }
}

const WARNING: &str = "Anyone on the network can tell this agent what to do.";

#[test]
fn an_agent_reads_as_answering_its_manager_some_people_or_anyone() {
    let (cx, _) = answering(identity::Ownership::Owner);
    assert_eq!(picked(&cx), ["manager"]);
    assert!(cx.has_text("Who it answers"), "{:?}", cx.texts());
    assert!(!cx.has_text(WARNING));
    assert!(cx.find("settings/agents/12/answers/people").is_none());

    let (cx, _) = answering(listed(&[8, 9]));
    assert_eq!(picked(&cx), ["specific"]);
    for text in ["Bob", "account 8", "Eve", "account 9"] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
    assert!(says(&cx, "settings/agents/12/answers/add", "Add someone"));
    assert!(cx.find("settings/agents/12/answers/8/remove").is_some());
    assert!(!cx.has_text(WARNING));

    let with_forge = identity::Ownership::Listed(vec![
        identity::Party::Account(8),
        identity::Party::Program("forge".into()),
    ]);
    let (cx, _) = answering(with_forge);
    assert_eq!(picked(&cx), ["specific"]);
    for text in ["Bob", "forge", "program"] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
    assert!(
        cx.find("settings/agents/12/answers/program-forge/remove")
            .is_some()
    );

    let (cx, _) = answering(identity::Ownership::Anyone);
    assert_eq!(picked(&cx), ["anyone"]);
    assert!(cx.has_text(WARNING), "{:?}", cx.texts());
    assert!(cx.find("settings/agents/12/answers/people").is_none());
}

#[test]
fn the_people_agents_answer_are_named_without_reading_everyone() {
    let mut cx = fixture("ready", false);
    let relay = account(
        13,
        "Relay",
        identity::Control::Program {
            script: None,
            manager: 7,
            category: identity::Category::Agent,
            life: identity::Life::Active { keys: Vec::new() },
        },
    );
    cx.host().handle::<Query<Identity>>(move |q| {
        Ok(match q {
            identity::Query::Get { number } => {
                identity::Reply::Account(Some(maya(number, "Laptop key")))
            }
            identity::Query::Managed { by: 7, .. } => {
                identity::Reply::Accounts(identity::PageResponse {
                    height: 42,
                    items: vec![scout(), relay.clone()],
                    next: None,
                })
            }
            q => knows(
                &[person(8, "Bob")],
                &[(12, listed(&[8])), (13, listed(&[8, 9]))],
                q,
            ),
        })
    });
    cx.host().stand::<Identity>().moved();
    cx.simulate_click("settings/nav/agents");
    cx.run_until_parked();
    assert!(cx.has_text("Bob"), "{:?}", cx.texts());
    cx.simulate_click("settings/agents/13/row");
    cx.run_until_parked();
    for text in ["Ada", "account 9"] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
    let asked = cx.host().requests::<Query<Identity>>();
    let everyone = |query: &identity::Query| {
        matches!(
            query,
            identity::Query::List { .. } | identity::Query::Narrowed { .. }
        )
    };
    assert!(!asked.iter().any(everyone), "{asked:?}");
}

#[test]
fn only_me_and_anyone_each_take_one_press() {
    let (mut cx, answers) = answering(identity::Ownership::Owner);
    cx.simulate_click("settings/agents/12/answers/anyone");
    cx.run_until_parked();
    assert_eq!(*answers.borrow(), identity::Ownership::Anyone);
    assert_eq!(picked(&cx), ["anyone"]);
    assert!(cx.has_text(WARNING), "{:?}", cx.texts());

    cx.simulate_click("settings/agents/12/answers/manager");
    cx.run_until_parked();
    assert_eq!(picked(&cx), ["manager"]);
    assert!(!cx.has_text(WARNING));
    cx.simulate_click("settings/agents/12/answers/manager");
    cx.run_until_parked();
    assert_eq!(
        answers_sent(&cx),
        [
            scout_answers(identity::Ownership::Anyone),
            scout_answers(identity::Ownership::Owner),
        ],
        "the choice it already has sends nothing"
    );
}

#[test]
fn specific_people_are_added_by_name_or_number_and_removed() {
    let (mut cx, answers) = answering(identity::Ownership::Owner);
    cx.simulate_click("settings/agents/12/answers/specific");
    cx.run_until_parked();
    assert_eq!(picked(&cx), ["specific"]);
    assert!(cx.has_text("Add people by name or account number, or a program by its name."));
    assert!(answers_sent(&cx).is_empty(), "nobody is on the list yet");

    cx.simulate_input("settings/agents/12/answers/name", " bob ");
    cx.simulate_click("settings/agents/12/answers/add");
    cx.run_until_parked();
    assert_eq!(*answers.borrow(), listed(&[8]));
    assert!(cx.has_text("account 8"), "{:?}", cx.texts());

    cx.simulate_input("settings/agents/12/answers/name", "Forge");
    cx.simulate_click("settings/agents/12/answers/add");
    cx.run_until_parked();
    let forge = identity::Party::Program("forge".into());
    assert_eq!(
        *answers.borrow(),
        identity::Ownership::Listed(vec![identity::Party::Account(8), forge.clone()]),
        "a program's own account adds the program"
    );

    cx.simulate_input("settings/agents/12/answers/name", "#9");
    cx.simulate_submit("settings/agents/12/answers/name");
    cx.run_until_parked();
    assert_eq!(
        *answers.borrow(),
        identity::Ownership::Listed(vec![
            identity::Party::Account(8),
            forge.clone(),
            identity::Party::Account(9)
        ])
    );
    assert!(cx.has_text("Eve"), "{:?}", cx.texts());

    for (typed, problem) in [
        ("Nobody", "No account or program has that name or number."),
        ("#99", "No account or program has that name or number."),
        (
            "Sam",
            "More than one account has that name. Add it by its number.",
        ),
        ("", "Enter a name, an account number or a program."),
    ] {
        cx.simulate_input("settings/agents/12/answers/name", typed);
        cx.simulate_click("settings/agents/12/answers/add");
        cx.run_until_parked();
        assert!(cx.has_text(problem), "{typed}: {:?}", cx.texts());
        assert!(cx.find("settings/agents/12/answers/refused").is_some());
    }
    assert_eq!(answers_sent(&cx).len(), 3);

    cx.simulate_click("settings/agents/12/answers/8/remove");
    cx.run_until_parked();
    assert_eq!(
        *answers.borrow(),
        identity::Ownership::Listed(vec![forge.clone(), identity::Party::Account(9)])
    );
    cx.simulate_click("settings/agents/12/answers/program-forge/remove");
    cx.run_until_parked();
    assert_eq!(*answers.borrow(), listed(&[9]));
    assert!(!cx.has_text("account 8"), "{:?}", cx.texts());
    assert!(cx.find("settings/agents/12/answers/refused").is_none());
}

#[test]
fn an_agents_people_change_one_at_a_time_whoever_else_changed_them_meanwhile() {
    let (mut cx, answers) = answering(listed(&[8]));
    cx.simulate_click("settings/agents/12/answers/add");
    cx.host().never::<Query<Identity>>();
    cx.simulate_input("settings/agents/12/answers/name", "#9");
    cx.simulate_click("settings/agents/12/answers/add");
    cx.run_until_parked();
    *answers.borrow_mut() = identity::Ownership::Owner;
    let sent = answers_sent(&cx);
    assert!(sent.is_empty(), "nobody is found yet");
    respond(&cx);
    cx.host().answer_held::<Query<Identity>>();
    cx.run_until_parked();
    assert_eq!(answers_sent(&cx), [scout_answers_to(9, true)]);
    assert_eq!(*answers.borrow(), listed(&[9]), "account 8 stays taken off");
}

#[test]
fn naming_one_person_narrows_an_agent_that_answers_anyone() {
    let (mut cx, answers) = answering(identity::Ownership::Anyone);
    cx.simulate_click("settings/agents/12/answers/specific");
    cx.simulate_input("settings/agents/12/answers/name", "#9");
    cx.simulate_click("settings/agents/12/answers/add");
    cx.run_until_parked();
    let narrowed = identity::Op::NarrowTo {
        account: 12,
        party: identity::Party::Account(9),
    };
    assert_eq!(answers_sent(&cx), [narrowed]);
    assert_eq!(*answers.borrow(), listed(&[9]));
}

fn typed(cx: &TestAppContext) -> &str {
    let Some(wire::Node::Field { value, .. }) = cx.find("settings/agents/12/answers/name") else {
        panic!("the person field: {:?}", cx.texts())
    };
    value
}

#[test]
fn a_person_typed_goes_with_a_choice_that_lands() {
    let (mut cx, _) = answering(listed(&[8]));
    cx.simulate_click("settings/agents/12/answers/add");
    cx.simulate_input("settings/agents/12/answers/name", "Sam");
    cx.simulate_click("settings/agents/12/answers/anyone");
    cx.run_until_parked();
    cx.simulate_click("settings/agents/12/answers/specific");
    assert_eq!(typed(&cx), "");

    cx.simulate_input("settings/agents/12/answers/name", "Eve");
    cx.host()
        .refuse::<Submit<Identity>>("unauthorized", "account 7 does not manage account 12");
    cx.simulate_click("settings/agents/12/answers/manager");
    cx.run_until_parked();
    cx.simulate_click("settings/agents/12/answers/specific");
    assert_eq!(typed(&cx), "Eve");
}

#[test]
fn a_landed_remove_takes_a_refused_choices_sentence() {
    let (mut cx, _) = answering(listed(&[8, 9]));
    cx.host()
        .refuse::<Submit<Identity>>("unauthorized", "account 7 does not manage account 12");
    cx.simulate_click("settings/agents/12/answers/anyone");
    cx.run_until_parked();
    let refused = "That didn’t go through: account 7 does not manage account 12";
    assert!(cx.has_text(refused));
    cx.host()
        .handle::<Submit<Identity>>(|_| Ok(view::testing::applied(Vec::new())));
    cx.simulate_click("settings/agents/12/answers/8/remove");
    cx.run_until_parked();
    assert!(!cx.has_text(refused), "{:?}", cx.texts());
}

#[test]
fn a_refused_choice_shows_in_its_agents_row() {
    let (mut cx, answers) = answering(identity::Ownership::Owner);
    cx.host()
        .refuse::<Submit<Identity>>("unauthorized", "account 7 does not manage account 12");
    cx.simulate_click("settings/agents/12/answers/anyone");
    cx.run_until_parked();
    assert_eq!(*answers.borrow(), identity::Ownership::Owner);
    assert_eq!(picked(&cx), ["manager"]);
    assert!(!cx.has_text(WARNING));
    let Some(refusal) = cx.find("settings/agents/12/answers/refused") else {
        panic!("the refusal sits in Scout's row: {:?}", cx.texts());
    };
    assert!(
        format!("{refusal:?}").contains("account 7 does not manage account 12"),
        "{refusal:?}"
    );
    assert!(cx.has_text("That didn’t go through: account 7 does not manage account 12"));
}

#[test]
fn a_revoked_account_is_found_by_its_number_alone_and_reads_as_revoked_once_listed() {
    let (mut cx, answers) = answering(identity::Ownership::Owner);
    cx.simulate_click("settings/agents/12/answers/specific");
    cx.run_until_parked();
    cx.simulate_input("settings/agents/12/answers/name", "Gone");
    cx.simulate_click("settings/agents/12/answers/add");
    cx.run_until_parked();
    assert!(
        cx.has_text("No account or program has that name or number."),
        "{:?}",
        cx.texts()
    );
    assert!(answers_sent(&cx).is_empty());
    cx.simulate_input("settings/agents/12/answers/name", "#13");
    cx.simulate_click("settings/agents/12/answers/add");
    cx.run_until_parked();
    assert_eq!(*answers.borrow(), listed(&[13]));

    let (cx, _) = answering(listed(&[13]));
    assert!(cx.has_text("Gone (revoked)"), "{:?}", cx.texts());
    assert!(cx.find("settings/agents/12/answers/13/remove").is_some());
}
