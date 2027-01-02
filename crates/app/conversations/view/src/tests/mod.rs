//! The view against a fake host: every method it asks is answered here, and each test opens one
//! conversation by its link and drives the frame the way a person or an embedding view would.
use super::*;
use abi::open::{Later, Open};
use agents_trait::mock::Agents;
use chat::Principal;
use conversations::{Access, Address, MsgRow};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use view::Entity;
use view::testing::TestAppContext;

use identity::Identity;
use program::preview::{Preview, PreviewBody};
use view::methods::Query as Ask;
use view::methods::{Framing, FramingGiven, HostRoute, HostSession, HostVisible, Session, Submit};

mod accessories;
mod account_drafts;
mod again;
mod arriving;
mod aside;
mod attachments;
mod away;
mod back;
mod below;
mod cancel_edit;
mod card;
mod cards;
mod debug;
mod deleted;
mod drawn_whole;
mod dropped;
mod emoji;
mod faces;
mod far_links;
mod fences;
mod first_post;
mod floating;
mod follows;
mod forming;
mod frame;
mod full_width;
mod gates;
mod haptics;
mod heard;
mod heard_news;
mod hearing;
mod held;
mod in_place;
mod keeps_the_keys;
mod kept_drafts;
mod korean;
mod landed_reply;
mod latest;
mod lifted;
mod linear;
mod linked;
mod linking;
mod links_copied;
mod menus;
mod narrow;
mod older;
mod on_its_way;
mod origins;
mod parts;
mod pasted;
mod phone;
mod picture_line;
mod pills;
mod post_debug;
mod pressed;
mod quotes;
mod reports;
mod role_vote;
mod said_alone;
mod saved_page;
mod sealed;
mod sealed_files;
mod sealed_heard;
mod seals;
mod seeded;
mod selecting;
mod send;
mod shared_replies;
mod staged_pictures;
mod stands;
mod standstill;
mod statuses;
mod story;
mod thread_key;
mod threads;
mod titles;
mod trust;
mod two_writers;
mod typing;
mod under_the_list;
mod unfolds;
mod unsent_files;
mod unspoken;
mod upload;
mod voices;
mod web_pages;
mod working;
mod writing;

const KEY: &str = "ducktape-industries/pages page 7\0block:5";

fn at() -> Address {
    Address::of_root_key(KEY).expect("a block's address")
}

fn place() -> String {
    at().place_key()
}

fn route() -> String {
    conversations::link::path(&at(), None).join("/")
}

fn page<T>(items: Vec<T>) -> ::chat::PageResponse<T> {
    ::chat::PageResponse {
        height: 1,
        items,
        next: None,
    }
}

fn row(seq: u64, author: u64, text: &str) -> MsgRow {
    MsgRow {
        root_key: at().root_key(),
        seq,
        message_id: format!("m{seq}"),
        height: 1,
        blocks: vec![conversations::Block::paragraph(text)],
        text: text.into(),
        ..MsgRow::by(Principal::Account(author))
    }
}

fn rows() -> Vec<MsgRow> {
    vec![
        row(1, 7, "hello"),
        row(2, 8, "hi there"),
        row(3, 7, "a third"),
    ]
}

