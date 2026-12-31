//! The door's own decisions: forms and links read and written, the address a
//! request names, the account a name means, the confirm code, an answer framed as halo's door reads
//! it, and what a product hears of the ops it sends (`answers`).
use abi::open::Open;
use abi::role::halo::http::Opened;
use abi::role::halo::{
    Arrived, Class, Event, HTTP_NEXT, HTTP_OPEN, HttpAnswer, HttpAsked, LAND, LANE as STREAM, Lane,
    LaneAsk, PLACEMENT, Placement, QUERY, QueryAsk, SECRETS, SUBMIT,
};
use abi::{BLOCK_BYTES, BlobId};
use connect::{Agent, ClientRow, LANE, Op};
use halo_role::{Computer, Later, Lent, Share};
use identity_role::{Category, Kind, Known, KnownPage, PageRows, Profile, Script, Standing};
use program::MockHost;
use serde_json::{Value, json};

use crate::oauth::{
    Meant, confirm_code, drawn, keys, meant, own_page, register, sent_back, server, standing,
};
use crate::pages::{Naming, Waiting, language, naming, stopped, waiting};
use crate::wire::{Answer, Asked, decoded, encoded, escaped};
use halo_http::framed;

mod answers;

#[test]
fn a_form_reads_back_what_was_encoded() {
    let value = "Eddy's agent & co/1+1=2 é";
    let form = format!("name={}&empty=&bare", encoded(value));
    let read = vec![
        ("name".to_owned(), value.to_owned()),
        ("empty".to_owned(), String::new()),
        ("bare".to_owned(), String::new()),
    ];
    assert_eq!(decoded(&form), read);
    let loose = vec![("a b".to_owned(), "+%zz".to_owned())];
    assert_eq!(decoded("a+b=%2B%zz"), loose);
}

fn door(headers: &[(&str, &str)]) -> Asked {
    let asked = HttpAsked {
        method: "get".into(),
        path: "/mcp".into(),
        query: "state=a%20b".into(),
        headers: headers
            .iter()
            .map(|(name, value)| (name.to_string(), value.as_bytes().to_vec()))
            .collect(),
    };
    Asked::of(&asked, Vec::new())
}

#[test]
fn the_door_is_named_by_the_address_the_request_came_to() {
    let lane = "/v1/lane/ducktape-industries/connect/mcp/http";
    let own = door(&[("host", "127.0.0.1:53211")]);
    assert_eq!(own.base(), format!("http://127.0.0.1:53211{lane}"));
    assert_eq!(
        (own.method.as_str(), own.query[0].1.as_str()),
        ("GET", "a b")
    );
    let tunnelled = door(&[
        ("Host", "127.0.0.1:9100"),
        ("X-Forwarded-Host", "pond.example.org"),
        ("X-Forwarded-Proto", "https"),
    ]);
    assert_eq!(tunnelled.base(), format!("https://pond.example.org{lane}"));
}

fn read(answer: &Answer) -> Value {
    serde_json::from_slice(&answer.body).unwrap()
}

#[test]
fn the_doors_metadata_holds_every_field_openid_discovery_requires() {
    let found = read(&server(&door(&[("host", "127.0.0.1:53211")])));
    let issuer = found["issuer"].as_str().unwrap();
    assert!(issuer.starts_with("http://127.0.0.1:53211/"));
    assert_eq!(found["jwks_uri"], format!("{issuer}/jwks"));
    assert_eq!(found["subject_types_supported"], json!([]));
    assert_eq!(found["id_token_signing_alg_values_supported"], json!([]));
    assert_eq!(read(&keys()), json!({ "keys": [] }));
}

#[test]
fn a_form_is_taken_only_from_the_doors_own_page() {
    let host = ("host", "127.0.0.1:53211");
    let own = door(&[host, ("origin", "http://127.0.0.1:53211")]);
    assert!(own_page(&own).is_ok());
    let elsewhere = door(&[host, ("origin", "https://example.net")]);
    assert!(own_page(&elsewhere).is_err());
    assert!(own_page(&door(&[host])).is_err());
}

fn text(answer: Answer) -> String {
    String::from_utf8(answer.body).unwrap()
}

