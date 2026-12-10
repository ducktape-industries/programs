//! The view against a fake host: every method it asks is answered here, and
//! each test drives the frame the way a person would.
use super::*;
use crate::ChannelInfo;
use chat::{Op, PostPolicy, Principal, Query, Reply};
use conversations::MsgRow;
use std::cell::RefCell;
use std::rc::Rc;
use view::Loadable;
use view::testing::TestAppContext;
use view::wire;
use view::{Entity, StyleRefinement, Styled};

use identity::Identity;
use view::methods::Change;
use view::methods::Query as Ask;
use view::methods::{Changes, HostId, HostSession, HostVisible, Session, Submit};

use threads_below::beside_the_room;

mod agents;
mod answering;
mod archived;
mod armored;
mod attachments;
mod back;
mod bursts;
mod channel_meta;
mod citations;
mod context_menus;
mod copy_image;
mod cost;
mod custom_emoji;
mod deeplink;
mod details;
mod dms;
mod faces;
mod filters;
mod find;
mod folders;
mod folds;
mod gallery;
mod held;
mod history;
mod huddles;
mod idle;
mod in_channel;
mod inbox;
mod joining;
mod latest;
mod link_reads;
mod measure;
mod menus;
mod message;
mod notices;
mod order;
mod origins;
mod peek;
mod phone;
mod placeholders;
mod places;
mod policies;
mod pond;
mod post_debug;
mod previews;
mod proposals;
mod quotes;
mod reader;
mod revoked;
mod rich;
mod room;
mod rules;
mod scroll;
mod sealed;
mod search;
mod seen;
mod shortcuts;
mod specs;
mod threads_below;
mod typing;
mod walk;
mod widgets;
mod working;
mod writing;

// a room many screens tall: the size the frame-cost guards were taken on
const ROOM_ROWS: usize = 256;

// The rows a pane `height` tall shows, counted from the row height as `Chat::screenful` does.
fn screenful(height: f32) -> u64 {
    (height / view::design::height::ROW as f32).ceil() as u64 + 1
}

fn page<T>(items: Vec<T>) -> ::chat::PageResponse<T> {
    ::chat::PageResponse {
        height: 1,
        items,
        next: None,
    }
}

fn channel(id: &str, name: &str, head_seq: u64) -> ChannelInfo {
    ChannelInfo {
        channel: ::chat::ChannelRow {
            id: id.into(),
            name: name.into(),
            created_at: 0,
            post_policy: PostPolicy::Open,
            owner: Principal::Account(7),
            archived: false,
        },
        head_seq,
        meta: Default::default(),
    }
}

#[test]
fn the_root_tracks_the_shared_theme_and_is_accessible() {
    let (mut cx, _) = opened();
    let dark = view::Theme::dark();
    cx.set_global(dark);
    let Some(wire::Node::Container(view::wire::ContainerNode { style, .. })) = cx.find("chat-root")
    else {
        panic!("chat root is a styled container");
    };
    let style = &cx.styles()[*style];
    assert_eq!(
        style
            .background
            .as_ref()
            .and_then(|fill| fill.color())
            .and_then(|background| background.as_solid()),
        Some(dark.background)
    );
    assert_eq!(style.text.color, Some(dark.foreground));
}

#[test]
fn a_desk_window_opens_chat_at_its_width() {
    let text = std::str::from_utf8(&MANIFEST_SECTION).unwrap();
    let manifest = wire::manifest::Manifest::parse(text).unwrap();
    assert_eq!(manifest.width, Some(1200));
}

// A change's review room, as forge opens it: forge's own.
fn review_room() -> ChannelInfo {
    let mut room = channel("forge:web:3", "Review web#3", 2);
    room.channel.owner = Principal::Account(9);
    room
}

fn row(seq: u64, author: u64, text: &str) -> MsgRow {
    MsgRow {
        root_key: ::chat::room("general").key(),
        seq,
        message_id: format!("m{seq}"),
        height: 1,
        blocks: vec![conversations::Block::paragraph(text)],
        text: text.into(),
        ..MsgRow::by(Principal::Account(author))
    }
}

fn parsed_row(seq: u64, author: u64, text: &str) -> MsgRow {
    MsgRow {
        blocks: conversations::parse_message(text),
        ..row(seq, author, text)
    }
}

fn notice_row(seq: u64, author: u64) -> MsgRow {
    let notice = conversations::Notice {
        kind: "pod".into(),
        group: "builds-1".into(),
        subject: "pod builds-1".into(),
        link: None,
        status: conversations::message::Status::Failed,
        detail: "exit code 1".into(),
        concerns: Vec::new(),
    };
    MsgRow {
        blocks: vec![conversations::Block::Notice(notice)],
        ..row(seq, author, "")
    }
}

fn with_menu_on(cx: &mut TestAppContext, view: &Entity<Chat>, row: MsgRow) {
    let seq = row.seq;
    cx.update(view, |chat, _, cx| {
        let room = chat.room.as_mut().expect("a room is open");
        room.messages
            .ready_mut()
            .expect("its rows are read")
            .push(row);
        chat.menu = Some(Menu {
            pane: Pane::Timeline,
            seq,
            rev: 0,
            mode: Mode::More,
            at: (611., 455.),
        });
        cx.notify();
    });
    cx.run_until_parked();
}

