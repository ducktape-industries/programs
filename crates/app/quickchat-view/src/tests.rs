//! The quickchat view and its notifier against a fake host: the reader's quickchats, kept current as
//! they move and searched by what was said; a quickchat open whole, renamed in place; the question
//! asked of the agent the reader picked, its answer landing where it was asked for; the circle over
//! every screen (`circle`); quickchats that nobody else reads (`encrypted`); and the notifier's list and
//! titles.
mod circle;
mod encrypted;
mod history;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use agents_trait::Whom;
use files_sealed::settings::{self, Declared, Kind, Values};
use questions_trait::Opened;
use quickchat::{PageResponse, Query, QuickchatRow, Reply, Stamp, Title, Titler};
use view::methods::{
    AnswerList, AnswerTitles, ChainHeads, Head, HostRandom, HostRoute, HostSession, HostShow,
    HostShowing, HostTitle, KeyState, ListAsked, ListRow, Listing, OverAll, Place, Session,
    Submitted, TitleAnswer, TitleAsked, WatchKey, WatchListAsks, WatchOverAll, WatchTitleAsks,
};
use view::prelude::{Query as Asked, Submit};
use view::testing::laid::{LETTER, laid};
use view::testing::{FakeHost, TestAppContext, TestNotifier};

use super::agent::AGENT;
use super::*;

const ORTHORY: u64 = 15;
const EDDY: u64 = 18;
const TECH: u64 = 21;
const TALKS: &str = "acme/talks";
const RENEW: &str = "quickchat-renew";

fn quickchat(id: u64, title: Option<&str>) -> QuickchatRow {
    QuickchatRow {
        id,
        opener: ORTHORY,
        agent: TECH,
        opened: Stamp {
            height: id,
            time: id,
        },
        title: title.map(|text| Title {
            text: text.into(),
            by: Titler::Agent,
        }),
    }
}

type Held = Rc<RefCell<Vec<QuickchatRow>>>;

fn page_of<T>(rows: Vec<T>, page: messaging_trait::PageRequest) -> PageResponse<T> {
    let after = page
        .after
        .as_deref()
        .map_or(0, |bytes| abi::decode::<u64>(bytes).unwrap());
    let end = after.saturating_add(page.limit());
    let next = (end < rows.len() as u64).then(|| abi::encode(&end));
    let items = rows
        .into_iter()
        .skip(after as usize)
        .take(page.limit() as usize)
        .collect();
    PageResponse {
        height: 1,
        items,
        next,
    }
}

fn answer(held: &Held, query: Query) -> Result<Reply, view::prelude::Error> {
    let held = held.borrow();
    Ok(match query {
        Query::Quickchat { quickchat } => {
            Reply::Quickchat(held.iter().find(|row| row.id == quickchat).cloned())
        }
        Query::Mine { account, page } => {
            let mine: Vec<QuickchatRow> = (held.iter().rev())
                .filter(|row| (row.opener == account) | (row.agent == account))
                .cloned()
                .collect();
            Reply::Quickchats(page_of(mine, page))
        }
        Query::Titles { quickchats } => Reply::Titles(
            (quickchats.iter())
                .filter_map(|id| held.iter().find(|row| row.id == *id))
                .map(|row| (row.id, row.title.clone().map(|title| title.text)))
                .collect(),
        ),
        Query::Listed {
            account,
            quickchats,
        } => {
            let named = quickchats.iter();
            let rows = named.filter_map(|id| held.iter().find(|row| row.id == *id));
            Reply::Listed(rows.filter(|row| row.opener == account).cloned().collect())
        }
        Query::Going { .. } => Reply::Going(None),
        Query::Names { quickchats, page } => Reply::Names(
            page_of(quickchats.into_iter().map(|id| (id, None)).collect(), page).into(),
        ),
        other => panic!("unexpected quickchat query: {other:?}"),
    })
}

fn named(cx: &TestAppContext) {
    let name = |account| match account {
        TECH => "tech".to_owned(),
        17 => "chief".to_owned(),
        other => format!("account {other}"),
    };
    cx.host()
        .handle::<Asked<identity_role::Contract>>(move |query| {
            identity_role::mock::people(name, &query).ok_or_else(|| panic!("unexpected {query:?}"))
        });
}

fn askable(listed: &[(u64, &str)]) -> agents_trait::PageRows<agents_trait::AskableAgent> {
    let items = (listed.iter())
        .map(|(agent, name)| agents_trait::AskableAgent {
            agent: *agent,
            name: (*name).into(),
        })
        .collect();
    agents_trait::PageRows { items, next: None }
}

fn agents(cx: &TestAppContext, listed: &[(u64, &str)], kept: Option<u64>) {
    let listed = askable(listed);
    cx.host()
        .handle::<Asked<agents_trait::Asked>>(move |query| match query {
            agents_trait::Query::Askable {
                account: ORTHORY, ..
            } => Ok(agents_trait::Reply::Askable(listed.clone())),
            other => panic!("unexpected question of agents: {other:?}"),
        });
    if let Some(kept) = kept {
        cx.host().keep(AGENT, &kept);
    }
}

fn previous_question(cx: TestAppContext) -> TestAppContext {
    let draft = ("unfinished".to_owned(), None::<question_view::Question>);
    let label = format!("unsent/{ORTHORY}/question");
    cx.host().keep(&label, &view::methods::encode(&draft));
    cx
}

fn recovering(held: &Held, route: &str) -> TestAppContext {
    let previous = previous_question(TestAppContext::new());
    routed_beside(held, route, &[(TECH, "tech"), (17, "chief")], &previous)
}

fn routed(held: &Held, route: &str) -> TestAppContext {
    routed_as(held, route, &[(TECH, "tech"), (17, "chief")], None)
}

fn routed_as(
    held: &Held,
    route: &str,
    listed: &[(u64, &str)],
    kept: Option<u64>,
) -> TestAppContext {
    let cx = TestAppContext::new();
    agents(&cx, listed, kept);
    routed_beside(held, route, listed, &cx)
}

fn routed_beside(
    held: &Held,
    route: &str,
    listed: &[(u64, &str)],
    other: &TestAppContext,
) -> TestAppContext {
    let cx = TestAppContext::new();
    cx.host().share_store(&other.host());
    routed_in(cx, held, route, listed, |cx| {
        cx.open::<Quickchats>();
    })
}

fn routed_in(
    cx: TestAppContext,
    held: &Held,
    route: &str,
    listed: &[(u64, &str)],
    open: impl FnOnce(&mut TestAppContext),
) -> TestAppContext {
    routed_where(OverAll::Nowhere, cx, held, route, listed, open)
}

fn routed_where(
    stands: OverAll,
    mut cx: TestAppContext,
    held: &Held,
    route: &str,
    listed: &[(u64, &str)],
    open: impl FnOnce(&mut TestAppContext),
) -> TestAppContext {
    answers(&cx, held, listed);
    open(&mut cx);
    cx.run_until_parked();
    cx.host().stream::<WatchOverAll>().send(stands);
    comes_to(&mut cx, route);
    cx
}

fn answers(cx: &TestAppContext, held: &Held, listed: &[(u64, &str)]) {
    named(cx);
    agents(cx, listed, None);
    put(cx, None);
    let read = held.clone();
    cx.host()
        .handle::<Asked<quickchat::Quickchat>>(move |query| answer(&read, query));
}

fn comes_to(cx: &mut TestAppContext, route: &str) {
    cx.host().stream::<HostSession>().send(Session {
        account: Some(ORTHORY),
        chain_id: "example#0a1b2c3d".into(),
        ..Session::default()
    });
    cx.host().stream::<HostRoute>().send(route.into());
    cx.run_until_parked();
}

fn sends(cx: &mut TestAppContext) {
    cx.simulate_click("quickchat-send");
    cx.run_until_parked();
}

fn asks_whom(cx: &TestAppContext, name: &str) {
    let chip = cx
        .find("quickchat-agent")
        .and_then(|chip| chip.interactivity());
    let says = chip.and_then(|chip| chip.aria.label.as_deref());
    let is_named = [name, &words::chooses(name)].map(Some).contains(&says);
    assert!(is_named, "it says {says:?} for {name}");
}

fn opens_the_agents(cx: &mut TestAppContext) {
    cx.simulate_click("quickchat-agent");
    cx.simulate_bounds("quickchat-agent-anchor", (20., 600.), (380., 42.));
    cx.run_until_parked();
}

fn asked(cx: &TestAppContext) -> Vec<Query> {
    cx.host().requests::<Asked<quickchat::Quickchat>>()
}

fn block(cx: &mut TestAppContext) {
    cx.host().stand::<quickchat::Quickchat>().moved();
    cx.run_until_parked();
}

#[test]
fn the_reader_s_quickchats_list_newest_first_and_a_press_opens_one() {
    let held: Held = Rc::new(RefCell::new(vec![
        quickchat(7, Some("Slow release build")),
        quickchat(8, None),
    ]));
    let mut cx = routed(&held, "");
    let texts = cx.texts();
    let at = |text: &str| texts.iter().position(|said| said == text);
    let unnamed = words::quickchat_with("tech");
    let (newest, older) = (at(&unnamed), at("Slow release build"));
    assert!(newest.is_some() && newest < older, "{texts:?}");
    let mine = asked(&cx);
    assert!(
        mine.iter().any(|query| matches!(
            query,
            Query::Mine { account: ORTHORY, page } if page.after.is_none() && page.limit.is_none()
        )),
        "one page, as long as quickchat pages it: {mine:?}"
    );
    cx.simulate_click("quickchat-row-7");
    cx.run_until_parked();
    assert_eq!(
        cx.host()
            .requests::<HostShowing>()
            .last()
            .map(String::as_str),
        Some("7")
    );
    let named = view::methods::Navigation::Visit(b"7".to_vec());
    let steps = cx.host().requests::<view::methods::HostNavigate>();
    assert_eq!(steps.last(), Some(&named));
    assert!(cx.has_text("with tech"), "{:?}", cx.texts());
}

#[test]
fn a_link_that_names_no_quickchat_says_so_over_the_list_until_one_is_opened() {
    for touch in [false, true] {
        let held: Held = Rc::new(RefCell::new(vec![quickchat(7, None)]));
        let mut cx = routed(&held, "");
        cx.simulate_touch(touch);
        cx.simulate_link_to_nothing("nowhere");
        cx.simulate_click("quickchat-row-7");
        cx.run_until_parked();
        assert!(cx.find(design::OPENS_NOTHING).is_none(), "touch {touch}");
    }
}

