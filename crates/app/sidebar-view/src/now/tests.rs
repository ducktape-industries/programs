//! Now against the fake host: which activities make a line and in what words, what comes in, slides
//! and beats when a newer one is heard, and the one row it is under a finger until it is pressed.
use std::cell::RefCell;
use std::rc::Rc;

use ::store::labels::{Labels, LinkPreviews};
use ::store::standings::{LinkStandings, Standing, Standings, Tone};
use abi::BlobId;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity::{Account, Card, Control, Identity};
use program::preview::{Preview, PreviewBody};
use programs::Programs;
use subscriptions::Subscriptions;
use view::methods::{
    BlobSection, Call, HostSession, LinkOpen, NamedQuery, SectionAsk, Sectioned, Session,
};
use view::prelude::Query as Asked;
use view::testing::TestAppContext;

use super::*;

const READER: u64 = 7;
const ADA: u64 = 21;
const BEN: u64 = 56;
const CLO: u64 = 18;
const DOV: u64 = 92;
const COMPUTE: u64 = 151;
const FORGE: &str = "ducktape-industries/forge";
const TASK: &str = "ducktape-industries/task";
const FILES: &str = "ducktape-industries/files";
const THE_THINGS_CODE: BlobId = BlobId::Sha256([1; 32]);
const CONVERSATIONS_CODE: BlobId = BlobId::Sha256([2; 32]);

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Nothing {
    Nothing,
}

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Question {
    LinkPreviews(LinkPreviews),
    LinkStandings(LinkStandings),
}

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Answer {
    LinkPreviews(Labels),
    LinkStandings(Standings),
}

/// A program that names its things and says how each stands, as forge and task do.
struct Things;

impl program::Program for Things {
    const NAME: &'static str = "things";
    type Op = Nothing;
    type Query = Question;
    type Reply = Answer;
    const TABLES: &'static [program::schema::Table] = &[];

    fn query(_: &program::QueryCtx, asked: Question) -> Result<Answer, program::Error> {
        Ok(answered(asked))
    }
}

fn title(path: &[String]) -> Option<&'static str> {
    match path.join("/").as_str() {
        "programs/change/9" => Some("programs #9 · A calmer sidebar · merged"),
        "programs/change/7" => Some("programs #7 · Faster lists · open"),
        "12" => Some("Ship the film"),
        _ => None,
    }
}

fn answered(asked: Question) -> Answer {
    match asked {
        Question::LinkPreviews(ask) => Answer::LinkPreviews(Labels {
            height: 1,
            items: (ask.paths.into_iter())
                .map(|path| {
                    let named = title(&path).map(str::to_owned);
                    (path, named)
                })
                .collect(),
            next: None,
        }),
        Question::LinkStandings(ask) => {
            let done = Standing {
                stage: Stage::Over {
                    word: "Done".into(),
                    tone: Tone::Good,
                },
                since: 1,
            };
            Answer::LinkStandings(Standings {
                height: 1,
                items: (ask.paths.into_iter())
                    .map(|path| (path, Some(done.clone())))
                    .collect(),
                next: None,
            })
        }
    }
}

fn did(n: u64, by: u64, address: &str, kind: &str) -> Newest {
    Newest {
        by,
        n,
        height: n,
        address: address.into(),
        kind: kind.into(),
        text: "words for a program".into(),
        event: Vec::new(),
    }
}

fn a_room() -> conversations_contract::Address {
    let room = conversations_contract::Resource::new("chat", "room", "alive");
    conversations_contract::Address::of(room)
}

fn posted(n: u64, by: u64, seq: u64) -> Newest {
    let tail = conversations_contract::link::path(&a_room(), None);
    let tail: Vec<&str> = tail.iter().map(String::as_str).collect();
    let address = ducklink::path(conversations_contract::PROGRAM, &tail).unwrap();
    let event = conversations_contract::frame::encode(&Posted {
        resource: a_room().resource,
        seq,
        message_id: format!("m{seq}"),
        author: conversations_contract::Principal::Account(by),
        thread: None,
        mentions: Vec::new(),
        notice: false,
    });
    Newest {
        event,
        ..did(n, by, &address, POSTED_KIND)
    }
}

