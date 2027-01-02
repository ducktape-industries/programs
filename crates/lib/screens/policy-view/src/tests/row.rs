//! "Who can edit" in a view that shows one item, against a fake host: its row, the sheet over it, and the
//! ops its sheets send.
use ownership_role::{Contract as Ownership, Letting, Of, Op, Owned, Party, Query as Asks, Reply};
use ownership_role::{Policy, Writers};
use store::PageResponse;
use view::design::POINTER;
use view::methods::{BlobSection, LinkPlace, Query, Sectioned};
use view::prelude::*;
use view::testing::TestAppContext;

use crate::item::WHO;
use crate::{Held, Item, Label};

const CHAIN: &str = "testnet#0a1b2c3d";

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Pane {
    #[serde(skip)]
    policy: Held,
}

fn notes() -> Item {
    Item {
        program: "acme/shelf".into(),
        key: b"notes".to_vec(),
        label: Label::Name("notes.txt".into()),
    }
}

impl View for Pane {
    const NAME: &'static str = "Pane";
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Program,
        Capability::Op,
        Capability::Link,
        Capability::Blob,
    ];
    fn new(_: &mut Window, _: &mut Context<Self>) -> Self {
        Self::default()
    }
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.policy.hold(notes(), Some(Party::Account(7)), cx);
    }
}

impl Render for Pane {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let light = Theme::light();
        div()
            .children(self.policy.row("policy", &POINTER, &light))
            .children(self.policy.sheet("policy", CHAIN, &POINTER, &light))
    }
}

#[test]
fn a_row_being_read_says_who_can_edit_once() {
    let mut cx = TestAppContext::new();
    cx.host().never::<Query<Ownership>>();
    cx.open::<Pane>();
    cx.run_until_parked();
    assert_eq!(cx.texts(), [WHO.said()]);
    assert_eq!(cx.reading(), ["Reading who can edit it"]);
}

#[test]
fn a_read_that_is_over_in_a_moment_never_shows_that_it_ran() {
    let mut cx = TestAppContext::new();
    cx.host().never::<Query<Ownership>>();
    cx.open::<Pane>();
    cx.run_until_parked();
    let words = cx.interactivity("policy/words");
    assert!(words.aria.busy);
    let motion = words.motion.as_ref().expect("it comes in");
    let unseen_for = motion.enter.as_ref().map(|enter| enter.timing.delay_ms);
    assert!(unseen_for > Some(0), "{unseen_for:?}");
}

fn policy(id: u64, name: &str, write: Writers) -> Policy {
    Policy {
        id,
        owner: Party::Account(7),
        name: name.into(),
        write,
        retired: false,
        switched_to: None,
    }
}

fn crew() -> Writers {
    Writers::Listed(vec![Party::Program("board".into())])
}

/// The item is account 7's, on their policy 2, and they have another, 3.
fn owns_the_notes(asked: Asks) -> Reply {
    match asked {
        Asks::Rule { of, lets } => {
            let Item { program, key, .. } = notes();
            assert_eq!(of, Of::Item { program, key });
            assert_eq!(lets, [7], "the reader is asked for beside the item");
            Reply::Rule(Some(abi::open::Open::of(&Owned {
                owner: Party::Account(7),
                policy: 2,
                policy_owner: Party::Account(7),
                name: "Close".into(),
                write: Writers::Owner,
                retired: false,
                revision: 1,
                lets,
            })))
        }
        Asks::Policies { .. } => Reply::Policies(PageResponse {
            height: 1,
            items: vec![
                policy(2, "Close", Writers::Owner),
                policy(3, "Crew", crew()),
            ],
            next: None,
        }),
        asked => panic!("unexpected ownership query: {asked:?}"),
    }
}

fn opened() -> TestAppContext {
    let mut cx = TestAppContext::new();
    let host = cx.host();
    host.fills(abi::role::IDENTITY, Some("acme/people"));
    host.fills(abi::role::OWNERSHIP, Some("acme/teams"));
    host.runs(&["board"]);
    host.handle::<BlobSection>(|_| {
        let titled = b"ducktape.view.manifest\nDecisions\n\n\n640\n0123abcd\n\n\nnone\n";
        Ok(Some(Sectioned {
            section: Some(titled.to_vec()),
        }))
    });
    host.handle::<Query<Ownership>>(|asked| Ok(owns_the_notes(asked)));
    host.handle::<Submit<Ownership>>(|_| Ok(view::testing::applied(Vec::new())));
    host.handle::<Query<identity_role::Contract>>(|asked| {
        let named = identity_role::mock::people(|_| "Maya".into(), &asked);
        Ok(named.expect("who an account is"))
    });
    cx.open::<Pane>();
    cx.run_until_parked();
    cx
}

fn click(cx: &mut TestAppContext, key: &str) {
    cx.simulate_click(key);
    cx.run_until_parked();
}

#[test]
fn the_sheet_says_the_policy_and_leads_to_everything_under_it() {
    let mut cx = opened();
    assert!(cx.has_text("Only you"), "{:?}", cx.texts());
    click(&mut cx, "policy");
    for said in ["Who can edit notes.txt", "Close · #2", "In use"] {
        assert!(cx.has_text(said), "{said}: {:?}", cx.texts());
    }
    click(&mut cx, "policy/under");
    let page = "duck://testnet-0a1b2c3d/@acme/teams/policy/2";
    assert_eq!(cx.host().visited(LinkPlace::Here), [page]);
    assert!(cx.find("policy/sheet").is_none(), "the page may open here");
}

#[test]
fn another_policy_of_the_owners_is_given_by_who_it_lets_write() {
    let mut cx = opened();
    click(&mut cx, "policy");
    click(&mut cx, "policy/relink");
    assert!(cx.has_text("You and Decisions (board)"), "{:?}", cx.texts());
    click(&mut cx, "policy/relink/3");
    let Item { program, key, .. } = notes();
    let given = Op::LetWrite {
        program,
        key,
        name: "Crew".into(),
        to: Letting::Whole(crew()),
        like: Some(3),
    };
    assert_eq!(cx.host().requests::<Submit<Ownership>>(), [given]);
    assert!(cx.find("policy/sheet").is_none());
}