#[test]
fn a_block_that_moved_the_list_shows_it_and_one_that_did_not_asks_nothing() {
    let held: Held = Rc::new(RefCell::new(vec![quickchat(7, None)]));
    let mut cx = routed(&held, "");
    let lists = |cx: &TestAppContext| {
        let asked = asked(cx);
        let lists = asked
            .iter()
            .filter(|query| matches!(query, Query::Mine { .. }));
        lists.count()
    };
    let before = lists(&cx);
    held.borrow_mut().push(quickchat(8, Some("Build cache")));
    held.borrow_mut()[0] = quickchat(7, Some("Slow release build"));
    block(&mut cx);
    assert!(cx.has_text("Build cache"), "{:?}", cx.texts());
    assert!(cx.has_text("Slow release build"), "{:?}", cx.texts());
    let (asks, renders) = (asked(&cx).len(), cx.renders());
    assert_eq!(lists(&cx), before, "what moved came without a question");
    block(&mut cx);
    assert_eq!((asked(&cx).len(), cx.renders()), (asks, renders));
}

#[test]
fn a_recovered_question_asks_the_picked_agent_and_opens_what_it_opened() {
    let held: Held = Rc::new(RefCell::new(Vec::new()));
    let mut cx = recovering(&held, "");
    asks_whom(&cx, "tech");
    cx.host()
        .handle::<HostRandom>(|bytes| Ok(vec![1; bytes as usize]));
    cx.host()
        .handle::<Submit<questions_trait::Asked>>(|_| Ok(opens(9)));
    cx.simulate_input("quickchat-draft", "  why is it slow?  ");
    sends(&mut cx);
    let sent = cx.host().requests::<Submit<questions_trait::Asked>>();
    assert_eq!(
        sent,
        [questions_trait::Op::Ask {
            agent: TECH,
            message_id: format!("ask-{}", "01".repeat(16)),
            blocks: messaging_trait::parse_message("why is it slow?"),
            talk: questions_trait::Talk::Going,
        }]
    );
    assert_eq!(
        cx.host()
            .requests::<HostShowing>()
            .last()
            .map(String::as_str),
        Some("9")
    );
    assert_eq!(told(&cx), Some(say!(sent)));
}

fn asks(cx: &TestAppContext) -> Vec<questions_trait::Op> {
    cx.host().requests::<Submit<questions_trait::Asked>>()
}

fn told_quickchat(cx: &TestAppContext) -> Vec<quickchat::Op> {
    cx.host().requests::<Submit<quickchat::Quickchat>>()
}

fn ask_op(id: u8, text: &str) -> questions_trait::Op {
    questions_trait::Op::Ask {
        agent: TECH,
        message_id: format!("ask-{}", format!("{id:02x}").repeat(16)),
        blocks: messaging_trait::parse_message(text),
        talk: questions_trait::Talk::Going,
    }
}

fn opened(program: &str, id: u64) -> Opened {
    Opened {
        at: quickchat::resource(program, id),
    }
}

/// What the network answers a question that opened quickchat `id`.
fn opens(id: u64) -> Submitted {
    view::testing::applied(abi::encode(&opened(quickchat::PROGRAM, id)))
}

/// What the network knows of the question asked.
fn put(cx: &TestAppContext, known: Option<Opened>) {
    cx.host().fills(messaging_trait::NAME, Some(TALKS));
    cx.host()
        .fills(questions_trait::NAME, Some(quickchat::PROGRAM));
    cx.host().handle::<Asked<sealed_talk_trait::Asked>>(|_| {
        Ok(sealed_talk_trait::Reply::SealedTalk(None))
    });
    cx.host()
        .handle::<Asked<SealedAnswers>>(|_| Ok(sealed_answers_trait::Reply::AgentWords(None)));
    says(&cx.host(), known);
}

fn says(host: &FakeHost, known: Option<Opened>) {
    host.handle::<Asked<messaging_trait::Asked>>(move |query| match query {
        messaging_trait::Query::Message { .. } => {
            let said = known.clone().map(|known| messaging_trait::Message {
                at: messaging_trait::Address::of(known.at),
                ..messaging_trait::Message::by(messaging_trait::Principal::Account(ORTHORY))
            });
            Ok(messaging_trait::Reply::Message(said))
        }
        other => Ok(said_in_the_clear(&other)
            .unwrap_or_else(|| panic!("unexpected conversations query: {other:?}"))),
    });
}

/// What is said of quickchats in which something was said, and nothing encrypted.
fn said_in_the_clear(query: &messaging_trait::Query) -> Option<messaging_trait::Reply> {
    use messaging_trait::{Places, Query};
    match query {
        Query::Heads {
            of: Places::Spoken(asked),
            ..
        } => Some(spoken(asked.iter())),
        _ => None,
    }
}

fn spoken<'a>(
    places: impl Iterator<Item = &'a messaging_trait::Resource>,
) -> messaging_trait::Reply {
    use messaging_trait::{Address, Head};
    let heads = places.map(|at| Head {
        newest: Some(1),
        ..Head::at(Address::of(at.clone()))
    });
    messaging_trait::Reply::Heads(messaging_trait::PageResponse {
        height: 1,
        items: heads.map(Into::into).collect(),
        next: None,
    })
}

type SealedAnswers = program::within::ByTrait<sealed_answers_trait::Op>;

fn doubted(held: &Held) -> TestAppContext {
    doubted_in(held, seated(Some(ORTHORY)))
}

fn doubted_in(held: &Held, session: Session) -> TestAppContext {
    let mut cx = previous_question(TestAppContext::new());
    answers(&cx, held, &[(TECH, "tech"), (17, "chief")]);
    cx.open::<Quickchats>();
    cx.run_until_parked();
    cx.host().stream::<WatchOverAll>().send(OverAll::Nowhere);
    cx.host().stream::<HostSession>().send(session);
    cx.host().stream::<HostRoute>().send(String::new());
    cx.run_until_parked();
    cx.host()
        .handle::<HostRandom>(|bytes| Ok(vec![2; bytes as usize]));
    cx.host().handle::<Submit<questions_trait::Asked>>(|_| {
        Ok(Submitted::InDoubt {
            frame: [0; 32],
            until: 1,
        })
    });
    put(&cx, None);
    cx.simulate_input("quickchat-draft", "hello");
    sends(&mut cx);
    assert!(
        cx.has_text(say!(sent_but_no_answer_came)),
        "{:?}",
        cx.texts()
    );
    cx
}

#[test]
fn a_send_whose_answer_went_missing_sends_again_under_the_same_message() {
    let held: Held = Rc::new(RefCell::new(Vec::new()));
    let mut cx = doubted(&held);
    cx.host().refuse::<Submit<questions_trait::Asked>>(
        "already_exists",
        "a message by that id is already posted",
    );
    sends(&mut cx);
    assert_eq!(asks(&cx), [ask_op(2, "hello"), ask_op(2, "hello")]);
    assert_eq!(cx.host().requests::<HostRandom>().len(), 1);
    assert!(cx.has_text("a message by that id is already posted"));
}

#[test]
fn a_question_posted_where_quickchat_runs_under_another_name_opens_its_conversation_there() {
    let held: Held = Rc::new(RefCell::new(vec![quickchat(9, Some("hello"))]));
    let mut cx = doubted_in(
        &held,
        Session {
            runs_as: vec![(quickchat::PROGRAM.into(), "quick".into())],
            ..seated(Some(ORTHORY))
        },
    );
    let there = quickchat::resource("quick", 9);
    put(&cx, Some(opened("quick", 9)));
    cx.host().handle::<Submit<questions_trait::Asked>>(|_| {
        Ok(view::testing::refused("already_exists", "it is posted"))
    });
    sends(&mut cx);
    let showing = cx.host().requests::<HostShowing>();
    assert_eq!(showing.last().map(String::as_str), Some("9"));
    let talk = cx.node("quickchat-talk");
    let view::wire::Node::Embed { link, .. } = talk else {
        panic!("the conversation is no embed: {talk:?}");
    };
    let path = messaging_trait::link::path(&messaging_trait::Address::of(there), None);
    let path: Vec<&str> = path.iter().map(String::as_str).collect();
    let told = ducklink::mint("example#0a1b2c3d", TALKS, &path);
    assert_eq!(Some(link), told.as_ref());
}

#[test]
fn a_draft_rewritten_after_a_lost_answer_stays_while_the_first_question_is_settled() {
    let held: Held = Rc::new(RefCell::new(Vec::new()));
    let mut cx = doubted(&held);
    cx.simulate_input("quickchat-draft", "something else");
    cx.host()
        .handle::<Submit<questions_trait::Asked>>(|_| Ok(opens(9)));
    sends(&mut cx);
    assert_eq!(asks(&cx), [ask_op(2, "hello"), ask_op(2, "hello")]);
    assert_eq!(
        (cx.host().requests::<HostShowing>().last()).map(String::as_str),
        Some("9")
    );
    cx.simulate_click("quickchat-open-back");
    cx.run_until_parked();
    let draft = cx.field_text("quickchat-draft");
    assert_eq!(draft.as_deref(), Some("something else"));
}

#[test]
fn a_question_an_older_view_left_outlives_the_pane_it_was_opened_in_once() {
    let held: Held = Rc::new(RefCell::new(Vec::new()));
    let mut older = recovering(&held, "");
    older.simulate_input("quickchat-draft", "why is it slow?");
    older.run_until_parked();
    let left = older.snapshot().expect("the view is saved");
    let listed = [(TECH, "tech")];
    let once = routed_in(TestAppContext::new(), &held, "", &listed, |cx| {
        cx.restore_dressed::<Quickchats>(&left, |view| view.records = Default::default())
            .expect("the view is back");
    });
    let cx = routed_beside(&held, "", &listed, &once);
    let draft = cx.field_text("quickchat-draft");
    assert_eq!(draft.as_deref(), Some("why is it slow?"));
}