// What the fake conversation answers: its rows, its head, and the access its program tells.
#[derive(Clone)]
struct Talk {
    rows: Rc<RefCell<Vec<MsgRow>>>,
    access: Rc<RefCell<Option<Access>>>,
    replies: Rc<RefCell<Vec<MsgRow>>>,
    // what is said at another place of the page, which no row here is of
    elsewhere: Rc<RefCell<Vec<MsgRow>>>,
    held_unlisted: Rc<RefCell<Vec<MsgRow>>>,
    sealing: Rc<RefCell<Vec<conversations::Resource>>>,
    seal_unread: Rc<std::cell::Cell<bool>>,
    // no node answers whether a place is sealed
    seal_unheard: Rc<std::cell::Cell<bool>>,
    seals_alone: Rc<std::cell::Cell<bool>>,
    posted: Rc<RefCell<Vec<conversations::Op>>>,
    busy: Option<conversations::Holder>,
    switches: Rc<RefCell<Vec<(conversations::Switch, bool)>>>,
    refused: Rc<RefCell<Vec<conversations::Refused>>>,
    // the seq of the newest message before each start of its sealed group anew
    restarts: Rc<RefCell<Vec<u64>>>,
    sealed_since: Rc<Cell<Option<u64>>>,
    // what stands encrypted between a person and an agent, as the network holds it
    agent_words: Rc<RefCell<Vec<conversations::EncryptedWord>>>,
    // whose devices its sealed group seats, and its messages as the network holds them
    leaves: Rc<RefCell<Vec<conversations::Leaf>>>,
    held_sealed: Rc<RefCell<Vec<conversations::MlsRow>>>,
    crossed: Rc<RefCell<Vec<u64>>>,
    reacted: Rc<RefCell<Vec<conversations::SomeReactors>>>,
    saved: Rc<RefCell<Vec<u64>>>,
    // what the reader, account 7, saved anywhere
    every_saved: Rc<RefCell<Vec<conversations::SavedMessage>>>,
    linking: Rc<RefCell<Vec<conversations::Linking>>>,
    asked_linking: Rc<RefCell<Vec<Vec<conversations::Between>>>>,
    attached: Rc<RefCell<Vec<conversations::AttachedIn>>>,
    voices: Rc<RefCell<Vec<conversations::Voice>>>,
    web_pages: Rc<RefCell<Vec<conversations::LinkedPage>>>,
    emojis: Rc<RefCell<Vec<conversations::Emoji>>>,
    // the one place its messages stand at, for a test that tells a resource's places apart
    stands_at: Rc<RefCell<Option<Address>>>,
}

fn whole_rows(answered: &conversations::Reply) -> Vec<u64> {
    let conversations::Reply::Reread { root, rows } = answered else {
        panic!("a page of messages is answered as one: {answered:?}");
    };
    (root.iter().chain(&rows.items))
        .filter_map(|row| match row {
            conversations::RowNow::Row(row) => Some(row.seq),
            conversations::RowNow::Held(_) => None,
        })
        .collect()
}

impl Talk {
    fn new() -> Self {
        Self {
            rows: Rc::new(RefCell::new(rows())),
            access: Rc::new(RefCell::new(Some(Access::OPEN))),
            replies: Rc::default(),
            elsewhere: Rc::default(),
            held_unlisted: Rc::default(),
            sealing: Rc::default(),
            seal_unread: Rc::default(),
            seal_unheard: Rc::default(),
            seals_alone: Rc::default(),
            posted: Rc::default(),
            busy: None,
            switches: Rc::default(),
            refused: Rc::default(),
            restarts: Rc::default(),
            sealed_since: Rc::default(),
            agent_words: Rc::default(),
            leaves: Rc::default(),
            held_sealed: Rc::default(),
            crossed: Rc::default(),
            reacted: Rc::default(),
            saved: Rc::default(),
            every_saved: Rc::default(),
            linking: Rc::default(),
            asked_linking: Rc::default(),
            attached: Rc::default(),
            voices: Rc::default(),
            web_pages: Rc::default(),
            emojis: Rc::default(),
            stands_at: Rc::default(),
        }
    }

    fn root(&self, seq: u64) -> Option<MsgRow> {
        self.roots().into_iter().find(|row| row.seq == seq)
    }

    fn replies_under(&self, root: u64) -> Vec<MsgRow> {
        (self.replies.borrow().iter())
            .filter(|reply| reply.thread == Some(root))
            .cloned()
            .collect()
    }

    fn roots(&self) -> Vec<MsgRow> {
        let replies = self.replies.borrow();
        let under = |seq: u64| {
            replies
                .iter()
                .filter(move |reply| reply.thread == Some(seq))
        };
        (self.rows.borrow().clone().into_iter())
            .map(|row| MsgRow {
                reply_count: under(row.seq).filter(|reply| !reply.deleted).count() as u64,
                last_reply_seq: under(row.seq).map(|reply| reply.seq).max(),
                ..row
            })
            .collect()
    }

