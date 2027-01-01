//! Adding an app over a fake host: the needs added with it, what it does on a node, who adds it by
//! themselves and what is one vote, and taking it back before it starts.
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use ::program::requires;
use ::program::schema::{CALLS_SECTION, Calls};
use abi::open::Open;
use halo_role::{self as halo, Capability, Contract as Halo, Grants};
use node_wire::{CatalogPage, Offered, tells};
use programs_role::{
    self as programs, Change, Contract as Programs, Course, Holder, NOTICE, Op, PageRows, Step,
    UnderName,
};
use schedule_view::{PAGE, adds as change};
use updating::Update;
use validators_role::protocol::Activation;
use validators_role::{self as valset, Contract as Valset, Motion, VoteStands, WhichVotes};
use view::methods::{
    BlobBody, BlobSection, HostMethods, HostSession, Hosted, LinkPlace, NewBlob, NodeStatus,
    OpBulk, OpPut, PUTS_OFFERED, PutBlobs, Putting, Sectioned, Session, Submit, refusal,
};
use view::prelude::Query as Asked;
use view::prelude::*;
use view::testing::TestAppContext;

use super::computers::{self, Computers, READER, RUNNING};
use super::{
    VALSET, approvals_answers, asked, due, has_none, press, programs_describe, reads, request,
    says, started, steps, what_it_does,
};
use crate::Software;
use crate::adding::{to_add, with_needs};
use crate::pack::{Landing, Pack, Runs};

const KEY: &str = "ab";
const HEIGHT: u64 = 10;
const TEN_BLOCKS_IN_AT_3_40_PM: u64 = 56_400_000;
const HERE: [u8; 32] = [0xa1; 32];
const RANK: &str = "ducktape-industries/rank";
const TOUR: &str = "ducktape-industries/tour";
const CODE: [u8; 32] = [7; 32];

fn code() -> String {
    schedule_view::code_id(&abi::BlobId::Sha256(CODE))
}

/// What the code of every app holds: `states`, and that it calls nothing.
fn section(name: &str, states: Option<&requires::Stated>) -> Option<Vec<u8>> {
    match name {
        requires::SECTION => states.map(requires::write),
        CALLS_SECTION => Some(borsh::to_vec(&Calls::default()).unwrap()),
        _ => None,
    }
}

fn offered(id: &str, needs: &[&str], roles: &[&str], view: bool) -> Offered {
    Offered {
        id: id.to_owned(),
        title: id.rsplit('/').next().unwrap_or(id).to_owned(),
        summary: format!("{id} summary"),
        roles: roles.iter().map(|role| (*role).to_owned()).collect(),
        view,
        needs: needs.iter().map(|need| (*need).to_owned()).collect(),
        code: abi::BlobId::Sha256(CODE),
        code_len: 9,
        params: vec![1, 2],
        founded: false,
        required: false,
        needed_by: Vec::new(),
    }
}

fn catalog() -> Vec<Offered> {
    vec![
        offered("chat", &[], &[], false),
        offered("sessions", &[], &["sessions"], false),
        offered(TOUR, &["sessions"], &[], false),
        offered("events", &[], &[], true),
        offered(RANK, &[], &[], false),
    ]
}

fn offers(offered: Vec<Offered>, running: &[&str]) -> Pack {
    let runs = running.iter().map(|id| {
        let runs = Runs::default();
        ((*id).to_owned(), runs)
    });
    Pack {
        offered: offered.into_iter().map(Into::into).collect(),
        runs: runs.collect(),
        ..Pack::default()
    }
}

