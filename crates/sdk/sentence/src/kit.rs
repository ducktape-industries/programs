//! What a sentence says now: the network's line for it in the language spoken, else its own crate's, else its English.
use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;
use std::sync::{PoisonError, RwLock};

pub use language::{Given, Pattern, Rules, Value, Written, fits};

/// A crate's sentences: what a network knows them by, and the languages the crate brings its lines in, English first.
#[derive(Debug, PartialEq, Eq, Hash)]
pub struct Pack {
    pub of: &'static str,
    pub languages: &'static [(&'static str, Written<'static>)],
    /// What the manifest of the crate's view shows a reader. The app draws these with no view running, so they are a pack
    /// of their own, `of` this one's with `/manifest` after it, which the app asks a network for alone.
    pub manifest: &'static [Line],
}

/// A sentence by its name in its crate's pack, and its line in each of the pack's languages.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Line {
    pub pack: &'static Pack,
    pub name: &'static str,
    pub lines: &'static [&'static str],
    /// Whether a network may word it. One that may not says what its crate brings, whatever a network put for it.
    pub is_open: bool,
}

/// What a network says for a sentence, over the English it was put for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Put {
    pub of: String,
    pub name: String,
    pub english: String,
    pub line: String,
}

/// What is spoken: equal to another only where every sentence says the same.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Spoken {
    language: &'static str,
    revision: u64,
}

impl Default for Spoken {
    fn default() -> Self {
        ENGLISH
    }
}

impl Spoken {
    pub const fn language(self) -> &'static str {
        self.language
    }
}

/// A language as one view or program speaks it: the words the crates bring, and what a network put for them.
#[derive(Clone)]
pub struct Speech(Rc<Said>);

struct Said {
    spoken: Spoken,
    network: Option<Network>,
    heard: RefCell<Vec<&'static str>>,
}

struct Network {
    rules: &'static Rules,
    lines: HashMap<(&'static str, &'static str, &'static str), &'static str>,
}

const ENGLISH: Spoken = Spoken {
    language: "en",
    revision: 0,
};

thread_local! {
    static IN_ENGLISH: Speech = Speech::over(ENGLISH, None);
    static SPEECH: RefCell<Speech> = RefCell::new(Speech::default());
    static REVISION: Cell<u64> = const { Cell::new(0) };
    static KEPT: RefCell<BTreeSet<&'static str>> = const { RefCell::new(BTreeSet::new()) };
}

/// What was read out of the texts the crates bring, by the text, once for every thread.
type Read<T> = RwLock<BTreeMap<&'static str, &'static T>>;

static RULES: Read<Rules> = RwLock::new(BTreeMap::new());
static PATTERNS: Read<Pattern> = RwLock::new(BTreeMap::new());

fn once<T: 'static>(read: &Read<T>, text: &'static str, reads: impl FnOnce() -> T) -> &'static T {
    let known = read.read().unwrap_or_else(PoisonError::into_inner);
    if let Some(known) = known.get(text) {
        return known;
    }
    drop(known);
    let mut read = read.write().unwrap_or_else(PoisonError::into_inner);
    read.entry(text)
        .or_insert_with(|| Box::leak(Box::new(reads())))
}

/// One copy of `text` for as long as the view runs: a sentence is handed out as it is, and nobody says when it is let go.
fn kept(text: &str) -> &'static str {
    KEPT.with_borrow_mut(|kept| match kept.get(text) {
        Some(text) => text,
        None => {
            let text: &'static str = Box::leak(text.into());
            kept.insert(text);
            text
        }
    })
}

/// English, in the crates' own words.
impl Default for Speech {
    fn default() -> Self {
        IN_ENGLISH.with(Clone::clone)
    }
}

impl Speech {
    fn over(spoken: Spoken, network: Option<Network>) -> Self {
        Self(Rc::new(Said {
            spoken,
            network,
            heard: RefCell::default(),
        }))
    }

    fn new(language: &str, network: Option<Network>) -> Self {
        REVISION.set(REVISION.get() + 1);
        let spoken = Spoken {
            language: kept(language),
            revision: REVISION.get(),
        };
        Self::over(spoken, network)
    }

