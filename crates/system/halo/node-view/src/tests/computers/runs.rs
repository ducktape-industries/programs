//! The page of one program, where a person is sent to run something on a computer: the computers it runs on, its switch
//! on each of the reader's own, and why there is none.
use halo_contract::{Grants, Permitted};
use view::methods::HostBefore;

use super::*;
use crate::running::Part;

/// Its switch on the first of the reader's computers.
const SWITCH: &str = "nodes-may-0";

fn opens_the_page_of(cx: &mut TestAppContext, program: &str) {
    let routes = cx.host().stream::<HostRoute>();
    routes.send(computers_view::runs_at(program).join("/"));
    cx.run_until_parked();
}

fn runs_on(cx: &TestAppContext) -> String {
    texts_of(cx, "nodes-running-on").join("")
}

#[test]
fn a_program_is_run_on_the_readers_computer_and_stopped_there() {
    let (mut cx, _) = opens(&THIS, vec![shed()]);
    opens_the_page_of(&mut cx, SHELL);
    assert_eq!(texts_of(&cx, "nodes-running-title"), ["Commands"]);
    let nowhere = "No computer yet, so this part of it is not running.";
    assert_eq!(runs_on(&cx), nowhere);
    assert!(texts_of(&cx, &format!("{SWITCH}-row")).contains(&"shed".to_owned()));
    assert!(!is_on(&cx, SWITCH));
    click(&mut cx, SWITCH);
    let puts = placed(SHELL, &[Capability::Shell], named(&[]));
    assert_eq!(sent(&cx), [puts]);
    assert!(is_on(&cx, SWITCH));
    assert_eq!(runs_on(&cx), "shed");
    click(&mut cx, SWITCH);
    assert_eq!(sent(&cx).last(), Some(&Op::Unplace { id: 9 }));
    assert_eq!(runs_on(&cx), nowhere);
}

#[test]
fn a_program_the_network_alone_has_work_for_is_switched_here_too() {
    let (mut cx, _) = opens(&THIS, vec![shed()]);
    opens_the_page_of(&mut cx, LETTERS);
    click(&mut cx, SWITCH);
    let puts = placed(LETTERS, &needs(LETTERS), Callers::Everyone);
    assert_eq!(sent(&cx), [puts]);
    assert!(is_on(&cx, SWITCH));
}

#[test]
fn whom_it_answers_there_is_asked_on_the_computers_own_page() {
    let mut works = shed();
    works.lets(SHELL);
    works.slots = vec![slot(3, SHELL, Some(vec![READER]))];
    let (mut cx, _) = opens(&THIS, vec![works]);
    opens_the_page_of(&mut cx, SHELL);
    click(&mut cx, "nodes-may-0-change");
    assert!(cx.find("nodes-who-20").is_some(), "{:?}", cx.texts());
    click(&mut cx, "nodes-who-20");
    click(&mut cx, "nodes-who-save");
    let lets_in = placed(SHELL, &[Capability::Shell], named(&[20]));
    assert_eq!(sent(&cx), [lets_in]);
    assert!(cx.find("nodes-computer").is_some(), "{:?}", cx.texts());
}

#[test]
fn a_computer_that_cannot_run_it_says_why_beside_its_switch() {
    let mut unable = shed();
    unable.lacks = vec![(Capability::Shell, "bubblewrap is not installed".into())];
    let (mut cx, _) = opens(&THIS, vec![unable]);
    opens_the_page_of(&mut cx, SHELL);
    let why = texts_of(&cx, "nodes-may-0-why").join("");
    assert!(why.contains("bubblewrap is not installed"), "{why}");
    assert_eq!(cx.interactivity(SWITCH).aria.disabled, Some(true));
}

#[test]
fn a_refused_press_says_why_beside_it() {
    let (mut cx, world) = opens(&THIS, vec![shed()]);
    opens_the_page_of(&mut cx, SHELL);
    world.borrow_mut().refuses = Some("account 1 owns no such node".into());
    click(&mut cx, SWITCH);
    let why = texts_of(&cx, "nodes-computer-refused").join("");
    assert!(why.contains("owns no such node"), "{why}");
    assert!(!is_on(&cx, SWITCH));
}

#[test]
fn a_reader_with_no_computer_is_told_that_whoever_has_one_can_run_it() {
    let (mut cx, _) = opens(&THIS, Vec::new());
    opens_the_page_of(&mut cx, SHELL);
    let none = "You have no computer here. Whoever has one can run it there.";
    assert_eq!(texts_of(&cx, "nodes-running-on-none"), [none]);
}

#[test]
fn a_program_that_runs_on_no_computer_and_one_nobody_runs_here_say_so() {
    let (mut cx, _) = opens(&THIS, vec![shed()]);
    for (program, says) in [
        (
            LEDGER,
            "ledger needs no computer: the workspace itself runs it.",
        ),
        ("example/lost", "This workspace runs no app called lost."),
    ] {
        opens_the_page_of(&mut cx, program);
        assert_eq!(texts_of(&cx, "nodes-running-nothing"), [says]);
        assert!(cx.find(SWITCH).is_none(), "{:?}", cx.texts());
    }
}

#[test]
fn a_program_the_network_has_yet_to_let_leads_to_where_that_is_voted() {
    let (mut cx, world) = opens(&THIS, vec![shed()]);
    world.borrow_mut().yet_to_let = Some(SHELL);
    opens_the_page_of(&mut cx, SHELL);
    assert!(cx.find("nodes-running-waits").is_some(), "{:?}", cx.texts());
    assert!(cx.find(SWITCH).is_none(), "{:?}", cx.texts());
    click(&mut cx, "nodes-running-to-software");
    let software = "duck://workshop-0a1b2c3d/@example/software/example/shell";
    assert_eq!(cx.host().visited(LinkPlace::Here), [software]);
}

#[test]
fn an_app_that_asks_for_what_this_page_cannot_name_is_not_run_from_here() {
    let part = |grants: Vec<Capability>, optional: Vec<Capability>| Part {
        asks: Permitted {
            grants: Grants {
                grants,
                targets: Vec::new(),
            },
            optional,
            ..Permitted::default()
        },
        is_let: true,
        runs_on: Vec::new(),
        more: false,
    };
    let (submit, later) = (Capability::Submit, Capability::Other(200));
    let refused = part(vec![submit, later], Vec::new()).unnamed();
    assert!(refused.unwrap().contains("too old to name"));
    let where_its_owner_alone_would = part(vec![submit], vec![later]).unnamed();
    assert_eq!(where_its_owner_alone_would, refused);
    let named = part(vec![submit], vec![Capability::Process]);
    assert_eq!(named.unnamed(), None);
}

#[test]
fn the_page_fits_a_phone_360_390_and_430_wide() {
    let (mut cx, _) = opens(&THIS, vec![shed()]);
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    opens_the_page_of(&mut cx, SHELL);
    cx.host().stream::<HostBefore>().send(false);
    cx.run_until_parked();
    view::testing::sweep(&mut cx, |cx| {
        assert!(cx.find(SWITCH).is_some(), "{:?}", cx.texts());
    });
}
