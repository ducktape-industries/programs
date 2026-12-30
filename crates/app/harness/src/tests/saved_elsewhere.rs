//! What a node keeps answered about an agent rests on the files that agent is made of: a file saved
//! elsewhere moves no row it was read from, so nobody is asked again.
use super::*;

#[test]
fn a_file_saved_elsewhere_moves_nothing_that_an_agents_setup_or_steps_were_read_from() {
    let world = world();
    let chain = &world.chain;
    commit(chain, ADA, "/shared/tools/README.md", "not a tool");
    commit(chain, ADA, "/shared/notes.md", "one");
    let thread = world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    model_says(
        chain,
        json!([tool_use("first", "network_accounts", json!({}))]),
        "tool_use",
    );
    chain.at(4, 0);
    let_call_run(chain, "first");
    let page = PageRequest::every;
    let stood = |asked: Query| {
        let (answer, standing) = chain.stand(|| chain.query::<Query, Reply>(PROGRAM, &asked));
        assert!(answer.is_ok(), "{asked:?}: {answer:?}");
        (asked, standing)
    };
    let kept_up_to_date = [
        Query::Setups { page: page() },
        Query::Card { agent: world.agent },
        Query::ToolKinds { agent: world.agent },
        Query::Moments {
            thread,
            kinds: Vec::new(),
            page: page(),
        },
    ];
    let kept_up_to_date = kept_up_to_date.map(stood);
    for (path, text) in [
        ("/shared/notes.md", "two"),
        ("/shared/new/notes.md", "three"),
    ] {
        commit(chain, ADA, path, text);
        for (asked, standing) in &kept_up_to_date {
            let moved = chain.moved(standing);
            assert!(
                moved.is_empty(),
                "once {path} is saved, {asked:?} is asked again for {moved:?}"
            );
        }
    }
    let (_, setups) = stood(Query::Setups { page: page() });
    commit(chain, ADA, CONFIG, &md(&scout()));
    let moved = chain.moved(&setups);
    assert!(!moved.is_empty(), "its settings file was written over");
}
