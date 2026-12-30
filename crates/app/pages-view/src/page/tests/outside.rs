//! A page that links open to somebody with no account: the line that tells everyone here, and the sheet
//! where a link is made, copied and ended, on an open network by its maker and on a closed one by asking
//! its validators.
use std::cell::RefCell;

use abi::open::Open;
use conversations::{Access, Readers};
use identity::{EphemeralKey, ListedKey, Op, ResourceAddress, Rights};
use valset_contract::{Asked, Motion, QueryPolicy};
use view::methods::{ClipboardWrite, NodeStatus, StoreSet};

use super::left::{Chain, PLANS, goes_to, quiet, seated};
use super::*;

type OfIdentity = view::methods::Query<identity::Identity>;
type OfValset = view::methods::Query<valset_contract::Contract>;
type OfProfile = view::methods::Query<profile_contract::Contract>;
type OfPages = view::methods::Query<pages::Pages>;
type Sends = Submit<identity::Identity>;
type Votes = Submit<valset_contract::Contract>;

const ME: u64 = 15;
const EDDY: u64 = 18;
const NOW: u64 = 1_800_000_000_000;
const A_DAY: u64 = 24 * 60 * 60 * 1000;
const SECRET: u8 = 7;
const LINE: &str = "Anyone with the link sees this, with no account.";
const OPENS: &str = "pages-outside";
const MAKES: &str = "outside-make";

/// What the network holds: the links of the page, the votes about them, and the web page it names to open
/// them.
struct Net {
    page: Option<&'static str>,
    links: Vec<ListedKey>,
    asked: Vec<Asked>,
    is_closed: bool,
    operates: bool,
    is_kept_from_others: bool,
}

impl Default for Net {
    fn default() -> Net {
        Net {
            page: Some("https://link.example.org"),
            links: Vec::new(),
            asked: Vec::new(),
            is_closed: false,
            operates: false,
            is_kept_from_others: false,
        }
    }
}

type Held = Rc<RefCell<Net>>;

fn plans() -> ResourceAddress {
    ResourceAddress {
        program: pages::PROGRAM.to_owned(),
        kind: "page".to_owned(),
        id: PLANS.to_string(),
    }
}

fn link(key: Vec<u8>, until: u64, by: Option<u64>) -> ListedKey {
    let key = EphemeralKey {
        key,
        place: plans(),
        rights: Rights::Read,
        until,
        by,
        at: NOW,
    };
    let opens = until > NOW;
    ListedKey { key, opens }
}

fn of(key: u8, by: Option<u64>) -> ListedKey {
    link(vec![key; 32], NOW + A_DAY, by)
}

