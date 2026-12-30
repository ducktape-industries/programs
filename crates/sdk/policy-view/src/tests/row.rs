//! The "Who can edit" row in a view that shows one item, and a policy's page in a view that shows it, against a
//! fake host.
use view::design::POINTER;
use view::methods::{HostSession, Query, Session};
use view::prelude::*;
use view::testing::TestAppContext;

use crate::item::WHO;
use crate::page::{self, PolicyPage, Shows};
use crate::{Held, Item, Label};

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Pane {
    #[serde(skip)]
    policy: Held,
}

impl View for Pane {
    const NAME: &'static str = "Pane";
    const CAPABILITIES: &'static [Capability] = &[Capability::Program];
    fn new(_: &mut Window, _: &mut Context<Self>) -> Self {
        Self::default()
    }
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let notes = Item {
            program: files::PROGRAM.into(),
            key: files::guard_key("/shared/notes.txt"),
            label: Label::Name("/shared/notes.txt".into()),
        };
        self.policy.hold(notes, None, cx);
    }
}

impl Render for Pane {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().children(self.policy.row("policy", &POINTER, &Theme::light()))
    }
}

#[test]
fn a_row_being_read_says_who_can_edit_once() {
    let mut cx = TestAppContext::new();
    cx.host().never::<Query<ownership::Ownership>>();
    cx.open::<Pane>();
    cx.run_until_parked();
    assert_eq!(cx.texts(), [WHO.said()]);
    assert_eq!(cx.reading(), ["Reading who can edit it"]);
}

#[test]
fn a_read_that_is_over_in_a_moment_never_shows_that_it_ran() {
    let mut cx = TestAppContext::new();
    cx.host().never::<Query<ownership::Ownership>>();
    cx.open::<Pane>();
    cx.run_until_parked();
    let words = cx.interactivity("policy/words");
    assert!(words.aria.busy);
    let motion = words.motion.as_ref().expect("it comes in");
    let unseen_for = motion.enter.as_ref().map(|enter| enter.timing.delay_ms);
    assert!(unseen_for > Some(0), "{unseen_for:?}");
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Policies {
    #[serde(skip)]
    page: Option<Entity<PolicyPage>>,
}

impl View for Policies {
    const NAME: &'static str = "Policies";
    const CAPABILITIES: &'static [Capability] =
        &[Capability::Program, Capability::Host, Capability::Blob];
    fn new(_: &mut Window, _: &mut Context<Self>) -> Self {
        Self::default()
    }
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.page = Some(PolicyPage::open(Shows::Policy(3), cx));
    }
}

impl Render for Policies {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let (stays, light) = (|_: &mut App| {}, Theme::light());
        let drawn = (self.page.iter())
            .map(|page| page::render(page, "policy", "testnet#0a1b2c3d", stays, &POINTER, &light));
        div().children(drawn)
    }
}

/// The policy ownership keeps as number 3, governing one repository of a forge that runs as `forge`.
fn governs_a_repository(query: ownership::Query) -> ownership::Reply {
    match query {
        ownership::Query::Policy { id } => ownership::Reply::Policy(Some(ownership::Policy {
            id,
            owner: ownership::Party::Program("board".into()),
            name: "Crew".into(),
            write: ownership::Writers::Owner,
            retired: false,
            switched_to: None,
        })),
        ownership::Query::SwitchedInto { .. } => {
            ownership::Reply::SwitchedInto(ownership::PageRows {
                items: Vec::new(),
                next: None,
            })
        }
        ownership::Query::Linked { .. } => ownership::Reply::Linked(ownership::PageResponse {
            height: 1,
            items: vec![ownership::Linked {
                program: "forge".into(),
                key: forge::owned_repo_key("core"),
            }],
            next: None,
        }),
        query => panic!("unexpected ownership query: {query:?}"),
    }
}

#[test]
fn a_policys_page_names_its_items_again_once_told_which_ids_the_network_runs_programs_under() {
    let mut cx = TestAppContext::new();
    cx.host()
        .handle::<Query<ownership::Ownership>>(|query| Ok(governs_a_repository(query)));
    cx.host().runs(&["board"]);
    cx.host().handle::<view::methods::BlobSection>(|_| {
        let title = b"ducktape.view.manifest\nDecisions\n\n\n640\n0123abcd\n\n\nnone\n";
        Ok(Some(view::methods::Sectioned {
            section: Some(title.to_vec()),
        }))
    });
    let sessions = cx.host().stream::<HostSession>();
    cx.open::<Policies>();
    cx.run_until_parked();
    assert!(cx.has_text("Decisions (board)"), "{:?}", cx.texts());
    assert!(cx.has_text("forge"), "{:?}", cx.texts());
    sessions.send(Session {
        runs_as: vec![(forge::PROGRAM.into(), "forge".into())],
        ..Session::default()
    });
    cx.run_until_parked();
    for said in ["core", "Forge repositories"] {
        assert!(cx.has_text(said), "{said}: {:?}", cx.texts());
    }
}
