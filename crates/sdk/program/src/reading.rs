//! A query one program asks another for an account it runs: the account and the query in one
//! envelope, which the asked program's context carries as `reads_for`. The envelope says whom the
//! read is for; identity says whether the asking program runs that account.
use borsh::{BorshDeserialize, BorshSerialize};

use crate::{AccountNumber, Env, Error, Origin, invalid, unauthorized};

const FOR_ACCOUNT: &[u8] = b"\xffreads for";

#[derive(BorshSerialize, BorshDeserialize)]
struct ForAccount {
    account: AccountNumber,
    query: Vec<u8>,
}

pub fn reads_for(account: AccountNumber, query: Vec<u8>) -> Vec<u8> {
    let mut asked = FOR_ACCOUNT.to_vec();
    asked.extend(abi::encode(&ForAccount { account, query }));
    asked
}

pub(crate) fn opened(env: &Env, request: &[u8]) -> Result<Option<(AccountNumber, Vec<u8>)>, Error> {
    let Some(sealed) = request.strip_prefix(FOR_ACCOUNT) else {
        return Ok(None);
    };
    let Origin::Program(_) = &env.origin else {
        return Err(unauthorized(
            "a query for an account comes from a program that runs it: a key reads as its own account",
        ));
    };
    let ForAccount { account, query } = abi::decode(sealed)
        .map_err(|_| invalid("a query for an account names it, then the query"))?;
    if query.starts_with(FOR_ACCOUNT) {
        return Err(invalid("a query for an account holds no other one"));
    }
    Ok(Some((account, query)))
}

#[cfg(not(target_arch = "wasm32"))]
pub fn asked_within(request: &[u8]) -> Vec<u8> {
    let sealed = request.strip_prefix(FOR_ACCOUNT);
    match sealed.map(abi::decode::<ForAccount>) {
        Some(Ok(asked)) => asked.query,
        Some(Err(_)) | None => request.to_vec(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ExecCtx, MockHost, Program, QueryCtx, code};

    struct WhoReads;

    impl Program for WhoReads {
        const NAME: &'static str = "who-reads";
        type Op = ();
        type Query = u8;
        type Reply = (u8, Option<AccountNumber>);

        fn execute(_: &ExecCtx, (): ()) -> Result<(), Error> {
            Ok(())
        }

        fn query(ctx: &QueryCtx, asked: u8) -> Result<Self::Reply, Error> {
            Ok((asked, ctx.reads_for()))
        }
    }

    fn ask(origin: Origin, request: &[u8]) -> Result<(u8, Option<AccountNumber>), Error> {
        let host = MockHost::default();
        let env = Env {
            origin,
            ..MockHost::env("who-reads")
        };
        crate::query::<WhoReads>(&host.query(env), request)?;
        Ok(abi::decode(&host.borrow().response).unwrap())
    }

    fn runner() -> Origin {
        Origin::Program("harness".into())
    }

    #[test]
    fn a_program_asks_for_the_account_it_names_and_a_bare_query_names_none() {
        assert_eq!(ask(runner(), &[7]).unwrap(), (7, None));
        assert_eq!(
            ask(runner(), &reads_for(21, vec![7])).unwrap(),
            (7, Some(21))
        );
    }

    #[test]
    fn a_key_never_names_whom_it_reads_for_and_an_envelope_holds_no_other() {
        let by_a_key = ask(Origin::Signed(vec![1]), &reads_for(21, vec![7]));
        assert_eq!(by_a_key.unwrap_err().code, code::UNAUTHORIZED);
        let within = reads_for(15, reads_for(21, vec![7]));
        assert_eq!(
            ask(runner(), &within).unwrap_err().code,
            code::INVALID_INPUT
        );
    }
}