type Kept = Rc<RefCell<Vec<Newest>>>;

fn serve(cx: &TestAppContext, kept: &Kept) {
    let tree = Rc::new(crate::tests::Tree::default());
    crate::tests::shared(cx, &tree);
    cx.host().handle::<Asked<Programs>>(|query| {
        Ok(match query {
            programs::Query::Roster => programs::Reply::Roster {
                height: 10,
                programs: Vec::new(),
                views: Vec::new(),
            },
            programs::Query::Renames(10) => programs::Reply::Renames(Vec::new()),
            programs::Query::Program(program) => {
                let code = match program.as_str() {
                    conversations_contract::PROGRAM => Some(CONVERSATIONS_CODE),
                    FORGE | TASK | FILES => Some(THE_THINGS_CODE),
                    _ => None,
                };
                programs::Reply::Program {
                    height: 10,
                    entry: code.map(|code| programs::Entry {
                        program,
                        code,
                        params: Vec::new(),
                    }),
                }
            }
            other => panic!("Now asked programs {other:?}"),
        })
    });
    cx.host().handle::<BlobSection>(|asked: SectionAsk| {
        let conversations_code = format!("sha256:{}", abi::hex(CONVERSATIONS_CODE.digest()));
        let interface = match asked.id == conversations_code {
            true => program::schema::interface::<conversations::Conversations>(),
            false => program::schema::interface::<Things>(),
        };
        Ok(Some(Sectioned {
            section: Some(borsh::to_vec(&interface).expect("a schema's bytes")),
        }))
    });
    cx.host()
        .handle::<NamedQuery>(|call: Call| match abi::decode(&call.body) {
            Ok(asked) => Ok(abi::encode(&answered(asked))),
            Err(_) => Err(view::host::Error::new("unknown_query", "no such query")),
        });
    cx.host()
        .handle::<Asked<conversations::Conversations>>(|query| {
            Ok(match query {
                conversations::Query::Label { resource } => {
                    assert_eq!(resource, a_room().resource);
                    conversations::Reply::Label(Some(conversations::Label {
                        title: "tf-alive".into(),
                        path: vec!["alive".into()],
                    }))
                }
                conversations::Query::LinkPreview { path, lines: 1 } => {
                    let seq = path.last().expect("a message's link").clone();
                    conversations::Reply::LinkPreview(Some(Preview {
                        title: "tf-alive · ada".into(),
                        caption: format!("Message {seq}"),
                        body: PreviewBody::Words(format!("said {seq}")),
                    }))
                }
                other => panic!("Now asked conversations {other:?}"),
            })
        });
    cx.host().handle::<Asked<Identity>>(|query| match query {
        identity::Query::Get { number } => Ok(identity::Reply::Account(Some(Account {
            number,
            card: Card {
                name: format!("account {number}"),
                avatar: None,
                bio: None,
                updated_at: 0,
            },
            control: match number {
                COMPUTE => Control::System {
                    program: "ducktape-industries/compute".into(),
                },
                _ => Control::User { keys: Vec::new() },
            },
        }))),
        other => panic!("Now asked identity {other:?}"),
    });
    cx.host().never::<Asked<attribution::Attribution>>();
    let kept = kept.clone();
    cx.host().handle::<Asked<Subscriptions>>(move |query| {
        let subscriptions::Query::Newest { page } = query else {
            panic!("Now asked subscriptions {query:?}");
        };
        let mut items = kept.borrow().clone();
        items.sort_by_key(|newest| std::cmp::Reverse(newest.n));
        let more = items.len() as u64 > page.limit();
        items.truncate(page.limit() as usize);
        Ok(subscriptions::Reply::Newest(subscriptions::PageResponse {
            height: 1,
            items: items.iter().map(Open::of).collect(),
            next: more.then(|| vec![1]),
        }))
    });
}

