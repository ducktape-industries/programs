//! A fake network whose accounts did things, for the tests of the views that say what they did:
//! `subscriptions` keeps what a test puts in `Kept`, and each thing's own program names it.
use std::cell::RefCell;
use std::rc::Rc;

use ::store::labels::{Labels, LinkPreviews};
use ::store::standings::{LinkStandings, Standing, Standings, Tone};
use abi::BlobId;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_contract::{Category, Face, Kind, Profile, Standing as Active, mock};
use program::preview::{Preview, PreviewBody};
use view::methods::{
    BlobManifest, BlobSection, Call, CarriedView, Manifested, NamedQuery, SectionAsk, Sectioned,
};
use view::pictures::blob_get_id;
use view::prelude::Query as Asked;
use view::testing::{TestAppContext, manifest_naming};
use view::wire::manifest::{MANIFEST_SECTION, Manifest};

use super::*;

pub const READER: u64 = 7;
pub const CLO: u64 = 18;
/// Agents, where every other account is a person.
pub const ADA: u64 = 21;
pub const BEN: u64 = 56;
pub const DOV: u64 = 92;
pub const COMPUTE: u64 = 151;
pub const FORGE: &str = "ducktape-industries/forge";
pub const TASK: &str = "ducktape-industries/task";
pub const FILES: &str = "ducktape-industries/files";
/// A post of `DOV`'s that only `DOV` answered under.
pub const DOVS_THREAD: u64 = 200;
/// One that `ADA` answered under too.
pub const DOVS_THREAD_ANSWERED: u64 = 210;
/// A message that says what its room is called, as the one a room took its title from does.
pub const SAYS_ITS_ROOMS_TITLE: u64 = 300;
/// One that links a task, a file its program names to no one, and a screen, each by its address alone.
pub const LINKS_BARE: u64 = 310;
const SAID_WITH_BARE_LINKS: &str = "Look at duck://testnet-0a1b2c3d/@ducktape-industries/task/12.
Then duck://testnet-0a1b2c3d/@ducktape-industries/files/home/dov/kept.
And duck://testnet-0a1b2c3d/@ducktape-industries/subscriptions/now";
const CONVERSATIONS_CODE: BlobId = BlobId::Sha256([2; 32]);

/// The programs whose things a line is about, each with what its view calls itself, and calls the one
/// screen it offers, `now`.
const CALLED: [(&str, BlobId, &str); 4] = [
    (
        subscriptions_contract::PROGRAM,
        BlobId::Sha256([5; 32]),
        "Now",
    ),
    (FORGE, BlobId::Sha256([1; 32]), "Forge"),
    (TASK, BlobId::Sha256([3; 32]), "Tasks"),
    (FILES, BlobId::Sha256([4; 32]), "Files"),
];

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

struct Things;

impl program::Program for Things {
    const NAME: &'static str = "things";
    type Op = Nothing;
    type Query = Question;
    type Reply = Answer;
    const TABLES: &'static [program::schema::Table] = &[];

    fn query(_: &program::QueryCtx, asked: Question) -> Result<Answer, program::Error> {
        Ok(told(asked))
    }
}

struct Conversations;

impl program::Program for Conversations {
    const NAME: &'static str = conversations_contract::PROGRAM;
    type Op = conversations_contract::Op;
    type Query = conversations_contract::Query;
    type Reply = conversations_contract::Reply;
    const TABLES: &'static [program::schema::Table] = &[];

    fn query(_: &program::QueryCtx, asked: Self::Query) -> Result<Self::Reply, program::Error> {
        Ok(the_rooms(asked))
    }
}

