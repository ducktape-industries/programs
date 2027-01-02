//! The crosspond role: which networks are linked and how each link stands, what becomes of a packet, and
//! the few ops others send of links; and the trait `crosspond`, by which programs send and ask over a
//! link, since the same program implements it. How a link is opened, proved and carried is between the two
//! networks' own programs. [`run`] checks every rule below but those of a feature the program leaves out.
use abi::carrier::crosspond::{Answer, Link, LinkId, Read};
use abi::{NetworkId, carrier, role};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use crosspond_role::{Holder, Listed, Op, Query, Reply, Status, Unlinked};
use crosspond_trait::{Delivery, Linked, Links, Packet, Which};
use identity_role::mock::answer_identity;
use program::within::Sealed;
use program::{Error, ExecCtx, MockChain, MockHost, Origin, Program, ProgramId, QueryCtx, code};

use crate::{carried, has};

pub trait Fixture {
    type Program: Program;

    /// A network founded with the program at the role `crosspond`, with one that keeps bookings at
    /// `scheduler` and one that keeps awaited calls at `awaits`. No link is open, and `offered` are the
    /// networks its founding offers to link with, each by its id and name: none for a program that
    /// leaves out the feature `offered`.
    fn chain(&self, offered: &[(NetworkId, &str)]) -> MockChain;

    /// This network comes to hold a link to `network`, by `name`, whose other end is known.
    fn link(&self, chain: &MockChain, network: NetworkId, name: &str) -> LinkId;

    /// Whoever fills `role` here takes packets that come over `link`.
    fn opens(&self, chain: &MockChain, link: LinkId, role: &str);
}

/// A feature, and the rule that holds a program which has it.
type OfAFeature<F> = (&'static str, fn(&F));

pub fn run<F: Fixture>(fixture: &F) {
    a_link_no_one_made_is_none(fixture);
    a_link_names_the_network_it_reaches(fixture);
    to_answers_each_link_to_one_network_and_no_other(fixture);
    to_answers_the_same_links_whatever_the_page(fixture);
    every_link_is_listed_with_the_roles_it_reaches(fixture);
    the_trait_answers_of_the_same_links(fixture);
    only_the_program_in_a_role_sends_as_that_role(fixture);
    let of_features: [OfAFeature<F>; 6] = [
        ("visiting", a_packet_is_pending_until_it_is_answered),
        ("cards", whoever_says_that_a_card_changed_is_heard),
        ("offered", an_offered_network_is_named_until_it_is_linked),
        ("like", a_role_is_opened_to_whoever_reaches_one_like_it),
        ("meeting", where_a_network_meets_is_none_until_it_proved_it),
        (
            "ending",
            the_vote_closes_every_link_and_whoever_waited_hears,
        ),
    ];
    for (feature, rule) in of_features {
        if has::<crosspond_role::Contract, F::Program>(feature) {
            rule(fixture);
        }
    }
}

const NEAR: NetworkId = [0x22; 32];
const FAR: NetworkId = [0x33; 32];
const ADA: u8 = 7;
const BEN: u8 = 8;
const STRANGER: u8 = 9;
/// Somebody of another network, whose account here says so.
const GUEST: u8 = 10;
const MAIL: &str = "mail";
const NEWS: &str = "news";
/// How `Mail` is told of a packet: the tag of its `Letter::Heard`, which a `Delivery` follows.
const HEARD: u8 = 1;

/// A program in the roles `mail` and `news`, which sends what an account writes and keeps what it hears
/// became of it.
struct Mail;

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
enum Letter {
    Write { to: LinkId, role: String } = 0,
    Heard(Delivery) = 1,
}

impl Program for Mail {
    const NAME: &'static str = MAIL;
    type Op = Letter;
    type Query = ();
    type Reply = Vec<Delivery>;

    fn execute(ctx: &ExecCtx, letter: Letter) -> Result<(), Error> {
        match letter {
            Letter::Write { to, role } => {
                let packet = Packet {
                    to,
                    role,
                    op: b"hello".to_vec(),
                    account: ctx.sender_account()?,
                    told: Some(vec![HEARD]),
                    about: Vec::new(),
                };
                crosspond_trait::send(ctx, packet).map(drop)
            }
            Letter::Heard(delivery) => {
                let mut heard: Vec<Delivery> = ctx.record("heard")?.unwrap_or_default();
                heard.push(delivery);
                ctx.put("heard", &heard);
                Ok(())
            }
        }
    }

    fn query(ctx: &QueryCtx, (): ()) -> Result<Vec<Delivery>, Error> {
        Ok(ctx.record("heard")?.unwrap_or_default())
    }
}

fn signed(person: u8) -> Origin {
    Origin::Signed(vec![person; 32])
}

fn the_vote() -> Origin {
    Origin::Program(MockHost::role(role::VALIDATORS))
}

struct Network<'f, F> {
    chain: MockChain,
    fixture: &'f F,
}

