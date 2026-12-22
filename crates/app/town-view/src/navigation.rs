//! Navigation is an explicit user action. These functions only construct a
//! route; arriving near a resident never creates a room or posts a message.

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Talk {
    /// The caller's own DM with this agent.
    Direct(u64),
    /// Exact chat place of one of the agent's bound open conversations.
    Place(String),
}

impl Talk {
    /// Mint at click time from the current session, not from a captured link
    /// that may belong to the previous account or network.
    pub fn link(&self, chain: &str, me: Option<u64>) -> Option<String> {
        let me = me.filter(|me| *me != 0)?;
        match self {
            Self::Direct(agent) if *agent != 0 && *agent != me => ducklink::mint(
                chain,
                chat_contract::PROGRAM,
                &[&chat_contract::dm_channel_id(me, *agent)],
            ),
            Self::Direct(_) => None,
            Self::Place(place) => {
                // Only an existing chat place, not a URL, file, arbitrary op,
                // or another program's route. Room names are escaped by mint.
                let tail = place.strip_prefix("chat/")?;
                let parts: Vec<_> = tail.split('/').collect();
                if parts.is_empty() || parts.len() > 2 || parts.iter().any(|p| p.is_empty()) {
                    return None;
                }
                if parts.len() == 2 && parts[1].parse::<u64>().ok().filter(|n| *n > 0).is_none() {
                    return None;
                }
                // Never route to a different pair's DM even if a public
                // conversation descriptor happens to disclose its place.
                if let Some(pair) = parts[0].strip_prefix("dm-") {
                    let (a, b) = pair.split_once('-')?;
                    let (a, b) = (a.parse::<u64>().ok()?, b.parse::<u64>().ok()?);
                    if a == 0 || a >= b || (me != a && me != b) {
                        return None;
                    }
                }
                ducklink::mint(chain, chat_contract::PROGRAM, &parts)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const CHAIN: &str = "duckpond#725bcad1";
    #[test]
    fn singleton_talk_opens_the_callers_own_dm() {
        assert_eq!(
            Talk::Direct(17).link(CHAIN, Some(18)).as_deref(),
            Some("duck://duckpond-725bcad1/@ducktape-industries/chat/dm-17-18")
        );
        assert_eq!(
            Talk::Direct(17).link(CHAIN, Some(98)).as_deref(),
            Some("duck://duckpond-725bcad1/@ducktape-industries/chat/dm-17-98")
        );
    }
    #[test]
    fn missing_or_self_identity_has_no_talk_action() {
        for me in [None, Some(0), Some(17)] {
            assert!(Talk::Direct(17).link(CHAIN, me).is_none());
        }
        assert!(Talk::Direct(0).link(CHAIN, Some(18)).is_none());
        assert!(Talk::Direct(17).link("", Some(18)).is_none());
    }
    #[test]
    fn exact_conversation_routes_without_broadcast() {
        assert_eq!(
            Talk::Place("chat/j-785/14".into())
                .link(CHAIN, Some(18))
                .as_deref(),
            Some("duck://duckpond-725bcad1/@ducktape-industries/chat/j-785/14")
        );
        assert_eq!(
            Talk::Place("chat/forge:programs:5".into())
                .link(CHAIN, Some(18))
                .map(|s| ducklink::Link::parse(&s).unwrap().tail),
            Some(vec!["forge:programs:5".into()])
        );
    }
    #[test]
    fn room_name_is_encoded_not_inserted_into_a_url() {
        let link = Talk::Place("chat/보고서 #1".into())
            .link(CHAIN, Some(18))
            .unwrap();
        assert_eq!(
            ducklink::Link::parse(&link).unwrap().tail,
            vec!["보고서 #1"]
        );
    }
    #[test]
    fn navigation_is_rejected_for_non_chat_or_malformed_places() {
        for place in [
            "",
            "chat/",
            "chat/a/",
            "chat/a/0",
            "chat/a/b",
            "chat/a/1/2",
            "files/shared/x",
            "https://evil.example/",
            "chat/dm-17-98",
            "chat/dm-18-17",
            "chat/dm-0-18",
        ] {
            assert!(
                Talk::Place(place.into()).link(CHAIN, Some(18)).is_none(),
                "{place}"
            );
        }
        assert!(
            Talk::Place("chat/dm-17-18".into())
                .link(CHAIN, Some(18))
                .is_some()
        );
    }
    #[test]
    fn new_network_is_used_at_action_time() {
        assert_eq!(
            Talk::Direct(17).link("other#11223344", Some(18)).as_deref(),
            Some("duck://other-11223344/@ducktape-industries/chat/dm-17-18")
        );
    }
}
