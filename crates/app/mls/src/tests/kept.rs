//! The secrets as devices sealed them, for each other and for recovery words: every device adds its own
//! row, none is ever replaced, and a wrong one shuts nothing for the others.
use super::*;

fn under_the_epoch(epoch: u64, version: u32, sealed: &[u8]) -> Op {
    Op::Seal {
        version,
        under: Under::Epoch {
            generation: 0,
            epoch,
        },
        sealed: sealed.to_vec(),
    }
}

fn under_a_later(later: u32, version: u32, sealed: &[u8]) -> Op {
    Op::Seal {
        version,
        under: Under::Version(later),
        sealed: sealed.to_vec(),
    }
}

fn to_words(version: u32, sealed: &[u8]) -> Op {
    Op::SealToWords {
        words: PAPER.to_vec(),
        version,
        sealed: sealed.to_vec(),
    }
}

impl World {
    /// Words on paper, whose signing key joined and published what they are sealed to.
    fn writes_words_down(&self) {
        self.joins(PAPER);
        let publish = identity::Op::PublishRecoveryKey {
            scheme: "a scheme".into(),
            sealing_key: b"public paper".to_vec(),
        };
        self.signs(PAPER, &publish);
    }

    fn copies(&self) -> Vec<SealedSecret> {
        let asked = Query::Words {
            words: PAPER.to_vec(),
            account: self.alice,
            page: PageRequest::default(),
        };
        match self.ask(asked) {
            Reply::Words(page) => page.items,
            other => panic!("{other:?}"),
        }
    }

    fn words_wait_for(&self, device: &[u8]) -> Vec<WaitingWords> {
        let asked = Query::WordsToSeal {
            account: self.alice,
            device: device.to_vec(),
            page: PageRequest::default(),
        };
        match self.ask(asked) {
            Reply::WordsToSeal(page) => page.items,
            other => panic!("{other:?}"),
        }
    }
}

#[test]
fn a_wrong_secret_stands_beside_the_right_one_of_another_device() {
    let world = world();
    let (mut laptop, _phone) = world.laptop_and_phone();
    let mut tablet = world.installs_on_a_new(TABLET);
    let carries_nonsense = Carried::Same {
        sealed: b"nonsense".to_vec(),
    };
    world.commits(&mut laptop, &[], &mut [&mut tablet], carries_nonsense);
    let right = under_the_epoch(2, 1, &secret(1));
    world.sends(PHONE, &right).unwrap();
    let rows = [by(LAPTOP, 1, b"nonsense".to_vec()), by(PHONE, 1, secret(1))];
    assert_eq!(world.at_epoch(0, 2), rows);

    world.founds(&mut laptop, 1, next(2, Some(9)));
    let mut phone = world.installs(PHONE);
    world.commits(&mut laptop, &[], &mut [&mut phone], same(2));
    world
        .sends(PHONE, &under_a_later(2, 1, &secret(1)))
        .unwrap();
    let below = world.versions(PageRequest::default()).items.remove(1);
    let sealed: Vec<Vec<u8>> = below.under.into_iter().map(|row| row.sealed).collect();
    assert_eq!((below.key, sealed), (key(1), vec![secret(9), secret(1)]));
}

#[test]
fn a_devices_second_row_under_the_same_key_changes_nothing() {
    let world = world();
    let (laptop, _phone) = world.laptop_and_phone();
    let again = under_the_epoch(1, 1, b"another");
    world.sends(&laptop.held.key, &again).unwrap();
    assert_eq!(world.at_epoch(0, 1), [by(LAPTOP, 1, secret(1))]);
}

