//! Outside agents on a fake host: from what a person presses to what the network and the products are
//! given, at each kind of address and in both languages, and what moves while it is open.
use super::*;
use ::program::requires;
use abi::open::Later;
use connect_contract::Product as Through;
use halo_contract::Capability as Grant;
use halo_contract::Contract as Halo;
use std::cell::RefCell;
use std::rc::Rc;
use view::methods::{
    BlobSection, ChainDoor, Description, HaloDoor, HostMethods, Hosted as Answers, LinkPlace,
    LinkVisit, ProgramDescribe, Query as Asked, Sectioned, refusal,
};
use view::testing::{Standings, TestAppContext, applied};

const ME: u64 = 21;
const HERE: [u8; 32] = [0xa1; 32];
const THEIRS: [u8; 32] = [0xb2; 32];
const NEAR: &str = "http://127.0.0.1:8844";
const FAR: &str = "https://mina.example.org";
const DOOR: &str = "/v1/lane/ducktape-industries/connect/mcp/http";
const MCP: &str = "/v1/lane/ducktape-industries/connect/mcp/http/mcp";
const NEEDS: [Grant; 4] = [Grant::Http, Grant::Lane, Grant::Secrets, Grant::Submit];

struct Scene {
    address: &'static str,
    halo: Option<[u8; 32]>,
    tells: bool,
    owns: bool,
    placed: bool,
    unsaid: Vec<Grant>,
    unaccepted: Vec<Grant>,
    row: Vec<Grant>,
    voters: u64,
    votes: bool,
    connected: Vec<Connection>,
}

impl Scene {
    fn at(address: &'static str) -> Scene {
        Scene {
            address,
            halo: Some(HERE),
            tells: true,
            owns: true,
            placed: true,
            unsaid: Vec::new(),
            unaccepted: Vec::new(),
            row: NEEDS.to_vec(),
            voters: 1,
            votes: false,
            connected: Vec::new(),
        }
    }
}

fn through(account: u64, name: &str, product: &str) -> Connection {
    Connection {
        account,
        name: name.into(),
        products: vec![Open::from(Through {
            name: product.into(),
            host: "claude.ai".into(),
        })],
    }
}

fn halo_answers(
    cx: &TestAppContext,
    scene: &Scene,
    placed: Rc<RefCell<bool>>,
    row: Rc<RefCell<Vec<Grant>>>,
) {
    let grants = NEEDS.to_vec();
    let mut may = vec![Grant::Http, Grant::Secrets];
    may.retain(|grant| !scene.unsaid.contains(grant));
    let mut accepts = grants.clone();
    accepts.retain(|grant| !scene.unaccepted.contains(grant));
    let owns = scene.owns;
    let listed = halo_contract::Node {
        key: HERE.to_vec(),
        owner: Some(ME),
        asks: None,
        since: 1,
    };
    cx.host().handle::<Asked<Halo>>(move |query| {
        use halo_contract::{Placement, Query, Reply};
        let slot = placed.borrow().then(|| Placement {
            id: 4,
            node: HERE.to_vec(),
            program: PROGRAM.into(),
            code: abi::BlobId::Sha256([1; 32]),
            grants: grants.clone(),
            folder: None,
            by: ME,
            since: 2,
        });
        Ok(match query {
            Query::Grants { .. } => {
                let row = row.borrow().clone();
                Reply::Grants((!row.is_empty()).then(|| halo_contract::Grants {
                    grants: row,
                    targets: Vec::new(),
                }))
            }
            Query::Optional { .. } => Reply::Optional(Vec::new()),
            Query::SlotsOf { .. } => Reply::SlotsOf {
                height: 10,
                placements: slot.into_iter().collect(),
                next: None,
            },
            Query::NodesOf { .. } => Reply::Nodes {
                height: 10,
                nodes: owns.then(|| listed.clone()).into_iter().collect(),
                next: None,
            },
            Query::Hosting { .. } => Reply::Hosting(Some(halo_contract::Hosting {
                node: listed.clone(),
                chain_places: false,
                allowed: vec![Grant::Lane, Grant::Submit],
                takes: Vec::new(),
            })),
            Query::Machine { .. } => Reply::Machine(Some(accepts.clone())),
            Query::DoesThere { .. } => Reply::DoesThere(Some(Open::from(there(may.clone(), slot)))),
            Query::Lent { .. } => Reply::Lent(Some(Open::from(halo_contract::Lent {
                share: Open::from(halo_contract::Share::default()),
                most: None,
                anyone: Later(false),
            }))),
            Query::Lacks { .. } => Reply::Lacks(Vec::new()),
            other => panic!("unexpected query: {other:?}"),
        })
    });
}

