use super::*;

pub(super) const PINNED: &str = "+++\nmodel = \"claude-sonnet-5-5\"\nmax_tokens = 4096\nservice = \"ccs\"\nprovider = \"anthropic\"\n+++\n\nYou are Scout.\n\n  Kept as it is.\n";

pub(super) fn pinned() -> Net {
    Net {
        files: vec![(path_of(EDDY, "Scout"), PINNED.into())],
        ..Net::default()
    }
}

pub(super) fn commit_of(path: &str, text: &str) -> files_trait::Op {
    files_trait::Op::Commit(files_trait::Commit {
        base: Some(Snapshot::named(SNAPSHOT)),
        message: "Configure agent Scout (account 12)".into(),
        changes: vec![files_trait::Change::Put {
            path: path.into(),
            exec: false,
            meta: Default::default(),
            size: text.len() as u64,
            blobs: vec![BlobId::Sha256(held_as(text.as_bytes()))],
        }],
    })
}

pub(super) fn open_setup(cx: &mut TestAppContext) {
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    cx.simulate_click("agent-tab-conversations");
    cx.run_until_parked();
    cx.simulate_click("agent-tab-setup");
    cx.run_until_parked();
    cx.simulate_click("setup-edit");
    cx.run_until_parked();
}

#[test]
fn a_save_rewrites_the_front_matter_alone_and_keeps_the_provider_and_the_body() {
    let (mut cx, _) = seated(pinned(), EDDY);
    files_take(&cx);
    open_setup(&mut cx);
    cx.simulate_click("setup-thinking-4");
    cx.simulate_click("setup-tool-web_search");
    cx.simulate_input("setup-rooms", "dep");
    cx.run_until_parked();
    cx.simulate_click("setup-room-deploys");
    cx.simulate_input("setup-compact-at", "650000");
    cx.run_until_parked();
    assert!(cx.has_text("#deploys"), "{:?}", cx.texts());
    cx.simulate_click("setup-save");
    cx.run_until_parked();
    let written = "+++\nmodel = \"claude-sonnet-5-5\"\nmax_tokens = 4096\nthinking = \"high\"\nserver_tools = [\"web_search\"]\nlisten = [\"deploys\"]\ncompact_at = 650000\nprovider = \"anthropic\"\n+++\n\nYou are Scout.\n\n  Kept as it is.\n";
    assert_eq!(commits(&cx), [commit_of(&path_of(EDDY, "Scout"), written)]);
    let reads: Vec<files_trait::Query> = cx
        .host()
        .requests::<Query<files_trait::Asked>>()
        .into_iter()
        .filter(|query| matches!(query, files_trait::Query::Read { .. }))
        .collect();
    let at_snapshot = |query: &files_trait::Query| matches!(query, files_trait::Query::Read { at: Some(at), .. } if at.id() == SNAPSHOT);
    assert!(reads.iter().all(at_snapshot), "{reads:?}");
    assert!(cx.find("setup-save").is_none(), "{:?}", cx.texts());
}

#[test]
fn a_refused_save_shows_the_sentence_and_keeps_the_editor() {
    let (mut cx, _) = seated(pinned(), EDDY);
    cx.host()
        .refuse::<Submit<files_trait::Asked>>("stale", "the file changed since the base snapshot");
    open_setup(&mut cx);
    cx.simulate_input("setup-max-tokens", "8192");
    cx.simulate_click("setup-save");
    cx.run_until_parked();
    assert!(
        cx.has_text("That didn’t go through: the file changed since the base snapshot"),
        "{:?}",
        cx.texts()
    );
    assert!(cx.find("setup-save").is_some(), "{:?}", cx.texts());
}

