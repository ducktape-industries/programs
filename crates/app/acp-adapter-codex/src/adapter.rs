//! Codex, which speaks the protocol through a package that the protocol's own project publishes
//! (`codex-acp`). It runs on Node and starts Codex's own program beside it.
use acp_adapter_trait::{
    About, Adapter, Called, Fetch, Later, Line, Named, Opening, SetUp, System, Value, alone,
    at_home, node,
};

const NAME: &str = "@agentclientprotocol/codex-acp";
/// It asks before each command and each change of a file, and leaves it to the computer what those can
/// reach. It has this mode only where it is told that it runs confined.
const ASKS_FIRST: &str = "external-sandbox";
const CALL: Named = Named {
    server: "server",
    tool: "tool",
    arguments: "arguments",
};
const CODEX_ACP: Fetch = Fetch::package(
    "https://registry.npmjs.org/@agentclientprotocol/codex-acp/-/codex-acp-2.18.0.tgz",
    "f48fb195c509ddff3e9f881470bb96398f9decf449a87cb02f92567110aceb13",
    "codex-acp",
);
const BUILDS: [(System, &[Fetch]); 4] = [
    (
        System::LinuxX64,
        &[
            CODEX_ACP,
            node::fetched(System::LinuxX64),
            engine(
                "https://registry.npmjs.org/@openai/codex/-/codex-0.180.0-linux-x64.tgz",
                "237ce4730665925c4d49d870daf3a26605a24fdc60987abc939c47085ab44571",
            ),
        ],
    ),
    (
        System::LinuxArm64,
        &[
            CODEX_ACP,
            node::fetched(System::LinuxArm64),
            engine(
                "https://registry.npmjs.org/@openai/codex/-/codex-0.180.0-linux-arm64.tgz",
                "c023b0091a4ecbd300f3dccdda38c65b325149569afd3b23878a151ee6372c12",
            ),
        ],
    ),
    (
        System::MacX64,
        &[
            CODEX_ACP,
            node::fetched(System::MacX64),
            engine(
                "https://registry.npmjs.org/@openai/codex/-/codex-0.180.0-darwin-x64.tgz",
                "d02fed5ece3dce52df303440474dc1a747327a5c7e490541ed13a5652902daa7",
            ),
        ],
    ),
    (
        System::MacArm64,
        &[
            CODEX_ACP,
            node::fetched(System::MacArm64),
            engine(
                "https://registry.npmjs.org/@openai/codex/-/codex-0.180.0-darwin-arm64.tgz",
                "d1aceda1320d5ef95be559d97745e5d3c9034989377f0840efa3bd6b3c5c0e94",
            ),
        ],
    ),
];

/// Codex's own program, whose files lie under the name of the system in its package.
const fn engine(address: &'static str, sha256: &'static str) -> Fetch {
    Fetch {
        address,
        sha256,
        into: "codex",
        under: 3,
        only: None,
    }
}

pub struct AcpAdapterCodex;

acp_adapter_trait::program!(
    AcpAdapterCodex,
    crate::PROGRAM,
    "Lets somebody's own Codex, OpenAI's coding agent, work here as an agent of the network, on their computer and within their ChatGPT plan. Reach for it when somebody wants that agent to answer here: acp's SetUp then gives the line they paste and the command they approve, and acp's guide leads through it. It keeps nothing, holds no sign-in and starts nothing itself: acp asks it on the computer the agent runs on. Add it to a network that runs acp, and acp's Adapters lists it."
);

impl Adapter for AcpAdapterCodex {
    fn about() -> About {
        About {
            product: "codex".into(),
            name: "Codex".into(),
            maker: "OpenAI".into(),
            files: vec!["codex-acp".into()],
            terms: "A person signs in with their own ChatGPT plan. OpenAI doesn't permit that sign-in for commercial or hosted services: https://learn.chatgpt.com/docs/app-server".into(),
            tried: None,
            sign_ins: vec!["sk-proj-".into(), "eyJhbGciOi".into()],
            reads: Later(None),
        }
    }

    fn set_up(folder: &str, _server: &str) -> Result<SetUp, program::Error> {
        let bin = format!("{folder}/bin");
        let codex = format!("{bin}/codex/bin/codex");
        let sign_in = at_home(folder, &format!("{codex} login --device-auth"));
        let variables = [
            ("CODEX_PATH", codex.as_str()),
            ("CODEX_ACP_EXTERNAL_SANDBOX", "true"),
        ];
        let starts = format!("{bin}/node {bin}/codex-acp/dist/index.js");
        let line = Line::new(folder, "Codex", &BUILDS)
            .starts("codex-acp", &variables, &starts)
            .then(&sign_in);
        Ok(SetUp {
            install: line.text(),
            sign_in: alone(&sign_in),
            file: format!("{bin}/start/codex-acp"),
            words: Vec::new(),
            parts: Some(bin),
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
            sums_usage: Later(false),
        })
    }

    fn calls(step: &Value, server: &str) -> Option<Called> {
        CALL.read(step, server)
    }
}
