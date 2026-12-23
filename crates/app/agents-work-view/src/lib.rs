//! Agents, the network's agents by what they work on: everyone's work on the front page.
use harness_view::{Agents, Look};
use view::prelude::*;

export_view!(Agents, |agents| agents.wear(Look::Work));
