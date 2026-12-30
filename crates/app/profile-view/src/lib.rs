//! Network profile: the network's own picture, and its owners' actions to replace or remove it. A screen that
//! frames it, such as Network settings, gets the picture and the actions alone, at their own height.

#[macro_use(as_is, say)]
extern crate view as _;

mod headless;
mod logo;
mod logo_drawn;
mod mark;
mod render;
#[cfg(test)]
mod tests;
mod words;

use serde::{Deserialize, Serialize};
use view::methods::FrameLayout;
use view::prelude::*;

use crate::logo::Logo;

pub use headless::Headless;
export_notifier!(Headless);

#[derive(Default, Serialize, Deserialize)]
pub struct Editor {
    #[serde(skip)]
    logo: Option<Entity<Logo>>,
    #[serde(skip)]
    is_framed: bool,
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
        cx.follow_framing(|view, framing, cx| match framing {
            Ok(framing) => {
                view.is_framed = framing.layout != FrameLayout::Fill;
                cx.notify();
            }
            Err(refusal) => cx.log_refused("the frame", &refusal),
        })
        .detach();
    }
}

export_view!(Editor);

view::sentences!();