fn the_rooms(asked: conversations_contract::Query) -> conversations_contract::Reply {
    match asked {
        conversations_contract::Query::Label { resource } => {
            assert_eq!(resource, a_room().resource);
            conversations_contract::Reply::Label(Some(conversations_contract::Label {
                title: "tf-alive".into(),
                path: vec!["alive".into()],
            }))
        }
        conversations_contract::Query::PlaceLabel { at } => {
            assert_eq!(at.resource.id, "12", "the one thing work is on");
            conversations_contract::Reply::Label(Some(conversations_contract::Label {
                title: "Ship the film".into(),
                path: vec!["12".into()],
            }))
        }
        conversations_contract::Query::LinkPreview { path, .. } => {
            let seq = path.last().expect("a message's link").clone();
            let words = match seq.parse::<u64>() {
                Ok(SAYS_ITS_ROOMS_TITLE) => "tf\nalive".into(),
                Ok(LINKS_BARE) => SAID_WITH_BARE_LINKS.into(),
                _ => format!("said {seq}"),
            };
            conversations_contract::Reply::LinkPreview(Some(Preview {
                title: "tf-alive · ada".into(),
                caption: format!("Message {seq}"),
                body: PreviewBody::Words(words),
            }))
        }
        conversations_contract::Query::Thread { root_seq, .. } => {
            assert!([DOVS_THREAD, DOVS_THREAD_ANSWERED].contains(&root_seq));
            conversations_contract::Reply::Thread {
                root: Some(by(DOV)),
                replies: conversations_contract::PageResponse {
                    height: 1,
                    items: Vec::new(),
                    next: None,
                },
            }
        }
        conversations_contract::Query::Repliers { roots, .. } => {
            let answered = |root| match root {
                DOVS_THREAD_ANSWERED => (root, vec![by(DOV), by(ADA)]),
                root => (root, vec![by(DOV)]),
            };
            conversations_contract::Reply::Repliers(roots.into_iter().map(answered).collect())
        }
        other => panic!("a view of Newest asked conversations {other:?}"),
    }
}

fn by(author: u64) -> MsgRow {
    MsgRow::by(conversations_contract::Principal::Account(author))
}

fn title(path: &[String]) -> Option<&'static str> {
    match path.join("/").as_str() {
        "programs/change/9" => Some("programs #9 · A calmer sidebar · merged"),
        "programs/change/7" => Some("programs #7 · Faster lists · open"),
        "12" => Some("Ship the film"),
        "90" => Some("Cut the trailer"),
        _ => None,
    }
}

fn told(asked: Question) -> Answer {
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
            let stands = |path: &[String]| Standing {
                stage: match path {
                    [task] if task == "90" => Stage::UnderWay,
                    _ => Stage::Over {
                        word: "Done".into(),
                        tone: Tone::Good,
                    },
                },
                since: 1,
            };
            Answer::LinkStandings(Standings {
                height: 1,
                items: (ask.paths.into_iter())
                    .map(|path| {
                        let stands = stands(&path);
                        (path, Some(stands))
                    })
                    .collect(),
                next: None,
            })
        }
    }
}

pub fn did(n: u64, by: u64, address: &str, kind: &str) -> Newest {
    Newest {
        by,
        n,
        height: n,
        address: address.into(),
        kind: kind.into(),
        text: "words for a program".into(),
        event: Vec::new(),
        time: Later(Some(1_000 * n)),
    }
}

pub fn a_room() -> conversations_contract::Address {
    let room = conversations_contract::Resource::new("ducktape-industries/chat", "room", "alive");
    conversations_contract::Address::of(room)
}

pub fn posted(n: u64, by: u64, seq: u64) -> Newest {
    answered(n, by, seq, None)
}

pub fn answered(n: u64, by: u64, seq: u64, thread: Option<u64>) -> Newest {
    let tail = conversations_contract::link::path(&a_room(), None);
    let tail: Vec<&str> = tail.iter().map(String::as_str).collect();
    let address = ducklink::path(conversations_contract::PROGRAM, &tail).unwrap();
    let event = conversations_contract::frame::encode(&Posted {
        resource: a_room().resource,
        seq,
        message_id: format!("m{seq}"),
        author: conversations_contract::Principal::Account(by),
        thread,
        mentions: Vec::new(),
        notice: false,
    });
    Newest {
        event,
        ..did(n, by, &address, POSTED_KIND)
    }
}

fn called_in_its_manifest(name: &str) -> Manifest {
    Manifest {
        wire_id: String::new(),
        name: name.into(),
        description: String::new(),
        capabilities: Vec::new(),
        min_width: 0,
        targets: Vec::new(),
        icon: String::new(),
        tint: view::Tint::None,
        width: None,
    }
}

fn profile(number: u64) -> Profile {
    let kind = match number {
        COMPUTE => Kind::System("ducktape-industries/compute".into()),
        ADA | BEN | DOV => Kind::Program {
            manager: READER,
            category: Category::Agent,
            standing: Active::Active,
            script: None,
        },
        _ => Kind::User,
    };
    Profile {
        number,
        name: format!("account {number}"),
        kind,
    }
}

