//! Two networks' profiles beside the real crosspond and scheduler, each on a `MockChain` of its
//! own: what one's crosspond has going out is handed to the other's profile and answered back.
use ::program::{ExecCtx, MockChain, Origin, Program, QueryCtx};
use abi::Roles;
use crosspond::Crosspond;
use crosspond_contract::{CertificateKind, Delivery, LinkId, Packet, Relay};
use identity_contract::mock::Profiles as _;
use identity_contract::{Kind as AccountKind, Profile as Account};
use profile_protocol::{Answer, Blob as Picture, Entry as Shown, Value as Told};
use protocol::{Delivered, Envelope, Protocol};

use super::*;

const CROSSPOND: &str = "crosspond";
const PORT: &str = <profile_protocol::Op as Protocol>::ROLE;
const LINK: LinkId = 1;
const UNCONFIRMED: LinkId = 2;
const PAGE: u64 = crosspond_contract::MAX_PAGE as u64;
const HALO: &[u8] = &[0x0f; 32];
const OWNER_KEY: &[u8] = b"owner-key";
const OWN: u64 = 900;
const THEIRS: u64 = abi::FOREIGN | 7;

struct Owners;

impl Program for Owners {
    const NAME: &'static str = "ownership";
    type Op = ();
    type Query = ownership_contract::Query;
    type Reply = ownership_contract::Reply;

    fn query(_: &QueryCtx, query: ownership_contract::Query) -> Result<Self::Reply, Error> {
        Ok(match query {
            ownership_contract::Query::Owners => {
                ownership_contract::Reply::Owners(Some(OWNERS_GROUP))
            }
            _ => ownership_contract::Reply::InGroup(true),
        })
    }
}

struct Holdings;

impl Program for Holdings {
    const NAME: &'static str = "blobs";
    type Op = ();
    type Query = blob::contract::Query;
    type Reply = blob::contract::Reply;

    fn query(_: &QueryCtx, _: blob::contract::Query) -> Result<Self::Reply, Error> {
        Ok(blob::contract::Reply::Held(None))
    }
}

struct Network(MockChain);

fn founded() -> Network {
    let roles: Roles = MockHost::roles()
        .iter()
        .map(|(role, program)| (role.to_owned(), program.clone()))
        .chain([
            (abi::role::CROSSPOND.to_owned(), CROSSPOND.into()),
            (PORT.to_owned(), PROGRAM.into()),
        ])
        .collect();
    let mut chain = MockChain::founded(roles);
    chain.seat::<awaits::Awaits>(awaits::PROGRAM);
    chain.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
    chain.seat_awaiting::<Crosspond>(CROSSPOND);
    chain.seat::<Holdings>("blobs");
    chain.seat::<crosspond_rig::halo::Halo>("halo");
    chain.seat::<Owners>(MockHost::role(abi::role::OWNERSHIP));
    chain.seat::<Profile>(PROGRAM);
    chain.register(CROSSPOND, 901);
    chain.hold(OWNER_KEY.to_vec(), EDDY);
    let their_profile = AccountKind::Foreign {
        link: LINK,
        account: OWN,
    };
    for (number, name, kind) in [
        (OWN, "profile", AccountKind::System(PROGRAM.into())),
        (EDDY, "eddy", AccountKind::User),
        (THEIRS, "their profile", their_profile),
    ] {
        chain.profile(Account {
            number,
            name: name.into(),
            kind,
        });
    }
    chain.init(CROSSPOND, &[0x11u8; 32]).unwrap();
    crosspond_rig::halo::place(&chain, HALO);
    let network = Network(chain);
    let halo = Relay {
        key: HALO.to_vec(),
        at: String::new(),
    };
    network.vote(&crosspond_contract::Op::Halos { halos: vec![halo] });
    network
}

fn linked() -> Network {
    let network = founded();
    network.open(LINK);
    network.port(vec![LINK]);
    network.hears(LINK);
    network
}

impl Network {
    fn vote(&self, op: &crosspond_contract::Op) {
        let validators = Origin::Program(MockHost::role(abi::role::VALIDATORS));
        self.0.submit(validators, CROSSPOND, op).unwrap();
    }