#[test]
fn an_app_is_added_with_the_needs_it_finds_missing_in_catalog_order() {
    let catalog = || {
        vec![
            offered("sessions", &[], &["sessions"], false),
            offered(TOUR, &["sessions"], &[], false),
            offered("letters", &["stamps"], &[], false),
            offered("stamps", &["letters"], &[], false),
        ]
    };
    let ids = |added: Vec<&schedule_view::Offered>| -> Vec<String> {
        added.iter().map(|app| app.id.clone()).collect()
    };
    let mut pack = offers(catalog(), &[]);
    assert_eq!(ids(with_needs(&pack, TOUR)), ["sessions", TOUR]);
    assert_eq!(ids(to_add(&pack, TOUR)), ["sessions", TOUR]);
    let stamps = with_needs(&pack, "stamps");
    assert_eq!(ids(stamps), ["letters", "stamps"]);
    assert!(with_needs(&pack, "board").is_empty());
    pack.landing.push(Landing {
        app: "sessions".into(),
        code: String::new(),
        at: 11,
        by: None,
        after: Vec::new(),
    });
    assert_eq!(ids(with_needs(&pack, TOUR)), ["sessions", TOUR]);
    assert_eq!(ids(to_add(&pack, TOUR)), [TOUR]);
    let pack = offers(catalog(), &["sessions"]);
    assert_eq!(ids(with_needs(&pack, TOUR)), [TOUR]);
    let mut pack = offers(catalog(), &["their/rooms"]);
    pack.roles = vec![("sessions".into(), "their/rooms".into())];
    assert_eq!(ids(with_needs(&pack, TOUR)), [TOUR]);
}

/// What the network holds of the page's presses: changes to come, and votes nobody answered yet.
#[derive(Default)]
struct Chain {
    waiting: Vec<Course>,
    asked: Vec<VoteStands>,
}

type Held = Rc<RefCell<Chain>>;

impl Chain {
    fn takes(&mut self, sent: Op) {
        match sent {
            Op::Schedule { blocks, changes } => {
                let to_come = |step| due(HEIGHT + blocks, step, Some(READER));
                self.waiting.extend(changes.into_iter().map(to_come));
            }
            Op::Cancel { height, program } => self.waiting.retain(|waits| {
                (waits.height, waits.change.program()) != (height, program.as_str())
            }),
            other => panic!("unexpected op: {other:?}"),
        }
    }
}

struct Network {
    /// Whether the reader votes for a validator.
    votes: bool,
    /// Who holds the namespace of every name that has one.
    namespace: Option<Holder>,
    touch: bool,
    runs: &'static [&'static str],
    waiting: Vec<Course>,
    hosting: Hosting,
    /// What the code of every app states it needs, where it states anything.
    states: Option<requires::Stated>,
    offers: fn() -> Vec<Offered>,
}

impl Default for Network {
    fn default() -> Self {
        Self {
            votes: false,
            namespace: Some(Holder::Account(READER)),
            touch: false,
            runs: &["chat"],
            waiting: Vec::new(),
            hosting: Hosting::default(),
            states: None,
            offers: catalog,
        }
    }
}

fn programs_answer(
    cx: &TestAppContext,
    namespace: Option<Holder>,
    running: &'static [&'static str],
    chain: Held,
) {
    cx.host().fills(abi::role::VALIDATORS, Some(VALSET));
    let held = chain.clone();
    cx.host().handle::<Asked<Programs>>(move |query| {
        use programs::{Query, Reply, Which};
        let named = |name: String| {
            let holder = (name == "sessions").then_some(Holder::Vote);
            Open::of(&UnderName {
                holder,
                makes_names: namespace.clone(),
                ..UnderName::unheld(name)
            })
        };
        Ok(match query {
            Query::Roster => {
                let runs = running.iter().map(|program| programs::Entry {
                    program: (*program).into(),
                    code: abi::BlobId::Sha256(CODE),
                    params: Vec::new(),
                });
                Reply::Roster {
                    height: HEIGHT,
                    programs: runs.collect(),
                    views: Vec::new(),
                }
            }
            Query::Renames(_) => Reply::Renames(Vec::new()),
            Query::Changes { of, .. } => {
                let waiting = match of {
                    Which::Waiting => held.borrow().waiting.clone(),
                    Which::Landed | Which::Unlanded => Vec::new(),
                };
                Reply::Changes {
                    as_one: false,
                    page: PageRows {
                        items: waiting.iter().map(Open::of).collect(),
                        next: None,
                    },
                }
            }
            Query::Names { names, .. } => Reply::Names(names.into_iter().map(named).collect()),
            other => panic!("unexpected query: {other:?}"),
        })
    });
    cx.host().handle::<Submit<Programs>>(move |sent| {
        chain.borrow_mut().takes(sent);
        Ok(view::testing::applied(Vec::new()))
    });
}

fn its_rules_began_just_now() -> [Activation; 2] {
    let begins = |version, from| Activation { version, from };
    [begins(abi::began::FIRST, 0), begins(RUNNING, HEIGHT)]
}