fn holds(cx: &TestAppContext, held: &Held, chain: Chain) {
    let host = cx.host();
    let net = held.clone();
    host.handle::<OfPages>(move |query| match query {
        Query::Discussable { .. } => {
            let readers = match net.borrow().is_kept_from_others {
                true => Readers::Peers(vec![ME]),
                false => Readers::Anyone,
            };
            let access = Access {
                readers,
                ..Access::OPEN
            };
            Ok(Reply::Discussable(Some(access)))
        }
        query => chain.answer(query),
    });
    let net = held.clone();
    host.handle::<OfIdentity>(move |query| match query {
        identity::Query::EphemeralKeys { place, .. } => {
            assert_eq!(place, Some(plans()));
            let items = net.borrow().links.iter().map(Open::of).collect();
            Ok(identity::Reply::EphemeralKeys(PageRows {
                items,
                next: None,
            }))
        }
        identity::Query::ShownOutside { place } => {
            assert_eq!(place, plans());
            let is_open = net.borrow().links.iter().any(|link| link.opens);
            Ok(identity::Reply::ShownOutside(is_open))
        }
        identity::Query::Operates { account: ME } => {
            Ok(identity::Reply::Operates(net.borrow().operates))
        }
        identity::Query::Resolve { references } => Ok(identity::Reply::Resolved(vec![
            Some(EDDY);
            references
                .len()
        ])),
        query => {
            let eddy = identity::Profile {
                number: EDDY,
                name: "eddy".to_owned(),
                kind: identity::Kind::User,
            };
            let known = identity::mock::found(&[eddy.into()], &query);
            known.ok_or_else(|| view::host::malformed(format!("not asked here: {query:?}")))
        }
    });
    let net = held.clone();
    host.handle::<OfValset>(move |query| Ok(votes(&net.borrow(), query)));
    let net = held.clone();
    host.handle::<OfProfile>(move |query| Ok(profile(&net.borrow(), query)));
    let net = held.clone();
    host.handle::<Sends>(move |op| {
        let mut net = net.borrow_mut();
        match op {
            Op::AddEphemeralKey { key, until, .. } => net.links.push(link(key, until, Some(ME))),
            Op::RemoveEphemeralKey { key } => net.links.retain(|link| link.key.key != key),
            op => panic!("no test here sends {op:?}"),
        }
        Ok(view::testing::applied(Vec::new()))
    });
    let net = held.clone();
    host.handle::<Votes>(move |op| {
        let valset_contract::Op::Ask { motion, note } = op else {
            panic!("the sheet asks for a vote and casts none: {op:?}");
        };
        net.borrow_mut().asked.push(Asked {
            motion: Open::of(&motion),
            by: ME,
            note,
            waits_on: vec![EDDY],
            declined: Vec::new(),
        });
        Ok(view::testing::applied(Vec::new()))
    });
    host.handle::<HostRandom>(|bytes| Ok(vec![SECRET; bytes as usize]));
    host.handle::<ClipboardWrite>(|_| Ok(()));
    let status = NodeStatus {
        height: 9,
        block_time_ms: 1000,
        ..NodeStatus::default()
    };
    host.at_tip(status, NOW);
}

fn page<T>(items: Vec<T>) -> valset_contract::PageResponse<T> {
    valset_contract::PageResponse {
        height: 9,
        items,
        next: None,
    }
}

fn votes(net: &Net, query: valset_contract::Query) -> valset_contract::Reply {
    use valset_contract::{Query, Reply};
    match query {
        Query::QueryPolicy => Reply::QueryPolicy(match net.is_closed {
            true => QueryPolicy::Closed,
            false => QueryPolicy::Signed,
        }),
        Query::Waiting { .. } => Reply::Waiting {
            needed: 1,
            page: page(Vec::new()),
        },
        Query::Asked { .. } => Reply::Asked(page(net.asked.iter().map(Open::of).collect())),
        Query::Validators => Reply::Validators(vec![vec![1; 32]]),
        Query::Voices { .. } => Reply::Voices(Vec::new()),
        query => panic!("unexpected valset query: {query:?}"),
    }
}

fn profile(net: &Net, query: profile_contract::Query) -> profile_contract::Reply {
    use profile_contract::{Entry, LINKS, Query, Reply, Value};
    match query {
        Query::Entries { names } => {
            assert_eq!(names, [LINKS]);
            let entry = net.page.map(|page| Entry {
                value: Value::Text(page.to_owned()),
                set_by: EDDY,
                height: 1,
            });
            Reply::Entries(vec![(LINKS.to_owned(), entry)])
        }
        query => panic!("unexpected profile query: {query:?}"),
    }
}

/// Plans open for account 15 on the network `net`.
fn plans_on(net: Net) -> (TestAppContext, Held) {
    let mut cx = TestAppContext::new();
    let host = cx.host();
    quiet(&host);
    let held = Rc::new(RefCell::new(net));
    holds(&cx, &held, Chain::new(&host));
    host.never::<Submit<pages::Pages>>();
    let session = host.stream::<HostSession>();
    let pages = cx.open::<Pages>();
    session.send(seated(ME));
    cx.run_until_parked();
    goes_to(&mut cx, &pages, PLANS);
    (cx, held)
}

fn moved(cx: &mut TestAppContext) {
    cx.host().stand::<identity::Identity>().moved();
    cx.host().stand::<valset_contract::Contract>().moved();
    cx.run_until_parked();
}

fn click(cx: &mut TestAppContext, id: &str) {
    cx.simulate_click(id);
    cx.run_until_parked();
}

