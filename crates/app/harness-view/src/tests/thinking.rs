use super::*;
use harness::Thinking;

const ON_CALL: &str = "You are Scout, on call.";

#[test]
fn the_create_form_writes_the_thinking_level_it_picks() {
    let (mut cx, _) = seated(Net::default(), EDDY);
    identity_takes(&cx);
    files_take(&cx);
    cx.simulate_click("agents-create");
    cx.run_until_parked();
    cx.simulate_input("create-name", "Rover");
    fill(&mut cx);
    cx.simulate_click("create-thinking-4");
    cx.simulate_click("create-next");
    cx.run_until_parked();
    let thinks = Config {
        thinking: Some(Thinking::High),
        ..rover()
    };
    assert_eq!(
        commits(&cx),
        [edit_of(
            "/shared/agents/rover/agent.md",
            &thinks,
            Some(SNAPSHOT),
            "Configure agent Rover".into()
        )]
    );
}

#[test]
fn a_phone_and_a_desktop_offer_xhigh_between_high_and_max() {
    let (mut wide, _) = seated(Net::default(), EDDY);
    let (mut narrow, _) = seated(Net::default(), EDDY);
    narrow.simulate_touch(true);
    narrow.simulate_resize(390., 844.);
    narrow.run_until_parked();
    for (cx, label) in [(&mut wide, "Xhigh"), (&mut narrow, "Xhi")] {
        identity_takes(cx);
        files_take(cx);
        cx.simulate_click("agents-create");
        cx.run_until_parked();
        assert!(cx.has_text(label), "{:?}", cx.texts());
        cx.simulate_input("create-name", "Rover");
        fill(cx);
        cx.simulate_click("create-thinking-5");
        cx.simulate_click("create-next");
        cx.run_until_parked();
        let written = commits(cx);
        let thinks = Config {
            thinking: Some(Thinking::Xhigh),
            ..rover()
        };
        assert_eq!(
            written,
            [edit_of(
                "/shared/agents/rover/agent.md",
                &thinks,
                Some(SNAPSHOT),
                "Configure agent Rover".into()
            )]
        );
    }
}

#[test]
fn the_agent_shows_its_thinking_and_its_manager_sets_it_there() {
    let mut net = Net::default();
    let Configured::Provided { config, .. } = &mut net.setups[0].configured else {
        unreachable!()
    };
    config.thinking = Some(Thinking::Low);
    let (mut cx, _) = seated(net, EDDY);
    files_take(&cx);
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    cx.simulate_click("agent-tab-conversations");
    cx.run_until_parked();
    cx.simulate_click("agent-tab-setup");
    cx.run_until_parked();
    assert!(cx.has_text("Thinking"), "{:?}", cx.texts());
    assert!(cx.has_text("Low"), "{:?}", cx.texts());
    cx.simulate_click("setup-edit");
    cx.run_until_parked();
    cx.simulate_click("setup-thinking-6");
    cx.simulate_click("setup-save");
    cx.run_until_parked();
    let deeper = Config {
        thinking: Some(Thinking::Max),
        ..config_of("Scout")
    };
    assert_eq!(
        commits(&cx),
        [edit_of(
            "/home/Eddy/agents/scout.md",
            &deeper,
            Some(SNAPSHOT),
            "Configure agent Scout (account 12)".into()
        )]
    );
    assert!(cx.host().requests::<Submit<Identity>>().is_empty());

    cx.simulate_click("agent-edit");
    cx.run_until_parked();
    cx.simulate_input("create-system", ON_CALL);
    cx.simulate_click("create-next");
    cx.run_until_parked();
    let kept = Config {
        thinking: Some(Thinking::Low),
        system: ON_CALL.into(),
        ..config_of("Scout")
    };
    assert_eq!(
        commits(&cx).last(),
        Some(&edit_of(
            "/home/Eddy/agents/scout.md",
            &kept,
            Some(SNAPSHOT),
            "Configure agent Scout (account 12)".into()
        )),
        "an edit keeps the level the file names"
    );
}

#[test]
fn a_visitor_reads_the_setup_and_may_open_its_editor() {
    let (mut cx, _) = seated(Net::default(), ADA);
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    cx.simulate_click("agent-tab-conversations");
    cx.run_until_parked();
    assert!(!cx.has_text("Model's default"));
    cx.simulate_click("agent-tab-setup");
    cx.run_until_parked();
    cx.simulate_click("setup");
    cx.run_until_parked();
    assert!(cx.has_text("Model's default"), "{:?}", cx.texts());
    assert!(cx.find("setup-edit").is_some(), "{:?}", cx.texts());
}

#[test]
fn an_edit_and_a_thinking_pick_keep_the_channels_it_listens_to() {
    let mut net = Net::default();
    let Configured::Provided { config, .. } = &mut net.setups[0].configured else {
        unreachable!()
    };
    config.listen = vec!["general".into()];
    let hears = config.clone();
    let (mut cx, _) = seated(net, EDDY);
    files_take(&cx);
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    cx.simulate_click("agent-tab-conversations");
    cx.run_until_parked();
    cx.simulate_click("agent-tab-setup");
    cx.run_until_parked();
    cx.simulate_click("setup-edit");
    cx.run_until_parked();
    cx.simulate_click("setup-thinking-2");
    cx.simulate_click("setup-save");
    cx.run_until_parked();
    let thinks = Config {
        thinking: Some(Thinking::Low),
        ..hears.clone()
    };
    let message = "Configure agent Scout (account 12)";
    let path = "/home/Eddy/agents/scout.md";
    assert_eq!(
        commits(&cx),
        [edit_of(path, &thinks, Some(SNAPSHOT), message.into())]
    );
    cx.simulate_click("agent-edit");
    cx.run_until_parked();
    cx.simulate_input("create-system", ON_CALL);
    cx.simulate_click("create-next");
    cx.run_until_parked();
    let on_call = Config {
        system: ON_CALL.into(),
        ..hears
    };
    assert_eq!(
        commits(&cx).last(),
        Some(&edit_of(path, &on_call, Some(SNAPSHOT), message.into())),
    );
}
