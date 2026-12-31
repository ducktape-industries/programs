//! Agents on a phone (`ui/phone/`): the root, an agent and its setup's pages, a conversation
//! and its usage page, the sheets each page opens from its title row, Back through all of it, and
//! the sweep that holds every frame to the touch ladder at 360, 390 and 430. The fixtures are the
//! desktop's (`super`): the same network.
use super::*;

fn phone(net: Net, me: u64) -> (TestAppContext, Shared) {
    phone_wearing(net, me, |_| {})
}

fn phone_wearing(net: Net, me: u64, dress: fn(&mut Agents)) -> (TestAppContext, Shared) {
    let (mut cx, shared) = seated_wearing(net, me, dress);
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    (cx, shared)
}

fn tap(cx: &mut TestAppContext, taps: &[&str]) {
    for key in taps {
        cx.simulate_click(key);
        cx.run_until_parked();
    }
}

#[test]
fn the_root_lists_the_agents_with_their_state_then_what_else_the_view_holds() {
    let (cx, _) = phone(Net::default(), EDDY);
    for text in [
        "Agents",
        "garage",
        "My agents",
        "Pager",
        "Runs elsewhere",
        "Scout",
        "Working",
        &format!("in #general · waiting for the model {}", since()),
        "5m",
        "Other agents",
        "Atlas",
        "More",
        "Create an agent",
        "To talk to an agent, mention it or send it a DM in Chat.",
    ] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
    assert!(
        cx.find("agents-page-account").is_some(),
        "the root leads with the reader"
    );
    assert_eq!(
        cx.back_handler(),
        None,
        "at the root Back leaves the program"
    );
}

#[test]
fn an_empty_network_says_so_and_offers_create() {
    let net = Net {
        accounts: vec![person(EDDY, "Eddy")],
        setups: Vec::new(),
        threads: Vec::new(),
        ..Net::default()
    };
    let (mut cx, _) = phone_wearing(net, EDDY, work::by_work);
    assert!(cx.has_text("No agents yet"), "{:?}", cx.texts());
    tap(&mut cx, &["agents-empty-create"]);
    assert!(cx.find("create-page-back").is_some(), "{:?}", cx.texts());
    assert!(cx.find("create-name").is_some());
    cx.simulate_back();
    cx.run_until_parked();
    assert!(cx.find("agents-work-page").is_some(), "{:?}", cx.texts());
}

#[test]
fn an_agent_page_says_the_name_once_and_leads_with_what_the_agent_is_at() {
    let (mut cx, _) = phone(Net::default(), EDDY);
    tap(&mut cx, &["agent-12", "agent-tab-conversations"]);
    let named = cx.texts().iter().filter(|text| *text == "Scout").count();
    assert_eq!(named, 1, "{:?}", cx.texts());
    assert!(cx.find("agent-state").is_some(), "{:?}", cx.texts());
}

#[test]
fn an_agent_page_says_what_it_does_and_opens_each_part_of_its_setup() {
    let (mut cx, _) = phone(Net::default(), EDDY);
    tap(&mut cx, &["agent-12", "agent-tab-conversations"]);
    for text in [
        "account 12 · managed by Eddy",
        &format!("In #general · waiting for the model {}", since()),
        "claude-sonnet-5-5 · 3 tools",
        "Send a DM",
        "Conversations",
        "#general · 7",
        "Working now",
        "Setup",
    ] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
    tap(&mut cx, &["agent-tab-setup"]);
    for text in [
        "Model, thinking, tools",
        "claude-sonnet-5-5 · model's default · 3 tools",
        "Configuration file",
        "/home/Eddy/agents/scout.md · only Eddy may change it",
        "System prompt",
        "1 line · “You are Scout.”",
    ] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
    assert!(!cx.has_text("#release · 3"));
    tap(
        &mut cx,
        &["agent-tab-conversations", "agent-sessions-closed"],
    );
    assert!(cx.has_text("#release · 3"), "{:?}", cx.texts());
    assert!(cx.back_handler().is_some());
    tap(&mut cx, &["agent-tab-setup", "agent-part-model"]);
    for text in [
        "Model",
        "claude-sonnet-5-5",
        "Anthropic · 1 account ready",
        "4,096 tokens",
        "Thinking",
        "Model's default",
        "Configured",
        "Ready",
        "Edit front matter",
        "forge_log",
        "writes as Scout",
        "runs on a computer",
    ] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
    cx.simulate_back();
    cx.run_until_parked();
    tap(&mut cx, &["agent-tab-setup", "agent-part-prompt"]);
    assert!(cx.has_text("You are Scout."), "{:?}", cx.texts());
    cx.simulate_back();
    cx.run_until_parked();
    tap(&mut cx, &["agent-tab-setup", "agent-part-file"]);
    assert!(cx.has_text("Only Eddy may change it"), "{:?}", cx.texts());
    cx.simulate_back();
    cx.run_until_parked();
    assert!(cx.has_text("Conversations · 1"), "{:?}", cx.texts());
    cx.simulate_back();
    cx.run_until_parked();
    assert!(cx.has_text("My agents"), "{:?}", cx.texts());
    assert_eq!(cx.back_handler(), None);
}

