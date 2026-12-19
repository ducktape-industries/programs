//! Approval requests as their reader meets them. Opened alone: the requests that wait for the
//! reader and the answers the reader gave, each row opening its request. Opened or unfolded from
//! a request's link: that request's card, whose verbs' ops the reader's own app sends.
mod describe;
mod lists;
#[cfg(test)]
mod tests;
mod ui;
mod words;

use approvals::{LinkAction, LinkStatus, Preview};
use serde::{Deserialize, Serialize};
use view::design::{Ladder, Nav};
use view::methods::{Call, HostRoute, NamedSubmit, Submitted};
use view::prelude::*;

pub(crate) use describe::Said;
pub(crate) use lists::Lists;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Shown {
    pub(crate) n: u64,
    pub(crate) preview: Preview,
    pub(crate) status: Option<LinkStatus>,
    pub(crate) actions: Vec<LinkAction>,
    pub(crate) said: Said,
}

/// Which of the reader's lists the view shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Tab {
    /// The open requests the reader has not answered.
    #[default]
    Waiting,
    /// The answers the reader gave.
    History,
}

impl Tab {
    pub(crate) const ALL: [Tab; 2] = [Tab::Waiting, Tab::History];

    pub(crate) fn id(self) -> &'static str {
        match self {
            Tab::Waiting => "approval-tab-waiting",
            Tab::History => "approval-tab-history",
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Tab::Waiting => words::WAITING,
            Tab::History => words::HISTORY,
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
pub struct Requests {
    opened: Option<u64>,
    #[serde(skip)]
    visits: view::Visits,
    #[serde(default)]
    picked: bool,
    #[serde(default)]
    tab: Tab,
    #[serde(skip)]
    chain: Option<String>,
    #[serde(skip)]
    reader: Option<u64>,
    #[serde(skip)]
    request: Reread<Option<Shown>>,
    #[serde(skip)]
    acting: Option<(u64, usize, Task<()>)>,
    #[serde(skip)]
    stopped: Option<(u64, String)>,
    #[serde(skip)]
    lists: Option<Lists>,
    #[serde(skip)]
    copied: Option<u64>,
}

impl View for Requests {
    const NAME: &'static str = "Approval";
    const DESCRIPTION: &'static str =
        "The requests that wait for you, to approve or decline, and the answers you gave.";
    const ICON: &'static str = "icons/check-circle.svg";
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Host,
        Capability::Program,
        Capability::Op,
        Capability::Link,
    ];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(320.);

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        cx.follow::<HostRoute>((), |view, route, cx| match route {
            Ok(route) => {
                view.visits.routed();
                view.show(words::route_of(&route), false, cx)
            }
            Err(refused) => cx.log_refused("the route", &refused),
        })
        .detach();
        view::Visits::follow(
            cx,
            |view| &mut view.visits,
            |view, place, cx| view.return_to(&place, cx),
        );
        cx.follow::<HostSession>((), |view, session, cx| match session {
            Ok(session) => {
                view.chain = Some(session.chain_id);
                if view.reader != session.account {
                    view.reader = session.account;
                    view.reread(cx);
                    view.list(cx);
                }
                cx.notify();
            }
            Err(refused) => cx.log_refused("the session", &refused),
        })
        .detach();
        cx.follow::<Changes<approvals::Approvals>>((), |view, change, cx| match change {
            Ok(_) => view.changed(cx),
            Err(refused) => cx.log_refused("approvals' changes", &refused),
        })
        .detach();
        self.reread(cx);
        self.name_place(cx);
    }
}

export_view!(Requests);

const PICKED: &str = "/picked";