#[test]
fn a_number_that_is_none_says_so_and_sends_nothing() {
    let (mut cx, _) = seated(pinned(), EDDY);
    files_take(&cx);
    open_setup(&mut cx);
    cx.simulate_input("setup-max-tokens", "0");
    cx.simulate_click("setup-save");
    cx.run_until_parked();
    assert!(
        cx.has_text("Max output tokens is a whole number, at least 1."),
        "{:?}",
        cx.texts()
    );
    assert!(commits(&cx).is_empty());
}

#[test]
fn the_setup_says_how_harness_read_the_file_and_why_not() {
    let (mut cx, _) = seated(Net::default(), EDDY);
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    cx.simulate_click("agent-tab-conversations");
    cx.run_until_parked();
    cx.simulate_click("agent-tab-setup");
    cx.run_until_parked();
    assert!(cx.has_text("Ready"), "{:?}", cx.texts());
    let mut net = Net::default();
    net.setups[0].configured = Configured::Malformed {
        snapshot: SNAPSHOT,
        malformed: harness::Malformed::NoClosingFence,
    };
    let (mut cx, _) = seated(net, EDDY);
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    cx.simulate_click("agent-tab-setup");
    cx.run_until_parked();
    let malformed = "Malformed: its front matter has no closing +++ line";
    assert!(cx.has_text(malformed), "{:?}", cx.texts());
    assert!(cx.find("setup-edit").is_none());
}

#[test]
fn the_edit_form_writes_the_prompt_and_keeps_the_front_matter() {
    let (mut cx, _) = seated(pinned(), EDDY);
    identity_takes(&cx);
    files_take(&cx);
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    cx.simulate_click("agent-tab-conversations");
    cx.run_until_parked();
    cx.simulate_click("agent-edit");
    cx.run_until_parked();
    assert!(cx.find("create-max-tokens").is_none(), "the setup edits it");
    cx.simulate_input("create-system", "You are Scout, on call.");
    cx.simulate_click("create-next");
    cx.run_until_parked();
    let written = "+++\nmodel = \"claude-sonnet-5-5\"\nmax_tokens = 4096\nservice = \"ccs\"\nprovider = \"anthropic\"\n+++\nYou are Scout, on call.\n\n  Kept as it is.\n";
    assert_eq!(commits(&cx), [commit_of(&path_of(EDDY, "Scout"), written)]);
}

#[test]
fn on_a_phone_the_model_page_edits_the_front_matter() {
    let (mut cx, _) = seated(pinned(), EDDY);
    files_take(&cx);
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    for key in [
        "agent-12",
        "agent-tab-setup",
        "agent-part-model",
        "setup-edit",
    ] {
        cx.simulate_click(key);
        cx.run_until_parked();
    }
    cx.simulate_input("setup-max-tokens", "8192");
    cx.simulate_click("setup-save");
    cx.run_until_parked();
    let written = "+++\nmodel = \"claude-sonnet-5-5\"\nmax_tokens = 8192\nprovider = \"anthropic\"\n+++\n\nYou are Scout.\n\n  Kept as it is.\n";
    assert_eq!(commits(&cx), [commit_of(&path_of(EDDY, "Scout"), written)]);
    assert!(cx.find("part-model").is_some(), "{:?}", cx.texts());
}

const UNPROVIDED: &str = "+++\nmodel = \"claude-sonnet-5-5\"\nmax_tokens = 4096\nservice = \"ccs\"\n+++\n\nYou are Scout.\n";

#[test]
fn an_agent_whose_file_names_no_provider_opens_its_setup_to_pick_one() {
    let mut net = Net {
        files: vec![(path_of(EDDY, "Scout"), UNPROVIDED.into())],
        ..Net::default()
    };
    net.setups[0].configured = Configured::Unprovided {
        snapshot: SNAPSHOT,
        config: config_of("Scout"),
    };
    let (mut cx, _) = seated(net, EDDY);
    files_take(&cx);
    open_setup(&mut cx);
    cx.simulate_click("setup-save");
    cx.run_until_parked();
    let pick = "Pick the provider whose accounts answer it.";
    assert!(cx.has_text(pick), "{:?}", cx.texts());
    assert!(commits(&cx).is_empty());
    cx.simulate_click("setup-provider-anthropic");
    cx.simulate_click("setup-save");
    cx.run_until_parked();
    let written = "+++\nmodel = \"claude-sonnet-5-5\"\nmax_tokens = 4096\nprovider = \"ducktape-industries/model-adapter-anthropic\"\n+++\n\nYou are Scout.\n";
    assert_eq!(commits(&cx), [commit_of(&path_of(EDDY, "Scout"), written)]);
}