    /// `language` in the words the crates bring.
    pub fn brought(language: &str) -> Self {
        Self::new(language, None)
    }

    /// `language` by its `rules`, with what a network put for it over what the crates bring. A line that does not fit
    /// the English it was put for is left out here, since whichever program answers for the network may keep any.
    pub fn put(language: &str, rules: Rules, put: impl IntoIterator<Item = Put>) -> Self {
        let fits = |put: &Put| fits(&put.line, &put.english).is_ok();
        let line = |put: Put| {
            let place = (kept(&put.of), kept(&put.name), kept(&put.english));
            (place, kept(&put.line))
        };
        let lines = put.into_iter().filter(fits).map(line).collect();
        let rules = Box::leak(Box::new(rules));
        Self::new(language, Some(Network { rules, lines }))
    }

    /// Every sentence says its line in this one from now on.
    pub fn speak(&self) {
        SPEECH.set(self.clone());
    }

    /// What `say` says in this one, whatever is spoken around it.
    pub fn saying<T>(&self, say: impl FnOnce() -> T) -> T {
        let around = SPEECH.replace(self.clone());
        let said = say();
        around.speak();
        said
    }

    pub fn spoken(&self) -> Spoken {
        self.0.spoken
    }

    /// Each crate of which a sentence that a network may word was said in this one, in the order they were heard.
    pub fn heard(&self) -> Vec<&'static str> {
        self.0.heard.borrow().clone()
    }

    fn line(&self, line: Line) -> Option<(&'static str, &'static Rules)> {
        if !line.is_open {
            return None;
        }
        self.put_for(line.pack.of, line.name, line.english())
    }

    /// The network's line for a sentence it may word, whose pack it is asked for from now on.
    fn put_for(
        &self,
        of: &'static str,
        name: &str,
        english: &str,
    ) -> Option<(&'static str, &'static Rules)> {
        let mut heard = self.0.heard.borrow_mut();
        if !heard.contains(&of) {
            heard.push(of);
        }
        let network = self.0.network.as_ref()?;
        let place = (of, name, english);
        Some((*network.lines.get(&place)?, network.rules))
    }
}

pub fn spoken() -> Spoken {
    SPEECH.with_borrow(Speech::spoken)
}

/// What a sentence of another crate says now, as that crate's code carries it (`ducktape.view.manifest`): what a network
/// knows its pack and itself by, and its line in each language the crate brings, by the language's tag.
pub fn carried<'a>(of: &str, name: &str, lines: &'a [(String, String)]) -> &'a str {
    let in_language = |language: &str| {
        let line = lines.iter().find(|(tag, _)| tag == language);
        line.map(|(_, line)| line.as_str())
    };
    let english = in_language(ENGLISH.language).unwrap_or_default();
    let put = SPEECH.with_borrow(|speech| speech.put_for(kept(of), name, english));
    match put {
        Some((line, _)) => line,
        None => in_language(spoken().language()).unwrap_or(english),
    }
}

/// What `say` says in English, in the crates' own words: for what is kept, and so read by everyone alike.
pub fn in_english<T>(say: impl FnOnce() -> T) -> T {
    Speech::default().saying(say)
}

fn pattern(line: &'static str) -> &'static Pattern {
    once(&PATTERNS, line, || Pattern::read(line).unwrap_or_default())
}

impl Pack {
    /// The first of a reader's `languages` that this pack brings, else English, in the words the crates bring.
    pub fn speech(&self, languages: &[String]) -> Speech {
        let tags = self.languages.iter().map(|(tag, _)| *tag);
        let others: Vec<&str> = tags.filter(|tag| *tag != ENGLISH.language).collect();
        Speech::brought(abi::locale::pick(languages, ENGLISH.language, &others))
    }

    /// What `say` says in each language this pack brings, by its tag, English first.
    pub fn in_each<T>(&self, say: impl Fn() -> T) -> Vec<(&'static str, T)> {
        let each = self.languages.iter();
        each.map(|(tag, _)| (*tag, Speech::brought(tag).saying(&say)))
            .collect()
    }

    fn rules(&self, at: usize) -> &'static Rules {
        let (language, written) = self.languages[at];
        let read = || Rules::read(written).expect("the build read the rules it wrote");
        once(&RULES, language, read)
    }
}

