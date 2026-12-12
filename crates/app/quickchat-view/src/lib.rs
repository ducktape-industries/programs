//! Quickchat: one quickchat, its header (its title, which its opener renames in place, and its
//! agent) over its conversation drawn by conversations-view; and the notifier that lists the
//! reader's quickchats newest first and tells their titles to the sidebar.
mod lists;
#[cfg(test)]
mod tests;
mod words;

use serde::{Deserialize, Serialize};
use view::methods::{HostRoute, HostShowing, HostTitle};
use view::prelude::*;
use view::{Div, FontWeight};

pub use lists::QuickchatLists;
view::export_notifier!(QuickchatLists);

/// The quickchat as the header shows it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Shown {
    pub(crate) id: u64,
    pub(crate) agent: u64,
    pub(crate) named: Option<String>,
}

impl Shown {
    fn title(&self) -> &str {
        self.named.as_deref().unwrap_or(quickchat::UNTITLED)
    }
}

#[derive(Default, Serialize, Deserialize)]
pub struct Quickchats {
    opened: Option<u64>,
    quickchat: Reread<Option<Shown>>,
    renaming: bool,
    name: TextField,
    failed: Option<String>,
    #[serde(skip)]
    submitting: Option<Task<()>>,
    #[serde(skip)]
    chain: Option<String>,
    #[serde(skip)]
    agent_name: Option<(u64, Option<String>)>,
    #[serde(skip)]
    naming: Option<Task<()>>,
    #[serde(skip)]
    title: Option<String>,
    #[serde(skip)]
    showing: Option<String>,
    #[serde(skip)]
    shows: Option<view::methods::Shown>,
}

impl View for Quickchats {
    const NAME: &'static str = "Quickchat";
    const DESCRIPTION: &'static str =
        "A light conversation with an agent, opened at once and named by the agent.";
    const ICON: &'static str = "icons/message-circle.svg";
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
                cx.notify();
            }
            Err(refused) => cx.log_refused("the session", &refused),
        })
        .detach();
        cx.follow::<Changes<quickchat::Quickchat>>((), |view, change, cx| match change {
            Ok(_) => view.reread(cx),
            Err(refused) => cx.log_refused("quickchat's changes", &refused),
        })
        .detach();
        self.reread(cx);
    }
}

export_view!(Quickchats);

impl Quickchats {
    fn reread(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.quickchat,
            |view, cx| read_quickchat(cx.host(), view.opened),
            Self::reread,
        );
    }

    fn open(&mut self, quickchat: Option<u64>, cx: &mut Context<Self>) {
        if self.opened != quickchat {
            self.opened = quickchat;
            self.renaming = false;
            self.failed = None;
            *self.quickchat = Loadable::Idle;
            self.reread(cx);
        }
        cx.notify();
    }

    fn shown(&self) -> Option<&Shown> {
        match &*self.quickchat {
            Loadable::Ready(Some(shown)) | Loadable::Reloading(Some(shown), _) => Some(shown),
            _ => None,
        }
    }

    fn start_renaming(&mut self, cx: &mut Context<Self>) {
        let Some(shown) = self.shown() else {
            return;
        };
        let named = shown.named.clone().unwrap_or_default();
        self.name.reset(&named);
        self.renaming = true;
        self.failed = None;
        cx.notify();
    }

    fn stop_renaming(&mut self, cx: &mut Context<Self>) {
        self.renaming = false;
        self.failed = None;
        cx.notify();
    }

    fn rename(&mut self, cx: &mut Context<Self>) {
        let title = self.name.text().trim().to_owned();
        let Some(quickchat) = self.opened else {
            return;
        };
        let nothing_to_send = title.is_empty() | self.submitting.is_some();
        if nothing_to_send {
            return;
        }
        let named = self.shown().and_then(|shown| shown.named.as_deref());
        let unchanged = named == Some(title.as_str());
        if unchanged {
            return self.stop_renaming(cx);
        }
        let op = quickchat::Op::Retitle { quickchat, title };
        let submit = cx.host().ask::<Submit<quickchat::Quickchat>>(op);
        self.submitting = Some(cx.land(submit, |view, answer, cx| {
            view.submitting = None;
            match design::failure(&answer) {
                None => {
                    view.renaming = false;
                    view.reread(cx);
                }
                Some(said) => view.failed = Some(said),
            }
            cx.notify();
        }));
        cx.notify();
    }

    fn talk_link(&self) -> Option<String> {
        let chain = self.chain.as_ref()?;
        let at = conversations::Address {
            resource: quickchat::resource(quickchat::PROGRAM, self.opened?),
            anchor: Vec::new(),
        };
        let path = conversations::link::path(&at, None);
        let path: Vec<&str> = path.iter().map(String::as_str).collect();
        ducklink::mint(chain, conversations::PROGRAM, &path)
    }

    fn settle(&mut self, cx: &mut Context<Self>) {
        let title = match (self.opened, self.shown()) {
            (Some(_), Some(shown)) => shown.title().to_owned(),
            (_, _) => Self::NAME.to_owned(),
        };
        if self.title.as_deref() != Some(title.as_str()) {
            cx.host().notify::<HostTitle>(title.clone());
            self.title = Some(title);
        }
        let shows = (self.opened)
            .map(|id| quickchat::resource(quickchat::PROGRAM, id))
            .map(|quickchat| view::methods::Shown {
                kind: quickchat.kind,
                id: quickchat.id,
            })
            .unwrap_or_default();
        if self.shows.as_ref() != Some(&shows) {
            cx.host().notify::<view::methods::HostShows>(shows.clone());
            self.shows = Some(shows);
        }
        let showing = self.opened.map(|id| id.to_string()).unwrap_or_default();
        if self.showing.as_ref() != Some(&showing) {
            cx.host().notify::<HostShowing>(showing.clone());
            self.showing = Some(showing);
        }
    }

    fn agent(&mut self, agent: u64, cx: &mut Context<Self>) -> String {
        let named = self
            .agent_name
            .as_ref()
            .filter(|(account, _)| *account == agent);
        if let Some((_, name)) = named {
            return words::agent(agent, name.as_deref());
        }
        let asking_already = self.naming.is_some();
        if !asking_already {
            let read = cx.host().query(identity::ask::Profile { number: agent });
            self.naming = Some(cx.land(read, move |view, profile, cx| {
                view.naming = None;
                let name = profile.ok().flatten().map(|profile| profile.name);
                view.agent_name = Some((agent, name));
                cx.notify();
            }));
        }
        words::agent(agent, None)
    }
}

