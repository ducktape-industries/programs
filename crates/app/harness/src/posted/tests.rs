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
    handed(&ctx, &thread(), Some(GRACE), &Turn::Tagged(TECH)).unwrap();
    let elsewhere = (thread().0, Some(90));
    assert_eq!(took(&ctx, &elsewhere, TECH).unwrap(), None);
    assert_eq!(took(&ctx, &thread(), REVIEWER).unwrap(), None);
    assert_eq!(took(&ctx, &thread(), TECH).unwrap(), Some(GRACE));
    assert_eq!(
        took(&ctx, &thread(), TECH).unwrap(),
        None,
        "a turn handed back hands nothing on"
    );
}

#[test]
fn a_turn_given_any_other_way_lets_go_of_who_handed_the_taker_its_last() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env("harness"));
    for given in [
        Turn::Tagged(TECH),
        Turn::One(TECH),
        Turn::Agents(vec![TECH]),
    ] {
        handed(&ctx, &thread(), Some(GRACE), &Turn::Tagged(TECH)).unwrap();
        handed(&ctx, &thread(), None, &given).unwrap();
        assert_eq!(took(&ctx, &thread(), TECH).unwrap(), None, "{given:?}");
    }
    handed(&ctx, &thread(), Some(GRACE), &Turn::Tagged(TECH)).unwrap();
    handed(&ctx, &thread(), Some(REVIEWER), &Turn::One(TECH)).unwrap();
    assert_eq!(
        took(&ctx, &thread(), TECH).unwrap(),
        None,
        "an agent's word handed back is no tag"
    );
}

#[test]
fn a_handoff_is_found_by_who_handed_it_until_the_taker_takes_it_back() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env("harness"));
    handed(&ctx, &thread(), Some(GRACE), &Turn::Tagged(TECH)).unwrap();
    let (root_key, root) = thread();
    assert_eq!(handed_by(&ctx, GRACE).unwrap(), [(root_key, root, TECH)]);
    handed(&ctx, &thread(), Some(REVIEWER), &Turn::Tagged(TECH)).unwrap();
    assert!(
        handed_by(&ctx, GRACE).unwrap().is_empty(),
        "a later handoff to the same taker replaces it"
    );
    took(&ctx, &thread(), TECH).unwrap();
    assert!(handed_by(&ctx, REVIEWER).unwrap().is_empty());
}
