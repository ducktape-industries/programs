// Looks: an account's pictures for what it is at, each held while it is shown, set by whoever may
// rename the account and gone with it.

use ::program::BlobId;

use super::foreign::picture;
use super::*;
use crate::{Look, Shown};

fn look(account: u64, look: Look, picture: Option<BlobId>) -> Op {
    Op::SetLook {
        account,
        look,
        picture,
    }
}

fn looks(store: &MockHost, account: u64) -> Vec<(Look, BlobId)> {
    let accounts = vec![account];
    let Reply::Faces(faces) = query(store, Query::Faces { accounts }) else {
        panic!("faces reply")
    };
    let face = faces[0].as_ref().and_then(|face| face.read()).unwrap();
    let shown = face.looks.0.into_iter().map(|shown| shown.read().unwrap());
    shown
        .map(|Shown { look, picture }| (look, picture))
        .collect()
}

fn held(store: &MockHost) -> Vec<BlobId> {
    let state = store.borrow();
    let lines = state.lines.iter();
    lines
        .filter(|((_, line), _)| line.starts_with(b"look/"))
        .map(|(_, picture)| *picture)
        .collect()
}

#[test]
fn each_look_is_set_changed_and_taken_away_alone_and_the_card_stays_as_it_was() {
    let store = memory();
    create(&store, ALICE, "Alice");
    let bot = create_agent(&store, ALICE, "Bot");
    let card = get(&store, bot);
    let manager = signed(&store, ALICE);
    let [sleeps, works, works_on] =
        [&b"sleeps"[..], b"works", b"works on"].map(|body| picture(&store, body));
    run(&store, &manager, look(bot, Look::Working, Some(works))).unwrap();
    run(&store, &manager, look(bot, Look::Asleep, Some(sleeps))).unwrap();
    assert_eq!(
        looks(&store, bot),
        [(Look::Asleep, sleeps), (Look::Working, works)]
    );
    run(&store, &manager, look(bot, Look::Working, Some(works_on))).unwrap();
    assert_eq!(
        looks(&store, bot),
        [(Look::Asleep, sleeps), (Look::Working, works_on)]
    );
    assert_eq!(
        held(&store),
        [sleeps, works_on],
        "the one replaced is let go"
    );
    run(&store, &manager, look(bot, Look::Asleep, None)).unwrap();
    assert_eq!(looks(&store, bot), [(Look::Working, works_on)]);
    assert_eq!(held(&store), [works_on]);
    assert_eq!(get(&store, bot), card);
}

#[test]
fn a_look_a_later_build_names_is_kept_and_answered() {
    let store = memory();
    create(&store, ALICE, "Alice");
    let bot = create_agent(&store, ALICE, "Bot");
    let sings = picture(&store, b"sings");
    let named_later = Look::Other(200);
    let set = look(bot, named_later, Some(sings));
    run(&store, &signed(&store, ALICE), set).unwrap();
    assert_eq!(looks(&store, bot), [(named_later, sings)]);
}

#[test]
fn looks_are_set_by_whoever_may_rename_the_account() {
    let store = memory();
    create(&store, ALICE, "Alice");
    create(&store, BOB, "Bob");
    let bot = create_agent(&store, ALICE, "Bot");
    let sleeps = picture(&store, b"sleeps");
    let set = || look(bot, Look::Asleep, Some(sleeps));
    let rename = Op::SetName {
        account: bot,
        name: "Bot".into(),
    };
    assert_eq!(needs(&store, &set()), needs(&store, &rename));
    let by_another = refused(&store, &signed(&store, BOB), set());
    assert_eq!(by_another.code, code::UNAUTHORIZED);
    let nowhere = look(bot, Look::Asleep, Some(BlobId::Sha256([9; 32])));
    let not_held = refused(&store, &signed(&store, ALICE), nowhere);
    assert_eq!(not_held.code, code::NOT_FOUND);
    assert_eq!(looks(&store, bot), []);
}

#[test]
fn a_revoked_account_shows_no_look_and_holds_none() {
    let store = memory();
    create(&store, ALICE, "Alice");
    let [bot, other] = ["Bot", "Other"].map(|name| create_agent(&store, ALICE, name));
    let manager = signed(&store, ALICE);
    let [sleeps, works] = [&b"sleeps"[..], b"works"].map(|body| picture(&store, body));
    for account in [bot, other] {
        run(&store, &manager, look(account, Look::Asleep, Some(sleeps))).unwrap();
        run(&store, &manager, look(account, Look::Stuck, Some(works))).unwrap();
    }
    run(&store, &manager, Op::Revoke { account: bot }).unwrap();
    assert_eq!(looks(&store, bot), []);
    let kept = [(Look::Asleep, sleeps), (Look::Stuck, works)];
    assert_eq!(looks(&store, other), kept);
    assert_eq!(held(&store), [sleeps, works]);
    let again = refused(&store, &manager, look(bot, Look::Asleep, Some(sleeps)));
    assert_eq!(again.code, code::WRONG_STATE);
}