    fn open(&self, link: LinkId) {
        self.opening(link, Some(LINK));
    }

    fn opening(&self, link: LinkId, peer: Option<LinkId>) {
        let mut network = [0x22; 32];
        network[..8].copy_from_slice(&link.to_le_bytes());
        self.vote(&crosspond_contract::Op::Open {
            network,
            name: format!("network-{link}"),
            epoch_length: 4,
            epoch: 0,
            kind: CertificateKind::Ed25519SimplexFinalize,
            validators: vec![vec![1; 32]],
            peer,
        });
    }

    fn port(&self, from: Vec<LinkId>) {
        let role = PORT.to_owned();
        self.vote(&crosspond_contract::Op::Port { role, from });
    }

    fn hears(&self, link: LinkId) {
        let key = store::Map::<(u64, String), ()>::new("heard/").key(&(link, PORT.to_owned()));
        let versions = (1u64, profile_protocol::Op::VERSIONS.to_vec());
        let rows = self.0.host(CROSSPOND);
        rows.borrow_mut().state.insert(key, abi::encode(&versions));
    }

    fn joined(&self, link: LinkId) {
        let key = store::Map::<u64, ()>::new("joined-roles/").key(&link);
        let roles = abi::encode(&vec![PORT.to_owned()]);
        let rows = self.0.host(CROSSPOND);
        rows.borrow_mut().state.insert(key, roles);
    }

    fn taken_from_every_link(&self) {
        let key = store::Map::<String, ()>::new("every-link/").key(&PORT.to_owned());
        let open = crosspond_contract::EveryLink {
            program: PROGRAM.into(),
            told: crate::linked::told_of_links(),
        };
        let rows = self.0.host(CROSSPOND);
        rows.borrow_mut().state.insert(key, abi::encode(&open));
    }

    fn by_owner(&self, op: &Op) -> Vec<u8> {
        let owner = Origin::Signed(OWNER_KEY.to_vec());
        self.0.submit(owner, PROGRAM, op).unwrap()
    }

    fn picture(&self, bytes: &[u8]) -> BlobId {
        self.0.put_blob("part", bytes.to_vec()).unwrap()
    }

    fn shows(&self, blob: BlobId) {
        self.by_owner(&Op::Set {
            name: LOGO.into(),
            value: image(blob),
        });
    }

    fn exchange(&self) -> Vec<LinkId> {
        abi::decode(&self.by_owner(&Op::Exchange { after: None })).unwrap()
    }

    fn sent(&self, to: LinkId) -> Vec<Packet> {
        let asked = crosspond_contract::Query::Outbound {
            to,
            after: 0,
            limit: None,
        };
        match self.0.query(CROSSPOND, &asked).unwrap() {
            crosspond_contract::Reply::Outbound { packets, .. } => packets,
            other => panic!("{other:?}"),
        }
    }

    fn offered(&self) -> Vec<BlobId> {
        let asked = crosspond_contract::Query::Offers {
            link: LINK,
            port: PORT.into(),
            after: None,
            limit: None,
        };
        match self.0.query(CROSSPOND, &asked).unwrap() {
            crosspond_contract::Reply::Offers { offers, .. } => {
                offers.into_iter().map(|(blob, _)| blob).collect()
            }
            other => panic!("{other:?}"),
        }
    }

    fn told(&self, theirs: Shown) -> Result<Shown, Error> {
        let packet = telling(theirs);
        let answer = crosspond_rig::delegated::run(&self.0, LINK, PORT, THEIRS, packet)?;
        let Answer::Entry(ours) = abi::decode(&answer).unwrap();
        Ok(ours)
    }

    fn told_by_an_account(&self, theirs: Shown, claimed: Option<&str>) -> Result<Vec<u8>, Error> {
        let delivered = Delivered {
            via: claimed.map(str::to_owned),
            op: telling(theirs),
        };
        (self.0).submit_acting(CROSSPOND, THEIRS, PROGRAM, &delivered)
    }

