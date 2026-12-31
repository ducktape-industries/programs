//! The links this view is opened by: the work-record link `<agent>/<place>`, a conversation by its
//! number, `<agent>/~<conversation>` (`harness_contract::conversation_of`, what a working mark
//! opens), and `<agent>/<tab>[/<range>]`.
use crate::usage::{Span, Tab};

/// What a route handed to this view names: `<agent>[/<place>]`, delivered decoded and
/// joined, so `12/chat/general` is agent 12 at harness's place `chat/general`.
pub fn route_target(route: &str) -> Option<(u64, Option<String>)> {
    let (agent, place) = match route.split_once('/') {
        Some((agent, place)) => (agent, Some(place.to_owned())),
        None => (route, None),
    };
    Some((agent.parse().ok()?, place.filter(|place| !place.is_empty())))
}

pub(crate) fn usage_target(route: &str) -> Option<(u64, Tab, Option<Span>)> {
    let mut parts = route.split('/');
    let agent = parts.next()?.parse().ok()?;
    let tab_word = parts.next()?;
    let tab = Tab::ALL.into_iter().find(|tab| tab.word() == tab_word)?;
    let span = match parts.next() {
        None => None,
        Some(word) => Some(
            Span::ALL
                .into_iter()
                .find(|span| span.word() == Some(word))?,
        ),
    };
    parts.next().is_none().then_some((agent, tab, span))
}

pub(crate) fn account_target(route: &str) -> Option<Vec<String>> {
    let mut path = route.split('/');
    (path.next()? == crate::ACCOUNTS).then(|| path.map(str::to_owned).collect())
}

pub(crate) fn work_target(route: &str) -> Option<&str> {
    route.strip_prefix(crate::work::ROUTE)?.strip_prefix('/')
}

/// The item a route belongs to: an agent's tab and range are the agent, a conversation its own.
pub(crate) fn item_of(route: &str) -> String {
    if account_target(route).is_some() {
        return crate::ACCOUNTS.to_owned();
    }
    let agent = usage_target(route).map(|(agent, ..)| agent.to_string());
    agent.unwrap_or_else(|| route.to_owned())
}

/// The link of a page of this view, by the route it is on.
pub(crate) fn page_link(chain: &str, route: &str) -> Option<String> {
    let tail: Vec<&str> = route.split('/').collect();
    ducklink::mint(chain, harness_contract::PROGRAM, &tail)
}

/// The link of one conversation of an agent's by its number.
pub(crate) fn conversation(chain: &str, agent: u64, conversation: u64) -> Option<String> {
    working_view::work_link(chain, harness_contract::PROGRAM, agent, conversation)
}

pub fn create_target(route: &str) -> Option<u64> {
    let (screen, account) = route.split_once('/')?;
    let account = account.parse().ok()?;
    (screen == agents_trait::link::TAKE_ON).then_some(account)
}

/// The work-record link for agent `agent` at `place`, as chat mints it: what a conversation's
/// Copy link copies. None without a chain.
pub fn work_link(chain: &str, agent: u64, place: &str) -> Option<String> {
    let agent = agent.to_string();
    let mut tail = vec![agent.as_str()];
    tail.extend(place.split('/').filter(|part| !part.is_empty()));
    ducklink::mint(chain, harness_contract::PROGRAM, &tail)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_work_link_lands_on_its_agent_and_place() {
        for channel in ["general", "dm-3-12", "forge:web:3", "보고서 #1"] {
            let place = format!("chat/{channel}");
            let link = work_link("garage#0a1b2c3d", 12, &place).unwrap();
            let route = ducklink::Link::parse(&link).unwrap().tail.join("/");
            assert_eq!(route_target(&route), Some((12, Some(place))));
        }
        assert_eq!(
            work_link("garage#0a1b2c3d", 12, "chat/general").as_deref(),
            Some("duck://garage-0a1b2c3d/@ducktape-industries/harness/12/chat/general")
        );
        assert_eq!(route_target("12"), Some((12, None)));
        assert_eq!(route_target("scout/chat/general"), None);
        assert_eq!(create_target("create/19"), Some(19));
        assert_eq!(create_target("19"), None);
        assert_eq!(create_target("create/scout"), None);
        assert_eq!(route_target("create/19"), None);
    }

    #[test]
    fn an_agent_s_tab_and_range_are_a_route_of_their_own() {
        assert_eq!(
            usage_target("17/metrics/7d"),
            Some((17, Tab::Metrics, Some(Span::Week)))
        );
        assert_eq!(usage_target("17/calls"), Some((17, Tab::Calls, None)));
        assert_eq!(
            usage_target("17/setup/24h"),
            Some((17, Tab::Setup, Some(Span::Day)))
        );
        assert_eq!(usage_target("17/metrics/1y"), None);
        assert_eq!(usage_target("17/metrics/7d/more"), None);
        assert_eq!(usage_target("17/chat/general"), None);
        assert_eq!(usage_target("17"), None);
        assert_eq!(usage_target("chief/metrics"), None);
    }
}
