//! Tool files: a TOML file in /shared/tools or in an agent's own tools folder is a tool on the next
//! model call, checked against the live schemas; one that does not load says why in the system
//! prompt, and a step refused mid-run says which.

use super::forge_tools::{answered, called_for, head, refusal, seeded, turn, world as forged};
use super::service_tools::{LOOK, workspaced};
use super::*;

const MERGE: &str = r#"name = "forge_merge"
description = "Squash-merge a forge change only at the caller's exact reviewed source and target heads; refuse if either moved."

[input]
repo = { type = "string", description = "repository, e.g. programs" }
number = { type = "integer", description = "the change's number" }
expected_from = { type = "string", description = "exact reviewed and tested source commit, full oid" }
expected_into = { type = "string", description = "exact reviewed and tested target commit, full oid" }

[[step]]
query = "ducktape-industries/forge"
body = { change = { repo = "$repo", n = "$number", page = { limit = 1 } } }
as = "change"

[[step]]
op = "ducktape-industries/forge"
body = { squash_merge = { repo = "$repo", change = "$number", from = "$change.change.change.from", into = "$change.change.change.into", expected_from = "$expected_from", expected_into = "$expected_into" } }
as = "merged"

[returns]
text = "Merged #$number → $merged.merged.oid"
"#;

pub(super) const CHANNEL: &str = r#"name = "channel_name"
description = "A chat channel's name."

[input]
channel = { type = "string", description = "the channel's id" }

[[step]]
query = "ducktape-industries/chat"
body = { channel = { channel_id = "$channel" } }
as = "found"

[returns]
text = "$channel is called $found.channel.channel.name"
"#;

// `forge_tools::world`, whose forge, chat, files and harness schemas are listed as their code carries them
fn tooled() -> World {
    forged()
}

// the tools and the system prompt of the model call open now
fn sent(chain: &MockChain) -> (Vec<Value>, String) {
    let (row, _) = open_request(chain);
    let request = provider_body(chain, &row);
    let tools = request["tools"].as_array().unwrap().clone();
    let blocks = request["system"].as_array().unwrap();
    let texts: Vec<&str> = blocks
        .iter()
        .filter_map(|block| block["text"].as_str())
        .collect();
    (tools, texts.join("\n"))
}

// the tools the model call open now carries, and each change of them its messages tell
pub(super) fn told(chain: &MockChain) -> (Value, Vec<Value>) {
    let (row, _) = open_request(chain);
    let request = body(chain, &row);
    let messages = request["messages"].as_array().unwrap();
    let blocks = messages
        .iter()
        .filter_map(|message| message["blocks"].as_array());
    let changes = blocks.flatten().filter(|block| block["kind"] == "tools");
    (request["tools"].clone(), changes.cloned().collect())
}

fn agent_tools(world: &World) -> AgentTools {
    let asked = Query::AgentTools { agent: world.agent };
    let Reply::AgentTools(tools) = world.chain.query(PROGRAM, &asked).unwrap() else {
        panic!("AgentTools answers AgentTools")
    };
    tools
}

fn named<'t>(tools: &'t [Value], name: &str) -> Vec<&'t Value> {
    tools.iter().filter(|tool| tool["name"] == name).collect()
}

#[test]
fn a_tool_file_is_a_tool_on_the_next_model_call_and_one_that_does_not_load_says_why() {
    let world = tooled();
    let chain = &world.chain;
    let broken = MERGE
        .replace("forge_merge", "broken")
        .replace("change = \"$number\"", "number = \"$number\"");
    let typo = MERGE
        .replace("forge_merge", "typo")
        .replace("$change.change.change.from", "$chnge.change.change.from");
    let files = [
        ("/shared/tools/forge_merge.toml", MERGE.to_owned()),
        ("/shared/tools/broken.toml", broken),
        ("/shared/tools/typo.toml", typo),
        (
            "/shared/tools/network_query.toml",
            MERGE.replace("forge_merge", "network_query"),
        ),
        ("/shared/tools/README.md", "not a tool".to_owned()),
    ];
    for (path, text) in &files {
        commit(chain, ADA, path, text);
    }
    world.opened("m1", "merge things", Some(WINDOW));
    let (tools, system) = sent(chain);

    let [merge] = named(&tools, "forge_merge").try_into().unwrap();
    let description = merge["description"].as_str().unwrap();
    assert!(
        description.ends_with("(tool file /shared/tools/forge_merge.toml)"),
        "{description}"
    );
    assert_eq!(
        merge["input_schema"]["required"],
        json!(["expected_from", "expected_into", "number", "repo"])
    );
    assert_eq!(
        merge["input_schema"]["properties"]["number"]["type"],
        json!("integer")
    );
    assert!(named(&tools, "broken").is_empty() && named(&tools, "typo").is_empty());
    assert_eq!(named(&tools, "network_query").len(), 1);
    let left_out = [
        "- File tools left out: ",
        "tool broken: step 2 (op ducktape-industries/forge): at op.squash_merge: there is no field number",
        "tool typo: step 2 (op ducktape-industries/forge): $chnge.change.change.from names no input and no earlier step's `as`",
        "tool network_query: network_query is harness's own tool, which a file does not take the place of",
    ];
    for line in left_out {
        assert!(system.contains(line), "{line} in {system}");
    }
    assert!(!system.contains("README"), "{system}");
    let listed = agent_tools(&world);
    let problems: Vec<&str> = listed.problems.iter().map(String::as_str).collect();
    assert_eq!(problems.len(), 3, "{problems:?}");
    assert!(
        left_out[1..]
            .iter()
            .all(|line| problems.iter().any(|problem| problem.starts_with(*line))),
        "{problems:?}"
    );
}

