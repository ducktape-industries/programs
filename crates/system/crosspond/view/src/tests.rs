//! Crosspond on a fake host: a network that asks, one that is connected and ones that are not, answered by
//! whoever holds this network's links or by a vote, and what is on its way to each.
use std::cell::RefCell;
use std::rc::Rc;

use ::program::preview::LinkAction;
use crosspond_contract::{
    Allows, Answer, Asked, Connecting, Coordinators, Decision, Holder, Link, Op, Packet,
    Query as Ask, Reaching, Reply, RoleFrom, Stage, Status, Tie, Unlinked, Usable,
};
use ducklink::{Brings, ChainId, Computer, Lets, NetworkLink};
use forge_sync_contract::{Mirror, Sharing, Syncing, Wish};
use setting_view::testing::{self, READER, Votes, asked, has_none, hears, press, reads};
use validators_role::{Motion, PageResponse};
use view::methods::{Call, ClipboardWrite, Head, HostRoute, LinkVisit, NamedSubmit, Query};
use view::testing::{TestAppContext, applied};

use super::*;
use crate::reads::{MESSAGES, REPOSITORIES};

mod asking;
mod connected;
mod connecting;
mod door;
mod moves;
mod switch;
mod way;

const HOME: NetworkId = [0x72; 32];
const HARBOR: NetworkId = [0x5b; 32];
const COVE: NetworkId = [0x6c; 32];
const OVER: LinkId = 3;
const RELEASE: &str = "crosspond/release";
const NOTICES: &str = "push";
const LOGO: &str = "crosspond/profile";
/// Somebody who holds the links here and does not read this page.
const KEEPER: u64 = 40;
const TIP: u64 = 4200;
const DESKTOP: (f32, f32) = (1440., 900.);
const PHONE: (f32, f32) = (390., 844.);
/// The program that keeps what people are asked to approve.
const APPROVALS: &str = "acme/approvals";
/// The program that shows what runs here, and on which computers.
const SOFTWARE: &str = "acme/software";

struct World {
    position: Position,
    address: Option<String>,
    holder: Holder,
    networks: Vec<Connection>,
    kept_out: Vec<(NetworkId, String)>,
    /// Whether the apps here answer what they give a network, as an older one does not.
    has_apps: bool,
    sharing: Sharing,
    /// Whether a computer here sends what is shared.
    sends: bool,
    mirrors: Vec<Mirror>,
    writes_directly: bool,
    room: bool,
    repos: Vec<String>,
    /// The packets of this network that have not left, by their newest.
    newest_owed: u64,
    refuses_the_queue: bool,
    refuses_a_network: bool,
    chat: Chatting,
}

/// How the channel with harbor stands, which the founding offered, and what crosspond offers from the link
/// to the switch for it.
#[derive(Clone, Default)]
struct Chatting {
    decided: bool,
    reaching: Option<Reaching>,
    /// Whether a link to it is open that its other end has not confirmed yet.
    is_half_open: bool,
    offers: Vec<LinkAction>,
}

impl Chatting {
    fn is_linked(&self, networks: &[Connection]) -> bool {
        let mut networks = networks.iter();
        self.is_half_open || networks.any(|found| found.network == HARBOR && found.link.is_some())
    }
}

type Net = Rc<RefCell<World>>;

/// A network whose links the reader holds.
fn world(networks: Vec<Connection>) -> World {
    World {
        position: Position::Ask,
        address: Some(link_to("wasabi", HOME, Lets::OwnDevice, 1)),
        holder: Holder::Account(READER),
        networks,
        kept_out: Vec::new(),
        has_apps: true,
        sharing: Sharing {
            repos: Shared::These(Vec::new()),
            wish: None,
            declined: false,
        },
        sends: true,
        mirrors: Vec::new(),
        writes_directly: false,
        room: false,
        repos: vec!["programs".into(), "core".into()],
        newest_owed: 1,
        refuses_the_queue: false,
        refuses_a_network: false,
        chat: Chatting::default(),
    }
}