#[test]
fn a_question_in_doubt_an_older_view_left_gives_way_to_the_one_written_since() {
    let held: Held = Rc::new(RefCell::new(Vec::new()));
    let left = doubted(&held).snapshot().expect("the view is saved");
    let mut since = recovering(&held, "");
    since.simulate_input("quickchat-draft", "how much is left?");
    since.run_until_parked();
    let listed = [(TECH, "tech")];
    let older = TestAppContext::new();
    older.host().share_store(&since.host());
    let older = routed_in(older, &held, "", &listed, |cx| {
        cx.restore_dressed::<Quickchats>(&left, |view| view.records = Default::default())
            .expect("the view is back");
    });
    assert!(
        !older.has_text(say!(sent_but_no_answer_came)),
        "{:?}",
        older.texts()
    );
    for cx in [&older, &routed_beside(&held, "", &listed, &older)] {
        let draft = cx.field_text("quickchat-draft");
        assert_eq!(draft.as_deref(), Some("how much is left?"));
    }
}

#[test]
fn an_earlier_question_and_its_id_stay_with_the_network_and_program_that_kept_them() {
    let held = Held::default();
    let older = doubted(&held);
    let saved = older.snapshot().expect("the view is saved");
    let mut network = seated(Some(ORTHORY));
    network.chain_id = "another#11223344".into();
    let mut program = seated(Some(ORTHORY));
    program.runs_as = vec![(quickchat::PROGRAM.into(), "elsewhere".into())];
    for session in [network, program] {
        let mut cx = TestAppContext::new();
        answers(&cx, &held, &[(TECH, "tech")]);
        cx.restore::<Quickchats>(&saved).expect("the view is back");
        cx.run_until_parked();
        cx.host().stream::<WatchOverAll>().send(OverAll::Nowhere);
        cx.host().stream::<HostSession>().send(session);
        cx.host().stream::<HostRoute>().send(String::new());
        cx.run_until_parked();
        assert!(cx.find("quickchat-draft").is_none());
        assert!(!cx.has_text(say!(sent_but_no_answer_came)));
        assert_eq!(asks(&cx), []);
        let reads = cx.host().requests::<Asked<messaging_trait::Asked>>();
        assert!(
            !reads
                .iter()
                .any(|read| matches!(read, messaging_trait::Query::Message { .. }))
        );
    }
}

#[test]
fn changing_the_account_before_a_message_id_arrives_leaves_the_question_with_its_writer() {
    let held = Held::default();
    let mut cx = recovering(&held, "");
    cx.host().never::<HostRandom>();
    cx.simulate_input("quickchat-draft", "why is it slow?");
    sends(&mut cx);
    let may_ask = |account| match account {
        ORTHORY => askable(&[(TECH, "tech")]),
        _ => askable(&[]),
    };
    cx.host()
        .handle::<Asked<agents_trait::Asked>>(move |query| match query {
            agents_trait::Query::Askable { account, .. } => {
                Ok(agents_trait::Reply::Askable(may_ask(account)))
            }
            other => panic!("unexpected question of agents: {other:?}"),
        });
    let sessions = cx.host().stream::<HostSession>();
    sessions.send(seated(None));
    cx.run_until_parked();
    sessions.send(seated(Some(EDDY)));
    cx.run_until_parked();
    cx.host()
        .handle::<HostRandom>(|bytes| Ok(vec![2; bytes as usize]));
    cx.host().answer_held::<HostRandom>();
    cx.run_until_parked();
    assert_eq!(asks(&cx), []);
    assert!(cx.find("quickchat-draft").is_none());
    sessions.send(seated(Some(ORTHORY)));
    cx.run_until_parked();
    assert_eq!(
        cx.field_text("quickchat-draft").as_deref(),
        Some("why is it slow?")
    );
    assert_eq!(asks(&cx), []);
}

#[test]
fn a_question_in_doubt_outlives_its_view_and_is_never_sent_as_another_account() {
    let held: Held = Rc::new(RefCell::new(Vec::new()));
    let old = doubted(&held);
    let kept = old.snapshot().expect("the view is saved");
    let mut cx = TestAppContext::new();
    cx.host().share_store(&old.host());
    named(&cx);
    agents(&cx, &[(TECH, "tech")], None);
    let read = held.clone();
    cx.host()
        .handle::<Asked<quickchat::Quickchat>>(move |query| answer(&read, query));
    put(&cx, None);
    cx.restore::<Quickchats>(&kept).expect("the view is back");
    cx.run_until_parked();
    cx.host().stream::<WatchOverAll>().send(OverAll::Nowhere);
    let session = |account| Session {
        account: Some(account),
        chain_id: "example#0a1b2c3d".into(),
        ..Session::default()
    };
    cx.host().stream::<HostSession>().send(session(ORTHORY));
    cx.host().stream::<HostRoute>().send(String::new());
    cx.run_until_parked();
    assert!(
        cx.has_text(say!(sent_but_no_answer_came)),
        "{:?}",
        cx.texts()
    );
    nobody_answers(&cx);
    cx.host().stream::<HostSession>().send(session(EDDY));
    cx.run_until_parked();
    assert!(
        !cx.has_text(say!(sent_but_no_answer_came)),
        "{:?}",
        cx.texts()
    );
    assert!(cx.find("quickchat-send").is_none(), "nobody answers them");
    assert_eq!(asks(&cx), []);
}

#[test]
fn a_question_not_asked_yet_outlives_the_app_and_goes_once_it_is_posted() {
    let held: Held = Rc::new(RefCell::new(Vec::new()));
    let listed = [(TECH, "tech")];
    let mut cx = recovering(&held, "");
    cx.simulate_input("quickchat-draft", "why is it");
    cx.run_until_parked();

    let mut cx = routed_beside(&held, "", &listed, &cx);
    let draft = cx.field_text("quickchat-draft");
    assert_eq!(draft.as_deref(), Some("why is it"));
    cx.host()
        .handle::<HostRandom>(|bytes| Ok(vec![1; bytes as usize]));
    cx.host()
        .handle::<Submit<questions_trait::Asked>>(|_| Ok(opens(9)));
    sends(&mut cx);
    assert_eq!(asks(&cx), [ask_op(1, "why is it")]);

    let cx = routed_beside(&held, "", &listed, &cx);
    assert!(cx.find("quickchat-draft").is_none());
    assert!(cx.find("quickchat-begin").is_some());
}

#[test]
fn a_question_on_its_way_when_the_app_closed_is_asked_again_only_under_its_own_message() {
    let held: Held = Rc::new(RefCell::new(Vec::new()));
    let cx = doubted(&held);
    let mut cx = routed_beside(&held, "", &[(TECH, "tech")], &cx);
    assert!(
        cx.has_text(say!(sent_but_no_answer_came)),
        "{:?}",
        cx.texts()
    );
    assert_eq!(asks(&cx), []);
    cx.host()
        .handle::<Submit<questions_trait::Asked>>(|_| Ok(opens(9)));
    sends(&mut cx);
    assert_eq!(asks(&cx), [ask_op(2, "hello")]);
}

#[test]
fn a_question_refused_while_another_quickchat_is_open_says_so_there() {
    let held: Held = Rc::new(RefCell::new(vec![quickchat(7, Some("Slow release build"))]));
    let mut cx = recovering(&held, "");
    cx.host()
        .handle::<HostRandom>(|bytes| Ok(vec![1; bytes as usize]));
    cx.host().never::<Submit<questions_trait::Asked>>();
    cx.simulate_input("quickchat-draft", "why is it slow?");
    sends(&mut cx);
    cx.simulate_click("quickchat-row-7");
    cx.run_until_parked();
    cx.host()
        .refuse::<Submit<questions_trait::Asked>>("unauthorized", "tech takes no questions");
    cx.host().answer_held::<Submit<questions_trait::Asked>>();
    cx.run_until_parked();
    let said = words::not_asked("why is it slow?", "tech takes no questions");
    assert!(cx.has_text(&said), "{:?}", cx.texts());
    assert!(cx.has_text("Slow release build"), "{:?}", cx.texts());
    cx.simulate_seconds(15);
    assert!(
        !cx.has_text(&said),
        "its question is still in its box: {:?}",
        cx.texts()
    );
}

#[test]
fn the_agent_chip_keeps_the_choice_where_the_devices_share_it() {
    let held: Held = Rc::new(RefCell::new(Vec::new()));
    let mut cx = routed(&held, "");
    assert_eq!(agents_asked(&cx), 1, "one page of Askable");
    asks_whom(&cx, "tech");
    opens_the_agents(&mut cx);
    assert!(cx.has_text("chief"), "{:?}", cx.texts());
    cx.simulate_click("quickchat-agent-17");
    cx.run_until_parked();
    asks_whom(&cx, "chief");
    assert_eq!(
        cx.host().kept::<u64>(AGENT),
        None,
        "not this device's alone"
    );
    let values = cx.host().kept::<Values>("files-settings/values").unwrap();
    let declared = Declared::new(vec![settings::field(AGENT, Kind::Number)]).unwrap();
    let picked = values.value(&declared, AGENT);
    assert_eq!(picked, Some(settings::encode(&17u64)));
    let listed = [(TECH, "tech"), (17, "chief")];
    let cx = routed_beside(&held, "", &listed, &cx);
    asks_whom(&cx, "chief");
}

#[test]
fn a_pick_outlasts_the_one_an_earlier_build_kept_on_the_device() {
    let held: Held = Rc::new(RefCell::new(Vec::new()));
    let listed = [(TECH, "tech"), (17, "chief"), (39, "chiikawa")];
    let mut cx = routed_as(&held, "", &listed, Some(17));
    opens_the_agents(&mut cx);
    cx.simulate_click("quickchat-agent-39");
    cx.run_until_parked();
    let cx = routed_beside(&held, "", &listed, &cx);
    asks_whom(&cx, "chiikawa");
}

#[test]
fn the_composer_names_nobody_until_the_pick_is_read() {
    let held: Held = Rc::new(RefCell::new(Vec::new()));
    let listed = [(TECH, "tech"), (17, "chief")];
    let mut cx = routed_in(TestAppContext::new(), &held, "", &listed, |cx| {
        cx.host().never::<StoreGet>();
        cx.open::<Quickchats>();
    });
    assert!(cx.find("quickchat-agent").is_none(), "{:?}", cx.texts());
    cx.host()
        .handle::<StoreGet>(|key| Ok((key == AGENT).then(|| view::methods::encode(&17u64))));
    cx.host().answer_held::<StoreGet>();
    cx.run_until_parked();
    asks_whom(&cx, "chief");
}

#[test]
fn the_kept_agent_opens_new_quickchats_while_it_still_answers() {
    let held: Held = Rc::new(RefCell::new(Vec::new()));
    let listed = [(TECH, "tech"), (17, "chief")];
    let cx = routed_as(&held, "", &listed, Some(17));
    asks_whom(&cx, "chief");
    let cx = routed_as(&held, "", &listed, Some(99));
    asks_whom(&cx, "tech");
}

