//! Claude Code, which speaks the protocol through a program that the protocol's own project publishes with
//! it in one archive (`claude-agent-acp`).
use acp_adapter_trait::{
    About, Adapter, Called, Fetch, Later, Line, Open, Opening, Reads, SetUp, System, Tried, Value,
    alone, arguments, at_home, files_in_a_line,
};

const NAME: &str = "@agentclientprotocol/claude-agent-acp";
const BUILDS: [(System, &[Fetch]); 4] = [
    (
        System::LinuxX64,
        &[Fetch::whole(
            "https://github.com/agentclientprotocol/claude-agent-acp/releases/download/v0.120.1/claude-agent-acp-linux-x64.tar.gz",
            "2822464cf5d98510b2e46c8dee2586e0947236dc78f5e28d3cd47ea698a2327f",
        )],
    ),
    (
        System::LinuxArm64,
        &[Fetch::whole(
            "https://github.com/agentclientprotocol/claude-agent-acp/releases/download/v0.120.1/claude-agent-acp-linux-arm64.tar.gz",
            "f6df703241e91656c9283fe3acfed5fcbd9137d419cf3e939e3f500356915972",
        )],
    ),
    (
        System::MacX64,
        &[Fetch::whole(
            "https://github.com/agentclientprotocol/claude-agent-acp/releases/download/v0.120.1/claude-agent-acp-darwin-x64.zip",
            "f800e0484c9b55f1acd3dc3e1008c88289aca5eb11fe1e0bace77c0757edaebd",
        )],
    ),
    (
        System::MacArm64,
        &[Fetch::whole(
            "https://github.com/agentclientprotocol/claude-agent-acp/releases/download/v0.120.1/claude-agent-acp-darwin-arm64.zip",
            "5321eed994dba4b8cdf382fd7f81440de799751b8db9a5229a03e4850a299aa8",
        )],
    ),
];

/// It closes a server that writes it a longer one.
const LONGEST_LINE: u64 = 16 * 1024 * 1024;
const HOW_IT_READS: &str =
    "Such a file is saved on your own disk and the result names its path: open that with `Read`.";

pub struct AcpAdapterClaudeCode;

acp_adapter_trait::program!(
    AcpAdapterClaudeCode,
    crate::PROGRAM,
    "Lets somebody's own Claude Code, Anthropic's coding agent, work here as an agent of the network, on their computer and within their Claude plan. Reach for it when somebody wants that agent to answer here: acp's SetUp then gives the line they paste and the command they approve, and acp's guide leads through it. It keeps nothing, holds no sign-in and starts nothing itself: acp asks it on the computer the agent runs on. Add it to a network that runs acp, and acp's Adapters lists it."
);

impl Adapter for AcpAdapterClaudeCode {
    fn about() -> About {
        About {
            product: "claude-code".into(),
            name: "Claude Code".into(),
            maker: "Anthropic".into(),
            files: vec!["claude-agent-acp".into(), "claude-code-acp".into()],
            terms: "Use through Anthropic's Agent SDK, which this is, counts against the person's Claude plan: https://support.claude.com/en/articles/15036540-use-the-claude-agent-sdk-with-your-claude-plan. The plan's limits assume the ordinary use of one person, and they sign in on Anthropic's own page: https://code.claude.com/docs/en/legal-and-compliance".into(),
            tried: Some(Tried {
                version: "0.120.1".into(),
                systems: vec!["Linux x86_64".into()],
            }),
            sign_ins: vec!["sk-ant-".into()],
            reads: Later(Some(Open::of(&Reads {
                media: vec!["application/pdf".into()],
                most: files_in_a_line(LONGEST_LINE),
                how: Some(HOW_IT_READS.into()),
            }))),
        }
    }

    fn set_up(folder: &str, _server: &str) -> Result<SetUp, program::Error> {
        let bin = format!("{folder}/bin");
        let sign_in = at_home(folder, &format!("{bin}/claude auth login"));
        let line = Line::new(folder, "Claude Code", &BUILDS).then(&sign_in);
        Ok(SetUp {
            install: line.text(),
            sign_in: alone(&sign_in),
            file: format!("{bin}/claude-agent-acp"),
            words: Vec::new(),
            parts: Some(bin),
            folder: format!("{folder}/home"),
            connect: vec![53, 443],
        })
    }

    fn opens(initialized: &Value, _system: &str) -> Option<Opening> {
        let is_it = initialized["agentInfo"]["name"] == NAME;
        is_it.then(|| Opening {
            asks_first: Some("default".into()),
            meta: None,
            takes_prompts_meanwhile: Later(false),
            asks_left: Later(None),
            sums_usage: Later(false),
        })
    }

    /// It names a step by its tool, a server's as `mcp__<server>__<tool>`. The title is its model's.
    fn calls(step: &Value, server: &str) -> Option<Called> {
        let tool = step["name"].as_str()?.strip_prefix("mcp__")?;
        let tool = tool.strip_prefix(server)?.strip_prefix("__")?;
        Some(Called {
            tool: tool.to_owned(),
            arguments: arguments(&step["rawInput"]),
        })
    }
}
