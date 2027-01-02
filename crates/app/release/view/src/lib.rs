//! Releases, whose screen is headed Updates from: whose new versions this network takes, and whether they install by
//! themselves (release's README, "On a screen"). By the link to the switch of one network it is that switch alone.

#[macro_use(say)]
extern crate view as _;

mod following;
mod switch;
#[cfg(test)]
mod tests;
mod ui;

use crosspond_role::act::Seek;
use release_contract::FROM;
use serde::{Deserialize, Serialize};
use setting_view::{Keeps, Setting};
use switch_card::path_of;
use view::design::Ladder;
use view::host::is_declined;
use view::methods::NamedSubmit;
use view::prelude::*;
use view::{Div, Visits};

use following::{Act, Following, Network, Press};
use switch::Updates;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdatesFrom {
    /// The path of the link to the switch shown. The app hands a link out once, so it is kept for the code
    /// that takes this view over.
    switch: Option<Vec<String>>,
    #[serde(skip)]
    visits: Visits,
    #[serde(skip)]
    setting: Setting,
    #[serde(skip)]
    following: Reread<Option<Following>>,
    #[serde(skip)]
    updates: Reread<Option<Updates>>,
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
        let switch_of = |route: &str| path_of(route, FROM).map(Some);
        Visits::follow_links(cx, |view| &mut view.visits, switch_of, Self::opens);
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
        self.updates = Reread::default();
    }

    fn over_content(&self, ladder: &Ladder, theme: &Theme, cx: &Context<Self>) -> Option<Div> {
        (self.visits).led_nowhere(|view| &mut view.visits, ladder, theme, cx)
    }

    fn read(&mut self, cx: &mut Context<Self>) {
        if self.switch.is_some() {
            return self.reads_updates(cx);
        }
        cx.reread(
            self,
            |view| &mut view.following,
            |view, reading| following::read(reading.host(), view.setting.reader.clone()),
            Self::read,
        );
    }
}

impl UpdatesFrom {
    /// Shows the switch a link names, or every network where it names none.
    fn opens(&mut self, switch: Option<Vec<String>>, cx: &mut Context<Self>) {
        if self.switch == switch {
            return;
        }
        self.switch = switch;
        self.forget();
        self.setting.stops();
        self.read(cx);
        cx.notify();
    }

    fn reads_updates(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.updates,
            |view, reading| {
                let path = view.switch.clone().unwrap_or_default();
                switch::read(reading.host(), path, view.setting.reader.account)
            },
            Self::reads_updates,
        );
    }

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
