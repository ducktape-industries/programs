//! What the page says beside what it draws, in each language it speaks.
use view::Words;
use view::prelude::says;

use crate::ways::{Fault, Product, Reach, Why};

pub(crate) const TITLE: Words = Words::new("Outside agents", "바깥 에이전트");
const OTHER: Words = Words::new("Another product", "다른 제품");
pub(crate) const CONNECTED: Words = Words::new("Connected", "연결됨");
pub(crate) const READING: Words = Words::new("Reading", "불러오는 중");
pub(crate) const COPY: Words = Words::new("Copy", "복사");
pub(crate) const COPIED: Words = Words::new("Copied", "복사됨");
pub(crate) const UNCOPIED: Words = Words::new("Failed", "실패");
pub(crate) const DISCONNECT: Words = Words::new("Disconnect", "연결 끊기");
pub(crate) const KEEP: Words = Words::new("Cancel", "취소");
pub(crate) const ALLOW: Words = Words::new("Allow", "허용");
pub(crate) const FIRST: Words = Words::new(
    "Once, before the first one: let outside products in through this computer.",
    "처음 한 번, 바깥 제품이 이 컴퓨터를 거쳐 들어오도록 허용해야 합니다.",
);
pub(crate) const OPENS: Words = Words::new(
    "This also turns back on permissions you switched off on this computer, for every app that runs there.",
    "이 컴퓨터에서 꺼 둔 권한도 다시 켜지고, 여기서 도는 다른 앱에도 적용됩니다.",
);
pub(crate) const WHILE_OPEN: Words = Words::new(
    "It works while this app is open.",
    "이 앱이 열려 있는 동안만 쓸 수 있습니다.",
);
const TERMINAL: Words = Words::new(
    "Paste it in a terminal. Your browser opens, and you finish there.",
    "터미널에 붙여 넣으면 브라우저가 열리고, 거기서 연결을 마칩니다.",
);
const CLAUDE: Words = Words::new(
    "On the page below, press “+ Add”, “Add custom connector” and give it this address.",
    "아래 페이지에서 “+ 추가”, “사용자 정의 커넥터 추가”를 누르고 이 주소를 넣으세요.",
);
const CHATGPT: Words = Words::new(
    "On the page below, press +, “Add custom MCP server” and put this address in “Server URL”.",
    "아래 페이지에서 +, “Add custom MCP server”를 누르고 이 주소를 “Server URL”에 넣으세요.",
);
const HELP: Words = Words::new("Help", "도움말");
const CLAUDE_PAGE: Words = Words::new("Claude connectors", "Claude 커넥터 페이지");
const CHATGPT_PAGE: Words = Words::new("ChatGPT plugins", "ChatGPT 플러그인 페이지");
pub(crate) const PHONE: Words = Words::new(
    "These run in a terminal. Open this page on your computer to connect them.",
    "터미널에서 쓰는 제품이라, 컴퓨터에서 이 화면을 열어 연결하세요.",
);
const LEADS_HERE: Words = Words::new(
    "Enter an https address that leads to this computer.",
    "이 컴퓨터로 이어지는 https 주소를 넣으세요.",
);
const LEADS_HOME: Words = Words::new(
    "Enter an https address that leads to your computer.",
    "내 컴퓨터로 이어지는 https 주소를 넣으세요.",
);
const LEADS_BARE: Words = Words::new(
    "Enter an https address with no port number that leads to your computer.",
    "내 컴퓨터로 이어지는, 포트 번호 없는 https 주소를 넣으세요.",
);
pub(crate) const ADDRESS: Words = Words::new("https address", "https 주소");
pub(crate) const UNCHECKED: Words = Words::new(
    "Where this address leads has not been checked. Once connected, it shows below.",
    "이 주소가 어디로 이어지는지는 확인하지 않았습니다. 연결되면 아래에 나타납니다.",
);
pub(crate) const TUNNEL_HOME: Words = Words::new(
    "If you have none, open this page on that computer to see how to make one.",
    "주소가 없으면 그 컴퓨터에서 이 화면을 열어 만드는 법을 보세요.",
);
const SCHEME: Words = Words::new(
    "Only an address that starts with https:// works.",
    "https://로 시작하는 주소만 쓸 수 있습니다.",
);
const MORE: Words = Words::new(
    "Enter https:// and the name alone, with nothing after it.",
    "https://와 이름만 넣으세요. 그 뒤에는 아무것도 붙이지 않습니다.",
);
const NEAR: Words = Words::new(
    "The internet can’t reach this address.",
    "인터넷에서는 닿지 않는 주소입니다.",
);
const PORT: Words = Words::new(
    "It connects only to an https address with no port number.",
    "포트 번호가 붙지 않은 https 주소에만 연결됩니다.",
);
pub(crate) const STAYS: Words = Words::new(
    "The account and what it wrote stay.",
    "계정과 지금까지 쓴 글은 그대로 남습니다.",
);
const ASK_FIRST: Words = Words::new(
    "Whoever runs this network has to allow this first. Ask them to open this page and press Allow.",
    "이 네트워크를 운영하는 사람이 먼저 허용해야 합니다. 이 화면에서 허용을 눌러 달라고 하세요.",
);
const YOURS_FIRST: Words = Words::new(
    "Allow this, and anyone on this network can connect products through a computer of their own.",
    "허용하면 이 네트워크의 누구나 자기 컴퓨터로 바깥 제품을 연결할 수 있습니다.",
);
const COUNTED: Words = Words::new(
    "Yours is in. The others who run this network have to allow it too.",
    "내 허용은 들어갔습니다. 네트워크를 함께 운영하는 사람도 허용해야 합니다.",
);
const NO_COMPUTER: Words = Words::new(
    "You can connect one once a computer of yours is on this network.",
    "이 네트워크에 내 컴퓨터가 들어와 있어야 연결할 수 있습니다.",
);
const ELSEWHERE: Words = Words::new(
    "To connect one, open this page in the app on a computer of yours that is on this network. Nodes shows which ones are.",
    "이 네트워크에 들어와 있는 내 컴퓨터의 앱에서 이 화면을 열어 연결하세요. 어느 컴퓨터인지는 Nodes에서 볼 수 있습니다.",
);
const OLD_APP: Words = Words::new(
    "Update the app to connect one here.",
    "앱을 업데이트하면 여기서 연결할 수 있습니다.",
);
const OLD_NODE: Words = Words::new(
    "You can connect one here once this network is updated.",
    "이 네트워크가 업데이트되면 여기서 연결할 수 있습니다.",
);
pub(crate) const UNREAD: Words =
    Words::new("This can’t be read right now.", "지금은 읽을 수 없습니다.");
