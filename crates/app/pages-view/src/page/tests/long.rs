use view::methods::StoreSet;

use super::left::{Chain, PLANS, at_plans_of, goes_to, line_id, quiet, seated};
use super::*;
use crate::more;

const SHORT: u64 = 100;
const LONG: u64 = 3_000;
/// Where every record of the first pane lies.
const SLOT: &str = "unsent/15/0e00000000000000/";

fn writes(cx: &mut TestAppContext, line: u64, words: &str) {
    cx.simulate_input(&crate::hand::field_id(line_id(line)), words);
    cx.run_until_parked();
}

fn says(cx: &TestAppContext, line: u64) -> Option<String> {
    cx.field_text(&crate::hand::field_id(line_id(line)))
}

/// How many keys the store was told since `from`, and how many bytes.
fn told_since(cx: &TestAppContext, from: usize) -> (usize, usize) {
    let sets = cx.host().requests::<StoreSet>();
    let bytes =
        |(key, words): &(String, Option<Vec<u8>>)| key.len() + words.as_ref().map_or(0, Vec::len);
    let told = &sets[from..];
    (told.len(), told.iter().map(bytes).sum())
}

/// What was typed so far lands, a while after it was written down.
fn lands(cx: &mut TestAppContext, chain: &Chain) {
    chain.takes_edits_of(&cx.host(), 15);
    cx.host().answer_held::<Submit<pages::Pages>>();
    cx.run_until_parked();
}

/// The app is gone, and a new one opens where no node answers.
fn opens_with_no_network(gone: &mut TestAppContext) -> (TestAppContext, Entity<Pages>) {
    gone.close();
    let mut cx = TestAppContext::new();
    let host = cx.host();
    host.share_store(&gone.host());
    quiet(&host);
    host.never::<view::methods::Query<pages::Pages>>();
    host.never::<Submit<pages::Pages>>();
    let session = host.stream::<HostSession>();
    let pages = cx.open::<Pages>();
    cx.memo_checks(false);
    session.send(seated(15));
    cx.run_until_parked();
    goes_to(&mut cx, &pages, PLANS);
    (cx, pages)
}

#[test]
fn a_letter_writes_as_much_of_a_long_page_as_of_a_short_one() {
    let [short, long] = [SHORT, LONG].map(|lines| {
        let (mut cx, _, _) = at_plans_of(lines);
        writes(&mut cx, 40, "line 40 a");
        let from = cx.host().requests::<StoreSet>().len();
        writes(&mut cx, 40, "line 40 ab");
        let waiting = told_since(&cx, from);
        let from = cx.host().requests::<StoreSet>().len();
        writes(&mut cx, 41, "line 41 a");
        (waiting, told_since(&cx, from))
    });
    assert_eq!(short, long, "keys and bytes told of a letter");
    let (_, bytes) = short.0;
    assert!(bytes < 1_000, "a letter wrote {bytes} bytes");
}

#[test]
fn a_letter_that_landed_moves_one_piece_of_a_long_page() {
    let [short, long] = [SHORT, LONG].map(|lines| {
        let (mut cx, _, chain) = at_plans_of(lines);
        writes(&mut cx, 40, "line 40 a");
        lands(&mut cx, &chain);
        let from = cx.host().requests::<StoreSet>().len();
        writes(&mut cx, 40, "line 40 ab");
        told_since(&cx, from)
    });
    assert_eq!(short, long, "keys and bytes told of a letter");
}

#[test]
fn a_long_page_cut_off_unsent_opens_with_its_words_and_no_network() {
    let (mut gone, _, _) = at_plans_of(LONG);
    writes(&mut gone, 700, "typed on a plane");
    writes(&mut gone, 2_900, "and more of it");
    let (cx, pages) = opens_with_no_network(&mut gone);
    assert_eq!(says(&cx, 700).as_deref(), Some("typed on a plane"));
    assert_eq!(says(&cx, 2_900).as_deref(), Some("and more of it"));
    assert_eq!(says(&cx, 2_999).as_deref(), Some("line 2999"));
    let lines = pages.read(|view| view.doc.as_ref().map(|doc| doc.rows.len()));
    assert_eq!(lines, Some(LONG as usize + 1), "every line of it");
}

#[test]
fn a_page_laid_otherwise_and_cut_off_opens_as_it_stood() {
    let (mut gone, pages, _) = at_plans_of(SHORT);
    writes(&mut gone, 40, "sent first");
    gone.simulate_field_key(&crate::hand::field_id(line_id(40)), "enter");
    gone.run_until_parked();
    writes(&mut gone, 7, "after the new line");
    let stood = |cx: &mut TestAppContext, pages: &Entity<Pages>| {
        cx.update(pages, |view, _, _| {
            let doc = view.doc.as_ref().expect("the page is open");
            let said = doc.rows.iter().map(|row| (row.id, row.says()));
            said.collect::<Vec<_>>()
        })
    };
    let was = stood(&mut gone, &pages);
    assert_eq!(was.len(), SHORT as usize + 2, "a line was put in");
    let (mut cx, pages) = opens_with_no_network(&mut gone);
    assert_eq!(stood(&mut cx, &pages), was);
}

