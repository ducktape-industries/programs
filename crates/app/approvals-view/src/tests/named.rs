//! The lines that say who, whoever asked or what they ask is about: nothing of one is seen until its
//! names are read, whoever asked is read as the lists are, before the tab that shows it is pressed, and
//! a name that can't be read is a number.
use approvals::Answered;
use view::methods::HostRoute;
use view::prelude::Query as Asks;
use view::testing::TestAppContext;

use super::many::{three, wide};
use super::passed_on::PASS_ON;
use super::titled::is_told_of_the_card;
use super::{
    Book, CHIEF, Description, EDDY, ORTHORY, ProgramDescribe, TECH, Target, Value, account,
    answered, archive, asked, builds, field, hosting, in_another_view, one, opened, page, press,
    rename, seen_in, seen_under, shows, sign_in,
};
use crate::Requests;

const WAITING: &str = "approval-waiting-3";
const ANSWERED: &str = "approval-answered-1-at-950";
const MEMBER: &str = "member";
const NEEDS_CHIEF_BY_NUMBER: &str = "step 0: orthory may not rename builds. Ask account 17 through ducktape-industries/approvals to sign this op";

fn book() -> Book {
    let limit = asked(1, "Raise the upload limit", one(rename("uploads", "large")));
    let builds = one(archive("builds", true));
    Book::of(vec![
        answered(limit, ORTHORY, 950, Answered::Declined),
        asked(3, "Archive the old build room", builds),
    ])
}

fn listed(cx: &mut TestAppContext) {
    cx.open::<Requests>();
    sign_in(cx, ORTHORY);
    cx.run_until_parked();
}

fn opened_unnamed(mut cx: TestAppContext) -> TestAppContext {
    cx.host().never::<Asks<identity::Identity>>();
    cx.open::<Requests>();
    sign_in(&cx, ORTHORY);
    cx.host().stream::<HostRoute>().send("3".to_owned());
    cx.run_until_parked();
    cx
}

fn names_are_refused(cx: &mut TestAppContext) {
    cx.host()
        .refuse::<Asks<identity::Identity>>("unavailable", "identity is away");
    cx.host().answer_held::<Asks<identity::Identity>>();
    cx.run_until_parked();
}

fn about_a_member(op: &[u8]) -> Option<Description> {
    let (title, member) = match abi::decode(op).ok()? {
        ::chat::Op::SetChannelArchived { channel_id, .. } if channel_id == "alpha" => {
            ("Let someone in", EDDY)
        }
        ::chat::Op::SetChannelArchived { .. } => ("Let someone in", CHIEF),
        _ => ("Make someone an owner", ORTHORY),
    };
    Some(Description {
        title: title.into(),
        fields: vec![field(MEMBER, Value::Account(member))],
    })
}

fn faces_asked(cx: &TestAppContext) -> Vec<u64> {
    let asked = cx.host().requests::<Asks<identity::Identity>>().into_iter();
    let accounts = asked.filter_map(|asked| match asked {
        identity::Query::Faces { accounts } => Some(accounts),
        _ => None,
    });
    accounts.flatten().collect()
}

fn says(seen: &[String], said: &str) -> bool {
    seen.iter().any(|text| text.starts_with(said))
}

#[test]
fn whoever_asked_for_what_was_answered_is_read_before_history_is_pressed() {
    let limit = asked(1, "Raise the upload limit", one(rename("uploads", "large")));
    let limit = answered(limit, ORTHORY, 950, Answered::Declined);
    let mut cx = hosting(&Book::of(vec![limit]));
    listed(&mut cx);
    let asked = faces_asked(&cx);
    assert!(asked.contains(&TECH), "{asked:?}");
    cx.host().never::<Asks<identity::Identity>>();
    press(&mut cx, "approval-tab-history");
    let seen = seen_in(&cx, ANSWERED);
    assert!(says(&seen, "Asked by tech · "), "{seen:?}");
}

#[test]
fn a_row_says_who_asked_once_that_is_read_or_cannot_be() {
    for (tab, row) in [
        ("approval-tab-waiting", WAITING),
        ("approval-tab-history", ANSWERED),
    ] {
        let mut cx = hosting(&book());
        cx.host().never::<Asks<identity::Identity>>();
        listed(&mut cx);
        press(&mut cx, tab);
        let seen = seen_in(&cx, row);
        assert!(!seen.is_empty(), "{row}");
        assert!(!says(&seen, "Asked by"), "{row}: {seen:?}");
        names_are_refused(&mut cx);
        let seen = seen_in(&cx, row);
        let by_number = format!("Asked by account {TECH}");
        assert!(says(&seen, &by_number), "{row}: {seen:?}");
    }
}

