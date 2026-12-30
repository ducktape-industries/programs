//! The publisher whose guides a view links: the one this network's profile names, and ours on a network
//! that names none or keeps no profile.
use profile_trait::Publisher;
use serde::{Deserialize, Serialize};

use crate::host::{Error, Host};
use crate::{Context, Reread};

/// The publisher a view draws its links by, none while that is unread. A view kept as it stood holds it,
/// so its first picture has the links again.
#[derive(Default, Serialize, Deserialize)]
pub struct Published {
    publisher: Reread<Publisher>,
}

impl Published {
    pub fn publisher(&self) -> Option<&Publisher> {
        self.publisher.ready()
    }
}

impl<V: 'static> Context<'_, V> {
    pub fn follow_publisher(&mut self, view: &mut V, of: fn(&mut V) -> &mut Published) {
        self.reread(
            view,
            move |view| &mut of(view).publisher,
            |_, reading| named(reading.host()),
            move |view, cx| cx.follow_publisher(view, of),
        );
    }
}

async fn named(host: Host) -> Result<Publisher, Error> {
    let entries = match host.query(Publisher::asked()).await {
        Err(refused) if refused.code == ::error::code::UNSUPPORTED => Vec::new(),
        entries => entries?,
    };
    Publisher::answered(entries)
}
