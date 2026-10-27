use super::*;

fn usage(world: &World) -> UsagePage {
    let Reply::Usage(page) = world
        .chain
        .query(
            PROGRAM,
            &Query::Usage {
                agent: world.agent,
                from: 0,
                to: 1,
                page: PageRequest::every(),
            },
        )
        .unwrap()
    else {
        panic!()
    };
    page
}

#[test]
fn history_cursor_resumes_idempotently_and_same_block_fork_is_not_new_usage() {
    let world = world();
    let chain = &world.chain;
    let parent = world.opened("m1", "remember", Some(WINDOW));
    chain.at(3, 0);
    model_says(chain, json!([{"type":"text","text":"noted"}]), "end_turn");
    let before = usage(&world);
    let output = chain
        .submit(signed(ADA), PROGRAM, &Op::ForkThread { agent: world.agent })
        .unwrap();
    let fork: u64 = abi::decode(&output).unwrap();
    assert_ne!(fork, parent);
    assert!(!before.history_complete);
    assert!(
        chain
            .submit(signed(ADA), PROGRAM, &Op::IndexUsage { limit: 0 })
            .is_err()
    );
    chain
        .submit(signed(ADA), PROGRAM, &Op::IndexUsage { limit: 1 })
        .unwrap();
    assert!(!usage(&world).history_complete);
    chain
        .submit(
            signed(ADA),
            PROGRAM,
            &Op::IndexUsage {
                limit: PageRequest::default().limit(),
            },
        )
        .unwrap();
    let after = usage(&world);
    assert!(after.history_complete);
    assert_eq!(after.records.items.len(), before.records.items.len());
    let models: Vec<_> = after
        .records
        .items
        .iter()
        .filter(|r| matches!(r.kind, UsageKind::Model { .. }))
        .collect();
    assert_eq!(models.len(), 1);
    assert_eq!(models[0].conversation, parent);
    chain
        .submit(signed(ADA), PROGRAM, &Op::IndexUsage { limit: 1 })
        .unwrap();
    assert_eq!(usage(&world), after);
}