#[test]
fn the_managers_sheet_edits_starts_forks_and_takes_back() {
    let (mut cx, _) = phone(Net::default(), EDDY);
    cx.host()
        .handle::<Submit<harness::Harness>>(|_| Ok(applied(view::methods::encode(&11u64))));
    identity_takes(&cx);
    tap(&mut cx, &["agent-12", "agent-actions"]);
    for text in [
        "manager actions",
        "Edit configuration",
        "New conversation",
        "starts from nothing",
        "Fork",
        "keeps the current context",
        "Stop running it here",
        "It stops answering. Its conversations and its configuration file stay.",
    ] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
    cx.simulate_back();
    cx.run_until_parked();
    assert!(cx.find("agent-sheet").is_none());
    assert!(cx.has_text("Conversations"), "{:?}", cx.texts());

    tap(&mut cx, &["agent-actions", "agent-sheet-new"]);
    tap(&mut cx, &["agent-actions", "agent-sheet-fork"]);
    assert_eq!(
        cx.host().requests::<Submit<harness::Harness>>(),
        [
            harness::Op::NewThread { agent: SCOUT },
            harness::Op::ForkThread { agent: SCOUT }
        ]
    );
    tap(&mut cx, &["agent-actions", "agent-sheet-remove"]);
    assert_eq!(
        cx.host().requests::<Submit<Identity>>(),
        [taken_back(SCOUT)]
    );
    assert!(cx.has_text("My agents"), "{:?}", cx.texts());

    let (mut cx, _) = phone(Net::default(), ADA);
    tap(&mut cx, &["agent-12"]);
    assert!(cx.find("agent-actions").is_none());
}

#[test]
fn the_agent_sheet_renames_suspends_and_revokes_for_its_manager() {
    let (mut cx, _) = phone(Net::default(), EDDY);
    identity_takes(&cx);
    tap(
        &mut cx,
        &["agent-12", "agent-actions", "agent-sheet-rename"],
    );
    assert!(cx.has_text("Rename Scout"), "{:?}", cx.texts());
    cx.simulate_input("agent-rename-name", "Scout II");
    tap(&mut cx, &["agent-rename-save"]);
    tap(&mut cx, &["agent-actions", "agent-sheet-suspend"]);
    tap(&mut cx, &["agent-actions", "agent-sheet-revoke"]);
    assert!(cx.find("agent-sheet").is_none(), "{:?}", cx.texts());
    assert_eq!(
        cx.host().requests::<Submit<Identity>>(),
        [
            identity_role::Op::SetName {
                account: SCOUT,
                name: "Scout II".into()
            },
            identity_role::Op::Pause {
                account: SCOUT,
                paused: true
            },
            identity_role::Op::RevokeMany {
                accounts: vec![SCOUT]
            },
        ]
    );
}

