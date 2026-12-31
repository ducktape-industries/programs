//! Google's Gemini CLI, which speaks the protocol itself (`--acp`). It is one package and runs on Node.
use acp_adapter_trait::{
    About, Adapter, Called, Fetch, Later, Line, Open, Opening, Reads, SHORTEST_LINE, SetUp, System,
    Value, alone, files_in_a_line, json, node,
};

const NAME: &str = "gemini-cli";
/// Without it no server of tools is started, in a folder nobody has said yes to on its own screen.
const TRUSTS_ITS_FOLDER: (&str, &str) = ("GEMINI_CLI_TRUST_WORKSPACE", "true");
const GEMINI_CLI: Fetch = Fetch::package(
    "https://registry.npmjs.org/@google/gemini-cli/-/gemini-cli-0.74.1.tgz",
    "12d15ca4ec5e94022ef7a82ea18328beb3c785d3cdb5fc1c42504f84bf2ae412",
    "gemini-cli",
);
const BUILDS: [(System, &[Fetch]); 4] = [
    (
        System::LinuxX64,
        &[GEMINI_CLI, node::fetched(System::LinuxX64)],
    ),
    (
        System::LinuxArm64,
        &[GEMINI_CLI, node::fetched(System::LinuxArm64)],
    ),
    (System::MacX64, &[GEMINI_CLI, node::fetched(System::MacX64)]),
    (
        System::MacArm64,
        &[GEMINI_CLI, node::fetched(System::MacArm64)],
    ),
];

pub struct AcpAdapterGeminiCli;

acp_adapter_trait::program!(
    AcpAdapterGeminiCli,
    crate::PROGRAM,
    "Lets somebody's own Gemini CLI, Google's older coding agent, work here as an agent of the network, on their computer and by a Gemini API key of theirs. Whoever has a Google plan takes Antigravity. Reach for it when somebody wants that agent to answer here: acp's SetUp then gives the line they paste and the command they approve, and acp's guide leads through it. It keeps nothing, holds no sign-in and starts nothing itself: acp asks it on the computer the agent runs on. Add it to a network that runs acp, and acp's Adapters lists it."
);

impl Adapter for AcpAdapterGeminiCli {
    fn about() -> About {
        About {
            product: "gemini-cli".into(),
            name: "Gemini CLI".into(),
            maker: "Google".into(),
            files: vec!["gemini".into()],
            terms: "It takes a Gemini API key, paid by use, or a company's licence. Google's own plans don't cover it since 18 June 2026, and whoever has one takes Antigravity: https://geminicli.com/docs/get-started/authentication/".into(),
            tried: None,
            sign_ins: vec!["AIza".into(), "ya29.".into(), "1//0".into()],
            reads: Later(Some(Open::of(&Reads {
                media: vec!["application/pdf".into()],
                most: files_in_a_line(SHORTEST_LINE),
                how: None,
            }))),
        }
    }

    fn set_up(folder: &str, _server: &str) -> Result<SetUp, program::Error> {
        let bin = format!("{folder}/bin");
        let by_a_key = json!({ "security": { "auth": { "selectedType": "gemini-api-key" } } });
        let key = format!("{folder}/home/.gemini/.env");
        let sign_in = format!(
            "printf \"Your Gemini API key: \"; stty -echo; read -r k; stty echo; echo; umask 077; echo \"GEMINI_API_KEY=$k\" > {key}"
        );
        let starts = format!("{bin}/node {bin}/gemini-cli/bundle/gemini.js --acp");
        let line = Line::new(folder, "Gemini CLI", &BUILDS)
            .starts("gemini", &[TRUSTS_ITS_FOLDER], &starts)
            .at_home(".gemini/settings.json", &by_a_key.to_string())
            .then(&sign_in);
        Ok(SetUp {
            install: line.text(),
            sign_in: alone(&sign_in),
            file: format!("{bin}/start/gemini"),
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

    /// None shows what a tool is called with. A question names the server and the tool, a step only the
    /// tool's whole name, at the beginning of the id Gemini CLI gives it.
    fn calls(step: &Value, server: &str) -> Option<Called> {
        let its = &step["_meta"]["gemini-cli"]["mcp"];
        let tool = match step["sessionUpdate"].is_null() {
            true => its["tool_name"]
                .as_str()
                .filter(|_| its["server_name"] == server),
            false => {
                let (name, _) = step["toolCallId"].as_str()?.split_once("__")?;
                name.strip_prefix(&format!("mcp_{server}_"))
            }
        };
        let tool = tool.filter(|_| step["rawInput"].is_null())?;
        Some(Called {
            tool: tool.to_owned(),
            arguments: None,
        })
    }
}
