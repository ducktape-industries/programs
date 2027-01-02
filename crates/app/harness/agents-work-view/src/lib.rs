//! Agents, with each agent's day and work first on its page.
use harness_view::{Agents, Look};
use view::prelude::*;

export_view!(Agents, |agents| agents.wear(Look::Work));
