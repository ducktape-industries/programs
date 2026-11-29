//! Which of an agent's conversations wrote each agent post shown: harness's post facts for the
//! panes' agent posts in one bounded read, and the label each post wears after its author's name.
use chat::Principal;
use conversations::view::Names;
use view::design::Ladder;
use view::prelude::*;

use crate::Chat;
use crate::links::Rooms;
use crate::message::{ChatMessage, Origin};

const INBOX: &str = "inbox";

#[derive(Default)]
pub(crate) struct Origins {
    pub facts: view::Live<Facts>,
}

#[derive(Clone, Debug)]
pub(crate) struct Facts(pub(crate) harness::PageResponse<harness::PostFacts>);

impl std::ops::Deref for Facts {
    type Target = harness::PageResponse<harness::PostFacts>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl PartialEq for Facts {
    fn eq(&self, other: &Self) -> bool {
        crate::activity::same_page(&self.0, &other.0, PartialEq::eq)
    }
}

impl Chat {
    fn post_facts_ask(&self) -> Option<harness::ask::PostFacts> {
        if !self.session.connected {
            return None;
        }
        let names = self.names.ready()?;
        let mut messages: Vec<_> = self
            .panes()
            .into_iter()
            .flat_map(|pane| self.shown(pane))
            .filter(|row| crate::message::agent(names, &row.author) && !row.deleted)
            .map(|row| row.message_id.clone())
            .collect();
        messages.sort();
        messages.dedup();
        if messages.is_empty() {
            return None;
        }
        let page = harness::PageRequest::first(messages.len() as u64);
        Some(harness::ask::PostFacts { messages, page })
    }

    pub(crate) fn stand_post_facts(&mut self, cx: &mut Context<Self>) {
        let Some(ask) = self.post_facts_ask() else {
            self.origins.facts = Default::default();
            return;
        };
        cx.live(
            self,
            |chat| &mut chat.origins.facts,
            ask,
            |page| Some(Facts(page)),
            Self::read_post_facts,
        );
    }

    pub(crate) fn read_post_facts(&mut self, cx: &mut Context<Self>) {
        let Some(ask) = self.post_facts_ask() else {
            return;
        };
        cx.reread(
            self,
            |chat| &mut *chat.origins.facts,
            move |_, cx| {
                let read = cx.host().query(ask);
                async move { read.await.map(Facts) }
            },
            Self::read_post_facts,
        );
    }

    pub(crate) fn post_facts(&self) -> &[harness::PostFacts] {
        match self.origins.facts.ready() {
            Some(page) => &page.items,
            None => &[],
        }
    }
}

/// The label of the conversation `facts` name, for a post by `author`.
pub(crate) fn origin(
    facts: &harness::PostFacts,
    author: &Principal,
    names: &Names,
    rooms: &Rooms,
) -> Origin {
    let conversation = format!("conversation {}", facts.conversation);
    let label = match &facts.bound {
        _ if facts.current => INBOX.to_owned(),
        Some(harness::Place::Channel { channel }) => room_label(channel, author, names, rooms),
        Some(harness::Place::Thread { channel, .. }) => {
            format!("{} thread", room_label(channel, author, names, rooms))
        }
        Some(place @ (harness::Place::Resource { .. } | harness::Place::Part { .. })) => {
            place.words()
        }
        None => conversation.clone(),
    };
    let tooltip = match &facts.topic {
        Some(topic) => format!("{topic} · {conversation}"),
        None => conversation,
    };
    Origin {
        conversation: facts.conversation,
        label,
        tooltip,
    }
}

fn room_label(channel: &str, author: &Principal, names: &Names, rooms: &Rooms) -> String {
    if let Some((one, other)) = chat::dm_peers(channel) {
        let peer = match *author == Principal::Account(one) {
            true => other,
            false => one,
        };
        return format!("DM {}", names.member(&Principal::Account(peer)));
    }
    let Some(name) = rooms.name(channel) else {
        return channel.to_owned();
    };
    let leaf = name.rsplit_once('/').map_or(name, |(_, leaf)| leaf);
    leaf.split(" · ").next().unwrap_or(leaf).trim().to_owned()
}

pub(crate) fn draw(message: &ChatMessage, theme: &Theme, ladder: &Ladder) -> Option<AnyElement> {
    let origin = message.origin.as_ref()?;
    let tooltip: SharedString = origin.tooltip.clone().into();
    let tip = *theme;
    Some(
        div()
            .id(format!("chat-message-{}-conversation", message.id))
            .min_w(px(0.))
            .truncate()
            .text_type(ladder.caption)
            .text_color(theme.muted)
            .whitespace_nowrap()
            .role(view::Role::Label)
            .aria_label(origin.label.clone())
            .aria_description(origin.tooltip.clone())
            .child(format!("· {}", origin.label))
            .tooltip(move |_, cx| {
                cx.new(|_| About {
                    tooltip: tooltip.clone(),
                    theme: tip,
                })
                .into()
            })
            .into_any_element(),
    )
}

struct About {
    tooltip: SharedString,
    theme: Theme,
}

impl Render for About {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("chat-conversation-tip")
            .px(design::space::SM)
            .py(design::space::XXS)
            .border_1()
            .border_color(self.theme.border_strong)
            .bg(self.theme.background)
            .text_color(self.theme.foreground)
            .text_size(design::text::CAPTION)
            .child(self.tooltip.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn in_room(channel: &str) -> Option<harness::Place> {
        Some(harness::Place::Channel {
            channel: channel.into(),
        })
    }

    fn facts(
        bound: Option<harness::Place>,
        current: bool,
        topic: Option<&str>,
    ) -> harness::PostFacts {
        harness::PostFacts {
            message: "m1".into(),
            conversation: 42,
            bound,
            current,
            topic: topic.map(Into::into),
            turn: None,
        }
    }

    fn label(bound: Option<harness::Place>, current: bool) -> String {
        let rooms = Rooms::new("chain", [("j-763".into(), "jobs/j-763 · Fix it".into())]);
        let author = Principal::Account(21);
        origin(
            &facts(bound, current, None),
            &author,
            &Names::empty(),
            &rooms,
        )
        .label
    }

    #[test]
    fn a_post_is_labelled_inbox_its_room_its_thread_or_its_number() {
        let thread = Some(harness::Place::Thread {
            channel: "j-763".into(),
            root: 12,
        });
        assert_eq!(label(None, true), "inbox");
        assert_eq!(label(in_room("j-763"), false), "j-763");
        assert_eq!(label(thread, false), "j-763 thread");
        assert_eq!(label(in_room("forge:app:350"), false), "forge:app:350");
        assert_eq!(label(None, false), "conversation 42");
        let peer = Names::empty().member(&Principal::Account(15));
        assert_eq!(label(in_room("dm-15-21"), false), format!("DM {peer}"));
    }

    #[test]
    fn the_tooltip_says_the_topic_and_the_conversation() {
        let rooms = Rooms::default();
        let author = Principal::Account(21);
        let topic = facts(in_room("j-763"), false, Some("Fixing the build"));
        let origin = origin(&topic, &author, &Names::empty(), &rooms);
        assert_eq!(origin.tooltip, "Fixing the build · conversation 42");
        let quiet = super::origin(&facts(None, true, None), &author, &Names::empty(), &rooms);
        assert_eq!(quiet.tooltip, "conversation 42");
    }
}
