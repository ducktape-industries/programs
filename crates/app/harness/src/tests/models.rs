//! ListModels: a provider's own list asked as the harness wire's GET /models of its route's
//! service and kept for ProviderModels, each ask's list replacing the one before.
use super::*;

fn listed(chain: &MockChain) -> Vec<(String, String)> {
    let query = Query::ProviderModels {
        provider: PROVIDER.into(),
        page: PageRequest::every(),
    };
    let Reply::ProviderModels(page) = chain.query(PROGRAM, &query).unwrap() else {
        panic!("harness answers a provider's models");
    };
    page.items
        .into_iter()
        .map(|row| (row.id, row.name))
        .collect()
}

#[test]
fn a_providers_listed_models_replace_the_list_asked_before() {
    let world = world();
    let chain = &world.chain;
    let route = set_route(&[(SERVICE, Wire::Harness)]);
    chain.submit(signed(ADA), PROGRAM, &route).unwrap();
    assert_eq!(listed(chain), Vec::new());
    let asks = [
        (
            2,
            3,
            vec![("claude-a", "Claude A"), ("claude-b", "Claude B")],
        ),
        (4, 5, vec![("claude-c", "Claude C")]),
    ];
    for (asked_at, answered_at, offered) in asks {
        chain.at(asked_at, 0);
        let ask = Op::ListModels {
            provider: PROVIDER.into(),
        };
        chain.submit(signed(ADA), PROGRAM, &ask).unwrap();
        let (request, head) = open_request(chain);
        chain.at(answered_at, 0);
        assert_eq!(
            (head.method, path(&head)),
            (http::Method::Get, model_wire::LISTED)
        );
        let rows: Vec<Value> = offered
            .iter()
            .map(|(id, name)| json!({ "id": id, "name": name }))
            .collect();
        answer_raw(
            chain,
            request.id,
            Answer::Output(response(200, json!(rows))),
        );
        let expected: Vec<(String, String)> = offered
            .iter()
            .map(|(id, name)| (id.to_string(), name.to_string()))
            .collect();
        assert_eq!(listed(chain), expected);
    }
}

#[test]
fn a_route_naming_the_retired_adapted_wire_is_refused() {
    let world = world();
    let route = set_route(&[(SERVICE, Wire::Adapted)]);
    let refused = world.chain.submit(signed(ADA), PROGRAM, &route);
    assert!(refused.is_err(), "{refused:?}");
}
