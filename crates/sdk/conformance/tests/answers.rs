//! A program is held to every request of a role and to what answers it, and to nothing of its own.
use std::fmt::Debug;
use std::marker::PhantomData;

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use conformance::{answers, unanswered};
use program::answers::Answers;
use program::{Error, Feature, Interface, LeftOut, Program, QueryCtx, code};

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
enum Op {
    Ring { bell: u8 } = 2,
}

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
enum Query {
    Bells = 1,
    Rung { bell: u8 } = 3,
}

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
enum Reply {
    Bells(u64) = 0,
    Rung(Option<u64>) = 2,
}

struct Tower;

impl Interface for Tower {
    const NAME: &'static str = "bells-role";
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ROLE: Option<&'static str> = Some("bells");
    const BY_ROLE: bool = true;
    const ROUTES: &'static [u8] = Query::ROUTES;
}

/// The same role, with the ringing a feature that a program may leave out.
struct Quiet;

const RINGING: Feature = Feature {
    name: "ringing",
    without: "nobody can ring a bell here",
    asked: &["op Ring"],
};

impl Interface for Quiet {
    const NAME: &'static str = "bells-role";
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ROLE: Option<&'static str> = Some("bells");
    const BY_ROLE: bool = true;
    const ROUTES: &'static [u8] = Query::ROUTES;
    const OPTIONAL: &'static [Feature] = &[RINGING];
}

/// The same role in a crate that says wrongly what it is and what its features ask.
struct Cracked;

impl Interface for Cracked {
    const NAME: &'static str = "bells";
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ROLE: Option<&'static str> = Some("bells");
    const ROUTES: &'static [u8] = Query::ROUTES;
    const OPTIONAL: &'static [Feature] = &[
        RINGING,
        Feature {
            name: "tolling",
            without: "no bell tolls here",
            asked: &["op Toll", "op Ring"],
        },
    ];
}

mod own {
    use super::{BorshDeserialize, BorshSchema, BorshSerialize};

    #[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
    #[borsh(use_discriminant = true)]
    #[repr(u8)]
    pub enum Op {
        Ring { bell: u8 } = 2,
        Melt = 128,
    }

    #[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
    #[borsh(use_discriminant = true)]
    #[repr(u8)]
    pub enum Query {
        Bells = 1,
        Rung { bell: u8 } = 3,
        Owner = 128,
    }

    #[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
    #[borsh(use_discriminant = true)]
    #[repr(u8)]
    pub enum Reply {
        Bells(u64) = 0,
        Rung(Option<u64>) = 2,
        Owner(String) = 128,
    }
}

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
enum Silent {
    Melt = 128,
}

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
enum Chiming {
    Chime { bell: u8 } = 2,
}

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
enum Crossed {
    Bells = 1,
    Rung { bell: u8 } = 3,
}

trait Asked {
    const ROUTES: &'static [u8];
}

impl Asked for Query {
    const ROUTES: &'static [u8] = b"Bells Bells\nRung Rung\n";
}

impl Asked for own::Query {
    const ROUTES: &'static [u8] = b"Bells Bells\nRung Rung\nOwner Owner\n";
}

impl Asked for Crossed {
    const ROUTES: &'static [u8] = b"Bells Rung\nRung Rung\n";
}

trait Says {
    const LEAVES_OUT: &'static [LeftOut];
}

struct Nothing;
struct Ringing;

impl Says for Nothing {
    const LEAVES_OUT: &'static [LeftOut] = &[];
}

impl Says for Ringing {
    const LEAVES_OUT: &'static [LeftOut] = &[LeftOut::of::<Quiet>("ringing")];
}

struct Filler<O, Q, S = Nothing>(PhantomData<(O, Q, S)>);

impl<O, Q, S: Says> Program for Filler<O, Q, S>
where
    O: BorshSerialize + BorshDeserialize + Debug,
    Q: BorshSerialize + BorshDeserialize + Debug + Asked,
{
    const NAME: &'static str = "org/tower";
    type Op = O;
    type Query = Q;
    type Reply = own::Reply;
    const TABLES: &'static [program::schema::Table] = &[];
    const LEAVES_OUT: &'static [LeftOut] = S::LEAVES_OUT;
    const ANSWERS: Option<Answers<Q, own::Reply>> = Some(Answers {
        said: |_| None,
        routes: Q::ROUTES,
    });

    fn query(_: &QueryCtx, _: Q) -> Result<own::Reply, Error> {
        Err(Error::new(code::UNSUPPORTED, "only its shapes are read"))
    }
}

#[test]
fn a_program_with_more_of_its_own_answers_the_role() {
    answers::<Tower, Filler<own::Op, own::Query>>();
}

#[test]
fn an_op_read_nowhere_or_under_another_name_is_told() {
    assert_eq!(
        unanswered::<Tower, Filler<Silent, own::Query>>(),
        ["op Ring: ! op: variant 2 Ring can be sent, and the receiver doesn't read it"]
    );
    assert_eq!(
        unanswered::<Tower, Filler<Chiming, own::Query>>(),
        ["op Ring: ! op: variant 2 was Ring, is Chime"]
    );
}

#[test]
fn a_feature_may_be_left_out_by_a_program_that_says_so() {
    answers::<Quiet, Filler<own::Op, own::Query>>();
    answers::<Quiet, Filler<Silent, own::Query, Ringing>>();
    assert_eq!(
        unanswered::<Quiet, Filler<Silent, own::Query>>(),
        [
            "op Ring: ! op: variant 2 Ring can be sent, and the receiver doesn't read it",
            "ringing: the program has nothing of this feature, and does not say so in LEAVES_OUT",
        ]
    );
}

#[test]
fn something_at_the_tag_of_a_feature_left_out_is_told() {
    let told = "ringing: in LEAVES_OUT, and the program has something at the tag of op Ring";
    let ringing = unanswered::<Quiet, Filler<own::Op, own::Query, Ringing>>();
    assert_eq!(ringing, [told]);
    let chiming = unanswered::<Quiet, Filler<Chiming, own::Query, Ringing>>();
    assert_eq!(chiming, [told]);
}

#[test]
fn what_the_role_says_wrongly_of_itself_is_told() {
    assert_eq!(
        unanswered::<Cracked, Filler<own::Op, own::Query>>(),
        [
            "bells: a role's own crate is named after the role, with -role behind it, and says BY_ROLE",
            "op Toll: in the feature tolling, and the role asks no such thing",
            "op Ring: in more than one feature",
        ]
    );
}

#[test]
fn a_query_answered_by_another_of_the_roles_replies_is_told() {
    assert_eq!(
        unanswered::<Tower, Filler<own::Op, Crossed>>(),
        ["query Bells: answered by Rung"]
    );
}