/// connect on the reader's computer as halo tells it: what its owner lets it do there, and whether it stands.
fn there(may: Vec<Grant>, slot: Option<halo_contract::Placement>) -> halo_contract::Does {
    let placing = vec![Grant::Http, Grant::Secrets];
    let asks = placing.iter().filter(|power| !may.contains(power));
    let asks: Vec<Grant> = asks.copied().collect();
    halo_contract::Does {
        program: PROGRAM.into(),
        for_owners: true,
        stands: slot.map(|slot| halo_contract::Stands {
            id: slot.id,
            callers: Some(vec![ME]),
            for_its_owner: false,
            unrunnable: None,
        }),
        lacks: Vec::new(),
        kept_back: asks.clone(),
        asks: Later(asks),
        may: Later(may),
        placing: Later(placing),
        listed: Later(Some(vec![ME])),
    }
}

fn stated() -> Option<Vec<u8>> {
    let halo = requires::StatedHalo {
        grants: NEEDS.to_vec(),
        targets: Vec::new(),
        optional: Vec::new(),
    };
    let stated = requires::Stated {
        halo: Some(halo),
        ..requires::Stated::default()
    };
    Some(requires::write(&stated))
}

fn valset_answers(cx: &TestAppContext, scene: &Scene, row: Rc<RefCell<Vec<Grant>>>) {
    use valset_contract::{
        Contract as Valset, Decision, Later, Op, PageResponse, Query, Reply, Voted, Waiting,
    };
    let (votes, needed) = (scene.votes, scene.voters);
    let pending = Rc::new(RefCell::new(Vec::new()));
    let taken = pending.clone();
    cx.host().handle::<Asked<Valset>>(move |query| {
        Ok(match query {
            Query::Voices { .. } => Reply::Voices(match votes {
                true => vec![vec![9; 32]],
                false => Vec::new(),
            }),
            Query::Decision { .. } => Reply::Decision(Some(Decision {
                height: 1,
                outcome: valset_contract::Outcome::Applied,
            })),
            Query::Waiting { .. } => Reply::Waiting {
                needed,
                page: PageResponse {
                    height: 10,
                    items: pending.borrow().clone(),
                    next: None,
                },
            },
            other => panic!("unexpected query: {other:?}"),
        })
    });
    cx.host()
        .handle::<ProgramDescribe>(|_| Ok(Some(Description::default())));
    cx.host().handle::<Submit<Valset>>(move |op| {
        let Op::Vote(motion) = op else {
            panic!("a page of connections only votes: {op:?}");
        };
        match needed {
            1 => drop(row.replace(NEEDS.to_vec())),
            _ => taken.borrow_mut().push(Open::from(Waiting {
                motion: motion.into(),
                voters: vec![vec![9; 32]],
                from: Later(None),
            })),
        }
        Ok(applied(Vec::new()))
    });
    let voted = match needed {
        1 => Voted::Enacted,
        needed => Voted::Counted { votes: 1, needed },
    };
    cx.host()
        .handle::<ChainTx>(move |_| Ok(Some(vote_at(&voted))));
}

fn vote_at(voted: &valset_contract::Voted) -> Located {
    let output = abi::encode(voted);
    Located {
        tx: Tx {
            target: valset_contract::PROGRAM.into(),
            receipt: Some(Receipt {
                program: valset_contract::PROGRAM.into(),
                outcome: Outcome::Applied { output },
                events: Vec::new(),
                nested: Vec::new(),
            }),
            ..Tx::default()
        },
        ..Located::default()
    }
}

fn without_doors(cx: &TestAppContext) {
    let kinds: Vec<String> = view::methods::ALL
        .iter()
        .filter(|kind| **kind != ChainDoor::KIND)
        .map(|kind| (*kind).to_owned())
        .collect();
    cx.host().handle::<HostMethods>(move |()| {
        Ok(Answers {
            level: view::wire::WIRE_LEVEL,
            kinds: kinds.clone(),
        })
    });
    cx.host()
        .refuse::<ChainDoor>(refusal::UNKNOWN_REQUEST, "unknown request `chain.door`");
}

fn opened(scene: Scene, touch: bool, locale: &str) -> TestAppContext {
    opened_beside(scene, touch, locale).0
}

struct Networks {
    halo: Standings<Halo>,
    valset: Standings<valset_contract::Contract>,
    connect: Standings<Connect>,
    connected: Rc<RefCell<Vec<Connection>>>,
}

