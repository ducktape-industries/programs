//! What Tidy asks under a pointer before it asks an agent: the line, what was said before and who
//! tidies, and what becomes of the words.
use super::*;
use view::methods::{LinkVisit, Submit, Submitted};
use view::wire;

const LINE: &str = "desk-tidy-line";
const WORDS: &str = "Releases only";
const CHAT: &str = "desk-tidy-chat";
const NAMED: &str = "desk-tidier-named";

fn desk_of_two(quickchat: &Quickchat) -> TestAppContext {
    let mut cx = TestAppContext::new();
    tidy_host(&cx, quickchat);
    let openings = seated(&mut cx);
    openings.send(opened(0, "programs", "a", "Roster"));
    openings.send(opened(0, "programs", "b", "Plans"));
    cx.run_until_parked();
    cx
}

fn press(cx: &mut TestAppContext, name: &str) {
    cx.simulate_click(name);
    cx.run_until_parked();
}

fn say(cx: &mut TestAppContext, words: &str) {
    press(cx, "desk-tidy");
    cx.simulate_input(LINE, words);
    cx.simulate_submit(LINE);
    cx.run_until_parked();
}

fn stop(cx: &mut TestAppContext) {
    assert!(cx.has_text("Stop"), "{:?}", cx.texts());
    press(cx, "desk-tidy");
}

fn asked(cx: &TestAppContext) -> String {
    format!(
        "{:?}",
        cx.host().requests::<Submit<questions_trait::Asked>>()
    )
}

fn walks(cx: &TestAppContext) -> Option<wire::ElementIdWire> {
    let wire::Node::Field { options, .. } = cx.node(LINE) else {
        panic!("the line is a field");
    };
    options.walks.clone()
}

fn focused(cx: &TestAppContext) -> Option<&str> {
    cx.focused().and_then(wire::Node::key)
}

#[test]
fn what_is_said_heads_the_ask_and_one_press_says_it_again() {
    let mut cx = desk_of_two(&Quickchat::default());
    tidy_with_chief(&mut cx);
    assert!(!asked(&cx).contains("Tidy my Desk: "), "{}", asked(&cx));
    stop(&mut cx);
    press(&mut cx, "desk-tidy");
    assert!(
        cx.find("desk-tidy-said-0").is_none(),
        "an empty line said nothing"
    );
    cx.simulate_dismiss("sidebar-menu-overlay");
    cx.run_until_parked();
    assert!(cx.find(LINE).is_none());

    say(&mut cx, "  Releases  only ");
    assert!(asked(&cx).contains("Tidy my Desk: Releases only"));
    assert!(
        asked(&cx).contains("talk: Aside"),
        "it stays off the list of the reader's own quickchats"
    );
    assert!(cx.find(LINE).is_none(), "the ask closes as it is sent");
    assert!(cx.has_text("chief is tidying"), "{:?}", cx.texts());
    assert!(cx.has_text("· Releases only"), "{:?}", cx.texts());
    stop(&mut cx);
    let stopped = cx.has_text("You stopped chief's tidy");
    assert!(stopped, "{:?}", cx.texts());
    assert!(!cx.has_text("· Releases only"), "{:?}", cx.texts());
    press(&mut cx, "desk-tidy");
    press(&mut cx, "desk-tidy-said-0");
    assert!(cx.has_text("· Releases only"), "{:?}", cx.texts());
}

#[test]
fn an_app_on_desk_is_named_to_the_agent_by_a_link_with_nothing_in_it() {
    let program = subscriptions::PROGRAM;
    let mut cx = desk_of_two(&Quickchat::default());
    cx.host().fills(subscriptions_trait::NAME, Some(program));
    cx.host().stream::<WatchSlotRail>().send(SlotRail {
        rows: vec![SlotRow {
            program: program.into(),
            label: "Now".into(),
            ..SlotRow::default()
        }],
    });
    cx.run_until_parked();
    press(&mut cx, "mode-resources");
    press(&mut cx, "apps-put");
    press(&mut cx, &format!("app-{program}"));
    tidy_with_chief(&mut cx);
    let bare = ducklink::mint("testnet#0a1b2c3d", program, &[]).unwrap();
    let (asked, within) = (asked(&cx), format!("{bare}/"));
    assert!(asked.contains(&bare) & !asked.contains(&within), "{asked}");
}

