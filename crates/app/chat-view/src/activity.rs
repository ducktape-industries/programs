//! The current room's sanitized harness activity, kept by a standing question.
use crate::{Chat, Pane};
use harness::{Activity, ActivityState, CallState, PageRequest, Place};
use view::design::Ladder;
use view::prelude::*;

fn slot(chat: &mut Chat, pane: Pane) -> &mut view::Live<harness::PageResponse<Activity>> {
    let room = crate::room::room_of(chat);
    match pane {
        Pane::Timeline => &mut room.activity,
        Pane::Thread => &mut room.thread_activity,
    }
}

fn ready(chat: &Chat, pane: Pane) -> Option<&view::Live<harness::PageResponse<Activity>>> {
    let room = chat.room.as_ref()?;
    Some(match pane {
        Pane::Timeline => &room.activity,
        Pane::Thread => &room.thread_activity,
    })
}

impl Chat {
    fn activity_rows(&self) -> u64 {
        let line: f32 = design::POINTER
            .body
            .line
            .unwrap_or(design::POINTER.body.size)
            .into();
        (self.layout.viewport.1 / line).ceil().max(1.) as u64
    }

    fn activity_ask(&self, pane: Pane) -> Option<harness::ask::CurrentWork> {
        let room = self.room.as_ref()?;
        let (thread, limit) = match pane {
            Pane::Timeline => (None, room.activity_limit),
            Pane::Thread => (Some(room.thread.as_ref()?.root), room.thread_activity_limit),
        };
        Some(harness::ask::CurrentWork {
            channel: room.id.clone(),
            thread,
            page: PageRequest::first(limit.unwrap_or_else(|| self.activity_rows())),
        })
    }

    pub(crate) fn stand_activity(&mut self, cx: &mut Context<Self>) {
        for pane in [Pane::Timeline, Pane::Thread] {
            let Some(question) = self.activity_ask(pane) else {
                continue;
            };
            cx.live(
                self,
                move |chat| slot(chat, pane),
                question,
                Some,
                move |chat, cx| chat.read_activity_pane(pane, cx),
            );
        }
    }

    pub(crate) fn read_activity(&mut self, cx: &mut Context<Self>) {
        for pane in [Pane::Timeline, Pane::Thread] {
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
            move |_, cx| cx.host().query(question),
            move |chat, cx| chat.read_activity_pane(pane, cx),
        );
    }
}

fn in_pane(chat: &Chat, pane: Pane, activity: &Activity) -> bool {
    match (&activity.place, pane) {
        (Place::Channel { .. }, Pane::Timeline) => true,
        (Place::Thread { root, .. }, Pane::Thread) => chat
            .room
            .as_ref()
            .and_then(|room| room.thread.as_ref())
            .is_some_and(|thread| thread.root == *root),
        _ => false,
    }
}

fn running(tool: &harness::ActivityTool) -> bool {
    matches!(
        tool.state,
        CallState::Showing | CallState::Relaying | CallState::Writing
    )
}

fn working(activity: &Activity) -> bool {
    matches!(
        activity.state,
        ActivityState::Preparing | ActivityState::Answering
    ) || activity.state == ActivityState::Tools && activity.tools.items.iter().any(running)
}

pub(crate) fn visible(chat: &Chat, pane: Pane) -> bool {
    let Some(activity) = ready(chat, pane) else {
        return false;
    };
    let failed = activity.failed().is_some();
    failed
        || activity.ready().is_some_and(|page| {
            page.items
                .iter()
                .any(|activity| in_pane(chat, pane, activity) && working(activity))
        })
}

pub(crate) fn draw(
    chat: &Chat,
    pane: Pane,
    theme: &Theme,
    ladder: &Ladder,
    cx: &mut Context<Chat>,
    frame: impl Fn(view::Stateful<view::Div>) -> view::Stateful<view::Div>,
    face: impl Fn(&Chat, &chat::Principal, &mut Context<Chat>) -> AnyElement,
) -> AnyElement {
    let Some(activity) = ready(chat, pane) else {
        return div().into_any_element();
    };
    if let Some(error) = activity.failed() {
        return div()
            .id(format!("activity-unavailable-{pane:?}"))
            .role(Role::Status)
            .aria_live(view::accesskit::Live::Polite)
            .child(format!("Activity unavailable: {error}"))
            .into_any_element();
    }
    let activities = activity.ready();
    let rows: Vec<_> = activities
        .into_iter()
        .flat_map(|page| &page.items)
        .filter(|activity| in_pane(chat, pane, activity) && working(activity))
        .map(|activity| {
            let author = chat::Principal::Account(activity.agent);
            let name = crate::ui::answering::name(chat, &author);
            let doing = activity
                .tools
                .items
                .iter()
                .find(|tool| running(tool))
                .map_or("thinking…", |tool| tool.name.as_str());
            let label = format!("{name}: {doing}");
            let key = format!("chat-activity-{}", activity.conversation);
            let body = match activity.text.is_empty() {
                true => Vec::new(),
                false => crate::ui::message::drawn(
                    chat,
                    &key,
                    &chat::parse_message(&activity.text),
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
    let more = !rows.is_empty() && activities.is_some_and(|page| page.next.is_some());
    let rows_per_page = chat.activity_rows();
    let expand = cx.listener(move |chat, _: &ClickEvent, _, cx| {
        let Some(room) = &mut chat.room else { return };
        if more {
            let limit = match pane {
                Pane::Timeline => &mut room.activity_limit,
                Pane::Thread => &mut room.thread_activity_limit,
            };
            *limit = Some(limit.unwrap_or(rows_per_page).saturating_add(rows_per_page));
        }
        chat.stand_activity(cx);
        chat.read_activity(cx);
    });
    div()
        .id(format!("chat-agent-activity-{pane:?}"))
        .flex()
        .flex_col()
        .gap(design::space::MD)
        .when(!rows.is_empty(), |list| {
            list.pt(design::space::MD).pb(design::space::HAIR)
        })
        .children(rows)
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
