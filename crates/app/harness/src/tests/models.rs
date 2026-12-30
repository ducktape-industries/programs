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
        crate::models::kept(&ctx, PROVIDER.into(), offered.collect()).unwrap();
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

#[test]
fn an_agent_hears_that_its_provider_lists_no_model_it_names() {
    let world = super::schedule::schemed();
    let chain = &world.chain;
    let thread = world.opened("stronger", "think with the strongest", Some(WINDOW));
    let ask = json!({ "list_models": { "provider": PROVIDER } });
    let ask = json!({ "program": PROGRAM, "op": ask });
    super::schedule::turn(&world, 3, &[("list", "network_call", ask)]);
    let (request, _) = open_request(chain);
    chain.at(5, 0);
    let offered = json!([{ "id": "claude-a", "name": "Claude A" }]);
    answer_raw(chain, &request, Answer::Output(response(200, offered)));
    let settings = |model: &str| {
        json!({
            "compact_at": null,
            "max_tokens": 4096,
            "model": model,
            "provider": PROVIDER,
            "service": null,
            "thinking": null,
        })
    };
    let change = json!({ "change_model": {
        "thread": thread,
        "expected": settings("claude-a"),
        "destination": settings("claude-z"),
        "compact": false,
    } });
    let write = |path: &str, model: &str| {
        let front = format!("provider = \"{PROVIDER}\"\nmodel = \"{model}\"\nmax_tokens = 4096");
        json!({ "path": path, "content": format!("+++\n{front}\n+++\nYou are Kiki.\n") })
    };
    let calls = [
        (
            "change",
            "network_call",
            json!({ "program": PROGRAM, "op": change }),
        ),
        (
            "unlisted",
            "files_write",
            write("/shared/kiki.md", "claude-z"),
        ),
        (
            "listed",
            "files_write",
            write("/shared/mimi.md", "claude-a"),
        ),
    ];
    super::schedule::turn(&world, 6, &calls);
    let said = format!("{PROVIDER} lists no model claude-z");
    let refusal = super::schedule::refused(chain, thread, "change");
    assert!(refusal.contains(&said), "{refusal}");
    assert!(refusal.contains("It lists claude-a"), "{refusal}");
    let written = super::schedule::answered(chain, thread, "unlisted");
    let note = written["note"].as_str().unwrap();
    assert!(note.starts_with(&said), "{note}");
    let written = super::schedule::answered(chain, thread, "listed");
    let note = written["note"].as_str().unwrap();
    assert!(!note.contains("lists no model"), "{note}");
    for named in ["ChangeModel", "thinking", "server_tools", "web_search"] {
        assert!(note.contains(named), "{named}: {note}");
    }
}
