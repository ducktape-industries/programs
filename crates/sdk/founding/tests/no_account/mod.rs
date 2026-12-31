//! What a frame signed by a key on no account does to a network that answers its own accounts and
//! computers alone. Each program's first line refuses its op (`program`'s `signed_by_an_account`).
//! The ops a key sends before it has an account, and those a computer sends as itself, are let past
//! it and stand in `PAST_THE_FIRST_LINE` with why. An op let past that is not there fails here, and
//! so does an op or a carrier act that leaves a row without standing under `leaves`, whose program
//! bounds how many of those rows there are and how long each is.

use std::collections::BTreeSet;

use abi::carrier::{self, Act};
use borsh::{BorshDeserialize, BorshSchema};
use borsh_json::discover::{Side, unfold};
use borsh_json::tools::{read, section};
use borsh_json::{Interface, encode, examples, spelled, variant_example, variants};
use program::{Env, MockChain, OF_NO_ACCOUNT, Origin, Program};
use serde_json::Value;

use super::{FOUNDER, NODE, Offer, account, founded, offers, puts_back, register, rows_of, start};

const STRANGER: [u8; 32] = [9; 32];

struct Past {
    program: &'static str,
    ops: &'static [&'static str],
    leaves: &'static [&'static str],
    why: &'static str,
}

const PAST_THE_FIRST_LINE: [Past; 5] = [
    Past {
        program: blobs::PROGRAM,
        ops: &["Receipt", "Stow"],
        leaves: &[],
        why: "a validator's node holds a validator's key and may hold no account",
    },
    Past {
        program: halo::PROGRAM,
        ops: &[
            "Beside",
            "Lacks",
            "Leave",
            "Lends",
            "LogRead",
            "Register",
            "RegisterInvited",
            "TakeOut",
            "Unplace",
        ],
        leaves: &["Register"],
        why: "a computer holds no account until it is claimed, and one that keeps the chain may never hold one; those waiting for a claim share a number of places",
    },
    Past {
        program: identity::PROGRAM,
        ops: &[
            "AddKey",
            "AddKeyInvited",
            "AskToJoin",
            "Create",
            "CreateInvited",
            "StopAsking",
        ],
        leaves: &["AskToJoin"],
        why: "each is how a key comes to hold an account, and those asking to join share a number of places",
    },
    Past {
        program: sessions::PROGRAM,
        ops: &[
            "Checked", "Claim", "Commit", "Fail", "Release", "Settle", "Unsigned",
        ],
        leaves: &[],
        why: "a member's node leads a session with its own key, and a wrong commit falls to whoever proves it",
    },
    Past {
        program: valset::PROGRAM,
        ops: &[
            "ClearHalo",
            "Declare",
            "Enroll",
            "Leave",
            "SetHalo",
            "TellAsked",
            "Unvote",
            "Vote",
            "VoteSince",
            "WithdrawInvite",
        ],
        leaves: &[],
        why: "a member is a node's key, which may hold no account",
    },
];

fn told(names: impl Fn(&Past) -> &'static [&'static str]) -> BTreeSet<String> {
    let of = |past: &Past| {
        let program = past.program;
        names(past).iter().map(move |op| format!("{program} {op}"))
    };
    PAST_THE_FIRST_LINE.iter().flat_map(of).collect()
}

fn why() -> String {
    let each = |past: &Past| format!("{}: {}", past.program, past.why);
    let all: Vec<String> = PAST_THE_FIRST_LINE.iter().map(each).collect();
    all.join("\n")
}

fn closed() -> (MockChain, Vec<Offer>) {
    let mut every = offers();
    let mut chain = founded(&every.iter().collect::<Vec<_>>());
    let built = (founding::PROGRAMS.iter().map(|(program, _)| *program))
        .chain(founding::UNVIEWED.iter().copied())
        .chain(founding::UNFOUNDED.iter().copied());
    let offered: BTreeSet<String> = every.iter().map(|offer| offer.built().into()).collect();
    for program in built.filter(|program| !offered.contains(*program)) {
        let left_out = Offer {
            id: founding::name(program).unwrap().to_owned(),
            built: program.into(),
            params: String::new(),
            roles: Vec::new(),
            needs: Vec::new(),
            founded: false,
        };
        register(&chain, &left_out);
        start(&mut chain, &left_out, &[]);
        every.push(left_out);
    }
    line_that_asks(&chain);
    let closing = valset::Op::Vote(valset::Motion::Queries {
        policy: valset::QueryPolicy::Closed,
    });
    chain
        .submit(Origin::Signed(NODE.to_vec()), valset::PROGRAM, &closing)
        .unwrap();
    (chain, every)
}

