//! What stands for an account at a glance, gathered from the programs that registered panels.
use super::*;
use abi::open::Open;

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
