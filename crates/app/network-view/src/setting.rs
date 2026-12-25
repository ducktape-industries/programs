//! The settings a network has, one value each for the whole of it: their names, what each is about,
//! and the groups the list keeps them in (README).
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Setting {
    Software,
    Following,
    Door,
    MostMembers,
    Reading,
    BlockTime,
    Limits,
    Preparing,
    Web,
    Logo,
}

/// What the page shows beside its list.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Place {
    Setting(Setting),
    /// A vote for no one setting, by its id.
    Vote(String),
    Coming {
        at: u64,
        program: String,
    },
}

pub const GROUPS: [(&str, &[Setting]); 4] = [
    ("Software", &[Setting::Software, Setting::Following]),
    (
        "Who joins and reads",
        &[Setting::Door, Setting::MostMembers, Setting::Reading],
    ),
    (
        "How it runs",
        &[
            Setting::BlockTime,
            Setting::Limits,
            Setting::Preparing,
            Setting::Web,
        ],
    ),
    ("How it looks", &[Setting::Logo]),
];

impl Setting {
    pub fn key(self) -> &'static str {
        match self {
            Self::Software => "software",
            Self::Following => "updates-from",
            Self::Door => "new-computers",
            Self::MostMembers => "computer-limit",
            Self::Reading => "reading",
            Self::BlockTime => "block-time",
            Self::Limits => "work-limits",
            Self::Preparing => "preparing-updates",
            Self::Web => "web-access",
            Self::Logo => "logo",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Software => "Software version",
            Self::Following => "Updates from",
            Self::Door => "New computers",
            Self::MostMembers => "Computer limit",
            Self::Reading => "Reading",
            Self::BlockTime => "Block time",
            Self::Limits => "Work limits",
            Self::Preparing => "Preparing updates",
            Self::Web => "Web access",
            Self::Logo => "Logo",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Software => "refresh-cw",
            Self::Following => "rss",
            Self::Door => "door-open",
            Self::MostMembers => "monitor",
            Self::Reading => "eye",
            Self::BlockTime => "timer",
            Self::Limits => "gauge",
            Self::Preparing => "memory-stick",
            Self::Web => "globe",
            Self::Logo => "image",
        }
    }

    pub fn note(self) -> &'static str {
        match self {
            Self::Software => "What every computer here runs",
            Self::Following => "Where new versions come from",
            Self::Door => "How one joins this network",
            Self::MostMembers => "The most this network takes in",
            Self::Reading => "Who can read what is here",
            Self::BlockTime => "How often it saves what happened",
            Self::Limits => "The most one run may use",
            Self::Preparing => "The most memory one may take",
            Self::Web => "Whether agents open web pages",
            Self::Logo => "How others recognize this network",
        }
    }
}
