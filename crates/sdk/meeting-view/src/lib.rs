//! From where an invite leads a device to this network: from anywhere by the servers that introduce one
//! to its computers, and from nearby alone where the network names none (README).

#[macro_use(say)]
extern crate view as _;

use ducklink::NetworkLink;
use halo_role::{Coordinators, ask};
use std::rc::Rc;
use view::Reread;
use view::prelude::*;

#[cfg(test)]
mod tests;
pub mod ui;

/// The servers an unsent invite was prepared under, unknown on an older network.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Way(Option<Rc<Coordinators>>);

impl Way {
    pub fn names_no_server(&self) -> bool {
        self.0.as_ref().is_some_and(|named| named.list.is_empty())
    }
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
    pub fn way(&self) -> Way {
        self.way.ready().cloned().unwrap_or_default()
    }

    pub fn names_no_server(&self) -> bool {
        self.way().names_no_server()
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
        V::way_was_read,
    );
}

fn reads_way_anew<V: Meets>(view: &mut V, cx: &mut Context<V>) {
    view.meeting().way.try_anew();
    read(view, cx);
}

async fn way(host: Host) -> Result<Way, Error> {
    let named = host.query_where_known(ask::Coordinators).await?;
    Ok(Way(named.map(Rc::new)))
}

view::sentences!();