impl<'f, F: Fixture> Network<'f, F> {
    fn founded(fixture: &'f F, offered: &[(NetworkId, &str)]) -> Network<'f, F> {
        let mut chain = fixture.chain(offered);
        chain.seat::<Mail>(MAIL);
        for role in [MAIL, NEWS] {
            chain.give_role(role, MAIL);
        }
        answer_identity(&chain);
        for person in [ADA, BEN] {
            chain.hold(vec![person; 32], person.into());
        }
        chain.hold(vec![GUEST; 32], abi::FOREIGN | 1);
        chain.register(MAIL, 103);
        Network { chain, fixture }
    }

    fn program(&self) -> ProgramId {
        let env = self.chain.env("reader");
        env.roles.bound(role::CROSSPOND).unwrap().clone()
    }

    fn links_with(&self, network: NetworkId, name: &str) -> LinkId {
        self.fixture.link(&self.chain, network, name)
    }

    fn does(&self, who: Origin, op: &Op) -> Vec<u8> {
        let done = self.chain.submit(who.clone(), self.program(), op);
        done.unwrap_or_else(|why| panic!("crosspond: {who:?} sends {op:?}: {why:?}"))
    }

    #[track_caller]
    fn refuses(&self, who: Origin, op: &Op, why: &str) {
        let done = self.chain.submit(who.clone(), self.program(), op);
        let refused = done.expect_err("crosspond: refused");
        assert_eq!(refused.code, why, "crosspond: {who:?} sends {op:?}");
    }

    fn writes(&self, who: Origin, to: LinkId, role: &str) -> Result<(), Error> {
        let role = role.to_owned();
        let letter = Letter::Write { to, role };
        self.chain.submit(who, MAIL, &letter).map(drop)
    }

    fn heard(&self) -> Vec<Delivery> {
        self.chain.query(MAIL, &()).unwrap()
    }

    fn passes(&self, blocks: u64) {
        let height = self.chain.env(MAIL).height;
        self.chain.at(height + blocks, 0);
    }

    #[track_caller]
    fn asks(&self, query: &Query) -> Reply {
        let answered = self.chain.query(&self.program(), query);
        answered.unwrap_or_else(|why| panic!("crosspond: asked {query:?}: {why:?}"))
    }

    #[track_caller]
    fn by_trait(&self, query: &crosspond_trait::Query) -> crosspond_trait::Reply {
        let asked = Sealed::of::<crosspond_trait::Op>(query);
        let answered = self.chain.query(&self.program(), &asked);
        answered.unwrap_or_else(|why| panic!("crosspond: asked by the trait {query:?}: {why:?}"))
    }

    fn reads(&self, read: Read) -> Answer {
        let asked = carrier::Read::Crosspond(read.clone());
        let program = self.program();
        let env = self.chain.env(program.clone());
        match carried::<F::Program>(self.chain.host(&program), env, asked) {
            Ok(carrier::Answer::Crosspond(answer)) => answer,
            other => panic!("crosspond: {read:?} is answered by crosspond's answer, not {other:?}"),
        }
    }

    /// One link as a node reads it, which is as whoever asks the role is answered.
    fn link(&self, link: LinkId) -> Option<Link> {
        let Answer::Link(read) = self.reads(Read::Link { link }) else {
            panic!("crosspond: Link is answered by Link");
        };
        if self.is_visited() {
            let Reply::Link(asked) = self.asks(&Query::Link { link }) else {
                panic!("crosspond: Link is answered by Link");
            };
            let is_read = asked.map(as_read) == read.clone().map(as_read);
            assert!(is_read, "crosspond: the role answers the link a node reads");
        }
        read
    }

    fn is_visited(&self) -> bool {
        has::<crosspond_role::Contract, F::Program>("visiting")
    }

    fn to(&self, network: NetworkId, limit: Option<u32>) -> Vec<LinkId> {
        pages(limit, |after| {
            let read = Read::To {
                network,
                after,
                limit,
            };
            let Answer::Linked { links, next } = self.reads(read) else {
                panic!("crosspond: To is answered by Linked");
            };
            if self.is_visited() {
                let asked = self.asks(&Query::To {
                    network,
                    after,
                    limit,
                });
                let links = links.clone();
                assert_eq!(
                    asked,
                    Reply::Linked { links, next },
                    "crosspond: the links asked of the role are those a node reads"
                );
            }
            (links, next)
        })
    }

    fn listed(&self, limit: Option<u32>) -> Vec<Listed> {
        pages(limit, |after| {
            match self.asks(&Query::Links { after, limit }) {
                Reply::Links { links, next } => (links, next),
                other => panic!("crosspond: Links is answered by Links, not {other:?}"),
            }
        })
    }

    /// Which of the roles that `Mail` fills take what comes over `link`.
    fn reached(&self, link: LinkId) -> Vec<String> {
        let listed = self.listed(None).into_iter();
        let mut its = listed.filter(|listed| listed.link == link);
        let its = its.next().expect("crosspond: every link is listed");
        let of_mail = its.roles.into_iter();
        let mut of_mail: Vec<String> = of_mail
            .filter(|role| [MAIL, NEWS].contains(&role.as_str()))
            .collect();
        of_mail.sort();
        of_mail
    }

    fn status(&self, to: LinkId, seq: u64) -> Option<Status> {
        match self.asks(&Query::Status { to, seq }) {
            Reply::Status(status) => status,
            other => panic!("crosspond: Status is answered by Status, not {other:?}"),
        }
    }

    fn unlinked(&self, network: NetworkId) -> Option<Unlinked> {
        match self.asks(&Query::Unlinked { network }) {
            Reply::Unlinked(offered) => {
                offered.map(|offered| offered.read().expect("crosspond: an offer reads"))
            }
            other => panic!("crosspond: Unlinked is answered by Unlinked, not {other:?}"),
        }
    }
}

/// A link but for why it does not carry, which whoever asks the role is told and a node may not be.
fn as_read(link: Link) -> Link {
    Link {
        refused: None,
        ..link
    }
}

/// Every page of a list, each at most `limit` long and each going on after the last.
fn pages<T>(
    limit: Option<u32>,
    page: impl Fn(Option<LinkId>) -> (Vec<T>, Option<LinkId>),
) -> Vec<T> {
    let (mut found, mut after) = (Vec::new(), None);
    loop {
        let (links, next) = page(after);
        let is_within = limit.is_none_or(|limit| links.len() <= limit as usize);
        assert!(is_within, "crosspond: a page holds at most `limit`");
        found.extend(links);
        let Some(next) = next else { return found };
        assert!(
            Some(next) > after,
            "crosspond: `next` moves on, or whoever reads pages for ever"
        );
        after = Some(next);
    }
}

pub fn a_link_no_one_made_is_none<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture, &[]);
    assert_eq!(network.link(1), None);
    assert!(network.to(NEAR, None).is_empty());
    assert!(network.listed(None).is_empty());
}

