//! The view against a fake host: every method it asks is answered here, and
//! each test drives the frame the way a person would.
use super::*;
use abi::open::Open;
use chat::{Op, PostPolicy, Principal, Query, Reply};
use messaging_trait::{Address, Block, Head, Hears, Message, Places, Resource, Which};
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
mod create;
mod deeplink;
mod delivered;
mod device;
mod dms;
mod door;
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
mod talks;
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

fn head_of(resource: &Resource) -> Option<u64> {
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

fn row(seq: u64, author: u64, text: &str) -> Message {
    Message {
        message_id: format!("m{seq}"),
        at: Address::of(::chat::room("general")),
        seq,
        blocks: vec![Block::paragraph(text)],
        ..Message::by(Principal::Account(author))
    }
}

/// Whoever keeps the network's conversations here, called as no program of ours is.
const TALKS: &str = "acme/talks";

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
        .handle::<view::methods::Query<calls_trait::Asked>>(|asked| Ok(huddles::held(asked, None)));
    cx.host().fills(calls_trait::NAME, Some(huddle::PROGRAM));
    cx.host().fills(messaging_trait::NAME, Some(TALKS));
    cx.host().handle::<Ask<programs_role::Contract>>(|_| {
        Err(view::host::Error::new("unsupported", "No preview query"))
    });
    cx.host()
        .handle::<view::methods::Query<hierarchy_trait::Asked>>(|asked| {
            Ok(folders::located(asked, |_| None))
        });
    let _ = cx.host().stand::<Identity>();
    let _ = cx.host().stand::<files::Files>();
    cx.host().handle::<Ask<files::Files>>(|asked| match asked {
        files::Query::ProgramPersonalOf { .. } => Ok(files::Reply::PersonalFolder(None)),
        query => panic!("unexpected files query: {query:?}"),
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
    identity_saying(query, |asked| identity_role::mock::held(accounts, asked))
}

/// Identity as whoever fills its role answers, and to the crates chat seals its rooms with, who ask
/// identity itself, that nobody has a device.
fn identity_saying(
    query: identity::Query,
    says: impl Fn(&identity_role::Query) -> Option<identity_role::Reply>,
) -> Result<identity::Reply, view::host::Error> {
    if let Some(reply) = reread(&query).and_then(|asked| says(&asked)) {
        return Ok(reread(&reply).expect("identity answers as its role does"));
    }
    Ok(match query {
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

fn reread<T: borsh::BorshDeserialize>(said: &impl borsh::BorshSerialize) -> Option<T> {
    borsh::from_slice(&borsh::to_vec(said).unwrap()).ok()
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
        .refuse::<view::methods::FrameAsk>("unheard", "no view embeds this one");
    cx.host()
        .refuse::<view::methods::NamedQuery>("unsupported", "No preview query");
    answer_both(&cx.host(), |query| Ok(chat_reply(query)));
    cx.host()
        .stream::<view::methods::WatchReadPlaces>()
        .hold(view::methods::ReadPlaces::default());
    let _ = cx.host().stream::<view::methods::WatchReadParts>();
    cx.host().handle::<view::methods::TellShown>(|_| Ok(()));
    cx.host()
        .handle::<Ask<ownership_role::Contract>>(|query| match query {
            ownership_role::Query::Rule { .. } => Ok(ownership_role::Reply::Rule(None)),
            query => panic!("unexpected ownership query: {query:?}"),
        });
    cx.host()
        .handle::<Submit<::chat::Chat>>(|_| Ok(view::testing::applied(Vec::new())));
    cx.host()
        .handle::<Submit<messaging_trait::Asked>>(|_| Ok(view::testing::applied(Vec::new())));
    cx.host()
        .handle::<Submit<::conversations::Conversations>>(|_| {
            Ok(view::testing::applied(Vec::new()))
        });
    cx.host().handle::<Ask<resource_trait::Asked>>(|asked| {
        Ok(called(asked, |resource| format!("Page {}", resource.id)))
    });
}

/// What a resource's own program answers for its name.
fn called(
    asked: resource_trait::Query,
    title: impl Fn(&Resource) -> String,
) -> resource_trait::Reply {
    use resource_trait::{Described, Label, Query, Reply, What};
    let Query::Describe {
        what: What::Object { kind, id, .. },
    } = asked
    else {
        panic!("unexpected question of a thing: {asked:?}");
    };
    let resource = Resource::new("ducktape-industries/pages", &kind, &id);
    let label = Label {
        title: title(&resource),
        path: vec![id],
    };
    Reply::Described(Some(Described {
        at: Address::of(resource),
        seq: None,
        label: Some(label),
    }))
}

fn a_policy(
    id: u64,
    owner: u64,
    name: &str,
    write: ownership_role::Writers,
) -> ownership_role::Policy {
    ownership_role::Policy {
        id,
        owner: ownership_role::Party::Account(owner),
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
    policy: ownership_role::Policy,
    policies: Vec<ownership_role::Policy>,
) {
    use ownership_role::{Of, Owned, Party, Query, Reply, Writers};
    let may = move |write: &Writers, account: u64| match write {
        Writers::Anyone => true,
        Writers::Owner => account == owner,
        Writers::Listed(parties) => (account == owner) | parties.contains(&Party::Account(account)),
    };
    cx.host()
        .handle::<Ask<ownership_role::Contract>>(move |query| {
            Ok(match query {
                Query::Rule {
                    of: Of::Item { key: asked, .. },
                    lets,
                } => {
                    let owned = Owned {
                        owner: Party::Account(owner),
                        policy: policy.id,
                        policy_owner: policy.owner.clone(),
                        name: policy.name.clone(),
                        write: policy.write.clone(),
                        retired: policy.retired,
                        revision: 1,
                        lets: (lets.into_iter())
                            .filter(|account| may(&policy.write, *account))
                            .collect(),
                    };
                    Reply::Rule((asked == key).then(|| Open::of(&owned)))
                }
                Query::Policies { .. } => Reply::Policies(page(policies.clone())),
                Query::GroupWith { .. } => Reply::GroupWith(None),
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
        .handle::<Submit<ownership_role::Contract>>(|_| Ok(view::testing::applied(Vec::new())));
}

/// Asked of chat; of whoever keeps what is said, by trait; and of `conversations` by the crates chat
/// seals its rooms with.
#[derive(Debug)]
pub(crate) enum Asked {
    Chat(Query),
    Talk(messaging_trait::Query),
    Sealed(conversations::Query),
}

#[derive(Debug)]
#[allow(clippy::large_enum_variant)]
pub(crate) enum Answer {
    Chat(Reply),
    Talk(messaging_trait::Reply),
    Sealed(conversations::Reply),
    Rooms(chat::PageResponse<ChannelInfo>),
    Channels(chat::PageResponse<ChannelInfo>),
}

pub(crate) fn answer_both(
    host: &view::testing::FakeHost,
    answer: impl FnMut(Asked) -> Result<Answer, view::host::Error> + 'static,
) {
    let answer = Rc::new(RefCell::new(answer));
    let chat = answer.clone();
    let talk = answer.clone();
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
            other => panic!("chat asked, another answered {other:?}"),
        }
    });
    host.handle::<Ask<messaging_trait::Asked>>(move |query| {
        match (talk.borrow_mut())(Asked::Talk(query))? {
            Answer::Talk(reply) => Ok(reply),
            other => panic!("messaging asked, another answered {other:?}"),
        }
    });
    host.handle::<Ask<::conversations::Conversations>>(move |query| {
        match (answer.borrow_mut())(Asked::Sealed(query))? {
            Answer::Sealed(reply) => Ok(reply),
            other => panic!("conversations asked, another answered {other:?}"),
        }
    });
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

/// Where somebody spoke among the places asked of: the newest message there and when it was said.
pub(crate) fn spoken(of: Places, in_each: impl Fn(&Resource) -> Option<(u64, u64)>) -> Answer {
    let Places::Spoken(asked) = of else {
        panic!("chat asks where somebody spoke, never {of:?}");
    };
    let heads = asked.into_iter().filter_map(|resource| {
        let (newest, said_at) = in_each(&resource)?;
        let head = Head {
            newest: Some(newest),
            said_at: Some(said_at),
            ..Head::at(Address::of(resource))
        };
        Some(head.into())
    });
    Answer::Talk(messaging_trait::Reply::Heads(page(heads.collect())))
}

/// The places each question of who spoke where named, in order.
fn spoken_asked(cx: &TestAppContext) -> Vec<Vec<Resource>> {
    let asked = cx.host().requests::<Ask<messaging_trait::Asked>>();
    let of = asked.into_iter().filter_map(|query| match query {
        messaging_trait::Query::Heads {
            of: Places::Spoken(places),
            ..
        } => Some(places),
        _ => None,
    });
    of.collect()
}

fn found(messages: Vec<Message>) -> Answer {
    Answer::Talk(messaging_trait::Reply::Found(page(messages)))
}

fn hearing(accounts: Vec<u64>, level: impl Fn(u64) -> Hears) -> Answer {
    let heard = accounts
        .into_iter()
        .map(|account| (account, level(account)));
    Answer::Talk(messaging_trait::Reply::Hearers(heard.collect()))
}

pub(crate) fn chat_reply(query: Asked) -> Answer {
    match query {
        Asked::Chat(Query::Rooms { .. }) => Answer::Rooms(page(vec![
            channel("general", "General", 3),
            channel("dm-7-8", "dm", 1),
            review_room(),
        ])),
        Asked::Chat(Query::Members { .. }) => Answer::Chat(Reply::Members(page(Vec::new()))),
        Asked::Chat(Query::Member { .. }) => Answer::Chat(Reply::Member(None)),
        Asked::Chat(Query::InRoom { .. }) => Answer::Chat(Reply::InRoom(Vec::new())),
        Asked::Talk(messaging_trait::Query::Find { text, .. }) => {
            assert_eq!(text, "hello");
            found(vec![
                row(1, 7, "hello"),
                Message {
                    at: Address::of(::chat::room("dm-7-8")),
                    ..row(1, 8, "hello")
                },
            ])
        }
        Asked::Talk(messaging_trait::Query::Hearers {
            which: Which::These(accounts),
            ..
        }) => hearing(accounts, |_| Hears::Unchosen),
        Asked::Chat(Query::LinkPreviews(_)) => Answer::Chat(Reply::LinkPreviews(page(Vec::new()))),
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

// what every open room asks whatever the test is about: nobody answering and nothing sealed, unless
// the test answers it itself
fn ambient(query: Asked) -> Answer {
    match query {
        Asked::Talk(messaging_trait::Query::Heads { of, .. }) => {
            spoken(of, |resource| Some((head_of(resource)?, 0)))
        }
        Asked::Chat(Query::MemberCounts { channel_ids }) => {
            Answer::Chat(Reply::MemberCounts(vec![0; channel_ids.len()]))
        }
        Asked::Chat(Query::SealedOnly { id, .. }) => {
            let with_the_agent = ::chat::dm_peers(&id).is_some_and(|(_, other)| other == 8);
            Answer::Chat(Reply::SealedOnly(!with_the_agent))
        }
        Asked::Chat(Query::NewcomersRoom) => Answer::Chat(Reply::NewcomersRoom(None)),
        Asked::Sealed(conversations::Query::Sealing { .. }) => {
            Answer::Sealed(conversations::Reply::Sealing(Vec::new()))
        }
        Asked::Sealed(
            conversations::Query::Group { .. } | conversations::Query::GroupThere { .. },
        ) => Answer::Sealed(conversations::Reply::Group(None)),
        Asked::Sealed(conversations::Query::Across { .. }) => {
            Answer::Sealed(conversations::Reply::Across(None))
        }
        Asked::Sealed(conversations::Query::Renamed { .. }) => {
            Answer::Sealed(conversations::Reply::Renamed(page(Vec::new())))
        }
        Asked::Sealed(conversations::Query::KeyPackages { devices, .. }) => {
            Answer::Sealed(conversations::Reply::KeyPackages(
                devices.into_iter().map(|device| (device, None)).collect(),
            ))
        }
        query => panic!("unexpected chat query: {query:?}"),
    }
}

/// One room there is, General, whose newest message is `head`.
fn general_alone(cx: &TestAppContext, head: u64) {
    answer_both(&cx.host(), move |query| {
        Ok(match query {
            Asked::Chat(Query::Rooms { .. }) => {
                Answer::Rooms(page(vec![channel("general", "General", head)]))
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
