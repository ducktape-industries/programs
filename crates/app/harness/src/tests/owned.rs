use super::*;
use crate::retired::{KeptRoute, PASSED, PREFERRED_SERVICES, PROVIDER_ROUTES, RouteService};
use crate::state::CONVERSATIONS;

#[test]
fn harness_claims_its_agents_conversations_and_the_routes_it_keeps_until_retired() {
    assert_eq!(PROVIDER_ROUTES.kind(), Some("harness.route"));
    assert_eq!(CONVERSATIONS.kind(), Some("harness.agent-conversation"));
}

fn kept_routes(world: &World) {
    let chain = &world.chain;
    let ctx = chain.host(&harness()).exec(chain.env(harness()));
    let relay = RouteService {
        service: "relay".into(),
        wire: Wire::Harness,
    };
    for provider in ["anthropic", "openai"] {
        let route = KeptRoute {
            provider: provider.into(),
            owner: world.ada,
            services: vec![relay.clone()],
        };
        PROVIDER_ROUTES.put(&ctx, &provider.to_owned(), &route);
    }
    PREFERRED_SERVICES.put(&ctx, &(world.ada, "anthropic".into()), &vec![relay]);
    PASSED.put(&ctx, &7, &vec!["relay".into()]);
}

fn left(world: &World) -> usize {
    let chain = &world.chain;
    let ctx = chain.host(&harness()).query(chain.env(harness()));
    let every = PageRequest::every();
    PROVIDER_ROUTES.range(&ctx, &every).unwrap().items.len()
        + PREFERRED_SERVICES.range(&ctx, &every).unwrap().items.len()
        + PASSED.range(&ctx, &every).unwrap().items.len()
}

#[test]
fn retire_routes_lets_a_bounded_page_of_the_kept_rows_go_a_call_until_none_is_left() {
    let world = world();
    kept_routes(&world);
    assert_eq!(left(&world), 4);
    let retire = Op::RetireRoutes { limit: 3 };
    world.chain.submit(signed(ADA), PROGRAM, &retire).unwrap();
    assert_eq!(left(&world), 1, "three rows a call of three");
    world.chain.submit(signed(ADA), PROGRAM, &retire).unwrap();
    assert_eq!(left(&world), 0);
    let done = world
        .chain
        .submit(signed(ADA), PROGRAM, &retire)
        .unwrap_err();
    assert_eq!(done.code, code::NOT_FOUND);
}

#[test]
fn an_upgrade_leaves_the_routes_to_their_owner_and_lets_the_rest_go() {
    let mut world = world();
    world.chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    let chain = &world.chain;
    let route = |provider: &str| PROVIDER_ROUTES.key(&provider.to_owned());
    kept_routes(&world);
    let owned = |provider| ownership::Adopted {
        key: route(provider),
        owner: ownership::Party::Account(world.ada),
        kind: Some("harness.route".into()),
        rule: ownership::Rule::OwnerOnly,
    };
    let adopt = ownership::Op::Adopt {
        items: ["anthropic", "openai"].map(owned).into(),
    };
    chain
        .submit(Origin::Program(harness()), ownership::PROGRAM, &adopt)
        .unwrap();
    let walk = b"routes retired";
    let unwalked = |key: &[u8]| key.windows(walk.len()).any(|at| at == walk);
    chain
        .host(&harness())
        .borrow_mut()
        .state
        .retain(|key, _| !unwalked(key));
    chain.submit(signed(BO), PROGRAM, &Op::CarryOn).unwrap();
    assert_eq!(left(&world), 2, "the two routes");
    let walked = chain
        .host(&harness())
        .borrow()
        .state
        .keys()
        .any(|key| unwalked(key));
    assert!(walked, "the walk is marked at its end");
    let retire = Op::RetireRoutes { limit: 64 };
    let refused = chain.submit(signed(BO), PROGRAM, &retire).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    chain.submit(signed(ADA), PROGRAM, &retire).unwrap();
    assert_eq!(left(&world), 0);
}