fn is_said_open(cx: &TestAppContext) -> bool {
    cx.has_text(LINE)
}

fn says(cx: &TestAppContext, part: &str) -> bool {
    cx.texts().iter().any(|text| text.contains(part))
}

/// The public key of the secret the fake host draws, and what stands for it in a link.
fn drawn() -> (Vec<u8>, String) {
    use base64::Engine;
    let secret = ed25519_dalek::SigningKey::from_bytes(&[SECRET; 32]);
    let key = secret.verifying_key().to_bytes().to_vec();
    let password = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode([SECRET; 32]);
    (key, password)
}

fn copy_id(key: &[u8]) -> String {
    format!("outside-copy-{}", abi::hex(key))
}

fn end_id(key: &[u8]) -> String {
    format!("outside-end-{}", abi::hex(key))
}

#[test]
fn everyone_who_has_the_page_open_sees_that_a_link_opens_it_and_only_while_one_does() {
    let ended = link(vec![2; 32], NOW - 1, Some(EDDY));
    for is_a_phone in [false, true] {
        for (links, is_open) in [
            (vec![of(1, Some(EDDY))], true),
            (vec![ended.clone()], false),
            (Vec::new(), false),
        ] {
            let net = Net {
                links,
                ..Net::default()
            };
            let (mut cx, _) = plans_on(net);
            cx.simulate_touch(is_a_phone);
            cx.run_until_parked();
            assert_eq!(is_said_open(&cx), is_open, "{:?}", cx.texts());
        }
    }
}

#[test]
fn a_page_kept_from_others_offers_no_link() {
    let net = Net {
        is_kept_from_others: true,
        ..Net::default()
    };
    let (cx, _) = plans_on(net);
    assert!(cx.find(OPENS).is_none());
}

#[test]
fn a_network_that_names_no_page_for_its_links_offers_none_and_says_who_can() {
    let net = Net {
        page: None,
        ..Net::default()
    };
    let (mut cx, _) = plans_on(net);
    click(&mut cx, OPENS);
    assert!(
        says(&cx, "No web page opens the links of"),
        "{:?}",
        cx.texts()
    );
    assert!(cx.find(MAKES).is_none());
}

#[test]
fn a_link_made_on_an_open_network_opens_the_page_at_once_and_its_maker_copies_it() {
    let (mut cx, held) = plans_on(Net::default());
    click(&mut cx, OPENS);
    assert!(cx.has_text("Make a link"), "{:?}", cx.texts());
    click(&mut cx, "outside-days-30");
    click(&mut cx, MAKES);
    let (key, password) = drawn();
    let sent = cx.host().requests::<Sends>();
    let [
        Op::AddEphemeralKey {
            key: added,
            place,
            rights,
            until,
            proof,
        },
    ] = sent.as_slice()
    else {
        panic!("one key is added: {sent:?}");
    };
    assert_eq!((added, place, rights), (&key, &plans(), &Rights::Read));
    assert_eq!(*until, NOW + 30 * A_DAY);
    let bound = identity::EphemeralUse {
        network: b"dognet".to_vec(),
        place: plans(),
        rights: Rights::Read,
        until: *until,
        by: Some(ME),
    };
    let secret = ed25519_dalek::SigningKey::from_bytes(&[SECRET; 32]);
    let signed = ed25519_dalek::Signer::sign(&secret, &bound.signed());
    assert_eq!(proof, &signed.to_bytes().to_vec());
    moved(&mut cx);
    assert_eq!(held.borrow().links.len(), 1);
    assert!(is_said_open(&cx) & cx.has_text("Opened by you"));
    click(&mut cx, &copy_id(&key));
    let copied = cx.host().requests::<ClipboardWrite>();
    let at = format!("dognet-b5b6ea90/pages/{PLANS}?access={password}");
    assert_eq!(copied, [format!("https://link.example.org/#{at}")]);
}

