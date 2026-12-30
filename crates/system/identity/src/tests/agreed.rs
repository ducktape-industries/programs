//! What a person agreed to ahead: whatever those they list ask of them, and nobody else, is done as them on
//! approvals' word, and what says who holds their account waits for their own signature. Beside it, which
//! agents act for an account, which is whom a person lists where they mean all of somebody's.
use ::program::{AccountNumber, Error, interface_code};

use super::entrusted::{
    APPROVALS, HARNESS, SHOP, Sale, Town, of_the_shop, town, town_whose_programs_run,
};
use super::*;
use crate::{AgreedAhead, AgreedWith, Holder, WholeOp};

fn of_shop(sale: Sale) -> WholeOp {
    WholeOp {
        program: SHOP.into(),
        op: abi::encode(&sale),
    }
}

fn of_identity(op: &Op) -> WholeOp {
    WholeOp {
        program: crate::PROGRAM.into(),
        op: abi::encode(op),
    }
}

impl Town {
    fn is_asked(&self, by: AccountNumber, ops: Vec<WholeOp>) -> Result<Vec<u8>, Error> {
        let done = Op::DoAgreed {
            account: self.alice,
            by,
            ops,
        };
        let approvals = Origin::Program(APPROVALS.into());
        self.chain.submit(approvals, crate::PROGRAM, &done)
    }

    fn alice_agrees(&self, others: &[AccountNumber]) {
        let others = others.to_vec();
        self.signs(ALICE, &Op::AgreeAhead { others }).unwrap();
    }

    fn agreed_to(&self, by: AccountNumber) -> bool {
        let asked = Query::AgreedTo {
            by,
            accounts: vec![self.alice, self.bob],
        };
        let Reply::MayActFor(agreed) = self.asks(&asked) else {
            panic!("AgreedTo answers accounts");
        };
        assert!(!agreed.contains(&self.bob), "Bob is asked each time");
        agreed.contains(&self.alice)
    }

    fn acts_for_alice(&self, account: AccountNumber) -> bool {
        let asked = Query::ActsFor {
            account,
            any_of: vec![self.alice],
        };
        matches!(self.asks(&asked), Reply::ActsFor(true))
    }

    fn agent_of(&self, key: &[u8], name: &str) -> AccountNumber {
        let create = Op::CreateAgent { name: name.into() };
        let agent = abi::decode(&self.signs(key, &create).unwrap()).unwrap();
        let run = run_by(agent, Some(HARNESS));
        self.signs(key, &run).unwrap();
        agent
    }

    fn agreed(&self) -> Option<Vec<AgreedWith>> {
        let account = self.alice;
        let Reply::AgreedAhead(agreed) = self.asks(&Query::AgreedAhead { account }) else {
            panic!("AgreedAhead answers whose requests");
        };
        let AgreedAhead { others, .. } = agreed?.read().unwrap();
        Some(others)
    }

    fn listed(&self) -> Option<Vec<(AccountNumber, bool)>> {
        let others = self.agreed()?;
        let others = others.iter().map(|one| (one.account, one.stands));
        Some(others.collect())
    }

    /// An agent Bob made, handed to `manager`, who wants it.
    fn under(&self, manager: AccountNumber, name: &str) -> AccountNumber {
        let agent = self.agent_of(BOB, name);
        let hand = Op::SetManager {
            account: agent,
            manager,
        };
        self.signs(BOB, &hand).unwrap();
        self.chain
            .submit_acting(HARNESS, manager, crate::PROGRAM, &hand)
            .unwrap();
        agent
    }

    /// As a network from before identity kept whether a manager wants an agent.
    fn forgets_who_is_wanted(&self) {
        let host = self.chain.host(crate::PROGRAM);
        let mut host = host.borrow_mut();
        let kept = host.state.len();
        host.state.retain(|key, _| !key.starts_with(b"wanted/"));
        assert!(host.state.len() < kept, "marks stood");
    }