fn marked_row(seq: u64) -> MsgRow {
    let text = format!("row {seq}: **bold**, `code` and a [link](https://x.example/{seq})");
    let even = seq.is_multiple_of(2);
    let mut row = parsed_row(seq, if even { 7 } else { 8 }, &text);
    row.reply_count = seq % 3;
    row.reactions = vec![conversations::Reaction {
        emoji: "👍".into(),
        count: seq,
        reacted_by_me: even,
    }];
    row
}

fn reactors(seqs: Vec<u64>) -> Answer {
    let by = vec![Principal::Account(7), Principal::Account(10)];
    Answer::Talk(conversations::Reply::Reactors(
        seqs.into_iter()
            .map(|seq| conversations::ReactedBy {
                seq,
                emoji: "👍".into(),
                by: by.clone(),
            })
            .collect(),
    ))
}

fn quiet_methods(cx: &mut TestAppContext) {
    cx.host().handle::<HostRandom>(|n| Ok(vec![7; n as usize]));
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
    // an app that signs no device statement yet: nothing seals
    cx.host()
        .refuse::<KeySign>("unknown_request", "unknown request `key.sign`");
    cx.host()
        .refuse::<view::methods::LinkRead>("unsupported", "no link is read here");
    let _ = cx.host().stream::<LiveTracks>();
    let _ = cx.host().stream::<LivePublishTrack>();
    cx.host()
        .handle::<view::methods::Query<huddle::Huddle>>(|asked| match asked {
            huddle::Query::InPlace { .. } => Ok(huddle::Reply::Placed(None)),
            huddle::Query::InChannels { .. } => Ok(huddle::Reply::LiveChannels(Vec::new())),
            _ => panic!("unexpected huddle question"),
        });
    cx.host()
        .handle::<Ask<programs::Programs>>(|asked| match asked {
            programs::Query::Program(name) if name == huddle::PROGRAM => {
                Ok(programs::Reply::Program {
                    height: 1,
                    entry: Some(programs::Entry {
                        code: abi::BlobId::Sha256([41; 32]),
                        program: name,
                        params: vec![],
                    }),
                })
            }
            _ => Err(view::host::Error::new("unsupported", "No preview query")),
        });
    let _ = cx.host().stand::<harness::Harness>();
    let _ = cx.host().stand::<Identity>();
    cx.host()
        .handle::<view::methods::Query<harness::Harness>>(|asked| match asked {
            harness::Query::PostFacts { .. } => {
                Ok(harness::Reply::PostFacts(harness::PageResponse {
                    height: 0,
                    items: vec![],
                    next: None,
                }))
            }
            harness::Query::Working { .. } => Ok(harness::Reply::Working(harness::PageResponse {
                height: 0,
                items: vec![],
                next: None,
            })),
            _ => panic!("unexpected harness question"),
        });

    knowing(cx, roster());
}

fn knowing(cx: &TestAppContext, roster: impl IntoIterator<Item = identity::Account>) {
    let roster: Vec<identity::Account> = roster.into_iter().collect();
    cx.host().handle::<Ask<Identity>>(move |query| match query {
        identity::Query::List { .. } => Ok(accounts(roster.clone())),
        identity::Query::Get { number } => Ok(identity::Reply::Account(
            roster
                .iter()
                .find(|account| account.number == number)
                .cloned(),
        )),
        identity::Query::Answers { .. } => Ok(identity::Reply::Answers(None)),
        identity::Query::Narrowed { .. } => Ok(none_narrowed()),
        identity::Query::Device { .. } => Ok(identity::Reply::Device(None)),
        identity::Query::Devices { .. } => Ok(identity::Reply::Devices(page(Vec::new()))),
        query => panic!("unexpected identity query: {query:?}"),
    });
}

fn roster() -> Vec<identity::Account> {
    [
        person(7, "eddy"),
        chat::Profile {
            kind: chat::Kind::Program {
                script: None,
                manager: 7,
                category: chat::Category::Agent,
                standing: chat::Standing::Active,
            },
            ..person(8, "reviewer")
        },
        chat::Profile {
            kind: chat::Kind::System("forge".into()),
            ..person(9, "forge")
        },
        person(10, "ada"),
    ]
    .map(account)
    .to_vec()
}

fn accounts(roster: Vec<identity::Account>) -> identity::Reply {
    identity::Reply::Accounts(identity::PageResponse {
        height: 1,
        items: roster,
        next: None,
    })
}

pub(crate) fn account(profile: chat::Profile) -> identity::Account {
    let keys = vec![identity::Key {
        scheme: program::Scheme::Ed25519,
        key: profile.number.to_be_bytes().to_vec(),
        label: None,
        added_at: 0,
    }];
    let control = match profile.kind {
        chat::Kind::User => identity::Control::User { keys },
        chat::Kind::Foreign { link, account } => identity::Control::Foreign { link, account },
        chat::Kind::Program {
            manager,
            category,
            standing,
            script,
        } => identity::Control::Program {
            manager,
            category,
            script,
            life: match standing {
                chat::Standing::Active => identity::Life::Active { keys },
                chat::Standing::Suspended => identity::Life::Suspended { keys },
                chat::Standing::Revoked => identity::Life::Revoked,
            },
        },
        chat::Kind::System(program) => identity::Control::System { program },
    };
    identity::Account {
        number: profile.number,
        card: identity::Card {
            name: profile.name,
            avatar: None,
            bio: None,
            updated_at: 0,
        },
        control,
    }
}