fn valset_answers(cx: &TestAppContext, votes: bool, chain: Held) {
    let held = chain.clone();
    approvals_answers(cx, move || held.borrow().asked.clone());
    let held = chain.clone();
    let computers = Computers {
        reader_votes: votes,
        ..Computers::default()
    };
    cx.host().handle::<Asked<Valset>>(move |query| {
        use valset::{Query, Reply};
        if let Some(reply) = computers.answers(&query) {
            return Ok(reply);
        }
        Ok(match query {
            Query::Settings { at_height } => {
                let at = at_height.expect("a block the page names");
                let settings = computers.settings(&its_rules_began_just_now(), at);
                Reply::Settings(Open::of(&settings))
            }
            Query::Votes { of, .. } => {
                let votes = match of {
                    WhichVotes::Open => held.borrow().asked.clone(),
                    WhichVotes::Passed | WhichVotes::These(_) => Vec::new(),
                };
                Reply::Votes {
                    needed: 1,
                    page: programs::PageResponse {
                        height: HEIGHT,
                        items: votes.iter().map(Open::of).collect(),
                        next: None,
                    },
                }
            }
            other => panic!("unexpected query: {other:?}"),
        })
    });
    cx.host().handle::<Submit<Valset>>(move |sent| {
        if let valset::Op::Propose { motion, note, .. } = sent {
            let asked = request(&motion, note, vec![READER]);
            chain.borrow_mut().asked.push(asked);
        }
        Ok(view::testing::applied(Vec::new()))
    });
}

fn catalog_answers(cx: &TestAppContext, offers: fn() -> Vec<Offered>) {
    cx.host().handle::<Tells<tells::Catalog>>(move |ask| {
        let all = offers();
        let is_last = |app: &Offered| Some(&app.id) == ask.after.as_ref();
        let from = all.iter().position(is_last).map_or(0, |at| at + 1);
        let end = (from + 2).min(all.len());
        Ok(CatalogPage {
            offered: all[from..end].to_vec(),
            next: (end < all.len()).then(|| all[end - 1].id.clone()),
        })
    });
    cx.host()
        .refuse::<Tells<tells::Pack>>(refusal::UNKNOWN_REQUEST, "no such method");
    cx.host()
        .ends::<OpPut>(|put| Ok(Putting::Held(vec![CODE; put.blobs.len()])));
}

fn passed_vote() -> Located {
    let receipt = Receipt {
        program: VALSET.into(),
        outcome: Outcome::Applied {
            output: abi::encode(&valset::Voted::Enacted),
        },
        events: vec![],
        nested: vec![],
    };
    Located {
        tx: Tx {
            target: VALSET.into(),
            receipt: Some(receipt),
            ..Tx::default()
        },
        ..Located::default()
    }
}

fn on_chain(network: Network) -> (TestAppContext, Held) {
    let mut cx = TestAppContext::new();
    programs_describe(&cx);
    let session = cx.host().stream::<HostSession>();
    let chain = Rc::new(RefCell::new(Chain {
        waiting: network.waiting,
        ..Chain::default()
    }));
    catalog_answers(&cx, network.offers);
    computers::identity_answers(&cx, None);
    computers::offers(&cx, &Computers::default());
    programs_answer(&cx, network.namespace, network.runs, chain.clone());
    valset_answers(&cx, network.votes, chain.clone());
    hosting(&cx, network.hosting);
    let states = network.states;
    cx.host().handle::<BlobSection>(move |asked| {
        let section = section(&asked.name, states.as_ref());
        Ok(Some(Sectioned { section }))
    });
    let status = NodeStatus {
        height: HEIGHT,
        block_time_ms: 1000,
        ..NodeStatus::default()
    };
    cx.host().at_tip(status, TEN_BLOCKS_IN_AT_3_40_PM);
    cx.host()
        .handle::<Submit<Halo>>(|_| Ok(view::testing::applied(Vec::new())));
    cx.host().handle::<ChainTx>(|_| Ok(Some(passed_vote())));
    cx.open::<Software>();
    session.send(seated(Some(READER)));
    cx.simulate_touch(network.touch);
    cx.run_until_parked();
    (cx, chain)
}

fn opened(network: Network) -> TestAppContext {
    on_chain(network).0
}

