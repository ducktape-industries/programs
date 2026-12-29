//! Each kind of wait in the words a person reads, drawn by a view over a fake node: a block as the
//! time it comes, corrected as the chain falls behind, and a link as its own program labels it.
use serde::{Deserialize, Serialize};
use view::block_clock::BlockClock;
use view::methods::{BlobSection, Call, Capability, Head, NamedQuery, Query, Sectioned};
use view::testing::TestAppContext;

use super::*;

const CHAIN: &str = "testnet#0a1b2c3d";
const NOON: u64 = 1_800_000_000_000;
const IN_AN_HOUR: u64 = 3_700;
const TIP: BlockClock = BlockClock {
    height: 100,
    time: NOON,
    block_ms: 1_000,
};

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
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Chain,
        Capability::Program,
        Capability::Host,
        Capability::Store,
        Capability::Blob,
    ];

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        cx.follow::<ChainHeads>((), |reader, head, cx| {
            let head = head.expect("a head");
            if reader.waits.ticked(head.height, head.time) {
                cx.notify();
            }
        })
        .detach();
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
            account: &mut |_| "eddy".into(),
            place: &|channel| (channel == "eng").then(|| "#engineering".into()),
            waits: &self.waits,
        };
        let said = self.holds.iter().map(|hold| hold.said(&mut names));
        let said: Vec<Div> = said.map(|said| div().child(said)).collect();
        div().children(said)
    }
}

fn a_node(tip: BlockClock) -> TestAppContext {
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
    says(&cx, tip);
    cx
}

fn says(cx: &TestAppContext, tip: BlockClock) {
    let status = NodeStatus {
        height: tip.height,
        block_time_ms: tip.block_ms,
        ..NodeStatus::default()
    };
    cx.host().at_tip(status, tip.time);
}

fn reading(cx: &mut TestAppContext, holds: Vec<Hold>) -> Entity<Reader> {
    let reader = cx.open::<Reader>();
    cx.update(&reader, |reader, _, cx| {
        reader.holds = holds;
        cx.notify();
    });
    cx.run_until_parked();
    reader
}

fn head(cx: &mut TestAppContext, height: u64, time: u64) {
    cx.host().stream::<ChainHeads>().send(Head {
        height,
        time,
        ..Head::default()
    });
    cx.run_until_parked();
}

fn until(tip: BlockClock, block: u64) -> String {
    format!("until about {}", tip.at(block))
}

#[test]
fn each_kind_of_wait_is_said_in_words_a_person_reads() {
    let programs = || "programs".to_owned();
    let a_change = "on programs #2024 · Say waits in words · open";
    let check = |context: Option<&str>| WaitFor::Status {
        repo: programs(),
        commit: "59afdf8afcc567f4cd71d0ffcac84b9984623b2b".into(),
        context: context.map(str::to_owned),
    };
    let waits = [
        (
            WaitFor::Height { height: IN_AN_HOUR },
            until(TIP, IN_AN_HOUR),
        ),
        (
            message("eng", Some(18)),
            "on eddy’s answer in #engineering".into(),
        ),
        (message("dm-18-21", None), "on a message".into()),
        (
            WaitFor::Change {
                repo: programs(),
                n: 2024,
            },
            a_change.into(),
        ),
        (
            WaitFor::Settled {
                repo: programs(),
                n: 2024,
                until: harness::Until::Merged,
            },
            a_change.into(),
        ),
        (
            WaitFor::Work {
                program: forge::PROGRAM.into(),
                about: ducklink::mint(CHAIN, forge::PROGRAM, &["programs", "change", "2024"]),
            },
            a_change.into(),
        ),
        (
            WaitFor::Work {
                program: forge::PROGRAM.into(),
                about: None,
            },
            "on forge".into(),
        ),
        (
            WaitFor::Ref {
                repo: programs(),
                reference: "refs/heads/main".into(),
            },
            "on a push to main in programs".into(),
        ),
        (
            check(Some("gates#tests")),
            "on the check gates#tests in programs".into(),
        ),
        (check(None), "on the checks in programs".into()),
        (
            WaitFor::File {
                path: "/shared/jobs/report.md".into(),
            },
            "on a change to report.md".into(),
        ),
        (
            WaitFor::Pod {
                name: "duckpond-7".into(),
            },
            "on the pod duckpond-7".into(),
        ),
    ];
    let mut cx = a_node(TIP);
    let holds = waits.iter().map(|(wait, _)| Hold::of(wait, CHAIN));
    let _reader = reading(&mut cx, holds.collect());
    let read: Vec<String> = waits.into_iter().map(|(_, words)| words).collect();
    assert_eq!(cx.texts(), read);
}

#[test]
fn a_link_a_program_waits_on_reads_as_its_own_program_labels_it() {
    let mut cx = a_node(TIP);
    let link = ducklink::mint(CHAIN, forge::PROGRAM, &["core", "change", "1198"]).unwrap();
    let on_nobody = ducklink::mint(CHAIN, "ducktape-industries/gone", &["7"]).unwrap();
    let holds = [On::Link(link), On::Link(on_nobody)];
    let _reader = reading(&mut cx, holds.iter().map(Hold::by).collect());
    let read = ["on core #1198 · Say waits in words · open", "on Gone · 7"];
    assert_eq!(cx.texts(), read);
}

#[test]
fn a_block_of_a_network_that_has_none_yet_is_counted_from_its_founding() {
    let mut cx = a_node(TIP);
    cx.host().handle::<ChainStatus>(|()| {
        Ok(NodeStatus {
            time: NOON,
            block_time_ms: 1_000,
            ..NodeStatus::default()
        })
    });
    cx.host().handle::<ChainFacts>(|_| Ok(FactsPage::default()));
    reading(&mut cx, vec![Hold::Block(IN_AN_HOUR)]);
    let founding = BlockClock { height: 0, ..TIP };
    assert_eq!(cx.texts(), [until(founding, IN_AN_HOUR)]);
}

#[test]
fn a_block_reads_as_a_set_time_until_the_node_says_when_and_is_corrected_a_minute_at_a_time() {
    let mut cx = a_node(TIP);
    cx.host()
        .refuse::<ChainStatus>("unavailable", "the node is away");
    let reader = reading(&mut cx, vec![Hold::Block(IN_AN_HOUR)]);
    assert_eq!(cx.texts(), ["until a set time"]);
    says(&cx, TIP);
    cx.update(&reader, |_, _, cx| cx.notify());
    cx.run_until_parked();
    let said = until(TIP, IN_AN_HOUR);
    assert_eq!(cx.texts(), std::slice::from_ref(&said));
    let drawn = cx.renders();
    head(&mut cx, 200, NOON + 159_000);
    assert_eq!(cx.renders(), drawn, "under a minute off draws nothing");
    head(&mut cx, 300, NOON + 260_000);
    let late = BlockClock {
        height: 300,
        time: NOON + 260_000,
        ..TIP
    };
    let corrected = until(late, IN_AN_HOUR);
    assert_ne!(corrected, said);
    assert_eq!(cx.texts(), [corrected]);
}
