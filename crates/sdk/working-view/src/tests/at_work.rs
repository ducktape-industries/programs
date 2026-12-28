//! Who works now, drawn by a view over a fake node: what each piece of work is called and opens, what
//! it does, and what stays as turns go on.
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use abi::open::Open;
use conversations_contract::{Address, MsgRow, PageResponse, Principal, Resource};
use harness_contract::{AskedIn, Contract, PageRows, ProviderWait, WorkNow};
use program::preview::{Preview, PreviewBody};
use serde::{Deserialize, Serialize};
use view::methods::{Capability, Query};
use view::testing::TestAppContext;

use super::*;
use crate::On;

const CHAIN: &str = "testnet#0a1b2c3d";
const TECH: u64 = 21;
const GRACE: u64 = 66;
const CHIIKAWA: u64 = 39;

#[derive(Default, Serialize, Deserialize)]
struct Reader {
    #[serde(skip)]
    at_work: Option<Entity<AtWork>>,
}

impl View for Reader {
    const NAME: &'static str = "Reader";
    const CAPABILITIES: &'static [Capability] =
        &[Capability::Program, Capability::Blob, Capability::Store];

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
    works: Rc<RefCell<Vec<WorkNow>>>,
    turns: Rc<RefCell<Vec<TurnNow>>>,
    waits: Rc<RefCell<Vec<ProviderWait>>>,
    is_older: Rc<Cell<bool>>,
}

fn a_node(net: &Net) -> TestAppContext {
    let cx = TestAppContext::new();
    newest_view::testing::serve(&cx, &newest_view::testing::Kept::default());
    let told = net.clone();
    cx.host().handle::<Query<Contract>>(move |asked| {
        Ok(match asked {
            harness_contract::Query::AtWork { .. } => harness_contract::Reply::AtWork(PageRows {
                items: told.works.borrow().iter().map(Open::of).collect(),
                next: None,
            }),
            harness_contract::Query::TurnsNow { conversations } => {
                let turns = told.turns.borrow();
                let asked = turns.iter();
                let asked = asked.filter(|turn| conversations.contains(&turn.conversation));
                harness_contract::Reply::TurnsNow(asked.map(Open::of).collect())
            }
            harness_contract::Query::WaitsOnProvider { .. } if told.is_older.get() => {
                let unread = "this harness has no such query";
                return Err(view::host::Error::new("unsupported", unread));
            }
            harness_contract::Query::WaitsOnProvider { conversations } => {
                let waits = told.waits.borrow();
                let asked = waits.iter();
                let asked = asked.filter(|wait| conversations.contains(&wait.conversation));
                harness_contract::Reply::WaitsOnProvider(asked.map(Open::of).collect())
            }
            other => panic!("who works asked harness {other:?}"),
        })
    });
    cx.host()
        .handle::<Query<model_contract::Contract>>(|asked| match asked {
            model_contract::Query::Standstill { provider } => {
                let is_out = provider == "anthropic";
                let still = is_out.then(|| Open::of(&nobody_answers(&provider)));
                Ok(model_contract::Reply::Standstill(still))
            }
            other => panic!("who works asked model {other:?}"),
        });
    cx.host()
        .handle::<Query<conversations_contract::Contract>>(|asked| Ok(the_rooms(asked)));
    cx
}

fn nobody_answers(provider: &str) -> model_contract::Standstill {
    model_contract::Standstill {
        provider: provider.to_owned(),
        provider_name: "Anthropic".into(),
        limited: None,
        out: Vec::new(),
    }
}

fn the_rooms(asked: conversations_contract::Query) -> conversations_contract::Reply {
    use conversations_contract::{Label, Query, Reply};
    let label = |of: Resource| {
        let title = match of.id.as_str() {
            "12" => "Ship the film",
            "ops" => "Agent ops",
            "sealed" => "Between two",
            _ => return None,
        };
        Some(Label {
            title: title.into(),
            path: vec![of.id],
        })
    };
    match asked {
        Query::PlaceLabel { at } => Reply::Label(label(at.resource)),
        Query::Label { resource } => Reply::Label(label(resource)),
        Query::Thread { root_seq, .. } => {
            let by = match root_seq {
                36 => CHIIKAWA,
                _ => GRACE,
            };
            Reply::Thread {
                root: Some(MsgRow::by(Principal::Account(by))),
                replies: PageResponse {
                    height: 1,
                    items: Vec::new(),
                    next: None,
                },
            }
        }
        Query::LinkPreview { path, .. } => {
            let said = match path.last().map(String::as_str) {
                _ if path.contains(&"sealed".to_owned()) => None,
                Some("36") => Some("The roll begins at noon."),
                Some("40") => Some("12:13Z is fine\n• for my halos"),
                Some("50") => Some("Nightly report"),
                _ => None,
            };
            Reply::LinkPreview(said.map(|said| Preview {
                title: String::new(),
                caption: String::new(),
                body: PreviewBody::Words(said.into()),
            }))
        }
        other => panic!("who works asked conversations {other:?}"),
    }
}

fn at_a_task(id: &str) -> Place {
    Place::Resource {
        resource: conversations_contract::Resource::new("ducktape-industries/task", "task", id),
        root: None,
    }
}

fn work_on(conversation: u64, agent: u64, place: Option<Place>, topic: Option<&str>) -> WorkNow {
    WorkNow {
        conversation,
        agent,
        place,
        topic: topic.map(str::to_owned),
        asked: None,
    }
}

