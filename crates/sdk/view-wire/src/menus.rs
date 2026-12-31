//! What a view says of itself in the app's own places, as its manifest carries it: the rows that open its pages in the
//! app's menus, and its sections of the app's help. Each text stands here in English, and in the other languages the
//! view brings among what the manifest says ([`crate::manifest::Says::text`]).

/// A menu of the app's that a network's programs put rows in, beside the app's own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Menu {
    /// The menu over the person's own name, and the account's part of a phone's Settings.
    Account,
    /// The page of the network the person is on, in the app's Settings.
    Network,
    /// The menu of the node the app talks to, and on a phone the page of its network.
    Node,
    /// What the app's Settings say of the computer it runs on, beside the switch of its halo.
    Computer,
}

impl Menu {
    pub const ALL: [Self; 4] = [Self::Account, Self::Network, Self::Node, Self::Computer];

    /// The name a manifest spells it with.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Account => "account",
            Self::Network => "network",
            Self::Node => "node",
            Self::Computer => "computer",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|menu| menu.as_str() == name)
    }
}

/// One row of a view in a menu of the app's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuRow {
    pub menu: Menu,
    /// Open this row in a temporary card, not a pane.
    pub card: bool,
    /// What the view is handed as its `host.route` when the row is picked, none for its front.
    pub route: Option<String>,
    pub icon: String,
    pub name: String,
    /// What the row opens, in a line, where its name does not say it: under the name on a phone, and
    /// what a screen reader adds.
    pub about: Option<String>,
}

/// One section of the app's help, in the words of the view it is about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HelpSection {
    pub title: String,
    pub says: Vec<String>,
}