fn link_to(label: &str, network: NetworkId, lets: Lets, computers: usize) -> String {
    let computer = Computer {
        key: vec![1; 32],
        at: vec!["203.0.113.7:4200".into()],
    };
    let link = NetworkLink {
        network: ChainId {
            label: label.into(),
            salt: network[..4].to_vec(),
        },
        brings: Some(Brings {
            lets,
            genesis: network,
            set: [2; 16],
            introducers: Vec::new(),
            computers: vec![computer; computers],
        }),
    };
    link.to_string()
}

fn usable() -> Vec<Usable> {
    let app = |role: &str, title: &str| Usable {
        role: role.into(),
        title: title.into(),
        says: format!("What {title} gives."),
        one_sided: role == NOTICES,
        from_all: role == LOGO,
    };
    vec![
        app(LOGO, "Logo"),
        app(REPOSITORIES, "Repositories"),
        app(MESSAGES, "Messages"),
        app(RELEASE, "App updates"),
        app(NOTICES, "Phone notifications"),
    ]
}

fn allows(roles: &[&str]) -> Allows {
    let mut allows = Allows::default();
    for role in roles {
        allows.say(role, Answer::Named);
    }
    allows
}

fn apart(network: NetworkId, name: &str) -> Connection {
    Connection {
        network,
        name: name.into(),
        called: None,
        link: None,
        ours: Allows::default(),
        theirs: None,
        asks: None,
        connecting: None,
        stuck: None,
    }
}

fn asks(number: u64, roles: &[&str], why: Option<&str>) -> Option<Asked> {
    Some(Asked {
        asked: number,
        roles: roles.iter().map(|role| (*role).to_owned()).collect(),
        why: why.map(str::to_owned),
        since: TIP * 1000,
        approval: None,
    })
}

/// harbor, which asks to connect.
fn stranger(roles: &[&str]) -> Connection {
    Connection {
        asks: asks(7, roles, Some("We build the harbor app on yours.")),
        ..apart(HARBOR, "harbor")
    }
}

/// harbor, connected, with what is on here and what is on there.
fn harbor(ours: &[&str], theirs: &[&str]) -> Connection {
    Connection {
        link: Some(OVER),
        ours: allows(ours),
        theirs: Some(allows(theirs)),
        ..apart(HARBOR, "harbor")
    }
}

fn trying(stage: Stage) -> Connection {
    let connecting = Connecting {
        name: "harbor".into(),
        relays: Vec::new(),
        meeting: Coordinators::default(),
        set: [2; 16],
        attempt: 1,
        since: 0,
        stage,
    };
    Connection {
        connecting: Some(connecting),
        ours: allows(&[MESSAGES]),
        ..apart(HARBOR, "harbor")
    }
}

fn owed(seq: u64) -> Packet {
    Packet {
        source: 1,
        destination: OVER,
        seq,
        from: 17,
        name: "chief".into(),
        via: Some("chat".into()),
        port: "chat".into(),
        op: vec![0; 74],
        sent: TIP * 1000 - 3_600_000,
        deadline: None,
    }
}

fn row_of(network: &Connection) -> Link {
    Link {
        network: network.network,
        peer: Some(1),
        name: network.name.clone(),
        epoch_length: 64,
        trusted: 12_026,
        header: Some(769_666),
        next_in: 2,
        next_out: 8,
        refused: network.stuck.clone(),
        closed: false,
        validators: Vec::new(),
    }
}

fn a_page<T: Clone>(
    every: Vec<T>,
    id: impl Fn(&T) -> NetworkId,
    (after, limit): (Option<NetworkId>, Option<u32>),
) -> (Vec<T>, Option<NetworkId>) {
    let most = limit.unwrap_or(crosspond_contract::MAX_PAGE) as usize;
    let mut rest = every;
    rest.sort_by_key(&id);
    rest.retain(|item| after.is_none_or(|after| id(item) > after));
    let goes_on = rest.len() > most;
    rest.truncate(most);
    let next = rest.last().filter(|_| goes_on).map(id);
    (rest, next)
}

