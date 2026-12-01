//! The current room's sanitized harness activity, kept by a standing question.
use crate::{Conversation, Pane};
use harness::{Activity, ActivityState, CallState, PageRequest, Place};
use view::design::Ladder;
use view::prelude::*;

#[derive(Clone, Debug)]
pub(crate) struct Work(pub(crate) harness::PageResponse<harness::PostedWork>);

impl std::ops::Deref for Work {
    type Target = harness::PageResponse<harness::PostedWork>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl PartialEq for Work {
    fn eq(&self, other: &Self) -> bool {
        same_page(&self.0, &other.0, |one, two| {
            let harness::PostedWork {
                activity,
                message,
                posting,
            } = one;
            *message == two.message
                && *posting == two.posting
                && same_activity(activity, &two.activity)
        })
    }
}

fn same_activity(one: &Activity, two: &Activity) -> bool {
    let Activity {
        conversation,
        agent,
        place,
        state,
        text,
        tools,
    } = one;
    *conversation == two.conversation
        && *agent == two.agent
        && *place == two.place
        && *state == two.state
        && *text == two.text
        && same_page(tools, &two.tools, PartialEq::eq)
}

pub(crate) fn same_page<T>(
    one: &harness::PageResponse<T>,
    two: &harness::PageResponse<T>,
    same: impl Fn(&T, &T) -> bool,
) -> bool {
    let harness::PageResponse {
        height: _,
        items,
        next,
    } = one;
    *next == two.next
        && items.len() == two.items.len()
        && items
            .iter()
            .zip(&two.items)
            .all(|(one, two)| same(one, two))
}

fn slot(chat: &mut Conversation, pane: Pane) -> &mut view::Live<Work> {
    match pane {
        Pane::Timeline => &mut crate::room::room_of(chat).activity,
        Pane::Thread(root) => &mut crate::room::thread_of(chat, root).activity,
    }
}

fn ready(chat: &Conversation, pane: Pane) -> Option<&view::Live<Work>> {
    match pane {
        Pane::Timeline => Some(&chat.room.as_ref()?.activity),
        Pane::Thread(root) => Some(&chat.thread(root)?.activity),
    }
}

impl Conversation {
    fn activity_rows(&self) -> u64 {
        let line = self.layout.pixels(
            design::POINTER
                .body
                .line
                .unwrap_or(design::POINTER.body.size),
        );
        (self.layout.viewport.1 / line).ceil().max(1.) as u64
    }

    fn activity_ask(&self, pane: Pane) -> Option<harness::ask::PostedWork> {
        let room = self.room.as_ref()?;
        let (thread, limit) = match pane {
            Pane::Timeline => (None, room.activity_limit),
            Pane::Thread(root) => (Some(root), room.threads.get(&root)?.activity_limit),
        };
        Some(harness::ask::PostedWork {
            channel: room.id.clone(),
            thread,
            page: PageRequest::first(limit.unwrap_or_else(|| self.activity_rows())),
        })
    }

    pub(crate) fn stand_activity(&mut self, cx: &mut Context<Self>) {
        for pane in self.panes() {
            let Some(question) = self.activity_ask(pane) else {
                continue;
            };
            cx.live(
                self,
                move |chat| slot(chat, pane),
                question,
                |page| Some(Work(page)),
                move |chat, cx| chat.read_activity_pane(pane, cx),
            );
        }
    }

    pub(crate) fn read_activity(&mut self, cx: &mut Context<Self>) {
        for pane in self.panes() {
            self.read_activity_pane(pane, cx);
        }
    }