const RUNS_AGENTS: &str = "acme/crew";
const PAGE: u64 = 20;
const FIRST: u64 = 100;

fn many_agents(cx: &TestAppContext, count: u64) {
    let named = |agent: u64| (agent, format!("agent {agent}"));
    let page = |agents: Vec<(u64, String)>, next| {
        let agents: Vec<(u64, &str)> = (agents.iter())
            .map(|(agent, name)| (*agent, name.as_str()))
            .collect();
        agents_trait::Reply::Askable(agents_trait::PageRows {
            next,
            ..askable(&agents)
        })
    };
    let every = FIRST..FIRST + count;
    cx.host()
        .handle::<Asked<agents_trait::Asked>>(move |query| match query {
            agents_trait::Query::Askable {
                of, page: asked, ..
            } => Ok(match of {
                Whom::Anyone => {
                    assert_eq!(asked.after, None, "the first page alone is read");
                    let next = (count > PAGE).then(|| vec![1]);
                    let first = every.clone().take(PAGE as usize).map(named);
                    page(first.collect(), next)
                }
                Whom::These(agents) => {
                    let answer = agents.into_iter().filter(|agent| every.contains(agent));
                    page(answer.map(named).collect(), None)
                }
                Whom::Named(starts) => {
                    let found = every.clone().map(named);
                    let found = found.filter(|(_, name)| name.starts_with(&starts));
                    page(found.take(PAGE as usize).collect(), None)
                }
            }),
            other => panic!("unexpected question of agents: {other:?}"),
        });
}

fn among_many(count: u64, kept: Option<u64>) -> TestAppContext {
    let held: Held = Rc::new(RefCell::new(Vec::new()));
    routed_in(TestAppContext::new(), &held, "", &[], |cx| {
        many_agents(cx, count);
        if let Some(kept) = kept {
            cx.host().keep(AGENT, &kept);
        }
        cx.open::<Quickchats>();
    })
}

fn agents_asked(cx: &TestAppContext) -> usize {
    let asked = cx.host().requests::<Asked<agents_trait::Asked>>();
    let is_a_list =
        |query: &&agents_trait::Query| matches!(query, agents_trait::Query::Askable { .. });
    asked.iter().filter(is_a_list).count()
}

fn nobody_answers(cx: &TestAppContext) {
    cx.host()
        .handle::<Asked<agents_trait::Asked>>(|_| Ok(agents_trait::Reply::Askable(askable(&[]))));
}

#[test]
fn the_agents_are_asked_for_a_page_however_many_there_are_and_a_name_is_typed_for_the_rest() {
    for (count, is_asked_for) in [(3, false), (PAGE, false), (50, true), (500, true)] {
        let mut cx = among_many(count, None);
        asks_whom(&cx, "agent 100");
        opens_the_agents(&mut cx);
        assert_eq!(agents_asked(&cx), 1, "{count} agents");
        cx.simulate_input("quickchat-agent-search", "agent 102");
        cx.run_until_parked();
        assert!(cx.find("quickchat-agent-102").is_some(), "{count} agents");
        assert!(cx.find("quickchat-agent-101").is_none(), "{count} agents");
        let asked = 1 + usize::from(is_asked_for);
        assert_eq!(agents_asked(&cx), asked, "{count} agents");
    }
}

#[test]
fn a_typed_name_finds_an_agent_past_the_first_page_and_it_is_asked() {
    let mut cx = among_many(50, None);
    opens_the_agents(&mut cx);
    assert!(cx.find("quickchat-agent-100").is_some());
    assert!(cx.find("quickchat-agent-149").is_none());
    cx.simulate_input("quickchat-agent-search", "agent 149");
    cx.run_until_parked();
    assert!(cx.find("quickchat-agent-100").is_none());
    cx.simulate_click("quickchat-agent-149");
    cx.run_until_parked();
    asks_whom(&cx, "agent 149");
    opens_the_agents(&mut cx);
    assert!(cx.find("quickchat-agent-149").is_some(), "the one picked");
    assert!(cx.find("quickchat-agent-100").is_some(), "and the first");
    cx.simulate_input("quickchat-agent-search", "nobody");
    cx.run_until_parked();
    assert!(cx.find("quickchat-agent-149").is_none(), "{:?}", cx.texts());
    assert!(cx.has_text("Nothing matches"), "{:?}", cx.texts());
}

#[test]
fn a_kept_agent_past_the_first_page_is_asked_about_by_its_number() {
    for count in [50, 500] {
        let cx = among_many(count, Some(149));
        asks_whom(&cx, "agent 149");
        assert_eq!(agents_asked(&cx), 2, "{count} agents");
    }
    let cx = among_many(50, Some(999));
    asks_whom(&cx, "agent 100");
}

#[test]
fn one_agent_alone_is_named_and_offers_no_choice() {
    let held: Held = Rc::new(RefCell::new(Vec::new()));
    let cx = routed_as(&held, "", &[(TECH, "tech")], None);
    asks_whom(&cx, "tech");
    let chip = cx.interactivity("quickchat-agent");
    assert_eq!(chip.role, Some(Role::Label), "a press on it opens nothing");
}

#[test]
fn a_long_name_gives_way_to_the_question_and_a_short_one_stands_whole() {
    let long = "the-reviewer-of-everything-we-build";
    let stands = |listed: &[(u64, &str)], touch: bool, width: f32| {
        let mut cx = routed_beside(
            &Held::default(),
            "",
            listed,
            &previous_question(TestAppContext::new()),
        );
        cx.simulate_touch(touch);
        cx.run_until_parked();
        laid(cx.node("quickchat-asking"), cx.styles(), width)
    };
    for (touch, width) in [(true, 296.), (false, 380.)] {
        for listed in [&[(TECH, long)][..], &[(TECH, long), (17, "chief")]] {
            let mut cx = routed_as(&Held::default(), "", listed, None);
            cx.simulate_touch(touch);
            cx.run_until_parked();
            let fresh = laid(cx.node("quickchat-asking"), cx.styles(), width);
            let open = fresh
                .place("quickchat-begin")
                .expect("the way into the talk");
            assert!(open.right <= width, "touch {touch}: {open:?}");
            let field = stands(listed, touch, width);
            let words = field.place("quickchat-draft").expect("it is written in");
            assert!(words.width() >= 15. * LETTER, "touch {touch}: {words:?}");
            let send = field.place("quickchat-send").expect("it is sent");
            assert!(send.right <= width, "touch {touch}: {send:?}");
            assert_eq!(send.width(), send.height(), "touch {touch}");
        }
        let field = stands(&[(TECH, "tech"), (17, "chief")], touch, width);
        let said = field.said();
        let name = said.iter().find(|said| said.says == "tech");
        let name = name.expect("it says whom it asks");
        assert!(name.within.width() >= name.whole, "touch {touch}: {name:?}");
    }
}

#[test]
fn a_long_question_scrolls_in_its_field() {
    let cx = recovering(&Held::default(), "");
    let tallest = cx.style("quickchat-draft").max_size.height;
    assert!(tallest.is_some(), "it would grow over the screen");
}

#[test]
fn with_no_agent_to_ask_or_a_refused_list_nothing_is_sent() {
    let held: Held = Rc::new(RefCell::new(Vec::new()));
    let cx = TestAppContext::new();
    cx.host().fills(agents_trait::NAME, Some(RUNS_AGENTS));
    let mut cx = routed_in(cx, &held, "", &[], |cx| {
        cx.open::<Quickchats>();
    });
    assert!(
        cx.has_text(say!(no_agent_answers_you_here)),
        "{:?}",
        cx.texts()
    );
    assert!(cx.find("quickchat-agent").is_none());
    cx.simulate_click("quickchat-agents-open");
    let agents = "duck://example-0a1b2c3d/@acme/crew/agents";
    assert_eq!(cx.host().visited(LinkPlace::Here), [agents]);
    assert!(cx.find("quickchat-draft").is_none(), "nobody would read it");

    let mut cx = TestAppContext::new();
    named(&cx);
    cx.host()
        .refuse::<Asked<agents_trait::Asked>>("not_found", "nobody runs agents here");
    put(&cx, None);
    cx.host().handle::<StoreGet>(|_| Ok(None));
    let read = held.clone();
    cx.host()
        .handle::<Asked<quickchat::Quickchat>>(move |query| answer(&read, query));
    cx.open::<Quickchats>();
    cx.run_until_parked();
    cx.host().stream::<WatchOverAll>().send(OverAll::Nowhere);
    cx.host().stream::<HostSession>().send(Session {
        account: Some(ORTHORY),
        chain_id: "example#0a1b2c3d".into(),
        ..Session::default()
    });
    cx.host().stream::<HostRoute>().send(String::new());
    cx.run_until_parked();
    assert!(cx.has_text("nobody runs agents here"), "{:?}", cx.texts());
    assert!(cx.find("quickchat-draft").is_none());
    let send = cx.interactivity("quickchat-begin");
    assert_eq!(send.aria.disabled, Some(true));
}

#[test]
fn under_a_finger_the_history_holds_the_composer_and_an_open_quickchat_goes_back_to_it() {
    let held: Held = Rc::new(RefCell::new(vec![quickchat(7, Some("Slow release build"))]));
    let mut cx = routed(&held, "");
    cx.simulate_touch(true);
    cx.run_until_parked();
    assert!(cx.has_text("Slow release build"), "{:?}", cx.texts());
    asks_whom(&cx, "tech");
    cx.simulate_click("quickchat-row-7");
    cx.run_until_parked();
    assert!(cx.has_text("with tech"), "{:?}", cx.texts());
    let title_row = "quickchat-open-title";
    assert!(
        cx.find(title_row).is_some(),
        "the phone's own controls sit beside a title row"
    );
    assert!(
        cx.find("quickchat-title").is_some(),
        "it is renamed from there"
    );
    cx.simulate_click("quickchat-open-back");
    cx.run_until_parked();
    assert_eq!(
        cx.host()
            .requests::<HostShowing>()
            .last()
            .map(String::as_str),
        Some("")
    );
}

