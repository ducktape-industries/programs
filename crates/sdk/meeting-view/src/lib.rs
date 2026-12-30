//! From where an invite leads a device to this network: from anywhere by the servers that introduce one
//! to its computers, and from nearby alone where the network names none (README).

#[macro_use(say)]
extern crate view as _;

use ducklink::NetworkLink;
use halo_role::ask;
use view::Reread;
use view::prelude::*;

#[cfg(test)]
mod tests;
pub mod ui;

/// Where Nodes shows the servers that introduce a device here, under the program that fills the halo role.
pub const MEET: &str = "meet";

/// From where an invite leads a device here, which the program that keeps the network's computers says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Way {
    /// A server introduces a device to this network, or its halo is from before it could say.
    Stands,
    /// Nobody introduces one: a device finds this network only on the networks its computers are on.
    Missing,
}

/// What a view that makes invites keeps of it: the way in, as read from who says it.
#[derive(Default)]
pub struct Meeting {
    way: Reread<Way>,
}

/// A view that keeps a [`Meeting`], and what it does once the way was read.
pub trait Meets: View {
    fn meeting(&mut self) -> &mut Meeting;
    fn way_was_read(&mut self, _cx: &mut Context<Self>) {}
}

impl Meeting {
    pub fn names_no_server(&self) -> bool {
        matches!(self.way.ready(), Some(Way::Missing))
    }

    pub fn is_reading(&self) -> bool {
        self.way.is_loading()
    }
}

/// Whether an `invite` says where a computer of its network is, so that it leads there with no server. An app or a node
/// from before that makes one that doesn't.
pub fn says_where(invite: &str) -> bool {
    let link = NetworkLink::read(invite).ok();
    let brings = link.and_then(|link| link.brings);
    brings.is_some_and(|brings| !brings.computers.is_empty())
}

pub fn read<V: Meets>(view: &mut V, cx: &mut Context<V>) {
    cx.reread_then(
        view,
        |view| &mut view.meeting().way,
        |_, reading| way(reading.host()),
        read,
        |view, cx| {
            if view.meeting().way.ready().is_some() {
                view.way_was_read(cx);
            }
        },
    );
}

fn reads_way_anew<V: Meets>(view: &mut V, cx: &mut Context<V>) {
    view.meeting().way.try_anew();
    read(view, cx);
}

async fn way(host: Host) -> Result<Way, Error> {
    let named = host.query_where_known(ask::Coordinators).await?;
    let names_none = named.is_some_and(|named| named.list.is_empty());
    Ok(match names_none {
        true => Way::Missing,
        false => Way::Stands,
    })
}

view::sentences!();
