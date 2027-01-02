//! A line as it is written, read into the pieces it is said from.
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{Display, Write as _};
use std::iter::Peekable;
use std::str::Chars;

use crate::particle;
use crate::rules::{Category, Rules};

/// What a sentence is given for one of its holes: words as they are, or a number its language writes.
#[derive(Clone, Copy)]
pub enum Given<'a> {
    Shown(&'a dyn Display),
    Number(u64),
}

/// A value by the name its hole has.
pub type Value<'a> = (&'a str, Given<'a>);

/// How a hole takes its value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Takes {
    Anything,
    ANumber,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Piece {
    Text(String),
    Value(String),
    /// `{kind, lower}`, a name that starts no sentence where the language writes it small there.
    Lower(String),
    /// `{count, number}`, a number that chooses no form.
    Number(String),
    Counted,
    Followed {
        value: String,
        closed: String,
        open: String,
    },
    Plural {
        value: String,
        forms: Vec<(Form, Vec<Piece>)>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Form {
    Exactly(u64),
    Of(Category),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pattern(Vec<Piece>);

impl Pattern {
    pub fn read(line: &str) -> Result<Self, String> {
        let mut read = Reader {
            letters: line.chars().peekable(),
            line,
        };
        read.pieces(false).map(Self)
    }

    /// The words, where the line takes no value.
    pub fn plain(&self) -> Option<&str> {
        match self.0.as_slice() {
            [] => Some(""),
            [Piece::Text(text)] => Some(text),
            _ => None,
        }
    }

    /// The values the line is said with, by name, and whether one of its holes needs a number.
    pub fn takes(&self) -> BTreeMap<&str, Takes> {
        fn among<'a>(pieces: &'a [Piece], takes: &mut BTreeMap<&'a str, Takes>) {
            for piece in pieces {
                match piece {
                    Piece::Text(_) | Piece::Counted => {}
                    Piece::Value(value) | Piece::Lower(value) | Piece::Followed { value, .. } => {
                        takes.entry(value).or_insert(Takes::Anything);
                    }
                    Piece::Number(value) => {
                        takes.insert(value, Takes::ANumber);
                    }
                    Piece::Plural { value, forms } => {
                        takes.insert(value, Takes::ANumber);
                        forms.iter().for_each(|(_, pieces)| among(pieces, takes));
                    }
                }
            }
        }
        let mut takes = BTreeMap::new();
        among(&self.0, &mut takes);
        takes
    }

    /// The values the words show, and not those that only choose among them.
    fn shows(&self) -> BTreeSet<&str> {
        fn among<'a>(pieces: &'a [Piece], counted: Option<&'a str>, shows: &mut BTreeSet<&'a str>) {
            for piece in pieces {
                match piece {
                    Piece::Text(_) => {}
                    Piece::Value(value)
                    | Piece::Lower(value)
                    | Piece::Number(value)
                    | Piece::Followed { value, .. } => {
                        shows.insert(value);
                    }
                    Piece::Counted => shows.extend(counted),
                    Piece::Plural { value, forms } => {
                        (forms.iter()).for_each(|(_, pieces)| among(pieces, Some(value), shows));
                    }
                }
            }
        }
        let mut shows = BTreeSet::new();
        among(&self.0, None, &mut shows);
        shows
    }

    pub fn said(&self, values: &[Value], rules: &Rules) -> String {
        let mut said = String::new();
        say(&self.0, values, rules, None, &mut said);
        said
    }
}

/// Refuses a line that says nothing, begins or ends with a space, does not read, takes a value otherwise than `english`
/// gives it or leaves out one that `english` shows.
pub fn fits(line: &str, english: &str) -> Result<(), String> {
    let (said, over) = (Pattern::read(line)?, Pattern::read(english)?);
    if line.trim().is_empty() {
        return Err(format!("nothing is said for {english:?}"));
    }
    if line.trim() != line {
        return Err(format!(
            "{line:?} begins or ends with a space, which is the code's to put"
        ));
    }
    let given = over.takes();
    let misfit = said.takes().into_iter().find(|(value, takes)| {
        let given = given.get(value);
        given.is_none() || (*takes == Takes::ANumber && given != Some(&Takes::ANumber))
    });
    if let Some((value, _)) = misfit {
        return Err(format!(
            "{line:?} takes {{{value}}} otherwise than {english:?} gives it"
        ));
    }
    let shows = said.shows();
    let unsaid = over
        .shows()
        .into_iter()
        .find(|value| !shows.contains(value));
    match unsaid {
        Some(value) => Err(format!("{line:?} leaves out {{{value}}} of {english:?}")),
        None => Ok(()),
    }
}

fn say(
    pieces: &[Piece],
    values: &[Value],
    rules: &Rules,
    counted: Option<&str>,
    said: &mut String,
) {
    let found = |name: &str| {
        values
            .iter()
            .find(|(given, _)| *given == name)
            .map(|(_, value)| *value)
    };
    let given = |name: &str| match found(name) {
        Some(Given::Shown(value)) => value.to_string(),
        Some(Given::Number(number)) => rules.written(number),
        None => format!("{{{name}}}"),
    };
    for piece in pieces {
        match piece {
            Piece::Text(text) => said.push_str(text),
            Piece::Value(value) | Piece::Number(value) => said.push_str(&given(value)),
            Piece::Lower(value) => said.push_str(&given(value).to_lowercase()),
            Piece::Counted => said.push_str(counted.unwrap_or("#")),
            Piece::Followed {
                value,
                closed,
                open,
            } => {
                let word = given(value);
                let particle = particle::after(&word, closed, open);
                let _ = write!(said, "{word}{particle}");
            }
            Piece::Plural { value, forms } => {
                let number = match found(value) {
                    Some(Given::Number(number)) => Some(number),
                    _ => None,
                };
                if let Some(pieces) = taken(forms, number, rules) {
                    say(pieces, values, rules, Some(&given(value)), said);
                }
            }
        }
    }
}

fn taken<'a>(
    forms: &'a [(Form, Vec<Piece>)],
    number: Option<u64>,
    rules: &Rules,
) -> Option<&'a [Piece]> {
    let form = |wanted: Form| forms.iter().find(|(form, _)| *form == wanted);
    let exact = number.and_then(|number| form(Form::Exactly(number)));
    let by_rule = || {
        form(Form::Of(
            number.map_or(Category::Other, |number| rules.of_a(number)),
        ))
    };
    let found = exact
        .or_else(by_rule)
        .or_else(|| form(Form::Of(Category::Other)));
    found.map(|(_, pieces)| pieces.as_slice())
}