#[test]
fn a_page_speaks_the_language_the_browser_wants_most() {
    let shown = Naming {
        product: "Claude <Code>",
        host: "claude.ai",
        carried: &[("state", "s\"1")],
    };
    let page = |wanted: &str| {
        let language = language(&door(&[("accept-language", wanted)]));
        text(naming(language, "http://127.0.0.1:53211", &shown))
    };
    let korean = page("en;q=0.4,ko-KR,ko;q=0.9");
    assert!(korean.contains("<h1>Claude &lt;Code&gt; 연결<small>claude.ai</small></h1>"));
    assert!(korean.contains("사용할 이름") && !korean.contains("Its name here"));
    assert!(korean.contains("name=\"state\" value=\"s&quot;1\""));
    assert!(page("fr").contains("<h1>Connect Claude &lt;Code&gt;<small>"));
}

#[test]
fn a_page_that_stops_shows_no_reason_a_person_cannot_use() {
    let language = language(&door(&[("accept-language", "ko")]));
    let page = text(stopped(language, "no client --> is registered"));
    let (seen, _) = page.split_once("<!-- ").unwrap();
    assert!(seen.contains("연결하려던 제품에서 다시 시작하세요."));
    assert!(!seen.contains("no client"));
    assert!(page.contains("no client --&gt; is registered"));
}

#[test]
fn a_client_is_sent_back_with_only_what_it_has() {
    let back = sent_back(
        "https://claude.ai/cb?x=1",
        &[("code", "1.ab"), ("state", "")],
    );
    assert_eq!(back, "https://claude.ai/cb?x=1&code=1.ab");
    let denied = sent_back(
        "https://chatgpt.com/cb",
        &[("error", "access_denied"), ("state", "s 1")],
    );
    assert_eq!(
        denied,
        "https://chatgpt.com/cb?error=access_denied&state=s%201"
    );
}

#[test]
fn a_page_sent_again_draws_what_it_drew_and_a_changed_one_does_not() {
    let sent = |page: &str| vec![("page".to_owned(), page.to_owned())];
    let code = drawn(&[7; 32], "code", &sent("a1"));
    assert_eq!(code, drawn(&[7; 32], "code", &sent("a1")));
    assert_ne!(code, drawn(&[7; 32], "code", &sent("a2")));
    assert_ne!(code, drawn(&[7; 32], "confirm", &sent("a1")));
    assert_ne!(code, drawn(&[8; 32], "code", &sent("a1")));
}

#[test]
fn the_confirm_code_is_six_digits_of_fresh_randomness() {
    assert_eq!(confirm_code("0001e240ffff"), "123456");
    assert_eq!(confirm_code("000f4240ffff"), "000000");
}

#[test]
fn a_page_shows_no_markup_a_client_named() {
    assert_eq!(
        escaped("<b>\"Duet\" & 'co'</b>"),
        "&lt;b&gt;&quot;Duet&quot; &amp; &#39;co&#39;&lt;/b&gt;"
    );
}

