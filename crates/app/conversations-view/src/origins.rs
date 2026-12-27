//! Which of an agent's conversations wrote each agent post shown: harness's post facts for the
//! panes' agent posts in one bounded read, and the few words each post wears after its author's
//! name for the place that conversation is bound to.
use chat_contract::Principal;
use conversations_contract::Resource;
use conversations_contract::view::called;
use harness_contract::Place;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use view::accounts::Names;
use view::design::Ladder;
use view::particle;
use view::prelude::*;
use view::{Div, Stateful};

use crate::Conversation;
use crate::message::{ChatMessage, Origin};
use crate::words;

const INBOX: Words = Words::new("inbox", "받은함");

/// The title each place's program answered for it, by its resource's key: none where it gives none.
pub(crate) type PlaceTitles = BTreeMap<String, Option<String>>;

#[derive(Default)]
pub(crate) struct Origins {
    pub facts: Reread<Facts>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Facts {
    posts: Rc<BTreeMap<String, Rc<harness_contract::PostDetails>>>,
    places: Rc<BTreeSet<Resource>>,
}

impl Facts {
    pub(crate) fn post(
        &self,
        row: &conversations_contract::MsgRow,
    ) -> Option<&Rc<harness_contract::PostDetails>> {
        self.posts.get(row.source_message_id())
    }
}

impl From<harness_contract::PageResponse<harness_contract::PostDetails>> for Facts {
    fn from(page: harness_contract::PageResponse<harness_contract::PostDetails>) -> Self {
        let titled = page.items.iter().filter_map(|post| titled(&post.facts));
        Self {
            places: Rc::new(titled.collect()),
            posts: Rc::new(
                page.items
                    .into_iter()
                    .map(|post| (post.facts.message.clone(), Rc::new(post)))
                    .collect(),
            ),
        }
    }
}

fn titled(facts: &harness_contract::PostFacts) -> Option<Resource> {
    let place = facts.bound.as_ref().filter(|_| !facts.current)?;
    let named_by_its_peer = match place {
        Place::Channel { channel } | Place::Thread { channel, .. } => {
            chat_contract::dm_peers(channel).is_some()
        }
        Place::Resource { .. } | Place::Part { .. } => false,
    };
    (!named_by_its_peer).then(|| place.resource())
}

impl Conversation {
    fn post_facts_ask(&self) -> Option<harness_contract::ask::PostDetails> {
        if !self.session.connected {
            return None;
        }
        let names = self.names();
        let mut messages: Vec<_> = (self.on_screen().iter())
            .flat_map(|shown| shown.rows())
            .filter(|row| crate::message::agent(names, &row.author) && !row.deleted)
            .map(|row| row.source_message_id().to_owned())
            .collect();
        messages.sort();
        messages.dedup();
        if messages.is_empty() {
            return None;
        }
        let page = harness_contract::PageRequest::first(messages.len() as u64);
        Some(harness_contract::ask::PostDetails { messages, page })
    }

    pub(crate) fn follow_post_facts(&mut self, cx: &mut Context<Self>) {
        let Some(ask) = self.post_facts_ask() else {
            self.origins.facts = Default::default();
            return;
        };
        cx.stand(
            self,
            |chat| &mut chat.origins.facts,
            ask,
            Facts::from,
            |_, _| {},
        );
        let read = self.origins.facts.ready();
        let places = read.map(|facts| facts.places.clone());
        for resource in places.iter().flat_map(|places| places.iter()) {
            self.follow_title(resource.clone(), cx);
        }
    }