/// Stands an invite for a computer that asks its owner first, under the key halo's example of
/// `RegisterInvited` brings, so that op is judged by its proof here and not by a missing invite.
fn line_that_asks(chain: &MockChain) {
    let brings = |(_, bytes): (String, Vec<u8>)| match abi::decode(&bytes).unwrap() {
        halo::Op::RegisterInvited { invite, .. } => Some(invite),
        _ => None,
    };
    let somebody_elses = account(chain) - 1;
    let invite = identity::Op::InviteNode {
        key: ops(halo::PROGRAM).into_iter().find_map(brings),
        owner: Some(somebody_elses),
    };
    chain
        .submit(Origin::Signed(FOUNDER.to_vec()), identity::PROGRAM, &invite)
        .unwrap();
}

/// No op's bytes: a call by a trait has its own, and one of a key on no account is refused before any
/// program reads it (`crates/sdk/program/src/implements/tests.rs`).
const SAYS_IT_TAKES_CALLS_BY_A_TRAIT: &str = "ByTrait";

fn ops(program: &str) -> Vec<(String, Vec<u8>)> {
    let schema = borsh::to_vec(&founding::schema(program).unwrap()).unwrap();
    let interface = Interface::read(&schema).unwrap();
    let tools = founding::tools(program).unwrap();
    let told = read(&section(&interface, &tools).unwrap()).unwrap();
    let (schema, op) = (&interface.schema, interface.op.as_str());
    let written = |name: String| {
        let as_written = spelled(&name);
        let unfolded = unfold(program, &interface, &told, Side::Op, &as_written).unwrap();
        let example = match unfolded.get("example") {
            Some(example) => example.clone(),
            None => variant_example(schema, op, &as_written).unwrap().unwrap(),
        };
        let bytes = encode(schema, op, "op", &example);
        let bytes = bytes.unwrap_or_else(|fault| panic!("{program} {name}: {fault}"));
        (name, bytes)
    };
    let names = variants(schema, op).into_iter();
    names
        .filter(|name| name != SAYS_IT_TAKES_CALLS_BY_A_TRAIT)
        .map(written)
        .collect()
}

#[test]
fn an_op_of_a_key_on_no_account_is_refused_or_named_here_with_what_it_leaves() {
    let (chain, every) = closed();
    let programs: Vec<String> = every.iter().map(|offer| offer.id.clone()).collect();
    let before = rows_of(&chain, &programs);
    let (mut past, mut left) = (BTreeSet::new(), BTreeSet::new());
    for offer in &every {
        for (op, bytes) in ops(offer.built()) {
            let by_a_stranger = Origin::Signed(STRANGER.to_vec());
            let answered = chain.submit_raw(by_a_stranger, offer.id.as_str(), bytes);
            let is_let_past = match &answered {
                Ok(_) => true,
                Err(refusal) => refusal.message != OF_NO_ACCOUNT,
            };
            if !is_let_past {
                continue;
            }
            let named = format!("{} {op}", offer.id);
            if rows_of(&chain, &programs) != before {
                left.insert(named.clone());
                puts_back(&chain, &before);
            }
            past.insert(named);
        }
    }
    assert_eq!(past, told(|past| past.ops), "let past:\n{}", why());
    assert_eq!(left, told(|past| past.leaves), "left rows:\n{}", why());
}

fn acts<A: BorshSchema + BorshDeserialize>() -> Vec<(String, A)> {
    let schema = borsh::schema_container_of::<A>();
    let act = schema.declaration();
    let read = |(name, example): (String, Value)| {
        let bytes = encode(&schema, act, "act", &example).unwrap();
        (name, abi::decode(&bytes).unwrap())
    };
    let made = examples(&schema, act).unwrap();
    made.into_iter().map(read).collect()
}

fn left_by<P: Program, A: BorshSchema + BorshDeserialize>(
    chain: &MockChain,
    program: &str,
    act: fn(A) -> Act,
) -> BTreeSet<String> {
    let host = chain.host(program);
    let rows = || host.borrow().state.clone();
    let before = rows();
    let mut left = BTreeSet::new();
    for (name, body) in acts::<A>() {
        let env = Env {
            origin: Origin::Signed(STRANGER.to_vec()),
            sender: None,
            ..chain.env(program)
        };
        let ran = P::carrier(&host.exec(env), act(body));
        let is_left = ran.is_ok() && rows() != before;
        if is_left {
            left.insert(format!("{program} {name}"));
        }
        host.borrow_mut().state = before.clone();
    }
    left
}

#[test]
fn a_computer_on_no_account_leaves_by_its_own_acts_no_more_than_the_place_it_waits_in() {
    let (chain, _) = closed();
    let mut left = left_by::<halo::Halo, carrier::halo::Act>(&chain, halo::PROGRAM, Act::Halo);
    left.extend(left_by::<valset::Valset, carrier::valset::Act>(
        &chain,
        valset::PROGRAM,
        Act::Valset,
    ));
    left.extend(left_by::<sessions::Sessions, carrier::sessions::Act>(
        &chain,
        sessions::PROGRAM,
        Act::Sessions,
    ));
    left.extend(left_by::<programs::Programs, carrier::programs::Act>(
        &chain,
        programs::PROGRAM,
        Act::Programs,
    ));
    assert_eq!(
        left,
        BTreeSet::from([format!("{} Register", halo::PROGRAM)])
    );
}