    fn thread_links(&self, at: &Address) -> Vec<(u64, String)> {
        let root = at.anchor.last().and_then(|part| part.id.parse().ok());
        let (rows, replies) = (self.rows.borrow(), self.replies.borrow());
        let of_the_thread = rows.iter().chain(replies.iter()).filter(|row| {
            let in_it = row.thread == root;
            root.is_some() && (Some(row.seq) == root || in_it)
        });
        let mut written = Vec::new();
        for row in of_the_thread {
            for block in conversations::every_block(&row.blocks) {
                let conversations::Block::Paragraph(spans) = block else {
                    continue;
                };
                for mark in spans.iter().flat_map(|span| &span.marks) {
                    if let conversations::Mark::Link(link) = mark {
                        written.push((row.seq, link.clone()));
                    }
                }
            }
        }
        written
    }

    fn linking(
        &self,
        between: Vec<conversations::Between>,
        limit: u64,
    ) -> conversations::PageRows<Open<conversations::Linking>> {
        let linking = self.linking.borrow();
        let asked = |root: u64| between.iter().any(|between| between.holds(root));
        let mut rows: Vec<_> = (linking.iter())
            .filter(|linking| asked(linking.root))
            .map(Open::of)
            .collect();
        let more = rows.len() as u64 > limit;
        rows.truncate(limit as usize);
        self.asked_linking.borrow_mut().push(between);
        conversations::PageRows {
            items: rows,
            next: more.then(Vec::new),
        }
    }

    fn quoted(&self, (resource, seq): &(conversations::Resource, u64)) -> Option<MsgRow> {
        if *resource != a_page() {
            return None;
        }
        match seq {
            2 => Some(row(2, 8, "looks right")),
            _ => (self.rows.borrow().iter())
                .chain(self.replies.borrow().iter())
                .chain(self.elsewhere.borrow().iter())
                .find(|row| row.seq == *seq)
                .cloned(),
        }
    }

    fn message(&self, seq: u64) -> Option<MsgRow> {
        let replies = self.replies.borrow().clone();
        let mut rows = self.roots().into_iter().chain(replies);
        rows.find(|row| row.seq == seq)
    }

