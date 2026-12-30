use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use super::{Feature, LeftOut, op, query};
use crate::asks::Asked;
use crate::schema::judge::{BuiltAgainst, Runs, Unmet, meets};
use crate::schema::{Callee, contract, interface, part};
use crate::{Error, Interface, Program, QueryCtx, code};

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Op {
    Ring,
    Tune { bell: u8 },
}

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Query {
    Bells,
    Tuned { bell: u8 },
}

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Reply {
    Bells(u64),
    Tuned(bool),
}

const TUNING: &str = "Nobody can tune a bell here.";

struct Tower;

impl Interface for Tower {
    const NAME: &'static str = "bells-role";
    const BY_ROLE: bool = true;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ROLE: Option<&'static str> = Some("bells");
    const OPTIONAL: &'static [Feature] = &[Feature {
        name: "tuning",
        without: TUNING,
        asked: &["op Tune", "query Tuned"],
    }];
}

mod plain {
    use super::{BorshDeserialize, BorshSchema, BorshSerialize};

    #[derive(Debug, PartialEq, BorshSerialize, BorshDeserialize, BorshSchema)]
    pub enum Op {
        Ring,
    }

    #[derive(Debug, PartialEq, BorshSerialize, BorshDeserialize, BorshSchema)]
    pub enum Query {
        Bells,
    }

    #[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
    pub enum Reply {
        Bells(u64),
    }
}

struct Plain<const SAYS_SO: bool>;

impl<const SAYS_SO: bool> Program for Plain<SAYS_SO> {
    const NAME: &'static str = "org/tower";
    type Op = plain::Op;
    type Query = plain::Query;
    type Reply = plain::Reply;
    const TABLES: &'static [crate::schema::Table] = &[];
    const FILLS: &'static [&'static str] = &["bells"];
    const LEAVES_OUT: &'static [LeftOut] = match SAYS_SO {
        true => &[LeftOut::of::<Tower>("tuning")],
        false => &[],
    };

    fn query(_: &QueryCtx, _: plain::Query) -> Result<plain::Reply, Error> {
        Err(Error::new(code::UNSUPPORTED, "only its shapes are read"))
    }
}

fn runs<const SAYS_SO: bool>() -> Runs {
    let interface = borsh::to_vec(&interface::<Plain<SAYS_SO>>()).unwrap();
    let routes = b"Bells Bells\n".to_vec();
    Runs::of("org/tower", Ok(Some(interface)), Ok(Some(routes)))
}

#[test]
fn what_is_asked_of_a_feature_left_out_is_refused_with_what_nobody_can_do() {
    let tune = abi::encode(&Op::Tune { bell: 3 });
    let tuned = abi::encode(&Query::Tuned { bell: 3 });
    for refused in [
        op::<Plain<true>>("org/tower", &tune).unwrap_err(),
        query::<Plain<true>>("org/tower", &tuned).unwrap_err(),
    ] {
        assert_eq!(
            (refused.code.as_str(), refused.message.as_str()),
            (code::UNSUPPORTED, TUNING)
        );
    }
    let ring = abi::encode(&Op::Ring);
    assert_eq!(op::<Plain<true>>("org/tower", &ring), Ok(plain::Op::Ring));
    for refused in [
        op::<Plain<false>>("org/tower", &tune).unwrap_err(),
        op::<Plain<true>>("org/tower", &[9]).unwrap_err(),
    ] {
        assert_eq!(refused.code, code::INVALID_INPUT);
    }
}

#[test]
fn a_caller_waits_for_an_older_program_and_not_for_one_that_leaves_the_feature_out() {
    let whole = contract::<Tower>();
    let asks = Asked {
        callee: Callee::Role("bells".to_owned()),
        program: "bells-role".to_owned(),
        ops: None,
        queries: Some(crate::answers::read(b"Tuned Tuned\n").unwrap()),
    };
    let part = part::asked(&whole, &asks).unwrap();
    for asked in [whole, part] {
        let asked = BuiltAgainst::read(&borsh::to_vec(&asked).unwrap());
        assert_eq!(meets("org/tower", &asked, Some(&runs::<true>())), None);
        let older = meets("org/tower", &asked, Some(&runs::<false>()));
        assert!(matches!(older, Some(Unmet::Older(_))), "{older:?}");
    }
}

#[test]
fn a_codes_interface_says_which_features_it_leaves_out() {
    assert!(runs::<true>().leaves_out("bells", "tuning"));
    assert!(!runs::<true>().leaves_out("bells", "ringing"));
    assert!(!runs::<false>().leaves_out("bells", "tuning"));
    let unread = Runs::of("org/tower", Err("held by nobody".into()), Ok(None));
    assert!(!unread.leaves_out("bells", "tuning"));
}
