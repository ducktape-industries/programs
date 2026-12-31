//! A page that links open to somebody with no account: the line that tells everyone here, and the sheet
//! where a link is made, copied and ended, on an open network by its maker and on a closed one by asking
//! its validators.
use std::cell::RefCell;

use abi::carrier::valset::FOUND_BY_LINK;
use abi::open::{Later, Open};
use identity_role::{EphemeralKey, Ground, ListedKey, Op, Opening, ResourceAddress, Rights, mock};
use ownership_role::mock::Owns;
use resource_trait::Readers;
use resource_trait::before::Access;
use validators_role::{
    BROWSERS_BY_ADDRESS, Computer, Motion, PageRows, QueryPolicy, Request, Role, Settings,
    VoteStands, Voter, WhichComputers, WhichVotes,
};
use view::methods::{ClipboardWrite, NodeStatus, StoreSet};

use super::left::{Chain, NOTES, PLANS, goes_to, quiet, seated};
use super::*;

type OfIdentity = view::methods::Query<identity_role::Contract>;
type OfOwnership = view::methods::Query<ownership_role::Contract>;
type OfValidators = view::methods::Query<validators_role::Contract>;
type OfProfile = view::methods::Query<profile_trait::Asked>;
type OfPages = view::methods::Query<pages::Pages>;
type Sends = Submit<identity_role::Contract>;
type Votes = Submit<validators_role::Contract>;

const ME: u64 = 15;
const EDDY: u64 = 18;
const NOW: u64 = 1_800_000_000_000;
const A_DAY: u64 = 24 * 60 * 60 * 1000;
const SECRET: u8 = 7;
const LINE: &str = "Anyone with the link sees this, with no account.";
const ADDRESS: &str =
    "Their browser connects to the computer dognet runs on, so they can see its internet address.";
const OPENS: &str = "pages-outside";
const MAKES: &str = "outside-make";
const SHEET: &str = "outside-sheet";
const COMES: &str = "eddy gets a request in Approvals. You get a notice once it is approved. Open it to copy the link here. Nothing opens before that.";

/// What the network holds: the links of the page, the votes about them, and the web page it names to open
/// them.
struct Net {
    page: Option<&'static str>,
    links: Vec<ListedKey>,
    asked: Vec<VoteStands>,
    is_closed: bool,
    /// eddy, who alone votes, agreed ahead to whatever is asked of him.
    agreed_ahead: bool,
    operates: bool,
    is_kept_from_others: bool,
    /// Whether the program at identity's role keeps such links.
    has_links: bool,
    is_found_by_its_link: bool,
    tells_no_browser: bool,
}

