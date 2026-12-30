//! What the access role is asked: a program that says itself whose its keys are is answered by the rule
//! that every op goes by.
use super::*;
use crate::Kept;

#[test]
fn the_program_answers_what_the_role_is_asked() {
    conformance::answers::<access_role::Contract, Access>();
}

fn asked_by(
    chain: &MockChain,
    origin: Origin,
    needs: Vec<Need>,
    kept: &[(&str, u64)],
) -> Result<Reply, Error> {
    let kept = kept.iter().map(|(key, owner)| Kept {
        key: (*key).to_owned(),
        resource: Resource::owned(Party::Account(*owner)),
    });
    let query = Query::JudgeOwn {
        actor: vec![Party::Account(ADA)],
        needs,
        kept: kept.collect(),
    };
    chain.query_as(origin, PROGRAM, &query)
}

#[test]
fn a_program_is_answered_by_whose_it_says_its_keys_are() {
    let chain = chain();
    let notes = || Origin::Program("notes".into());
    let asked = |need: Need, kept: &[(&str, u64)]| {
        let Reply::Judged(refusal) = asked_by(&chain, notes(), vec![need], kept).unwrap() else {
            panic!("JudgeOwn answers a refusal or none")
        };
        refusal
    };
    own(&chain, BEA, "docs", None);
    set(&chain, BEA, "docs", Some(Ownership::Owner)).unwrap();
    let refusal = asked(Need::write("docs/a"), &[("docs/a", ADA), ("docs", BEA)]);
    let said = refusal.expect("the list on docs lets BEA alone write");
    assert!(said.contains("the list on docs allows"), "{said}");
    let by_the_owner_above = [("docs/a", BEA), ("docs", ADA)];
    assert_eq!(asked(Need::delete("docs/a"), &by_the_owner_above), None);
}

#[test]
fn a_program_that_leaves_out_whose_a_key_above_is_gets_no_answer() {
    let chain = chain();
    let needs = || vec![Need::write("docs/a")];
    let notes = Origin::Program("notes".into());
    let refused = asked_by(&chain, notes, needs(), &[("docs/a", ADA)]).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
    assert!(refused.message.contains("whose docs is"), "{refused}");
    let whole = [("docs/a", ADA), ("docs", ADA)];
    let refused = asked_by(&chain, signed(ADA), needs(), &whole).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
}