    fn answered(&self, revision: u64, result: Result<Vec<u8>, abi::Refusal>) {
        let delivery = Delivery {
            to: LINK,
            seq: 1,
            result,
        };
        let op = Op::Answered {
            link: LINK,
            revision,
            delivery,
        };
        let crosspond = Origin::Program(CROSSPOND.into());
        self.0.submit(crosspond, PROGRAM, &op).unwrap();
    }

    fn by_halo(&self, op: &crosspond_contract::Op) {
        let halo = Origin::Signed(HALO.to_vec());
        self.0.submit(halo, CROSSPOND, op).unwrap();
    }

    fn fetches(&self, request: u64, bytes: &[u8]) {
        self.by_halo(&crosspond_contract::Op::Claim { request });
        self.picture(bytes);
        self.by_halo(&crosspond_contract::Op::Received { request });
    }

    fn fails(&self, request: u64) {
        self.by_halo(&crosspond_contract::Op::Claim { request });
        let why = "the other end does not serve it".into();
        self.by_halo(&crosspond_contract::Op::Failed { request, why });
    }

    fn theirs(&self) -> Option<LinkedLogo> {
        let asked = Query::LinkedLogos { links: vec![LINK] };
        match self.0.query(PROGRAM, &asked).unwrap() {
            Reply::LinkedLogos(mut logos) => logos.remove(0).1,
            other => panic!("{other:?}"),
        }
    }

    fn shown(&self) -> Option<BlobId> {
        self.theirs()?.shown.map(|picture| picture.blob)
    }
}

fn telling(theirs: Shown) -> Vec<u8> {
    abi::encode(&Envelope {
        version: *profile_protocol::Op::VERSIONS.last().unwrap(),
        op: abi::encode(&profile_protocol::Op::Entry(theirs)),
    })
}

fn sent_logo(packet: &Packet) -> Shown {
    let envelope: Envelope = abi::decode(&packet.op).unwrap();
    let profile_protocol::Op::Entry(logo) = abi::decode(&envelope.op).unwrap();
    assert_eq!(logo.name, LOGO);
    logo
}

fn elsewhere(bytes: &[u8]) -> Picture {
    let blob = MockChain::founded(MockHost::roles())
        .put_blob("part", bytes.to_vec())
        .unwrap();
    Picture {
        blob,
        len: bytes.len() as u64,
        media: "image/png".into(),
    }
}

fn shown(revision: u64, value: Option<Told>) -> Shown {
    Shown {
        name: LOGO.into(),
        revision,
        value,
    }
}

fn logo(revision: u64, bytes: &[u8]) -> Shown {
    shown(revision, Some(Told::Blob(elsewhere(bytes))))
}

#[test]
fn one_exchange_brings_each_network_the_others_logo() {
    let (here, there) = (linked(), linked());
    let (duck, tee) = (here.picture(b"duck"), there.picture(b"tee"));
    let link = [&here, &there];
    for network in link {
        network.port(Vec::new());
    }
    here.shows(duck);
    there.shows(tee);
    assert!(here.sent(LINK).is_empty());
    for network in link {
        network.port(vec![LINK]);
        network.hears(LINK);
    }
    assert_eq!(here.exchange(), Vec::<LinkId>::new());
    let packets = here.sent(LINK);
    let ours = sent_logo(&packets[0]);
    let answer = there.told(ours.clone()).unwrap();
    here.answered(ours.revision, Ok(abi::encode(&Answer::Entry(answer))));
    assert_eq!(here.theirs().unwrap().bytes, Bytes::Asked);
    assert_eq!((here.shown(), there.shown()), (None, None));
    there.fetches(1, b"duck");
    here.fetches(1, b"tee");
    assert_eq!((here.shown(), there.shown()), (Some(tee), Some(duck)));
    assert_eq!((here.offered(), there.offered()), (vec![duck], vec![tee]));
    here.exchange();
    there.exchange();
    assert_eq!((here.sent(LINK).len(), there.sent(LINK).len()), (1, 0));
}

