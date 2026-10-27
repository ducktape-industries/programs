//! Optional agent setup assets travel with the founding, not with a node binary.

use std::fs;
use std::path::Path;

pub const ROOT: &str = "/shared/agents/default";

pub fn bundle(out: &Path) -> crate::Result<()> {
    let dir = out.join("default-agents");
    fs::create_dir_all(&dir)?;
    for (name, body) in [
        ("chief.md", include_str!("../agents/chief.md")),
        ("tech.md", include_str!("../agents/tech.md")),
        ("reviewer.md", include_str!("../agents/reviewer.md")),
        ("setup.py", include_str!("../agents/setup.py")),
        ("README.md", include_str!("../agents/README.md")),
    ] {
        fs::write(dir.join(name), body)?;
    }
    agent_ready(out, &dir)?;
    let manifest = serde_json::json!({
        "root": ROOT,
        "chunk_size": files::CHUNK_SIZE,
        "guard_key": files::guard_key(ROOT),
    });
    fs::write(dir.join("manifest.json"), serde_json::to_vec(&manifest)?)?;
    Ok(())
}

fn agent_ready(out: &Path, dir: &Path) -> crate::Result<()> {
    let mut founding: toml::Value = toml::from_str(crate::FOUNDING)?;
    let programs = founding
        .get_mut("programs")
        .and_then(toml::Value::as_array_mut)
        .ok_or("founding template has no programs")?;
    let chat = programs
        .iter_mut()
        .find(|entry| entry.get("id").and_then(toml::Value::as_str) == Some(chat::PROGRAM))
        .and_then(toml::Value::as_table_mut)
        .ok_or("founding template has no chat program")?;
    chat.insert(
        "params".into(),
        toml::Value::String("default-agents/chat.params".into()),
    );
    fs::write(
        dir.join("chat.params"),
        abi::encode(&vec![harness::PROGRAM.to_owned()]),
    )?;
    fs::write(
        out.join("agent-ready.toml"),
        toml::to_string_pretty(&founding)?,
    )?;
    Ok(())
}
