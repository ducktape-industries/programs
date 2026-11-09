//! The onboarding a founding carries for the app's Start: `onboarding.toml` and every file it
//! names, at the same paths under the founding's `onboarding/`, which the node hands the app.

use std::fs;
use std::path::{Path, PathBuf};

pub const FOLDER: &str = "onboarding";
pub const FILE: &str = "onboarding.toml";

pub fn bundle(out: &Path) -> crate::Result<()> {
    let source = Path::new(env!("CARGO_MANIFEST_DIR"));
    let dir = out.join(FOLDER);
    let text = fs::read_to_string(source.join(FILE))?;
    for path in named(source, &toml::from_str(&text)?)? {
        let to = dir.join(&path);
        fs::create_dir_all(to.parent().ok_or("an onboarding file has no folder")?)?;
        fs::copy(source.join(&path), to)?;
    }
    fs::write(dir.join(FILE), text)?;
    Ok(())
}

pub fn named(source: &Path, manifest: &toml::Value) -> crate::Result<Vec<PathBuf>> {
    let members = (manifest.get("members"))
        .and_then(toml::Value::as_array)
        .ok_or("onboarding.toml names no members")?;
    let mut paths = Vec::new();
    for member in members {
        let prompt = (member.get("prompt"))
            .and_then(toml::Value::as_str)
            .ok_or("an onboarding member names no prompt")?;
        paths.push(PathBuf::from(prompt));
    }
    let tools = (manifest.get("workspace"))
        .and_then(|workspace| workspace.get("tools"))
        .and_then(toml::Value::as_str)
        .ok_or("onboarding.toml names no folder of workspace tools")?;
    let mut listed = Vec::new();
    for entry in fs::read_dir(source.join(tools))? {
        let name = entry?.file_name();
        listed.push(Path::new(tools).join(name));
    }
    listed.sort();
    paths.extend(listed);
    Ok(paths)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_onboarding_names_each_prompt_and_every_workspace_tool() {
        let source = Path::new(env!("CARGO_MANIFEST_DIR"));
        let text = fs::read_to_string(source.join(FILE)).unwrap();
        let paths = named(source, &toml::from_str(&text).unwrap()).unwrap();
        let prompts = ["agents/chief.md", "agents/tech.md", "agents/reviewer.md"];
        assert_eq!(paths[..3], prompts.map(PathBuf::from));
        assert_eq!(paths.len(), 3 + 8);
        assert!(paths.contains(&PathBuf::from("tools/bash.toml")));
        assert!(paths.iter().all(|path| source.join(path).is_file()));
    }

    #[test]
    fn every_workspace_tool_names_a_workspace_tool_and_leaves_the_node_to_start() {
        let source = Path::new(env!("CARGO_MANIFEST_DIR"));
        let text = fs::read_to_string(source.join(FILE)).unwrap();
        let manifest: toml::Value = toml::from_str(&text).unwrap();
        let tools = manifest["workspace"]["tools"].as_str().unwrap();
        let known = ["bash", "stop", "read", "write", "edit", "grep", "glob"];
        for entry in fs::read_dir(source.join(tools)).unwrap() {
            let path = entry.unwrap().path();
            let text = fs::read_to_string(&path).unwrap();
            let tool: toml::Value = toml::from_str(&text).unwrap();
            for step in tool["step"].as_array().unwrap() {
                let named = step["tool"].as_str().unwrap();
                assert!(known.contains(&named), "{} names {named}", path.display());
                assert!(step.get("workspace").is_none() && step.get("service").is_none());
            }
        }
    }

    #[test]
    fn a_bundle_lays_the_onboarding_out_as_its_source_names_it() {
        let out = tempfile::tempdir().unwrap();
        bundle(out.path()).unwrap();
        let dir = out.path().join(FOLDER);
        let source = Path::new(env!("CARGO_MANIFEST_DIR"));
        for path in [FILE, "agents/chief.md", "tools/write.toml"] {
            let packed = fs::read(dir.join(path)).unwrap();
            assert_eq!(packed, fs::read(source.join(path)).unwrap());
        }
    }
}