#[test]
fn a_link_nobody_opened_a_port_for_exchanges_logos_as_its_other_end_is_known() {
    let (here, there) = (founded(), founded());
    let (duck, tee) = (here.picture(b"duck"), there.picture(b"tee"));
    here.shows(duck);
    there.shows(tee);
    for network in [&here, &there] {
        network.taken_from_every_link();
    }
    for network in [&here, &there] {
        network.open(LINK);
        assert_eq!(network.sent(LINK).len(), 1);
    }
    let ours = sent_logo(&here.sent(LINK)[0]);
    let answer = there.told(ours.clone()).unwrap();
    here.answered(ours.revision, Ok(abi::encode(&Answer::Entry(answer))));
    there.fetches(1, b"duck");
    here.fetches(1, b"tee");
    assert_eq!((here.shown(), there.shown()), (Some(tee), Some(duck)));
}

#[test]
fn the_networks_linked_before_are_told_as_the_role_comes_to_be_taken_from_all() {
    let here = founded();
    here.open(LINK);
    here.opening(UNCONFIRMED, None);
    let duck = here.picture(b"duck");
    here.shows(duck);
    assert!(here.sent(LINK).is_empty());
    here.taken_from_every_link();
    let crosspond = || Origin::Program(CROSSPOND.into());
    for _ in 0..2 {
        let linked = Op::Linked { link: None };
        here.0.submit(crosspond(), PROGRAM, &linked).unwrap();
    }
    assert_eq!(here.sent(LINK).len(), 1);
    assert!(here.sent(UNCONFIRMED).is_empty());
}

#[test]
fn a_logo_larger_than_a_network_keeps_is_not_taken_and_one_shown_before_is_told_as_none() {
    let here = linked();
    let larger = Told::Blob(Picture {
        len: LARGEST_LOGO + 1,
        ..elsewhere(b"tee")
    });
    let theirs = shown(1, Some(larger));
    let refused = here.told(theirs.clone()).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
    here.answered(0, Ok(abi::encode(&Answer::Entry(theirs))));
    assert_eq!(here.theirs(), None);
    let bytes = vec![1; usize::try_from(LARGEST_LOGO).unwrap() + 1];
    let entry = Entry {
        value: image(here.picture(&bytes)),
        set_by: EDDY,
        height: 1,
    };
    let stored = crate::state::ENTRIES.key(&LOGO.to_owned());
    let rows = here.0.host(PROGRAM);
    rows.borrow_mut().state.insert(stored, abi::encode(&entry));
    here.exchange();
    assert_eq!(sent_logo(&here.sent(LINK)[0]).value, None);
}

#[test]
fn a_picture_that_did_not_come_is_asked_for_again_as_its_network_tells_it_again() {
    let here = linked();
    here.told(logo(1, b"tee")).unwrap();
    here.fails(1);
    here.told(logo(1, b"tee")).unwrap();
    here.fetches(2, b"tee");
    assert_eq!(here.shown(), Some(elsewhere(b"tee").blob));
}

#[test]
fn a_changed_logo_is_told_by_itself_and_the_one_before_is_offered_no_more() {
    let here = linked();
    let (duck, swan) = (here.picture(b"duck"), here.picture(b"swan"));
    here.shows(duck);
    here.shows(swan);
    here.by_owner(&Op::Clear { name: LOGO.into() });
    let told: Vec<Shown> = here.sent(LINK).iter().map(sent_logo).collect();
    let blobs: Vec<Option<BlobId>> = told
        .iter()
        .map(|logo| match &logo.value {
            Some(Told::Blob(picture)) => Some(picture.blob),
            _ => None,
        })
        .collect();
    assert_eq!(blobs, [Some(duck), Some(swan), None]);
    assert!(told.is_sorted_by(|one, next| one.revision < next.revision));
    assert!(here.offered().is_empty());
}

#[test]
fn the_logo_before_is_drawn_until_the_newer_ones_bytes_are_here_and_none_once_it_is_cleared() {
    let here = linked();
    here.told(logo(1, b"tee")).unwrap();
    here.fetches(1, b"tee");
    here.told(logo(2, b"tea")).unwrap();
    assert_eq!(here.shown(), Some(elsewhere(b"tee").blob));
    here.fetches(2, b"tea");
    assert_eq!(here.shown(), Some(elsewhere(b"tea").blob));
    here.told(shown(3, None)).unwrap();
    assert_eq!(here.shown(), None);
}