impl World {
    fn of(&self, strangers: bool) -> Vec<Connection> {
        let networks = self.networks.iter();
        let of = networks.filter(|network| asks_to_connect(network) == strangers);
        let mut of: Vec<_> = of.cloned().collect();
        of.sort_by_key(|network| network.network);
        of
    }

    fn crosspond(&self, ask: Ask) -> Result<Reply, Error> {
        let by_network = |network: &Connection| network.network;
        Ok(match ask {
            Ask::Home => Reply::Home(HOME),
            Ask::Position => Reply::Position(self.position.clone()),
            Ask::Address => Reply::Address(self.address.clone()),
            Ask::Usable => Reply::Usable(usable()),
            Ask::Holder => Reply::Holder(self.holder.clone()),
            Ask::Connections { after, limit } => {
                let (connections, next) = a_page(self.of(false), by_network, (after, limit));
                Reply::Connections { connections, next }
            }
            Ask::Asking { after, limit } => {
                let mut asking = self.networks.clone();
                asking.retain(|network| network.asks.is_some());
                let (connections, next) = a_page(asking, by_network, (after, limit));
                Reply::Connections { connections, next }
            }
            Ask::KeptOut { after, limit } => {
                let kept_out = self.kept_out.clone();
                let (networks, next) = a_page(kept_out, |(id, _)| *id, (after, limit));
                Reply::KeptOut { networks, next }
            }
            Ask::Connection { .. } if self.refuses_a_network => {
                return Err(Error::new("unavailable", "no answer here"));
            }
            Ask::Connection { network } => {
                let mut networks = self.networks.iter();
                let found = networks.find(|found| found.network == network);
                Reply::Connection(found.cloned().map(Box::new))
            }
            Ask::RoleFrom { network, role } => {
                assert_eq!(role, MESSAGES);
                let mut networks = self.networks.iter();
                let found = networks.find(|found| found.network == network);
                let is_harbor = network == HARBOR;
                let decided = is_harbor & self.chat.decided;
                Reply::RoleFrom(RoleFrom {
                    open: found.and_then(|found| found.link).filter(|_| decided),
                    decided,
                })
            }
            Ask::LinkedWith { network } => {
                let mut networks = self.networks.iter();
                let found = networks.find(|found| found.network == network);
                Reply::LinkedWith(found.map(|found| Tie { open: found.link }))
            }
            Ask::Reaching { network } => {
                let reaching = self.chat.reaching.clone();
                Reply::Reaching(reaching.filter(|_| network == HARBOR))
            }
            Ask::Unlinked { network } => {
                let reaching = self.chat.reaching.clone();
                let harbor = Unlinked {
                    name: "harbor".into(),
                    why: reaching.and_then(|reaching| reaching.why),
                };
                let is_offered = network == HARBOR && !self.chat.is_linked(&self.networks);
                Reply::Unlinked(is_offered.then(|| abi::open::Open::of(&harbor)))
            }
            Ask::LinkPreviews(ask) => {
                let harbor = abi::hex(&HARBOR);
                let labelled = ask.paths.into_iter().map(|path| {
                    let is_harbor = path.get(1) == Some(&harbor);
                    (path, is_harbor.then(|| "Chat with harbor".to_owned()))
                });
                Reply::LinkPreviews(PageResponse {
                    height: TIP,
                    items: labelled.collect(),
                    next: None,
                })
            }
            Ask::LinkActions { reader, .. } => {
                assert_eq!(reader, READER);
                Reply::LinkActions(self.chat.offers.clone())
            }
            Ask::Link { link } => {
                let mut networks = self.networks.iter();
                let found = networks.find(|found| found.link == Some(link));
                Reply::Link(found.map(row_of))
            }
            Ask::Outbound { .. } if self.refuses_the_queue => {
                return Err(Error::new("unavailable", "no queue here"));
            }
            Ask::Outbound { .. } => {
                let page = crosspond_contract::MAX_PAGE as usize;
                let every: Vec<_> = (2..=self.newest_owed).map(owed).collect();
                let next = every.get(page).map(|past| past.seq - 1);
                let packets = every.into_iter().take(page).collect();
                Reply::Outbound { packets, next }
            }
            Ask::Receipted { .. } => Reply::Receipted {
                receipts: Vec::new(),
                next: None,
            },
            Ask::Status { .. } => Reply::Status(Some(Status::Pending)),
            other => panic!("the page asks crosspond nothing else: {other:?}"),
        })
    }

