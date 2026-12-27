//! What the page says, in the two languages it is written in; the reader's own picks one.
use view::prelude::Window;

use crate::ways::{Fault, Product, Reach, Why};

pub(crate) struct Words {
    pub title: &'static str,
    other: &'static str,
    pub connected: &'static str,
    pub reading: &'static str,
    pub copy: &'static str,
    pub copied: &'static str,
    pub uncopied: &'static str,
    pub disconnect: &'static str,
    pub keep: &'static str,
    pub allow: &'static str,
    pub first: &'static str,
    pub opens: &'static str,
    pub while_open: &'static str,
    terminal: &'static str,
    claude: &'static str,
    chatgpt: &'static str,
    help: &'static str,
    claude_page: &'static str,
    chatgpt_page: &'static str,
    pub phone: &'static str,
    leads_here: &'static str,
    leads_home: &'static str,
    leads_bare: &'static str,
    pub address: &'static str,
    pub unchecked: &'static str,
    tunnel: &'static str,
    pub tunnel_home: &'static str,
    scheme: &'static str,
    more: &'static str,
    near: &'static str,
    port: &'static str,
    pub stays: &'static str,
    ask_first: &'static str,
    yours_first: &'static str,
    counted: &'static str,
    no_computer: &'static str,
    elsewhere: &'static str,
    barred_here: &'static str,
    old_app: &'static str,
    old_node: &'static str,
    pub unread: &'static str,
    pub again: &'static str,
    disconnects: &'static str,
    disconnected: &'static str,
    pub allowed: &'static str,
    pub not_allowed: &'static str,
    pub not_disconnected: &'static str,
}

const EN: Words = Words {
    title: "Outside agents",
    other: "Another product",
    connected: "Connected",
    reading: "Reading",
    copy: "Copy",
    copied: "Copied",
    uncopied: "Failed",
    disconnect: "Disconnect",
    keep: "Cancel",
    allow: "Allow",
    first: "Once, before the first one: let outside products in through this computer.",
    opens: "This also turns back on permissions you switched off on this computer, for every app that runs there.",
    while_open: "It works while this app is open.",
    terminal: "Paste it in a terminal. Your browser opens, and you finish there.",
    claude: "On the page below, press “+ Add”, “Add custom connector” and give it this address.",
    chatgpt: "On the page below, press +, “Add custom MCP server” and put this address in “Server URL”.",
    help: "Help",
    claude_page: "Claude connectors",
    chatgpt_page: "ChatGPT plugins",
    phone: "These run in a terminal. Open this page on your computer to connect them.",
    leads_here: "Enter an https address that leads to this computer.",
    leads_home: "Enter an https address that leads to your computer.",
    leads_bare: "Enter an https address with no port number that leads to your computer.",
    address: "https address",
    unchecked: "Where this address leads has not been checked. Once connected, it shows below.",
    tunnel: "If you have none, make a tunnel to {} and open only the path below. Open all of it, and anyone who knows the address can read what is not encrypted on this network.",
    tunnel_home: "If you have none, open this page on that computer to see how to make one.",
    scheme: "Only an address that starts with https:// works.",
    more: "Enter https:// and the name alone, with nothing after it.",
    near: "The internet can’t reach this address.",
    port: "It connects only to an https address with no port number.",
    stays: "The account and what it wrote stay.",
    ask_first: "Whoever runs this network has to allow this first. Ask them to open this page and press Allow.",
    yours_first: "Allow this, and anyone on this network can connect products through a computer of their own.",
    counted: "Yours is in. The others who run this network have to allow it too.",
    no_computer: "You can connect one once a computer of yours is on this network.",
    elsewhere: "To connect one, open this page in the app on a computer of yours that is on this network. Nodes shows which ones are.",
    barred_here: "To connect one, add {} to accepts in this computer’s halo-node.toml and start it again.",
    old_app: "Update the app to connect one here.",
    old_node: "You can connect one here once this network is updated.",
    unread: "This can’t be read right now.",
    again: "Try again",
    disconnects: "Disconnect {}",
    disconnected: "{} is disconnected.",
    allowed: "Allowed.",
    not_allowed: "That didn’t go through. Press Allow again.",
    not_disconnected: "It is still connected. Press Disconnect again.",
};