    fn to_name(&self, under: &[AccountNumber]) -> Vec<AccountNumber> {
        let under = under.to_vec();
        let Reply::MayActFor(names) = self.asks(&Query::ToName { under }) else {
            panic!("ToName answers accounts");
        };
        names
    }
}

#[test]
fn what_her_agent_asks_is_done_as_her_until_she_wants_to_be_asked_again() {
    let town = town();
    let sells = || town.is_asked(town.agent, vec![of_shop(Sale::SellOut)]);
    assert!(!town.agreed_to(town.agent));
    assert_eq!(sells().unwrap_err().code, code::UNAUTHORIZED);
    town.alice_agrees(&[town.agent]);
    assert_eq!(town.listed(), Some(vec![(town.agent, true)]));
    assert!(town.agreed_to(town.agent));
    sells().unwrap();
    assert_eq!(town.sold(), [(town.alice, Some(town.agent))]);
    assert_eq!(
        town.done_for_alice(),
        [(town.agent, of_the_shop("sell_out"))]
    );
    town.signs(ALICE, &Op::AskMeAgain).unwrap();
    assert_eq!(town.listed(), None);
    assert!(!town.agreed_to(town.agent));
    assert_eq!(sells().unwrap_err().code, code::UNAUTHORIZED);
    assert_eq!(town.sold().len(), 1);
}

#[test]
fn it_is_done_on_the_word_of_approvals_alone_and_the_agent_sends_nothing_as_her_itself() {
    let town = town();
    town.alice_agrees(&[town.agent]);
    let done = Op::DoAgreed {
        account: town.alice,
        by: town.agent,
        ops: vec![of_shop(Sale::SellOut)],
    };
    let shop = Origin::Program(SHOP.into());
    let by_the_shop = town.chain.submit(shop, crate::PROGRAM, &done);
    for refused in [
        by_the_shop,
        town.agent_sends(&done),
        town.signs(ALICE, &done),
        town.agent_sends(&town.as_alice(Sale::SellOut)),
    ] {
        assert_eq!(refused.unwrap_err().code, code::UNAUTHORIZED);
    }
    assert_eq!(town.sold(), []);
}

#[test]
fn only_her_own_key_turns_it_on() {
    let town = town();
    let agree = Op::AgreeAhead {
        others: vec![town.bob],
    };
    let by_the_agent = town.agent_sends(&agree).unwrap_err();
    assert_eq!(by_the_agent.code, code::UNAUTHORIZED);
    town.alice_agrees(&[town.agent]);
    let longer = town.is_asked(town.agent, vec![of_identity(&agree)]);
    assert_eq!(longer.unwrap_err().code, code::UNAUTHORIZED);
    assert_eq!(town.listed(), Some(vec![(town.agent, true)]));
}

#[test]
fn whoever_she_lists_is_covered_and_no_agent_under_them_or_of_her_own_is() {
    let town = town();
    let bobs = town.agent_of(BOB, "Rover");
    let covered = || {
        let every = [town.bob, town.agent, bobs].into_iter();
        every
            .filter(|asks| town.agreed_to(*asks))
            .collect::<Vec<_>>()
    };
    for listed in [vec![town.bob], vec![town.agent], vec![town.bob, bobs]] {
        town.alice_agrees(&listed);
        assert_eq!(covered(), listed);
    }
    let account = town.bob;
    town.signs(ALICE, &Op::Suspend { account }).unwrap();
    assert_eq!(town.listed(), Some(vec![(town.bob, false), (bobs, false)]));
    assert!(covered().is_empty());
}

