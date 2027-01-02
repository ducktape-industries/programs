//! Who works now, drawn by a view over a fake node: what each piece of work is called and opens, what
//! it does, and what stays as turns go on.
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use abi::open::{Later, Open};
use agents_trait::{Asked, AskedIn, PageRows, Stood, Which, Work};
use harness_provider_trait::{Provider, Standstill};
use messaging_trait::{Message, PageResponse, Principal};
use newest_view::testing::{InWords, OfAMessage, Talks};
use program::preview::{Preview, PreviewBody};
use resource_trait::{Described, Label, What};
use serde::{Deserialize, Serialize};
use view::methods::{Capability, Query};
use view::testing::TestAppContext;

use super::*;
use crate::On;

const CHAIN: &str = "testnet#0a1b2c3d";
const TECH: u64 = 21;
const GRACE: u64 = 66;
const CHIIKAWA: u64 = 39;
const AGENTS: &str = "ducktape-industries/harness";

#[derive(Default, Serialize, Deserialize)]
struct Reader {
    #[serde(skip)]
    at_work: Option<Entity<AtWork>>,
}

impl View for Reader {
    const NAME: &'static str = "Reader";
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Host,
        Capability::Program,
        Capability::Blob,
        Capability::Store,
    ];

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let at_work = cx.new(|_| AtWork::default());
        at_work.update(cx, |work, cx| work.follow(CHAIN, cx));
        self.at_work = Some(at_work);
    }
}

impl Render for Reader {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let at_work = self.at_work.as_ref().expect("held since the view attached");
        let at_work = at_work.get();
        let busy = at_work.busy().into_iter().flatten();
        let lines = busy.flat_map(|busy| {
            busy.works.iter().map(|work| {
                let on = match &work.on {
                    Some(On::Thing(name)) => name.clone(),
                    Some(On::Topic(topic)) => format!("({topic})"),
                    Some(On::Words { words, by, room }) => {
                        let room = room.as_deref().unwrap_or("nowhere");
                        format!("“{words}” of {by:?} in {room}")
                    }
                    None => "untitled".to_owned(),
                };
                let doing = at_work.doing(work.conversation).act();
                let link = work.link.as_deref().unwrap_or_default();
                let path = link.rsplit_once("ducktape-industries/");
                let path = path.map_or(link, |(_, path)| path);
                div().child(format!("{}: {on} | {doing} | {path}", busy.agent))
            })
        });
        let nobody = (at_work.is_read() & at_work.busy().is_none()).then_some("unsaid");
        div().children(lines).children(nobody)
    }
}

#[derive(Clone, Default)]
struct Net {
    works: Rc<RefCell<Vec<Work>>>,
    now: Rc<RefCell<Vec<Now>>>,
    refuses_who_answers: Rc<Cell<bool>>,
}

fn a_node(net: &Net) -> TestAppContext {
    let cx = TestAppContext::new();
    newest_view::testing::serve(&cx, &newest_view::testing::Kept::default());
    cx.host().fills(agents_trait::NAME, Some(AGENTS));
    let told = net.clone();
    cx.host().handle::<Query<Asked>>(move |asked| {
        Ok(match asked {
            agents_trait::Query::At {
                which: Which::AtWork,
                ..
            } => agents_trait::Reply::At(PageRows {
                items: told.works.borrow().iter().map(Open::of).collect(),
                next: None,
            }),
            agents_trait::Query::Now { of } => {
                let known = told.now.borrow();
                let now = of.iter().map(|asked| {
                    let known = known.iter();
                    let mut known = known.filter(|now| now.conversation == asked.conversation);
                    let asks = Now::of(asked.conversation, ActivityState::Preparing);
                    Open::of(known.next().unwrap_or(&asks))
                });
                agents_trait::Reply::Now(now.collect())
            }
            other => panic!("who works asked the agents {other:?}"),
        })
    });
    let refuses = net.refuses_who_answers.clone();
    cx.host()
        .handle::<Query<harness_provider_trait::Asked>>(move |asked| match asked {
            harness_provider_trait::Query::Of { .. } if refuses.get() => {
                let unread = "it does not know who answers";
                Err(view::host::Error::new("unsupported", unread))
            }
            harness_provider_trait::Query::Of { provider, .. } => {
                let known = Open::of(&answered_by(&provider));
                Ok(harness_provider_trait::Reply::Provider(Some(known)))
            }
            other => panic!("who works asked model {other:?}"),
        });
    cx.host()
        .handle::<Query<messaging_trait::Asked>>(|asked| Ok(said(asked)));
    cx.host()
        .handle::<Query<resource_trait::Asked>>(|asked| Ok(is_called(asked)));
    cx.host()
        .handle::<Query<Talks>>(|asked| Ok(in_words(asked)));
    cx
}