#[test]
fn what_a_page_stands_on_leaves_the_device_as_it_closes() {
    let (mut cx, pages, chain) = at_plans_of(SHORT);
    writes(&mut cx, 40, "line 40 a");
    lands(&mut cx, &chain);
    let lies = cx.host().keys_kept(SLOT);
    let is_a_part = |key: &String| key.contains("heard-");
    assert!(lies.iter().any(is_a_part), "the next letter stands on them");
    assert!(!lies.contains(&format!("{SLOT}3/")), "none of it is unsent");
    goes_to(&mut cx, &pages, super::left::NOTES);
    assert_eq!(cx.host().keys_kept(SLOT), [SLOT]);
}

/// Holds what the last thing `act` does lowers, and the patches it sends, alike on a short page and
/// a long one.
fn draws_alike(act: impl Fn(&mut TestAppContext, &Entity<Pages>, &Chain)) {
    let [short, long] = [SHORT, LONG].map(|lines| {
        let (mut cx, pages, chain) = at_plans_of(lines);
        act(&mut cx, &pages, &chain);
        let ticks = cx.reports().iter();
        let drawn: Vec<(usize, usize)> = ticks.map(|tick| (tick.lowered, tick.patches)).collect();
        drawn
    });
    assert_eq!(short, long, "nodes lowered and patches sent, a tick each");
}

#[test]
fn a_letter_draws_as_much_of_a_long_page_as_of_a_short_one() {
    draws_alike(|cx, _, _| {
        writes(cx, 40, "line 40 a");
        cx.simulate_input(&crate::hand::field_id(line_id(40)), "line 40 ab");
    });
}

#[test]
fn a_new_line_draws_as_much_of_a_long_page_as_of_a_short_one() {
    draws_alike(|cx, _, _| {
        writes(cx, 40, "line 40 a");
        cx.simulate_field_key(&crate::hand::field_id(line_id(40)), "enter");
    });
}

#[test]
fn a_pane_dragged_past_every_width_a_page_lies_across_draws_as_much_of_a_long_one_as_of_a_short_one()
 {
    for [from, to] in [[1400., 800.], [800., 1400.]] {
        draws_alike(|cx, _, _| {
            cx.simulate_resize(from, 900.);
            cx.simulate_resize(to, 900.);
        });
    }
}

#[test]
fn a_scroll_draws_as_much_of_a_long_page_as_of_a_short_one() {
    draws_alike(|cx, _, _| {
        cx.simulate_range("pages-rows", 0..30);
        cx.simulate_range("pages-rows", 40..70);
    });
}

#[test]
fn anothers_edit_draws_as_much_of_a_long_page_as_of_a_short_one() {
    draws_alike(|cx, _, chain| {
        cx.simulate_range("pages-rows", 0..30);
        chain.edits(
            16,
            vec![pages::BlockEdit::EditText {
                block: line_id(20),
                rev: 0,
                edits: vec![pages::Splice {
                    at: 0,
                    delete: 0,
                    insert: "the ".into(),
                }],
            }],
        );
        cx.host().landed();
        cx.run_until_parked();
        assert_eq!(says(cx, 20).as_deref(), Some("the line 20"));
    });
}

#[test]
fn a_page_drawn_again_as_it_stands_draws_as_much_of_a_long_one_as_of_a_short_one() {
    draws_alike(|cx, pages, _| {
        writes(cx, 40, "line 40 a");
        cx.update(pages, |_, _, cx| cx.notify());
        cx.run_until_parked();
    });
}

/// How many bytes the frames that the last act drew took.
fn sent(cx: &TestAppContext) -> usize {
    cx.reports().iter().map(|tick| tick.bytes).sum()
}

#[test]
fn the_more_menu_opens_and_closes_over_a_long_page_as_over_a_short_one() {
    let [short, long] = [SHORT, LONG].map(|lines| {
        let (mut cx, _, _) = at_plans_of(lines);
        cx.simulate_resize(1400., 900.);
        cx.simulate_click(more::BUTTON);
        let pressed = sent(&cx);
        cx.simulate_bounds(more::ANCHOR, (900., 10.), (32., 32.));
        let opened = sent(&cx);
        assert!(cx.find(more::MENU).is_some());
        cx.simulate_dismiss(more::OVERLAY);
        assert!(cx.find(more::MENU).is_none());
        [pressed, opened, sent(&cx)]
    });
    for (short, long) in std::iter::zip(short, long) {
        assert!(
            long.abs_diff(short) < 100,
            "bytes sent of a short page and a long one: {short} {long}"
        );
    }
}