fn revoked_user(number: u64, name: &str) -> identity::Account {
    identity::Account {
        control: identity::Control::User { keys: Vec::new() },
        ..account(person(number, name))
    }
}

fn none_narrowed() -> identity::Reply {
    identity::Reply::Narrowed(identity::PageResponse {
        height: 1,
        items: Vec::new(),
        next: None,
    })
}

fn configure(cx: &mut TestAppContext) {
    quiet_methods(cx);
    beside_the_room(cx);
    cx.host()
        .refuse::<view::methods::NamedQuery>("unsupported", "No preview query");
    answer_both(&cx.host(), rooms_alone(|query| Ok(chat_reply(query))));
    cx.host()
        .stream::<view::methods::WatchReadPlaces>()
        .hold(view::methods::ReadPlaces::default());
    cx.host().handle::<view::methods::TellShown>(|_| Ok(()));
    cx.host().handle::<Ask<ownership::Ownership>>(|query| {
        Ok(match query {
            ownership::Query::Record { .. } => ownership::Reply::Record(None),
            ownership::Query::Effective { .. } => ownership::Reply::Policy(None),
            query => panic!("unexpected ownership query: {query:?}"),
        })
    });
    cx.host()
        .handle::<Submit<::chat::Chat>>(|_| Ok(view::testing::applied(Vec::new())));
    cx.host()
        .handle::<Submit<::conversations::Conversations>>(|_| {
            Ok(view::testing::applied(Vec::new()))
        });
}

fn a_policy(id: u64, owner: u64, name: &str, write: ownership::Writers) -> ownership::Policy {
    ownership::Policy {
        id,
        owner: ownership::Party::Account(owner),
        name: name.into(),
        write,
        retired: false,
        switched_to: None,
    }
}

fn owned(
    cx: &TestAppContext,
    key: Vec<u8>,
    owner: u64,
    policy: ownership::Policy,
    policies: Vec<ownership::Policy>,
) {
    let record = ownership::Record {
        owner: ownership::Party::Account(owner),
        policy: policy.id,
        kind: None,
    };
    cx.host().handle::<Ask<ownership::Ownership>>(move |query| {
        Ok(match query {
            ownership::Query::Record { key: asked, .. } => {
                ownership::Reply::Record((asked == key).then(|| record.clone()))
            }
            ownership::Query::Effective { key: asked, .. } => {
                ownership::Reply::Policy((asked == key).then(|| policy.clone()))
            }
            ownership::Query::Policies { .. } => ownership::Reply::Policies(page(policies.clone())),
            ownership::Query::Defaults { .. } => ownership::Reply::Defaults(page(Vec::new())),
            ownership::Query::OnlyMe { .. } => ownership::Reply::OnlyMe(None),
            ownership::Query::Open { .. } => {
                ownership::Reply::Open(policies.first().map(|policy| policy.id))
            }
            ownership::Query::Policy { id } => {
                ownership::Reply::Policy((id == policy.id).then(|| policy.clone()))
            }
            ownership::Query::Linked { .. } => ownership::Reply::Linked(page(Vec::new())),
            ownership::Query::Group { .. } => ownership::Reply::Group(None),
            query => panic!("unexpected ownership query: {query:?}"),
        })
    });
    cx.host().handle::<Ask<Identity>>(|query| {
        Ok(match query {
            identity::Query::Profile { number } => {
                let name = match number {
                    7 => "eddy",
                    8 => "reviewer",
                    9 => "forge",
                    11 => "gone",
                    _ => "ada",
                };
                let kind = match number {
                    11 => identity::Kind::Program {
                        script: None,
                        manager: 7,
                        category: identity::Category::Agent,
                        standing: identity::Standing::Revoked,
                    },
                    _ => identity::Kind::User,
                };
                identity::Reply::Profile(Some(identity::Profile {
                    number,
                    name: name.into(),
                    kind,
                }))
            }
            identity::Query::List { .. } => accounts(roster()),
            identity::Query::Narrowed { .. } => none_narrowed(),
            identity::Query::Device { .. } => identity::Reply::Device(None),
            identity::Query::Devices { .. } => identity::Reply::Devices(page(Vec::new())),
            query => panic!("unexpected identity query: {query:?}"),
        })
    });
    cx.host()
        .handle::<Submit<ownership::Ownership>>(|_| Ok(view::testing::applied(Vec::new())));
}

