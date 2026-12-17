use super::*;

#[test]
fn the_shared_catalog_tool_reads_offers_before_any_workspace_is_running() {
    let world = world();
    let chain = &world.chain;
    let name = "app-catalog";
    let register = egress::Op::Register {
        service: name.into(),
    };
    let assign = egress::Op::Assign {
        service: name.into(),
        nodes: vec![NODE.to_vec()],
    };
    for op in [register, assign] {
        chain.submit(signed(ADA), egress::PROGRAM, &op).unwrap();
    }
    let serve = egress::Op::Serve {
        services: vec![SERVICE.into(), RELAY.into(), name.into()],
    };
    chain
        .submit(signed(&NODE), egress::PROGRAM, &serve)
        .unwrap();
    let tool = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../sdk/founding-procedure/src/procedure/app_catalog.toml"
    ));
    commit(chain, ADA, "/shared/tools/app_catalog.toml", tool);
    let thread = world.opened("m1", "What can I add?", Some(WINDOW));
    let calls = [("offers", "app_catalog", json!({}))];
    turn(chain, 3, &calls);
    chain.at(5, 0);
    let [row] = assigned(chain, name).try_into().unwrap();
    assert_eq!(row.delivery, egress::Delivery::Whole);
    assert_eq!(head_of(&row).method, http::Method::Post);
    assert_eq!(target(&row), "/");
    assert_eq!(body(chain, &row), json!({}));
    let page = json!({"halo": abi::hex(&NODE), "offered": [], "next": null});
    answer(chain, &row, Answer::Output(response(200, page.clone())));
    assert_eq!(json_result(chain, thread, "offers")["catalog"], page);
}