#[test]
fn a_setup_knows_its_provider_by_either_name_and_leaves_the_one_the_file_gives() {
    for named in [ANTHROPIC.to_owned(), adapter_of(ANTHROPIC)] {
        let mut net = pinned();
        let Configured::Provided { provider, .. } = &mut net.setups[0].configured else {
            unreachable!()
        };
        *provider = named.clone();
        net.files[0].1 = PINNED.replace(ANTHROPIC, &named);
        let (mut cx, _) = seated(net, EDDY);
        files_take(&cx);
        open_setup(&mut cx);
        assert!(
            cx.find("setup-provider-unheld").is_none(),
            "{:?}",
            cx.texts()
        );
        presses(
            &mut cx,
            &[
                "setup-provider-anthropic",
                "setup-model-claude-listed",
                "setup-save",
            ],
        );
        let written = format!(
            "+++\nmodel = \"claude-listed\"\nmax_tokens = 4096\nprovider = \"{named}\"\n+++\n\nYou are Scout.\n\n  Kept as it is.\n"
        );
        assert_eq!(commits(&cx), [commit_of(&path_of(EDDY, "Scout"), &written)]);
    }
}

#[test]
fn a_save_reads_the_file_the_head_names_though_the_snapshot_harness_read_was_pruned() {
    const HEAD: BlobId = BlobId::Sha256([0x0d; 32]);
    const CHUNK: BlobId = BlobId::Sha256([0x0e; 32]);
    let (mut cx, _) = seated(pinned(), EDDY);
    files_take(&cx);
    let scout = path_of(EDDY, "Scout");
    cx.host()
        .handle::<Query<files_trait::Asked>>(move |query| match query {
            files_trait::Query::Guards { path } => {
                let is_guarded = path == scout;
                Ok(guarded_alone(path, is_guarded))
            }
            files_trait::Query::Held { file, .. } => {
                Ok(files_trait::Reply::Held((file == HEAD).then(|| {
                    files_trait::Held {
                        size: PINNED.len() as u64,
                        meta: Default::default(),
                        sealed: false,
                        pieces: vec![files_trait::Piece {
                            blob: CHUNK,
                            len: PINNED.len() as u64,
                        }],
                    }
                })))
            }
            files_trait::Query::Stat { at: Some(_), .. } => Err(view::host::Error::new(
                program::code::NOT_FOUND,
                "tree 00 is pruned on this node; an archival node keeps history",
            )),
            files_trait::Query::Stat { path, at: None } => {
                Ok(files_trait::Reply::Stood(files_trait::Stood {
                    snapshot: Some(Snapshot::named(SNAPSHOT)),
                    entry: Some(files_trait::EntryInfo {
                        path,
                        node: files_trait::Node::File {
                            file: HEAD,
                            size: PINNED.len() as u64,
                            exec: false,
                        },
                        meta: Default::default(),
                    }),
                }))
            }
            other => panic!("unexpected query: {other:?}"),
        });
    cx.host().handle::<view::methods::BlobGet>(|id| {
        let named = |blob: BlobId| view::pictures::blob_get_id(&blob) == id;
        Ok(match () {
            () if named(CHUNK) => Some(PINNED.as_bytes().to_vec()),
            () => None,
        })
    });
    open_setup(&mut cx);
    cx.simulate_input("setup-max-tokens", "8192");
    cx.simulate_click("setup-save");
    cx.run_until_parked();
    assert_eq!(commits(&cx).len(), 1, "{:?}", cx.texts());
    let stats: Vec<Option<Snapshot>> = cx
        .host()
        .requests::<Query<files_trait::Asked>>()
        .into_iter()
        .filter_map(|query| match query {
            files_trait::Query::Stat { at, .. } => Some(at),
            _ => None,
        })
        .collect();
    assert_eq!(stats.last(), Some(&None), "{stats:?}");
    assert_eq!(
        commits(&cx),
        [commit_of(
            &path_of(EDDY, "Scout"),
            &PINNED
                .replace("service = \"ccs\"\n", "")
                .replace("4096", "8192")
        )],
        "the head's text whole but the service it no longer names"
    );
}

