//! The headless half hands the app this network's mark, even when no profile pane is open.
use view::prelude::*;

use crate::logo::{Digest, logo};

#[derive(Default)]
pub struct Mark {
    logo: Reread<Option<Digest>>,
}

impl Mark {
    pub fn follow(cx: &mut Context<Self>) -> Self {
        let mut mark = Self::default();
        mark.read(cx);
        mark
    }

    fn read(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |mark| &mut mark.logo,
            |_, reading| logo(reading.host()),
            Self::read,
            |mark, cx| {
                if let Some(digest) = mark.logo.ready() {
                    cx.host().notify::<HostNetworkMark>(*digest);
                } else if let Some(error) = mark.logo.failed() {
                    cx.host().log(format!("Network mark: {error}"));
                }
            },
        );
    }
}
