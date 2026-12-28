//! Network profile: the network's own picture, and its owners' actions to replace or remove it.

#[macro_use(as_is, say)]
extern crate view as _;

mod headless;
mod mark;
mod render;
#[cfg(test)]
mod tests;
mod words;

use logo_view::Logo;
use serde::{Deserialize, Serialize};
use view::prelude::*;

pub use headless::Headless;
export_notifier!(Headless);

#[derive(Default, Serialize, Deserialize)]
pub struct Editor {
    #[serde(skip)]
    logo: Option<Entity<Logo>>,
}

impl View for Editor {
    const NAME: &'static str = crate::sentences::network_profile.english();
    const DESCRIPTION: &'static str = crate::sentences::what_it_is.english();
    const PACK: Option<&'static view::sentence::Pack> = Some(&crate::sentences::PACK);
    const DOORLESS: bool = true;
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Chain,
        Capability::Host,
        Capability::Program,
        Capability::Op,
        Capability::File,
    ];

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let logo = cx.new(|_| Logo::default());
        self.logo = Some(logo.clone());
        cx.follow::<HostSession>((), move |_, session, cx| match session {
            Ok(session) => {
                logo.update(cx, |logo, cx| logo.seated(session, cx));
                cx.notify();
            }
            Err(refusal) => cx.log_refused("the session", &refusal),
        })
        .detach();
    }
}

export_view!(Editor);

view::sentences!();