fn opened_beside(scene: Scene, touch: bool, locale: &str) -> (TestAppContext, Networks) {
    let mut cx = TestAppContext::new();
    let session = cx.host().stream::<HostSession>();
    let halo = scene.halo.map(|key| key.to_vec());
    let address = scene.address.to_owned();
    cx.host().handle::<ChainDoor>(move |at| {
        Ok(match at {
            HaloAt::Node => Some(HaloDoor {
                address: Some(address.clone()),
                halo: halo.clone(),
                ends_with_app: Some(false),
            }),
            HaloAt::Computer => None,
        })
    });
    if !scene.tells {
        without_doors(&cx);
    }
    let placed = Rc::new(RefCell::new(scene.placed));
    let row = Rc::new(RefCell::new(scene.row.clone()));
    halo_answers(&cx, &scene, placed.clone(), row.clone());
    valset_answers(&cx, &scene, row);
    cx.host().handle::<Submit<Halo>>(move |_| {
        *placed.borrow_mut() = true;
        Ok(applied(Vec::new()))
    });
    cx.host()
        .handle::<BlobSection>(|_| Ok(Some(Sectioned { section: stated() })));
    cx.host().handle::<Asked<programs_contract::Contract>>(|_| {
        Ok(programs_contract::Reply::Program {
            height: 10,
            entry: Some(programs_contract::Entry {
                program: PROGRAM.into(),
                code: abi::BlobId::Sha256([1; 32]),
                params: Vec::new(),
            }),
        })
    });
    let connected = Rc::new(RefCell::new(scene.connected));
    let answered = connected.clone();
    cx.host()
        .handle::<Asked<Connect>>(move |query| match query {
            connect_contract::Query::Connected { by: ME, .. } => Ok(
                connect_contract::Reply::Connected(connect_contract::PageRows {
                    items: answered.borrow().iter().map(Open::of).collect(),
                    next: None,
                }),
            ),
            connect_contract::Query::Connected { .. } => Ok(connect_contract::Reply::Connected(
                connect_contract::PageRows {
                    items: Vec::new(),
                    next: None,
                },
            )),
            other => panic!("unexpected query: {other:?}"),
        });
    cx.host()
        .handle::<Submit<Connect>>(|_| Ok(applied(Vec::new())));
    cx.host().handle::<ClipboardWrite>(|_| Ok(()));
    cx.host().handle::<LinkVisit>(|_| Ok(()));
    let networks = Networks {
        halo: cx.host().stand::<Halo>(),
        valset: cx.host().stand::<valset_contract::Contract>(),
        connect: cx.host().stand::<Connect>(),
        connected,
    };
    cx.open::<Outside>();
    cx.simulate_locale(&[locale]);
    cx.simulate_touch(touch);
    session.send(Session {
        connected: true,
        chain_id: "mina#1f0c2ab4".into(),
        account: Some(ME),
        signer: "09".repeat(32),
        endpoint: scene.address.into(),
        ..Default::default()
    });
    cx.run_until_parked();
    (cx, networks)
}

fn is_busy(cx: &TestAppContext, id: &str) -> bool {
    cx.interactivity(id).aria.busy
}

fn copied(cx: &mut TestAppContext) {
    cx.simulate_click("connect-copy");
    cx.run_until_parked();
}

fn gives_a_line(cx: &TestAppContext) -> bool {
    cx.texts().iter().any(|text| text.contains(MCP))
}

fn ordered(cx: &TestAppContext, names: &[&str]) -> bool {
    let texts = cx.texts();
    let places: Vec<Option<usize>> = names
        .iter()
        .map(|name| texts.iter().position(|text| text == name))
        .collect();
    places.iter().all(Option::is_some) && places.is_sorted()
}

#[test]
fn on_ones_own_computer_claude_code_is_given_the_line_that_adds_it_and_signs_it_in() {
    let mut cx = opened(Scene::at(NEAR), false, "ko-KR");
    assert!(ordered(
        &cx,
        &["Claude Code", "Codex", "다른 제품", "Claude", "ChatGPT"]
    ));
    assert!(!cx.has_text("연결됨"), "{:?}", cx.texts());
    cx.simulate_click("connect-claude-code");
    copied(&mut cx);
    let line = format!(
        "claude mcp add --transport http --scope user mina-1f0c2ab4 {NEAR}{MCP}; claude mcp login mina-1f0c2ab4"
    );
    assert_eq!(cx.host().requests::<ClipboardWrite>(), [line]);
    assert_eq!(cx.answers(), [(1, "복사됨")]);
}

#[test]
fn codex_is_given_its_own_line_and_another_product_the_address_alone() {
    let mut cx = opened(Scene::at(NEAR), false, "en-US");
    cx.simulate_click("connect-codex");
    assert!(cx.has_text(&format!("codex mcp add mina-1f0c2ab4 --url {NEAR}{MCP}")));
    cx.simulate_click("connect-other");
    assert!(cx.has_text(&format!("{NEAR}{MCP}")), "{:?}", cx.texts());
    assert!(!cx.has_text("Help"));
    cx.simulate_click("connect-other");
    assert!(!cx.has_text(&format!("{NEAR}{MCP}")));
}