/// Enough validators approve everything they were asked for.
fn agreed(cx: &mut TestAppContext, chain: &Held) {
    let mut held = chain.borrow_mut();
    for asked in std::mem::take(&mut held.asked) {
        let steps = steps(&what_it_does(&asked)).into_iter();
        held.waiting
            .extend(steps.map(|step| due(HEIGHT + NOTICE, step, None)));
    }
    drop(held);
    cx.host().landed();
    cx.run_until_parked();
}

#[derive(Clone, Default)]
struct Hosting {
    chat: Option<Vec<Capability>>,
    rank: Option<Vec<Capability>>,
    /// What the reader placed chat on their computer with.
    placed: Option<Vec<Capability>>,
}

impl Hosting {
    fn permitted(&self, program: &str, is_there: bool) -> Option<halo::Permitted> {
        let grants = match program {
            "chat" => self.chat.clone()?,
            RANK => self.rank.clone()?,
            _ => return None,
        };
        let placed = self.placed.clone();
        let placed = placed.filter(|_| is_there && program == "chat");
        Some(halo::Permitted {
            grants: Grants {
                grants,
                targets: vec!["blobs".into()],
            },
            optional: Vec::new(),
            placed: placed.is_some(),
            does: placed.unwrap_or_default(),
            ..halo::Permitted::default()
        })
    }
}

fn hosting(cx: &TestAppContext, hosting: Hosting) {
    cx.host().handle::<Asked<Halo>>(move |query| {
        use halo::{Query, Reply, Which};
        let its_own = || computers::halo(HERE.to_vec(), computers::runs(None, 1).unwrap());
        Ok(match query {
            Query::Computers {
                which: Which::All, ..
            } => Computers::default().their_halos(),
            Query::Computers {
                which: Which::Of(READER),
                ..
            } => Reply::Computers {
                computers: vec![Open::of(&its_own())],
                next: None,
            },
            Query::Permits { programs, node } => {
                let each = programs.iter();
                let each = each.map(|program| hosting.permitted(program, node.is_some()));
                Reply::Permits(each.map(|row| row.as_ref().map(Open::of)).collect())
            }
            Query::Slots { program, .. } if hosting.placed.is_some() && program == "chat" => {
                computers::runs_on(HERE.to_vec(), "chat")
            }
            Query::Slots { .. } => Reply::Slots {
                slots: Vec::new(),
                next: None,
            },
            other => panic!("unexpected query: {other:?}"),
        })
    });
}

const CALLS_OUT: [Capability; 2] = [Capability::Http, Capability::Submit];

#[test]
fn an_app_that_does_something_on_a_node_leads_to_where_it_is_chosen_which_one_runs_it() {
    for (touch, placed) in [(false, None), (true, Some(vec![Capability::Http]))] {
        let runs_nowhere = placed.is_none();
        let mut cx = opened(Network {
            touch,
            hosting: Hosting {
                chat: Some(CALLS_OUT.to_vec()),
                placed,
                ..Hosting::default()
            },
            states: states_calling_out_and_the_screen(),
            ..Network::default()
        });
        press(&mut cx, "app-chat");
        let asks_there = [
            "On a computer",
            "Call out to the web",
            "Write to the workspace, signed as that computer",
        ];
        reads(&cx, &asks_there);
        assert_eq!(
            cx.has_text("Needs a computer"),
            runs_nowhere,
            "{:?}",
            cx.texts()
        );
        press(&mut cx, "apps-on-a-node");
        let gone_to = cx.host().visited(LinkPlace::Here);
        assert_eq!(gone_to, ["duck://duckpond-725bcad1/halo/run/chat"]);
    }
}

fn states_calling_out_and_the_screen() -> Option<requires::Stated> {
    Some(requires::Stated {
        halo: Some(requires::StatedHalo {
            grants: CALLS_OUT.to_vec(),
            targets: vec!["blobs".into()],
            optional: vec![Capability::Screen],
        }),
        ..requires::Stated::default()
    })
}

fn what_calling_out_needs() -> Grants {
    Grants {
        grants: CALLS_OUT.to_vec(),
        targets: vec!["blobs".into()],
    }
}

/// Lets `program` do `add` on computers, and see the screen where one has it.
fn permits(program: &str, add: Grants) -> halo::Op {
    halo::Op::Permit {
        program: program.to_owned(),
        add,
        optional: vec![Capability::Screen],
    }
}

