//! The first answer a node gives starts the founding in the language it names, at a level this
//! procedure reads.

use abi::founding::{Answer, LANGUAGES_LEVEL, LEVEL, Named, Opened};

use super::{RUNNING, next_of};

fn first_stage(answer: Answer) -> String {
    RUNNING.set(None);
    next_of(answer).progress[0].title.clone()
}

fn opened_for(languages: &[&str]) -> String {
    first_stage(Answer::OpenedFor {
        opened: opened(),
        languages: languages.iter().map(|tag| (*tag).to_owned()).collect(),
    })
}

fn opened() -> Opened {
    Opened {
        named: Named {
            level: LEVEL,
            network: "pond".into(),
            name: "Ada".into(),
        },
        created: None,
    }
}

#[test]
fn a_founding_speaks_the_language_the_node_says_its_founder_reads() {
    let english = "Making your network";
    let korean = "네트워크를 만들고 있습니다";
    assert_eq!(opened_for(&["ko-KR", "en-US"]), korean);
    assert_eq!(opened_for(&["ja-JP", "ko-KR"]), korean);
    assert_eq!(opened_for(&["en-US", "ko-KR"]), english);
    assert_eq!(opened_for(&[]), english);
    assert_eq!(first_stage(Answer::Opened(opened())), english);
}

#[test]
fn the_level_this_procedure_reports_is_one_it_was_written_for() {
    assert_eq!(super::founding_level(), LANGUAGES_LEVEL);
}
