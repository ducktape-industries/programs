//! The view against a fake host: every method it asks is answered here, and
//! each test drives the frame the way a person would.
use super::*;
use chat::{Op, PostPolicy, Principal, Query, Reply};
use conversations::MsgRow;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use view::Loadable;
use view::testing::TestAppContext;
use view::wire;
use view::{Entity, StyleRefinement, Styled};

use identity::Identity;
use view::methods::Query as Ask;
use view::methods::{HostSession, HostVisible, Session, Submit};

mod across;
mod agents;
mod archived;
mod arrivals;
mod back;
mod channel_meta;
mod deeplink;
mod delivered;
mod device;
mod dms;
mod faces;
mod filters;
mod folders;
mod folds;
mod frame;
mod framed;
mod full_width;
mod heard;
mod held;
mod huddles;
mod inbox;
mod joining;
mod korean;
mod list;
mod newcomer;
mod notices;
mod phone;
mod placeholders;
mod places;
mod policies;
mod pond;
mod revoked;
mod room;
mod room_menus;
mod rooms_board;
mod rules;
mod seals;
mod search;
mod seeded;
mod seen;
mod topics;
mod two_writers;
mod widgets;

// The rows a pane `height` tall shows, counted from the row height as `Chat::screenful` does.

pub(crate) fn page<T>(items: Vec<T>) -> ::chat::PageResponse<T> {
    ::chat::PageResponse {
        height: 1,
        items,
        next: None,
    }
}

thread_local! {
    static HEADS: RefCell<BTreeMap<String, u64>> = const { RefCell::new(BTreeMap::new()) };
}

fn head_of(resource: &conversations::Resource) -> Option<u64> {
    HEADS.with_borrow(|heads| heads.get(&resource.id).copied())
}

pub(crate) fn channel(id: &str, name: &str, head_seq: u64) -> ChannelInfo {
    HEADS.with_borrow_mut(|heads| match head_seq {
        0 => heads.remove(id),
        _ => heads.insert(id.to_owned(), head_seq),
    });
    ChannelInfo {
        channel: ::chat::ChannelRow {
            id: id.into(),
            name: name.into(),
            created_at: 0,
            post_policy: PostPolicy::Open,
            owner: Principal::Account(7),
            archived: false,
        },
        meta: Default::default(),
        seated: true,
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

const MINTED: &str = "channel-07070707070707070707070707070707";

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
    // an app that holds no member yet: nothing seals
    cx.host()
        .refuse::<view::methods::KeyMls>("unknown_request", "unknown request `key.mls`");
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
    cx.host()
        .handle::<view::methods::Query<hierarchy::Hierarchy>>(|asked| match asked {
            hierarchy::Query::Trails { addresses } => Ok(hierarchy::Reply::Trails(
                addresses
                    .into_iter()
                    .map(|address| (address, None))
                    .collect(),
            )),
            _ => panic!("unexpected hierarchy question"),
        });
    let _ = cx.host().stand::<harness::Harness>();
    let _ = cx.host().stand::<Identity>();
    let _ = cx.host().stand::<files::Files>();
    cx.host().handle::<Ask<files::Files>>(|asked| match asked {
        files::Query::ProgramPersonalOf { .. } => Ok(files::Reply::PersonalFolder(None)),
        query => panic!("unexpected files query: {query:?}"),
    });
    cx.host()
        .handle::<view::methods::Query<harness::Harness>>(|asked| match asked {
            harness::Query::PostDetails { .. } => {
                Ok(harness::Reply::PostDetails(harness::PageResponse {
                    height: 0,
                    items: vec![],
                    next: None,
                }))
            }
            harness::Query::Marks { .. } => Ok(harness::Reply::Marks(harness::PageResponse {
                height: 0,
                items: vec![],
                next: None,
            })),
            harness::Query::Drafts { .. } => Ok(harness::Reply::Drafts(vec![])),
            _ => panic!("unexpected harness question"),
        });

    knowing(cx, roster());
}

fn knowing(cx: &TestAppContext, roster: impl IntoIterator<Item = identity::Account>) {
    let roster: Vec<identity::Account> = roster.into_iter().collect();
    cx.host()
        .handle::<Ask<Identity>>(move |query| known(&roster, query));
}

fn known(
    accounts: &[identity::Account],
    query: identity::Query,
) -> Result<identity::Reply, view::host::Error> {
    if let Some(reply) = identity::mock::held(accounts, &query) {
        return Ok(reply);
    }
    Ok(match query {
        identity::Query::Answers { .. } => identity::Reply::Answers(None),
        identity::Query::Device { .. } => identity::Reply::Device(None),
        identity::Query::Devices { .. } => identity::Reply::Devices(page(Vec::new())),
        identity::Query::DeviceEntry { .. } => identity::Reply::Device(None),
        identity::Query::DeviceEntries { .. } => identity::Reply::Devices(page(Vec::new())),
        identity::Query::Generation { .. } => {
            return Err(view::host::Error::new(
                "unsupported",
                "this network keeps no device generations",
            ));
        }
        query => panic!("unexpected identity query: {query:?}"),
    })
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

pub(crate) fn configure(cx: &mut TestAppContext) {
    quiet_methods(cx);
    cx.host().handle::<view::methods::FrameAnswer>(|_| Ok(()));
    cx.host()
        .refuse::<view::methods::NamedQuery>("unsupported", "No preview query");
    answer_both(&cx.host(), |query| Ok(chat_reply(query)));
    cx.host()
        .stream::<view::methods::WatchReadPlaces>()
        .hold(view::methods::ReadPlaces::default());
    let _ = cx.host().stream::<view::methods::WatchReadParts>();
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
            ownership::Query::Admits {
                policy: asked,
                account,
            } => {
                let admits = |policy: &ownership::Policy| match &policy.write {
                    ownership::Writers::Anyone => true,
                    ownership::Writers::Owner => false,
                    ownership::Writers::Listed(parties) => {
                        parties.contains(&ownership::Party::Account(account))
                    }
                };
                ownership::Reply::Admits(
                    (asked == policy.id).then_some(&policy).is_some_and(admits),
                )
            }
            ownership::Query::Linked { .. } => ownership::Reply::Linked(page(Vec::new())),
            ownership::Query::SwitchedInto { .. } => {
                ownership::Reply::SwitchedInto(ownership::PageRows {
                    items: Vec::new(),
                    next: None,
                })
            }
            ownership::Query::Group { .. } => ownership::Reply::Group(None),
            query => panic!("unexpected ownership query: {query:?}"),
        })
    });
    let gone = account(chat::Profile {
        kind: chat::Kind::Program {
            script: None,
            manager: 7,
            category: chat::Category::Agent,
            standing: chat::Standing::Revoked,
        },
        ..person(11, "gone")
    });
    knowing(cx, roster().into_iter().chain([gone]));
    cx.host()
        .handle::<Submit<ownership::Ownership>>(|_| Ok(view::testing::applied(Vec::new())));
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
    Channels(chat::PageResponse<ChannelInfo>),
}