/// A provider, of which one alone has no account that answers.
fn answered_by(provider: &str) -> Provider {
    let is_at_a_stand = provider == "anthropic";
    let standstill = is_at_a_stand.then(|| Standstill {
        adds_at: vec![provider.to_owned()],
        limited: None,
        out: Vec::new(),
    });
    Provider {
        word: provider.to_owned(),
        remembers: None,
        name: Later(None),
        naming: Later(None),
        adapter: Later(None),
        plans: Later::default(),
        reads: Later(None),
        accounts: Later(None),
        standstill: Later(standstill),
        hides_steps: Later(None),
        takes: Later(None),
        closing_ends: Later(None),
        switches_hiding: Later(None),
    }
}

/// What the place an address names is called; two people's own room says no name.
fn is_called(asked: resource_trait::Query) -> resource_trait::Reply {
    let resource_trait::Query::Describe {
        what: What::Object { kind, id, .. },
    } = asked
    else {
        panic!("who works asked a place's program {asked:?}");
    };
    let title = match id.as_str() {
        "12" => Some("Ship the film"),
        "ops" => Some("Agent ops"),
        "sealed" => Some("Between two"),
        _ => None,
    };
    resource_trait::Reply::Described(Some(Described {
        at: Address::of(Resource::new("", &kind, &id)),
        seq: None,
        label: title.map(|title| Label {
            title: title.into(),
            path: vec![id],
        }),
    }))
}

/// The message a piece of work began at, by whoever wrote it.
fn said(asked: messaging_trait::Query) -> messaging_trait::Reply {
    let messaging_trait::Query::Messages {
        around: Some(seq), ..
    } = asked
    else {
        panic!("who works asked what was said {asked:?}");
    };
    let by = match seq {
        36 => CHIIKAWA,
        _ => GRACE,
    };
    messaging_trait::Reply::Messages(PageResponse {
        height: 1,
        items: vec![Message {
            seq,
            ..Message::by(Principal::Account(by))
        }],
        next: None,
    })
}

fn in_words(asked: OfAMessage) -> InWords {
    let OfAMessage::LinkPreview { path, .. } = asked;
    let said = match path.last().map(String::as_str) {
        _ if path.contains(&"sealed".to_owned()) => None,
        Some("36") => Some("The roll begins at noon."),
        Some("40") => Some("12:13Z is fine\n• for my halos"),
        Some("50") => Some("Nightly report"),
        _ => None,
    };
    InWords::LinkPreview(said.map(|said| Preview {
        title: String::new(),
        caption: String::new(),
        body: PreviewBody::Words(said.into()),
    }))
}

fn at_a_task(id: &str) -> Stood {
    Stood {
        at: Address::of(Resource::new("ducktape-industries/task", "task", id)),
        is_a_room: false,
    }
}

fn in_a_room(room: &str, thread: Option<u64>) -> Stood {
    Stood {
        at: Address::in_thread(a_room(room), thread),
        is_a_room: true,
    }
}

fn work_on(conversation: u64, agent: u64, held_for: Option<Stood>, topic: Option<&str>) -> Work {
    Work {
        held_for,
        topic: topic.map(str::to_owned),
        ..Work::of(agent, conversation)
    }
}

fn asked_in(room: &str, by: u64, seq: u64, thread: Option<u64>) -> Option<AskedIn> {
    Some(AskedIn {
        by: Principal::Account(by),
        place: in_a_room(room, thread),
        seq,
    })
}

