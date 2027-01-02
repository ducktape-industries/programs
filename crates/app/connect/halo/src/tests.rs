//! The door's own decisions: forms and links read and written, the address a
//! request names, the account a name means, the confirm code, an answer framed as halo's door reads
//! it, and what a product hears of the ops it sends (`answers`).
use abi::open::Open;
use abi::role::halo::http::Opened;
use abi::role::halo::{
    Arrived, Class, Event, HTTP_NEXT, HTTP_OPEN, HttpAnswer, HttpAsked, LAND, LANE as STREAM, LOCK,
    Lane, LaneAsk, Lock, LockAsk, PLACEMENT, Placement, QUERY, QueryAsk, SECRETS, SUBMIT,
};
use abi::{BLOCK_BYTES, BlobId};
use connect::{Agent, ClientRow, LANE, Op, Query, Reply, RequestRow, RequestState};
use halo_role::{Computer, Later, Lent, Share};
use identity_role::{Category, Kind, Known, KnownPage, PageRows, Profile, Script, Standing};
use program::MockHost;
use serde_json::{Value, json};

use crate::oauth::{
    Meant, confirm_code, drawn, hashed, keys, meant, own_page, register, sent_back, server,
    standing,
};
use crate::pages::{Naming, Waiting, language, naming, stopped, waiting};
use crate::wire::{Answer, Asked, FORM_BYTES, decoded, encoded, escaped};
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
    Asked::of(&asked)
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
fn a_page_carries_the_icon_its_tab_shows() {
    let page = text(stopped("en", "why"));
    let (head, _) = page.split_once("<body>").unwrap();
    assert!(head.contains("<link rel=\"icon\" href=\"data:image/svg+xml,%3Csvg%20"));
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

const REQUEST: u64 = 7;
const HELD: &str = "held";
const HOST: &str = "127.0.0.1:53211";
const ORIGIN: &str = "http://127.0.0.1:53211";

fn claude() -> ClientRow {
    ClientRow {
        name: "Claude".into(),
        redirect_uris: vec!["https://claude.ai/callback".into()],
    }
}

fn resource() -> String {
    connect::resource(&connect::issuer(ORIGIN))
}

/// A request of this code, which a stranger may have caused as well as the owner.
fn kept(code: Vec<u8>, state: RequestState) -> RequestRow {
    RequestRow {
        client: claude().id(),
        name: "Claude".into(),
        host: "claude.ai".into(),
        redirect_uri: claude().redirect_uris[0].clone(),
        user: EDDY,
        agent: Agent::Existing { account: 184 },
        challenge: "c1".into(),
        code,
        confirm: "428913".into(),
        resource: resource(),
        approval: 1,
        door: NODE.into(),
        state,
    }
}

fn connect_tells(query: Query, stands: Option<&RequestRow>) -> Reply {
    match query {
        Query::Client { id } => Reply::Client(ClientRow::carried(&id)),
        Query::Waits { door } => {
            assert_eq!(door, NODE);
            let waits = stands.filter(|row| row.state == RequestState::Pending);
            Reply::Waits(waits.map(|_| REQUEST))
        }
        Query::Request { id } => {
            let row = stands.filter(|_| id == REQUEST);
            Reply::Request(row.cloned().map(Box::new))
        }
        Query::Holds { token } => Reply::Holds(token == hashed(HELD)),
        Query::Token { .. } => Reply::Token(None),
        other => panic!("the page asks connect no {other:?}"),
    }
}

fn answered(held: &[Known], stands: Option<&RequestRow>, ask: QueryAsk) -> Vec<u8> {
    match ask.program.as_str() {
        connect::PROGRAM => abi::encode(&connect_tells(abi::decode(&ask.query).unwrap(), stands)),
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

/// What the door wrote to whoever sent it a body, what it landed for them, how often it read on, and the
/// steps by which it took a request.
struct Took {
    status: u16,
    page: String,
    landed: Vec<Op>,
    reads: usize,
    steps: Vec<&'static str>,
}

fn step(target: &str, payload: &[u8]) -> Option<&'static str> {
    match target {
        LOCK => Some(match abi::decode(payload).unwrap() {
            LockAsk::Take { .. } => "takes",
            LockAsk::Release { .. } => "gives back",
        }),
        QUERY => {
            let ask: QueryAsk = abi::decode(payload).unwrap();
            let waits = ask.query == abi::encode(&Query::Waits { door: NODE.into() });
            waits.then_some("asks")
        }
        LAND => Some("lands"),
        _ => None,
    }
}

fn posted(
    path: &str,
    held: &[Known],
    stands: Option<&RequestRow>,
    piece: impl FnMut() -> Vec<u8>,
) -> Took {
    posted_beside(Lock::Taken, path, held, stands, piece)
}

/// As `posted`, where the lock on requests answers as `lock`: `Busy` while another page is taken.
fn posted_beside(
    lock: Lock,
    path: &str,
    held: &[Known],
    stands: Option<&RequestRow>,
    mut piece: impl FnMut() -> Vec<u8>,
) -> Took {
    let headers = [("host", HOST), ("origin", ORIGIN)];
    let posted = Event::Lane {
        lane: LANE.into(),
        arrived: Arrived::Http {
            stream: 1,
            asked: HttpAsked {
                method: "POST".into(),
                path: path.into(),
                query: String::new(),
                headers: headers
                    .iter()
                    .map(|(name, value)| (name.to_string(), value.as_bytes().to_vec()))
                    .collect(),
            },
        },
    };
    let mut written = Vec::new();
    let mut landed = Vec::new();
    let mut reads = 0;
    let (ran, calls) = MockHost::default().run_placed::<crate::Door>(&posted, |call| {
        Ok(match call.target.as_str() {
            LOCK => match abi::decode(&call.payload).unwrap() {
                LockAsk::Take { .. } => abi::encode(&lock),
                LockAsk::Release { .. } => Vec::new(),
            },
            STREAM => match abi::decode(&call.payload).unwrap() {
                LaneAsk::Read { .. } => {
                    reads += 1;
                    piece()
                }
                LaneAsk::Write { bytes, .. } => {
                    written = bytes;
                    Vec::new()
                }
                _ => Vec::new(),
            },
            QUERY => answered(held, stands, abi::decode(&call.payload).unwrap()),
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
                landed.push(abi::decode(&op).unwrap());
                abi::encode(&REQUEST)
            }
            other => panic!("the page calls nothing of {other}"),
        })
    });
    ran.unwrap();
    let (length, rest) = written.split_first_chunk().unwrap();
    let (head, body) = rest.split_at(u32::from_le_bytes(*length) as usize);
    let head: HttpAnswer = abi::decode(head).unwrap();
    Took {
        status: head.status,
        page: String::from_utf8_lossy(body).into_owned(),
        landed,
        reads,
        steps: (calls.iter())
            .filter_map(|call| step(&call.target, &call.payload))
            .collect(),
    }
}

fn form(path: &str, stands: Option<&RequestRow>, form: &str) -> Took {
    let mut body = vec![Vec::new(), form.as_bytes().to_vec()];
    posted(path, &[], stands, || body.pop().unwrap())
}

fn named_duet(chosen: &str) -> String {
    format!(
        "client_id={}&redirect_uri={}&state=s1&code_challenge=c1&resource={}&page=p1&name=Duet{chosen}",
        claude().id(),
        encoded(&claude().redirect_uris[0]),
        encoded(&resource()),
    )
}

fn sent(held: &[Known], chosen: &str) -> (String, Vec<Agent>) {
    let mut body = vec![Vec::new(), named_duet(chosen).into_bytes()];
    let took = posted("/authorize", held, None, || body.pop().unwrap());
    let agents = took.landed.into_iter().map(|op| match op {
        Op::Request(asking) => asking.agent,
        _ => panic!("the page lands a request alone"),
    });
    (took.page, agents.collect())
}

#[test]
fn whoever_asks_while_a_request_waits_lands_nothing_and_is_told_to_answer_that_one() {
    let first = form("/authorize", None, &named_duet(""));
    let [Op::Request(asking)] = first.landed.as_slice() else {
        panic!("the page lands its request");
    };
    let theirs = kept(vec![1; 32], RequestState::Pending);
    let told = form("/authorize", Some(&theirs), &named_duet(""));
    assert!(told.landed.is_empty());
    assert!(told.page.contains("Answer it there, and decline it if you"));
    assert!(told.page.contains("name=\"page\" value=\"p1\""));
    assert!(!told.page.contains("<output>"));

    let own = kept(asking.code.clone(), RequestState::Pending);
    let again = form("/authorize", Some(&own), &named_duet(""));
    assert!(again.landed.is_empty());
    assert!(again.page.contains("<output>"));
}

#[test]
fn of_pages_sent_side_by_side_one_asks_what_waits_and_lands_before_the_next_asks() {
    let first = form("/authorize", None, &named_duet(""));
    assert_eq!(first.steps, ["takes", "asks", "lands", "gives back"]);
    let mut body = vec![Vec::new(), named_duet("").into_bytes()];
    let piece = || body.pop().unwrap();
    let beside = posted_beside(Lock::Busy, "/authorize", &[], None, piece);
    assert_eq!(beside.steps, ["takes"]);
    assert!(beside.page.contains("Press Connect again."));
    assert!(beside.page.contains("name=\"page\" value=\"p1\""));
}

#[test]
fn a_client_connect_would_refuse_for_its_missing_host_lands_nothing() {
    let hostless = ClientRow {
        name: "Claude".into(),
        redirect_uris: vec!["x".into(), claude().redirect_uris[0].clone()],
    };
    let asking = |client: &str, uri: &str| {
        let (client, uri, resource) = (encoded(client), encoded(uri), encoded(&resource()));
        format!(
            "client_id={client}&redirect_uri={uri}&code_challenge=c1&resource={resource}&page=p1&name=Duet"
        )
    };
    for sent in [
        asking(&hostless.id(), "x"),
        asking("https:///oauth.json", "x"),
    ] {
        let took = form("/authorize", None, &sent);
        assert_eq!((took.status, took.landed), (400, Vec::new()), "{sent}");
    }
}

#[test]
fn a_code_or_token_nobody_was_given_lands_nothing() {
    let waits = kept(hashed("secret"), RequestState::Pending);
    let code = "client_id=dcr.1&grant_type=authorization_code&code_verifier=v&code=";
    let token = "client_id=dcr.1&grant_type=refresh_token&refresh_token=";
    for (path, sent, status) in [
        ("/token", format!("{code}7.secret"), 400),
        ("/token", format!("{code}8.secret"), 400),
        ("/token", format!("{token}guessed"), 400),
        ("/revoke", "token=guessed".to_owned(), 200),
        ("/revoke", String::new(), 200),
    ] {
        let took = form(path, Some(&waits), &sent);
        assert_eq!((took.status, took.landed), (status, Vec::new()), "{sent}");
    }
    let state = RequestState::Approved {
        account: 184,
        generation: 0,
    };
    let granted = kept(hashed("secret"), state);
    let guessed = form("/token", Some(&granted), &format!("{code}7.guessed"));
    assert!(guessed.landed.is_empty());
    for (path, sent) in [
        ("/token", format!("{code}7.secret")),
        ("/token", format!("{token}{HELD}")),
        ("/revoke", format!("token={HELD}")),
    ] {
        let took = form(path, Some(&granted), &sent);
        assert_eq!((took.status, took.landed.len()), (200, 1), "{sent}");
    }
}

#[test]
fn a_body_without_end_is_read_no_further_than_a_form_goes() {
    const PIECE: usize = 1 << 10;
    for path in ["/register", "/authorize", "/token", "/revoke", "/elsewhere"] {
        let took = posted(path, &[], None, || vec![b'a'; PIECE]);
        assert_eq!((took.status, took.landed), (413, Vec::new()), "{path}");
        assert_eq!(took.reads, FORM_BYTES / PIECE + 1, "{path}");
    }
    let unknown = posted("/mcp", &[], None, || vec![b'a'; PIECE]);
    assert_eq!((unknown.status, unknown.reads), (401, 0));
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
    for nobody_to_send_back_to in ["{}", r#"{"redirect_uris":["x"]}"#] {
        asked.body = nobody_to_send_back_to.into();
        assert!(register(&asked).is_err());
    }
}
