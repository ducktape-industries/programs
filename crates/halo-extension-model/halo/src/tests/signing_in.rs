//! A sign-in as its node goes on with it: the page it opens, the login it trades a code for, and what
//! it says where the code, the secret or the provider is not what it was.
use abi::role::halo::http::Opened;
use abi::role::halo::{
    Event, HTTP_NEXT, HTTP_OPEN, LAND, LOCK, Lock, LockAsk, PLACEMENT, Placement, SECRETS,
    SecretAsk,
};
use contract::sign_in::{Opening, SignIn, SignInReport, Stage};
use model::{SIGN_INS, SignInRow, State, TO_SIGN_IN};
use model_wire::sign_in as catalog;
use program::MockHost;

use super::renewal::Chain;
use super::*;
use crate::sign_in;

// A node's name is an ed25519 key, and only a key can be sealed to: [7; 32] is none.
pub(super) const NODE: [u8; 32] = [9; 32];
const NUMBER: u64 = 5;
const OWNER: u64 = 15;
const TOKENS: &str = r#"{"access_token":"access","refresh_token":"refresh","expires_in":60}"#;

struct Node {
    secret: u8,
    lock: Lock,
    provider: Option<(u16, &'static str)>,
}

fn node() -> Node {
    Node {
        secret: 9,
        lock: Lock::Taken,
        provider: Some((200, TOKENS)),
    }
}

#[derive(Debug, Default)]
struct Went {
    reports: Vec<SignInReport>,
    sent: Vec<String>,
    sealed: Vec<Vec<u8>>,
}

fn sign_in(provider: &str, way: &str, stage: Stage) -> SignIn {
    SignIn {
        number: NUMBER,
        opener: OWNER,
        helper: None,
        node: NODE.to_vec(),
        provider: provider.to_owned(),
        way: way.to_owned(),
        name: format!("{way}-{OWNER}-1"),
        stage,
    }
}

fn claude(stage: Stage) -> SignIn {
    sign_in("anthropic", "claude", stage)
}

fn told() -> Vec<(Vec<u8>, Option<Vec<u8>>)> {
    let step = TO_SIGN_IN.key(&(NODE.to_vec(), NUMBER));
    vec![(step, Some(Vec::new()))]
}

fn changed() -> Event {
    Event::Changed {
        id: sign_in::FOLLOWED,
        since: 1,
        height: 2,
        writes: told(),
    }
}

fn chain(stands: Option<&SignIn>) -> MockHost {
    let chain = Chain::of(&[], State::Ready);
    if let Some(sign_in) = stands {
        let ctx = chain.0.exec(MockHost::env(contract::PROGRAM));
        let row = SignInRow {
            sign_in: sign_in.clone(),
            label: None,
        };
        SIGN_INS.put(&ctx, &NUMBER, &row);
        TO_SIGN_IN.insert(&ctx, &(NODE.to_vec(), NUMBER));
    }
    let host = MockHost::placed();
    chain.read_by(&host);
    host
}

pub(super) fn placement() -> Vec<u8> {
    abi::encode(&Placement {
        id: 1,
        node: NODE.to_vec(),
        program: contract::PROGRAM.to_owned(),
        code: abi::BlobId::Sha256([0; 32]),
        grants: Vec::new(),
        folder: None,
        by: OWNER,
        since: 1,
    })
}

fn went(stands: Option<&SignIn>, event: &Event, node: &Node) -> Went {
    let host = chain(stands);
    let mut went = Went::default();
    let mut body = node.provider.map(|(_, body)| body.as_bytes().to_vec());
    let (ran, _) = host.run_placed::<crate::ModelHalo>(event, |call| match call.target.as_str() {
        PLACEMENT => Ok(placement()),
        LOCK => match abi::decode(&call.payload).unwrap() {
            LockAsk::Take { .. } => Ok(abi::encode(&node.lock)),
            LockAsk::Release { .. } => Ok(Vec::new()),
        },
        SECRETS => match abi::decode(&call.payload).unwrap() {
            SecretAsk::Make { len, .. } => Ok(abi::encode(&vec![node.secret; usize::from(len)])),
            SecretAsk::Seal { plain, .. } => {
                went.sealed.push(plain);
                Ok(abi::encode(&b"sealed".to_vec()))
            }
            other => panic!("{other:?}"),
        },
        HTTP_OPEN => {
            let sent = String::from_utf8_lossy(&call.payload).into_owned();
            went.sent.push(sent);
            let Some((status, _)) = node.provider else {
                return Err(program::wrong_state("no connection opened"));
            };
            Ok(abi::encode(&Opened {
                status,
                headers: Vec::new(),
                stream: 1,
            }))
        }
        HTTP_NEXT => Ok(abi::encode(&body.take())),
        LAND => {
            let (_, op): (String, Vec<u8>) = abi::decode(&call.payload).unwrap();
            let Op::ReportSignIn { number, report } = abi::decode(&op).unwrap() else {
                panic!("a sign-in is said of");
            };
            assert_eq!(number, NUMBER);
            went.reports.push(report);
            Ok(Vec::new())
        }
        other => panic!("{other}"),
    });
    ran.unwrap();
    went
}

fn one(went: Went) -> SignInReport {
    let [report] = went.reports.try_into().expect("one report");
    report
}

fn page_of(sign_in: &SignIn) -> Opening {
    match one(went(Some(sign_in), &changed(), &node())) {
        SignInReport::Opened(page) => page,
        other => panic!("{other:?}"),
    }
}

fn state_in(page: &Opening) -> String {
    let (_, state) = page
        .url
        .split_once("&state=")
        .expect("the page has a state");
    state.split('&').next().unwrap().to_owned()
}

fn finishing(returned: impl Fn(&str) -> String) -> SignIn {
    let page = page_of(&claude(Stage::Opening));
    let returned = returned(&state_in(&page));
    claude(Stage::Finishing { page, returned })
}

#[test]
fn a_page_opens_alike_however_often_its_node_is_told_and_says_where_it_goes_on() {
    let page = page_of(&claude(Stage::Opening));
    assert_eq!(page, page_of(&claude(Stage::Opening)), "after a restart");
    assert_eq!(page.back, "");
    let chatgpt = page_of(&sign_in("openai", "chatgpt", Stage::Opening));
    assert_eq!(chatgpt.back, "http://localhost:1455/auth/callback");
    let emptied = Node {
        secret: 8,
        ..node()
    };
    let anew = one(went(Some(&claude(Stage::Opening)), &changed(), &emptied));
    let SignInReport::Opened(anew) = anew else {
        panic!("{anew:?}");
    };
    assert_ne!(state_in(&anew), state_in(&page), "another secret");
}

#[test]
fn a_code_is_traded_with_what_only_this_node_knows_and_the_login_is_sealed_for_its_opener() {
    let sign_in = finishing(|state| format!("c0de#{state}"));
    let went = went(Some(&sign_in), &changed(), &node());
    let [sent] = went.sent.as_slice() else {
        panic!("a code is traded once: {:?}", went.sent);
    };
    let verifier = catalog::verifier(&[9; 32], NUMBER);
    assert!(sent.contains("c0de") && sent.contains(&verifier), "{sent}");
    let Stage::Finishing { page, .. } = &sign_in.stage else {
        panic!("the sign-in is finishing");
    };
    assert!(!page.url.contains(&verifier), "the page is public");
    let (program, json): (String, Vec<u8>) = abi::decode(&went.sealed[0]).unwrap();
    assert_eq!(program, contract::PROGRAM);
    let sealed = contract::Sealed {
        provider: "anthropic".to_owned(),
        name: sign_in.name.clone(),
        owner: OWNER,
        sealed: Vec::new(),
    };
    let base = "https://api.anthropic.com";
    let account = taking::checked(&sealed, base, &json).unwrap();
    assert!(matches!(account.auth, Auth::Grant(grant) if grant.refresh == "refresh"));
    let anothers = contract::Sealed {
        owner: 16,
        ..sealed
    };
    assert!(taking::checked(&anothers, base, &json).is_err());
    assert_eq!(one(went), SignInReport::SignedIn(b"sealed".to_vec()));
}

#[test]
fn a_code_that_is_not_taken_leaves_the_page_open_and_says_why() {
    let ours = finishing(|state| format!("c0de#{state}"));
    let old = Node {
        provider: Some((400, r#"{"error_description":"The code has expired"}"#)),
        ..node()
    };
    let refused = one(went(Some(&ours), &changed(), &old));
    assert!(
        matches!(&refused, SignInReport::Refused(why) if why.contains("The code has expired")),
        "{refused:?}"
    );
    let unreachable = Node {
        provider: None,
        ..node()
    };
    let refused = one(went(Some(&ours), &changed(), &unreachable));
    assert!(matches!(refused, SignInReport::Refused(_)), "{refused:?}");
    let anothers = finishing(|_| "c0de#another".to_owned());
    let went = went(Some(&anothers), &changed(), &node());
    assert!(went.sent.is_empty(), "another sign-in's code goes nowhere");
    let refused = one(went);
    assert!(matches!(refused, SignInReport::Refused(_)), "{refused:?}");
}

#[test]
fn a_page_whose_secret_the_node_lost_is_over() {
    let sign_in = finishing(|state| format!("c0de#{state}"));
    let emptied = Node {
        secret: 8,
        ..node()
    };
    let went = went(Some(&sign_in), &changed(), &emptied);
    assert!(went.sent.is_empty());
    let over = one(went);
    assert!(matches!(over, SignInReport::Failed(_)), "{over:?}");
}

#[test]
fn a_step_that_is_gone_or_another_runs_is_left_alone_and_one_that_broke_is_over() {
    let sign_in = finishing(|state| format!("c0de#{state}"));
    assert!(went(None, &changed(), &node()).reports.is_empty());
    let busy = Node {
        lock: Lock::Busy,
        ..node()
    };
    let left = went(Some(&sign_in), &changed(), &busy);
    assert!(left.sent.is_empty() && left.reports.is_empty());
    let broke = Event::Unanswered {
        id: sign_in::FOLLOWED,
        since: 1,
        height: 2,
        why: "the run broke".to_owned(),
        writes: told(),
    };
    let broke = went(Some(&sign_in), &broke, &node());
    assert!(broke.sent.is_empty());
    let over = SignInReport::Failed("the run broke".to_owned());
    assert_eq!(one(broke), over);
}