fn runs(conversation: u64, latest: &str) -> Now {
    Now {
        turn: Some(turn(3, latest, Some(ToolKind::Runs))),
        ..Now::of(conversation, ActivityState::Tools)
    }
}

fn asks_in_vain(conversation: u64, provider: &str) -> Now {
    Now {
        unanswered: Some(provider.into()),
        ..Now::of(conversation, ActivityState::Preparing)
    }
}

#[test]
fn work_on_a_thing_is_called_as_that_thing_and_any_other_by_its_topic_or_its_room() {
    let net = Net::default();
    *net.works.borrow_mut() = vec![
        work_on(9, TECH, Some(at_a_task("12")), Some("frames are in")),
        work_on(
            8,
            TECH,
            Some(at_a_task("13")),
            Some("a task it may not name"),
        ),
        work_on(7, TECH, None, None),
        work_on(6, GRACE, Some(in_a_room("ops", None)), Some(" ")),
    ];
    *net.now.borrow_mut() = vec![runs(9, "running a build")];
    let mut cx = a_node(&net);
    cx.open::<Reader>();
    cx.run_until_parked();
    assert_eq!(
        cx.texts(),
        [
            "66: Agent ops | thinking | chat/ops",
            "21: untitled | thinking | harness/21/~7",
            "21: (a task it may not name) | thinking | harness/21/~8",
            "21: Ship the film | running a build | task/12",
        ]
    );
}

#[test]
fn work_that_no_thing_names_is_called_by_the_words_that_gave_it() {
    let net = Net::default();
    let in_a_thread = |root| in_a_room("ops", Some(root));
    let given = |conversation, place, asked| Work {
        asked,
        ..work_on(conversation, GRACE, place, Some("a note to itself"))
    };
    *net.works.borrow_mut() = vec![
        given(6, None, asked_in("sealed", CHIIKAWA, 40, None)),
        given(5, Some(in_a_thread(50)), None),
        given(
            4,
            Some(in_a_thread(50)),
            asked_in("ops", CHIIKAWA, 40, Some(50)),
        ),
        given(3, None, asked_in("ops", CHIIKAWA, 40, None)),
        given(2, None, asked_in("ops", TECH, 41, Some(36))),
        given(
            1,
            Some(in_a_thread(36)),
            asked_in("ops", TECH, 41, Some(36)),
        ),
    ];
    let mut cx = a_node(&net);
    cx.open::<Reader>();
    cx.run_until_parked();
    let said = |words: &str, seq: u64| {
        format!("66: {words} in Agent ops | thinking | chat/room/ops/{seq}")
    };
    let the_roll = said("“The roll begins at noon.” of Some(39)", 36);
    let halos = said("“12:13Z is fine · for my halos” of Some(39)", 40);
    assert_eq!(
        cx.texts(),
        [
            the_roll.clone(),
            the_roll,
            halos.clone(),
            halos,
            said("“Nightly report” of None", 50),
            "66: (a note to itself) | thinking | harness/66/~6".to_owned(),
        ]
    );
}

#[test]
fn work_asked_for_on_a_thing_is_called_as_that_thing_and_never_by_what_was_said_there() {
    let net = Net::default();
    let asked_on = |task: &str| {
        let place = at_a_task(task);
        let asked = asked_in("ops", CHIIKAWA, 40, None).map(|asked| AskedIn { place, ..asked });
        Work {
            asked,
            ..work_on(6, GRACE, None, Some("a note to itself"))
        }
    };
    *net.works.borrow_mut() = vec![
        Work {
            conversation: 3,
            ..asked_on("13")
        },
        Work {
            conversation: 2,
            held_for: Some(in_a_room("ops", None)),
            ..asked_on("12")
        },
        Work {
            conversation: 1,
            ..asked_on("12")
        },
    ];
    let mut cx = a_node(&net);
    cx.open::<Reader>();
    cx.run_until_parked();
    assert_eq!(
        cx.texts(),
        [
            "66: Ship the film | thinking | task/12",
            "66: Ship the film | thinking | task/12",
            "66: (a note to itself) | thinking | harness/66/~3",
        ]
    );
}

