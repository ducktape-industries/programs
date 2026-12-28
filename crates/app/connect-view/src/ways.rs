//! What can connect from here, and at which address: decided once for the whole page from the doors
//! this app is told of and the reader's own halos.
use std::net::Ipv4Addr;

use ducklink::ChainId;
use halo_contract::{Capability, Op};
use hosting_view::{Door, Hosted, Mine, Row};
use schedule_view::Waits;
use view::Words;
use view::methods::HaloDoor;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Product {
    Claude,
    ChatGpt,
    ClaudeCode,
    Codex,
    Other,
}

const EVERY: [Product; 5] = [
    Product::Claude,
    Product::ChatGpt,
    Product::ClaudeCode,
    Product::Codex,
    Product::Other,
];
pub(crate) const TERMINAL: [Product; 2] = [Product::ClaudeCode, Product::Codex];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reach {
    /// This computer's own address.
    Loopback,
    /// An https address, `bare` with no port of its own named.
    Public { bare: bool },
    /// Plain http on another computer's address, where no product signs in.
    Plain,
}

/// One of the reader's halos that answers this app, at the address a product is given.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Way {
    pub address: String,
    pub node: Mine,
    pub while_open: bool,
    pub reach: Reach,
}

/// What this network lets connect do on a computer of the reader's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Part {
    /// connect does not run here.
    Absent,
    Unallowed(Why),
    Allowed(Hosted),
}

impl Part {
    pub fn mine(&self) -> &[Mine] {
        match self {
            Part::Allowed(hosted) => &hosted.mine,
            Part::Absent | Part::Unallowed(_) => &[],
        }
    }

    pub fn stands(&self) -> bool {
        self.mine().iter().any(|node| node.slot.is_some())
    }
}

/// Why nothing connects from here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Why {
    /// The validators' vote has not allowed connect what its code needs on a computer here, and the
    /// reader has none.
    Unvoted,
    /// The same, with what the reader's vote would allow and the motions it was read beside.
    Votes(Vec<Op>, Waits),
    /// The same, with the reader's vote in.
    Voted,
    NoComputer,
    Elsewhere,
    Barred(Vec<Capability>),
    OldApp,
    OldNode,
}

/// What is wrong with an address the person typed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fault {
    Scheme,
    /// Something no name holds, or a path of another place.
    More,
    /// A name only this computer or its own network answers to.
    Near,
    Port,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Typed {
    Unfinished,
    Wrong(Fault),
    At(String),
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Here {
    Reading,
    Unread,
    Nowhere(Why),
    /// connect stands on a computer of the reader's, and this page knows no address that leads to one.
    Unled(Why),
    Ways(Vec<Way>),
}

/// Where the address a person types has to lead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Leads<'a> {
    /// connect stands on none of the reader's computers: Allow puts it here before any address helps.
    First(&'a Way),
    Here(&'a Way),
    /// To a computer this page knows no address of.
    Home,
}

/// The products in the order the page shows them: the ones a known address serves, then the ones the
/// person names an address for.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Offer<'a> {
    pub able: Vec<(Product, &'a Way)>,
    pub asks: Vec<Product>,
    pub leads: Leads<'a>,
}

fn reach(address: &str) -> Reach {
    let (scheme, rest) = address.split_once("://").unwrap_or_default();
    let authority = rest.split('/').next().unwrap_or_default();
    let digits = |port: &str| !port.is_empty() && port.bytes().all(|byte| byte.is_ascii_digit());
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) if digits(port) => (host, Some(port)),
        _ => (authority, None),
    };
    if ["127.0.0.1", "localhost", "[::1]"].contains(&host) {
        return Reach::Loopback;
    }
    match scheme {
        "https" => Reach::Public {
            bare: matches!(port, None | Some("443")),
        },
        _ => Reach::Plain,
    }
}

fn way(door: &HaloDoor, when_untold: bool, mine: &[Mine]) -> Option<Way> {
    let halo = door.halo.as_ref()?;
    let node = mine.iter().find(|node| node.key == *halo)?;
    let address = door.address.as_ref()?;
    let reach = reach(address);
    (reach != Reach::Plain).then(|| Way {
        address: address.clone(),
        node: node.clone(),
        while_open: door.ends_with_app.unwrap_or(when_untold),
        reach,
    })
}

pub(crate) fn is_barred_by_the_vote(row: &Row) -> bool {
    let is_needed = |op: &Op| matches!(op, Op::ChangeGrants { .. } | Op::Grants { .. });
    row.lacks.iter().any(is_needed)
}