    fn answer(&self, query: conversations::Query) -> conversations::Reply {
        use conversations::{Query, Reply};
        match query {
            Query::MessageById { message_id } => Reply::Message(
                self.rows
                    .borrow()
                    .iter()
                    .chain(self.replies.borrow().iter())
                    .chain(self.held_unlisted.borrow().iter())
                    .find(|row| row.message_id == message_id)
                    .cloned(),
            ),
            Query::RootsBetween {
                from,
                before,
                limit,
                ..
            } => {
                let asked = |seq: u64| seq >= from && before.is_none_or(|before| seq < before);
                let mut rows = self.roots();
                rows.retain(|row| asked(row.seq));
                rows.sort_by_key(|row| std::cmp::Reverse(row.seq));
                let more = rows.len() as u64 > limit;
                rows.truncate(limit as usize);
                Reply::Roots(::chat::PageResponse {
                    next: more.then(Vec::new),
                    ..page(rows)
                })
            }
            Query::MessagesAroundAt { at, seq, page, .. } => {
                let stands_at = self.stands_at.borrow();
                if stands_at.as_ref().is_some_and(|stands_at| *stands_at != at) {
                    return Reply::Messages(Vec::new());
                }
                Reply::Messages(match page.limit {
                    Some(1) => self.message(seq).into_iter().collect(),
                    _ => self.roots(),
                })
            }
            Query::LinkPreview { path, .. } => {
                let seq = path.last().and_then(|seq| seq.parse().ok());
                let message = seq.and_then(|seq| self.message(seq));
                Reply::LinkPreview(message.map(|message| Preview {
                    title: String::new(),
                    caption: String::new(),
                    body: PreviewBody::Words(message.text),
                }))
            }
            Query::Thread { root_seq, .. } => Reply::Thread {
                root: self.root(root_seq),
                replies: page(self.replies_under(root_seq)),
            },
            Query::RepliesBetween {
                root_seq,
                from,
                before,
                page: asked_page,
                ..
            } => {
                let limit = asked_page.limit();
                let asked = |seq: u64| seq >= from && before.is_none_or(|before| seq < before);
                let mut rows = self.replies_under(root_seq);
                rows.retain(|row| asked(row.seq));
                rows.sort_by_key(|row| std::cmp::Reverse(row.seq));
                let more = rows.len() as u64 > limit;
                rows.truncate(limit as usize);
                Reply::Thread {
                    root: self.root(root_seq),
                    replies: ::chat::PageResponse {
                        next: more.then(Vec::new),
                        ..page(rows)
                    },
                }
            }
            Query::RepliesFrom {
                root_seq,
                from,
                page: asked_page,
                ..
            } => {
                let limit = asked_page.limit();
                let mut rows = self.replies_under(root_seq);
                rows.retain(|row| row.seq >= from);
                rows.sort_by_key(|row| row.seq);
                let more = rows.len() as u64 > limit;
                rows.truncate(limit as usize);
                Reply::Thread {
                    root: self.root(root_seq),
                    replies: ::chat::PageResponse {
                        next: more.then(Vec::new),
                        ..page(rows)
                    },
                }
            }
            Query::Heads { resources } => {
                let head = (self.rows.borrow().iter()).map(|row| row.seq).max();
                Reply::Heads(
                    (resources.into_iter())
                        .map(|resource| (resource, head.unwrap_or(0)))
                        .collect(),
                )
            }
            Query::Access { .. } => Reply::Access(self.access.borrow().clone()),
            Query::Group { .. } => {
                let leaves = self.leaves.borrow();
                let has_a_group = !(self.restarts.borrow().is_empty() & leaves.is_empty());
                Reply::Group(has_a_group.then(|| conversations::Group {
                    group_id: Vec::new(),
                    epoch: 1,
                    leaves: leaves.iter().cloned().map(Some).collect(),
                    behind: false,
                    seated: Vec::new(),
                }))
            }
            Query::EncryptedWords { after, limit, .. } => {
                let since = self.sealed_since.get();
                let said = self.agent_words.borrow();
                let said = said.iter().filter(|said| said.seq > after).cloned();
                Reply::EncryptedWords(since.map(|since| {
                    abi::open::Open::of(&conversations::EncryptedWords {
                        since,
                        said: said.take(limit as usize).collect(),
                    })
                }))
            }
            Query::MlsSealed { after, limit, .. } => {
                let held = self.held_sealed.borrow();
                let held = held.iter().filter(|row| row.seq > after).cloned();
                Reply::MlsSealed(held.take(limit as usize).collect())
            }
            Query::Restarts { from, .. } => {
                let restarts = self.restarts.borrow();
                let started = (1..).zip(restarts.iter().copied());
                let started = started
                    .map(|(generation, newest)| conversations::Restart { generation, newest });
                Reply::Restarts(
                    (started.filter(|at| at.generation >= from))
                        .map(Into::into)
                        .collect(),
                )
            }
            Query::Sealing { resources } => Reply::Sealing(
                (resources.into_iter())
                    .filter(|resource| self.sealing.borrow().contains(resource))
                    .map(|resource| (resource, 1))
                    .collect(),
            ),
            Query::SealedOnly { .. } => Reply::SealedOnly(self.seals_alone.get()),
            Query::Label { resource } => Reply::Label(Some(conversations::Label {
                title: format!("Block of page {}", resource.id),
                path: vec![resource.id],
            })),
            Query::PlaceLabel { at } => Reply::Label(place_label(&at)),
            Query::LinkedAt { link } => Reply::LinkedAt(cards::linked_at(&link)),
            Query::Quotes { sources, .. } => Reply::Quoted(page(
                (sources.into_iter())
                    .map(|source| {
                        let quoted = self.quoted(&source);
                        (source, quoted)
                    })
                    .collect(),
            )),
            Query::SomeReactors { seqs, each, .. } => {
                let reacted = self.reacted.borrow();
                let on = reacted.iter().filter(|some| seqs.contains(&some.seq));
                let some = on.map(|some| conversations::SomeReactors {
                    by: some.by.iter().take(each as usize).cloned().collect(),
                    more: some.by.len() as u64 > each,
                    ..some.clone()
                });
                Reply::SomeReactors(some.collect())
            }
            Query::ReactorsOf {
                seq, emoji, page, ..
            } => {
                let reacted = self.reacted.borrow();
                let mut on = reacted.iter();
                let on = on.find(|some| (some.seq, &some.emoji) == (seq, &emoji));
                let by = on.map(|some| some.by.clone()).unwrap_or_default();
                let from = page.after.map_or(0, |after| usize::from(after[0]));
                let rest = by.get(from..).unwrap_or_default();
                let most = page.limit.unwrap_or(u64::MAX) as usize;
                Reply::ReactorsOf(conversations::PageRows {
                    items: rest.iter().take(most).cloned().collect(),
                    next: (rest.len() > most).then(|| vec![(from + most) as u8]),
                })
            }
            Query::Repliers { roots, .. } => {
                Reply::Repliers(roots.into_iter().map(|root| (root, Vec::new())).collect())
            }
            Query::InTimelineAt { .. } => Reply::InTimeline(Vec::new()),
            Query::Voices { seqs, .. } => {
                let voices = self.voices.borrow();
                let of = voices.iter().filter(|voice| seqs.contains(&voice.seq));
                Reply::Voices(of.map(Open::of).collect())
            }
            Query::WebPages { seqs, .. } => {
                let pages = self.web_pages.borrow();
                let asked = pages.iter().filter(|page| seqs.contains(&page.seq));
                Reply::WebPages(asked.map(Open::of).collect())
            }
            Query::Attached { .. } => Reply::Attached(None),
            Query::AttachedIn { page, .. } => {
                let attached = self.attached.borrow();
                let from = page.after.map_or(0, |after| usize::from(after[0]));
                let rest = attached.get(from..).unwrap_or_default();
                let most = page.limit.unwrap_or(u64::MAX) as usize;
                Reply::AttachedIn(conversations::PageRows {
                    items: rest.iter().take(most).map(Open::of).collect(),
                    next: (rest.len() > most).then(|| vec![(from + most) as u8]),
                })
            }
            Query::Saved { account, .. } => Reply::Saved(page(match account {
                7 => self.every_saved.borrow().clone(),
                _ => Vec::new(),
            })),
            Query::SavedIn { .. } => Reply::SavedIn(page(self.saved.borrow().clone())),
            Query::Busy { .. } => Reply::Busy(self.busy.clone()),
            Query::ThreadLinks { at, .. } => Reply::ThreadLinks(page(self.thread_links(&at))),
            Query::Linking { between, page, .. } => {
                Reply::Linking(self.linking(between, page.limit()))
            }
            Query::Switches { .. } => Reply::Switches(self.switches.borrow().clone()),
            Query::Emojis { .. } => Reply::Emojis(page(self.emojis.borrow().clone())),
            Query::Renamed { .. } => Reply::Renamed(page(Vec::new())),
            Query::Refused { .. } => Reply::Refused(self.refused.borrow().clone()),
            Query::Nameable { accounts, .. } => Reply::Nameable(accounts),
            Query::Reread { read, held } => {
                let answered = conversations::reread::against(self.answer(read.into()), &held);
                self.crossed.borrow_mut().extend(whole_rows(&answered));
                answered
            }
            query => panic!("unexpected conversations query: {query:?}"),
        }
    }
}

