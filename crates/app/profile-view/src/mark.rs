//! The headless half of the view supplies the mark even when no profile pane is open.
use logo_view::{Digest, logo};
use view::Notifier;
use view::prelude::*;

#[derive(Default)]
pub struct Mark {
    logo: Reread<Option<Digest>>,
}

impl Notifier for Mark {
    const NAME: &'static str = "Network profile";
    const CAPABILITIES: &'static [Capability] = &[Capability::Host, Capability::Program];

    fn new(cx: &mut Context<Self>) -> Self {
        cx.land(cx.host().ask::<HostMethods>(()), |mark, host, cx| {
            if host.is_ok_and(|host| host.has(HostNetworkMark::KIND)) {
                mark.read(cx);
            }
        })
        .detach();
        Self::default()
    }
}

impl Mark {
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
