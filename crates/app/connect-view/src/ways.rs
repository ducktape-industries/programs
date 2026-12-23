//! What can connect from here, and at which address: decided once for the whole page from the doors
//! this app is told of and the reader's own halos.
use ducklink::ChainId;
use halo_contract::{Capability, Op};
use hosting_view::{Door, Hosted, Mine, Row};
use view::methods::HaloDoor;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Product {
    Claude,
    ChatGpt,
    ClaudeCode,
    Codex,
    Other,
}

const CLOUD: [Product; 2] = [Product::Claude, Product::ChatGpt];
const TERMINAL: [Product; 2] = [Product::ClaudeCode, Product::Codex];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reach {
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
    reach: Reach,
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
}

/// Why nothing connects from here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Why {
    /// The validators' vote has not allowed connect what its code needs on a computer here, and the
    /// reader has none.
    Unvoted,
    /// The same, with what the reader's vote would allow.
    Votes(Vec<Op>),
    /// The same, with the reader's vote in.
    Voted,
    NoComputer,
    Elsewhere,
    Barred(Vec<Capability>),
    OldApp,
    OldNode,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Bar {
    Phone,
    Near,
    Port,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Here {
    Reading,
    Unread,
    Nowhere(Why),
    Ways(Vec<Way>),
}

/// The products in the order the page shows them: the ones that connect from here, then the rest by reason.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Offer<'a> {
    pub able: Vec<(Product, &'a Way)>,
    pub barred: Vec<(&'static [Product], Bar)>,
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

fn way(door: &HaloDoor, while_open: bool, mine: &[Mine]) -> Option<Way> {
    let halo = door.halo.as_ref()?;
    let node = mine.iter().find(|node| node.key == *halo)?;
    let address = door.address.as_ref()?;
    let reach = reach(address);
    (reach != Reach::Plain).then(|| Way {
        address: address.clone(),
        node: node.clone(),
        while_open,
        reach,
    })
}

pub(crate) fn is_barred_by_the_vote(row: &Row) -> bool {
    row.lacks.iter().any(|op| matches!(op, Op::Grants { .. }))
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
        .filter_map(|(door, while_open)| match door {
            Some(Door::At(door)) => way(door, while_open, mine),
            _ => None,
        })
        .collect();
    let (open, shut): (Vec<Way>, Vec<Way>) = (ways.into_iter())
        .partition(|way| way.node.slot.is_some() || way.node.computer_lacks.is_empty());
    if !open.is_empty() {
        return Here::Ways(open);
    }
    if let Some(way) = shut.first() {
        return Here::Nowhere(Why::Barred(way.node.computer_lacks.clone()));
    }
    match (node, computer) {
        (_, Door::Untold) => Here::Nowhere(Why::OldApp),
        (None, _) => Here::Reading,
        (Some(Door::At(HaloDoor { halo: None, .. })), _) => Here::Nowhere(Why::OldNode),
        (Some(_), _) => Here::Nowhere(Why::Elsewhere),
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

pub(crate) fn offer(ways: &[Way], touch: bool) -> Offer<'_> {
    let terminal = best(ways, |_| !touch);
    let cloud = best(ways, |reach| matches!(reach, Reach::Public { .. }));
    let claude = best(ways, |reach| reach == Reach::Public { bare: true });
    let way_of = |product: Product| match product {
        Product::Claude => claude,
        Product::ChatGpt => cloud,
        Product::ClaudeCode | Product::Codex => terminal,
        Product::Other => cloud.or(terminal),
    };
    let able = (CLOUD.into_iter())
        .chain(TERMINAL)
        .chain([Product::Other])
        .filter_map(|product| Some((product, way_of(product)?)))
        .collect();
    let bars = [
        (touch, &TERMINAL[..], Bar::Phone),
        (cloud.is_none(), &CLOUD[..], Bar::Near),
        (cloud.is_some() && claude.is_none(), &CLOUD[..1], Bar::Port),
    ];
    let barred = (bars.into_iter())
        .filter_map(|(bars, products, why)| bars.then_some((products, why)))
        .collect();
    Offer { able, barred }
}

pub(crate) fn given(product: Product, network: &ChainId, way: &Way) -> String {
    let network = network.authority();
    let address = connect_contract::resource(&connect_contract::issuer(&way.address));
    match product {
        Product::ClaudeCode => format!(
            "claude mcp add --transport http --scope user {network} {address}; claude mcp login {network}"
        ),
        Product::Codex => format!("codex mcp add {network} --url {address}"),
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
            only_you: false,
            by_vote: false,
            refuses: Vec::new(),
            owner_allows: Vec::new(),
            computer_lacks: Vec::new(),
        }
    }

    fn on(mine: Vec<Mine>) -> Part {
        Part::Allowed(Hosted {
            asks: Vec::new(),
            optional: Vec::new(),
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
    fn on_ones_own_computer_the_terminal_products_connect_and_the_cloud_ones_are_barred() {
        let ways = ways(at("http://127.0.0.1:8844", Some(OWN)), Door::Nowhere);
        let offer = offer(&ways, false);
        assert_eq!(
            products(&offer),
            [Product::ClaudeCode, Product::Codex, Product::Other]
        );
        assert_eq!(offer.barred, [(&CLOUD[..], Bar::Near)]);
    }

    #[test]
    fn at_a_public_address_all_of_them_connect_and_the_cloud_ones_come_first() {
        let ways = ways(at("https://pond.example.org", Some(OWN)), Door::Nowhere);
        let offer = offer(&ways, false);
        let every = [
            Product::Claude,
            Product::ChatGpt,
            Product::ClaudeCode,
            Product::Codex,
            Product::Other,
        ];
        assert_eq!(products(&offer), every);
        assert!(offer.barred.is_empty());
    }

    #[test]
    fn a_phone_bars_what_runs_in_a_terminal() {
        let near = ways(at("http://127.0.0.1:8844", Some(OWN)), Door::Nowhere);
        let offered = offer(&near, true);
        assert!(offered.able.is_empty());
        let both = [(&TERMINAL[..], Bar::Phone), (&CLOUD[..], Bar::Near)];
        assert_eq!(offered.barred, both);
        assert_eq!(offer(&[], true).barred, both);
        let public = ways(at("https://pond.example.org", Some(OWN)), Door::Nowhere);
        let offered = offer(&public, true);
        assert_eq!(
            products(&offered),
            [Product::Claude, Product::ChatGpt, Product::Other]
        );
    }

    #[test]
    fn claude_is_barred_at_an_address_with_a_port() {
        let ways = ways(
            at("https://pond.example.org:8443", Some(OWN)),
            Door::Nowhere,
        );
        let offer = offer(&ways, false);
        assert!(!products(&offer).contains(&Product::Claude));
        assert!(products(&offer).contains(&Product::ChatGpt));
        assert_eq!(offer.barred, [(&CLOUD[..1], Bar::Port)]);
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
    fn a_node_that_outlives_the_app_is_taken_unless_connect_already_stands_on_the_other() {
        let doors = || {
            (
                at("http://127.0.0.1:8844", Some(OWN)),
                at("http://127.0.0.1:9100", Some(APPS)),
            )
        };
        let (node, computer) = doors();
        let ways = ways(node, computer);
        assert!(!offer(&ways, false).able[0].1.while_open);
        let (node, computer) = doors();
        let placed = on(vec![mine(OWN, false), mine(APPS, true)]);
        let Here::Ways(ways) = here(&placed, Some(&node), Some(&computer)) else {
            panic!("no way from here");
        };
        assert!(offer(&ways, false).able[0].1.while_open);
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
        let grants = Op::Grants {
            program: connect_contract::PROGRAM.into(),
            grants: Some(halo_contract::Grants::default()),
        };
        let optional = Op::Optional {
            program: connect_contract::PROGRAM.into(),
            grants: vec![Capability::Screen],
        };
        let row = |lacks: &[&Op]| Row {
            kept: None,
            optional: Vec::new(),
            lacks: lacks.iter().map(|op| (*op).clone()).collect(),
        };
        assert!(is_barred_by_the_vote(&row(&[&optional, &grants])));
        assert!(!is_barred_by_the_vote(&row(&[&optional])));
        for why in [Why::Unvoted, Why::Votes(vec![grants]), Why::Voted] {
            let says = here(&Part::Unallowed(why.clone()), None, None);
            assert_eq!(says, Here::Nowhere(why));
        }
    }
}
