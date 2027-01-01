//! Releases, whose screen is headed Updates from: whose new versions this network takes, and whether they install by
//! themselves (release's README, "On a screen").

#[macro_use(say)]
extern crate view as _;

mod following;
#[cfg(test)]
mod tests;
mod ui;

use crosspond_role::act::Seek;
use serde::{Deserialize, Serialize};
use setting_view::{Keeps, Setting};
use view::host::is_declined;
use view::methods::NamedSubmit;
use view::prelude::*;

use following::{Act, Following, Network, Press};

#[derive(Default, Serialize, Deserialize)]
pub struct UpdatesFrom {
    #[serde(skip)]
    setting: Setting,
    #[serde(skip)]
    following: Reread<Option<Following>>,
}

impl View for UpdatesFrom {
    const NAME: &'static str = crate::sentences::releases.english();
    const DESCRIPTION: &'static str = crate::sentences::what_it_is.english();
    const PACK: Option<&'static view::sentence::Pack> = Some(&crate::sentences::PACK);
    const DOORLESS: bool = true;
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Chain,
        Capability::Host,
        Capability::Program,
        Capability::Op,
        Capability::Link,
    ];

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        setting_view::attach(cx);
    }
}

impl Keeps for UpdatesFrom {
    fn setting(&self) -> &Setting {
        &self.setting
    }

    fn setting_mut(&mut self) -> &mut Setting {
        &mut self.setting
    }

    fn forget(&mut self) {
        self.following = Reread::default();
    }

    fn read(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.following,
            |view, reading| following::read(reading.host(), view.setting.reader.clone()),
            Self::read,
        );
    }
}

impl UpdatesFrom {
    fn follow(&mut self, network: &Network, act: Act, cx: &mut Context<Self>) {
        let Some(following) = self.following.ready().and_then(Option::as_ref) else {
            return;
        };
        let press = act.on(network);
        let does = following::words(act, &network.name_and_channel());
        match following.press(network, act) {
            Press::Asks(motion) => {
                setting_view::asks(self, press, (motion, does.clone()), &does, cx);
            }
            Press::Sends(op) => {
                let (host, told) = (cx.host(), following.releaser.call(&op));
                let work = async move {
                    match host.ask::<NamedSubmit>(told).await {
                        Err(refusal) if is_declined(&refusal) => Err(refusal),
                        sent => Ok(design::failure(&sent).into_iter().collect()),
                    }
                };
                setting_view::act(self, press, say!(sent_does, does), work, cx);
            }
            Press::Seeks(network) => {
                let seeks = setting_view::sends(cx.host(), Seek { network });
                setting_view::act(self, press, say!(sent_does, does), seeks, cx);
            }
            Press::NotTheirs => {}
        }
    }
}

export_view!(UpdatesFrom);

view::sentences!();