fn rooms_alone(
    mut answer: impl FnMut(Asked) -> Result<Answer, view::host::Error> + 'static,
) -> impl FnMut(Asked) -> Result<Answer, view::host::Error> + 'static {
    move |query| match query {
        Asked::Chat(Query::Channel { channel_id }) => {
            let rooms = rooms_of(answer(every_room())?);
            let room = rooms.into_iter().find(|room| room.channel.id == channel_id);
            Ok(Answer::Room(room))
        }
        Asked::Talk(conversations::Query::Heads { resources }) => {
            let rooms = rooms_of(answer(every_room())?);
            let head = |resource: &conversations::Resource| {
                let room = (rooms.iter()).find(|room| chat::room(&room.channel.id) == *resource)?;
                (room.head_seq > 0).then_some(room.head_seq)
            };
            let heads = (resources.into_iter())
                .filter_map(|resource| Some((resource.clone(), head(&resource)?)))
                .collect();
            Ok(Answer::Talk(conversations::Reply::Heads(heads)))
        }
        query => answer(query),
    }
}

fn timeline_counts(
    places: Vec<(conversations::Resource, conversations::ReadPosition)>,
    head: impl Fn(&str) -> u64,
) -> Answer {
    let count = |(resource, position): (conversations::Resource, conversations::ReadPosition)| {
        let to = head(&resource.id);
        let unread = u64::from(to > position.cursor(None));
        conversations::ReadCount {
            root_key: resource.key(),
            to,
            unread,
            meant: 0,
        }
    };
    Answer::Talk(conversations::Reply::ReadCounts(
        places.into_iter().map(count).collect(),
    ))
}

#[derive(Debug)]
pub(crate) enum Asked {
    Chat(Query),
    Talk(conversations::Query),
}

#[derive(Debug)]
#[allow(clippy::large_enum_variant)]
pub(crate) enum Answer {
    Chat(Reply),
    Talk(conversations::Reply),
    Rooms(chat::PageResponse<ChannelInfo>),
    Room(Option<ChannelInfo>),
}

pub(crate) fn answer_both(
    host: &view::testing::FakeHost,
    answer: impl FnMut(Asked) -> Result<Answer, view::host::Error> + 'static,
) {
    let answer = Rc::new(RefCell::new(rooms_alone(answer)));
    let chat = answer.clone();
    host.handle::<Ask<::chat::Chat>>(
        move |query| match (chat.borrow_mut())(Asked::Chat(query))? {
            Answer::Chat(reply) => Ok(reply),
            Answer::Rooms(rooms) => Ok(Reply::Channels(listed(rooms))),
            Answer::Room(room) => Ok(Reply::Channel(room.map(as_chat))),
            Answer::Talk(reply) => panic!("chat asked, conversations answered {reply:?}"),
        },
    );
    host.handle::<Ask<::conversations::Conversations>>(move |query| {
        listed_here(&query)?;
        if let conversations::Query::Switches { program } = &query {
            return Ok(switched(program));
        }
        if let conversations::Query::Renamed { .. } = &query {
            return Ok(conversations::Reply::Renamed(conversations::PageResponse {
                height: 0,
                items: Vec::new(),
                next: None,
            }));
        }
        match (answer.borrow_mut())(Asked::Talk(query))? {
            Answer::Talk(reply) => Ok(reply),
            other => panic!("conversations asked, chat answered {other:?}"),
        }
    });
}

fn switched(program: &str) -> conversations::Reply {
    let pages = program == "ducktape-industries/pages";
    conversations::Reply::Switches(vec![
        (conversations::Switch::NotifyParent, pages),
        (conversations::Switch::Threads, !pages),
    ])
}

fn every_room() -> Asked {
    Asked::Chat(Query::Channels {
        page: chat::PageRequest::default(),
    })
}

fn rooms_of(answer: Answer) -> Vec<ChannelInfo> {
    match answer {
        Answer::Rooms(rooms) => rooms.items,
        other => panic!("Channels answers the rooms, not {other:?}"),
    }
}

fn listed(rooms: chat::PageResponse<ChannelInfo>) -> chat::PageResponse<chat::ChannelInfo> {
    chat::PageResponse {
        height: rooms.height,
        items: rooms.items.into_iter().map(as_chat).collect(),
        next: rooms.next,
    }
}

fn as_chat(room: ChannelInfo) -> chat::ChannelInfo {
    chat::ChannelInfo {
        channel: room.channel,
        meta: room.meta,
    }
}

