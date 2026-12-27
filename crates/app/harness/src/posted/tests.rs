use ::program::MockHost;

use super::*;

const TECH: AccountNumber = 21;
const GRACE: AccountNumber = 66;
const REVIEWER: AccountNumber = 56;

fn thread() -> Part {
    ("ducktape-industries/chat room pond".to_owned(), Some(86))
}

#[test]
fn an_agents_tag_is_kept_for_the_tagged_agent_and_taken_once_by_its_next_word_there() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env("harness"));
    handed(&ctx, &thread(), Some(GRACE), &Turn::Tagged(vec![TECH])).unwrap();
    let elsewhere = (thread().0, Some(90));
    assert!(took(&ctx, &elsewhere, TECH).unwrap().is_empty());
    assert!(took(&ctx, &thread(), REVIEWER).unwrap().is_empty());
    assert_eq!(took(&ctx, &thread(), TECH).unwrap(), [GRACE]);
    assert!(
        took(&ctx, &thread(), TECH).unwrap().is_empty(),
        "a turn handed back hands nothing on"
    );
}

#[test]
fn an_agents_tags_are_kept_for_each_agent_they_name_until_that_one_answers() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env("harness"));
    let both = Turn::Tagged(vec![TECH, REVIEWER]);
    handed(&ctx, &thread(), Some(GRACE), &both).unwrap();
    let (root_key, root) = thread();
    assert_eq!(took(&ctx, &thread(), TECH).unwrap(), [GRACE]);
    assert_eq!(
        handed_by(&ctx, GRACE).unwrap(),
        [(root_key, root, REVIEWER)]
    );
    assert_eq!(took(&ctx, &thread(), REVIEWER).unwrap(), [GRACE]);
    assert!(handed_by(&ctx, GRACE).unwrap().is_empty());
}

#[test]
fn a_turn_a_person_gives_lets_go_of_who_handed_the_taker_its_last() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env("harness"));
    for given in [
        Turn::Tagged(vec![TECH]),
        Turn::One(TECH),
        Turn::Agents(vec![TECH]),
    ] {
        handed(&ctx, &thread(), Some(GRACE), &Turn::Tagged(vec![TECH])).unwrap();
        handed(&ctx, &thread(), None, &given).unwrap();
        let handers = took(&ctx, &thread(), TECH).unwrap();
        assert!(handers.is_empty(), "{given:?}");
        assert!(handed_by(&ctx, GRACE).unwrap().is_empty(), "{given:?}");
    }
}

#[test]
fn an_agents_word_handed_back_is_no_tag_and_leaves_the_turns_others_gave() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env("harness"));
    handed(&ctx, &thread(), Some(GRACE), &Turn::Tagged(vec![TECH])).unwrap();
    let back = Turn::HandedBack(vec![TECH]);
    handed(&ctx, &thread(), Some(REVIEWER), &back).unwrap();
    assert_eq!(took(&ctx, &thread(), TECH).unwrap(), [GRACE]);
}

#[test]
fn the_one_agent_an_earlier_build_kept_for_a_taker_still_hears_its_answer() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env("harness"));
    let (root_key, root) = thread();
    THE_ONE_HANDER_KEPT_BEFORE.put(&ctx, &(root_key.clone(), root, TECH), &GRACE);
    HANDED_BY.insert(&ctx, &(GRACE, root_key.clone(), root, TECH));
    THE_ONE_HANDER_KEPT_BEFORE.put(&ctx, &(root_key.clone(), root, REVIEWER), &TECH);
    HANDED_BY.insert(&ctx, &(TECH, root_key, root, REVIEWER));
    let mut next = handers_page(&ctx, None, 1).unwrap();
    assert_eq!(HANDERS.all(&ctx).unwrap().len(), 1, "a page moves one row");
    while next.is_some() {
        next = handers_page(&ctx, next, 1).unwrap();
    }
    assert!(THE_ONE_HANDER_KEPT_BEFORE.all(&ctx).unwrap().is_empty());
    assert_eq!(took(&ctx, &thread(), TECH).unwrap(), [GRACE]);
    assert_eq!(took(&ctx, &thread(), REVIEWER).unwrap(), [TECH]);
    assert!(HANDED_BY.all(&ctx).unwrap().is_empty());
}

#[test]
fn an_answer_before_the_walk_comes_goes_back_to_the_one_kept_before_and_to_who_tagged_since() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env("harness"));
    let (root_key, root) = thread();
    THE_ONE_HANDER_KEPT_BEFORE.put(&ctx, &(root_key.clone(), root, TECH), &GRACE);
    HANDED_BY.insert(&ctx, &(GRACE, root_key, root, TECH));
    let tags_it = Turn::Tagged(vec![TECH]);
    for since in [REVIEWER, GRACE] {
        handed(&ctx, &thread(), Some(since), &tags_it).unwrap();
    }
    assert_eq!(took(&ctx, &thread(), TECH).unwrap(), [REVIEWER, GRACE]);
    assert!(HANDED_BY.all(&ctx).unwrap().is_empty());
    assert_eq!(handers_page(&ctx, None, 64).unwrap(), None);
    assert!(
        took(&ctx, &thread(), TECH).unwrap().is_empty(),
        "the walk finds nothing answered to bring back"
    );
}

#[test]
fn a_handoff_is_found_by_who_handed_it_until_the_taker_takes_it_back() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env("harness"));
    handed(&ctx, &thread(), Some(GRACE), &Turn::Tagged(vec![TECH])).unwrap();
    let (root_key, root) = thread();
    assert_eq!(handed_by(&ctx, GRACE).unwrap(), [(root_key, root, TECH)]);
    handed(&ctx, &thread(), Some(REVIEWER), &Turn::Tagged(vec![TECH])).unwrap();
    assert_eq!(
        took(&ctx, &thread(), TECH).unwrap(),
        [REVIEWER, GRACE],
        "one answer goes back to everyone who tagged it before"
    );
    assert!(handed_by(&ctx, GRACE).unwrap().is_empty());
    assert!(handed_by(&ctx, REVIEWER).unwrap().is_empty());
}

#[test]
fn an_account_is_a_person_or_an_agent_as_identity_says_here_or_over_a_link() {
    let listens = || Ok(Hears::Listens);
    let agent = Nature::Agent {
        standing: identity_contract::Standing::Active,
    };
    assert_eq!(who_is(Some(Nature::Person), listens).unwrap(), Who::Person);
    assert_eq!(
        who_is(Some(agent), listens).unwrap(),
        Who::Agent(Hears::Listens)
    );
    for standing in [Standing::Suspended, Standing::Revoked] {
        let never_asked = || panic!("what a stopped agent hears is not read");
        assert_eq!(
            who_is(Some(Nature::Agent { standing }), never_asked).unwrap(),
            Who::Stopped(standing)
        );
    }
    assert_eq!(who_is(Some(Nature::Program), listens).unwrap(), Who::Other);
    let machine = Nature::Node {
        standing: Standing::Active,
    };
    assert_eq!(who_is(Some(machine), listens).unwrap(), Who::Other);
    let collective = Nature::Resource {
        standing: Standing::Active,
    };
    assert_eq!(
        who_is(Some(collective), listens).unwrap(),
        Who::Other,
        "a resource's account takes no turns"
    );
    assert_eq!(
        who_is(None, listens).unwrap(),
        Who::Other,
        "a linked account before its network's card"
    );
}
