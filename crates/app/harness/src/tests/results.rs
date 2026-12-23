//! A program other than conversations telling an agent through attribution: a result it tells
//! the agent, made by another account, wakes it as a notice; a reason harness does not hear wakes
//! no one.
use super::*;

struct Reporter;

impl ::program::Program for Reporter {
    const NAME: &'static str = "reporter";
    type Op = attribution::Relation;
    type Query = ();
    type Reply = ();

    fn execute(ctx: &::program::ExecCtx, relation: attribution::Relation) -> Result<(), Error> {
        let report = attribution::Report {
            object: attribution::Object::new(
                "request",
                String::from_utf8_lossy(&relation.detail).into_owned(),
            )?,
            revision: 1,
            actor: attribution::Actor::Account(ctx.sender_account()?),
            relations: vec![attribution::Noted {
                recipient: relation.recipient,
                reason: relation.reason,
                detail: relation.detail,
                strength: Some(attribution::Strength::Quiet),
            }],
            transfers: Vec::new(),
        };
        ctx.emit(
            attribution::PROGRAM,
            &attribution::Op::Report(report),
            ::program::Reply::None,
        );
        Ok(())
    }

    fn query(_: &::program::QueryCtx, _: ()) -> Result<(), Error> {
        Ok(())
    }
}

#[test]
fn a_result_another_account_tells_the_agent_wakes_it() {
    let mut world = world();
    world.chain.seat::<Reporter>("reporter");
    let told = |reason, object: &str| attribution::Relation {
        recipient: world.agent,
        reason,
        detail: object.as_bytes().to_vec(),
    };
    let unheard = told(attribution::Reason::Defined("seen".into()), "1");
    world
        .chain
        .submit(signed(ADA), "reporter", &unheard)
        .unwrap();
    assert!(world.threads().is_empty());
    let result = told(attribution::Reason::Result, "2");
    world
        .chain
        .submit(signed(ADA), "reporter", &result)
        .unwrap();
    assert_eq!(world.threads().len(), 1);
}
