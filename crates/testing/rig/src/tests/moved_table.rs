//! A program that answers the same question from another table: a view that knows only its contract
//! hears every write, before the move and after it.
use borsh::{BorshDeserialize, BorshSerialize};
use program::{Error, ExecCtx, Program, QueryCtx};
use serde::{Deserialize, Serialize};

use crate::Network;
use view::methods::Capability;
use view::testing::TestAppContext;
use view::{Context, IntoElement, ParentElement, Render, Reread, View, Window};

const FIRST: &str = "count";
const MOVED: &str = "by-shelf/1/count";

pub struct Shelf;

#[derive(Clone, Debug, BorshSerialize, BorshDeserialize)]
pub enum Shelving {
    Count(u64),
    Move,
}

#[derive(Clone, Debug, BorshSerialize, BorshDeserialize, ::program::Ask)]
#[ask(Shelf)]
pub enum Asked {
    #[ask(Said::Count(u64))]
    Count,
}

#[derive(Clone, Debug, BorshSerialize, BorshDeserialize)]
pub enum Said {
    Count(u64),
}

fn held(ctx: &QueryCtx) -> Result<(&'static str, u64), Error> {
    let moved: Option<u64> = ctx.record(MOVED)?;
    match moved {
        Some(count) => Ok((MOVED, count)),
        None => Ok((FIRST, ctx.record(FIRST)?.unwrap_or_default())),
    }
}

impl Program for Shelf {
    const NAME: &'static str = "shelf";
    type Op = Shelving;
    type Query = Asked;
    type Reply = Said;

    fn execute(ctx: &ExecCtx, op: Shelving) -> Result<(), Error> {
        let (table, count) = held(ctx)?;
        match op {
            Shelving::Count(count) => ctx.put(table, &count),
            Shelving::Move => {
                ctx.delete(FIRST);
                ctx.put(MOVED, &count);
            }
        }
        Ok(())
    }

    fn query(ctx: &QueryCtx, _: Asked) -> Result<Said, Error> {
        Ok(Said::Count(held(ctx)?.1))
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Shown {
    count: Reread<u64>,
}

impl View for Shown {
    const NAME: &'static str = "Shown";
    const CAPABILITIES: &'static [Capability] = &[Capability::Program];
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        cx.stand(
            self,
            |view| &mut view.count,
            ask::Count {},
            |count| count,
            |_, _| {},
        );
    }
}

impl Render for Shown {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let count = self.count.ready().map(u64::to_string);
        view::div().child(count.unwrap_or_default())
    }
}

#[test]
fn a_view_hears_a_program_that_moved_the_table_its_answer_is_read_from() {
    let net = Network::new();
    net.seat::<Shelf>("shelf");
    let ada = net.person("ada");
    let count = |count| {
        net.submit(ada, "shelf", &Shelving::Count(count)).unwrap();
    };
    count(5);
    let mut cx = TestAppContext::new();
    net.back(&cx.host());
    cx.open::<Shown>();
    cx.run_until_parked();
    assert!(cx.has_text("5"), "{:?}", cx.texts());
    count(6);
    cx.run_until_parked();
    assert!(cx.has_text("6"), "{:?}", cx.texts());
    net.submit(ada, "shelf", &Shelving::Move).unwrap();
    cx.run_until_parked();
    count(7);
    cx.run_until_parked();
    assert!(cx.has_text("7"), "{:?}", cx.texts());
}