fn tool_kinds(world: &World) -> Vec<ToolOf> {
    let asked = Query::ToolKinds { agent: world.agent };
    let Reply::ToolKinds(tools) = world.chain.query(PROGRAM, &asked).unwrap() else {
        panic!("ToolKinds answers ToolKinds")
    };
    tools
        .iter()
        .map(|tool| tool.read().expect("a tool"))
        .collect()
}

#[test]
fn each_tool_an_agent_gets_says_what_kind_of_act_it_is_before_a_model_call_and_after() {
    let world = workspaced(tooled());
    let chain = &world.chain;
    for (name, text) in [
        ("forge_merge", MERGE),
        ("channel_name", CHANNEL),
        ("look", LOOK),
    ] {
        commit(chain, ADA, &format!("/shared/tools/{name}.toml"), text);
    }
    let tools = tool_kinds(&world);
    let names: Vec<&String> = tools.iter().map(|tool| &tool.name).collect();
    let listed = agent_tools(&world);
    let listed: Vec<&String> = listed.tools.iter().map(|tool| &tool.name).collect();
    assert_eq!(names, listed);
    for (name, kind) in [
        ("files_read", Some(ToolKind::Looks)),
        ("post", Some(ToolKind::Writes)),
        ("gather", None),
        ("channel_name", Some(ToolKind::Looks)),
        ("forge_merge", Some(ToolKind::Writes)),
        ("look", Some(ToolKind::Runs)),
    ] {
        let named = ToolOf {
            name: name.into(),
            kind,
        };
        assert!(tools.contains(&named), "{name}: {tools:?}");
    }
    world.opened("m1", "merge things", Some(WINDOW));
    assert_eq!(tool_kinds(&world), tools);
}

#[test]
fn a_tool_of_an_op_says_itself_that_it_only_looks_and_what_harness_adds_stands_beside_json_alone() {
    let world = tooled();
    let of_kind = |name: &str, kind: &str| {
        let opens = format!("name = \"{name}\"\nkind = \"{kind}\"");
        MERGE.replace("name = \"forge_merge\"", &opens)
    };
    let beside_text = CHANNEL
        .replace("channel_name", "beside_text")
        .replace("[returns]", "[returns]\nelsewhere = \"$found\"");
    let here = "unanswered_at = { program = \"chat\", kind = \"room\", id = \"general\" }";
    let place_beside_text = CHANNEL
        .replace("channel_name", "place_beside_text")
        .replace("[returns]", &format!("[returns]\n{here}"));
    for (name, text) in [
        ("only_looks", of_kind("only_looks", "looks")),
        ("only_writes", of_kind("only_writes", "writes")),
        ("beside_text", beside_text),
        ("place_beside_text", place_beside_text),
    ] {
        commit(
            &world.chain,
            ADA,
            &format!("/shared/tools/{name}.toml"),
            &text,
        );
    }
    let looks = ToolOf {
        name: "only_looks".into(),
        kind: Some(ToolKind::Looks),
    };
    assert!(tool_kinds(&world).contains(&looks));
    let problems = agent_tools(&world).problems;
    assert_eq!(problems.len(), 3, "{problems:?}");
    let says = |of: &str, why: &str| {
        let named = format!("tool {of}:");
        let said = |problem: &String| problem.contains(&named) && problem.contains(why);
        assert!(problems.iter().any(said), "{of}: {problems:?}");
    };
    says("beside_text", "go with json");
    says("place_beside_text", "go with json");
    says("only_writes", "expected `looks`");
}

