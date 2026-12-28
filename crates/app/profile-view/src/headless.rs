//! What runs of the profile while nobody has it open: the network's mark for the app to draw, and its words for the app to
//! say. An app that takes one of them no more than an older one did is not asked for it.
use view::Notifier;
use view::prelude::*;

use crate::mark::Mark;
use crate::words::AppWords;

#[derive(Default)]
pub struct Headless {
    mark: Option<Entity<Mark>>,
    words: Option<Entity<AppWords>>,
}

impl Notifier for Headless {
    const NAME: &'static str = crate::sentences::network_profile.english();
    const CAPABILITIES: &'static [Capability] = &[Capability::Host, Capability::Program];

    fn new(cx: &mut Context<Self>) -> Self {
        cx.land(cx.host().ask::<HostMethods>(()), |headless, host, cx| {
            let takes = |kind| host.as_ref().is_ok_and(|host| host.has(kind));
            headless.mark = takes(HostNetworkMark::KIND).then(|| cx.new(Mark::follow));
            headless.words = takes(HostNetworkWords::KIND).then(|| cx.new(AppWords::follow));
        })
        .detach();
        Self::default()
    }
}