#[test]
fn at_a_public_address_claude_is_given_the_address_and_its_makers_page() {
    for touch in [false, true] {
        let mut cx = opened(Scene::at(FAR), touch, "en-US");
        assert!(ordered(&cx, &["Claude", "ChatGPT", "Another product"]));
        assert_eq!(cx.has_text("Claude Code"), !touch);
        cx.simulate_click("connect-claude");
        assert!(cx.has_text(&format!("{FAR}{MCP}")));
        cx.simulate_click("connect-page-of");
        assert_eq!(
            cx.host().visited(LinkPlace::Here),
            ["https://claude.ai/customize/connectors"]
        );
    }
}

#[test]
fn on_ones_own_computer_claude_is_given_its_line_from_the_https_address_a_person_types() {
    let mut cx = opened(Scene::at(NEAR), false, "ko-KR");
    cx.simulate_click("connect-claude");
    let tunnel = format!(
        "주소가 없으면 터널을 만들어 {NEAR}에 연결하고, 아래 경로만 여세요. 전부 열면 주소를 아는 사람은 누구나 이 네트워크의 암호화되지 않은 글을 읽을 수 있습니다."
    );
    assert!(ordered(
        &cx,
        &["이 컴퓨터로 이어지는 https 주소를 넣으세요.", &tunnel, DOOR]
    ));
    copied(&mut cx);
    assert_eq!(cx.host().requests::<ClipboardWrite>(), [DOOR]);
    cx.simulate_input("connect-address", "https://duet");
    assert!(cx.has_text(&tunnel), "{:?}", cx.texts());
    cx.simulate_input("connect-address", "https://duet.example.org/");
    assert!(!cx.has_text(&tunnel), "{:?}", cx.texts());
    assert!(cx.answers().is_empty());
    let unchecked =
        "이 주소가 어디로 이어지는지는 확인하지 않았습니다. 연결되면 아래에 나타납니다.";
    let line = format!("https://duet.example.org{MCP}");
    assert!(ordered(&cx, &[unchecked, &line]), "{:?}", cx.texts());
    copied(&mut cx);
    assert_eq!(
        cx.host().requests::<ClipboardWrite>(),
        [DOOR.to_owned(), line.clone()]
    );
    assert_eq!(cx.answers(), [(2, "복사됨")]);
    cx.simulate_click("connect-chatgpt");
    assert!(cx.has_text(&line), "{:?}", cx.texts());
    assert!(cx.answers().is_empty());
    copied(&mut cx);
    cx.simulate_input("connect-address", "https://other.example.org");
    assert!(cx.answers().is_empty());
}

#[test]
fn an_address_that_cannot_work_says_what_is_wrong_and_gives_no_line() {
    let mut cx = opened(Scene::at(NEAR), false, "ko-KR");
    cx.simulate_click("connect-claude");
    let wrong = [
        (
            "http://duet.example.org",
            "https://로 시작하는 주소만 쓸 수 있습니다.",
        ),
        (
            "https://duet.example.org/sign-in",
            "https://와 이름만 넣으세요. 그 뒤에는 아무것도 붙이지 않습니다.",
        ),
        (
            "https://192.168.0.4:8844",
            "인터넷에서는 닿지 않는 주소입니다.",
        ),
        (
            "https://duet.example.org:8443",
            "포트 번호가 붙지 않은 https 주소에만 연결됩니다.",
        ),
    ];
    for (address, says) in wrong {
        cx.simulate_input("connect-address", address);
        assert!(cx.has_text(says), "{address}: {:?}", cx.texts());
        assert!(!gives_a_line(&cx), "{address}: {:?}", cx.texts());
    }
    cx.simulate_click("connect-chatgpt");
    let line = format!("https://duet.example.org:8443{MCP}");
    assert!(cx.has_text(&line), "{:?}", cx.texts());
}

#[test]
fn at_an_address_with_a_port_claude_alone_asks_for_another() {
    let mut cx = opened(Scene::at("https://mina.example.org:8443"), false, "ko-KR");
    assert!(ordered(&cx, &["ChatGPT", "Claude Code", "Claude"]));
    cx.simulate_click("connect-claude");
    assert!(
        cx.has_text("내 컴퓨터로 이어지는, 포트 번호 없는 https 주소를 넣으세요."),
        "{:?}",
        cx.texts()
    );
    cx.simulate_input("connect-address", FAR);
    assert!(cx.has_text(&format!("{FAR}{MCP}")), "{:?}", cx.texts());
}