pub(crate) const AGAIN: Words = Words::new("Try again", "다시 시도");
pub(crate) const ALLOWED: Words = Words::new("Allowed.", "허용했습니다.");
pub(crate) const NOT_ALLOWED: Words = Words::new(
    "That didn’t go through. Press Allow again.",
    "허용하지 못했습니다. 다시 눌러 주세요.",
);
pub(crate) const NOT_DISCONNECTED: Words = Words::new(
    "It is still connected. Press Disconnect again.",
    "끊지 못했습니다. 다시 눌러 주세요.",
);

/// What a product needs told beside the line it is given, and its maker's page.
pub(crate) struct Step {
    pub says: Words,
    pub page: Words,
    pub href: &'static str,
}

pub(crate) fn disconnects(agent: &str) -> String {
    says!(format!("Disconnect {agent}"), format!("{agent} 연결 끊기"))
}

pub(crate) fn disconnected(agent: &str) -> String {
    says!(
        format!("{agent} is disconnected."),
        format!("{agent} 연결을 끊었습니다.")
    )
}

pub(crate) fn product(product: Product) -> Words {
    match product {
        Product::Claude => Words::as_is("Claude"),
        Product::ChatGpt => Words::as_is("ChatGPT"),
        Product::ClaudeCode => Words::as_is("Claude Code"),
        Product::Codex => Words::as_is("Codex"),
        Product::Other => OTHER,
    }
}

pub(crate) fn step(product: Product) -> Option<Step> {
    let (says, page, href) = match product {
        Product::Claude => (
            CLAUDE,
            CLAUDE_PAGE,
            "https://claude.ai/customize/connectors",
        ),
        Product::ChatGpt => (CHATGPT, CHATGPT_PAGE, "https://chatgpt.com/plugins"),
        Product::ClaudeCode => (TERMINAL, HELP, "https://code.claude.com/docs/en/mcp"),
        Product::Codex => (TERMINAL, HELP, "https://developers.openai.com/codex/mcp"),
        Product::Other => return None,
    };
    Some(Step { says, page, href })
}

pub(crate) fn fault(fault: Fault) -> Words {
    match fault {
        Fault::Scheme => SCHEME,
        Fault::More => MORE,
        Fault::Near => NEAR,
        Fault::Port => PORT,
    }
}

pub(crate) fn leads(here: Option<Reach>) -> Words {
    match here {
        Some(Reach::Loopback) => LEADS_HERE,
        Some(Reach::Public { .. } | Reach::Plain) => LEADS_BARE,
        None => LEADS_HOME,
    }
}

pub(crate) fn tunnel(address: &str) -> String {
    says!(
        format!(
            "If you have none, make a tunnel to {address} and open only the path below. Open all of it, and anyone who knows the address can read what is not encrypted on this network."
        ),
        format!(
            "주소가 없으면 터널을 만들어 {address}에 연결하고, 아래 경로만 여세요. 전부 열면 주소를 아는 사람은 누구나 이 네트워크의 암호화되지 않은 글을 읽을 수 있습니다."
        )
    )
}

pub(crate) fn nowhere(why: &Why) -> String {
    let says = match why {
        Why::Unvoted => ASK_FIRST,
        Why::Votes(..) => YOURS_FIRST,
        Why::Voted => COUNTED,
        Why::NoComputer => NO_COMPUTER,
        Why::Elsewhere => ELSEWHERE,
        Why::Barred(lacks) => {
            let names: Vec<&str> = lacks.iter().map(|grant| grant.as_str()).collect();
            let names = names.join(", ");
            return says!(
                format!(
                    "To connect one, add {names} to accepts in this computer’s halo-node.toml and start it again."
                ),
                format!(
                    "이 컴퓨터의 halo-node.toml에서 accepts에 {names} 권한을 더하고 다시 켜면 연결할 수 있습니다."
                )
            );
        }
        Why::OldApp => OLD_APP,
        Why::OldNode => OLD_NODE,
    };
    says.to_owned()
}
