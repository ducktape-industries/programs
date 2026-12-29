//! What the page says beside what it draws, in each language it speaks.
use halo_contract::Capability;
use view::Words;

use crate::ways::{Fault, Product, Reach, Why};

pub(crate) const TITLE: Words = crate::sentences::outside_agents;
const OTHER: Words = crate::sentences::another_product;
pub(crate) const CONNECTED: Words = crate::sentences::connected;
pub(crate) const READING: Words = crate::sentences::reading;
pub(crate) const COPY: Words = crate::sentences::copy;
pub(crate) const COPIED: Words = crate::sentences::copied;
pub(crate) const UNCOPIED: Words = crate::sentences::failed;
pub(crate) const DISCONNECT: Words = crate::sentences::disconnect;
pub(crate) const KEEP: Words = crate::sentences::cancel;
pub(crate) const ALLOW: Words = crate::sentences::allow;
pub(crate) const FIRST: Words = crate::sentences::once_before_first_one_let;
pub(crate) const WHILE_OPEN: Words = crate::sentences::it_works_while_this_app;
const TERMINAL: Words = crate::sentences::paste_it_in_terminal_your;
const CLAUDE: Words = crate::sentences::on_page_below_press_add;
const CHATGPT: Words = crate::sentences::on_page_below_press_add_custom;
const HELP: Words = crate::sentences::help;
const CLAUDE_PAGE: Words = crate::sentences::claude_connectors;
const CHATGPT_PAGE: Words = crate::sentences::chatgpt_plugins;
pub(crate) const PHONE: Words = crate::sentences::these_run_in_terminal_open;
const LEADS_HERE: Words = crate::sentences::enter_https_address_that_leads;
const LEADS_HOME: Words = crate::sentences::enter_https_address_that_leads_to;
const LEADS_BARE: Words = crate::sentences::enter_https_address_with_no;
pub(crate) const ADDRESS: Words = crate::sentences::https_address;
pub(crate) const UNCHECKED: Words = crate::sentences::where_this_address_leads_has;
pub(crate) const TUNNEL_HOME: Words = crate::sentences::if_you_have_none_open;
const SCHEME: Words = crate::sentences::only_address_that_starts_with;
const MORE: Words = crate::sentences::enter_https_and_name_alone;
const NEAR: Words = crate::sentences::internet_cant_reach_this_address;
const PORT: Words = crate::sentences::it_connects_only_to_https;
pub(crate) const STAYS: Words = crate::sentences::account_and_what_it_wrote;
const ASK_FIRST: Words = crate::sentences::whoever_runs_this_network_has;
const YOURS_FIRST: Words = crate::sentences::allow_this_and_anyone_on;
const COUNTED: Words = crate::sentences::yours_is_in_others_who;
const NO_COMPUTER: Words = crate::sentences::you_can_connect_one_once;
const ELSEWHERE: Words = crate::sentences::to_connect_one_open_this;
const OLD_APP: Words = crate::sentences::update_app_to_connect_one;
const OLD_NODE: Words = crate::sentences::you_can_connect_one_here;
pub(crate) const UNREAD: Words = crate::sentences::this_cant_be_read_right;
pub(crate) const AGAIN: Words = crate::sentences::try_again;
pub(crate) const ALLOWED: Words = crate::sentences::allowed;
pub(crate) const NOT_ALLOWED: Words = crate::sentences::that_didnt_go_through_press;
pub(crate) const NOT_DISCONNECTED: Words = crate::sentences::it_is_still_connected_press;

/// What a product needs told beside the line it is given, and its maker's page.
pub(crate) struct Step {
    pub says: Words,
    pub page: Words,
    pub href: &'static str,
}

pub(crate) fn allow_lets(asks: &[Capability]) -> Option<String> {
    let asks = view::design::powers(asks);
    (!asks.is_empty()).then(|| say!(allow_lets_it_there, asks))
}

pub(crate) fn disconnects(agent: &str) -> String {
    say!(disconnect_agent, agent)
}

pub(crate) fn disconnected(agent: &str) -> String {
    say!(agent_is_disconnected, agent)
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
    say!(if_you_have_none_make, address)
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
            return say!(to_connect_one_add_names, names);
        }
        Why::OldApp => OLD_APP,
        Why::OldNode => OLD_NODE,
    };
    says.to_owned()
}
