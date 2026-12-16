use super::*;
use crate::ui::accounts::{ABOUT, ORDER};

fn accounts() -> Net {
    let mut grant = model_account(ANTHROPIC, "last", None);
    grant.account.kind = model::Kind::Grant;
    grant.account.state = model::State::Lapsed("session ended".into());
    Net {
        models: vec![
            model_account(ANTHROPIC, "a-longer-account-name", None),
            model_account(ANTHROPIC, "first", None),
            grant,
            model_account("openai", "only", None),
        ],
        model_order: vec![
            "first".into(),
            "a-longer-account-name".into(),
            "last".into(),
        ],
        model_owners: Some(1),
        owners_group: vec![EDDY],
        halo: vec![(NODE_KEY.to_vec(), vec!["ducktape-industries/model"])],
        ..Net::default()
    }
}

fn actions(cx: &TestAppContext, key: &str, up: bool, down: bool) {
    let bar = cx.node(&format!("account-actions-{key}"));
    let slots = bar.children();
    let expected = [
        up.then(|| format!("account-up-{key}")),
        down.then(|| format!("account-down-{key}")),
        Some(format!("account-remove-{key}")),
    ];
    assert_eq!(slots.len(), expected.len());
    let mut share = div().flex_1().min_w_0();
    let equal = share.style();
    for (slot, action) in slots.iter().zip(expected) {
        let style = &cx.styles()[slot.style().unwrap()];
        assert_eq!(style.flex_basis, equal.flex_basis);
        assert_eq!(style.flex_grow, equal.flex_grow);
        assert_eq!(style.min_size.width, equal.min_size.width);
        let press = slot.children().first().and_then(wire::Node::key);
        assert_eq!(press, action.as_deref());
    }
}

#[test]
fn words_wrap_above_stable_positions_even_at_the_ends_of_each_provider() {
    let (mut cx, _) = phone(accounts(), EDDY);
    tap(&mut cx, &["agents-accounts"]);
    view::testing::sweep(&mut cx, |cx| {
        let shown = cx.texts();
        let titles = shown.iter().filter(|s| *s == "Model accounts");
        assert_eq!(titles.count(), 1);
        assert!(cx.find("accounts-page-caption").is_none());
        let intro = cx.style("accounts-intro");
        assert_eq!(intro.padding.left, Some(design::space::BLOCK.into()));
        assert_eq!(intro.padding.right, intro.padding.left);
        let column = div().flex_col().style().flex_direction;
        assert_eq!(intro.flex_direction, column);
        let paragraphs = cx.node("accounts-intro").children();
        for (line, text) in paragraphs.iter().zip([ABOUT, ORDER]) {
            assert_eq!(line.children()[0].text(), Some(text));
        }
        actions(cx, "anthropic-first", false, true);
        actions(cx, "anthropic-a-longer-account-name", true, true);
        actions(cx, "anthropic-last", true, false);
        actions(cx, "openai-only", false, false);
        assert!(cx.has_text("has to sign in again: session ended"));
        tap(cx, &["account-again-anthropic-last"]);
        assert!(cx.has_text("Sign in again: last"));
        assert!(cx.find("account-kind").is_none());
        tap(cx, &["accounts-add", "accounts-add"]);
        for choice in ["account-kind", "account-node"] {
            assert_eq!(cx.style(choice).flex_direction, column);
        }
        tap(cx, &["account-kind-2", "account-node-0"]);
        assert!(cx.find("account-key").is_some());
        tap(cx, &["accounts-add"]);
        assert!(cx.find("account-form").is_none());
    });
}

#[test]
fn the_buttons_still_target_the_named_account_in_its_provider() {
    let (mut cx, _) = phone(accounts(), EDDY);
    tap(
        &mut cx,
        &[
            "agents-accounts",
            "account-down-anthropic-first",
            "account-up-anthropic-last",
            "account-remove-openai-only",
        ],
    );
    assert_eq!(
        cx.host().requests::<Submit<model::Model>>(),
        [
            model::Op::Order {
                provider: ANTHROPIC.into(),
                name: "first".into(),
                at: 1,
            },
            model::Op::Order {
                provider: ANTHROPIC.into(),
                name: "last".into(),
                at: 1,
            },
            model::Op::Remove {
                provider: "openai".into(),
                name: "only".into(),
            },
        ]
    );
}
