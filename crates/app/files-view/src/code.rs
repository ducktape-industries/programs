//! A page's code in parts, each a row of a list: the host lays out the parts in sight, so a page of any
//! length costs what its screen shows.
const PART: usize = 1024;

#[derive(Debug, PartialEq)]
pub struct Code {
    text: String,
    ends: Vec<usize>,
}

impl Code {
    pub fn of(text: String) -> Self {
        let mut ends = vec![end_of_part(&text, 0)];
        while let Some(from) = ends.last().copied().filter(|end| *end < text.len()) {
            ends.push(end_of_part(&text, from));
        }
        Self { text, ends }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn parts(&self) -> usize {
        self.ends.len()
    }

    /// The words of a part, without the line break it ends at: the next part stands under it.
    pub fn part(&self, at: usize) -> &str {
        let from = at.checked_sub(1).map_or(0, |before| self.ends[before]);
        let words = &self.text[from..self.ends[at]];
        words.strip_suffix('\n').unwrap_or(words)
    }
}

/// After the last line that ends within a part's room, or inside a line that is longer than it.
fn end_of_part(text: &str, from: usize) -> usize {
    let room = text.floor_char_boundary(from + PART);
    if room == text.len() {
        return room;
    }
    let room = room + usize::from(text[room..].starts_with('\n'));
    let last_break = text[from..room].rfind('\n').filter(|at| *at > 0);
    last_break.map_or(room, |at| from + at + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drawn(text: &str) -> Vec<String> {
        let code = Code::of(text.to_owned());
        let parts = (0..code.parts()).map(|at| code.part(at).to_owned());
        parts.collect()
    }

    #[test]
    fn lines_stand_under_one_another_as_they_are_written() {
        let line = "<p>한 줄</p>";
        let lines = [line, "", "", line].repeat(300).join("\n");
        let parts = drawn(&lines);
        assert!(parts.len() > 1, "in parts");
        assert!(parts.iter().all(|part| part.len() <= PART));
        assert_eq!(parts.join("\n"), lines);
    }

    #[test]
    fn a_line_longer_than_a_part_is_cut_between_letters_and_loses_none() {
        let long = "가".repeat(1000);
        for (before, after) in [("", ""), ("\n", ""), ("", "\n\nthe end"), ("a\n\n", "\n")] {
            let parts = drawn(&format!("{before}{long}{after}"));
            assert!(parts.len() > 2, "{before:?} {after:?}");
            let letters: String = parts.concat().chars().filter(|c| *c == '가').collect();
            assert_eq!(letters, long, "{before:?} {after:?}");
        }
        let full = "a".repeat(PART);
        assert_eq!(drawn(&format!("{full}\nb")), [full.as_str(), "b"]);
        assert_eq!(drawn(&format!("\n{full}"))[0], format!("\n{}", &full[1..]));
    }

    #[test]
    fn a_page_of_nothing_has_one_part_of_nothing() {
        assert_eq!(drawn(""), [""]);
    }
}