pub fn a_link_names_the_network_it_reaches<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture, &[]);
    for (there, name) in [(NEAR, "near"), (FAR, "far")] {
        let made = network.links_with(there, name);
        let row = network.link(made);
        let row = row.expect("crosspond: a link it holds is answered");
        assert_eq!(
            (row.network, row.name.as_str(), row.closed),
            (there, name, false),
            "crosspond: a new link's network, name and that it is open"
        );
    }
}

pub fn to_answers_each_link_to_one_network_and_no_other<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture, &[]);
    let near = network.links_with(NEAR, "near");
    let far = network.links_with(FAR, "far");
    let again = network.links_with(NEAR, "near again");
    let mut both = network.to(NEAR, None);
    both.sort_unstable();
    let mut made = [near, again];
    made.sort_unstable();
    assert_eq!(both, made, "crosspond: every link to the network");
    assert_eq!(network.to(FAR, None), [far]);
}

pub fn to_answers_the_same_links_whatever_the_page<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture, &[]);
    for name in ["one", "two", "three"] {
        network.links_with(NEAR, name);
        network.links_with(FAR, name);
    }
    let whole = network.to(NEAR, None);
    assert_eq!(whole.len(), 3);
    for limit in 1..=4 {
        let by_page = network.to(NEAR, Some(limit));
        assert_eq!(by_page, whole, "crosspond: To by {limit} a page");
    }
}

