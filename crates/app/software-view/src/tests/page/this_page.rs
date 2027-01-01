//! The newer version of this page, where something else that is new does not fit: what says so is this page,
//! so nothing it finds of another app keeps a newer page away.
use super::*;

const PAGE: &str = "example/software";
const NEW_PAGE: u8 = 55;
const START: &str = "apps-update-checked";
const LOOKS_AGAIN: &str =
    "Once Software has changed, look here again: its new version may take what does not fit now.";

fn new_page(code: u8) -> Offered {
    Offered {
        roles: vec![software_trait::NAME.into()],
        ..offered(PAGE, "Software", code)
    }
}

fn takes_its_role(code: u8) -> Step {
    Step {
        change: Change::Publish {
            entry: programs::Entry {
                program: PAGE.into(),
                code: blob(code),
                params: vec![9],
            },
            roles: vec![software_trait::NAME.into()],
        },
        expected: Some(blob(LIVE)),
        after: Vec::new(),
    }
}

#[test]
fn it_goes_with_what_fits_where_the_programs_it_would_wait_for_does_not() {
    let (mut cx, chain) = on_chain(Network {
        runs: vec![("programs", 4), ("identity", 5), (CROSSPOND, 6), (PAGE, 9)],
        programs_offered: KEEPS_OTHERWISE,
        offers: vec![new_page(NEW_PAGE)],
        ..Network::default()
    });
    press(&mut cx, "apps-update-all");
    reads(&cx, &[say!(it_cannot_read_all_that), LOOKS_AGAIN]);
    press(&mut cx, START);
    let goes = both().into_iter().chain([takes_its_role(NEW_PAGE)]);
    assert_eq!(asked(&cx), [vote(goes.collect())]);
    agreed(&mut cx, &chain);
    comes(&mut cx, &chain, LANDS);
    assert!(!cx.has_text(LOOKS_AGAIN), "{:?}", cx.texts());
}

#[test]
fn what_this_page_finds_in_its_interface_keeps_it_from_nothing() {
    let mut cx = network(Network {
        runs: vec![(PAGE, 9)],
        offers: vec![new_page(KEEPS_OTHERWISE)],
        fills: vec![(software_trait::NAME, PAGE)],
        ..Network::default()
    });
    press(&mut cx, &format!("app-{PAGE}"));
    press(&mut cx, "apps-update");
    assert_eq!(asked(&cx), [vote(vec![to(PAGE, KEEPS_OTHERWISE, 9)])]);
}

#[test]
fn it_goes_after_the_programs_that_fits_as_any_app_that_takes_on_a_role() {
    let (mut cx, chain) = on_chain(Network {
        runs: vec![("programs", 4), ("identity", 5), (CROSSPOND, 6), (PAGE, 9)],
        offers: vec![new_page(KEEPS_OTHERWISE)],
        ..Network::default()
    });
    press(&mut cx, "apps-update-all");
    reads(&cx, &["It goes once Programs has changed."]);
    press(&mut cx, START);
    let first = named(&["programs", "identity", CROSSPOND]);
    assert_eq!(asked(&cx).iter().map(changed).collect::<Vec<_>>(), [first]);
    agreed(&mut cx, &chain);
    comes(&mut cx, &chain, LANDS);

    press(&mut cx, &format!("app-{PAGE}"));
    press(&mut cx, "apps-update");
    let page = vote(vec![takes_its_role(KEEPS_OTHERWISE)]);
    assert_eq!(asked(&cx).last(), Some(&page));
}

#[test]
fn it_stays_while_it_would_ask_what_runs_here_for_something_that_does_not_know_it() {
    let mut cx = network(Network {
        runs: vec![(CROSSPOND, 6), (PAGE, 9)],
        crosspond_offered: KEEPS_OTHERWISE,
        offers: vec![new_page(SCREEN_ALONE)],
        ..Network::default()
    });
    press(&mut cx, "apps-update-all");
    reads(
        &cx,
        &["Crosspond has to be updated first. It does not fit here either."],
    );
    has_none(&cx, &[START]);
    assert!(!cx.has_text(LOOKS_AGAIN), "{:?}", cx.texts());
}

#[test]
fn it_stays_while_it_needs_newer_rules() {
    let mut cx = network(Network {
        runs: vec![(PAGE, 9)],
        offers: vec![new_page(NEEDS_NEWER)],
        ..Network::default()
    });
    press(&mut cx, &format!("app-{PAGE}"));
    press(&mut cx, "apps-update");
    reads(&cx, &[say!(it_needs_newer_rules_than)]);
    has_none(&cx, &[START]);
    assert!(asked(&cx).is_empty());
}