#[test]
fn under_a_finger_a_quickchat_a_link_opened_shows_the_way_to_the_list() {
    let held: Held = Rc::new(RefCell::new(vec![quickchat(7, Some("Slow release build"))]));
    let mut cx = routed(&held, "7");
    cx.simulate_touch(true);
    cx.run_until_parked();
    assert!(cx.find("quickchat-row-7").is_none());
    cx.simulate_click("quickchat-open-list");
    cx.run_until_parked();
    let steps = cx.host().requests::<view::methods::HostNavigate>();
    let list = view::methods::Navigation::Visit(Vec::new());
    assert_eq!(steps.last(), Some(&list), "a visit of its own");
    cx.simulate_click("quickchat-row-7");
    cx.run_until_parked();
    assert!(cx.find("quickchat-open-back").is_some());
    assert!(cx.find("quickchat-open-list").is_none(), "Back leads there");
}

fn talk_given(cx: &TestAppContext) -> conversation::frame::Given {
    let talk = cx.node("quickchat-talk");
    let view::wire::Node::Embed {
        given, body: true, ..
    } = talk
    else {
        panic!("the conversation is no embed: {talk:?}");
    };
    conversation::frame::decode(given).expect("the conversation is handed a given")
}

#[test]
fn an_open_quickchat_says_who_answers_only_once_the_name_is_read() {
    let held: Held = Rc::new(RefCell::new(vec![quickchat(7, Some("Slow release build"))]));
    let mut cx = routed_in(TestAppContext::new(), &held, "7", &[(TECH, "tech")], |cx| {
        cx.host().never::<Asked<identity_role::Contract>>();
        cx.open::<Quickchats>();
    });
    assert!(cx.has_text("Slow release build"), "{:?}", cx.texts());
    let says_who = |cx: &TestAppContext| cx.texts().iter().any(|said| said.starts_with("with "));
    assert!(!says_who(&cx), "{:?}", cx.texts());
    named(&cx);
    cx.host().answer_held::<Asked<identity_role::Contract>>();
    cx.run_until_parked();
    assert!(cx.has_text("with tech"), "{:?}", cx.texts());
}

#[test]
fn the_conversation_asks_for_a_message_to_the_agent_and_names_nobody_before_the_name_is_read() {
    let held: Held = Rc::new(RefCell::new(vec![quickchat(7, Some("Slow release build"))]));
    let mut cx = routed_in(TestAppContext::new(), &held, "7", &[(TECH, "tech")], |cx| {
        cx.host().never::<Asked<identity_role::Contract>>();
        cx.open::<Quickchats>();
    });
    assert_eq!(talk_given(&cx).writes_to.as_deref(), Some(""));
    named(&cx);
    cx.host().answer_held::<Asked<identity_role::Contract>>();
    cx.run_until_parked();
    assert_eq!(talk_given(&cx).writes_to.as_deref(), Some("tech"));
}

#[test]
fn the_talk_has_the_room_below_the_title_without_a_bounds_event() {
    let held: Held = Rc::new(RefCell::new(vec![quickchat(7, Some("Slow release build"))]));
    for (width, height) in [(1168., 864.), (1280., 768.), (420., 300.)] {
        let mut cx = TestAppContext::new();
        cx.simulate_resize(width, height);
        let mut cx = routed_in(cx, &held, "7", &[(TECH, "tech")], |cx| {
            cx.open::<Quickchats>();
        });
        let top = |cx: &TestAppContext| {
            let view::wire::Node::Embed { fits, .. } = cx.node("quickchat-talk") else {
                panic!("the conversation is an embed");
            };
            assert!(*fits);
            let cap = cx.style("quickchat-talk").max_size.height;
            assert_eq!(view::testing::drawn_px(cap), Some(height));
            let drawn = view::testing::laid::laid_within(cx.root(), cx.styles(), (width, height));
            let talk = drawn.place("quickchat-talk").unwrap();
            assert_eq!(talk.bottom, height);
            talk.top
        };
        let before = top(&cx);
        cx.simulate_click("quickchat-title");
        cx.run_until_parked();
        assert!(top(&cx) > before);
        cx.simulate_click("quickchat-rename-cancel");
        cx.run_until_parked();
        assert_eq!(top(&cx), before);
    }
}

fn stands_under(cx: &TestAppContext, title: &str) {
    assert!(cx.has_text("with tech"), "{:?}", cx.texts());
    assert!(cx.find("quickchat-reading").is_none(), "{:?}", cx.reading());
    assert!(cx.find("quickchat-talk").is_some(), "{:?}", cx.texts());
    let titles = cx.host().requests::<HostTitle>();
    assert_eq!(titles.last().map(String::as_str), Some(title));
}

#[test]
fn a_quickchat_opened_from_the_list_stands_under_its_title_while_it_is_read_again() {
    for touch in [false, true] {
        let held: Held = Rc::new(RefCell::new(vec![quickchat(7, Some("Slow release build"))]));
        let mut cx = routed(&held, "");
        cx.simulate_touch(touch);
        cx.run_until_parked();
        cx.host().never::<Asked<quickchat::Quickchat>>();
        cx.simulate_click("quickchat-row-7");
        cx.run_until_parked();
        stands_under(&cx, "Slow release build");
        assert!(!talk_given(&cx).compose, "opened to be read");
    }
}

#[test]
fn a_question_just_asked_stands_under_its_first_line_while_its_quickchat_is_read() {
    for touch in [false, true] {
        let held: Held = Rc::new(RefCell::new(Vec::new()));
        let mut cx = recovering(&held, "");
        cx.simulate_touch(touch);
        cx.run_until_parked();
        cx.host()
            .handle::<HostRandom>(|bytes| Ok(vec![1; bytes as usize]));
        cx.host()
            .handle::<Submit<questions_trait::Asked>>(|_| Ok(opens(9)));
        cx.host().never::<Asked<quickchat::Quickchat>>();
        cx.simulate_input("quickchat-draft", "why is it slow?");
        sends(&mut cx);
        stands_under(&cx, "why is it slow?");
        assert!(talk_given(&cx).compose, "written on where it was asked");
    }
}

#[test]
fn a_routed_quickchat_shows_its_title_and_agent_and_names_the_pane() {
    let held: Held = Rc::new(RefCell::new(vec![quickchat(7, None)]));
    let mut cx = routed(&held, "7");
    assert!(cx.has_text("with tech"), "{:?}", cx.texts());
    let titles = cx.host().requests::<HostTitle>();
    let known = [Quickchats::NAME, "", quickchat_contract::UNTITLED];
    let is_known = |title: &String| known.contains(&title.as_str());
    let (last, before) = titles.split_last().expect("the pane is named");
    assert_eq!(*last, words::quickchat_with("tech"));
    assert!(before.iter().all(is_known), "{before:?}");
    assert!(talk_given(&cx).story, "told as a story");
    assert!(!talk_given(&cx).in_a_card);
    held.borrow_mut()[0] = quickchat(7, Some("Slow release build"));
    block(&mut cx);
    assert!(cx.has_text("Slow release build"), "{:?}", cx.texts());
    assert_eq!(
        cx.host().requests::<HostTitle>().last().map(String::as_str),
        Some("Slow release build")
    );
}

#[test]
fn in_a_links_card_it_shows_its_conversation_alone_and_nothing_before_the_host_says_so() {
    for (width, height, touch) in [(342., 281., true), (760., 300., false)] {
        for held in [vec![quickchat(7, Some("Slow release build"))], Vec::new()] {
            let is_there = !held.is_empty();
            let held: Held = Rc::new(RefCell::new(held));
            let mut cx = TestAppContext::new();
            let _ = cx.host().stream::<view::methods::FramingGiven>();
            cx.simulate_resize(width, height);
            let mut cx = routed_in(cx, &held, "7", &[(TECH, "tech")], |cx| {
                cx.open::<Quickchats>();
                cx.simulate_touch(touch);
            });
            assert!(cx.root().children().is_empty(), "{:?}", cx.texts());
            let given = view::Given {
                inline: true,
                titled: true,
                ..Default::default()
            };
            cx.host()
                .stream::<view::methods::FramingGiven>()
                .send(view::methods::Framing {
                    given: given.to_bytes(),
                    ..Default::default()
                });
            cx.run_until_parked();
            for part in [
                "quickchat-title",
                "quickchat-open",
                "quickchats",
                "quickchat-rename",
            ] {
                assert!(cx.find(part).is_none(), "{part} at {width}");
            }
            assert!(cx.back_handler().is_none(), "nothing leads back out of it");
            if !is_there {
                assert!(cx.has_text(say!(no_such_quickchat)), "{:?}", cx.texts());
                continue;
            }
            assert_eq!(cx.texts(), Vec::<String>::new(), "the card says its title");
            let given = talk_given(&cx);
            assert!(given.in_a_card & given.inline & given.story, "{given:?}");
            let view::wire::Node::Embed { fits, .. } = cx.node("quickchat-talk") else {
                panic!("the conversation is an embed");
            };
            assert!(*fits, "it is as tall as it is");
        }
    }
}

#[test]
fn the_title_renames_in_place_and_cancel_leaves_it() {
    let held: Held = Rc::new(RefCell::new(vec![quickchat(7, Some("Slow release build"))]));
    let mut cx = routed(&held, "7");
    cx.host()
        .handle::<Submit<quickchat::Quickchat>>(|_| Ok(view::testing::applied(Vec::new())));
    cx.simulate_click("quickchat-title");
    cx.run_until_parked();
    cx.simulate_click("quickchat-rename-cancel");
    cx.run_until_parked();
    assert!(
        cx.host()
            .requests::<Submit<quickchat::Quickchat>>()
            .is_empty()
    );
    cx.simulate_click("quickchat-title");
    cx.run_until_parked();
    cx.simulate_input("quickchat-name", "");
    let save = |cx: &TestAppContext| cx.interactivity("quickchat-rename-save").aria.disabled;
    assert_eq!(save(&cx), Some(true), "a quickchat keeps a name");
    cx.simulate_input("quickchat-name", "Build cache");
    cx.simulate_click("quickchat-rename-save");
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<Submit<quickchat::Quickchat>>(),
        [quickchat::Op::Retitle {
            quickchat: 7,
            title: "Build cache".into(),
        }]
    );
}

fn has_keys(cx: &TestAppContext, key: &str) -> bool {
    cx.focused().and_then(|node| node.key()) == Some(key)
}

fn told(cx: &TestAppContext) -> Option<&str> {
    let told = cx.find("results")?.children().first()?;
    told.interactivity()?.aria.label.as_deref()
}

