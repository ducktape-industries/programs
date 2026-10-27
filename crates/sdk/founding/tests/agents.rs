//! The optional defaults ship as inert assets and retain network-local model settings.

use std::fs;

#[test]
fn agent_assets_are_complete_and_do_not_change_the_founding() {
    let out = tempfile::tempdir().unwrap();
    founding::agents::bundle(out.path()).unwrap();
    let dir = out.path().join("default-agents");
    let manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(dir.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(manifest["root"], founding::agents::ROOT);
    assert_eq!(manifest["chunk_size"], files::CHUNK_SIZE);
    assert_eq!(
        manifest["guard_key"],
        serde_json::json!(files::guard_key(founding::agents::ROOT))
    );
    for name in [
        "chief.md",
        "tech.md",
        "reviewer.md",
        "setup.py",
        "README.md",
    ] {
        let asset = fs::read_to_string(dir.join(name)).unwrap();
        assert!(!asset.trim().is_empty(), "{name}");
    }
    assert!(!out.path().join("founding.toml").exists());
}

#[test]
fn prompt_bodies_remain_separate_from_model_configuration() {
    for body in [
        include_str!("../agents/chief.md"),
        include_str!("../agents/tech.md"),
        include_str!("../agents/reviewer.md"),
    ] {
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
fn agent_ready_selects_only_the_installed_harness_as_chat_proxy() {
    let out = tempfile::tempdir().unwrap();
    founding::agents::bundle(out.path()).unwrap();
    let mut selected: toml::Value =
        toml::from_str(&fs::read_to_string(out.path().join("agent-ready.toml")).unwrap()).unwrap();
    let ordinary: toml::Value = toml::from_str(founding::FOUNDING).unwrap();
    let chat = selected["programs"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|entry| entry["id"].as_str() == Some(chat::PROGRAM))
        .unwrap()
        .as_table_mut()
        .unwrap();
    let params = chat.remove("params").unwrap();
    assert_eq!(params.as_str(), Some("default-agents/chat.params"));
    let proxies: Vec<String> =
        abi::decode(&fs::read(out.path().join(params.as_str().unwrap())).unwrap()).unwrap();
    assert_eq!(proxies, [harness::PROGRAM]);
    assert!(
        ordinary["programs"]
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| {
                entry["id"].as_str() == Some(proxies[0].as_str())
                    && entry["code"].as_str() == Some("harness.wasm")
            })
    );
    assert_eq!(selected, ordinary);
}
