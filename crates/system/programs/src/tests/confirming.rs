//! What the card says of a change before somebody asks for it: an app by its own name, each version by when
//! it came and what it was built from, and all else the change brings.
use ::program::source::SECTION as SOURCE;
use ::program::view::{MANIFEST_SECTION, NAME_LINE, SAYS_LINE};
use confirming_trait::{Confirming as _, Said, Sending, Words, in_language};
use identity_role::mock::{HostIdentity as _, Roster};
use identity_role::{Kind, Profile};

use super::landed::{all_landed, tell_at};
use super::sections::module;
use super::{
    BlobId, MockHost, Origin, entry, env, founded_with_blobs, readable, schedule, set_with,
};
use crate::ran::{RAN, RAN_FROM};
use crate::{Change, Op, Programs, Scheduled, Source, Step};

const APP: &str = "acme/pages";
const DAY: u64 = 86_400_000;
const NEW_YEARS_EVE: u64 = 1_798_675_200_000;

fn built_from(commit: &str) -> Vec<u8> {
    let mut lines = vec![String::new(); SAYS_LINE + 1];
    lines[NAME_LINE] = "Pages".into();
    lines[SAYS_LINE] =
        r#"{"of":"a","texts":[{"name":"name","lines":[["en","Pages"],["ko","페이지"]]}]}"#.into();
    let source = Source {
        repo: "apps".into(),
        commit: commit.repeat(20),
    };
    module(&[
        (MANIFEST_SECTION, lines.join("\n").as_bytes()),
        (SOURCE, &abi::encode(&source)),
    ])
}

fn lands_on(store: &MockHost, height: u64, time: u64, change: Change) {
    schedule(store, height, change).unwrap();
    tell_at(store, height, time, all_landed());
}

pub(super) fn asked(store: &MockHost, origin: Origin, op: &Op) -> Vec<Said> {
    let sending = Sending {
        op: abi::encode(op),
        by: None,
        once_approved: true,
        block_time: None,
    };
    Programs::words(&store.query(env(9, origin)), sending).unwrap()
}

fn said(store: &MockHost, op: &Op, language: &str) -> Words {
    let said = asked(store, Origin::Root, op);
    in_language(&said, language).unwrap().clone()
}

fn now(change: Change) -> Op {
    Op::ScheduleOverIn {
        blocks: 60,
        change,
        expected: None,
    }
}

fn rows(words: &Words) -> Vec<(&str, &str)> {
    let facts = words.facts.iter();
    let facts = facts.map(|fact| (fact.label.as_str(), fact.value.as_str()));
    facts.collect()
}

/// A network where `Pages` ran at commit aaaa and runs at bbbb now, each with its code.
fn two_versions() -> (MockHost, MockHost, [BlobId; 2]) {
    let (store, blobs) = founded_with_blobs();
    let codes = ["aa", "bb"].map(|commit| readable(&store, &blobs, &built_from(commit)));
    lands_on(
        &store,
        5,
        NEW_YEARS_EVE - 3 * DAY,
        set_with(APP, codes[0], 0),
    );
    lands_on(&store, 6, NEW_YEARS_EVE, set_with(APP, codes[1], 0));
    (store, blobs, codes)
}

#[test]
fn an_earlier_version_is_called_that_with_the_day_it_came_and_its_commit() {
    let (store, _, [before, _]) = two_versions();
    let back = now(set_with(APP, before, 0));
    let words = said(&store, &back, "en");
    assert_eq!(words.title, "Pages goes back to an earlier version");
    assert!(words.is_whole);
    assert_eq!(
        rows(&words),
        [
            ("Full name", APP),
            ("Runs now", "2026-12-31, bbbbbbb"),
            ("Would run", "2026-12-28, aaaaaaa"),
            ("Takes effect", "Soon after the approval"),
        ]
    );
    let korean = said(&store, &back, "ko");
    assert_eq!(korean.title, "페이지 앱을 이전 버전으로 되돌릴까요?");
}

#[test]
fn a_code_that_never_ran_here_and_settings_that_come_with_it_are_said() {
    let (store, blobs, _) = two_versions();
    let unstamped = readable(&store, &blobs, &module(&[("plain", b"code")]));
    let words = said(&store, &now(set_with(APP, unstamped, 1)), "en");
    assert_eq!(words.title, "Pages changes to another version");
    assert_eq!(
        rows(&words)[2..4],
        [
            ("Would run", "no record of it here, source not stated"),
            ("Settings", "change too"),
        ]
    );
    assert!(!words.is_whole, "nothing here says what the settings are");
}

