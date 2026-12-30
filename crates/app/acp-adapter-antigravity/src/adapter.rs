//! Google's Antigravity, which speaks the protocol itself (`acp`).
use acp_adapter_trait::{
    About, Adapter, Called, Fetch, Later, Line, Named, Opening, SetUp, System, Tried, Value, alone,
    at_home, json,
};

const NAME: &str = "Antigravity ACP Server";
const CALL: Named = Named {
    server: "ServerName",
    tool: "ToolName",
    arguments: "Arguments",
};
const BUILDS: [(System, &[Fetch]); 4] = [
    (
        System::LinuxX64,
        &[Fetch::whole(
            "https://storage.googleapis.com/antigravity-public/antigravity-cli/1.6.5-6320729260687360/linux-x64/cli_linux_x64.tar.gz",
            "308f1921e3148e6bd0a3414c033b2e131eca530016c633bb3a0283c7c2d5130b",
        )],
    ),
    (
        System::LinuxArm64,
        &[Fetch::whole(
            "https://storage.googleapis.com/antigravity-public/antigravity-cli/1.6.5-6320729260687360/linux-arm/cli_linux_arm64.tar.gz",
            "d6e8f61839a3a4a6fa9e81c2c2621dca02949173f1fa6bc5676f89b8b65abd77",
        )],
    ),
    (
        System::MacX64,
        &[Fetch::whole(
            "https://storage.googleapis.com/antigravity-public/antigravity-cli/1.6.5-6320729260687360/darwin-x64/cli_mac_x64.tar.gz",
            "012984681c8126407a1ee3aa1499b25fbe18e564aa7aa8e750544e932e588a45",
        )],
    ),
    (
        System::MacArm64,
        &[Fetch::whole(
            "https://storage.googleapis.com/antigravity-public/antigravity-cli/1.6.5-6320729260687360/darwin-arm/cli_mac_arm64.tar.gz",
            "f90ba4354af22903ceb09fa1ff134eda3ec96613510a7fdd65391550d71c531e",
        )],
    ),
];

/// Where it keeps its settings and its sign-in, in its home.
const KEEPS: &str = ".gemini/antigravity-cli";
/// It compares a rule with a command word by word, each whole, so one rule reads one word.
const WORDS_READ: usize = 8;

/// It is refused its own sign-in and these settings. A command that spells the path another way, or names
/// it later than the words read, still gets past.
fn settings(home: &str) -> String {
    let [sign_in, itself] =
        ["antigravity-oauth-token", "settings.json"].map(|file| format!("{home}/{KEEPS}/{file}"));
    let mut deny = vec![
        format!("read_file({sign_in})"),
        format!("write_file({sign_in})"),
        format!("write_file({itself})"),
    ];
    // the first also stands for a command it can't split, which it compares as a whole
    let begins = |word: usize| match word {
        0 => "(?s)".to_owned(),
        _ => ".* ".repeat(word),
    };
    let reads = |word| format!("command(regex:{}.*(oauth-token|[.]gemini).*)", begins(word));
    deny.extend((0..WORDS_READ).map(reads));
    json!({ "permissions": { "deny": deny } }).to_string()
}

pub struct AcpAdapterAntigravity;

acp_adapter_trait::program!(
    AcpAdapterAntigravity,
    crate::PROGRAM,
    "Lets somebody's own Antigravity, Google's coding agent, work here as an agent of the network, on their computer and within their Google plan. Reach for it when somebody wants that agent to answer here: acp's SetUp then gives the line they paste and the command they approve, and acp's guide leads through it. It keeps nothing, holds no sign-in and starts nothing itself: acp asks it on the computer the agent runs on. Add it to a network that runs acp, and acp's Adapters lists it."
);

impl Adapter for AcpAdapterAntigravity {
    fn about() -> About {
        About {
            product: "antigravity".into(),
            name: "Antigravity".into(),
            maker: "Google".into(),
            files: vec!["agy".into(), "antigravity".into()],
            terms: "Google offers `agy acp` to any client that speaks the protocol, within the plan of the person who has it: https://antigravity.google/docs/ide/extensions/acp/".into(),
            tried: Some(Tried {
                version: "1.6.4".into(),
                systems: vec!["Linux x86_64".into()],
            }),
            sign_ins: vec!["ya29.".into(), "1//0".into(), "AIza".into()],
        }
    }

    fn set_up(folder: &str, _server: &str) -> SetUp {
        let file = format!("{folder}/bin/antigravity");
        let sign_in = at_home(folder, &format!("{file} acp --login"));
        let home = format!("{folder}/home");
        let line = Line::new(folder, "Antigravity", &BUILDS)
            .at_home(&format!("{KEEPS}/settings.json"), &settings(&home))
            .then(&sign_in);
        SetUp {
            install: line.text(),
            sign_in: alone(&sign_in),
            file,
            words: vec!["acp".into(), "--disable-telemetry".into()],
            parts: None,
            folder: home,
            connect: vec![53, 443],
        }
    }

    fn opens(initialized: &Value, system: &str) -> Option<Opening> {
        if initialized["agentInfo"]["name"] != NAME {
            return None;
        }
        let its_own = &initialized["agentCapabilities"]["_meta"]["antigravity"];
        let takes_the_words = its_own["systemPrompt"]["append"] == true;
        let words = json!({ "antigravity": { "systemPrompt": { "append": system } } });
        Some(Opening {
            asks_first: Some("default".into()),
            meta: takes_the_words.then(|| words.to_string().into_bytes()),
            takes_prompts_meanwhile: Later(true),
        })
    }

    fn calls(step: &Value, server: &str) -> Option<Called> {
        CALL.read(step, server)
    }
}