/// What a pack's names are in a crate that draws nothing; `view` has its own, which it draws as text.
pub type Words = Line;

/// What a sentence with its values in is, once it is said.
pub type Sentence = String;

/// What stands in a sentence's `{name}`: anything that is shown as text.
pub use std::fmt::Display as Shown;

/// What `line` says now, with its values in.
pub fn said_with(line: Line, values: &[Value]) -> Sentence {
    match SPEECH.with_borrow(|speech| speech.line(line)) {
        Some((put, rules)) => pattern(put).said(values, rules),
        None => (line.brought(spoken().language(), values)).into_owned(),
    }
}

impl Line {
    pub const fn of(line: Line) -> Words {
        line
    }

    pub const fn english(self) -> &'static str {
        self.lines[0]
    }

    fn at(self, language: &str) -> usize {
        let mut languages = self.pack.languages.iter();
        languages.position(|(tag, _)| *tag == language).unwrap_or(0)
    }

    /// What it says in `language` in its crate's own words, else in English.
    pub fn brought(self, language: &str, values: &[Value]) -> Cow<'static, str> {
        let at = self.at(language);
        let line = self.lines[at];
        match values {
            [] => Cow::Borrowed(line),
            values => Cow::Owned(pattern(line).said(values, self.pack.rules(at))),
        }
    }

    pub fn said(self) -> &'static str {
        match SPEECH.with_borrow(|speech| speech.line(self)) {
            Some((line, _)) => line,
            None => self.lines[self.at(spoken().language())],
        }
    }

    /// The sentence in each language its crate brings, by the language's tag.
    pub fn in_each(self) -> impl Iterator<Item = (&'static str, &'static str)> {
        let tags = self.pack.languages.iter().map(|(tag, _)| *tag);
        tags.zip(self.lines.iter().copied())
    }
}

/// A count, which its language writes and chooses a form by.
pub trait Number {
    fn number(&self) -> u64;
}

macro_rules! numbers {
    ($($kind:ty),*) => {
        $(impl Number for $kind {
            fn number(&self) -> u64 {
                *self as u64
            }
        })*
    };
}

numbers!(u8, u16, u32, u64, usize);

impl<T: Number + ?Sized> Number for &T {
    fn number(&self) -> u64 {
        (**self).number()
    }
}

/// The crate's pack as its build script read it (`sentences::build`): every name its code says its sentences by, for
/// [`say!`]. A crate that draws takes `view`'s own instead. The names and their English ride in its wasm's
/// `ducktape.words` section, a line of JSON for each pack, where whoever translates what a network runs reads them.
#[macro_export]
macro_rules! sentences {
    () => {
        $crate::sentences!(in $crate::kit);
    };
    (in $($kit:tt)+) => {
        #[allow(non_camel_case_types, non_upper_case_globals)]
        mod sentences {
            use $($kit)+ as kit;
            include!(concat!(env!("OUT_DIR"), "/sentences.rs"));
        }

        #[cfg(target_arch = "wasm32")]
        const _: () = {
            const WORDS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/words.json"));

            #[unsafe(link_section = "ducktape.words")]
            #[used]
            static CARRIED: [u8; WORDS.len()] = *WORDS.as_array().unwrap();
        };
    };
}

#[macro_export]
macro_rules! in_each {
    ($line:path) => {{
        const LINE: $crate::kit::Line = $line;
        const PAIRS: [(&str, &str); LINE.lines.len()] = {
            let mut pairs = [("", ""); LINE.lines.len()];
            let mut at = 0;
            while at < pairs.len() {
                pairs[at] = (LINE.pack.languages[at].0, LINE.lines[at]);
                at += 1;
            }
            pairs
        };
        &PAIRS
    }};
}

