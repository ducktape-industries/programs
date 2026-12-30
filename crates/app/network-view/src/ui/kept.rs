//! The pane of a setting that another program keeps: that program's own screen, framed, or for the short link the way to
//! it, so it is changed where the program says how.
use view::Div;
use view::prelude::*;

use super::{On, group, opens, quiet};
use crate::setting::Setting;

const MOST_H: view::Rems = view::design::rem(720.);
/// Where Nodes says whether the network's link works anywhere, among the servers its computers meet at.
const MEETING: &str = "meet";

pub fn sections(on: On, setting: Setting) -> Vec<Div> {
    let screen = setting.role().and_then(|role| on.view.link_to(role, &[]));
    let framed = |screen| {
        view::embed(format!("network-{}", setting.key()), screen)
            .body()
            .fits()
            .shares_layer()
            .w_full()
            .max_h(MOST_H)
    };
    screen
        .map(|screen| div().child(framed(screen)))
        .into_iter()
        .collect()
}

/// The short link, which Nodes keeps beside the servers the network's computers meet at.
pub fn elsewhere(on: On) -> Vec<Div> {
    let button = ("network-to-meeting", say!(open_nodes));
    let there = opens(on, button, abi::role::HALO, &[MEETING]);
    vec![
        group()
            .child(quiet(say!(nodes_turns_this_link), on))
            .children(there),
    ]
}
