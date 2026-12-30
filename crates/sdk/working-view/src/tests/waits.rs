//! Each kind of wait in the words a person reads, drawn by a view over a fake node: a link as its own
//! program labels it.
use serde::{Deserialize, Serialize};
use view::methods::{BlobSection, Call, Capability, NamedQuery, Query, Sectioned};
use view::testing::TestAppContext;

use super::*;

const CHAIN: &str = "testnet#0a1b2c3d";

#[derive(Default, Serialize, Deserialize)]
struct Reader {
    #[serde(skip)]
    holds: Vec<Hold>,
    #[serde(skip)]
    waits: Waits,
}

impl SaysWaits for Reader {
    fn waits(&mut self) -> &mut Waits {
        &mut self.waits
    }
}

impl View for Reader {
    const NAME: &'static str = "Reader";
    const CAPABILITIES: &'static [Capability] =
        &[Capability::Program, Capability::Store, Capability::Blob];

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        cx.observe_self(|reader, _, cx| {
            let holds = reader.holds.clone();
            follow_waits(reader, CHAIN, holds, cx);
        })
        .detach();
    }
}

impl Render for Reader {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let mut names = Names {
            account: &mut |account| match account {
                18 => "eddy".into(),
                _ => "tech".into(),
            },
            waits: &self.waits,
        };
        let said = self.holds.iter().map(|hold| hold.said(&mut names));
        let said: Vec<Div> = said.map(|said| div().child(said)).collect();
        div().children(said)
    }
}

fn a_node() -> TestAppContext {
    let cx = TestAppContext::new();
    cx.host()
        .handle::<Query<programs_contract::Contract>>(|query| match query {
            programs_contract::Query::Program(name) => Ok(programs_contract::Reply::Program {
                height: 1,
                entry: (name == forge::PROGRAM).then(|| programs_contract::Entry {
                    code: abi::BlobId::Sha256([1; 32]),
                    program: name,
                    params: Vec::new(),
                }),
            }),
            programs_contract::Query::Views { .. } => Ok(view::testing::no_view_alone()),
            query => panic!("unexpected programs query: {query:?}"),
        });
    cx.host().handle::<BlobSection>(|_| {
        let interface = program::schema::interface::<forge::Forge>();
        Ok(Some(Sectioned {
            section: Some(abi::encode(&interface)),
        }))
    });
    cx.host().handle::<NamedQuery>(|call: Call| {
        let Ok(forge::Query::LinkPreviews(ask)) = abi::decode(&call.body) else {
            panic!("a question of links");
        };
        let labelled = |path: Vec<String>| {
            let label = format!("{} #{} · Say waits in words · open", path[0], path[2]);
            (path, Some(label))
        };
        let labels = store::labels::Labels {
            height: 1,
            items: ask.paths.into_iter().map(labelled).collect(),
            next: None,
        };
        Ok(abi::encode(&forge::Reply::LinkPreviews(labels)))
    });
    cx
}

#[test]
fn each_kind_of_wait_is_said_in_words_a_person_reads() {
    let linked = |program: &str, path: &[&str]| ducklink::mint(CHAIN, program, path).unwrap();
    let a_change = linked(forge::PROGRAM, &["core", "change", "1198"]);
    let on_nobody = linked("ducktape-industries/gone", &["7"]);
    let waits = [
        (On::Account(18), "on eddy"),
        (On::Accounts(vec![18, 21]), "on eddy, tech"),
        (On::Words("payments/12".into()), "on payments/12"),
        (
            On::Link(a_change),
            "on core #1198 · Say waits in words · open",
        ),
        (On::Link(on_nobody), "on Gone · 7"),
    ];
    let mut cx = a_node();
    let reader = cx.open::<Reader>();
    cx.update(&reader, |reader, _, cx| {
        reader.holds = waits.iter().map(|(on, _)| Hold::by(on)).collect();
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(cx.texts(), waits.map(|(_, words)| words));
}