fn chat_reply(query: Asked) -> Answer {
    match query {
        Asked::Talk(conversations::Query::ReadCounts { places: rooms, .. }) => {
            let listed = rooms_of(chat_reply(every_room()));
            timeline_counts(rooms, |id| {
                (listed.iter())
                    .find(|info| info.channel.id == id)
                    .map_or(0, |info| info.head_seq)
            })
        }
        Asked::Chat(Query::Channels { .. }) => Answer::Rooms(page(vec![
            channel("general", "General", 3),
            channel("dm-7-8", "dm", 1),
            review_room(),
        ])),
        Asked::Talk(conversations::Query::Roots {
            at:
                conversations::Address {
                    resource: conversations::Resource { id: channel_id, .. },
                    ..
                },
            ..
        }) => Answer::Talk(conversations::Reply::Roots(page(
            if channel_id == "general" {
                vec![row(1, 7, "hello"), row(2, 8, "**hi** there")]
            } else {
                Vec::new()
            },
        ))),
        Asked::Talk(conversations::Query::MessagesAroundAt {
            at:
                conversations::Address {
                    resource: conversations::Resource { id: channel_id, .. },
                    ..
                },
            seq,
            ..
        }) => Answer::Talk(conversations::Reply::Messages(vec![MsgRow {
            root_key: ::chat::room(&channel_id).key(),
            ..row(seq, 8, "**hi** there")
        }])),
        Asked::Chat(Query::Members { .. }) => Answer::Chat(Reply::Members(page(Vec::new()))),
        Asked::Chat(Query::Member { .. }) => Answer::Chat(Reply::Member(None)),
        Asked::Talk(conversations::Query::Chosen { .. }) => {
            Answer::Talk(conversations::Reply::Chosen {
                listening: false,
                notices: None,
            })
        }
        Asked::Talk(conversations::Query::Thread { .. }) => {
            Answer::Talk(conversations::Reply::Thread {
                root: None,
                replies: page(Vec::new()),
            })
        }
        Asked::Talk(conversations::Query::TextSearch { text, .. }) => {
            assert_eq!(text, "hello");
            Answer::Talk(conversations::Reply::TextHits(page(vec![
                row(1, 7, "hello"),
                MsgRow {
                    root_key: ::chat::room("dm-7-8").key(),
                    ..row(1, 8, "hello")
                },
            ])))
        }
        Asked::Talk(conversations::Query::Reactors { seqs, .. }) => reactors(seqs),
        Asked::Talk(conversations::Query::Repliers { roots, .. }) => {
            Answer::Talk(conversations::Reply::Repliers(
                roots.into_iter().map(|root| (root, Vec::new())).collect(),
            ))
        }
        Asked::Talk(conversations::Query::InTimelineAt { .. }) => {
            Answer::Talk(conversations::Reply::InTimeline(Vec::new()))
        }
        Asked::Talk(conversations::Query::Listening { .. }) => {
            Answer::Talk(conversations::Reply::Listening(page(Vec::new())))
        }
        Asked::Talk(conversations::Query::Notices { .. }) => {
            Answer::Talk(conversations::Reply::Notices(page(Vec::new())))
        }
        Asked::Talk(conversations::Query::PostedIn { .. }) => {
            Answer::Talk(conversations::Reply::PostedIn(page(Vec::new())))
        }
        Asked::Chat(Query::Seated { channel_ids, .. }) => Answer::Chat(Reply::Seated(channel_ids)),
        Asked::Talk(conversations::Query::ChosenBy { accounts, .. }) => {
            Answer::Talk(conversations::Reply::ChosenBy(
                accounts
                    .into_iter()
                    .map(|account| conversations::AccountChoice {
                        account,
                        listening: false,
                        notices: None,
                    })
                    .collect(),
            ))
        }
        Asked::Talk(conversations::Query::Label { resource }) => {
            Answer::Talk(conversations::Reply::Label(Some(conversations::Label {
                title: format!("Page {}", resource.id),
                path: vec![resource.id],
            })))
        }
        Asked::Chat(Query::LinkPreviews(_)) => Answer::Chat(Reply::LinkPreviews(page(Vec::new()))),
        Asked::Talk(conversations::Query::Attached { .. }) => {
            Answer::Talk(conversations::Reply::Attached(None))
        }
        Asked::Chat(Query::Peer { .. }) => Answer::Chat(Reply::Peer(None)),
        query => ambient(query),
    }
}

// what every open room asks whatever the test is about: nothing saved, nobody answering, no
// emoji, nothing sealed, unless the test answers it itself
fn ambient(query: Asked) -> Answer {
    match query {
        Asked::Talk(conversations::Query::Saved { .. }) => {
            Answer::Talk(conversations::Reply::Saved(page(Vec::new())))
        }
        Asked::Talk(conversations::Query::SavedIn { .. }) => {
            Answer::Talk(conversations::Reply::SavedIn(page(Vec::new())))
        }
        Asked::Talk(conversations::Query::Busy { .. }) => {
            Answer::Talk(conversations::Reply::Busy(None))
        }
        Asked::Talk(conversations::Query::Emojis { .. }) => {
            Answer::Talk(conversations::Reply::Emojis(page(Vec::new())))
        }
        Asked::Talk(conversations::Query::Sealing { .. }) => {
            Answer::Talk(conversations::Reply::Sealing(Vec::new()))
        }
        Asked::Talk(conversations::Query::Group { .. }) => {
            Answer::Talk(conversations::Reply::Group(None))
        }
        Asked::Talk(conversations::Query::KeyPackages { devices, .. }) => {
            Answer::Talk(conversations::Reply::KeyPackages(
                devices.into_iter().map(|device| (device, None)).collect(),
            ))
        }
        query => panic!("unexpected chat query: {query:?}"),
    }
}

fn threaded(cx: &TestAppContext, head: u64, thread: impl Fn(u64) -> Option<u64> + 'static) {
    threaded_shown(cx, head, thread, |_| false);
}

