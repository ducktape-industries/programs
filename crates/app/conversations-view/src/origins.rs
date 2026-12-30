//! Which of an agent's conversations wrote each agent post shown: harness's post facts for the
//! panes' agent posts in one bounded read, and the few words each post wears after its author's
//! name for the place that conversation is bound to, which open that place wherever it is not the one
//! that shows.
use chat_contract::Principal;
use conversations_contract::view::called;
use conversations_contract::{Label, Resource};
use harness_contract::Place;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use view::accounts::Names;
use view::design::Ladder;
use view::prelude::*;
use view::{Div, Rems, Stateful};

use crate::message::{ChatMessage, Origin};
use crate::ui::message::acts;
use crate::{Control, Conversation, Pane, words};

const INBOX: Words = crate::sentences::inbox;
/// The most a title takes of a line that has room for all of it.
const WIDEST: Rems = design::rem(360.);

/// The title and the path each place's program answered for it, by its resource's key: none where it
/// gives none.
pub(crate) type PlaceLabels = BTreeMap<String, Option<Label>>;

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

    pub(crate) fn origin_labels(&self) -> PlaceLabels {
        let facts = self.origins.facts.ready().into_iter();
        facts
            .flat_map(|facts| facts.places.iter())
            .filter_map(|resource| Some((resource.key(), self.label_of(resource)?.clone())))
            .collect()
    }

    /// The place whose messages show.
    pub(crate) fn shown_at(&self) -> Option<Resource> {
        let room = self.room.as_ref()?;
        Some(crate::place::resource(&room.id))
    }
}

/// What the origins of the posts shown are read off, but for the facts of each.
pub(crate) struct Whence<'a> {
    pub names: &'a Names,
    pub labels: &'a PlaceLabels,
    pub shown_at: Option<Resource>,
    pub chain: &'a str,
}

impl Whence<'_> {
    fn label(&self, place: &Place) -> Option<&Label> {
        self.labels.get(&place.resource().key())?.as_ref()
    }

    /// The link of a place that is not the one that shows, once its program answered its path.
    fn opens(&self, place: &Place) -> Option<String> {
        let resource = place.resource();
        if self.shown_at.as_ref() == Some(&resource) {
            return None;
        }
        let root = match place {
            Place::Thread { root, .. } => Some(root.to_string()),
            Place::Channel { .. } | Place::Resource { .. } | Place::Part { .. } => None,
        };
        let path = self.label(place)?.path.iter().map(String::as_str);
        let tail: Vec<&str> = path.chain(root.as_deref()).collect();
        ducklink::mint(self.chain, &resource.program, &tail)
    }
}

/// Where the conversation `facts` name is bound, for a post by `author`.
pub(crate) fn origin(
    facts: &harness_contract::PostFacts,
    author: &Principal,
    whence: &Whence,
) -> Origin {
    let Whence { names, labels, .. } = whence;
    let conversation = say!(conversation_conversation, conversation = facts.conversation);
    let room = |channel: &str| room_label(channel, author, names, labels);
    let place = facts.bound.as_ref().filter(|_| !facts.current);
    let opens = place.and_then(|place| whence.opens(place));
    let (label, title) = match &facts.bound {
        _ if facts.current => (Some(INBOX.to_owned()), None),
        None => (Some(conversation.clone()), None),
        Some(Place::Channel { channel }) => (room(channel), None),
        Some(Place::Thread { channel, .. }) => {
            let thread = |room| say!(room_thread, room);
            (room(channel).map(thread), None)
        }
        Some(place @ (Place::Resource { .. } | Place::Part { .. })) => {
            let title = whence.label(place).map(|label| label.title.clone());
            (Some(called(&place.resource())), title)
        }
    };
    let about = [title.clone(), facts.topic.clone(), Some(conversation)];
    Origin {
        conversation: facts.conversation,
        label,
        title: title.filter(|_| opens.is_some()),
        opens,
        about: about.into_iter().flatten().collect(),
    }
}