#[test]
fn only_the_founding_says_from_the_start_and_an_unknown_day_is_said_to_be_that() {
    let (store, _, [before, runs]) = two_versions();
    let ctx = store.exec(env(8, Origin::Root));
    for (place, _) in RAN.all(&ctx).unwrap() {
        if place.0 == APP {
            RAN.remove(&ctx, &place);
        }
    }
    lands_on(&store, 7, NEW_YEARS_EVE, Change::SetHook(APP.into()));
    let words = said(&store, &now(set_with(APP, before, 0)), "en");
    let still = ("Runs now", "bbbbbbb");
    assert_eq!(rows(&words)[1], still, "it never stopped running");
    lands_on(&store, 8, NEW_YEARS_EVE, set_with(APP, before, 0));
    let words = said(&store, &now(set_with(APP, runs, 0)), "en");
    assert_eq!(words.title, "Pages goes back to an earlier version");
    let unknown = ("Would run", "ran here before, day unknown, bbbbbbb");
    assert_eq!(rows(&words)[2], unknown);
    let korean = said(&store, &now(set_with(APP, runs, 0)), "ko");
    let prior = ("적용할 버전", "이전 버전(적용일 알 수 없음), bbbbbbb");
    assert_eq!(rows(&korean)[2], prior);
    let founded = said(&store, &now(Change::Set(entry("boot", runs))), "en");
    let (label, runs_now) = rows(&founded)[1];
    assert_eq!(label, "Runs now");
    assert!(runs_now.starts_with("from the start, "), "{runs_now}");
}

#[test]
fn two_apps_of_one_name_are_told_apart_by_their_whole_ids() {
    let (store, _, [code, _]) = two_versions();
    let other = "mallory/pages";
    lands_on(&store, 7, NEW_YEARS_EVE, Change::Set(entry(other, code)));
    let takes_off = |app: &str| said(&store, &now(Change::Remove(app.into())), "en");
    let (ours, theirs) = (takes_off(APP), takes_off(other));
    assert_eq!(ours.title, theirs.title);
    assert_eq!(rows(&ours)[0], ("Full name", APP));
    assert_eq!(rows(&theirs)[0], ("Full name", other));
}

#[test]
fn an_app_that_may_update_every_app_or_no_longer_is_called_by_its_name_beside_its_whole_id() {
    let (store, _, _) = two_versions();
    let updater = |number, name: &str, kind| Profile {
        number,
        name: name.to_owned(),
        kind,
    };
    store.identity(Roster::from(vec![
        updater(7, APP, Kind::System(APP.into())),
        updater(8, "Ada", Kind::User),
    ]));
    let by_the_vote = || Origin::Program(MockHost::role(abi::role::VALIDATORS));
    let said = |origin, account, may, language| {
        let said = asked(&store, origin, &Op::LetUpdate { account, may });
        in_language(&said, language).unwrap().clone()
    };
    let lets = said(by_the_vote(), 7, true, "en");
    let may = "The app pages can change the version of every app here from now on";
    assert_eq!(lets.title, may);
    let asks = said(Origin::Root, 7, true, "en");
    let ends = said(by_the_vote(), 7, false, "en");
    for words in [&lets, &asks, &ends] {
        assert_eq!(rows(words), [("Full name", APP)], "{}", words.title);
    }
    let korean = "pages 앱에게 이 워크스페이스의 모든 앱을 업데이트할 권한을 줄까요?";
    assert_eq!(said(by_the_vote(), 7, true, "ko").title, korean);
    let ada = said(by_the_vote(), 8, true, "en");
    let may = "Ada can change the version of every app here from now on";
    assert_eq!((ada.title.as_str(), rows(&ada)), (may, Vec::new()));
}

#[test]
fn a_change_called_off_says_what_it_was_and_what_goes_ahead() {
    let (store, _, [before, runs]) = two_versions();
    let cancel = |height| Op::Cancel {
        height,
        program: APP.into(),
    };
    schedule(&store, 20, set_with(APP, before, 0)).unwrap();
    let words = said(&store, &cancel(20), "en");
    assert_eq!(words.title, "The change to Pages is called off");
    assert_eq!(words.follows, ["It stays as it is now."]);
    let was = "2026-12-31, bbbbbbb → 2026-12-28, aaaaaaa, an earlier version";
    assert_eq!(
        rows(&words),
        [
            ("Full name", APP),
            ("Called off", was),
            ("Was to take effect", "Soon"),
        ]
    );
    schedule(&store, 30, set_with(APP, runs, 0)).unwrap();
    assert_eq!(
        said(&store, &cancel(30), "en").follows,
        ["Another change to it still goes ahead."]
    );
    assert!(
        asked(&store, Origin::Root, &cancel(40)).is_empty(),
        "nothing waits there"
    );
}

