//! What stands for an account at a glance, gathered from the programs that registered panels.
use super::*;
use abi::open::{Later, Open};

const SHOWS: &str = "shows";
const SILENT: &str = "silent";
const RENAMED: &str = "shows-now";

#[derive(Debug, BorshSerialize, BorshDeserialize)]
enum Asked {
    Panels(PanelsFor),
}

#[derive(Debug, BorshSerialize, BorshDeserialize)]
enum Answered {
    Panels(Vec<Open<Panel>>),
}

struct Shows;

impl Program for Shows {
    const NAME: &'static str = SHOWS;
    type Op = ();
    type Query = Asked;
    type Reply = Answered;

    fn execute(_: &ExecCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }

    fn query(_: &QueryCtx, Asked::Panels(of): Asked) -> Result<Answered, Error> {
        Ok(Answered::Panels(vec![Open::from(Panel {
            name: "work".into(),
            title: format!("{} rows for {}", of.rows, of.account),
            room: PanelRoom::Wide,
            count: None,
            rows: Vec::new(),
            link: None,
            titles: Later(Vec::new()),
            about: Later(None),
            progress: Later(None),
            drawn: Later(Vec::new()),
        })]))
    }
}

fn registers(chain: &MockChain, program: &str) {
    let ask = PanelsAsk::of(
        &Asked::Panels(PanelsFor {
            account: 0,
            rows: 0,
        }),
        &Answered::Panels(Vec::new()),
    );
    let from = ::program::Origin::Program(program.into());
    (chain.submit(from, PROGRAM, &Op::RegisterPanels { ask })).unwrap();
}

fn shown(chain: &MockChain) -> Vec<(ProgramId, String)> {
    let of = PanelsFor {
        account: 1,
        rows: 3,
    };
    let asked = asked_by(chain, signed(ADA), Query::Panels { of });
    let Reply::Panels(panels) = asked.unwrap() else {
        panic!("Panels answers panels");
    };
    (panels.into_iter())
        .map(|(program, panel)| (program, panel.read().unwrap().title))
        .collect()
}

#[test]
fn an_account_reads_the_panels_of_each_program_that_answers() {
    let mut chain = chain();
    chain.seat::<Shows>(SHOWS);
    chain.register(SHOWS, 905);
    chain.register(SILENT, 906);
    assert_eq!(shown(&chain), Vec::new());
    registers(&chain, SILENT);
    registers(&chain, SHOWS);
    let made = "3 rows for 1".to_owned();
    assert_eq!(shown(&chain), vec![(SHOWS.into(), made.clone())]);

    let of = PanelsFor {
        account: 1,
        rows: 3,
    };
    let refused = asked_by(&chain, signed(b"nobody"), Query::Panels { of });
    assert_eq!(refused.unwrap_err().code, code::UNAUTHORIZED);

    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    crate::panels::renamed(&ctx, SHOWS, RENAMED).unwrap();
    chain.seat::<Shows>(RENAMED);
    chain.register(RENAMED, 907);
    assert_eq!(shown(&chain), vec![(RENAMED.into(), made)]);
}

#[test]
fn what_waits_on_the_account_leads_and_what_runs_out_comes_last() {
    let panel = |name: &str, about| Panel {
        name: name.into(),
        title: name.into(),
        room: PanelRoom::Square,
        count: None,
        rows: Vec::new(),
        link: None,
        titles: Later(Vec::new()),
        about: Later(about),
        progress: Later(None),
        drawn: Later(Vec::new()),
    };
    let mut panels = [
        panel("accounts", Some(PanelAbout::Levels)),
        panel("scores", None),
        panel("agents", Some(PanelAbout::Work)),
        panel("own", Some(PanelAbout::Asks)),
    ]
    .map(Open::from);
    panels.sort_by_key(crate::panels::place);
    let names = panels.map(|panel| panel.read().unwrap().name);
    assert_eq!(names, ["own", "agents", "scores", "accounts"]);
}

#[test]
fn a_reader_from_before_a_panel_could_be_drawn_reads_the_rest_of_it() {
    #[derive(BorshSerialize, BorshDeserialize)]
    struct Before {
        name: String,
        title: String,
        room: PanelRoom,
        count: Option<String>,
        rows: Vec<Open<PanelRow>>,
        link: Option<String>,
    }
    let words = PanelPiece::words("65", PanelStyle::sized(36).bold());
    let now = Panel {
        name: "finished".into(),
        title: "Done".into(),
        room: PanelRoom::Square,
        count: Some("65".into()),
        rows: Vec::new(),
        link: None,
        titles: Later(Vec::new()),
        about: Later(None),
        progress: Later(None),
        drawn: Later(vec![PanelDrawn::of(PanelFrame::Small, words.clone())]),
    };
    let bytes = abi::encode(&now);
    let before: Before = abi::open::read(&bytes).unwrap();
    assert_eq!(before.count.as_deref(), Some("65"));
    let first: Panel = abi::open::read(&abi::encode(&before)).unwrap();
    assert!(first.drawn.0.is_empty());
    let read: Panel = abi::open::read(&bytes).unwrap();
    let small = read.drawn.0[0].read().unwrap();
    assert_eq!(small.piece.read(), Some(words));
}