#[test]
fn an_act_from_the_sheet_is_seen_on_its_way() {
    let (mut cx, _) = phone(Net::default(), EDDY);
    cx.host().never::<Submit<Identity>>();
    tap(
        &mut cx,
        &["agent-12", "agent-actions", "agent-sheet-suspend"],
    );
    let is_seen = |cx: &TestAppContext| {
        assert!(cx.find("agent-sheet").is_none(), "{:?}", cx.texts());
        assert!(cx.has_text("Suspending Scout"), "{:?}", cx.texts());
        assert!(cx.lies_over_content("agents-doing"));
        let whole_tabs = Some(view::design::TOUCH.strip.into());
        assert_eq!(cx.style("agents-doing").min_size.height, whole_tabs);
    };
    is_seen(&cx);
    tap(&mut cx, &["agent-actions", "agent-sheet-new"]);
    is_seen(&cx);
}

#[test]
fn a_rename_with_no_name_is_said_where_the_name_goes() {
    let (mut cx, _) = phone(Net::default(), EDDY);
    tap(
        &mut cx,
        &["agent-12", "agent-actions", "agent-sheet-rename"],
    );
    cx.simulate_input("agent-rename-name", "  ");
    tap(&mut cx, &["agent-rename-save"]);
    assert!(cx.has_text("Name the agent."), "{:?}", cx.texts());
    assert!(cx.find("agents-notice").is_none(), "{:?}", cx.texts());
    cx.simulate_input("agent-rename-name", "Scout II");
    cx.run_until_parked();
    assert!(!cx.has_text("Name the agent."), "{:?}", cx.texts());
}

#[test]
fn a_step_says_which_of_the_record_it_is_once_it_is_unfolded() {
    let (mut cx, _) = phone(Net::default(), EDDY);
    opens_the_conversation(&mut cx);
    for text in ["Reading the deploy log first.", "Forge log"] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
    assert_eq!(
        cx.host().requests::<HostTitle>().last().map(String::as_str),
        Some("#general · 7")
    );
    assert!(cx.find("step-2-1-meta").is_none(), "{:?}", cx.texts());
    tap(&mut cx, &["step-2-1-press", "step-2-1-meta"]);
    let which = format!(
        "#2 · Explorer 9,002 · {} · snapshot abababababab",
        design::date(1_760_000_002_000)
    );
    assert_eq!(cx.host().requests::<ClipboardWrite>(), [which]);
    tap(&mut cx, &["step-2-1-press"]);
    assert!(cx.find("step-2-1-meta").is_none(), "{:?}", cx.texts());
}

#[test]
fn the_usage_page_asks_as_it_opens_and_not_again_until_a_turn() {
    let (mut cx, _) = phone(Net::default(), EDDY);
    let asked = |cx: &TestAppContext| {
        let asked = cx.host().requests::<Query<harness::Harness>>();
        let of_context = |query: &&harness::Query| matches!(query, harness::Query::Context { .. });
        let of_frames =
            |query: &&harness::Query| matches!(query, harness::Query::FramesFrom { .. });
        (
            asked.iter().filter(of_context).count(),
            asked.iter().filter(of_frames).count(),
        )
    };
    tap(
        &mut cx,
        &["agent-12", "agent-tab-conversations", "thread-7"],
    );
    for each_is_asked in [1, 0] {
        tap(&mut cx, &["thread-actions"]);
        let (contexts, frames) = asked(&cx);
        tap(&mut cx, &["thread-sheet-usage"]);
        let of_its_page = (contexts + each_is_asked, frames + each_is_asked);
        assert_eq!(asked(&cx), of_its_page);
        cx.simulate_back();
        cx.run_until_parked();
    }
}

#[test]
fn a_conversation_nobody_counted_says_so_on_its_sheet_and_its_usage_page() {
    let mut net = Net::default();
    net.threads[0].last_stop = Some(Stop::EndTurn);
    for (_, frame) in &mut net.frames {
        if let Body::Turn { usage, .. } = &mut frame.body {
            *usage = Usage::default();
        }
    }
    let (mut cx, _) = phone(net, EDDY);
    tap(
        &mut cx,
        &[
            "agent-12",
            "agent-tab-conversations",
            "thread-7",
            "thread-actions",
        ],
    );
    assert!(cx.has_text("tokens not recorded"), "{:?}", cx.texts());
    assert!(!cx.has_text("0 tokens"), "{:?}", cx.texts());
    tap(&mut cx, &["thread-sheet-usage"]);
    assert!(cx.has_text("tokens not recorded"), "{:?}", cx.texts());
    let none = "input 0 · output 0 · cache read 0 · cache write 0 · all 0";
    assert!(!cx.has_text(none), "{:?}", cx.texts());
}

