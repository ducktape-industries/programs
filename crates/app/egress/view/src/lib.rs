//! Web access: whether agents here open web pages, and the vote that turns it on or off (egress's README, "The switch of
//! the web").

#[macro_use(say)]
extern crate view as _;

#[cfg(test)]
mod tests;
mod ui;
mod web;

use serde::{Deserialize, Serialize};
use setting_view::{Keeps, Setting};
use view::prelude::*;

use web::Web;

#[derive(Default, Serialize, Deserialize)]
pub struct WebAccess {
    #[serde(skip)]
    setting: Setting,
    #[serde(skip)]
    web: Reread<Option<Web>>,
}

impl View for WebAccess {
    const NAME: &'static str = crate::sentences::web_access.english();
    const DESCRIPTION: &'static str = crate::sentences::what_it_is.english();
    const PACK: Option<&'static view::sentence::Pack> = Some(&crate::sentences::PACK);
    const DOORLESS: bool = true;
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Chain,
        Capability::Host,
        Capability::Program,
        Capability::Op,
        Capability::Blob,
        Capability::Link,
    ];

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        setting_view::attach(cx);
    }
}

impl Keeps for WebAccess {
    fn setting(&self) -> &Setting {
        &self.setting
    }

    fn setting_mut(&mut self) -> &mut Setting {
        &mut self.setting
    }

    fn forget(&mut self) {
        self.web = Reread::default();
    }

    fn read(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.web,
            |_, reading| web::read(reading.host()),
            Self::read,
        );
    }
}

export_view!(WebAccess);

view::sentences!();