#[test]
fn forge_merge_squash_merges_a_change_and_forge_change_names_the_commit_it_made() {
    let world = tooled();
    let chain = &world.chain;
    commit(chain, ADA, "/shared/tools/forge_merge.toml", MERGE);
    let thread = world.opened("m1", "merge the change", Some(WINDOW));
    seeded(&world, thread);
    let open = json!({
        "repo": "notes",
        "from": "dev",
        "into": "main",
        "title": "dev's own",
        "body": "Why: a.",
    });
    turn(chain, 7, &[("o1", "forge_change_open", open)]);
    answered(chain, thread, "o1");

    let merge = json!({ "repo": "notes", "number": 1,
        "expected_from": head(chain, "notes", "dev"),
        "expected_into": head(chain, "notes", "main") });
    turn(chain, 9, &[("f1", "forge_merge", merge.clone())]);
    let main = head(chain, "notes", "main");
    let landed = json!({ "ok": true, "text": format!("Merged #1 → {main}") });
    assert_eq!(answered(chain, thread, "f1"), landed);
    let asked = forge::Query::Change {
        repo: "notes".into(),
        n: 1,
        page: PageRequest::first(1),
    };
    let forge::Reply::Change { change, .. } = chain.query(forge::PROGRAM, &asked).unwrap() else {
        panic!("a change answers Change")
    };
    assert_eq!(change.state, forge::ChangeState::Merged);
    assert_eq!(change.merged_by, Some(Principal::Account(world.agent)));
    let read = json!({ "repo": "notes", "number": 1 });
    turn(chain, 11, &[("c1", "forge_change", read)]);
    let shown = answered(chain, thread, "c1");
    assert_eq!(shown["merged_as"], json!(main));
    assert_ne!(shown["target_head"], json!(main));

    turn(chain, 13, &[("f2", "forge_merge", merge.clone())]);
    assert_eq!(answered(chain, thread, "f2"), landed);

    let mut at_another_head = merge;
    at_another_head["expected_from"] = json!(main);
    turn(chain, 15, &[("f3", "forge_merge", at_another_head)]);
    let refused = refusal(chain, thread, "f3");
    assert!(
        refused.starts_with("step 2 (op ducktape-industries/forge): "),
        "{refused}"
    );
    assert!(refused.contains("change 1 was merged by "), "{refused}");
    assert_eq!(head(chain, "notes", "main"), main);
}

#[test]
fn the_merge_file_does_not_replace_a_callers_stale_evidence_with_fresh_heads() {
    for moved in ["dev", "main"] {
        let world = tooled();
        let chain = &world.chain;
        commit(chain, ADA, "/shared/tools/forge_merge.toml", MERGE);
        let thread = world.opened("m1", "merge exact evidence", Some(WINDOW));
        seeded(&world, thread);
        let open = json!({ "repo": "notes", "from": "dev", "into": "main", "title": "exact", "body": "tested pair" });
        turn(chain, 7, &[("o1", "forge_change_open", open)]);
        answered(chain, thread, "o1");
        let merge = json!({ "repo": "notes", "number": 1,
            "expected_from": head(chain, "notes", "dev"),
            "expected_into": head(chain, "notes", "main") });
        let edit = json!({ "repo": "notes", "branch": moved,
            "files": [{ "path": "moved", "content": "new head" }], "message": "move" });
        turn(chain, 9, &[("m1", "forge_commit", edit)]);
        answered(chain, thread, "m1");
        let from = head(chain, "notes", "dev");
        let into = head(chain, "notes", "main");
        turn(chain, 11, &[("f1", "forge_merge", merge)]);
        let why = refusal(chain, thread, "f1");
        assert!(
            why.starts_with("step 2 (op ducktape-industries/forge): "),
            "{why}"
        );
        assert!(why.contains("not expected_"), "{why}");
        assert_eq!(head(chain, "notes", "dev"), from);
        assert_eq!(head(chain, "notes", "main"), into);
        let asked = forge::Query::Change {
            repo: "notes".into(),
            n: 1,
            page: PageRequest::first(1),
        };
        let forge::Reply::Change { change, .. } = chain.query(forge::PROGRAM, &asked).unwrap()
        else {
            panic!("Change answers Change")
        };
        assert_eq!(change.state, forge::ChangeState::Open);
    }
}