#[test]
fn a_change_that_comes_after_anothers_names_it() {
    let (store, _, [before, _]) = two_versions();
    let words = said(
        &store,
        &Op::ScheduleAfter {
            scheduled: Scheduled {
                height: 500,
                change: set_with(APP, before, 0),
            },
            expected: None,
            after: vec!["acme/drive".into()],
        },
        "en",
    );
    let stays = "It stays as it is if an app it comes after can't be changed.";
    assert_eq!(words.follows, [stays]);
    assert!(rows(&words).contains(&("Comes after", "acme/drive")));
}

#[test]
fn settings_alone_and_the_version_that_runs_already_are_told_apart() {
    let (store, _, [_, runs]) = two_versions();
    let title = |params| said(&store, &now(set_with(APP, runs, params)), "en").title;
    assert_eq!(title(1), "Pages keeps its version, and its settings change");
    assert_eq!(title(0), "Pages keeps its version");
}

#[test]
fn an_app_that_comes_new_is_named_by_its_whole_id_too() {
    let (store, _, [code, _]) = two_versions();
    let words = said(
        &store,
        &now(Change::Set(entry("mallory/pages", code))),
        "en",
    );
    assert_eq!(words.title, "Adds the app Pages");
    assert_eq!(rows(&words)[0], ("Full name", "mallory/pages"));
}

#[test]
fn what_is_taken_off_with_all_it_keeps_says_so() {
    let (store, ..) = two_versions();
    let words = said(&store, &now(Change::Remove(APP.into())), "en");
    assert_eq!(words.title, "Takes Pages off this workspace");
    let lost = "Everything it keeps here is deleted for good.";
    assert_eq!(words.follows, [lost]);
}

#[test]
fn several_apps_at_once_stand_in_a_row_each() {
    let (store, _, [before, _]) = two_versions();
    let step = |change| Step {
        change,
        expected: None,
        after: Vec::new(),
    };
    let changes = vec![
        step(set_with(APP, before, 0)),
        step(Change::Remove("boot".into())),
    ];
    let both = Op::Schedule {
        blocks: 60,
        changes: changes.clone(),
    };
    let words = said(&store, &both, "en");
    let older = Op::ScheduleTogether {
        blocks: 60,
        changes,
    };
    assert_eq!(words, said(&store, &older, "en"));
    assert_eq!(words.title, "2 apps change at once");
    assert_eq!(
        rows(&words)[..2],
        [
            (
                "Pages",
                "acme/pages · 2026-12-31, bbbbbbb → 2026-12-28, aaaaaaa, an earlier version"
            ),
            ("boot", "boot · taken off, and all it keeps is deleted"),
        ]
    );
}

#[test]
fn a_moment_named_ahead_is_said_to_need_the_approval_by_then() {
    let (store, _, [before, _]) = two_versions();
    let scheduled = Scheduled {
        height: 500,
        change: set_with(APP, before, 0),
    };
    let over = Op::ScheduleOver {
        scheduled,
        expected: None,
    };
    let words = said(&store, &over, "en");
    let when = ("Takes effect", "Soon, if it is approved by then");
    assert_eq!(rows(&words).last(), Some(&when));
}

/// What a network that ran a build with no such record knows of the versions it ran before.
#[test]
fn the_landings_kept_from_before_say_when_each_version_came() {
    let (store, _, [before, _]) = two_versions();
    let ctx = store.exec(env(8, Origin::Root));
    let kept = || {
        let mut kept = RAN.all(&ctx).unwrap();
        kept.retain(|((name, _), _)| name == APP);
        kept
    };
    let landed = kept();
    assert_eq!(landed.len(), 2);
    for (place, _) in &landed {
        RAN.remove(&ctx, place);
    }
    RAN_FROM.remove(&ctx);
    store.take_emissions();
    crate::ran::upkeep(&ctx).unwrap();
    assert!(
        store.take_emissions().is_empty(),
        "one page holds these few"
    );
    assert_eq!(kept(), landed);
    let words = said(&store, &now(set_with(APP, before, 0)), "en");
    assert_eq!(words.title, "Pages goes back to an earlier version");
}
