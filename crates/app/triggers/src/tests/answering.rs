//! Whose turn it is depends on what happened in this conversation after the latest ask.
use ::program::within::Sealed;
use agents_trait::{
    ActivityState, Agents, AskableAgent, Followed, Gist, Now, PageRows, Stretch, Whom, Work,
};
use messaging_trait::Address;

use super::met::piled_up;
use super::*;

impl World {
    pub(super) fn answers(&self, agent: AccountNumber) {
        self.says_here(agent, Said::typed("I am checking the orders."));
    }

    fn says_here(&self, agent: AccountNumber, said: Said) {
        let n = other_messaging::posts(&self.chain, ROOMS).len();
        let post = Post {
            at: Address::of(resource(PROGRAM, 1, 1)),
            message_id: format!("answer-{n}"),
            said,
            author: None,
        };
        let op = Sealed::of::<messaging_trait::Op>(&messaging_trait::Op::Post(post));
        self.chain.submit_acting(AGENTS, agent, ROOMS, &op).unwrap();
    }

    fn holder(&self) -> AccountNumber {
        self.firing(1, 1).unwrap().holder
    }
}

#[test]
fn silence_passes_it_once_each_then_to_who_set_it() {
    let world = piled_up();
    let first = &world.said()[0].2;
    assert!(first.contains("Reply here"));
    assert!(first.contains("15 minutes"));
    assert!(first.contains("Bo is next"));
    world.answers(world.bo);
    for _ in 0..4 {
        let ctx = world.chain.host(PROGRAM).exec(world.chain.env(PROGRAM));
        let mut trigger = state::trigger(&ctx, 1).unwrap();
        firing::turned(&ctx, &mut trigger, judging::Turned::default()).unwrap();
    }
    world.readings(2);
    assert_eq!(world.holder(), world.ada);
    world.readings(1);
    assert_eq!(world.holder(), world.bo);
    let passed = &world.said()[1].2;
    assert!(passed.starts_with(&format!("<@{}> ", world.bo)));
    assert!(passed.contains("Ada did not answer here"));
    assert!(!passed.contains(&format!("<@{}>", world.ada)));
    assert!(passed.contains("Mina is next"));
    world.readings(3);
    assert_eq!(world.holder(), world.maker, "Bo spoke before the handoff");
    world.readings(9);
    assert_eq!(world.said().len(), 3);
}

#[test]
fn an_automatic_notice_in_the_holders_name_is_not_an_answer() {
    let world = piled_up();
    let notice = world.posts().remove(0).said;
    world.says_here(world.ada, notice);
    world.readings(3);
    assert_eq!(world.holder(), world.bo);
}

#[test]
fn a_word_keeps_only_the_turn_it_answered() {
    let world = piled_up();
    world.answers(world.ada);
    world.readings(5);
    assert_eq!(world.holder(), world.ada);
    world.shop("Quay", 0, 100);
    world.readings(3);
    world.shop("Quay", 25, 100);
    world.readings(3);
    assert_eq!(world.holder(), world.ada);
    world.readings(3);
    assert_eq!(world.holder(), world.bo);
}

#[test]
fn an_old_firing_reads_what_the_holder_said_before_the_upgrade() {
    let world = piled_up();
    world.answers(world.ada);
    let ctx = world.chain.host(PROGRAM).exec(world.chain.env(PROGRAM));
    state::ASKED.remove(&ctx, &(1, 1));
    drop(ctx);
    world.readings(4);
    assert_eq!(world.holder(), world.ada);
}

#[test]
fn a_reply_after_a_page_of_other_words_is_not_silence() {
    let world = piled_up();
    for _ in 0..store::LISTED {
        world.answers(world.bo);
    }
    world.answers(world.ada);
    world.readings(6);
    assert_eq!(world.holder(), world.ada);
}

struct Home;

impl crosspond_trait::mock::StandIn for Home {
    fn here(_: &QueryCtx) -> Result<crosspond_trait::Here, Error> {
        Ok(crosspond_trait::mock::home([7; 32]))
    }
}

impl Program for Home {
    const NAME: &'static str = "acme/home";
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Home: crosspond_trait));
    type Op = ();
    type Query = ();
    type Reply = ();
    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

struct Workers;

thread_local! {
    static LOOKING: Cell<(AccountNumber, bool)> = const { Cell::new((0, false)) };
}

impl Program for Workers {
    const NAME: &'static str = AGENTS;
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Workers: agents_trait));
    type Op = ();
    type Query = ();
    type Reply = ();
    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl Agents for Workers {
    fn at(
        _: &QueryCtx,
        which: agents_trait::Which,
        _: PageRequest,
    ) -> Result<PageRows<Open<Work>>, Error> {
        let agents_trait::Which::Link(link) = which else {
            panic!("which alarm?")
        };
        assert!(link.ends_with(&format!("/@{PROGRAM}/1-1")), "{link}");
        Ok(PageRows {
            items: vec![Open::of(&Work::of(LOOKING.get().0, 1))],
            next: None,
        })
    }
    fn now(_: &QueryCtx, of: Vec<Followed>) -> Result<Vec<Open<Now>>, Error> {
        assert_eq!(of, [Followed::by_its_turn(1)]);
        let mut now = Now::of(1, ActivityState::Tools);
        if LOOKING.get().1 {
            now.does = Some(ActivityState::Preparing);
            now.unanswered = Some("no account".into());
        }
        Ok(vec![Open::of(&now)])
    }
    fn askable(
        _: &QueryCtx,
        _: AccountNumber,
        _: Whom,
        _: PageRequest,
    ) -> Result<PageRows<AskableAgent>, Error> {
        unreachable!()
    }
    fn told(
        _: &QueryCtx,
        _: Vec<Stretch>,
        _: PageRequest,
    ) -> Result<PageRows<(u32, Open<Gist>)>, Error> {
        unreachable!()
    }
    fn steps(_: &QueryCtx, _: Vec<Stretch>) -> Result<Vec<Option<u64>>, Error> {
        unreachable!()
    }
}

#[test]
fn an_agent_working_here_keeps_the_turn_but_an_unanswered_model_call_does_not() {
    let mut world = piled_up();
    world.chain.seat::<Home>(Home::NAME);
    world.chain.give_role(abi::role::CROSSPOND, Home::NAME);
    world.chain.seat::<Workers>(AGENTS);
    world.chain.give_role(agents_trait::NAME, AGENTS);
    LOOKING.set((world.ada, false));
    world.readings(6);
    assert_eq!(world.holder(), world.ada);
    LOOKING.set((world.ada, true));
    world.readings(3);
    assert_eq!(world.holder(), world.bo);
    LOOKING.set((world.ada, false));
    world.readings(3);
    assert_eq!(world.holder(), world.maker);
}