pub(crate) fn here(part: &Part, node: Option<&Door>, computer: Option<&Door>) -> Here {
    if let Part::Unallowed(why) = part {
        return Here::Nowhere(why.clone());
    }
    let mine = part.mine();
    if mine.is_empty() {
        return Here::Nowhere(Why::NoComputer);
    }
    let Some(computer) = computer else {
        return Here::Reading;
    };
    let told = [(node, false), (Some(computer), true)];
    let ways: Vec<Way> = told
        .into_iter()
        .filter_map(|(door, when_untold)| match door {
            Some(Door::At(door)) => way(door, when_untold, mine),
            _ => None,
        })
        .collect();
    let (open, shut): (Vec<Way>, Vec<Way>) = (ways.into_iter())
        .partition(|way| way.node.slot.is_some() || way.node.computer_lacks.is_empty());
    if !open.is_empty() {
        return Here::Ways(open);
    }
    let why = match (shut.first(), node, computer) {
        (Some(way), _, _) => Why::Barred(way.node.computer_lacks.clone()),
        (None, _, Door::Untold) => Why::OldApp,
        (None, None, _) => return Here::Reading,
        (None, Some(Door::At(HaloDoor { halo: None, .. })), _) => Why::OldNode,
        (None, Some(_), _) => Why::Elsewhere,
    };
    match part.stands() {
        true => Here::Unled(why),
        false => Here::Nowhere(why),
    }
}

fn best(ways: &[Way], reaches: impl Fn(Reach) -> bool) -> Option<&Way> {
    ways.iter()
        .filter(|way| reaches(way.reach))
        .min_by_key(|way| {
            (
                way.node.slot.is_none(),
                way.reach != Reach::Loopback,
                way.while_open,
            )
        })
}

pub(crate) fn offer(ways: &[Way], stands: bool, touch: bool) -> Offer<'_> {
    let terminal = best(ways, |_| !touch);
    let cloud = best(ways, |reach| matches!(reach, Reach::Public { .. }));
    let claude = best(ways, |reach| reach == Reach::Public { bare: true });
    let way_of = |product: &Product| match product {
        Product::Claude => claude,
        Product::ChatGpt => cloud,
        Product::ClaudeCode | Product::Codex => terminal,
        Product::Other => cloud.or(terminal),
    };
    let able = (EVERY.iter())
        .filter_map(|product| Some((*product, way_of(product)?)))
        .collect();
    let asks = (EVERY.into_iter())
        .filter(|product| !TERMINAL.contains(product))
        .filter(|product| way_of(product).is_none())
        .collect();
    let leads = match best(ways, |_| true) {
        Some(way) if way.node.slot.is_some() => Leads::Here(way),
        Some(way) if !stands => Leads::First(way),
        _ => Leads::Home,
    };
    Offer { able, asks, leads }
}

/// Whether the internet can reach a host by this name; none while the name is not whole.
fn is_reached(host: &str) -> Option<bool> {
    let last = host.rsplit('.').next()?;
    if last.bytes().all(|byte| byte.is_ascii_digit()) {
        let ip: Ipv4Addr = host.parse().ok()?;
        let near = [
            ip.is_loopback(),
            ip.is_private(),
            ip.is_link_local(),
            ip.is_unspecified(),
        ];
        return Some(!near.contains(&true));
    }
    let near = last == "localhost" || host.ends_with(".local");
    let whole = host.contains('.') && !host.split('.').any(str::is_empty);
    match (near, whole) {
        (true, _) => Some(false),
        (false, true) => Some(true),
        (false, false) => None,
    }
}

/// An address as this product takes it. The name alone is enough, and a door's whole address, which
/// is this one with the path the page adds, is read as its beginning.
pub(crate) fn typed(product: Product, text: &str) -> Typed {
    let text = text.trim().to_ascii_lowercase();
    let rest = match text.split_once("://") {
        Some(("https", rest)) => rest,
        Some(_) => return Typed::Wrong(Fault::Scheme),
        None => text.as_str(),
    };
    let (authority, path) = rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len()));
    let (host, port) = authority.split_once(':').unwrap_or((authority, "443"));
    let number = port.parse::<u16>().ok();
    let named = |byte: u8| byte.is_ascii_alphanumeric() || b"-.".contains(&byte);
    let door = connect_contract::resource(&connect_contract::issuer(""));
    let clean = [
        host.bytes().all(named),
        port.is_empty() || number.is_some(),
        door.starts_with(path.trim_end_matches('/')),
    ];
    if clean.contains(&false) {
        return Typed::Wrong(Fault::More);
    }
    match (is_reached(host), product, number) {
        (Some(false), _, _) => Typed::Wrong(Fault::Near),
        (None, _, _) | (_, _, None) => Typed::Unfinished,
        (Some(true), _, Some(443)) => Typed::At(format!("https://{host}")),
        (Some(true), Product::Claude, Some(_)) => Typed::Wrong(Fault::Port),
        (Some(true), _, Some(port)) => Typed::At(format!("https://{host}:{port}")),
    }
}