fn opened(kept: &Kept, account: Option<u64>) -> TestAppContext {
    let mut cx = TestAppContext::new();
    serve(&cx, kept);
    let session = cx.host().stream::<HostSession>();
    cx.open::<Sidebar>();
    cx.run_until_parked();
    session.send(Session {
        chain_id: "testnet#0a1b2c3d".into(),
        account,
        ..Session::default()
    });
    cx.run_until_parked();
    cx
}

fn under_a_finger(kept: &Kept) -> TestAppContext {
    let mut cx = opened(kept, Some(READER));
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    cx
}

fn press(cx: &mut TestAppContext, key: &str) {
    cx.simulate_click(key);
    cx.run_until_parked();
}

fn turned_to(cx: &mut TestAppContext, place: &str) {
    let dock = cx.host().stream::<view::methods::HostRoute>();
    dock.send(place.to_owned());
    cx.run_until_parked();
}

fn stands_in_now(cx: &TestAppContext) -> Vec<String> {
    let now = cx.find("sidebar-now").expect("Now");
    let named = now.children().iter().filter_map(|node| node.key());
    named.map(str::to_owned).collect()
}

fn says(cx: &TestAppContext, n: u64) -> Option<Vec<String>> {
    let mut nodes = vec![cx.find(&format!("now-{n}"))?];
    let mut said = Vec::new();
    while let Some(node) = nodes.pop() {
        said.extend(node.text().map(str::to_owned));
        nodes.extend(node.children().iter().rev());
    }
    Some(said)
}

fn a_busy_network() -> Kept {
    Rc::new(RefCell::new(vec![
        did(1, CLO, "@ducktape-industries/task/12", "status"),
        did(
            2,
            BEN,
            "@ducktape-industries/forge/programs/change/7",
            "reviewed",
        ),
        posted(3, ADA, 121),
        did(
            4,
            DOV,
            "@ducktape-industries/files/home/dov/kept",
            "changed",
        ),
        did(5, READER, "@ducktape-industries/task/12", "status"),
    ]))
}

#[test]
fn now_shows_the_newest_three_the_reader_may_read_and_none_of_their_own() {
    let cx = opened(&a_busy_network(), Some(READER));
    assert_eq!(
        says(&cx, 1).unwrap(),
        ["Done: Ship the film", "task"],
        "how a thing stands, where the word is no verb"
    );
    assert_eq!(
        says(&cx, 2).unwrap(),
        ["Reviewed programs #7 · Faster lists · open", "forge"]
    );
    assert_eq!(says(&cx, 3).unwrap(), ["said 121", "tf-alive"]);
    assert_eq!(says(&cx, 4), None, "its program names it to no one");
    assert_eq!(says(&cx, 5), None, "the reader's own");
    assert!(
        cx.find("now-head").is_none(),
        "beside a pointer nothing folds"
    );
    for n in [1, 2, 3] {
        let motion = cx.interactivity(&format!("now-{n}")).motion.clone();
        let motion = motion.expect("a line slides");
        assert!(motion.enter.is_none(), "a line first shown stands still");
        assert!(motion.repeat.is_none(), "nothing in Now keeps moving");
    }
    let beat = cx.interactivity("now-beat-3").motion.clone();
    assert!(beat.is_none_or(|beat| beat.enter.is_none()));
}

#[test]
fn what_a_program_did_by_itself_is_no_line_and_takes_no_place_of_the_three() {
    let kept = a_busy_network();
    let merged = "@ducktape-industries/forge/programs/change/9";
    kept.borrow_mut().push(did(6, COMPUTE, merged, "merged"));
    let cx = opened(&kept, Some(READER));
    assert_eq!(says(&cx, 6), None);
    for n in [1, 2, 3] {
        assert!(says(&cx, n).is_some(), "line {n}");
    }
}

