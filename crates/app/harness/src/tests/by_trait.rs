//! What harness answers and takes by the `agents` trait: its own rows, each place where it stands now.
use ::program::within::Sealed;
use abi::open::Open;
use agents_trait::{
    ActivityState, AskedIn, CallPart, Made, Mark, Op as Asks, Origin, Query as Question,
    Reply as Answer, Standing, Stood, Told, Where, Which, Whose, Work,
};

use super::*;

fn asked(chain: &MockChain, question: &Question) -> Answer {
    let question = Sealed::of::<Asks>(question);
    chain.query(PROGRAM, &question).unwrap()
}

fn at_work(chain: &MockChain) -> Vec<Work> {
    let question = Question::Works {
        of: Whose::AtWork,
        page: PageRequest::every(),
    };
    let Answer::Works(works) = asked(chain, &question) else {
        panic!("Works answers what conversations are on")
    };
    works.items.iter().filter_map(Open::read).collect()
}

fn standing(chain: &MockChain, of: Which) -> Vec<Standing> {
    let page = PageRequest::every();
    let Answer::Standing(standing) = asked(chain, &Question::Standing { of, page }) else {
        panic!("Standing answers how conversations stand")
    };
    standing.items.iter().filter_map(Open::read).collect()
}

fn marks(chain: &MockChain, of: Where) -> Vec<Mark> {
    let page = PageRequest::every();
    let Answer::Marks(marks) = asked(chain, &Question::Marks { of, page }) else {
        panic!("Marks answers who works at a place")
    };
    marks.items.iter().filter_map(Open::read).collect()
}

fn the_room() -> agents_trait::Address {
    agents_trait::Address::of(chat::room("general"))
}

#[test]
fn who_works_where_and_what_led_to_a_post_is_told_to_other_programs_screens() {
    let world = world();
    let chain = &world.chain;
    super::public_activity::bind(&world);
    assert!(at_work(chain).is_empty(), "nobody was asked anything");
    let conversation = world.opened("m1", "hello", Some(WINDOW));
    let room = Stood {
        at: the_room(),
        is_a_room: true,
    };
    let work = Work {
        conversation,
        agent: world.agent,
        at: Some(room.clone()),
        topic: None,
        asked: Some(AskedIn {
            place: room.clone(),
            seq: 1,
            by: Principal::Account(world.ada),
        }),
    };
    assert_eq!(at_work(chain), [work]);
    let mark = Mark {
        conversation,
        agent: world.agent,
        at: the_room(),
        state: ActivityState::Preparing,
    };
    assert_eq!(marks(chain, Where::At(the_room())), [mark]);
    let here = standing(chain, Which::At(the_room()));
    let stands: Vec<_> = here
        .iter()
        .map(|row| (row.conversation, row.agent, row.is_at_work))
        .collect();
    assert_eq!(stands, [(conversation, world.agent, true)]);
    assert_eq!(standing(chain, Which::These(vec![conversation])), here);

    let says = json!({"at": room_at("general"), "text": "answer"});
    super::schedule::turn(&world, 3, &[("post", "post", says)]);
    let message = format!("harness-{conversation}-post");
    let question = Question::Origins {
        messages: vec![message.clone(), "nobodys".into()],
        page: PageRequest::every(),
    };
    let Answer::Origins(origins) = asked(chain, &question) else {
        panic!("Origins answers what posts came from")
    };
    let origins: Vec<Origin> = origins.items.iter().filter_map(Open::read).collect();
    let [origin] = origins.as_slice() else {
        panic!("one was an agent's: {origins:?}")
    };
    assert_eq!(
        (&origin.message, origin.conversation, &origin.at),
        (&message, conversation, &Some(room))
    );
    let made = Made {
        effort: origin.made.as_ref().and_then(|made| made.effort.clone()),
        model: "claude-test".into(),
        read: 13,
        cached: 3,
        wrote: 5,
        filled: Some(0),
    };
    assert_eq!(origin.made, Some(made));

    let question = Question::Told {
        conversation,
        from: 1,
        page: PageRequest::every(),
    };
    let Answer::Told(gists) = asked(chain, &question) else {
        panic!("Told answers a conversation's frames")
    };
    let gists = gists.items.iter().filter_map(Open::read);
    let told: Vec<Told> = gists
        .flat_map(|gist| gist.told.iter().filter_map(Open::read).collect::<Vec<_>>())
        .collect();
    assert_eq!(told.first(), Some(&Told::Asked));
    let part = CallPart {
        call: "post".into(),
        nth: 0,
    };
    assert!(told.contains(&Told::Posted { part, message }), "{told:?}");
}

#[test]
fn a_conversation_is_asked_again_by_the_trait_as_by_harness_own_op() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    let (request, _) = open_request(chain);
    let lost = "the halo restarted while this call was answered";
    answer(chain, &request, model::Answer::Lost(lost.into()));
    let retry = Sealed::of::<Asks>(&Asks::Retry {
        conversation: thread,
    });
    let refused = chain.submit(signed(b"a stranger"), PROGRAM, &retry);
    let own = chain.submit(signed(b"a stranger"), PROGRAM, &Op::Retry { thread });
    assert_eq!(refused.unwrap_err(), own.unwrap_err());
    chain.submit(signed(ADA), PROGRAM, &retry).unwrap();
    assert_eq!(called(chain).len(), 1);
    assert_eq!(
        crate::describe_by_trait(&retry.bytes()),
        Some(crate::describe(&Op::Retry { thread }))
    );
}
