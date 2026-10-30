//! The links this view opens and is opened by: a thread's place shown by its program, the
//! work-record link `duck://<chain>/<script.calls>/<agent>/<place>` chat opens into this view, and
//! an agent's tab and range, `<agent>/<tab>[/<range>]`.
use std::collections::BTreeMap;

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

pub fn create_target(route: &str) -> Option<u64> {
    route.strip_prefix("create/")?.parse().ok()
}

// `team/<provider>/<model>`, or `team-local/<name>=<account>,.../<provider>/<model>` naming the
// account the founder's app made for each member, the agents its node's local tools serve
#[derive(Debug, PartialEq, Eq)]
pub struct Team {
    pub provider: String,
    pub model: String,
    pub local: Option<BTreeMap<String, u64>>,
}

pub fn team_target(route: &str) -> Option<Team> {
    let (rest, local) = match route.strip_prefix("team-local/") {
        Some(rest) => {
            let (named, rest) = rest.split_once('/')?;
            (rest, Some(team_accounts(named)?))
        }
        None => (route.strip_prefix("team/")?, None),
    };
    let (provider, model) = rest.split_once('/')?;
    let named = !provider.is_empty() && !model.is_empty();
    named.then(|| Team {
        provider: provider.to_owned(),
        model: model.to_owned(),
        local,
    })
}

fn team_accounts(named: &str) -> Option<BTreeMap<String, u64>> {
    named
        .split(',')
        .map(|pair| {
            let (name, account) = pair.split_once('=')?;
            Some((name.to_owned(), account.parse().ok()?))
        })
        .collect()
}

/// Where a place is shown by the program it names: `chat/general` is
/// `duck://<chain>/chat/general`. None without a chain.
pub fn place_link(chain: &str, place: &str) -> Option<(String, String)> {
    let mut segments = place.split('/');
    let program = segments.next()?;
    let tail: Vec<&str> = segments.collect();
    let link = ducklink::mint(chain, program, &tail)?;
    Some((program.to_owned(), link))
}

/// The work-record link for agent `agent` at `place`, as chat mints it: what a conversation's
/// Copy link copies. None without a chain.
pub fn work_link(chain: &str, agent: u64, place: &str) -> Option<String> {
    let agent = agent.to_string();
    let mut tail = vec![agent.as_str()];
    tail.extend(place.split('/').filter(|part| !part.is_empty()));
    ducklink::mint(chain, harness::PROGRAM, &tail)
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
            Some("duck://garage-0a1b2c3d/harness/12/chat/general")
        );
        assert_eq!(route_target("12"), Some((12, None)));
        assert_eq!(route_target("scout/chat/general"), None);
        assert_eq!(create_target("create/19"), Some(19));
        assert_eq!(create_target("19"), None);
        assert_eq!(create_target("create/scout"), None);
        assert_eq!(route_target("create/19"), None);
        let team = |provider: &str, model: &str, local: Option<&[(&str, u64)]>| Team {
            provider: provider.to_owned(),
            model: model.to_owned(),
            local: local.map(|named| {
                let named = named
                    .iter()
                    .map(|(name, account)| (name.to_string(), *account));
                named.collect()
            }),
        };
        assert_eq!(
            team_target("team/claude/claude-opus-5"),
            Some(team("claude", "claude-opus-5", None))
        );
        assert_eq!(
            team_target("team/local/org/model"),
            Some(team("local", "org/model", None))
        );
        assert_eq!(
            team_target("team-local/chief=12,tech=13,reviewer=14/claude/claude-opus-5"),
            Some(team(
                "claude",
                "claude-opus-5",
                Some(&[("chief", 12), ("tech", 13), ("reviewer", 14)][..])
            ))
        );
        assert_eq!(team_target("team-local/claude/claude-opus-5"), None);
        assert_eq!(team_target("team-local/chief=x/claude/claude-opus-5"), None);
        assert_eq!(team_target("team/claude/"), None);
        assert_eq!(team_target("team/claude"), None);
        assert_eq!(route_target("team/claude/claude-opus-5"), None);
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

    #[test]
    fn a_place_opens_in_its_program() {
        assert_eq!(
            place_link("garage#0a1b2c3d", "chat/general"),
            Some((
                "chat".to_owned(),
                "duck://garage-0a1b2c3d/chat/general".to_owned()
            ))
        );
        assert_eq!(place_link("", "chat/general"), None);
    }
}