fn a_page() -> conversations::Resource {
    conversations::Resource::new("ducktape-industries/pages", "page", "7")
}

fn a_whole_page_thread(root: u64) -> String {
    let at = crate::place::in_thread(&Address::of(a_page()).place_key(), Some(root));
    conversations::link::path(&at, None).join("/")
}

fn place_label(at: &Address) -> Option<conversations::Label> {
    if at.resource.kind == "task" {
        return Some(conversations::Label {
            title: format!("Task {}", at.resource.id),
            path: vec![at.resource.id.clone()],
        });
    }
    let names_block_nine = at.timeline().to_vec() == vec![conversations::Part::new("block", "9")];
    let on_the_page = at.resource == a_page();
    let named = names_block_nine & on_the_page;
    named.then(|| conversations::Label {
        title: "Ship the comment row".into(),
        path: vec!["7".into(), "9".into()],
    })
}

fn waiting_ids(view: &Entity<Conversation>) -> Vec<String> {
    view.read(|chat| {
        let mut ids = Vec::new();
        for draft in chat.drafts.values() {
            ids.extend(
                draft
                    .waiting
                    .iter()
                    .filter_map(|post| post.message_id.clone()),
            );
        }
        ids
    })
}

fn waiting_id(view: &Entity<Conversation>) -> String {
    let ids = waiting_ids(view);
    ids.into_iter().next().expect("a post waits under its id")
}

