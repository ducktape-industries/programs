//! An agent conversation as read on a device, including who runs the computers that answer.
use crate::talk::{self as agent_talk, With};
use encryption_role::device::Keys;
use futures::future::{try_join, try_join_all};
use messaging_trait::ask::Heads;
use messaging_trait::{PageRequest, Places};
use view::prelude::*;

/// A computer by its key, and whose it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Computer {
    pub node: Vec<u8>,
    pub owner: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Talk {
    pub stands: agent_talk::Talk,
    pub computers: Vec<Computer>,
    pub has_words: bool,
}

impl Talk {
    /// Whether everybody reads what was said so far, and the next message is the first that is encrypted.
    pub fn begins_with_the_next_message(&self) -> bool {
        self.has_words & self.stands.since.is_none()
    }
}

async fn computer(host: &Host, node: &[u8]) -> Result<Computer, Error> {
    let key = node.to_vec();
    let listed = host.query(halo_role::ask::Node { key: key.clone() });
    let owner = listed.await?.and_then(|listed| listed.owner);
    Ok(Computer { node: key, owner })
}

/// How the agent stands in a conversation of the view's own program; None with one that answers nothing
/// encrypted there.
pub async fn read(host: &Host, with: &With) -> Result<Option<Talk>, Error> {
    let Some(stands) = agent_talk::read(host, &Keys(host.clone()), with).await? else {
        return Ok(None);
    };
    let computers = stands.computers.iter().map(|node| computer(host, node));
    let heads = host.query(Heads {
        of: Places::Spoken(vec![with.at.clone()]),
        page: PageRequest::every(),
    });
    let (computers, heads) = try_join(try_join_all(computers), heads).await?;
    Ok(Some(Talk {
        stands,
        computers,
        has_words: !heads.items.is_empty(),
    }))
}