fn adds(app: Offered) -> Change {
    change(&app.into(), &[]).unwrap()
}

fn step(app: Offered, after: &[&str]) -> Step {
    Step {
        change: adds(app),
        expected: None,
        after: after.iter().map(|need| (*need).to_owned()).collect(),
    }
}

fn rank() -> Offered {
    offered(RANK, &[], &[], false)
}

/// What whoever may make a name in Rank's namespace sends by themselves.
fn adds_rank_alone() -> Op {
    Op::Schedule {
        blocks: NOTICE,
        changes: vec![step(rank(), &[])],
    }
}

fn rank_with(power: Option<halo::Op>) -> Update {
    let powers = power.map(|power| (RANK.to_owned(), power));
    Update {
        programs: [(RANK.to_owned(), step(rank(), &[]))].into(),
        powers: powers.into_iter().collect(),
        ..Update::default()
    }
}

/// The one vote a press on Add starts for Rank, whose code calls out and sees the screen.
fn asked_to_add_rank(hosting: Hosting) -> (Motion, String) {
    let mut cx = opened(Network {
        hosting,
        states: states_calling_out_and_the_screen(),
        ..Network::default()
    });
    press(&mut cx, "app-ducktape-industries/rank");
    press(&mut cx, "apps-add");
    assert!(cx.host().requests::<Submit<Programs>>().is_empty());
    let mut started = started(&cx);
    assert_eq!(started.len(), 1, "one vote for all of it");
    started.remove(0)
}

const LETTERS: &str = "crosspond/letters";
const REACHES_RANK: &str = "Every linked workspace will reach rank by the crosspond/letters role, and so will each one linked later.";

fn rank_takes_letters_from_every_link() -> Network {
    Network {
        states: Some(requires::Stated {
            every_link: vec![requires::StatedEveryLink {
                role: LETTERS.into(),
                told: vec![1],
            }],
            ..requires::Stated::default()
        }),
        offers: || vec![offered(RANK, &[], &[LETTERS], false)],
        ..Network::default()
    }
}

fn its_note_says_who_reaches_rank(cx: &TestAppContext) {
    let notes = started(cx).into_iter().map(|(_, note)| note);
    let notes: Vec<String> = notes.collect();
    let says = format!("This adds rank to the workspace.\n{REACHES_RANK}");
    assert_eq!(notes, [says]);
}

#[test]
fn an_app_added_with_a_role_it_takes_from_every_linked_network_says_so_before_and_in_its_note() {
    let mut cx = opened(rank_takes_letters_from_every_link());
    press(&mut cx, "app-ducktape-industries/rank");
    reads(&cx, &[REACHES_RANK]);
    press(&mut cx, "apps-add");
    its_note_says_who_reaches_rank(&cx);
}

#[test]
fn what_only_the_press_could_read_of_an_added_app_is_shown_before_a_second_one_asks() {
    let network = rank_takes_letters_from_every_link();
    let states = network.states.clone();
    let mut cx = opened(network);
    let is_here = Rc::new(Cell::new(false));
    let arrives = is_here.clone();
    cx.host().ends::<OpPut>(move |put| {
        arrives.set(true);
        Ok(Putting::Held(vec![CODE; put.blobs.len()]))
    });
    cx.host().handle::<BlobSection>(move |asked| {
        let section = section(&asked.name, states.as_ref());
        Ok(is_here.get().then_some(Sectioned { section }))
    });
    press(&mut cx, "app-ducktape-industries/rank");
    assert!(!says(&cx, REACHES_RANK), "{:?}", cx.texts());
    press(&mut cx, "apps-add");
    assert!(started(&cx).is_empty(), "the code came by this press");
    let again = "Everything is ready. Press once more to go on.";
    reads(&cx, &[REACHES_RANK, again]);
    press(&mut cx, "apps-add");
    its_note_says_who_reaches_rank(&cx);
}

#[test]
fn an_app_whose_code_is_not_read_once_it_is_put_asks_for_no_vote() {
    let mut cx = opened(rank_takes_letters_from_every_link());
    cx.host().handle::<BlobSection>(|_| Ok(None));
    press(&mut cx, "app-ducktape-industries/rank");
    press(&mut cx, "apps-add");
    assert!(started(&cx).is_empty());
    reads(&cx, &["rank: Its code could not be checked."]);
}

