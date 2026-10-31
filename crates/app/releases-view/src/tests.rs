use std::collections::BTreeMap;

use crate::model::{self, Kind, Release, Took};

fn landed(height: u64, program: &str, code: u8, before: Option<u8>, time: u64) -> programs::Landed {
    programs::Landed {
        height,
        time,
        program: program.into(),
        change: programs::Change::Set(programs::Entry {
            program: program.into(),
            code: abi::BlobId::Sha256([code; 32]),
            params: Vec::new(),
        }),
        before: before.map(|before| abi::BlobId::Sha256([before; 32])),
        by: Some(21),
        asked: Some(programs::Asked {
            height: height.saturating_sub(60),
            time: time.saturating_sub(60_000),
        }),
        source: None,
    }
}

#[test]
fn a_post_names_its_releases_by_block_or_sequence() {
    assert_eq!(
        model::numbers_in("live 1,149,269 and nightly 1793440214; 7.5% CPU"),
        [5, 7, 1_149_269, 1_793_440_214].into()
    );
    let post = model::post(
        1269,
        "m",
        1_793_443_869_561,
        "Long chat messages fold to ten lines. A message longer folds. live 1156192",
    );
    assert_eq!(post.title, "Long chat messages fold to ten lines");
    assert_eq!(post.words, "A message longer folds. live 1156192");
    let mut releases = vec![
        model::landed(&landed(1_156_192, "chat", 2, Some(1), 1_793_443_800_000)),
        model::tagged("refs/tags/release/nightly/1793440214", "62ad").unwrap(),
        model::landed(&landed(1_150_000, "files", 4, Some(3), 1_793_443_000_000)),
    ];
    let nightly = model::post(
        1265,
        "n",
        1_793_441_843_332,
        "Add a device. From nightly 1793440214 on.",
    );
    model::match_posts(&mut releases, &[post.clone(), nightly.clone()]);
    assert_eq!(releases[0].post, Some(post));
    assert_eq!(releases[1].post, Some(nightly));
    assert_eq!(releases[1].kind, Kind::App);
    assert_eq!(releases[2].post, None);
    assert_eq!(releases[2].title(), "files updated");
}

#[test]
fn a_change_that_puts_the_last_code_back_rolls_that_one_back() {
    let mut releases = vec![
        model::landed(&landed(30, "chat", 1, Some(2), 3_000)),
        model::landed(&landed(20, "chat", 2, Some(1), 2_000)),
        model::landed(&landed(10, "files", 9, Some(8), 1_000)),
        model::landed(&landed(25, "files", 7, Some(9), 2_500)),
    ];
    model::mark_rollbacks(&mut releases);
    let rolled: Vec<bool> = releases.iter().map(|release| release.rolled_back).collect();
    assert_eq!(rolled, [false, true, false, false]);
}

#[test]
fn each_day_counts_its_releases_and_its_jobs_tokens_once() {
    let day = 20_000;
    let at = |hours: u64| day * model::DAY_MS + hours * 3_600_000;
    let release = |key: &str, kind: Kind, time: u64, job: Option<&str>| Release {
        key: key.into(),
        kind,
        time,
        job: job.map(Into::into),
        ..Release::default()
    };
    let releases = vec![
        release("a", Kind::Program, at(1), Some("j-1")),
        release("b", Kind::App, at(2), Some("j-1")),
        release("c", Kind::Program, at(30), Some("j-2")),
        release("d", Kind::CommandLine, at(31), None),
    ];
    let mut took = BTreeMap::new();
    let mut one = Took::default();
    let usage = |input, cache_read| harness::Usage {
        input,
        output: 10,
        cache_read,
        cache_write: 5,
    };
    one.add(21, &usage(100, 1_000));
    one.add(56, &usage(50, 500));
    one.add(21, &usage(0, 0));
    took.insert("j-1".to_owned(), one.clone());
    took.insert("j-2".to_owned(), Took::default());
    assert_eq!((one.new, one.cache, one.conversations), (195, 1_500, 3));
    assert_eq!(one.agents, [(21, 1_130), (56, 565)]);
    let days = model::days(&releases, &took, day, day + 2);
    assert_eq!(days.len(), 3);
    assert_eq!(
        (days[0].kinds, days[0].new, days[0].cache),
        ([1, 1, 0], 195, 1_500)
    );
    assert_eq!((days[1].kinds, days[1].tokens()), ([1, 0, 1], 0));
    assert_eq!(days[2].count(), 0);
    assert_eq!(model::shared_with(&releases, &releases[0]), 1);
    assert_eq!(model::shared_with(&releases, &releases[3]), 0);
}