#[test]
fn an_answer_is_framed_as_the_door_reads_it() {
    let bytes = framed(Answer::json(201, &json!({ "ok": true })).with("cache-control", "no-store"));
    let length = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize;
    let head: HttpAnswer = abi::decode(&bytes[4..4 + length]).unwrap();
    assert_eq!(head.status, 201);
    let named: Vec<&str> = head.headers.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(named, ["content-type", "cache-control"]);
    assert_eq!(&bytes[4 + length..], br#"{"ok":true}"#);
}

fn listed(name: &str) -> Lane {
    Lane {
        name: name.into(),
        id: 3,
        cap: Class::Client,
        enabled: true,
        pinned: false,
        since: 1,
    }
}

fn sent_on_loading(lane: Option<Lane>) -> Vec<Vec<u8>> {
    let placed = Event::Placed { id: 4 };
    let (ran, calls) = MockHost::default().run_placed::<crate::Door>(&placed, |call| {
        Ok(match call.target.as_str() {
            QUERY => abi::encode(&halo_role::Reply::Lane(lane.clone())),
            _ => Vec::new(),
        })
    });
    ran.unwrap();
    (calls.into_iter())
        .filter(|call| call.target == SUBMIT)
        .map(|call| call.payload)
        .collect()
}

#[test]
fn a_door_that_loads_where_halo_lists_no_lane_for_it_has_connect_open_one() {
    let open = (
        connect::PROGRAM.to_owned(),
        abi::encode(&connect::Op::OpenLanes),
    );
    assert_eq!(sent_on_loading(None), [abi::encode(&open)]);
    assert!(sent_on_loading(Some(listed(LANE))).is_empty());
}

fn redirected(answer: Answer) -> String {
    let (name, to) = answer.headers.into_iter().next().unwrap();
    assert_eq!(name, "location");
    String::from_utf8(to).unwrap()
}

#[test]
fn a_product_is_told_its_declined_request_was_denied() {
    let client = ClientRow {
        name: "Claude".into(),
        redirect_uris: vec!["https://claude.ai/api/mcp/auth_callback".into()],
    };
    let id = client.id();
    let asked = Waiting {
        request: 4,
        code: "4.secret",
        state: "s1",
        client: &id,
        redirect_uri: &client.redirect_uris[0],
    };
    let language = language(&door(&[]));
    let base = "https://pond.example.org/lane";
    let page = text(waiting(language, base, &asked, "428913"));
    assert!(page.contains("<output>428913</output>"));
    assert!(page.contains("output{display:block;font:500 var(--type-large)"));
    assert!(page.contains("--type-large:22px/28px;"));
    assert!(page.contains("@media(pointer:coarse){:root{--type-large:34px/41px;"));
    assert!(page.contains(&format!("{base}/authorize/standing?request=4")));
    assert!(page.contains(&format!("client_id={id}")));
    assert!(page.contains("redirect_uri=https%3A%2F%2Fclaude.ai%2Fapi%2Fmcp%2Fauth_callback"));
    assert_eq!(
        redirected(standing(language, base, None, &asked)),
        "https://claude.ai/api/mcp/auth_callback?error=access_denied&state=s1"
    );
}

const EDDY: u64 = 18;
const NODE: [u8; 32] = [7; 32];

fn agent(number: u64, name: &str) -> Known {
    let kind = Kind::Program {
        manager: EDDY,
        category: Category::Agent,
        standing: Standing::Active,
        script: Some(Script {
            calls: connect::PROGRAM.into(),
            config: String::new(),
        }),
    };
    let name = name.into();
    Known::from(Profile { number, name, kind })
}

fn computer() -> Computer {
    let lent = Lent {
        share: Open::of(&Share::default()),
        most: None,
        anyone: Later(false),
    };
    Computer {
        key: NODE.into(),
        owner: Some(EDDY),
        since: 0,
        beside: None,
        runs: None,
        lent: Open::of(&lent),
    }
}

fn answered(client: &ClientRow, held: &[Known], ask: QueryAsk) -> Vec<u8> {
    match ask.program.as_str() {
        connect::PROGRAM => abi::encode(&connect::Reply::Client(Some(client.clone()))),
        abi::role::HALO => abi::encode(&halo_role::Reply::Computers {
            computers: vec![Open::of(&computer())],
            next: None,
        }),
        abi::role::IDENTITY => {
            let accounts = PageRows {
                items: held.iter().map(Open::of).collect(),
                next: None,
            };
            abi::encode(&identity_role::Reply::Listed(KnownPage {
                accounts,
                all: None,
            }))
        }
        other => panic!("the page asks nothing of {other}"),
    }
}

fn sent(held: &[Known], chosen: &str) -> (String, Vec<Agent>) {
    let host = "127.0.0.1:53211";
    let origin = format!("http://{host}");
    let client = ClientRow {
        name: "Claude".into(),
        redirect_uris: vec!["https://claude.ai/callback".into()],
    };
    let resource = connect::resource(&connect::issuer(&origin));
    let form = format!(
        "client_id={}&redirect_uri={}&state=s1&code_challenge=c1&resource={}&page=p1&name=Duet{chosen}",
        client.id(),
        encoded(&client.redirect_uris[0]),
        encoded(&resource),
    );
    let headers = [("host", host), ("origin", origin.as_str())];
    let posted = Event::Lane {
        lane: LANE.into(),
        arrived: Arrived::Http {
            stream: 1,
            asked: HttpAsked {
                method: "POST".into(),
                path: "/authorize".into(),
                query: String::new(),
                headers: headers
                    .iter()
                    .map(|(name, value)| (name.to_string(), value.as_bytes().to_vec()))
                    .collect(),
            },
        },
    };
    let mut body = vec![Vec::new(), form.into_bytes()];
    let mut page = Vec::new();
    let mut agents = Vec::new();
    let (ran, _) = MockHost::default().run_placed::<crate::Door>(&posted, |call| {
        Ok(match call.target.as_str() {
            STREAM => match abi::decode(&call.payload).unwrap() {
                LaneAsk::Read { .. } => body.pop().unwrap(),
                LaneAsk::Write { bytes, .. } => {
                    page = bytes;
                    Vec::new()
                }
                _ => Vec::new(),
            },
            QUERY => answered(&client, held, abi::decode(&call.payload).unwrap()),
            PLACEMENT => abi::encode(&Placement {
                id: 4,
                node: NODE.into(),
                program: connect::PROGRAM.into(),
                code: BlobId::Sha256([0; 32]),
                grants: Vec::new(),
                folder: None,
                by: EDDY,
                since: 0,
            }),
            SECRETS => abi::encode(&vec![9u8; 32]),
            LAND => {
                let (_, op): (String, Vec<u8>) = abi::decode(&call.payload).unwrap();
                match abi::decode(&op).unwrap() {
                    Op::Request(asking) => agents.push(asking.agent),
                    _ => panic!("the page lands a request alone"),
                }
                abi::encode(&7u64)
            }
            other => panic!("the page calls nothing of {other}"),
        })
    });
    ran.unwrap();
    (String::from_utf8_lossy(&page).into_owned(), agents)
}

#[test]
fn a_client_document_without_end_stops_the_page_and_not_the_node() {
    const PIECE: usize = 1 << 20;
    let query = format!(
        "response_type=code&code_challenge_method=S256&code_challenge=c&client_id={}",
        encoded("https://client.example/oauth.json"),
    );
    let opened = Event::Lane {
        lane: LANE.into(),
        arrived: Arrived::Http {
            stream: 1,
            asked: HttpAsked {
                method: "GET".into(),
                path: "/authorize".into(),
                query,
                headers: vec![("host".into(), b"pond.example".to_vec())],
            },
        },
    };
    let mut page = Vec::new();
    let (ran, calls) = MockHost::default().run_placed::<crate::Door>(&opened, |call| {
        Ok(match call.target.as_str() {
            STREAM => {
                if let LaneAsk::Write { bytes, .. } = abi::decode(&call.payload).unwrap() {
                    page = bytes;
                }
                Vec::new()
            }
            HTTP_OPEN => abi::encode(&Opened {
                status: 200,
                headers: Vec::new(),
                stream: 2,
            }),
            HTTP_NEXT => abi::encode(&Some(vec![b' '; PIECE])),
            other => panic!("the page calls nothing of {other}"),
        })
    });
    ran.unwrap();
    let read = calls.iter().filter(|call| call.target == HTTP_NEXT);
    assert_eq!(read.count(), BLOCK_BYTES / PIECE + 1);
    let page = String::from_utf8_lossy(&page);
    assert!(page.contains("more than a block carries"), "{page}");
}

#[test]
fn a_name_several_accounts_share_is_asked_again_and_lands_only_the_one_chosen() {
    let held = [agent(184, "Duet"), agent(42, "Codex"), agent(185, "Duet")];
    let (page, agents) = sent(&held, "");
    assert!(agents.is_empty());
    assert!(page.contains("name=\"account\" value=\"184\">Duet #184</button>"));
    assert!(page.contains("name=\"account\" value=\"185\">Duet #185</button>"));
    assert!(!page.contains("#42"));
    assert!(page.contains("name=\"name\" value=\"Duet\""));
    assert!(page.contains("name=\"page\" value=\"p1\""));
    let (page, agents) = sent(&held, "&account=185");
    assert_eq!(agents, [Agent::Existing { account: 185 }]);
    assert!(page.contains("<output>"));
    let (_, agents) = sent(&held, "&account=42");
    assert!(agents.is_empty());
}

#[test]
fn a_name_one_account_has_goes_on_as_it_and_a_name_none_has_makes_one() {
    let existing = |account| Ok(Meant::One(Agent::Existing { account }));
    let new = Agent::New {
        name: "Duet".into(),
        bio: None,
    };
    assert_eq!(meant("Duet", vec![], None), Ok(Meant::One(new)));
    assert_eq!(meant("Duet", vec![185], None), existing(185));
    assert_eq!(meant("Duet", vec![185], Some("185")), existing(185));
    assert!(meant("Duet", vec![185], Some("184")).is_err());
    assert!(meant("Duet", vec![], Some("184")).is_err());
}

#[test]
fn registering_answers_an_id_that_reads_back_as_the_registration() {
    let named = r#"{"client_name":"Claude","redirect_uris":["https://claude.ai/callback"]}"#;
    let mut asked = door(&[]);
    asked.body = named.into();
    let answer = register(&asked).unwrap_or_else(|_| panic!("the client registers"));
    let answered: serde_json::Value = serde_json::from_slice(&answer.body).unwrap();
    let row = ClientRow::carried(answered["client_id"].as_str().unwrap()).unwrap();
    assert_eq!(row.name, "Claude");
    assert_eq!(row.redirect_uris, ["https://claude.ai/callback"]);
    asked.body = "{}".into();
    assert!(register(&asked).is_err());
}