#[test]
fn a_password_is_kept_before_its_link_is_sent_and_let_go_where_none_was_made() {
    let (mut cx, _) = plans_on(Net::default());
    cx.host().never::<Sends>();
    click(&mut cx, OPENS);
    click(&mut cx, MAKES);
    let (key, _) = drawn();
    assert_eq!(cx.host().requests::<Sends>().len(), 1);
    assert!(!cx.host().requests::<StoreSet>().is_empty(), "it is kept");
    cx.host()
        .handle::<Sends>(|_| Ok(view::testing::refused("unauthorized", "you do not act")));
    cx.host().answer_held::<Sends>();
    cx.run_until_parked();
    assert!(says(&cx, "you do not act"), "{:?}", cx.texts());
    assert!(cx.find(&copy_id(&key)).is_none() & !is_said_open(&cx));
}

#[test]
fn a_closed_network_asks_its_validators_and_opens_nothing_meanwhile() {
    let net = Net {
        is_closed: true,
        ..Net::default()
    };
    let (mut cx, _) = plans_on(net);
    click(&mut cx, OPENS);
    click(&mut cx, MAKES);
    let asked = cx.host().requests::<Votes>();
    let [valset_contract::Op::Ask { motion, note }] = asked.as_slice() else {
        panic!("one vote is asked for: {asked:?}");
    };
    let Motion::Role { role, op } = motion else {
        panic!("identity's op is voted on: {motion:?}");
    };
    let op: Op = abi::decode(op).expect("identity's op");
    let Op::AddEphemeralKey { until, .. } = op else {
        panic!("a key is added: {op:?}");
    };
    assert_eq!(role, abi::role::IDENTITY);
    assert_eq!(until, NOW + 7 * A_DAY);
    assert!(
        note.starts_with("Anyone who has the link can read"),
        "{note}"
    );
    assert!(cx.host().requests::<Sends>().is_empty());
    moved(&mut cx);
    assert!(says(&cx, "Open a link until"), "{:?}", cx.texts());
    assert!(!is_said_open(&cx));
}

#[test]
fn whoever_opened_a_link_or_operates_the_network_ends_it_once_asked() {
    for (by, operates) in [(Some(ME), false), (None, true)] {
        let net = Net {
            links: vec![of(1, by)],
            operates,
            ..Net::default()
        };
        let (mut cx, _) = plans_on(net);
        click(&mut cx, "outside-see");
        click(&mut cx, &end_id(&[1; 32]));
        assert!(says(&cx, "End this link?"), "{:?}", cx.texts());
        click(&mut cx, "outside-end-cancel");
        assert!(!says(&cx, "End this link?") & cx.host().requests::<Sends>().is_empty());
        click(&mut cx, &end_id(&[1; 32]));
        cx.simulate_slide_to("outside-end-confirm");
        cx.run_until_parked();
        let key = vec![1; 32];
        let sent = cx.host().requests::<Sends>();
        assert_eq!(sent, [Op::RemoveEphemeralKey { key }]);
        moved(&mut cx);
        assert!(!is_said_open(&cx), "{:?}", cx.texts());
    }
}

#[test]
fn anothers_link_is_seen_with_who_opened_it_and_only_the_votes_can_be_asked_to_end() {
    let net = Net {
        links: vec![of(1, Some(EDDY)), of(2, None)],
        is_closed: true,
        ..Net::default()
    };
    let (mut cx, _) = plans_on(net);
    click(&mut cx, "outside-see");
    for said in ["Opened by eddy", "Opened by the validators"] {
        assert!(cx.has_text(said), "{said}: {:?}", cx.texts());
    }
    assert!(cx.find(&end_id(&[1; 32])).is_none());
    assert!(cx.find(&copy_id(&[2; 32])).is_none(), "its maker copies it");
    click(&mut cx, &end_id(&[2; 32]));
    cx.simulate_slide_to("outside-end-confirm");
    cx.run_until_parked();
    let asked = cx.host().requests::<Votes>();
    let ends = Motion::Role {
        role: abi::role::IDENTITY.to_owned(),
        op: abi::encode(&Op::RemoveEphemeralKey { key: vec![2; 32] }),
    };
    let is_asked = matches!(
        asked.as_slice(),
        [valset_contract::Op::Ask { motion, .. }] if *motion == ends
    );
    assert!(is_asked, "{asked:?}");
    assert!(is_said_open(&cx), "it opens until they agree");
}