#[test]
fn the_arrows_walk_the_list_and_enter_opens_a_quickchat() {
    let held = two_named();
    let mut cx = routed(&held, "");
    let list = "quickchat-rows";
    let is_at = |cx: &TestAppContext, row: &str| cx.interactivity(row).aria.active_descendant;
    assert!(is_at(&cx, "quickchat-row-8"), "the newest");
    cx.simulate_focus(list);
    cx.simulate_key_down(list, "down");
    cx.run_until_parked();
    assert!(is_at(&cx, "quickchat-row-7"));
    let row = cx.interactivity("quickchat-row-7");
    assert_eq!(row.role, Some(Role::ListBoxOption));
    cx.simulate_key_down(list, "enter");
    cx.run_until_parked();
    assert_eq!(
        cx.host()
            .requests::<HostShowing>()
            .last()
            .map(String::as_str),
        Some("7")
    );
}

#[test]
fn the_title_is_read_with_its_name_and_renamed_by_keys() {
    let held: Held = Rc::new(RefCell::new(vec![quickchat(7, Some("Slow release build"))]));
    let mut cx = routed(&held, "7");
    cx.host()
        .handle::<Submit<quickchat::Quickchat>>(|_| Ok(view::testing::applied(Vec::new())));
    assert_eq!(
        cx.interactivity("quickchat-title").aria.label.as_deref(),
        Some("Rename this quickchat")
    );
    cx.simulate_click("quickchat-title");
    cx.run_until_parked();
    assert!(has_keys(&cx, "quickchat-name"));
    cx.simulate_key_down("quickchat-name", "escape");
    cx.run_until_parked();
    assert!(cx.find("quickchat-name").is_none());
    assert!(has_keys(&cx, "quickchat-title"));
    cx.simulate_click("quickchat-title");
    cx.run_until_parked();
    cx.simulate_input("quickchat-name", "Build cache");
    cx.simulate_submit("quickchat-name");
    cx.run_until_parked();
    assert_eq!(told(&cx), Some("Renamed to Build cache"));
}

#[test]
fn the_agents_to_ask_take_the_keys_and_give_them_to_the_button_that_opens_the_talk() {
    let held: Held = Rc::new(RefCell::new(Vec::new()));
    let mut cx = routed(&held, "");
    opens_the_agents(&mut cx);
    assert!(has_keys(&cx, "quickchat-agent-search"));
    cx.simulate_field_key("quickchat-agent-search", "escape");
    cx.run_until_parked();
    assert!(cx.find("quickchat-agent-21").is_none());
    assert!(has_keys(&cx, "quickchat-begin"));
    opens_the_agents(&mut cx);
    cx.simulate_click("quickchat-agent-17");
    cx.run_until_parked();
    assert!(has_keys(&cx, "quickchat-begin"));
}

#[test]
fn enter_on_a_name_left_as_it_was_sends_nothing() {
    let held: Held = Rc::new(RefCell::new(vec![
        quickchat(7, None),
        quickchat(8, Some("Slow release build")),
    ]));
    for route in ["7", "8"] {
        let mut cx = routed(&held, route);
        cx.simulate_click("quickchat-title");
        cx.run_until_parked();
        cx.simulate_submit("quickchat-name");
        cx.run_until_parked();
        let sent = cx.host().requests::<Submit<quickchat::Quickchat>>();
        assert!(sent.is_empty(), "quickchat {route} sent {sent:?}");
    }
}

#[test]
fn a_name_left_as_it_opened_keeps_the_agents_new_one() {
    let held: Held = Rc::new(RefCell::new(vec![quickchat(7, Some("Slow release build"))]));
    let mut cx = routed(&held, "7");
    cx.simulate_click("quickchat-title");
    cx.run_until_parked();
    held.borrow_mut()[0] = quickchat(7, Some("Release build cache"));
    block(&mut cx);
    let typed = cx.field_text("quickchat-name");
    assert_eq!(typed.as_deref(), Some("Slow release build"));
    cx.simulate_submit("quickchat-name");
    cx.run_until_parked();
    let sent = cx.host().requests::<Submit<quickchat::Quickchat>>();
    assert!(sent.is_empty(), "{sent:?}");
    assert!(cx.has_text("Release build cache"), "{:?}", cx.texts());
}

#[test]
fn a_refused_rename_says_why_where_it_was_typed() {
    let held: Held = Rc::new(RefCell::new(vec![quickchat(7, Some("Slow release build"))]));
    let mut cx = routed(&held, "7");
    cx.host().refuse::<Submit<quickchat::Quickchat>>(
        "wrong_state",
        "the person who opened quickchat 7 named it: only they rename it now",
    );
    cx.simulate_click("quickchat-title");
    cx.run_until_parked();
    cx.simulate_input("quickchat-name", "Something else");
    cx.simulate_submit("quickchat-name");
    cx.run_until_parked();
    let says_why = |cx: &TestAppContext| {
        let texts = cx.texts();
        (texts.iter()).any(|text| text.ends_with("only they rename it now"))
    };
    assert!(says_why(&cx), "{:?}", cx.texts());
    assert!(cx.lies_over_content("quickchat-refused"));
    cx.simulate_click("quickchat-refused-dismiss");
    cx.run_until_parked();
    assert!(!says_why(&cx), "{:?}", cx.texts());
    cx.simulate_submit("quickchat-name");
    cx.run_until_parked();
    assert!(says_why(&cx), "{:?}", cx.texts());
    cx.simulate_seconds(15);
    assert!(!says_why(&cx), "{:?}", cx.texts());
    let typed = cx.field_text("quickchat-name");
    assert_eq!(typed.as_deref(), Some("Something else"), "it is typed on");
}

fn elsewhere(cx: TestAppContext, held: &Held, route: &str) -> TestAppContext {
    let listed = [(TECH, "tech")];
    routed_where(OverAll::Elsewhere, cx, held, route, &listed, |cx| {
        cx.open::<Quickchats>();
    })
}

#[test]
fn a_day_of_the_history_is_named_by_the_networks_time() {
    let mut cx = routed(&two_named(), "");
    let day = 86_400_000;
    let named = |cx: &TestAppContext| [say!(today), say!(yesterday)].map(|name| cx.has_text(name));
    assert_eq!(named(&cx), [false, false], "{:?}", cx.texts());
    for (time, are) in [
        (day / 2, [true, false]),
        (day * 3 / 2, [false, true]),
        (day * 5 / 2, [false, false]),
    ] {
        cx.host().stream::<ChainHeads>().send(Head {
            time,
            ..Head::default()
        });
        cx.run_until_parked();
        assert_eq!(named(&cx), are, "at {time}: {:?}", cx.texts());
    }
}

#[test]
fn an_app_with_no_place_for_a_circle_asks_here_and_is_not_called_older() {
    use view::methods::{self, HostMethods, Hosted, Method as _};
    let mut cx = TestAppContext::new();
    let listed = (methods::ALL.iter()).filter(|kind| **kind != WatchOverAll::KIND);
    let hosted = Hosted {
        level: view::wire::OVER_ALL_LEVEL - 1,
        kinds: listed.map(|kind| (*kind).to_owned()).collect(),
    };
    cx.host().refuse_unlisted(&hosted);
    cx.host()
        .handle::<HostMethods>(move |()| Ok(hosted.clone()));
    answers(&cx, &two_named(), &[(TECH, "tech")]);
    cx.open::<Quickchats>();
    cx.run_until_parked();
    comes_to(&mut cx, "");
    assert!(cx.find("quickchat-begin").is_some(), "{:?}", cx.texts());
    assert!(cx.host().requests::<WatchOverAll>().is_empty());
    assert!(cx.find("older-host").is_none(), "{:?}", cx.texts());
}

#[test]
fn where_a_circle_stands_the_history_asks_nothing_and_a_press_opens_the_talk_in_it() {
    let held = two_named();
    let mut cx = elsewhere(TestAppContext::new(), &held, "");
    assert!(cx.find("quickchat-draft").is_none());
    assert!(cx.find("quickchat-circle-is-hidden").is_none());
    let asked = cx.host().requests::<Asked<agents_trait::Asked>>();
    assert!(asked.is_empty(), "nobody is asked for here: {asked:?}");
    cx.simulate_click("quickchat-row-7");
    cx.run_until_parked();
    let link = "duck://example-0a1b2c3d/@ducktape-industries/quickchat/7";
    assert_eq!(cx.host().visited(LinkPlace::Here), [link]);
    assert!(cx.find("quickchat-open").is_none(), "it stays on the list");
}

fn hit(quickchat: u64, seq: u64, text: &str) -> messaging_trait::Message {
    messaging_trait::Message {
        at: messaging_trait::Address::of(quickchat::resource(quickchat::PROGRAM, quickchat)),
        seq,
        blocks: messaging_trait::parse_message(text),
        ..messaging_trait::Message::by(messaging_trait::Principal::Account(TECH))
    }
}

#[test]
fn a_search_lists_each_quickchat_once_by_what_was_said_and_none_kept_off_the_list() {
    let held = two_named();
    let mut kept_off = quickchat(9, Some("Tidying"));
    kept_off.opener = EDDY;
    held.borrow_mut().push(kept_off);
    let mut cx = elsewhere(TestAppContext::new(), &held, "");
    cx.host()
        .handle::<Asked<messaging_trait::Asked>>(|query| match query {
            messaging_trait::Query::Messages { at, mut page, .. } => {
                let rows = match at.resource.id.as_str() {
                    "7" => {
                        let mut deleted = hit(7, 8, "the build was cancelled");
                        deleted.deleted = true;
                        page.limit = Some(2);
                        vec![
                            deleted,
                            hit(7, 7, "the release is ready"),
                            hit(7, 6, "The build cache was cold"),
                            hit(7, 2, "a build"),
                        ]
                    }
                    "8" => vec![hit(8, 1, "Build it")],
                    id => panic!("asked for a talk not on the reader's list: {id}"),
                };
                Ok(messaging_trait::Reply::Messages(page_of(rows, page)))
            }
            other => Ok(said_in_the_clear(&other)
                .unwrap_or_else(|| panic!("unexpected conversations query: {other:?}"))),
        });
    cx.simulate_input("quickchat-search", " Build ");
    cx.run_until_parked();
    for said in ["Slow release build", "…build cache was cold", "Build it"] {
        assert!(cx.has_text(said), "{said}: {:?}", cx.texts());
    }
    for said in ["…build", "…build is tidy", "Tidying"] {
        assert!(!cx.has_text(said), "{said}: {:?}", cx.texts());
    }
    cx.simulate_input("quickchat-search", "build cac");
    cx.run_until_parked();
    assert!(cx.find("quickchat-row-7").is_some());
    assert!(
        cx.find("quickchat-row-8").is_none(),
        "only its title matches"
    );
    cx.simulate_input("quickchat-search", "cancelled");
    cx.run_until_parked();
    assert!(cx.has_text(say!(nothing_found)), "a deleted message");
    cx.simulate_input("quickchat-search", "nowhere");
    cx.run_until_parked();
    assert!(cx.has_text(say!(nothing_found)), "{:?}", cx.texts());
    cx.simulate_input("quickchat-search", "");
    cx.run_until_parked();
    assert!(cx.has_text("Build cache"), "{:?}", cx.texts());
}

