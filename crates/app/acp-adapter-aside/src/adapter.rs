//! Aside, which speaks the protocol by `aside.pl`: it runs Aside's own command and passes on what that
//! writes as it goes.
use acp_adapter_trait::{About, Adapter, Called, Later, Opening, SetUp, Value};

pub struct AcpAdapterAside;

acp_adapter_trait::program!(
    AcpAdapterAside,
    crate::PROGRAM,
    "Lets somebody's own Aside, the browser with an agent in it, work here as an agent of the network: it searches the web and reads and uses pages in that person's own browser, and they watch its steps as it goes. Reach for it when somebody wants that agent to answer here: no line installs it, since it runs on their Mac as it always does, and what they approve is a connection to it by SSH, which that Mac has to take already. The guide's ## Bring Aside here has the steps, and what to tell them first: it acts as them on every site that browser is signed in to, and asks nothing here by itself. It is given words and gives words back, and has none of the network's tools. It keeps nothing, holds no sign-in and starts nothing itself: acp asks it. Add it to a network that runs acp, and acp's Adapters lists it."
);

impl Adapter for AcpAdapterAside {
    fn about() -> About {
        About {
            product: "aside".into(),
            name: "Aside".into(),
            maker: "Aside Computer".into(),
            files: vec!["aside".into()],
            terms: "Aside offers its command to scripts and other agents (https://docs.aside.com/help/developers). Its licence is for the person who has it, or inside their business, and forbids giving others access to it as a service, so have the agent answer its owner alone: https://aside.com/policy/terms".into(),
            tried: None,
            sign_ins: Vec::new(),
            reads: Later(None),
        }
    }

    fn set_up(_folder: &str, _server: &str) -> Result<SetUp, program::Error> {
        Err(program::wrong_state(
            "no line installs Aside: it needs its Mac's keychain, which a command shut in to its folder never reaches. What its person approves instead is a connection to that Mac by SSH: see the guide of ducktape-industries/acp-adapter-aside, ## Bring Aside here",
        ))
    }

    fn opens(initialized: &Value, _system: &str) -> Option<Opening> {
        let is_it = initialized["agentInfo"]["name"] == "aside-acp";
        is_it.then_some(Opening {
            asks_first: None,
            meta: None,
            takes_prompts_meanwhile: Later(false),
            asks_left: Later(None),
            sums_usage: Later(false),
        })
    }

    fn calls(_step: &Value, _server: &str) -> Option<Called> {
        None
    }
}