#[test]
fn a_call_whose_input_fits_no_field_of_the_file_is_refused_before_it_runs() {
    let world = tooled();
    let chain = &world.chain;
    commit(chain, ADA, "/shared/tools/forge_merge.toml", MERGE);
    let thread = world.opened("m1", "merge", Some(WINDOW));
    chain.at(3, 0);
    let input = json!({ "repo": "notes", "number": "one", "why": "no", "expected_from": "a", "expected_into": "b" });
    model_says(
        chain,
        json!([tool_use("f1", "forge_merge", input)]),
        "tool_use",
    );
    let refused: Vec<String> = frames(chain, thread)
        .into_iter()
        .filter_map(|body| match body {
            Body::Refused { problem, .. } => Some(problem),
            _ => None,
        })
        .collect();
    assert_eq!(
        refused,
        [
            "forge_merge input: there is no field why; the fields are expected_from, expected_into, number, repo; field number is no integer"
        ]
    );
    assert!(assigned(chain, RELAY).is_empty());
}

#[test]
fn an_agents_own_tool_file_takes_the_place_of_a_shared_one_and_its_query_answers_in_place() {
    let world = tooled();
    let chain = &world.chain;
    let shared = CHANNEL.replace("A chat channel's name.", "The shared one.");
    commit(chain, ADA, "/shared/tools/channel_name.toml", &shared);
    let thread = world.opened("m1", "name a channel", Some(WINDOW));
    let own = json!({
        "path": "/home/Scout/tools/channel_name.toml",
        "content": CHANNEL,
        "message": "a tool of my own",
    });
    turn(chain, 3, &[("w1", "files_write", own)]);
    answered(chain, thread, "w1");

    let listed = agent_tools(&world);
    let own: Vec<&AgentTool> = listed
        .tools
        .iter()
        .filter(|tool| tool.name == "channel_name")
        .collect();
    let [own] = own.try_into().unwrap();
    let ToolSource::File { path, .. } = &own.source else {
        panic!("{own:?}")
    };
    assert_eq!(path, "/home/Scout/tools/channel_name.toml");
    assert_eq!(listed.shadowed, ["/shared/tools/channel_name.toml"]);
    let read = AgentTool {
        name: "network_query".into(),
        source: ToolSource::Native,
    };
    assert!(listed.tools.contains(&read), "{listed:?}");

    chain.at(5, 0);
    let (tools, _) = sent(chain);
    let [tool] = named(&tools, "channel_name").try_into().unwrap();
    assert_eq!(
        tool["description"],
        json!("A chat channel's name. (tool file /home/Scout/tools/channel_name.toml)")
    );
    let asked = json!({ "channel": "general" });
    turn(chain, 6, &[("q1", "channel_name", asked)]);
    assert_eq!(
        answered(chain, thread, "q1"),
        json!({ "ok": true, "text": "general is called general" })
    );
    let unknown = json!({ "channel": "nowhere" });
    turn(chain, 8, &[("q2", "channel_name", unknown)]);
    assert_eq!(
        answered(chain, thread, "q2"),
        json!({
            "ok": true,
            "unsaid": "returns: $found.channel has no channel: it is null",
        })
    );
}

#[test]
fn a_tool_whose_json_is_a_list_says_that_harness_can_add_nothing_to_it() {
    let world = tooled();
    let chain = &world.chain;
    let here = "unanswered_at = { program = \"chat\", kind = \"room\", id = \"general\" }";
    for (name, adds) in [
        ("list_here", here),
        ("list_elsewhere", "elsewhere = \"true\""),
    ] {
        let text = CHANNEL.replace("channel_name", name);
        let (steps, _) = text.split_once("[returns]").unwrap();
        let text = format!("{steps}[returns]\njson = \"[1]\"\n{adds}\n");
        commit(chain, ADA, &format!("/shared/tools/{name}.toml"), &text);
    }
    let thread = world.opened("m1", "what is here?", Some(WINDOW));
    let asked = json!({ "channel": "general" });
    let calls = [
        ("l1", "list_here", asked.clone()),
        ("l2", "list_elsewhere", asked),
    ];
    turn(chain, 5, &calls);
    for call in ["l1", "l2"] {
        let told = answered(chain, thread, call);
        let unsaid = told["unsaid"].as_str().unwrap_or_else(|| panic!("{told}"));
        assert!(unsaid.contains("add to an object"), "{unsaid}");
    }
}

pub(super) const CHANNEL_FILE: &str = "/shared/tools/channel_name.toml";