/// Presses the button `name` and stops at the frame the press made, before the host answers what
/// that frame asked of it. A command to a piece, such as the microphone, stands in that frame alone.
fn press_for_one_frame(cx: &mut TestAppContext, name: &str) {
    use view::wire::{Event, click};
    let handler = cx.interactivity(name).on_click.expect("a button");
    cx.tick(vec![Event::Click {
        handler,
        event: click::Click::Keyboard {
            button: click::KeyboardButton::Enter,
            bounds: Default::default(),
        },
    }]);
}

fn quiet_methods(cx: &mut TestAppContext) {
    cx.host().runs(&[::chat::PROGRAM]);
    cx.host().fills(rooms_trait::NAME, Some(::chat::PROGRAM));
    cx.host().mints(0);
    cx.host().handle::<view::methods::ChainTx>(|_| Ok(None));
    cx.host().handle::<view::methods::ChainStatus>(|()| {
        Ok(view::methods::NodeStatus {
            chain_id: "testnet#0a1b2c3d".into(),
            time: 1_800_000_000_000,
            ..Default::default()
        })
    });
    cx.host().handle::<view::methods::ChainFacts>(|_| {
        Ok(view::methods::FactsPage {
            blocks: vec![view::methods::Facts {
                time: 1_800_000_000_000,
                ..Default::default()
            }],
            listed_from: None,
        })
    });
    cx.host()
        .refuse::<view::methods::LinkRead>("unsupported", "no link is read here");
    cx.host()
        .refuse::<view::methods::NamedQuery>("unsupported", "No preview query");
    let _ = cx.host().stream::<view::methods::LiveTracks>();
    let _ = cx.host().stream::<view::methods::HostDebug>();
    let _ = cx.host().stream::<view::methods::FramingGiven>();
    let _ = cx.host().stream::<view::methods::WatchReadParts>();
    cx.host().handle::<view::methods::TellShown>(|_| Ok(()));
    let _ = cx.host().stand::<agents_trait::Asked>();
    agents_are_at(cx, Agents::default);
    roster(cx, vec![person(7, "eddy"), person(8, "ada")]);
    cx.host()
        .handle::<Ask<ownership_role::Contract>>(|query| match query {
            ownership_role::Query::Rule { .. } => Ok(ownership_role::Reply::Rule(None)),
            query => panic!("unexpected ownership query: {query:?}"),
        });
}

/// Whoever runs the agents answers what they are at as it is asked.
fn agents_are_at(cx: &TestAppContext, at: impl Fn() -> Agents + 'static) {
    cx.host().handle::<Ask<agents_trait::Asked>>(move |asked| {
        let answer = at().answer(&asked);
        Ok(answer.unwrap_or_else(|| panic!("unexpected question of agents: {asked:?}")))
    });
}

