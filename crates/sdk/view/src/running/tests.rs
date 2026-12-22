//! An optional program against the test host: what is offered follows the roster's own answer as
//! the program is added, renamed and removed.
use super::Running;
use crate::methods::{Capability, NamedChanges, Query};
use crate::testing::TestAppContext;
use crate::{Context, IntoElement, ParentElement, Render, View, Window};
use programs_contract::{Contract, Entry, Query as Asked, Reply};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::rc::Rc;

const TEA: &str = "tea";

#[derive(Default, Serialize, Deserialize)]
struct Kettle {
    #[serde(skip)]
    tea: Running,
    #[serde(skip)]
    told: usize,
}

impl View for Kettle {
    const NAME: &'static str = "Kettle";
    const CAPABILITIES: &'static [Capability] = &[Capability::Program];

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        cx.follow_running(self, TEA, |view| &mut view.tea, |view, _| view.told += 1);
    }
}

impl Render for Kettle {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let offered = self.tea.runs_as().unwrap_or("nothing");
        crate::div().child(format!("offers {offered}"))
    }
}

type Roster = Rc<RefCell<Option<&'static str>>>;

fn answering(roster: &Roster) -> TestAppContext {
    let cx = TestAppContext::new();
    answer(&cx, roster);
    cx
}

fn answer(cx: &TestAppContext, roster: &Roster) {
    let runs = roster.clone();
    cx.host().handle::<Query<Contract>>(move |asked| {
        let Asked::Program(program) = asked else {
            panic!("only one program is asked about: {asked:?}")
        };
        assert_eq!(program, TEA);
        let entry = runs.borrow().map(|program| Entry {
            program: program.to_owned(),
            code: abi::BlobId::Sha256([1; 32]),
            params: Vec::new(),
        });
        Ok(Reply::Program { height: 1, entry })
    });
}

#[test]
fn a_program_is_offered_once_added_under_its_new_name_once_renamed_and_not_once_removed() {
    let roster = Roster::default();
    let mut cx = answering(&roster);
    let changes = cx.host().stream::<NamedChanges>();
    let view = cx.open::<Kettle>();
    cx.run_until_parked();
    assert!(cx.has_text("offers nothing"), "{:?}", cx.texts());
    for (runs, offered) in [
        (Some(TEA), "offers tea"),
        (Some("kettle/tea"), "offers kettle/tea"),
        (None, "offers nothing"),
    ] {
        *roster.borrow_mut() = runs;
        changes.send(None);
        cx.run_until_parked();
        assert!(cx.has_text(offered), "{:?}", cx.texts());
    }
    view.read(|view| assert_eq!(view.told, 4, "told of every answer"));
}

#[test]
fn nothing_is_offered_until_the_roster_answers_and_a_refused_reread_keeps_the_last_answer() {
    let roster = Rc::new(RefCell::new(Some(TEA)));
    let mut cx = TestAppContext::new();
    cx.host()
        .refuse::<Query<Contract>>("unavailable", "the node is behind");
    let changes = cx.host().stream::<NamedChanges>();
    cx.open::<Kettle>();
    cx.run_until_parked();
    assert!(cx.has_text("offers nothing"), "{:?}", cx.texts());
    answer(&cx, &roster);
    changes.send(None);
    cx.run_until_parked();
    assert!(cx.has_text("offers tea"), "{:?}", cx.texts());
    cx.host()
        .refuse::<Query<Contract>>("unavailable", "the node is behind");
    changes.send(None);
    cx.run_until_parked();
    assert!(cx.has_text("offers tea"), "{:?}", cx.texts());
}