#[test]
fn now_stands_above_desks_rows_on_a_phone_and_in_no_other_place() {
    let mut cx = under_a_finger(&a_busy_network());
    assert_eq!(says(&cx, 3).unwrap(), ["said 121", "tf-alive"]);
    let desk = cx
        .find("phone-desk")
        .expect("Desk is the phone's first place");
    let stands_at = |id: &str| (desk.children().iter()).position(|node| node.key() == Some(id));
    assert!(stands_at("sidebar-now").expect("Now") < stands_at("desk-tabs").expect("the tabs"));
    turned_to(&mut cx, "workspace");
    assert!(cx.find("sidebar-now").is_none());
}

#[test]
fn now_reads_one_page_and_fewer_than_three_lines_are_an_answer() {
    let unread = |n: u64| {
        did(
            n,
            100 + n,
            "@ducktape-industries/files/home/dov/kept",
            "changed",
        )
    };
    let kept: Vec<Newest> = [posted(1, ADA, 121)]
        .into_iter()
        .chain((2..=20).map(unread))
        .collect();
    let kept = Rc::new(RefCell::new(kept));
    let mut cx = opened(&kept, Some(READER));
    assert!(says(&cx, 1).is_some(), "the last row of the page");
    kept.borrow_mut().push(unread(21));
    cx.host().stand::<Subscriptions>().moved();
    cx.run_until_parked();
    assert!(cx.find("sidebar-now").is_none());
    for query in cx.host().requests::<Asked<Subscriptions>>() {
        let subscriptions::Query::Newest { page } = query else {
            panic!("{query:?}");
        };
        assert_eq!((page.after, page.limit), (None, None));
    }
}

#[test]
fn a_newer_activity_comes_in_below_the_rest_and_the_dot_beats_once() {
    let kept = a_busy_network();
    let mut cx = opened(&kept, Some(READER));
    kept.borrow_mut().retain(|newest| newest.by != BEN);
    kept.borrow_mut().push(did(
        6,
        BEN,
        "@ducktape-industries/forge/programs/change/9",
        "merged",
    ));
    cx.host().stand::<Subscriptions>().moved();
    cx.run_until_parked();
    assert_eq!(says(&cx, 2), None, "each account has one line");
    assert_eq!(
        says(&cx, 6).unwrap(),
        ["Merged programs #9 · A calmer sidebar", "forge"],
        "the state its title ends in is what was done"
    );
    let comes = |n: u64| {
        let motion = cx.interactivity(&format!("now-{n}")).motion.clone();
        let motion = motion.expect("a line slides");
        assert!(motion.layout.is_some() & motion.exit.is_some());
        motion.enter.is_some()
    };
    assert_eq!([1, 3, 6].map(comes), [false, false, true]);
    let beat = cx.interactivity("now-beat-6").motion.clone();
    let beat = beat.expect("the dot beats");
    assert!(beat.enter.is_some() & beat.repeat.is_none());

    cx.simulate_click("now-6");
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<LinkOpen>().len(), 1);
}

#[test]
fn a_network_that_keeps_no_newest_shows_no_now() {
    let kept = a_busy_network();
    let mut cx = TestAppContext::new();
    serve(&cx, &kept);
    cx.host().handle::<Asked<Subscriptions>>(|_| {
        Err(view::host::Error::new("unknown_query", "no such query"))
    });
    let session = cx.host().stream::<HostSession>();
    cx.open::<Sidebar>();
    session.send(Session {
        chain_id: "testnet#0a1b2c3d".into(),
        account: Some(READER),
        ..Session::default()
    });
    cx.run_until_parked();
    assert!(cx.find("sidebar-now").is_none());
}