#[test]
fn one_more_is_added_and_whoever_was_listed_stays_as_they_were() {
    let town = town();
    let (rover, idler) = (town.agent_of(BOB, "Rover"), town.agent_of(BOB, "Idler"));
    let adds = |by| town.signs(ALICE, &Op::AgreeAheadTo { by });
    adds(rover).unwrap();
    assert_eq!(town.listed(), Some(vec![(rover, true)]), "the first of all");
    let its_own = |account| Op::SetManager {
        account,
        manager: account,
    };
    town.signs(BOB, &its_own(rover)).unwrap();
    assert_eq!(town.listed(), Some(vec![(rover, false)]));

    adds(idler).unwrap();
    assert_eq!(
        town.listed(),
        Some(vec![(rover, false), (idler, true)]),
        "adding another doesn't bring back one that stopped counting"
    );
    adds(rover).unwrap();
    assert_eq!(town.listed(), Some(vec![(rover, true), (idler, true)]));
}

#[test]
fn nobody_is_added_but_by_her_own_key() {
    let town = town();
    let adds = |by| Op::AgreeAheadTo { by };
    let of_herself = town.signs(ALICE, &adds(town.alice)).unwrap_err();
    assert_eq!(of_herself.code, code::INVALID_INPUT);
    let by_the_agent = town.agent_sends(&adds(town.agent)).unwrap_err();
    assert_eq!(by_the_agent.code, code::UNAUTHORIZED);
    town.signs(ALICE, &adds(town.agent)).unwrap();
    let through_it = town.is_asked(town.agent, vec![of_identity(&adds(town.bob))]);
    assert_eq!(through_it.unwrap_err().code, code::UNAUTHORIZED);
    assert_eq!(town.listed(), Some(vec![(town.agent, true)]));
}

#[test]
fn identity_says_which_of_its_ops_wait_for_the_person_by_the_rule_it_refuses_by() {
    use ahead_trait::Ahead as _;
    let waits = |account, op: &Op| crate::program::Identity::in_person(account, op);
    let adds = Op::AgreeAheadTo { by: 21 };
    assert!(waits(1, &adds));
    let ends = Op::Revoke { account: 1 };
    assert!(waits(1, &ends), "her own account");
    assert!(!waits(2, &ends), "an agent of hers");
}

#[test]
fn a_list_that_names_nobody_is_refused_and_leaves_the_one_there_is() {
    let town = town();
    town.alice_agrees(&[town.agent]);
    let nobody = Op::AgreeAhead { others: Vec::new() };
    let refused = town.signs(ALICE, &nobody).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
    assert_eq!(town.listed(), Some(vec![(town.agent, true)]));
}

#[test]
fn whoever_she_takes_all_back_from_is_asked_about_again_and_the_last_one_turns_it_off() {
    let town = town();
    let bobs = town.agent_of(BOB, "Rover");
    let takes_back = |account| {
        let all = Op::TakeBack {
            to: Holder::Account(account),
            ops: Vec::new(),
        };
        town.signs(ALICE, &all).unwrap();
    };
    takes_back(town.bob);
    assert_eq!(town.listed(), None, "nothing turns it on by the way");

    town.alice_agrees(&[town.bob, town.agent, bobs]);
    takes_back(town.bob);
    assert_eq!(town.listed(), Some(vec![(town.agent, true), (bobs, true)]));
    assert!(!town.agreed_to(town.bob) && town.agreed_to(bobs));
    takes_back(bobs);
    takes_back(town.agent);
    assert_eq!(town.listed(), None);
}

#[test]
fn an_agent_she_listed_counts_while_the_same_one_decides_what_it_does() {
    let town = town();
    let bobs = town.agent_of(BOB, "Rover");
    town.alice_agrees(&[bobs]);
    let its_own = Op::SetManager {
        account: bobs,
        manager: bobs,
    };
    town.signs(BOB, &its_own).unwrap();
    assert_eq!(town.listed(), Some(vec![(bobs, false)]));
    assert!(!town.agreed_to(bobs));
}