async fn read_quickchat(host: Host, opened: Option<u64>) -> Result<Option<Shown>, Error> {
    let Some(quickchat) = opened else {
        return Ok(None);
    };
    let row = host.query(quickchat::ask::Quickchat { quickchat }).await?;
    Ok(row.map(|row| Shown {
        id: row.id,
        agent: row.agent,
        named: row.title.map(|title| title.text),
    }))
}

impl Render for Quickchats {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let ladder = &design::ladder(window.touch());
        self.settle(cx);
        let body = match (self.opened, &*self.quickchat) {
            (None, _) => design::empty_state(
                "no-quickchat",
                "message-circle",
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
                    cx.listener(|view: &mut Quickchats, _: &ClickEvent, _, cx| view.reread(cx));
                design::refused(
                    "quickchat",
                    design::sentence(refusal),
                    ladder,
                    &theme,
                    retry,
                )
                .into_any_element()
            }
            (Some(_), Loadable::Ready(None) | Loadable::Reloading(None, _)) => design::empty_state(
                "no-such-quickchat",
                "message-circle",
                words::GONE,
                words::GONE_HINT,
                ladder,
                &theme,
            )
            .into_any_element(),
            (Some(_), Loadable::Ready(Some(shown)) | Loadable::Reloading(Some(shown), _)) => {
                let shown = shown.clone();
                self.quickchat_pane(shown, ladder, &theme, cx)
                    .into_any_element()
            }
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.background)
            .text_color(theme.foreground)
            .text_size(design::text::BODY)
            .child(body)
    }
}

impl Quickchats {
    fn quickchat_pane(
        &mut self,
        shown: Shown,
        ladder: &design::Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Div {
        let agent = self.agent(shown.agent, cx);
        let title = match self.renaming {
            true => {
                let submitting = self.submitting.is_some();
                let input = Input::new("quickchat-name", &self.name, words::RENAME)
                    .flex_1()
                    .h(design::size::CONTROL)
                    .px(design::space::SM)
                    .border_1()
                    .border_color(theme.border_strong)
                    .disabled(submitting)
                    .on_submit(cx.listener(|view: &mut Quickchats, _: &(), _, cx| view.rename(cx)));
                let cancel = cx.listener(|view: &mut Quickchats, _: &ClickEvent, _, cx| {
                    view.stop_renaming(cx)
                });
                div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .gap(design::space::XS)
                    .child(input)
                    .child(design::icon_button(
                        "quickchat-rename-cancel",
                        design::icon("x", ladder.icon_row),
                        words::CANCEL,
                        ladder,
                        theme,
                        cancel,
                    ))
                    .into_any_element()
            }
            false => {
                let start = cx.listener(|view: &mut Quickchats, _: &ClickEvent, _, cx| {
                    view.start_renaming(cx)
                });
                div()
                    .id("quickchat-title")
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::MEDIUM)
                    .role(Role::Button)
                    .aria_label(words::RENAME)
                    .focusable()
                    .cursor_pointer()
                    .on_click(start)
                    .child(shown.title().to_owned())
                    .into_any_element()
            }
        };
        let head = div()
            .flex_none()
            .px(design::space::MD)
            .py(design::space::SM)
            .flex()
            .items_center()
            .gap(design::space::SM)
            .border_b_1()
            .border_color(theme.border)
            .child(title)
            .child(
                div()
                    .id("quickchat-agent")
                    .flex_none()
                    .text_size(design::text::SECONDARY)
                    .text_color(theme.muted)
                    .child(agent),
            );
        let failed = self.failed.clone().map(|why| {
            div()
                .id("quickchat-refused")
                .px(design::space::MD)
                .py(design::space::XS)
                .text_size(design::text::SECONDARY)
                .text_color(theme.danger)
                .role(Role::Alert)
                .aria_live(view::accesskit::Live::Assertive)
                .child(why)
        });
        let frame = self.talk_link().map(|link| {
            view::embed("quickchat-talk", link)
                .given(conversations::frame::encode(
                    &conversations::frame::Given::default(),
                ))
                .flex_1()
                .min_h_0()
                .w_full()
        });
        div()
            .size_full()
            .min_h(px(0.))
            .flex()
            .flex_col()
            .child(head)
            .children(failed)
            .children(frame)
    }
}
