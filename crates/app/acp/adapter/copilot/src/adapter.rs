//! GitHub Copilot's command line, which speaks the protocol itself (`--acp`).
use acp_adapter_trait::{
    About, Adapter, Called, Fetch, Later, Line, Opening, SetUp, System, Value, alone, arguments,
    at_home, json,
};

const NAME: &str = "Copilot";
const ASKS_FIRST: &str = "https://agentclientprotocol.com/protocol/session-modes#agent";
const BUILDS: [(System, &[Fetch]); 4] = [
    (
        System::LinuxX64,
        &[Fetch::whole(
            "https://github.com/github/copilot-cli/releases/download/v1.0.129/copilot-linux-x64.tar.gz",
            "b505a3226876543e5f24a20fe00916b80ece8d349a78e7ab6d37dcb368bddf87",
        )],
    ),
    (
        System::LinuxArm64,
        &[Fetch::whole(
            "https://github.com/github/copilot-cli/releases/download/v1.0.129/copilot-linux-arm64.tar.gz",
            "cf54443fc1a324fa72eb1a5a94f22f622252b54bf43af7c9d8e892f155ea6701",
        )],
    ),
    (
        System::MacX64,
        &[Fetch::whole(
            "https://github.com/github/copilot-cli/releases/download/v1.0.129/copilot-darwin-x64.tar.gz",
            "43244295147a8cd36826374d5869d2b81bbf54feab27632fc54ac0dc0c6dc4db",
        )],
    ),
    (
        System::MacArm64,
        &[Fetch::whole(
            "https://github.com/github/copilot-cli/releases/download/v1.0.129/copilot-darwin-arm64.tar.gz",
            "27bfe735803d9b3aabfe1d56a56467e25b651314219c57f7c4657742d6cf1397",
        )],
    ),
];

pub struct AcpAdapterCopilot;

acp_adapter_trait::program!(
    AcpAdapterCopilot,
    crate::PROGRAM,
    "Lets somebody's own GitHub Copilot, GitHub's coding agent, work here as an agent of the network, on their computer and within their Copilot plan. Reach for it when somebody wants that agent to answer here: acp's SetUp then gives the line they paste and the command they approve, and acp's guide leads through it. It keeps nothing, holds no sign-in and starts nothing itself: acp asks it on the computer the agent runs on. Add it to a network that runs acp, and acp's Adapters lists it."
);

impl Adapter for AcpAdapterCopilot {
    fn about() -> About {
        About {
            product: "copilot".into(),
            name: "GitHub Copilot".into(),
            maker: "GitHub".into(),
            files: vec!["copilot".into()],
            terms: "GitHub offers its ACP server to other tools, as a preview that may change: https://docs.github.com/en/copilot/reference/copilot-cli-reference/acp-server".into(),
            tried: None,
            sign_ins: vec!["gho_".into(), "ghu_".into(), "ghp_".into(), "github_pat_".into()],
            reads: Later(None),
        }
    }

    /// The network's tools pass without a question by a word of its own (`--allow-tool`), and by another
    /// it asks a person in its replies, not by a form (`--no-ask-user`). A person signs in by a code, since
    /// its other way opens a browser on this very computer. The sign-in is kept in its home, because the
    /// system's own store isn't there for an agent that runs without a desktop.
    fn set_up(folder: &str, server: &str) -> Result<SetUp, program::Error> {
        let file = format!("{folder}/bin/copilot");
        let sign_in = at_home(folder, &format!("{file} login --device-code"));
        let kept_here = json!({ "storeTokenPlaintext": true });
        let line = Line::new(folder, "GitHub Copilot", &BUILDS)
            .at_home(".copilot/settings.json", &kept_here.to_string())
            .then(&sign_in);
        Ok(SetUp {
            install: line.text(),
            sign_in: alone(&sign_in),
            file,
            words: vec![
                "--acp".into(),
                "--no-ask-user".into(),
                format!("--allow-tool={server}"),
            ],
            parts: None,
            folder: format!("{folder}/home"),
            connect: vec![53, 443],
        })
    }

    fn opens(initialized: &Value, _system: &str) -> Option<Opening> {
        let is_it = initialized["agentInfo"]["name"] == NAME;
        is_it.then(|| Opening {
            asks_first: Some(ASKS_FIRST.into()),
            meta: None,
            takes_prompts_meanwhile: Later(false),
            asks_left: Later(None),
            sums_usage: Later(true),
        })
    }

    /// A title names the call, and Copilot writes it where the step is of no kind of its own. No question
    /// is about such a call, since those tools pass without one.
    fn calls(step: &Value, server: &str) -> Option<Called> {
        let is_told = step["sessionUpdate"] == "tool_call" && step["kind"] == "other";
        let title = step["title"].as_str().filter(|_| is_told)?;
        Some(Called {
            tool: title.strip_prefix(&format!("{server}-"))?.to_owned(),
            arguments: Some(arguments(&step["rawInput"])?),
        })
    }
}
