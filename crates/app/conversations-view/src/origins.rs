//! Which of an agent's conversations wrote each agent post shown, as the `agents` trait says it, each
//! post asked about once and until it is told, so that no step an agent takes tells it anew, and the few words each post wears after its author's
//! name for the place that conversation is bound to, which open that place wherever it is not the one
//! that shows.
use abi::open::Open;
use agents_trait::{Made, PageRequest, Stood, Which, Work};
use conversations_contract::{Label, Principal, Resource};
use resource_trait::called;
use rooms_trait::direct;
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
pub(crate) const WIDEST: Rems = design::rem(360.);

/// The title and the path each place's program answered for it, by its resource's key: none where it
/// gives none.
pub(crate) type PlaceLabels = BTreeMap<String, Option<Label>>;

/// A post of an agent's: the conversation it was written in, and the model's answer it was part of.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Post {
    pub(crate) message: String,
    pub(crate) work: Rc<Work>,
    pub(crate) made: Option<Made>,
}

impl Post {
    fn each_of(work: &Work) -> impl Iterator<Item = (String, Rc<Post>)> {
        let its_own = Rc::new(Work {
            held_for: work.held_for.clone(),
            is_inbox: work.is_inbox,
            topic: work.topic.clone(),
            ..Work::of(work.agent, work.conversation)
        });
        work.wrote.iter().map(move |wrote| {
            let post = Post {
                message: wrote.message.clone(),
                work: its_own.clone(),
                made: wrote.made.clone(),
            };
            (wrote.message.clone(), Rc::new(post))
        })
    }
}

/// What is known of the agent posts shown, and what was told last of those nothing was known of.
#[derive(Default)]
pub(crate) struct Origins {
    pub(crate) facts: Facts,
    told: Reread<Vec<Work>>,
}