#[test]
fn a_model_call_reads_no_tool_file_again_until_its_folder_changes() {
    let world = tooled();
    let chain = &world.chain;
    commit(chain, ADA, CHANNEL_FILE, CHANNEL);
    chain.stow_away(&copies::chunk(CHANNEL.as_bytes()));
    let hears = |id: &str, text: &str| {
        world.post_owing(ADA, "general", id, &format!("<@{}> {text}", world.agent));
    };
    world.opened_owing("m1", "name a channel", Some(WINDOW));
    assert!(copies::files_are_asked(chain), "a new folder is read");
    copies::files_answer(chain);
    world.answered();
    let done = json!([{ "type": "text", "text": "Hi." }]);

    chain.at(3, 0);
    model_says(chain, done.clone(), "end_turn");
    commit(chain, ADA, "/shared/notes.md", "the files moved on");
    chain.at(4, 0);
    hears("m2", "again");
    let read_again = copies::files_are_asked(chain);
    assert!(!read_again, "an unchanged tool file was read again");
    world.answered();
    let (tools, _) = sent(chain);
    assert_eq!(named(&tools, "channel_name").len(), 1);

    chain.at(5, 0);
    model_says(chain, done, "end_turn");
    let changed = CHANNEL.replace("A chat channel's name.", "What a room is called.");
    commit(chain, ADA, CHANNEL_FILE, &changed);
    chain.stow_away(&copies::chunk(changed.as_bytes()));
    chain.at(6, 0);
    hears("m3", "once more");
    assert!(copies::files_are_asked(chain), "a changed file is read");
    copies::files_answer(chain);
    world.answered();
    let (tools, _) = sent(chain);
    let [tool] = named(&tools, "channel_name").try_into().unwrap();
    let description = tool["description"].as_str().unwrap();
    assert!(
        description.starts_with("What a room is called."),
        "{description}"
    );
}

#[test]
fn what_a_conversation_called_is_told_from_the_tools_kept_and_opens_no_file() {
    let world = tooled();
    let chain = &world.chain;
    let named = "name = \"forge_merge\"\n";
    let doing = |words: &str| MERGE.replace(named, &format!("{named}doing = \"{words}\"\n"));
    let merge_file = "/shared/tools/forge_merge.toml";
    commit(chain, ADA, merge_file, &doing("merging a change"));
    commit(chain, ADA, CHANNEL_FILE, CHANNEL);
    let thread = world.opened("m1", "merge things", Some(WINDOW));
    let from = frames(chain, thread).len() as u64 + 1;
    let calls = ["forge_merge", "channel_name", "gone"];
    let calls = calls.map(|tool| gists::uses(tool, tool, json!({})));
    gists::kept(chain, thread, vec![gists::turn(calls.into())]);
    let told = |merging: &str| {
        let told = gists::told(chain, thread, from);
        let writes = Some(ToolKind::Writes);
        let looks = Some(ToolKind::Looks);
        let called = vec![
            gists::called("forge_merge", 0, merging, writes),
            gists::called("channel_name", 0, "using channel name", looks),
            gists::called("gone", 0, "gone", None),
        ];
        assert_eq!(told, [called]);
    };
    let host = chain.host(PROGRAM);
    let opened = || host.borrow().work.blob_gets;
    let before = opened();
    told("merging a change");
    assert_eq!(opened(), before, "a look opened a tool file");

    let shared = crate::tools::file::SHARED.to_owned();
    let folders = crate::tools::file::FOLDERS;
    {
        let ctx = host.exec(chain.env(PROGRAM));
        let mut kept = folders.get(&ctx, &shared).unwrap().unwrap();
        kept.roster.clear();
        folders.put(&ctx, &shared, &kept);
    }
    told("merging a change");
    assert_eq!(opened(), before, "a deploy made a look open a tool file");

    commit(chain, ADA, merge_file, &doing("landing a change"));
    told("landing a change");
}

fn removed(chain: &MockChain, path: &str) {
    let base = match chain.query(files::PROGRAM, &files::Query::Head).unwrap() {
        files::Reply::Head(head) => head.map(|row| row.id),
        other => panic!("{other:?}"),
    };
    let commit = files::Op::Commit {
        base,
        message: "remove".into(),
        changes: vec![files::Change::Remove { path: path.into() }],
    };
    chain.submit(signed(ADA), files::PROGRAM, &commit).unwrap();
}

fn hi() -> Value {
    json!([{ "type": "text", "text": "Hi." }])
}

const RENAMED: &str = "What a room is called.";

fn edited() -> String {
    CHANNEL.replace("A chat channel's name.", RENAMED)
}

fn describes(tools: &Value) -> Vec<&str> {
    let tools = tools.as_array().unwrap();
    named(tools, "channel_name")
        .iter()
        .map(|tool| tool["description"].as_str().unwrap())
        .collect()
}