fn room_label(
    channel: &str,
    author: &Principal,
    names: &Names,
    labels: &PlaceLabels,
) -> Option<String> {
    if let Some((one, other)) = chat_contract::dm_peers(channel) {
        let peer = match *author == Principal::Account(one) {
            true => other,
            false => one,
        };
        let peer = names.member(&Principal::Account(peer));
        return Some(say!(dm_peer, peer));
    }
    let label = labels.get(&chat_contract::room(channel).key())?.as_ref();
    Some(label.map_or_else(
        || words::UNNAMED_ROOM.to_owned(),
        |label| label.title.clone(),
    ))
}

pub(crate) fn id(message: &ChatMessage) -> String {
    format!("chat-message-{}-conversation", message.id)
}

/// The press that opens where a post was written from.
pub(crate) fn control(message: &ChatMessage) -> Option<Control> {
    let origin = message.origin.as_ref()?;
    origin.label.as_ref()?;
    origin.opens.clone().map(Control::ProgramOpen)
}

pub(crate) fn draw(
    message: &ChatMessage,
    pane: Pane,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<Stateful<Div>> {
    let origin = message.origin.as_ref()?;
    let label = origin.label.clone()?;
    let said = match &origin.title {
        Some(title) => format!("· {label} {title}"),
        None => format!("· {label}"),
    };
    let about: Vec<SharedString> = origin.about.iter().cloned().map(Into::into).collect();
    let tip = *theme;
    let words = div()
        .id(id(message))
        .min_w(px(0.))
        .max_w(WIDEST)
        .truncate()
        .text_type(ladder.caption)
        .map(|said| design::on_baseline(said, ladder.caption.size, ladder.body.size))
        .text_color(theme.muted)
        .whitespace_nowrap()
        .aria_label(label)
        .aria_description(origin.about.join(" · "))
        .child(said)
        .tooltip(move |_, cx| {
            cx.new(|_| About {
                lines: about.clone(),
                theme: tip,
            })
            .into()
        });
    Some(match (control(message), &origin.opens) {
        (Some(control), Some(link)) => words
            .role(view::Role::Link)
            .resource(link.clone())
            .hover(|style| style.text_decoration_1())
            .on_click(acts(pane, message.seq, control, cx))
            .consumes_click(),
        _ => words.role(view::Role::Label),
    })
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
        said_at(None, facts, title)
    }

    fn said_at(
        shown_at: Option<Resource>,
        facts: &harness::PostFacts,
        title: Option<Option<&str>>,
    ) -> Origin {
        let place = titled(facts);
        let read = title.zip(place).map(|(title, place)| {
            let label = title.map(|title| Label {
                title: title.into(),
                path: vec![place.id.clone()],
            });
            (place.key(), label)
        });
        let whence = Whence {
            names: &Names::empty(),
            labels: &read.into_iter().collect(),
            shown_at,
            chain: "duckpond#725bcad1",
        };
        origin(facts, &Principal::Account(AT), &whence)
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

    #[test]
    fn a_post_from_another_place_says_its_title_and_opens_it_and_one_from_here_does_neither() {
        let told = |origin: Origin| (origin.label, origin.title, origin.opens);
        let words = |words: &str| Some(words.to_owned());
        let task = facts("ducktape-industries/task task 1952", false, None);
        let title = Some(Some("The build passes again"));
        assert_eq!(
            told(said(&task, title)),
            (
                words("task 1952"),
                words("The build passes again"),
                words("duck://duckpond-725bcad1/@ducktape-industries/task/1952"),
            )
        );
        for unread in [None, Some(None)] {
            assert_eq!(told(said(&task, unread)), (words("task 1952"), None, None));
        }
        let here = said_at(titled(&task), &task, title);
        assert_eq!(here.about[0], "The build passes again");
        assert_eq!(told(here), (words("task 1952"), None, None));
        let thread = facts("chat/channel-18df/12", false, None);
        assert_eq!(
            told(said(&thread, Some(Some("payments")))),
            (
                words("payments thread"),
                None,
                words("duck://duckpond-725bcad1/@ducktape-industries/chat/channel-18df/12"),
            )
        );
    }
}
