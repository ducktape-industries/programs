//! Harness beside a program in the `messaging` role that shares nothing with conversations, and a
//! program it never met whose things people talk about: agents hear, owe, answer and are given work
//! there as anywhere, since harness knows both by their traits alone.
use ::other_messaging::Board;
use ::program::Program;
use messaging_trait::{Address, Post, Resource, Said};
use resource_trait::{Access, Described, Label, Resources, What};

use super::*;

const BOARD: &str = "board";
const LATER: &str = "board-of-later";
const GARDEN: &str = "garden";
const ROSE: &str = "rose";

struct Garden;

impl Program for Garden {
    const NAME: &'static str = GARDEN;
    type Op = ();
    type Query = ();
    type Reply = ();
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Garden: resource_trait));

    fn execute(_: &::program::ExecCtx, (): ()) -> Result<(), ::program::Error> {
        Ok(())
    }

    fn query(_: &::program::QueryCtx, (): ()) -> Result<(), ::program::Error> {
        Ok(())
    }
}

impl Resources for Garden {
    fn access(
        _: &::program::QueryCtx,
        kind: &str,
        id: &str,
    ) -> Result<Option<Access>, ::program::Error> {
        Ok((kind == "bed" && id == ROSE).then_some(Access::OPEN))
    }

    fn describe(
        _: &::program::QueryCtx,
        what: What,
    ) -> Result<Option<Described>, ::program::Error> {
        Ok(match what {
            What::Object { kind, id, .. } if kind == "bed" && id == ROSE => Some(Described {
                at: Address::of(rose()),
                seq: None,
                label: Some(Label {
                    title: "The rose bed".into(),
                    path: vec![id],
                }),
            }),
            _ => None,
        })
    }
}

fn rose() -> Resource {
    Resource::new(GARDEN, "bed", ROSE)
}

fn beside_the_board() -> World {
    let roles = ::program::MockHost::roles();
    let roles = ::program::MockHost::roles_and(roles, messaging_trait::NAME, BOARD);
    let roles =
        ::program::MockHost::roles_and(roles, notifications_trait::NAME, attribution::PROGRAM);
    world_seating_beside(PROGRAM, roles, |chain| {
        chain.seat::<Board>(BOARD);
        chain.seat::<Garden>(GARDEN);
        chain.seat::<Board>(LATER);
        for program in [BOARD, LATER, GARDEN] {
            let register = abi::kernel::identity::Ask::RegisterProgram {
                program: program.into(),
            };
            let register = abi::kernel::Ask::Identity(register);
            chain.kernel(identity::PROGRAM, register).unwrap();
        }
    })
}

fn says(world: &World, who: &[u8], id: &str, text: &str) {
    says_on(world, BOARD, who, id, text);
}

fn says_on(world: &World, board: &str, who: &[u8], id: &str, text: &str) {
    let post = messaging_trait::Op::Post(Post {
        at: Address::of(rose()),
        message_id: id.into(),
        said: Said::typed(text),
        author: None,
    });
    let post = ::program::within::Sealed::of::<messaging_trait::Op>(&post);
    world.chain.submit(signed(who), board, &post).unwrap();
}

fn owes(world: &World) -> Vec<u64> {
    let asked = Query::Owed {
        agent: world.agent,
        page: PageRequest::every(),
    };
    let Reply::Owed(page) = world.chain.query(PROGRAM, &asked).unwrap() else {
        panic!("harness answers what an agent owes")
    };
    page.items.into_iter().map(|owed| owed.seq).collect()
}

fn heard(world: &World, thread: u64) -> Vec<String> {
    let bodies = frames(&world.chain, thread).into_iter();
    let bodies = bodies.chain(held(&world.chain, thread));
    let heard = bodies.filter(|body| matches!(body, Body::Heard { .. }));
    heard.map(|body| body.text()).collect()
}

#[test]
fn an_agent_hears_a_tag_at_a_thing_of_a_program_harness_never_met_and_its_post_answers_it() {
    let world = beside_the_board();
    let tag = format!("<@{}> water it", world.agent);
    says(&world, ADA, "ask", &tag);
    let [thread] = world.threads().try_into().unwrap();
    let [said] = heard(&world, thread.id).try_into().unwrap();
    assert!(said.ends_with("water it"), "{said}");
    assert!(said.contains("at=\"The rose bed\""), "{said}");
    assert!(said.contains("post=garden:bed:rose"), "{said}");
    assert_eq!(owes(&world), [1]);
    says(&world, &key_of(world.agent), "answer", "watered");
    assert!(owes(&world).is_empty());
}

#[test]
fn a_program_given_the_messaging_role_later_is_heard_from_then_on_and_the_one_before_no_more() {
    let mut world = beside_the_board();
    world.chain.give_role(messaging_trait::NAME, LATER);
    let tag = format!("<@{}> water it", world.agent);
    says(&world, ADA, "before", &tag);
    assert!(world.threads().is_empty());
    says_on(&world, LATER, ADA, "after", &tag);
    let [thread] = world.threads().try_into().unwrap();
    assert_eq!(heard(&world, thread.id).len(), 1);
}

#[test]
fn work_given_there_opens_a_conversation_bound_to_the_thing() {
    let world = beside_the_board();
    has_work(&world, &rose(), world.ada, &[world.agent]);
    let bound: Vec<_> = world.threads().into_iter().collect();
    assert_eq!(bound.len(), 1);
    says(&world, BO, "note", "the soil is dry");
    assert_eq!(world.threads().len(), 1);
    let told = heard(&world, bound[0].id);
    assert!(
        told.iter().any(|said| said.ends_with("the soil is dry")),
        "{told:?}"
    );
}