#[test]
fn an_agent_kept_outside_harness_shows_no_configuration_to_edit() {
    let mut net = Net::default();
    net.setups[0].configured = Configured::External;
    net.setups[0].path = String::new();
    let (mut cx, _) = seated(net, EDDY);
    files_take(&cx);
    assert!(!cx.has_text("Not configured"), "{:?}", cx.texts());
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    cx.simulate_click("agent-tab-setup");
    cx.run_until_parked();
    assert!(
        cx.has_text(say!(it_runs_outside_and_records)),
        "{:?}",
        cx.texts()
    );
    assert!(cx.find("agent-edit").is_none(), "{:?}", cx.texts());
    assert!(cx.find("agent-problem").is_none(), "{:?}", cx.texts());
    assert!(cx.find("agent-file").is_none(), "{:?}", cx.texts());
}

#[test]
fn an_agent_kept_outside_harness_is_offered_nothing_that_would_be_refused_or_open_on_nothing() {
    for phone in [false, true] {
        let mut net = Net::default();
        net.setups[0].configured = Configured::External;
        net.setups[0].path = String::new();
        let (mut cx, _) = seated(net, EDDY);
        cx.simulate_touch(phone);
        cx.run_until_parked();
        presses(&mut cx, &["agent-12", "agent-tab-setup"]);
        assert!(cx.has_text("System prompt"), "{:?}", cx.texts());
        for opens in ["system", "agent-part-prompt"] {
            assert!(cx.find(opens).is_none(), "{opens}: {:?}", cx.texts());
        }
        presses(&mut cx, &["agent-tab-conversations"]);
        let (acts, takes_none) = match phone {
            true => {
                presses(&mut cx, &["agent-actions"]);
                let refused = ["new", "fork", "claim", "remove"];
                (
                    "agent-sheet-suspend",
                    refused.map(|act| format!("agent-sheet-{act}")),
                )
            }
            false => {
                open_menu(&mut cx);
                let refused = ["new-thread", "fork-thread", "claim", "menu/remove"];
                (
                    "agent-menu/suspend",
                    refused.map(|act| format!("agent-{act}")),
                )
            }
        };
        assert!(cx.find(acts).is_some(), "{:?}", cx.texts());
        for act in takes_none {
            assert!(cx.find(&act).is_none(), "{act}: {:?}", cx.texts());
        }
    }
}

#[test]
fn on_a_phone_why_a_file_does_not_read_stands_on_a_line_of_its_own() {
    let mut net = Net::default();
    net.setups[0].configured = Configured::Unreadable {
        reason: "not_found: no file is there".into(),
    };
    let (mut cx, _) = seated(net, EDDY);
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    presses(&mut cx, &["agent-12"]);
    let mut texts = cx.texts().into_iter();
    let told = texts.find(|text| text.contains("no file is there"));
    let told = told.expect("why the file does not read is told");
    let (why, then) = told.split_once('\n').expect("two lines");
    assert!(why.ends_with("no file is there"), "{why}");
    assert!(then.starts_with("Until the file is fixed"), "{then}");
}