#[test]
fn under_a_finger_now_is_one_row_until_a_press_unfolds_it_and_one_on_its_head_folds_it() {
    let mut cx = under_a_finger(&a_busy_network());
    let one_row = ["sidebar-now-drawn", "now-head"];
    assert_eq!(stands_in_now(&cx), one_row);
    assert_eq!([1, 2].map(|n| says(&cx, n)), [None, None]);
    let hit = view::design::TOUCH.hit;
    assert_eq!(cx.style("now-head").size.height, Some(hit.into()));
    let head = cx.interactivity("now-head").aria.clone();
    assert_eq!(head.expanded, Some(false));
    assert_eq!(head.label.as_deref(), Some("Now. account 21: said 121"));

    press(&mut cx, "now-head");
    assert_eq!(
        stands_in_now(&cx),
        ["sidebar-now-drawn", "now-head", "now-1", "now-2", "now-3"]
    );
    assert_eq!(cx.interactivity("now-head").aria.expanded, Some(true));
    for n in [1, 2, 3] {
        let row = format!("now-{n}");
        assert_eq!(cx.style(&row).size.height, Some(hit.into()));
        let motion = cx.interactivity(&row).motion.clone();
        let came = motion.is_some_and(|motion| motion.enter.is_some());
        assert!(!came, "line {n} was there and only unfolds");
    }
    assert!(cx.host().requests::<LinkOpen>().is_empty());

    press(&mut cx, "now-1");
    let opened = cx.host().requests::<LinkOpen>();
    let task = "duck://testnet-0a1b2c3d/@ducktape-industries/task/12";
    assert_eq!(
        opened.iter().map(|open| open.as_str()).collect::<Vec<_>>(),
        [task]
    );
    press(&mut cx, "now-head");
    assert_eq!(stands_in_now(&cx), one_row);
}

#[test]
fn a_newer_activity_rolls_the_one_row_over_and_coming_back_to_desk_rolls_nothing() {
    let kept = a_busy_network();
    let mut cx = under_a_finger(&kept);
    let enters = |cx: &TestAppContext, id: &str| {
        let motion = cx.interactivity(id).motion.clone();
        motion.is_some_and(|motion| motion.enter.is_some())
    };
    assert!(!enters(&cx, "now-3"), "a line first shown stands still");
    let merged = "@ducktape-industries/forge/programs/change/9";
    kept.borrow_mut().retain(|newest| newest.by != BEN);
    kept.borrow_mut().push(did(6, BEN, merged, "merged"));
    cx.host().stand::<Subscriptions>().moved();
    cx.run_until_parked();
    assert_eq!(
        says(&cx, 6).unwrap(),
        ["Merged programs #9 · A calmer sidebar", "forge"]
    );
    assert_eq!(says(&cx, 3), None);
    assert!(cx.find("now-was-3").is_some(), "the line before it leaves");
    for id in ["now-6", "now-was-3", "now-beat-6"] {
        assert!(enters(&cx, id), "{id}");
    }
    press(&mut cx, "now-head");
    for id in ["now-1", "now-3", "now-6"] {
        assert!(!enters(&cx, id), "{id} came before Now unfolded");
    }
    press(&mut cx, "now-head");
    assert!(!enters(&cx, "now-6"), "nor does folding roll it in again");

    kept.borrow_mut().retain(|newest| newest.by != ADA);
    kept.borrow_mut().push(posted(7, ADA, 122));
    cx.host().stand::<Subscriptions>().moved();
    cx.run_until_parked();
    assert!(enters(&cx, "now-7") & enters(&cx, "now-was-6"));
    assert!(cx.find("now-was-3").is_none());
    turned_to(&mut cx, "workspace");
    turned_to(&mut cx, "desk");
    assert!(cx.find("now-was-6").is_none());
    for id in ["now-7", "now-beat-7"] {
        assert!(!enters(&cx, id), "{id}");
    }
}

#[test]
fn now_starts_folded_again_for_another_account() {
    let mut cx = under_a_finger(&a_busy_network());
    press(&mut cx, "now-head");
    assert!(says(&cx, 1).is_some());
    cx.host().stream::<HostSession>().send(Session {
        chain_id: "testnet#0a1b2c3d".into(),
        account: Some(READER + 1),
        ..Session::default()
    });
    cx.run_until_parked();
    assert_eq!(stands_in_now(&cx), ["sidebar-now-drawn", "now-head"]);
    assert_eq!(cx.interactivity("now-head").aria.expanded, Some(false));
}
