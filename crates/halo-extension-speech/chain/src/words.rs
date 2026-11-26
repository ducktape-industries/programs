//! A call's transcript: each fragment the voice model heard or said, named by who said it and placed
//! on the session's audio timeline, and the lines a reader sees, made from the fragments alone.
use borsh::{BorshDeserialize, BorshSerialize};
use serde::{Deserialize, Serialize};

/// One transcript delta, named by the accounts speaking at its start.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
pub struct Fragment {
    pub who: Vec<u64>,
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
}

/// One speaker's fragments joined, from where the first of them starts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub who: Vec<u64>,
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
}

pub fn lines(fragments: &[Fragment]) -> Vec<Line> {
    let mut by_start: Vec<&Fragment> = fragments.iter().collect();
    by_start.sort_by_key(|fragment| fragment.start_ms);
    let mut lines: Vec<Line> = Vec::new();
    for fragment in by_start {
        match line_it_continues(&lines, &fragment.who) {
            Some(at) => {
                let line = &mut lines[at];
                line.text.push_str(&fragment.text);
                line.end_ms = line.end_ms.max(fragment.end_ms);
            }
            None => lines.push(Line {
                who: fragment.who.clone(),
                start_ms: fragment.start_ms,
                end_ms: fragment.end_ms,
                text: fragment.text.clone(),
            }),
        }
    }
    for line in &mut lines {
        line.text = line.text.trim().to_owned();
    }
    lines.retain(|line| !line.text.is_empty());
    lines
}

fn line_it_continues(lines: &[Line], who: &[u64]) -> Option<usize> {
    let at = lines.iter().rposition(|line| line.who == who)?;
    let ended_ms = lines[at].end_ms;
    let someone_spoke_after = lines[at + 1..].iter().any(|line| line.start_ms > ended_ms);
    (!someone_spoke_after).then_some(at)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(who: u64, start_ms: u64, end_ms: u64, text: &str) -> Fragment {
        Fragment {
            who: vec![who],
            start_ms,
            end_ms,
            text: text.into(),
        }
    }

    fn read(lines: &[Line]) -> Vec<(Vec<u64>, &str)> {
        lines
            .iter()
            .map(|line| (line.who.clone(), line.text.as_str()))
            .collect()
    }

    #[test]
    fn fragments_that_arrive_interleaved_gather_into_each_speakers_sentence() {
        let fragments = [
            said(18, 0, 400, "고"),
            said(7, 300, 900, "응"),
            said(18, 400, 800, " 치프"),
            said(7, 900, 1200, " 알았어"),
            said(18, 800, 1000, " 쳐야 한다"),
        ];
        let lines = lines(&fragments);
        assert_eq!(
            read(&lines),
            vec![(vec![18], "고 치프 쳐야 한다"), (vec![7], "응 알았어")]
        );
        assert_eq!((lines[0].start_ms, lines[0].end_ms), (0, 1000));
    }

    #[test]
    fn a_speaker_who_resumes_after_someone_else_started_speaking_opens_a_new_line() {
        let fragments = [
            said(18, 0, 500, "안녕"),
            said(7, 600, 1000, "네"),
            said(18, 1100, 1500, "다시"),
        ];
        assert_eq!(
            read(&lines(&fragments)),
            vec![(vec![18], "안녕"), (vec![7], "네"), (vec![18], "다시")]
        );
    }

    #[test]
    fn lines_stand_in_the_order_they_were_spoken_not_the_order_they_arrived() {
        let fragments = [said(7, 700, 900, "뒤"), said(15, 100, 300, "앞")];
        assert_eq!(
            read(&lines(&fragments)),
            vec![(vec![15], "앞"), (vec![7], "뒤")]
        );
    }

    #[test]
    fn two_people_speaking_at_once_are_one_speaker_and_blank_words_make_no_line() {
        let both = Fragment {
            who: vec![15, 18],
            start_ms: 0,
            end_ms: 300,
            text: "둘이".into(),
        };
        let fragments = [both, said(15, 400, 500, "  "), said(18, 500, 700, " ")];
        assert_eq!(read(&lines(&fragments)), vec![(vec![15, 18], "둘이")]);
    }
}
