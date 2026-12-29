//! On the network's pane, for a reader who votes: that enough computers joined for it to grow to as many
//! validators as are enough, by valset's count (`Candidates`), and how to vote them in; or what has to be
//! settled first. That count holds computers that are off by now, so it says how many this node reaches.
use view::design::Ladder;
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use super::parts::{self, Elsewhere};
use crate::queries::Node;
use crate::{Nodes, words};

pub(super) fn block(view: &Nodes, ladder: &Ladder, theme: &Theme) -> Option<Stateful<Div>> {
    let stands = view.voting.suggests()?;
    let title = div()
        .text_type(ladder.body)
        .font_weight(FontWeight::MEDIUM)
        .child(say!(enough_computers_joined, enough = stands.enough));
    let section = design::section(theme)
        .id("nodes-together")
        .child(parts::title("nodes-together-title", title))
        .child(design::quiet(words::why_enough(stands), theme));
    Some(match &stands.refused {
        Some(why) => {
            let settles = parts::opens(view, Elsewhere::WhatHoldsItBack, ladder, theme);
            section
                .child(design::quiet(words::refused(why), theme).id("nodes-together-refused"))
                .children(settles.map(|open| div().flex().child(open.small())))
        }
        None => {
            let connected = connected(view)
                .map(|says| design::quiet(says, theme).id("nodes-together-connected"));
            section
                .children(connected)
                .child(design::quiet(say!(open_each_to_vote), theme))
        }
    })
}

fn connected(view: &Nodes) -> Option<String> {
    let nodes = view.nodes.ready()?.iter();
    let followers: Vec<&Node> = nodes.filter(|node| !node.validator).collect();
    let mut connected = 0;
    for node in &followers {
        connected += u64::from(view.peers().connects(&node.key)?);
    }
    let followers = followers.len() as u64;
    Some(say!(connected_of_followers, connected, followers))
}
