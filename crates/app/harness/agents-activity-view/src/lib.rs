//! Agents, the network's agents by what each was asked and answered.
use harness_view::{Agents, Look};
use view::prelude::*;

export_view!(Agents, |agents| agents.wear(Look::Activity));
