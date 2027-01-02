//! Outside agents on a fake host: from what a person presses to what the network and the products are
//! given, at each kind of address and in both languages, and what moves while it is open.
use super::*;
use ::program::requires;
use abi::open::Later;
use connect_contract::Product as Through;
use halo_role::{Capability as Grant, Contract as Halo, Grants, Permitted};
use std::cell::RefCell;
use std::rc::Rc;
use validators_role::{Contract as Validators, Motion};
use view::methods::{
    BlobSection, Bulked, ChainDoor, Description, HaloDoor, HostMethods, Hosted as Answers,
    LinkPlace, LinkVisit, OpBulk, ProgramDescribe, Query as Asked, Sectioned, refusal,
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

fn granted(grants: &[Grant]) -> Grants {
    Grants {
        grants: grants.to_vec(),
        targets: Vec::new(),
    }
}

/// The reader's own computer, and connect on it where `placed` says so, which the vote lets do what `row` says.
fn halo_answers(
    cx: &TestAppContext,
    scene: &Scene,
    placed: Rc<RefCell<bool>>,
    row: Rc<RefCell<Vec<Grant>>>,
) {
    let owns = scene.owns;
    cx.host().handle::<Asked<Halo>>(move |query| {
        use halo_role::{Query, Reply, Which};
        let placed = *placed.borrow();
        let row = row.borrow().clone();
        Ok(match query {
            Query::Permits { programs, node } => {
                assert_eq!(programs, [PROGRAM]);
                let does = row.iter().copied().filter(|_| node.is_some());
                let does = does.filter(|grant| halo_role::named_by_place(*grant));
                let permitted = Permitted {
                    grants: granted(&row),
                    does: does.collect(),
                    placed: placed && node.is_some(),
                    ..Permitted::default()
                };
                Reply::Permits(vec![(!row.is_empty()).then(|| Open::of(&permitted))])
            }
            Query::Computers {
                which: Which::Of(owner),
                ..
            } => {
                let theirs = (owns & (owner == ME)).then(own);
                Reply::Computers {
                    computers: theirs.iter().map(Open::of).collect(),
                    next: None,
                }
            }
            Query::Slots {
                program,
                node: Some(node),
                taking: None,
                ..
            } => {
                assert_eq!((program.as_str(), node.as_slice()), (PROGRAM, &HERE[..]));
                Reply::Slots {
                    slots: placed.then(works).iter().map(Open::of).collect(),
                    next: None,
                }
            }
            other => panic!("unexpected query: {other:?}"),
        })
    });
}

fn own() -> halo_role::Computer {
    halo_role::Computer {
        key: HERE.to_vec(),
        owner: Some(ME),
        since: 1,
        beside: None,
        runs: None,
        lent: Open::from(halo_role::Lent {
            share: Open::from(halo_role::Share::default()),
            most: None,
            anyone: Later(false),
        }),
    }
}

fn works() -> halo_role::Working {
    halo_role::Working {
        placement: halo_role::Placement {
            id: 4,
            node: HERE.to_vec(),
            program: PROGRAM.into(),
            code: abi::BlobId::Sha256([1; 32]),
            grants: NEEDS.to_vec(),
            folder: None,
            by: ME,
            since: 2,
        },
        terms: halo_role::Terms::default(),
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

/// One validator's vote is the reader's where `votes` says so, and what passes lets connect do what its code needs.
fn validators_answer(cx: &TestAppContext, scene: &Scene, row: Rc<RefCell<Vec<Grant>>>) {
    use validators_role::{Op, Query, Reply, Voted, Voter, WhichVotes};
    let (votes, needed) = (scene.votes, scene.voters);
    let open = Rc::new(RefCell::new(Vec::new()));
    let cast = open.clone();
    cx.host().handle::<Asked<Validators>>(move |query| {
        Ok(match query {
            Query::Voters => {
                let voter = Voter {
                    key: vec![9; 32],
                    computer: Some(ME),
                    votes: Some(ME),
                };
                Reply::Voters(votes.then(|| Open::from(voter)).into_iter().collect())
            }
            Query::Votes { of, .. } => Reply::Votes {
                needed,
                page: page(match of {
                    WhichVotes::Open => open.borrow().iter().map(Open::of).collect(),
                    WhichVotes::These(ids) => ids.into_iter().map(passed).collect(),
                    other => panic!("unexpected votes: {other:?}"),
                }),
            },
            other => panic!("unexpected query: {other:?}"),
        })
    });
    cx.host()
        .handle::<ProgramDescribe>(|_| Ok(Some(Description::default())));
    let takes = move |op: Op| {
        let Op::Vote(motion) = op else {
            panic!("a page of connections only votes: {op:?}");
        };
        match needed {
            1 => drop(row.replace(NEEDS.to_vec())),
            _ => cast.borrow_mut().push(voted(motion)),
        }
    };
    let taken = takes.clone();
    cx.host().handle::<Submit<Validators>>(move |op| {
        taken(op);
        Ok(applied(Vec::new()))
    });
    cx.host().handle::<OpBulk>(move |steps| {
        let vote = steps.last().expect("the vote ends the act");
        takes(abi::decode(&vote.body).expect("a vote"));
        Ok(Bulked::Applied {
            frame: [0; 32],
            until: 0,
            outputs: vec![Vec::new(); steps.len()],
        })
    });
    let voted = match needed {
        1 => Voted::Enacted,
        needed => Voted::Counted { votes: 1, needed },
    };
    cx.host()
        .handle::<ChainTx>(move |_| Ok(Some(vote_at(&voted))));
}

fn page<T>(items: Vec<T>) -> validators_role::PageResponse<T> {
    validators_role::PageResponse {
        height: 10,
        items,
        next: None,
    }
}

fn voted(motion: Motion) -> validators_role::VoteStands {
    validators_role::VoteStands {
        id: Vec::new(),
        motion: Some(motion.into()),
        voters: vec![vec![9; 32]],
        from: None,
        asked: None,
        passed: None,
    }
}

fn passed(id: Vec<u8>) -> Open<validators_role::VoteStands> {
    let decision = validators_role::Decision {
        height: 1,
        outcome: validators_role::Outcome::Applied,
    };
    Open::from(validators_role::VoteStands {
        id,
        motion: None,
        voters: Vec::new(),
        from: None,
        asked: None,
        passed: Some(validators_role::PassedVote {
            asked_by: None,
            at: None,
            decision,
            answered: 1,
            left_out: Vec::new(),
        }),
    })
}

fn vote_at(voted: &validators_role::Voted) -> Located {
    let output = abi::encode(voted);
    Located {
        tx: Tx {
            target: role::VALIDATORS.into(),
            receipt: Some(Receipt {
                program: role::VALIDATORS.into(),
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
    placed: Rc<RefCell<bool>>,
    validators: Standings<Validators>,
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
    validators_answer(&cx, &scene, row);
    cx.host()
        .handle::<BlobSection>(|_| Ok(Some(Sectioned { section: stated() })));
    cx.host().handle::<Asked<programs_role::Contract>>(|_| {
        Ok(programs_role::Reply::Program {
            height: 10,
            entry: Some(programs_role::Entry {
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
        placed,
        validators: cx.host().stand::<Validators>(),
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
        "주소가 없으면 터널을 만들어 {NEAR}에 연결하고, 아래 경로만 여세요. 전부 열면 주소를 아는 사람은 누구나 이 워크스페이스의 암호화되지 않은 글을 읽을 수 있습니다."
    );
    assert!(ordered(
        &cx,
        &[
            "이 컴퓨터로 연결되는 HTTPS 주소를 입력하세요.",
            &tunnel,
            DOOR
        ]
    ));
    copied(&mut cx);
    assert_eq!(cx.host().requests::<ClipboardWrite>(), [DOOR]);
    cx.simulate_input("connect-address", "https://duet");
    assert!(cx.has_text(&tunnel), "{:?}", cx.texts());
    cx.simulate_input("connect-address", "https://duet.example.org/");
    assert!(!cx.has_text(&tunnel), "{:?}", cx.texts());
    assert!(cx.answers().is_empty());
    let unchecked = "주소의 연결 대상은 확인하지 않았습니다. 연결이 완료되면 아래에 표시됩니다.";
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
            "https:// 뒤에 도메인 이름만 입력하세요.",
        ),
        (
            "https://192.168.0.4:8844",
            "인터넷에서 접속할 수 없는 주소입니다.",
        ),
        (
            "https://duet.example.org:8443",
            "포트 번호가 없는 HTTPS 주소만 사용할 수 있습니다.",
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
        cx.has_text("본인의 컴퓨터로 연결되는 HTTPS 주소를 포트 번호 없이 입력하세요."),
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
            true => "터미널에서 사용하는 제품입니다. 컴퓨터에서 이 화면을 열어 연결하세요.",
            false => {
                "이 워크스페이스에 참여 중인 본인의 컴퓨터에서 앱을 열고 이 화면에서 연결하세요. 해당 컴퓨터는 ‘컴퓨터’에서 확인할 수 있습니다."
            }
        };
        assert!(cx.has_text(terminal), "{:?}", cx.texts());
        cx.simulate_click("connect-claude");
        assert!(ordered(
            &cx,
            &[
                "본인의 컴퓨터로 연결되는 HTTPS 주소를 입력하세요.",
                "주소가 없으면 해당 컴퓨터에서 이 화면을 열어 주소를 만드는 방법을 확인하세요.",
            ]
        ));
        cx.simulate_input("connect-address", "duet.example.org");
        let line = format!("https://duet.example.org{MCP}");
        assert!(cx.has_text(&line), "{:?}", cx.texts());
    }
}

#[test]
fn an_address_is_asked_for_only_once_connect_runs_on_the_readers_computer() {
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
    networks.placed.replace(true);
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
    assert!(cx.has_text("이 워크스페이스에 참여 중인 본인의 컴퓨터에서 앱을 열고 이 화면에서 연결하세요. 해당 컴퓨터는 ‘컴퓨터’에서 확인할 수 있습니다."));
    assert!(cx.find("connect-claude").is_none(), "{:?}", cx.texts());
}

#[test]
fn the_first_time_a_product_leads_to_where_connect_is_put_on_a_computer_and_its_line_follows() {
    let link = |at: &str| format!("duck://mina-1f0c2ab4/{at}/run/{PROGRAM}");
    for (fills, leads_to) in [
        (role::HALO, link(role::HALO)),
        ("acme/computers", link("@acme/computers")),
    ] {
        let scene = Scene {
            placed: false,
            ..Scene::at(NEAR)
        };
        let (mut cx, networks) = opened_beside(scene, false, "ko-KR");
        cx.host().fills(role::HALO, Some(fills));
        cx.run_until_parked();
        cx.simulate_click("connect-codex");
        assert!(!gives_a_line(&cx), "{:?}", cx.texts());
        assert!(
            cx.has_text("처음 한 번은 외부 제품이 이 컴퓨터를 통해 접속하도록 허용해야 합니다.")
        );
        cx.simulate_click("connect-nodes");
        assert_eq!(cx.host().visited(LinkPlace::Here), [leads_to]);
        networks.placed.replace(true);
        cx.host().landed();
        cx.run_until_parked();
        assert!(gives_a_line(&cx), "{:?}", cx.texts());
    }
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
    assert!(cx.has_text("연결을 끊지 못했습니다. 다시 눌러 주세요."));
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
        "워크스페이스 운영자의 허용이 필요합니다. 운영자에게 이 화면에서 ‘허용’을 눌러 달라고 요청하세요."
    ));
    assert!(cx.find("connect-allow").is_none());

    let (mut cx, networks) = opened_beside(unvoted(true, 1), false, "ko-KR");
    let anyone = "허용하면 이 워크스페이스의 누구나 자기 컴퓨터로 외부 제품을 연결할 수 있습니다.";
    assert!(cx.has_text(anyone), "{:?}", cx.texts());
    cx.simulate_click("connect-allow");
    cx.run_until_parked();
    let voted = validators_role::Op::Vote(lets(&NEEDS));
    assert_eq!(cx.host().requests::<Submit<Validators>>(), [voted]);
    assert!(cx.host().requests::<OpBulk>().is_empty());
    networks.halo.moved();
    cx.run_until_parked();
    assert!(cx.has_text("Codex"), "{:?}", cx.texts());
    assert!(!cx.has_text(anyone));

    let (mut cx, networks) = opened_beside(unvoted(true, 3), false, "ko-KR");
    cx.simulate_click("connect-allow");
    cx.run_until_parked();
    networks.validators.moved();
    cx.run_until_parked();
    let counted = "본인은 허용했습니다. 함께 워크스페이스를 운영하는 사람들도 허용해야 합니다.";
    assert!(cx.has_text(counted), "{:?}", cx.texts());
    for gone in [anyone, "허용", "허용하지 못했습니다. 다시 눌러 주세요."] {
        assert!(!cx.has_text(gone), "{gone}");
    }
    assert!(cx.find("connect-allow").is_none());
}

/// The vote that lets connect do `grants` on computers.
fn lets(grants: &[Grant]) -> Motion {
    computers_view::motion(&halo_role::Op::Permit {
        program: PROGRAM.into(),
        add: granted(grants),
        optional: Vec::new(),
    })
}

#[test]
fn a_voter_whose_computer_runs_connect_already_says_yes_there_in_one_act_with_the_vote() {
    let scene = Scene {
        row: vec![Grant::Lane, Grant::Secrets, Grant::Submit],
        votes: true,
        ..Scene::at(NEAR)
    };
    let (mut cx, networks) = opened_beside(scene, false, "ko-KR");
    cx.simulate_click("connect-allow");
    cx.run_until_parked();
    let acts = cx.host().requests::<OpBulk>();
    let [act] = acts.as_slice() else {
        panic!("one press, one act: {acts:?}");
    };
    let [yes, vote] = act.as_slice() else {
        panic!("the yes, then the vote: {act:?}");
    };
    let place = halo_role::Op::Place {
        node: HERE.to_vec(),
        program: PROGRAM.into(),
        does: vec![Grant::Secrets, Grant::Http],
        callers: halo_role::Callers::Named(Vec::new()),
    };
    assert_eq!(yes.target, role::HALO);
    assert_eq!(abi::decode::<halo_role::Op>(&yes.body).ok(), Some(place));
    let voted = validators_role::Op::Vote(lets(&[Grant::Http]));
    assert_eq!(vote.target, role::VALIDATORS);
    assert_eq!(
        abi::decode::<validators_role::Op>(&vote.body).ok(),
        Some(voted)
    );
    networks.halo.moved();
    cx.run_until_parked();
    assert!(cx.has_text("Codex"), "{:?}", cx.texts());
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
    assert_eq!(cx.host().requests::<Submit<Validators>>().len(), 1);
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
    let scene = Scene {
        placed: false,
        row: Vec::new(),
        votes: true,
        ..Scene::at(NEAR)
    };
    let mut cx = opened(scene, false, "ko-KR");
    let stood = cx.texts();
    let no = "the person did not confirm";
    cx.host()
        .refuse::<Submit<Validators>>(refusal::CONSENT_REFUSED, no);
    cx.simulate_click("connect-allow");
    cx.run_until_parked();
    assert!(!is_busy(&cx, "connect-allow"), "{:?}", cx.texts());
    assert_eq!(cx.texts(), stood);
    assert!(cx.answers().is_empty());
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
        "연결하려면 먼저 본인의 컴퓨터가 이 워크스페이스에 참여해야 합니다.",
    );
    let elsewhere = Scene {
        halo: Some(THEIRS),
        placed: false,
        ..Scene::at(FAR)
    };
    says(
        nothing(elsewhere),
        "이 워크스페이스에 참여 중인 본인의 컴퓨터에서 앱을 열고 이 화면에서 연결하세요. 해당 컴퓨터는 ‘컴퓨터’에서 확인할 수 있습니다.",
    );
    let old = Scene {
        halo: None,
        ..Scene::at(NEAR)
    };
    says(
        nothing(old),
        "이 워크스페이스가 업데이트되면 여기서 연결할 수 있습니다.",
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
    assert!(cx.has_text("연결하려면 먼저 본인의 컴퓨터가 이 워크스페이스에 참여해야 합니다."));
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
    let still_connected = "연결을 끊지 못했습니다. 다시 눌러 주세요.";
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
        let says = cx.has_text("연결을 끊지 못했습니다. 다시 눌러 주세요.");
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
