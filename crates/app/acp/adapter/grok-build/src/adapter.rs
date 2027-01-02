//! Grok Build speaks the Agent Client Protocol itself (`grok agent stdio`).
use acp_adapter_trait::{
    About, Adapter, Called, Later, Opening, SetUp, Value, alone, arguments, at_home, json,
};

pub struct AcpAdapterGrokBuild;

acp_adapter_trait::program!(
    AcpAdapterGrokBuild,
    crate::PROGRAM,
    "Lets somebody's own Grok Build, xAI's coding agent, answer here from their computer with their own Grok sign-in. Use acp's SetUp for the line they paste and the command they approve, and its guide for the steps. This program keeps nothing, holds no sign-in and starts nothing itself. Add it to a network that runs acp, and acp's Adapters lists it."
);

impl Adapter for AcpAdapterGrokBuild {
    fn about() -> About {
        About {
            product: "grok-build".into(),
            name: "Grok Build".into(),
            maker: "xAI".into(),
            files: vec!["grok".into()],
            terms: "xAI describes using Grok Build from apps of your own over ACP: https://github.com/xai-org/grok-build/blob/main/crates/codegen/xai-grok-pager/docs/user-guide/15-agent-mode.md. That does not say which plans allow an agent to answer here. Check your plan before signing in.".into(),
            tried: None,
            sign_ins: vec!["xai-".into(), "eyJhbGciOi".into()],
            reads: Later(None),
        }
    }

    fn set_up(folder: &str, _server: &str) -> Result<SetUp, program::Error> {
        let file = format!("{folder}/bin/grok");
        let home = format!("{folder}/home");
        let login = at_home(
            folder,
            &format!("{file} --no-auto-update login --device-auth"),
        );
        let sign_in = format!("cd {home} && {login}");
        Ok(SetUp {
            install: crate::install::line(folder, &sign_in),
            sign_in: alone(&sign_in),
            file,
            words: vec![
                "--no-auto-update".into(),
                "agent".into(),
                "--no-leader".into(),
                "stdio".into(),
            ],
            parts: None,
            folder: home,
            connect: vec![53, 443],
        })
    }

    fn opens(initialized: &Value, system: &str) -> Option<Opening> {
        (initialized["_meta"]["grokShell"] == true).then(|| Opening {
            asks_first: None,
            meta: Some(
                json!({"rules": system, "yoloMode": false, "autoMode": false})
                    .to_string()
                    .into_bytes(),
            ),
            takes_prompts_meanwhile: Later(false),
            asks_left: Later(None),
            sums_usage: Later(false),
        })
    }

    fn calls(step: &Value, server: &str) -> Option<Called> {
        let identity = &step["_meta"]["x.ai/tool"];
        let dispatch = identity["version"] == 1
            && identity["namespace"] == "grok_build"
            && identity["kind"] == "use_tool"
            && identity["name"] == "use_tool"
            && identity.get("input").is_none()
            && step.get("kind").is_none_or(|kind| kind == "other");
        if !dispatch {
            return None;
        }
        let input = step["rawInput"].as_object()?;
        let name = input.get("tool_name")?.as_str()?;
        let inline = match input.get("variant") {
            None => input.len() == 2,
            Some(variant) => *variant == "UseTool" && input.len() == 3 && step["title"] == name,
        };
        if !inline {
            return None;
        }
        let (owner, tool) = name.split_once("__")?;
        let one_call = owner == server
            && !owner.is_empty()
            && !tool.is_empty()
            && !tool.starts_with('_')
            && !tool.contains("__")
            && tool
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'));
        if !one_call {
            return None;
        }
        Some(Called {
            tool: tool.to_owned(),
            arguments: Some(arguments(input.get("tool_input")?)?),
        })
    }
}