#[test]
fn an_agents_manager_claims_who_starts_its_conversations_and_its_policy_decides() {
    let mut world = world();
    world.chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    let chain = &world.chain;
    let agent = world.agent;
    let claim = Op::ClaimConversations { agent };
    let refused = chain.submit(signed(BO), PROGRAM, &claim).unwrap_err();
    assert_eq!(
        refused.code,
        code::UNAUTHORIZED,
        "only its manager claims it"
    );
    chain.submit(signed(ADA), PROGRAM, &claim).unwrap();
    chain.submit(signed(ADA), PROGRAM, &claim).unwrap();
    let Reply::ClaimKey(key) = chain.query(PROGRAM, &Query::ClaimKey { agent }).unwrap() else {
        panic!("the claim's key");
    };
    let query = ownership::Query::Record {
        program: PROGRAM.into(),
        key,
    };
    let ownership::Reply::Record(Some(owned)) = chain.query(ownership::PROGRAM, &query).unwrap()
    else {
        panic!("the guard recorded the claim");
    };
    assert_eq!(owned.owner, ownership::Party::Account(world.ada));
    assert_eq!(owned.kind.as_deref(), Some("harness.agent-conversation"));
    let anyone = access::Op::Set {
        program: PROGRAM.into(),
        key: crate::conversation_key(agent),
        list: Some(::program::Ownership::Anyone),
    };
    chain.submit(signed(ADA), "access", &anyone).unwrap();
    let new = Op::NewThread { agent };
    let refused = chain.submit(signed(BO), PROGRAM, &new).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED, "its manager's alone");
    let open = ownership::Op::Create {
        name: "open".into(),
        write: ownership::Writers::Anyone,
    };
    let opened = chain
        .submit(signed(ADA), ownership::PROGRAM, &open)
        .unwrap();
    let relink_open = ownership::Op::Relink {
        program: PROGRAM.into(),
        key: CONVERSATIONS.key(&agent),
        policy: abi::decode(&opened).unwrap(),
    };
    chain
        .submit(signed(ADA), ownership::PROGRAM, &relink_open)
        .unwrap();
    chain.submit(signed(BO), PROGRAM, &new).unwrap();
    let strict = ownership::Op::Create {
        name: "mine".into(),
        write: ownership::Writers::Owner,
    };
    let made = chain
        .submit(signed(ADA), ownership::PROGRAM, &strict)
        .unwrap();
    let policy: ownership::PolicyId = abi::decode(&made).unwrap();
    let relink = ownership::Op::Relink {
        program: PROGRAM.into(),
        key: CONVERSATIONS.key(&agent),
        policy,
    };
    chain
        .submit(signed(ADA), ownership::PROGRAM, &relink)
        .unwrap();
    for op in [Op::NewThread { agent }, Op::ForkThread { agent }] {
        let error = chain.submit(signed(BO), PROGRAM, &op).unwrap_err();
        assert_eq!(error.code, code::UNAUTHORIZED, "{op:?}");
    }
    chain.submit(signed(ADA), PROGRAM, &new).unwrap();
}

#[test]
fn adopt_owners_gives_every_agent_its_managers_conversations_row_and_knows_no_model_kind() {
    adopts_owners(world());
}

#[test]
fn adopt_owners_records_its_rows_under_any_id_harness_is_seated_at() {
    adopts_owners(world_as(ELSEWHERE));
}

fn adopts_owners(mut world: World) {
    let id = harness();
    world.chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    let chain = &world.chain;
    let mut after = None;
    loop {
        let op = Op::AdoptOwners {
            kind: "harness.agent-conversation".into(),
            after,
            limit: 2,
        };
        let next: Option<Vec<u8>> =
            abi::decode(&chain.submit(signed(BO), &id, &op).unwrap()).unwrap();
        if next.is_none() {
            break;
        }
        after = next;
    }
    let models = Op::AdoptOwners {
        kind: "harness.model".into(),
        after: None,
        limit: 2,
    };
    let refused = chain.submit(signed(BO), &id, &models).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
    let query = ownership::Query::Effective {
        program: id.clone(),
        key: CONVERSATIONS.key(&world.agent),
    };
    let ownership::Reply::Policy(Some(conversations)) =
        chain.query(ownership::PROGRAM, &query).unwrap()
    else {
        panic!("the row is recorded");
    };
    assert_eq!(
        (conversations.name.as_str(), &conversations.owner),
        (ownership::ONLY_ME, &ownership::Party::Account(world.ada))
    );
    let new = Op::NewThread { agent: world.agent };
    let refused = chain.submit(signed(BO), &id, &new).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    chain.submit(signed(ADA), &id, &new).unwrap();
}

#[test]
fn ownership_knows_an_agents_conversations_by_the_key_they_always_had() {
    let kept = [b"conversations/".as_slice(), &8u64.to_be_bytes()].concat();
    assert_eq!(crate::owned_key(8), kept);
}