const CLAUDE_ADD: Words = Words::as_is("claude mcp add --transport http --scope user");
const CLAUDE_LOGIN: Words = Words::as_is("claude mcp login");
const CODEX_ADD: Words = Words::as_is("codex mcp add");
const CODEX_AT: Words = Words::as_is("--url");

pub(crate) fn given(product: Product, network: &ChainId, address: &str) -> String {
    let network = network.authority();
    let address = connect_contract::resource(&connect_contract::issuer(address));
    match product {
        Product::ClaudeCode => {
            format!("{CLAUDE_ADD} {network} {address}; {CLAUDE_LOGIN} {network}")
        }
        Product::Codex => format!("{CODEX_ADD} {network} {CODEX_AT} {address}"),
        Product::Claude | Product::ChatGpt | Product::Other => address,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWN: [u8; 32] = [0xa1; 32];
    const APPS: [u8; 32] = [0xa2; 32];
    const THEIRS: [u8; 32] = [0xb1; 32];

    fn mine(key: [u8; 32], placed: bool) -> Mine {
        Mine {
            key: key.to_vec(),
            slot: placed.then_some(4),
            answers: None,
            by_vote: false,
            allowed: Vec::new(),
            refuses: Vec::new(),
            computer_lacks: Vec::new(),
            cannot: Vec::new(),
        }
    }

    fn on(mine: Vec<Mine>) -> Part {
        Part::Allowed(Hosted {
            asks: Vec::new(),
            optional: Vec::new(),
            undecided: false,
            allowed: true,
            runs_on: Vec::new(),
            more: false,
            mine,
        })
    }

    fn at(address: &str, halo: Option<[u8; 32]>) -> Door {
        Door::At(HaloDoor {
            address: Some(address.into()),
            halo: halo.map(|key| key.to_vec()),
            ends_with_app: None,
        })
    }

    fn says(ends_with_app: bool, door: Door) -> Door {
        let Door::At(door) = door else {
            panic!("a door that leads nowhere: {door:?}");
        };
        Door::At(HaloDoor {
            ends_with_app: Some(ends_with_app),
            ..door
        })
    }

    fn products(offer: &Offer<'_>) -> Vec<Product> {
        offer.able.iter().map(|(product, _)| *product).collect()
    }

    fn ways(node: Door, computer: Door) -> Vec<Way> {
        let both = on(vec![mine(OWN, false), mine(APPS, false)]);
        match here(&both, Some(&node), Some(&computer)) {
            Here::Ways(ways) => ways,
            other => panic!("no way from here: {other:?}"),
        }
    }

    #[test]
    fn an_address_reaches_as_far_as_it_says() {
        for own in [
            "http://127.0.0.1:8844",
            "http://localhost:80/",
            "http://[::1]:9",
        ] {
            assert_eq!(reach(own), Reach::Loopback, "{own}");
        }
        for bare in ["https://pond.example.org", "https://pond.example.org:443/"] {
            assert_eq!(reach(bare), Reach::Public { bare: true }, "{bare}");
        }
        let ported = "https://pond.example.org:8443";
        assert_eq!(reach(ported), Reach::Public { bare: false });
        for plain in ["http://192.168.0.4:8844", "http://pond.example.org", ""] {
            assert_eq!(reach(plain), Reach::Plain, "{plain}");
        }
    }

    #[test]
    fn on_ones_own_computer_the_terminal_products_connect_and_the_cloud_ones_ask_for_an_address() {
        let ways = ways(at("http://127.0.0.1:8844", Some(OWN)), Door::Nowhere);
        let offer = offer(&ways, false, false);
        assert_eq!(
            products(&offer),
            [Product::ClaudeCode, Product::Codex, Product::Other]
        );
        assert_eq!(offer.asks, [Product::Claude, Product::ChatGpt]);
        assert_eq!(offer.leads, Leads::First(&ways[0]));
    }

    #[test]
    fn a_typed_address_leads_where_connect_stands_and_allow_comes_first_where_it_stands_nowhere() {
        let near = || at("http://127.0.0.1:8844", Some(OWN));
        let on_both = |own: bool, apps: bool| on(vec![mine(OWN, own), mine(APPS, apps)]);
        let cases = [
            (on_both(true, false), "here"),
            (on_both(false, true), "home"),
            (on_both(false, false), "first"),
        ];
        for (part, expected) in cases {
            let Here::Ways(ways) = here(&part, Some(&near()), Some(&Door::Nowhere)) else {
                panic!("the reader's own node answers here");
            };
            let leads = match offer(&ways, part.stands(), false).leads {
                Leads::First(_) => "first",
                Leads::Here(_) => "here",
                Leads::Home => "home",
            };
            assert_eq!(leads, expected);
        }
    }

    #[test]
    fn a_typed_address_is_taken_once_it_is_one_the_internet_reaches() {
        let whole = "https://duet.example.org";
        for text in [
            whole,
            "duet.example.org",
            " Https://Duet.example.org/ ",
            "https://duet.example.org:443",
            "https://duet.example.org/v1/lane/ducktape-industries/connect/mcp/http",
            "https://duet.example.org/v1/lane/ducktape-industries/connect/mcp/http/mcp",
        ] {
            assert_eq!(
                typed(Product::Claude, text),
                Typed::At(whole.into()),
                "{text}"
            );
        }
        let ip = "https://203.0.113.9";
        assert_eq!(typed(Product::ChatGpt, ip), Typed::At(ip.into()));
        let ported = "https://duet.example.org:8443";
        for product in [Product::ChatGpt, Product::Other] {
            assert_eq!(typed(product, ported), Typed::At(ported.into()));
        }
    }

    #[test]
    fn what_is_wrong_with_a_typed_address_is_told_and_what_is_not_whole_yet_is_not() {
        let says = |text: &str| typed(Product::Claude, text);
        for text in [
            "",
            "https:/",
            "https://",
            "https://duet",
            "https://duet.",
            "https://192.168",
            "https://duet.example.org:",
        ] {
            assert_eq!(says(text), Typed::Unfinished, "{text}");
        }
        let wrong = [
            ("http://duet.example.org", Fault::Scheme),
            ("ducktape://duet.example.org", Fault::Scheme),
            ("https://duet example.org", Fault::More),
            ("https://me@duet.example.org", Fault::More),
            ("https://duet.example.org:door", Fault::More),
            ("https://duet.example.org:99999", Fault::More),
            ("https://duet.example.org/sign-in", Fault::More),
            ("https://duet.example.org/?from=mail", Fault::More),
            ("localhost:8844", Fault::Near),
            ("https://127.0.0.1:8844", Fault::Near),
            ("https://192.168.0.4", Fault::Near),
            ("https://mac-mini.local", Fault::Near),
            ("https://duet.example.org:8443", Fault::Port),
        ];
        for (text, fault) in wrong {
            assert_eq!(says(text), Typed::Wrong(fault), "{text}");
        }
    }

    #[test]
    fn at_a_public_address_all_of_them_connect_and_the_cloud_ones_come_first() {
        let ways = ways(at("https://pond.example.org", Some(OWN)), Door::Nowhere);
        let offer = offer(&ways, true, false);
        assert_eq!(products(&offer), EVERY);
        assert!(offer.asks.is_empty());
    }

    #[test]
    fn a_phone_offers_nothing_that_runs_in_a_terminal() {
        let cloud = [Product::Claude, Product::ChatGpt, Product::Other];
        let unled = offer(&[], true, true);
        assert!(unled.able.is_empty());
        assert_eq!(unled.asks, cloud);
        assert_eq!(unled.leads, Leads::Home);
        let public = ways(at("https://pond.example.org", Some(OWN)), Door::Nowhere);
        let offered = offer(&public, true, true);
        assert_eq!(products(&offered), cloud);
        assert!(offered.asks.is_empty());
    }

    #[test]
    fn claude_asks_for_an_address_of_its_own_where_the_known_one_has_a_port() {
        let ways = ways(
            at("https://pond.example.org:8443", Some(OWN)),
            Door::Nowhere,
        );
        let offer = offer(&ways, false, false);
        assert_eq!(products(&offer), EVERY[1..]);
        assert_eq!(offer.asks, [Product::Claude]);
    }

    #[test]
    fn on_another_ones_network_the_halo_this_app_runs_is_the_way() {
        let ways = ways(
            at("https://friend.example.org", Some(THEIRS)),
            at("http://127.0.0.1:9100", Some(APPS)),
        );
        let [only] = ways.as_slice() else {
            panic!("one way: {ways:?}");
        };
        assert!(only.while_open);
        assert_eq!(only.address, "http://127.0.0.1:9100");
    }

    #[test]
    fn a_halo_works_while_the_app_is_open_only_where_the_app_says_that_it_ends_with_it() {
        let away = || at("https://friend.example.org", Some(THEIRS));
        for ends_with_app in [true, false] {
            let own = says(ends_with_app, at("http://127.0.0.1:8844", Some(OWN)));
            let ways = ways(away(), own);
            let open: Vec<bool> = ways.iter().map(|way| way.while_open).collect();
            assert_eq!(open, [ends_with_app]);
        }
    }

    #[test]
    fn a_node_that_outlives_the_app_is_taken_unless_connect_already_stands_on_the_other() {
        let doors = || {
            (
                at("http://127.0.0.1:8844", Some(OWN)),
                at("http://127.0.0.1:9100", Some(APPS)),
            )
        };
        let (node, computer) = doors();
        let ways = ways(node, computer);
        assert!(!offer(&ways, false, false).able[0].1.while_open);
        let (node, computer) = doors();
        let placed = on(vec![mine(OWN, false), mine(APPS, true)]);
        let Here::Ways(ways) = here(&placed, Some(&node), Some(&computer)) else {
            panic!("no way from here");
        };
        assert!(offer(&ways, true, false).able[0].1.while_open);
    }

    #[test]
    fn where_nothing_connects_the_reason_is_the_first_thing_in_the_way() {
        let own = on(vec![mine(OWN, false)]);
        let none = on(Vec::new());
        let nowhere = |part: &Part, node: Option<Door>, computer: Door| match here(
            part,
            node.as_ref(),
            Some(&computer),
        ) {
            Here::Nowhere(why) => Some(why),
            Here::Reading => None,
            other => panic!("{other:?}"),
        };
        let friend = || Some(at("https://friend.example.org", Some(THEIRS)));
        assert_eq!(
            nowhere(&none, friend(), Door::Nowhere),
            Some(Why::NoComputer)
        );
        assert_eq!(nowhere(&own, friend(), Door::Nowhere), Some(Why::Elsewhere));
        let lan = Some(at("http://192.168.0.4:8844", Some(OWN)));
        assert_eq!(nowhere(&own, lan, Door::Nowhere), Some(Why::Elsewhere));
        let introduced = Some(Door::At(HaloDoor {
            address: None,
            halo: Some(OWN.to_vec()),
            ends_with_app: None,
        }));
        assert_eq!(
            nowhere(&own, introduced, Door::Nowhere),
            Some(Why::Elsewhere)
        );
        assert_eq!(
            nowhere(&own, Some(Door::Untold), Door::Untold),
            Some(Why::OldApp)
        );
        let old = Some(at("http://127.0.0.1:8844", None));
        assert_eq!(nowhere(&own, old, Door::Nowhere), Some(Why::OldNode));
        assert_eq!(nowhere(&own, None, Door::Nowhere), None);
        let standing = on(vec![mine(OWN, true)]);
        let unled = here(&standing, friend().as_ref(), Some(&Door::Nowhere));
        assert_eq!(unled, Here::Unled(Why::Elsewhere));
        let absent = here(&Part::Absent, None, None);
        assert_eq!(absent, Here::Nowhere(Why::NoComputer));
        assert_eq!(here(&own, None, None), Here::Reading);
        let barring = on(vec![Mine {
            refuses: vec![Capability::Http],
            computer_lacks: vec![Capability::Http],
            ..mine(OWN, false)
        }]);
        let near = Some(at("http://127.0.0.1:8844", Some(OWN)));
        let lacks = vec![Capability::Http];
        assert_eq!(
            nowhere(&barring, near, Door::Nowhere),
            Some(Why::Barred(lacks))
        );
    }

    #[test]
    fn only_what_the_code_needs_bars_connect_until_the_vote_allows_it() {
        let grants = Op::ChangeGrants {
            program: connect_contract::PROGRAM.into(),
            add: halo_contract::Grants::default(),
            remove: halo_contract::Grants::default(),
        };
        let optional = Op::ChangeOptional {
            program: connect_contract::PROGRAM.into(),
            add: vec![Capability::Screen],
            remove: Vec::new(),
        };
        let row = |lacks: &[&Op]| Row {
            kept: None,
            optional: Vec::new(),
            lacks: lacks.iter().map(|op| (*op).clone()).collect(),
            undecided: None,
        };
        assert!(is_barred_by_the_vote(&row(&[&optional, &grants])));
        assert!(!is_barred_by_the_vote(&row(&[&optional])));
        for why in [
            Why::Unvoted,
            Why::Votes(vec![grants], Waits::default()),
            Why::Voted,
        ] {
            let says = here(&Part::Unallowed(why.clone()), None, None);
            assert_eq!(says, Here::Nowhere(why));
        }
    }
}
