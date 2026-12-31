//! The team a founding seeds: the prompts and workspace tools `onboarding.toml` names, which
//! `starting-team` bakes in.
use std::fs;
use std::path::Path;

use model_adapter_anthropic::ModelAdapterAnthropic;
use model_adapter_google::ModelAdapterGoogle;
use model_adapter_llamacpp::ModelAdapterLlamacpp;
use model_adapter_openai::ModelAdapterOpenai;
use model_adapter_trait::Adapter;
use model_adapter_vllm::ModelAdapterVllm;

fn onboarding() -> toml::Value {
    toml::from_str(include_str!("../onboarding.toml")).unwrap()
}

fn names_of_every_provider_and_its_models() -> Vec<String> {
    let providers = [
        ModelAdapterAnthropic::about(),
        ModelAdapterGoogle::about(),
        ModelAdapterLlamacpp::about(),
        ModelAdapterOpenai::about(),
        ModelAdapterVllm::about(),
    ];
    let names = providers.into_iter().flat_map(|provider| {
        let models = provider.naming.map(|naming| naming.prefix);
        [provider.name, provider.product].into_iter().chain(models)
    });
    names.map(|name| name.to_lowercase()).collect()
}

#[test]
fn every_member_has_a_prompt_that_takes_any_model_and_names_none() {
    let onboarding = onboarding();
    let members = onboarding["members"].as_array().unwrap();
    let prompts: Vec<&str> = (members.iter())
        .map(|member| member["prompt"].as_str().unwrap())
        .collect();
    assert_eq!(
        prompts,
        ["agents/chief.md", "agents/tech.md", "agents/reviewer.md"]
    );
    let names = names_of_every_provider_and_its_models();
    for prompt in prompts {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(prompt);
        let body = fs::read_to_string(path).unwrap();
        assert!(!body.starts_with("+++"));
        let said = body.to_lowercase();
        for name in &names {
            assert!(!said.contains(name), "{prompt} names {name}");
        }
        let config = format!(
            "+++\nprovider = \"local\"\nmodel = \"chosen-model\"\nmax_tokens = 1\n+++\n{body}"
        );
        let parsed = harness::Config::parse(config.as_bytes()).unwrap();
        assert_eq!(parsed.model, "chosen-model");
        assert_eq!(parsed.system, body.trim());
    }
}

#[test]
fn a_guide_has_each_heading_a_prompt_sends_its_agent_to() {
    let named = |text: &str, before: &str| {
        let after = text.split_once(before).unwrap().1;
        after.split_once('"').unwrap().0.to_owned()
    };
    let mut sent = 0;
    for prompt in ["agents/chief.md", "agents/tech.md", "agents/reviewer.md"] {
        let here = Path::new(env!("CARGO_MANIFEST_DIR"));
        let body = fs::read_to_string(here.join(prompt)).unwrap();
        for asked in body.split("`network_schema {").skip(1) {
            let asked = asked.split_once("}`").unwrap().0;
            if !asked.contains("heading: ") {
                continue;
            }
            let program = named(asked, "program: \"");
            let heading = named(asked, "heading: \"");
            let name = program.trim_start_matches("ducktape-industries/");
            let crates = here.join("../..");
            let guide = [
                format!("system/{name}"),
                format!("app/{name}"),
                format!("halo-extension-{name}/chain"),
            ]
            .iter()
            .find_map(|of| fs::read_to_string(crates.join(of).join("README.md")).ok())
            .unwrap();
            assert!(
                guide.lines().any(|line| line == heading),
                "{prompt} sends its agent to {program}'s {heading}"
            );
            sent += 1;
        }
    }
    assert!(sent > 0);
}

/// Chief sends it as it stands there, without reading the op's shape first, since whoever asked waits
/// for as long as it reads.
#[test]
fn the_op_chiefs_prompt_spells_out_opens_a_task_for_tech_under_a_message() {
    let prompt = include_str!("../agents/chief.md");
    let spelled = prompt.split_once("```json\n").unwrap().1;
    let spelled = spelled.split_once("```").unwrap().0;
    let filled = spelled
        .replace("<the account of whoever asked>", "7")
        .replace("<tech's account>", "8")
        .replace(
            "<large while its design is open, middle to build it, small to land it>",
            "middle",
        );
    let op: serde_json::Value = serde_json::from_str(&filled).unwrap();
    let schema = borsh::schema_container_of::<task::Op>();
    let bytes = borsh_json::encode(&schema, schema.declaration(), "op", &op).unwrap();
    let task::Op::OpenSized {
        requester,
        owner,
        parent,
        ..
    } = borsh::from_slice(&bytes).unwrap()
    else {
        panic!("{op} opens no task under a message");
    };
    assert_eq!((requester, owner), (Some(7), Some(8)));
    assert!(parent.is_some_and(|at| at.starts_with(&format!("@{}/", chat::PROGRAM))));
}

#[test]
fn every_workspace_tool_names_a_workspace_tool_and_leaves_the_node_to_the_founding() {
    let onboarding = onboarding();
    let folder = onboarding["workspace"]["tools"].as_str().unwrap();
    let known = ["bash", "stop", "read", "write", "edit", "grep", "glob"];
    let tools = Path::new(env!("CARGO_MANIFEST_DIR")).join(folder);
    let mut steps = 0;
    for entry in fs::read_dir(tools).unwrap() {
        let path = entry.unwrap().path();
        let tool: toml::Value = toml::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        for step in tool["step"].as_array().unwrap() {
            let named = step["tool"].as_str().unwrap();
            assert!(known.contains(&named), "{} names {named}", path.display());
            assert!(step.get("workspace").is_none() && step.get("service").is_none());
            steps += 1;
        }
    }
    assert!(steps >= known.len());
}