#[test]
fn an_older_logo_that_comes_late_changes_nothing_nor_does_a_fetch_it_began() {
    let here = linked();
    here.told(logo(1, b"tee")).unwrap();
    here.told(logo(2, b"tea")).unwrap();
    here.fetches(1, b"tee");
    assert_eq!(here.shown(), None);
    here.answered(0, Ok(abi::encode(&Answer::Entry(logo(1, b"tee")))));
    here.fetches(2, b"tea");
    assert_eq!(here.shown(), Some(elsewhere(b"tea").blob));
}

#[test]
fn a_logo_told_by_a_plain_send_or_that_is_no_image_is_refused() {
    let here = linked();
    for claimed in [None, Some(PORT)] {
        let plain = here.told_by_an_account(logo(1, b"tee"), claimed);
        assert_eq!(plain.unwrap_err().code, code::UNAUTHORIZED, "{claimed:?}");
    }
    let page = shown(
        1,
        Some(Told::Blob(Picture {
            media: "text/html".into(),
            ..elsewhere(b"tee")
        })),
    );
    for other in [page.clone(), shown(1, Some(Told::Text("tls".into())))] {
        let refused = here.told(other).unwrap_err();
        assert_eq!(refused.code, code::INVALID_INPUT);
    }
    here.answered(0, Ok(abi::encode(&Answer::Entry(page))));
    here.answered(0, Ok(vec![0xff]));
    assert_eq!(here.theirs(), None);
}

#[test]
fn an_entry_of_a_name_not_taken_is_answered_with_no_value_and_dropped() {
    let here = linked();
    let duck = here.picture(b"duck");
    here.shows(duck);
    for name in ["bio", "banner"] {
        let theirs = Shown {
            name: name.into(),
            ..shown(7, Some(Told::Text("A pond of ducks".into())))
        };
        let answer = here.told(theirs.clone()).unwrap();
        assert_eq!(answer, Shown::untaken(name.into()));
        here.answered(0, Ok(abi::encode(&Answer::Entry(theirs))));
    }
    assert_eq!(here.theirs(), None);
}

#[test]
fn a_picture_that_did_not_come_is_asked_for_again_by_the_next_exchange() {
    let here = linked();
    here.told(logo(1, b"tee")).unwrap();
    here.fails(1);
    let why = "the other end does not serve it".to_owned();
    assert_eq!(here.theirs().unwrap().bytes, Bytes::Failed { why });
    here.exchange();
    assert_eq!(here.theirs().unwrap().bytes, Bytes::Asked);
    here.fetches(2, b"tee");
    assert_eq!(here.shown(), Some(elsewhere(b"tee").blob));
}

#[test]
fn a_link_that_closes_ends_the_fetch_and_keeps_the_logo_drawn_before() {
    let here = linked();
    here.told(logo(1, b"tee")).unwrap();
    here.fetches(1, b"tee");
    here.told(logo(2, b"tea")).unwrap();
    here.vote(&crosspond_contract::Op::Close { link: LINK });
    let kept = here.theirs().unwrap();
    assert!(matches!(kept.bytes, Bytes::Failed { .. }), "{kept:?}");
    assert_eq!(here.shown(), Some(elsewhere(b"tee").blob));
    let swan = here.picture(b"swan");
    here.shows(swan);
    assert_eq!(here.exchange(), Vec::<LinkId>::new());
}

#[test]
fn a_refused_logo_is_offered_no_more_and_told_again_by_the_next_exchange() {
    let here = linked();
    let duck = here.picture(b"duck");
    here.shows(duck);
    let refusal = abi::Refusal::new(code::UNAUTHORIZED, "the port is closed");
    here.answered(1, Err(refusal.clone()));
    assert!(here.offered().is_empty());
    here.exchange();
    assert_eq!(here.sent(LINK).len(), 2);
    assert_eq!(here.offered(), [duck]);
    here.told(logo(1, b"tee")).unwrap();
    here.answered(1, Err(refusal));
    assert_eq!(here.offered(), [duck]);
}

