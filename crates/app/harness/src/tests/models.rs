//! ListModels: a provider's own list asked as the harness wire's GET /models of its pool and kept
//! for ProviderModels, each ask's list replacing the one before by the models that changed.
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
            (head.method.clone(), path(&head)),
            (http::Method::Get, model_wire::LISTED)
        );
        let rows: Vec<Value> = offered
            .iter()
            .map(|(id, name)| json!({ "id": id, "name": name }))
            .collect();
        answer_raw(chain, &request, Answer::Output(response(200, json!(rows))));
        let expected: Vec<(String, String)> = offered
            .iter()
            .map(|(id, name)| (id.to_string(), name.to_string()))
            .collect();
        assert_eq!(listed(chain), expected);
    }
}

#[test]
fn a_list_asked_again_writes_only_the_models_that_changed() {
    let world = world();
    let chain = &world.chain;
    let host = chain.host(PROGRAM);
    let written = |offered: &[(&str, &str)]| -> Vec<Vec<u8>> {
        let offered = offered.iter().map(|(id, name)| model_wire::Offered {
            id: id.to_string(),
            name: name.to_string(),
            priority: None,
            draws: false,
        });
        host.borrow_mut().touched.clear();
        let ctx = host.exec(chain.env(PROGRAM));
        crate::models::kept(&ctx, PROVIDER, offered.collect()).unwrap();
        host.borrow().touched.keys().cloned().collect()
    };
    let key = |id: &str| crate::state::PROVIDER_MODELS.key(&(PROVIDER.to_owned(), id.to_owned()));
    let [a, b, c] = ["claude-a", "claude-b", "claude-c"].map(key);
    let first = [("claude-a", "Claude A"), ("claude-b", "Claude B")];
    assert_eq!(written(&first), [a, b.clone()]);
    assert_eq!(written(&first), Vec::<Vec<u8>>::new());
    let released = [("claude-a", "Claude A"), ("claude-c", "Claude C")];
    assert_eq!(written(&released), [b, c]);
    let expected = released.map(|(id, name)| (id.to_owned(), name.to_owned()));
    assert_eq!(listed(chain), expected);
}