#[test]
fn an_agent_handed_to_her_unasked_is_none_of_hers_until_she_signs_that_she_wants_it() {
    let town = town();
    let stranger = town.agent_of(BOB, "Rover");
    town.alice_agrees(&[town.agent]);
    let hand = Op::SetManager {
        account: stranger,
        manager: town.alice,
    };
    town.signs(BOB, &hand).unwrap();
    assert!(!town.acts_for_alice(stranger));

    let as_her = town.is_asked(town.agent, vec![of_identity(&hand)]);
    let refused = as_her.unwrap_err();
    assert!(
        refused.message.contains("signs this alone"),
        "{}",
        refused.message
    );
    assert!(!town.acts_for_alice(stranger));

    town.signs(ALICE, &hand).unwrap();
    assert!(town.acts_for_alice(stranger));
    assert!(!town.agreed_to(stranger), "hers now, and not listed");
}

#[test]
fn an_agent_handed_to_one_of_her_agents_unasked_is_none_of_hers_either() {
    let town = town();
    let stranger = town.agent_of(BOB, "Rover");
    let hand = Op::SetManager {
        account: stranger,
        manager: town.agent,
    };
    town.signs(BOB, &hand).unwrap();
    assert!(!town.acts_for_alice(stranger));
    town.agent_sends(&hand).unwrap();
    assert!(town.acts_for_alice(stranger));
}

#[test]
fn whom_to_name_for_all_agents_of_somebody_is_told_at_every_level_and_those_from_before_too() {
    let town = town();
    let helpers = town.under(town.agent, "Rover");
    let theirs = town.under(helpers, "Pup");
    let bobs = town.agent_of(BOB, "Scout");
    let hers = [town.agent, helpers, theirs];
    assert_eq!(town.to_name(&[town.alice]), hers);
    assert_eq!(town.to_name(&[town.bob]), [bobs]);

    town.forgets_who_is_wanted();
    let unasked = town.agent_of(BOB, "Stray");
    let hand = Op::SetManager {
        account: unasked,
        manager: town.agent,
    };
    town.signs(BOB, &hand).unwrap();
    assert_eq!(town.to_name(&[town.alice]), hers);
    let everyone = [town.agent, helpers, theirs, bobs];
    assert_eq!(town.to_name(&[town.alice, town.bob]), everyone);

    town.alice_agrees(&town.to_name(&[town.alice]));
    for agent in hers {
        assert!(town.agreed_to(agent), "{agent}");
    }
    assert!(!town.agreed_to(bobs) && !town.agreed_to(unasked));
}

#[test]
fn whoever_is_named_as_an_agent_under_another_says_under_whom() {
    let town = town();
    let bobs = town.agent_of(BOB, "Rover");
    let its = town.under(bobs, "Pup");
    town.alice_agrees(&[town.bob, town.agent, bobs, its]);
    let under = || {
        let agreed = town.agreed().unwrap();
        let under = agreed.iter().map(|one| (one.account, one.under));
        under.collect::<Vec<_>>()
    };
    let (alice, bob) = (Some(town.alice), Some(town.bob));
    let whose = [
        (town.bob, None),
        (town.agent, alice),
        (bobs, bob),
        (its, bob),
    ];
    assert_eq!(under(), whose);
    let its_own = Op::SetManager {
        account: bobs,
        manager: bobs,
    };
    town.signs(BOB, &its_own).unwrap();
    let whose = [
        (town.bob, None),
        (town.agent, alice),
        (bobs, None),
        (its, Some(bobs)),
    ];
    assert_eq!(under(), whose);
}

#[test]
fn several_ops_are_done_together_or_not_at_all() {
    let town = town();
    town.alice_agrees(&[town.agent]);
    let ops = |last| vec![of_shop(Sale::SellOut), of_shop(last)];
    let refused = town.is_asked(town.agent, ops(Sale::Refuse)).unwrap_err();
    assert_eq!(refused.message, "the shop is shut");
    assert_eq!(town.sold(), []);
    assert_eq!(town.done_for_alice(), []);
    town.is_asked(town.agent, ops(Sale::SellOut)).unwrap();
    assert_eq!(town.sold().len(), 2);
}