struct Reader<'a> {
    letters: Peekable<Chars<'a>>,
    line: &'a str,
}

impl Reader<'_> {
    fn wrong(&self, why: &str) -> String {
        format!("{:?}: {why}", self.line)
    }

    fn pieces(&mut self, in_a_plural: bool) -> Result<Vec<Piece>, String> {
        let (mut pieces, mut text) = (Vec::new(), String::new());
        while let Some(letter) = self.letters.next_if(|letter| *letter != '}') {
            let piece = match letter {
                '\'' => {
                    self.quoted(&mut text);
                    continue;
                }
                '{' => self.hole()?,
                '#' if in_a_plural => Piece::Counted,
                letter => {
                    text.push(letter);
                    continue;
                }
            };
            if !text.is_empty() {
                pieces.push(Piece::Text(std::mem::take(&mut text)));
            }
            pieces.push(piece);
        }
        if !text.is_empty() {
            pieces.push(Piece::Text(text));
        }
        match (self.letters.next(), in_a_plural) {
            (None, false) | (Some(_), true) => Ok(pieces),
            (None, true) => Err(self.wrong("a form is not closed")),
            (Some(_), false) => {
                Err(self.wrong("a } closes nothing; write '}' for the sign itself"))
            }
        }
    }

    /// ICU's quoting: '' is an apostrophe, one before a brace or # begins text taken as it is, and any other is itself.
    fn quoted(&mut self, text: &mut String) {
        let begins = matches!(self.letters.peek(), Some('{' | '}' | '#'));
        if self.letters.next_if_eq(&'\'').is_some() || !begins {
            text.push('\'');
            return;
        }
        while let Some(letter) = self.letters.next_if(|letter| *letter != '\'') {
            text.push(letter);
        }
        self.letters.next();
    }

    fn until(&mut self, ends: &[char]) -> String {
        let mut word = String::new();
        while let Some(letter) = self.letters.next_if(|letter| !ends.contains(letter)) {
            word.push(letter);
        }
        word.trim().to_owned()
    }

    fn hole(&mut self) -> Result<Piece, String> {
        let value = self.until(&[',', '}']);
        if value.is_empty() {
            return Err(self.wrong("a hole names no value"));
        }
        if self.closes() {
            return Ok(Piece::Value(value));
        }
        self.letters.next();
        let kind = self.until(&[',', '}']);
        self.letters.next_if_eq(&',');
        match kind.as_str() {
            "particle" => {
                let forms = self.until(&['}']);
                let (closed, open) = forms
                    .split_once('/')
                    .ok_or_else(|| self.wrong("a particle is written 이/가"))?;
                let (closed, open) = (closed.trim().to_owned(), open.trim().to_owned());
                match self.closes() {
                    true => Ok(Piece::Followed {
                        value,
                        closed,
                        open,
                    }),
                    false => Err(self.wrong("a hole is not closed")),
                }
            }
            "plural" => self.plural(value),
            "number" if self.closes() => Ok(Piece::Number(value)),
            "lower" if self.closes() => Ok(Piece::Lower(value)),
            _ => Err(self.wrong(
                "a hole is {name}, {name, lower}, {name, number}, {name, plural, ..} or {name, particle, ..}",
            )),
        }
    }

    fn plural(&mut self, value: String) -> Result<Piece, String> {
        let mut forms = Vec::new();
        loop {
            let named = self.until(&['{', '}']);
            if self.closes() {
                break;
            }
            self.letters.next();
            let form = match named.strip_prefix('=') {
                Some(number) => number.parse().ok().map(Form::Exactly),
                None => Category::named(&named).map(Form::Of),
            };
            let form =
                form.ok_or_else(|| self.wrong("a form is =1, zero, one, two, few, many or other"))?;
            forms.push((form, self.pieces(true)?));
        }
        match forms
            .iter()
            .any(|(form, _)| *form == Form::Of(Category::Other))
        {
            true => Ok(Piece::Plural { value, forms }),
            false => Err(self.wrong("a plural says its other form")),
        }
    }

    fn closes(&mut self) -> bool {
        self.letters.next_if_eq(&'}').is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::{Given, Pattern, Takes, Value};
    use crate::{Rules, known};

    fn said(line: &str, values: &[Value], language: &str) -> String {
        let rules = Rules::read(known::written(language).unwrap()).unwrap();
        Pattern::read(line).unwrap().said(values, &rules)
    }

    #[test]
    fn a_line_is_said_with_its_values_in_its_own_order() {
        let given: &[Value] = &[
            ("by", Given::Shown(&"오리")),
            ("room", Given::Shown(&"design")),
        ];
        assert_eq!(
            said("{room}에서 {by, particle, 이/가} 나갔습니다", given, "ko"),
            "design에서 오리가 나갔습니다"
        );
        assert_eq!(
            said("''{by}'' '{by}' it's", given, "en"),
            "'오리' {by} it's"
        );
        assert_eq!(
            said("{whom}", given, "en"),
            "{whom}",
            "a value nobody gave shows its name"
        );
    }

    #[test]
    fn a_name_is_written_small_where_its_line_asks_for_it() {
        let given = &[("kind", Given::Shown(&"Page"))];
        assert_eq!(said("New {kind, lower}", given, "en"), "New page");
        assert_eq!(said("새 {kind}", given, "ko"), "새 Page");
        assert_eq!(super::fits("새 {kind}", "New {kind, lower}"), Ok(()));
    }

    #[test]
    fn a_particle_follows_how_its_word_ends() {
        let toward = |word: &str| {
            said(
                "{it, particle, 으로/로}",
                &[("it", Given::Shown(&word))],
                "ko",
            )
        };
        let words = ["구름", "오리", "서울", "tech", "Kevin", "T-21"];
        assert_eq!(
            words.map(toward),
            [
                "구름으로",
                "오리로",
                "서울로",
                "tech로",
                "Kevin으로",
                "T-21로"
            ]
        );
        let subject = |word: &str| {
            said(
                "{it, particle, 이/가}",
                &[("it", Given::Shown(&word))],
                "ko",
            )
        };
        let words = ["구름", "오리", "서울", "“구름”", "engineering", ""];
        assert_eq!(
            words.map(subject),
            [
                "구름이",
                "오리가",
                "서울이",
                "“구름”이",
                "engineering이",
                "가"
            ]
        );
    }

    #[test]
    fn a_count_takes_the_form_and_the_figures_its_language_has_for_it() {
        let line =
            "{n, plural, =0 {нет ответов} one {# ответ} few {# ответа} other {# ответов}} от {by}";
        let count = |n: u64| {
            said(
                line,
                &[("n", Given::Number(n)), ("by", Given::Shown(&"Ada"))],
                "ru",
            )
        };
        assert_eq!(
            [0, 1, 3, 11, 1021].map(count),
            [
                "нет ответов от Ada",
                "1 ответ от Ada",
                "3 ответа от Ada",
                "11 ответов от Ada",
                "1\u{a0}021 ответ от Ada"
            ]
        );
        assert_eq!(
            said("{n}개", &[("n", Given::Number(1021))], "ko"),
            "1,021개"
        );
    }

    #[test]
    fn a_line_takes_each_value_its_english_gives_and_no_other() {
        let english = "{by} left {n, plural, one {# room} other {# rooms}}";
        assert_eq!(
            super::fits("{by, particle, 이/가} 방 {n}개에서 나갔습니다", english),
            Ok(())
        );
        for wrong in [
            "{by}",
            "{by} {n} {room}",
            "{by, plural, other {#}} {n}",
            "{by} {n",
            " ",
        ] {
            assert!(super::fits(wrong, english).is_err(), "{wrong}");
        }
        assert!(super::fits(" ", "Save").is_err());
        assert!(super::fits("저장 ", "Save").is_err());
        let only_chooses = "{n, plural, one {Delete the room} other {Delete the rooms}}";
        assert_eq!(super::fits("방 삭제", only_chooses), Ok(()));
    }

    #[test]
    fn a_line_that_does_not_read_is_refused_and_one_that_does_names_its_values() {
        for wrong in [
            "{",
            "{}",
            "}",
            "{n, plural, one {#}}",
            "{n, gender, a {b}}",
            "{n, particle, 이}",
            "{n, plural, other {#}",
        ] {
            assert!(Pattern::read(wrong).is_err(), "{wrong}");
        }
        let line =
            Pattern::read("{by, particle, 이/가} {n, plural, other {#개를 {room}에}} {m, number}")
                .unwrap();
        let takes = [
            ("by", Takes::Anything),
            ("m", Takes::ANumber),
            ("n", Takes::ANumber),
            ("room", Takes::Anything),
        ];
        assert_eq!(line.takes(), takes.into());
        assert_eq!(Pattern::read("답글").unwrap().plain(), Some("답글"));
    }
}