fn threaded_shown(
    cx: &TestAppContext,
    head: u64,
    thread: impl Fn(u64) -> Option<u64> + 'static,
    in_timeline: impl Fn(u64) -> bool + 'static,
) {
    let message = move |seq: u64| MsgRow {
        thread: thread(seq),
        height: seq,
        ..row(seq, 7 + seq % 2, &format!("row {seq}"))
    };
    answer_threads(cx, head, message, in_timeline);
}

fn threaded_counting_replies(
    cx: &TestAppContext,
    head: u64,
    thread: impl Fn(u64) -> Option<u64> + 'static,
) {
    let message = move |seq: u64| MsgRow {
        thread: thread(seq),
        reply_count: (1..=head)
            .filter(|reply| thread(*reply) == Some(seq))
            .count() as u64,
        height: seq,
        ..row(seq, 7 + seq % 2, &format!("row {seq}"))
    };
    answer_threads(cx, head, message, |_| false);
}

fn answer_threads(
    cx: &TestAppContext,
    head: u64,
    message: impl Fn(u64) -> MsgRow + 'static,
    in_timeline: impl Fn(u64) -> bool + 'static,
) {
    answer_both(
        &cx.host(),
        rooms_alone(move |query| {
            Ok(match query {
                Asked::Chat(Query::Channels { .. }) => {
                    Answer::Rooms(page(vec![channel("general", "General", head)]))
                }
                Asked::Talk(conversations::Query::MessagesAroundAt { seq, page, .. }) => {
                    let half = page.limit() / 2;
                    let lo = seq.saturating_sub(half).max(1);
                    let hi = seq.saturating_add(half).min(head);
                    Answer::Talk(conversations::Reply::Messages(
                        (lo..=hi).map(&message).collect(),
                    ))
                }
                Asked::Talk(conversations::Query::Roots { .. }) => {
                    Answer::Talk(conversations::Reply::Roots(::chat::PageResponse {
                        height: 1,
                        items: (1..=head)
                            .map(&message)
                            .filter(|row| row.thread.is_none())
                            .collect(),
                        next: None,
                    }))
                }
                Asked::Talk(conversations::Query::Thread { root_seq, page, .. }) => {
                    let after = page.after.as_deref().map_or(root_seq, cursor_seq);
                    let mut replies = (after + 1..=head)
                        .map(&message)
                        .filter(|row| row.thread == Some(root_seq));
                    let items: Vec<MsgRow> = replies.by_ref().take(page.limit() as usize).collect();
                    let more = replies.next().is_some();
                    let next = items.last().filter(|_| more);
                    let general = room_key("general");
                    let next =
                        next.map(|row| conversations::replies_after(&general, root_seq, row.seq));
                    Answer::Talk(conversations::Reply::Thread {
                        root: Some(message(root_seq)),
                        replies: ::chat::PageResponse {
                            height: 1,
                            items,
                            next,
                        },
                    })
                }
                Asked::Chat(Query::Members { .. }) => {
                    Answer::Chat(Reply::Members(page(Vec::new())))
                }
                Asked::Talk(conversations::Query::InTimelineAt { seqs, .. }) => {
                    Answer::Talk(conversations::Reply::InTimeline(
                        seqs.into_iter().filter(|seq| in_timeline(*seq)).collect(),
                    ))
                }
                query => chat_reply(query),
            })
        }),
    );
}

fn cursor_seq(after: &[u8]) -> u64 {
    let tail: [u8; 8] = after[after.len() - 8..].try_into().expect("a chat cursor");
    u64::from_be_bytes(tail)
}

fn room_key(id: &str) -> String {
    ::chat::room(id).key()
}

fn listed_here(query: &conversations::Query) -> Result<(), view::host::Error> {
    let (after, bound) = match query {
        conversations::Query::Roots { at, page, .. } => {
            let Some(after) = page.after.as_deref() else {
                return Ok(());
            };
            let seq = cursor_seq(after);
            let bound = match at.thread() {
                None => conversations::roots_below(&at.root_key(), u64::MAX - seq),
                Some(root) => conversations::replies_after(&at.root_key(), root, seq),
            };
            (after, bound)
        }
        conversations::Query::Thread {
            resource,
            root_seq,
            page,
            ..
        } => {
            let Some(after) = page.after.as_deref() else {
                return Ok(());
            };
            let seq = cursor_seq(after);
            let bound = conversations::replies_after(&resource.key(), *root_seq, seq);
            (after, bound)
        }
        _ => return Ok(()),
    };
    match after == bound.as_slice() {
        true => Ok(()),
        false => Err(view::host::Error::new(
            ::program::code::STALE,
            "the cursor belongs to another listing",
        )),
    }
}

fn reach_first(cx: &mut TestAppContext, view: &Entity<Chat>) {
    cx.simulate_range("chat-message-list", 0..10);
    let sensor = view.read(|chat| crate::listing::first_row(chat, Pane::Timeline));
    cx.simulate_bounds(&sensor, (0., 0.), (400., 26.));
    cx.run_until_parked();
}

