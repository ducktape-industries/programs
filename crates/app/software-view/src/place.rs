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
}

impl Place {
    pub fn app(&self) -> Option<&str> {
        match self {
            Self::App(app) => Some(app),
            Self::Core | Self::Halo | Self::All => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Nodes,
    Updates,
    NotAllowed,
    Running,
    ToAdd,
    Views,
}
