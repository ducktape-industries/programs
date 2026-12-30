//! What mls announces at an account: that its key moved, as it is made and as identity says that one of
//! the account's signing keys is gone. It wakes whoever seals to the account, and says what stands then.
use super::*;

impl World {
    /// What mls said of Alice's key since the last look, once every block that carries it went by.
    fn hears(&self) -> Vec<(Option<u32>, Option<u32>)> {
        self.blocks_go_by();
        let at = ducklink::path(PROGRAM, &[&self.alice.to_string()]).unwrap();
        let heard = HEARD.take().into_iter().map(|heard| {
            assert_eq!(
                (heard.addresses, heard.kind.as_str()),
                (vec![at.clone()], ACCOUNT_KEY_KIND)
            );
            let moved: AccountKeyMoved = abi::decode(&heard.event).unwrap();
            assert_eq!(moved.account, self.alice);
            (moved.version, moved.left)
        });
        heard.collect()
    }
}

#[test]
fn whoever_seals_to_an_account_is_told_as_its_key_is_made_lost_and_made_again() {
    let world = world();
    let (mut laptop, _phone) = world.laptop_and_phone();
    assert_eq!(world.hears(), [(Some(1), None)]);
    world.founds(&mut laptop, 1, next(2, Some(1)));
    assert_eq!(world.hears(), [(Some(2), None)]);
    world.is_lost(PHONE);
    assert_eq!(world.hears(), [(None, Some(2))]);
    world.commits(&mut laptop, &[], &mut [], Carried::Next(next(3, Some(2))));
    assert_eq!(world.hears(), [(Some(3), Some(2))]);
    world.founds(&mut laptop, 2, next(4, Some(3)));
    assert_eq!(world.hears(), [(Some(4), Some(2))]);
    world.joins(TABLET);
    world.is_lost(TABLET);
    assert_eq!(world.hears(), [(None, Some(4))]);
}

#[test]
fn an_account_without_a_key_that_loses_one_is_no_news() {
    let world = world();
    world.joins(PHONE);
    world.is_lost(PHONE);
    assert_eq!(world.hears(), []);
}

#[test]
fn only_identitys_word_is_heard_and_nothing_in_it_is_believed() {
    let world = world();
    world.laptop_and_phone();
    world.hears();
    let gone = identity_contract::KeyGone {
        account: world.alice,
    };
    let says = |address: String| {
        let heard = subscriber_trait::Announcement {
            n: 1,
            addresses: vec![address],
            kind: identity_contract::KEY_GONE_KIND.into(),
            by: None,
            height: 1,
            text: String::new(),
            settles: false,
            asks: false,
            closed: false,
            related: Vec::new(),
            event: abi::encode(&gone),
        };
        let heard = subscriber_trait::Op::Heard(heard);
        let sealed = ::program::within::Sealed::of::<subscriber_trait::Op>(&heard);
        let subscriptions = Origin::Program(subscriptions::PROGRAM.into());
        world.chain.submit(subscriptions, PROGRAM, &sealed).unwrap();
        world.hears()
    };
    let elsewhere = ducklink::path(LISTENER, &["1"]).unwrap();
    assert_eq!(says(elsewhere), []);
    let of_identity = ducklink::path(identity::PROGRAM, &["1"]).unwrap();
    assert_eq!(says(of_identity), [(Some(1), None)], "no key is gone");
    assert_eq!(world.key(), Some(1));
}
