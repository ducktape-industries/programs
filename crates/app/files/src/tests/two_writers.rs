//! One path two write at once: what the second is told, and what the program does when what he
//! asks for stands already.
use ::program::code;

use super::guards::{ADA, BO, chain, guard, only_me, record, run, write};
use super::*;

#[test]
fn a_commit_with_no_base_says_the_path_is_taken() {
    let host = host();
    let made = commit(&host, ada(), None, vec![put(&host, "/shared/plan", "hers")]).unwrap();
    let op = Op::Commit {
        base: None,
        message: String::new(),
        changes: vec![put(&host, "/shared/plan", "his")],
    };
    let refusal = refused(&host, bo(), op);
    assert_eq!(refusal.code, code::STALE);
    let said = "/shared/plan is there already, and a commit with no base writes over nothing";
    assert!(refusal.message.starts_with(said), "{}", refusal.message);
    assert_eq!(head(&host), Some(made));
}

#[test]
fn guarding_twice_and_unguarding_twice_change_nothing() {
    let chain = chain();
    write(&chain, ADA, "/docs/a").unwrap();
    guard(&chain, ADA, "/docs").unwrap();
    let policy = only_me(&chain, ADA, "/docs");
    let kept = record(&chain, "/docs").expect("the guard is recorded");
    assert_eq!(guard(&chain, ADA, "/docs"), Ok(()));
    let again = record(&chain, "/docs").expect("it still is");
    assert_eq!((again.owner, again.policy), (kept.owner, policy));
    assert_eq!(
        write(&chain, BO, "/docs/b"),
        Err(code::UNAUTHORIZED.to_string())
    );
    let path = "/docs".to_owned();
    let unguard = Op::Unguard { path };
    assert_eq!(run(&chain, ADA, &unguard), Ok(()));
    assert_eq!(run(&chain, ADA, &unguard), Ok(()));
    assert_eq!(record(&chain, "/docs"), None);
}