pub fn every_link_is_listed_with_the_roles_it_reaches<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture, &[]);
    let near = network.links_with(NEAR, "near");
    let far = network.links_with(FAR, "far");
    fixture.opens(&network.chain, near, MAIL);
    let whole = network.listed(None);
    let mut told: Vec<_> = whole
        .iter()
        .map(|listed| (listed.link, listed.network, listed.name.as_str()))
        .collect();
    told.sort_unstable();
    let mut made = [(near, NEAR, "near"), (far, FAR, "far")];
    made.sort_unstable();
    assert_eq!(told, made, "crosspond: Links lists every link");
    assert!(whole.iter().all(|listed| !listed.closed));
    assert_eq!(network.reached(near), [MAIL]);
    assert!(network.reached(far).is_empty());
    for limit in 1..=3 {
        let by_page = network.listed(Some(limit));
        assert_eq!(by_page, whole, "crosspond: Links by {limit} a page");
    }
}

pub fn the_trait_answers_of_the_same_links<F: Fixture>(fixture: &F) {
    use crosspond_trait::{Query, Reply};
    let network = Network::founded(fixture, &[]);
    let near = network.links_with(NEAR, "near");
    network.links_with(FAR, "far");
    fixture.opens(&network.chain, near, MAIL);
    let linked = |role: &str| {
        let role = Some(role.to_owned());
        match network.by_trait(&Query::Link { link: near, role }) {
            Reply::Link(Some(linked)) => linked,
            other => panic!("crosspond: the trait answers the link, not {other:?}"),
        }
    };
    let Linked {
        link,
        called,
        opened_by,
        ..
    } = linked(MAIL);
    assert_eq!(Some(as_read(link)), network.link(near).map(as_read));
    assert!(
        opened_by.is_some(),
        "crosspond: how a role came to be reached"
    );
    assert_eq!(linked(NEWS).opened_by, None);
    let called = called.expect("crosspond: a linked network goes by a name here");
    let found = |which| {
        let asked = Query::Links {
            which,
            after: None,
            limit: None,
        };
        match network.by_trait(&asked) {
            Reply::Links(Links { links, .. }) => links,
            other => panic!("crosspond: the trait answers links, not {other:?}"),
        }
    };
    let role = MAIL.to_owned();
    for which in [
        Which::To(NEAR),
        Which::Called(called),
        Which::Heard { role },
    ] {
        assert_eq!(found(which), [near]);
    }
}

pub fn only_the_program_in_a_role_sends_as_that_role<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture, &[]);
    let near = network.links_with(NEAR, "near");
    let next = || network.link(near).map(|link| link.next_out);
    let before = next();
    let as_another = network.writes(signed(ADA), near, role::SCHEDULER);
    assert_eq!(
        as_another.map_err(|why| why.code),
        Err(code::UNAUTHORIZED.to_owned())
    );
    assert_eq!(next(), before);
    network.writes(signed(ADA), near, MAIL).unwrap();
    assert_eq!(next(), before.map(|next| next + 1));
    let over_none = network.writes(signed(ADA), near + 7, MAIL);
    assert_eq!(
        over_none.map_err(|why| why.code),
        Err(code::NOT_FOUND.to_owned())
    );
}

