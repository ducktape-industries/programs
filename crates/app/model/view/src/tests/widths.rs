//! The page laid out as wide as it is in a pane of 700 and in windows of 1100, 1280, 1440, 1660, 1920 and
//! 2560: whatever an account has to say, its bars begin and end where every other's do, and the page ends where
//! its rows do.
use view::testing::laid::{Laid, laid};

use super::*;

const PAGE_WIDTHS: [f32; 7] = [668., 796., 976., 1136., 1356., 1616., 2256.];
const WIDEST: f32 = 1080.;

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
    let meters = ["one", "two"];
    assert!(cx.find("account-usage-anthropic-out").is_none());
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
    }
}

#[test]
fn the_bar_stands_under_the_name_at_every_width() {
    let cx = with_one_limit_with_two_and_signed_out();
    for width in PAGE_WIDTHS {
        let page = page(&cx, width);
        let name = page.place("account-who-anthropic-one").expect("a name");
        let meter = page.place("account-usage-anthropic-one").expect("a meter");
        assert!(meter.top >= name.bottom, "{width}");
        let row = page.place("account-anthropic-one").expect("the account");
        assert_eq!(meter.right, row.right, "{width}");
    }
}

#[test]
fn the_menu_uses_only_the_first_line_and_reaches_into_the_phone_margin() {
    let mut first = held("one", Some("work@home"), State::Ready);
    first.observations.periods = vec![seen("seven_day", 750_000), seen("seven_day_fable", 0)];
    let mut next = reads("two", State::Ready, &["seven_day"]);
    next.account.owner = 16;
    let accounts = vec![first, next];
    let (mut cx, _) = seated(accounts.clone());
    cx.simulate_touch(true);
    cx.simulate_resize(402., 874.);
    cx.run_until_parked();
    let drawn = page(&cx, 402.);
    let at = |id: &str| drawn.place(id).expect(id);
    let row = at("account-anthropic-one");
    let menu = at("account-more-anthropic-one");
    let left = at("account-left-anthropic-one");
    assert_eq!((menu.width(), menu.height()), (44., 44.));
    assert!(menu.right > row.right && menu.right <= 402.);
    assert!(menu.top <= left.top && menu.bottom > left.bottom);
    assert_eq!(left.right, menu.left);
    assert_eq!(at("account-login-anthropic-one").right, row.right);
    assert_eq!(at("account-usage-anthropic-one").right, row.right);
    assert_eq!(at("account-usage-anthropic-two").right, row.right);
    assert!(cx.find("account-more-anthropic-two").is_none());
    let second = at("account-anthropic-two");
    let calls = [("one", 16), ("one", 16)];
    for working in [&calls[..], &calls[..1], &[]] {
        answering(&cx, accounts.clone(), working);
        cx.host().stand::<model::Model>().moved();
        cx.run_until_parked();
        let current = page(&cx, 402.);
        assert_eq!(current.place("account-anthropic-two"), Some(second));
    }
    tap(&mut cx, "account-more-anthropic-one");
    assert!(cx.find("account-sheet-remove").is_some());
}