#[test]
fn the_arrows_walk_what_was_said_and_typing_or_escape_leaves_it() {
    let mut cx = desk_of_two(&Quickchat::default());
    tidy_with_chief(&mut cx);
    stop(&mut cx);
    for words in [WORDS, "By person"] {
        say(&mut cx, words);
        stop(&mut cx);
    }
    press(&mut cx, "desk-tidy");
    assert_eq!(focused(&cx), Some(LINE));
    assert_eq!(walks(&cx), None, "the keys are on the line itself");
    for _ in 0..2 {
        cx.simulate_field_key(LINE, "down");
    }
    cx.run_until_parked();
    let said = wire::ElementIdWire::Name("desk-tidy-said".into());
    assert_eq!(walks(&cx), Some(said));
    assert!(cx.interactivity("desk-tidy-said-1").aria.active_descendant);
    cx.simulate_submit(LINE);
    cx.run_until_parked();
    assert!(cx.has_text("· Releases only"), "{:?}", cx.texts());
    stop(&mut cx);

    press(&mut cx, "desk-tidy");
    cx.simulate_field_key(LINE, "down");
    cx.simulate_input(LINE, "Only mine");
    cx.simulate_submit(LINE);
    cx.run_until_parked();
    assert!(cx.has_text("· Only mine"), "{:?}", cx.texts());
    stop(&mut cx);

    press(&mut cx, "desk-tidy");
    cx.simulate_input(LINE, WORDS);
    press(&mut cx, "desk-tidy-who");
    assert_eq!(focused(&cx), Some("desk-tidiers"));
    cx.simulate_dismiss("sidebar-menu-overlay");
    cx.run_until_parked();
    assert_eq!(cx.field_text(LINE).as_deref(), Some(WORDS));
    assert_eq!(focused(&cx), Some(LINE));
    cx.simulate_field_key(LINE, "escape");
    cx.run_until_parked();
    assert!(cx.find(LINE).is_none());
    assert_eq!(focused(&cx), Some("sidebar-desk"));
}

#[test]
fn the_words_wait_for_who_tidies_and_the_group_the_answer_folds_is_shut_until_undo() {
    let quickchat = Quickchat::default();
    (quickchat.borrow_mut()).push(posted(1, READER, "Tidy my Desk: Releases only", Vec::new()));
    let mut cx = desk_of_two(&quickchat);
    let talk = cx.host().stand::<messaging_trait::Asked>();
    say(&mut cx, WORDS);
    press(&mut cx, &format!("desk-tidier-{TIDIER}"));
    assert!(cx.has_text("· Releases only"), "{:?}", cx.texts());

    let answer = tidies(
        r#"{"groups": [
            {"name": "Release", "rows": [1]},
            {"name": "Later", "rows": [2], "folded": true}
        ]}"#,
    );
    (quickchat.borrow_mut()).push(posted(2, TIDIER, "One is a release.", vec![answer]));
    talk.moved();
    cx.run_until_parked();
    for says in ["Tidied by chief", "· Releases only", "Later"] {
        assert!(cx.has_text(says), "{says}: {:?}", cx.texts());
    }
    let counts = cx.texts().iter().any(|text| text.contains("removed"));
    assert!(!counts, "nothing left Desk, so nothing is counted");
    assert!(on_desk(&cx, "a") & !on_desk(&cx, "b"));
    press(&mut cx, "desk-tidy-undo");
    assert!(on_desk(&cx, "a") & on_desk(&cx, "b"));
    assert!(!cx.has_text("Later"), "{:?}", cx.texts());
}