#[test]
fn a_card_says_who_asked_and_who_signed_once_they_are_named() {
    let request = builds().requests.borrow()[0].clone();
    let request = answered(request, EDDY, 43, Answered::Ran);
    let mut cx = opened_unnamed(in_another_view(&Book::of(vec![request])));
    let is_told = |cx: &TestAppContext| {
        let seen = seen_under(cx, cx.root());
        assert!(says(&seen, "Archive the old build room"), "{seen:?}");
        let signed = seen.iter().any(|text| text.ends_with(" · 15 Jan 2027"));
        (says(&seen, "Asked by"), signed)
    };
    assert_eq!(is_told(&cx), (false, false));
    cx.host()
        .handle::<Asks<identity::Identity>>(|query| match query {
            identity::Query::Guards { .. } => Ok(identity::Reply::Guards(page(Vec::new()))),
            identity::Query::Faces { accounts } => {
                let accounts = accounts.into_iter().map(account);
                let faces = accounts.map(|account| account.map(|account| account.face().into()));
                Ok(identity::Reply::Faces(faces.collect()))
            }
            other => panic!("unexpected identity query: {other:?}"),
        });
    cx.host().answer_held::<Asks<identity::Identity>>();
    cx.run_until_parked();
    assert_eq!(is_told(&cx), (true, true));
    assert!(cx.has_text("Asked by tech") & cx.has_text("eddy · 15 Jan 2027"));
}

#[test]
fn whom_an_op_is_about_is_seen_once_they_are_named_or_cannot_be() {
    let alone = || one(archive("alpha", true));
    let several = || {
        Target::Ops(vec![
            archive("alpha", true),
            archive("beta", true),
            rename("gamma", "delta"),
        ])
    };
    for (target, is_titled, members) in [
        (alone(), false, vec![EDDY]),
        (alone(), true, vec![EDDY]),
        (several(), false, vec![EDDY, CHIEF, ORTHORY]),
        (several(), true, vec![ORTHORY]),
    ] {
        let cx = in_another_view(&Book::of(vec![asked(3, "Settle who is in", target)]));
        cx.host()
            .handle::<ProgramDescribe>(|(_, op)| Ok(about_a_member(&op)));
        let mut cx = opened_unnamed(cx);
        if is_titled {
            is_told_of_the_card(&cx);
            cx.run_until_parked();
        }
        let seen = seen_under(&cx, cx.root());
        assert_eq!(seen.is_empty(), is_titled, "that opens whole: {seen:?}");
        for unsaid in [MEMBER, "account"] {
            let is_said = seen.iter().any(|text| text.contains(unsaid));
            assert!(!is_said, "{unsaid} of {members:?}: {seen:?}");
        }
        names_are_refused(&mut cx);
        let seen = seen_under(&cx, cx.root());
        let by_number = members.iter().map(|member| format!("account {member}"));
        for said in by_number.chain([MEMBER.to_owned()]) {
            let is_said = seen.iter().any(|text| text.contains(&said));
            assert!(is_said, "{said}: {seen:?}");
        }
    }
}

#[test]
fn whom_to_ask_is_seen_once_they_are_named_or_cannot_be() {
    let needs = |book: Book, n: u64| {
        let code = error::code::UNAUTHORIZED;
        book.refuse(n, 0, code, NEEDS_CHIEF_BY_NUMBER);
        book
    };
    let on_a_card = opened(&needs(builds(), 3), 3);
    let of_many = wide(&needs(three(), 5));
    let ticked = ["approval-tick-3", "approval-tick-5", "approval-approve-all"];
    for (mut cx, presses, button) in [
        (on_a_card, &["approval-verb-0"][..], PASS_ON),
        (of_many, &ticked[..], "approval-pass-on-5"),
    ] {
        cx.host().never::<Asks<identity::Identity>>();
        for one in presses {
            press(&mut cx, one);
        }
        assert!(shows(&cx, button), "{button}: {:?}", cx.texts());
        let seen = seen_under(&cx, cx.root());
        assert!(!says(&seen, "Ask "), "{button}: {seen:?}");
        names_are_refused(&mut cx);
        let seen = seen_under(&cx, cx.root());
        let asks = format!("Ask account {CHIEF}");
        assert!(says(&seen, &asks), "{button}: {seen:?}");
    }
}