#[test]
fn an_op_that_waits_on_another_program_is_done_alone_and_undone_among_others() {
    let town = town();
    town.alice_agrees(&[town.agent]);
    let orders = [
        ([Sale::OrderIn, Sale::SellOut], "op 1 waits"),
        ([Sale::SellOut, Sale::OrderIn], "op 2 waits"),
    ];
    for (sales, says) in orders {
        let refused = town.is_asked(town.agent, sales.map(of_shop).to_vec());
        let refused = refused.unwrap_err();
        assert_eq!(refused.code, code::WRONG_STATE);
        assert!(refused.message.starts_with(says), "{}", refused.message);
        assert_eq!(town.sold(), []);
        assert_eq!(town.done_for_alice(), []);
    }
    town.is_asked(town.agent, vec![of_shop(Sale::OrderIn)])
        .unwrap();
    assert_eq!(town.sold().len(), 1);
}

#[test]
fn an_op_whose_warning_she_read_ahead_goes_through_and_one_for_her_key_does_not() {
    let town = town();
    town.signs(ALICE, &town.entrusts("hand_keys")).unwrap();
    let entrusted = town.agent_sends(&town.as_alice(Sale::HandKeys));
    assert_eq!(entrusted.unwrap_err().code, code::UNAUTHORIZED);
    town.alice_agrees(&[town.agent]);
    let asked = |sale| town.is_asked(town.agent, vec![of_shop(sale)]);
    asked(Sale::HandKeys).unwrap();
    assert_eq!(town.sold(), [(town.alice, Some(town.agent))]);
    let her_key = asked(Sale::SignHere).unwrap_err();
    assert_eq!(her_key.code, code::UNAUTHORIZED);
}

#[test]
fn what_says_who_holds_her_account_or_acts_as_her_waits_for_her_signature() {
    let town = town();
    town.alice_agrees(&[town.agent]);
    let account = town.alice;
    let entrust = Op::Entrust {
        to: Holder::Account(town.bob),
        managed_by: None,
        ops: vec![of_the_shop("sell_out")],
    };
    let key = ALICE.to_vec();
    for op in [
        Op::RemoveKey { account, key },
        Op::Suspend { account },
        Op::Revoke { account },
        Op::RevokeMany {
            accounts: vec![town.agent, account],
        },
        entrust,
        town.as_alice(Sale::SellOut),
    ] {
        let ops = vec![of_shop(Sale::SellOut), of_identity(&op)];
        let refused = town.is_asked(town.agent, ops).unwrap_err();
        assert_eq!(refused.code, code::UNAUTHORIZED, "{op:?}");
        let says = refused.message;
        assert!(says.contains("signs this alone"), "{op:?}: {says}");
    }
    assert_eq!(town.sold(), []);
}

#[test]
fn an_agent_of_hers_is_ended_as_she_agreed_ahead() {
    let town = town_whose_programs_run(interface_code::<Identity>());
    town.alice_agrees(&[town.agent]);
    let account = town.agent_of(ALICE, "Idler");
    let ends = of_identity(&Op::Revoke { account });
    town.is_asked(town.agent, vec![ends]).unwrap();
    assert!(!town.acts_for_alice(account));
}

#[test]
fn a_program_that_casts_her_vote_hears_yes_of_whoever_she_agreed_with() {
    let town = town();
    town.alice_agrees(&[town.agent]);
    let use_it = Op::UseEntrusted {
        account: town.alice,
        by: town.agent,
        op: "count_vote".into(),
    };
    let shop = Origin::Program(SHOP.into());
    let answer = town.chain.submit(shop, crate::PROGRAM, &use_it).unwrap();
    assert!(abi::decode::<bool>(&answer).unwrap());
    let counted = (town.agent, of_the_shop("count_vote"));
    assert_eq!(town.done_for_alice(), [counted]);
}