fn two_named() -> Held {
    Rc::new(RefCell::new(vec![
        quickchat(7, Some("Slow release build")),
        quickchat(8, Some("Build cache")),
    ]))
}

fn renamed_and_left(held: &Held) -> TestAppContext {
    let mut cx = routed(held, "7");
    cx.host().never::<Submit<quickchat::Quickchat>>();
    cx.simulate_click("quickchat-title");
    cx.run_until_parked();
    cx.simulate_input("quickchat-name", "Slow builds");
    cx.simulate_submit("quickchat-name");
    cx.run_until_parked();
    cx.host().stream::<HostRoute>().send("8".into());
    cx.run_until_parked();
    cx
}

fn retitle(quickchat: u64, title: &str) -> quickchat::Op {
    let title = title.into();
    quickchat::Op::Retitle { quickchat, title }
}

#[test]
fn a_rename_answered_late_ends_for_the_quickchat_it_named_and_no_other() {
    let held = two_named();
    let mut cx = renamed_and_left(&held);
    cx.simulate_click("quickchat-title");
    cx.run_until_parked();
    cx.simulate_input("quickchat-name", "Cache misses");
    cx.run_until_parked();
    cx.host()
        .handle::<Submit<quickchat::Quickchat>>(|_| Ok(view::testing::applied(Vec::new())));
    cx.host().answer_held::<Submit<quickchat::Quickchat>>();
    cx.run_until_parked();
    let typed = cx.field_text("quickchat-name");
    assert_eq!(typed.as_deref(), Some("Cache misses"), "the box stays open");
    cx.simulate_submit("quickchat-name");
    cx.run_until_parked();
    assert_eq!(
        told_quickchat(&cx),
        [retitle(7, "Slow builds"), retitle(8, "Cache misses")]
    );
    assert_eq!(cx.field_text("quickchat-name"), None, "and ends as its own");
}

#[test]
fn a_second_name_goes_while_the_first_quickchats_is_still_out() {
    let held = two_named();
    let mut cx = renamed_and_left(&held);
    cx.simulate_click("quickchat-title");
    cx.run_until_parked();
    cx.simulate_input("quickchat-name", "Cache misses");
    cx.simulate_submit("quickchat-name");
    cx.run_until_parked();
    assert_eq!(
        told_quickchat(&cx),
        [retitle(7, "Slow builds"), retitle(8, "Cache misses")]
    );
}

#[test]
fn a_rename_refused_once_its_box_was_left_keeps_the_name_until_it_is_put_away() {
    let held = two_named();
    let mut cx = renamed_and_left(&held);
    let why = "the person who opened quickchat 7 named it: only they rename it now";
    cx.host()
        .refuse::<Submit<quickchat::Quickchat>>("wrong_state", why);
    cx.host().answer_held::<Submit<quickchat::Quickchat>>();
    cx.run_until_parked();
    let named = words::not_renamed("Slow builds", "");
    let says_which = |cx: &TestAppContext| {
        let texts = cx.texts();
        (texts.iter()).any(|text| text.starts_with(&named) && text.ends_with(why))
    };
    assert!(says_which(&cx), "{:?}", cx.texts());
    cx.simulate_seconds(15);
    assert!(says_which(&cx), "nothing else holds it: {:?}", cx.texts());
    cx.simulate_click("quickchat-refused-dismiss");
    cx.run_until_parked();
    assert!(!says_which(&cx), "{:?}", cx.texts());
}

#[test]
fn a_question_answered_once_another_quickchat_is_open_takes_nobody_out_of_it() {
    let held = two_named();
    let mut cx = recovering(&held, "");
    cx.host()
        .handle::<HostRandom>(|bytes| Ok(vec![1; bytes as usize]));
    cx.host().never::<Submit<questions_trait::Asked>>();
    cx.simulate_input("quickchat-draft", "why is it slow?");
    sends(&mut cx);
    cx.simulate_click("quickchat-row-7");
    cx.run_until_parked();
    cx.host()
        .handle::<Submit<questions_trait::Asked>>(|_| Ok(opens(9)));
    cx.host().answer_held::<Submit<questions_trait::Asked>>();
    cx.run_until_parked();
    assert_eq!(
        (cx.host().requests::<HostShowing>().last()).map(String::as_str),
        Some("7")
    );
}

#[test]
fn with_no_account_here_the_page_says_why_and_asks_nothing() {
    let cx = &mut TestAppContext::new();
    cx.open::<Quickchats>();
    cx.run_until_parked();
    cx.host().stream::<WatchOverAll>().send(OverAll::Nowhere);
    let key = cx.host().stream::<WatchKey>();
    key.send(KeyState::Opening);
    cx.host().stream::<HostSession>().send(seated(None));
    cx.host().stream::<HostRoute>().send(String::new());
    cx.run_until_parked();
    assert!(cx.is_reading(say!(reading)), "{:?}", cx.texts());
    let locked = "This device's key is locked";
    let none = "No account on this network";
    let cases = [
        (KeyState::Locked, locked),
        (KeyState::Password, locked),
        (
            KeyState::Failed("no keychain".into()),
            "This device's key could not be opened",
        ),
        (KeyState::Open("0102".into()), none),
    ];
    for (state, says) in cases {
        key.send(state.clone());
        cx.run_until_parked();
        assert!(cx.find("quickchat-account").is_some(), "{state:?}");
        assert!(cx.has_text(says), "{state:?}: {:?}", cx.texts());
        assert!(!cx.is_reading(say!(reading)), "{state:?}: {:?}", cx.texts());
        for part in ["quickchat-begin", "quickchat-search"] {
            assert!(cx.find(part).is_none(), "{state:?}: {part}");
        }
    }
    key.send(KeyState::Locked);
    cx.run_until_parked();
    cx.simulate_click("quickchat-account");
    assert_eq!(cx.host().requests::<HostShow>(), [Place::Account]);
    key.send(KeyState::Absent);
    cx.run_until_parked();
    assert!(cx.has_text(none), "{:?}", cx.texts());
    for part in ["quickchat-begin", "quickchat-search", "quickchat-account"] {
        assert!(cx.find(part).is_none(), "{part}: no key opens here at all");
    }
}

fn seated(account: Option<u64>) -> Session {
    Session {
        account,
        chain_id: "example#0a1b2c3d".into(),
        ..Session::default()
    }
}

#[test]
fn a_name_half_given_waits_while_no_account_is_told_and_goes_with_another_account() {
    let held = two_named();
    let mut cx = routed(&held, "7");
    cx.simulate_click("quickchat-title");
    cx.run_until_parked();
    cx.simulate_input("quickchat-name", "Slow builds");
    cx.run_until_parked();
    let sessions = cx.host().stream::<HostSession>();
    sessions.send(seated(None));
    cx.run_until_parked();
    sessions.send(seated(Some(ORTHORY)));
    cx.run_until_parked();
    let typed = cx.field_text("quickchat-name");
    assert_eq!(typed.as_deref(), Some("Slow builds"));
    nobody_answers(&cx);
    sessions.send(seated(Some(EDDY)));
    cx.run_until_parked();
    assert_eq!(cx.field_text("quickchat-name"), None);
}

#[test]
fn a_name_half_given_and_saved_is_there_again_for_its_account_alone() {
    let held = two_named();
    let mut old = routed(&held, "7");
    old.simulate_click("quickchat-title");
    old.run_until_parked();
    old.simulate_input("quickchat-name", "Slow builds");
    old.run_until_parked();
    let kept = old.snapshot().expect("the view is saved");
    for (account, typed) in [(ORTHORY, Some("Slow builds")), (EDDY, None)] {
        let mut cx = TestAppContext::new();
        named(&cx);
        nobody_answers(&cx);
        put(&cx, None);
        let read = held.clone();
        cx.host()
            .handle::<Asked<quickchat::Quickchat>>(move |query| answer(&read, query));
        cx.restore::<Quickchats>(&kept).expect("the view is back");
        cx.run_until_parked();
        cx.host().stream::<WatchOverAll>().send(OverAll::Nowhere);
        cx.host()
            .stream::<HostSession>()
            .send(seated(Some(account)));
        cx.host().stream::<HostRoute>().send("7".into());
        cx.run_until_parked();
        assert_eq!(cx.field_text("quickchat-name").as_deref(), typed);
    }
}

#[test]
fn a_question_posted_while_no_account_is_told_is_out_of_its_box_and_open() {
    let held: Held = Rc::default();
    let mut cx = recovering(&held, "");
    cx.host()
        .handle::<HostRandom>(|bytes| Ok(vec![1; bytes as usize]));
    cx.host().never::<Submit<questions_trait::Asked>>();
    cx.simulate_input("quickchat-draft", "why is it slow?");
    sends(&mut cx);
    let sessions = cx.host().stream::<HostSession>();
    sessions.send(seated(None));
    cx.run_until_parked();
    held.borrow_mut()
        .push(quickchat(9, Some("why is it slow?")));
    cx.host()
        .handle::<Submit<questions_trait::Asked>>(|_| Ok(opens(9)));
    cx.host().answer_held::<Submit<questions_trait::Asked>>();
    cx.run_until_parked();
    sessions.send(seated(Some(ORTHORY)));
    cx.run_until_parked();
    assert_eq!(
        (cx.host().requests::<HostShowing>().last()).map(String::as_str),
        Some("9")
    );
    cx.simulate_click("quickchat-open-back");
    cx.run_until_parked();
    assert!(cx.find("quickchat-draft").is_none());
    assert!(cx.find("quickchat-begin").is_some());
}