mod screens {
    use std::collections::BTreeMap;

    use view::methods::ChainStatus;
    use view::prelude::*;
    use view::testing::{Screen, TestAppContext, export_screens};

    use crate::model::{self, Kind, Post, Release, Step, Took};
    use crate::{Board, Releases};

    const NOW: u64 = 1_793_458_438_000;
    const PROGRAMS: [&str; 3] = ["chat", "harness", "resources"];

    fn release(at: u64) -> Release {
        let kind = match at % 5 {
            3 => Kind::App,
            4 => Kind::CommandLine,
            _ => Kind::Program,
        };
        let name = match kind {
            Kind::Program => PROGRAMS[(at % 5) as usize].to_owned(),
            Kind::App => format!("app 0.4.{at}"),
            Kind::CommandLine => format!("ducktape 1.{at}"),
        };
        let height = 1_170_000 - at * 900;
        Release {
            key: format!("r{at}"),
            kind,
            time: NOW - at * 37_000_000,
            name: name.clone(),
            live: format!("block {height}"),
            rolled_back: at % 11 == 7,
            steps: vec![
                Step {
                    label: "Scheduled".into(),
                    at: format!("block {}", height - 60),
                },
                Step {
                    label: "Live".into(),
                    at: format!("block {height}"),
                },
            ],
            facts: vec![
                ("Name".into(), name.clone()),
                ("Code".into(), format!("{:012x}", 0xbdef_dad7 + at * 7919)),
            ],
            post: (at % 3 != 2).then(|| Post {
                seq: 900 + at,
                title: format!("{name} live"),
                words: format!("{name} went live on the system v2 kit."),
                ..Post::default()
            }),
            job: Some(format!("j-{}", 760 + at / 2)),
            ..Release::default()
        }
    }

    fn took(releases: &[Release]) -> BTreeMap<String, Took> {
        (releases.iter().filter_map(|release| release.job.clone()))
            .enumerate()
            .map(|(at, job)| {
                let at = at as u64;
                let spent = Took {
                    new: 1_200_000 + at * 397_000 % 6_000_000,
                    cache: 18_000_000 + at * 1_310_000 % 40_000_000,
                    conversations: 1 + at % 4,
                    agents: vec![
                        (21, 14_000_000 + at * 1_000_000 % 9_000_000),
                        (56, 4_000_000),
                        (17, 1_200_000),
                    ],
                };
                (job, spent)
            })
            .collect()
    }

    fn board() -> Board {
        let releases: Vec<Release> = (0..70).map(release).collect();
        let took = took(&releases);
        Board {
            height: 1_170_000,
            now: NOW,
            first_day: model::day_of(NOW) - 29,
            head_seq: 970,
            releases,
            took,
        }
    }

    fn open(state: &str) -> TestAppContext {
        let mut cx = TestAppContext::new();
        cx.host().never::<ChainStatus>();
        let view = cx.open::<Releases>();
        let opened = state == "release";
        cx.update(&view, move |view, _, cx| {
            *view.board = Loadable::Ready(board());
            view.chain = "duckpond-725bcad1".into();
            view.names = BTreeMap::from([
                (21, Some("tech".to_owned())),
                (56, Some("reviewer".to_owned())),
                (17, Some("chief".to_owned())),
            ]);
            if opened {
                view.picked = Some("r0".into());
                view.opened = true;
            }
            cx.notify();
        });
        cx.run_until_parked();
        let plot = if state == "board" { 600. } else { 300. };
        for chart in ["releases-day", "tokens-day"] {
            let sensor = format!("releases-{chart}-sensor");
            if cx.find(&sensor).is_some() {
                cx.simulate_bounds(&sensor, (0., 0.), (plot, 96.));
            }
        }
        cx
    }

    const SCREENS: [Screen; 3] = [
        Screen {
            name: "desktop-board",
            state: "board",
            width: 1280,
            height: 1500,
            touch: false,
        },
        Screen {
            name: "phone-board",
            state: "phone-board",
            width: 390,
            height: 2400,
            touch: true,
        },
        Screen {
            name: "phone-release",
            state: "release",
            width: 390,
            height: 1400,
            touch: true,
        },
    ];

    #[test]
    fn export_releases_screens() {
        export_screens(
            "RELEASES_SCREEN_EXPORT",
            "releases-screens",
            &SCREENS,
            open,
            |frame| serde_json::to_vec(frame).unwrap(),
        );
    }
}