#[test]
fn away_from_the_computer_connect_stands_on_a_typed_address_still_connects() {
    for touch in [false, true] {
        let scene = Scene {
            halo: Some(THEIRS),
            ..Scene::at(FAR)
        };
        let mut cx = opened(scene, touch, "ko-KR");
        assert!(ordered(
            &cx,
            &["Claude", "ChatGPT", "다른 제품", "Claude Code, Codex"]
        ));
        let terminal = match touch {
            true => "터미널에서 쓰는 제품이라, 컴퓨터에서 이 화면을 열어 연결하세요.",
            false => {
                "이 네트워크에 들어와 있는 내 컴퓨터의 앱에서 이 화면을 열어 연결하세요. ‘노드’에서 해당 컴퓨터를 확인할 수 있습니다."
            }
        };
        assert!(cx.has_text(terminal), "{:?}", cx.texts());
        cx.simulate_click("connect-claude");
        assert!(ordered(
            &cx,
            &[
                "내 컴퓨터로 이어지는 https 주소를 넣으세요.",
                "주소가 없으면 그 컴퓨터에서 이 화면을 열어 만드는 법을 보세요.",
            ]
        ));
        cx.simulate_input("connect-address", "duet.example.org");
        let line = format!("https://duet.example.org{MCP}");
        assert!(cx.has_text(&line), "{:?}", cx.texts());
    }
}

#[test]
fn an_address_is_asked_for_only_after_allow_put_connect_on_the_readers_halo() {
    let scene = Scene {
        placed: false,
        ..Scene::at(NEAR)
    };
    let (mut cx, networks) = opened_beside(scene, false, "en-US");
    cx.simulate_click("connect-claude");
    assert!(
        cx.has_text("Once, before the first one: let outside products in through this computer.")
    );
    assert_eq!(cx.field_text("connect-address"), None);
    cx.simulate_click("connect-allow");
    networks.halo.moved();
    cx.run_until_parked();
    assert_eq!(cx.field_text("connect-address").as_deref(), Some(""));
}

#[test]
fn where_connect_stands_on_no_computer_a_phone_is_sent_to_one() {
    let scene = Scene {
        halo: Some(THEIRS),
        placed: false,
        ..Scene::at(FAR)
    };
    let cx = opened(scene, true, "ko-KR");
    assert!(cx.has_text("이 네트워크에 들어와 있는 내 컴퓨터의 앱에서 이 화면을 열어 연결하세요. ‘노드’에서 해당 컴퓨터를 확인할 수 있습니다."));
    assert!(cx.find("connect-claude").is_none(), "{:?}", cx.texts());
}

#[test]
fn the_first_time_allow_puts_connect_on_the_readers_halo_and_the_line_follows() {
    let powers = vec![Grant::Http, Grant::Secrets];
    let scene = Scene {
        placed: false,
        unsaid: powers.clone(),
        ..Scene::at(NEAR)
    };
    let (mut cx, networks) = opened_beside(scene, false, "ko-KR");
    cx.simulate_click("connect-codex");
    assert!(!cx.texts().iter().any(|text| text.contains(MCP)));
    let lets = "허용하면 이 컴퓨터에서 이런 일도 할 수 있습니다: 인터넷 접속, 키와 로그인 정보를 봉인해 보관.";
    assert!(cx.has_text(lets), "{:?}", cx.texts());
    cx.simulate_click("connect-allow");
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<Submit<Halo>>(),
        [halo_contract::Op::Place {
            node: HERE.to_vec(),
            program: PROGRAM.into(),
            does: powers,
            callers: halo_contract::Callers::Named(Vec::new()),
        }],
        "one press, one act"
    );
    networks.halo.moved();
    cx.run_until_parked();
    assert!(
        cx.texts().iter().any(|text| text.contains(MCP)),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn a_product_shows_once_by_its_own_name_and_beside_the_name_a_person_gave() {
    let scene = Scene {
        connected: vec![through(41, "듀엣", "Claude"), through(42, "Codex", "Codex")],
        ..Scene::at(FAR)
    };
    let cx = opened(scene, false, "ko-KR");
    assert!(ordered(&cx, &["다른 제품", "연결됨", "듀엣"]));
    let codex = cx.texts().iter().filter(|text| *text == "Codex").count();
    assert_eq!(codex, 2, "its row to connect and its account");
}

#[test]
fn accounts_that_share_a_name_are_told_apart_by_their_numbers() {
    let scene = Scene {
        connected: vec![
            through(184, "듀엣", "Claude"),
            through(185, "듀엣", "Claude"),
            through(42, "Codex", "Codex"),
        ],
        ..Scene::at(FAR)
    };
    let cx = opened(scene, false, "ko-KR");
    assert!(ordered(&cx, &["듀엣 #184", "듀엣 #185"]));
    assert!(!cx.has_text("듀엣"));
    assert!(!cx.has_text("Codex #42"));
}

#[test]
fn disconnect_says_what_stays_first_and_takes_it_back_until_pressed_again() {
    let scene = Scene {
        connected: vec![through(42, "Codex", "Codex")],
        ..Scene::at(NEAR)
    };
    let mut cx = opened(scene, false, "ko-KR");
    let stays = "계정과 지금까지 쓴 글은 그대로 남습니다.";
    cx.simulate_click("connect-leave-42");
    assert!(cx.has_text(stays));
    cx.simulate_click("connect-leave-42");
    assert!(!cx.has_text(stays));
    assert!(cx.host().requests::<Submit<Connect>>().is_empty());
    cx.simulate_click("connect-leave-42");
    cx.simulate_click("connect-disconnect-42");
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<Submit<Connect>>(),
        [connect_contract::Op::Disconnect { account: 42 }]
    );
    assert!(!cx.has_text(stays));
}

