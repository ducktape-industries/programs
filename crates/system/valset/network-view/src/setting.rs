//! The settings a network has, one value each for the whole of it: their names, what each is about,
//! the groups the list keeps them in, and the role of the program that keeps one (README).
use protocol::Protocol;
use serde::{Deserialize, Serialize};
use view::Words;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Setting {
    Door,
    MostMembers,
    Reading,
    Link,
    BlockTime,
    Limits,
    Preparing,
    Web,
    Following,
    Logo,
}

pub const GROUPS: [(&str, Words, &[Setting]); 4] = [
    (
        "network-group-people",
        crate::sentences::who_joins_and_reads,
        &[
            Setting::Door,
            Setting::MostMembers,
            Setting::Reading,
            Setting::Link,
        ],
    ),
    (
        "network-group-runs",
        crate::sentences::how_it_runs,
        &[
            Setting::BlockTime,
            Setting::Limits,
            Setting::Preparing,
            Setting::Web,
        ],
    ),
    (
        "network-group-versions",
        crate::sentences::new_versions,
        &[Setting::Following],
    ),
    (
        "network-group-looks",
        crate::sentences::how_it_looks,
        &[Setting::Logo],
    ),
];

impl Setting {
    pub fn named(key: &str) -> Option<Self> {
        let settings = GROUPS.iter().flat_map(|(_, _, settings)| *settings);
        settings.copied().find(|setting| setting.key() == key)
    }

    /// The setting that the program of `role` keeps.
    pub fn kept_by(role: &str) -> Option<Self> {
        let settings = GROUPS.iter().flat_map(|(_, _, settings)| *settings);
        settings
            .copied()
            .find(|setting| setting.role() == Some(role))
    }

    /// The role of the program on whose own screen it is changed, none for one this page changes itself.
    pub fn role(self) -> Option<&'static str> {
        match self {
            Self::Following => Some(release_protocol::Op::ROLE),
            Self::Web => Some(abi::role::EGRESS),
            Self::Logo => Some(profile_trait::NAME),
            Self::Link => Some(abi::role::HALO),
            Self::Door
            | Self::MostMembers
            | Self::Reading
            | Self::BlockTime
            | Self::Limits
            | Self::Preparing => None,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Following => "updates-from",
            Self::Door => "new-computers",
            Self::MostMembers => "computer-limit",
            Self::Reading => "reading",
            Self::Link => "short-link",
            Self::BlockTime => "block-time",
            Self::Limits => "work-limits",
            Self::Preparing => "preparing-updates",
            Self::Web => "web-access",
            Self::Logo => "logo",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Following => say!(updates_from),
            Self::Door => say!(new_computers),
            Self::MostMembers => say!(computer_limit),
            Self::Reading => say!(reading),
            Self::Link => say!(network_link),
            Self::BlockTime => say!(block_time),
            Self::Limits => say!(work_limits),
            Self::Preparing => say!(preparing_updates),
            Self::Web => say!(web_access),
            Self::Logo => say!(logo),
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Following => "rss",
            Self::Door => "door-open",
            Self::MostMembers => "monitor",
            Self::Reading => "eye",
            Self::Link => "link",
            Self::BlockTime => "timer",
            Self::Limits => "gauge",
            Self::Preparing => "memory-stick",
            Self::Web => "globe",
            Self::Logo => "image",
        }
    }

    pub fn note(self) -> &'static str {
        match self {
            Self::Following => say!(where_new_versions_come_from),
            Self::Door => say!(how_one_joins_this_network),
            Self::MostMembers => say!(most_this_network_takes_in),
            Self::Reading => say!(who_can_read_what_is),
            Self::Link => say!(how_it_is_found_from_anywhere),
            Self::BlockTime => say!(how_often_it_saves_what),
            Self::Limits => say!(most_one_run_may_use),
            Self::Preparing => say!(most_memory_one_may_take),
            Self::Web => say!(whether_agents_open_web_pages),
            Self::Logo => say!(how_others_recognize_this_network),
        }
    }
}
