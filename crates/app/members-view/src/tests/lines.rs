//! The list of a network with a thousand people: which rows a draw builds, and where its reader
//! stands as accounts come and go, a page is read on and the list is narrowed.
use abi::open::Open;

use super::phone::on_a_phone;
use super::*;

const LINES: &str = "members-lines";
const PAGE: usize = 20;

fn people(many: u64) -> Vec<identity::Account> {
    let one = |number: u64| {
        let device = key(&number.to_be_bytes(), "phone");
        person(number, &format!("person {number}"), vec![device])
    };
    (1..=many).map(one).collect()
}

fn opened(
    answers: impl Fn(identity::Query) -> Result<identity::Reply, Error> + 'static,
    touch: bool,
) -> TestAppContext {
    let mut cx = TestAppContext::new();
    respond(&mut cx);
    cx.host().handle::<Query<Identity>>(answers);
    cx.open::<Members>();
    if touch {
        on_a_phone(&mut cx);
    }
    cx.run_until_parked();
    cx
}

fn listing(many: u64, touch: bool) -> TestAppContext {
    opened(knows(people(many)), touch)
}

fn becomes(
    cx: &mut TestAppContext,
    answers: impl Fn(identity::Query) -> Result<identity::Reply, Error> + 'static,
) {
    cx.host().handle::<Query<Identity>>(answers);
    cx.host().stand::<Identity>().moved();
    cx.run_until_parked();
}

fn rows(cx: &TestAppContext) -> Vec<u64> {
    let keys = cx.node(LINES).children().iter().filter_map(Node::key);
    keys.filter_map(|key| key.strip_prefix("members-row-")?.parse().ok())
        .collect()
}

fn is_active(cx: &TestAppContext, number: u64) -> bool {
    let row = cx.interactivity(&format!("members-row-{number}"));
    row.aria.active_descendant
}

#[test]
fn one_persons_change_draws_as_many_rows_among_a_thousand_as_among_a_hundred() {
    for touch in [false, true] {
        let drawn = [100, 1_000].map(|many| {
            let mut cx = listing(many, touch);
            let mut accounts = people(many);
            accounts[1].card.name = "anew".into();
            becomes(&mut cx, knows(accounts));
            assert!(cx.has_text("anew"));
            let is_drawn = |number: &u64| cx.find(&format!("members-row-{number}")).is_some();
            (1..=many).filter(is_drawn).count()
        });
        assert_eq!(drawn[0], drawn[1], "touch {touch}");
    }
}

#[test]
fn who_comes_and_goes_elsewhere_moves_no_row_on_screen() {
    for touch in [false, true] {
        let mut cx = listing(100, touch);
        cx.simulate_range(LINES, 40..60);
        let before = rows(&cx);
        assert!(before.contains(&50) & !before.contains(&3), "{before:?}");
        let mut accounts = people(100);
        accounts.remove(2);
        let keys = vec![key(SCOUT, "sandbox")];
        accounts.push(agent(200, "scout", 50, identity::Life::Active { keys }));
        becomes(&mut cx, knows(accounts));
        assert_eq!(rows(&cx), before, "touch {touch}");
    }
}

#[test]
fn another_chip_or_other_words_show_the_list_from_its_top() {
    let mut cx = listing(100, false);
    cx.simulate_range(LINES, 40..60);
    cx.simulate_click("members-chip-1");
    assert_eq!(rows(&cx).first(), Some(&1));
    cx.simulate_range(LINES, 40..60);
    assert_ne!(rows(&cx).first(), Some(&1));
    cx.simulate_input("members-filter", "person");
    cx.run_until_parked();
    assert_eq!(rows(&cx).first(), Some(&1));
}

#[test]
fn the_keys_bring_a_row_in_and_a_jump_draws_none_between() {
    for touch in [false, true] {
        let mut cx = listing(1_000, touch);
        cx.simulate_focus("members-list");
        for _ in 0..30 {
            cx.simulate_key_down("members-list", "down");
        }
        cx.run_until_parked();
        assert!(is_active(&cx, 31), "touch {touch}");
        for (to, number, left) in [("end", 1_000, 500), ("home", 1, 500)] {
            cx.simulate_key_down("members-list", to);
            cx.run_until_parked();
            assert!(is_active(&cx, number), "{to}, touch {touch}");
            assert!(!rows(&cx).contains(&left), "{to}, touch {touch}");
        }
    }
}

pub(super) fn is_a_search(query: &identity::Query) -> bool {
    let search = |which: &Which| matches!(which, Which::Named { .. });
    matches!(query, identity::Query::Find { which, .. } if search(which))
}

