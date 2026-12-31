//! What harness answers and takes by the `agents` trait: its own rows, each place where it stands now.
use ::program::within::Sealed;
use abi::open::Open;
use agents_trait::{
    ActivityState, AskedIn, CallPart, Followed, Made, Now, Op as Asks, PostFate, PostHeld,
    Query as Question, Reply as Answer, Since, Stood, Stretch, Told, Which, Work,
};

use super::*;

fn asked(chain: &MockChain, question: &Question) -> Answer {
    let question = Sealed::of::<Asks>(question);
    chain.query(PROGRAM, &question).unwrap()
}

pub(super) fn steps(chain: &MockChain, stretches: Vec<Stretch>) -> Vec<Option<u64>> {
    let Answer::Steps(counts) = asked(chain, &Question::Steps { stretches }) else {
        panic!("Steps answers once per stretch")
    };
    counts
}

pub(super) fn works(chain: &MockChain, which: Which) -> Vec<Work> {
    let page = PageRequest::every();
    let Answer::At(works) = asked(chain, &Question::At { which, page }) else {
        panic!("At answers who works where")
    };
    works.items.iter().filter_map(Open::read).collect()
}

pub(super) fn now(chain: &MockChain, conversation: u64, shows: Option<Vec<PostHeld>>) -> Now {
    let of = vec![Followed {
        conversation,
        hears: shows.is_some(),
        shows,
    }];
    let Answer::Now(now) = asked(chain, &Question::Now { of }) else {
        panic!("Now answers what conversations do")
    };
    now[0].read().unwrap()
}

pub(super) fn the_room() -> agents_trait::Address {
    agents_trait::Address::of(chat::room("general"))
}

#[test]
fn who_works_where_and_what_led_to_a_post_is_told_to_other_programs_screens() {
    let world = world();
    let chain = &world.chain;
    super::public_activity::bind(&world);
    assert!(
        works(chain, Which::AtWork).is_empty(),
        "nobody was asked anything"
    );
    let conversation = world.opened("m1", "hello", Some(WINDOW));
    let room = Stood {
        at: the_room(),
        is_a_room: true,
    };
    let work = Work {
        held_for: Some(room.clone()),
        asked: Some(AskedIn {
            place: room.clone(),
            seq: 1,
            by: Principal::Account(world.ada),
        }),
        model: Some("claude-test".into()),
        ..Work::of(world.agent, conversation)
    };
    assert_eq!(works(chain, Which::AtWork), std::slice::from_ref(&work));
    let its_own = works(chain, Which::These(vec![conversation]));
    assert_eq!(its_own, std::slice::from_ref(&work));
    assert_eq!(works(chain, Which::Of(world.agent)), its_own);
    let there = Work {
        at: Some(the_room()),
        ..work
    };
    assert_eq!(works(chain, Which::At(the_room())), [there]);
    let does = now(chain, conversation, None);
    assert_eq!(does.does, Some(ActivityState::Preparing));
    assert_eq!((does.turn, does.writes_at), (None, None));

    let says = json!({"at": room_at("general"), "text": "answer"});
    super::schedule::turn(&world, 3, &[("post", "post", says)]);
    let message = format!("harness-{conversation}-post");
    let posts = vec![message.clone(), "nobodys".into()];
    let wrote = works(chain, Which::Wrote(posts));
    let [wrote] = wrote.as_slice() else {
        panic!("one was an agent's: {wrote:?}")
    };
    assert_eq!(
        (wrote.conversation, &wrote.held_for),
        (conversation, &Some(room))
    );
    let [post] = wrote.wrote.as_slice() else {
        panic!("it wrote one of them: {wrote:?}")
    };
    let made = post.made.as_ref();
    let made = Made {
        effort: made.and_then(|made| made.effort.clone()),
        model: "claude-test".into(),
        read: 13,
        cached: 3,
        wrote: 5,
        filled: Some(0),
    };
    assert_eq!((&post.message, &post.made), (&message, &Some(made)));

    let shown = vec![PostHeld {
        message: message.clone(),
        bytes: 0,
        heard: None,
    }];
    let after = now(chain, conversation, Some(shown));
    assert_eq!(after.fates, [PostFate::Posted]);
    assert_eq!((after.feed, after.draft), (None, None));

    let stretches = vec![Stretch {
        conversation,
        since: Since::Frame(1),
        to: None,
    }];
    let before = Stretch {
        conversation,
        since: Since::Time(0),
        to: Some(message.clone()),
    };
    let after = Stretch {
        conversation,
        since: Since::Post(message.clone()),
        to: None,
    };
    let missing = Stretch {
        conversation,
        since: Since::Time(0),
        to: Some("not his".into()),
    };
    let counts = steps(chain, vec![before, missing, stretches[0].clone(), after]);
    assert_eq!(counts, [Some(0), None, Some(1), Some(0)]);
    let question = Question::Told {
        stretches,
        page: PageRequest::every(),
    };
    let Answer::Told(gists) = asked(chain, &question) else {
        panic!("Told answers a conversation's frames")
    };
    let gists = gists.items.iter().filter_map(|(_, gist)| gist.read());
    let told: Vec<Told> = gists
        .flat_map(|gist| gist.told.iter().filter_map(Open::read).collect::<Vec<_>>())
        .collect();
    assert_eq!(told.last(), Some(&Told::Asked), "the newest comes first");
    let part = CallPart {
        call: "post".into(),
        nth: 0,
    };
    assert!(told.contains(&Told::Posted { part, message }), "{told:?}");
}
