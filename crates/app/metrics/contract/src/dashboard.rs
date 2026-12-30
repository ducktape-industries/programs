//! A dashboard: charts of figures beside each other, for what a few people look at every day. It keeps which
//! figures those are and nothing of what they said, so each chart shows them as they are when it is looked at.
use abi::AccountNumber;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::{FigureId, Named};

/// Which figure a chart shows, and which things of it, each as a line of its own, at most `LINES`.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Chart {
    /// These things, called as `standings` calls them; none for a figure of the network as a whole.
    Things {
        figure: FigureId,
        things: Vec<String>,
    } = 0,
    /// As many as this of whichever things are most in the time that is looked at, so one that is new
    /// tomorrow stands there tomorrow.
    Most { figure: FigureId, how_many: u8 } = 1,
}

impl Chart {
    pub fn figure(&self) -> &FigureId {
        match self {
            Chart::Things { figure, .. } | Chart::Most { figure, .. } => figure,
        }
    }
}

/// A chart on its dashboard, by a number that no other chart there ever gets.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Charted {
    pub number: u32,
    pub chart: Chart,
}

/// A dashboard with its charts in the order they are shown. `also` has its title in other languages and
/// `maker` is none for the one metrics brings: who names one names it in their own words, which stay as they
/// are for everybody.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Dashboard {
    pub dashboard: u32,
    pub title: String,
    pub also: Vec<Named>,
    pub maker: Option<AccountNumber>,
    pub made: u64,
    pub charts: Vec<Charted>,
}

/// What was done to a dashboard, with what stood there until then, which is all it takes to put it back.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Did {
    /// It was called this before.
    Renamed { from: String } = 0,
    /// This chart was put on it.
    Put { chart: Charted } = 1,
    /// This chart stood before that one, or was the last.
    Moved { chart: Charted, before: Option<u32> } = 2,
    /// This chart was taken off, from before that one, or from the end.
    Took { chart: Charted, before: Option<u32> } = 3,
}

/// One change of a dashboard: which one of it, counted from 1, when, by whom and what.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct DashboardChange {
    pub change: u32,
    pub at: u64,
    pub by: AccountNumber,
    pub did: Did,
}