#[test]
fn a_secret_goes_under_the_epoch_that_stands_or_the_newest_version_and_nowhere_else() {
    let world = world();
    let (mut laptop, _phone) = world.laptop_and_phone();
    let only_now = "only under the one that stands";
    world.refuses(LAPTOP, &under_the_epoch(0, 1, b"late"), only_now);
    world.refuses(LAPTOP, &under_the_epoch(2, 1, b"early"), only_now);
    world.refuses(LAPTOP, &under_a_later(1, 1, b"itself"), "the newest");

    world.is_lost(PHONE);
    world.commits(&mut laptop, &[1], &mut [], Carried::Next(next(2, Some(1))));
    world.refuses(LAPTOP, &under_the_epoch(2, 1, b"old"), only_now);
    world.refuses(LAPTOP, &under_a_later(1, 2, b"upward"), "the newest");
    world.refuses(LAPTOP, &under_a_later(2, 0, b"none"), "no key of version 0");
    world.refuses(LAPTOP, &under_the_epoch(2, 2, b""), "one is empty");
}

#[test]
fn a_version_is_the_one_its_secret_is_bound_to_or_it_is_refused() {
    let world = world();
    let (mut laptop, _phone) = world.laptop_and_phone();
    let anew = Op::Found {
        generation: 1,
        key: next(2, None),
    };
    world.is_lost(PHONE);
    world.commits(&mut laptop, &[1], &mut [], Carried::Next(next(2, Some(1))));
    world.refuses(LAPTOP, &anew, "the next is 3");
    assert_eq!(world.key(), Some(2));
}

#[test]
fn versions_come_newest_first_a_page_at_a_time() {
    let world = world();
    let mut laptop = world.installs(LAPTOP);
    world.founds(&mut laptop, 0, next(1, None));
    for version in [2, 3] {
        let started_anew = u64::from(version - 1);
        world.founds(&mut laptop, started_anew, next(version, Some(version - 1)));
    }
    let first = world.versions(PageRequest::first(2));
    let rest = world.versions(PageRequest::resume(first.next.clone(), 2));
    let read = |page: &PageResponse<Version>| {
        let versions = page.items.iter();
        versions
            .map(|version| version.key.version)
            .collect::<Vec<u32>>()
    };
    assert_eq!((read(&first), read(&rest)), (vec![3, 2], vec![1]));
    assert_eq!(rest.next, None);
}

#[test]
fn every_device_leaves_the_words_its_own_copy_of_the_newest_secret() {
    let world = world();
    let (mut laptop, _phone) = world.laptop_and_phone();
    world.refuses(LAPTOP, &to_words(1, &secret(1)), "no recovery words");
    world.writes_words_down();
    let paper = [WaitingWords {
        words: PAPER.to_vec(),
        scheme: "a scheme".into(),
        sealing_key: b"public paper".to_vec(),
    }];
    assert_eq!(world.words_wait_for(LAPTOP), paper);
    world.sends(LAPTOP, &to_words(1, &secret(1))).unwrap();
    world.sends(LAPTOP, &to_words(1, b"another")).unwrap();
    assert_eq!(world.words_wait_for(LAPTOP), []);
    assert_eq!(world.words_wait_for(PHONE), paper);
    world.sends(PHONE, &to_words(1, &secret(1))).unwrap();
    let both = [by(PHONE, 1, secret(1)), by(LAPTOP, 1, secret(1))];
    assert_eq!(world.copies(), both);

    world.is_lost(PHONE);
    assert_eq!(world.words_wait_for(LAPTOP), []);
    world.refuses(LAPTOP, &to_words(1, &secret(1)), "Commit the next");
    world.commits(&mut laptop, &[1], &mut [], Carried::Next(next(2, Some(1))));
    assert_eq!(world.words_wait_for(LAPTOP), paper);
    world.refuses(LAPTOP, &to_words(1, &secret(1)), "which is 2");
    world.sends(LAPTOP, &to_words(2, &secret(2))).unwrap();
    assert_eq!(world.copies()[0], by(LAPTOP, 2, secret(2)));

    world.is_lost(PAPER);
    assert_eq!(world.copies().len(), 3);
    assert_eq!(world.words_wait_for(LAPTOP), []);
}