#[test]
fn a_changed_tool_file_is_told_once_beside_an_input_and_the_first_tools_stay_until_a_summary() {
    let world = tooled();
    let chain = &world.chain;
    commit(chain, ADA, CHANNEL_FILE, CHANNEL);
    world.opened("m1", "name a channel", Some(WINDOW));
    let (first, changes) = told(chain);
    assert_eq!((describes(&first).len(), changes.len()), (1, 0));

    chain.at(3, 0);
    model_says(chain, hi(), "end_turn");
    commit(chain, ADA, CHANNEL_FILE, &edited());
    world.mention("m2", "again");
    let (tools, one) = told(chain);
    assert_eq!(tools, first);
    let [edit] = &one[..] else {
        panic!("one change: {one:?}")
    };
    assert_eq!(edit["defined"].as_array().unwrap().len(), 1, "{edit}");
    assert!(
        describes(&edit["defined"])[0].starts_with(RENAMED),
        "{edit}"
    );
    assert_eq!(edit["withdrawn"], json!([]));

    chain.at(4, 0);
    model_says(chain, hi(), "end_turn");
    world.mention("m3", "and again");
    assert_eq!(told(chain), (first.clone(), one.clone()));

    chain.at(5, 0);
    model_says(chain, hi(), "end_turn");
    removed(chain, CHANNEL_FILE);
    world.mention("m4", "once more");
    let withdrawn = json!({ "kind": "tools", "defined": [], "withdrawn": ["channel_name"] });
    let both = [one, vec![withdrawn]].concat();
    assert_eq!(told(chain), (first.clone(), both.clone()));

    chain.at(6, 0);
    model_says_after(chain, hi(), "end_turn", WINDOW - 1_000);
    world.mention("m5", "a last time");
    let (_, head) = open_request(chain);
    assert_eq!(path(&head), model_wire::SUMMARY);
    assert_eq!(told(chain), (first, both));

    chain.at(7, 0);
    let channel = json!({ "type": "tool_reference", "name": "channel_name" });
    summarized_as(
        chain,
        json!({
            "type": "compaction",
            "content": "Ada named a channel.",
            "signature": "sig",
            "tool_changes": [{ "type": "tool_removal", "tool": channel }],
        }),
    );
    let (request, head) = open_request(chain);
    assert_eq!(path(&head), model_wire::TURN);
    let (tools, changes) = told(chain);
    assert_eq!((describes(&tools).len(), changes.len()), (0, 0));
    let sent = provider_body(chain, &request);
    let words = json!([{ "type": "text", "text": "Ada named a channel." }]);
    assert_eq!(sent["messages"][0]["content"], words);
}

#[test]
fn a_change_told_beside_an_input_a_summary_leaves_is_in_the_tools_sent_after_it() {
    let world = tooled();
    let chain = &world.chain;
    commit(chain, ADA, CHANNEL_FILE, CHANNEL);
    world.opened("m1", "name a channel", Some(WINDOW));
    chain.at(3, 0);
    model_says(chain, hi(), "end_turn");
    commit(chain, ADA, CHANNEL_FILE, &edited());
    world.mention("m2", "again");
    assert_eq!(told(chain).1.len(), 1);
    chain.at(4, 0);
    refused_as_too_long(chain);
    chain.at(5, 0);
    summarized(chain, "Ada named a channel.");
    let (_, head) = open_request(chain);
    assert_eq!(path(&head), model_wire::TURN);
    let (tools, changes) = told(chain);
    assert!(describes(&tools)[0].starts_with(RENAMED), "{tools}");
    assert_eq!(changes, Vec::<Value>::new());
}

#[test]
fn a_tool_folder_is_checked_again_when_a_programs_code_changes() {
    let world = tooled();
    let chain = &world.chain;
    commit(chain, ADA, CHANNEL_FILE, CHANNEL);
    world.opened("m1", "name a channel", Some(WINDOW));
    let host = chain.host(PROGRAM);
    let ctx = host.exec(chain.env(PROGRAM));
    let copies_read = || host.borrow().work.blob_gets;
    let mut roster = crate::schema::roster(&ctx).unwrap();
    let start = copies_read();
    let loaded = crate::tools::file::load(&ctx, world.agent, &roster);
    assert_eq!(copies_read(), start, "an unchanged folder was read again");
    let written =
        |tool: &&crate::tools::file::Offered| matches!(tool.source, ToolSource::File { .. });
    let written = loaded.tools.iter().filter(written).count();
    assert!(written > 0, "{:?}", loaded.problems);
    let (last, first) = (roster[1].1, &mut roster[0].1);
    *first = last;
    crate::tools::file::load(&ctx, world.agent, &roster);
    assert_eq!(copies_read() - start, written as u64);
}

