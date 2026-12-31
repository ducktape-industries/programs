//! OpenCode, which speaks the protocol itself (`acp`).
use acp_adapter_trait::{
    About, Adapter, Called, Fetch, Later, Line, Open, Opening, Reads, SetUp, System, Tried, Value,
    alone, arguments, at_home, files_in_a_line, json,
};

const NAME: &str = "OpenCode";
const SEARCH: &str = "OpenCode sends approved web searches to Exa, even if its settings file names another service or turns search off. Exa may keep the search words to improve its services. Leave private information out. Exa limits searches without a key. If you connected an Exa key, searches can cost money.";
const BUILDS: [(System, &[Fetch]); 4] = [
    (
        System::LinuxX64,
        &[Fetch::whole(
            "https://github.com/anomalyco/opencode/releases/download/v2.7.0/opencode-linux-x64.tar.gz",
            "da3079ad0a80fa2c4c751ac5a14e1d6f7877f2529cbc417a039fe563e7171c60",
        )],
    ),
    (
        System::LinuxArm64,
        &[Fetch::whole(
            "https://github.com/anomalyco/opencode/releases/download/v2.7.0/opencode-linux-arm64.tar.gz",
            "15ed34ebf68256a86b808ccbd99d32e9ab654186487c06d8199acb662edb498a",
        )],
    ),
    (
        System::MacX64,
        &[Fetch::whole(
            "https://github.com/anomalyco/opencode/releases/download/v2.7.0/opencode-darwin-x64.zip",
            "d6de7ff9c2d230d1db7b0ef7be6b94c586c6bf88c719b9b2c35be849b8781061",
        )],
    ),
    (
        System::MacArm64,
        &[Fetch::whole(
            "https://github.com/anomalyco/opencode/releases/download/v2.7.0/opencode-darwin-arm64.zip",
            "241b846a3008c6b5ca091f50d9cedcfcebd21b298d51e9b83c451bb2821a055c",
        )],
    ),
];

/// It takes a line of 16 MiB from a server, but hands what came in it on within itself, and its turn breaks
/// off on more than this.
const LONGEST_EVENT: u64 = 10 * 1024 * 1024;

/// It asks before nothing unless it is told to, and calls a server's tools from a script of its own that
/// a person can't read. So it is told to ask, but for what only reads and for the network's tools, and
/// to do without the script. Its question form goes too: nobody sees one here, and it then goes on
/// without an answer. After permission to search it asks which service to use in a separate form unless
/// one is named. Pin the one the person was told about: `random` can retry elsewhere.
fn settings(server: &str) -> String {
    let rule =
        |action: &str, effect: &str| json!({ "action": action, "resource": "*", "effect": effect });
    let rules = [
        rule("*", "ask"),
        rule("read", "allow"),
        rule("glob", "allow"),
        rule("grep", "allow"),
        rule("execute", "deny"),
        rule("question", "deny"),
        rule(&format!("{server}_*"), "allow"),
    ];
    json!({ "permissions": rules, "websearch": { "provider": "exa" } }).to_string()
}

pub struct AcpAdapterOpencode;

acp_adapter_trait::program!(
    AcpAdapterOpencode,
    crate::PROGRAM,
    "Lets somebody's own OpenCode, an open source coding agent, work here as an agent of the network, on their computer and by whichever provider they give it, or by its own free models with no sign-in at all. Reach for it when somebody wants that agent to answer here: acp's SetUp then gives the line they paste and the command they approve, and acp's guide leads through it. It keeps nothing, holds no sign-in and starts nothing itself: acp asks it on the computer the agent runs on. Add it to a network that runs acp, and acp's Adapters lists it."
);

impl Adapter for AcpAdapterOpencode {
    fn about() -> About {
        About {
            product: "opencode".into(),
            name: "OpenCode".into(),
            maker: "Anomaly".into(),
            files: vec!["opencode".into()],
            terms: format!(
                "Open source, under the MIT licence. It answers by its own free models, or by a provider the person signs in to, whose terms then count: https://opencode.ai/docs/providers/\n{SEARCH} See https://exa.ai/docs/get-started/exa-mcp and https://exa.imgix.net/site/documents/terms-of-service.pdf"
            ),
            tried: Some(Tried {
                version: "2.7.0".into(),
                systems: vec!["Linux x86_64".into()],
            }),
            sign_ins: Vec::new(),
            reads: Later(Some(Open::of(&Reads {
                media: vec!["application/pdf".into()],
                most: files_in_a_line(LONGEST_EVENT),
                how: None,
            }))),
        }
    }

    /// It needs no sign-in, so the line ends without one.
    fn set_up(folder: &str, server: &str) -> Result<SetUp, program::Error> {
        let bin = format!("{folder}/bin");
        let settings = settings(server);
        let variables = [
            ("OPENCODE_CONFIG_CONTENT", settings.as_str()),
            ("OPENCODE_DISABLE_AUTOUPDATE", "true"),
        ];
        let line = Line::new(folder, "OpenCode", &BUILDS)
            .starts("opencode", &variables, &format!("{bin}/opencode acp"))
            .then(&format!("echo '{SEARCH}'"));
        Ok(SetUp {
            install: line.text(),
            sign_in: alone(&at_home(folder, &format!("{bin}/opencode auth login"))),
            file: format!("{bin}/start/opencode"),
            words: Vec::new(),
            parts: Some(bin),
            folder: format!("{folder}/home"),
            connect: vec![53, 443],
        })
    }

    fn opens(initialized: &Value, _system: &str) -> Option<Opening> {
        let is_it = initialized["agentInfo"]["name"] == NAME;
        is_it.then_some(Opening {
            asks_first: None,
            meta: None,
            takes_prompts_meanwhile: Later(false),
            asks_left: Later(None),
            sums_usage: Later(false),
        })
    }

    /// It names a step by its tool, a server's as `<server>_<tool>`.
    fn calls(step: &Value, server: &str) -> Option<Called> {
        let tool = step["name"].as_str()?.strip_prefix(server)?;
        Some(Called {
            tool: tool.strip_prefix('_')?.to_owned(),
            arguments: arguments(&step["rawInput"]),
        })
    }
}
