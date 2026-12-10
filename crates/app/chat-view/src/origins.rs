//! Which of an agent's conversations wrote each agent post shown: harness's post facts for the
//! panes' agent posts in one bounded read, and the label each post wears after its author's name.
use std::collections::{BTreeMap, BTreeSet};

use chat::Principal;
use conversations::view::Names;
use view::design::Ladder;
use view::methods::Change;
use view::prelude::*;

use crate::Chat;
use crate::links::Rooms;
use crate::message::{ChatMessage, Origin};

const INBOX: &str = "inbox";

#[derive(Default)]
pub(crate) struct Origins {
    facts: Vec<harness::PostFacts>,
    asked: BTreeSet<String>,
    moved: BTreeSet<String>,
    reading: Option<view::Task<()>>,
}

impl Chat {
    fn agent_posts(&self) -> Option<BTreeMap<String, Principal>> {
        if !self.session.connected {
            return None;
        }
        let names = self.names.ready()?;
        let shown = self.panes().into_iter().flat_map(|pane| self.shown(pane));
        let posts = shown
            .filter(|row| crate::message::agent(names, &row.author) && !row.deleted)
            .map(|row| (row.message_id.clone(), row.author.clone()));
        Some(posts.collect())
    }

    pub(crate) fn settle_post_facts(&mut self, cx: &mut Context<Self>) {
        let posts = self.agent_posts().filter(|posts| !posts.is_empty());
        let Some(posts) = posts else {
            self.origins = Origins::default();
            return;
        };
        let origins = &mut self.origins;
        origins.asked.retain(|message| posts.contains_key(message));
        origins.moved.retain(|message| posts.contains_key(message));
        (origins.facts).retain(|facts| posts.contains_key(&facts.message));
        let new: Vec<String> = (posts.keys())
            .filter(|message| !origins.asked.contains(*message))
            .cloned()
            .collect();
        origins.asked.extend(new.iter().cloned());
        origins.moved.extend(new);
        self.read_post_facts(cx);
    }

    pub(crate) fn facts_heard(&mut self, change: Option<&Change>, cx: &mut Context<Self>) {
        let Some(posts) = self.agent_posts() else {
            return;
        };
        let written = match change {
            Some(change) => harness::post_facts_written(&change.keys),
            None => harness::FactsWritten {
                bound: true,
                ..Default::default()
            },
        };
        let origins = &mut self.origins;
        let moved: Vec<String> = match written.bound {
            true => origins.asked.iter().cloned().collect(),
            false => {
                let of_agent = |message: &&String| match posts.get(*message) {
                    Some(Principal::Account(agent)) => written.agents.contains(agent),
                    _ => false,
                };
                let of_conversation = (origins.facts.iter())
                    .filter(|facts| written.conversations.contains(&facts.conversation))
                    .map(|facts| facts.message.clone());
                let noted = (written.messages.iter())
                    .filter(|message| origins.asked.contains(*message))
                    .cloned();
                let agents = origins.asked.iter().filter(of_agent).cloned();
                of_conversation.chain(noted).chain(agents).collect()
            }
        };
        origins.moved.extend(moved);
        self.read_post_facts(cx);
    }

    fn read_post_facts(&mut self, cx: &mut Context<Self>) {
        let origins = &mut self.origins;
        let nothing_to_read_now = origins.reading.is_some() || origins.moved.is_empty();
        if nothing_to_read_now {
            return;
        }
        let messages: Vec<String> = std::mem::take(&mut origins.moved).into_iter().collect();
        let page = harness::PageRequest::first(messages.len() as u64);
        let read = cx.host().query(harness::ask::PostFacts {
            messages: messages.clone(),
            page,
        });
        let landing = cx.land(read, move |chat, read, cx| {
            chat.post_facts_landed(messages, read, cx);
        });
        self.origins.reading = Some(landing);
    }

    fn post_facts_landed(
        &mut self,
        messages: Vec<String>,
        read: Result<harness::PageResponse<harness::PostFacts>, Error>,
        cx: &mut Context<Self>,
    ) {
        let origins = &mut self.origins;
        origins.reading = None;
        let page = match read {
            Ok(page) => page,
            Err(refusal) => {
                origins.moved.extend(messages);
                return cx.log_refused("where agent posts came from", &refusal);
            }
        };
        let held = origins.facts.clone();
        let asked = &origins.asked;
        (origins.facts).retain(|facts| !messages.contains(&facts.message));
        let read = page.items.into_iter();
        (origins.facts).extend(read.filter(|facts| asked.contains(&facts.message)));
        (origins.facts).sort_by(|one, two| one.message.cmp(&two.message));
        if origins.facts != held {
            cx.notify();
        }
        self.read_post_facts(cx);
    }

    pub(crate) fn post_facts(&self) -> &[harness::PostFacts] {
        &self.origins.facts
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
