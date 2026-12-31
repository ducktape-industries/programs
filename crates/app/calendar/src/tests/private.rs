//! Private events: nothing in the open says what one is about, its words are handed on encrypted, and
//! those who open it are those in it.
use encryption_role::{KEY_BEHIND, NO_KEY, Resource, Sealed};

use super::*;

fn sealed(version: u32, long: usize) -> Sealed {
    Sealed {
        version,
        bytes: vec![7; long],
    }
}

fn seal(event: EventId, words: Sealed, over: u32) -> Op {
    Op::Seal { event, words, over }
}

/// A private event of these people's, on the afternoon of Friday the 5th.
fn private(people: Vec<AccountNumber>) -> Op {
    let Op::Create {
        when,
        work,
        links,
        after,
        from,
        ..
    } = meeting("", "2027-02-05 15:00", "2027-02-05 16:00").op()
    else {
        unreachable!("a meeting is made");
    };
    Op::Create {
        title: None,
        about: None,
        when,
        people,
        work,
        place: None,
        links,
        due: false,
        with: None,
        after,
        private: true,
        from,
    }
}

impl World {
    /// The devices of those who open the event agree on its next key, and one of them says so.
    fn agree_on_a_key(&self, by: &[u8], event: EventId) {
        let agreed = other_encryption::Op::Agreed {
            thing: Resource::new(PROGRAM, EVENT, &event.to_string()),
            public: vec![6; 32],
        };
        let done = self.chain.submit(signed(by), Circle::NAME, &agreed);
        done.unwrap();
    }

    fn code_of(&self, key: &[u8], op: Op) -> String {
        self.submit(key, &op).unwrap_err().code.to_string()
    }
}

#[test]
fn a_private_event_is_busy_to_all_and_its_words_go_on_encrypted() {
    let world = world();
    let event: EventId =
        abi::decode(&world.does(MINA, private(vec![world.mina, world.jun]))).unwrap();
    let on_its_day = || {
        world
            .days(&[world.mina], "2027-02-05", "2027-02-05")
            .remove(0)
    };
    let bare = on_its_day();
    assert!(bare.is_private);
    assert_eq!(
        (bare.title.as_str(), bare.sealed, bare.holds),
        ("", None, 0)
    );
    let words = sealed(1, 40);
    let early = world.code_of(MINA, seal(event, words.clone(), 0));
    assert_eq!(early, NO_KEY, "nobody's device made its key yet");
    world.agree_on_a_key(MINA, event);
    let outside = world.refuses(SORA, seal(event, words.clone(), 0));
    assert!(outside.contains("only those in it"), "{outside}");
    world.does(JUN, seal(event, words.clone(), 0));
    assert_eq!(on_its_day().sealed, Some(words.clone()));
    let whole = world.event(event);
    assert_eq!(whole.revision, 1);
    assert_eq!(whole.said.read(), Some(Said::Private(Some(words))));
    let older = world.code_of(MINA, seal(event, sealed(1, 50), 0));
    assert_eq!(older, "stale", "Jun wrote it since Mina read it");
    let long = world.refuses(MINA, seal(event, sealed(1, 8_001), 1));
    assert!(long.contains("8000 bytes"), "{long}");
    world.does(MINA, seal(event, sealed(1, 8_000), 1));
}

#[test]
fn nothing_in_the_open_says_what_a_private_event_is_about() {
    let world = world();
    let people = vec![world.mina];
    let mut named = private(people.clone());
    if let Op::Create { title, .. } = &mut named {
        *title = Some("Dentist".to_owned());
    }
    let refused = world.refuses(MINA, named);
    assert!(refused.contains("says nothing in the open"), "{refused}");
    let mut worked = private(people.clone());
    if let Op::Create { work, .. } = &mut worked {
        work.push(Does {
            agent: world.ada,
            work: "Call the dentist".to_owned(),
        });
    }
    let refused = world.refuses(MINA, worked);
    assert!(refused.contains("opens nothing encrypted"), "{refused}");
    let event: EventId = abi::decode(&world.does(MINA, private(people))).unwrap();
    let renamed = Op::Edit {
        event,
        title: Some("Dentist".to_owned()),
        about: None,
        place: None,
        link: Vec::new(),
        unlink: Vec::new(),
        due: None,
        with: None,
        after: Vec::new(),
        not_after: Vec::new(),
    };
    let refused = world.refuses(MINA, renamed);
    assert!(refused.contains("with seal"), "{refused}");
}

#[test]
fn a_private_event_is_opened_by_those_in_it_and_never_by_nobody() {
    let world = world();
    let nobody = world.refuses(MINA, private(Vec::new()));
    assert!(nobody.contains("nobody could open it"), "{nobody}");
    let event: EventId =
        abi::decode(&world.does(MINA, private(vec![world.mina, world.jun]))).unwrap();
    world.agree_on_a_key(JUN, event);
    let out = |account: AccountNumber| Op::TakeOut { event, account };
    world.does(MINA, out(world.jun));
    let behind = world.code_of(MINA, seal(event, sealed(1, 40), 0));
    assert_eq!(behind, KEY_BEHIND, "Jun still has the key of before");
    world.agree_on_a_key(MINA, event);
    world.does(MINA, seal(event, sealed(2, 40), 0));
    let last = world.refuses(MINA, out(world.mina));
    assert!(last.contains("call it off instead"), "{last}");
}
