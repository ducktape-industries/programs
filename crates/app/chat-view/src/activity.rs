//! The current room's sanitized harness activity, kept by a standing question.
use crate::{Chat, Pane};
use harness::{Activity, ActivityState, CallState, PageRequest, Place};
use view::design::Ladder;
use view::prelude::*;

fn asked(channel: String, limit: Option<u64>, tool_limit: Option<u64>) -> harness::ask::Activity {
    harness::ask::Activity {
        channel,
        page: PageRequest { after: None, limit },
        tool_limit,
    }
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

    pub(crate) fn stand_activity(&mut self, cx: &mut Context<Self>) {
        let Some(room) = &self.room else { return };
        let question = asked(
            room.id.clone(),
            Some(room.activity_limit.unwrap_or_else(|| self.activity_rows())),
            Some(
                room.activity_tool_limit
                    .unwrap_or_else(|| self.activity_rows()),
            ),
        );
        cx.live(
            self,
            |chat| &mut crate::room::room_of(chat).activity,
            question,
            Some,
            Self::read_activity,
        );
    }

    pub(crate) fn read_activity(&mut self, cx: &mut Context<Self>) {
        let Some(room) = &self.room else { return };
        let question = asked(
            room.id.clone(),
            Some(room.activity_limit.unwrap_or_else(|| self.activity_rows())),
            Some(
                room.activity_tool_limit
                    .unwrap_or_else(|| self.activity_rows()),
            ),
        );
        cx.reread(
            self,
            |chat| &mut *crate::room::room_of(chat).activity,
            move |_, cx| cx.host().query(question),
            Self::read_activity,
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

pub(crate) fn visible(chat: &Chat, pane: Pane) -> bool {
    let Some(room) = &chat.room else { return false };
    let failed = room.activity.failed().is_some();
    failed
        || room.activity.ready().is_some_and(|page| {
            page.items
                .iter()
                .any(|activity| in_pane(chat, pane, activity))
                || page.next.is_some()
        })
}

fn status(state: &ActivityState) -> &'static str {
    match state {
        ActivityState::Preparing => "Preparing…",
        ActivityState::Answering => "Answering…",
        ActivityState::Tools => "Using tools",
        ActivityState::Waiting => "Waiting",
        ActivityState::Retrying => "Retrying",
        ActivityState::Stopped => "Stopped",
    }
}

pub(crate) fn draw(
    chat: &Chat,
    pane: Pane,
    theme: &Theme,
    ladder: &Ladder,
    cx: &mut Context<Chat>,
) -> AnyElement {
    let Some(room) = &chat.room else {
        return div().into_any_element();
    };
    if let Some(error) = room.activity.failed() {
        return div()
            .id(format!("activity-unavailable-{pane:?}"))
            .role(Role::Status)
            .aria_live(view::accesskit::Live::Polite)
            .child(format!("Activity unavailable: {error}"))
            .into_any_element();
    }
    let activities = room.activity.ready();
    let rows: Vec<_> = activities
        .into_iter()
        .flat_map(|page| &page.items)
        .filter(|activity| in_pane(chat, pane, activity))
        .map(|activity| {
            let author = chat::Principal::Account(activity.agent);
            let name = crate::ui::answering::name(chat, &author);
            let label = format!("{name}: {}", status(&activity.state));
            let tools = activity.tools.items.iter().map(|tool| {
                let outcome = match tool.state {
                    CallState::Showing => "preparing",
                    CallState::Relaying | CallState::Writing => "running",
                    CallState::Done { failed: false, .. } => "completed",
                    CallState::Done { failed: true, .. } => "failed",
                    CallState::Voided { .. } => "stopped",
                };
                div()
                    .id(format!(
                        "activity-tool-{}-{}",
                        activity.conversation, tool.id
                    ))
                    .child(format!("{} — {outcome}", tool.name))
            });
            let key = format!("chat-activity-{}", activity.conversation);
            let body = crate::ui::message::drawn(
                chat,
                &key,
                &chat::parse_message(&activity.text),
                Some(&author),
                cx,
                theme,
            );
            div()
                .id(key)
                .role(Role::Status)
                .aria_live(view::accesskit::Live::Polite)
                .aria_label(label.clone())
                .flex()
                .flex_col()
                .gap(design::space::XXS)
                .text_type(ladder.caption)
                .text_color(theme.muted)
                .child(label)
                .children(tools)
                .child(
                    div()
                        .text_type(ladder.body)
                        .text_color(theme.foreground)
                        .children(body),
                )
        })
        .collect();
    let more = activities.is_some_and(|page| page.next.is_some());
    let tools_more = activities.is_some_and(|page| {
        page.items
            .iter()
            .any(|activity| activity.tools.next.is_some())
    });
    let rows_per_page = chat.activity_rows();
    let expand = cx.listener(move |chat, _: &ClickEvent, _, cx| {
        let Some(room) = &mut chat.room else { return };
        if more {
            room.activity_limit = Some(
                room.activity_limit
                    .unwrap_or(rows_per_page)
                    .saturating_add(rows_per_page),
            );
        }
        if tools_more {
            room.activity_tool_limit = Some(
                room.activity_tool_limit
                    .unwrap_or(rows_per_page)
                    .saturating_add(rows_per_page),
            );
        }
        chat.stand_activity(cx);
        chat.read_activity(cx);
    });
    div()
        .id(format!("chat-agent-activity-{pane:?}"))
        .flex()
        .flex_col()
        .children(rows)
        .when(more || tools_more, |row| {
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
