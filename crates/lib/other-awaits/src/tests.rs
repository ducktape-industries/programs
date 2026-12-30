//! The awaits role's suite on this second program, and a caller, a shop and its work beside it.
use awaits_role::{Ending, Ends as _, WorkWent};
use program::{Awaiting, Ctx, MockChain, MockHost, Origin};

use super::*;

struct Fixture;

impl conformance::awaits::Fixture for Fixture {
    type Program = Desk;

    fn host(&self) -> MockHost {
        MockHost::default()
    }
}

#[test]
fn fills_the_awaits_role() {
    conformance::awaits::run(&Fixture);
}

#[test]
fn answers_what_the_awaits_role_is_asked() {
    conformance::answers::<awaits_role::Contract, Desk>();
}

#[derive(Debug, BorshSerialize, BorshDeserialize)]
enum Sale {
    Order(String),
    Ready(String),
}

struct Shop;

impl Program for Shop {
    const NAME: &'static str = "shop";
    const ENDS: &'static str = "Order later\nReady at_once\n";
    type Op = Sale;
    type Query = String;
    type Reply = bool;

    fn execute(ctx: &ExecCtx, sale: Sale) -> Result<(), Error> {
        match sale {
            Sale::Order(work) => ctx.ending(Ending::later(&work, None)),
            Sale::Ready(work) => ctx.end(&work, WorkEnd::done(format!("{work} is ready"))),
        }
    }

    fn query(ctx: &QueryCtx, work: String) -> Result<bool, Error> {
        let on = Awaited::Work {
            target: ctx.env().program.clone(),
            work: abi::encode(&work),
        };
        Ok(awaits_role::waiting(ctx, on)?.is_some())
    }
}

#[derive(Debug, BorshSerialize, BorshDeserialize)]
enum Buy {
    From(String),
    Came(CallBrought),
}

struct Buyer;

impl Program for Buyer {
    const NAME: &'static str = "buyer";
    type Op = Buy;
    type Query = ();
    type Reply = Option<CallCame>;

    fn query(ctx: &QueryCtx, (): ()) -> Result<Option<CallCame>, Error> {
        ctx.record("came")
    }
}

impl Awaiting for Buyer {
    async fn execute(ctx: Ctx, buy: Buy) -> Result<(), Error> {
        match buy {
            Buy::From(work) => {
                let mut order = ctx.call_raw("shop", abi::encode(&Sale::Order(work)));
                let call = AwaitedCall {
                    program: "shop".into(),
                    ticket: order.ticket()?,
                };
                ctx.hold(call, CallBrought::to_op(Buy::Came))?;
                order.await.map(drop)
            }
            Buy::Came(brought) => {
                let from = ctx.env().sending_program()?;
                assert_eq!(from, MockHost::role(abi::role::AWAITS));
                ctx.put("came", &brought.came);
                Ok(())
            }
        }
    }
}

#[test]
fn a_caller_hears_the_end_of_a_work_a_block_after_it_is_over() {
    let mut chain = MockChain::default();
    chain.seat::<Desk>(MockHost::role(abi::role::AWAITS));
    chain.seat::<other_scheduler::Diary>(MockHost::role(abi::role::SCHEDULER));
    chain.seat::<Shop>("shop");
    chain.seat_awaiting::<Buyer>("buyer");
    for (program, account) in [("shop", 903), ("buyer", 904)] {
        chain.register(program, account);
    }
    chain.hold(b"ada".to_vec(), 1);
    let ada = || Origin::Signed(b"ada".to_vec());
    let waited = || -> bool { chain.query("shop", &"a chair".to_owned()).unwrap() };
    let came = || -> Option<CallCame> { chain.query("buyer", &()).unwrap() };
    chain.at(10, 0);
    chain
        .submit(ada(), "buyer", &Buy::From("a chair".into()))
        .unwrap();
    assert_eq!((waited(), came()), (true, None));
    chain
        .submit(ada(), "shop", &Sale::Ready("a chair".into()))
        .unwrap();
    assert_eq!((waited(), came()), (false, None));
    chain.at(12, 0);
    let Some(CallCame::End(end)) = came() else {
        panic!("the buyer is brought the end, not {:?}", came());
    };
    assert_eq!(
        (end.went, end.said.as_str()),
        (WorkWent::Done, "a chair is ready")
    );
}
