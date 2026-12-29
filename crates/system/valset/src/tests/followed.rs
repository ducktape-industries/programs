//! Changes of validators that come in one epoch, four blocks long here: whoever goes by one epoch's
//! validators can take the next ones from them, and what would break that is done an epoch later.
use ::program::{ExecCtx, MockChain, QueryCtx};
use abi::carrier::{Act, valset as told};
use light::{CertificateKind, Trust};
use valset_contract::{follows, may_be_away};

use super::seating::{network as founded_on, says};
use super::settings::{founding, genesis, named};
use super::*;
use crate::{Limits, Part, Seating};

/// A computer halo refuses to take out.
const KEPT: u8 = 7;

/// Halo as far as valset goes by it: what it takes out, it has valset take out too, or it takes out nothing.
struct TakesOut;

impl Program for TakesOut {
    const NAME: &'static str = halo_contract::PROGRAM;
    type Op = halo_contract::Op;
    type Query = ();
    type Reply = ();

    fn execute(ctx: &ExecCtx, op: halo_contract::Op) -> Result<(), Error> {
        let halo_contract::Op::TakeOut { node: key } = op else {
            panic!("this one only takes computers out")
        };
        if key == super::key(KEPT) {
            return Err(::program::wrong_state("it stays"));
        }
        ctx.emit(
            crate::PROGRAM,
            &Op::TakenOut { key },
            ::program::Reply::None,
        );
        Ok(())
    }

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

struct Network {
    chain: MockChain,
    joined: Vec<u8>,
}

const OPENS: u64 = 8;
const NEXT: u64 = 12;

/// At the first block of an epoch, with the computers that joined caught up.
fn network(validators: &[u8], joined: &[u8]) -> Network {
    let mut chain = MockChain::founded(MockHost::roles());
    chain.seat_awaiting::<Valset>(crate::PROGRAM);
    chain.seat::<awaits::Awaits>(awaits::PROGRAM);
    chain.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
    chain.seat::<TakesOut>(MockHost::role(abi::role::HALO));
    identity_contract::mock::answer_identity(&chain);
    let params = (
        genesis(validators),
        founding(abi::version::Version::Limits as u64),
        named(Some(Limits::default())),
    );
    chain.init(crate::PROGRAM, &params).unwrap();
    let network = Network {
        chain,
        joined: joined.to_vec(),
    };
    network.all_vote(&Motion::Door { open: true });
    for n in joined {
        network.sends(*n, &enroll(*n, None)).unwrap();
        network.says_it_follows(*n);
    }
    network.chain.at(OPENS, OPENS);
    network
}

impl Network {
    fn height(&self) -> u64 {
        self.chain.env(crate::PROGRAM).height
    }

    fn ask(&self, query: &Query) -> Reply {
        self.chain.query(crate::PROGRAM, query).unwrap()
    }

    fn sends(&self, signer: u8, op: &Op) -> Result<Vec<u8>, Error> {
        let signed = Origin::Signed(key(signer));
        self.chain.submit(signed, crate::PROGRAM, op)
    }

    fn says_it_follows(&self, n: u8) {
        let runs = Open::of(&says(Some(self.height())));
        let act = Act::Valset(told::Act::Runs(runs));
        self.chain.carry(&key(n), crate::PROGRAM, act).unwrap();
    }

    fn validators(&self) -> Vec<Vec<u8>> {
        match self.ask(&Query::Validators) {
            Reply::Validators(validators) => validators,
            other => panic!("{other:?}"),
        }
    }

    fn signs(&self) -> Vec<Vec<u8>> {
        match self.ask(&Query::EpochValidators) {
            Reply::EpochValidators(validators) => validators,
            other => panic!("{other:?}"),
        }
    }

    fn outcome(&self, motion: &Motion) -> Option<Outcome> {
        let motion = motion.clone();
        match self.ask(&Query::Decision { motion }) {
            Reply::Decision(decision) => decision.map(|decision| decision.outcome),
            other => panic!("{other:?}"),
        }
    }

    fn waiting(&self, motion: &Motion) -> Option<Waiting> {
        let page = PageRequest::default();
        let Reply::Waiting { page, .. } = self.ask(&Query::Waiting { page }) else {
            panic!()
        };
        let mut open = page.items.iter().map(|row| row.read().unwrap());
        open.find(|open| open.motion == Open::of(motion))
    }

    /// The block a vote that has all its votes is done from.
    fn waits_from(&self, motion: &Motion) -> Option<u64> {
        self.waiting(motion).and_then(|waiting| waiting.from.0)
    }