const KO: Words = Words {
    title: "바깥 에이전트",
    other: "다른 제품",
    connected: "연결됨",
    reading: "불러오는 중",
    copy: "복사",
    copied: "복사됨",
    uncopied: "실패",
    disconnect: "연결 끊기",
    keep: "취소",
    allow: "허용",
    first: "처음 한 번, 바깥 제품이 이 컴퓨터를 거쳐 들어오도록 허용해야 합니다.",
    opens: "이 컴퓨터에서 꺼 둔 권한도 다시 켜지고, 여기서 도는 다른 앱에도 적용됩니다.",
    while_open: "이 앱이 열려 있는 동안만 쓸 수 있습니다.",
    terminal: "터미널에 붙여 넣으면 브라우저가 열리고, 거기서 연결을 마칩니다.",
    claude: "아래 페이지에서 “+ 추가”, “사용자 정의 커넥터 추가”를 누르고 이 주소를 넣으세요.",
    chatgpt: "아래 페이지에서 +, “Add custom MCP server”를 누르고 이 주소를 “Server URL”에 넣으세요.",
    help: "도움말",
    claude_page: "Claude 커넥터 페이지",
    chatgpt_page: "ChatGPT 플러그인 페이지",
    phone: "터미널에서 쓰는 제품이라, 컴퓨터에서 이 화면을 열어 연결하세요.",
    leads_here: "이 컴퓨터로 이어지는 https 주소를 넣으세요.",
    leads_home: "내 컴퓨터로 이어지는 https 주소를 넣으세요.",
    leads_bare: "내 컴퓨터로 이어지는, 포트 번호 없는 https 주소를 넣으세요.",
    address: "https 주소",
    unchecked: "이 주소가 어디로 이어지는지는 확인하지 않았습니다. 연결되면 아래에 나타납니다.",
    tunnel: "주소가 없으면 터널을 만들어 {}에 연결하고, 아래 경로만 여세요. 전부 열면 주소를 아는 사람은 누구나 이 네트워크의 암호화되지 않은 글을 읽을 수 있습니다.",
    tunnel_home: "주소가 없으면 그 컴퓨터에서 이 화면을 열어 만드는 법을 보세요.",
    scheme: "https://로 시작하는 주소만 쓸 수 있습니다.",
    more: "https://와 이름만 넣으세요. 그 뒤에는 아무것도 붙이지 않습니다.",
    near: "인터넷에서는 닿지 않는 주소입니다.",
    port: "포트 번호가 붙지 않은 https 주소에만 연결됩니다.",
    stays: "계정과 지금까지 쓴 글은 그대로 남습니다.",
    ask_first: "이 네트워크를 운영하는 사람이 먼저 허용해야 합니다. 이 화면에서 허용을 눌러 달라고 하세요.",
    yours_first: "허용하면 이 네트워크의 누구나 자기 컴퓨터로 바깥 제품을 연결할 수 있습니다.",
    counted: "내 허용은 들어갔습니다. 네트워크를 함께 운영하는 사람도 허용해야 합니다.",
    no_computer: "이 네트워크에 내 컴퓨터가 들어와 있어야 연결할 수 있습니다.",
    elsewhere: "이 네트워크에 들어와 있는 내 컴퓨터의 앱에서 이 화면을 열어 연결하세요. 어느 컴퓨터인지는 Nodes에서 볼 수 있습니다.",
    barred_here: "이 컴퓨터의 halo-node.toml에서 accepts에 {} 권한을 더하고 다시 켜면 연결할 수 있습니다.",
    old_app: "앱을 업데이트하면 여기서 연결할 수 있습니다.",
    old_node: "이 네트워크가 업데이트되면 여기서 연결할 수 있습니다.",
    unread: "지금은 읽을 수 없습니다.",
    again: "다시 시도",
    disconnects: "{} 연결 끊기",
    disconnected: "{} 연결을 끊었습니다.",
    allowed: "허용했습니다.",
    not_allowed: "허용하지 못했습니다. 다시 눌러 주세요.",
    not_disconnected: "끊지 못했습니다. 다시 눌러 주세요.",
};

/// What a product needs told beside the line it is given, and its maker's page.
pub(crate) struct Step {
    pub says: &'static str,
    pub page: &'static str,
    pub href: &'static str,
}

impl Words {
    pub(crate) fn of(window: &Window) -> &'static Words {
        match window.language("en", &["ko"]) {
            "ko" => &KO,
            _ => &EN,
        }
    }

    pub(crate) fn disconnects(&self, agent: &str) -> String {
        self.disconnects.replacen("{}", agent, 1)
    }

    pub(crate) fn disconnected(&self, agent: &str) -> String {
        self.disconnected.replacen("{}", agent, 1)
    }

    pub(crate) fn product(&self, product: Product) -> &'static str {
        match product {
            Product::Claude => "Claude",
            Product::ChatGpt => "ChatGPT",
            Product::ClaudeCode => "Claude Code",
            Product::Codex => "Codex",
            Product::Other => self.other,
        }
    }

    pub(crate) fn step(&self, product: Product) -> Option<Step> {
        let (says, page, href) = match product {
            Product::Claude => (
                self.claude,
                self.claude_page,
                "https://claude.ai/customize/connectors",
            ),
            Product::ChatGpt => (
                self.chatgpt,
                self.chatgpt_page,
                "https://chatgpt.com/plugins",
            ),
            Product::ClaudeCode => (
                self.terminal,
                self.help,
                "https://code.claude.com/docs/en/mcp",
            ),
            Product::Codex => (
                self.terminal,
                self.help,
                "https://developers.openai.com/codex/mcp",
            ),
            Product::Other => return None,
        };
        Some(Step { says, page, href })
    }

    pub(crate) fn fault(&self, fault: Fault) -> &'static str {
        match fault {
            Fault::Scheme => self.scheme,
            Fault::More => self.more,
            Fault::Near => self.near,
            Fault::Port => self.port,
        }
    }

    pub(crate) fn leads(&self, here: Option<Reach>) -> &'static str {
        match here {
            Some(Reach::Loopback) => self.leads_here,
            Some(Reach::Public { .. } | Reach::Plain) => self.leads_bare,
            None => self.leads_home,
        }
    }

    pub(crate) fn tunnel(&self, address: &str) -> String {
        self.tunnel.replace("{}", address)
    }

    pub(crate) fn nowhere(&self, why: &Why) -> String {
        let says = match why {
            Why::Unvoted => self.ask_first,
            Why::Votes(..) => self.yours_first,
            Why::Voted => self.counted,
            Why::NoComputer => self.no_computer,
            Why::Elsewhere => self.elsewhere,
            Why::Barred(lacks) => {
                let names: Vec<&str> = lacks.iter().map(|grant| grant.as_str()).collect();
                return self.barred_here.replace("{}", &names.join(", "));
            }
            Why::OldApp => self.old_app,
            Why::OldNode => self.old_node,
        };
        says.to_owned()
    }
}