#[test]
fn an_agents_name_and_the_agents_to_ask_refused_once_come_as_their_program_moves() {
    let held = two_named();
    let answers = Rc::new(Cell::new(false));
    let not_now = || view::prelude::Error::new("wrong_state", "not now");
    let mut cx = TestAppContext::new();
    let read = held.clone();
    cx.host()
        .handle::<Asked<quickchat::Quickchat>>(move |query| answer(&read, query));
    let may = answers.clone();
    let people = |account| format!("person {account}");
    cx.host()
        .handle::<Asked<identity_role::Contract>>(move |query| match may.get() {
            true => identity_role::mock::people(people, &query).ok_or_else(not_now),
            false => Err(not_now()),
        });
    let may = answers.clone();
    cx.host()
        .handle::<Asked<agents_trait::Asked>>(move |_| match may.get() {
            true => Ok(agents_trait::Reply::Askable(askable(&[(TECH, "tech")]))),
            false => Err(not_now()),
        });
    put(&cx, None);
    cx.host().handle::<StoreGet>(|_| Ok(None));
    cx.open::<Quickchats>();
    cx.run_until_parked();
    cx.host().stream::<WatchOverAll>().send(OverAll::Nowhere);
    cx.host().stream::<HostSession>().send(Session {
        account: Some(ORTHORY),
        chain_id: "example#0a1b2c3d".into(),
        ..Session::default()
    });
    cx.host().stream::<HostRoute>().send("7".into());
    cx.run_until_parked();
    assert!(cx.has_text("with account 21"), "{:?}", cx.texts());
    answers.set(true);
    cx.host().stand::<identity_role::Contract>().moved();
    cx.host().stand::<agents_trait::Asked>().moved();
    cx.run_until_parked();
    assert!(cx.has_text("with person 21"), "{:?}", cx.texts());
    cx.host().stream::<HostRoute>().send(String::new());
    cx.run_until_parked();
    asks_whom(&cx, "tech");
}

#[test]
fn where_no_circle_stands_the_talk_going_on_is_renewed_on_its_page() {
    let held = two_named();
    let mut cx = routed(&held, "8");
    assert!(cx.find(RENEW).is_none(), "nothing goes on in it");
    let going = Rc::new(Cell::new(true));
    let (goes, ends) = (going.clone(), going);
    let read = held.clone();
    cx.host()
        .handle::<Asked<quickchat::Quickchat>>(move |query| match query {
            Query::Going { agent: TECH, .. } => {
                let talk = goes.get().then(|| quickchat(7, Some("Slow release build")));
                Ok(Reply::Going(talk))
            }
            query => answer(&read, query),
        });
    cx.host().handle::<Submit<quickchat::Quickchat>>(move |_| {
        ends.set(false);
        Ok(view::testing::applied(Vec::new()))
    });
    block(&mut cx);
    assert!(cx.find(RENEW).is_none(), "it is another that goes on");
    cx.host().stream::<HostRoute>().send("7".into());
    cx.run_until_parked();
    cx.simulate_click(RENEW);
    cx.run_until_parked();
    assert_eq!(told_quickchat(&cx), [quickchat::Op::Renew { quickchat: 7 }]);
    assert!(cx.find("quickchat-talk").is_none());
    asks_whom(&cx, "tech");
}

#[test]
fn an_unknown_number_says_so() {
    let held: Held = Rc::new(RefCell::new(Vec::new()));
    let cx = routed(&held, "9");
    assert!(cx.has_text(say!(no_such_quickchat)), "{:?}", cx.texts());
}

#[test]
fn the_history_and_an_opened_quickchat_each_say_they_are_being_read() {
    let held: Held = Rc::new(RefCell::new(vec![quickchat(7, Some("Slow release build"))]));
    for route in ["", "7"] {
        let read = held.clone();
        let mut cx = routed_in(
            TestAppContext::new(),
            &held,
            route,
            &[(TECH, "tech")],
            |cx| {
                cx.host().never::<Asked<quickchat::Quickchat>>();
                cx.open::<Quickchats>();
            },
        );
        assert!(cx.find("quickchat-reading").is_some(), "{route:?}");
        cx.host()
            .handle::<Asked<quickchat::Quickchat>>(move |query| answer(&read, query));
        cx.host().answer_held::<Asked<quickchat::Quickchat>>();
        cx.run_until_parked();
        assert!(cx.find("quickchat-reading").is_none(), "{route:?}");
        assert!(cx.has_text("Slow release build"), "{:?}", cx.texts());
    }
}

fn row(item: u64, title: &str) -> ListRow {
    ListRow {
        item: item.to_string(),
        title: title.into(),
        ..ListRow::default()
    }
}

#[test]
fn the_notifier_lists_one_page_newest_first_and_tells_each_title_that_moves() {
    let held: Held = Rc::new(RefCell::new(vec![
        quickchat(1, Some("First")),
        quickchat(2, None),
        quickchat(3, Some("Third")),
    ]));
    let mut notifier = TestNotifier::<QuickchatLists>::new();
    let host = notifier.host();
    let read = held.clone();
    host.handle::<view::methods::Query<quickchat::Quickchat>>(move |query| answer(&read, query));
    host.handle::<Asked<SealedAnswers>>(|_| Ok(sealed_answers_trait::Reply::AgentWords(None)));
    says(&host, None);
    let list_asks = host.stream::<WatchListAsks>();
    let title_asks = host.stream::<WatchTitleAsks>();
    notifier.start();
    host.stream::<HostSession>().send(Session {
        account: Some(ORTHORY),
        ..Session::default()
    });
    notifier.run_until_parked();
    list_asks.send(ListAsked::Open { ask: 1, limit: 2 });
    title_asks.send(TitleAsked::Open {
        ask: 2,
        items: vec!["2".into(), "1".into(), "9".into()],
    });
    notifier.run_until_parked();
    let listing = host
        .requests::<AnswerList>()
        .pop()
        .map(|answer| answer.listing);
    let Some(Listing::Page(page)) = listing else {
        panic!("no page listed: {listing:?}");
    };
    assert_eq!(page.rows, [row(3, "Third"), row(2, quickchat::UNTITLED)]);
    assert!(page.more, "one more row than asked says more follow");
    let mine = host.requests::<view::methods::Query<quickchat::Quickchat>>();
    assert!(
        mine.iter().any(|query| matches!(
            query,
            Query::Mine { page, .. } if page.limit == Some(3)
        )),
        "the list reads one page of the widest ask plus one: {mine:?}"
    );
    assert_eq!(
        host.requests::<AnswerTitles>().last(),
        Some(&TitleAnswer {
            ask: 2,
            rows: vec![row(2, quickchat::UNTITLED), row(1, "First")],
        })
    );

    held.borrow_mut()[1] = quickchat(2, Some("Second"));
    host.stand::<quickchat::Quickchat>().moved();
    notifier.run_until_parked();
    assert_eq!(
        host.requests::<AnswerTitles>().last(),
        Some(&TitleAnswer {
            ask: 2,
            rows: vec![row(2, "Second")],
        }),
        "only the title that moved is told again"
    );
}

#[test]
fn a_new_accounts_list_is_read_though_a_read_for_the_last_account_is_still_out() {
    let held: Held = Rc::new(RefCell::new(vec![
        quickchat(3, Some("Orthory's")),
        QuickchatRow {
            opener: EDDY,
            ..quickchat(4, Some("Eddy's"))
        },
    ]));
    let mut notifier = TestNotifier::<QuickchatLists>::new();
    let host = notifier.host();
    host.refuse::<Asked<quickchat::Quickchat>>("wrong_state", "not now");
    says(&host, None);
    let asks = host.stream::<WatchListAsks>();
    notifier.start();
    let sessions = host.stream::<HostSession>();
    let session = |account| Session {
        account: Some(account),
        ..Session::default()
    };
    sessions.send(session(ORTHORY));
    asks.send(ListAsked::Open { ask: 1, limit: 2 });
    notifier.run_until_parked();
    let told = host.requests::<AnswerList>().pop();
    let told = told.map(|answer| answer.listing);
    assert_eq!(told, Some(Listing::Failed("not now".to_owned())));
    host.never::<Asked<quickchat::Quickchat>>();
    asks.send(ListAsked::Open { ask: 2, limit: 4 });
    notifier.run_until_parked();
    sessions.send(session(EDDY));
    notifier.run_until_parked();
    let asked = host.requests::<Asked<quickchat::Quickchat>>();
    assert!(
        matches!(asked.last(), Some(Query::Mine { account: EDDY, .. })),
        "{asked:?}"
    );
    host.handle::<Asked<quickchat::Quickchat>>(move |query| answer(&held, query));
    host.answer_held::<Asked<quickchat::Quickchat>>();
    notifier.run_until_parked();
    let pages: Vec<Vec<ListRow>> = (host.requests::<AnswerList>().into_iter())
        .filter_map(|answer| match answer.listing {
            Listing::Page(page) => Some(page.rows),
            _ => None,
        })
        .collect();
    assert!(!pages.is_empty());
    for rows in pages {
        assert_eq!(rows, [row(4, "Eddy's")]);
    }
}

#[test]
fn the_host_asking_a_routes_item_hears_its_quickchat() {
    let held: Held = Rc::default();
    let mut cx = routed(&held, "");
    let asks = cx.host().stream::<view::methods::WatchItemAsks>();
    for (ask, route) in [(1, "7"), (2, "quickchat:7/12"), (3, "")] {
        let route = route.to_owned();
        asks.send(view::methods::ItemAsk { ask, route });
    }
    cx.run_until_parked();
    let items: Vec<(u64, String)> = (cx.host().requests::<view::methods::AnswerItem>())
        .into_iter()
        .map(|answer| (answer.ask, answer.item))
        .collect();
    let expected = [(1, "7"), (2, "7"), (3, "")].map(|(ask, item)| (ask, item.to_owned()));
    assert_eq!(items, expected);
}

#[test]
fn the_notifier_tells_the_quickchat_each_asked_address_belongs_to() {
    let mut notifier = TestNotifier::<QuickchatLists>::new();
    let host = notifier.host();
    let asks = host.stream::<view::methods::WatchItemsOfAsks>();
    notifier.start();
    asks.send(TitleAsked::Open {
        ask: 5,
        items: vec!["7/12".into(), "room/7".into()],
    });
    notifier.run_until_parked();
    let belongs = |address: &str, item: &str| view::methods::ItemOf {
        address: address.into(),
        item: item.into(),
    };
    assert_eq!(
        host.requests::<view::methods::AnswerItemsOf>(),
        [view::methods::ItemsOfAnswer {
            ask: 5,
            rows: vec![belongs("7/12", "7"), belongs("room/7", "")],
        }]
    );
}