impl Requests {
    fn reread(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.request,
            |view, cx| read_request(cx.host(), view.opened, view.reader),
            Self::reread,
        );
    }

    pub(crate) fn changed(&mut self, cx: &mut Context<Self>) {
        self.reread(cx);
        if let Some(lists) = &mut self.lists {
            lists.reread(cx);
        }
    }

    pub(crate) fn pick(&mut self, n: u64, cx: &mut Context<Self>) {
        self.show(Some(n), true, cx);
    }

    pub(crate) fn back(&mut self, cx: &mut Context<Self>) {
        self.visits.replaces();
        self.show(None, false, cx);
    }

    fn step_back(&mut self, cx: &mut Context<Self>) {
        match self.visits.pops(1) {
            true => self.back(cx),
            false => self.visits.back(cx),
        }
    }

    fn return_to(&mut self, place: &[u8], cx: &mut Context<Self>) {
        self.visits.returned();
        let place = std::str::from_utf8(place).unwrap_or_default();
        let (request, picked) = match place.strip_suffix(PICKED) {
            Some(request) => (request, true),
            None => (place, false),
        };
        self.show(words::route_of(request), picked, cx);
    }

    fn name_place(&mut self, cx: &mut Context<Self>) {
        let place = match (self.opened, self.picked) {
            (None, _) => String::new(),
            (Some(n), false) => n.to_string(),
            (Some(n), true) => format!("{n}{PICKED}"),
        };
        let depth = usize::from(self.opened.is_some());
        self.visits.settle(depth, place.into_bytes(), cx);
    }

    pub(crate) fn pick_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        self.tab = tab;
        cx.notify();
    }

    fn show(&mut self, n: Option<u64>, picked: bool, cx: &mut Context<Self>) {
        self.picked = picked;
        if self.opened != n {
            self.opened = n;
            self.copied = None;
            *self.request = Loadable::Idle;
            self.reread(cx);
        }
        self.list(cx);
        self.name_place(cx);
        cx.notify();
    }

    fn list(&mut self, cx: &mut Context<Self>) {
        let linked = self.opened.is_some() && !self.picked;
        let reader = match linked {
            true => None,
            false => self.reader,
        };
        let listed = self.lists.as_ref().map(Lists::of);
        if listed != reader {
            self.lists = reader.map(|reader| Lists::read(reader, cx));
        }
    }

    pub(crate) fn shown(&self) -> Option<&Shown> {
        match &*self.request {
            Loadable::Ready(Some(shown)) | Loadable::Reloading(Some(shown), _) => Some(shown),
            _ => None,
        }
    }

    pub(crate) fn acting(&self) -> Option<usize> {
        let (n, at, _) = self.acting.as_ref()?;
        let shown = self.opened == Some(*n);
        shown.then_some(*at)
    }

    pub(crate) fn stopped(&self) -> Option<&str> {
        let (n, why) = self.stopped.as_ref()?;
        let shown = self.opened == Some(*n);
        shown.then_some(why.as_str())
    }

    pub(crate) fn link(&self) -> Option<String> {
        let chain = self.chain.as_deref()?;
        let n = self.shown()?.n;
        Some(words::link(chain, approvals::PROGRAM, n))
    }

    pub(crate) fn act(&mut self, at: usize, cx: &mut Context<Self>) {
        if self.acting.is_some() {
            return;
        }
        let Some(action) = self
            .shown()
            .and_then(|shown| shown.actions.get(at))
            .cloned()
        else {
            return;
        };
        let Some(n) = self.opened else {
            return;
        };
        self.stopped = None;
        let host = cx.host();
        let acting = cx.land(
            async move { Ok(sent(&host, &action).await) },
            move |view, stopped, cx| {
                let stopped = stopped.unwrap_or_else(|refused| Some(design::sentence(&refused)));
                view.acted(n, stopped, cx);
            },
        );
        self.acting = Some((n, at, acting));
        cx.notify();
    }

    fn acted(&mut self, n: u64, stopped: Option<String>, cx: &mut Context<Self>) {
        self.acting = None;
        self.stopped = stopped.map(|why| (n, why));
        self.changed(cx);
        cx.notify();
    }

    fn showing(&self, ladder: &Ladder, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        match &*self.request {
            Loadable::Idle | Loadable::Loading(_) => {
                design::waiting("approvals-reading", words::READING, theme).into_any_element()
            }
            Loadable::Failed(refusal) => {
                let retry =
                    cx.listener(|view: &mut Requests, _: &ClickEvent, _, cx| view.reread(cx));
                design::refused("approval", design::sentence(refusal), ladder, theme, retry)
                    .into_any_element()
            }
            Loadable::Ready(None) | Loadable::Reloading(None, _) => design::empty_state(
                "no-such-approval",
                "check-circle",
                words::GONE,
                words::GONE_HINT,
                ladder,
                theme,
            )
            .into_any_element(),
            Loadable::Ready(Some(_)) | Loadable::Reloading(Some(_), _) => {
                ui::card(self, ladder, theme, cx)
            }
        }
    }
}

async fn sent(host: &Host, action: &LinkAction) -> Option<String> {
    for send in &action.sends {
        let call = Call {
            target: send.program.clone(),
            body: send.op.clone(),
        };
        match host.ask::<NamedSubmit>(call).await {
            Ok(Submitted::Applied { .. }) => {}
            Ok(Submitted::Refused { refusal, .. }) => return Some(design::sentence(&refusal)),
            Ok(Submitted::InDoubt { .. }) => return Some(words::IN_DOUBT.to_owned()),
            Err(refused) => return Some(design::sentence(&refused)),
        }
    }
    None
}

async fn read_request(
    host: Host,
    opened: Option<u64>,
    reader: Option<u64>,
) -> Result<Option<Shown>, Error> {
    let Some(n) = opened else {
        return Ok(None);
    };
    let path = vec![n.to_string()];
    let Some(approval) = host.query(approvals::ask::Approval { n }).await? else {
        return Ok(None);
    };
    let preview = host.query(approvals::ask::LinkPreview {
        path: path.clone(),
        lines: 0,
    });
    let status = host.query(approvals::ask::LinkStatus { path: path.clone() });
    let actions = async {
        match reader {
            Some(reader) => {
                host.query(approvals::ask::LinkActions { path, reader })
                    .await
            }
            None => Ok(Vec::new()),
        }
    };
    let said = describe::target(&host, &approval.target);
    let (preview, status, actions, said) = futures::join!(preview, status, actions, said);
    let (status, actions) = (status?, actions?);
    Ok(preview?.map(|preview| Shown {
        n,
        preview,
        status,
        actions,
        said,
    }))
}

impl Render for Requests {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let ladder = &design::ladder(window.touch());
        let picked = self.opened.filter(|_| self.picked);
        let body = match (picked, self.opened) {
            (Some(n), _) => {
                let back =
                    cx.listener(|view: &mut Requests, _: &ClickEvent, _, cx| view.step_back(cx));
                let nav = Nav::back(1, back);
                let request = div()
                    .id("approval-picked")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p(design::space::BLOCK)
                    .child(self.showing(ladder, &theme, cx));
                let page = design::page("approval-page", words::request(n), nav, ladder, &theme);
                page.child(request).into_any_element()
            }
            (None, Some(_)) => self.showing(ladder, &theme, cx),
            (None, None) => lists::page(self, ladder, &theme, cx).into_any_element(),
        };
        let linked = self.opened.is_some() && picked.is_none();
        let pops = picked.is_some() && self.visits.pops(1);
        let back = cx.listener(|view: &mut Requests, _: &BackEvent, _, cx| view.back(cx));
        div()
            .id("approvals")
            .size_full()
            .flex()
            .flex_col()
            .when(!linked, |root| root.bg(theme.background))
            .text_color(theme.foreground)
            .text_size(design::text::BODY)
            .when(pops, |root| root.on_back(back))
            .child(body)
    }
}