#[test]
fn a_disconnect_that_does_not_land_says_it_is_still_connected() {
    let scene = Scene {
        connected: vec![through(42, "Codex", "Codex")],
        ..Scene::at(NEAR)
    };
    let mut cx = opened(scene, false, "ko-KR");
    cx.host()
        .refuse::<Submit<Connect>>("declined", "the person said no");
    cx.simulate_click("connect-leave-42");
    cx.simulate_click("connect-disconnect-42");
    cx.run_until_parked();
    assert!(cx.has_text("끊지 못했습니다. 다시 눌러 주세요."));
    let said = cx.texts();
    assert!(!said.iter().any(|text| text.contains("the person said no")));
}

#[test]
fn what_the_vote_has_yet_to_allow_is_asked_of_who_votes_and_the_products_follow() {
    let unvoted = |votes: bool, voters: u64| Scene {
        placed: false,
        row: Vec::new(),
        votes,
        voters,
        ..Scene::at(NEAR)
    };
    let cx = opened(unvoted(false, 1), false, "ko-KR");
    assert!(cx.has_text(
        "이 네트워크를 운영하는 사람이 먼저 허용해야 합니다. 이 화면에서 허용을 눌러 달라고 하세요."
    ));
    assert!(cx.find("connect-allow").is_none());

    let (mut cx, networks) = opened_beside(unvoted(true, 1), false, "ko-KR");
    let anyone = "허용하면 이 네트워크의 누구나 자기 컴퓨터로 외부 제품을 연결할 수 있습니다.";
    assert!(cx.has_text(anyone), "{:?}", cx.texts());
    cx.simulate_click("connect-allow");
    cx.run_until_parked();
    let row = halo_contract::Op::ChangeGrants {
        program: PROGRAM.into(),
        add: halo_contract::Grants {
            grants: NEEDS.to_vec(),
            targets: Vec::new(),
        },
        remove: halo_contract::Grants::default(),
    };
    let voted = valset_contract::Op::Vote(hosting_view::motion(&row));
    assert_eq!(
        cx.host().requests::<Submit<valset_contract::Contract>>(),
        [voted]
    );
    assert!(cx.host().requests::<Submit<Halo>>().is_empty());
    networks.halo.moved();
    cx.run_until_parked();
    assert!(cx.has_text("Codex"), "{:?}", cx.texts());
    assert!(!cx.has_text(anyone));

    let (mut cx, networks) = opened_beside(unvoted(true, 3), false, "ko-KR");
    cx.simulate_click("connect-allow");
    cx.run_until_parked();
    networks.valset.moved();
    cx.run_until_parked();
    let counted = "내 허용은 들어갔습니다. 네트워크를 함께 운영하는 사람도 허용해야 합니다.";
    assert!(cx.has_text(counted), "{:?}", cx.texts());
    for gone in [anyone, "허용", "허용하지 못했습니다. 다시 눌러 주세요."] {
        assert!(!cx.has_text(gone), "{gone}");
    }
    assert!(cx.find("connect-allow").is_none());
}

#[test]
fn allow_stays_pressed_until_what_it_allows_shows_with_no_address_asked_for_first() {
    let scene = || Scene {
        placed: false,
        row: Vec::new(),
        votes: true,
        ..Scene::at(NEAR)
    };
    let mut cx = opened(scene(), false, "ko-KR");
    cx.host().never::<Asked<Halo>>();
    cx.host().never::<ChainDoor>();
    cx.simulate_click("connect-allow");
    cx.run_until_parked();
    let voted = cx.host().requests::<Submit<valset_contract::Contract>>();
    assert_eq!(voted.len(), 1);
    assert!(is_busy(&cx, "connect-allow"), "{:?}", cx.texts());
    let allowed = Rc::new(RefCell::new(NEEDS.to_vec()));
    halo_answers(&cx, &scene(), Rc::default(), allowed);
    cx.host().answer_held::<Asked<Halo>>();
    cx.run_until_parked();
    assert!(cx.has_text("Codex"), "{:?}", cx.texts());
    assert!(cx.find("connect-allow").is_none());
}