#[test]
fn a_link_that_has_answered_nothing_is_told_and_one_not_confirmed_is_named() {
    let here = founded();
    here.open(LINK);
    here.opening(UNCONFIRMED, None);
    here.port(vec![LINK, UNCONFIRMED]);
    let duck = here.picture(b"duck");
    here.shows(duck);
    assert_eq!(here.sent(LINK).len(), 1);
    assert_eq!(here.exchange(), [UNCONFIRMED]);
    assert_eq!(here.sent(LINK).len(), 1);
    assert!(here.sent(UNCONFIRMED).is_empty());
}

#[test]
fn more_links_than_a_page_are_each_told_once_over_the_blocks_after() {
    let here = founded();
    let links: Vec<LinkId> = (1..=PAGE + 1).collect();
    for link in &links {
        here.open(*link);
        here.hears(*link);
    }
    here.port(links.clone());
    let duck = here.picture(b"duck");
    here.shows(duck);
    let last = PAGE + 1;
    assert_eq!((here.sent(1).len(), here.sent(last).len()), (1, 0));
    let next = here.0.env(PROGRAM).height + 2;
    here.0.at(next, 0);
    assert_eq!((here.sent(1).len(), here.sent(last).len()), (1, 1));
}

#[test]
fn a_network_that_joined_through_the_door_is_told_a_later_logo_as_a_ported_one_is() {
    let here = founded();
    here.open(LINK);
    here.joined(LINK);
    here.hears(LINK);
    let (duck, swan) = (here.picture(b"duck"), here.picture(b"swan"));
    here.shows(duck);
    here.shows(swan);
    assert_eq!(here.sent(LINK).len(), 2);
}

#[test]
fn a_logo_by_a_sha1_id_is_told_as_none_and_one_told_here_is_refused() {
    let here = linked();
    let sha1 = BlobId::Sha1([7; 20]);
    let entry = Entry {
        value: image(sha1),
        set_by: EDDY,
        height: 1,
    };
    let stored = crate::state::ENTRIES.key(&LOGO.to_owned());
    let rows = here.0.host(PROGRAM);
    rows.borrow_mut().state.insert(stored, abi::encode(&entry));
    here.exchange();
    let told: Vec<Shown> = here.sent(LINK).iter().map(sent_logo).collect();
    let told: Vec<Option<Told>> = told.into_iter().map(|logo| logo.value).collect();
    assert_eq!(told, [None]);
    let theirs = shown(
        3,
        Some(Told::Blob(Picture {
            blob: sha1,
            len: 4,
            media: "image/png".into(),
        })),
    );
    let refused = here.told(theirs).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
    assert_eq!(here.theirs(), None);
    let answer = here.told(logo(4, b"tee")).unwrap();
    assert_eq!(answer.value, None);
}

#[test]
fn only_crosspond_says_who_is_linked_and_what_came_of_a_telling_or_a_fetch() {
    let host = host_of(Some(OWNERS_GROUP));
    let mut env = env().signed(b"key".to_vec(), Some(EDDY));
    env.roles = env
        .roles
        .iter()
        .map(|(role, program)| (role.to_owned(), program.clone()))
        .chain([(abi::role::CROSSPOND.to_owned(), CROSSPOND.into())])
        .collect();
    for op in [
        Op::Answered {
            link: LINK,
            revision: 1,
            delivery: Delivery {
                to: LINK,
                seq: 1,
                result: Ok(Vec::new()),
            },
        },
        Op::Carried {
            link: LINK,
            revision: 1,
            carried: Carried {
                request: 1,
                blob: super::LOGO_BLOB,
                state: crosspond_contract::Carrying::Received,
            },
        },
        Op::Linked { link: None },
    ] {
        let run = |ctx: &ExecCtx| Profile::execute(ctx, op.clone());
        let refused = host.attempt(|| run(&host.exec(env.clone()))).unwrap_err();
        assert_eq!(refused.code, code::UNAUTHORIZED);
    }
}