fn scrolled_to(view: &Entity<Chat>, pane: Pane) -> Option<usize> {
    view.read(|chat| {
        let drawn = chat.drawn(pane).borrow();
        let state = drawn
            .list
            .as_ref()
            .map(|(_, state)| state.logical_scroll_top());
        state.map(|top| top.item_ix)
    })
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

fn seat(cx: &mut TestAppContext) {
    cx.host().stream::<HostSession>().send(session());
    cx.host().stream::<HostVisible>().send(true);
    cx.run_until_parked();
}

fn unfolded(cx: &mut TestAppContext, id: &str) -> Option<String> {
    let unfold = format!("{id}-unfold");
    let shut = !matches!(cx.find(id), Some(wire::Node::Embed { .. }));
    if shut && cx.find(&unfold).is_some() {
        cx.simulate_click(&unfold);
        cx.run_until_parked();
    }
    match cx.find(id) {
        Some(wire::Node::Embed { link, .. }) => Some(link.clone()),
        _ => None,
    }
}

fn restored(cx: &TestAppContext) -> (TestAppContext, Entity<Chat>) {
    let bytes = cx.snapshot().unwrap();
    let mut restored = TestAppContext::new();
    configure(&mut restored);
    let view = restored.restore::<Chat>(&bytes).unwrap();
    restored.run_until_parked();
    (restored, view)
}

fn thread(cx: &mut TestAppContext, view: &Entity<Chat>, root: u64) {
    cx.update(view, |chat, _, cx| {
        cx.notify();
        chat.reply_in_thread(root, cx);
    });
    cx.run_until_parked();
}

fn edit(cx: &mut TestAppContext, view: &Entity<Chat>, seq: u64) {
    cx.update(view, |chat, window, cx| {
        cx.notify();
        chat.open_menu(Pane::Timeline, seq, 0, Mode::Editing, window, cx);
    });
    cx.run_until_parked();
}

fn opened() -> (TestAppContext, Entity<Chat>) {
    opened_with(|_| {})
}

pub(crate) fn home(cx: &mut TestAppContext, view: &Entity<Chat>) {
    cx.update(view, |chat, _, cx| {
        if chat.room.is_some() {
            chat.close_room();
            cx.notify();
        }
    });
    cx.run_until_parked();
}

fn opened_with(prepare: impl FnOnce(&mut TestAppContext)) -> (TestAppContext, Entity<Chat>) {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    prepare(&mut cx);
    let view = cx.open::<Chat>();
    cx.run_until_parked();
    assert!(
        !cx.has_text("Not connected"),
        "a session not handed yet is no verdict"
    );
    seat(&mut cx);
    assert!(cx.has_text("General"));
    assert!(cx.has_text("Channels"));
    assert!(
        cx.has_text("Review web#3"),
        "a program's room is listed as any room is"
    );
    let Some(wire::Node::Container(view::wire::ContainerNode {
        style,
        interactivity: Some(interactivity),
        ..
    })) = cx.find("chat-sidebar-channel-general")
    else {
        panic!("channel row is a native container");
    };
    let style = &cx.styles()[*style];
    assert!(style.size.width.is_some(), "channel rows fill the sidebar");
    assert_eq!(interactivity.role, Some(view::Role::ListBoxOption));
    assert!(
        interactivity.on_click.is_some(),
        "channel rows keep their route"
    );
    cx.simulate_click("chat-sidebar-channel-general");
    cx.run_until_parked();
    view.read(|chat| assert_eq!(chat.room.as_ref().unwrap().id, "general"));
    assert!(
        cx.find("chat-sidebar").is_none(),
        "a room's window draws the room alone"
    );
    (cx, view)
}

fn block(height: u64, keys: Vec<Vec<u8>>) -> Option<Change> {
    Some(Change { height, keys })
}

fn posted(channel: &str) -> Vec<Vec<u8>> {
    vec![
        conversations::tables::ROOTS.key(&(::chat::room(channel).key(), 0u64)),
        conversations::tables::HEADS.key(&::chat::room(channel).key()),
    ]
}

#[test]
fn a_block_whose_rereads_land_the_same_rows_draws_nothing() {
    let (mut cx, _) = opened();
    let changes = cx.host().stream::<Changes<::chat::Chat>>();
    let changes_talk = cx
        .host()
        .stream::<Changes<::conversations::Conversations>>();
    assert!(cx.has_text("hello"), "{:?}", cx.texts());
    let asked_both = |cx: &TestAppContext| {
        cx.host().requests::<Ask<::chat::Chat>>().len()
            + (cx.host().requests::<Ask<::conversations::Conversations>>()).len()
    };
    let (asked, renders) = (asked_both(&cx), cx.renders());
    changes_talk.send(block(4, posted("general")));
    let roster = chat::tables::MEMBERS.key(&("general".to_owned(), Principal::Account(9)));
    changes.send(block(4, vec![roster]));
    cx.run_until_parked();
    let reread = asked_both(&cx);
    assert!(
        reread >= asked + 3,
        "the list, the rows and the roster: {reread}"
    );
    assert_eq!(cx.renders(), renders, "the same rows drew nothing");
    let lists = |cx: &TestAppContext| {
        let asked = cx.host().requests::<Ask<Identity>>();
        let list = |query: &&identity::Query| matches!(query, identity::Query::List { .. });
        asked.iter().filter(list).count()
    };
    let listed = lists(&cx);
    let identity = cx.host().stream::<Changes<Identity>>();
    identity.send(block(5, vec![identity::tables::ACCOUNTS.key(&9u64)]));
    cx.run_until_parked();
    assert_eq!(
        lists(&cx),
        listed,
        "a block that wrote one account reads it alone"
    );
    let asked = cx.host().requests::<Ask<Identity>>();
    assert!(
        asked.contains(&identity::Query::Get { number: 9 }),
        "{asked:?}"
    );
    assert_eq!(cx.renders(), renders, "the same names drew nothing");
}

#[test]
fn a_block_re_reads_only_the_tables_it_wrote_to() {
    let (mut cx, _) = opened();
    let changes = cx.host().stream::<Changes<::chat::Chat>>();
    let changes_talk = cx
        .host()
        .stream::<Changes<::conversations::Conversations>>();
    let counts = |cx: &TestAppContext| {
        let asked = cx.host().requests::<Ask<::chat::Chat>>();
        let talked = cx.host().requests::<Ask<::conversations::Conversations>>();
        let count = |pick: fn(&Query) -> bool| asked.iter().filter(|query| pick(query)).count();
        let read = |pick: fn(&conversations::Query) -> bool| {
            talked.iter().filter(|query| pick(query)).count()
        };
        (
            count(|query| matches!(query, Query::Channels { .. })),
            count(|query| matches!(query, Query::Channel { .. })),
            read(|query| matches!(query, conversations::Query::Roots { .. })),
            count(|query| matches!(query, Query::Members { .. })),
            count(|query| matches!(query, Query::Member { .. })),
        )
    };
    let (list, room, rows, roster, seat) = counts(&cx);
    let seated = chat::tables::MEMBERS.key(&("general".to_owned(), Principal::Account(9)));
    changes.send(block(4, vec![seated]));
    cx.run_until_parked();
    assert_eq!(
        counts(&cx),
        (list, room, rows, roster, seat + 1),
        "a member seated reads that seat alone"
    );
    changes_talk.send(block(5, posted("general")));
    cx.run_until_parked();
    assert_eq!(
        counts(&cx),
        (list, room, rows + 1, roster, seat + 1),
        "a message posted"
    );
    let asked = cx.host().requests::<Ask<::conversations::Conversations>>();
    let general = conversations::Query::Heads {
        resources: vec![::chat::room("general")],
    };
    assert!(asked.contains(&general), "{asked:?}");
    changes.send(None);
    cx.run_until_parked();
    assert_eq!(
        counts(&cx),
        (list + 1, room, rows + 2, roster + 1, seat + 1),
        "a reopened link"
    );
}

#[test]
fn export_chat_screens() {
    let Some(out) = ::view::testing::screens("CHAT_SCREEN_EXPORT", "chat/fixtures") else {
        return;
    };
    let (cx, _view) = opened();
    std::fs::write(
        out.join("room-light.json"),
        serde_json::to_vec(&cx.whole_frame()).unwrap(),
    )
    .unwrap();
    let (width, height) = cx.viewport();
    let listed = serde_json::json!([{ "name": "room-light", "width": width as u32, "height": height as u32, "theme": "light" }]);
    std::fs::write(
        out.join("room-light-manifest.json"),
        serde_json::to_vec_pretty(&listed).unwrap(),
    )
    .unwrap();
}

impl crate::room_list::RoomList<'_> {
    fn ids(&self) -> Vec<String> {
        let channels = self.channels.iter().map(|info| info.channel.id.clone());
        channels
            .chain(self.dms.iter().map(|dm| dm.info.channel.id.clone()))
            .collect()
    }
}