#[test]
fn a_tool_harness_listed_before_it_kept_copies_has_its_file_read_before_it_runs() {
    let world = tooled();
    let chain = &world.chain;
    commit(chain, ADA, CHANNEL_FILE, CHANNEL);
    let thread = world.opened("m1", "name a channel", Some(WINDOW));
    {
        let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
        crate::copies::COPIES.remove(&ctx, &CHANNEL_FILE.to_owned());
    }
    let asked = json!({ "channel": "general" });
    turn(chain, 3, &[("q1", "channel_name", asked)]);
    assert_eq!(
        answered(chain, thread, "q1"),
        json!({ "ok": true, "text": "general is called general" })
    );
}

const PROPOSED: &str = r#"name = "proposed"
description = "Open a change titled with what a file holds."

[input]
path = { type = "string", description = "the file" }

[[step]]
query = "ducktape-industries/files"
body = { read = { path = "$path", offset = 0, len = 64 } }
as = "file"

[[step]]
op = "ducktape-industries/forge"
body = { change_open = { repo = "notes", from = { ref = { utf8 = "refs/heads/dev" } }, into = { utf8 = "refs/heads/main" }, title = "$file.contents.bytes", body = "", reviewers = [] } }
"#;

#[test]
fn a_step_that_reads_a_file_ahead_of_an_op_reads_it_outside_the_block() {
    let world = tooled();
    let chain = &world.chain;
    let (path, title) = ("/shared/title.md", "Open the gate");
    commit(chain, ADA, "/shared/tools/proposed.toml", PROPOSED);
    commit(chain, ADA, path, title);
    let thread = world.opened("m1", "open it", Some(WINDOW));
    seeded(&world, thread);
    chain.stow_away(&copies::chunk(title.as_bytes()));
    called_for(chain, 7, &[("c1", "proposed", json!({ "path": path }))]);
    assert!(copies::files_are_asked(chain));
    copies::files_answer(chain);
    answered(chain, thread, "c1");
    assert_eq!(changed(chain, 1).title, abi::hex(title.as_bytes()));

    let missing = json!({ "path": "/shared/none.md" });
    turn(chain, 9, &[("c2", "proposed", missing)]);
    let why = refusal(chain, thread, "c2");
    assert!(why.contains("query ducktape-industries/files"), "{why}");
}

const CONTROL: &str = r#"name = "control"
description = "Open changes with scoped control and machine-local query results."
[input]
items = { type = "array" }
enabled = { type = "boolean" }
[[step]]
each = "$items"
as = "item"
[[step.do]]
query = "ducktape-industries/chat"
body = { channel = { channel_id = "general" } }
as = "channel"
[[step.do]]
if = "$enabled"
[[step.do.then]]
op = "ducktape-industries/forge"
body = { change_open = { repo = "$item.repo", from = { ref = { utf8 = "refs/heads/dev" } }, into = { utf8 = "refs/heads/main" }, title = "$item.title", body = "$channel.channel.channel.name", reviewers = [] } }
as = "opened"
[[step.do.then]]
query = "ducktape-industries/forge"
body = { change = { repo = "$item.repo", n = "$opened.change.n", page = { limit = 1 } } }
as = "found"
[returns]
text = "control finished"
"#;

fn controlled() -> (World, u64) {
    let world = tooled();
    commit(&world.chain, ADA, "/shared/tools/control.toml", CONTROL);
    let thread = world.opened("m1", "compose tools", Some(WINDOW));
    seeded(&world, thread);
    (world, thread)
}

fn changed(chain: &MockChain, n: u64) -> forge::Change {
    let asked = forge::Query::Change {
        repo: "notes".into(),
        n,
        page: PageRequest::first(1),
    };
    let forge::Reply::Change { change, .. } = chain.query(forge::PROGRAM, &asked).unwrap() else {
        panic!("Change reply")
    };
    change
}

#[test]
fn control_runs_dependent_sends_for_every_item_and_keeps_intermediates_off_the_result() {
    let (world, thread) = controlled();
    let input = json!({ "enabled": true, "items": [
        { "repo": "notes", "title": "first" }, { "repo": "notes", "title": "second" }
    ] });
    turn(&world.chain, 7, &[("c1", "control", input)]);
    assert_eq!(
        answered(&world.chain, thread, "c1"),
        json!({ "ok": true, "text": "control finished" })
    );
    for (n, title) in [(1, "first"), (2, "second")] {
        let change = changed(&world.chain, n);
        assert_eq!(change.title, title);
        assert_eq!(change.body, "general");
        assert_eq!(change.author, Principal::Account(world.agent));
    }
}

