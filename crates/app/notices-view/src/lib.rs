//! The list of the notices this device holds for a person on this network: what the app seats under
//! its bell and in a phone's Notifications tab. The device holds the notices and says each as it
//! comes, is read or goes (`held.rs`); this view decides what is listed and how (`folds.rs`, `ui.rs`,
//! `row.rs`), and hands every press back to the device.

#[macro_use(say)]
extern crate view as _;

mod emptied;
mod folds;
mod held;
mod row;
mod ui;
mod words;

use serde::{Deserialize, Serialize};
use view::Rems;
use view::design::{self, Results, Stand};
use view::methods::{
    ChainHeads, FrameLayout, HeldNotices, HeldRead, HostPages, HostRoute, HostSession, HostShow,
    HostVisible, LinkPlace, NotifyClear, NotifyOpen, NotifyRead, OpenHeld, Place, Session,
    WatchHostPages, WatchNotifyHeld, refusal,
};
use view::prelude::*;

use crate::held::Held;

/// The app's own page of what may notify a person, by the key `host.pages` names it with.
const SETTINGS: &str = "notifications";

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Notices {
    #[serde(skip)]
    held: Held,
    /// The chain said its time since the list came on screen; until then an age is told by the device's.
    #[serde(skip)]
    hears_the_chain: bool,
    /// What is followed while the view is on screen, or has heard nothing to draw as it comes there.
    #[serde(skip)]
    following: Option<[Task<()>; 2]>,
    #[serde(skip)]
    is_on_screen: bool,
    #[serde(skip)]
    layout: Option<FrameLayout>,
    #[serde(skip)]
    session: Session,
    #[serde(skip)]
    has_settings: bool,
    /// The app does not seat it here as the list, so it is told nothing.
    #[serde(skip)]
    is_elsewhere: bool,
    #[serde(skip)]
    emptying: Emptying,
    /// How tall the rows stood when they were last drawn, which the list keeps as it empties.
    #[serde(skip)]
    height: Pixels,
    #[serde(skip)]
    stand: Stand,
    #[serde(skip)]
    results: Results,
}

/// A list its reader empties here: its rows go one after another, and what is said in their place
/// comes up as they do.
#[derive(Clone, Copy, Default, PartialEq)]
enum Emptying {
    #[default]
    Still,
    /// Every row is on its way out, in turn from this one, the first in sight.
    From(usize),
    Emptied,
}

impl View for Notices {
    const NAME: &'static str = crate::sentences::notifications.english();
    const DESCRIPTION: &'static str = crate::sentences::what_it_is.english();
    const ICON: &'static str = "icons/bell.svg";
    const MIN_WINDOW_WIDTH: Rems = design::rem(280.);
    const PACK: Option<&'static view::sentence::Pack> = Some(&crate::sentences::PACK);
    const CAPABILITIES: &'static [Capability] =
        &[Capability::Host, Capability::Notify, Capability::Chain];
    const DOORLESS: bool = true;

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        cx.follow_framing(|view, framing, cx| {
            match framing {
                Ok(framing) => view.layout = Some(framing.layout),
                Err(refused) => cx.log_refused("how it is framed", &refused),
            }
            cx.notify();
        })
        .detach();
        cx.follow::<HostVisible>((), |view, visible, cx| match visible {
            Ok(visible) => view.shown(visible, cx),
            Err(refused) => cx.log_refused("whether it is on screen", &refused),
        })
        .detach();
        cx.follow::<HostRoute>((), |view, route, cx| match route {
            Ok(_) => {
                view.held.list.scroll_to(ListOffset::default());
                cx.notify();
            }
            Err(refused) => cx.log_refused("where it is sent", &refused),
        })
        .detach();
        cx.follow::<HostSession>((), |view, session, cx| match session {
            Ok(session) => {
                view.session = session;
                cx.notify();
            }
            Err(refused) => cx.log_refused("the session", &refused),
        })
        .detach();
        cx.follow::<WatchHostPages>((), |view, pages, cx| match pages {
            Ok(HostPages { pages }) => {
                view.has_settings = pages.iter().any(|page| page.key == SETTINGS);
                cx.notify();
            }
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
            Err(refused) => cx.log_refused("the app's own pages", &refused),
        })
        .detach();
        self.shown(true, cx);
    }
}

impl Notices {
    /// On screen it follows what is held from the first again, so that what was held before stands
    /// drawn until the whole of it is said anew.
    fn shown(&mut self, is_on_screen: bool, cx: &mut Context<Self>) {
        self.is_on_screen = is_on_screen;
        if !is_on_screen {
            self.emptying = Emptying::Still;
            self.rests();
            return;
        }
        if self.following.is_some() {
            return;
        }
        self.held.begins_again();
        self.hears_the_chain = false;
        let held = cx.follow::<WatchNotifyHeld>((), |view, item, cx| match item {
            Ok(item) => view.hear(item, cx),
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {
                view.is_elsewhere = true;
                cx.notify();
            }
            Err(refused) => cx.log_refused("what this device holds", &refused),
        });
        let heads = cx.follow::<ChainHeads>((), |view, head, cx| match head {
            Ok(head) => {
                view.hears_the_chain = true;
                cx.time_is(head.time);
            }
            Err(refused) => cx.log_refused("the chain's heads", &refused),
        });
        self.following = Some([held, heads]);
    }

    fn rests(&mut self) {
        let has_what_it_draws = self.held.is_heard() | self.is_elsewhere;
        if has_what_it_draws & !self.is_on_screen {
            self.following = None;
        }
    }

    fn hear(&mut self, item: HeldNotices, cx: &mut Context<Self>) {
        if !self.hears_the_chain {
            cx.time_is(item.now.saturating_mul(1_000));
        }
        self.held.hear(item);
        self.emptying = match (self.emptying, self.held.rows().is_empty()) {
            (Emptying::From(_) | Emptying::Emptied, true) => Emptying::Emptied,
            _ => Emptying::Still,
        };
        self.rests();
        cx.notify();
    }

    fn open(&mut self, id: u64, click: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        let place = match window.secondary_held(click.modifiers()) {
            true => LinkPlace::Window,
            false => LinkPlace::Here,
        };
        cx.host().notify::<NotifyOpen>(OpenHeld { id, place });
    }

    fn fold(&mut self, id: u64, cx: &mut Context<Self>) {
        self.held.fold(id);
        cx.notify();
    }

    fn read_all(&mut self, cx: &mut Context<Self>) {
        cx.host().notify::<NotifyRead>(HeldRead::All);
        self.results.say(words::ALL_READ);
        cx.notify();
    }

    fn clear_read(&mut self, cx: &mut Context<Self>) {
        let done: Vec<u64> = self.held.done().collect();
        if done.len() == self.held.rows().len() {
            self.emptying = Emptying::From(self.held.first_in_sight());
        }
        cx.host().notify::<NotifyClear>(done);
        self.results.say(words::CLEARED);
        cx.notify();
    }

    fn open_settings(&mut self, cx: &mut Context<Self>) {
        let page = Place::Page(SETTINGS.to_owned());
        cx.host().notify::<HostShow>(page);
    }
}

impl Render for Notices {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ladder = window.ladder();
        let theme = *cx.global::<Theme>();
        ui::screen(self, &ladder, &theme, cx)
    }
}

export_view!(Notices);

view::sentences!();

#[cfg(test)]
mod tests;