#[test]
fn the_conversation_sheet_copies_its_link_opens_its_usage_and_closes_on_a_second_press() {
    let (mut cx, _) = phone(Net::default(), EDDY);
    cx.host()
        .handle::<Submit<harness::Harness>>(|_| Ok(applied(Vec::new())));
    tap(
        &mut cx,
        &[
            "agent-12",
            "agent-tab-conversations",
            "thread-7",
            "thread-actions",
        ],
    );
    for text in [
        "Open in chat",
        "Copy link",
        "Usage and context",
        "39,926 tokens",
        "Close conversation",
    ] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
    tap(&mut cx, &["thread-sheet-copy"]);
    assert_eq!(
        cx.host().requests::<ClipboardWrite>(),
        ["duck://garage-0a1b2c3d/@ducktape-industries/harness/12/chat/general"]
    );
    tap(&mut cx, &["thread-sheet-usage"]);
    let turn = format!("#2 · {}", view::design::clock(post(2, "").time));
    for text in [
        "Usage and context",
        "72,140 / 200,000 tokens · 36%",
        "input 1,204 · output 312 · cache read 38,410 · cache write 0 · all 39,926",
        "0 summaries",
        "Turns in the last 200 frames",
        turn.as_str(),
    ] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
    cx.simulate_back();
    cx.run_until_parked();
    tap(&mut cx, &["thread-actions", "thread-sheet-close"]);
    assert!(
        cx.has_text("Close this conversation? It is the agent's current one, so the next message to the agent opens a new conversation with fresh context."),
        "{:?}",
        cx.texts()
    );
    assert!(cx.host().requests::<Submit<harness::Harness>>().is_empty());
    tap(&mut cx, &["thread-close-confirm"]);
    assert_eq!(
        cx.host().requests::<Submit<harness::Harness>>(),
        [harness::Op::Close { thread: 7 }]
    );
}

#[test]
fn a_busy_conversation_on_a_phone_is_working_and_shows_what_waits() {
    let mut net = Net::default();
    net.threads[0].held = 2;
    net.held = vec![(
        7,
        Body::Post {
            author: Principal::Account(ADA),
            text: "Is the rollback done?\nmore".into(),
        },
    )];
    let (mut cx, _) = phone(net, EDDY);
    opens_the_conversation(&mut cx);
    opens_its_usage(&mut cx);
    for text in [
        "Working",
        "Waiting for the model · 2 messages waiting",
        "Waiting · they follow when the turn ends",
        "Ada",
        "Is the rollback done?",
        "and 1 more",
    ] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
    assert!(!cx.has_text("Stuck"), "{:?}", cx.texts());
}

#[test]
fn a_missing_account_and_a_refused_read_say_so_on_a_phone() {
    let net = Net {
        serving: Vec::new(),
        ..Net::default()
    };
    let (mut cx, _) = phone(net, EDDY);
    tap(&mut cx, &["agent-12"]);
    assert!(cx.has_text("Can't answer"), "{:?}", cx.texts());
    assert!(
        cx.has_text(&words::unserved_words(&read::Unserved::NoAccount(
            "Anthropic".into()
        ))),
        "{:?}",
        cx.texts()
    );
    tap(&mut cx, &["agent-unserved-models"]);
    assert_eq!(cx.host().visited(LinkPlace::Here), [MODELS]);

    let (mut cx, _) = phone(Net::default(), EDDY);
    cx.host()
        .refuse::<Query<harness::Harness>>("unavailable", "query timed out");
    tap(&mut cx, &["agent-12"]);
    assert!(cx.find("agent-refused").is_some(), "{:?}", cx.texts());
}