impl Default for Net {
    fn default() -> Net {
        Net {
            page: Some("https://link.example.org"),
            links: Vec::new(),
            asked: Vec::new(),
            is_closed: false,
            agreed_ahead: false,
            operates: false,
            is_kept_from_others: false,
            has_links: true,
            is_found_by_its_link: false,
            tells_no_browser: false,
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
        identity_role::Query::EphemeralKeys { place, .. } => {
            let net = net.borrow();
            if !net.has_links {
                let why = "nothing here can be shown to somebody with no account";
                return Err(Error::new(abi::reason::UNSUPPORTED, why));
            }
            let links = net.links.iter().filter(|_| place == Some(plans()));
            Ok(identity_role::Reply::EphemeralKeys(PageRows {
                items: links.map(Open::of).collect(),
                next: None,
            }))
        }
        identity_role::Query::ActsAs { among, on } => {
            let agreed = net.borrow().agreed_ahead & (on == Ground::Agreed(ME));
            let agreed = among.into_iter().filter(|_| agreed);
            Ok(identity_role::Reply::MayActFor(agreed.collect()))
        }
        query => {
            let eddy = identity_role::Profile {
                number: EDDY,
                name: "eddy".to_owned(),
                kind: identity_role::Kind::User,
            };
            let known = mock::found(&[eddy.into()], &query);
            known.ok_or_else(|| view::host::malformed(format!("not asked here: {query:?}")))
        }
    });
    let net = held.clone();
    host.handle::<OfOwnership>(move |query| Ok(owners(&net.borrow(), query)));
    let net = held.clone();
    host.handle::<OfValidators>(move |query| Ok(votes(&net.borrow(), query)));
    let net = held.clone();
    host.handle::<OfProfile>(move |query| Ok(profile(&net.borrow(), query)));
    let net = held.clone();
    host.handle::<Sends>(move |op| {
        let mut net = net.borrow_mut();
        let Op::SetEphemeralKey { key, opens } = op else {
            panic!("no test here sends {op:?}")
        };
        match opens {
            Some(opens) => net.links.push(link(key, opens.until, Some(ME))),
            None => net.links.retain(|link| link.key.key != key),
        }
        Ok(view::testing::applied(Vec::new()))
    });
    let net = held.clone();
    host.handle::<Votes>(move |op| {
        let validators_role::Op::Propose { motion, note, from } = op else {
            panic!("the sheet asks for a vote and casts none: {op:?}")
        };
        assert!(from.is_some(), "how it ended leads back to the sheet");
        let mut net = net.borrow_mut();
        let id = vec![net.asked.len() as u8; 32];
        net.asked.push(VoteStands {
            id,
            motion: Some(Open::of(&motion)),
            voters: Vec::new(),
            from: None,
            asked: Some(Request {
                by: ME,
                note,
                waits_on: vec![EDDY],
                declined: Vec::new(),
            }),
            passed: None,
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

fn owners(net: &Net, query: ownership_role::Query) -> ownership_role::Reply {
    let mine = net.operates.then_some(ME);
    Owns::network_of([EDDY].into_iter().chain(mine)).answer(&query)
}

fn votes(net: &Net, query: validators_role::Query) -> validators_role::Reply {
    use validators_role::{Query, Reply};
    match query {
        Query::Settings { at_height: None } => Reply::Settings(Open::of(&Settings {
            queries: match net.is_closed {
                true => QueryPolicy::Closed,
                false => QueryPolicy::Signed,
            },
            limits: None,
            next_limits: None,
            block_time: None,
            next_block_time: None,
            start: None,
            web: None,
            protocol: None,
            core: None,
            turns: None,
            decisions: None,
            ended: Later(None),
        })),
        Query::Votes {
            of: WhichVotes::Open,
            ..
        } => Reply::Votes {
            needed: 1,
            page: validators_role::PageResponse {
                height: 9,
                items: net.asked.iter().map(Open::of).collect(),
                next: None,
            },
        },
        Query::Computers {
            of: WhichComputers::Epoch,
            ..
        } => Reply::Computers(PageRows {
            items: vec![Open::of(&Computer {
                key: vec![1; 32],
                role: Some(Role::Validator),
                address: None,
                halo: String::new(),
                signs: true,
                speaks: [
                    (FOUND_BY_LINK, net.is_found_by_its_link),
                    (BROWSERS_BY_ADDRESS, net.tells_no_browser),
                ]
                .into_iter()
                .filter(|(_, is_said)| *is_said)
                .map(|(name, _)| name.to_owned())
                .collect(),
                runs: None,
                seating: None,
            })],
            next: None,
        }),
        Query::Voters => Reply::Voters(vec![Open::of(&Voter {
            key: vec![1; 32],
            computer: Some(EDDY),
            votes: Some(EDDY),
        })]),
        query => panic!("unexpected question of the validators: {query:?}"),
    }
}

fn profile(net: &Net, query: profile_trait::Query) -> profile_trait::Reply {
    use profile_trait::{LINKS, Query, Reply, Value};
    match query {
        Query::Entries { names } => {
            assert_eq!(names, [LINKS]);
            Reply::Entries(vec![net.page.map(|page| Value::Text(page.to_owned()))])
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
    cx.host().stand::<identity_role::Contract>().moved();
    cx.host().stand::<validators_role::Contract>().moved();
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
fn a_network_whose_identity_keeps_no_links_offers_none() {
    let net = Net {
        has_links: false,
        ..Net::default()
    };
    let (cx, _) = plans_on(net);
    assert!(cx.find(OPENS).is_none(), "{:?}", cx.texts());
}

#[test]
fn without_a_web_page_the_sheet_says_what_is_open_and_still_lets_me_end_it() {
    for touch in [false, true] {
        let net = Net {
            page: None,
            links: vec![of(1, Some(ME))],
            is_found_by_its_link: true,
            ..Net::default()
        };
        let (mut cx, _) = plans_on(net);
        if touch {
            cx.simulate_touch(true);
            cx.simulate_resize(390., 844.);
            cx.run_until_parked();
            click(&mut cx, "pages-page-open");
        }
        click(&mut cx, OPENS);
        assert!(says(&cx, "Shared by public link. To stop sharing"));
        assert!(cx.has_text(ADDRESS));
        assert!(!says(&cx, "Only whoever made a link"));
        assert!(says(&cx, "You can’t make new public links"));
        assert!(!says(&cx, "If you share a link"));
        assert!(cx.find(MAKES).is_none());
        click(&mut cx, &end_id(&[1; 32]));
        cx.simulate_slide_to("outside-end-confirm");
        cx.run_until_parked();
        moved(&mut cx);
        assert!(cx.has_text("No public links are active."));
        assert!(says(&cx, "You can’t make new public links"));
        assert!(!cx.has_text(ADDRESS));
        assert!(!says(&cx, "Anyone with the link"));
        assert!(!says(&cx, "If you share a link"));
        assert!(cx.find(MAKES).is_none());
        click(&mut cx, "outside-close");
        assert!(cx.find(SHEET).is_none());
    }
}

#[test]
fn opening_the_sheet_checks_again_for_a_link_that_ended_while_the_page_stayed_open() {
    let net = Net {
        page: None,
        links: vec![of(1, Some(ME))],
        ..Net::default()
    };
    let (mut cx, held) = plans_on(net);
    assert!(is_said_open(&cx));
    held.borrow_mut().links[0] = link(vec![1; 32], NOW - 1, Some(ME));
    click(&mut cx, OPENS);
    assert!(!is_said_open(&cx));
    assert!(cx.has_text("No public links are active."));
    assert!(says(&cx, "You can’t make new public links"));
}

#[test]
fn a_link_made_on_an_open_network_opens_the_page_at_once_and_its_maker_copies_it() {
    let (mut cx, held) = plans_on(Net::default());
    click(&mut cx, OPENS);
    assert!(cx.has_text("No public links are active."));
    assert!(says(&cx, "If you share a link"));
    assert!(cx.has_text("Make a link"), "{:?}", cx.texts());
    click(&mut cx, "outside-days-30");
    click(&mut cx, MAKES);
    let (key, password) = drawn();
    let sent = cx.host().requests::<Sends>();
    let [
        Op::SetEphemeralKey {
            key: added,
            opens: Some(opens),
        },
    ] = sent.as_slice()
    else {
        panic!("one key is added: {sent:?}");
    };
    let Opening {
        place,
        rights,
        until,
        proof,
    } = opens;
    assert_eq!((added, place, rights), (&key, &plans(), &Rights::Read));
    assert_eq!(*until, NOW + 30 * A_DAY);
    let bound = identity_role::EphemeralUse {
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
    assert!(is_said_open(&cx) & cx.has_text("Your link"));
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
fn a_closed_network_says_who_approves_a_link_and_where_it_is_once_they_have() {
    let net = Net {
        is_closed: true,
        ..Net::default()
    };
    let (mut cx, held) = plans_on(net);
    click(&mut cx, OPENS);
    for said in ["eddy has to approve it", COMES] {
        assert!(cx.has_text(said), "{said}: {:?}", cx.texts());
    }
    click(&mut cx, MAKES);
    let asked = cx.host().requests::<Votes>();
    let [validators_role::Op::Propose { motion, note, from }] = asked.as_slice() else {
        panic!("one vote is asked for: {asked:?}");
    };
    let back = format!(
        "duck://dognet-b5b6ea90/@{}/{PLANS}/public-link",
        pages::PROGRAM
    );
    assert_eq!(from.as_ref(), Some(&back), "it leads back to the sheet");
    let Motion::Role { role, op } = motion else {
        panic!("identity's op is voted on: {motion:?}");
    };
    let op: Op = abi::decode(op).expect("identity's op");
    let Op::SetEphemeralKey {
        opens: Some(Opening { until, .. }),
        ..
    } = op
    else {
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
    for said in [
        "Waiting for eddy to approve it",
        "You asked for a link until",
    ] {
        assert!(says(&cx, said), "{said}: {:?}", cx.texts());
    }
    assert!(cx.find(MAKES).is_none(), "it was asked for");
    assert!(!is_said_open(&cx));
    approved(&held, until);
    moved(&mut cx);
    assert!(is_said_open(&cx) & cx.has_text("Your link"));
    assert!(!says(&cx, "Waiting for"), "{:?}", cx.texts());
    assert!(cx.find(&copy_id(&drawn().0)).is_some());
}

#[test]
fn whoever_makes_or_approves_a_link_reads_that_it_shows_the_computers_address() {
    for (is_found_by_its_link, tells_no_browser) in
        [(false, false), (false, true), (true, false), (true, true)]
    {
        let is_seen = is_found_by_its_link && !tells_no_browser;
        let net = Net {
            is_closed: true,
            is_found_by_its_link,
            tells_no_browser,
            ..Net::default()
        };
        let (mut cx, _) = plans_on(net);
        click(&mut cx, OPENS);
        assert_eq!(cx.has_text(ADDRESS), is_seen);
        click(&mut cx, MAKES);
        let asked = cx.host().requests::<Votes>();
        let [validators_role::Op::Propose { note, .. }] = asked.as_slice() else {
            panic!("one vote is asked for: {asked:?}");
        };
        let is_told = note.lines().any(|line| line == ADDRESS);
        assert_eq!(is_told, is_seen, "{note}");
    }
}

#[test]
fn a_link_to_the_sheet_opens_the_page_with_it_and_the_pages_own_link_does_not() {
    let sheet = format!("{PLANS}/public-link");
    let leads_there = |shown: PageId, route: &str| {
        let (mut cx, _) = plans_on(Net::default());
        let routes = cx.host().stream::<HostRoute>();
        if shown != PLANS {
            routes.send(shown.to_string());
            cx.run_until_parked();
        }
        assert!(cx.find(SHEET).is_none());
        routes.send(route.to_owned());
        cx.run_until_parked();
        cx.find(SHEET).is_some()
    };
    for shown in [PLANS, NOTES] {
        assert!(leads_there(shown, &sheet), "from {shown}");
        assert!(!leads_there(shown, &PLANS.to_string()), "from {shown}");
    }
}

/// The vote passes: identity opens the key the sheet drew, by nobody's account.
fn approved(held: &Held, until: u64) {
    let mut net = held.borrow_mut();
    net.asked.clear();
    net.links.push(link(drawn().0, until, None));
}

#[test]
fn whoever_a_validator_agreed_with_ahead_is_told_that_the_page_opens_at_once() {
    let net = Net {
        is_closed: true,
        agreed_ahead: true,
        links: vec![of(1, None)],
        ..Net::default()
    };
    let (mut cx, _) = plans_on(net);
    click(&mut cx, OPENS);
    click(&mut cx, "outside-another");
    let agreed = "eddy already agreed to what you ask";
    let at_once = "It opens at once, and you copy the link here.";
    for said in [agreed, at_once, "Make a link"] {
        assert!(cx.has_text(said), "{said}: {:?}", cx.texts());
    }
    assert!(!says(&cx, "gets a request"), "{:?}", cx.texts());
    click(&mut cx, &end_id(&[1; 32]));
    assert!(says(&cx, "Slide to end"), "{:?}", cx.texts());
    assert!(!says(&cx, "stays open"), "{:?}", cx.texts());
    click(&mut cx, "outside-end-cancel");
    click(&mut cx, MAKES);
    assert_eq!(cx.host().requests::<Votes>().len(), 1);
}

#[test]
fn a_declined_link_says_by_whom_and_is_asked_for_again() {
    let net = Net {
        is_closed: true,
        ..Net::default()
    };
    let (mut cx, held) = plans_on(net);
    click(&mut cx, OPENS);
    click(&mut cx, MAKES);
    let mut net = held.borrow_mut();
    let vote = net.asked.first_mut().expect("a link was asked for");
    let asked = vote.asked.as_mut().expect("of the validators' people");
    asked.declined = std::mem::take(&mut asked.waits_on);
    drop(net);
    moved(&mut cx);
    let again = "Nothing was opened. You can ask again.";
    for said in ["eddy declined it", again, COMES] {
        assert!(cx.has_text(said), "{said}: {:?}", cx.texts());
    }
    click(&mut cx, MAKES);
    assert_eq!(cx.host().requests::<Votes>().len(), 2);
}

/// The page itself still waits for answers here, which hold no press.
#[test]
fn a_link_is_asked_for_once_until_the_sheet_has_read_that_it_was() {
    let net = Net {
        is_closed: true,
        ..Net::default()
    };
    let (mut cx, held) = plans_on(net);
    click(&mut cx, OPENS);
    cx.host().never::<OfValidators>();
    click(&mut cx, MAKES);
    assert_eq!(cx.host().requests::<Votes>().len(), 1);
    assert_eq!(cx.interactivity(MAKES).aria.disabled, Some(true));
    cx.host()
        .handle::<OfValidators>(move |query| Ok(votes(&held.borrow(), query)));
    cx.host().answer_held::<OfValidators>();
    cx.run_until_parked();
    assert!(cx.find(MAKES).is_none(), "{:?}", cx.texts());
    assert!(
        says(&cx, "Waiting for eddy to approve it"),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn whoever_has_a_link_makes_another_behind_a_press() {
    let net = Net {
        links: vec![of(1, Some(ME))],
        ..Net::default()
    };
    let (mut cx, held) = plans_on(net);
    click(&mut cx, OPENS);
    assert!(cx.find(MAKES).is_none(), "{:?}", cx.texts());
    click(&mut cx, "outside-another");
    click(&mut cx, MAKES);
    moved(&mut cx);
    assert_eq!(held.borrow().links.len(), 2);
    assert!(cx.find(MAKES).is_none(), "{:?}", cx.texts());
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
        assert_eq!(sent, [Op::SetEphemeralKey { key, opens: None }]);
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
    for said in ["Opened by eddy", "Opened with approval"] {
        assert!(cx.has_text(said), "{said}: {:?}", cx.texts());
    }
    assert!(cx.find(&end_id(&[1; 32])).is_none());
    assert!(cx.find(&copy_id(&[2; 32])).is_none(), "its maker copies it");
    click(&mut cx, &end_id(&[2; 32]));
    let stays = "eddy gets a request in Approvals. The link stays open until it is approved.";
    assert!(says(&cx, stays), "{:?}", cx.texts());
    cx.simulate_slide_to("outside-end-confirm");
    cx.run_until_parked();
    let asked = cx.host().requests::<Votes>();
    let ends = Motion::Role {
        role: abi::role::IDENTITY.to_owned(),
        op: abi::encode(&Op::SetEphemeralKey {
            key: vec![2; 32],
            opens: None,
        }),
    };
    let is_asked = matches!(
        asked.as_slice(),
        [validators_role::Op::Propose { motion, .. }] if *motion == ends
    );
    assert!(is_asked, "{asked:?}");
    assert!(is_said_open(&cx), "it opens until they agree");
}