#[test]
fn control_false_branches_and_empty_lists_send_no_ops() {
    let (world, thread) = controlled();
    for (height, id, input) in [
        (
            7,
            "c1",
            json!({ "enabled": false, "items": [{ "repo": "missing", "title": "skip" }] }),
        ),
        (9, "c2", json!({ "enabled": true, "items": [] })),
    ] {
        turn(&world.chain, height, &[(id, "control", input)]);
        answered(&world.chain, thread, id);
    }
    let asked = forge::Query::Change {
        repo: "notes".into(),
        n: 1,
        page: PageRequest::first(1),
    };
    assert!(
        world
            .chain
            .query::<_, forge::Reply>(forge::PROGRAM, &asked)
            .is_err()
    );
}

#[test]
fn control_failure_stops_iteration_without_changing_existing_operation_atomic_units() {
    let (world, thread) = controlled();
    let input = json!({ "enabled": true, "items": [
        { "repo": "notes", "title": "survives" }, { "repo": "missing", "title": "fails" },
        { "repo": "notes", "title": "not reached" }
    ] });
    turn(&world.chain, 7, &[("c1", "control", input)]);
    let why = refusal(&world.chain, thread, "c1");
    assert!(why.contains("op ducktape-industries/forge"), "{why}");
    assert_eq!(changed(&world.chain, 1).title, "survives");
    let asked = forge::Query::Change {
        repo: "notes".into(),
        n: 2,
        page: PageRequest::first(1),
    };
    assert!(
        world
            .chain
            .query::<_, forge::Reply>(forge::PROGRAM, &asked)
            .is_err()
    );
}

#[test]
fn control_checks_scope_and_nonterminal_streams_before_offering_the_tool() {
    let world = tooled();
    let fixtures = [
        ("escaped", CONTROL.replace("control", "escaped").replace("escaped finished", "$found"), "$found names no input"),
        ("shadowed", CONTROL.replace("control", "shadowed").replace("as = \"item\"", "as = \"enabled\""), "fresh binding"),
        ("streamed", "name = \"streamed\"\ndescription = \"invalid stream\"\n[[step]]\neach = [1]\nas = \"item\"\n[[step.do]]\nservice = \"worker\"\ntarget = \"/run\"\nstream = true\n".into(), "only the last step streams"),
    ];
    for (name, text, expected) in fixtures {
        commit(
            &world.chain,
            ADA,
            &format!("/shared/tools/{name}.toml"),
            &text,
        );
        let tools = agent_tools(&world);
        assert!(!tools.tools.iter().any(|tool| tool.name == name));
        assert!(
            tools.problems.iter().any(|why| why.contains(expected)),
            "{:?}",
            tools.problems
        );
    }
}

fn turn_while_calling(tool: &str, file: &str) -> crate::TurnNow {
    let world = tooled();
    let chain = &world.chain;
    commit(chain, ADA, &format!("/shared/tools/{tool}.toml"), file);
    let thread = world.opened("m1", "merge things", Some(WINDOW));
    chain.at(3, 0);
    let input = json!({ "repo": "notes", "number": 1, "expected_from": "a", "expected_into": "b" });
    model_says(chain, json!([tool_use("f1", tool, input)]), "tool_use");
    turn_now(chain, thread)
}

fn turn_now(chain: &MockChain, thread: u64) -> crate::TurnNow {
    let asked = Query::TurnsNow {
        conversations: vec![thread],
    };
    let Reply::TurnsNow(turns) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("TurnsNow answers TurnsNow")
    };
    turns[0].read().unwrap()
}

#[test]
fn a_tool_file_says_what_an_agent_does_and_its_picture_and_reads_as_its_name_without() {
    let named = "name = \"forge_merge\"\n";
    let says = "doing = \"merging a change\"\nicon = \"git-merge\"\n";
    let worded = MERGE.replace(named, &format!("{named}{says}"));
    let said = turn_while_calling("forge_merge", &worded);
    assert_eq!(said.latest, "merging a change");
    assert_eq!(said.icon.0.as_deref(), Some("git-merge"));
    let silent = turn_while_calling("forge_merge", MERGE);
    assert_eq!(silent.latest, "using forge merge");
    assert_eq!(silent.icon.0, None);
}

#[test]
fn a_workspace_tool_file_without_words_says_what_its_step_does_on_the_computer() {
    let world = workspaced(world());
    let chain = &world.chain;
    let thread = world.opened("m1", "read it", Some(WINDOW));
    chain.at(3, 0);
    let read = tool_use("r1", "read", json!({ "path": "/etc/hosts" }));
    model_says(chain, json!([read]), "tool_use");
    assert_eq!(turn_now(chain, thread).latest, "reading a file");
}