    fn read_activity_pane(&mut self, pane: Pane, cx: &mut Context<Self>) {
        let Some(question) = self.activity_ask(pane) else {
            return;
        };
        cx.reread(
            self,
            move |chat| &mut *slot(chat, pane),
            move |_, cx| {
                let read = cx.host().query(question);
                async move { read.await.map(Work) }
            },
            move |chat, cx| chat.read_activity_pane(pane, cx),
        );
    }
}

fn in_pane(pane: Pane, activity: &Activity) -> bool {
    match (&activity.place, pane) {
        (Place::Channel { .. }, Pane::Timeline) => true,
        (Place::Thread { root, .. }, Pane::Thread(open)) => *root == open,
        _ => false,
    }
}

fn running(tool: &harness::ActivityTool) -> bool {
    matches!(
        tool.state,
        CallState::Showing | CallState::Relaying | CallState::Writing
    )
}

fn current(activity: &Activity) -> &str {
    activity
        .tools
        .items
        .iter()
        .find(|tool| running(tool))
        .map_or("thinking…", |tool| tool.name.as_str())
}

pub(crate) fn under(
    chat: &Conversation,
    pane: Pane,
    message: &crate::message::ChatMessage,
) -> Option<String> {
    let posted = ready(chat, pane)?.ready()?.items.iter().find(|posted| {
        let owned = message.from == chat::Principal::Account(posted.activity.agent);
        let attached = posted.message.as_deref() == Some(message.id.as_str());
        owned
            && attached
            && !message.deleted
            && in_pane(pane, &posted.activity)
            && working(&posted.activity)
    })?;
    Some(format!("Still working · {}", current(&posted.activity)))
}

pub(crate) fn draw_under(
    chat: &Conversation,
    pane: Pane,
    message: &crate::message::ChatMessage,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<view::Stateful<view::Div>> {
    under(chat, pane, message).map(|label| {
        div()
            .id(format!("chat-message-{}-working", message.id))
            .role(Role::Status)
            .aria_live(view::accesskit::Live::Polite)
            .text_type(ladder.caption)
            .text_color(theme.muted)
            .child(label)
    })
}

fn working(activity: &Activity) -> bool {
    matches!(
        activity.state,
        ActivityState::Preparing | ActivityState::Answering
    ) || activity.state == ActivityState::Tools && activity.tools.items.iter().any(running)
}

fn at_foot(chat: &Conversation, pane: Pane, posted: &harness::PostedWork) -> bool {
    let active = in_pane(pane, &posted.activity) && working(&posted.activity);
    let attached = posted.message.as_ref().is_some_and(|id| {
        chat.messages(pane).iter().any(|message| {
            message.id == *id
                && message.from == chat::Principal::Account(posted.activity.agent)
                && !message.deleted
        })
    });
    active && (!attached || !posted.activity.text.is_empty())
}

pub(crate) fn visible(chat: &Conversation, pane: Pane) -> bool {
    let Some(activity) = ready(chat, pane) else {
        return false;
    };
    let failed = activity.failed().is_some();
    failed
        || activity.ready().is_some_and(|page| {
            page.next.is_some()
                || page
                    .items
                    .iter()
                    .any(|activity| at_foot(chat, pane, activity))
        })
}

pub(crate) fn draw(
    chat: &Conversation,
    pane: Pane,
    theme: &Theme,
    ladder: &Ladder,
    cx: &mut Context<Conversation>,
    frame: impl Fn(view::Stateful<view::Div>) -> view::Stateful<view::Div>,
    face: impl Fn(&Conversation, &chat::Principal, &mut Context<Conversation>) -> AnyElement,
) -> AnyElement {
    let Some(activity) = ready(chat, pane) else {
        return div().into_any_element();
    };
    let activities = activity.ready();
    let foot: Vec<&harness::PostedWork> = activities
        .into_iter()
        .flat_map(|page| &page.items)
        .filter(|activity| at_foot(chat, pane, activity))
        .collect();
    let quiet: Vec<_> = foot
        .iter()
        .copied()
        .filter(|posted| posted.activity.text.is_empty())
        .collect();
    let gathered =
        (quiet.len() > 1).then(|| gather(chat, &quiet, theme, ladder, cx, &frame, &face));
    let rows: Vec<_> = foot
        .into_iter()
        .filter(|posted| gathered.is_none() || !posted.activity.text.is_empty())
        .map(|posted| {
            let activity = &posted.activity;
            let author = chat::Principal::Account(activity.agent);
            let name = crate::ui::answering::name(chat, &author);
            let doing = current(activity);
            let label = format!("{name}: {doing}");
            let key = format!("chat-activity-{}", activity.conversation);
            let body = match activity.text.is_empty() {
                true => Vec::new(),
                false => crate::ui::message::drawn(
                    chat,
                    &key,
                    &conversations::parse_message(&activity.text),
                    Some(&author),
                    cx,
                    theme,
                ),
            };
            let face = face(chat, &author, cx);
            let column = div()
                .id(format!("{key}-content"))
                .flex_1()
                .min_w(px(0.))
                .flex()
                .flex_col()
                .gap(design::space::XXS)
                .text_type(ladder.caption)
                .text_color(theme.muted)
                .child(
                    div()
                        .id(format!("{key}-name"))
                        .text_type(ladder.body)
                        .text_color(theme.foreground)
                        .child(name),
                )
                .child(
                    div()
                        .id(format!("{key}-current"))
                        .truncate()
                        .child(doing.to_owned()),
                )
                .children((!body.is_empty()).then(|| {
                    div()
                        .id(format!("{key}-answer"))
                        .text_type(ladder.body)
                        .text_color(theme.foreground)
                        .children(body)
                }));
            frame(
                div()
                    .id(key)
                    .role(Role::Status)
                    .aria_live(view::accesskit::Live::Polite)
                    .aria_label(format!("{label}, conversation {}", activity.conversation))
                    .w_full()
                    .flex()
                    .gap(design::space::MD),
            )
            .child(face)
            .child(column)
        })
        .collect();
    let more = activities.is_some_and(|page| page.next.is_some());
    let rows_per_page = chat.activity_rows();
    let expand = cx.listener(move |chat, _: &ClickEvent, _, cx| {
        let Some(room) = &mut chat.room else { return };
        if more {
            let limit = match pane {
                Pane::Timeline => Some(&mut room.activity_limit),
                Pane::Thread(root) => room.threads.get_mut(&root).map(|t| &mut t.activity_limit),
            };
            if let Some(limit) = limit {
                *limit = Some(limit.unwrap_or(rows_per_page).saturating_add(rows_per_page));
            }
        }
        chat.stand_activity(cx);
        chat.read_activity(cx);
    });
    div()
        .id(format!("chat-agent-activity-{pane:?}"))
        .w_full()
        .flex()
        .flex_col()
        .gap(design::space::MD)
        .when(!rows.is_empty() || gathered.is_some(), |list| {
            list.pt(design::space::MD).pb(design::space::HAIR)
        })
        .children(rows)
        .children(gathered)
        .when(more, |row| {
            row.child(crate::ui::button(
                format!("activity-more-{pane:?}"),
                "Show more activity",
                ladder,
                theme,
                expand,
            ))
        })
        .into_any_element()
}

fn gather(
    chat: &Conversation,
    quiet: &[&harness::PostedWork],
    theme: &Theme,
    ladder: &Ladder,
    cx: &mut Context<Conversation>,
    frame: &impl Fn(view::Stateful<view::Div>) -> view::Stateful<view::Div>,
    face: &impl Fn(&Conversation, &chat::Principal, &mut Context<Conversation>) -> AnyElement,
) -> view::Stateful<view::Div> {
    let doing: Vec<String> = quiet
        .iter()
        .map(|posted| {
            let author = chat::Principal::Account(posted.activity.agent);
            let name = crate::ui::answering::name(chat, &author);
            format!("{name} · {}", current(&posted.activity))
        })
        .collect();
    let mut agents: Vec<u64> = Vec::new();
    for posted in quiet {
        if !agents.contains(&posted.activity.agent) {
            agents.push(posted.activity.agent);
        }
    }
    let faces: Vec<_> = agents
        .into_iter()
        .enumerate()
        .map(|(at, agent)| {
            div()
                .flex_none()
                .when(at > 0, |held| held.ml(-design::space::SM))
                .child(face(chat, &chat::Principal::Account(agent), cx))
        })
        .collect();
    let described = doing.join(", ");
    let tip = *theme;
    frame(
        div()
            .id("chat-activity-gathered")
            .role(Role::Status)
            .aria_live(view::accesskit::Live::Polite)
            .aria_label("Thinking…")
            .aria_description(described)
            .w_full()
            .flex()
            .items_center()
            .gap(design::space::MD),
    )
    .child(
        div()
            .id("chat-activity-gathered-faces")
            .flex()
            .flex_none()
            .children(faces),
    )
    .child(
        div()
            .text_type(ladder.caption)
            .text_color(theme.muted)
            .child("Thinking…"),
    )
    .tooltip(move |_, cx| {
        cx.new(|_| Gathered {
            doing: doing.clone(),
            theme: tip,
        })
        .into()
    })
}

struct Gathered {
    doing: Vec<String>,
    theme: Theme,
}

impl Render for Gathered {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("chat-activity-gathered-tip")
            .flex()
            .flex_col()
            .px(design::space::SM)
            .py(design::space::XXS)
            .border_1()
            .border_color(self.theme.border_strong)
            .bg(self.theme.background)
            .text_color(self.theme.foreground)
            .text_size(design::text::CAPTION)
            .children(self.doing.clone())
    }
}
