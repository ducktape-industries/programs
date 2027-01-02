//! Cursor's command line, which speaks the protocol itself (`acp`).
use acp_adapter_trait::{
    About, Adapter, Called, Fetch, Later, Line, Named, Opening, SetUp, System, Value, alone,
    at_home, json,
};

/// It gives no name. This is how one signs in to it, and to nothing else.
const SIGNS_IN: &str = "cursor_login";
const CALL: Named = Named {
    server: "providerIdentifier",
    tool: "toolName",
    arguments: "args",
};
const BUILDS: [(System, &[Fetch]); 4] = [
    (
        System::LinuxX64,
        &[Fetch::whole(
            "https://downloads.cursor.com/lab/2026.12.23-045d656/linux/x64/agent-cli-package.tar.gz",
            "a3e30342107d18925ec8f0caaddfdaea187ea05b7d8498259c34e3bbb5635094",
        )],
    ),
    (
        System::LinuxArm64,
        &[Fetch::whole(
            "https://downloads.cursor.com/lab/2026.12.23-045d656/linux/arm64/agent-cli-package.tar.gz",
            "9e4036633c7f34754a335156876a5bd257c97387e8f2de39277205ecbaaa004d",
        )],
    ),
    (
        System::MacX64,
        &[Fetch::whole(
            "https://downloads.cursor.com/lab/2026.12.23-045d656/darwin/x64/agent-cli-package.tar.gz",
            "0299749f699ec2ad2f72f269c205e071cbad51696e09e8e2012fdb716ca5a59a",
        )],
    ),
    (
        System::MacArm64,
        &[Fetch::whole(
            "https://downloads.cursor.com/lab/2026.12.23-045d656/darwin/arm64/agent-cli-package.tar.gz",
            "9bc6d9a99fe771015175a198dc2fd727d5d782ebc12cb1b4642ad3a2ec74189a",
        )],
    ),
];

pub struct AcpAdapterCursor;

acp_adapter_trait::program!(
    AcpAdapterCursor,
    crate::PROGRAM,
    "Lets somebody's own Cursor, the coding agent of that name, work here as an agent of the network, on their computer and within their Cursor plan. Reach for it when somebody wants that agent to answer here: acp's SetUp then gives the line they paste and the command they approve, and acp's guide leads through it. It keeps nothing, holds no sign-in and starts nothing itself: acp asks it on the computer the agent runs on. Add it to a network that runs acp, and acp's Adapters lists it."
);

impl Adapter for AcpAdapterCursor {
    fn about() -> About {
        About {
            product: "cursor".into(),
            name: "Cursor".into(),
            maker: "Anysphere".into(),
            files: vec!["cursor-agent".into()],
            terms: "Cursor offers ACP for clients of one's own: https://cursor.com/docs/cli/acp. Its acceptable use policy rules out access by automated means: https://cursor.com/acceptable-use-policy. Which of the two counts for an agent that answers here isn't clear, so whoever has the plan decides that before they sign in.".into(),
            tried: None,
            sign_ins: vec!["crsr_".into(), "eyJhbGciOi".into()],
            reads: Later(None),
        }
    }

    fn set_up(folder: &str, server: &str) -> Result<SetUp, program::Error> {
        let bin = format!("{folder}/bin");
        let file = format!("{bin}/dist-package/cursor-agent");
        let allowed = json!({
            "version": 1,
            "editor": { "vimMode": false },
            "permissions": { "allow": [format!("Mcp({server}:*)")], "deny": [] },
        });
        let sign_in = at_home(folder, &format!("{file} login"));
        let line = Line::new(folder, "Cursor", &BUILDS)
            .at_home(".cursor/cli-config.json", &allowed.to_string())
            .then(&sign_in);
        Ok(SetUp {
            install: line.text(),
            sign_in: alone(&sign_in),
            file,
            words: vec!["acp".into()],
            parts: Some(bin),
            folder: format!("{folder}/home"),
            connect: vec![53, 443],
        })
    }

    fn opens(initialized: &Value, _system: &str) -> Option<Opening> {
        let mut ways = initialized["authMethods"].as_array()?.iter();
        let is_it = initialized["agentInfo"].is_null() && ways.any(|way| way["id"] == SIGNS_IN);
        is_it.then(|| Opening {
            asks_first: Some("agent".into()),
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
