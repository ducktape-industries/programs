//! Google's Antigravity, which speaks the protocol itself (`acp`).
use acp_adapter_trait::{
    About, Adapter, Called, Fetch, Lasts, Later, Limit, Line, Named, Open, Opening, Reads, SetUp,
    System, Tried, Value, alone, at_home, json, unix_ms,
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

/// What its `read_file` handed a model whole, each tried with 1.6.5 as the answer of an MCP server's tool.
const READS: [&str; 10] = [
    "application/pdf",
    "video/mp4",
    "video/quicktime",
    "video/webm",
    "audio/mp4",
    "audio/mpeg",
    "audio/ogg",
    "audio/wav",
    "audio/flac",
    "audio/aac",
];
/// It hears an MCP server by lines, one an answer, and past 16 MiB on one it closes the server, with every
/// tool of it. Files that have so much together fit one as base64, with a mebibyte for the words beside them.
const MOST_READ: u64 = 11 * 1024 * 1024;
const HOW_IT_READS: &str = "Such a file is saved on your own disk and the result names its path: open that with `read_file`. Of a film it shows one picture a second unless `VideoOptions` ask for more, so where something moves, flashes or follows a press, take 10 or more a second over the seconds that matter.";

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

/// The length of a limit, which only its name tells. One of another name is shown by that.
fn lasts(name: &str) -> Option<Lasts> {
    match name {
        "Five Hour Limit" => Some(Lasts::Minutes(5 * 60)),
        "Weekly Limit" => Some(Lasts::Minutes(7 * 24 * 60)),
        _ => None,
    }
}

/// Such as `Weekly Limit Remaining: 88% (resets 2026-12-31 10:05 UTC)`. It names no reset where nothing is
/// used yet.
fn limit(line: &str, part: Option<String>) -> Option<Limit> {
    let (name, says) = line.split_once(" Remaining: ")?;
    let (left, then) = says.split_once('%')?;
    let left: f64 = left.parse().ok()?;
    if !(0. ..=100.).contains(&left) {
        return None;
    }
    let resets = match then {
        "" => None,
        then => {
            let at = then.strip_prefix(" (resets ")?.strip_suffix(" UTC)")?;
            Some(unix_ms(&format!("{at}:00Z"))?)
        }
    };
    Some(Limit {
        name: Some(name.to_owned()),
        part,
        lasts: lasts(name),
        used: ((100. - left) * 10_000.).round() as u32,
        resets,
    })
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
            reads: Later(Some(Open::of(&Reads {
                media: READS.map(str::to_owned).to_vec(),
                most: MOST_READ,
                how: Some(HOW_IT_READS.to_owned()),
            }))),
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
            asks_left: Later(Some("/usage".into())),
        })
    }

    /// It lists the limits under `### Quota`, by the models they hold for, and says what is left of each. A
    /// share it writes in a way not known here has the whole of it unread.
    fn left(answer: &str) -> Option<Vec<Limit>> {
        let (_, quota) = answer.split_once("### Quota\n")?;
        let quota = quota.split("### ").next()?;
        let mut part = None;
        let mut limits = Vec::new();
        for line in quota.lines() {
            let line = line.trim().trim_start_matches("- ");
            let models = line
                .strip_prefix("**")
                .and_then(|line| line.strip_suffix("**"));
            if models.is_some() {
                part = models.map(str::to_owned);
            } else if line.contains('%') {
                limits.push(limit(line, part.clone())?);
            }
        }
        (!limits.is_empty()).then_some(limits)
    }

    fn calls(step: &Value, server: &str) -> Option<Called> {
        CALL.read(step, server)
    }
}
