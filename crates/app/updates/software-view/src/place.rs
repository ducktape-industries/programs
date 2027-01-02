//! What a row of the page is for, and the groups its rows stand in.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Place {
    /// The node that keeps the network.
    Core,
    /// What runs the apps' own work on a computer.
    Halo,
    App(String),
    /// One vote for everything that is new.
    All,
    /// Where the reader adds an app of their own.
    Own,
}

const CORE: &str = "/core";
const HALO: &str = "/halo";
const ALL: &str = "/all";
const OWN: &str = "/own";

impl Place {
    /// What the window's history keeps of a row's page: an app's is the route that opens it, and no app
    /// is called as the others are.
    pub fn address(&self) -> &str {
        match self {
            Self::App(app) => app,
            Self::Core => CORE,
            Self::Halo => HALO,
            Self::All => ALL,
            Self::Own => OWN,
        }
    }

    pub fn at(address: &str) -> Option<Self> {
        match address {
            "" => None,
            CORE => Some(Self::Core),
            HALO => Some(Self::Halo),
            ALL => Some(Self::All),
            OWN => Some(Self::Own),
            app => Some(Self::App(app.to_owned())),
        }
    }

    pub fn shares_its_vote_with(&self, other: &Self) -> bool {
        let is_the_core = |place: &Self| matches!(place, Self::Core | Self::Halo);
        self == other || (is_the_core(self) && is_the_core(other))
    }

    pub fn app(&self) -> Option<&str> {
        match self {
            Self::App(app) => Some(app),
            Self::Core | Self::Halo | Self::All | Self::Own => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    /// The apps this network made itself.
    Own,
    Nodes,
    Updates,
    NotAllowed,
    Running,
    ToAdd,
    Views,
}