fn with_its_note(update: &Update) -> (Motion, String) {
    let note = update.note("This adds rank to the workspace.");
    (update.motion().unwrap(), note)
}

#[test]
fn an_app_that_runs_is_allowed_by_one_vote_what_its_code_states_and_the_network_lacks() {
    let lacks_all = (
        "Not allowed on a computer yet",
        "apps-allow",
        "chat runs already, and needs this to do its work.",
    );
    let lacks_what_it_works_without = (
        "On people's computers",
        "apps-by-itself",
        "chat runs already, and works without this.",
    );
    let cases = [
        (None, lacks_all, what_calling_out_needs()),
        (
            Some(CALLS_OUT.to_vec()),
            lacks_what_it_works_without,
            Grants::default(),
        ),
    ];
    for (chat, (says, start, why), needs) in cases {
        let mut cx = opened(Network {
            hosting: Hosting {
                chat,
                ..Hosting::default()
            },
            states: states_calling_out_and_the_screen(),
            ..Network::default()
        });
        press(&mut cx, "app-chat");
        reads(&cx, &[says, "See the screen (it runs without this too)"]);
        press(&mut cx, start);
        let update = Update {
            powers: [("chat".to_owned(), permits("chat", needs))].into(),
            ..Update::default()
        };
        assert_eq!(started(&cx), [(update.motion().unwrap(), update.note(why))]);
        reads(&cx, &["Waiting for approval"]);
        has_none(&cx, &[start]);
    }
}

#[test]
fn what_an_app_newly_needs_where_the_reader_runs_it_already_is_allowed_by_them_and_the_vote_at_once()
 {
    let mut cx = opened(Network {
        hosting: Hosting {
            chat: Some(vec![Capability::Submit]),
            placed: Some(Vec::new()),
            ..Hosting::default()
        },
        states: states_calling_out_and_the_screen(),
        ..Network::default()
    });
    press(&mut cx, "app-chat");
    let asks_you = "Your own computer runs it already, so you are first asked to allow this there.";
    reads(&cx, &["Not allowed on a computer yet", asks_you]);
    press(&mut cx, "apps-allow");
    let sent = cx.host().requests::<Submit<Halo>>();
    let place = halo::Op::Place {
        node: HERE.to_vec(),
        program: "chat".into(),
        does: vec![Capability::Http, Capability::Screen],
        callers: halo::Callers::Named(Vec::new()),
    };
    assert_eq!(sent, [place]);
    let calls_out = Grants {
        grants: vec![Capability::Http],
        targets: Vec::new(),
    };
    let update = Update {
        powers: [("chat".to_owned(), permits("chat", calls_out))].into(),
        ..Update::default()
    };
    assert_eq!(asked(&cx), [update.motion().unwrap()]);
    assert_eq!(
        cx.host().requests::<OpBulk>().len(),
        1,
        "one press, one act"
    );
}

#[test]
fn an_app_that_does_more_on_a_node_than_the_network_allows_is_added_by_a_vote_that_allows_it() {
    let all = rank_with(Some(permits(RANK, what_calling_out_needs())));
    assert_eq!(asked_to_add_rank(Hosting::default()), with_its_note(&all));
    let granted = Hosting {
        rank: Some(CALLS_OUT.to_vec()),
        ..Hosting::default()
    };
    let the_rest = rank_with(Some(permits(RANK, Grants::default())));
    assert_eq!(asked_to_add_rank(granted), with_its_note(&the_rest));
}

fn tour_with_sessions() -> Update {
    let sessions = offered("sessions", &[], &["sessions"], false);
    let tour = offered(TOUR, &["sessions"], &[], false);
    let steps = [
        ("sessions", step(sessions, &[])),
        (TOUR, step(tour, &["sessions"])),
    ];
    Update {
        programs: steps.map(|(id, step)| (id.to_owned(), step)).into(),
        ..Update::default()
    }
}