    pub(crate) fn origin_titles(&self) -> PlaceTitles {
        let facts = self.origins.facts.ready().into_iter();
        facts
            .flat_map(|facts| facts.places.iter())
            .filter_map(|resource| Some((resource.key(), self.title_of(resource)?.clone())))
            .collect()
    }
}

/// Where the conversation `facts` name is bound, for a post by `author`.
pub(crate) fn origin(
    facts: &harness_contract::PostFacts,
    author: &Principal,
    names: &Names,
    titles: &PlaceTitles,
) -> Origin {
    let conversation = says!(
        format!("conversation {}", facts.conversation),
        format!("대화 {}", facts.conversation)
    );
    let room = |channel: &str| room_label(channel, author, names, titles);
    let (label, title) = match &facts.bound {
        _ if facts.current => (Some(INBOX.to_owned()), None),
        None => (Some(conversation.clone()), None),
        Some(Place::Channel { channel }) => (room(channel), None),
        Some(Place::Thread { channel, .. }) => {
            let thread = |room| says!(format!("{room} thread"), format!("{room} 스레드"));
            (room(channel).map(thread), None)
        }
        Some(place @ (Place::Resource { .. } | Place::Part { .. })) => {
            let resource = place.resource();
            let title = titles.get(&resource.key()).cloned().flatten();
            (Some(called(&resource)), title)
        }
    };
    let about = [title, facts.topic.clone(), Some(conversation)];
    Origin {
        conversation: facts.conversation,
        label,
        about: about.into_iter().flatten().collect(),
    }
}

fn room_label(
    channel: &str,
    author: &Principal,
    names: &Names,
    titles: &PlaceTitles,
) -> Option<String> {
    if let Some((one, other)) = chat_contract::dm_peers(channel) {
        let peer = match *author == Principal::Account(one) {
            true => other,
            false => one,
        };
        let peer = names.member(&Principal::Account(peer));
        return Some(says!(
            format!("DM {peer}"),
            format!("{}의 대화", particle::with(&peer))
        ));
    }
    let title = titles.get(&chat_contract::room(channel).key())?.clone();
    Some(title.unwrap_or_else(|| words::UNNAMED_ROOM.to_owned()))
}

pub(crate) fn draw(message: &ChatMessage, theme: &Theme, ladder: &Ladder) -> Option<Stateful<Div>> {
    let origin = message.origin.as_ref()?;
    let label = origin.label.clone()?;
    let about: Vec<SharedString> = origin.about.iter().cloned().map(Into::into).collect();
    let tip = *theme;
    Some(
        div()
            .id(format!("chat-message-{}-conversation", message.id))
            .min_w(px(0.))
            .truncate()
            .text_type(ladder.caption)
            .map(|said| design::on_baseline(said, ladder.caption.size, ladder.body.size))
            .text_color(theme.muted)
            .whitespace_nowrap()
            .role(view::Role::Label)
            .aria_label(label.clone())
            .aria_description(origin.about.join(" · "))
            .child(format!("· {label}"))
            .tooltip(move |_, cx| {
                cx.new(|_| About {
                    lines: about.clone(),
                    theme: tip,
                })
                .into()
            }),
    )
}

struct About {
    lines: Vec<SharedString>,
    theme: Theme,
}

impl Render for About {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let lines = self.lines.iter().map(|line| div().child(line.clone()));
        div()
            .id("chat-conversation-tip")
            .flex()
            .flex_col()
            .px(design::space::SM)
            .py(design::space::XXS)
            .border_1()
            .border_color(self.theme.border_strong)
            .bg(self.theme.background)
            .text_color(self.theme.foreground)
            .text_size(design::text::CAPTION)
            .children(lines)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AT: u64 = 21;

    fn facts(bound: &str, current: bool, topic: Option<&str>) -> harness::PostFacts {
        harness::PostFacts {
            message: "m1".into(),
            conversation: 42,
            bound: harness::Place::of_key(bound),
            current,
            topic: topic.map(Into::into),
            turn: None,
        }
    }

    fn said(facts: &harness::PostFacts, title: Option<Option<&str>>) -> Origin {
        let titles = title.and_then(|title| Some((titled(facts)?.key(), title.map(Into::into))));
        let titles = titles.into_iter().collect();
        origin(facts, &Principal::Account(AT), &Names::empty(), &titles)
    }

    fn label(bound: &str, title: Option<Option<&str>>) -> Option<String> {
        said(&facts(bound, false, None), title).label
    }

    #[test]
    fn a_post_is_labelled_by_its_rooms_name_its_thing_in_few_words_or_its_number() {
        let payments = Some(Some("payments"));
        let is = |words: &str| Some(words.to_owned());
        assert_eq!(label("chat/channel-18df", payments), is("payments"));
        assert_eq!(
            label("chat/channel-18df/12", payments),
            is("payments thread")
        );
        assert_eq!(
            label("chat/channel-18df", None),
            None,
            "its name is not read yet"
        );
        assert_eq!(label("chat/channel-18df", Some(None)), is("a room"));
        let peer = Names::empty().member(&Principal::Account(15));
        assert_eq!(label("chat/dm-15-21", None), Some(format!("DM {peer}")));
        let task = "ducktape-industries/task task 1952";
        assert_eq!(label(task, None), is("task 1952"));
        let block = "ducktape-industries/pages page 1796724416\0block:5";
        assert_eq!(label(block, None), is("page"));
        assert_eq!(label("", None), is("conversation 42"));
        let inbox = said(&facts(task, true, None), None);
        assert_eq!(inbox.label, is("inbox"));
    }

    #[test]
    fn the_tooltip_says_the_things_title_the_topic_and_the_conversation() {
        let task = facts(
            "ducktape-industries/task task 1952",
            false,
            Some("Fixing the build"),
        );
        let whole = said(&task, Some(Some("The build passes again")));
        let title = "The build passes again";
        assert_eq!(whole.about, [title, "Fixing the build", "conversation 42"]);
        let room = facts("chat/channel-18df", false, None);
        let quiet = said(&room, Some(Some("payments")));
        assert_eq!(quiet.about, ["conversation 42"], "the label says the room");
    }
}