#[test]
fn what_a_person_turns_down_on_the_apps_card_leaves_the_page_as_it_stood() {
    let by_vote = Scene {
        placed: false,
        row: Vec::new(),
        votes: true,
        ..Scene::at(NEAR)
    };
    let on_the_computer = Scene {
        placed: false,
        unsaid: vec![Grant::Http, Grant::Secrets],
        ..Scene::at(NEAR)
    };
    for (scene, opens) in [(by_vote, None), (on_the_computer, Some("connect-codex"))] {
        let mut cx = opened(scene, false, "ko-KR");
        opens.into_iter().for_each(|id| cx.simulate_click(id));
        let stood = cx.texts();
        let no = "the person did not confirm";
        cx.host()
            .refuse::<Submit<Halo>>(refusal::CONSENT_REFUSED, no);
        cx.host()
            .refuse::<Submit<valset_contract::Contract>>(refusal::CONSENT_REFUSED, no);
        cx.simulate_click("connect-allow");
        cx.run_until_parked();
        assert!(!is_busy(&cx, "connect-allow"), "{:?}", cx.texts());
        assert_eq!(cx.texts(), stood);
        assert!(cx.answers().is_empty());
    }
}

#[test]
fn where_nothing_connects_one_line_says_why() {
    let nothing = |scene: Scene| opened(scene, false, "ko-KR").texts();
    let says = |texts: Vec<String>, line: &str| {
        assert!(texts.iter().any(|text| text == line), "{line}: {texts:?}");
        assert!(!texts.iter().any(|text| text == "Codex"), "{texts:?}");
    };
    let none = Scene {
        owns: false,
        ..Scene::at(NEAR)
    };
    says(
        nothing(none),
        "이 네트워크에 내 컴퓨터가 들어와 있어야 연결할 수 있습니다.",
    );
    let elsewhere = Scene {
        halo: Some(THEIRS),
        placed: false,
        ..Scene::at(FAR)
    };
    says(
        nothing(elsewhere),
        "이 네트워크에 들어와 있는 내 컴퓨터의 앱에서 이 화면을 열어 연결하세요. ‘노드’에서 해당 컴퓨터를 확인할 수 있습니다.",
    );
    let narrowed = Scene {
        placed: false,
        unaccepted: vec![Grant::Http, Grant::Lane],
        ..Scene::at(NEAR)
    };
    says(
        nothing(narrowed),
        "이 컴퓨터의 halo-node.toml에서 accepts에 http, lane 권한을 더하고 다시 켜면 연결할 수 있습니다.",
    );
    let old = Scene {
        halo: None,
        ..Scene::at(NEAR)
    };
    says(
        nothing(old),
        "이 네트워크가 업데이트되면 여기서 연결할 수 있습니다.",
    );
}

#[test]
fn an_app_that_cannot_tell_a_door_asks_for_its_update() {
    let scene = Scene {
        tells: false,
        ..Scene::at(NEAR)
    };
    let cx = opened(scene, false, "en-US");
    assert!(cx.has_text("Update the app to connect one here."));
}

#[test]
fn a_product_that_connects_or_leaves_while_the_page_is_open_shows_by_itself() {
    let (mut cx, networks) = opened_beside(Scene::at(NEAR), false, "ko-KR");
    assert!(!cx.has_text("연결됨"), "{:?}", cx.texts());
    networks
        .connected
        .replace(vec![through(42, "듀엣", "Claude Code")]);
    networks.connect.moved();
    cx.run_until_parked();
    assert!(ordered(&cx, &["다른 제품", "연결됨", "듀엣"]));
    networks.connected.replace(Vec::new());
    networks.connect.moved();
    cx.run_until_parked();
    assert!(!cx.has_text("연결됨"), "{:?}", cx.texts());
}

#[test]
fn a_reader_with_no_computer_here_is_told_before_any_door_is_asked() {
    let scene = Scene {
        owns: false,
        ..Scene::at(NEAR)
    };
    let cx = opened(scene, false, "ko-KR");
    assert!(cx.has_text("이 네트워크에 내 컴퓨터가 들어와 있어야 연결할 수 있습니다."));
    assert!(cx.host().requests::<ChainDoor>().is_empty());
}

#[test]
fn a_disconnect_that_does_not_land_is_said_of_its_own_account_whichever_is_asked_about_since() {
    let scene = Scene {
        connected: vec![
            through(42, "Codex", "Codex"),
            through(43, "Claude", "Claude"),
        ],
        ..Scene::at(NEAR)
    };
    let mut cx = opened(scene, false, "ko-KR");
    let still_connected = "끊지 못했습니다. 다시 눌러 주세요.";
    cx.host().never::<Submit<Connect>>();
    cx.simulate_click("connect-leave-42");
    cx.simulate_click("connect-disconnect-42");
    cx.simulate_click("connect-leave-43");
    cx.host()
        .refuse::<Submit<Connect>>("declined", "the person said no");
    cx.host().answer_held::<Submit<Connect>>();
    cx.run_until_parked();
    assert!(cx.find("connect-disconnect-43").is_some());
    assert!(!cx.has_text(still_connected), "{:?}", cx.texts());
    cx.simulate_click("connect-leave-42");
    assert!(cx.has_text(still_connected), "{:?}", cx.texts());
}