/// The provider whose accounts answer the agents here.
const PROVIDER: &str = "anthropic";

/// What is said of that provider: why it answers nobody, while it does not.
fn provider_said(
    asked: harness_provider_trait::Query,
    standstill: Option<harness_provider_trait::Standstill>,
) -> harness_provider_trait::Reply {
    let harness_provider_trait::Query::Of { provider, .. } = asked else {
        panic!("unexpected model question: {asked:?}");
    };
    assert_eq!(provider, PROVIDER);
    let said = harness_provider_trait::Provider {
        word: provider,
        remembers: None,
        name: Later(Some("Anthropic".into())),
        naming: Later(None),
        adapter: Later(None),
        plans: Later(Vec::new()),
        reads: Later(None),
        accounts: Later(None),
        standstill: Later(standstill),
        hides_steps: Later(None),
        takes: Later(None),
        closing_ends: Later(None),
        switches_hiding: Later(None),
    };
    harness_provider_trait::Reply::Provider(Some(Open::of(&said)))
}

fn roster(cx: &mut TestAppContext, accounts: Vec<identity::Account>) {
    cx.host()
        .handle::<Ask<Identity>>(move |query| in_the_roster(&accounts, query));
}

fn in_the_roster(
    accounts: &[identity::Account],
    query: identity::Query,
) -> Result<identity::Reply, view::host::Error> {
    identity_saying(query, |asked| identity_role::mock::held(accounts, asked))
}

/// Identity as whoever fills its role answers, and to the crates that seal, who ask identity itself,
/// that this network keeps no devices.
fn identity_saying(
    query: identity::Query,
    says: impl Fn(&identity_role::Query) -> Option<identity_role::Reply>,
) -> Result<identity::Reply, view::host::Error> {
    if let Some(reply) = reread(&query).and_then(|asked| says(&asked)) {
        return Ok(reread(&reply).expect("identity answers as its role does"));
    }
    match query {
        identity::Query::Generation { .. } => Err(view::host::Error::new(
            "unsupported",
            "this network keeps no device generations",
        )),
        query => panic!("unexpected identity query: {query:?}"),
    }
}

fn reread<T: borsh::BorshDeserialize>(said: &impl borsh::BorshSerialize) -> Option<T> {
    borsh::from_slice(&borsh::to_vec(said).unwrap()).ok()
}

fn person(number: u64, name: &str) -> identity::Account {
    let keys = vec![identity::Key {
        scheme: program::Scheme::Ed25519,
        key: number.to_be_bytes().to_vec(),
        label: None,
        added_at: 0,
    }];
    identity::Account {
        number,
        card: identity::Card {
            name: name.into(),
            avatar: None,
            bio: None,
            updated_at: 0,
        },
        control: identity::Control::User { keys },
    }
}

fn moved(cx: &mut TestAppContext) {
    cx.host().stand::<::conversations::Conversations>().moved();
    cx.run_until_parked();
}

fn configure(cx: &mut TestAppContext, talk: &Talk) {
    quiet_methods(cx);
    cx.host()
        .handle::<view::methods::ClipboardWrite>(|_| Ok(()));
    cx.host().handle::<view::methods::BlobUnseal>(|_| Ok(()));
    let answering = talk.clone();
    cx.host()
        .handle::<Ask<::conversations::Conversations>>(move |query| {
            let asks_the_seal = matches!(query, conversations::Query::Sealing { .. });
            let failure = match asks_the_seal {
                true if answering.seal_unheard.get() => Some(view::methods::refusal::RPC_CLIENT),
                true if answering.seal_unread.get() => Some("unavailable"),
                _ => None,
            };
            match failure {
                Some(code) => Err(view::host::Error::new(code, "no node answered")),
                None => Ok(answering.answer(query)),
            }
        });
    let posting = talk.clone();
    cx.host()
        .handle::<Submit<::conversations::Conversations>>(move |op| {
            posting.posted.borrow_mut().push(op);
            Ok(view::testing::applied(Vec::new()))
        });
}