/// What identity says of these accounts: whether one is a person's, as a line asks before it stands,
/// and their names and faces, as a view asks of who it draws.
pub fn who(query: &identity_contract::Query) -> identity_contract::Reply {
    let answer = match query {
        identity_contract::Query::Profile { number } => {
            Some(identity_contract::Reply::Profile(Some(profile(*number))))
        }
        identity_contract::Query::Faces { accounts } => {
            let faces: Vec<_> = (accounts.iter())
                .map(|number| Face::from(profile(*number)))
                .collect();
            mock::found(&faces, query)
        }
        _ => None,
    };
    answer.unwrap_or_else(|| panic!("a view of Newest asked identity {query:?}"))
}

pub type Kept = Rc<RefCell<Vec<Newest>>>;

pub fn serve(cx: &TestAppContext, kept: &Kept) {
    let status = NodeStatus {
        height: 10,
        block_time_ms: 1_000,
        ..NodeStatus::default()
    };
    cx.host().at_tip(status, 10_000);
    cx.host()
        .handle::<Asked<programs_contract::Contract>>(|query| {
            Ok(match query {
                programs_contract::Query::Roster => programs_contract::Reply::Roster {
                    height: 10,
                    programs: Vec::new(),
                    views: Vec::new(),
                },
                programs_contract::Query::Renames(10) => {
                    programs_contract::Reply::Renames(Vec::new())
                }
                programs_contract::Query::Program(program) => {
                    let code = match program.as_str() {
                        conversations_contract::PROGRAM => Some(CONVERSATIONS_CODE),
                        program => (CALLED.iter())
                            .find(|(called, _, _)| *called == program)
                            .map(|(_, code, _)| *code),
                    };
                    programs_contract::Reply::Program {
                        height: 10,
                        entry: code.map(|code| programs_contract::Entry {
                            program,
                            code,
                            params: Vec::new(),
                        }),
                    }
                }
                other => panic!("a view of Newest asked programs {other:?}"),
            })
        });
    cx.host().handle::<BlobManifest>(|asked: String| {
        let called = (CALLED.iter()).find(|(_, code, _)| blob_get_id(code) == asked);
        Ok(called.map(|(_, _, name)| Manifested {
            size: 512,
            view: Some(CarriedView {
                size: 256,
                manifest: Some(called_in_its_manifest(name)),
            }),
        }))
    });
    cx.host().handle::<BlobSection>(|asked: SectionAsk| {
        let called = (CALLED.iter()).find(|(_, code, _)| blob_get_id(code) == asked.id);
        let section = match (asked.name == MANIFEST_SECTION, called) {
            (true, called) => called.map(|&(_, _, name)| manifest_naming(name, &[("now", name)])),
            (false, Some(_)) => Some(abi::encode(&program::schema::interface::<Things>())),
            (false, None) => Some(abi::encode(&program::schema::interface::<Conversations>())),
        };
        Ok(Some(Sectioned { section }))
    });
    cx.host()
        .handle::<NamedQuery>(|call: Call| match abi::decode(&call.body) {
            Ok(asked) => Ok(abi::encode(&told(asked))),
            Err(_) => Err(view::host::Error::new("unknown_query", "no such query")),
        });
    cx.host()
        .handle::<Asked<conversations_contract::Contract>>(|query| Ok(the_rooms(query)));
    cx.host()
        .handle::<Asked<identity_contract::Contract>>(|query| Ok(who(&query)));
    let kept = kept.clone();
    cx.host()
        .handle::<Asked<subscriptions_contract::Contract>>(move |query| {
            let subscriptions_contract::Query::Newest { page } = query else {
                panic!("a view of Newest asked subscriptions {query:?}");
            };
            let mut items = kept.borrow().clone();
            items.sort_by_key(|newest| std::cmp::Reverse(newest.n));
            if let Some(after) = &page.after {
                let read: u64 = abi::decode(after).expect("a cursor of this listing");
                items.retain(|newest| newest.n < read);
            }
            let more = items.len() as u64 > page.limit();
            items.truncate(page.limit() as usize);
            let last = items.last().map(|newest| abi::encode(&newest.n));
            Ok(subscriptions_contract::Reply::Newest(
                subscriptions_contract::PageResponse {
                    height: 1,
                    items: items.iter().map(Open::of).collect(),
                    next: last.filter(|_| more),
                },
            ))
        });
}

pub fn a_busy_network() -> Kept {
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
