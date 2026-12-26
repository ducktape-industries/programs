//! The team a founding seeds: the prompts and workspace tools `onboarding.toml` names, which
//! `starting-team` bakes in.
use std::fs;
use std::path::Path;

fn onboarding() -> toml::Value {
    toml::from_str(include_str!("../onboarding.toml")).unwrap()
}

#[test]
fn every_member_has_a_prompt_that_takes_any_model() {
    let onboarding = onboarding();
    let members = onboarding["members"].as_array().unwrap();
    let prompts: Vec<&str> = (members.iter())
        .map(|member| member["prompt"].as_str().unwrap())
        .collect();
    assert_eq!(
        prompts,
        ["agents/chief.md", "agents/tech.md", "agents/reviewer.md"]
    );
    for prompt in prompts {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(prompt);
        let body = fs::read_to_string(path).unwrap();
        assert!(!body.starts_with("+++"));
        assert_eq!(
            body.lines().next(),
            Some("You are a Claude agent, built on Anthropic's Claude Agent SDK.")
        );
        let config = format!(
            "+++\nprovider = \"local\"\nmodel = \"chosen-model\"\nmax_tokens = 1\n+++\n{body}"
        );
        let parsed = harness::Config::parse(config.as_bytes()).unwrap();
        assert_eq!(parsed.model, "chosen-model");
        assert_eq!(parsed.system, body.trim());
    }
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