impl Origins {
    /// Takes in what was told of the posts `shown`, and answers those nothing is known of yet, with,
    /// where the model's answers are shown, those whose turn has not recorded its own.
    fn unsaid(&mut self, shown: Vec<String>, shows_answers: bool) -> Vec<String> {
        let told = self.told.ready().into_iter().flatten();
        let told: BTreeMap<String, Rc<Post>> = told.flat_map(Post::each_of).collect();
        let (mut posts, mut unsaid) = (BTreeMap::new(), Vec::new());
        for message in shown {
            let known = told.get(&message);
            let known = known.or_else(|| self.facts.posts.get(&message)).cloned();
            let made = known.as_ref().and_then(|post| post.made.as_ref());
            let awaits_its_answer = shows_answers && made.is_none();
            if awaits_its_answer || known.is_none() {
                unsaid.push(message.clone());
            }
            posts.extend(known.map(|post| (message, post)));
        }
        if *self.facts.posts != posts {
            self.facts = Facts::of(posts);
        }
        unsaid
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Facts {
    posts: Rc<BTreeMap<String, Rc<Post>>>,
    places: Rc<BTreeSet<Resource>>,
}

impl Facts {
    fn of(posts: BTreeMap<String, Rc<Post>>) -> Facts {
        let places = posts.values().filter_map(|post| titled(&post.work));
        Facts {
            places: Rc::new(places.collect()),
            posts: Rc::new(posts),
        }
    }

    pub(crate) fn post(&self, row: &conversations_contract::MsgRow) -> Option<&Rc<Post>> {
        self.posts.get(row.source_message_id())
    }
}

fn titled(work: &Work) -> Option<Resource> {
    let held = work.held_for.as_ref().filter(|_| !work.is_inbox)?;
    let resource = &held.at.resource;
    let named_by_its_peer = held.is_a_room && direct::peers(&resource.id).is_some();
    (!named_by_its_peer).then(|| resource.clone())
}

impl Conversation {
    fn posts_by_agents(&self) -> Vec<String> {
        if !self.session.connected {
            return Vec::new();
        }
        let names = self.names();
        let mut messages: Vec<_> = (self.on_screen().iter())
            .flat_map(|shown| shown.rows())
            .filter(|row| crate::message::agent(names, &row.author) && !row.deleted)
            .map(|row| row.source_message_id().to_owned())
            .collect();
        messages.sort();
        messages.dedup();
        messages
    }

    pub(crate) fn follow_post_facts(&mut self, cx: &mut Context<Self>) {
        let shown = self.posts_by_agents();
        let shows_answers = self.post_debug.says_blocks();
        let unsaid = self.origins.unsaid(shown, shows_answers);
        match unsaid.is_empty() {
            true => self.origins.told.rest(),
            false => {
                let page = PageRequest::first(unsaid.len() as u64);
                let which = Which::Wrote(unsaid);
                cx.stand(
                    self,
                    |chat| &mut chat.origins.told,
                    agents_trait::ask::At { which, page },
                    |page| page.items.iter().filter_map(Open::read).collect(),
                    |_, _| {},
                );
            }
        }
        let places = self.origins.facts.places.clone();
        for resource in places.iter() {
            self.follow_title(resource.clone(), cx);
        }
    }

    pub(crate) fn origin_labels(&self) -> PlaceLabels {
        let places = self.origins.facts.places.iter();
        places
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
    fn label(&self, place: &Resource) -> Option<&Label> {
        self.labels.get(&place.key())?.as_ref()
    }

    /// The link of a place that is not the one that shows, once its program answered its path.
    fn opens(&self, held: &Stood) -> Option<String> {
        let resource = &held.at.resource;
        if self.shown_at.as_ref() == Some(resource) {
            return None;
        }
        let root = held.at.thread().filter(|_| held.is_a_room);
        let root = root.map(|root| root.to_string());
        let path = self.label(resource)?.path.iter().map(String::as_str);
        let tail: Vec<&str> = path.chain(root.as_deref()).collect();
        ducklink::mint(self.chain, &resource.program, &tail)
    }
}

/// Where the conversation a post came from is held, for one by `author`.
pub(crate) fn origin(work: &Work, author: &Principal, whence: &Whence) -> Origin {
    let Whence { names, labels, .. } = whence;
    let conversation = say!(conversation_conversation, conversation = work.conversation);
    let held = work.held_for.as_ref().filter(|_| !work.is_inbox);
    let opens = held.and_then(|held| whence.opens(held));
    let (label, title) = match held {
        _ if work.is_inbox => (Some(INBOX.to_owned()), None),
        None => (Some(conversation.clone()), None),
        Some(held) if held.is_a_room => {
            let room = room_label(&held.at.resource, author, names, labels);
            let label = match held.at.thread() {
                Some(_) => room.map(|room| say!(room_thread, room)),
                None => room,
            };
            (label, None)
        }
        Some(held) => {
            let resource = &held.at.resource;
            let title = whence.label(resource).map(|label| label.title.clone());
            (Some(called(resource)), title)
        }
    };
    let about = [title.clone(), work.topic.clone(), Some(conversation)];
    Origin {
        conversation: work.conversation,
        label,
        title: title.filter(|_| opens.is_some()),
        opens,
        about: about.into_iter().flatten().collect(),
    }
}

fn room_label(
    room: &Resource,
    author: &Principal,
    names: &Names,
    labels: &PlaceLabels,
) -> Option<String> {
    if let Some((one, other)) = direct::peers(&room.id) {
        let peer = match *author == Principal::Account(one) {
            true => other,
            false => one,
        };
        let peer = names.member(&Principal::Account(peer));
        return Some(say!(dm_peer, peer));
    }
    let label = labels.get(&room.key())?.as_ref();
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
    use conversations_contract::Address;

    const AT: u64 = 21;

    fn post(at: &str, is_inbox: bool, topic: Option<&str>) -> Work {
        let at = Address::of_root_key(at);
        Work {
            held_for: at.map(|at| Stood {
                is_a_room: at.resource.kind == rooms_trait::ROOM,
                at,
            }),
            is_inbox,
            topic: topic.map(Into::into),
            ..Work::of(AT, 42)
        }
    }

    fn said(post: &Work, title: Option<Option<&str>>) -> Origin {
        said_at(None, post, title)
    }

    fn said_at(shown_at: Option<Resource>, post: &Work, title: Option<Option<&str>>) -> Origin {
        let place = titled(post);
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
        origin(post, &Principal::Account(AT), &whence)
    }

    fn label(bound: &str, title: Option<Option<&str>>) -> Option<String> {
        said(&post(bound, false, None), title).label
    }

    #[test]
    fn a_post_is_labelled_by_its_rooms_name_its_thing_in_few_words_or_its_number() {
        let payments = Some(Some("payments"));
        let is = |words: &str| Some(words.to_owned());
        assert_eq!(label("chat room channel-18df", payments), is("payments"));
        assert_eq!(
            label("chat room channel-18df\0message:12", payments),
            is("payments thread")
        );
        assert_eq!(
            label("chat room channel-18df", None),
            None,
            "its name is not read yet"
        );
        assert_eq!(label("chat room channel-18df", Some(None)), is("a room"));
        let peer = Names::empty().member(&Principal::Account(15));
        assert_eq!(
            label("chat room dm-15-21", None),
            Some(format!("DM {peer}"))
        );
        let task = "ducktape-industries/task task 1952";
        assert_eq!(label(task, None), is("task 1952"));
        let block = "ducktape-industries/pages page 1796724416\0block:5";
        assert_eq!(label(block, None), is("page"));
        assert_eq!(label("", None), is("conversation 42"));
        let inbox = said(&post(task, true, None), None);
        assert_eq!(inbox.label, is("inbox"));
    }

    #[test]
    fn the_tooltip_says_the_things_title_the_topic_and_the_conversation() {
        let task = post(
            "ducktape-industries/task task 1952",
            false,
            Some("Fixing the build"),
        );
        let whole = said(&task, Some(Some("The build passes again")));
        let title = "The build passes again";
        assert_eq!(whole.about, [title, "Fixing the build", "conversation 42"]);
        let room = post("chat room channel-18df", false, None);
        let quiet = said(&room, Some(Some("payments")));
        assert_eq!(quiet.about, ["conversation 42"], "the label says the room");
    }

    #[test]
    fn a_post_from_another_place_says_its_title_and_opens_it_and_one_from_here_does_neither() {
        let told = |origin: Origin| (origin.label, origin.title, origin.opens);
        let words = |words: &str| Some(words.to_owned());
        let task = post("ducktape-industries/task task 1952", false, None);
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
        let thread = "ducktape-industries/chat room channel-18df\0message:12";
        let thread = post(thread, false, None);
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
