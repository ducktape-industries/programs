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
    crate::usage::COMPLETE.remove(&chain.host(PROGRAM).exec(chain.env(PROGRAM)));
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
    let index = |limit| {
        let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
        crate::usage::index_page(&ctx, limit)
    };
    assert!(index(0).is_err());
    assert!(index(1).unwrap());
    assert!(!usage(&world).history_complete);
    while index(PageRequest::default().limit()).unwrap() {}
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
    assert!(!index(1).unwrap());
    assert_eq!(usage(&world), after);
}

#[test]
fn a_founded_networks_usage_falls_short_of_nothing() {
    let world = world();
    assert!(usage(&world).history_complete);
    let stats = Query::UsageStats {
        agent: world.agent,
        from: 0,
        to: 3_600_000,
        facets: UsageFacets::Models,
        step: None,
        spreads: None,
        page: PageRequest::every(),
    };
    let Reply::UsageStats(stats) = world.chain.query(PROGRAM, &stats).unwrap() else {
        panic!()
    };
    assert!(stats.complete);
}

#[test]
fn usage_of_a_day_to_come_is_refused_with_todays_own_numbers() {
    let world = world();
    let chain = &world.chain;
    chain.at(3, 1_798_228_200_000);
    let asked = |from: u64| {
        let query = Query::UsageByAgent {
            from,
            to: from + 86_400_000,
            page: PageRequest::every(),
        };
        chain.query(PROGRAM, &query).map(drop::<Reply>)
    };
    asked(1_798_156_800_000).unwrap();
    asked(1_798_310_400_000).unwrap_err();
    let refusal = asked(1_798_675_200_000).unwrap_err();
    assert_eq!(
        refusal.message,
        "from 1798675200000 is 2026-12-31T00:00:00Z, which has not come: it is 2026-12-25T19:50:00Z now, and today in UTC is from 1798156800000 to 1798243200000"
    );
}