#[test]
fn work_that_joins_stands_last_whatever_its_number_and_nothing_changes_places() {
    let net = Net::default();
    let on_nothing = |conversation, agent| work_on(conversation, agent, None, None);
    *net.works.borrow_mut() = vec![on_nothing(9, TECH), on_nothing(5, TECH)];
    let mut cx = a_node(&net);
    let reader = cx.open::<Reader>();
    cx.run_until_parked();
    *net.works.borrow_mut() = vec![
        on_nothing(9, TECH),
        on_nothing(5, TECH),
        on_nothing(3, TECH),
        on_nothing(1, GRACE),
    ];
    cx.host().stand::<Asked>().moved();
    cx.run_until_parked();
    let at_work = reader.read(|reader| reader.at_work.clone().expect("attached"));
    let order = at_work.read(|work| work.order());
    assert_eq!(order, [(TECH, vec![5, 9, 3]), (GRACE, vec![1])]);
}

#[test]
fn a_turn_that_goes_on_moves_only_what_is_done_and_work_that_ends_goes() {
    let net = Net::default();
    *net.works.borrow_mut() = vec![work_on(9, TECH, Some(at_a_task("12")), None)];
    *net.now.borrow_mut() = vec![runs(9, "running a build")];
    let mut cx = a_node(&net);
    cx.open::<Reader>();
    cx.run_until_parked();
    let drawn = cx.renders();
    cx.host().stand::<Asked>().moved();
    cx.run_until_parked();
    assert_eq!(
        cx.renders(),
        drawn,
        "a block that says the same draws nothing"
    );
    *net.now.borrow_mut() = vec![runs(9, "reading a file")];
    cx.host().stand::<Asked>().moved();
    cx.run_until_parked();
    assert_eq!(cx.texts(), ["21: Ship the film | reading a file | task/12"]);
    net.works.borrow_mut().clear();
    cx.host().stand::<Asked>().moved();
    cx.run_until_parked();
    assert!(cx.texts().is_empty(), "{:?}", cx.texts());
}

#[test]
fn a_network_that_does_not_say_who_works_has_nobody_to_show() {
    let mut cx = a_node(&Net::default());
    cx.host()
        .refuse::<Query<Asked>>("unknown_query", "no such query");
    cx.open::<Reader>();
    cx.run_until_parked();
    assert_eq!(cx.texts(), ["unsaid"]);
}

#[test]
fn work_whose_provider_no_account_answers_says_what_it_waits_for_until_one_does() {
    let net = Net::default();
    let on_nothing = |conversation| work_on(conversation, TECH, None, None);
    *net.works.borrow_mut() = vec![on_nothing(9), on_nothing(8), on_nothing(7)];
    *net.now.borrow_mut() = vec![asks_in_vain(9, "anthropic"), asks_in_vain(8, "openai")];
    let mut cx = a_node(&net);
    cx.open::<Reader>();
    cx.run_until_parked();
    let says = |ninth: &str| {
        [("thinking", 7), ("thinking", 8), (ninth, 9)]
            .map(|(doing, at)| format!("21: untitled | {doing} | harness/21/~{at}"))
    };
    assert_eq!(cx.texts(), says("waiting for an AI account"));
    net.now.borrow_mut().clear();
    cx.host().stand::<Asked>().moved();
    cx.run_until_parked();
    assert_eq!(cx.texts(), says("thinking"));
}

#[test]
fn why_no_account_answers_left_unsaid_leaves_the_words_that_stood() {
    let net = Net::default();
    net.refuses_who_answers.set(true);
    *net.works.borrow_mut() = vec![work_on(9, TECH, Some(at_a_task("12")), None)];
    *net.now.borrow_mut() = vec![Now {
        unanswered: Some("anthropic".into()),
        ..runs(9, "running a build")
    }];
    let mut cx = a_node(&net);
    cx.open::<Reader>();
    cx.run_until_parked();
    assert_eq!(
        cx.texts(),
        ["21: Ship the film | running a build | task/12"]
    );
}