#[test]
fn an_app_is_added_with_what_it_needs_by_one_vote_anyone_with_an_account_starts() {
    for votes in [false, true] {
        let (mut cx, chain) = on_chain(Network {
            votes,
            offers: || {
                let mut offers = catalog();
                offers.push(offered("ducktape-industries/lens", &[], &[], true));
                offers
            },
            ..Network::default()
        });
        press(&mut cx, "app-ducktape-industries/tour");
        press(&mut cx, "apps-code");
        let code = code();
        reads(
            &cx,
            &[
                "Running",
                "To add",
                "Views",
                "2 apps",
                "Whoever approves changes here",
                "Ask to add sessions and tour",
                &code,
            ],
        );
        press(&mut cx, "apps-add");
        let file = NewBlob {
            kind: "program".into(),
            body: BlobBody::Offered { blob: code, len: 9 },
        };
        let blobs = vec![file.clone(), file];
        assert_eq!(cx.host().requests::<OpPut>(), [PutBlobs { blobs }]);
        let motion = tour_with_sessions().motion().unwrap();
        let note = "This adds sessions and tour to the workspace.";
        assert_eq!(started(&cx), [(motion, note.to_owned())]);
        assert!(cx.host().requests::<Submit<Programs>>().is_empty());
        for app in ["app-ducktape-industries/tour", "app-sessions"] {
            press(&mut cx, app);
            reads(&cx, &["Waiting for approval to add it", "0 of 1 approved"]);
            has_none(&cx, &["apps-add"]);
        }

        agreed(&mut cx, &chain);
        for app in ["app-ducktape-industries/tour", "app-sessions"] {
            press(&mut cx, app);
            let both = ["sessions summary", "ducktape-industries/tour summary"];
            reads(&cx, &["Adding", "Starts around 3:41 PM"]);
            reads(&cx, &both);
            has_none(&cx, &["apps-add"]);
        }
        let asked = cx.host().requests::<Tells<tells::Catalog>>();
        assert!(asked.iter().all(|ask| ask.limit == PAGE), "{asked:?}");
    }
}

#[test]
fn an_app_whose_code_took_longer_to_put_than_its_press_lasts_is_added_by_the_next() {
    let mut cx = opened(Network {
        namespace: None,
        ..Network::default()
    });
    press(&mut cx, "app-ducktape-industries/rank");
    cx.host().spends_the_press();
    press(&mut cx, "apps-add");
    reads(&cx, &["Everything is ready. Press once more to go on."]);
    assert!(!says(&cx, "Not sent"), "{:?}", cx.texts());
    press(&mut cx, "apps-add");
    let adds = adds_rank_alone();
    let sent = cx.host().requests::<Submit<Programs>>();
    assert_eq!(sent, [adds.clone(), adds], "refused once, then taken");
}

#[test]
fn a_name_the_reader_holds_or_nobody_does_is_added_by_them_alone() {
    for namespace in [None, Some(Holder::Account(READER))] {
        let mut cx = opened(Network {
            namespace,
            ..Network::default()
        });
        press(&mut cx, "app-ducktape-industries/rank");
        reads(&cx, &["You", "Add rank"]);
        press(&mut cx, "apps-add");
        let sent = cx.host().requests::<Submit<Programs>>();
        assert_eq!(sent, [adds_rank_alone()]);
        assert!(started(&cx).is_empty());
    }
}

#[test]
fn a_name_another_holds_is_added_by_a_vote_and_one_only_a_founding_gives_is_not_offered() {
    for holder in [Holder::Key(vec![5; 32]), Holder::Account(99)] {
        let mut cx = opened(Network {
            votes: true,
            namespace: Some(holder),
            ..Network::default()
        });
        press(&mut cx, "app-ducktape-industries/rank");
        reads(&cx, &["Whoever approves changes here"]);
        press(&mut cx, "apps-add");
        assert!(cx.host().requests::<Submit<Programs>>().is_empty());
        assert_eq!(asked(&cx), [rank_with(None).motion().unwrap()]);
    }
    let cx = opened(Network::default());
    has_none(&cx, &["app-events"]);
}

fn seated(account: Option<u64>) -> Session {
    Session {
        connected: true,
        signer: KEY.into(),
        account,
        chain_id: "duckpond#725bcad1".into(),
        ..Session::default()
    }
}

fn seat(cx: &mut TestAppContext, account: Option<u64>) {
    cx.host().stream::<HostSession>().send(seated(account));
    cx.run_until_parked();
}

