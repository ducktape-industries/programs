//! Account (the view `settings`, which `programs` carries): the seated key's account, its
//! picture and keys, whom it blocks, the reports where it runs the network and its deletion
//! (`trust`), what rings it (`rings`), its agents, policies and invites, each a section a route opens (`agents`); `ui/` draws for a pointer, `ui/phone/` for a finger.

#[macro_use(say)]
extern crate view as _;

mod actions;
mod avatar;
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
    const NAME: &'static str = "Account";
    const DESCRIPTION: &'static str = "Your account, its keys, whom it blocks, what rings you, the agents it manages, your policies, and invites.";
    const PACK: Option<&'static view::sentence::Pack> = Some(&crate::sentences::PACK);
    const ICON: &'static str = "icons/circle-user.svg";
    const TINT: Tint = Tint::Pink;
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

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.accounts = Accounts::follow(cx, |view| &mut view.accounts);
        cx.follow::<view::methods::HostRoute>((), |view, route, cx| match route {
            Ok(route) => view.route_to(&route, cx),
            Err(refusal) => cx.log_refused("the route", &refusal),
        })
        .detach();
        self.ask_hosted(cx);
        self.watch(cx);
        cx.follow_running(self, queries::HARNESS, |view| &mut view.harness, |_, _| {});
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
