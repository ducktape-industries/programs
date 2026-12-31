//! What the command of a run reads of its network: everyone's, more where a run says so whose account
//! may, and who says how much.
use super::*;

const FORGE: &str = "acme/repositories";
const VAULT: &str = "acme/vault";

fn network() -> World {
    let mut chain = MockChain::default();
    chain.give_role(forge_trait::NAME, FORGE);
    let world = world_on(chain);
    offered(&world.chain, OWNER_KEY, NODE, Some(offer(&[], false))).unwrap();
    world
}

fn these(programs: &[&str]) -> Reads {
    Reads::These(programs.iter().map(|name| name.to_string()).collect())
}

fn vote() -> Origin {
    Origin::Program("valset".into())
}

fn allows(
    chain: &MockChain,
    by: Origin,
    account: Option<AccountNumber>,
    reads: Option<Reads>,
) -> Result<Vec<u8>, Error> {
    chain.submit(by, PROGRAM, &Op::AllowReads { account, reads })
}

fn reads_of(chain: &MockChain, id: u64) -> Result<Option<Reads>, Error> {
    match chain.query(PROGRAM, &Query::RunReads { id })? {
        Reply::RunReads(reads) => Ok(reads),
        other => panic!("{other:?}"),
    }
}

fn runs(chain: &MockChain, agent: AccountNumber, reads: &str) {
    let body = format!(r#"{{"command":["true"],"reads":{reads}}}"#);
    run_asking(chain, agent, body.as_bytes(), &[], None, None);
}

fn refused(chain: &MockChain, agent: AccountNumber, reads: &str) -> Error {
    let body = format!(r#"{{"command":["true"],"reads":{reads}}}"#);
    let op = Op::Run {
        body: body.into_bytes(),
        want: Want::default(),
        every: 20_000,
        keep: "/shared/x".into(),
        deliver: heard_tag(),
        wait: None,
        unclaimed: None,
    };
    ask(chain, agent, op);
    caller(chain).0.pop().unwrap().unwrap_err()
}

#[test]
fn a_run_reads_the_repositories_alone_until_somebody_who_may_says_otherwise() {
    let World { chain, agent } = network();
    run(&chain, agent, &[]);
    assert_eq!(reads_of(&chain, 1), Ok(Some(these(&[FORGE]))));
    let everything = refused(&chain, agent, r#""everything""#);
    assert_eq!(everything.code, code::UNAUTHORIZED);
    let lets = format!(r#"{{"allow_reads":{{"account":{agent},"reads":"everything"}}}}"#);
    assert!(everything.message.contains(&lets), "{everything}");
    let by_its_asker = Origin::Signed(OWNER_KEY.to_vec());
    let said = allows(&chain, by_its_asker, None, Some(Reads::Everything)).unwrap_err();
    assert_eq!(said.code, code::UNAUTHORIZED);
    allows(&chain, vote(), None, Some(Reads::Everything)).unwrap();
    assert_eq!(reads_of(&chain, 1), Ok(Some(Reads::Everything)));
    allows(&chain, vote(), None, None).unwrap();
    assert_eq!(reads_of(&chain, 1), Ok(Some(these(&[FORGE]))));
    assert_eq!(reads_of(&chain, 9), Ok(None), "no such run is open");
}

#[test]
fn what_an_account_may_read_beside_everyones_its_run_has_to_say() {
    let World { chain, agent } = network();
    allows(&chain, vote(), Some(agent), Some(these(&[halo::PROGRAM]))).unwrap();
    run(&chain, agent, &[]);
    assert_eq!(reads_of(&chain, 1), Ok(Some(these(&[FORGE]))));
    let halos = format!(r#"{{"these":["{}"]}}"#, halo::PROGRAM);
    runs(&chain, agent, &halos);
    assert_eq!(reads_of(&chain, 2), Ok(Some(these(&[halo::PROGRAM]))));
    runs(&chain, agent, r#""nothing""#);
    assert_eq!(reads_of(&chain, 3), Ok(Some(Reads::Nothing)));
    let more = refused(&chain, agent, r#"{"these":["valset"]}"#);
    assert!(more.message.contains("says valset too"), "{more}");
    let Reply::MayRead(may) = chain
        .query(
            PROGRAM,
            &Query::MayRead {
                page: PageRequest::first(8),
            },
        )
        .unwrap()
    else {
        panic!("MayRead answers what is allowed");
    };
    assert_eq!(may.everyone, these(&[FORGE]));
    assert_eq!(may.accounts.items, [(agent, these(&[halo::PROGRAM]))]);
}

#[test]
fn a_run_is_held_to_what_is_allowed_as_it_starts() {
    let World { chain, agent } = network();
    allows(&chain, vote(), Some(agent), Some(Reads::Everything)).unwrap();
    runs(&chain, agent, r#""everything""#);
    assert_eq!(reads_of(&chain, 1), Ok(Some(Reads::Everything)));
    allows(&chain, vote(), Some(agent), None).unwrap();
    let refused = reads_of(&chain, 1).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
}

#[test]
fn a_program_nobody_runs_is_refused_by_its_name() {
    let World { chain, agent } = network();
    let unknown = refused(&chain, agent, r#"{"these":["acme/vault"]}"#);
    assert_eq!(unknown.code, code::NOT_FOUND);
    let unknown = allows(&chain, vote(), None, Some(these(&[VAULT]))).unwrap_err();
    assert!(unknown.message.contains(VAULT), "{unknown}");
}

#[test]
fn an_update_leaves_the_runs_of_a_network_reading_what_they_read_and_no_more_after() {
    let World { chain, agent } = network();
    let before = ::program::BlobId::Sha256([0; 32]);
    chain.upgrade(PROGRAM, before).unwrap();
    run(&chain, agent, &[]);
    assert_eq!(reads_of(&chain, 1), Ok(Some(Reads::Everything)));
    allows(&chain, vote(), None, None).unwrap();
    chain.upgrade(PROGRAM, before).unwrap();
    assert_eq!(reads_of(&chain, 1), Ok(Some(these(&[FORGE]))));
}

#[test]
fn a_network_that_began_with_this_build_stays_with_its_repositories_through_an_update() {
    let World { chain, agent } = network();
    chain.init(PROGRAM, &()).unwrap();
    chain
        .upgrade(PROGRAM, ::program::BlobId::Sha256([0; 32]))
        .unwrap();
    run(&chain, agent, &[]);
    assert_eq!(reads_of(&chain, 1), Ok(Some(these(&[FORGE]))));
}
