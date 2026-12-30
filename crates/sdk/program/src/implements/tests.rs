//! A call by a trait takes the entry of the program it reaches, and any other its own op.
use super::*;
use crate::{Env, ExecCtx, MockHost, Need, access, execute, query};

struct Bell;

fn rung(ctx: &Ctx, called: &Called) -> Root {
    let rung = match called.of.as_str() {
        "bells" => {
            ctx.put("rung", &called.asked);
            Ok(())
        }
        _ => Err(called.unasked()),
    };
    rung.root()
}

fn told(_: &QueryCtx, called: &Called) -> Result<Vec<u8>, Error> {
    Ok(called.asked.clone())
}

impl Program for Bell {
    const NAME: &'static str = "bell";
    type Op = u64;
    type Query = u64;
    type Reply = u64;
    const IMPLEMENTS: Option<Implements> = Some(Implements {
        traits: &[("bells", &[[1; 32]]), ("doors", &[[2; 32]])],
        roles: || vec!["bells"],
        for_anyone: || vec!["doors"],
        records: Vec::new,
        methods: Vec::new,
        take: rung,
        answer: told,
    });

    fn execute(ctx: &ExecCtx, op: u64) -> Result<(), Error> {
        ctx.put("op", &op);
        Ok(())
    }

    fn access_by_trait(_: &QueryCtx, called: &Called) -> Result<Vec<Need>, Error> {
        Ok(vec![Need::write(called.of.clone())])
    }

    fn query(_: &QueryCtx, asked: u64) -> Result<u64, Error> {
        Ok(asked)
    }
}

struct Mute;

impl Program for Mute {
    const NAME: &'static str = "mute";
    type Op = u64;
    type Query = u64;
    type Reply = u64;

    fn query(_: &QueryCtx, asked: u64) -> Result<u64, Error> {
        Ok(asked)
    }
}

fn env(name: &str) -> Env {
    MockHost::env(name).from_program("caller", Some(4))
}

#[test]
fn a_call_by_a_trait_takes_the_entry_and_any_other_the_programs_own_op() {
    let host = MockHost::default();
    execute::<Bell>(&host.exec(env("bell")), &Called::sealed("bells", &7u64)).unwrap();
    execute::<Bell>(&host.exec(env("bell")), &abi::encode(&9u64)).unwrap();
    let state = host.query(env("bell"));
    let rung: Option<Vec<u8>> = state.record("rung").unwrap();
    assert_eq!(rung, Some(abi::encode(&7u64)));
    let op: Option<u64> = state.record("op").unwrap();
    assert_eq!(op, Some(9));
}

#[test]
fn a_call_by_a_trait_signed_by_a_key_on_no_account_is_refused() {
    let host = MockHost::default();
    let by_a_stranger = MockHost::env("bell").signed(vec![1], None);
    let rung = execute::<Bell>(&host.exec(by_a_stranger), &Called::sealed("bells", &7u64));
    assert_eq!(rung.unwrap_err().message, crate::OF_NO_ACCOUNT);
    let by_an_account = MockHost::env("bell").signed(vec![1], Some(7));
    execute::<Bell>(&host.exec(by_an_account), &Called::sealed("bells", &7u64)).unwrap();
}

#[test]
fn a_query_by_a_trait_is_answered_by_the_entry() {
    let host = MockHost::default();
    query::<Bell>(&host.query(env("bell")), &Called::sealed("bells", &7u64)).unwrap();
    assert_eq!(host.take_response(), abi::encode(&7u64));
}

#[test]
fn whoever_has_no_account_is_answered_by_the_traits_for_anyone_and_by_no_other() {
    let host = MockHost::default();
    let by_a_stranger = || host.query(MockHost::env("bell").signed(vec![1], None));
    let doors = Called::by_anyone("doors", &7u64);
    query::<Bell>(&by_a_stranger(), &doors).unwrap();
    assert_eq!(host.take_response(), abi::encode(&7u64));
    let let_through = |asked: &[u8]| {
        abi::decode::<abi::section::anyone::Anyone>(&crate::schema::anyone::<Bell>())
            .unwrap()
            .queries
            .contains(&asked[0])
    };
    assert!(let_through(&doors));
    assert!(!let_through(&Called::sealed("doors", &7u64)));
    assert!(crate::schema::anyone::<Mute>().is_empty());
    let bells = query::<Bell>(&by_a_stranger(), &Called::by_anyone("bells", &7u64));
    assert_eq!(bells.unwrap_err().code, code::UNSUPPORTED);
    let of_none = host.query(MockHost::env("mute").signed(vec![1], None));
    let mute = query::<Mute>(&of_none, &doors);
    assert_eq!(mute.unwrap_err().code, code::UNSUPPORTED);
}

#[test]
fn no_op_is_sent_the_way_anyone_asks() {
    let host = MockHost::default();
    let doors = Called::by_anyone("doors", &7u64);
    assert_eq!(Called::read(&doors), None);
    let by_an_account = MockHost::env("bell").signed(vec![1], Some(7));
    assert!(execute::<Bell>(&host.exec(by_an_account), &doors).is_err());
}

#[test]
fn a_trait_a_program_lacks_is_refused_as_not_supported() {
    let host = MockHost::default();
    let asked = Called::sealed("other", &7u64);
    let lacking = [
        execute::<Bell>(&host.exec(env("bell")), &asked),
        execute::<Mute>(&host.exec(env("mute")), &asked),
        query::<Mute>(&host.query(env("mute")), &asked),
    ];
    for refused in lacking {
        assert_eq!(refused.unwrap_err().code, code::UNSUPPORTED);
    }
}

#[test]
fn a_call_by_a_trait_needs_what_its_program_says_of_it() {
    let host = MockHost::default();
    access::<Bell>(&host.query(env("bell")), &Called::sealed("bells", &7u64)).unwrap();
    let needs: Vec<Need> = abi::decode(&host.take_response()).unwrap();
    assert_eq!(needs, vec![Need::write("bells")]);
}
