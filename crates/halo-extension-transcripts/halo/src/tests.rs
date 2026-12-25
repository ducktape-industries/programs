//! transcripts' placed code without a halo: where a sound is cut and what of it is heard, the runs
//! it asks for, and what is read from what they answer.
use abi::role::halo::{Content, KeptAs, KeptFiles, RunOutcome};
use transcripts::{Config, Said};

use crate::hearing::{Asked, is_for, said, which};
use crate::sound::{Sound, decoded, joined, widened};

const VOICE: &[u8] = include_bytes!("tests/voice.ogg");

fn ended(tail: &str) -> KeptFiles {
    KeptFiles {
        outcome: RunOutcome::Passed,
        exit_code: Some(0),
        line: "exit code 0".into(),
        tail: tail.into(),
        files: Vec::new(),
        outputs: Vec::new(),
        unpacked: Vec::new(),
    }
}

#[test]
fn a_recorded_voice_reads_as_one_piece_from_just_before_somebody_speaks_to_just_after() {
    let sound = decoded(VOICE.to_vec()).unwrap();
    assert_eq!(sound.rate, 48_000);
    let [piece] = sound.pieces(120).try_into().unwrap();
    assert!(piece.start < piece.end);
    assert!(piece.end <= sound.samples.len());
    let wav = sound.wav(&piece);
    assert_eq!(&wav[..4], b"RIFF");
    assert_eq!(wav.len(), 44 + 2 * (piece.end - piece.start));
    assert_eq!(wav[24..28], 48_000u32.to_le_bytes());
}

#[test]
fn a_recording_in_which_nobody_speaks_has_no_piece_to_hear() {
    let quiet = Sound {
        rate: 48_000,
        samples: vec![0; 4 * 48_000],
    };
    assert!(quiet.pieces(120).is_empty());
}

#[test]
fn bytes_that_are_no_ogg_or_a_cut_one_are_refused_with_why() {
    for broken in [b"not a sound".to_vec(), VOICE[..40].to_vec(), Vec::new()] {
        assert!(decoded(broken).is_err());
    }
}

#[test]
fn speech_is_joined_up_to_the_longest_piece_and_cut_where_nobody_speaks() {
    assert_eq!(
        joined(vec![10..20, 30..60, 70..95, 110..120], 90),
        [10..95, 110..120]
    );
    assert_eq!(
        joined(vec![0..250, 300..310], 100),
        [0..100, 100..200, 200..250, 300..310]
    );
    assert!(joined(Vec::new(), 100).is_empty());
}

#[test]
fn a_piece_takes_the_quiet_beside_it_but_never_past_the_middle_of_a_pause() {
    let wide = widened(&[10..95, 101..120], 5, 400);
    assert_eq!(wide, [5..98, 98..125]);
}

#[test]
fn each_engine_is_asked_for_in_a_run_of_its_own_with_the_folders_its_computers_have() {
    let with = Config::default();
    let asked: Vec<(String, Vec<String>)> = (with.engines.iter().enumerate())
        .map(|(place, engine)| which("sound-7", place, engine))
        .map(|asked| (asked.name, asked.read))
        .collect();
    let run = |name: &str, folders: &[&str]| {
        let folders = folders.iter().map(|folder| (*folder).to_owned());
        (name.to_owned(), folders.collect::<Vec<_>>())
    };
    let x86_64 = ["/usr", "/bin", "/lib", "/lib64", "/etc"];
    let aarch64 = ["/usr", "/bin", "/lib", "/etc"];
    assert_eq!(
        asked,
        [
            run("sound-7-which-0", &x86_64),
            run("sound-7-which-1", &aarch64),
            run("sound-7-which-2", &[]),
        ]
    );
}

#[test]
fn an_engine_is_for_the_computer_whose_name_a_line_of_the_log_ends_with() {
    let with = Config::default();
    let is_for = |log: &str| {
        let kept = ended(log);
        let engines = with.engines.iter().filter(|engine| is_for(engine, &kept));
        engines
            .map(|engine| engine.system.clone())
            .collect::<Vec<_>>()
    };
    let linux = "2026-12-25T02:24:57Z Linux x86_64\n2026-12-25T02:24:57Z kept nothing\n";
    assert_eq!(is_for(linux), ["Linux x86_64"]);
    assert_eq!(
        is_for("2026-12-25T02:24:57Z Darwin arm64"),
        ["Darwin arm64"]
    );
    assert!(is_for("2026-12-25T02:24:57Z FreeBSD amd64").is_empty());
    assert!(is_for("the run did not start: /lib64 does not open").is_empty());
}

#[test]
fn a_hearing_only_reads_the_line_a_fetch_writes_and_reaches_no_network() {
    let with = Config::default();
    let asked = Asked {
        name: "sound-7".into(),
        with: &with,
        engine: &with.engines[0],
        line: "files".into(),
    };
    let fetch = asked.fetch();
    let hear = asked.hear(vec![vec![1], vec![2]], "hear");
    assert_eq!(fetch.connect, Some(vec![443, 53]));
    assert_eq!(hear.connect, None);
    assert!(fetch.steps[0].lines[0].writes);
    assert!(!hear.steps[0].lines[0].writes);
    assert_eq!(fetch.lines, hear.lines);
    assert_eq!([&fetch.name, &hear.name], ["sound-7-fetch", "sound-7-hear"]);
    assert_eq!([&fetch.read, &hear.read], [&with.engines[0].folders; 2]);
    let [first, second] = hear.places.try_into().unwrap();
    assert!(
        first.path < second.path,
        "pieces are heard and read back in order"
    );
    assert_eq!(second.content, Content::Bytes(vec![2]));
    let kind = "words".to_owned();
    assert_eq!(hear.keep[0].kept, KeptAs::Blobs { kind });
}

#[test]
fn the_words_are_what_the_model_heard_without_the_language_it_names() {
    let heard = |pieces: &[&str]| {
        let pieces: Vec<String> = pieces.iter().map(|piece| (*piece).to_owned()).collect();
        said(&pieces)
    };
    let korean = "\nlanguage Korean<asr_text>들리고 있니?\n";
    assert_eq!(heard(&[korean]), Said::Words("들리고 있니?".into()));
    let both = heard(&[
        korean,
        "language English<asr_text>Yes.",
        "language None<asr_text>",
    ]);
    assert_eq!(both, Said::Words("들리고 있니? Yes.".into()));
    assert_eq!(heard(&["language None<asr_text>\n"]), Said::Nothing);
    assert_eq!(
        heard(&["a model that names none"]),
        Said::Words("a model that names none".into())
    );
}
