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
fn each_pick_of_a_provider_asks_it_for_its_models_and_draws_the_ones_it_adds() {
    for phone in [false, true] {
        let (mut cx, net) = create_form(phone);
        let changes = cx.host().stream::<Changes<harness::Harness>>();
        assert_eq!(asked(&cx), [], "reading the form only reads");
        pick(&mut cx);
        assert_eq!(asked(&cx), [list()]);
        assert!(
            cx.find("create-model-claude-listed").is_some(),
            "{:?}",
            cx.texts()
        );
        assert!(
            cx.has_text(&crate::create::off_the_list(ANTHROPIC)),
            "{:?}",
            cx.texts()
        );
        net.borrow_mut().listed.push("claude-released");
        changes.send(Some(Change {
            height: 9011,
            keys: vec![Written::Route.key()],
        }));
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
