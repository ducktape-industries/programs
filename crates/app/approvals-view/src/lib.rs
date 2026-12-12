//! An approval request as its link shows it, opened or unfolded wherever the link is: its why,
//! who asked and how it stands, the op it suggests in that op's program's words, and the verbs
//! approvals offers the reader, each of whose ops the reader's own app sends.
mod describe;
#[cfg(test)]
mod tests;
mod ui;
mod words;

use approvals::{LinkAction, LinkStatus, Preview};
use serde::{Deserialize, Serialize};
use view::methods::{Call, HostRoute, NamedSubmit, Submitted};
use view::prelude::*;

pub(crate) use describe::Said;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Shown {
    pub(crate) n: u64,
    pub(crate) preview: Preview,
    pub(crate) status: Option<LinkStatus>,
    pub(crate) actions: Vec<LinkAction>,
    pub(crate) said: Said,
}

#[derive(Default, Serialize, Deserialize)]
pub struct Requests {
    opened: Option<u64>,
    #[serde(skip)]
    chain: Option<String>,
    #[serde(skip)]
    reader: Option<u64>,
    #[serde(skip)]
    request: Reread<Option<Shown>>,
    #[serde(skip)]
    acting: Option<(usize, Task<()>)>,
    #[serde(skip)]
    stopped: Option<String>,
}

impl View for Requests {
    const NAME: &'static str = "Approval";
    const DESCRIPTION: &'static str =
        "An op someone suggests you run: what it does, why, and Approve or Decline.";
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
            Ok(route) => view.open(words::route_of(&route), cx),
            Err(refused) => cx.log_refused("the route", &refused),
        })
        .detach();
        cx.follow::<HostSession>((), |view, session, cx| match session {
            Ok(session) => {
                view.chain = Some(session.chain_id);
                if view.reader != session.account {
                    view.reader = session.account;
                    view.reread(cx);
                }
                cx.notify();
            }
            Err(refused) => cx.log_refused("the session", &refused),
        })
        .detach();
        cx.follow::<Changes<approvals::Approvals>>((), |view, change, cx| match change {
            Ok(_) => view.reread(cx),
            Err(refused) => cx.log_refused("approvals' changes", &refused),
        })
        .detach();
        self.reread(cx);
    }
}

export_view!(Requests);

impl Requests {
    fn reread(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.request,
            |view, cx| read_request(cx.host(), view.opened, view.reader),
            Self::reread,
        );
    }

    fn open(&mut self, n: Option<u64>, cx: &mut Context<Self>) {
        if self.opened != n {
            self.opened = n;
            self.stopped = None;
            if let Some((_, acting)) = self.acting.take() {
                acting.detach();
            }
            *self.request = Loadable::Idle;
            self.reread(cx);
        }
        cx.notify();
    }

    pub(crate) fn shown(&self) -> Option<&Shown> {
        match &*self.request {
            Loadable::Ready(Some(shown)) | Loadable::Reloading(Some(shown), _) => Some(shown),
            _ => None,
        }
    }

    pub(crate) fn acting(&self) -> Option<usize> {
        self.acting.as_ref().map(|(at, _)| *at)
    }

    pub(crate) fn stopped(&self) -> Option<&str> {
        self.stopped.as_deref()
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
        self.stopped = None;
        let host = cx.host();
        let acting = cx.land(
            async move { Ok(sent(&host, &action).await) },
            |view, stopped, cx| {
                view.acting = None;
                view.stopped = stopped.unwrap_or_else(|refused| Some(design::sentence(&refused)));
                view.reread(cx);
                cx.notify();
            },
        );
        self.acting = Some((at, acting));
        cx.notify();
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
        let body = match (self.opened, &*self.request) {
            (None, _) => design::empty_state(
                "no-approval",
                "check-circle",
                words::NONE_OPEN,
                words::NONE_OPEN_HINT,
                ladder,
                &theme,
            )
            .into_any_element(),
            (Some(_), Loadable::Idle | Loadable::Loading(_)) => {
                design::quiet(words::READING, &theme).into_any_element()
            }
            (Some(_), Loadable::Failed(refusal)) => {
                let retry =
                    cx.listener(|view: &mut Requests, _: &ClickEvent, _, cx| view.reread(cx));
                design::refused("approval", design::sentence(refusal), ladder, &theme, retry)
                    .into_any_element()
            }
            (Some(_), Loadable::Ready(None) | Loadable::Reloading(None, _)) => design::empty_state(
                "no-such-approval",
                "check-circle",
                words::GONE,
                words::GONE_HINT,
                ladder,
                &theme,
            )
            .into_any_element(),
            (Some(_), Loadable::Ready(Some(_)) | Loadable::Reloading(Some(_), _)) => {
                ui::card(self, ladder, &theme, cx)
            }
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .text_color(theme.foreground)
            .text_size(design::text::BODY)
            .child(body)
    }
}