    fn copying(&self, ask: forge_sync_contract::Query) -> forge_sync_contract::Reply {
        use forge_sync_contract::{Query as Ask, Reply};
        match ask {
            Ask::Sharing { .. } => Reply::Sharing(self.sharing.clone()),
            Ask::Mirrors { .. } => Reply::Mirrors(PageResponse {
                height: TIP,
                items: self.mirrors.clone(),
                next: None,
            }),
            other => panic!("the page asks for copies nothing else: {other:?}"),
        }
    }

    fn halo(&self, ask: halo_role::Query) -> halo_role::Reply {
        use halo_role::{Open, Placement, Query as Ask, Reply, Working};
        let Ask::Slots { program, .. } = ask else {
            panic!("the page asks for computers nothing else: {ask:?}");
        };
        assert_eq!(program, forge_sync_contract::PROGRAM);
        let on = Working {
            placement: Placement {
                id: 1,
                node: vec![1; 32],
                program,
                code: abi::BlobId::Sha256([1; 32]),
                grants: Vec::new(),
                folder: None,
                by: READER,
                since: 1,
            },
            terms: Default::default(),
        };
        Reply::Slots {
            slots: self.sends.then(|| Open::of(&on)).into_iter().collect(),
            next: None,
        }
    }

    fn chat(&self, ask: chat_contract::Query) -> chat_contract::Reply {
        use chat_contract::{ChannelInfo, ChannelRow, PostPolicy, Principal, Query as Ask, Reply};
        match ask {
            Ask::WritesDirectly { .. } => Reply::WritesDirectly(self.writes_directly),
            Ask::Channel { channel_id } => Reply::Channel(self.room.then(|| ChannelInfo {
                channel: ChannelRow {
                    id: channel_id,
                    name: "harbor".into(),
                    created_at: 0,
                    post_policy: PostPolicy::Open,
                    owner: Principal::Account(READER),
                    archived: false,
                },
                meta: Default::default(),
            })),
            other => panic!("the page asks chat nothing else: {other:?}"),
        }
    }

    fn forge(&self, ask: forge_contract::Query) -> forge_contract::Reply {
        use abi::HashKind;
        use forge_contract::{Principal, Query as Ask, Reply, Repo, RepoInfo};
        let Ask::Repos { .. } = ask else {
            panic!("the page asks forge nothing else: {ask:?}");
        };
        let repos = self.repos.iter().map(|name| RepoInfo {
            name: name.clone(),
            repo: Repo {
                hash: HashKind::Sha256,
                owner: Principal::Account(READER),
                settings: Default::default(),
                refs_count: 1,
                last_activity: 0,
            },
        });
        Reply::Repos {
            height: TIP,
            page: PageResponse {
                height: TIP,
                items: repos.collect(),
                next: None,
            },
        }
    }
}

fn answers(cx: &TestAppContext, net: &Net) {
    let world = net.clone();
    cx.host()
        .handle::<Query<crosspond_contract::Contract>>(move |ask| world.borrow().crosspond(ask));
    let world = net.clone();
    cx.host()
        .handle::<Query<forge_sync_contract::Contract>>(move |ask| Ok(world.borrow().copying(ask)));
    let world = net.clone();
    cx.host()
        .handle::<Query<halo_role::Contract>>(move |ask| Ok(world.borrow().halo(ask)));
    let world = net.clone();
    cx.host()
        .handle::<Query<chat_contract::Contract>>(move |ask| Ok(world.borrow().chat(ask)));
    let world = net.clone();
    cx.host()
        .handle::<Query<forge_contract::Contract>>(move |ask| Ok(world.borrow().forge(ask)));
    if net.borrow().has_apps {
        let apps = [
            (MESSAGES, chat_contract::PROGRAM),
            (REPOSITORIES, forge_sync_contract::PROGRAM),
            ("forge", forge_contract::PROGRAM),
        ];
        for (role, program) in apps {
            cx.host().fills(role, Some(program));
        }
    }
    cx.host().fills(approvals_trait::NAME, Some(APPROVALS));
    cx.host().fills(software_trait::NAME, Some(SOFTWARE));
    cx.host().handle::<LinkVisit>(|_| Ok(()));
    cx.host().handle::<NamedSubmit>(|_| Ok(applied(Vec::new())));
    cx.host().handle::<ClipboardWrite>(|_| Ok(()));
}