fn answered_by(cx: &TestAppContext, count: u64) {
    use agents_trait::{AskableAgent, PageRows, Query, Reply, Whom};
    let agents: Vec<_> = (0..count)
        .map(|at| AskableAgent {
            agent: 1_000 + at,
            name: format!("agent {at}"),
        })
        .collect();
    cx.host()
        .handle::<Asked<agents_trait::Asked>>(move |query| {
            let (of, page) = match query {
                Query::Askable { of, page, .. } => (of, page),
                Query::At { .. } => {
                    let (items, next) = (Vec::new(), None);
                    return Ok(Reply::At(PageRows { items, next }));
                }
                other => panic!("Tidy asked of the agents {other:?}"),
            };
            let mut listed = match of {
                Whom::Anyone => agents.clone(),
                Whom::Named(starts) => {
                    let named = agents
                        .iter()
                        .filter(|agent| agent.name.starts_with(&starts));
                    named.cloned().collect()
                }
                Whom::These(_) => panic!("Tidy names no agent it asks for"),
            };
            assert_eq!(page.after, None, "a first page is all it asks");
            let next = (listed.len() > 20).then(|| vec![1]);
            listed.truncate(20);
            Ok(Reply::Askable(PageRows {
                items: listed,
                next,
            }))
        });
}

#[test]
fn who_tidies_is_one_question_however_many_agents_answer_and_a_typed_name_finds_the_others() {
    let agents_asked = |cx: &TestAppContext| {
        let asked = cx.host().requests::<Asked<agents_trait::Asked>>();
        let of_the_turn =
            |query: &&agents_trait::Query| matches!(query, agents_trait::Query::At { .. });
        let turns = asked.iter().filter(of_the_turn).count();
        let standing = cx.host().stand::<agents_trait::Asked>().standing();
        (asked.len() - turns, standing - turns)
    };
    for (count, is_found_by_name) in [(3, false), (20, false), (1_000, true)] {
        let mut cx = desk_of_two(&Quickchat::default());
        answered_by(&cx, count);
        say(&mut cx, WORDS);
        assert_eq!(agents_asked(&cx), (1, 1), "{count} agents");
        assert!(cx.find("desk-tidier-1002").is_some(), "{:?}", cx.texts());
        assert_eq!(cx.find(NAMED).is_some(), is_found_by_name, "{count} agents");
        let first = match is_found_by_name {
            true => NAMED,
            false => "desk-tidiers",
        };
        assert_eq!(focused(&cx), Some(first), "{count} agents");
    }

    let mut cx = desk_of_two(&Quickchat::default());
    answered_by(&cx, 1_000);
    say(&mut cx, WORDS);
    cx.simulate_input(NAMED, "zz");
    cx.run_until_parked();
    assert!(cx.has_text("No agent by that name"), "{:?}", cx.texts());
    cx.simulate_submit(NAMED);
    cx.run_until_parked();
    assert!(cx.find(NAMED).is_some(), "there is nobody to pick");
    cx.simulate_input(NAMED, "agent 99");
    cx.run_until_parked();
    assert_eq!(agents_asked(&cx), (3, 2), "one question a name");
    assert!(cx.find("desk-tidier-1000").is_none(), "{:?}", cx.texts());
    cx.simulate_field_key(NAMED, "down");
    cx.run_until_parked();
    assert!(cx.interactivity("desk-tidier-1990").aria.active_descendant);
    cx.simulate_submit(NAMED);
    cx.run_until_parked();
    assert!(cx.has_text("Asked Agent 1990"), "{:?}", cx.texts());
    assert!(cx.has_text("· Releases only"), "{:?}", cx.texts());
    assert_eq!(
        agents_asked(&cx),
        (3, 0),
        "nothing of who may tidy stands once one is picked"
    );
}

#[test]
fn who_may_tidy_is_listed_in_the_picture_that_asks_it() {
    let mut cx = desk_of_two(&Quickchat::default());
    answered_by(&cx, 3);
    press(&mut cx, "desk-tidy");
    cx.host().never::<Asked<agents_trait::Asked>>();
    cx.simulate_input(LINE, WORDS);
    cx.simulate_submit(LINE);
    cx.run_until_parked();
    assert!(!cx.is_reading("Reading"), "{:?}", cx.texts());
    assert!(cx.find("desk-tidier-1002").is_some(), "{:?}", cx.texts());
}