#[test]
fn the_root_holds_no_model_accounts() {
    let (cx, _) = phone(Net::default(), EDDY);
    assert!(cx.find("agents-create").is_some(), "{:?}", cx.texts());
    assert!(cx.find("agents-accounts").is_none(), "{:?}", cx.texts());
    assert!(!cx.has_text("Model accounts"), "{:?}", cx.texts());
}

#[test]
fn the_create_form_is_one_page_and_a_refused_create_keeps_nothing() {
    let (mut cx, _) = phone(Net::default(), EDDY);
    identity_takes(&cx);
    cx.host()
        .refuse::<Submit<files_trait::Asked>>("stale", "the file changed since the base snapshot");
    tap(&mut cx, &["agents-create"]);
    assert!(
        cx.has_text("one confirmation makes its account and its file"),
        "{:?}",
        cx.texts()
    );
    cx.simulate_input("create-name", "Rover");
    fill(&mut cx);
    tap(&mut cx, &["create-next"]);
    assert!(
        cx.has_text("That didn’t go through: the file changed since the base snapshot"),
        "{:?}",
        cx.texts()
    );
    assert!(cx.has_text("Create"), "{:?}", cx.texts());
}

#[test]
fn sweep() {
    let (mut cx, _) = phone(Net::default(), EDDY);
    view::testing::sweep(&mut cx, |cx| {
        assert_eq!(cx.back_handler(), None);
        tap(cx, &["agent-12", "agent-actions"]);
        cx.simulate_back();
        tap(cx, &["agent-tab-setup", "agent-part-model", "setup-edit"]);
        cx.simulate_back();
        tap(
            cx,
            &["agent-tab-conversations", "thread-7", "thread-actions"],
        );
        cx.simulate_back();
        tap(cx, &["step-2-1-press"]);
        tap(cx, &["payload-step-2-1-back"]);
        cx.simulate_back();
        tap(
            cx,
            &[
                "record-picks",
                "record-pick-messages",
                "record-picks",
                "record-pick-failed",
            ],
        );
        tap(cx, &["conversation-tab-progress"]);
        tap(cx, &["thread-actions", "thread-sheet-usage"]);
        cx.simulate_back();
        cx.simulate_back();
        cx.simulate_back();
        cx.run_until_parked();
        tap(cx, &["agents-create"]);
        cx.simulate_back();
        cx.run_until_parked();
        assert_eq!(cx.back_handler(), None);
    });
}

#[test]
fn work_under_way_and_all_it_unfolds_to_fit_a_finger() {
    let opened = conversation::listed(conversation::under_way(), true);
    let (mut cx, _) = opened;
    view::testing::sweep(&mut cx, |cx| {
        tap(cx, &[conversation::ITS_ROW]);
        for press in ["moment-line-1-press", "moment-line-1-steps"] {
            tap(cx, &[press]);
        }
        cx.simulate_back();
        cx.run_until_parked();
        tap(cx, &["moment-line-1-press"]);
        cx.simulate_back();
        cx.run_until_parked();
    });
}

#[test]
fn a_revoked_agents_pages_ask_nobody_for_a_model_on_a_phone() {
    let net = Net {
        serving: Vec::new(),
        ..Net::default()
    };
    let (mut cx, _) = phone(super::revoked::revoke_in(net, SCOUT), EDDY);
    tap(&mut cx, &["agents-revoked", "agent-12"]);
    assert!(cx.find("agent-unserved").is_none(), "{:?}", cx.texts());
    tap(&mut cx, &["agent-tab-setup", "agent-part-model"]);
    assert!(cx.find("setup-edit").is_none(), "{:?}", cx.texts());
    assert!(!cx.has_text("Anthropic · 0 accounts ready"));
    assert!(cx.has_text("Anthropic"), "{:?}", cx.texts());
}

#[test]
fn the_root_folds_a_revoked_agent_away_until_it_is_opened() {
    let (mut cx, _) = phone(super::revoked::revoke_in(Net::default(), ATLAS), EDDY);
    assert!(cx.find("agent-12").is_some(), "{:?}", cx.texts());
    assert!(cx.find("agent-24").is_none(), "{:?}", cx.texts());
    assert!(!cx.has_text("Other agents"), "{:?}", cx.texts());
    tap(&mut cx, &["agents-revoked"]);
    assert!(cx.find("agent-24").is_some(), "{:?}", cx.texts());

    let (cx, _) = phone(Net::default(), EDDY);
    assert!(cx.find("agents-revoked").is_none(), "{:?}", cx.texts());
}

