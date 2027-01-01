//! The lines that say who, whoever asked or what they ask is about: nothing of one is seen until its
//! names are read, whoever asked is read as the lists are, before the tab that shows it is pressed, and
//! a name that can't be read is a number.
use approvals::Response as Answered;
use identity_role::{Kind, Known, Profile, Reference};
use view::methods::HostRoute;
use view::testing::TestAppContext;

use super::many::{three, wide};
use super::passed_on::PASS_ON;
use super::titled::is_told_of_the_card;
use super::{
    Book, CHIEF, Description, EDDY, Identities, ORTHORY, ProgramDescribe, TECH, Target, Value,
    answered, archive, asked, builds, everyone, field, hosting, in_another_view, one, opened,
    press, rename, seen_in, seen_under, shows, sign_in, who_is_who,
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
    cx.host().never::<Identities>();
    cx.open::<Requests>();
    sign_in(&cx, ORTHORY);
    cx.host().stream::<HostRoute>().send("3".to_owned());
    cx.run_until_parked();
    cx
}

fn names_are_refused(cx: &mut TestAppContext) {
    cx.host()
        .refuse::<Identities>("unavailable", "identity is away");
    cx.host().answer_held::<Identities>();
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
    let asked = cx.host().requests::<Identities>().into_iter();
    let asked = asked.flat_map(|asked| match asked {
        identity_role::Query::Who { are } => are,
        _ => Vec::new(),
    });
    let accounts = asked.filter_map(|named| match named {
        Reference::Account(number) => Some(number),
        _ => None,
    });
    accounts.collect()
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
    cx.host().never::<Identities>();
    press(&mut cx, "approval-tab-history");
    let seen = seen_in(&cx, ANSWERED);
    assert!(says(&seen, "Asked by tech · "), "{seen:?}");
}

#[test]
fn the_app_that_sent_a_request_is_not_who_its_headline_names() {
    let sender = 73;
    let title = "Mina asks for your approval to archive the room";
    let op = archive("launch", true);
    let choice = Target::Choice {
        program: op.program.clone(),
        key: "launch".into(),
        approve: op.payload,
        decline: vec![0],
    };
    let mut closed = asked(1, title, choice);
    closed.asker = sender;
    let mut waiting = asked(3, title, one(archive("notes", true)));
    waiting.asker = sender;
    let approved = answered(closed, ORTHORY, 950, Answered::Approved);
    let book = Book::of(vec![approved, waiting]);
    let mut people = everyone("Mina");
    people.push(Known::from(Profile {
        number: sender,
        name: "Courier".into(),
        kind: Kind::System(op.program),
    }));
    for (locale, by, approved) in [
        ("en", "Sent by Courier", "Approved"),
        ("ko-KR", "보낸 앱: Courier", "승인함"),
    ] {
        for width in [390., 1000.] {
            for row in [WAITING, ANSWERED] {
                let mut cx = hosting(&book);
                who_is_who(&cx, &book, people.clone());
                listed(&mut cx);
                cx.simulate_resize(width, 844.);
                cx.simulate_locale(&[locale]);
                cx.run_until_parked();
                if row == ANSWERED {
                    press(&mut cx, "approval-tab-history");
                }
                let seen = seen_in(&cx, row);
                assert!(says(&seen, title) && says(&seen, by), "{seen:?}");
                let aria = &cx.interactivity(row).aria;
                let label = aria.label.as_deref().unwrap();
                assert!(label.starts_with(title), "{label}");
                let rest = aria.description.as_deref().unwrap();
                assert!(rest.starts_with(by), "{rest}");
                if row == ANSWERED {
                    assert!(label.contains(approved), "{label}");
                }
                press(&mut cx, row);
                let card = seen_in(&cx, "approval");
                assert!(says(&card, title) && says(&card, by), "{card:?}");
                let group = &cx.interactivity("approval").aria;
                assert_eq!(group.label.as_deref(), Some(title));
            }
        }
    }
}

#[test]
fn a_row_says_who_asked_once_that_is_read_or_cannot_be() {
    for (tab, row) in [
        ("approval-tab-waiting", WAITING),
        ("approval-tab-history", ANSWERED),
    ] {
        let mut cx = hosting(&book());
        cx.host().never::<Identities>();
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
    let book = Book::of(vec![request]);
    let mut cx = opened_unnamed(in_another_view(&book));
    let is_told = |cx: &TestAppContext| {
        let seen = seen_under(cx, cx.root());
        assert!(says(&seen, "Archive the old build room"), "{seen:?}");
        let signed = seen.iter().any(|text| text.ends_with(" · 15 Jan 2027"));
        (says(&seen, "Asked by"), signed)
    };
    assert_eq!(is_told(&cx), (false, false));
    who_is_who(&cx, &book, everyone("eddy"));
    cx.host().answer_held::<Identities>();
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
        cx.host().never::<Identities>();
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