#[test]
fn enter_picks_nobody_until_the_name_typed_last_is_answered() {
    let mut cx = desk_of_two(&Quickchat::default());
    answered_by(&cx, 1_000);
    say(&mut cx, WORDS);
    cx.simulate_input(NAMED, "agent 1");
    cx.run_until_parked();
    assert!(cx.find("desk-tidier-1001").is_some(), "{:?}", cx.texts());

    cx.host().never::<Asked<agents_trait::Asked>>();
    cx.simulate_input(NAMED, "agent 99");
    cx.run_until_parked();
    let of_the_name_before = |cx: &TestAppContext| cx.find("desk-tidier-1001").is_some();
    assert!(!of_the_name_before(&cx), "{:?}", cx.texts());
    assert!(cx.is_reading("Reading"), "{:?}", cx.texts());
    cx.simulate_submit(NAMED);
    cx.run_until_parked();
    assert_eq!(asked(&cx), "[]", "no agent is asked to tidy");
    answered_by(&cx, 1_000);
    cx.host().answer_held::<Asked<agents_trait::Asked>>();
    cx.run_until_parked();
    assert!(cx.find("desk-tidier-1099").is_some(), "{:?}", cx.texts());

    cx.host()
        .refuse::<Asked<agents_trait::Asked>>("unreachable", "the link is down");
    cx.simulate_input(NAMED, "agent 5");
    cx.run_until_parked();
    assert!(
        cx.find("desk-tidiers-refused").is_some(),
        "{:?}",
        cx.texts()
    );
    assert!(cx.find("desk-tidier-1099").is_none());
    answered_by(&cx, 1_000);
    press(&mut cx, "desk-tidiers-retry");
    assert!(cx.find("desk-tidier-1005").is_some(), "{:?}", cx.texts());
}

#[test]
fn a_quickchat_is_asked_about_by_its_title_and_nothing_else_is() {
    let mut cx = TestAppContext::new();
    tidy_host(&cx, &Quickchat::default());
    let network = Network::of(&cx, &[QUICKCHAT], &[]);
    let title = "The signup form for mobile";
    let hidden = network.question(QUICKCHAT, "6", "Quickchat with chief");
    network.says(QUICKCHAT, vec![thing("5", title), hidden]);
    let openings = seated(&mut cx);
    openings.send(opened(0, "programs", "a", "Roster"));
    openings.send(opened(0, QUICKCHAT, "5", title));
    openings.send(opened(0, QUICKCHAT, "6", "Biopsy on Friday"));
    cx.run_until_parked();
    tidy_with_chief(&mut cx);
    let asked = asked(&cx);
    let link = "duck://testnet-0a1b2c3d/@ducktape-industries/quickchat/5";
    let titled = format!("text: {title:?}, marks: [Link({link:?})]");
    assert!(asked.contains(&titled), "{asked}");
    assert!(!asked.contains("Roster"), "Desk's own titles are sealed");
    assert!(cx.has_text("Biopsy on Friday"), "{:?}", cx.texts());
    assert!(!asked.contains("Biopsy"), "everybody reads what is asked");
}

#[test]
fn a_quickchats_title_on_desk_is_never_evidence_that_it_is_public() {
    let mut cx = TestAppContext::new();
    tidy_host(&cx, &Quickchat::default());
    let network = Network::of(&cx, &[QUICKCHAT], &[]);
    network.refuses_things();
    let openings = seated(&mut cx);
    openings.send(opened(0, "programs", "a", "Roster"));
    openings.send(opened(0, QUICKCHAT, "6", "Biopsy on Friday"));
    cx.run_until_parked();
    assert!(cx.has_text("Biopsy on Friday"), "{:?}", cx.texts());
    tidy_with_chief(&mut cx);
    let asked = asked(&cx);
    assert!(asked.contains("/quickchat/6"), "{asked}");
    assert!(!asked.contains("Biopsy"), "{asked}");
}

#[test]
fn a_desk_with_nothing_left_to_tidy_closes_the_ask() {
    let mut cx = desk_of_two(&Quickchat::default());
    press(&mut cx, "desk-tidy");
    assert!(cx.find(LINE).is_some());
    press(&mut cx, "desk-clear");
    assert!(cx.find(LINE).is_none(), "{:?}", cx.texts());
}

