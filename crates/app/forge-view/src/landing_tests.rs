//! A link to something said on a change opens the change at those words, wherever in its conversation they
//! stand, and a reply of the reader's is over once its line is read.
use super::*;
use conversations::{Address, MsgRow};
use view::methods::{HostNavigate, HostReturn, HostRoute, Navigation};

type Chat = ::conversations::Conversations;
type Identities = ProgramQuery<Identity>;
type Programs = ProgramQuery<programs::Programs>;

const PHONE: (f32, f32) = (390., 844.);
const WINDOW: (f32, f32) = (1440., 900.);
const PAGE: usize = 2;
const OPENED: u64 = 1;
const REVIEWED: u64 = 2;

fn seq_of_the_reply() -> u64 {
    let lines = forge_lines();
    let reply = lines.iter().find(|line| line.text == "Reading it now");
    reply.expect("somebody replied").seq
}

fn answers_under(root: u64) -> Vec<MsgRow> {
    let answer = |nth: u64| {
        let said = format!("Answer {nth} to {root}");
        message(
            100 * root + nth,
            forge::Principal::Account(4 + nth % 2),
            &said,
        )
    };
    (1..=5).map(answer).collect()
}

fn answered(roots: &[u64]) -> Vec<MsgRow> {
    let mut lines = forge_lines();
    let named = lines.iter_mut().filter(|line| roots.contains(&line.seq));
    named.for_each(|line| line.reply_count = 5);
    lines
}

fn newest_first(mut rows: Vec<MsgRow>, asked: &PageRequest) -> PageResponse<MsgRow> {
    rows.reverse();
    let from = asked.after.as_ref().map_or(0, |after| after[0] as usize);
    let to = (from + PAGE).min(rows.len());
    PageResponse {
        height: 1,
        items: rows[from..to].to_vec(),
        next: (to < rows.len()).then(|| vec![to as u8]),
    }
}

fn said_under(link: &str) -> Option<(Address, Option<u64>)> {
    let (change, seq) = link.rsplit_once('/')?;
    assert!(change.ends_with("/forge/project/change/1"), "{link}");
    let seq: u64 = seq.parse().ok()?;
    let answers = forge_lines().into_iter().flat_map(|line| {
        let answers = answers_under(line.seq).into_iter();
        let answers = answers.map(move |answer| (line.seq, answer.seq));
        std::iter::once((line.seq, line.seq)).chain(answers)
    });
    let (root, seq) = answers.into_iter().find(|(_, said)| *said == seq)?;
    let change = forge::change_conversation(forge::PROGRAM, "project", 1);
    let thread = (root != seq).then_some(root);
    Some((Address::in_thread(change, thread), Some(seq)))
}

fn talks(cx: &TestAppContext, lines: Vec<MsgRow>) {
    cx.host()
        .handle::<ProgramQuery<Chat>>(move |query| match query {
            conversations::Query::Roots { page, .. } => Ok(conversations::Reply::Roots(
                newest_first(lines.clone(), &page),
            )),
            conversations::Query::RepliesBetween { root_seq, page, .. } => {
                Ok(conversations::Reply::Thread {
                    root: None,
                    replies: newest_first(answers_under(root_seq), &page),
                })
            }
            conversations::Query::LinkedAt { link } => {
                Ok(conversations::Reply::LinkedAt(said_under(&link)))
            }
            other => panic!("unexpected chat query: {other:?}"),
        });
}

fn opened_at(size: (f32, f32), route: &str) -> (TestAppContext, Entity<Forge>) {
    opened_while(size, route, |_| ())
}

fn opened_while(
    (width, height): (f32, f32),
    route: &str,
    holds: impl FnOnce(&TestAppContext),
) -> (TestAppContext, Entity<Forge>) {
    let mut cx = TestAppContext::new();
    configure(&mut cx, "reviewed");
    talks(&cx, answered(&[OPENED, REVIEWED, seq_of_the_reply()]));
    holds(&cx);
    let session = cx.host().stream::<HostSession>();
    let routes = cx.host().stream::<HostRoute>();
    let view = cx.open::<Forge>();
    cx.simulate_touch((width, height) == PHONE);
    cx.simulate_resize(width, height);
    cx.run_until_parked();
    session.send(seat(b"reviewer", Some(2)));
    routes.send(route.into());
    cx.run_until_parked();
    (cx, view)
}

fn press(cx: &mut TestAppContext, id: &str) {
    cx.simulate_click(id);
    cx.run_until_parked();
}