    /// Every validator that has not voted for it does, until it passes.
    fn all_vote(&self, motion: &Motion) {
        for voter in self.validators() {
            let voted = self.waiting(motion);
            let has_voted = voted.is_some_and(|waiting| waiting.voters.contains(&voter));
            let is_wanted = self.outcome(motion).is_none() && !has_voted;
            if is_wanted {
                self.sends(voter[0], &Op::Vote(motion.clone())).unwrap();
            }
        }
    }

    /// Each computer whose word is waited for says it, as its node does by itself.
    fn computers_answer(&self) {
        for n in &self.joined {
            let seating = match self.ask(&Query::Seating { key: key(*n) }) {
                Reply::Seating(seating) => seating.and_then(|seating| seating.read()),
                other => panic!("{other:?}"),
            };
            let is_waited_for = |seating: Seating| {
                let since = seating.awaited?;
                (seating.caught_up? < since).then_some(())
            };
            if seating.and_then(is_waited_for).is_some() {
                self.says_it_follows(*n);
            }
        }
    }

    /// Goes on to a block, and sees at each one that whoever went by those who signed the last can take
    /// those who sign it.
    fn goes_on_to(&self, height: u64) {
        while self.height() < height {
            let before = self.signs();
            let next = self.height() + 1;
            self.chain.at(next, next);
            let now = self.signs();
            assert!(follows(&before, &now), "{before:?} to {now:?} at {next}");
        }
    }