#[test]
fn the_quickchat_a_tidy_is_asked_in_opens_from_its_line_and_joins_no_desk() {
    let quickchat = Quickchat::default();
    (quickchat.borrow_mut()).push(posted(1, READER, "Tidy my Desk.", Vec::new()));
    let mut cx = desk_of_two(&quickchat);
    let talk = cx.host().stand::<messaging_trait::Asked>();
    tidy_with_chief(&mut cx);
    assert!(cx.has_text("chief is tidying"), "{:?}", cx.texts());
    assert!(cx.has_text("See chat"), "{:?}", cx.texts());
    press(&mut cx, CHAT);

    let words = "Which of these are finished?";
    (quickchat.borrow_mut()).push(posted(2, TIDIER, words, Vec::new()));
    talk.moved();
    cx.run_until_parked();
    let says = format!("chief did not tidy: {words}");
    assert!(cx.has_text(&says), "{:?}", cx.texts());
    press(&mut cx, CHAT);

    let opened = cx.host().requests::<LinkVisit>();
    let links: Vec<&str> = opened.iter().map(|visit| visit.link.as_str()).collect();
    let link = "duck://testnet-0a1b2c3d/@ducktape-industries/quickchat/7";
    assert_eq!(links, [link, link]);
    assert!(
        opened.iter().all(|visit| visit.origin.is_some()),
        "it is a look, which puts no row on Desk"
    );
}

#[test]
fn a_tidied_desk_offers_its_quickchat_beside_undo_only_while_questions_are_taken() {
    let quickchat = Quickchat::default();
    (quickchat.borrow_mut()).push(posted(1, READER, "Tidy my Desk.", Vec::new()));
    let mut cx = desk_of_two(&quickchat);
    let talk = cx.host().stand::<messaging_trait::Asked>();
    tidy_with_chief(&mut cx);
    let answer = tidies(r#"{"remove": [1]}"#);
    (quickchat.borrow_mut()).push(posted(2, TIDIER, "Roster is finished.", vec![answer]));
    talk.moved();
    cx.run_until_parked();
    assert!(is_tidied(&cx, 1), "{:?}", cx.texts());
    assert!(cx.find(CHAT).is_some() & cx.find("desk-tidy-undo").is_some());
    questions_are_taken(&mut cx, None);
    assert!(cx.find(CHAT).is_none(), "no program is there to open it");
    assert!(cx.find("desk-tidy-undo").is_some());
}

#[test]
fn an_ask_in_doubt_has_no_quickchat_to_open() {
    let mut cx = desk_of_two(&Quickchat::default());
    cx.host().handle::<Submit<questions_trait::Asked>>(|_| {
        Ok(Submitted::InDoubt {
            frame: [7; 32],
            until: 5,
        })
    });
    tidy_with_chief(&mut cx);
    let says = "chief: not yet known whether the ask went through";
    assert!(cx.has_text(says), "{:?}", cx.texts());
    assert!(cx.find(CHAT).is_none(), "{:?}", cx.texts());
}

#[test]
fn where_another_program_takes_questions_tidy_reads_its_answer_there() {
    let quickchat = Quickchat::default();
    (quickchat.borrow_mut()).push(posted(1, READER, "Tidy my Desk.", Vec::new()));
    let mut cx = TestAppContext::new();
    tidy_host(&cx, &quickchat);
    cx.host().fills(questions_trait::NAME, Some("acme/talks"));
    cx.host().handle::<Submit<questions_trait::Asked>>(|_| {
        let opened = opened_seventh("acme/talks");
        Ok(view::testing::applied(abi::encode(&opened)))
    });
    let openings = seated(&mut cx);
    openings.send(opened(0, "programs", "a", "Roster"));
    openings.send(opened(0, "programs", "b", "Plans"));
    cx.run_until_parked();
    tidy_with_chief(&mut cx);
    let asked = cx.host().requests::<Asked<messaging_trait::Asked>>();
    let read: Vec<_> = (asked.into_iter())
        .filter_map(|query| match query {
            messaging_trait::Query::Messages { at, .. } => Some(at.resource),
            _ => None,
        })
        .collect();
    let talk = opened_seventh("acme/talks").at;
    assert_eq!(read.first(), Some(&talk));
    let asked = cx.host().requests::<Asked<agents_trait::Asked>>();
    let turn_in = asked.into_iter().find_map(|query| match query {
        agents_trait::Query::At {
            which: agents_trait::Which::At(at),
            ..
        } => Some(at.resource),
        _ => None,
    });
    assert_eq!(turn_in, Some(talk));
}
