use super::*;

fn ordered_by(owners: Vec<u64>) -> Net {
    Net {
        models: vec![
            model_account(ANTHROPIC, "claude-8-1", None),
            model_account(ANTHROPIC, "claude-8-2", None),
        ],
        model_order: vec!["claude-8-2".into(), "claude-8-1".into()],
        model_owners: Some(1),
        owners_group: owners,
        ..Net::default()
    }
}

fn accounts_shown(net: Net) -> Vec<String> {
    let (mut cx, _) = seated(net, EDDY);
    cx.simulate_click("agents-accounts");
    cx.run_until_parked();
    cx.texts()
}

fn moves_shown(shown: &[String]) -> bool {
    shown.iter().any(|text| text == "Up" || text == "Down")
}

#[test]
fn accounts_stand_in_models_order_and_an_owner_moves_them() {
    let shown = accounts_shown(ordered_by(vec![EDDY]));
    let at = |name: &str| shown.iter().position(|text| text.contains(name));
    let (first, second) = (at("claude-8-2"), at("claude-8-1"));
    assert!(first.is_some() && first < second, "{shown:?}");
    assert!(shown.iter().any(|text| text == "Down"), "{shown:?}");
    assert!(shown.iter().any(|text| text == "Up"), "{shown:?}");
}

#[test]
fn one_outside_the_owners_group_sees_no_up_or_down() {
    let shown = accounts_shown(ordered_by(vec![ADA]));
    assert!(!moves_shown(&shown), "{shown:?}");
}

#[test]
fn no_one_moves_an_account_while_model_names_no_owners_group() {
    let net = Net {
        model_owners: None,
        ..ordered_by(vec![EDDY])
    };
    let shown = accounts_shown(net);
    assert!(!moves_shown(&shown), "{shown:?}");
}
