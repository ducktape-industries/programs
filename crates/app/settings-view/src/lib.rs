//! Account (the view `settings`, which `programs` carries): the seated key's account, its
//! picture and keys, whom it blocks, the reports where it runs the network and its deletion
//! (`trust`), what is done as it without its yes (`approvals`) and what takes its face (`guarding`), what rings it (`rings`), its agents, policies and invites, each a section a route opens (`agents`); `ui/` draws for a pointer, `ui/phone/` for a finger.

#[macro_use(as_is, say)]
extern crate view as _;

mod actions;
mod approvals;
mod avatar;
mod guarding;
mod photo;
mod policies;
mod queries;
mod rings;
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
        Capability::Invite,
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
    const HELP: &'static [view::HelpSection] = words::HELP;

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.accounts = Accounts::follow(cx, |view| &mut view.accounts);
        cx.observe_self(|view, _, cx| view.look_for_whom_to_add(cx))
            .detach();
        cx.follow::<view::methods::HostRoute>((), |view, route, cx| match route {
            Ok(route) => view.route_to(&route, cx),
            Err(refusal) => cx.log_refused("the route", &refusal),
        })
        .detach();
        self.ask_hosted(cx);
        cx.follow_guard(|view| &mut view.guarding.here);
        self.watch(cx);
        let agents = agents_trait::NAME;
        cx.follow_seat(self, agents, |view| &mut view.runs_agents, |_, _| {});
    }
}

impl Render for Settings {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ladder = &window.ladder();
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