/// A sentence of the crate's pack by its name, with its values by theirs: `say!(save)`, `say!(left, by, room = of(it))`.
#[macro_export]
#[allow(clippy::crate_in_macro_def)]
macro_rules! say {
    (@ $value:ident) => { &$value };
    (@ $value:ident = $given:expr) => { &$given };
    ($name:ident) => { crate::sentences::$name.said() };
    ($name:ident, $($value:ident $(= $given:expr)?),+ $(,)?) => {
        crate::sentences::$name { $($value: $crate::say!(@ $value $(= $given)?)),+ }.said()
    };
}

/// Text that is no language's and stands the same for every reader: a command to type, what a model is told, a name in
/// data. With values it is built as `format!` builds it, each value given: `as_is!("git push {to}", to = address)`.
#[macro_export]
macro_rules! as_is {
    ($text:literal) => {{
        const { $crate::kit::takes_no_value($text) };
        $text
    }};
    ($text:literal, $($value:tt)+) => { ::std::format!($text, $($value)+) };
}

/// Stops the build where [`as_is!`] is given a text that names a value, and not the value.
#[doc(hidden)]
pub const fn takes_no_value(text: &str) {
    let mut at = 0;
    while at < text.len() {
        assert!(
            text.as_bytes()[at] != b'{',
            "as_is! is given no value for a name its text shows"
        );
        at += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::{Given, Line, Pack, Put, Speech, Written, carried, in_english, said_with, spoken};
    use language::Rules;

    const ENGLISH: Written<'static> = Written {
        plurals: "one: i = 1 and v = 0",
        between: ",",
        zero: '0',
        last: 3,
        others: 3,
        least: 1,
    };
    const KOREAN: Written<'static> = Written {
        plurals: "",
        ..ENGLISH
    };
    const OURS: Pack = Pack {
        of: "ours",
        languages: &[("en", ENGLISH), ("ko", KOREAN)],
        manifest: &[],
    };
    const SAVE: Line = Line {
        pack: &OURS,
        name: "save",
        lines: &["Save", "저장"],
        is_open: true,
    };
    const APPROVE: Line = Line {
        pack: &OURS,
        name: "approve",
        lines: &["Approve", "승인"],
        is_open: false,
    };
    const ROOMS: Line = Line {
        pack: &OURS,
        name: "rooms",
        lines: &["{n, plural, one {# room} other {# rooms}}", "방 {n}개"],
        is_open: true,
    };

    fn rooms(n: u64) -> String {
        said_with(ROOMS, &[("n", Given::Number(n))])
    }

    fn put(line: Line, english: &str, says: &str) -> Put {
        Put {
            of: line.pack.of.to_owned(),
            name: line.name.to_owned(),
            english: english.to_owned(),
            line: says.to_owned(),
        }
    }

    #[test]
    fn a_constant_carries_every_line_in_pack_order() {
        const STORE: Line = Line {
            pack: &Pack {
                languages: &[("en", ENGLISH), ("de", ENGLISH), ("ko", KOREAN)],
                ..OURS
            },
            lines: &["Save", "Speichern", "저장"],
            ..SAVE
        };
        const LABELS: &[(&str, &str)] = in_each!(STORE);
        assert!(LABELS.iter().copied().eq(STORE.in_each()));
    }

    #[test]
    fn a_sentence_says_its_own_line_in_the_language_spoken_and_english_where_it_has_none() {
        let said = |n| (SAVE.said(), rooms(n));
        assert_eq!(said(1), ("Save", "1 room".to_owned()));
        assert_eq!(said(1204), ("Save", "1,204 rooms".to_owned()));
        Speech::brought("ko").speak();
        assert_eq!(said(1204), ("저장", "방 1,204개".to_owned()));
        assert_eq!(in_english(|| said(1)), ("Save", "1 room".to_owned()));
        assert_eq!(spoken().language(), "ko");
        let brought = ["ko", "ja"].map(|tag| ROOMS.brought(tag, &[("n", Given::Number(2))]));
        assert_eq!(brought, ["방 2개", "2 rooms"], "whatever is spoken");
        Speech::brought("ja").speak();
        assert_eq!(said(1), ("Save", "1 room".to_owned()));
    }

    #[test]
    fn a_pack_speaks_the_first_of_its_readers_languages_that_it_brings() {
        let spoken = |languages: &[&str]| {
            let languages: Vec<String> = languages.iter().map(|tag| (*tag).to_owned()).collect();
            OURS.speech(&languages).spoken().language()
        };
        assert_eq!(spoken(&["ko-KR", "en-US"]), "ko");
        assert_eq!(spoken(&["ja-JP", "ko-KR"]), "ko");
        assert_eq!(spoken(&["en-US", "ko-KR"]), "en");
        assert_eq!(spoken(&["ja"]), "en");
        assert_eq!(spoken(&[]), "en");
    }

    #[test]
    fn a_networks_line_stands_over_the_english_it_was_put_for_and_over_no_closed_sentence() {
        let brought = Speech::brought("ko");
        let lines = [
            put(SAVE, "Save", "담기"),
            put(ROOMS, "{n} rooms", "잘못된 방 {n}개"),
            put(APPROVE, "Approve", "거절"),
        ];
        let leaves_the_count_out = put(ROOMS, ROOMS.english(), "방");
        let put = Speech::put("ko", Rules::read(KOREAN).unwrap(), lines);
        assert_ne!(put.spoken(), brought.spoken());
        put.speak();
        assert_eq!(SAVE.said(), "담기");
        assert_eq!(rooms(2), "방 2개", "it was put for another English");
        assert_eq!(APPROVE.said(), "승인");
        assert_eq!(in_english(|| SAVE.said()), "Save");
        brought.speak();
        assert_eq!(SAVE.said(), "저장");
        Speech::put("ko", Rules::read(KOREAN).unwrap(), [leaves_the_count_out]).speak();
        assert_eq!(rooms(2), "방 2개");
    }

    #[test]
    fn a_sentence_another_crates_code_carries_is_said_as_its_own_crate_would_say_it() {
        let lines = [("en", "Now"), ("ko", "활동 현황")];
        let lines = lines.map(|(tag, line)| (tag.to_owned(), line.to_owned()));
        let said = || carried("theirs/manifest", "now", &lines).to_owned();
        assert_eq!(said(), "Now");
        let brought = Speech::brought("ko");
        brought.speak();
        assert_eq!(said(), "활동 현황");
        assert_eq!(brought.heard(), ["theirs/manifest"], "a network is asked");
        let put = Put {
            of: "theirs/manifest".into(),
            name: "now".into(),
            english: "Now".into(),
            line: "지금".into(),
        };
        Speech::put("ko", Rules::read(KOREAN).unwrap(), [put]).speak();
        assert_eq!(said(), "지금");
        Speech::brought("ja").speak();
        assert_eq!(said(), "Now");
    }

    #[test]
    fn a_language_no_crate_brings_is_said_by_the_rules_the_network_brought_with_it() {
        let polish = Written {
            plurals: "one: i = 1 and v = 0; few: v = 0 and i % 10 = 2..4 and i % 100 != 12..14",
            between: "\u{a0}",
            least: 2,
            ..ENGLISH
        };
        let line = "{n, plural, one {# pokój} few {# pokoje} other {# pokoi}}";
        let lines = [put(ROOMS, ROOMS.english(), line)];
        Speech::put("pl", Rules::read(polish).unwrap(), lines).speak();
        assert_eq!(
            [1, 3, 1204].map(rooms),
            ["1 pokój", "3 pokoje", "1204 pokoje"]
        );
        assert_eq!(SAVE.said(), "Save");
    }

    #[test]
    fn the_crates_a_network_is_asked_for_are_those_that_said_an_open_sentence() {
        let speech = Speech::brought("ja");
        speech.speak();
        APPROVE.said();
        assert!(speech.heard().is_empty());
        SAVE.said();
        rooms(1);
        assert_eq!(speech.heard(), ["ours"]);
    }
}
