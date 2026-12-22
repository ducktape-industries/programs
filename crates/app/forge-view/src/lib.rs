//! Forge: repositories, code, commits, refs and the Changes a reviewer lives in, on the view
//! `View` shape. The forge program answers everything this screen shows, in borsh, through one
//! method (`program.query`); conversation is chat's, through the method chat-view uses.
//
// Reads are a cache keyed by the query itself: `sync` asks what the current screen needs,
// issues what is missing, and drops what the reader has navigated away from. `render` writes
// only what the frame learns, the pane's width and the window's title last sent — what an event
// changes lands in `actions`.
//
// - `state`: what the view holds; `select`: what the screens read out of it.
// - `sync`: which reads the screen needs; `queries`: how one read is asked.
// - `navigate`, `actions`, `review`, `tree`: what an event changes.
// - `words`: every sentence both designs say; `markdown`: where a document's links go; `blob`:
//   the open file's lines, text and blocks, read once for either design (the SDK's `markdown`
//   crate parses and draws them); `labels`: the labels of the bare duck:// links a document
//   draws; `sources`: the texts the host colours a line per row;
//   `list`: a list as one Tab stop.
// - `ui`: the desktop's screens; `ui::phone`: the phone's (the Expo app's).
//
// What becomes a notice is forge's NOTIFIER's (`notifier.rs`): the host runs it once per
// network, open panes or none.
mod notifier;
mod policies;
pub use notifier::ForgeNotices;
view::export_notifier!(ForgeNotices);

mod api;
mod blob;
mod commit;
mod drafts;
mod editor;
mod labels;
mod list;
mod markdown;
mod queries;
mod resolve;
mod schemas;
mod select;
mod sources;
mod state;
mod sync;
mod tree;
mod words;

mod actions;
mod navigate;
mod review;
mod ui;

use view::prelude::*;

use identity::Identity;
pub(crate) use select::Stage;
pub use state::Forge;

impl View for Forge {
    const NAME: &'static str = "Forge";
    const ORDER: Option<u32> = Some(6);
    const DESCRIPTION: &'static str =
        "Repositories, code, commits and the changes waiting on your judgment.";
    const ICON: &'static str = "icons/hammer.svg";
    const TINT: Tint = Tint::Orange;
    const TAKES: &'static [&'static str] = &["ducktape-industries/forge/change"];
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Program,
        Capability::Op,
        Capability::Host,
        Capability::Link,
        Capability::Clipboard,
        // each card's picture (`blob.get`)
        Capability::Blob,
        Capability::Chain,
        Capability::Code,
        Capability::Store,
    ];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(640.);

    /// Every stream this view follows, on a first mount and after a
    /// snapshot. A refused item says so in the notice.
    fn attach(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        cx.follow::<HostSession>((), |forge, item, cx| match item {
            Ok(session) => forge.session_changed(session, cx),
            Err(refusal) => {
                forge.notice = format!("Couldn’t read the session: {}", design::sentence(&refusal));
                cx.notify();
            }
        })
        .detach();
        cx.follow::<HostRoute>((), |forge, route, cx| match route {
            Ok(route) => {
                forge.visits.routed();
                forge.open_route(&route, cx);
            }
            Err(refusal) => {
                forge.notice = format!("Couldn’t follow the link: {}", design::sentence(&refusal));
                cx.notify();
            }
        })
        .detach();
        view::Visits::follow(
            cx,
            |forge| &mut forge.visits,
            |forge, place, cx| forge.return_to(place, cx),
        );
        cx.follow::<view::methods::WatchItemAsks>((), |_, ask, cx| match ask {
            Ok(ask) => {
                let item = navigate::item_of(&ask.route);
                let answer = view::methods::ItemIs { ask: ask.ask, item };
                cx.host().notify::<view::methods::AnswerItem>(answer);
            }
            Err(refused) if refused.code == view::methods::refusal::UNKNOWN_REQUEST => {}
            Err(refused) => cx.log_refused("the host's item asks", &refused),
        })
        .detach();
        cx.follow::<Changes<forge::Forge>>((), |forge, change, cx| match change {
            Ok(change) => forge.reconcile(change.as_ref(), cx),
            Err(refusal) => cx.log_refused("forge's live heads", &refusal),
        })
        .detach();
        cx.follow::<Changes<::conversations::Conversations>>(
            (),
            |forge, change, cx| match change {
                Ok(change) => forge.chat_changed(change.as_ref(), cx),
                Err(refusal) => cx.log_refused("chat's live heads", &refusal),
            },
        )
        .detach();
        cx.follow::<Changes<Identity>>((), |forge, change, cx| match change {
            Ok(_) => forge.reread_names(cx),
            Err(refusal) => cx.log_refused("identity's live heads", &refusal),
        })
        .detach();
        cx.follow::<Changes<ownership::Ownership>>((), |forge, change, cx| match change {
            Ok(change) => forge.ownership_moved(change, cx),
            Err(refusal) => cx.log_refused("ownership's live heads", &refusal),
        })
        .detach();
        cx.follow::<HostVisible>((), |forge, shown, cx| match shown {
            Ok(true) => {
                forge.hidden = false;
                forge.refresh(cx)
            }
            Ok(false) => forge.hidden = true,
            Err(refusal) => cx.log_refused("visibility", &refusal),
        })
        .detach();
        if self.names.is_idle() {
            cx.load(self, queries::roster(cx.host()), |forge| &mut forge.names);
        }
        self.read_avatars(cx);
        self.sync(cx);
    }
}

impl Render for Forge {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let viewport = window.viewport_size();
        self.layout.width = viewport.width.into();
        self.layout.height = viewport.height.into();
        self.layout.rem = window.rem_size().into();
        self.settle_title(cx);
        self.settle_showing(cx);
        self.settle_policies(cx);
        self.settle_labels(cx);
        self.code_sources.sweep(cx);
        if self.touch != window.touch() {
            self.touch = window.touch();
            self.sync(cx);
        }
        let drawn = if self.touch {
            ui::phone::render(self, cx)
        } else {
            ui::render(self, cx).into_any_element()
        };
        if self.drew_other_links() {
            cx.notify();
        }
        drawn
    }
}

pub(crate) fn id(text: impl Into<String>) -> ElementId {
    ElementId::Name(text.into().into())
}

impl Forge {
    fn settle_title(&mut self, cx: &mut Context<Self>) {
        let title = match (&self.nav.repo, self.nav.change) {
            (None, _) => "Repositories".to_owned(),
            (Some(repo), None) => repo.clone(),
            (Some(repo), Some(n)) => match self.change() {
                Some((change, ..)) => format!("{repo} · #{n} {}", change.title),
                None => format!("{repo} · #{n}"),
            },
        };
        if self.title.as_deref() != Some(title.as_str()) {
            cx.host().notify::<HostTitle>(title.clone());
            self.title = Some(title);
        }
    }

    fn settle_showing(&mut self, cx: &mut Context<Self>) {
        let showing = self.shown_route();
        if self.nav.linked.is_none() {
            if !std::mem::take(&mut self.stepped) {
                self.visits.replaces();
            }
            let depth = self.nav.depth();
            self.visits.settle(depth, showing.clone().into_bytes(), cx);
        }
        if self.showing.as_ref() != Some(&showing) {
            cx.host().notify::<HostShowing>(showing.clone());
            self.showing = Some(showing);
        }
    }
}

export_view!(Forge);

#[cfg(test)]
mod tests;