fn asked_in(room: &str, by: u64, seq: u64, thread: Option<u64>) -> Option<AskedIn> {
    Some(AskedIn {
        by: Principal::Account(by),
        at: Address::of(Resource::new("ducktape-industries/chat", "room", room)),
        seq,
        thread,
    })
}

fn runs(conversation: u64, latest: &str) -> TurnNow {
    TurnNow {
        conversation,
        ..turn(3, latest, Some(ToolKind::Runs))
    }
}

#[test]
fn work_on_a_thing_is_called_as_that_thing_and_any_other_by_its_topic_or_its_room() {
    let net = Net::default();
    let in_a_room = Place::Channel {
        channel: "ops".into(),
    };
    *net.works.borrow_mut() = vec![
        work_on(9, TECH, Some(at_a_task("12")), Some("frames are in")),
        work_on(
            8,
            TECH,
            Some(at_a_task("13")),
            Some("a task it may not name"),
        ),
        work_on(7, TECH, None, None),
        work_on(6, GRACE, Some(in_a_room), Some(" ")),
    ];
    *net.turns.borrow_mut() = vec![runs(9, "running a build")];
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
    let in_a_thread = |root| Place::Thread {
        channel: "ops".into(),
        root,
    };
    let given = |conversation, place, asked| WorkNow {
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
        let at = at_a_task(task).address();
        let asked = asked_in("ops", CHIIKAWA, 40, None).map(|asked| AskedIn { at, ..asked });
        WorkNow {
            asked,
            ..work_on(6, GRACE, None, Some("a note to itself"))
        }
    };
    let in_a_room = Place::Channel {
        channel: "ops".into(),
    };
    *net.works.borrow_mut() = vec![
        WorkNow {
            conversation: 3,
            ..asked_on("13")
        },
        WorkNow {
            conversation: 2,
            place: Some(in_a_room),
            ..asked_on("12")
        },
        WorkNow {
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
    cx.host().stand::<Contract>().moved();
    cx.run_until_parked();
    let at_work = reader.read(|reader| reader.at_work.clone().expect("attached"));
    let order = at_work.read(|work| work.order());
    assert_eq!(order, [(TECH, vec![5, 9, 3]), (GRACE, vec![1])]);
}

#[test]
fn a_turn_that_goes_on_moves_only_what_is_done_and_work_that_ends_goes() {
    let net = Net::default();
    *net.works.borrow_mut() = vec![work_on(9, TECH, Some(at_a_task("12")), None)];
    *net.turns.borrow_mut() = vec![runs(9, "running a build")];
    let mut cx = a_node(&net);
    cx.open::<Reader>();
    cx.run_until_parked();
    let drawn = cx.renders();
    cx.host().stand::<Contract>().moved();
    cx.run_until_parked();
    assert_eq!(
        cx.renders(),
        drawn,
        "a block that says the same draws nothing"
    );
    *net.turns.borrow_mut() = vec![runs(9, "reading a file")];
    cx.host().stand::<Contract>().moved();
    cx.run_until_parked();
    assert_eq!(cx.texts(), ["21: Ship the film | reading a file | task/12"]);
    net.works.borrow_mut().clear();
    cx.host().stand::<Contract>().moved();
    cx.run_until_parked();
    assert!(cx.texts().is_empty(), "{:?}", cx.texts());
}

#[test]
fn a_network_whose_harness_does_not_say_who_works_has_nobody_to_show() {
    let mut cx = a_node(&Net::default());
    cx.host()
        .refuse::<Query<Contract>>("unknown_query", "no such query");
    cx.open::<Reader>();
    cx.run_until_parked();
    assert_eq!(cx.texts(), ["unsaid"]);
}

#[test]
fn work_whose_provider_no_account_answers_says_what_it_waits_for_until_one_does() {
    let net = Net::default();
    let on_nothing = |conversation| work_on(conversation, TECH, None, None);
    let waits_on = |conversation, provider: &str| ProviderWait {
        conversation,
        provider: provider.into(),
    };
    *net.works.borrow_mut() = vec![on_nothing(9), on_nothing(8), on_nothing(7)];
    *net.waits.borrow_mut() = vec![waits_on(9, "anthropic"), waits_on(8, "openai")];
    let mut cx = a_node(&net);
    cx.open::<Reader>();
    cx.run_until_parked();
    let says = |ninth: &str| {
        [("thinking", 7), ("thinking", 8), (ninth, 9)]
            .map(|(doing, at)| format!("21: untitled | {doing} | harness/21/~{at}"))
    };
    assert_eq!(cx.texts(), says("waiting for an AI account"));
    net.waits.borrow_mut().clear();
    cx.host().stand::<Contract>().moved();
    cx.run_until_parked();
    assert_eq!(cx.texts(), says("thinking"));
}

#[test]
fn a_harness_that_does_not_say_who_waits_for_an_account_leaves_the_words_it_had() {
    let net = Net::default();
    net.is_older.set(true);
    *net.works.borrow_mut() = vec![work_on(9, TECH, Some(at_a_task("12")), None)];
    *net.turns.borrow_mut() = vec![runs(9, "running a build")];
    let mut cx = a_node(&net);
    cx.open::<Reader>();
    cx.run_until_parked();
    assert_eq!(
        cx.texts(),
        ["21: Ship the film | running a build | task/12"]
    );
}