#[test]
fn what_was_said_waits_for_its_account_to_be_told_again_and_is_never_told_to_another() {
    let scene = Scene {
        connected: vec![through(42, "Codex", "Codex")],
        ..Scene::at(NEAR)
    };
    let mut cx = opened(scene, false, "ko-KR");
    cx.host()
        .refuse::<Submit<Connect>>("declined", "the person said no");
    cx.simulate_click("connect-leave-42");
    cx.simulate_click("connect-disconnect-42");
    cx.run_until_parked();
    for (account, is_told) in [(None, false), (Some(ME), true), (Some(22), false)] {
        cx.host().stream::<HostSession>().send(Session {
            connected: true,
            chain_id: "mina#1f0c2ab4".into(),
            account,
            signer: "09".repeat(32),
            endpoint: NEAR.into(),
            ..Default::default()
        });
        cx.run_until_parked();
        let says = cx.has_text("끊지 못했습니다. 다시 눌러 주세요.");
        assert_eq!(says, is_told, "{account:?}: {:?}", cx.texts());
    }
}

#[test]
fn reaching_the_network_through_another_node_leaves_the_open_product_open() {
    let mut cx = opened(Scene::at(NEAR), false, "en-US");
    cx.simulate_click("connect-claude-code");
    cx.run_until_parked();
    assert!(gives_a_line(&cx), "{:?}", cx.texts());
    cx.host().stream::<HostSession>().send(Session {
        connected: true,
        chain_id: "mina#1f0c2ab4".into(),
        account: Some(ME),
        signer: "09".repeat(32),
        endpoint: "http://10.0.0.9:9000".into(),
        ..Default::default()
    });
    cx.run_until_parked();
    assert!(gives_a_line(&cx), "{:?}", cx.texts());
}

#[test]
fn a_disconnect_says_whose_it_is_what_stays_and_what_it_came_to() {
    let scene = |locale: &str| {
        let scene = Scene {
            connected: vec![
                through(42, "Codex", "Codex"),
                through(43, "Claude", "Claude"),
            ],
            ..Scene::at(NEAR)
        };
        opened(scene, false, locale)
    };
    let named = |cx: &TestAppContext, id: &str| {
        let name = cx.interactivity(id).aria.label.clone();
        name.unwrap_or_default().to_string()
    };
    let says = |cx: &TestAppContext, words: &str| cx.heard().iter().any(|said| said == words);

    let mut cx = scene("en-US");
    assert_eq!(named(&cx, "connect-leave-42"), "Disconnect Codex");
    assert_eq!(named(&cx, "connect-leave-43"), "Disconnect Claude");
    cx.simulate_focus("connect-leave-42");
    cx.simulate_click("connect-leave-42");
    assert!(says(&cx, "The account and what it wrote stay."));
    assert_eq!(named(&cx, "connect-disconnect-42"), "Disconnect Codex");
    cx.host()
        .refuse::<Submit<Connect>>("declined", "the person said no");
    cx.simulate_click("connect-disconnect-42");
    cx.run_until_parked();
    let again = "It is still connected. Press Disconnect again.";
    assert!(says(&cx, again), "{:?}", cx.heard());

    let mut cx = scene("ko-KR");
    assert_eq!(named(&cx, "connect-leave-42"), "Codex 연결 끊기");
    cx.simulate_click("connect-leave-42");
    cx.simulate_click("connect-disconnect-42");
    cx.run_until_parked();
    let done = "Codex 연결을 끊었습니다.";
    assert!(says(&cx, done), "{:?}", cx.heard());
}

#[test]
fn the_address_is_drawn_whole_at_every_size_and_larger_letters_put_disconnect_under_its_name() {
    for (touch, width) in [(false, 300.), (true, 201.)] {
        let scene = Scene {
            connected: vec![through(42, "Codex", "Codex")],
            ..Scene::at(FAR)
        };
        let mut cx = opened(scene, touch, "en-US");
        cx.simulate_click("connect-claude");
        cx.run_until_parked();
        let is_cut = |cx: &TestAppContext| {
            let line = cx.style("connect-line");
            line.text.text_overflow.is_some()
        };
        assert!(!is_cut(&cx), "touch {touch}");
        cx.simulate_resize(width, 420.);
        cx.run_until_parked();
        assert!(!is_cut(&cx), "touch {touch}");
        let row = cx.style("connect-account-42").flex_wrap;
        assert_eq!(row, div().flex_wrap().style().flex_wrap, "touch {touch}");
    }
}