fn follow(cx: &mut TestAppContext, link: &str) {
    cx.host().stream::<HostRoute>().send(link.into());
    cx.run_until_parked();
}

fn said_in(node: &wire::Node) -> Vec<&str> {
    let within = node.children().iter().flat_map(said_in);
    node.text().into_iter().chain(within).collect()
}

fn said_at_the_mark(cx: &TestAppContext, nth: u64) -> String {
    let ground = cx.interactivity(&format!("forge-landed-{nth}"));
    assert!(ground.aria.active_descendant, "the page goes to it");
    said_in(cx.node("forge-linked-message")).join(" ")
}

#[test]
fn a_link_to_a_message_opens_the_change_at_it() {
    let reply = seq_of_the_reply();
    for size in [PHONE, WINDOW] {
        for seq in [reply, REVIEWED, OPENED] {
            let (cx, view) = opened_at(size, &format!("project/change/1/{seq}"));
            let words = view.read(|forge| {
                assert_eq!(forge.nav().change_tab, ChangeTab::Conversation);
                let (.., reviews) = forge.change().expect("the change is read");
                let reviewer = forge.principal_name(&reviews.items[0].author);
                match seq {
                    REVIEWED => reviewer,
                    OPENED => "opened this change".to_owned(),
                    _ => "Reading it now".to_owned(),
                }
            });
            let said = said_at_the_mark(&cx, 1);
            assert!(said.contains(&words), "{seq}: {said}");
        }
    }
}

#[test]
fn a_link_to_an_answer_unfolds_the_answers_it_is_among() {
    let roots = [seq_of_the_reply(), REVIEWED, OPENED];
    for size in [PHONE, WINDOW] {
        for root in roots {
            let oldest = 100 * root + 1;
            let (cx, _) = opened_at(size, &format!("project/change/1/{oldest}"));
            let said = said_at_the_mark(&cx, 1);
            assert!(said.contains(&format!("Answer 1 to {root}")), "{said}");
            assert!(!said.contains("Answer 2"), "it alone is marked: {said}");
            let shown = said_in(cx.node(&format!("forge-answers-{root}-shown"))).join(" ");
            assert!(shown.contains(&format!("Answer 5 to {root}")), "{shown}");
            for other in roots.into_iter().filter(|other| *other != root) {
                let shown = cx.find(&format!("forge-answers-{other}-shown"));
                assert!(shown.is_none(), "{other} stays folded");
            }
        }
    }
}

fn who_forge_is_comes_late(cx: &TestAppContext) {
    cx.host().handle_or_hold::<Identities>(|query| {
        let is_of_forge = match &query {
            identity::Query::Faces { accounts } => accounts.contains(&FORGE),
            _ => false,
        };
        (!is_of_forge).then(|| Ok(known(&query)))
    });
}

fn who_forge_is_comes(cx: &TestAppContext) {
    cx.host().handle::<Identities>(|query| Ok(known(&query)));
    cx.host().answer_held::<Identities>();
}

fn what_a_link_leads_to_comes_late(cx: &TestAppContext) {
    cx.host().handle::<Ask>(|query| {
        let mut answered = answer(&query, "reviewed");
        if let Reply::Change { change, .. } = &mut answered {
            let link = format!(
                "duck://testnet-0a1b2c3d/@{}/project/change/2",
                forge::PROGRAM
            );
            change.body = format!("After {link}");
        }
        Ok(answered)
    });
    cx.host().handle_or_hold::<Programs>(|query| match query {
        programs::Query::Roles => Some(Ok(programs::Reply::Roles(abi::Roles::default()))),
        programs::Query::Filled => Some(Ok(programs::Reply::Filled(Vec::new()))),
        _ => None,
    });
}

fn what_a_link_leads_to_comes(cx: &TestAppContext) {
    cx.host().handle::<Programs>(|query| {
        let (height, entry) = (1, None);
        Ok(match query {
            programs::Query::Program(_) => programs::Reply::Program { height, entry },
            programs::Query::Views { .. } => view::testing::no_view_alone(),
            query => panic!("unexpected programs query: {query:?}"),
        })
    });
    cx.host().answer_held::<Programs>();
}

