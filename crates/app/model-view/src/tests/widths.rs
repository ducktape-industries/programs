//! The page laid out as wide as it is in a pane of 700 and in windows of 1100, 1280, 1440, 1660, 1920 and
//! 2560: whatever an account has to say, its bars begin and end where every other's do, and the page ends where
//! its rows do.
use view::testing::laid::{Laid, laid};

use super::*;

const PAGE_WIDTHS: [f32; 7] = [668., 796., 976., 1136., 1356., 1616., 2256.];
const HAS_ROOM_FOR_THE_USAGE_BESIDE_THE_NAME: f32 = 796.;
const WIDEST: f32 = 1620.;

fn reads(name: &str, state: State, windows: &[&str]) -> AccountStatus {
    let mut account = held(name, None, state);
    let periods = windows.iter().map(|window| seen(window, 1_000_000));
    account.observations.periods = periods.collect();
    account
}

fn with_one_limit_with_two_and_signed_out() -> TestAppContext {
    let revoked = State::Lapsed("revoked".into());
    let accounts = vec![
        reads("one", State::Ready, &["seven_day"]),
        reads("two", State::Ready, &["seven_day", "codex/secondary"]),
        reads("out", revoked, &["seven_day"]),
    ];
    let (mut cx, _) = seated(accounts);
    cx.run_until_parked();
    cx
}

fn page(cx: &TestAppContext, width: f32) -> Laid {
    laid(cx.node("models-column"), cx.styles(), width)
}

#[test]
fn every_accounts_bars_are_as_long_at_any_width() {
    let cx = with_one_limit_with_two_and_signed_out();
    assert!(cx.find("account-again-anthropic-out").is_some());
    let meters = [
        "one-seven_day",
        "two-seven_day",
        "two-codex/secondary",
        "out-seven_day",
    ];
    for width in PAGE_WIDTHS {
        let page = page(&cx, width);
        let ends = meters.map(|meter| {
            let id = format!("account-usage-anthropic-{meter}");
            let meter = page.place(&id).expect("a meter");
            (meter.left, meter.right)
        });
        assert!(ends.iter().all(|one| *one == ends[0]), "{width}: {ends:?}");
    }
}

#[test]
fn the_page_ends_where_its_rows_do_and_grows_no_wider_than_they_read_well() {
    let cx = with_one_limit_with_two_and_signed_out();
    for width in PAGE_WIDTHS {
        let page = page(&cx, width);
        let end = |id: &str| page.place(id).expect(id).right;
        let row = end("account-anthropic-one");
        assert_eq!(row, width.min(WIDEST));
        assert_eq!(end("accounts-add"), row, "{width}");
        assert_eq!(end("accounts-of-anthropic"), row, "{width}");
    }
}

#[test]
fn the_usage_stands_beside_the_name_from_a_window_of_1100_on() {
    let cx = with_one_limit_with_two_and_signed_out();
    for width in PAGE_WIDTHS {
        let page = page(&cx, width);
        let name = page.place("account-who-anthropic-one").expect("a name");
        let meter = page.place("account-usage-anthropic-one-seven_day");
        let is_beside = meter.expect("a meter").top < name.bottom;
        let has_room = width >= HAS_ROOM_FOR_THE_USAGE_BESIDE_THE_NAME;
        assert_eq!(is_beside, has_room, "{width}");
    }
}