fn person(number: u64, name: &str) -> chat::Profile {
    chat::Profile {
        number,
        name: name.into(),
        kind: chat::Kind::User,
    }
}

// j-131 message 15's table as it was typed, under a heading, then a fenced
// block: what the markdown screens show.
const TYPED_TABLE: &str = "## First macOS table
| footprint share (MiB) | idle | chat + 5 rooms | Δ |
|---|---|---|---|
| **total** (phys_footprint, matches Activity Monitor) | 104.8 | 151.3 | +46.5 |
| heap, dirty pages of the malloc regions | 30.9 | 60.6 | +29.7 |
| ↳ of which the allocator says is in use | 24.3 | 35.7 | +11.4 |
| GPU (OS regions: IOAccelerator + IOSurface), dirty | 54.0 | 63.5 | +9.5 |
| untagged anonymous (wasm memory), dirty | 1.4 | 8.4 | +7.0 |
| ↳ chat/1 view, linear memory resident | — | 7.2 | |
| notifiers | 0.5 | 0.5 | |
| pictures + rasters | 0.0 | 0.8 | |
The fix is one line, `#[cfg(all(test, target_os = \"linux\"))]`:
```rust
#[cfg(all(test, target_os = \"linux\"))]
fn with_center(x: u32) -> u32 { x * 2 } // dead on macOS
```";

pub(crate) fn ready<T>(value: T) -> Loadable<crate::stamped::Stamped<T>> {
    Loadable::Ready(value.into())
}
