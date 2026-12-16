use super::*;

fn key(byte: u8) -> Vec<u8> {
    vec![byte; 32]
}

#[test]
fn the_form_offers_each_node_running_model_with_the_connected_one_first() {
    let net = Net {
        models: Vec::new(),
        halo: vec![
            (
                key(0xa1),
                vec!["ducktape-industries/compute", "ducktape-industries/model"],
            ),
            (key(0xb2), vec!["ducktape-industries/compute"]),
            (key(0xc3), vec!["ducktape-industries/model"]),
        ],
        here: Some(key(0xc3)),
        ..Net::default()
    };
    let (mut cx, _) = seated(net, EDDY);
    cx.simulate_click("agents-accounts");
    cx.run_until_parked();
    cx.simulate_click("accounts-add");
    cx.run_until_parked();
    let shown = cx.texts();
    let at = |text: &str| shown.iter().position(|shown| shown == text);
    let connected = at("c3c3 · this app's node");
    let other = at("a1a1");
    assert!(connected.is_some() && other.is_some(), "{shown:?}");
    assert!(
        connected < other,
        "the connected node comes first: {shown:?}"
    );
    assert_eq!(at("b2b2"), None, "a node without model: {shown:?}");
}

#[test]
fn a_node_that_reports_no_storage_leaves_the_nodes_in_halos_order() {
    let net = Net {
        models: Vec::new(),
        halo: vec![
            (key(0xa1), vec!["ducktape-industries/model"]),
            (key(0xc3), vec!["ducktape-industries/model"]),
        ],
        here: None,
        ..Net::default()
    };
    let (mut cx, _) = seated(net, EDDY);
    cx.simulate_click("agents-accounts");
    cx.run_until_parked();
    cx.simulate_click("accounts-add");
    cx.run_until_parked();
    let shown = cx.texts();
    let at = |text: &str| shown.iter().position(|shown| shown == text);
    let (first, second) = (at("a1a1"), at("c3c3"));
    assert!(first.is_some() && first < second, "{shown:?}");
}

#[test]
fn the_accounts_show_though_halo_refuses_the_node_read() {
    let net = Net {
        halo: vec![(key(0xa1), vec!["ducktape-industries/model"])],
        halo_refuses: true,
        ..Net::default()
    };
    let (mut cx, _) = seated(net, EDDY);
    cx.simulate_click("agents-accounts");
    cx.run_until_parked();
    let shown = cx.texts();
    assert!(shown.iter().any(|text| text.contains("team")), "{shown:?}");
    cx.simulate_click("accounts-add");
    cx.run_until_parked();
    let shown = cx.texts();
    let says_no_node = |text: &String| text.starts_with("No node runs model");
    assert!(!shown.iter().any(says_no_node), "{shown:?}");
}

#[test]
fn the_form_offers_each_node_running_model_under_the_id_model_runs_as() {
    let net = Net {
        models: Vec::new(),
        halo: vec![
            (key(0xa1), vec!["ducktape-industries/model"]),
            (key(0xb2), vec!["ducktape-industries/compute"]),
        ],
        model_runs_as: "ducktape-industries/model",
        here: None,
        ..Net::default()
    };
    let (mut cx, _) = seated(net, EDDY);
    cx.simulate_click("agents-accounts");
    cx.run_until_parked();
    cx.simulate_click("accounts-add");
    cx.run_until_parked();
    let shown = cx.texts();
    let at = |text: &str| shown.iter().position(|shown| shown == text);
    assert!(at("a1a1").is_some(), "{shown:?}");
    assert_eq!(at("b2b2"), None, "a node without model: {shown:?}");
}
