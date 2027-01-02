//! Copied code: by the link to the switch for another network's code, that switch alone, which a page shows in
//! its place (`switch-card`). What is copied stands in Forge, and crosspond's screen lists it by network, so
//! opened by itself this says where those are (forge-sync's README, "On a screen").

#[macro_use(say)]
extern crate view as _;

mod switch;
#[cfg(test)]
mod tests;

use forge_sync_contract::CODE;
use serde::{Deserialize, Serialize};
use setting_view::{Keeps, Setting, ui};
use switch_card::path_of;
use view::design::Ladder;
use view::prelude::*;
use view::{Div, Visits};

use switch::Code;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CopiedCode {
    /// The path of the link to the switch shown. The app hands a link out once, so it is kept for the code
    /// that takes this view over.
    switch: Option<Vec<String>>,
    #[serde(skip)]
    visits: Visits,
    #[serde(skip)]
    setting: Setting,
    #[serde(skip)]
    code: Reread<Option<Code>>,
}

impl View for CopiedCode {
    const NAME: &'static str = crate::sentences::copied_code.english();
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
        let switch_of = |route: &str| path_of(route, CODE).map(Some);
        Visits::follow_links(cx, |view| &mut view.visits, switch_of, Self::opens);
    }
}

impl Keeps for CopiedCode {
    fn setting(&self) -> &Setting {
        &self.setting
    }

    fn setting_mut(&mut self) -> &mut Setting {
        &mut self.setting
    }

    fn forget(&mut self) {
        self.code = Reread::default();
    }

    fn over_content(&self, ladder: &Ladder, theme: &Theme, cx: &Context<Self>) -> Option<Div> {
        (self.visits).led_nowhere(|view| &mut view.visits, ladder, theme, cx)
    }

    fn read(&mut self, cx: &mut Context<Self>) {
        if self.switch.is_none() {
            return;
        }
        cx.reread(
            self,
            |view| &mut view.code,
            |view, reading| {
                let path = view.switch.clone().unwrap_or_default();
                switch::read(reading.host(), path, view.setting.reader.account)
            },
            Self::read,
        );
    }
}

impl CopiedCode {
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

    fn section(&self, ladder: &Ladder, theme: &Theme, cx: &mut Context<Self>) -> Div {
        let on = match ui::on(self, ladder, theme, cx) {
            Ok(on) => on,
            Err(waits) => return waits,
        };
        if self.switch.is_none() {
            return ui::quiet(say!(copies_stand_in_forge), on);
        }
        match ui::read(&self.code, Self::read, ladder, theme, cx) {
            Ok(Some(code)) => switch::drawn(code, on, cx),
            Ok(None) => switch_card::leads_nowhere(on),
            Err(waits) => waits,
        }
    }
}

impl Render for CopiedCode {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let ladder = window.ladder();
        let sections = vec![self.section(&ladder, &theme, cx)];
        ui::screen(self, say!(copied_code), sections, &ladder, &theme, cx)
    }
}

export_view!(CopiedCode);

view::sentences!();