pub(crate) fn answer_both(
    host: &view::testing::FakeHost,
    answer: impl FnMut(Asked) -> Result<Answer, view::host::Error> + 'static,
) {
    let answer = Rc::new(RefCell::new(answer));
    let chat = answer.clone();
    host.handle::<Ask<::chat::Chat>>(move |query| {
        if let Query::RoomsOf { ids, .. } = &query {
            let mut rooms = rooms_of((chat.borrow_mut())(every_room())?);
            rooms.retain(|room| ids.contains(&room.channel.id));
            return Ok(Reply::RoomsOf(rooms.into_iter().map(as_chat).collect()));
        }
        if let Query::Channel { channel_id } = &query {
            let rooms = rooms_of((chat.borrow_mut())(every_room())?);
            let mut room = (rooms.into_iter()).filter(|room| room.channel.id == *channel_id);
            return Ok(Reply::Channel(room.next().map(|room| as_chat(room).info)));
        }
        match (chat.borrow_mut())(Asked::Chat(query))? {
            Answer::Chat(reply) => Ok(reply),
            Answer::Rooms(rooms) => Ok(Reply::Rooms(rooms.map(as_chat))),
            Answer::Channels(rooms) => Ok(Reply::Channels(rooms.map(|room| as_chat(room).info))),
            Answer::Talk(reply) => panic!("chat asked, conversations answered {reply:?}"),
        }
    });
    host.handle::<Ask<::conversations::Conversations>>(move |query| {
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
    Asked::Chat(Query::Rooms {
        reader: None,
        page: chat::PageRequest::default(),
        heads: false,
    })
}

fn rooms_of(answer: Answer) -> Vec<ChannelInfo> {
    match answer {
        Answer::Rooms(rooms) => rooms.items,
        other => panic!("Rooms answers the rooms, not {other:?}"),
    }
}

fn as_chat(room: ChannelInfo) -> chat::Room {
    chat::Room {
        info: chat::ChannelInfo {
            channel: room.channel,
            meta: room.meta,
        },
        head: None,
        seated: room.seated,
    }
}

pub(crate) fn chat_reply(query: Asked) -> Answer {
    match query {
        Asked::Chat(Query::Rooms { .. }) => Answer::Rooms(page(vec![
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
        Asked::Chat(Query::InRoom { .. }) => Answer::Chat(Reply::InRoom(Vec::new())),
        Asked::Talk(conversations::Query::Chosen { .. }) => {
            Answer::Talk(conversations::Reply::Chosen {
                listening: false,
                notices: None,
            })
        }
        Asked::Talk(conversations::Query::RepliesBetween { .. }) => {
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

fn keys_in(cx: &TestAppContext, key: &str) -> Vec<String> {
    fn gather(node: &wire::Node, keys: &mut Vec<String>) {
        keys.extend(node.key().map(str::to_owned));
        for child in node.children() {
            gather(child, keys);
        }
    }
    let mut keys = Vec::new();
    gather(cx.node(key), &mut keys);
    keys
}

fn seated(number: u64) -> ::chat::MemberRow {
    ::chat::MemberRow {
        principal: Principal::Account(number),
        height: 1,
        time: 1,
    }
}

fn seating(cx: &TestAppContext, numbers: &'static [u64]) {
    answer_both(&cx.host(), move |query| {
        Ok(match query {
            Asked::Chat(Query::Members { .. }) => {
                let rows = numbers.iter().copied().map(seated).collect();
                Answer::Chat(Reply::Members(page(rows)))
            }
            query => chat_reply(query),
        })
    });
}

// what every open room asks whatever the test is about: nothing saved, nobody answering, no
// emoji, nothing sealed, unless the test answers it itself
fn ambient(query: Asked) -> Answer {
    match query {
        Asked::Talk(conversations::Query::Saved { .. }) => {
            Answer::Talk(conversations::Reply::Saved(page(Vec::new())))
        }
        Asked::Talk(conversations::Query::SpokenAt { resources }) => {
            let spoken = (resources.into_iter())
                .filter(|resource| head_of(resource).is_some())
                .map(|resource| (resource, 0));
            Answer::Talk(conversations::Reply::SpokenAt(spoken.collect()))
        }
        Asked::Talk(conversations::Query::Heads { resources }) => {
            let heads = (resources.into_iter())
                .filter_map(|resource| head_of(&resource).map(|head| (resource, head)));
            Answer::Talk(conversations::Reply::Heads(heads.collect()))
        }
        Asked::Chat(Query::MemberCounts { channel_ids }) => {
            Answer::Chat(Reply::MemberCounts(vec![0; channel_ids.len()]))
        }
        Asked::Chat(Query::SealedOnly { id, .. }) => {
            let with_the_agent = ::chat::dm_peers(&id).is_some_and(|(_, other)| other == 8);
            Answer::Chat(Reply::SealedOnly(!with_the_agent))
        }
        Asked::Chat(Query::NewcomersRoom) => Answer::Chat(Reply::NewcomersRoom(None)),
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
        Asked::Talk(
            conversations::Query::Group { .. } | conversations::Query::GroupThere { .. },
        ) => Answer::Talk(conversations::Reply::Group(None)),
        Asked::Talk(conversations::Query::Across { .. }) => {
            Answer::Talk(conversations::Reply::Across(None))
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

fn answer_threads(
    cx: &TestAppContext,
    head: u64,
    message: impl Fn(u64) -> MsgRow + 'static,
    in_timeline: impl Fn(u64) -> bool + 'static,
) {
    answer_both(&cx.host(), move |query| {
        Ok(match query {
            Asked::Chat(Query::Rooms { .. }) => {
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
            Asked::Talk(conversations::Query::RepliesBetween {
                root_seq,
                from,
                before,
                page,
                ..
            }) => {
                let newest = before.map_or(head, |before| before - 1);
                let mut replies = (from.max(root_seq + 1)..=newest)
                    .rev()
                    .map(&message)
                    .filter(|row| row.thread == Some(root_seq));
                let items: Vec<MsgRow> = replies.by_ref().take(page.limit() as usize).collect();
                let more = replies.next().is_some();
                Answer::Talk(conversations::Reply::Thread {
                    root: Some(message(root_seq)),
                    replies: ::chat::PageResponse {
                        height: 1,
                        items,
                        next: more.then(Vec::new),
                    },
                })
            }
            Asked::Chat(Query::Members { .. }) => Answer::Chat(Reply::Members(page(Vec::new()))),
            Asked::Talk(conversations::Query::InTimelineAt { seqs, .. }) => {
                Answer::Talk(conversations::Reply::InTimeline(
                    seqs.into_iter().filter(|seq| in_timeline(*seq)).collect(),
                ))
            }
            query => chat_reply(query),
        })
    });
}

pub(crate) fn session() -> Session {
    Session {
        signer: "0102".into(),
        account: Some(7),
        connected: true,
        chain_id: "testnet#0a1b2c3d".into(),
        ..Session::default()
    }
}

pub(crate) fn seat(cx: &mut TestAppContext) {
    cx.host().stream::<HostSession>().send(session());
    cx.host().stream::<HostVisible>().send(true);
    cx.run_until_parked();
}

fn restored(cx: &TestAppContext) -> (TestAppContext, Entity<Chat>) {
    let bytes = cx.snapshot().unwrap();
    let mut restored = TestAppContext::new();
    configure(&mut restored);
    let view = restored.restore::<Chat>(&bytes).unwrap();
    restored.run_until_parked();
    (restored, view)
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

fn beside(cx: &mut TestAppContext, view: &Entity<Chat>) -> Option<u64> {
    cx.update(view, |chat, _, cx| chat.thread_beside(cx))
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
