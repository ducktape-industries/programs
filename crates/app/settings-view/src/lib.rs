//! Account (the `settings` program's view): the seated key's account, its
//! picture and keys, whom it blocks, the reports where it runs the network and its deletion
//! (`trust`), its agents, policies and invites, each a section a route opens (`agents`); `ui/` draws for a pointer, `ui/phone/` for a finger.
mod actions;
mod avatar;
mod photo;
mod policies;
mod queries;
mod state;
mod trust;
mod ui;
mod watch;
mod words;

pub use state::Settings;

use view::prelude::*;

impl View for Settings {
    const NAME: &'static str = "Account";
    const DESCRIPTION: &'static str = "Your account, its keys, whom it blocks, the agents it manages, your policies, and invites.";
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

    fn new(_: &mut Window, _: &mut Context<Self>) -> Self {
        Self {
            ttl: 1,
            ..Self::default()
        }
    }

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if self.portraits.is_none() {
            self.portraits = Some(cx.new(|_| view::faces::Portraits::default()));
        }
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
        self.rem = window.rem_size().into();
        if window.touch() {
            ui::phone::render(self, cx).into_any_element()
        } else {
            ui::render(self, cx).into_any_element()
        }
    }
}

export_view!(Settings);

#[cfg(test)]
mod tests;