fn by_pages(
    accounts: Vec<identity::Account>,
) -> impl Fn(identity::Query) -> Result<identity::Reply, Error> {
    let knows = knows(accounts);
    move |query| {
        let from = match &query {
            identity::Query::Find {
                which: Which::Of(_),
                page,
            } if page.limit.is_none() => page.after.as_ref().map(|after| after[0]),
            _ => return knows(query),
        };
        let from = from.map_or(0, usize::from);
        let identity::Reply::Listed(mut listed) = knows(query)? else {
            panic!("a page of accounts")
        };
        let found = &mut listed.accounts;
        let to = from + PAGE;
        found.next = (found.items.len() > to).then(|| vec![to as u8]);
        found.items = found.items.drain(..).skip(from).take(PAGE).collect();
        Ok(identity::Reply::Listed(listed))
    }
}

#[test]
fn show_more_lists_the_next_page_and_keeps_the_keyboard_while_more_are_left() {
    for touch in [false, true] {
        let mut cx = opened(by_pages(people(60)), touch);
        assert_eq!(rows(&cx), (1..=20).collect::<Vec<u64>>(), "touch {touch}");
        cx.simulate_focus("members-people-more");
        cx.simulate_click("members-people-more");
        cx.run_until_parked();
        assert_eq!(rows(&cx), (1..=40).collect::<Vec<u64>>(), "touch {touch}");
        let held = cx.focused().and_then(Node::key);
        assert_eq!(held, Some("members-people-more"), "touch {touch}");
        cx.simulate_click("members-people-more");
        cx.run_until_parked();
        assert_eq!(rows(&cx), (1..=60).collect::<Vec<u64>>(), "touch {touch}");
        assert!(cx.find("members-people-more").is_none());
    }
}

#[test]
fn a_next_page_that_is_refused_says_why_in_the_place_of_its_press() {
    for touch in [false, true] {
        let mut cx = opened(by_pages(people(60)), touch);
        cx.host()
            .refuse::<Query<Identity>>("unavailable", "identity is restarting");
        cx.simulate_click("members-people-more");
        cx.run_until_parked();
        assert!(cx.has_text("identity is restarting"), "touch {touch}");
        assert!(cx.find("members-people-more").is_none(), "touch {touch}");
        assert_eq!(rows(&cx), (1..=20).collect::<Vec<u64>>(), "touch {touch}");
        cx.host().handle::<Query<Identity>>(by_pages(people(60)));
        cx.simulate_click("members-people-more-retry");
        cx.run_until_parked();
        assert_eq!(rows(&cx), (1..=40).collect::<Vec<u64>>(), "touch {touch}");
    }
}

#[test]
fn an_account_that_moves_among_those_found_is_drawn_where_it_moved() {
    let mut cx = listing(3, false);
    cx.simulate_input("members-filter", "person");
    cx.run_until_parked();
    assert_eq!(rows(&cx), [1, 2, 3]);
    let knows = knows(people(3));
    becomes(&mut cx, move |query| {
        let is_search = is_a_search(&query);
        let mut reply = knows(query)?;
        if let (true, identity::Reply::Listed(found)) = (is_search, &mut reply) {
            found.accounts.items.rotate_right(1);
        }
        Ok(reply)
    });
    assert_eq!(rows(&cx), [3, 1, 2]);
}

fn a_scout_among_people(
    held_at_most: u64,
) -> impl Fn(identity::Query) -> Result<identity::Reply, Error> {
    let mut accounts = people(45);
    let keys = vec![key(SCOUT, "sandbox")];
    let life = identity::Life::Active { keys };
    accounts.push(agent(200, "person's scout", 1, life));
    let knows = knows(accounts);
    move |query| {
        let asked = match &query {
            identity::Query::Find { page, .. } if is_a_search(&query) => page.limit,
            _ => None,
        };
        let mut reply = knows(query)?;
        if let (Some(asked), identity::Reply::Listed(listed)) = (asked, &mut reply) {
            let found = &mut listed.accounts;
            let held = asked.min(held_at_most);
            found.next = (found.items.len() as u64 > held).then(|| vec![held as u8]);
            found.items.truncate(held as usize);
            found.items[0] = Open::carried(Vec::new());
        }
        Ok(reply)
    }
}

#[test]
fn a_kind_found_on_a_later_page_alone_is_read_on_to_past_an_account_that_does_not_read() {
    let mut cx = opened(a_scout_among_people(u64::MAX), false);
    cx.simulate_click("members-chip-2");
    cx.simulate_input("members-filter", "person");
    cx.run_until_parked();
    assert_eq!(rows(&cx), [200], "{:?}", cx.texts());
    cx.simulate_click("members-chip-3");
    cx.run_until_parked();
    let said = cx.has_text("No programs have this name or number.");
    assert!(said, "{:?}", cx.texts());
}

#[test]
fn a_search_its_program_cuts_short_says_more_are_left_and_ends() {
    let mut cx = opened(a_scout_among_people(20), false);
    cx.simulate_click("members-chip-2");
    cx.simulate_input("members-filter", "person");
    cx.run_until_parked();
    assert!(cx.has_text("Nothing matches so far"), "{:?}", cx.texts());
}