#[test]
fn what_one_account_began_is_never_signed_by_the_next_nor_is_its_page_pressed_by_them() {
    let mut cx = opened(Network::default());
    cx.host().never::<HostMethods>();
    press(&mut cx, "app-ducktape-industries/tour");
    let methods = |cx: &TestAppContext| cx.host().requests::<HostMethods>().len();
    let before = methods(&cx);
    press(&mut cx, "apps-add");
    assert!(
        methods(&cx) > before,
        "the add waits for what the app takes"
    );
    cx.host().never::<Asked<Programs>>();
    seat(&mut cx, Some(22));
    has_none(&cx, &["apps-add"]);
    cx.host().handle::<HostMethods>(|()| {
        Ok(Hosted {
            level: view::wire::WIRE_LEVEL,
            kinds: vec![PUTS_OFFERED.into()],
        })
    });
    cx.host().answer_held::<HostMethods>();
    cx.run_until_parked();
    assert!(cx.host().requests::<OpPut>().is_empty());
    assert!(cx.host().requests::<Submit<Programs>>().is_empty());
    assert!(started(&cx).is_empty());
}

#[test]
fn why_a_vote_was_not_started_waits_for_its_account_and_is_never_told_to_another() {
    let mut cx = opened(Network::default());
    let why = "nobody here may be asked";
    cx.host().refuse::<Submit<Valset>>("wrong_state", why);
    press(&mut cx, "app-ducktape-industries/tour");
    press(&mut cx, "apps-add");
    assert!(cx.host().requests::<Submit<Programs>>().is_empty());
    seat(&mut cx, None);
    for (account, is_told) in [(READER, true), (22, false)] {
        seat(&mut cx, Some(account));
        assert_eq!(says(&cx, why), is_told, "{account}: {:?}", cx.texts());
    }
}

fn tour_asks_for_a_chat_by_another_name() -> Vec<Offered> {
    let chat = "ducktape-industries/chat";
    vec![
        offered(chat, &[], &["chat"], false),
        offered(TOUR, &[chat], &[], false),
    ]
}

#[test]
fn an_app_whose_need_runs_by_another_name_waits_until_both_names_are_the_same() {
    let mut cx = opened(Network {
        offers: tour_asks_for_a_chat_by_another_name,
        ..Network::default()
    });
    press(&mut cx, "app-ducktape-industries/tour");
    let why = "It needs chat as ducktape-industries/chat, and this workspace runs that as chat. It can be added once both names are the same.";
    reads(&cx, &[why, "not by the name it asks for"]);
    has_none(&cx, &["apps-add"]);
}

#[test]
fn a_phone_opens_an_app_on_its_own_page_and_comes_back() {
    let mut cx = opened(Network {
        touch: true,
        ..Network::default()
    });
    has_none(&cx, &["apps-detail"]);
    press(&mut cx, "app-ducktape-industries/rank");
    assert!(cx.find("apps-detail").is_some(), "{:?}", cx.texts());
    reads(&cx, &["Add rank"]);
}

#[test]
fn an_app_that_is_added_says_when_it_starts_and_is_taken_back_until_then() {
    let mut cx = opened(Network::default());
    press(&mut cx, "app-ducktape-industries/rank");
    press(&mut cx, "apps-add");
    reads(&cx, &["Adding", "Starts around 3:41 PM"]);
    has_none(&cx, &["apps-add"]);
    press(&mut cx, "apps-take-back");
    let cancel = Op::Cancel {
        height: HEIGHT + NOTICE,
        program: RANK.into(),
    };
    let sent = cx.host().requests::<Submit<Programs>>();
    assert_eq!(sent.last(), Some(&cancel));
    assert_eq!(sent.len(), 2);
    has_none(&cx, &["apps-take-back"]);
    reads(&cx, &["Add rank"]);
}

#[test]
fn an_app_whose_block_has_come_waits_to_start_and_is_not_added_again() {
    let mut cx = opened(Network {
        waiting: vec![due(HEIGHT, step(rank(), &[]), Some(READER))],
        ..Network::default()
    });
    press(&mut cx, "app-ducktape-industries/rank");
    reads(
        &cx,
        &["Adding", "Starts once the workspace is ready for it"],
    );
    has_none(&cx, &["apps-add"]);
    assert!(cx.find("apps-take-back").is_some(), "{:?}", cx.texts());
}