    /// Everybody does what they can at every block, until a few epochs later all of it is done. Answers
    /// how many signed each epoch on the way.
    fn carries_out(&self, motions: &[Motion]) -> Vec<usize> {
        let mut signed = vec![self.signs().len()];
        while self.height() < OPENS + 20 {
            motions.iter().for_each(|motion| self.all_vote(motion));
            self.computers_answer();
            self.goes_on_to(self.height() + 1);
            signed.push(self.signs().len());
        }
        for motion in motions {
            assert_eq!(self.outcome(motion), Some(Outcome::Applied), "{motion:?}");
            assert_eq!(self.waiting(motion), None);
        }
        signed.dedup();
        signed
    }
}

fn seats(n: u8) -> Motion {
    Motion::Promote { key: key(n) }
}

fn unseats(n: u8) -> Motion {
    Motion::Demote { key: key(n) }
}

fn removes(n: u8) -> Motion {
    Motion::Remove { key: key(n) }
}

fn take_out(n: u8) -> (String, Vec<u8>) {
    let op = halo_contract::Op::TakeOut { node: key(n) };
    (abi::role::HALO.into(), abi::encode(&op))
}

fn takes_out(n: u8) -> Motion {
    let (role, op) = take_out(n);
    Motion::Role { role, op }
}

const MAC: u8 = 1;
const SERVER: u8 = 2;

#[test]
fn a_network_that_moves_to_another_computer_within_a_minute_is_followed_there() {
    for gives_up_its_seat in [unseats(MAC), removes(MAC), takes_out(MAC)] {
        let network = network(&[MAC], &[SERVER]);
        network.all_vote(&seats(SERVER));
        network.computers_answer();
        assert_eq!(network.validators(), [key(MAC), key(SERVER)]);
        network.all_vote(&gives_up_its_seat);
        assert_eq!(network.validators(), [key(MAC), key(SERVER)]);
        assert_eq!(network.waits_from(&gives_up_its_seat), Some(NEXT));
        network.goes_on_to(NEXT);
        assert_eq!(network.signs(), [key(MAC), key(SERVER)]);
        network.goes_on_to(NEXT + 1);
        assert_eq!(network.validators(), [key(SERVER)], "nobody pressed again");
        assert_eq!(network.outcome(&gives_up_its_seat), Some(Outcome::Applied));
        network.goes_on_to(NEXT + 4);
        assert_eq!(network.signs(), [key(SERVER)]);
    }
}

#[test]
fn however_many_seats_change_at_once_each_epoch_follows_from_the_one_before() {
    let each = |numbers: &[u8], motion: fn(u8) -> Motion| -> Vec<Motion> {
        numbers.iter().map(|n| motion(*n)).collect()
    };
    let six = [1, 2, 3, 4, 5, 6];
    let seated = network(&[1], &[2, 3, 4, 5, 6]);
    assert_eq!(seated.carries_out(&each(&six[1..], seats)), [1, 3, 6]);
    for goes in [unseats, removes, takes_out] {
        let three = network(&[1, 2, 3], &[]);
        assert_eq!(three.carries_out(&each(&[2, 3], goes)), [3, 2, 1]);
        let fewer = network(&six, &[]);
        assert_eq!(fewer.carries_out(&each(&[3, 4, 5, 6], goes)), [6, 3, 2]);
    }
    let replaced = network(&[1, 2, 3], &[4, 5, 6]);
    let all: Vec<Motion> = each(&[4, 5, 6], seats)
        .into_iter()
        .chain(each(&[1, 2, 3], unseats))
        .collect();
    replaced.carries_out(&all);
    assert_eq!(replaced.signs(), [key(4), key(5), key(6)]);
}

/// Votes that have too few until the fifth computer is gone, and enough with it.
fn one_short(network: &Network, motions: &[Motion], voters: [u8; 4]) {
    for motion in motions {
        for voter in voters {
            network.sends(voter, &Op::Vote(motion.clone())).unwrap();
        }
        assert_eq!(network.outcome(motion), None);
    }
}

#[test]
fn votes_that_have_enough_at_once_as_a_validator_goes_are_all_carried_out() {
    for goes in [unseats, removes, takes_out] {
        let network = network(&[1, 2, 3, 4, 5, 6], &[]);
        let motions = [3, 4, 6].map(goes);
        one_short(&network, &motions, [1, 2, 3, 6]);
        network.all_vote(&goes(5));
        network.goes_on_to(NEXT);
        assert_eq!(network.validators(), [key(1), key(2), key(6)]);
        assert_eq!(network.waits_from(&motions[2]), Some(NEXT));
        network.goes_on_to(NEXT + 4);
        assert_eq!(network.signs(), [key(1), key(2)]);
        for motion in &motions {
            assert_eq!(network.outcome(motion), Some(Outcome::Applied));
        }
    }
}

#[test]
fn a_computer_that_halo_keeps_holds_up_no_vote_beside_its_own() {
    let network = network(&[1, 2, 3, KEPT, 8, 9], &[]);
    let motions = [KEPT, 8].map(takes_out);
    one_short(&network, &motions, [1, 2, 3, 8]);
    network.sends(9, &Op::Leave).unwrap();
    network.goes_on_to(NEXT);
    let refused = network.outcome(&motions[0]);
    assert!(
        matches!(refused, Some(Outcome::Refused { .. })),
        "{refused:?}"
    );
    assert_eq!(network.outcome(&motions[1]), Some(Outcome::Applied));
    assert_eq!(network.validators(), [key(1), key(2), key(3), key(KEPT)]);
}

#[test]
fn a_computer_that_went_off_while_its_seat_waited_is_asked_again_before_it_sits() {
    let network = network(&[1], &[2, 3, 4]);
    for n in [2, 3, 4] {
        network.all_vote(&seats(n));
        network.computers_answer();
    }
    assert_eq!(network.validators().len(), 3);
    assert_eq!(network.waits_from(&seats(4)), Some(NEXT));
    network.goes_on_to(NEXT + 10);
    assert_eq!(network.validators().len(), 3, "it is off");
    let waiting = network.waiting(&seats(4)).unwrap();
    assert_eq!((waiting.voters.len(), waiting.from.0), (3, None));
    network.computers_answer();
    assert_eq!(network.validators().len(), 4);
}

#[test]
fn a_computer_that_leaves_by_itself_is_told_when_it_can() {
    let network = network(&[1, 2, 3], &[]);
    network.sends(2, &Op::Leave).unwrap();
    let halo = || Origin::Program(MockHost::role(abi::role::HALO));
    let by_its_owner = Op::TakenOut { key: key(3) };
    let by_halo = || network.chain.submit(halo(), crate::PROGRAM, &by_its_owner);
    for refused in [network.sends(3, &Op::Leave), by_halo()] {
        let refused = refused.unwrap_err();
        assert_eq!(refused.code, code::WRONG_STATE);
        assert!(refused.message.contains("from block 12 on"), "{refused:?}");
    }
    assert_eq!(network.validators(), [key(1), key(3)]);
    network.goes_on_to(NEXT);
    by_halo().unwrap();
    network.goes_on_to(NEXT + 4);
    assert_eq!(network.signs(), [key(1)]);
}

#[test]
fn one_vote_that_takes_out_more_than_an_epoch_can_lose_leaves_the_rest_out_and_says_why() {
    let network = network(&[1, 2, 3], &[]);
    let part = |n: u8| {
        let (role, op) = take_out(n);
        let with = Vec::new();
        Part::Role { role, op, with }
    };
    let both = Motion::Together(vec![part(2), part(3)]);
    network.all_vote(&both);
    network.goes_on_to(OPENS + 2);
    assert_eq!(network.validators(), [key(1), key(3)]);
    let Some(Outcome::Each(each)) = network.outcome(&both) else {
        panic!("{:?}", network.outcome(&both))
    };
    let [Outcome::Applied, Outcome::Refused { why, .. }] = each.as_slice() else {
        panic!("{each:?}")
    };
    assert!(why.contains("from block 12 on"), "{why}");
    network.goes_on_to(NEXT + 4);
}

#[test]
fn a_vote_that_waits_for_an_epoch_can_be_taken_back_and_asks_for_no_other() {
    use store::standings::{On, Stage};
    let network = network(&[1, 2, 3], &[]);
    network.all_vote(&unseats(2));
    network.all_vote(&unseats(3));
    let ctx = network.chain.host(crate::PROGRAM).query(env(Origin::Root));
    let id = abi::hex(&crate::rules::named(&ctx, &unseats(3)));
    let path = [crate::OBJECT.to_owned(), id];
    let stands = crate::links::standing(&ctx, &path).unwrap().unwrap();
    let on = "an earlier change of validators to take effect".to_owned();
    let stage = Stage::Waiting { on: On::Words(on) };
    assert_eq!(stands.stage, stage);
    network.sends(1, &Op::Unvote(unseats(3))).unwrap();
    assert_eq!(network.waits_from(&unseats(3)), None);
    network.goes_on_to(NEXT + 4);
    assert_eq!(network.validators(), [key(1), key(3)]);
    assert!(
        network.waiting(&unseats(3)).is_some(),
        "it is one vote short"
    );
}

#[test]
fn a_network_that_kept_no_word_of_its_epochs_changes_its_validators_at_once() {
    let store = found(&[1, 2, 3], 8).unwrap();
    pass(&store, &[1, 2, 3], unseats(2));
    pass(&store, &[1, 3], unseats(3));
    assert_eq!(validators(&store), [key(1)]);
}

#[test]
fn one_change_an_epoch_never_waits() {
    let keys = |count: u8| (0..count).map(|n| vec![n]).collect::<Vec<_>>();
    for few in 1..=u8::MAX - 1 {
        let (few, more) = (keys(few), keys(few + 1));
        assert!(follows(&few, &more) && follows(&more, &few));
    }
    let store = founded_on(&[1, 2]);
    pass(&store, &[1, 2], unseats(2));
    assert_eq!(validators(&store), [key(1)]);
}

/// What the signers at these seats finalize, as core writes it. Nobody checks its signatures here.
fn certificate(seats: usize, signers: std::ops::Range<usize>) -> Vec<u8> {
    let mut bitmap = vec![0u8; seats.div_ceil(8)];
    for seat in signers.clone() {
        bitmap[seat / 8] |= 1 << (seat % 8);
    }
    let round_and_parent = [1, 1, 0];
    [
        &round_and_parent[..],
        &[0; 32],
        &(seats as u64).to_be_bytes(),
        &bitmap,
        &[signers.len() as u8],
        &vec![0; 64 * signers.len()],
    ]
    .concat()
}

#[test]
fn what_valset_lets_through_is_what_a_phone_takes_from_whichever_quorum_signs() {
    const NEWCOMER: u8 = 100;
    let mut told = [0, 0];
    for trusted in 1..=9 {
        for stay in 0..=trusted {
            for come in 0..=9 {
                let now: Vec<Vec<u8>> = (0..trusted).map(key).collect();
                let kept = now[..usize::from(stay)].iter().cloned();
                let new = (0..come).map(|n| key(NEWCOMER + n));
                let next: Vec<Vec<u8>> = kept.chain(new).collect();
                if next.is_empty() {
                    continue;
                }
                let phone = Trust {
                    network: "net".into(),
                    epoch_length: 4,
                    epoch: 0,
                    validators: now.clone(),
                };
                let those_that_stay_sign_last = may_be_away(next.len())..next.len();
                let signed = certificate(next.len(), those_that_stay_sign_last);
                let kind = CertificateKind::Ed25519SimplexFinalize;
                let takes_it = phone.links(kind, &signed, &next).unwrap();
                assert_eq!(follows(&now, &next), takes_it, "{now:?} to {next:?}");
                told[usize::from(takes_it)] += 1;
            }
        }
    }
    assert!(told.iter().all(|count| *count > 0), "{told:?}");
}