#[test]
fn a_file_that_does_not_read_is_one_press_away() {
    let mut net = Net::default();
    net.setups[0].configured = Configured::Unreadable {
        reason: "not_found: no file is there".into(),
    };
    let file = crate::words::file_link("garage#0a1b2c3d", Some("files"), &net.setups[0].path);
    let (mut cx, _) = seated(net, EDDY);
    presses(&mut cx, &["agent-12", "agent-problem-file"]);
    assert_eq!(cx.host().visited(LinkPlace::Here), Vec::from_iter(file));
}

#[test]
fn a_new_agents_form_opens_with_a_length_and_leads_to_models_for_an_account() {
    let net = Net {
        models: Vec::new(),
        serving: Vec::new(),
        ..Net::default()
    };
    let (mut cx, _) = seated(net, EDDY);
    presses(&mut cx, &["agents-create"]);
    let first_teams = starting_team::ONBOARDING.max_tokens.to_string();
    assert_eq!(cx.field_text("create-max-tokens"), Some(first_teams));
    presses(&mut cx, &["create-provider-models"]);
    assert_eq!(cx.host().visited(LinkPlace::Here), [MODELS]);
}

#[test]
fn the_room_finder_asks_chat_by_name_a_page_at_a_time() {
    let mut net = pinned();
    let many = (0..25).map(|n| (format!("team-{n:02}"), format!("team {n:02}")));
    net.rooms.extend(many);
    let (mut cx, _) = seated(net, EDDY);
    open_setup(&mut cx);
    cx.simulate_input("setup-rooms", "Team");
    cx.run_until_parked();
    assert!(cx.find("setup-room-team-19").is_some(), "{:?}", cx.texts());
    assert!(cx.find("setup-room-team-20").is_none(), "{:?}", cx.texts());
    cx.simulate_click("setup-rooms-more");
    cx.run_until_parked();
    assert!(cx.find("setup-room-team-24").is_some(), "{:?}", cx.texts());
    assert!(cx.find("setup-rooms-more").is_none(), "{:?}", cx.texts());
    cx.simulate_click("setup-room-team-24");
    cx.simulate_input("setup-rooms", "");
    cx.run_until_parked();
    assert!(cx.has_text("#team 24"), "{:?}", cx.texts());
    assert!(cx.find("setup-room-team-19").is_none(), "{:?}", cx.texts());
}

#[test]
fn the_rooms_a_name_found_stay_until_the_next_letter_is_answered() {
    let (mut cx, _) = seated(pinned(), EDDY);
    open_setup(&mut cx);
    cx.simulate_input("setup-rooms", "dep");
    cx.run_until_parked();
    cx.host().never::<Query<rooms_trait::Asked>>();
    cx.simulate_input("setup-rooms", "depl");
    cx.run_until_parked();
    let stays = cx.find("setup-room-deploys").is_some();
    assert!(stays, "{:?}", cx.texts());
}

#[test]
fn a_save_refused_once_another_agent_is_open_is_said_of_the_agent_it_was_for() {
    let (mut cx, _) = seated(pinned(), EDDY);
    cx.host().never::<Submit<files_trait::Asked>>();
    open_setup(&mut cx);
    cx.simulate_input("setup-compact-at", "650000");
    cx.simulate_click("setup-save");
    cx.run_until_parked();
    cx.host()
        .stream::<HostRoute>()
        .send(format!("{ATLAS}/setup"));
    cx.run_until_parked();
    cx.host().handle::<Submit<files_trait::Asked>>(|_| {
        Ok(Submitted::Refused {
            frame: [1; 32],
            until: 9_020,
            refusal: Error::new(program::code::STALE, "the file moved"),
        })
    });
    cx.host().answer_held::<Submit<files_trait::Asked>>();
    cx.run_until_parked();
    let texts = cx.texts();
    let said = |text: &String| text.starts_with("Saving the setup of Scout. ");
    assert!(texts.iter().any(said), "{texts:?}");
}