pub fn a_packet_is_pending_until_it_is_answered<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture, &[]);
    let near = network.links_with(NEAR, "near");
    let sends = |to| Op::Send {
        to,
        port: MAIL.to_owned(),
        op: b"hello".to_vec(),
        deadline: None,
    };
    let next = network.link(near).expect("crosspond: the link").next_out;
    let answered = network.does(signed(ADA), &sends(near));
    let seq: u64 = abi::decode(&answered).expect("crosspond: Send answers the packet's number");
    assert_eq!(seq, next, "crosspond: the number the link said is next");
    assert_eq!(network.status(near, seq), Some(Status::Pending));
    assert_eq!(network.status(near, seq + 1), None);
    for nobody_here in [STRANGER, GUEST] {
        network.refuses(signed(nobody_here), &sends(near), code::UNAUTHORIZED);
    }
    network.refuses(signed(ADA), &sends(near + 7), code::NOT_FOUND);
}

/// Identity says so of each account, whether another network knows it or not.
pub fn whoever_says_that_a_card_changed_is_heard<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture, &[]);
    network.links_with(NEAR, "near");
    for account in [ADA, BEN, STRANGER] {
        let changed = Op::BringCard {
            account: account.into(),
            after: None,
        };
        network.does(signed(BEN), &changed);
    }
}

pub fn an_offered_network_is_named_until_it_is_linked<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture, &[(NEAR, "near")]);
    let offered = network.unlinked(NEAR);
    assert_eq!(offered.map(|offered| offered.name).as_deref(), Some("near"));
    assert_eq!(network.unlinked(FAR), None);
    let unheard_of = Op::Seek { network: FAR };
    network.refuses(signed(ADA), &unheard_of, code::NOT_FOUND);
    network.links_with(NEAR, "near");
    assert_eq!(network.unlinked(NEAR), None);
}

pub fn a_role_is_opened_to_whoever_reaches_one_like_it<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture, &[]);
    let near = network.links_with(NEAR, "near");
    let far = network.links_with(FAR, "far");
    fixture.opens(&network.chain, near, MAIL);
    let like = |like: &[&str]| Op::OpenLike {
        role: NEWS.to_owned(),
        like: like.iter().map(|role| (*role).to_owned()).collect(),
    };
    network.refuses(signed(ADA), &like(&[MAIL]), code::UNAUTHORIZED);
    network.refuses(the_vote(), &like(&[]), code::INVALID_INPUT);
    for _ in 0..2 {
        network.does(the_vote(), &like(&[MAIL]));
        assert_eq!(network.reached(near), [MAIL, NEWS]);
        assert!(network.reached(far).is_empty());
    }
}

pub fn where_a_network_meets_is_none_until_it_proved_it<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture, &[]);
    let link = network.links_with(NEAR, "near");
    assert_eq!(network.asks(&Query::Meets { link }), Reply::Meeting(None));
}

pub fn the_vote_closes_every_link_and_whoever_waited_hears<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture, &[]);
    let holder = network.asks(&Query::Holder);
    assert_eq!(holder, Reply::Holder(Holder::Vote));
    let near = network.links_with(NEAR, "near");
    let links = [near, network.links_with(FAR, "far")];
    let seq = network.link(near).expect("crosspond: the link").next_out;
    network.writes(signed(ADA), near, MAIL).unwrap();
    assert!(network.heard().is_empty());
    network.refuses(signed(ADA), &Op::CloseAll, code::UNAUTHORIZED);
    network.does(the_vote(), &Op::CloseAll);
    network.passes(links.len() as u64 + 1);
    assert!(network.listed(None).iter().all(|listed| listed.closed));
    for link in links {
        let closed = network.link(link).map(|link| link.closed);
        assert_eq!(closed, Some(true));
    }
    let heard = network.heard();
    let [told] = heard.as_slice() else {
        panic!("crosspond: whoever waits for a packet hears once, not {heard:?}");
    };
    assert_eq!((told.to, told.seq), (near, seq));
    assert!(told.result.is_err());
    let late = network.writes(signed(ADA), near, MAIL);
    assert_eq!(
        late.map_err(|why| why.code),
        Err(code::WRONG_STATE.to_owned())
    );
    if network.is_visited() {
        assert_eq!(network.status(near, seq), Some(Status::Closed));
    }
}