fn opened_as(
    (width, height): (f32, f32),
    world: World,
    votes: Votes,
) -> (TestAppContext, Net, testing::Held) {
    let mut cx = TestAppContext::new();
    cx.simulate_resize(width, height);
    let held = testing::answers(&cx, votes);
    let net = Rc::new(RefCell::new(world));
    answers(&cx, &net);
    cx.open::<Links>();
    cx.host().stream::<ChainHeads>().send(Head {
        height: TIP,
        time: TIP * 1000,
        ..Head::default()
    });
    testing::seated(&mut cx, &held);
    (cx, net, held)
}

/// By whoever holds the links, on a wide window.
fn opened(world: World) -> (TestAppContext, Net) {
    let (cx, net, _) = opened_as(DESKTOP, world, Votes::of_five());
    (cx, net)
}

fn on_a_phone(world: World) -> (TestAppContext, Net) {
    let (mut cx, net, _) = opened_as(PHONE, world, Votes::of_five());
    cx.simulate_touch(true);
    cx.run_until_parked();
    (cx, net)
}

/// What a block changed here.
fn lands(cx: &mut TestAppContext, net: &Net, changes: impl FnOnce(&mut World)) {
    changes(&mut net.borrow_mut());
    cx.host().landed();
    cx.run_until_parked();
}

fn goes_to(cx: &mut TestAppContext, route: &str) {
    cx.host().stream::<HostRoute>().send(route.to_owned());
    cx.run_until_parked();
}

fn has(cx: &TestAppContext, words: &str) -> bool {
    cx.texts().iter().any(|shown| shown.contains(words))
}

/// The links the presses opened, without the network they are on.
fn visited(cx: &TestAppContext) -> Vec<String> {
    let visits = cx.host().requests::<LinkVisit>().into_iter();
    let tails = visits.map(|visit| visit.link.split_once("/@").map(|(_, tail)| tail.into()));
    tails.map(|tail| tail.expect("a program's page")).collect()
}

fn is_shut(cx: &TestAppContext, id: &str) -> bool {
    cx.interactivity(id).aria.disabled == Some(true)
}

fn is_on(cx: &TestAppContext, id: &str) -> bool {
    cx.interactivity(id).aria.toggled == Some(view::Toggled::True)
}

/// What was sent to the apps here: a vote that asks for it is no such op.
fn sent(cx: &TestAppContext) -> Vec<Call> {
    let mut sent = cx.host().requests::<NamedSubmit>();
    sent.retain(|call| call.target != abi::role::VALIDATORS);
    sent
}

fn crosspond(op: Op) -> Call {
    Call {
        target: crosspond_contract::PROGRAM.into(),
        body: abi::encode(&op),
    }
}

fn copying(op: forge_sync_contract::Op) -> Call {
    Call {
        target: forge_sync_contract::PROGRAM.into(),
        body: abi::encode(&op),
    }
}

fn decided(decision: Decision) -> Call {
    crosspond(Op::Decide {
        network: HARBOR,
        decision,
    })
}

/// The vote that asks for what `call` would do, of whichever program fills `role`.
fn voted(role: &str, call: Call) -> Motion {
    Motion::Role {
        role: role.into(),
        op: call.body,
    }
}

fn row(network: NetworkId) -> String {
    format!("crosspond-network-{}", abi::hex(&network))
}

fn app(role: &str) -> String {
    format!("crosspond-app-{role}")
}
