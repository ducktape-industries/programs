use super::*;

fn asked(cx: &TestAppContext) -> Vec<harness::Op> {
    cx.host().requests::<Submit<harness::Harness>>()
}

fn list() -> harness::Op {
    harness::Op::ListModels {
        provider: ANTHROPIC.into(),
    }
}

fn create_form(phone: bool) -> (TestAppContext, Shared) {
    let (mut cx, net) = seated(Net::default(), EDDY);
    if phone {
        cx.simulate_touch(true);
        cx.simulate_resize(390., 844.);
        cx.run_until_parked();
    }
    cx.simulate_click("agents-create");
    cx.run_until_parked();
    (cx, net)
}

fn pick(cx: &mut TestAppContext) {
    cx.simulate_click("create-provider-anthropic");
    cx.run_until_parked();
}

#[test]
fn an_account_that_is_only_handed_work_is_no_provider_an_agent_can_ask() {
    let mut net = Net::default();
    let handed = model::handed::PROVIDER;
    net.models.push(model_account(handed, "plan", None));
    let (mut cx, _) = seated(net, EDDY);
    cx.simulate_click("agents-create");
    cx.run_until_parked();
    assert!(cx.find("create-provider-anthropic").is_some());
    let picked = cx.find(&format!("create-provider-{handed}"));
    assert!(picked.is_none(), "{:?}", cx.texts());
}

#[test]
fn each_pick_of_a_provider_asks_it_for_its_models_and_draws_the_ones_it_adds() {
    for phone in [false, true] {
        let (mut cx, net) = create_form(phone);
        let node = cx.host().stand::<harness::Harness>();
        assert_eq!(asked(&cx), [], "reading the form only reads");
        pick(&mut cx);
        assert_eq!(asked(&cx), [list()]);
        assert!(
            cx.find("create-model-claude-listed").is_some(),
            "{:?}",
            cx.texts()
        );
        assert!(
            cx.has_text(&crate::ui::model_pick::off_the_list(ANTHROPIC)),
            "{:?}",
            cx.texts()
        );
        let released = (ANTHROPIC, "claude-released", "Claude Released");
        net.borrow_mut().listed.push(released);
        node.moved();
        cx.run_until_parked();
        assert!(
            cx.find("create-model-claude-released").is_some(),
            "{:?}",
            cx.texts()
        );
        pick(&mut cx);
        assert_eq!(asked(&cx), [list(), list()]);
    }
}

#[test]
fn a_provider_that_refuses_its_list_leaves_the_one_it_gave_before() {
    let (mut cx, _) = create_form(false);
    cx.host()
        .refuse::<Submit<harness::Harness>>("wrong_state", "provider anthropic listed no models");
    pick(&mut cx);
    assert!(
        cx.find("create-model-claude-listed").is_some(),
        "{:?}",
        cx.texts()
    );
}