#[test]
fn the_page_goes_to_a_message_once_every_name_above_it_is_read() {
    type Step = fn(&TestAppContext);
    let names: [(Step, Step); 2] = [
        (who_forge_is_comes_late, who_forge_is_comes),
        (what_a_link_leads_to_comes_late, what_a_link_leads_to_comes),
    ];
    let reply = seq_of_the_reply();
    let answer = 100 * reply + 1;
    for size in [PHONE, WINDOW] {
        for (comes_late, comes) in names {
            for (seq, words) in [
                (reply, "Reading it now".to_owned()),
                (answer, format!("Answer 1 to {reply}")),
            ] {
                let route = format!("project/change/1/{seq}");
                let (mut cx, view) = opened_while(size, &route, comes_late);
                view.read(|forge| assert!(forge.landed_on(seq).is_none()));
                assert!(cx.find("forge-linked-message").is_none());

                comes(&cx);
                cx.run_until_parked();
                let said = said_at_the_mark(&cx, 1);
                assert!(said.contains(&words), "{said}");
            }
        }
    }
}

#[test]
fn a_link_to_no_message_of_the_change_opens_it_and_says_so() {
    for size in [PHONE, WINDOW] {
        let (cx, view) = opened_at(size, "project/change/1/99999");
        assert!(cx.has_text(&words::NO_SUCH_MESSAGE), "{:?}", cx.texts());
        assert!(cx.has_text("Reading it now"), "{:?}", cx.texts());
        assert!(cx.find("forge-linked-message").is_none());
        view.read(|forge| assert_eq!(forge.nav().change, Some(1)));
    }
}

#[test]
fn the_page_goes_to_a_linked_message_once_for_each_time_the_link_is_followed() {
    let link = format!("project/change/1/{}", seq_of_the_reply());
    for size in [PHONE, WINDOW] {
        let (mut cx, view) = opened_at(size, &link);
        follow(&mut cx, &link);
        assert!(cx.find("forge-landed-1").is_none());
        assert!(said_at_the_mark(&cx, 2).contains("Reading it now"));

        let steps = cx.host().requests::<HostNavigate>();
        let Some(Navigation::Visit(change) | Navigation::Replace(change)) = steps.last() else {
            panic!("the change is named to the window: {steps:?}");
        };
        follow(&mut cx, "project");
        cx.host().stream::<HostReturn>().send(change.clone());
        cx.run_until_parked();
        view.read(|forge| assert_eq!(forge.nav().change, Some(1)));
        assert!(
            cx.find("forge-linked-message").is_none(),
            "Back opens the change where its reader left it"
        );
    }
}

#[test]
fn a_message_says_how_many_answers_it_has_and_a_press_shows_them() {
    let root = seq_of_the_reply();
    let (fold, shown) = (
        format!("forge-answers-{root}"),
        format!("forge-answers-{root}-shown"),
    );
    for size in [PHONE, WINDOW] {
        let (mut cx, _) = opened_at(size, "project/change/1");
        assert_eq!(said_in(cx.node(&fold)).concat(), "5 replies");
        assert!(cx.find(&shown).is_none());

        press(&mut cx, &fold);
        let newest = said_in(cx.node(&shown)).join(" ");
        assert!(newest.contains(&format!("Answer 5 to {root}")), "{newest}");
        assert!(!newest.contains(&format!("Answer 1 to {root}")), "{newest}");
        press(&mut cx, &format!("forge-answers-{root}-earlier"));
        press(&mut cx, &format!("forge-answers-{root}-earlier"));
        let all = said_in(cx.node(&shown)).join(" ");
        let at = |nth: u64| all.find(&format!("Answer {nth} to {root}"));
        assert!(at(1).is_some() & (at(1) < at(5)), "the oldest first: {all}");
        assert!(cx.find(&format!("forge-answers-{root}-earlier")).is_none());

        press(&mut cx, &fold);
        assert!(cx.find(&shown).is_none());
    }
}

#[test]
fn a_reply_is_over_once_its_line_is_read() {
    for size in [PHONE, WINDOW] {
        let (mut cx, view) = opened_at(size, "project/change/1");
        cx.host().never::<Submit<Chat>>();
        cx.simulate_input("forge-reply", "Looks good");
        press(&mut cx, "forge-reply-send");
        view.read(|forge| assert_eq!(forge.pending.len(), 1));

        let sent = cx.host().requests::<Submit<Chat>>();
        let [conversations::Op::Post { message_id, .. }] = sent.as_slice() else {
            panic!("one reply is sent: {sent:?}");
        };
        let mut lines = forge_lines();
        lines.push(MsgRow {
            message_id: message_id.clone(),
            ..message(99, forge::Principal::Account(2), "Looks good")
        });
        talks(&cx, lines);
        cx.host().stand::<Chat>().moved();
        cx.run_until_parked();
        view.read(|forge| {
            assert!(forge.pending.is_empty());
            assert!(forge.reply().is_some_and(|reply| reply.is_blank()));
        });
    }
}