// The messages the last frame built anew, off the checks that build what is kept.
fn rows_lowered(cx: &mut TestAppContext) -> Vec<String> {
    let mut lowered = cx.memos_lowered();
    lowered.retain(|memo| memo.starts_with("chat-message-"));
    lowered
}

fn session() -> Session {
    Session {
        signer: "0102".into(),
        account: Some(7),
        connected: true,
        chain_id: "testnet#0a1b2c3d".into(),
        ..Session::default()
    }
}

fn opened_with(
    prepare: impl FnOnce(&mut TestAppContext),
) -> (TestAppContext, Entity<Conversation>, Talk) {
    open_on(Talk::new(), prepare)
}

/// As a host answers a view in a pane, where a test's own embedder says nothing else.
fn stands_in_a_pane(cx: &TestAppContext) {
    let framing = cx.host().stream::<FramingGiven>();
    framing.hold(Framing::default());
}

/// The view opened in a pane. New code taken in its place hears its embedder only once a test speaks for it.
fn open_on(
    talk: Talk,
    prepare: impl FnOnce(&mut TestAppContext),
) -> (TestAppContext, Entity<Conversation>, Talk) {
    let mut cx = TestAppContext::new();
    configure(&mut cx, &talk);
    stands_in_a_pane(&cx);
    prepare(&mut cx);
    let view = cx.open::<Conversation>();
    cx.run_until_parked();
    cx.host().stream::<FramingGiven>().unhold();
    cx.host().stream::<HostSession>().send(session());
    cx.host().stream::<HostVisible>().send(true);
    cx.host().stream::<HostRoute>().send(route());
    cx.run_until_parked();
    (cx, view, talk)
}

fn opened() -> (TestAppContext, Entity<Conversation>, Talk) {
    opened_with(|_| {})
}

fn list_in(node: &view::wire::Node) -> Option<&view::wire::Node> {
    if matches!(node, view::wire::Node::List { .. }) {
        return Some(node);
    }
    node.children().iter().find_map(list_in)
}

#[test]
fn a_conversations_link_opens_its_place_and_draws_its_messages() {
    let (cx, view, _) = opened();
    view.read(|chat| {
        assert_eq!(
            chat.room.as_ref().map(|room| room.id.clone()),
            Some(place())
        )
    });
    assert!(cx.has_text("hello"));
    assert!(cx.has_text("a third"));
    assert!(
        cx.has_text("Block of page 7"),
        "a pane of its own names the conversation by its program's label"
    );
}

#[test]
fn a_chat_link_to_a_room_opens_the_rooms_conversation() {
    let at = Address::of(::chat::room("general"));
    let route = conversations::link::path(&at, Some(2)).join("/");
    assert_eq!(
        links::route_target(&route),
        Some((at.place_key(), 2)),
        "a room's conversation is a place like any other"
    );
}

#[test]
fn nothing_open_says_so() {
    let talk = Talk::new();
    let mut cx = TestAppContext::new();
    configure(&mut cx, &talk);
    let _view = cx.open::<Conversation>();
    cx.host().stream::<HostSession>().send(session());
    cx.run_until_parked();
    assert!(cx.has_text(&words::NO_CONVERSATION));
    assert!(cx.find("chat-room").is_none());
}

#[test]
fn a_view_not_told_yet_what_it_was_opened_with_says_nothing_of_it() {
    let talk = Talk::new();
    let mut cx = TestAppContext::new();
    configure(&mut cx, &talk);
    cx.host().never::<view::methods::HostMethods>();
    let _view = cx.open::<Conversation>();
    cx.host().stream::<HostSession>().send(session());
    cx.run_until_parked();
    assert!(!cx.has_text(&words::NO_CONVERSATION), "{:?}", cx.texts());
}
