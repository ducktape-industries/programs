use super::*;
use crate::state::CONVERSATIONS;

#[test]
fn harness_claims_its_agents_conversations() {
    assert_eq!(CONVERSATIONS.kind(), Some("harness.agent-conversation"));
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
fn ownership_knows_an_agents_conversations_by_the_key_they_always_had() {
    let kept = [b"conversations/".as_slice(), &8u64.to_be_bytes()].concat();
    assert_eq!(crate::owned_key(8), kept);
}

#[test]
fn an_agents_conversations_are_called_by_its_name_and_open_there() {
    let world = world();
    let key = crate::owned_key(world.agent);
    let what = resource_trait::What::Item { key };
    let asked = resource_trait::Query::Describe { what };
    let asked = ::program::within::Sealed::of::<resource_trait::Op>(&asked);
    let answer = world.chain.query(PROGRAM, &asked).unwrap();
    let resource_trait::Reply::Described(Some(named)) = answer else {
        panic!("its agent's conversations are named")
    };
    let label = named.label.unwrap();
    assert_eq!(label.title, "Scout");
    assert_eq!(label.path, [world.agent.to_string()]);
}