#[test]
fn the_metrics_tab_reads_the_figures_and_a_row_opens_its_calls() {
    let (mut cx, _) = phone(Net::default(), EDDY);
    tap(&mut cx, &["agent-12"]);
    for text in ["Tokens", "117", "Failure rate", "reported-model"] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
    tap(&mut cx, &["usage-models-0"]);
    let called = written(&cx, "usage-call-1");
    assert_eq!(
        called[0], "Model response · reported-model",
        "its name leads"
    );
    let cut = cx.cut();
    assert!(!cut.contains(&called[0]), "{cut:?}");
    tap(&mut cx, &["usage-call-1"]);
    assert!(
        cx.has_text("100 input · 10 output · 5 cache read · 2 cache write · 2 tool calls asked"),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn an_agent_a_link_landed_on_names_the_agents_and_shows_them_in_a_visit_of_its_own() {
    use view::methods::{HostNavigate, Navigation};
    let (mut cx, _) = phone(Net::default(), EDDY);
    cx.host().stream::<HostRoute>().send(SCOUT.to_string());
    cx.run_until_parked();
    let way = format!("{:?}", cx.node("agent-page-list"));
    assert!(way.contains("Agents"), "{way}");
    tap(&mut cx, &["agent-page-list"]);
    assert!(cx.find("agent-12").is_some(), "{:?}", cx.texts());
    let steps = cx.host().requests::<HostNavigate>();
    assert_eq!(steps.last(), Some(&Navigation::Visit(Vec::new())));
    tap(&mut cx, &["agent-12"]);
    assert!(
        cx.find("agent-page-list").is_none(),
        "Back leads there from an agent opened there"
    );
}

#[test]
fn all_the_conversations_of_an_agent_a_link_opened_name_the_agents_from_their_first_drawing() {
    let (mut cx, _) = phone_wearing(work::working(), EDDY, work::by_work);
    cx.host().stream::<view::methods::HostBefore>().send(false);
    cx.host().stream::<HostRoute>().send(SCOUT.to_string());
    cx.run_until_parked();
    assert!(cx.find("agent-page-list").is_none(), "nothing is before it");
    tap(&mut cx, &["agent-conversations"]);
    assert!(
        cx.find("agent-page-list").is_some(),
        "one page more is before it, whatever the host has said by now: {:?}",
        cx.texts()
    );
}

#[test]
fn a_part_of_an_agents_setup_is_a_page_the_window_returns_to() {
    use view::methods::{HostNavigate, HostReturn, Navigation};
    let (mut cx, _) = phone(Net::default(), EDDY);
    tap(&mut cx, &["agent-12"]);
    cx.simulate_turn("agent-tab-setup");
    tap(&mut cx, &["agent-part-prompt"]);
    let named = |cx: &TestAppContext| cx.host().requests::<HostNavigate>().pop();
    let prompt = "part/12/prompt";
    assert_eq!(named(&cx), Some(Navigation::Visit(prompt.into())));
    let is_the_prompt = |cx: &TestAppContext| cx.find("agent-part-prompt").is_none();
    assert!(is_the_prompt(&cx), "{:?}", cx.texts());
    for (place, stands_on_the_part) in [("12", false), (prompt, true)] {
        cx.host().stream::<HostReturn>().send(place.into());
        cx.run_until_parked();
        assert_eq!(named(&cx), Some(Navigation::Replace(place.into())));
        assert_eq!(is_the_prompt(&cx), stands_on_the_part, "{:?}", cx.texts());
    }
}

#[test]
fn every_tab_of_a_look_is_its_root_and_each_page_past_it_a_place_of_its_own() {
    use view::methods::{HostNavigate, HostReturn, Navigation};
    let (mut cx, _) = phone_wearing(Net::default(), EDDY, work::by_work);
    let steps = |cx: &TestAppContext| cx.host().requests::<HostNavigate>();
    assert!(cx.find("agents-work-page").is_some(), "{:?}", cx.texts());
    assert_eq!(steps(&cx), [], "it opens on its root");
    for tab in ["agents-tab-stats", "agents-tab-agents"] {
        cx.simulate_turn(tab);
    }
    tap(&mut cx, &["agents-create"]);
    assert_eq!(steps(&cx).last(), Some(&Navigation::Visit("create".into())));
    let returns = cx.host().stream::<HostReturn>();
    for (place, page, shows) in [
        ("", "", "agent-12"),
        ("create", "create", "create-next"),
        ("agents", "", "agent-12"),
    ] {
        returns.send(place.into());
        cx.run_until_parked();
        assert!(cx.find(shows).is_some(), "{place}: {:?}", cx.texts());
        assert_eq!(steps(&cx).last(), Some(&Navigation::Replace(page.into())));
    }
}

const WORK_LINK: &str = "12/chat/general";

fn opened_unread(net: Net, link: &str) -> (TestAppContext, Shared) {
    let (mut cx, shared) = seated_in(TestAppContext::new(), net, EDDY, |cx| {
        cx.simulate_touch(true);
        cx.open::<Agents>();
    });
    cx.simulate_resize(390., 844.);
    cx.host().stream::<HostRoute>().send(link.into());
    cx.run_until_parked();
    (cx, shared)
}

fn drawn(cx: &TestAppContext) -> (&'static str, Option<u32>) {
    let pages = [
        "agents-page",
        "agents-link-page",
        "conversation-page",
        "agent-page",
    ];
    let mut drawn = pages.into_iter().filter(|page| cx.find(page).is_some());
    let page = drawn.next().expect("a page");
    assert_eq!(drawn.next(), None, "one page at a time");
    (page, cx.interactivity(page).page)
}

#[test]
fn a_conversation_a_link_opens_comes_in_once_and_is_looked_up_where_it_stands() {
    use view::methods::{HostNavigate, Navigation};
    let held = Net {
        holds: Some(|_| true),
        ..Net::default()
    };
    let (mut cx, net) = opened_unread(held, WORK_LINK);
    let steps = |cx: &TestAppContext| cx.host().requests::<HostNavigate>();
    assert_eq!(drawn(&cx), ("agents-link-page", None), "{:?}", cx.texts());
    assert!(cx.find("agents-link-loading").is_some());
    assert_eq!(cx.back_handler(), None, "Back leads to the link");
    assert_eq!(steps(&cx), [Navigation::Visit(WORK_LINK.into())]);
    net.borrow_mut().holds = None;
    answer_held(&cx.host());
    cx.run_until_parked();
    assert_eq!(drawn(&cx), ("conversation-page", Some(2)));
    let stands = Navigation::Replace("thread/7".into());
    assert_eq!(steps(&cx).last(), Some(&stands), "one press is one visit");
    assert_eq!(cx.back_handler(), None);
}

#[test]
fn a_link_that_could_not_be_looked_up_says_why_and_is_looked_up_again_where_it_stands() {
    let away = Net {
        holds: Some(|query| !matches!(query, harness::Query::ThreadAt { .. })),
        refuses: Some(|query| matches!(query, harness::Query::ThreadAt { .. })),
        ..Net::default()
    };
    let (mut cx, net) = opened_unread(away, WORK_LINK);
    assert_eq!(drawn(&cx), ("agents-link-page", None));
    let says_why = cx.find("agents-link-refused").is_some();
    assert!(says_why, "{:?}", cx.texts());
    assert!(cx.find("agents-notice").is_none());
    net.borrow_mut().refuses = None;
    tap(&mut cx, &["agents-link-retry"]);
    assert_eq!(drawn(&cx), ("conversation-page", Some(2)));
}

#[test]
fn a_link_that_leads_nowhere_says_so_and_back_with_no_visit_before_leads_to_the_agents() {
    let held = Net {
        holds: Some(|_| true),
        ..Net::default()
    };
    let (mut cx, _) = opened_unread(held, &format!("create/{ADA}"));
    let why = "Ada isn't an agent of yours waiting to run here.";
    assert!(cx.has_text(why), "{:?}", cx.texts());
    assert_eq!(drawn(&cx), ("agents-link-page", None));
    cx.host().stream::<view::methods::HostBefore>().send(false);
    cx.run_until_parked();
    cx.simulate_back();
    cx.run_until_parked();
    assert_eq!(drawn(&cx), ("agents-page", Some(0)));
    assert!(!cx.has_text(why));
}

#[test]
fn a_link_no_page_answers_says_so_until_the_reader_goes_on() {
    let unknown = "This link opens nothing here: thread/10320";
    for touch in [false, true] {
        let (mut cx, _) = seated(Net::default(), EDDY);
        cx.simulate_touch(touch);
        cx.run_until_parked();
        let goes_on: [fn(&mut TestAppContext); 2] = [
            |cx| tap(cx, &["agents-notice-dismiss"]),
            |cx| tap(cx, &["agent-12"]),
        ];
        for goes_on in goes_on {
            cx.host()
                .stream::<HostRoute>()
                .send("thread/10320".to_owned());
            cx.run_until_parked();
            cx.simulate_seconds(15);
            assert!(cx.has_text(unknown), "{touch}: {:?}", cx.texts());
            assert!(cx.lies_over_content("agents-notice"));
            goes_on(&mut cx);
            assert!(!cx.has_text(unknown), "{touch}: {:?}", cx.texts());
        }
    }
}

#[test]
fn a_link_no_page_answers_has_a_page_of_its_own_where_it_opened_the_view() {
    let held = Net {
        holds: Some(|_| true),
        ..Net::default()
    };
    let (mut cx, _) = opened_unread(held, "thread/10320");
    let unknown = "This link opens nothing here: thread/10320";
    assert_eq!(drawn(&cx), ("agents-link-page", None));
    assert!(cx.has_text(unknown), "{:?}", cx.texts());
    assert!(cx.find("agents-notice").is_none(), "it is said once");
    cx.host().stream::<view::methods::HostBefore>().send(false);
    cx.run_until_parked();
    cx.simulate_back();
    cx.run_until_parked();
    assert_eq!(drawn(&cx), ("agents-page", Some(0)));
    assert!(!cx.has_text(unknown), "{:?}", cx.texts());
}

#[test]
fn the_agents_a_reader_stands_at_stay_until_the_conversation_a_link_opens_is_found() {
    let (mut cx, net) = phone(Net::default(), EDDY);
    net.borrow_mut().holds = Some(|query| matches!(query, harness::Query::ThreadAt { .. }));
    cx.host().stream::<HostRoute>().send(WORK_LINK.into());
    cx.run_until_parked();
    assert_eq!(drawn(&cx), ("agents-page", Some(0)), "{:?}", cx.texts());
    net.borrow_mut().holds = None;
    answer_held(&cx.host());
    cx.run_until_parked();
    assert_eq!(drawn(&cx), ("conversation-page", Some(2)));
}

#[test]
fn a_link_to_the_agents_opens_where_one_is_made() {
    for touch in [false, true] {
        let (mut cx, _) = seated_wearing(Net::default(), EDDY, work::by_work);
        cx.simulate_touch(touch);
        cx.run_until_parked();
        cx.host()
            .stream::<HostRoute>()
            .send(harness::AGENTS.to_owned());
        cx.run_until_parked();
        assert!(cx.find("agents-create").is_some(), "{:?}", cx.texts());
        assert!(cx.find("agents-notice").is_none(), "{:?}", cx.texts());
    }
}

#[test]
fn an_agent_still_read_stands_in_the_shape_of_the_day_it_opens_on() {
    fn most_side_by_side(node: &view::wire::Node) -> usize {
        let within = node.children().iter().map(most_side_by_side);
        within.fold(node.children().len(), usize::max)
    }
    let (mut cx, net) = phone_wearing(Net::default(), EDDY, work::by_work);
    tap(&mut cx, &["agents-tab-agents"]);
    net.borrow_mut().holds = Some(|_| true);
    tap(&mut cx, &["agent-12"]);
    let shape = cx.node("agent-loading");
    assert_eq!(most_side_by_side(shape), crate::day::HOURS);
}
