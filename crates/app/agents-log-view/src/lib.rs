//! Agents, the network's agents by their conversations and the frames each one holds.
use harness_view::{Agents, Look};
use view::prelude::*;

export_view!(Agents, |agents| agents.wear(Look::Log));
