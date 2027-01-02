//! Account (the view `settings`, which `programs` carries): the seated key's account, its
//! picture and keys, whom it blocks, the reports where it runs the network and its deletion
//! (`trust`), and its notifications. Old links to other programs’ screens lead there.
//! `ui/` draws for a pointer, `ui/phone/` for a finger.

#[macro_use(say)]
extern crate view as _;

mod actions;
mod avatar;
mod photo;
mod queries;
mod state;
mod trust;
mod ui;
mod watch;
mod words;

pub use state::Settings;

use view::accounts::Accounts;
use view::prelude::*;

impl View for Settings {
    const NAME: &'static str = crate::sentences::account.english();
    const DESCRIPTION: &'static str = crate::sentences::what_it_is.english();
    const PACK: Option<&'static view::sentence::Pack> = Some(&crate::sentences::PACK);
    const ICON: &'static str = "icons/circle-user.svg";
    const TINT: Tint = Tint::Pink;
    const GROUP: &'static str = crate::sentences::settings.english();
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Program,
        Capability::Op,
        Capability::Host,
        Capability::Clipboard,
        Capability::File,
        Capability::Blob,
        Capability::Chain,
        Capability::Link,
    ];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(560.);
    const PLACES: &'static [view::Place] = state::PLACES;
    const MENUS: &'static [view::MenuRow] = state::MENUS;

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if self.section == state::Section::Agents {
            self.section = state::Section::Account;
        }
        self.renames
            .retain(|account, _| self.session.account == Some(*account));
        self.accounts = Accounts::follow(cx, |view| &mut view.accounts);
        cx.follow::<view::methods::HostRoute>((), |view, route, cx| match route {
            Ok(route) => view.route_to(&route, cx),
            Err(refusal) => cx.log_refused("the route", &refusal),
        })
        .detach();
        self.ask_hosted(cx);
        self.watch(cx);
        let agents = agents_trait::NAME;
        cx.follow_seat(self, agents, |view| &mut view.runs_agents, Self::lead_on);
        let shares = abi::role::OWNERSHIP;
        cx.follow_seat(self, shares, |view| &mut view.shares, Self::lead_on);
        let knows = abi::role::IDENTITY;
        cx.follow_seat(self, knows, |view| &mut view.knows, Self::lead_on);
        let talk = messaging_trait::NAME;
        cx.follow_seat(self, talk, |view| &mut view.keeps_talk, |_, _| {});
        let tells = notifications_trait::NAME;
        cx.follow_seat(self, tells, |view| &mut view.tells, |_, _| {});
    }
}

impl Render for Settings {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ladder = &window.ladder();
        if self.editor.is_some() {
            return ui::photo::editor(self, cx, ladder);
        }
        match ladder.touch {
            true => ui::phone::render(self, ladder, cx),
            false => ui::render(self, ladder, cx),
        }
    }
}

export_view!(Settings);

#[cfg(test)]
mod tests;

view::sentences!();
