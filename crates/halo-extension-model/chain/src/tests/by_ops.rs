//! What is left of the sign-ins that went by ops: each op and query of theirs refused with what to do
//! instead, and their rows gone with an upgrade, which ends whoever still waits on one.
use contract::on_chain::{GONE, Joining, Login, Named, SignInReport};

use super::*;

#[allow(deprecated)]
#[test]
fn an_op_or_query_a_sign_in_went_by_is_refused_with_where_it_is_done() {
    let chain = chain();
    let account = registered(&("anthropic".into(), "team".into()), None);
    let again = || Joining::Again {
        name: "team".into(),
    };
    let (number, to) = (7, [5; 32]);
    let ops = [
        Op::OpenSignIn {
            provider: "anthropic".into(),
            account: again(),
            node: None,
            helper: None,
        },
        Op::FinishSignIn {
            number,
            returned: "c0de".into(),
        },
        Op::ReportSignIn {
            number,
            report: SignInReport::Failed("it ran out".into()),
        },
        Op::AddKey {
            provider: "anthropic".into(),
            account: again(),
            node: NODE.to_vec(),
            sealed: vec![1],
        },
        Op::AskLogin {
            account: account.clone(),
            to,
        },
        Op::ReportLogin {
            account,
            to,
            named: Named::Unnamed("no email".into()),
        },
    ];
    for op in ops {
        let signed = Origin::Signed(OWNER_KEY.to_vec());
        let refused = chain.submit(signed, PROGRAM, &op).unwrap_err();
        assert_eq!(
            (refused.code.as_str(), refused.message.as_str()),
            (code::INVALID_INPUT, GONE)
        );
    }
    let queries = [
        Query::SignIns { opener: 15 },
        Query::Login {
            provider: "anthropic".into(),
            name: "team".into(),
        },
    ];
    for query in queries {
        let answered: Result<Reply, Error> = chain.query(PROGRAM, &query);
        let refused = answered.unwrap_err();
        assert!(refused.message.contains(GONE), "{refused}");
    }
}

#[test]
fn an_upgrade_clears_what_those_sign_ins_kept_and_ends_who_waits_on_one() {
    let chain = chain();
    let register = abi::kernel::identity::Ask::RegisterProgram {
        program: HARNESS.into(),
    };
    chain
        .kernel(identity::PROGRAM, abi::kernel::Ask::Identity(register))
        .unwrap();
    let key: Key = ("anthropic".into(), "team".into());
    let to = [5; 32];
    let pieces = [
        abi::encode(&("sign-in", 7_u64)),
        abi::encode(&("login", key.clone(), to)),
    ];
    for name in ["first", "second"] {
        let add = Op::Add {
            node: NODE.to_vec(),
            name: name.into(),
            base: BASE.into(),
            kind: Kind::Key,
            sealed: b"sealed".to_vec(),
        };
        chain
            .submit(
                Origin::Signed(OWNER_KEY.to_vec()),
                HARNESS,
                &Fake::Call(add),
            )
            .unwrap();
    }
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let waited = CHECKED_FOR.waited.all(&ctx).unwrap();
    assert_eq!(waited.len(), 2, "each waits for its account to be checked");
    for ((piece, ticket), instead) in waited.into_iter().zip(pieces) {
        CHECKED_FOR.waited.remove(&ctx, &(piece, ticket));
        CHECKED_FOR.waited.insert(&ctx, &(instead, ticket));
    }
    Map::<u64, Vec<u8>>::new("sign-in/").put(&ctx, &7, &vec![1]);
    Map::<Key, Login>::new("login/").put(&ctx, &key, &Login { to, named: None });
    Set::<(Vec<u8>, u64)>::new("to-sign-in/").insert(&ctx, &(NODE.to_vec(), 7));
    Set::<(u64, u64)>::new("sign-in-of/").insert(&ctx, &(15, 7));
    Item::<u64>::new("last-sign-in").put(&ctx, &7);
    Set::<(Vec<u8>, Key)>::new("to-name/").insert(&ctx, &(NODE.to_vec(), key));
    moves::walked(
        || chain.host(PROGRAM).exec(chain.env(PROGRAM)),
        crate::upgrade::MOVES,
    );
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    assert!(CHECKED_FOR.left.all(&ctx).unwrap().is_empty());
    assert!(CHECKED_FOR.waited.all(&ctx).unwrap().is_empty());
    let left = |prefix: &str| ctx.scan(::program::Range::prefix(prefix));
    for prefix in [
        "sign-in",
        "to-sign-in",
        "last-sign-in",
        "login/",
        "to-name/",
    ] {
        assert!(left(prefix).is_empty(), "{prefix}");
    }
}
